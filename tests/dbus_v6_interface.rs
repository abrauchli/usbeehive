//! Integration tests for `org.usbeehive.Devices6`.
//!
//! Like `tests/dbus_interface.rs` (the frozen Devices5 suite), these build
//! the interface against a fixture sysfs root and call its methods directly,
//! without a session bus. The contract is
//! `.planning/specs/DBUS-V6-DESIGN-SPEC.md` (sections 2, 7.1, 8, 11).

#![cfg(feature = "dbus")]

mod fixture_builder;

use fixture_builder::*;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use usbeehive::dbus::v6::{Devices6Error, Entry};
use usbeehive::dbus::{Devices6Iface, State};
use usbeehive::{DeviceManager, Sysfs};
use zbus::object_server::Interface;
use zbus::DBusError;
use zbus::{OwnedVariant, Type};

// --- fixture: a SuperSpeed LAN adapter behind a USB 2.0 hub --------------
// Same shape as the `usb_behind_hub` golden scenario in `tests/golden.rs`.

const HUB_IFACE: &[InterfaceFixture] = &[InterfaceFixture {
    number: 0,
    class: 0x09,
    sub_class: 0,
    protocol: 0,
    driver: "hub",
}];

/// BOS of a "USB 10/100/1000 LAN" adapter that advertises SuperSpeed.
const BOS_LAN_SUPERSPEED: &[u8] = &[
    0x05, 0x0f, 0x16, 0x00, 0x02, //
    0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, //
    0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x02, 0x0a, 0xff, 0x07,
];

fn root_hub(root: &Path, bus: u32, speed_mbps: u32, version: &str, product: u16) {
    let bus_port = format!("usb{bus}");
    UsbDeviceFixture {
        bus_port: &bus_port,
        vendor: 0x1D6B,
        product,
        product_name: "xHCI Host Controller",
        manufacturer: "Linux xhci-hcd",
        serial: "0000:00:14.0",
        speed_mbps,
        max_power_ma: 0,
        version,
        device_class: 0x09,
        bus_num: bus,
        dev_num: 1,
        removable: "unknown",
        interfaces: HUB_IFACE,
    }
    .write(root);
}

fn write_adapter_behind_usb2_hub(r: &Path) {
    root_hub(r, 2, 480, " 2.00", 0x0002);
    root_hub(r, 3, 5000, " 3.10", 0x0003);
    let usb2_port1 = write_hub_port(r, "usb2", "2-0:1.0", "usb2-port1", "configured", "hotplug");
    let usb3_port1 = write_hub_port(
        r,
        "usb3",
        "3-0:1.0",
        "usb3-port1",
        "not attached",
        "hotplug",
    );
    link_port_peer(&usb2_port1, &usb3_port1);
    link_port_peer(&usb3_port1, &usb2_port1);

    UsbDeviceFixture {
        bus_port: "2-1",
        vendor: 0x0BDA,
        product: 0x5411,
        product_name: "4-Port USB 2.0 Hub",
        manufacturer: "Generic",
        serial: "",
        speed_mbps: 480,
        max_power_ma: 0,
        version: " 2.10",
        device_class: 0x09,
        bus_num: 2,
        dev_num: 2,
        removable: "removable",
        interfaces: HUB_IFACE,
    }
    .write(r);
    link_device_port(r, "2-1", &usb2_port1);
    write_maxchild(r, "2-1", 4);
    let hub_port1 = write_hub_port(r, "2-1", "2-1:1.0", "2-1-port1", "configured", "");
    for n in 2..=4 {
        write_hub_port(
            r,
            "2-1",
            "2-1:1.0",
            &format!("2-1-port{n}"),
            "not attached",
            "",
        );
    }

    UsbDeviceFixture {
        bus_port: "2-1.1",
        vendor: 0x0B95,
        product: 0x1790,
        product_name: "AX88179A",
        manufacturer: "ASIX",
        serial: "",
        speed_mbps: 480,
        max_power_ma: 248,
        version: " 3.20",
        device_class: 0xFF,
        bus_num: 2,
        dev_num: 3,
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0xFF,
            sub_class: 0xFF,
            protocol: 0,
            driver: "ax88179_178a",
        }],
    }
    .write(r);
    write_bos(r, "2-1.1", BOS_LAN_SUPERSPEED);
    link_device_port(r, "2-1.1", &hub_port1);
}

/// The adapter-behind-hub fixture plus its netdev: a 1 GbE link up on the
/// AX88179A `2-1.1`, whose USB link the USB 2.0 hub `2-1` holds at 480 Mbps.
fn write_nic_behind_usb2_hub(r: &Path) {
    write_adapter_behind_usb2_hub(r);
    let nic = NetdevFixture {
        tx_errors: Some("3"),
        ..NetdevFixture::up("enp0s20f0u1u1", "1000")
    };
    write_usb_netdev(r, &nic, "2-1.1", "2-1.1:1.0");
}

// --- helpers -------------------------------------------------------------

fn make_state(root: &Path) -> Arc<Mutex<State>> {
    let mgr = DeviceManager::with_sysfs(Sysfs::with_root(root));
    Arc::new(Mutex::new(State::new(mgr)))
}

/// A refreshed Devices6 interface over the adapter-behind-hub fixture.
fn hub_fixture_iface(root: &TempRoot) -> Devices6Iface {
    write_adapter_behind_usb2_hub(root.path());
    let state = make_state(root.path());
    state.lock().unwrap().refresh();
    Devices6Iface { state }
}

/// Unpack an `a{sv}` section value.
fn dict(v: &OwnedVariant) -> HashMap<String, OwnedVariant> {
    HashMap::try_from(v.try_clone().unwrap()).unwrap()
}

fn section(e: &Entry, name: &str) -> HashMap<String, OwnedVariant> {
    dict(
        e.sections
            .get(name)
            .unwrap_or_else(|| panic!("no {name} section")),
    )
}

fn string(v: &OwnedVariant) -> String {
    String::try_from(v.try_clone().unwrap()).unwrap()
}

// --- tests ---------------------------------------------------------------

#[test]
fn entry_signature_is_ssssssa_sv() {
    assert_eq!(<Entry as Type>::SIGNATURE.to_string(), "(ssssssa{sv})");
}

#[test]
fn introspection_matches_spec_section_11() {
    let root = TempRoot::new("dbus6-introspect");
    let iface = Devices6Iface {
        state: make_state(root.path()),
    };
    let mut xml = String::new();
    Interface::introspect_to_writer(&iface, &mut xml, 0);

    // Every element of spec section 11, attribute order as zbus writes it.
    for needle in [
        r#"<interface name="org.usbeehive.Devices6">"#,
        r#"<method name="ListDevices">"#,
        r#"<arg name="entries" type="a(ssssssa{sv})" direction="out"/>"#,
        r#"<method name="GetDevice">"#,
        r#"<arg name="id" type="s" direction="in"/>"#,
        r#"<arg name="entry" type="(ssssssa{sv})" direction="out"/>"#,
        r#"<method name="Refresh">"#,
        r#"<arg name="generation" type="u" direction="out"/>"#,
        r#"<method name="SnapshotJson">"#,
        r#"<arg name="json" type="s" direction="out"/>"#,
        r#"<signal name="VerdictChanged">"#,
        r#"<arg name="family" type="s"/>"#,
        r#"<arg name="change" type="s"/>"#,
        r#"<arg name="verdict" type="a{sv}"/>"#,
        r#"<signal name="DevicesChanged">"#,
        r#"<arg name="generation" type="u"/>"#,
        r#"<arg name="kind" type="s"/>"#,
        r#"<arg name="root_id" type="s"/>"#,
        r#"<arg name="members" type="a(ss)"/>"#,
        r#"<arg name="detail" type="a{sv}"/>"#,
    ] {
        assert!(xml.contains(needle), "missing {needle} in\n{xml}");
    }
    for (prop, ty, emits) in [
        ("Version", "s", "const"),
        ("DeviceCount", "u", "false"),
        ("SchemaVersion", "u", "const"),
        ("Generation", "u", "false"),
        ("Features", "as", "const"),
    ] {
        let element = format!(
            "<property name=\"{prop}\" type=\"{ty}\" access=\"read\">\n    \
             <annotation name=\"org.freedesktop.DBus.Property.EmitsChangedSignal\" value=\"{emits}\"/>\n  \
             </property>"
        );
        assert!(xml.contains(&element), "missing {element} in\n{xml}");
    }

    // Characterization guard: the whole element as shipped.
    assert_eq!(xml, DEVICES6_INTROSPECTION);
}

#[test]
fn list_devices_returns_typed_core_entries_in_snapshot_order() {
    let root = TempRoot::new("dbus6-list");
    let iface = hub_fixture_iface(&root);
    let entries = iface.entries();

    let ids: Vec<&str> = entries.iter().map(|e| e.id.as_str()).collect();
    let expected: Vec<String> = iface
        .state
        .lock()
        .unwrap()
        .manager
        .devices()
        .iter()
        .map(|s| s.id())
        .collect();
    assert_eq!(ids, expected);
    assert_eq!(ids, ["usb:2-1", "usb:2-1.1"]);

    let hub = &entries[0];
    assert_eq!(hub.category, "hub");
    assert_eq!(hub.status, "connected");
    assert_eq!(hub.headline, "4-Port USB 2.0 Hub");
    let identity = section(hub, "identity");
    assert_eq!(string(&identity["device_class"]), "hub");
    assert_eq!(string(&identity["mount"]), "removable");
    assert_eq!(
        u32::try_from(identity["vendor_id"].try_clone().unwrap()).unwrap(),
        0x0BDA
    );
    assert!(!identity.contains_key("serial"), "empty iSerial is absent");

    let adapter = &entries[1];
    assert_eq!(adapter.category, "usb_device");
    assert_eq!(
        string(&section(adapter, "identity")["driver"]),
        "ax88179_178a"
    );
}

#[test]
fn get_device_returns_the_matching_entry() {
    let root = TempRoot::new("dbus6-get");
    let iface = hub_fixture_iface(&root);
    let hub = iface.entry("usb:2-1").expect("usb:2-1 exists");
    assert_eq!(hub, iface.entries()[0]);
}

#[test]
fn get_device_on_an_unknown_id_is_no_such_device() {
    let root = TempRoot::new("dbus6-nosuch");
    let iface = hub_fixture_iface(&root);
    let err = iface.entry("usb:9-9").unwrap_err();
    assert!(matches!(&err, Devices6Error::NoSuchDevice(id) if id == "usb:9-9"));
    assert_eq!(err.name().as_str(), "org.usbeehive.Error.NoSuchDevice");
}

#[test]
fn generation_schema_version_and_device_count() {
    let root = TempRoot::new("dbus6-gen");
    write_adapter_behind_usb2_hub(root.path());
    let state = make_state(root.path());
    let iface = Devices6Iface {
        state: state.clone(),
    };
    assert_eq!(
        iface.current_generation(),
        0,
        "0 before the first enumeration"
    );
    state.lock().unwrap().refresh();
    assert_eq!(iface.current_generation(), 1, "1 after it");
    // Nothing changed on disk: no event, no increment.
    state.lock().unwrap().refresh();
    assert_eq!(iface.current_generation(), 1);

    assert_eq!(usbeehive::dbus::v6::SCHEMA_VERSION, 2);
    let count = state.lock().unwrap().manager.devices().len();
    assert_eq!(iface.entries().len(), count);
}

/// BOS of the same adapter declaring SuperSpeed as its functional floor:
/// at 480 Mbps its data_rate verdict is `degraded` (warning).
const BOS_LAN_SS_FLOOR: &[u8] = &[
    0x05, 0x0f, 0x16, 0x00, 0x02, //
    0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, //
    0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x03, 0x0a, 0xff, 0x07,
];

/// The `verdicts` list of an entry, each element unpacked.
fn verdicts(e: &Entry) -> Vec<HashMap<String, OwnedVariant>> {
    let list = e.sections.get("verdicts").expect("no verdicts section");
    let list: Vec<OwnedVariant> = Vec::try_from(list.try_clone().unwrap()).unwrap();
    list.iter().map(dict).collect()
}

fn verdict_of(e: &Entry, family: &str) -> Option<HashMap<String, OwnedVariant>> {
    verdicts(e)
        .into_iter()
        .find(|v| string(&v["family"]) == family)
}

fn uint(v: &OwnedVariant) -> u32 {
    u32::try_from(v.try_clone().unwrap()).unwrap()
}

fn entry_by_id(iface: &Devices6Iface, id: &str) -> Entry {
    iface.entry(id).unwrap_or_else(|_| panic!("{id} missing"))
}

#[test]
fn adapter_behind_the_hub_publishes_a_below_capability_data_rate_verdict() {
    let root = TempRoot::new("dbus6-verdict");
    let iface = hub_fixture_iface(&root);
    let adapter = entry_by_id(&iface, "usb:2-1.1");
    let v = verdict_of(&adapter, "data_rate").expect("data_rate verdict");
    assert_eq!(string(&v["code"]), "below_capability");
    assert_eq!(string(&v["severity"]), "info");
    // Facts asserted by key: hub facts sit next to these.
    let facts = dict(&v["facts"]);
    assert_eq!(uint(&facts["negotiated_mbps"]), 480);
    assert_eq!(uint(&facts["capable_mbps"]), 5000);
    // The AX88179A's one interface is vendor-specific (0xFF): the slower
    // link costs it throughput, published as a D-Bus bool.
    assert!(boolean(&facts["bandwidth_sensitive"]));
    assert_eq!(uint(&v["since_generation"]), 1);
}

#[test]
fn every_verdict_after_the_first_refresh_carries_since_generation_1() {
    let root = TempRoot::new("dbus6-since1");
    let iface = hub_fixture_iface(&root);
    let entries = iface.entries();
    let mut seen = 0;
    for e in &entries {
        let Some(_) = e.sections.get("verdicts") else {
            continue;
        };
        let list = verdicts(e);
        assert!(
            !list.is_empty(),
            "an empty verdicts section is never published"
        );
        // Family::ALL order: charging, data_rate, ..., hub_power.
        let order = ["charging", "data_rate", "hub_power"];
        let families: Vec<String> = list.iter().map(|v| string(&v["family"])).collect();
        let mut sorted = families.clone();
        sorted.sort_by_key(|f| order.iter().position(|o| o == f));
        assert_eq!(families, sorted);
        for v in &list {
            assert_eq!(uint(&v["since_generation"]), 1);
            seen += 1;
        }
    }
    assert!(seen >= 1);
}

#[test]
fn since_generation_moves_on_update_and_leaves_on_clear() {
    let root = TempRoot::new("dbus6-since");
    write_adapter_behind_usb2_hub(root.path());
    let state = make_state(root.path());
    let iface = Devices6Iface {
        state: state.clone(),
    };
    state.lock().unwrap().refresh();
    assert_eq!(iface.current_generation(), 1);

    // An unchanged refresh keeps both the generation and the since value.
    state.lock().unwrap().refresh();
    let adapter = entry_by_id(&iface, "usb:2-1.1");
    assert_eq!(
        uint(&verdict_of(&adapter, "data_rate").unwrap()["since_generation"]),
        1
    );

    // The adapter now declares a SuperSpeed floor: below_capability becomes
    // degraded, an update at generation 2.
    write_bos(root.path(), "2-1.1", BOS_LAN_SS_FLOOR);
    state.lock().unwrap().refresh();
    assert_eq!(iface.current_generation(), 2);
    let adapter = entry_by_id(&iface, "usb:2-1.1");
    let v = verdict_of(&adapter, "data_rate").unwrap();
    assert_eq!(string(&v["code"]), "degraded");
    assert_eq!(string(&v["severity"]), "warning");
    assert_eq!(uint(&v["since_generation"]), 2);

    // The BOS disappears: the verdict clears at generation 3, leaves
    // `verdict_since`, and its last value (2) moves to `prior_since`.
    std::fs::remove_file(root.path().join("bus/usb/devices/2-1.1/bos_descriptors")).unwrap();
    state.lock().unwrap().refresh();
    assert_eq!(iface.current_generation(), 3);
    let adapter = entry_by_id(&iface, "usb:2-1.1");
    assert!(verdict_of_opt(&adapter, "data_rate").is_none());
    let key = (
        "usb:2-1.1".to_string(),
        usbeehive::verdict::Family::DataRate,
    );
    let guard = state.lock().unwrap();
    assert!(!guard.verdict_since.contains_key(&key));
    assert_eq!(guard.prior_since.get(&key), Some(&2));
}

#[test]
fn plan_v6_over_a_real_refresh_updates_the_verdict_at_the_new_generation() {
    use usbeehive::dbus::emit::{plan_v6, Origin, Signal};

    let root = TempRoot::new("dbus6-plan");
    write_adapter_behind_usb2_hub(root.path());
    let state = make_state(root.path());
    let mut guard = state.lock().unwrap();
    guard.refresh();
    let quiet = guard.refresh();
    assert!(plan_v6(&guard, &quiet, Origin::Hotplug).is_empty());

    write_bos(root.path(), "2-1.1", BOS_LAN_SS_FLOOR);
    let diff = guard.refresh();
    let signals = plan_v6(&guard, &diff, Origin::Timer);
    let verdicts: Vec<_> = signals
        .iter()
        .filter_map(|s| match s {
            Signal::VerdictChanged {
                id,
                family,
                change,
                verdict,
            } => Some((id.as_str(), family.as_str(), change.as_str(), verdict)),
            _ => None,
        })
        .collect();
    assert_eq!(verdicts.len(), 1, "{signals:?}");
    let (id, family, change, verdict) = verdicts[0];
    assert_eq!((id, family, change), ("usb:2-1.1", "data_rate", "updated"));
    assert_eq!(string(&verdict["code"]), "degraded");
    assert_eq!(uint(&verdict["since_generation"]), 2);
    for s in &signals {
        if let Signal::DevicesChanged { generation, .. } = s {
            assert_eq!(*generation, 2);
        }
    }
    // Every DevicesChanged precedes every VerdictChanged.
    let first_verdict = signals
        .iter()
        .position(|s| matches!(s, Signal::VerdictChanged { .. }))
        .unwrap();
    assert!(signals[first_verdict..]
        .iter()
        .all(|s| matches!(s, Signal::VerdictChanged { .. })));
}

fn verdict_of_opt(e: &Entry, family: &str) -> Option<HashMap<String, OwnedVariant>> {
    e.sections.get("verdicts")?;
    verdict_of(e, family)
}

fn boolean(v: &OwnedVariant) -> bool {
    bool::try_from(v.try_clone().unwrap()).unwrap()
}

// --- link and topology sections (03-09) -----------------------------------

#[test]
fn hub_fixture_topology_carries_hub_depth_parent_and_occupancy() {
    let root = TempRoot::new("dbus6-topology");
    let iface = hub_fixture_iface(&root);

    let hub = section(&entry_by_id(&iface, "usb:2-1"), "topology");
    assert_eq!(uint(&hub["hub_depth_raw"]), 0);
    assert_eq!(uint(&hub["hub_depth_external"]), 0);
    assert!(!hub.contains_key("parent_id"), "the parent is a root hub");
    assert_eq!(uint(&hub["hub_ports_total"]), 4);
    assert_eq!(uint(&hub["hub_ports_used"]), 1);
    assert_eq!(string(&hub["port_id"]), "usb2-port1");
    assert_eq!(string(&hub["peer_port_id"]), "usb3-port1");
    assert_eq!(string(&hub["peer_port_state"]), "not_attached");
    assert_eq!(string(&hub["connect_type"]), "hotplug");

    let adapter = section(&entry_by_id(&iface, "usb:2-1.1"), "topology");
    assert_eq!(uint(&adapter["hub_depth_raw"]), 1);
    assert_eq!(uint(&adapter["hub_depth_external"]), 1);
    assert_eq!(string(&adapter["parent_id"]), "usb:2-1");
    assert_eq!(string(&adapter["port_id"]), "2-1-port1");
    // A hub-internal port: the kernel says `unknown`, so no key.
    assert!(!adapter.contains_key("connect_type"));
    assert!(!adapter.contains_key("hub_ports_total"));
    assert!(!adapter.contains_key("typec_port_id"));
}

#[test]
fn hub_fixture_link_section_compares_negotiated_and_capable() {
    let root = TempRoot::new("dbus6-link");
    let iface = hub_fixture_iface(&root);

    let adapter = section(&entry_by_id(&iface, "usb:2-1.1"), "link");
    assert_eq!(uint(&adapter["speed_mbps"]), 480);
    assert_eq!(string(&adapter["usb_version"]), "3.2");
    assert_eq!(uint(&adapter["capable_speed_mbps"]), 5000);
    assert_eq!(uint(&adapter["functional_floor_mbps"]), 480);
    assert!(!boolean(&adapter["bos_suppressed"]));

    let hub = section(&entry_by_id(&iface, "usb:2-1"), "link");
    assert_eq!(uint(&hub["speed_mbps"]), 480);
    assert!(
        !hub.contains_key("capable_speed_mbps"),
        "the hub has no BOS"
    );
    assert!(!boolean(&hub["bos_suppressed"]));
}

#[test]
fn hub_culprit_is_visible_on_devices6() {
    let root = TempRoot::new("dbus6-fix11");
    let iface = hub_fixture_iface(&root);
    let adapter = entry_by_id(&iface, "usb:2-1.1");
    let v = verdict_of(&adapter, "data_rate").expect("data_rate verdict");
    assert_eq!(string(&v["culprit"]), "hub");
    assert_eq!(string(&dict(&v["facts"])["limiting_hub_id"]), "usb:2-1");
}

#[test]
fn no_entry_carries_a_topology_via_key() {
    let root = TempRoot::new("dbus6-novia");
    let iface = hub_fixture_iface(&root);
    for e in iface.entries() {
        if let Some(t) = e.sections.get("topology") {
            assert!(!dict(t).contains_key("via"), "{} has via", e.id);
        }
    }
}

/// Root hub `usb1`, a phone `1-1` enumerated through the partner of
/// `port0`.
fn write_phone_on_typec_port(r: &Path) {
    root_hub(r, 1, 480, " 2.00", 0x0002);
    UsbDeviceFixture {
        bus_port: "1-1",
        vendor: 0x18D1,
        product: 0x4EE1,
        product_name: "Pixel 7",
        manufacturer: "Google",
        serial: "",
        speed_mbps: 480,
        max_power_ma: 500,
        version: " 2.00",
        device_class: 0x00,
        bus_num: 1,
        dev_num: 2,
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0x06,
            sub_class: 0x01,
            protocol: 0x01,
            driver: "",
        }],
    }
    .write(r);
    write_typec_port(
        r,
        "port0",
        &[
            ("data_role", "[host] device"),
            ("power_role", "[source] sink"),
            ("port_type", "dual"),
            ("orientation", "reverse"),
        ],
    );
    write_typec_partner(r, "port0", "device", &[]);
    link_partner_usb(r, "port0", "1-1");
}

#[test]
fn typec_join_publishes_typec_port_id_and_usb_device_id() {
    let root = TempRoot::new("dbus6-join");
    write_phone_on_typec_port(root.path());
    let state = make_state(root.path());
    state.lock().unwrap().refresh();
    let iface = Devices6Iface { state };

    let phone = section(&entry_by_id(&iface, "usb:1-1"), "topology");
    assert_eq!(string(&phone["typec_port_id"]), "typec:port0");
    assert_eq!(uint(&phone["hub_depth_raw"]), 0);

    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(
        string(&section(&port, "topology")["usb_device_id"]),
        "usb:1-1"
    );
    // Both ids resolve to entries.
    assert!(iface.entry("usb:1-1").is_ok());
}

/// A dock with both USB halves up: the port and the SuperSpeed half `2-1`
/// name each other, and the USB 2 half names no port.
#[test]
fn a_docks_port_joins_its_superspeed_half() {
    let root = TempRoot::new("dbus6-dock-join");
    let r = root.path();
    root_hub(r, 1, 480, " 2.00", 0x0002);
    root_hub(r, 2, 10_000, " 3.20", 0x0003);
    write_typec_port(r, "port0", &[("data_role", "[host] device")]);
    write_typec_partner(r, "port0", "device", &[]);
    for (bus_port, bus_num, speed_mbps) in [("1-1", 1, 480), ("2-1", 2, 10_000)] {
        UsbDeviceFixture {
            bus_port,
            vendor: 0x2109,
            product: 0x0822,
            product_name: "USB-C Dock",
            manufacturer: "VIA Labs, Inc.",
            serial: "",
            speed_mbps,
            max_power_ma: 0,
            version: " 3.20",
            device_class: 0x09,
            bus_num,
            dev_num: 2,
            removable: "removable",
            interfaces: HUB_IFACE,
        }
        .write(r);
        link_partner_usb(r, "port0", bus_port);
    }
    let state = make_state(r);
    state.lock().unwrap().refresh();
    let iface = Devices6Iface { state };

    let topology = |id: &str| section(&entry_by_id(&iface, id), "topology");
    assert_eq!(string(&topology("typec:port0")["usb_device_id"]), "usb:2-1");
    assert_eq!(string(&topology("usb:2-1")["typec_port_id"]), "typec:port0");
    assert!(!topology("usb:1-1").contains_key("typec_port_id"));
}

/// The Devices6 introspection element as shipped (characterization guard).
const DEVICES6_INTROSPECTION: &str = r#"<interface name="org.usbeehive.Devices6">
  <!--
   One entry per summary in the latest snapshot, in snapshot order.
   -->
  <method name="ListDevices">
    <arg name="entries" type="a(ssssssa{sv})" direction="out"/>
  </method>
  <!--
   The entry with this `id`; `org.usbeehive.Error.NoSuchDevice` when
   the snapshot holds none.
   -->
  <method name="GetDevice">
    <arg name="id" type="s" direction="in"/>
    <arg name="entry" type="(ssssssa{sv})" direction="out"/>
  </method>
  <!--
   Force a re-enumeration. Returns the `Generation` after it.
   -->
  <method name="Refresh">
    <arg name="generation" type="u" direction="out"/>
  </method>
  <!--
   The library's serialized model of every entry as JSON (snake_case
   keys), which is not the shape of the CLI's JSON output. Diagnostic
   convenience, not part of the Devices6 contract.
   -->
  <method name="SnapshotJson">
    <arg name="json" type="s" direction="out"/>
  </method>
  <!--
   A verdict of one family was raised, updated or cleared on entry `id`.
   -->
  <signal name="VerdictChanged">
    <arg name="id" type="s"/>
    <arg name="family" type="s"/>
    <arg name="change" type="s"/>
    <arg name="verdict" type="a{sv}"/>
  </signal>
  <!--
   A group of entries was added, removed or changed.
   -->
  <signal name="DevicesChanged">
    <arg name="generation" type="u"/>
    <arg name="kind" type="s"/>
    <arg name="root_id" type="s"/>
    <arg name="members" type="a(ss)"/>
    <arg name="detail" type="a{sv}"/>
  </signal>
  <!--
   Number of entries in the latest snapshot.
   -->
  <property name="DeviceCount" type="u" access="read">
    <annotation name="org.freedesktop.DBus.Property.EmitsChangedSignal" value="false"/>
  </property>
  <!--
   Section and capability names this daemon populates.
   -->
  <property name="Features" type="as" access="read">
    <annotation name="org.freedesktop.DBus.Property.EmitsChangedSignal" value="const"/>
  </property>
  <!--
   Snapshot counter: `0` before the first enumeration, `1` after it,
   then one more for every refresh that emits a Devices6 signal.
   -->
  <property name="Generation" type="u" access="read">
    <annotation name="org.freedesktop.DBus.Property.EmitsChangedSignal" value="false"/>
  </property>
  <!--
   Additive-revision counter of this interface.
   -->
  <property name="SchemaVersion" type="u" access="read">
    <annotation name="org.freedesktop.DBus.Property.EmitsChangedSignal" value="const"/>
  </property>
  <!--
   Crate version, e.g. `"0.13.0"`.
   -->
  <property name="Version" type="s" access="read">
    <annotation name="org.freedesktop.DBus.Property.EmitsChangedSignal" value="const"/>
  </property>
</interface>
"#;

// --- power and typec sections (03-09) -------------------------------------

/// Apple's USB-IF vendor ID.
const APPLE_VID: u32 = 0x05AC;
/// ID header product type (bits 29..27): passive cable.
const PASSIVE_CABLE: u32 = 3 << 27;

fn fixed_pdo(voltage_mv: u32, current_ma: u32) -> PdoFixture {
    PdoFixture {
        voltage_mv,
        current_ma,
        power_mw: voltage_mv * current_ma / 1000,
        kind: "fixed_supply",
        min_voltage_mv: 0,
        max_voltage_mv: 0,
    }
}

/// The golden `epr_charger_epr_cable` setup (a 140 W EPR charger on the
/// sink port0 of a laptop, through a 240 W EPR cable), with the UCSI
/// supply online at a 28 V / 5 A operating point so one PDO is active. Its
/// Cable VDO keeps the reserved latency 0 the golden no longer carries.
fn write_epr_charger_epr_cable(r: &Path) {
    let controller = "USBC000:00";
    write_typec_port_under_ucsi(
        r,
        controller,
        "port0",
        &[
            ("data_role", "host [device]"),
            ("power_role", "source [sink]"),
            ("port_type", "dual"),
            ("orientation", "normal"),
            ("usb_power_delivery_revision", "3.1"),
            ("power_operation_mode", "usb_power_delivery"),
        ],
    );
    write_typec_partner(r, "port0", "device", &[]);
    write_ucsi_source_psy(
        r,
        controller,
        1,
        &[
            ("online", "1"),
            ("voltage_now", "28000000"),
            ("current_now", "5000000"),
        ],
    );
    write_pd_port(
        r,
        "pd0",
        0,
        &[
            fixed_pdo(5000, 3000),
            fixed_pdo(9000, 3000),
            fixed_pdo(15_000, 3000),
            fixed_pdo(20_000, 5000),
            fixed_pdo(28_000, 5000),
        ],
    );
    write_cable(
        r,
        PASSIVE_CABLE | APPLE_VID,
        2 | (2 << 5) | (3 << 9) | (1 << 17),
        "3.1",
    );
}

/// `port0-cable`: passive, Type-C plug, the given ID header and Cable VDO,
/// zero cert stat and product, and the cable's PD revision.
fn write_cable(r: &Path, id_header: u32, vdo: u32, rev: &str) {
    write_typec_cable(
        r,
        "port0",
        "passive",
        "type-c",
        &[
            ("id_header", id_header),
            ("cert_stat", 0),
            ("product", 0),
            ("product_type_vdo1", vdo),
        ],
    );
    write_cable_pd_revision(r, "port0", rev);
}

fn iface_over(root: &TempRoot, write: fn(&Path)) -> Devices6Iface {
    write(root.path());
    let state = make_state(root.path());
    state.lock().unwrap().refresh();
    Devices6Iface { state }
}

fn dict_items(v: &OwnedVariant) -> Vec<HashMap<String, OwnedVariant>> {
    let list: Vec<OwnedVariant> = Vec::try_from(v.try_clone().unwrap()).unwrap();
    list.iter().map(dict).collect()
}

#[test]
fn epr_charger_power_section_carries_the_contract_and_pdos() {
    let root = TempRoot::new("dbus6-power");
    let iface = iface_over(&root, write_epr_charger_epr_cable);
    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(port.status, "charging");

    let power = section(&port, "power");
    assert_eq!(string(&power["role"]), "sink");
    assert_eq!(uint(&power["contract_mw"]), 140_000);
    assert_eq!(uint(&power["contract_mv"]), 28_000);
    assert_eq!(uint(&power["requested_ma"]), 5000);
    assert_eq!(uint(&power["requested_mw"]), 140_000);
    assert_eq!(uint(&power["charger_max_mw"]), 140_000);
    assert!(!power.contains_key("sourcing_mw"));

    let pdos = dict_items(&power["pdos"]);
    assert_eq!(pdos.len(), 5);
    let indices: Vec<u32> = pdos.iter().map(|p| uint(&p["index"])).collect();
    assert_eq!(indices, [1, 2, 3, 4, 5], "kernel order, 1-based");
    let active: Vec<u32> = pdos
        .iter()
        .filter(|p| boolean(&p["active"]))
        .map(|p| uint(&p["index"]))
        .collect();
    assert_eq!(active, [5], "exactly the 28 V PDO is active");
    for p in &pdos {
        assert_eq!(string(&p["kind"]), "fixed");
        assert!(!p.contains_key("max_voltage_mv"), "fixed supply");
    }
    assert_eq!(uint(&pdos[4]["voltage_mv"]), 28_000);
    assert_eq!(uint(&pdos[4]["current_ma"]), 5000);
    assert_eq!(uint(&pdos[4]["power_mw"]), 140_000);
}

#[test]
fn epr_charger_typec_section_is_tokens_and_known_false_flags() {
    let root = TempRoot::new("dbus6-typec");
    let iface = iface_over(&root, write_epr_charger_epr_cable);
    let typec = section(&entry_by_id(&iface, "typec:port0"), "typec");
    assert_eq!(uint(&typec["port_number"]), 0);
    assert_eq!(string(&typec["data_role"]), "device");
    assert_eq!(string(&typec["power_role"]), "sink");
    assert_eq!(string(&typec["port_type"]), "dual_role");
    assert_eq!(string(&typec["power_op_mode"]), "usb_power_delivery");
    assert_eq!(string(&typec["orientation"]), "normal");
    assert_eq!(string(&typec["pd_revision"]), "3.1");
    for flag in [
        "dp_active",
        "dp_advertised",
        "tb_active",
        "tb_advertised",
        "usb4_active",
    ] {
        assert!(!boolean(&typec[flag]), "{flag} is a known false");
    }
    assert!(
        !typec.contains_key("altmodes"),
        "the charger advertises none"
    );
}

#[test]
fn empty_port_has_no_power_section_and_no_altmodes() {
    let root = TempRoot::new("dbus6-empty-port");
    let iface = iface_over(&root, |r| {
        write_typec_port(
            r,
            "port0",
            &[
                ("data_role", "[host] device"),
                ("power_role", "[source] sink"),
                ("port_type", "dual"),
                ("orientation", "unknown"),
            ],
        );
    });
    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(port.status, "empty");
    assert!(!port.sections.contains_key("power"), "{:?}", port.sections);
    let typec = section(&port, "typec");
    assert_eq!(string(&typec["data_role"]), "host");
    for key in ["orientation", "altmodes", "dp_active", "usb4_active"] {
        assert!(!typec.contains_key(key), "{key} must be absent");
    }
}

/// BOS with one Billboard capability: DisplayPort mode 1, configuration
/// unsuccessful, no USB PD communication.
fn billboard_bos() -> Vec<u8> {
    let mut cap = vec![0x00, 0x10, 0x0D, 0x00, 0x01, 0x00, 0x00, 0x00];
    let mut configured = [0u8; 32];
    configured[0] = 0b10;
    cap.extend_from_slice(&configured);
    cap.extend_from_slice(&[0x10, 0x01, 0x01, 0x00]);
    cap.extend_from_slice(&[0x01, 0xFF, 0x01, 0x00]);
    cap[0] = cap.len() as u8;
    let total = (5 + cap.len()) as u16;
    let mut bos = vec![0x05, 0x0F, total as u8, (total >> 8) as u8, 0x01];
    bos.extend_from_slice(&cap);
    bos
}

#[test]
fn billboard_device_carries_billboard_keys_and_plain_devices_no_typec() {
    let root = TempRoot::new("dbus6-billboard");
    let iface = iface_over(&root, |r| {
        write_adapter_behind_usb2_hub(r);
        write_bos(r, "2-1", &billboard_bos());
    });
    let hub = section(&entry_by_id(&iface, "usb:2-1"), "typec");
    assert_eq!(string(&hub["billboard_state"]), "unsuccessful");
    let modes = dict_items(&hub["billboard_altmodes"]);
    assert_eq!(modes.len(), 1);
    assert_eq!(uint(&modes[0]["svid"]), 0xFF01);
    assert_eq!(uint(&modes[0]["mode"]), 1);
    assert_eq!(string(&modes[0]["state"]), "unsuccessful");
    let failures: Vec<String> =
        Vec::try_from(hub["billboard_failures"].try_clone().unwrap()).unwrap();
    assert_eq!(failures, ["no_usb_pd"]);
    assert!(!hub.contains_key("port_number"));

    let adapter = entry_by_id(&iface, "usb:2-1.1");
    assert!(!adapter.sections.contains_key("typec"));
}

// --- cable, trust and kernel sections, Features (03-09) -------------------

/// The sink-side laptop port every cable scenario of `tests/golden.rs`
/// plugs into.
fn write_cable_port(r: &Path) {
    write_typec_port(
        r,
        "port0",
        &[
            ("data_role", "host [device]"),
            ("power_role", "source [sink]"),
            ("port_type", "dual"),
            ("orientation", "normal"),
            ("usb_power_delivery_revision", "3.1"),
            ("power_operation_mode", "usb_power_delivery"),
        ],
    );
}

/// `(code, severity, kind)` of every `trust.flags` element, in order.
fn trust_flags(e: &Entry) -> Vec<(String, String, String)> {
    dict_items(&section(e, "trust")["flags"])
        .iter()
        .map(|f| {
            (
                string(&f["code"]),
                string(&f["severity"]),
                string(&f["kind"]),
            )
        })
        .collect()
}

fn flag(code: &str, severity: &str, kind: &str) -> (String, String, String) {
    (code.into(), severity.into(), kind.into())
}

#[test]
fn zero_vid_cable_is_a_trust_note() {
    // Golden `zero_vid_clean_cable`: vendor ID 0, otherwise well-formed
    // Cable VDO (Gen 1, 3 A, 1 m latency, Type-C plug).
    let root = TempRoot::new("dbus6-zero-vid");
    let iface = iface_over(&root, |r| {
        write_cable_port(r);
        write_cable(r, PASSIVE_CABLE, CLEAN_GEN1_VDO, "3.1");
    });
    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(trust_flags(&port), [flag("zero_vid", "note", "trust")]);
    let cable = section(&port, "cable");
    assert_eq!(uint(&cable["vendor_id"]), 0);
    assert!(!cable.contains_key("vendor"), "a zero VID names no vendor");
}

#[test]
fn reserved_values_cable_raises_decode_warnings() {
    // Golden `reserved_values_cable`: reserved speed 5, reserved current 3
    // and the reserved latency 0; its bits 8..7 are clear, so no
    // reserved_bits flag.
    let root = TempRoot::new("dbus6-reserved");
    let iface = iface_over(&root, |r| {
        write_cable_port(r);
        write_cable(r, PASSIVE_CABLE | APPLE_VID, 5 | (3 << 5), "3.0");
    });
    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(
        trust_flags(&port),
        [
            flag("reserved_speed", "warning", "decode"),
            flag("reserved_current", "warning", "decode"),
            flag("reserved_latency", "warning", "decode"),
        ]
    );
    let cable = section(&port, "cable");
    assert_eq!(string(&cable["speed"]), "reserved");
    assert_eq!(string(&cable["current"]), "reserved");
    for key in ["speed_mbps", "max_current_ma", "max_power_mw"] {
        assert!(!cable.contains_key(key), "{key} must be absent");
    }
}

#[test]
fn reserved_bits_are_a_trust_warning() {
    let root = TempRoot::new("dbus6-reserved-bits");
    let iface = iface_over(&root, |r| {
        write_cable_port(r);
        write_cable(
            r,
            PASSIVE_CABLE | APPLE_VID,
            2 | (2 << 5) | (1 << 7) | (1 << 8) | (1 << 13),
            "3.1",
        );
    });
    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(
        trust_flags(&port),
        [flag("reserved_bits", "warning", "trust")]
    );
}

#[test]
fn emarked_epr_cable_publishes_its_claims() {
    // The `epr_charger_epr_cable` layout, but its Cable VDO here leaves the
    // latency field at the reserved 0 (the golden now sets a 1 m latency)
    // and the plug field at a reserved value.
    let root = TempRoot::new("dbus6-cable");
    let iface = iface_over(&root, write_epr_charger_epr_cable);
    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(
        trust_flags(&port),
        [flag("reserved_latency", "warning", "decode")]
    );

    let cable = section(&port, "cable");
    assert_eq!(string(&cable["speed"]), "usb3_2_gen2");
    assert_eq!(uint(&cable["speed_mbps"]), 10_000);
    assert_eq!(string(&cable["current"]), "five_amp");
    assert_eq!(uint(&cable["max_current_ma"]), 5000);
    assert_eq!(uint(&cable["max_power_mw"]), 240_000);
    assert_eq!(uint(&cable["max_vbus_mv"]), 50_000);
    assert!(boolean(&cable["epr_capable"]));
    assert_eq!(string(&cable["plug_type"]), "reserved");
    assert!(!cable.contains_key("latency_max_ns"), "reserved latency");
    assert_eq!(string(&cable["type"]), "passive");
    assert_eq!(string(&cable["vendor"]), "Apple");
    assert_eq!(uint(&cable["vendor_id"]), 0x05AC);
    assert_eq!(uint(&cable["product_id"]), 0);
    assert!(boolean(&cable["emarker_read"]));
    assert!(!boolean(&cable["vpd"]));
}

#[test]
fn vpd_identity_and_a_port_without_cable_vdos() {
    // Golden `vpd_identity`: a VCONN-powered device answering on SOP'.
    const VPD: u32 = 6 << 27;
    let root = TempRoot::new("dbus6-vpd");
    let iface = iface_over(&root, |r| {
        write_cable_port(r);
        let vdo = (1 << 28) | (2 << 24) | (1 << 14) | (10 << 7) | (15 << 1) | 1;
        write_cable(r, VPD | APPLE_VID, vdo, "3.1");
    });
    let port = entry_by_id(&iface, "typec:port0");
    let cable = section(&port, "cable");
    assert!(boolean(&cable["vpd"]));
    assert!(boolean(&cable["emarker_read"]));
    for key in ["speed", "current", "max_power_mw"] {
        assert!(!cable.contains_key(key), "{key} must be absent on a VPD");
    }

    // No cable at all: no cable and no trust section.
    let root = TempRoot::new("dbus6-no-cable");
    let iface = iface_over(&root, write_cable_port);
    let port = entry_by_id(&iface, "typec:port0");
    assert!(!port.sections.contains_key("cable"));
    assert!(
        !port.sections.contains_key("trust"),
        "not read is not clean"
    );
}

/// A well-formed PD 3.x passive Cable VDO: Gen 1, 3 A, 1 m latency (bits
/// 16..13), Type-C plug (bits 19..18).
const CLEAN_GEN1_VDO: u32 = 1 | (1 << 5) | (1 << 13) | (2 << 18);

/// `(code, severity, culprit)` of the entry's `cable_trust` verdict and its
/// facts as `(key, u32)` pairs.
fn cable_trust_verdict(e: &Entry) -> ((String, String, String), Vec<(String, u32)>) {
    let v = verdict_of(e, "cable_trust").expect("cable_trust verdict");
    let mut facts: Vec<(String, u32)> = dict(&v["facts"])
        .iter()
        .map(|(k, x)| (k.clone(), uint(x)))
        .collect();
    facts.sort();
    (
        (
            string(&v["code"]),
            string(&v["severity"]),
            string(&v["culprit"]),
        ),
        facts,
    )
}

fn triple(a: &str, b: &str, c: &str) -> (String, String, String) {
    (a.into(), b.into(), c.into())
}

#[test]
fn cable_trust_states_and_flags() {
    // Golden `cable_not_read`: a cable node without identity VDOs.
    let root = TempRoot::new("dbus6-trust-not-read");
    let iface = iface_over(&root, |r| {
        write_cable_port(r);
        let dir = r.join("class/typec/port0-cable");
        std::fs::create_dir_all(&dir).unwrap();
        write_attr(&dir, "type", "passive");
        write_attr(&dir, "plug_type", "type-c");
    });
    let port = entry_by_id(&iface, "typec:port0");
    let trust = section(&port, "trust");
    assert_eq!(string(&trust["state"]), "not_read");
    assert!(!trust.contains_key("flags"), "no flags are possible");
    assert_eq!(
        cable_trust_verdict(&port),
        (triple("not_read", "info", "unknown"), vec![])
    );

    // A known vendor and a well-formed Cable VDO: clean, an empty list.
    let root = TempRoot::new("dbus6-trust-clean");
    let iface = iface_over(&root, |r| {
        write_cable_port(r);
        write_cable(r, PASSIVE_CABLE | APPLE_VID, CLEAN_GEN1_VDO, "3.1");
    });
    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(string(&section(&port, "trust")["state"]), "clean");
    assert!(trust_flags(&port).is_empty(), "read, nothing to flag");
    assert_eq!(
        cable_trust_verdict(&port),
        (
            triple("clean", "info", "none"),
            vec![("notes_count".into(), 0), ("warnings_count".into(), 0)]
        )
    );
    let cable = section(&port, "cable");
    assert_eq!(uint(&cable["latency_max_ns"]), 10);
    assert_eq!(string(&cable["plug_type"]), "type_c");
    assert!(!boolean(&cable["epr_capable"]));

    // Zero VID with a clean Cable VDO: one note.
    let root = TempRoot::new("dbus6-trust-noted");
    let iface = iface_over(&root, |r| {
        write_cable_port(r);
        write_cable(r, PASSIVE_CABLE, CLEAN_GEN1_VDO, "3.1");
    });
    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(string(&section(&port, "trust")["state"]), "noted");
    assert_eq!(trust_flags(&port), [flag("zero_vid", "note", "trust")]);
    assert_eq!(
        cable_trust_verdict(&port),
        (
            triple("noted", "info", "cable"),
            vec![("notes_count".into(), 1)]
        )
    );

    // A VID no vendor table knows: a trust warning.
    let root = TempRoot::new("dbus6-trust-warned");
    let iface = iface_over(&root, |r| {
        write_cable_port(r);
        write_cable(r, PASSIVE_CABLE | 0x1234, CLEAN_GEN1_VDO, "3.1");
    });
    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(string(&section(&port, "trust")["state"]), "warned");
    assert_eq!(
        trust_flags(&port),
        [flag("vid_unknown", "warning", "trust")]
    );
    let v = verdict_of(&port, "cable_trust").unwrap();
    assert!(
        string(&v["detail"]).contains("not a known vendor"),
        "known-vendor wording"
    );
    assert_eq!(
        cable_trust_verdict(&port),
        (
            triple("warned", "notice", "cable"),
            vec![("notes_count".into(), 0), ("warnings_count".into(), 1)]
        )
    );

    // Golden `epr_with_20v_max`: the one warning-level cable_trust code.
    let root = TempRoot::new("dbus6-trust-epr");
    let iface = iface_over(&root, |r| {
        write_cable_port(r);
        let vdo = 2 | (2 << 5) | (1 << 13) | (1 << 17) | (2 << 18);
        write_cable(r, PASSIVE_CABLE | APPLE_VID, vdo, "3.1");
    });
    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(string(&section(&port, "trust")["state"]), "warned");
    assert_eq!(
        trust_flags(&port),
        [flag("epr_with_20v_max", "warning", "decode")]
    );
    assert_eq!(
        cable_trust_verdict(&port),
        (
            triple("epr_contradiction", "warning", "cable"),
            vec![("cable_max_vbus_mv".into(), 20_000)]
        )
    );
    assert!(boolean(&section(&port, "cable")["epr_capable"]));

    // Golden `emarker_silicon_cps`: the chip maker's factory VID names the
    // silicon, not the cable, and is never an unknown vendor.
    let root = TempRoot::new("dbus6-trust-cps");
    let iface = iface_over(&root, |r| {
        write_cable_port(r);
        write_cable(r, PASSIVE_CABLE | 0x315C, CLEAN_GEN1_VDO, "3.1");
    });
    let port = entry_by_id(&iface, "typec:port0");
    let cable = section(&port, "cable");
    assert_eq!(string(&cable["emarker_chip_vendor"]), "CPS");
    assert!(!cable.contains_key("vendor"));
    assert_eq!(string(&section(&port, "trust")["state"]), "clean");
    assert!(trust_flags(&port).is_empty());

    // Golden `cable_proven_by_contract`: a 20 V, 5 A PD contract through a
    // 100 W cable proves it.
    let root = TempRoot::new("dbus6-trust-proven");
    let iface = iface_over(&root, |r| {
        let controller = "USBC000:00";
        write_typec_port_under_ucsi(
            r,
            controller,
            "port0",
            &[
                ("data_role", "host [device]"),
                ("power_role", "source [sink]"),
                ("port_type", "dual"),
                ("orientation", "normal"),
                ("usb_power_delivery_revision", "3.1"),
                ("power_operation_mode", "usb_power_delivery"),
            ],
        );
        write_typec_partner(r, "port0", "device", &[]);
        write_ucsi_source_psy(
            r,
            controller,
            1,
            &[
                ("online", "1"),
                ("voltage_now", "20000000"),
                ("current_now", "5000000"),
            ],
        );
        write_pd_port(r, "pd0", 0, &[fixed_pdo(20_000, 5000)]);
        let vdo = 2 | (2 << 5) | (1 << 13) | (2 << 18);
        write_cable(r, PASSIVE_CABLE | APPLE_VID, vdo, "3.1");
    });
    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(string(&section(&port, "trust")["state"]), "proven");
    assert!(trust_flags(&port).is_empty());
    assert_eq!(
        cable_trust_verdict(&port),
        (
            triple("proven", "info", "none"),
            vec![
                ("notes_count".into(), 0),
                ("proven_power_mw".into(), 100_000),
                ("warnings_count".into(), 0)
            ]
        )
    );
    let v = verdict_of(&port, "cable_trust").unwrap();
    let summary = string(&v["summary"]);
    assert!(summary.contains("PD contract"), "{summary}");
    assert!(!summary.contains("delivered"), "{summary}");

    // The `usb_cable_limit_gen1_cable` layout: the link runs at the cable's
    // 5 Gbps rating, which proves it. Its Cable VDO here keeps the reserved
    // latency 0 (the golden now sets a 1 m latency), and that flag stays, in
    // the flags and in the verdict (notice, culprit cable, one warning).
    let root = TempRoot::new("dbus6-trust-proven-link");
    let iface = iface_over(&root, write_cable_limit);
    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(string(&section(&port, "trust")["state"]), "proven");
    assert_eq!(
        trust_flags(&port),
        [flag("reserved_latency", "warning", "decode")]
    );
    assert_eq!(
        cable_trust_verdict(&port),
        (
            triple("proven", "notice", "cable"),
            vec![
                ("cable_max_mbps".into(), 5000),
                ("notes_count".into(), 0),
                ("proven_speed_mbps".into(), 5000),
                ("warnings_count".into(), 1)
            ]
        )
    );
}

#[test]
fn kernel_quirks_are_tokens_and_every_usb_entry_carries_the_list() {
    let root = TempRoot::new("dbus6-quirks");
    let iface = iface_over(&root, |r| {
        write_adapter_behind_usb2_hub(r);
        // NO_LPM (bit 10) and a bit this build has no name for.
        write_quirks(r, "2-1.1", (1 << 10) | (1 << 20));
    });
    let quirks = |id: &str| -> Vec<String> {
        let kernel = section(&entry_by_id(&iface, id), "kernel");
        Vec::try_from(kernel["quirks"].try_clone().unwrap()).unwrap()
    };
    assert_eq!(quirks("usb:2-1.1"), ["no_lpm", "bit_20"]);
    assert!(quirks("usb:2-1").is_empty());
}

#[test]
fn features_lists_exactly_the_populated_sections_and_families() {
    let root = TempRoot::new("dbus6-features");
    let iface = hub_fixture_iface(&root);
    // The `Features` property returns exactly this list.
    let features = usbeehive::dbus::v6::FEATURES;
    let mut expected = vec![
        "identity", "link", "topology", "power", "typec", "cable", "trust", "network", "kernel",
        "battery", "display", "verdicts", "sources",
    ];
    // The capability name exists only in builds with the feature.
    if cfg!(feature = "ethtool") {
        expected.push("ethtool");
    }
    expected.extend([
        "verdict:charging",
        "verdict:data_rate",
        "verdict:data_link",
        "verdict:cable_trust",
        "verdict:network",
        "verdict:fault",
        "verdict:hub_power",
        "verdict:display",
        "thunderbolt",
    ]);
    assert_eq!(features, expected.as_slice());
    // Every section an entry carries is listed.
    for e in iface.entries() {
        for name in e.sections.keys() {
            assert!(features.contains(&name.as_str()), "{name} not in Features");
        }
    }
    // The property adds the `drm` capability exactly when built with it.
    let names = usbeehive::dbus::v6::feature_names();
    assert_eq!(names.contains(&"drm"), cfg!(feature = "drm"), "{names:?}");
    assert_eq!(&names[..features.len()], features);
}

// --- sources (OUT-01) ------------------------------------------------------

/// The two-way drift guard of OUT-01 (D-02): for every entry and every
/// labeled key `sec.key`, the `sources` section names it exactly when
/// section `sec` publishes key `key`, and every value is a table 4.21
/// token.
fn assert_sources_match_sections(iface: &Devices6Iface, fixture: &str) {
    const TOKENS: [&str; 7] = [
        "emarker_claim",
        "charger_claim",
        "measured",
        "negotiated",
        "database",
        "kernel",
        "descriptor",
    ];
    for e in iface.entries() {
        let sources = e.sections.get("sources").map(dict).unwrap_or_default();
        if e.sections.contains_key("sources") {
            assert!(!sources.is_empty(), "{fixture} {}: empty sources", e.id);
        }
        for (key, v) in &sources {
            let token = String::try_from(v.try_clone().unwrap()).unwrap();
            assert!(
                TOKENS.contains(&token.as_str()),
                "{fixture} {}: {key} = {token}",
                e.id
            );
            assert!(
                usbeehive::sources::LABELED_KEYS.contains(&key.as_str()),
                "{fixture} {}: {key} is not a labeled key",
                e.id
            );
        }
        for key in usbeehive::sources::LABELED_KEYS {
            let (sec, k) = key.split_once('.').unwrap();
            let published = e.sections.get(sec).is_some_and(|v| dict(v).contains_key(k));
            assert_eq!(
                sources.contains_key(*key),
                published,
                "{fixture} {}: {key} labeled={} published={published}",
                e.id,
                sources.contains_key(*key)
            );
        }
    }
}

#[test]
fn every_labeled_fact_is_labeled_exactly_when_published() {
    let root = TempRoot::new("dbus6-sources-hub");
    assert_sources_match_sections(&hub_fixture_iface(&root), "adapter_behind_usb2_hub");
    type Fixture = (&'static str, fn(&Path));
    let fixtures: [Fixture; 11] = [
        ("cable_limit", write_cable_limit),
        ("cable_port", write_cable_port),
        ("dp_monitor_on_port0", write_dp_monitor_on_port0),
        ("dp_partner_source", write_dp_partner_source),
        ("dp_partner_usb", write_dp_partner_usb),
        ("epr_charger_epr_cable", write_epr_charger_epr_cable),
        ("hub_and_hdmi_monitor", write_hub_and_hdmi_monitor),
        ("nic_behind_usb2_hub", write_nic_behind_usb2_hub),
        ("phone_on_typec_port", write_phone_on_typec_port),
        ("tb_chain", write_tb_chain),
        ("tb_security", write_tb_security),
    ];
    let mut labeled = 0;
    for (name, write) in fixtures {
        let root = TempRoot::new(&format!("dbus6-sources-{name}"));
        let iface = iface_over(&root, write);
        assert_sources_match_sections(&iface, name);
        labeled += iface
            .entries()
            .iter()
            .filter(|e| e.sections.contains_key("sources"))
            .count();
    }
    assert!(labeled > 0, "no fixture entry carries a sources section");
    for usb_ids in [false, true] {
        let root = TempRoot::new(&format!("dbus6-sources-names-{usb_ids}"));
        write_xid_port(root.path(), 0x0BDA);
        assert_sources_match_sections(&names_iface(root.path(), usb_ids), "xid_port");
    }
}

/// The e-marked EPR cable's ratings are the e-marker's claim, the charger's
/// maximum is the charger's claim.
#[test]
fn sources_name_the_cable_and_charger_claims() {
    let root = TempRoot::new("dbus6-sources-epr");
    let iface = iface_over(&root, write_epr_charger_epr_cable);
    let port = entry_by_id(&iface, "typec:port0");
    let sources = section(&port, "sources");
    let token = |k: &str| String::try_from(sources[k].try_clone().unwrap()).unwrap();
    assert_eq!(token("cable.max_power_mw"), "emarker_claim");
    assert_eq!(token("power.charger_max_mw"), "charger_claim");
}

// --- DisplayPort lanes (LINK-09) -------------------------------------------

/// `port0` with a partner whose DisplayPort altmode is entered, pin D
/// bracketed, and the given `displayport/configuration`.
fn write_dp_partner(root: &Path, configuration: &str) {
    write_typec_port(
        root,
        "port0",
        &[
            ("data_role", "[host] device"),
            ("power_role", "[source] sink"),
        ],
    );
    write_typec_partner(root, "port0", "device", &[]);
    write_partner_altmode(root, "port0", 0, 0xFF01, 1, true);
    write_partner_dp(root, "port0", 0, "C [D]", configuration, Some("1"));
}

fn write_dp_partner_source(root: &Path) {
    write_dp_partner(root, "USB [source] sink");
}

fn write_dp_partner_usb(root: &Path) {
    write_dp_partner(root, "[USB] source sink");
}

#[test]
fn dp_lanes_on_entered_pin_d() {
    let root = TempRoot::new("dbus6-dp-lanes");
    let iface = iface_over(&root, write_dp_partner_source);
    let typec = section(&entry_by_id(&iface, "typec:port0"), "typec");
    assert_eq!(uint(&typec["dp_lanes"]), 2);
    assert_eq!(string(&typec["dp_pin_assignment"]), "d");
}

#[test]
fn dp_lanes_absent_when_configuration_is_usb() {
    let root = TempRoot::new("dbus6-dp-usb");
    let iface = iface_over(&root, write_dp_partner_usb);
    let typec = section(&entry_by_id(&iface, "typec:port0"), "typec");
    assert!(!typec.contains_key("dp_lanes"), "{typec:?}");
    assert!(!typec.contains_key("dp_pin_assignment"), "{typec:?}");
}

// --- External monitors (DISP-01, DISP-02) -----------------------------------

/// The adapter-behind-hub tree plus a Samsung LS34A650U on `card1-HDMI-A-1`.
fn write_hub_and_hdmi_monitor(root: &Path) {
    write_adapter_behind_usb2_hub(root);
    write_drm_connector(
        root,
        "card1-HDMI-A-1",
        "connected",
        Some(&samsung_edid()),
        Some(129),
    );
}

fn double(v: &OwnedVariant) -> f64 {
    f64::try_from(v.try_clone().unwrap()).unwrap()
}

#[test]
fn display_entry_has_identity_and_display_sections() {
    let root = TempRoot::new("dbus6-display");
    let iface = iface_over(&root, write_hub_and_hdmi_monitor);
    let e = entry_by_id(&iface, "drm:card1-HDMI-A-1");
    assert_eq!(e.category, "display");
    assert_eq!(e.status, "connected");
    assert_eq!(e.headline, "LS34A650U");
    assert_eq!(e.icon, "video-display");

    let identity = section(&e, "identity");
    assert_eq!(string(&identity["product"]), "LS34A650U");
    for key in ["device_class", "vendor_id", "product_id", "vendor"] {
        assert!(!identity.contains_key(key), "{key}: {identity:?}");
    }

    let display = section(&e, "display");
    assert_eq!(string(&display["connector"]), "HDMI-A-1");
    assert_eq!(string(&display["connector_type"]), "hdmi_a");
    assert_eq!(string(&display["pnp_id"]), "SAM");
    assert_eq!(string(&display["edid_version"]), "1.3");
    assert_eq!(uint(&display["max_width_px"]), 3440);
    assert_eq!(uint(&display["max_height_px"]), 1440);
    assert_eq!(display["max_refresh_hz"].value_signature().to_string(), "d");
    assert!((double(&display["max_refresh_hz"]) - 99.98).abs() < 0.01);
    assert_eq!(string(&display["live_mode_status"]), "not_live");
    for key in ["live_width_px", "live_height_px", "live_refresh_hz"] {
        assert!(!display.contains_key(key), "{key}: {display:?}");
    }
    // No Type-C join on HDMI: no topology section.
    assert!(!e.sections.contains_key("topology"), "{:?}", e.sections);
}

/// D-13a: a replayed tree never reads the live mode, so the display
/// verdict is `unknown_mode` with the top mode as facts.
#[test]
fn display_entry_carries_an_unknown_mode_verdict_when_replayed() {
    let root = TempRoot::new("dbus6-display-verdict");
    let iface = iface_over(&root, write_hub_and_hdmi_monitor);
    let e = entry_by_id(&iface, "drm:card1-HDMI-A-1");
    let v = verdict_of(&e, "display").expect("display verdict");
    assert_eq!(string(&v["code"]), "unknown_mode");
    assert_eq!(string(&v["severity"]), "info");
    assert_eq!(string(&v["culprit"]), "unknown");
    let facts = dict(&v["facts"]);
    assert_eq!(uint(&facts["max_width_px"]), 3440);
    assert_eq!(uint(&facts["max_height_px"]), 1440);
    assert!((double(&facts["max_refresh_hz"]) - 99.98).abs() < 0.01);
    assert!(!facts.contains_key("live_width_px"), "{facts:?}");
    assert!(string(&v["detail"]).contains("captured tree"));
    assert_eq!(uint(&v["since_generation"]), 1);
}

/// D-08: Devices5 lists, serializes and counts no display entry.
#[test]
fn devices5_ignores_displays() {
    let root = TempRoot::new("dbus6-devices5-display");
    let iface = iface_over(&root, write_hub_and_hdmi_monitor);
    // The Devices6 view does carry it.
    assert!(iface.entries().iter().any(|e| e.id.starts_with("drm:")));

    let v5 = usbeehive::dbus::DevicesIface {
        state: iface.state.clone(),
    };
    let entries = v5.snapshot_entries();
    assert!(!entries.is_empty());
    assert!(
        entries.iter().all(|e| !e.id.starts_with("drm:")),
        "{entries:?}"
    );
    let json = v5.snapshot_json_string().unwrap();
    assert!(!json.contains("drm:"), "{json}");
    assert!(!json.contains("\"display\""), "{json}");
    assert!(!json.contains("LS34A650U"), "{json}");
    assert!(!json.contains("\"Display\""), "{json}");

    // Same count Devices5 had before Phase 7 (`DeviceCount` and `Refresh`
    // count through the same filter, unit-tested in src/dbus/v5.rs).
    let state = iface.state.lock().unwrap();
    let all = state.manager.devices().len();
    assert_eq!(entries.len(), all - 1);
}

/// `port0` with pin C entered and a Samsung monitor on `card0-DP-1`, which
/// the kernel's `typec_connector` link pairs with `port0`.
fn write_dp_monitor_on_port0(root: &Path) {
    write_typec_port(
        root,
        "port0",
        &[
            ("data_role", "[host] device"),
            ("power_role", "[source] sink"),
        ],
    );
    write_typec_partner(root, "port0", "device", &[]);
    write_partner_altmode(root, "port0", 0, 0xFF01, 1, true);
    write_partner_dp(root, "port0", 0, "[C] D E", "USB [source] sink", Some("1"));
    write_drm_connector(
        root,
        "card0-DP-1",
        "connected",
        Some(&samsung_edid()),
        Some(98),
    );
    link_drm_typec(root, "card0-DP-1", "port0");
}

#[test]
fn display_on_typec_has_topology_via() {
    let root = TempRoot::new("dbus6-display-via");
    let iface = iface_over(&root, write_dp_monitor_on_port0);
    let e = entry_by_id(&iface, "drm:card0-DP-1");
    let topology = section(&e, "topology");
    assert_eq!(string(&topology["via"]), "typec:port0");
    assert_eq!(topology.len(), 1, "{topology:?}");
    assert_eq!(
        string(&section(&e, "display")["connector_type"]),
        "displayport"
    );
    // The port itself reports the lanes the display runs on.
    let typec = section(&entry_by_id(&iface, "typec:port0"), "typec");
    assert_eq!(uint(&typec["dp_lanes"]), 4);
}

#[test]
fn nic_behind_a_usb2_hub_publishes_its_network_section_and_verdict() {
    let root = TempRoot::new("dbus6-network");
    let iface = iface_over(&root, write_nic_behind_usb2_hub);
    let nic = entry_by_id(&iface, "usb:2-1.1");

    let net = section(&nic, "network");
    assert_eq!(string(&net["ifname"]), "enp0s20f0u1u1");
    assert_eq!(uint(&net["speed_mbps"]), 1000);
    assert_eq!(string(&net["duplex"]), "full");
    assert!(boolean(&net["carrier"]));
    assert_eq!(string(&net["operstate"]), "up");
    assert_eq!(uint(&net["rx_errors_count"]), 0);
    assert_eq!(uint(&net["tx_errors_count"]), 3);
    assert!(!net.contains_key("adapter_max_mbps"), "no ethtool probe");

    let v = verdict_of(&nic, "network").expect("network verdict");
    assert_eq!(string(&v["code"]), "usb_link_limits");
    assert_eq!(string(&v["severity"]), "notice");
    assert_eq!(string(&v["culprit"]), "hub");
    assert_eq!(uint(&v["since_generation"]), 1);
    let facts = dict(&v["facts"]);
    assert_eq!(uint(&facts["net_speed_mbps"]), 1000);
    assert_eq!(uint(&facts["usb_speed_mbps"]), 480);
    assert_eq!(string(&facts["limiting_hub_id"]), "usb:2-1");

    // Only the adapter's entry carries the section.
    let hub = entry_by_id(&iface, "usb:2-1");
    assert!(!hub.sections.contains_key("network"));
    for e in iface.entries() {
        for name in e.sections.keys() {
            assert!(
                usbeehive::dbus::v6::FEATURES.contains(&name.as_str()),
                "{name} not in Features"
            );
        }
    }
}

// --- Thunderbolt entries (05-01) ------------------------------------------

/// Host router 0-0 (USB4), a TB3 dock 0-1 at two lanes of 20 Gb/s, a TB3
/// device 0-301 behind it with an unreadable speed, and an XDomain peer 0-3.
fn write_tb_chain(r: &Path) {
    write_thunderbolt_router(r, "0-0", 4, &[]);
    write_thunderbolt_router(
        r,
        "0-1",
        3,
        &[
            ("vendor", "0x8086"),
            ("device", "0x1234"),
            ("vendor_name", "Example Docks"),
            ("device_name", "TB3 Dock"),
            ("rx_speed", "20.0 Gb/s"),
            ("tx_speed", "20.0 Gb/s"),
            ("rx_lanes", "2"),
            ("tx_lanes", "2"),
        ],
    );
    write_thunderbolt_router(r, "0-301", 3, &[("rx_speed", "garbled")]);
    write_xdomain_peer(
        r,
        "0-3",
        &[
            ("device_name", "Other Laptop"),
            ("rx_speed", "20.0 Gb/s"),
            ("rx_lanes", "2"),
        ],
    );
}

#[test]
fn thunderbolt_entries_carry_link_and_chain_keys() {
    let root = TempRoot::new("dbus6-tb");
    let iface = iface_over(&root, write_tb_chain);

    let dock = entry_by_id(&iface, "tb:0-1");
    assert_eq!(dock.category, "thunderbolt_device");
    let link = section(&dock, "link");
    assert_eq!(uint(&link["rx_lanes"]), 2);
    assert_eq!(uint(&link["tx_lanes"]), 2);
    assert_eq!(uint(&link["rx_lane_speed_mbps"]), 20_000);
    assert_eq!(uint(&link["tx_lane_speed_mbps"]), 20_000);
    assert_eq!(uint(&link["tb_generation"]), 3);
    assert_eq!(string(&link["tb_class"]), "gen3_class");
    assert!(!boolean(&link["xdomain"]));
    assert_eq!(uint(&link["speed_mbps"]), 40_000);
    let topo = section(&dock, "topology");
    assert_eq!(string(&topo["tb_route"]), "0-1");
    assert_eq!(uint(&topo["tb_depth"]), 1);
    assert!(
        !topo.contains_key("parent_id"),
        "host routers are not entries"
    );
    let identity = section(&dock, "identity");
    assert_eq!(string(&identity["vendor"]), "Example Docks");
    assert_eq!(string(&identity["product"]), "TB3 Dock");
    assert_eq!(uint(&identity["vendor_id"]), 0x8086);
    assert_eq!(uint(&identity["product_id"]), 0x1234);
    assert!(!identity.contains_key("device_class"));

    let ssd = entry_by_id(&iface, "tb:0-301");
    let topo = section(&ssd, "topology");
    assert_eq!(uint(&topo["tb_depth"]), 2);
    assert_eq!(string(&topo["parent_id"]), "tb:0-1");
    let link = section(&ssd, "link");
    assert!(!link.contains_key("rx_lane_speed_mbps"));
    assert!(
        !link.contains_key("tb_class"),
        "generation 3 without a speed"
    );
    assert_eq!(uint(&link["tb_generation"]), 3);

    let peer = entry_by_id(&iface, "tb:0-3");
    assert_eq!(peer.category, "thunderbolt_peer");
    let link = section(&peer, "link");
    assert!(boolean(&link["xdomain"]));
    assert!(!link.contains_key("tb_generation"));
    assert_eq!(string(&link["tb_class"]), "gen3_class");

    // No entry for the host router, and Devices5 sees no tb: entry at all.
    assert!(iface.entries().iter().all(|e| e.id != "tb:0-0"));
    let v5 = usbeehive::dbus::DevicesIface {
        state: iface.state.clone(),
    };
    assert!(v5
        .snapshot_entries()
        .iter()
        .all(|e| !e.id.starts_with("tb:")));
    assert_eq!(v5.snapshot_json_string().unwrap(), "[]");
}

// --- data link (05-02) ------------------------------------------------------

/// BOS of a USB 3.2 Gen 2x1 device (10 Gbps); same bytes as `BOS_GEN2X1` in
/// `tests/golden.rs`.
const BOS_GEN2X1: &[u8] = &[
    0x05, 0x0f, 0x2a, 0x00, 0x03, //
    0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, //
    0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x02, 0x0a, 0xff, 0x07, //
    0x14, 0x10, 0x0a, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x11, 0x00, 0x00, //
    0x30, 0x40, 0x0a, 0x00, 0xb0, 0x40, 0x0a, 0x00,
];

/// The golden `usb_cable_limit_gen1_cable` setup: a 10 Gbps SSD `1-1` on a
/// 10 Gbps root hub, linked at 5 Gbps through a Gen 1 e-marked cable. Its
/// Cable VDO keeps the reserved latency 0 the golden no longer carries.
fn write_cable_limit(r: &Path) {
    root_hub(r, 1, 10_000, " 3.20", 0x0003);
    write_cable_port(r);
    write_typec_partner(r, "port0", "device", &[]);
    link_partner_usb(r, "port0", "1-1");
    UsbDeviceFixture {
        bus_port: "1-1",
        vendor: 0x04E8,
        product: 0x4001,
        product_name: "Portable SSD",
        manufacturer: "Samsung",
        serial: "",
        speed_mbps: 5000,
        max_power_ma: 896,
        version: " 3.20",
        device_class: 0x00,
        bus_num: 1,
        dev_num: 2,
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class: 0x08,
            sub_class: 0x06,
            protocol: 0x62,
            driver: "uas",
        }],
    }
    .write(r);
    write_bos(r, "1-1", BOS_GEN2X1);
    write_cable(r, PASSIVE_CABLE | APPLE_VID, 1 | (1 << 5), "3.1");
}

#[test]
fn data_link_verdict_and_path_ceilings_on_attached_entry() {
    let root = TempRoot::new("dbus6-data-link");
    let iface = iface_over(&root, write_cable_limit);

    let ssd = entry_by_id(&iface, "usb:1-1");
    let v = verdict_of(&ssd, "data_link").expect("data_link verdict");
    assert_eq!(string(&v["code"]), "cable_limit");
    assert_eq!(string(&v["severity"]), "notice");
    assert_eq!(string(&v["culprit"]), "cable");
    assert_eq!(uint(&v["since_generation"]), 1);
    let facts = dict(&v["facts"]);
    assert_eq!(uint(&facts["active_mbps"]), 5000);
    assert_eq!(uint(&facts["cable_max_mbps"]), 5000);
    assert_eq!(uint(&facts["host_max_mbps"]), 10_000);
    assert_eq!(uint(&facts["device_max_mbps"]), 10_000);
    assert_eq!(facts.len(), 4, "{facts:?}");
    let summary = string(&v["summary"]);
    assert!(summary.contains("5 Gbps"), "{summary}");

    let link = section(&ssd, "link");
    assert_eq!(uint(&link["host_max_mbps"]), 10_000);
    assert_eq!(uint(&link["cable_max_mbps"]), 5000);

    // The port keeps the outcome for its CLI line but publishes neither the
    // verdict nor the ceilings (D-04).
    let port = entry_by_id(&iface, "typec:port0");
    assert!(verdict_of_opt(&port, "data_link").is_none());
    if let Some(link) = port.sections.get("link") {
        let link = dict(link);
        assert!(!link.contains_key("host_max_mbps"));
        assert!(!link.contains_key("cable_max_mbps"));
    }
}

#[test]
fn data_link_absent_without_a_type_c_join() {
    // The hub fixture has no Type-C port: no entry gets a data_link verdict
    // or path ceilings.
    let root = TempRoot::new("dbus6-data-link-none");
    let iface = hub_fixture_iface(&root);
    for e in iface.entries() {
        assert!(verdict_of_opt(&e, "data_link").is_none(), "{}", e.id);
        if let Some(link) = e.sections.get("link") {
            assert!(!dict(link).contains_key("host_max_mbps"), "{}", e.id);
        }
    }
}

// --- Thunderbolt data link (05-03) -----------------------------------------

/// Host `0-0` (generation 4), an unauthorized dock `0-1` (kernel
/// `authorized` 0, no link up yet), an authorized dock `0-5`, a router
/// `0-7` whose kernel hides `authorized` (`nopcie`/`dponly`), and an
/// XDomain peer `0-3` at two lanes of 20 Gb/s.
fn write_tb_security(r: &Path) {
    write_thunderbolt_router(r, "0-0", 4, &[]);
    write_thunderbolt_router(r, "0-1", 3, &[("authorized", "0")]);
    write_thunderbolt_router(
        r,
        "0-5",
        3,
        &[
            ("authorized", "1"),
            ("rx_speed", "20.0 Gb/s"),
            ("rx_lanes", "2"),
        ],
    );
    write_thunderbolt_router(r, "0-7", 3, &[]);
    write_xdomain_peer(
        r,
        "0-3",
        &[
            ("device_name", "Other Laptop"),
            ("rx_speed", "20.0 Gb/s"),
            ("rx_lanes", "2"),
        ],
    );
}

#[test]
fn thunderbolt_security_and_host_to_host_verdicts() {
    let root = TempRoot::new("dbus6-tb-security");
    let iface = iface_over(&root, write_tb_security);

    let blocked = entry_by_id(&iface, "tb:0-1");
    let v = verdict_of(&blocked, "data_link").expect("blocked_by_security");
    assert_eq!(string(&v["code"]), "blocked_by_security");
    assert_eq!(string(&v["severity"]), "notice");
    assert_eq!(string(&v["culprit"]), "host");
    assert!(dict(&v["facts"]).is_empty());
    assert!(!boolean(&section(&blocked, "link")["authorized"]));

    let open = entry_by_id(&iface, "tb:0-5");
    assert!(boolean(&section(&open, "link")["authorized"]));
    if let Some(v) = verdict_of_opt(&open, "data_link") {
        assert_ne!(string(&v["code"]), "blocked_by_security");
    }

    // The kernel publishes no `authorized`: no key, and never blocked.
    let hidden = entry_by_id(&iface, "tb:0-7");
    assert!(!section(&hidden, "link").contains_key("authorized"));
    assert!(verdict_of_opt(&hidden, "data_link").is_none());

    let peer = entry_by_id(&iface, "tb:0-3");
    let v = verdict_of(&peer, "data_link").expect("host_to_host");
    assert_eq!(string(&v["code"]), "host_to_host");
    assert_eq!(string(&v["severity"]), "info");
    assert_eq!(string(&v["culprit"]), "none");
    let facts = dict(&v["facts"]);
    assert_eq!(uint(&facts["active_mbps"]), 40_000);
    assert_eq!(uint(&facts["lanes"]), 2);
    assert_eq!(facts.len(), 2, "{facts:?}");
    assert!(!section(&peer, "link").contains_key("authorized"));
}

/// A Type-C port joined to the dock behind it: `typec:port0` carries
/// `topology.via`, the dock carries the verdict, and no USB entry does.
#[test]
fn typec_port_joined_to_a_router_publishes_via() {
    let root = TempRoot::new("dbus6-tb-via");
    let iface = iface_over(&root, |r| {
        write_typec_port(r, "port0", &[("data_role", "[host] device")]);
        write_typec_partner(r, "port0", "device", &[]);
        write_thunderbolt_router(r, "0-0", 3, &[]);
        write_usb4_port(r, "0-0", 1, Some("port0"));
        write_thunderbolt_router(r, "0-1", 3, &[("rx_speed", "20.0 Gb/s"), ("rx_lanes", "2")]);
    });
    let port = entry_by_id(&iface, "typec:port0");
    assert_eq!(string(&section(&port, "topology")["via"]), "tb:0-1");
    assert!(verdict_of_opt(&port, "data_link").is_none());
    let dock = entry_by_id(&iface, "tb:0-1");
    // At the full rate of host and dock: Fine, nothing published.
    assert!(verdict_of_opt(&dock, "data_link").is_none());
}

/// A USB4 host with a charger on `port1` and, when `dock` is set, a USB4
/// dock on `port0`.
fn write_usb4_dock_and_charger(r: &Path, dock: bool) {
    for port in ["port0", "port1"] {
        write_typec_port(r, port, &[("data_role", "[host] device")]);
    }
    write_typec_partner(r, "port1", "device", &[]);
    if dock {
        write_typec_partner(r, "port0", "device", &[]);
        write_thunderbolt_router(r, "0-1", 4, &[]);
    } else {
        write_thunderbolt_router(r, "0-0", 4, &[]);
        write_usb4_port(r, "0-0", 1, Some("port0"));
    }
}

/// Only the port the kernel ties to the USB4 dock runs USB4; the charger
/// port does not, and plugging the dock in changes nothing there. The
/// Devices5 property stays the system-wide signal on both.
#[test]
fn usb4_active_is_true_on_the_dock_port_only() {
    let root = TempRoot::new("dbus6-usb4");
    let r = root.path();
    write_usb4_dock_and_charger(r, false);
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    mgr.refresh();
    let before = mgr.snapshot().clone();
    write_usb4_dock_and_charger(r, true);
    mgr.refresh();
    let diff = mgr.snapshot().diff(&before);
    assert_eq!(diff.state_changed, vec!["typec:port0".to_string()]);
    for id in ["typec:port0", "typec:port1"] {
        let s = mgr.devices().iter().find(|s| s.id() == id).unwrap();
        assert!(
            s.properties.iter().any(|(k, _)| k == "transport.usb4"),
            "{id}"
        );
    }

    let state = make_state(r);
    state.lock().unwrap().refresh();
    let iface = Devices6Iface { state };
    let active = |id: &str| boolean(&section(&entry_by_id(&iface, id), "typec")["usb4_active"]);
    assert!(active("typec:port0"));
    assert!(!active("typec:port1"));
}

// --- names: usb.ids vendor source and XID claims (05-05) -----------------

/// The pinned mini usb.ids of the golden tests.
fn pinned_usb_ids() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/usb.ids")
}

/// An Apple host partner declaring XID 0x1234 behind a passive cable whose
/// e-marker carries `cable_vid` and declares XID 0x5678.
fn write_xid_port(r: &Path, cable_vid: u32) {
    write_cable_port(r);
    write_typec_partner(
        r,
        "port0",
        "device",
        &[
            ("id_header", (1 << 31) | (2 << 23) | 0x05AC),
            ("cert_stat", 0x1234),
            ("product", 0x12A8_0001),
        ],
    );
    write_typec_cable(
        r,
        "port0",
        "passive",
        "type-c",
        &[
            ("id_header", (3 << 27) | cable_vid),
            ("cert_stat", 0x5678),
            ("product", 0),
            ("product_type_vdo1", 2 | (2 << 5) | (3 << 9) | (1 << 13)),
        ],
    );
    write_cable_pd_revision(r, "port0", "3.1");
}

fn names_iface(root: &Path, usb_ids: bool) -> Devices6Iface {
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root));
    if usb_ids {
        mgr = mgr.with_usb_ids(&pinned_usb_ids());
    }
    let state = Arc::new(Mutex::new(State::new(mgr)));
    state.lock().unwrap().refresh();
    Devices6Iface { state }
}

#[test]
fn identity_xid_and_vendor_source() {
    let root = TempRoot::new("dbus6-xid");
    write_xid_port(root.path(), 0x0BDA);
    let iface = names_iface(root.path(), true);
    let port = entry_by_id(&iface, "typec:port0");

    // The partner's XID claim; the vendor from the system usb.ids.
    let identity = section(&port, "identity");
    assert_eq!(uint(&identity["xid"]), 0x1234);
    assert_eq!(string(&identity["vendor"]), "Apple, Inc.");
    assert_eq!(string(&identity["vendor_source"]), "usb_ids");

    // The cable's vendor through usb.ids; its XID is CLI text only (D-22).
    let cable = section(&port, "cable");
    assert_eq!(string(&cable["vendor"]), "Realtek Semiconductor Corp.");
    assert_eq!(string(&cable["vendor_source"]), "usb_ids");
    assert!(!cable.contains_key("xid"));
    assert!(trust_flags(&port).is_empty(), "a known vendor, no flags");

    // Without usb.ids: the built-in table, and Features lists no usb_ids.
    let plain = names_iface(root.path(), false);
    let port = entry_by_id(&plain, "typec:port0");
    assert_eq!(
        string(&section(&port, "identity")["vendor_source"]),
        "builtin_table"
    );
    assert_eq!(string(&section(&port, "cable")["vendor"]), "Realtek");
    let features = |i: &Devices6Iface| {
        usbeehive::dbus::v6::runtime_features(i.state.lock().unwrap().manager.names())
    };
    assert!(!features(&plain).iter().any(|f| f == "usb_ids"));
    assert_eq!(features(&iface).last().map(String::as_str), Some("usb_ids"));
}

#[test]
fn xid_zero_publishes_no_key_and_an_unknown_cable_vid_warns() {
    let root = TempRoot::new("dbus6-xid-zero");
    let r = root.path();
    write_cable_port(r);
    write_typec_partner(
        r,
        "port0",
        "device",
        &[
            ("id_header", (1 << 31) | (2 << 23) | 0x05AC),
            ("cert_stat", 0),
            ("product", 0x12A8_0001),
        ],
    );
    write_cable(
        r,
        (3 << 27) | 0x1234,
        2 | (2 << 5) | (3 << 9) | (1 << 13),
        "3.1",
    );
    let iface = names_iface(r, true);
    let port = entry_by_id(&iface, "typec:port0");
    assert!(!section(&port, "identity").contains_key("xid"));
    assert_eq!(
        trust_flags(&port),
        [flag("vid_unknown", "warning", "trust")]
    );
    let cable = section(&port, "cable");
    assert!(!cable.contains_key("vendor"));
    assert!(!cable.contains_key("vendor_source"));
}

#[test]
fn fingerprint_match_names_the_cable_and_changes_no_trust() {
    let root = TempRoot::new("dbus6-fingerprint");
    let r = root.path();
    write_cable_port(r);
    write_typec_cable(
        r,
        "port0",
        "passive",
        "type-c",
        &[
            ("id_header", (3 << 27) | 0x1234),
            ("cert_stat", 0),
            ("product", 0x5678_0000),
            ("product_type_vdo1", 2 | (2 << 5) | (3 << 9) | (1 << 13)),
        ],
    );
    write_cable_pd_revision(r, "port0", "3.1");
    let fp = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/cable-fingerprints.json");
    let entry = |with: bool| {
        let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
        if with {
            mgr = mgr.with_fingerprints(&fp);
        }
        let state = Arc::new(Mutex::new(State::new(mgr)));
        state.lock().unwrap().refresh();
        let iface = Devices6Iface { state };
        let features =
            usbeehive::dbus::v6::runtime_features(iface.state.lock().unwrap().manager.names());
        (entry_by_id(&iface, "typec:port0"), features)
    };
    let (matched, features) = entry(true);
    let cable = section(&matched, "cable");
    assert_eq!(
        string(&cable["fingerprint_name"]),
        "Example Fingerprinted Cable"
    );
    assert!(!cable.contains_key("vendor_source"), "no `database` token");
    assert!(features.iter().any(|f| f == "cable_fingerprints"));

    let (plain, features) = entry(false);
    assert!(!section(&plain, "cable").contains_key("fingerprint_name"));
    assert!(!features.iter().any(|f| f == "cable_fingerprints"));
    // Trust state and flags are the same with and without the match.
    assert_eq!(trust_flags(&matched), trust_flags(&plain));
    assert_eq!(
        string(&section(&matched, "trust")["state"]),
        string(&section(&plain, "trust")["state"])
    );
}

// --- mid-session fault hints (LIVE-02) -----------------------------------

/// `facts` of a verdict, unpacked.
fn facts_of(v: &HashMap<String, OwnedVariant>) -> HashMap<String, OwnedVariant> {
    dict(&v["facts"])
}

/// A hub port whose over-current counter rises mid-session: the device
/// behind it carries a `fault` `over_current` warning and the counter in
/// `kernel.over_current_count`. Tracking off (the one-shot CLI path) shows
/// nothing.
#[test]
fn over_current_rise_raises_a_fault_warning_and_the_kernel_count() {
    use usbeehive::verdict::Family;

    let root = TempRoot::new("dbus6-fault-oc");
    write_adapter_behind_usb2_hub(root.path());
    // The port object of `2-1.1` (hub `2-1`, port 1).
    let port = root.path().join("bus/usb/devices/2-1/2-1:1.0/2-1-port1");
    write_attr(&port, "over_current_count", "0");

    let state = make_state(root.path());
    {
        let mut guard = state.lock().unwrap();
        guard.manager.enable_fault_tracking();
        guard.refresh();
    }
    let iface = Devices6Iface {
        state: state.clone(),
    };
    let kernel = |id: &str| section(&entry_by_id(&iface, id), "kernel");

    let adapter = entry_by_id(&iface, "usb:2-1.1");
    assert_eq!(uint(&kernel("usb:2-1.1")["over_current_count"]), 0);
    assert!(verdict_of_opt(&adapter, "fault").is_none());
    // `usb2-port1` has no counter file: no key on the hub.
    assert!(!kernel("usb:2-1").contains_key("over_current_count"));

    write_attr(&port, "over_current_count", "2");
    let diff = state.lock().unwrap().refresh();
    assert!(
        diff.verdict_raised
            .iter()
            .any(|c| c.id == "usb:2-1.1" && c.family == Family::Fault),
        "{diff:?}"
    );
    let adapter = entry_by_id(&iface, "usb:2-1.1");
    let v = verdict_of(&adapter, "fault").expect("fault verdict");
    assert_eq!(string(&v["code"]), "over_current");
    assert_eq!(string(&v["severity"]), "warning");
    assert_eq!(string(&v["culprit"]), "unknown");
    assert_eq!(uint(&facts_of(&v)["over_current_count"]), 2);
    assert_eq!(uint(&kernel("usb:2-1.1")["over_current_count"]), 2);

    // Tracking off: a bare manager over the same root never shows a hint.
    write_attr(&port, "over_current_count", "0");
    let mut bare = DeviceManager::with_sysfs(Sysfs::with_root(root.path()));
    bare.refresh();
    write_attr(&port, "over_current_count", "5");
    bare.refresh();
    for s in bare.devices() {
        assert_eq!(s.fault, None, "{}", s.id());
        assert!(
            s.verdicts().iter().all(|v| v.family != Family::Fault),
            "{}",
            s.id()
        );
    }
}

/// A phone on a Type-C port comes back with a new device number while its
/// partner stays attached: a hedged `reenumerated` notice on both the USB
/// entry and the port, and the port's `kernel.reenumeration_count`.
#[test]
fn reenumeration_under_the_partner_raises_a_notice_on_device_and_port() {
    use usbeehive::verdict::Family;

    let root = TempRoot::new("dbus6-fault-reenum");
    write_phone_on_typec_port(root.path());
    let state = make_state(root.path());
    {
        let mut guard = state.lock().unwrap();
        guard.manager.enable_fault_tracking();
        guard.refresh();
    }
    let iface = Devices6Iface {
        state: state.clone(),
    };
    let port_kernel = || section(&entry_by_id(&iface, "typec:port0"), "kernel");
    assert_eq!(uint(&port_kernel()["reenumeration_count"]), 0);
    for id in ["usb:1-1", "typec:port0"] {
        assert!(verdict_of_opt(&entry_by_id(&iface, id), "fault").is_none());
    }

    // Same device, same location, new device number. Never re-run
    // `UsbDeviceFixture::write`: it recreates the driver symlink.
    write_attr(&root.path().join("bus/usb/devices/1-1"), "devnum", "5");
    let diff = state.lock().unwrap().refresh();
    for id in ["usb:1-1", "typec:port0"] {
        assert!(
            diff.verdict_raised
                .iter()
                .any(|c| c.id == id && c.family == Family::Fault),
            "{id}: {diff:?}"
        );
        let v = verdict_of(&entry_by_id(&iface, id), "fault").expect("fault verdict");
        assert_eq!(string(&v["code"]), "reenumerated", "{id}");
        assert_eq!(string(&v["severity"]), "notice", "{id}");
        assert_eq!(string(&v["culprit"]), "unknown", "{id}");
        assert_eq!(uint(&facts_of(&v)["reenumeration_count"]), 1, "{id}");
    }
    assert_eq!(uint(&port_kernel()["reenumeration_count"]), 1);
    // The phone has no port object, so no over-current counter.
    let phone_kernel = section(&entry_by_id(&iface, "usb:1-1"), "kernel");
    assert!(!phone_kernel.contains_key("over_current_count"));
}
