//! Top-level snapshot: enumerate USB + Type-C + PD via [`Sysfs`], build
//! [`DeviceSummary`] aggregates.

use crate::cable::CableInfo;
use crate::display::{self, DrmConnector, LiveMode};
use crate::power::PowerDeliveryPort;
use crate::summary::BuildContext;
use crate::summary::DeviceSummary;
use crate::thunderbolt::ThunderboltRouter;
use crate::topology::Topology;
use crate::typec::TypeCPort;
use crate::usb::UsbDevice;
use crate::verdict::{Family, VerdictChange, VerdictRef};

use super::reader::Sysfs;

/// Bundle of structured data captured by one [`DeviceManager::refresh`].
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    /// USB devices observed in `/sys/bus/usb/devices/`.
    pub usb_devices: Vec<UsbDevice>,
    /// Type-C ports observed in `/sys/class/typec/`.
    pub typec_ports: Vec<TypeCPort>,
    /// USB-PD ports observed in `/sys/class/usb_power_delivery/`.
    pub pd_ports: Vec<PowerDeliveryPort>,
    /// Thunderbolt / USB4 routers observed in `/sys/bus/thunderbolt/devices/`.
    pub thunderbolt_routers: Vec<ThunderboltRouter>,
    /// Plain-English summaries (one per non-root-hub device + one per Type-C
    /// port + one per connected external monitor).
    pub summaries: Vec<DeviceSummary>,
    /// Connected external DRM connectors observed in `/sys/class/drm/`.
    pub displays: Vec<DrmConnector>,
}

/// What changed between two [`Snapshot`]s.
///
/// Computed by [`Snapshot::diff`]. Identifiers come from
/// [`DeviceSummary::id`] (`"typec:port0"`, `"usb:1-1.4"`, …).
///
/// Two independent degradation channels, keyed differently on purpose:
///
/// - `newly_degraded` / `resolved` carry Type-C **port numbers** — the
///   power-side [`crate::ChargingDiagnostic`], which only Type-C summaries
///   can hold.
/// - `newly_rate_degraded` / `rate_restored` carry summary **ids** — the
///   data-side [`crate::bos::DataRateAssessment`], which lands on plain USB
///   devices that have no port number at all.
///
/// Those two Devices5 channels stay as they are. Devices6 reads the generic
/// channel instead: `verdict_raised` / `verdict_updated` / `verdict_cleared`
/// list [`VerdictChange`]s of every family, keyed by (id, family) on the
/// envelope [`DeviceSummary::verdicts`] derives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnapshotDiff {
    /// Summary ids that exist in `self` but not in the previous snapshot.
    pub added: Vec<String>,
    /// Summary ids that existed in the previous snapshot but are gone.
    pub removed: Vec<String>,
    /// Type-C port numbers whose charging diagnostic newly raised
    /// `is_warning` (or whose charger first appeared with a warning).
    pub newly_degraded: Vec<i32>,
    /// Type-C port numbers whose previously-warning diagnostic has cleared
    /// (e.g. user swapped the cable for a properly-rated one).
    pub resolved: Vec<i32>,
    /// Summary ids present in BOTH snapshots whose curated user-visible
    /// state changed (status, power/data role, transport flags, link speed,
    /// USB version, active PDO index, primary driver, data-rate verdict) —
    /// excludes raw power magnitudes so 500ms mW/mV jitter does not wake
    /// consumers.
    pub changed: Vec<String>,
    /// Summary **ids** whose data-rate assessment newly raised `is_warning`
    /// (or which appeared already warning).
    ///
    /// Deliberately ids, not port numbers: a data-rate shortfall lands on a
    /// plain USB device behind a hub, which has no Type-C port number. This
    /// is why it cannot reuse `newly_degraded` / `CapabilityDegraded (iss)`.
    pub newly_rate_degraded: Vec<String>,
    /// Summary ids whose previously-warning data-rate assessment cleared
    /// (e.g. the user moved the device to a faster port).
    pub rate_restored: Vec<String>,
    /// Verdicts of any family that an entry carries now and did not carry
    /// in the previous snapshot, including every verdict on a newly added
    /// entry (Devices6 `VerdictChanged` `raised`, spec 8.1). `key` is the
    /// new fingerprint.
    pub verdict_raised: Vec<VerdictChange>,
    /// Verdicts present before and after whose code, severity or culprit
    /// changed (Devices6 `VerdictChanged` `updated`, spec 8.1). A change of
    /// summary, detail or facts alone is not listed. `key` is the new
    /// fingerprint.
    pub verdict_updated: Vec<VerdictChange>,
    /// Verdicts that disappeared from an entry that still exists (Devices6
    /// `VerdictChanged` `cleared`, spec 8.1). A removed entry takes its
    /// verdicts with it and is never listed here. `key` is the last
    /// fingerprint before the verdict cleared.
    pub verdict_cleared: Vec<VerdictChange>,
    /// Summary ids present in both snapshots whose curated state changed,
    /// judged without the data-rate verdict (Devices6 `DevicesChanged` kind
    /// `changed`, spec 8.2). A verdict-only change reaches Devices6 as a
    /// verdict transition, not also as a `changed`. Always a subset of
    /// [`Self::changed`], whose Devices5 fingerprint keeps
    /// `usb_link_verdict`.
    pub state_changed: Vec<String>,
}

impl SnapshotDiff {
    /// `true` when no entries appeared, disappeared, or changed, and no
    /// verdict transitioned.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.removed.is_empty()
            && self.newly_degraded.is_empty()
            && self.resolved.is_empty()
            && self.changed.is_empty()
            && self.newly_rate_degraded.is_empty()
            && self.rate_restored.is_empty()
            && self.verdict_raised.is_empty()
            && self.verdict_updated.is_empty()
            && self.verdict_cleared.is_empty()
    }

    /// `true` exactly for the refreshes that advance the Devices6
    /// `Generation` (spec 2.3): an entry was added or removed, an entry's
    /// verdict-free state changed ([`Self::state_changed`]), or a verdict
    /// of any family was raised, updated or cleared. A `changed` caused only
    /// by the Devices5 `usb_link_verdict` key, with no verdict transition,
    /// does not count.
    pub fn has_generation_events(&self) -> bool {
        !self.added.is_empty()
            || !self.removed.is_empty()
            || !self.state_changed.is_empty()
            || !self.verdict_raised.is_empty()
            || !self.verdict_updated.is_empty()
            || !self.verdict_cleared.is_empty()
    }
}

impl Snapshot {
    /// Compute the difference of `self` relative to `previous`.
    ///
    /// "Added" / "removed" use [`DeviceSummary::id`]; "degraded" / "resolved"
    /// use Type-C `port_number`. Warnings carried by ports that already
    /// existed in `previous` are only re-reported when their `is_warning`
    /// flag flipped.
    pub fn diff(&self, previous: &Snapshot) -> SnapshotDiff {
        use std::collections::{HashMap, HashSet};

        let prev_ids: HashSet<String> = previous.summaries.iter().map(|s| s.id()).collect();
        let cur_ids: HashSet<String> = self.summaries.iter().map(|s| s.id()).collect();

        let added: Vec<String> = self
            .summaries
            .iter()
            .map(|s| s.id())
            .filter(|id| !prev_ids.contains(id))
            .collect();
        let removed: Vec<String> = previous
            .summaries
            .iter()
            .map(|s| s.id())
            .filter(|id| !cur_ids.contains(id))
            .collect();

        // Map port_number → was_warning for the previous snapshot.
        let mut prev_warn: HashMap<i32, bool> = HashMap::new();
        for s in &previous.summaries {
            if let Some(tc) = &s.typec_port {
                let is_warn = s.charging_diag.as_ref().is_some_and(|d| d.is_warning);
                prev_warn.insert(tc.port_number, is_warn);
            }
        }

        let mut newly_degraded = Vec::new();
        let mut resolved = Vec::new();
        for s in &self.summaries {
            let Some(tc) = &s.typec_port else {
                continue;
            };
            let now_warn = s.charging_diag.as_ref().is_some_and(|d| d.is_warning);
            match prev_warn.get(&tc.port_number).copied() {
                Some(true) if !now_warn => resolved.push(tc.port_number),
                Some(false) | None if now_warn => newly_degraded.push(tc.port_number),
                _ => {}
            }
        }

        // Compute `changed`: ids present in BOTH snapshots whose curated
        // state fingerprint differs. Excludes ids in `added` (new arrivals).
        let prev_fingerprints: HashMap<String, (String, String)> = previous
            .summaries
            .iter()
            .map(|s| {
                (
                    s.id(),
                    (state_fingerprint(s), state_fingerprint_with(s, false)),
                )
            })
            .collect();

        // `changed` keeps the Devices5 fingerprint (with `usb_link_verdict`);
        // `state_changed` drops the verdict for Devices6 (spec 8.2).
        let mut changed = Vec::new();
        let mut state_changed = Vec::new();
        for s in &self.summaries {
            let id = s.id();
            // Must be in both snapshots (not a new arrival).
            if added.contains(&id) {
                continue;
            }
            let Some((prev_fp, prev_state_fp)) = prev_fingerprints.get(&id) else {
                continue;
            };
            if state_fingerprint(s) != *prev_fp {
                if state_fingerprint_with(s, false) != *prev_state_fp {
                    state_changed.push(id.clone());
                }
                changed.push(id);
            }
        }

        // Data-rate warnings, keyed on the summary id (see the field docs on
        // `newly_rate_degraded` for why this cannot reuse port numbers).
        let prev_rate_warn: HashMap<String, bool> = previous
            .summaries
            .iter()
            .map(|s| (s.id(), s.data_rate.as_ref().is_some_and(|d| d.is_warning)))
            .collect();

        let mut newly_rate_degraded = Vec::new();
        let mut rate_restored = Vec::new();
        for s in &self.summaries {
            let id = s.id();
            let now_warn = s.data_rate.as_ref().is_some_and(|d| d.is_warning);
            match prev_rate_warn.get(&id).copied() {
                Some(true) if !now_warn => rate_restored.push(id),
                Some(false) | None if now_warn => newly_rate_degraded.push(id),
                _ => {}
            }
        }

        // Generic verdict channel (spec 8.1), keyed by (id, family). Only a
        // code or severity change is a transition (spec 7.1, 8.1): a
        // culprit-only change fires nothing and keeps `since_generation`.
        // Every family goes through here; a new family needs only a
        // producer in `verdict.rs`.
        let prev_by_id: HashMap<String, &DeviceSummary> =
            previous.summaries.iter().map(|s| (s.id(), s)).collect();
        let mut verdict_raised = Vec::new();
        let mut verdict_updated = Vec::new();
        let mut verdict_cleared = Vec::new();
        for s in &self.summaries {
            let id = s.id();
            let now = s.verdicts();
            let before = prev_by_id.get(&id).map(|p| p.verdicts());
            for family in Family::ALL {
                let key_in =
                    |vs: &[VerdictRef]| vs.iter().find(|v| v.family == family).map(VerdictRef::key);
                let now_key = key_in(&now);
                let change = |key| VerdictChange {
                    id: id.clone(),
                    family,
                    key,
                };
                match (before.as_deref().map(key_in), now_key) {
                    // New entry, or a family the entry did not carry before.
                    (None | Some(None), Some(k)) => verdict_raised.push(change(k)),
                    (Some(Some(old)), Some(k)) if k.is_transition_from(&old) => {
                        verdict_updated.push(change(k))
                    }
                    (Some(Some(old)), None) => verdict_cleared.push(change(old)),
                    _ => {}
                }
            }
        }

        SnapshotDiff {
            added,
            removed,
            newly_degraded,
            resolved,
            changed,
            newly_rate_degraded,
            rate_restored,
            verdict_raised,
            verdict_updated,
            verdict_cleared,
            state_changed,
        }
    }
}

/// The fingerprinted key that carries a verdict (the Devices5 data-rate
/// verdict); left out of the Devices6 state fingerprint.
const VERDICT_PROPERTY_KEY: &str = "usb_link_verdict";

/// Property keys — besides the whole `transport.*` family — whose value is
/// part of the curated state fingerprint.
///
/// The bar for membership is: **static for the life of a connection, or a
/// transition a consumer genuinely wants to re-snapshot on.** Anything that
/// can move while the user is not touching the machine would turn
/// `DeviceChanged` into a poll-rate heartbeat.
///
/// - `port.peer_state` earns its place: a companion port training late (or
///   dropping) is precisely the "the SuperSpeed lanes came up / went away"
///   transition that makes a BOS capability verdict actionable.
/// - `power.source` and `kernel.quirks` are static per connection; including
///   them costs nothing and catches a re-configuration.
/// - Deliberately **excluded**: `hub.ports_used` and
///   `hub.power_committed_ma`. They move only on plug/unplug, which already
///   fires `DeviceAdded` / `DeviceRemoved`; fingerprinting them would add a
///   redundant `DeviceChanged` on the hub for every such event.
/// - Also excluded: `port.id`, `port.peer_id`, `port.connect_type`,
///   `hub.ports_total`, `hub.power_budget_ma`, `product_db` — static, and a
///   change to any of them implies a re-enumeration under a new id anyway.
const FINGERPRINTED_PROPERTY_KEYS: [&str; 5] = [
    "data_role",
    "usb_link_verdict",
    "port.peer_state",
    "power.source",
    "kernel.quirks",
];

/// Build a deterministic state fingerprint for [`DeviceSummary`] that covers
/// only the curated user-visible fields. Raw power magnitudes (`power_in_mw`,
/// `power_out_mw`, `contract_mw`) and raw-magnitude properties (`pd_contract`,
/// `charger_max`, `usb_max_power_ma`, …) are deliberately excluded so that
/// the daemon's ~500ms poll jitter does not wake consumers.
fn state_fingerprint(s: &crate::summary::DeviceSummary) -> String {
    state_fingerprint_with(s, true)
}

/// [`state_fingerprint`] with the data-rate verdict key
/// (`usb_link_verdict`) included or left out. Devices5 `changed` includes
/// it; Devices6 `changed` leaves it out, since a verdict-only change reaches
/// Devices6 as a verdict transition (spec 8.2).
fn state_fingerprint_with(s: &crate::summary::DeviceSummary, include_verdict: bool) -> String {
    // Active PDO index: position of the active entry in source_capabilities.
    let active_pdo: i32 = s
        .power_delivery
        .as_ref()
        .and_then(|pd| pd.source_capabilities.iter().position(|p| p.is_active))
        .map(|i| i as i32)
        .unwrap_or(-1);

    // Curated subset of properties: data_role + transport.* keys, sorted for
    // determinism (source-order churn must not flip the fingerprint).
    let mut curated_props: Vec<(&str, &str)> = s
        .properties
        .iter()
        .filter(|(k, _)| {
            FINGERPRINTED_PROPERTY_KEYS.contains(&k.as_str()) || k.starts_with("transport.")
        })
        .filter(|(k, _)| include_verdict || k != VERDICT_PROPERTY_KEY)
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    curated_props.sort_by_key(|(k, _)| *k);
    let props_str = curated_props
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(",");

    format!(
        "{:?}|{:?}|{}|{}|{}|{}|{}{}",
        s.status,
        s.power.power_role,
        s.link_speed_mbps,
        s.usb_version,
        s.primary_driver,
        active_pdo,
        props_str,
        s.display
            .as_ref()
            .map(display_fingerprint)
            .unwrap_or_default(),
    )
}

/// The display facts a Devices6 `changed` covers (WR-01): which monitor
/// (EDID identity and top mode), the live mode and its status, and the
/// Type-C join with its lanes. Every other field of a display entry is
/// constant, so without these a display never changes. Modes go in as the
/// `display.*_mode` property text (refresh to two decimals); the live
/// refresh comes from integer KMS timings, so it does not jitter between
/// reads.
fn display_fingerprint(d: &crate::display::DisplayInfo) -> String {
    let mode = |w: u32, h: u32, hz: f64| format!("{w}x{h}@{hz:.2}");
    let live = match d.live {
        LiveMode::Read {
            width_px,
            height_px,
            refresh_hz,
        } => mode(width_px, height_px, refresh_hz),
        _ => String::new(),
    };
    let top = d
        .top_mode
        .map(|t| mode(t.width_px, t.height_px, t.refresh_hz))
        .unwrap_or_default();
    format!(
        "|display={:?}|{:?}|{:?}|{}|{}|{}|{:?}|{:?}|{:?}|{}",
        d.pnp_id,
        d.monitor_name,
        d.edid_version,
        top,
        d.live.status_token(),
        live,
        d.typec_port_id,
        d.dp_lanes,
        d.typec_join,
        d.dp_partner_is_adapter,
    )
}

/// Stateful enumerator that keeps the latest [`Snapshot`] in memory.
///
/// ```no_run
/// use usbeehive::DeviceManager;
///
/// let mut mgr = DeviceManager::new();
/// mgr.refresh();
/// for s in mgr.devices() {
///     println!("{}: {}", s.headline, s.subtitle);
/// }
/// ```
#[derive(Debug, Default)]
pub struct DeviceManager {
    sysfs: Sysfs,
    snapshot: Snapshot,
}

impl Default for Sysfs {
    fn default() -> Self {
        Sysfs::linux()
    }
}

impl DeviceManager {
    /// Build a manager bound to the standard Linux sysfs root.
    pub fn new() -> Self {
        Self::with_sysfs(Sysfs::linux())
    }

    /// Build a manager bound to `sysfs`. Useful for fixture-based tests
    /// or for inspecting captured trees.
    pub fn with_sysfs(sysfs: Sysfs) -> Self {
        DeviceManager {
            sysfs,
            snapshot: Snapshot::default(),
        }
    }

    /// Re-read every backing directory and rebuild [`Snapshot::summaries`].
    pub fn refresh(&mut self) {
        let usb_devices = self.sysfs.usb_devices();
        let typec_ports = self.sysfs.typec_ports();
        let pd_ports = self.sysfs.pd_ports();
        let thunderbolt_routers = self.sysfs.thunderbolt_routers();
        let mut summaries =
            build_summaries(&usb_devices, &typec_ports, &pd_ports, &thunderbolt_routers);
        let mut displays = self.sysfs.drm_connectors();
        for c in &mut displays {
            c.live = live_mode_for(self.sysfs.root(), c);
        }
        summaries.extend(display::summaries(&displays, &typec_ports));
        self.snapshot = Snapshot {
            usb_devices,
            typec_ports,
            pd_ports,
            thunderbolt_routers,
            summaries,
            displays,
        };
    }

    /// Latest snapshot.
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// Convenience accessor — same as `self.snapshot().summaries`.
    pub fn devices(&self) -> &[DeviceSummary] {
        &self.snapshot.summaries
    }

    /// Convenience accessor — USB devices.
    pub fn usb_devices(&self) -> &[UsbDevice] {
        &self.snapshot.usb_devices
    }

    /// Convenience accessor — Type-C ports.
    pub fn typec_ports(&self) -> &[TypeCPort] {
        &self.snapshot.typec_ports
    }

    /// Convenience accessor — USB-PD ports.
    pub fn pd_ports(&self) -> &[PowerDeliveryPort] {
        &self.snapshot.pd_ports
    }

    /// Convenience accessor — Thunderbolt / USB4 routers.
    pub fn thunderbolt_routers(&self) -> &[ThunderboltRouter] {
        &self.snapshot.thunderbolt_routers
    }

    /// The sysfs handle this manager was constructed with.
    pub fn sysfs(&self) -> &Sysfs {
        &self.sysfs
    }
}

/// The live-mode outcome for a display read from `root`. A replayed tree
/// (any root but `/sys`) never reads the live mode, whatever the build
/// (D-13a): the root is checked before the `drm` feature, so replayed
/// output is identical with and without it.
fn live_mode_for(root: &std::path::Path, c: &DrmConnector) -> LiveMode {
    if root != std::path::Path::new("/sys") {
        return LiveMode::NotLive;
    }
    live_mode_on_sys(c)
}

/// Built without the `drm` feature: the live mode is never read.
#[cfg(not(feature = "drm"))]
fn live_mode_on_sys(_c: &DrmConnector) -> LiveMode {
    LiveMode::FeatureDisabled
}

/// Built with the `drm` feature: a connector without an encoder (`enabled`
/// reads `disabled`) is not driven, one without the sysfs `connector_id`
/// (kernels before about 6.5) is unknown; otherwise KMS reads it on the
/// connector's `card<N>` node.
#[cfg(feature = "drm")]
fn live_mode_on_sys(c: &DrmConnector) -> LiveMode {
    if c.enabled == Some(false) {
        return LiveMode::NotDriven;
    }
    let Some(id) = c.connector_id else {
        return LiveMode::Unknown;
    };
    let card = c.name.split_once('-').map_or("", |(card, _)| card);
    super::kms::read_live(card, id)
}

/// Build per-device summaries from the structured snapshot inputs. Public so
/// callers using a non-sysfs backend can still get the aggregate view.
///
/// `tb` carries the Thunderbolt / USB4 router list — used to derive the
/// `transport.usb4` property on Type-C ports when both ends of the link
/// negotiated USB4. Pass `&[]` if you don't have the data.
pub fn build_summaries(
    usb: &[UsbDevice],
    ports: &[TypeCPort],
    pd: &[PowerDeliveryPort],
    tb: &[ThunderboltRouter],
) -> Vec<DeviceSummary> {
    // Pass 1: index the whole snapshot once. Pass 2: build every summary
    // from its raw struct plus this shared, read-only context.
    let topo = Topology::build(usb, ports, pd, tb);
    let ctx = BuildContext::with_topology(&topo);
    let mut out = Vec::with_capacity(usb.len() + ports.len());
    let usb4_link = topo.system_has_usb4_link();

    for tc in ports {
        // Pairing precedence and the USB join are documented on
        // `Topology::pd_for_typec` / `Topology::usb_for_typec`.
        let pd_match = topo.pd_for_typec(tc).cloned();
        let usb_match = topo.usb_for_typec(tc);
        let cable = tc.cable.as_ref().map(CableInfo::from_typec_cable);
        let mut summary = DeviceSummary::from_typec_port_in(tc, pd_match, cable, usb_match, &ctx);
        // USB4 isn't an altmode — it's negotiated in PD enter-mode and only
        // surfaces through the `thunderbolt` subsystem. Fire `transport.usb4`
        // when the system has an active USB4 link AND this port has a
        // partner that could plausibly be carrying it.
        if usb4_link && tc.partner.is_some() {
            summary
                .properties
                .push(("transport.usb4".into(), "true".into()));
        }
        out.push(summary);
    }

    for d in usb {
        if d.is_root_hub {
            continue;
        }
        out.push(DeviceSummary::from_usb_device_in(d, &ctx));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::PowerDataObject;
    use crate::summary::Category;
    use crate::typec::TypeCPartner;

    #[test]
    fn root_hubs_are_excluded() {
        let root = UsbDevice {
            is_root_hub: true,
            bus_port: "usb1".into(),
            ..Default::default()
        };
        let child = UsbDevice {
            bus_port: "1-1".into(),
            product: "thing".into(),
            ..Default::default()
        };
        let summaries = build_summaries(&[root, child], &[], &[], &[]);
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].headline, "thing");
        assert_eq!(summaries[0].category, Category::UsbDevice);
    }

    #[test]
    fn single_port_pd_pairs_with_single_typec() {
        let port = TypeCPort {
            port_number: 0,
            cable: None,
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            parent_port_number: -1,
            source_capabilities: vec![PowerDataObject {
                power_mw: 60_000,
                ..Default::default()
            }],
            max_source_power_mw: 60_000,
            ..Default::default()
        };
        let summaries = build_summaries(&[], &[port], &[pd], &[]);
        assert_eq!(summaries.len(), 1);
        assert!(summaries[0].power_delivery.is_some());
    }

    #[test]
    fn multi_port_pd_matches_by_parent_number() {
        let p0 = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let p1 = TypeCPort {
            port_number: 1,
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let pd_for_p1 = PowerDeliveryPort {
            parent_port_number: 1,
            source_capabilities: vec![PowerDataObject {
                power_mw: 100_000,
                ..Default::default()
            }],
            max_source_power_mw: 100_000,
            ..Default::default()
        };
        let summaries = build_summaries(&[], &[p0, p1], &[pd_for_p1], &[]);
        assert!(summaries[0].power_delivery.is_none());
        assert!(summaries[1].power_delivery.is_some());
    }

    #[test]
    fn partner_symlink_pairs_pd_and_unlinked_pd_never_matches_port0() {
        // Mirrors the real-laptop layout: two ports, charger on port1, and
        // the pd nodes carry no parent_port_number (-1). The partner's
        // pd_name is the only linkage. Regression: the derived Default
        // used to leave parent_port_number at 0, spuriously pairing every
        // unlinked pd node with port 0.
        let p0 = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let p1 = TypeCPort {
            port_number: 1,
            partner: Some(TypeCPartner {
                pd_name: "pd1".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let pd0 = PowerDeliveryPort {
            name: "pd0".into(),
            parent_port_number: -1,
            source_capabilities: vec![PowerDataObject {
                power_mw: 45_000,
                ..Default::default()
            }],
            max_source_power_mw: 45_000,
            ..Default::default()
        };
        let pd1 = PowerDeliveryPort {
            name: "pd1".into(),
            parent_port_number: -1,
            source_capabilities: vec![PowerDataObject {
                power_mw: 65_000,
                ..Default::default()
            }],
            max_source_power_mw: 65_000,
            ..Default::default()
        };
        let summaries = build_summaries(&[], &[p0, p1], &[pd0, pd1], &[]);
        assert!(
            summaries[0].power_delivery.is_none(),
            "unlinked pd node must not pair with port 0"
        );
        let paired = summaries[1].power_delivery.as_ref().unwrap();
        assert_eq!(paired.name, "pd1");
        assert_eq!(paired.max_source_power_mw, 65_000);
    }

    #[test]
    fn partner_symlink_wins_over_parent_port_number() {
        // Symlink linkage is the kernel's canonical signal — it must beat
        // a (fixture-style) parent_port_number pointing elsewhere.
        let p0 = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner {
                pd_name: "pd1".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let pd0 = PowerDeliveryPort {
            name: "pd0".into(),
            parent_port_number: 0,
            source_capabilities: vec![PowerDataObject {
                power_mw: 45_000,
                ..Default::default()
            }],
            max_source_power_mw: 45_000,
            ..Default::default()
        };
        let pd1 = PowerDeliveryPort {
            name: "pd1".into(),
            parent_port_number: -1,
            source_capabilities: vec![PowerDataObject {
                power_mw: 65_000,
                ..Default::default()
            }],
            max_source_power_mw: 65_000,
            ..Default::default()
        };
        let summaries = build_summaries(&[], &[p0], &[pd0, pd1], &[]);
        let paired = summaries[0].power_delivery.as_ref().unwrap();
        assert_eq!(paired.name, "pd1");
    }

    #[test]
    fn snapshot_diff_detects_added_and_removed_summaries() {
        let usb_a = UsbDevice {
            bus_port: "1-1".into(),
            product: "thing-a".into(),
            ..Default::default()
        };
        let usb_b = UsbDevice {
            bus_port: "1-2".into(),
            product: "thing-b".into(),
            ..Default::default()
        };
        let prev = Snapshot {
            summaries: build_summaries(std::slice::from_ref(&usb_a), &[], &[], &[]),
            ..Default::default()
        };
        let cur = Snapshot {
            summaries: build_summaries(std::slice::from_ref(&usb_b), &[], &[], &[]),
            ..Default::default()
        };
        let diff = cur.diff(&prev);
        assert_eq!(diff.added, vec!["usb:1-2"]);
        assert_eq!(diff.removed, vec!["usb:1-1"]);
        assert!(diff.newly_degraded.is_empty());
        assert!(diff.resolved.is_empty());
        assert!(!diff.is_empty());
    }

    #[test]
    fn snapshot_diff_flags_newly_degraded_typec_port() {
        let port = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let charger = PowerDeliveryPort {
            parent_port_number: 0,
            source_capabilities: vec![PowerDataObject {
                power_mw: 100_000,
                ..Default::default()
            }],
            max_source_power_mw: 100_000,
            ..Default::default()
        };

        // Previous: same port, no charger → no diagnostic.
        let prev = Snapshot {
            summaries: build_summaries(&[], std::slice::from_ref(&port), &[], &[]),
            ..Default::default()
        };
        // Current: charger plugged in, but the cable is rated only 60W.
        let mut summaries = build_summaries(
            &[],
            std::slice::from_ref(&port),
            std::slice::from_ref(&charger),
            &[],
        );
        // Inject a CableLimit warning so we don't depend on the cable decoder
        // for this assertion.
        summaries[0].charging_diag = Some(crate::diagnostic::ChargingDiagnostic {
            bottleneck: crate::diagnostic::Bottleneck::CableLimit,
            summary: "Cable is limiting charging speed".into(),
            detail: "Cable rated for 60W, but charger can deliver 100W".into(),
            is_warning: true,
        });
        let cur = Snapshot {
            summaries,
            ..Default::default()
        };
        let diff = cur.diff(&prev);
        assert_eq!(diff.newly_degraded, vec![0]);
        assert!(diff.resolved.is_empty());
    }

    #[test]
    fn snapshot_diff_flags_resolved_when_warning_clears() {
        let port = TypeCPort {
            port_number: 1,
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let mut prev_summaries = build_summaries(&[], std::slice::from_ref(&port), &[], &[]);
        prev_summaries[0].charging_diag = Some(crate::diagnostic::ChargingDiagnostic {
            bottleneck: crate::diagnostic::Bottleneck::CableLimit,
            summary: "Cable is limiting charging speed".into(),
            detail: "".into(),
            is_warning: true,
        });
        let prev = Snapshot {
            summaries: prev_summaries,
            ..Default::default()
        };
        // Current: same port, no warning anymore.
        let cur = Snapshot {
            summaries: build_summaries(&[], std::slice::from_ref(&port), &[], &[]),
            ..Default::default()
        };
        let diff = cur.diff(&prev);
        assert_eq!(diff.resolved, vec![1]);
        assert!(diff.newly_degraded.is_empty());
    }

    #[test]
    fn snapshot_diff_empty_when_unchanged() {
        let usb = UsbDevice {
            bus_port: "1-1".into(),
            product: "thing".into(),
            ..Default::default()
        };
        let snap = Snapshot {
            summaries: build_summaries(&[usb], &[], &[], &[]),
            ..Default::default()
        };
        let diff = snap.diff(&snap.clone());
        assert!(diff.is_empty(), "{diff:?}");
    }

    fn rate(verdict: crate::bos::DataRateVerdict) -> crate::bos::DataRateAssessment {
        use crate::bos::DataRateVerdict as V;
        crate::bos::DataRateAssessment {
            verdict,
            negotiated_mbps: if verdict == V::Degraded { 480 } else { 10_000 },
            capable_mbps: 10_000,
            functional_floor_mbps: 5_000,
            capable_gen: String::new(),
            summary: "rate summary".into(),
            detail: String::new(),
            is_warning: verdict == V::Degraded,
            culprit: if verdict == V::AtCapability {
                crate::verdict::Culprit::None
            } else {
                crate::verdict::Culprit::Unknown
            },
            limiting_hub_id: None,
            limiting_hub_mbps: None,
            companion_missing: false,
        }
    }

    fn usb_snapshot(ids: &[&str]) -> Snapshot {
        let devs: Vec<UsbDevice> = ids
            .iter()
            .map(|id| UsbDevice {
                bus_port: (*id).into(),
                product: format!("dev {id}"),
                ..Default::default()
            })
            .collect();
        Snapshot {
            summaries: build_summaries(&devs, &[], &[], &[]),
            ..Default::default()
        }
    }

    fn data_rate_change(id: &str, code: &'static str) -> VerdictChange {
        use crate::verdict::{Culprit, Severity, VerdictKey};
        let (severity, culprit) = match code {
            "degraded" => (Severity::Warning, Culprit::Unknown),
            "below_capability" => (Severity::Info, Culprit::Unknown),
            _ => (Severity::Info, Culprit::None),
        };
        VerdictChange {
            id: id.into(),
            family: Family::DataRate,
            key: VerdictKey {
                code,
                severity,
                culprit,
            },
        }
    }

    #[test]
    fn verdict_on_added_entry_is_raised() {
        use crate::bos::DataRateVerdict as V;
        let prev = usb_snapshot(&["1-1"]);
        let mut cur = usb_snapshot(&["1-1", "1-2"]);
        cur.summaries[1].data_rate = Some(rate(V::Degraded));
        let diff = cur.diff(&prev);
        assert_eq!(diff.added, vec!["usb:1-2"]);
        assert_eq!(
            diff.verdict_raised,
            vec![data_rate_change("usb:1-2", "degraded")]
        );
        assert!(diff.verdict_updated.is_empty());
        assert!(diff.verdict_cleared.is_empty());
    }

    #[test]
    fn removed_entry_gets_no_cleared_verdict() {
        use crate::bos::DataRateVerdict as V;
        let mut prev = usb_snapshot(&["1-1", "1-2"]);
        prev.summaries[1].data_rate = Some(rate(V::Degraded));
        let cur = usb_snapshot(&["1-1"]);
        let diff = cur.diff(&prev);
        assert_eq!(diff.removed, vec!["usb:1-2"]);
        assert!(diff.verdict_cleared.is_empty());
        assert!(diff.verdict_raised.is_empty());
    }

    #[test]
    fn code_change_is_updated_with_the_new_key() {
        use crate::bos::DataRateVerdict as V;
        let mut prev = usb_snapshot(&["1-1"]);
        prev.summaries[0].data_rate = Some(rate(V::AtCapability));
        let mut cur = usb_snapshot(&["1-1"]);
        cur.summaries[0].data_rate = Some(rate(V::Degraded));
        let diff = cur.diff(&prev);
        assert_eq!(
            diff.verdict_updated,
            vec![data_rate_change("usb:1-1", "degraded")]
        );
        assert!(diff.verdict_raised.is_empty());
        assert!(diff.verdict_cleared.is_empty());
    }

    #[test]
    fn lost_verdict_is_cleared_with_the_last_key() {
        use crate::bos::DataRateVerdict as V;
        let mut prev = usb_snapshot(&["1-1"]);
        prev.summaries[0].data_rate = Some(rate(V::BelowCapability));
        let mut cur = usb_snapshot(&["1-1"]);
        // Unknown publishes no verdict, exactly like an absent assessment.
        cur.summaries[0].data_rate = Some(rate(V::Unknown));
        let diff = cur.diff(&prev);
        assert_eq!(
            diff.verdict_cleared,
            vec![data_rate_change("usb:1-1", "below_capability")]
        );
        assert!(diff.verdict_raised.is_empty());
        assert!(diff.verdict_updated.is_empty());
    }

    #[test]
    fn verdict_text_or_facts_change_alone_fires_nothing() {
        use crate::bos::DataRateVerdict as V;
        let mut prev = usb_snapshot(&["1-1"]);
        prev.summaries[0].data_rate = Some(rate(V::BelowCapability));
        let mut cur = usb_snapshot(&["1-1"]);
        let mut a = rate(V::BelowCapability);
        a.summary = "different words".into();
        a.negotiated_mbps = 5_000;
        cur.summaries[0].data_rate = Some(a);
        let diff = cur.diff(&prev);
        assert!(diff.verdict_raised.is_empty());
        assert!(diff.verdict_updated.is_empty());
        assert!(diff.verdict_cleared.is_empty());
    }

    #[test]
    fn culprit_only_change_fires_nothing() {
        // WR-02: a hub's twin appearing moves the culprit `hub` -> `unknown`
        // under the same code and severity: no transition (spec 7.1, 8.1).
        use crate::bos::DataRateVerdict as V;
        let mut prev = usb_snapshot(&["1-1"]);
        let mut hub = rate(V::Degraded);
        hub.culprit = crate::verdict::Culprit::Hub;
        hub.limiting_hub_id = Some("usb:1".into());
        prev.summaries[0].data_rate = Some(hub);
        let mut cur = usb_snapshot(&["1-1"]);
        cur.summaries[0].data_rate = Some(rate(V::Degraded));
        let diff = cur.diff(&prev);
        assert!(diff.verdict_raised.is_empty());
        assert!(diff.verdict_updated.is_empty(), "{diff:?}");
        assert!(diff.verdict_cleared.is_empty());
        // The published envelope still carries the current culprit.
        let now = cur.summaries[0].verdicts();
        assert_eq!(now[0].culprit, crate::verdict::Culprit::Unknown);
        assert_eq!(now[0].fact("limiting_hub_id"), None);
    }

    #[test]
    fn equal_snapshots_with_verdicts_diff_empty() {
        use crate::bos::DataRateVerdict as V;
        let mut snap = usb_snapshot(&["1-1", "1-2"]);
        snap.summaries[0].data_rate = Some(rate(V::Degraded));
        snap.summaries[1].data_rate = Some(rate(V::AtCapability));
        let diff = snap.diff(&snap.clone());
        assert!(diff.is_empty(), "{diff:?}");
    }

    #[test]
    fn usb_link_verdict_only_change_is_changed_but_not_state_changed() {
        let prev = usb_snapshot(&["1-1"]);
        let mut cur = usb_snapshot(&["1-1"]);
        cur.summaries[0]
            .properties
            .push(("usb_link_verdict".into(), "Degraded".into()));
        let diff = cur.diff(&prev);
        assert_eq!(diff.changed, vec!["usb:1-1"]);
        assert!(diff.state_changed.is_empty());
        // No typed verdict moved, so nothing advances the Devices6 generation.
        assert!(!diff.has_generation_events());
        assert!(!diff.is_empty());
    }

    #[test]
    fn data_role_change_is_changed_and_state_changed() {
        let prev = usb_snapshot(&["1-1"]);
        let mut cur = usb_snapshot(&["1-1"]);
        cur.summaries[0]
            .properties
            .push(("data_role".into(), "host".into()));
        let diff = cur.diff(&prev);
        assert_eq!(diff.changed, vec!["usb:1-1"]);
        assert_eq!(diff.state_changed, vec!["usb:1-1"]);
        assert!(diff.has_generation_events());
    }

    #[test]
    fn has_generation_events_covers_entries_state_and_verdicts() {
        use crate::bos::DataRateVerdict as V;
        assert!(!SnapshotDiff::default().has_generation_events());
        let one = |f: fn(&mut SnapshotDiff)| {
            let mut d = SnapshotDiff::default();
            f(&mut d);
            d.has_generation_events()
        };
        assert!(one(|d| d.added.push("usb:1-1".into())));
        assert!(one(|d| d.removed.push("usb:1-1".into())));
        assert!(one(|d| d.state_changed.push("usb:1-1".into())));
        assert!(one(|d| d
            .verdict_raised
            .push(data_rate_change("usb:1-1", "degraded"))));
        assert!(one(|d| d
            .verdict_updated
            .push(data_rate_change("usb:1-1", "degraded"))));
        assert!(one(|d| d
            .verdict_cleared
            .push(data_rate_change("usb:1-1", "degraded"))));
        // Devices5-only channels do not advance the Devices6 generation.
        assert!(!one(|d| d.changed.push("usb:1-1".into())));
        assert!(!one(|d| d.newly_degraded.push(0)));

        // End to end: a verdict-only transition (with its Devices5
        // property) advances the generation through the verdict channel.
        let mut prev = usb_snapshot(&["1-1"]);
        prev.summaries[0].data_rate = Some(rate(V::AtCapability));
        prev.summaries[0]
            .properties
            .push(("usb_link_verdict".into(), "AtCapability".into()));
        let mut cur = usb_snapshot(&["1-1"]);
        cur.summaries[0].data_rate = Some(rate(V::Degraded));
        cur.summaries[0]
            .properties
            .push(("usb_link_verdict".into(), "Degraded".into()));
        let diff = cur.diff(&prev);
        assert_eq!(diff.changed, vec!["usb:1-1"]);
        assert!(diff.state_changed.is_empty());
        assert_eq!(diff.verdict_updated.len(), 1);
        assert!(diff.has_generation_events());
    }

    #[test]
    fn manager_with_missing_sysfs_yields_empty_snapshot() {
        let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root("/no/such/usbeehive/root"));
        mgr.refresh();
        let s = mgr.snapshot();
        assert!(s.usb_devices.is_empty());
        assert!(s.typec_ports.is_empty());
        assert!(s.pd_ports.is_empty());
        assert!(s.thunderbolt_routers.is_empty());
        assert!(s.summaries.is_empty());
    }

    #[test]
    fn transport_usb4_fires_for_port_with_partner_when_usb4_link_present() {
        let port = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let routers = vec![
            ThunderboltRouter {
                route: "0-0".into(),
                is_host: true,
                generation: 4,
                ..Default::default()
            },
            ThunderboltRouter {
                route: "0-1".into(),
                is_host: false,
                generation: 4,
                ..Default::default()
            },
        ];
        let summaries = build_summaries(&[], std::slice::from_ref(&port), &[], &routers);
        let s = &summaries[0];
        assert!(s
            .properties
            .iter()
            .any(|(k, v)| k == "transport.usb4" && v == "true"));
    }

    #[test]
    fn transport_usb4_silent_when_only_tbt3_partner() {
        // USB4-capable host, but the partner is a TBT3-only dock — link
        // runs at TBT3, not USB4.
        let port = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let routers = vec![
            ThunderboltRouter {
                route: "0-0".into(),
                is_host: true,
                generation: 4,
                ..Default::default()
            },
            ThunderboltRouter {
                route: "0-1".into(),
                is_host: false,
                generation: 3,
                ..Default::default()
            },
        ];
        let summaries = build_summaries(&[], std::slice::from_ref(&port), &[], &routers);
        assert!(!summaries[0]
            .properties
            .iter()
            .any(|(k, _)| k == "transport.usb4"));
    }

    #[test]
    fn transport_usb4_silent_for_empty_port() {
        // No partner attached → don't ascribe USB4 to the port even if the
        // system has an active link elsewhere.
        let port = TypeCPort {
            port_number: 0,
            partner: None,
            cable: None,
            ..Default::default()
        };
        let routers = vec![
            ThunderboltRouter {
                route: "0-0".into(),
                is_host: true,
                generation: 4,
                ..Default::default()
            },
            ThunderboltRouter {
                route: "0-1".into(),
                is_host: false,
                generation: 4,
                ..Default::default()
            },
        ];
        let summaries = build_summaries(&[], std::slice::from_ref(&port), &[], &routers);
        assert!(!summaries[0]
            .properties
            .iter()
            .any(|(k, _)| k == "transport.usb4"));
    }

    #[test]
    fn usb_correlation_via_usb_name() {
        // Port with a partner carrying usb_name "2-2" + a matching USB device
        // → subtitle is the USB product string and usb_device property present.
        let port = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner {
                usb_name: "2-2".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let usb_dev = crate::usb::UsbDevice {
            bus_port: "2-2".into(),
            product: "Pixel 7".into(),
            ..Default::default()
        };
        let summaries = build_summaries(&[usb_dev], std::slice::from_ref(&port), &[], &[]);
        let s = &summaries[0];
        // Subtitle should be the USB product string.
        assert_eq!(s.subtitle, "Pixel 7", "expected USB product subtitle");
        // usb_device cross-ref property.
        assert!(
            s.properties
                .iter()
                .any(|(k, v)| k == "usb_device" && v == "usb:2-2"),
            "expected usb_device property"
        );
    }

    #[test]
    fn usb_correlation_noop_for_charger_partner() {
        // Charger port whose partner has empty usb_name → no usb_device property.
        let charger_port = TypeCPort {
            port_number: 1,
            partner: Some(TypeCPartner {
                usb_name: String::new(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let summaries = build_summaries(&[], std::slice::from_ref(&charger_port), &[], &[]);
        let s = &summaries[0];
        // usb_device property must be absent for a charger.
        assert!(
            !s.properties.iter().any(|(k, _)| k == "usb_device"),
            "charger must not get usb_device property"
        );
    }

    #[test]
    fn snapshot_diff_flags_status_only_transition_as_changed() {
        // Port present in both snapshots; only Status changes (Charging -> Connected).
        // Expect diff.changed contains the port's id; added/removed/degraded/resolved empty.
        let port = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner {
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut prev_summaries = build_summaries(&[], std::slice::from_ref(&port), &[], &[]);
        prev_summaries[0].status = crate::summary::Status::Charging;
        let prev = Snapshot {
            summaries: prev_summaries,
            ..Default::default()
        };

        let mut cur_summaries = build_summaries(&[], std::slice::from_ref(&port), &[], &[]);
        cur_summaries[0].status = crate::summary::Status::Connected;
        let cur = Snapshot {
            summaries: cur_summaries,
            ..Default::default()
        };

        let diff = cur.diff(&prev);
        let expected_id = cur.summaries[0].id();
        assert_eq!(
            diff.changed,
            vec![expected_id],
            "status transition must be in changed"
        );
        assert!(diff.added.is_empty(), "added must be empty");
        assert!(diff.removed.is_empty(), "removed must be empty");
        assert!(
            diff.newly_degraded.is_empty(),
            "newly_degraded must be empty"
        );
        assert!(diff.resolved.is_empty(), "resolved must be empty");
        assert!(
            !diff.is_empty(),
            "diff must not be empty when changed is non-empty"
        );
    }

    #[test]
    fn snapshot_diff_ignores_raw_power_jitter() {
        // Port present in both; only raw power magnitudes differ (power_in_mw, contract_mw,
        // pd_contract property). Curated fingerprint is unchanged -> changed must be empty.
        let port = TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let prev_summaries = build_summaries(&[], std::slice::from_ref(&port), &[], &[]);
        let prev = Snapshot {
            summaries: prev_summaries,
            ..Default::default()
        };

        let mut cur_summaries = build_summaries(&[], std::slice::from_ref(&port), &[], &[]);
        cur_summaries[0].power.power_in_mw = 15_000;
        cur_summaries[0].power.contract_mw = 65_000;
        cur_summaries[0]
            .properties
            .push(("pd_contract".into(), "5.0V @ 3.00A".into()));
        let cur = Snapshot {
            summaries: cur_summaries,
            ..Default::default()
        };

        let diff = cur.diff(&prev);
        assert!(
            diff.changed.is_empty(),
            "raw power jitter must not populate changed; got {:?}",
            diff.changed
        );
    }

    #[test]
    fn snapshot_diff_flags_link_speed_change_as_changed() {
        // Same USB device id in both snapshots; link_speed_mbps changes 5000 -> 10000.
        let usb = crate::usb::UsbDevice {
            bus_port: "1-1".into(),
            product: "thing".into(),
            speed: 5000,
            ..Default::default()
        };
        let prev_summaries = build_summaries(std::slice::from_ref(&usb), &[], &[], &[]);
        let prev = Snapshot {
            summaries: prev_summaries,
            ..Default::default()
        };

        let mut cur_summaries = build_summaries(std::slice::from_ref(&usb), &[], &[], &[]);
        cur_summaries[0].link_speed_mbps = 10_000;
        let cur = Snapshot {
            summaries: cur_summaries,
            ..Default::default()
        };

        let diff = cur.diff(&prev);
        let expected_id = cur.summaries[0].id();
        assert!(
            diff.changed.contains(&expected_id),
            "link_speed change must be in changed; got {:?}",
            diff.changed
        );
    }

    /// A one-display snapshot: the Samsung on `card0-DP-1` with `live`,
    /// joined to `port0` with `lanes` DisplayPort lanes when given.
    fn display_snapshot(live: LiveMode, lanes: Option<u32>) -> Snapshot {
        let c = DrmConnector {
            live,
            ..drm_connector(Some(true), Some(129))
        };
        let mut summaries = display::summaries(&[c], &[]);
        let d = summaries[0].display.as_mut().unwrap();
        d.dp_lanes = lanes;
        d.typec_port_id = lanes.map(|_| "typec:port0".to_string());
        Snapshot {
            summaries,
            ..Default::default()
        }
    }

    #[test]
    fn display_changes_are_state_changed() {
        let read = |w, h, hz| LiveMode::Read {
            width_px: w,
            height_px: h,
            refresh_hz: hz,
        };
        let base = display_snapshot(read(2560, 1440, 59.95), Some(4));
        let id = base.summaries[0].id();
        assert!(base.diff(&base.clone()).is_empty());
        // Each of these moves only display facts, so each must reach Devices6
        // as a `changed` event.
        let moved = [
            display_snapshot(read(3440, 1440, 99.98), Some(4)),
            display_snapshot(read(2560, 1440, 120.0), Some(4)),
            display_snapshot(LiveMode::NotDriven, Some(4)),
            display_snapshot(read(2560, 1440, 59.95), Some(2)),
            display_snapshot(read(2560, 1440, 59.95), None),
        ];
        for cur in moved {
            let diff = cur.diff(&base);
            assert_eq!(diff.state_changed, vec![id.clone()], "{diff:?}");
            assert!(diff.has_generation_events());
        }
        // A different monitor on the same connector.
        let mut cur = base.clone();
        cur.summaries[0].display.as_mut().unwrap().monitor_name = Some("Other".into());
        assert_eq!(cur.diff(&base).state_changed, vec![id.clone()]);
        // not_permitted -> not_driven: the status alone moves.
        let a = display_snapshot(LiveMode::NotPermitted, None);
        let b = display_snapshot(LiveMode::NotDriven, None);
        assert_eq!(b.diff(&a).state_changed, vec![id]);
    }

    /// A connector `live_mode_for` can decide without touching `/dev`.
    fn drm_connector(enabled: Option<bool>, connector_id: Option<u32>) -> DrmConnector {
        DrmConnector {
            name: "card1-HDMI-A-1".into(),
            connector_type: "HDMI-A".into(),
            connector: "HDMI-A-1".into(),
            connector_id,
            enabled,
            edid: None,
            typec_link: None,
            live: LiveMode::Unknown,
        }
    }

    #[test]
    fn live_mode_is_not_live_off_sys() {
        use std::path::Path;
        // The root is checked first: a replay is not_live in every build,
        // whatever the connector says.
        for c in [
            drm_connector(Some(true), Some(129)),
            drm_connector(Some(false), None),
        ] {
            assert_eq!(
                live_mode_for(Path::new("/tmp/capture"), &c),
                LiveMode::NotLive
            );
        }
    }

    #[cfg(not(feature = "drm"))]
    #[test]
    fn live_mode_on_sys_is_feature_disabled_without_drm() {
        use std::path::Path;
        let c = drm_connector(Some(true), Some(129));
        assert_eq!(
            live_mode_for(Path::new("/sys/"), &c),
            LiveMode::FeatureDisabled
        );
        assert_eq!(
            live_mode_for(Path::new("/sys"), &c),
            LiveMode::FeatureDisabled
        );
    }

    #[cfg(feature = "drm")]
    #[test]
    fn live_mode_on_sys_with_drm_decides_before_the_ioctl() {
        use std::path::Path;
        let sys = Path::new("/sys");
        assert_eq!(
            live_mode_for(sys, &drm_connector(Some(false), Some(129))),
            LiveMode::NotDriven
        );
        assert_eq!(
            live_mode_for(sys, &drm_connector(Some(true), None)),
            LiveMode::Unknown
        );
        assert_eq!(
            live_mode_for(sys, &drm_connector(None, None)),
            LiveMode::Unknown
        );
    }
}
