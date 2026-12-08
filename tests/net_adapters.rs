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

// ---- qualification ------------------------------------------------------

fn adapters(root: &Path) -> Vec<NetAdapter> {
    Sysfs::with_root(root).usb_net_adapters()
}

#[test]
fn usb_wifi_dongles_are_skipped() {
    let root = TempRoot::new("net-wifi");
    let r = root.path();
    rtl8156(r, "2-1", 480);
    rtl8156(r, "2-2", 480);
    fixture_builder::write_wireless_usb_netdev(
        r,
        &NetdevFixture::up("wlx0", "1000"),
        "2-1",
        "2-1:1.0",
    );
    // A phy80211 link (dangling here) without a wireless/ dir.
    let dir =
        fixture_builder::write_usb_netdev(r, &NetdevFixture::up("wlx1", "1000"), "2-2", "2-2:1.0");
    std::os::unix::fs::symlink(r.join("class/ieee80211/phy0"), dir.join("phy80211")).unwrap();
    assert!(adapters(r).is_empty());
    let mgr = refreshed(r);
    assert!(mgr.devices().iter().all(|s| s.network.is_none()));
}

#[test]
fn pcie_thunderbolt_and_virtual_netdevs_are_skipped() {
    let root = TempRoot::new("net-other");
    let r = root.path();
    fixture_builder::write_pci_netdev(r, &NetdevFixture::up("enp38s0", "1000"), "0000:26:00.0");
    fixture_builder::write_virtual_netdev(r, &NetdevFixture::up("docker0", "10000"));
    fixture_builder::write_virtual_netdev(r, &NetdevFixture::up("veth1a2b3c", "10000"));

    // An interface-shaped device name on the thunderbolt bus.
    let tb = r.join("bus/thunderbolt/devices/2-3:1.0");
    std::fs::create_dir_all(&tb).unwrap();
    std::os::unix::fs::symlink(r.join("bus/thunderbolt"), tb.join("subsystem")).unwrap();
    let dir = r.join("class/net/thunderbolt0");
    fixture_builder::write_attr(&dir, "type", "1");
    std::os::unix::fs::symlink(&tb, dir.join("device")).unwrap();

    // A device link to a USB device directory, not an interface (A4).
    let usb_dev = r.join("bus/usb/devices/2-1");
    std::fs::create_dir_all(&usb_dev).unwrap();
    std::os::unix::fs::symlink(r.join("bus/usb"), usb_dev.join("subsystem")).unwrap();
    let dir = r.join("class/net/usb0");
    fixture_builder::write_attr(&dir, "type", "1");
    std::os::unix::fs::symlink(&usb_dev, dir.join("device")).unwrap();

    assert!(adapters(r).is_empty());
}

/// Real sysfs links are relative: `class/net/<if>/device` reads
/// `../../../2-1:1.0`, a target that does not exist next to a fixture's
/// `class/net`. Only the link text is read, and the bus comes from the
/// root's own `bus/usb/devices/2-1:1.0`, so the adapter still joins.
#[test]
fn a_relative_device_link_qualifies_by_its_text() {
    let root = TempRoot::new("net-relative");
    let r = root.path();
    rtl8156(r, "2-1", 5000);
    let dir = fixture_builder::write_usb_netdev(
        r,
        &NetdevFixture::up("enx00e04c680001", "1000"),
        "2-1",
        "2-1:1.0",
    );
    std::fs::remove_file(dir.join("device")).unwrap();
    std::os::unix::fs::symlink("../../../2-1:1.0", dir.join("device")).unwrap();

    let list = adapters(r);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].usb_bus_port, "2-1");
}

/// An interface-shaped `device` link whose name this root's USB bus does
/// not list is no USB adapter, wherever the link points (here a host
/// path, which is never followed).
#[test]
fn an_interface_the_usb_bus_does_not_list_is_skipped() {
    let root = TempRoot::new("net-unlisted");
    let r = root.path();
    let dir = r.join("class/net/enx0");
    fixture_builder::write_attr(&dir, "type", "1");
    std::os::unix::fs::symlink("/sys/bus/usb/devices/2-1:1.0", dir.join("device")).unwrap();
    assert!(adapters(r).is_empty());
}

#[test]
fn non_ethernet_types_are_skipped() {
    let root = TempRoot::new("net-type");
    let r = root.path();
    rtl8156(r, "2-1", 480);
    for (ifname, ty) in [("lo0", 772), ("wwan0", 65534)] {
        let mut f = NetdevFixture::up(ifname, "1000");
        f.net_type = ty;
        fixture_builder::write_usb_netdev(r, &f, "2-1", "2-1:1.0");
    }
    let mut f = NetdevFixture::up("garbage0", "1000");
    f.net_type = 1;
    let dir = fixture_builder::write_usb_netdev(r, &f, "2-1", "2-1:1.0");
    fixture_builder::write_attr(&dir, "type", "ether");
    assert!(adapters(r).is_empty());
}

#[test]
fn empty_class_net_gives_no_adapters() {
    let root = TempRoot::new("net-empty");
    std::fs::create_dir_all(root.path().join("class/net")).unwrap();
    assert!(adapters(root.path()).is_empty());
}

// ---- kernel values -------------------------------------------------------

/// One USB adapter `enp0s20f0u1` on `2-1` written from `f`, read back.
fn read_one(f: NetdevFixture<'_>) -> NetAdapter {
    let root = TempRoot::new("net-val");
    let r = root.path();
    rtl8156(r, "2-1", 5000);
    fixture_builder::write_usb_netdev(r, &f, "2-1", "2-1:1.0");
    let mut list = adapters(r);
    assert_eq!(list.len(), 1);
    list.remove(0)
}

#[test]
fn speed_minus_one_zero_garbage_or_missing_is_none() {
    for speed in [Some("-1"), Some("0"), Some("garbage"), None] {
        let mut f = NetdevFixture::up("enp0s20f0u1", "1000");
        f.speed = speed;
        assert_eq!(read_one(f).speed_mbps, None, "{speed:?}");
    }
}

#[test]
fn duplex_unknown_or_missing_is_none() {
    for (raw, want) in [
        (Some("unknown"), None),
        (None, None),
        (Some("half"), Some("half")),
    ] {
        let mut f = NetdevFixture::up("enp0s20f0u1", "100");
        f.duplex = raw;
        assert_eq!(read_one(f).duplex.as_deref(), want, "{raw:?}");
    }
}

#[test]
fn duplex_without_a_link_is_none() {
    // r8152 with no cable: speed -1 but duplex "half".
    let mut f = NetdevFixture::up("enp0s20f0u1", "1000");
    f.speed = Some("-1");
    f.duplex = Some("half");
    f.carrier = Some("0");
    assert_eq!(read_one(f).duplex, None);
}

#[test]
fn carrier_missing_is_none_and_zero_is_false() {
    let mut f = NetdevFixture::up("enp0s20f0u1", "1000");
    f.carrier = None;
    assert_eq!(read_one(f).carrier, None);
    let mut f = NetdevFixture::up("enp0s20f0u1", "1000");
    f.carrier = Some("0");
    assert_eq!(read_one(f).carrier, Some(false));
}

#[test]
fn operstate_unknown_is_none() {
    for (raw, want) in [
        (Some("unknown"), None),
        (Some("lowerlayerdown"), Some("lowerlayerdown")),
        (Some("down"), Some("down")),
    ] {
        let mut f = NetdevFixture::up("enp0s20f0u1", "1000");
        f.operstate = raw;
        assert_eq!(read_one(f).operstate.as_deref(), want, "{raw:?}");
    }
}

#[test]
fn counters_saturate_and_a_missing_statistics_dir_gives_none() {
    let mut f = NetdevFixture::up("enp0s20f0u1", "1000");
    f.rx_errors = Some("4294967296");
    f.tx_errors = Some("12");
    let a = read_one(f);
    assert_eq!(a.rx_errors, Some(u32::MAX));
    assert_eq!(a.tx_errors, Some(12));

    let mut f = NetdevFixture::up("enp0s20f0u1", "1000");
    f.rx_errors = None;
    f.tx_errors = None;
    let a = read_one(f);
    assert_eq!((a.rx_errors, a.tx_errors), (None, None));
}

#[test]
fn link_down_publishes_no_verdict() {
    let root = TempRoot::new("net-down");
    let r = root.path();
    rtl8156(r, "2-1", 480);
    let f = NetdevFixture {
        ifname: "enp0s20f0u1",
        net_type: 1,
        speed: Some("-1"),
        duplex: Some("unknown"),
        carrier: Some("0"),
        operstate: Some("down"),
        rx_errors: Some("0"),
        tx_errors: Some("0"),
    };
    fixture_builder::write_usb_netdev(r, &f, "2-1", "2-1:1.0");
    let mgr = refreshed(r);
    let s = summary(&mgr, "usb:2-1");
    assert!(s.network.is_some());
    assert!(s.verdicts().iter().all(|v| v.family != Family::Network));
}

#[test]
fn two_netdevs_on_one_usb_device_pick_carrier_up() {
    let root = TempRoot::new("net-two");
    let r = root.path();
    rtl8156(r, "2-1", 480);
    let mut down = NetdevFixture::up("enp0s20f0u1i1", "2500");
    down.carrier = Some("0");
    fixture_builder::write_usb_netdev(r, &down, "2-1", "2-1:1.0");
    fixture_builder::write_usb_netdev(
        r,
        &NetdevFixture::up("enp0s20f0u1i2", "1000"),
        "2-1",
        "2-1:1.0",
    );
    let mgr = refreshed(r);
    assert_eq!(mgr.snapshot().net_adapters.len(), 2);
    let s = summary(&mgr, "usb:2-1");
    assert_eq!(
        s.network.as_ref().map(|n| n.ifname.as_str()),
        Some("enp0s20f0u1i2")
    );
}

// ---- ethtool probe gate (NET-02) ----------------------------------------

/// A fixture root never runs the host probe, even when its interface is
/// named after a real host NIC: both maxima stay `None`, so fixture and
/// golden output is identical with and without the `ethtool` feature.
#[cfg(feature = "ethtool")]
#[test]
fn fixture_roots_never_probe_the_host() {
    let host_if = std::fs::read_dir("/sys/class/net")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| n != "lo")
        .unwrap_or_else(|| "eth0".into());
    let root = TempRoot::new("net-ethtool-gate");
    let r = root.path();
    rtl8156(r, "2-1", 5000);
    fixture_builder::write_usb_netdev(r, &NetdevFixture::up(&host_if, "1000"), "2-1", "2-1:1.0");

    let list = adapters(r);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].adapter_max_mbps, None);
    assert_eq!(list[0].advertised_max_mbps, None);
    let mgr = refreshed(r);
    assert_eq!(summary(&mgr, "usb:2-1").network.as_ref(), Some(&list[0]));
}
