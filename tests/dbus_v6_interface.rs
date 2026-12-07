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
use zbus::zvariant::{OwnedValue, Type};
use zbus::DBusError;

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
fn dict(v: &OwnedValue) -> HashMap<String, OwnedValue> {
    HashMap::try_from(v.try_clone().unwrap()).unwrap()
}

fn section(e: &Entry, name: &str) -> HashMap<String, OwnedValue> {
    dict(
        e.sections
            .get(name)
            .unwrap_or_else(|| panic!("no {name} section")),
    )
}

fn string(v: &OwnedValue) -> String {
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

    assert_eq!(usbeehive::dbus::v6::SCHEMA_VERSION, 1);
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
fn verdicts(e: &Entry) -> Vec<HashMap<String, OwnedValue>> {
    let list = e.sections.get("verdicts").expect("no verdicts section");
    let list: Vec<OwnedValue> = Vec::try_from(list.try_clone().unwrap()).unwrap();
    list.iter().map(dict).collect()
}

fn verdict_of(e: &Entry, family: &str) -> Option<HashMap<String, OwnedValue>> {
    verdicts(e)
        .into_iter()
        .find(|v| string(&v["family"]) == family)
}

fn uint(v: &OwnedValue) -> u32 {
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
    // Facts asserted by key: 03-07 adds hub facts next to these.
    let facts = dict(&v["facts"]);
    assert_eq!(uint(&facts["negotiated_mbps"]), 480);
    assert_eq!(uint(&facts["capable_mbps"]), 5000);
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

fn verdict_of_opt(e: &Entry, family: &str) -> Option<HashMap<String, OwnedValue>> {
    e.sections.get("verdicts")?;
    verdict_of(e, family)
}

fn boolean(v: &OwnedValue) -> bool {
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
   Full structured snapshot as JSON, mirroring CLI `--json`. Diagnostic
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
