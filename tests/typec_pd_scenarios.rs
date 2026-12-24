//! Integration tests: hand-crafted Type-C / USB-PD scenarios.

#![cfg(feature = "sysfs")]

mod fixture_builder;
use fixture_builder::*;

use std::path::Path;

use usbeehive::datalink::DataLinkCode;
use usbeehive::diagnostic::Bottleneck;
use usbeehive::pd::{CableCurrent, CableSpeed};
use usbeehive::summary::{PowerRole, Status};
use usbeehive::{DeviceManager, Sysfs};

#[test]
fn empty_typec_port_renders_disconnected() {
    let root = TempRoot::new("tc-empty");
    write_typec_port(
        root.path(),
        "port0",
        &[
            ("data_role", "[host] device"),
            ("power_role", "[source] sink"),
            ("port_type", "dual"),
            ("orientation", "unknown"),
        ],
    );

    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root.path()));
    mgr.refresh();

    let snap = mgr.snapshot();
    assert_eq!(snap.typec_ports.len(), 1);
    assert!(snap.typec_ports[0].partner.is_none());
    assert!(snap.typec_ports[0].cable.is_none());
    assert_eq!(snap.summaries.len(), 1);
    assert_eq!(snap.summaries[0].status, Status::Empty);
    assert_eq!(snap.summaries[0].subtitle, "Nothing connected");
}

#[test]
fn typec_charging_with_pps_charger_and_5a_active_cable() {
    let root = TempRoot::new("tc-charging");

    write_typec_port(
        root.path(),
        "port0",
        &[
            ("data_role", "host [device]"),
            ("power_role", "source [sink]"),
            ("port_type", "dual"),
            ("orientation", "normal"),
            ("usb_power_delivery_revision", "3.1"),
            ("power_operation_mode", "USB_POWER_DELIVERY"),
        ],
    );

    // Partner: peripheral, Apple VID
    write_typec_partner(
        root.path(),
        "port0",
        "device",
        &[
            // ID Header: peripheral (UFP=2), Apple VID 0x05AC
            ("id_header", (2u32 << 27) | 0x05AC),
            ("cert_stat", 0),
            ("product", 0x12A8_0001),
        ],
    );

    // Cable: active, Gen2, 5A, 50V, no EPR bit (100W max: without EPR the
    // cable cannot go above the 20V SPR ceiling)
    let id_hdr = (4u32 << 27) | 0x05AC; // ActiveCable, Apple
    let cable_vdo = 2u32 | (2 << 5) | (3 << 9); // Gen2, 5A, 50V
    write_typec_cable(
        root.path(),
        "port0",
        "active",
        "type-c",
        &[
            ("id_header", id_hdr),
            ("cert_stat", 0),
            ("product", 0),
            ("product_type_vdo1", cable_vdo),
        ],
    );

    // PD port: 100W charger advertising 5V/9V/15V/20V + PPS profile
    write_pd_port(
        root.path(),
        "pd0",
        0,
        &[
            PdoFixture {
                voltage_mv: 5000,
                current_ma: 3000,
                power_mw: 15_000,
                kind: "fixed_supply",
                min_voltage_mv: 0,
                max_voltage_mv: 0,
            },
            PdoFixture {
                voltage_mv: 9000,
                current_ma: 3000,
                power_mw: 27_000,
                kind: "fixed_supply",
                min_voltage_mv: 0,
                max_voltage_mv: 0,
            },
            PdoFixture {
                voltage_mv: 15_000,
                current_ma: 3000,
                power_mw: 45_000,
                kind: "fixed_supply",
                min_voltage_mv: 0,
                max_voltage_mv: 0,
            },
            PdoFixture {
                voltage_mv: 20_000,
                current_ma: 5000,
                power_mw: 100_000,
                kind: "fixed_supply",
                min_voltage_mv: 0,
                max_voltage_mv: 0,
            },
            PdoFixture {
                voltage_mv: 0,
                current_ma: 5000,
                power_mw: 0,
                kind: "programmable_supply (pps)",
                min_voltage_mv: 3300,
                max_voltage_mv: 21_000,
            },
        ],
    );
    // No `pps_power_limited`: the APDO reads 21 V x 5 A = 105 W, yet the
    // charger is rated at its 100 W fixed PDO, so the 100 W cable is no
    // bottleneck (CR-01).
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root.path()));
    mgr.refresh();

    let snap = mgr.snapshot();
    assert_eq!(snap.typec_ports.len(), 1);
    assert_eq!(snap.pd_ports.len(), 1);
    assert_eq!(snap.summaries.len(), 1);

    // The fixture's Product VDO 0x12A8_0001 distinguishes the PID (bits
    // 31:16) from bcdDevice (bits 15:0) on purpose.
    let partner_id = snap.typec_ports[0]
        .partner
        .as_ref()
        .and_then(|p| p.identity.as_ref())
        .expect("partner identity");
    assert_eq!(partner_id.product_id, 0x12A8);
    assert_eq!(partner_id.vdos[2] & 0xFFFF, 0x0001);

    let s = &snap.summaries[0];
    assert_eq!(s.status, Status::Charging);
    assert!(s.subtitle.contains("Apple"));
    let cable = s.cable.as_ref().unwrap();
    assert_eq!(cable.speed, Some(CableSpeed::Usb32Gen2));
    assert_eq!(cable.current_rating, Some(CableCurrent::FiveAmp));
    assert_eq!(cable.max_watts, 100);
    assert!(cable.is_active);

    // 100W charger + 100W cable = no bottleneck
    let diag = s.charging_diag.as_ref().unwrap();
    assert_eq!(diag.bottleneck, Bottleneck::Fine);

    // PPS profile decoded
    let pd = s.power_delivery.as_ref().unwrap();
    let pps = pd
        .source_capabilities
        .iter()
        .find(|p| matches!(p.r#type, usbeehive::power::PdoType::Pps))
        .expect("PPS PDO present");
    assert_eq!(pps.voltage_mv, 3300);
    assert_eq!(pps.max_voltage_mv, 21_000);
    assert_eq!(pps.voltage_label(), "3.3-21.0V");
    assert_eq!(pps.power_mw, 105_000, "PPS rated at 21 V x 5 A");
    assert_eq!(pd.max_source_power_mw, 100_000, "charger rated at 100 W");
    assert!(s
        .properties
        .iter()
        .any(|(k, v)| k == "charger_max" && v == "100W"));
    assert_eq!(s.charging.as_ref().unwrap().bottleneck, Bottleneck::Fine);

    // 4 fixed PDOs come back with the advertised wattage rounded to the watt
    let fixed: Vec<_> = pd
        .source_capabilities
        .iter()
        .filter(|p| matches!(p.r#type, usbeehive::power::PdoType::FixedSupply))
        .collect();
    assert_eq!(fixed.len(), 4);
    assert_eq!(fixed.iter().map(|p| p.power_mw).max(), Some(100_000));
}

/// CR-01: a 60 W charger (fixed 5/9/15/20 V at 3 A) whose 3.3-21 V × 3 A
/// APDO leaves `pps_power_limited` at 0, through a 3 A passive e-marked
/// cable. The APDO reads 63 W, but the charger is a 60 W charger and a 3 A
/// cable carries all of it: no `CableLimit`, on Devices5 or elsewhere.
#[test]
fn unlimited_pps_apdo_does_not_make_a_3a_cable_the_limit() {
    let root = TempRoot::new("tc-60w-pps");
    let r = root.path();
    write_typec_port(
        r,
        "port0",
        &[
            ("data_role", "host [device]"),
            ("power_role", "source [sink]"),
            ("port_type", "dual"),
            ("orientation", "normal"),
            ("usb_power_delivery_revision", "3.0"),
            ("power_operation_mode", "usb_power_delivery"),
        ],
    );
    write_typec_partner(
        r,
        "port0",
        "device",
        &[("id_header", 0), ("cert_stat", 0), ("product", 0)],
    );
    // Passive e-marked cable: Gen2, 3 A, 20 V (60 W).
    write_typec_cable(
        r,
        "port0",
        "passive",
        "type-c",
        &[
            ("id_header", (3u32 << 27) | 0x05AC),
            ("cert_stat", 0),
            ("product", 0),
            ("product_type_vdo1", 2u32 | (1 << 5)),
        ],
    );
    let fixed = |voltage_mv| PdoFixture {
        voltage_mv,
        current_ma: 3000,
        power_mw: 0,
        kind: "fixed_supply",
        min_voltage_mv: 0,
        max_voltage_mv: 0,
    };
    write_pd_port(
        r,
        "pd0",
        0,
        &[
            fixed(5000),
            fixed(9000),
            fixed(15_000),
            fixed(20_000),
            PdoFixture {
                voltage_mv: 0,
                current_ma: 3000,
                power_mw: 0,
                kind: "programmable_supply",
                min_voltage_mv: 3300,
                max_voltage_mv: 21_000,
            },
        ],
    );

    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    mgr.refresh();
    let s = &mgr.snapshot().summaries[0];
    assert_eq!(s.cable.as_ref().unwrap().max_watts, 60);
    let pd = s.power_delivery.as_ref().unwrap();
    assert_eq!(pd.source_capabilities[4].power_mw, 63_000);
    assert_eq!(pd.max_source_power_mw, 60_000);

    let legacy = s.charging_diag.as_ref().unwrap();
    assert_eq!(legacy.bottleneck, Bottleneck::Fine, "{legacy:?}");
    assert!(!legacy.is_warning);
    assert_eq!(legacy.summary, "Charging at up to 60W");
    let charging = s.charging.as_ref().unwrap();
    assert_eq!(charging.bottleneck, Bottleneck::Fine, "{charging:?}");
    assert!(!charging.is_warning);
}

#[test]
fn cable_bottleneck_flags_warning() {
    let root = TempRoot::new("tc-cable-limit");
    write_typec_port(
        root.path(),
        "port0",
        &[
            ("data_role", "host [device]"),
            ("power_role", "[source] sink"),
        ],
    );
    write_typec_partner(root.path(), "port0", "device", &[]);

    // Passive cable rated 60W (3A, 20V) — counterpart for a 100W charger.
    let cable_vdo = 1u32 | (1 << 5); // Gen1, 3A, 20V (default)
    write_typec_cable(
        root.path(),
        "port0",
        "passive",
        "type-c",
        &[
            ("id_header", (3u32 << 27) | 0x0BDA), // PassiveCable, Realtek
            ("cert_stat", 0),
            ("product", 0),
            ("product_type_vdo1", cable_vdo),
        ],
    );

    write_pd_port(
        root.path(),
        "pd0",
        0,
        &[PdoFixture {
            voltage_mv: 20_000,
            current_ma: 5000,
            power_mw: 100_000,
            kind: "fixed_supply",
            min_voltage_mv: 0,
            max_voltage_mv: 0,
        }],
    );

    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root.path()));
    mgr.refresh();

    let s = &mgr.snapshot().summaries[0];
    let diag = s.charging_diag.as_ref().unwrap();
    assert_eq!(diag.bottleneck, Bottleneck::CableLimit);
    assert!(diag.is_warning);
    assert!(diag.detail.contains("60W"));
    assert!(diag.detail.contains("100W"));
}

/// A one-port laptop whose kernel publishes only the port's own PD node (its
/// 5 V 3 A source capability, no partner link, no parent attribute). That
/// node says what the laptop offers, so it is never the partner's charger.
#[test]
fn a_ports_own_pd_node_is_not_its_partners_charger() {
    let root = TempRoot::new("tc-own-pd");
    let r = root.path();
    write_typec_port(
        r,
        "port0",
        &[
            ("data_role", "[host] device"),
            ("power_role", "[source] sink"),
            ("port_type", "dual"),
        ],
    );
    write_pd_port(
        r,
        "pd0",
        -1,
        &[PdoFixture {
            voltage_mv: 5000,
            current_ma: 3000,
            power_mw: 15_000,
            kind: "fixed_supply",
            min_voltage_mv: 0,
            max_voltage_mv: 0,
        }],
    );

    // Nothing plugged in: an empty port without charger profiles.
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    mgr.refresh();
    let empty = &mgr.snapshot().summaries[0];
    assert_eq!(empty.power_delivery, None);
    assert_eq!(empty.status, Status::Empty);
    assert_eq!(empty.subtitle, "Nothing connected");

    // A USB stick without PD: a device the laptop powers, no charger.
    write_typec_partner(r, "port0", "device", &[]);
    link_partner_usb(r, "port0", "2-1");
    UsbDeviceFixture {
        bus_port: "2-1",
        vendor: 0x0781,
        product: 0x5581,
        product_name: "Ultra",
        manufacturer: "SanDisk",
        serial: "",
        speed_mbps: 5000,
        max_power_ma: 896,
        version: " 3.20",
        device_class: 0x00,
        bus_num: 2,
        dev_num: 2,
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0x08,
            sub_class: 0x06,
            protocol: 0x50,
            driver: "usb-storage",
        }],
    }
    .write(r);
    mgr.refresh();
    let port = mgr
        .snapshot()
        .summaries
        .iter()
        .find(|s| s.typec_port.is_some())
        .unwrap();
    assert_eq!(port.power_delivery, None);
    assert_ne!(port.status, Status::Charging);
    assert_ne!(port.power.power_role, PowerRole::Sink);
    assert!(!port.properties.iter().any(|(k, _)| k == "charger_max"));
}

#[test]
fn pd_port_without_typec_partner_yields_no_summary_match() {
    // PD-only without any Type-C port → no summary (we need a port to bind to).
    let root = TempRoot::new("tc-pd-orphan");
    write_pd_port(
        root.path(),
        "pd0",
        -1,
        &[PdoFixture {
            voltage_mv: 5000,
            current_ma: 3000,
            power_mw: 15_000,
            kind: "fixed_supply",
            min_voltage_mv: 0,
            max_voltage_mv: 0,
        }],
    );

    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root.path()));
    mgr.refresh();
    assert_eq!(mgr.snapshot().pd_ports.len(), 1);
    assert!(mgr.snapshot().summaries.is_empty());
}

#[test]
fn json_roundtrip_for_typec_port() {
    // Make sure the captured types serialize cleanly under serde_json.
    // (We dev-depend on serde_json via the test harness.)
    let root = TempRoot::new("tc-json");
    write_typec_port(root.path(), "port0", &[("data_role", "host [device]")]);
    write_typec_partner(
        root.path(),
        "port0",
        "device",
        &[("id_header", (2u32 << 27) | 0x05AC)],
    );

    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root.path()));
    mgr.refresh();

    let json = serde_json::to_string(&mgr.snapshot().summaries[0]).unwrap();
    assert!(json.contains("\"category\":\"TypeCPort\""));
    assert!(json.contains("\"vendor_id\":1452")); // 0x05AC
}

/// BOS of a 10 Gbps (Gen 2x1) hub: USB 2.0 Extension, SuperSpeed and
/// SuperSpeedPlus (copy of `BOS_GEN2X1` in `tests/golden.rs`).
const BOS_GEN2X1: &[u8] = &[
    0x05, 0x0f, 0x2a, 0x00, 0x03, //
    0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, //
    0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x02, 0x0a, 0xff, 0x07, //
    0x14, 0x10, 0x0a, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x11, 0x00, 0x00, //
    0x30, 0x40, 0x0a, 0x00, 0xb0, 0x40, 0x0a, 0x00,
];

/// A hub `bus_port`: a root hub of `bus`, or one half of a dock.
fn write_hub(r: &Path, bus_port: &str, bus: u32, speed_mbps: u32) {
    UsbDeviceFixture {
        bus_port,
        vendor: 0x1D6B,
        product: 0x0002,
        product_name: "Hub",
        manufacturer: "Example",
        serial: "",
        speed_mbps,
        max_power_ma: 0,
        version: " 3.20",
        device_class: 0x09,
        bus_num: bus,
        dev_num: if bus_port.starts_with("usb") { 1 } else { 2 },
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0x09,
            sub_class: 0,
            protocol: 0,
            driver: "hub",
        }],
    }
    .write(r);
}

/// A 10 Gbps dock on `port0` behind a Gen 2 e-marked cable. Its halves are
/// the hubs `1-1` (480 Mbps) and `2-1` (10 Gbps) on companion root ports.
/// `linked` names the halves the kernel links into the partner directory,
/// `enumerated` those present on the bus.
fn dock_on_port0(label: &str, linked: &[&str], enumerated: &[&str]) -> (TempRoot, DeviceManager) {
    let root = TempRoot::new(label);
    let r = root.path();
    write_hub(r, "usb1", 1, 480);
    write_hub(r, "usb2", 2, 10_000);
    let state = |half: &str| {
        if enumerated.contains(&half) {
            "configured"
        } else {
            "not attached"
        }
    };
    let ports =
        [("1-1", "usb1", "1-0:1.0"), ("2-1", "usb2", "2-0:1.0")].map(|(half, hub, iface)| {
            write_hub_port(
                r,
                hub,
                iface,
                &format!("{hub}-port1"),
                state(half),
                "hotplug",
            )
        });
    link_port_peer(&ports[0], &ports[1]);
    link_port_peer(&ports[1], &ports[0]);
    for (half, bus, speed, port) in [("1-1", 1, 480, &ports[0]), ("2-1", 2, 10_000, &ports[1])] {
        if enumerated.contains(&half) {
            write_hub(r, half, bus, speed);
            write_bos(r, half, BOS_GEN2X1);
            link_device_port(r, half, port);
        }
    }

    write_typec_port(r, "port0", &[("data_role", "[host] device")]);
    write_typec_partner(r, "port0", "device", &[]);
    for half in linked {
        link_partner_usb(r, "port0", half);
    }
    // A passive USB 3.2 Gen 2, 5 A e-marker.
    write_typec_cable(
        r,
        "port0",
        "passive",
        "type-c",
        &[
            ("id_header", (3 << 27) | 0x05AC),
            ("cert_stat", 0),
            ("product", 0),
            ("product_type_vdo1", 2 | (2 << 5) | (1 << 13)),
        ],
    );
    write_cable_pd_revision(r, "port0", "3.1");

    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    mgr.refresh();
    (root, mgr)
}

/// The data link of the summary `id`: its code and active rate.
fn data_link(mgr: &DeviceManager, id: &str) -> Option<(DataLinkCode, u32)> {
    let s = mgr.devices().iter().find(|s| s.id() == id);
    let v = s.unwrap_or_else(|| panic!("no {id}")).data_link.as_ref()?;
    Some((v.code, v.ceilings.active))
}

/// The `usb_device` property of `typec:port0`.
fn port_usb_device(mgr: &DeviceManager) -> Option<&str> {
    let port = mgr.devices().iter().find(|s| s.id() == "typec:port0")?;
    let (_, id) = port.properties.iter().find(|(k, _)| k == "usb_device")?;
    Some(id)
}

/// The kernel links both USB halves of a dock into the partner directory.
/// The port is judged by the SuperSpeed one, not by the first name.
#[test]
fn dock_port_is_judged_by_its_superspeed_half() {
    let both = ["1-1", "2-1"];
    let (_root, mgr) = dock_on_port0("tc-dock-both", &both, &both);
    assert_eq!(
        data_link(&mgr, "typec:port0"),
        Some((DataLinkCode::Fine, 10_000))
    );
    assert_eq!(port_usb_device(&mgr), Some("usb:2-1"));
    assert_eq!(
        data_link(&mgr, "usb:2-1"),
        Some((DataLinkCode::Fine, 10_000))
    );
    assert_eq!(data_link(&mgr, "usb:1-1"), None);
}

/// Only the USB 2 half came up, whether or not the kernel still links the
/// other one: the port stays `degraded`.
#[test]
fn dock_without_its_superspeed_half_stays_degraded() {
    for linked in [&["1-1"][..], &["1-1", "2-1"]] {
        let (_root, mgr) = dock_on_port0("tc-dock-usb2", linked, &["1-1"]);
        let degraded = Some((DataLinkCode::Degraded, 480));
        assert_eq!(data_link(&mgr, "typec:port0"), degraded, "{linked:?}");
        assert_eq!(data_link(&mgr, "usb:1-1"), degraded, "{linked:?}");
        assert_eq!(port_usb_device(&mgr), Some("usb:1-1"), "{linked:?}");
    }
}
