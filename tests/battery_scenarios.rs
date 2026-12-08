//! Integration tests: the system battery and external supplies under
//! `class/power_supply` (CHG-01), from a sysfs fixture to the Type-C port
//! summary and the Devices6 `battery` section.

#![cfg(feature = "sysfs")]

mod fixture_builder;
use fixture_builder::*;

use std::path::Path;

use usbeehive::battery::{BatteryState, BatteryStatus, ChargeType};
use usbeehive::summary::Category;
use usbeehive::{DeviceManager, Sysfs};

/// An empty Type-C `port0`, the summary that carries `battery`.
fn write_port0(root: &Path) {
    write_typec_port(
        root,
        "port0",
        &[
            ("data_role", "[host] device"),
            ("power_role", "[source] sink"),
            ("port_type", "dual"),
            ("orientation", "unknown"),
        ],
    );
}

/// A laptop on AC at its 80 % charge limit: `BAT0` plus `AC`.
fn write_laptop_at_limit(root: &Path) {
    write_port0(root);
    write_power_supply(
        root,
        "BAT0",
        &[
            ("type", "Battery"),
            ("scope", "System"),
            ("status", "Not charging"),
            ("capacity", "80"),
            ("charge_control_end_threshold", "80"),
            ("charge_types", "Fast [Standard] Long_Life"),
        ],
    );
    write_power_supply(root, "AC", &[("type", "Mains"), ("online", "1")]);
}

/// The `battery` of the `typec_port` summary after a refresh of `root`.
fn port_battery(root: &Path) -> Option<BatteryState> {
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root));
    mgr.refresh();
    let port = mgr
        .devices()
        .iter()
        .find(|s| s.category == Category::TypeCPort)
        .expect("typec_port summary");
    port.battery.clone()
}

#[test]
fn laptop_battery_reaches_the_port_summary() {
    let root = TempRoot::new("bat-limit");
    write_laptop_at_limit(root.path());
    let b = port_battery(root.path()).expect("battery");
    assert_eq!(b.name, "BAT0");
    assert_eq!(b.status, BatteryStatus::NotCharging);
    assert_eq!(b.capacity_pct, Some(80));
    assert_eq!(b.charge_end_threshold_pct, Some(80));
    assert_eq!(b.charge_type, Some(ChargeType::Standard));
    assert_eq!(b.charge_behaviour, None);
    assert_eq!(b.ac_online, Some(true));
}

#[test]
fn no_power_supply_directory_means_no_battery() {
    let root = TempRoot::new("bat-none");
    write_port0(root.path());
    assert_eq!(port_battery(root.path()), None);
}

#[test]
fn usb_device_summaries_never_carry_the_battery() {
    let root = TempRoot::new("bat-usb");
    write_laptop_at_limit(root.path());
    UsbDeviceFixture {
        bus_port: "1-1",
        vendor: 0x046d,
        product: 0xc52b,
        product_name: "USB Receiver",
        manufacturer: "Logitech",
        serial: "",
        speed_mbps: 12,
        max_power_ma: 98,
        version: "2.00",
        device_class: 0,
        bus_num: 1,
        dev_num: 2,
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0x03,
            sub_class: 1,
            protocol: 2,
            driver: "usbhid",
        }],
    }
    .write(root.path());
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root.path()));
    mgr.refresh();
    let usb: Vec<_> = mgr
        .devices()
        .iter()
        .filter(|s| s.category != Category::TypeCPort)
        .collect();
    assert!(!usb.is_empty(), "the USB device has a summary");
    assert!(usb.iter().all(|s| s.battery.is_none()));
}

#[cfg(feature = "dbus")]
mod devices6 {
    use super::*;

    use std::collections::HashMap;

    use usbeehive::dbus::v6::Entry;
    use usbeehive::dbus::State;
    use zbus::zvariant::OwnedValue;

    fn port_entry(root: &Path) -> Entry {
        let mut state = State::new(DeviceManager::with_sysfs(Sysfs::with_root(root)));
        state.refresh();
        usbeehive::dbus::v6::entries(&state)
            .into_iter()
            .find(|e| e.category == "typec_port")
            .expect("typec_port entry")
    }

    fn battery_section(e: &Entry) -> Option<HashMap<String, OwnedValue>> {
        e.sections
            .get("battery")
            .map(|v| HashMap::try_from(v.try_clone().unwrap()).unwrap())
    }

    fn string(v: &OwnedValue) -> String {
        String::try_from(v.try_clone().unwrap()).unwrap()
    }

    fn uint(v: &OwnedValue) -> u32 {
        u32::try_from(v.try_clone().unwrap()).unwrap()
    }

    fn boolean(v: &OwnedValue) -> bool {
        bool::try_from(v.try_clone().unwrap()).unwrap()
    }

    #[test]
    fn port_entry_publishes_the_battery_section() {
        let root = TempRoot::new("bat-dbus6");
        write_laptop_at_limit(root.path());
        let b = battery_section(&port_entry(root.path())).expect("battery section");
        assert_eq!(string(&b["name"]), "BAT0");
        assert_eq!(string(&b["status"]), "not_charging");
        assert_eq!(uint(&b["capacity_pct"]), 80);
        assert_eq!(uint(&b["charge_end_threshold_pct"]), 80);
        assert_eq!(string(&b["charge_type"]), "standard");
        assert!(boolean(&b["ac_online"]));
        assert!(!b.contains_key("charge_behaviour"));
    }

    #[test]
    fn no_battery_means_no_section() {
        let root = TempRoot::new("bat-dbus6-none");
        write_port0(root.path());
        assert!(battery_section(&port_entry(root.path())).is_none());
    }

    #[test]
    fn features_list_battery_after_kernel() {
        let f = usbeehive::dbus::v6::FEATURES;
        let kernel = f.iter().position(|&n| n == "kernel").unwrap();
        assert_eq!(f[kernel + 1], "battery");
    }
}
