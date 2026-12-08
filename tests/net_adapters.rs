//! USB Ethernet adapters from `/sys/class/net`: the join to their USB
//! device, qualification and kernel value handling (Phase 6, NET-01).

#![cfg(feature = "sysfs")]

mod fixture_builder;

use std::path::Path;

use fixture_builder::{InterfaceFixture, NetdevFixture, TempRoot, UsbDeviceFixture};
use usbeehive::verdict::FactValue;
use usbeehive::{
    build_summaries, Culprit, DeviceManager, DeviceSummary, Family, NetAdapter, Severity, Sysfs,
};

/// An RTL8156 2.5 GbE adapter (`0bda:8156`, `r8152`) at `bus_port`,
/// negotiated at `speed` Mbps.
fn rtl8156(root: &Path, bus_port: &str, speed: u32) {
    UsbDeviceFixture {
        bus_port,
        vendor: 0x0bda,
        product: 0x8156,
        product_name: "USB 10/100/1G/2.5G LAN",
        manufacturer: "Realtek",
        serial: "",
        speed_mbps: speed,
        max_power_ma: 288,
        version: "3.20",
        device_class: 0,
        bus_num: 2,
        dev_num: 2,
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0xff,
            sub_class: 0xff,
            protocol: 0,
            driver: "r8152",
        }],
        removable: "removable",
    }
    .write(root);
}

fn refreshed(root: &Path) -> DeviceManager {
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root));
    mgr.refresh();
    mgr
}

fn summary<'a>(mgr: &'a DeviceManager, id: &str) -> &'a DeviceSummary {
    mgr.devices()
        .iter()
        .find(|s| s.id() == id)
        .unwrap_or_else(|| panic!("no summary {id}"))
}

fn net_props(s: &DeviceSummary) -> Vec<(&str, &str)> {
    s.properties
        .iter()
        .filter(|(k, _)| k.starts_with("net."))
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect()
}

#[test]
fn usb_ethernet_adapter_joins_its_usb_device_and_raises_usb_link_limits() {
    let root = TempRoot::new("net-2g5");
    let r = root.path();
    rtl8156(r, "2-1", 480);
    fixture_builder::write_usb_netdev(
        r,
        &NetdevFixture::up("enp0s20f0u1", "2500"),
        "2-1",
        "2-1:1.0",
    );

    let mgr = refreshed(r);
    let expected = NetAdapter {
        ifname: "enp0s20f0u1".into(),
        usb_bus_port: "2-1".into(),
        speed_mbps: Some(2500),
        duplex: Some("full".into()),
        carrier: Some(true),
        operstate: Some("up".into()),
        rx_errors: Some(0),
        tx_errors: Some(0),
        adapter_max_mbps: None,
        advertised_max_mbps: None,
    };
    assert_eq!(mgr.snapshot().net_adapters, vec![expected.clone()]);

    let s = summary(&mgr, "usb:2-1");
    assert_eq!(s.network.as_ref(), Some(&expected));
    assert_eq!(
        net_props(s),
        [
            ("net.ifname", "enp0s20f0u1"),
            ("net.speed_mbps", "2500"),
            ("net.duplex", "full"),
            ("net.carrier", "true"),
            ("net.operstate", "up"),
            ("net.rx_errors", "0"),
            ("net.tx_errors", "0"),
        ]
    );
    // The net.* keys come last: after product_db and every other key.
    let first_net = s
        .properties
        .iter()
        .position(|(k, _)| k.starts_with("net."))
        .unwrap();
    assert!(s.properties[first_net..]
        .iter()
        .all(|(k, _)| k.starts_with("net.")));

    let v: Vec<_> = s
        .verdicts()
        .into_iter()
        .filter(|v| v.family == Family::Network)
        .collect();
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].code, "usb_link_limits");
    assert_eq!(v[0].severity, Severity::Notice);
    assert_eq!(v[0].culprit, Culprit::Unknown);
    assert_eq!(
        v[0].facts,
        [
            ("net_speed_mbps".to_string(), FactValue::UInt(2500)),
            ("usb_speed_mbps".to_string(), FactValue::UInt(480)),
        ]
    );
}

#[test]
fn build_summaries_without_net_carries_no_network() {
    let usb = usbeehive::UsbDevice {
        bus_port: "2-1".into(),
        speed: 480,
        ..Default::default()
    };
    let out = build_summaries(std::slice::from_ref(&usb), &[], &[], &[]);
    assert_eq!(out.len(), 1);
    assert!(out[0].network.is_none());
    assert!(net_props(&out[0]).is_empty());
}

#[test]
fn missing_class_net_gives_no_adapters() {
    let root = TempRoot::new("net-none");
    rtl8156(root.path(), "2-1", 480);
    let mgr = refreshed(root.path());
    assert!(mgr.snapshot().net_adapters.is_empty());
    assert!(summary(&mgr, "usb:2-1").network.is_none());
    assert!(Sysfs::with_root("/no/such/usbeehive/root")
        .usb_net_adapters()
        .is_empty());
}
