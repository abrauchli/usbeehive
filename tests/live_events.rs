//! Integration tests for Devices6 live events (ROADMAP Phase 8, SC1-SC4).
//!
//! Each test builds a fixture sysfs tree, refreshes a real [`State`] over
//! it, changes the tree, refreshes again and plans the signals of that
//! second refresh with [`emit::plan_v6`] (and [`emit::plan_v5`] where the
//! Devices5 side matters). The contract is
//! `.planning/specs/DBUS-V6-DESIGN-SPEC.md` section 8.
//!
//! Scenarios covered here:
//!
//! - SC1, grouped events: a hub plugged with its children, and a USB 3
//!   dock (a SuperSpeed hub and its USB 2 companion hub on two buses,
//!   behind a Type-C port) plugged and unplugged, each fold into one
//!   `DevicesChanged` event rooted at the dock; Devices5 keeps one signal
//!   per entry; two devices plugged into an unchanged dock stay two groups.
//! - SC2, `reconnected`: a device or the whole dock replugged at the same
//!   location inside one refresh is one `reconnected` event with
//!   `previous_ids`; a replug spread over two refreshes stays a `removed`
//!   then an `added`; a dock whose controller comes back on new bus numbers
//!   pairs into one `reconnected` group naming the old ids, without
//!   re-raising the verdicts those ids carried.
//! - SC3, fault hints: an `OVER_CURRENT_*` uevent note fed through
//!   `State::note_faults` together with the hub port's counter rise
//!   raises one `fault` `over_current` warning counting one event; a
//!   re-enumeration under the attached Type-C partner raises a hedged
//!   `reenumerated` notice, which a partner detach ends without a
//!   `cleared`; a dock without a partner never raises it; a
//!   `DeviceManager` used alone (the CLI) never shows a hint.
//! - SC4, resume: `State::refresh_at` fed a BOOTTIME / MONOTONIC gap marks
//!   the refreshes of the resume window, every `DevicesChanged` of which
//!   carries `reason` `resume` and `notable` false, and raises no fault
//!   around the suspend.
//!
//! Tests that do not test resume refresh on steady synthetic clocks
//! (`State::refresh_at`), so a host suspend during the run cannot flip them.
//!
//! Tests read only `DevicesChanged` events and never assert the total
//! signal count: verdict signals join the same refreshes.

#![cfg(feature = "dbus")]

mod fixture_builder;

use fixture_builder::*;

use std::path::Path;
use std::time::Duration;

use usbeehive::dbus::emit::{self, Origin, Signal};
use usbeehive::dbus::v6::SectionMap;
use usbeehive::dbus::State;
use usbeehive::fault::{OverCurrentNote, PartnerNote};
use usbeehive::sysfs::manager::SnapshotDiff;
use usbeehive::{DeviceManager, Family, Sysfs};
use zbus::OwnedVariant;

// --- fixture helpers -----------------------------------------------------

const HUB_IFACE: &[InterfaceFixture] = &[InterfaceFixture {
    number: 0,
    class: 0x09,
    sub_class: 0,
    protocol: 0,
    driver: "hub",
}];

fn make_state(root: &Path) -> State {
    State::new(DeviceManager::with_sysfs(Sysfs::with_root(root)))
}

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

/// Root hubs `usb1` (USB 2) and `usb2` (SuperSpeed) with one root port
/// each, `usb1-port1` and `usb2-port1`, companions of one receptacle, plus
/// an empty Type-C `port0`.
fn root_hubs(r: &Path) {
    root_hub_pair(r, 1, 2);
    write_typec_port(r, "port0", &[]);
}

/// Root hubs `usb<usb2_bus>` (USB 2) and `usb<ss_bus>` (SuperSpeed), each
/// with a root port 1, the two ports peer-linked as companions of one
/// receptacle. A root hub already on disk is kept as it is.
fn root_hub_pair(r: &Path, usb2_bus: u32, ss_bus: u32) {
    let mut ports = Vec::new();
    for (bus, speed, version, product) in [
        (usb2_bus, 480, " 2.00", 0x0002),
        (ss_bus, 5000, " 3.10", 0x0003),
    ] {
        let hub = format!("usb{bus}");
        if !r.join("bus/usb/devices").join(&hub).exists() {
            root_hub(r, bus, speed, version, product);
        }
        ports.push(write_hub_port(
            r,
            &hub,
            &format!("{bus}-0:1.0"),
            &format!("usb{bus}-port1"),
            "configured",
            "hotplug",
        ));
    }
    link_port_peer(&ports[0], &ports[1]);
    link_port_peer(&ports[1], &ports[0]);
}

/// A plain device at `bus_port`, hung off the hub port `port_dir`.
#[allow(clippy::too_many_arguments)]
fn write_leaf(
    r: &Path,
    bus_port: &str,
    product_name: &str,
    speed_mbps: u32,
    bus_num: u32,
    dev_num: u32,
    class: u8,
    driver: &str,
    port_dir: &Path,
) {
    UsbDeviceFixture {
        bus_port,
        vendor: 0x0B95,
        product: 0x1790 + dev_num as u16,
        product_name,
        manufacturer: "Generic",
        serial: "",
        speed_mbps,
        max_power_ma: 100,
        version: " 2.00",
        device_class: 0x00,
        bus_num,
        dev_num,
        removable: "removable",
        interfaces: &[InterfaceFixture {
            number: 0,
            class,
            sub_class: 0,
            protocol: 0,
            driver,
        }],
    }
    .write(r);
    link_device_port(r, bus_port, port_dir);
}

/// A hub device at `bus_port`, hung off the hub port `port_dir`.
#[allow(clippy::too_many_arguments)]
fn write_hub(
    r: &Path,
    bus_port: &str,
    product_name: &str,
    speed_mbps: u32,
    version: &str,
    bus_num: u32,
    dev_num: u32,
    port_dir: &Path,
) {
    UsbDeviceFixture {
        bus_port,
        vendor: 0x0BDA,
        product: 0x0411,
        product_name,
        manufacturer: "Generic",
        serial: "",
        speed_mbps,
        max_power_ma: 0,
        version,
        device_class: 0x09,
        bus_num,
        dev_num,
        removable: "removable",
        interfaces: HUB_IFACE,
    }
    .write(r);
    link_device_port(r, bus_port, port_dir);
}

fn root_port(r: &Path, bus: u32) -> std::path::PathBuf {
    r.join("bus/usb/devices")
        .join(format!("usb{bus}"))
        .join(format!("{bus}-0:1.0"))
        .join(format!("usb{bus}-port1"))
}

/// A USB 3 dock on root port 1 of both buses: SuperSpeed hub `2-1` with a
/// LAN adapter `2-1.1`, and its USB 2 companion hub `1-1` with a 12 Mbps
/// receiver `1-1.2`.
fn write_dock(r: &Path) {
    write_dock_on(r, 1, 2);
}

/// The dock of [`write_dock`] on root port 1 of buses `usb2_bus` (USB 2
/// half) and `ss_bus` (SuperSpeed half), writing those root hubs and their
/// peer-linked root ports when missing: hubs `<ss>-1` and `<usb2>-1`
/// (devnum 2), LAN adapter `<ss>-1.1` and receiver `<usb2>-1.2` (devnum 3).
fn write_dock_on(r: &Path, usb2_bus: u32, ss_bus: u32) {
    root_hub_pair(r, usb2_bus, ss_bus);
    let ss_hub = format!("{ss_bus}-1");
    let hs_hub = format!("{usb2_bus}-1");
    write_hub(
        r,
        &ss_hub,
        "USB3.1 Hub",
        5000,
        " 3.20",
        ss_bus,
        2,
        &root_port(r, ss_bus),
    );
    write_hub(
        r,
        &hs_hub,
        "USB2.1 Hub",
        480,
        " 2.10",
        usb2_bus,
        2,
        &root_port(r, usb2_bus),
    );
    let ss_port1 = write_hub_port(
        r,
        &ss_hub,
        &format!("{ss_hub}:1.0"),
        &format!("{ss_hub}-port1"),
        "configured",
        "",
    );
    let hs_port2 = write_hub_port(
        r,
        &hs_hub,
        &format!("{hs_hub}:1.0"),
        &format!("{hs_hub}-port2"),
        "configured",
        "",
    );
    write_leaf(
        r,
        &format!("{ss_hub}.1"),
        "USB 10/100/1000 LAN",
        5000,
        ss_bus,
        3,
        0xFF,
        "ax88179_178a",
        &ss_port1,
    );
    write_leaf(
        r,
        &format!("{hs_hub}.2"),
        "Unifying Receiver",
        12,
        usb2_bus,
        3,
        0x03,
        "usbhid",
        &hs_port2,
    );
}

/// A partner on Type-C `port0` whose USB device is the dock's SuperSpeed
/// hub `2-1`.
fn attach_partner(r: &Path) {
    write_typec_partner(r, "port0", "device", &[]);
    link_partner_usb(r, "port0", "2-1");
}

/// Unplug the dock: its four device directories and the `port0` partner.
fn remove_dock(r: &Path) {
    let devices = r.join("bus/usb/devices");
    for bus_port in ["2-1", "1-1", "2-1.1", "1-1.2"] {
        std::fs::remove_dir_all(devices.join(bus_port)).unwrap();
    }
    std::fs::remove_dir_all(r.join("class/typec/port0-partner")).unwrap();
}

/// A state refreshed over the bare tree, then over the attached dock.
fn state_with_dock(r: &Path) -> State {
    root_hubs(r);
    let mut state = make_state(r);
    state.refresh();
    write_dock(r);
    attach_partner(r);
    state.refresh();
    state
}

const DOCK_MEMBERS: [&str; 4] = ["usb:2-1", "usb:1-1", "usb:1-1.2", "usb:2-1.1"];

/// `(kind, root_id, member ids, detail)` of every `DevicesChanged` event in
/// `signals`, in order.
fn devices_changed_events(signals: &[Signal]) -> Vec<(String, String, Vec<String>, SectionMap)> {
    signals
        .iter()
        .filter_map(|s| match s {
            Signal::DevicesChanged {
                kind,
                root_id,
                members,
                detail,
                ..
            } => Some((
                kind.clone(),
                root_id.clone(),
                members.iter().map(|(id, _)| id.clone()).collect(),
                detail.clone(),
            )),
            _ => None,
        })
        .collect()
}

fn string(v: &OwnedVariant) -> String {
    String::try_from(v.try_clone().unwrap()).unwrap()
}

/// `detail.previous_ids` (`as`), `None` when the key is absent.
fn previous_ids(detail: &SectionMap) -> Option<Vec<String>> {
    detail
        .get("previous_ids")
        .map(|v| Vec::<String>::try_from(v.try_clone().unwrap()).unwrap())
}

/// Rewrite the `devnum` of the device at `bus_port`, as a replug at the
/// same location does.
fn bump_devnum(r: &Path, bus_port: &str, dev_num: u32) {
    write_attr(
        &r.join("bus/usb/devices").join(bus_port),
        "devnum",
        &dev_num.to_string(),
    );
}

/// A state whose last refresh saw the dock already attached, so the next
/// refresh diffs against a baseline that holds it.
fn baseline_with_dock(r: &Path) -> State {
    let mut state = state_with_dock(r);
    state.refresh();
    state
}

fn boolean(v: &OwnedVariant) -> bool {
    bool::try_from(v.try_clone().unwrap()).unwrap()
}

fn uint(v: &OwnedVariant) -> u32 {
    u32::try_from(v.try_clone().unwrap()).unwrap()
}

/// One `VerdictChanged` of family `fault`, decoded.
#[derive(Debug)]
struct FaultChange {
    id: String,
    change: String,
    code: String,
    severity: String,
    summary: String,
    facts: std::collections::HashMap<String, OwnedVariant>,
}

/// Every `VerdictChanged` of family `fault` in `signals`, in order.
fn fault_changes(signals: &[Signal]) -> Vec<FaultChange> {
    signals
        .iter()
        .filter_map(|s| match s {
            Signal::VerdictChanged {
                id,
                family,
                change,
                verdict,
            } if family == "fault" => Some(FaultChange {
                id: id.clone(),
                change: change.clone(),
                code: string(&verdict["code"]),
                severity: string(&verdict["severity"]),
                summary: string(&verdict["summary"]),
                facts: std::collections::HashMap::try_from(verdict["facts"].try_clone().unwrap())
                    .unwrap(),
            }),
            _ => None,
        })
        .collect()
}

/// `(CLOCK_BOOTTIME, CLOCK_MONOTONIC)` in seconds, for `State::refresh_at`.
fn clocks(boot: f64, mono: f64) -> (Duration, Duration) {
    (Duration::from_secs_f64(boot), Duration::from_secs_f64(mono))
}

/// Synthetic clocks with no suspend: both advance 1.5 s per refresh, so a
/// host suspend during the test run cannot turn a refresh into a resume.
struct Steady(f64);

impl Steady {
    fn new() -> Self {
        Steady(100.0)
    }

    /// Refresh `state` at the next steady sample.
    fn refresh(&mut self, state: &mut State) -> SnapshotDiff {
        self.0 += 1.5;
        let diff = state.refresh_at(clocks(self.0, self.0));
        assert!(!state.resumed);
        diff
    }
}

/// A dock with its Type-C partner and a fresh state that has refreshed it
/// twice on steady clocks, so the next refresh diffs against a primed
/// baseline.
fn primed_dock(r: &Path, partner: bool, steady: &mut Steady) -> State {
    root_hubs(r);
    write_dock(r);
    if partner {
        attach_partner(r);
    }
    let mut state = make_state(r);
    steady.refresh(&mut state);
    steady.refresh(&mut state);
    state
}

/// Whether the entry `id` of the current snapshot carries a `fault` verdict.
fn has_fault_verdict(state: &State, id: &str) -> bool {
    state
        .manager
        .devices()
        .iter()
        .find(|s| s.id() == id)
        .unwrap_or_else(|| panic!("no entry {id}"))
        .verdicts()
        .iter()
        .any(|v| v.family == Family::Fault)
}

/// Write the lifetime over-current counter of the hub port `port_dir`.
fn write_over_current(port_dir: &Path, count: u32) {
    write_attr(port_dir, "over_current_count", &count.to_string());
}

/// The port `2-1-port1` of the dock's SuperSpeed hub, where `2-1.1` hangs.
fn dock_ss_port1(r: &Path) -> std::path::PathBuf {
    r.join("bus/usb/devices/2-1/2-1:1.0/2-1-port1")
}

// --- SC1: grouped DevicesChanged ------------------------------------------

#[test]
fn hub_with_two_children_adds_as_one_group() {
    let root = TempRoot::new("live-hub");
    let r = root.path();
    root_hubs(r);
    let mut state = make_state(r);
    state.refresh();

    write_hub(
        r,
        "2-1",
        "USB3.1 Hub",
        5000,
        " 3.10",
        2,
        2,
        &root_port(r, 2),
    );
    let p1 = write_hub_port(r, "2-1", "2-1:1.0", "2-1-port1", "configured", "");
    let p2 = write_hub_port(r, "2-1", "2-1:1.0", "2-1-port2", "configured", "");
    write_leaf(r, "2-1.1", "Disk", 5000, 2, 3, 0x08, "uas", &p1);
    write_leaf(r, "2-1.2", "Keyboard", 12, 2, 4, 0x03, "usbhid", &p2);
    let diff = state.refresh();

    let signals = emit::plan_v6(&state, &diff, Origin::Hotplug);
    let events = devices_changed_events(&signals);
    let added: Vec<_> = events.iter().filter(|e| e.0 == "added").collect();
    assert_eq!(added.len(), 1, "{events:?}");
    let (_, root_id, members, detail) = added[0];
    assert_eq!(root_id, "usb:2-1");
    assert_eq!(members, &["usb:2-1", "usb:2-1.1", "usb:2-1.2"]);
    assert!(boolean(&detail["notable"]));
    assert_eq!(string(&detail["reason"]), "hotplug");
}

#[test]
fn usb3_dock_on_two_buses_adds_as_one_group() {
    let root = TempRoot::new("live-dock-add");
    let r = root.path();
    root_hubs(r);
    let mut state = make_state(r);
    state.refresh();

    write_dock(r);
    attach_partner(r);
    let diff = state.refresh();

    let signals = emit::plan_v6(&state, &diff, Origin::Hotplug);
    let events = devices_changed_events(&signals);
    let added: Vec<_> = events.iter().filter(|e| e.0 == "added").collect();
    assert_eq!(added.len(), 1, "{events:?}");
    assert_eq!(added[0].1, "usb:2-1");
    assert_eq!(added[0].2, DOCK_MEMBERS);
    for e in events.iter().filter(|e| e.0 != "added") {
        assert_eq!((e.0.as_str(), e.1.as_str()), ("changed", "typec:port0"));
        assert_eq!(e.2, ["typec:port0"]);
    }

    // Devices5 keeps one DeviceAdded per entry.
    let v5 = emit::plan_v5(state.manager.devices(), &diff);
    let mut v5_added: Vec<&str> = v5
        .iter()
        .filter_map(|s| match s {
            Signal::DeviceAdded { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect();
    v5_added.sort_unstable();
    let mut want = DOCK_MEMBERS;
    want.sort_unstable();
    assert_eq!(v5_added, want);
}

#[test]
fn usb3_dock_unplug_removes_as_one_group() {
    let root = TempRoot::new("live-dock-remove");
    let r = root.path();
    let mut state = state_with_dock(r);

    remove_dock(r);
    let diff = state.refresh();

    let signals = emit::plan_v6(&state, &diff, Origin::Hotplug);
    let removed: Vec<_> = signals
        .iter()
        .filter_map(|s| match s {
            Signal::DevicesChanged {
                kind,
                root_id,
                members,
                ..
            } if kind == "removed" => Some((root_id, members)),
            _ => None,
        })
        .collect();
    assert_eq!(removed.len(), 1, "{signals:?}");
    let (root_id, members) = removed[0];
    assert_eq!(root_id, "usb:2-1");
    let ids: Vec<&str> = members.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, DOCK_MEMBERS);
    for (id, headline) in members {
        let prior = state
            .prior
            .summaries
            .iter()
            .find(|s| &s.id() == id)
            .unwrap();
        assert_eq!(headline, &prior.headline, "{id}");
    }

    // Devices5 keeps one DeviceRemoved per entry.
    let v5 = emit::plan_v5(state.manager.devices(), &diff);
    let mut v5_removed: Vec<&str> = v5
        .iter()
        .filter_map(|s| match s {
            Signal::DeviceRemoved { id } => Some(id.as_str()),
            _ => None,
        })
        .collect();
    v5_removed.sort_unstable();
    let mut want = DOCK_MEMBERS;
    want.sort_unstable();
    assert_eq!(v5_removed, want);
}

#[test]
fn two_devices_into_an_unchanged_dock_are_two_groups() {
    let root = TempRoot::new("live-dock-siblings");
    let r = root.path();
    let mut state = state_with_dock(r);

    let p2 = write_hub_port(r, "2-1", "2-1:1.0", "2-1-port2", "configured", "");
    let p3 = write_hub_port(r, "2-1", "2-1:1.0", "2-1-port3", "configured", "");
    write_leaf(r, "2-1.2", "Disk", 5000, 2, 4, 0x08, "uas", &p2);
    write_leaf(
        r,
        "2-1.3",
        "Card Reader",
        5000,
        2,
        5,
        0x08,
        "usb-storage",
        &p3,
    );
    let diff = state.refresh();

    let signals = emit::plan_v6(&state, &diff, Origin::Hotplug);
    let events = devices_changed_events(&signals);
    let added: Vec<(&str, &[String])> = events
        .iter()
        .filter(|e| e.0 == "added")
        .map(|e| (e.1.as_str(), e.2.as_slice()))
        .collect();
    assert_eq!(added.len(), 2, "{events:?}");
    assert_eq!(added[0].0, "usb:2-1.2");
    assert_eq!(added[0].1, ["usb:2-1.2"]);
    assert_eq!(added[1].0, "usb:2-1.3");
    assert_eq!(added[1].1, ["usb:2-1.3"]);
}

// --- SC2: reconnected -----------------------------------------------------

#[test]
fn replug_inside_one_refresh_is_one_reconnected_event() {
    let root = TempRoot::new("live-replug");
    let r = root.path();
    let mut state = baseline_with_dock(r);

    bump_devnum(r, "2-1.1", 9);
    let diff = state.refresh();

    let signals = emit::plan_v6(&state, &diff, Origin::Hotplug);
    let events = devices_changed_events(&signals);
    let naming: Vec<_> = events
        .iter()
        .filter(|e| e.2.iter().any(|id| id == "usb:2-1.1"))
        .collect();
    assert_eq!(naming.len(), 1, "{events:?}");
    let (kind, root_id, members, detail) = naming[0];
    assert_eq!(kind, "reconnected");
    assert_eq!(root_id, "usb:2-1.1");
    assert_eq!(members, &["usb:2-1.1"]);
    assert_eq!(previous_ids(detail).unwrap(), ["usb:2-1.1"]);
    assert!(!boolean(&detail["notable"]));
    assert_eq!(string(&detail["reason"]), "hotplug");
    assert_eq!(events.iter().filter(|e| e.0 == "reconnected").count(), 1);
}

#[test]
fn dock_replug_inside_one_refresh_is_one_reconnected_group() {
    let root = TempRoot::new("live-dock-replug");
    let r = root.path();
    let mut state = baseline_with_dock(r);

    for (bus_port, dev_num) in [("2-1", 6), ("1-1", 6), ("2-1.1", 7), ("1-1.2", 7)] {
        bump_devnum(r, bus_port, dev_num);
    }
    let diff = state.refresh();

    let signals = emit::plan_v6(&state, &diff, Origin::Hotplug);
    let events = devices_changed_events(&signals);
    let naming: Vec<_> = events
        .iter()
        .filter(|e| e.2.iter().any(|id| DOCK_MEMBERS.contains(&id.as_str())))
        .collect();
    assert_eq!(naming.len(), 1, "{events:?}");
    let (kind, root_id, members, detail) = naming[0];
    assert_eq!(kind, "reconnected");
    assert_eq!(root_id, "usb:2-1");
    assert_eq!(members, &DOCK_MEMBERS);
    assert_eq!(previous_ids(detail).unwrap(), *members);
    assert!(!boolean(&detail["notable"]));
}

#[test]
fn replug_across_two_refreshes_is_removed_then_added() {
    let root = TempRoot::new("live-replug-two");
    let r = root.path();
    let mut state = baseline_with_dock(r);

    remove_dock(r);
    let diff = state.refresh();
    let events = devices_changed_events(&emit::plan_v6(&state, &diff, Origin::Hotplug));
    let removed: Vec<_> = events.iter().filter(|e| e.0 == "removed").collect();
    assert_eq!(removed.len(), 1, "{events:?}");
    assert_eq!(removed[0].1, "usb:2-1");
    assert!(events.iter().all(|e| e.0 != "reconnected"), "{events:?}");
    assert!(events.iter().all(|e| previous_ids(&e.3).is_none()));

    write_dock(r);
    attach_partner(r);
    let diff = state.refresh();
    let events = devices_changed_events(&emit::plan_v6(&state, &diff, Origin::Hotplug));
    let added: Vec<_> = events.iter().filter(|e| e.0 == "added").collect();
    assert_eq!(added.len(), 1, "{events:?}");
    assert_eq!(added[0].1, "usb:2-1");
    assert_eq!(added[0].2, DOCK_MEMBERS);
    assert!(events.iter().all(|e| e.0 != "reconnected"), "{events:?}");
}

#[test]
fn dock_returning_on_new_buses_is_one_reconnected_group() {
    let root = TempRoot::new("live-dock-new-bus");
    let r = root.path();
    let mut state = baseline_with_dock(r);
    // Bus-powered hubs carry a `hub_power` verdict, which must not be
    // raised again on the new ids.
    for hub in ["2-1", "1-1"] {
        write_bm_attributes(r, hub, 0xa0);
    }
    state.refresh();

    // The dock's own controller (buses 1 and 2 here) goes away with its
    // root hubs and comes back as buses 3 and 4, all inside one refresh.
    remove_dock(r);
    for root_hub in ["usb1", "usb2"] {
        std::fs::remove_dir_all(r.join("bus/usb/devices").join(root_hub)).unwrap();
    }
    write_dock_on(r, 3, 4);
    for hub in ["4-1", "3-1"] {
        write_bm_attributes(r, hub, 0xa0);
    }
    write_typec_partner(r, "port0", "device", &[]);
    link_partner_usb(r, "port0", "4-1");
    let diff = state.refresh();

    let signals = emit::plan_v6(&state, &diff, Origin::Hotplug);
    let events = devices_changed_events(&signals);
    let new_members = ["usb:4-1", "usb:3-1", "usb:3-1.2", "usb:4-1.1"];
    let reconnected: Vec<_> = events.iter().filter(|e| e.0 == "reconnected").collect();
    assert_eq!(reconnected.len(), 1, "{events:?}");
    let (_, root_id, members, detail) = reconnected[0];
    assert_eq!(root_id, "usb:4-1");
    assert_eq!(members, &new_members);
    assert_eq!(previous_ids(detail).unwrap(), DOCK_MEMBERS);
    assert!(!boolean(&detail["notable"]));
    for e in events.iter().filter(|e| e.0 == "removed" || e.0 == "added") {
        assert!(
            !e.2
                .iter()
                .any(|id| DOCK_MEMBERS.contains(&id.as_str()) || new_members.contains(&id.as_str())),
            "{events:?}"
        );
    }

    // No `raised` on a new id repeats a verdict its previous id carried.
    let carried = |new_id: &str| {
        let prev = DOCK_MEMBERS[new_members.iter().position(|m| *m == new_id).unwrap()];
        state
            .prior
            .summaries
            .iter()
            .find(|s| s.id() == prev)
            .unwrap()
            .verdicts()
            .into_iter()
            .map(|v| {
                (
                    v.family.wire_token().to_string(),
                    v.code.to_string(),
                    v.severity.wire_token().unwrap_or("unknown").to_string(),
                )
            })
            .collect::<Vec<_>>()
    };
    let before: usize = new_members.iter().map(|id| carried(id).len()).sum();
    assert!(before > 0, "the dock carries verdicts to compare");
    for s in &signals {
        let Signal::VerdictChanged {
            id,
            family,
            change,
            verdict,
        } = s
        else {
            continue;
        };
        if change != "raised" || !new_members.contains(&id.as_str()) {
            continue;
        }
        let key = (
            family.clone(),
            string(&verdict["code"]),
            string(&verdict["severity"]),
        );
        assert!(!carried(id).contains(&key), "{id} re-raised {key:?}");
    }
}

// --- SC4: resume ----------------------------------------------------------

#[test]
fn resumed_refresh_reports_reason_resume_and_nothing_notable() {
    let root = TempRoot::new("live-resume");
    let r = root.path();
    let mut state = primed_dock(r, true, &mut Steady::new());

    // Slept 60 s between this refresh and the last one (BOOTTIME 103 s).
    for (bus_port, dev_num) in [("2-1", 6), ("1-1", 6), ("2-1.1", 7), ("1-1.2", 7)] {
        bump_devnum(r, bus_port, dev_num);
    }
    let diff = state.refresh_at(clocks(165.0, 105.0));
    assert!(state.resumed);
    let events = devices_changed_events(&emit::plan_v6(&state, &diff, Origin::Hotplug));
    let reconnected: Vec<_> = events.iter().filter(|e| e.0 == "reconnected").collect();
    assert_eq!(reconnected.len(), 1, "{events:?}");
    assert_eq!(reconnected[0].1, "usb:2-1");
    for (kind, _, _, detail) in &events {
        assert_eq!(string(&detail["reason"]), "resume", "{kind}");
        assert!(!boolean(&detail["notable"]), "{kind}");
    }

    // A removal while still inside the window: `resume`, not notable.
    remove_dock(r);
    let diff = state.refresh_at(clocks(170.0, 110.0));
    assert!(state.resumed);
    let events = devices_changed_events(&emit::plan_v6(&state, &diff, Origin::Hotplug));
    let removed: Vec<_> = events.iter().filter(|e| e.0 == "removed").collect();
    assert_eq!(removed.len(), 1, "{events:?}");
    assert_eq!(removed[0].1, "usb:2-1");
    for (kind, _, _, detail) in &events {
        assert_eq!(string(&detail["reason"]), "resume", "{kind}");
        assert!(!boolean(&detail["notable"]), "{kind}");
    }
}

// --- SC3: fault hints -----------------------------------------------------

#[test]
fn over_current_uevent_raises_a_warning_fault() {
    let root = TempRoot::new("live-over-current");
    let r = root.path();
    root_hubs(r);
    write_dock(r);
    attach_partner(r);
    // A lifetime count from before the daemon started: never a fault.
    write_over_current(&dock_ss_port1(r), 2);
    let mut steady = Steady::new();
    let mut state = make_state(r);
    steady.refresh(&mut state);
    steady.refresh(&mut state);

    // The uevent and the counter rise are one event (D-18).
    state.note_faults([OverCurrentNote::from_uevent(
        "/devices/pci0000:00/0000:00:14.0/usb2/2-1/2-1:1.0/2-1-port1",
        "3",
    )
    .unwrap()]);
    write_over_current(&dock_ss_port1(r), 3);
    let diff = steady.refresh(&mut state);
    let faults = fault_changes(&emit::plan_v6(&state, &diff, Origin::Hotplug));
    assert_eq!(faults.len(), 1, "{faults:?}");
    let f = &faults[0];
    assert_eq!(
        (
            f.id.as_str(),
            f.change.as_str(),
            f.code.as_str(),
            f.severity.as_str()
        ),
        ("usb:2-1.1", "raised", "over_current", "warning")
    );
    assert_eq!(uint(&f.facts["over_current_count"]), 1);

    // A note for a port with no counter file: a known connection with no
    // baseline counts one.
    state.note_faults([OverCurrentNote::from_uevent("1-1-port2", "7").unwrap()]);
    let diff = steady.refresh(&mut state);
    let faults = fault_changes(&emit::plan_v6(&state, &diff, Origin::Hotplug));
    assert_eq!(faults.len(), 1, "{faults:?}");
    let f = &faults[0];
    assert_eq!(
        (f.id.as_str(), f.change.as_str(), f.code.as_str()),
        ("usb:1-1.2", "raised", "over_current")
    );
    assert_eq!(uint(&f.facts["over_current_count"]), 1);
}

#[test]
fn reenumeration_under_an_attached_partner_raises_a_hedged_notice() {
    let root = TempRoot::new("live-reenumerated");
    let r = root.path();
    let mut steady = Steady::new();
    let mut state = primed_dock(r, true, &mut steady);

    bump_devnum(r, "2-1.1", 9);
    let diff = steady.refresh(&mut state);
    let faults = fault_changes(&emit::plan_v6(&state, &diff, Origin::Hotplug));
    let mut ids: Vec<&str> = faults.iter().map(|f| f.id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(ids, ["typec:port0", "usb:2-1.1"], "{faults:?}");
    for f in &faults {
        assert_eq!(
            (f.change.as_str(), f.code.as_str(), f.severity.as_str()),
            ("raised", "reenumerated", "notice"),
            "{f:?}"
        );
        assert!(
            f.summary.contains("re-established during this session"),
            "{f:?}"
        );
        assert_eq!(uint(&f.facts["reenumeration_count"]), 1, "{f:?}");
    }
}

#[test]
fn dock_replugged_inside_one_window_raises_no_fault() {
    let root = TempRoot::new("live-partner-replug");
    let r = root.path();
    let mut steady = Steady::new();
    let mut state = primed_dock(r, true, &mut steady);

    // The partner went and came back between two refreshes: its uevents
    // reach the tracker, every dock device has a new number.
    state.note_faults([
        PartnerNote::from_uevent("typec_partner", "port0-partner").unwrap(),
        PartnerNote::from_uevent("typec_partner", "port0-partner").unwrap(),
    ]);
    for (bus_port, dev_num) in [("2-1", 6), ("1-1", 6), ("2-1.1", 7), ("1-1.2", 7)] {
        bump_devnum(r, bus_port, dev_num);
    }
    let diff = steady.refresh(&mut state);
    let signals = emit::plan_v6(&state, &diff, Origin::Hotplug);
    assert!(fault_changes(&signals).is_empty(), "{signals:?}");
    for id in DOCK_MEMBERS.iter().copied().chain(["typec:port0"]) {
        assert!(!has_fault_verdict(&state, id), "{id}");
    }
}

/// The same replug seen first by a refresh that nobody handed the notes to
/// (a D-Bus `Refresh` ahead of the hot-plug loop): the state drains the
/// watcher's channel itself.
#[test]
fn a_refresh_applies_the_partner_notes_waiting_in_the_channel() {
    let root = TempRoot::new("live-partner-channel");
    let r = root.path();
    let mut steady = Steady::new();
    let mut state = primed_dock(r, true, &mut steady);
    let (tx, rx) = std::sync::mpsc::sync_channel(8);
    state.set_fault_notes(rx);

    for _ in 0..2 {
        let note = PartnerNote::from_uevent("typec_partner", "port0-partner").unwrap();
        tx.try_send(note.into()).unwrap();
    }
    for (bus_port, dev_num) in [("2-1", 6), ("1-1", 6), ("2-1.1", 7), ("1-1.2", 7)] {
        bump_devnum(r, bus_port, dev_num);
    }
    let diff = steady.refresh(&mut state);
    let signals = emit::plan_v6(&state, &diff, Origin::Method);
    assert!(fault_changes(&signals).is_empty(), "{signals:?}");
    for id in DOCK_MEMBERS.iter().copied().chain(["typec:port0"]) {
        assert!(!has_fault_verdict(&state, id), "{id}");
    }
}

#[test]
fn usb_a_dock_never_raises_reenumerated() {
    let root = TempRoot::new("live-usb-a-dock");
    let r = root.path();
    let mut steady = Steady::new();
    let mut state = primed_dock(r, false, &mut steady);

    bump_devnum(r, "2-1.1", 9);
    let diff = steady.refresh(&mut state);
    let signals = emit::plan_v6(&state, &diff, Origin::Hotplug);
    assert!(fault_changes(&signals).is_empty(), "{signals:?}");
    // A reconnect event only.
    let events = devices_changed_events(&signals);
    let reconnected: Vec<_> = events.iter().filter(|e| e.0 == "reconnected").collect();
    assert_eq!(reconnected.len(), 1, "{events:?}");
    assert_eq!(reconnected[0].1, "usb:2-1.1");
    assert!(!has_fault_verdict(&state, "usb:2-1.1"));
}

#[test]
fn partner_detach_ends_a_fault_without_cleared() {
    let root = TempRoot::new("live-partner-detach");
    let r = root.path();
    let mut steady = Steady::new();
    let mut state = primed_dock(r, true, &mut steady);
    bump_devnum(r, "2-1.1", 9);
    let diff = steady.refresh(&mut state);
    assert_eq!(
        fault_changes(&emit::plan_v6(&state, &diff, Origin::Hotplug)).len(),
        2
    );
    assert!(has_fault_verdict(&state, "typec:port0"));

    // Only the partner goes; the dock's USB devices stay.
    std::fs::remove_dir_all(r.join("class/typec/port0-partner")).unwrap();
    let diff = steady.refresh(&mut state);
    let signals = emit::plan_v6(&state, &diff, Origin::Hotplug);
    assert!(fault_changes(&signals).is_empty(), "{signals:?}");
    assert!(!has_fault_verdict(&state, "typec:port0"));
    assert!(!has_fault_verdict(&state, "usb:2-1.1"));
}

#[test]
fn no_hint_without_fault_tracking() {
    let root = TempRoot::new("live-cli");
    let r = root.path();
    root_hubs(r);
    write_dock(r);
    attach_partner(r);
    write_over_current(&dock_ss_port1(r), 0);
    // The CLI path: a DeviceManager with no State around it.
    let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(r));
    mgr.refresh();
    mgr.refresh();

    mgr.note_fault(OverCurrentNote::from_uevent("2-1-port1", "3").unwrap());
    write_over_current(&dock_ss_port1(r), 3);
    bump_devnum(r, "2-1.1", 9);
    mgr.refresh();
    for s in mgr.devices() {
        assert_eq!(s.fault, None, "{}", s.id());
        assert!(
            s.verdicts().iter().all(|v| v.family != Family::Fault),
            "{}",
            s.id()
        );
    }
}

#[test]
fn no_fault_hint_around_suspend_and_resume() {
    let root = TempRoot::new("live-suspend");
    let r = root.path();
    root_hubs(r);
    write_dock(r);
    attach_partner(r);
    write_over_current(&dock_ss_port1(r), 0);
    let mut state = make_state(r);

    // Awake: steady clocks.
    state.refresh_at(clocks(100.0, 100.0));
    assert!(!state.resumed);
    state.refresh_at(clocks(101.5, 101.5));
    assert!(!state.resumed);

    // Slept 60 s. Inside the resume window a counter rise, a re-enumeration
    // under the attached partner and a queued uevent note raise nothing.
    let assert_quiet_resume = |state: &State, diff: &SnapshotDiff| {
        assert!(state.resumed);
        let signals = emit::plan_v6(state, diff, Origin::Hotplug);
        assert!(fault_changes(&signals).is_empty(), "{signals:?}");
        let events = devices_changed_events(&signals);
        for (kind, _, _, detail) in &events {
            assert_eq!(string(&detail["reason"]), "resume", "{kind}");
            assert!(!boolean(&detail["notable"]), "{kind}");
        }
        events
    };
    write_over_current(&dock_ss_port1(r), 4);
    let diff = state.refresh_at(clocks(163.5, 103.5));
    assert_quiet_resume(&state, &diff);

    write_over_current(&dock_ss_port1(r), 5);
    bump_devnum(r, "2-1.1", 9);
    state.note_faults([OverCurrentNote::from_uevent("2-1-port1", "5").unwrap()]);
    let diff = state.refresh_at(clocks(168.5, 108.5));
    let events = assert_quiet_resume(&state, &diff);
    assert!(
        events
            .iter()
            .any(|e| e.0 == "reconnected" && e.1 == "usb:2-1.1"),
        "{events:?}"
    );
    for id in ["usb:2-1.1", "typec:port0"] {
        assert!(!has_fault_verdict(&state, id), "{id}");
    }

    // After the window the resume rebased the baseline: a new rise counts
    // one event.
    write_over_current(&dock_ss_port1(r), 6);
    let diff = state.refresh_at(clocks(175.5, 115.5));
    assert!(!state.resumed);
    let faults = fault_changes(&emit::plan_v6(&state, &diff, Origin::Hotplug));
    assert_eq!(faults.len(), 1, "{faults:?}");
    let f = &faults[0];
    assert_eq!(
        (
            f.id.as_str(),
            f.change.as_str(),
            f.code.as_str(),
            f.severity.as_str()
        ),
        ("usb:2-1.1", "raised", "over_current", "warning")
    );
    assert_eq!(uint(&f.facts["over_current_count"]), 1);
}
