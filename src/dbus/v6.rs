//! The `org.usbeehive.Devices6` interface: a typed core plus sections.
//!
//! The wire contract is `.planning/specs/DBUS-V6-DESIGN-SPEC.md`: one entry
//! is `(ssssssa{sv})` (spec 2.1), the `a{sv}` maps a section name to its
//! value, a section is left out when it would be empty (2.2), and every enum
//! is a token from the spec's section 4 tables, produced by an explicit
//! `match` (never `Debug`). Methods, properties and their
//! `EmitsChangedSignal` annotations follow spec 2.3 and 11.
//!
//! Devices6 is served next to the frozen Devices5 on the same object path
//! (spec 10). Both read the one [`State`]: one snapshot, one refresh.
//!
//! # Adding a section
//!
//! A section is one file under `src/dbus/v6/` with one builder
//! `fn(&DeviceSummary, &BuildContext<'_>) -> Option<(&'static str, SectionMap)>`
//! and one line in `SECTION_BUILDERS`. Its name joins [`FEATURES`] once
//! the daemon populates it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use zbus::object_server::SignalEmitter;
use zbus::{Array, Dict, OwnedVariant, Type, Variant};

use super::{emit, State};
use crate::summary::{BuildContext, Category, DeviceSummary, Status};
use crate::topology::Topology;

mod battery;
mod cable;
mod display;
mod identity;
mod kernel;
mod link;
mod network;
mod power;
mod sources;
mod topology;
mod trust;
mod typec;
mod verdicts;

pub use verdicts::verdict_map;

/// The section map of one entry, and the `a{sv}` of every non-list
/// section.
pub type SectionMap = BTreeMap<String, OwnedVariant>;

/// One Devices6 entry, signature `(ssssssa{sv})` (spec 2.1). The core never
/// gains a field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct Entry {
    /// Stable identifier, unique within a snapshot (`usb:<bus_port>`,
    /// `typec:<port_name>`).
    pub id: String,
    /// Entry kind, a token from spec table 4.1.
    pub category: String,
    /// Connection and power-flow state, a token from spec table 4.2.
    pub status: String,
    /// Single-line display title. Untrusted plain text.
    pub headline: String,
    /// Single-line display subtitle, may be empty. Untrusted plain text.
    pub subtitle: String,
    /// freedesktop icon name.
    pub icon: String,
    /// Section name to that section's value (spec 2.2).
    pub sections: SectionMap,
}

/// Convert `v` to an [`OwnedVariant`], or `None` when it cannot be owned.
///
/// [`Variant::try_into_owned`] can only fail for a file descriptor the
/// process cannot duplicate; the daemon never builds one, but a failure
/// drops the key or section (absence means unknown) instead of panicking.
pub(crate) fn ov<'a>(v: impl Into<Variant<'a>>) -> Option<OwnedVariant> {
    v.into().try_into_owned().ok()
}

/// Insert `value` under `key` in a section map; a value that cannot be
/// owned leaves the key out (absence means unknown).
pub(crate) fn put<'a>(map: &mut SectionMap, key: &str, value: impl Into<Variant<'a>>) {
    if let Some(v) = ov(value) {
        map.insert(key.to_string(), v);
    }
}

/// An `aa{sv}` list of `items`, in order. An empty list is a real value
/// (spec `trust.flags`: "read, nothing to flag").
pub(crate) fn dict_list(items: Vec<SectionMap>) -> Option<OwnedVariant> {
    let mut list = Array::new(<SectionMap as Type>::SIGNATURE);
    for item in items {
        append_or_report(&mut list, Variant::Dict(Dict::from(item)), "dict_list");
    }
    ov(Variant::Array(list))
}

/// Append `element` to `list`. The element signature matches by
/// construction, so a mismatch is a bug: it panics in debug builds and is
/// logged (the element dropped) in release builds, never silently lost.
pub(crate) fn append_or_report<'a>(list: &mut Array<'a>, element: Variant<'a>, context: &str) {
    if let Err(e) = list.append(element) {
        if cfg!(debug_assertions) {
            panic!("{context}: element does not match the array signature: {e}");
        }
        eprintln!("usbeehive: {context}: dropped an array element: {e}");
    }
}

/// A section builder: the section name and its map, or `None` when the
/// entry has no such section. An empty map is dropped as well.
type SectionBuilder = fn(&DeviceSummary, &BuildContext<'_>) -> Option<(&'static str, SectionMap)>;

/// Every `a{sv}` section builder, in publication order (D-13). The
/// `verdicts` section is not listed: [`entries`] appends it to every entry
/// from [`DeviceSummary::verdicts`].
pub(crate) const SECTION_BUILDERS: &[SectionBuilder] = &[
    identity::identity,
    link::link,
    topology::topology,
    power::power,
    typec::typec,
    cable::cable,
    trust::trust,
    network::network,
    kernel::kernel,
    battery::battery,
    display::display,
    sources::sources,
];

/// Section and capability names this daemon populates (spec 2.3
/// `Features`): the populated sections, then one `verdict:<family>` name
/// per verdict family with a producer (D-23), then the entry kinds beyond
/// USB and Type-C (`thunderbolt`: `tb:` entries with Thunderbolt link and
/// chain keys). Lists only what is populated; Phases 4, 5, 7 and 8 append
/// their section (`battery`, `display`) and `verdict:<family>` names here,
/// and Phase 9 lists `sources` (each labeled fact's origin, spec 4.21)
/// right after `verdicts`.
///
/// Capability names sit between the sections and the verdict families.
/// `ethtool` means the daemon was built with the `ethtool` feature, so
/// `network.adapter_max_mbps` and `below_adapter_maximum` can appear.
/// `Features` is constant, so it cannot say whether the probe works on
/// this host (a kernel without the `ethtool` netlink family still leaves
/// the maximum out).
pub const FEATURES: &[&str] = &[
    "identity",
    "link",
    "topology",
    "power",
    "typec",
    "cable",
    "trust",
    "network",
    "kernel",
    "battery",
    "display",
    "verdicts",
    "sources",
    #[cfg(feature = "ethtool")]
    "ethtool",
    "verdict:charging",
    "verdict:data_rate",
    "verdict:data_link",
    "verdict:cable_trust",
    "verdict:network",
    "verdict:fault",
    "verdict:hub_power",
    "verdict:display",
    "thunderbolt",
];

/// The `Features` property: [`FEATURES`], plus the capability name `drm`
/// when built with the `drm` feature (the live display mode is read).
pub fn feature_names() -> Vec<&'static str> {
    let mut names = FEATURES.to_vec();
    if cfg!(feature = "drm") {
        names.push("drm");
    }
    names
}

/// The `Features` this daemon reports: [`feature_names`], then the name
/// databases its manager loaded at start (D-25): `usb_ids` for a system
/// `usb.ids` file, `cable_fingerprints` for a user's cable fingerprints
/// file. Constant for the daemon's lifetime.
pub fn runtime_features(names: &crate::usbids::NameDb) -> Vec<String> {
    let mut out: Vec<String> = feature_names().into_iter().map(String::from).collect();
    if names.has_usb_ids() {
        out.push("usb_ids".into());
    }
    if names.has_fingerprints() {
        out.push("cable_fingerprints".into());
    }
    out
}

/// Additive-revision counter of this interface (spec 2.3 `SchemaVersion`).
pub const SCHEMA_VERSION: u32 = 2;

/// Spec table 4.1.
fn category_token(c: Category) -> &'static str {
    match c {
        Category::UsbDevice => "usb_device",
        Category::TypeCPort => "typec_port",
        Category::Hub => "hub",
        Category::Display => "display",
        Category::ThunderboltDevice => "thunderbolt_device",
        Category::ThunderboltPeer => "thunderbolt_peer",
    }
}

/// Spec table 4.2.
fn status_token(s: Status) -> &'static str {
    match s {
        Status::Empty => "empty",
        Status::Connected => "connected",
        Status::Charging => "charging",
        Status::Sourcing => "sourcing",
    }
}

/// Insert `value` under `name`, or leave the section out when it could not
/// be converted.
fn insert_section(sections: &mut SectionMap, name: &str, value: Option<OwnedVariant>) {
    if let Some(v) = value {
        sections.insert(name.to_string(), v);
    }
}

/// The `a{sv}` value of a section map.
fn dict_value(map: SectionMap) -> Option<OwnedVariant> {
    ov(Variant::Dict(Dict::from(map)))
}

/// Build one entry from `s`, running `builders` in order.
fn build_entry(s: &DeviceSummary, ctx: &BuildContext<'_>, builders: &[SectionBuilder]) -> Entry {
    let mut sections = SectionMap::new();
    for builder in builders {
        if let Some((name, map)) = builder(s, ctx) {
            if !map.is_empty() {
                insert_section(&mut sections, name, dict_value(map));
            }
        }
    }
    Entry {
        id: s.id(),
        category: category_token(s.category).to_string(),
        status: status_token(s.status).to_string(),
        headline: s.headline.clone(),
        subtitle: s.subtitle.clone(),
        icon: s.icon.clone(),
        sections,
    }
}

/// Every entry of the latest snapshot, in snapshot order.
///
/// Builds [`Topology`] once from the snapshot's raw lists and hands the
/// same [`BuildContext`] to every section builder.
pub fn entries(state: &State) -> Vec<Entry> {
    let snap = state.manager.snapshot();
    let topo = Topology::build(
        &snap.usb_devices,
        &snap.typec_ports,
        &snap.pd_ports,
        &snap.thunderbolt_routers,
    );
    let ctx = BuildContext::with_topology(&topo);
    snap.summaries
        .iter()
        .map(|s| {
            let mut entry = build_entry(s, &ctx, SECTION_BUILDERS);
            // Always last (D-13): every family through the one envelope.
            insert_section(
                &mut entry.sections,
                "verdicts",
                verdicts::verdicts_section(s, &state.verdict_since, state.generation),
            );
            entry
        })
        .collect()
}

/// Errors of the Devices6 methods, named under `org.usbeehive.Error`.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.usbeehive.Error")]
pub enum Devices6Error {
    /// A transport-level zbus error.
    #[zbus(error)]
    ZBus(zbus::Error),
    /// `GetDevice` was asked for an id the snapshot does not hold
    /// (`org.usbeehive.Error.NoSuchDevice`, spec 2.3). Carries that id.
    NoSuchDevice(String),
}

/// `org.usbeehive.Devices6` interface implementation.
pub struct Devices6Iface {
    /// Shared state backing every method call, the same one Devices5 reads.
    pub state: Arc<Mutex<State>>,
}

impl Devices6Iface {
    /// Helper for tests and in-process clients: what `ListDevices` returns.
    pub fn entries(&self) -> Vec<Entry> {
        entries(&self.state.lock().expect("state mutex poisoned"))
    }

    /// Helper for tests and in-process clients: what `GetDevice(id)`
    /// returns.
    pub fn entry(&self, id: &str) -> Result<Entry, Devices6Error> {
        self.entries()
            .into_iter()
            .find(|e| e.id == id)
            .ok_or_else(|| Devices6Error::NoSuchDevice(id.to_string()))
    }

    /// Helper for tests and in-process clients: the `Generation` property.
    pub fn current_generation(&self) -> u32 {
        self.state.lock().expect("state mutex poisoned").generation
    }
}

#[zbus::interface(name = "org.usbeehive.Devices6")]
impl Devices6Iface {
    /// One entry per summary in the latest snapshot, in snapshot order.
    #[zbus(out_args("entries"))]
    fn list_devices(&self) -> Vec<Entry> {
        self.entries()
    }

    /// The entry with this `id`; `org.usbeehive.Error.NoSuchDevice` when
    /// the snapshot holds none.
    #[zbus(out_args("entry"))]
    fn get_device(&self, id: &str) -> Result<(Entry,), Devices6Error> {
        self.entry(id).map(|e| (e,))
    }

    /// Force a re-enumeration. Returns the `Generation` after it.
    #[zbus(out_args("generation"))]
    async fn refresh(&self, #[zbus(signal_emitter)] emitter: SignalEmitter<'_>) -> u32 {
        // Refresh and plan under the lock, send after it drops (T-03-14),
        // in planning order across every refresher (WR-01). The
        // transitions this call consumes would otherwise never reach either
        // interface's subscribers, so it sends both plans.
        emit::refresh_and_send(&self.state, &emitter, |state| {
            let first = state.generation == 0;
            let diff = state.refresh();
            let signals = if first {
                // The initial enumeration emits nothing (spec 8.2).
                Vec::new()
            } else {
                let mut signals = emit::plan_v5(state.manager.devices(), &diff);
                signals.extend(emit::plan_v6(state, &diff, emit::Origin::Method));
                signals
            };
            (signals, state.generation)
        })
        .await
    }

    /// The library's serialized model of every entry as JSON (snake_case
    /// keys), which is not the shape of the CLI's JSON output. Diagnostic
    /// convenience, not part of the Devices6 contract.
    #[zbus(out_args("json"))]
    fn snapshot_json(&self) -> zbus::fdo::Result<String> {
        let state = self.state.lock().expect("state mutex poisoned");
        serde_json::to_string(state.manager.devices())
            .map_err(|e| zbus::fdo::Error::Failed(format!("serde_json: {e}")))
    }

    /// Crate version, e.g. `"0.13.0"`.
    #[zbus(property(emits_changed_signal = "const"))]
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_string()
    }

    /// Number of entries in the latest snapshot.
    #[zbus(property(emits_changed_signal = "false"))]
    fn device_count(&self) -> u32 {
        self.state
            .lock()
            .expect("state mutex poisoned")
            .manager
            .devices()
            .len() as u32
    }

    /// Additive-revision counter of this interface.
    #[zbus(property(emits_changed_signal = "const"))]
    fn schema_version(&self) -> u32 {
        SCHEMA_VERSION
    }

    /// Snapshot counter: `0` before the first enumeration, `1` after it,
    /// then one more for every refresh that emits a Devices6 signal.
    #[zbus(property(emits_changed_signal = "false"))]
    fn generation(&self) -> u32 {
        self.current_generation()
    }

    /// Section and capability names this daemon populates.
    #[zbus(property(emits_changed_signal = "const"))]
    fn features(&self) -> Vec<String> {
        runtime_features(
            self.state
                .lock()
                .expect("state mutex poisoned")
                .manager
                .names(),
        )
    }

    /// A verdict of one family was raised, updated or cleared on entry `id`.
    #[zbus(signal)]
    pub async fn verdict_changed(
        emitter: &SignalEmitter<'_>,
        id: String,
        family: String,
        change: String,
        verdict: SectionMap,
    ) -> zbus::Result<()>;

    /// A group of entries was added, removed or changed.
    #[zbus(signal)]
    pub async fn devices_changed(
        emitter: &SignalEmitter<'_>,
        generation: u32,
        kind: String,
        root_id: String,
        members: Vec<(String, String)>,
        detail: SectionMap,
    ) -> zbus::Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usb::UsbDevice;

    #[test]
    fn append_or_report_appends_matching_elements() {
        let mut list = Array::new(<SectionMap as Type>::SIGNATURE);
        append_or_report(&mut list, Variant::Dict(Dict::from(SectionMap::new())), "t");
        assert_eq!(list.len(), 1);
    }

    /// IN-07: a signature mismatch is loud, never a silently missing
    /// element (tests run with debug assertions).
    #[test]
    #[should_panic(expected = "does not match the array signature")]
    fn append_or_report_is_loud_on_a_signature_mismatch() {
        let mut list = Array::new(<SectionMap as Type>::SIGNATURE);
        append_or_report(&mut list, Variant::U32(7), "t");
    }

    fn usb(bus_port: &str) -> DeviceSummary {
        DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: bus_port.into(),
            product: "Widget".into(),
            manufacturer: "Acme".into(),
            ..Default::default()
        })
    }

    fn empty(_: &DeviceSummary, _: &BuildContext<'_>) -> Option<(&'static str, SectionMap)> {
        Some(("empty", SectionMap::new()))
    }

    fn absent(_: &DeviceSummary, _: &BuildContext<'_>) -> Option<(&'static str, SectionMap)> {
        None
    }

    #[test]
    fn entry_signature_is_the_spec_core() {
        assert_eq!(<Entry as Type>::SIGNATURE.to_string(), "(ssssssa{sv})");
    }

    #[test]
    fn empty_and_absent_sections_are_left_out() {
        let builders: &[SectionBuilder] = &[empty, absent, identity::identity];
        let e = build_entry(&usb("1-1"), &BuildContext::default(), builders);
        assert_eq!(e.sections.keys().collect::<Vec<_>>(), vec!["identity"]);
        assert_eq!(e.category, "usb_device");
        assert_eq!(e.status, "connected");
        assert_eq!(e.id, "usb:1-1");
    }

    #[test]
    fn an_unconvertible_section_is_dropped_alone() {
        let mut sections = SectionMap::new();
        insert_section(&mut sections, "identity", ov(Variant::from("x")));
        insert_section(&mut sections, "link", None);
        assert_eq!(sections.keys().collect::<Vec<_>>(), vec!["identity"]);
    }

    #[test]
    fn features_add_usb_ids_only_when_loaded() {
        let without = crate::DeviceManager::with_sysfs(crate::Sysfs::with_root("/nonexistent"));
        assert_eq!(runtime_features(without.names()), feature_names());
        let dir = crate::sysfs::reader::tempdir_lite::TmpDir::new("usbeehive-features");
        let ids = dir.path().join("usb.ids");
        std::fs::write(&ids, "05ac  Apple, Inc.\n").unwrap();
        let with = crate::DeviceManager::with_sysfs(crate::Sysfs::with_root("/nonexistent"))
            .with_usb_ids(&ids);
        let f = runtime_features(with.names());
        assert_eq!(f.last().map(String::as_str), Some("usb_ids"));
        assert_eq!(&f[..FEATURES.len()], FEATURES);
        let both = crate::usbids::NameDb::default()
            .and_fingerprints(crate::fingerprints::Fingerprints::default());
        assert_eq!(
            runtime_features(&both).last().map(String::as_str),
            Some("cable_fingerprints")
        );
    }

    #[test]
    fn features_list_the_populated_sections_and_families() {
        let mut expected = vec![
            "identity", "link", "topology", "power", "typec", "cable", "trust", "network",
            "kernel", "battery", "display", "verdicts", "sources",
        ];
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
        assert_eq!(FEATURES, expected.as_slice());
        assert_eq!(
            SECTION_BUILDERS.len(),
            12,
            "one builder per a{{sv}} section"
        );
    }

    #[test]
    fn category_and_status_tokens() {
        assert_eq!(category_token(Category::TypeCPort), "typec_port");
        assert_eq!(category_token(Category::Hub), "hub");
        assert_eq!(category_token(Category::Display), "display");
        assert_eq!(
            category_token(Category::ThunderboltDevice),
            "thunderbolt_device"
        );
        assert_eq!(
            category_token(Category::ThunderboltPeer),
            "thunderbolt_peer"
        );
        assert_eq!(status_token(Status::Empty), "empty");
        assert_eq!(status_token(Status::Sourcing), "sourcing");
    }
}
