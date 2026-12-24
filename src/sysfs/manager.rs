//! Top-level snapshot: enumerate USB + Type-C + PD via [`Sysfs`], build
//! [`DeviceSummary`] aggregates.

use std::time::Instant;

use crate::battery::{BatteryHold, BatteryState};
use crate::cable::CableInfo;
use crate::diagnostic::Bottleneck;
use crate::display::{self, DrmConnector, LiveMode};
use crate::net::NetAdapter;
use crate::power::PowerDeliveryPort;
use crate::summary::distrusted_ucsi_reading;
use crate::summary::BuildContext;
use crate::summary::DeviceSummary;
use crate::thunderbolt::ThunderboltRouter;
use crate::topology::Topology;
use crate::typec::TypeCPort;
use crate::usb::UsbDevice;
use crate::usbids::{self, NameDb};
use crate::verdict::{Family, VerdictChange, VerdictRef};

use super::reader::Sysfs;
use std::path::Path;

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
    /// USB Ethernet interfaces observed in `/sys/class/net/`.
    pub net_adapters: Vec<NetAdapter>,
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
    /// fingerprint before the verdict cleared. Lists every family, raised-only
    /// ones ([`Family::is_raised_only`]) included, so `since_generation`
    /// bookkeeping drops them; neither the `Generation` nor Devices6 counts
    /// those.
    pub verdict_cleared: Vec<VerdictChange>,
    /// Summary ids present in both snapshots whose curated state changed,
    /// judged without the data-rate verdict (Devices6 `DevicesChanged` kind
    /// `changed`, spec 8.2). A verdict-only change reaches Devices6 as a
    /// verdict transition, not also as a `changed`.
    /// It adds the Ethernet `net.carrier`, `net.ifname` and `net.speed_mbps`
    /// (D-20), which the Devices5 fingerprint of [`Self::changed`] never
    /// reads. Computed independently of `changed`: neither is a subset of
    /// the other.
    ///
    /// Its fingerprint also covers the system battery a Type-C entry
    /// carries (status, end threshold, charge behaviour, charge type, AC
    /// online), never the capacity or the charge power, so a 1 % tick or a
    /// power reading alone changes nothing. A change of those battery facts
    /// alone is listed here but not in [`Self::changed`], whose Devices5
    /// fingerprint has no battery and keeps `usb_link_verdict` (D-17).
    ///
    /// The battery's charge power can still reach Devices5 on a UCSI port:
    /// a charging battery that proves the port's UCSI voltage reading wrong
    /// clears the active PDO (see
    /// [`DeviceSummary::from_typec_port_in`]), which also changes the
    /// Devices5 `active_pdo_index`, `pd_contract`, `charging_diag` and
    /// `power_in_mw`. The active PDO is in both fingerprints, so a charge
    /// power crossing that PDO's power lists the port in [`Self::changed`]
    /// as well and sends a Devices5 `DeviceChanged`.
    pub state_changed: Vec<String>,
    /// Summary ids present in both snapshots whose USB `bus_num` or
    /// `dev_num` changed: a replug or re-enumeration that kept the location,
    /// and so the id. In current snapshot order. Devices5 does not read it;
    /// Devices6 plans it as `reconnected` or `changed` (spec 8.2).
    pub reenumerated: Vec<String>,
}

impl SnapshotDiff {
    /// `true` when no entries appeared, disappeared, changed (on either
    /// fingerprint, [`Self::changed`] or [`Self::state_changed`]) or
    /// re-enumerated, and no verdict transitioned. A cleared verdict of a
    /// raised-only family ([`Family::is_raised_only`]) still counts here.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.removed.is_empty()
            && self.newly_degraded.is_empty()
            && self.resolved.is_empty()
            && self.changed.is_empty()
            && self.state_changed.is_empty()
            && self.newly_rate_degraded.is_empty()
            && self.rate_restored.is_empty()
            && self.verdict_raised.is_empty()
            && self.verdict_updated.is_empty()
            && self.verdict_cleared.is_empty()
            && self.state_changed.is_empty()
            && self.reenumerated.is_empty()
    }

    /// `true` exactly for the refreshes that advance the Devices6
    /// `Generation` (spec 2.3): an entry was added, removed or
    /// re-enumerated ([`Self::reenumerated`]), an entry's verdict-free state
    /// changed ([`Self::state_changed`]), or a verdict of any family was
    /// raised, updated or cleared. A `changed` caused only by the Devices5
    /// `usb_link_verdict` key, with no verdict transition, does not count,
    /// and neither does a cleared verdict of a raised-only family
    /// ([`Family::is_raised_only`], spec 8.1). [`Self::verdict_cleared`]
    /// still lists those, so `since_generation` bookkeeping drops them.
    pub fn has_generation_events(&self) -> bool {
        !self.added.is_empty()
            || !self.removed.is_empty()
            || !self.reenumerated.is_empty()
            || !self.state_changed.is_empty()
            || !self.verdict_raised.is_empty()
            || !self.verdict_updated.is_empty()
            || self
                .verdict_cleared
                .iter()
                .any(|c| !c.family.is_raised_only())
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
            .map(|s| (s.id(), (state_fingerprint(s), devices6_fingerprint(s))))
            .collect();

        // `changed` keeps the Devices5 fingerprint (with `usb_link_verdict`,
        // without the battery or `net.*`); `state_changed` is judged on its
        // own fingerprint, which drops the verdict and adds the battery and
        // the Ethernet carrier, name and speed for Devices6 (spec 8.2, D-12,
        // D-17, D-20).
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
            if devices6_fingerprint(s) != *prev_state_fp {
                state_changed.push(id.clone());
            }
            if state_fingerprint(s) != *prev_fp {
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

        // Same id, new USB address: a replug or re-enumeration at the same
        // location (spec 8.2 `reconnected`).
        let prev_addr: HashMap<String, (u32, u32)> = previous
            .summaries
            .iter()
            .filter_map(|s| {
                s.usb_device
                    .as_ref()
                    .map(|d| (s.id(), (d.bus_num, d.dev_num)))
            })
            .collect();
        let reenumerated: Vec<String> = self
            .summaries
            .iter()
            .filter_map(|s| {
                let d = s.usb_device.as_ref()?;
                let id = s.id();
                let before = prev_addr.get(&id)?;
                (*before != (d.bus_num, d.dev_num)).then_some(id)
            })
            .collect();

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
            reenumerated,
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
/// - No `net.*` key is here: Devices5 is frozen. Devices6 adds
///   [`DEVICES6_NET_PROPERTY_KEYS`]; `net.operstate` and the error counters
///   stay out of both, since a counter ticks with traffic and operstate
///   moves with carrier anyway, so either would make `changed` a heartbeat.
const FINGERPRINTED_PROPERTY_KEYS: [&str; 5] = [
    "data_role",
    "usb_link_verdict",
    "port.peer_state",
    "power.source",
    "kernel.quirks",
];

/// Ethernet keys only the Devices6 fingerprint reads (D-20): carrier and
/// negotiated speed, the two link facts a consumer re-reads on, and the
/// interface name, which a rename (`eth0` to `enx…`, a udev rename at
/// plug-in) changes in the `network` section. The kernel sends no uevent
/// for carrier or speed, so the daemon's timer refresh finds them; a
/// rename comes as a `net` uevent. None of them ticks with traffic.
const DEVICES6_NET_PROPERTY_KEYS: [&str; 3] = ["net.carrier", "net.ifname", "net.speed_mbps"];

/// The frozen Devices5 USB4 flag: system-wide, so it is set on every port
/// with a partner while any USB4 link is up. Devices6 and the CLI go by
/// [`DeviceSummary::usb4_active`] instead.
const SYSTEM_USB4_PROPERTY_KEY: &str = "transport.usb4";

/// Which interface a state fingerprint is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fingerprint {
    /// Devices5 `DeviceChanged`: keeps `usb_link_verdict`, reads no `net.*`
    /// key (frozen).
    Devices5,
    /// Devices6 `DevicesChanged` `changed`: drops `usb_link_verdict`, adds
    /// [`DEVICES6_NET_PROPERTY_KEYS`], and reads USB4 per port instead of
    /// [`SYSTEM_USB4_PROPERTY_KEY`].
    Devices6,
}

/// Build a deterministic state fingerprint for [`DeviceSummary`] that covers
/// only the curated user-visible fields. Raw power magnitudes (`power_in_mw`,
/// `power_out_mw`, `contract_mw`) and raw-magnitude properties (`pd_contract`,
/// `charger_max`, `usb_max_power_ma`, …) are deliberately excluded so that
/// the daemon's ~500ms poll jitter does not wake consumers.
fn state_fingerprint(s: &crate::summary::DeviceSummary) -> String {
    state_fingerprint_with(s, Fingerprint::Devices5)
}

/// [`state_fingerprint`] for one interface. Devices5 `changed` includes the
/// data-rate verdict key (`usb_link_verdict`); Devices6 `changed` leaves it
/// out, since a verdict-only change reaches Devices6 as a verdict
/// transition (spec 8.2), and adds [`DEVICES6_NET_PROPERTY_KEYS`] (D-20).
/// Its status and role are the live ones ([`DeviceSummary::live_status`]).
fn state_fingerprint_with(s: &crate::summary::DeviceSummary, which: Fingerprint) -> String {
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
        .filter(|(k, _)| match which {
            Fingerprint::Devices5 => {
                FINGERPRINTED_PROPERTY_KEYS.contains(&k.as_str()) || k.starts_with("transport.")
            }
            Fingerprint::Devices6 => {
                (FINGERPRINTED_PROPERTY_KEYS.contains(&k.as_str()) && k != VERDICT_PROPERTY_KEY)
                    || DEVICES6_NET_PROPERTY_KEYS.contains(&k.as_str())
                    || (k.starts_with("transport.") && k != SYSTEM_USB4_PROPERTY_KEY)
            }
        })
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    // Devices6 publishes USB4 per port, so a dock on another port changes
    // nothing here.
    if let (Fingerprint::Devices6, Some(on)) = (which, s.usb4_active) {
        curated_props.push(("usb4_active", if on { "true" } else { "false" }));
    }
    curated_props.sort_by_key(|(k, _)| *k);
    let props_str = curated_props
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(",");

    // Devices6 publishes the live power direction. Across a role swap with a
    // dual-role partner the frozen fields stay `Charging` and `Sink`.
    let (status, power) = match which {
        Fingerprint::Devices5 => (s.status, s.power),
        Fingerprint::Devices6 => (s.live_status(), s.live_power()),
    };

    format!(
        "{:?}|{:?}|{}|{}|{}|{}|{}{}",
        status,
        power.power_role,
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

/// The Devices6 state fingerprint: [`state_fingerprint_with`] without the
/// verdict key, plus [`battery_fingerprint`].
fn devices6_fingerprint(s: &DeviceSummary) -> String {
    format!(
        "{}|{}",
        state_fingerprint_with(s, Fingerprint::Devices6),
        battery_fingerprint(s)
    )
}

/// The battery facts a Devices6 consumer re-reads on: the wire tokens of
/// the status, charge behaviour and charge type, the start and end
/// thresholds and AC online, joined with `|`; empty without a battery
/// (D-12).
///
/// Never the capacity or the charge power: both move while nobody touches
/// the machine, and a `power_supply` uevent for a 1 % tick must not wake
/// any consumer. They still show in whatever a real change renders.
fn battery_fingerprint(s: &DeviceSummary) -> String {
    let Some(b) = &s.battery else {
        return String::new();
    };
    format!(
        "{}|{}|{}|{}|{}|{}",
        b.status.wire_token(),
        b.charge_behaviour.map_or("", |c| c.wire_token()),
        b.charge_type.map_or("", |c| c.wire_token()),
        b.charge_start_threshold_pct
            .map_or(String::new(), |t| t.to_string()),
        b.charge_end_threshold_pct
            .map_or(String::new(), |t| t.to_string()),
        b.ac_online.map_or("", |on| if on { "1" } else { "0" }),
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
    names: NameDb,
    /// The fault tracker and the origin of its observation clock, both set
    /// by [`DeviceManager::enable_fault_tracking`].
    fault: Option<(crate::fault::FaultTracker, std::time::Instant)>,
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
            names: NameDb::default(),
            fault: None,
        }
    }

    /// Track mid-session faults (LIVE-02) from the next refresh on: hub-port
    /// over-current counter rises and re-enumerations under an attached
    /// Type-C partner fill [`DeviceSummary::fault`]. The daemon enables it;
    /// the one-shot CLI never does, so it shows no hint. Calling it again
    /// keeps the existing tracker and what it has counted.
    pub fn enable_fault_tracking(&mut self) {
        if self.fault.is_none() {
            self.fault = Some((
                crate::fault::FaultTracker::default(),
                std::time::Instant::now(),
            ));
        }
    }

    /// Queue a fault uevent note (an `OVER_CURRENT_*` uevent,
    /// [`crate::fault::OverCurrentNote`], or a Type-C partner `add` /
    /// `remove`, [`crate::fault::PartnerNote`]) for the next refresh.
    /// Without fault tracking ([`DeviceManager::enable_fault_tracking`]) the
    /// note is dropped.
    pub fn note_fault(&mut self, note: impl Into<crate::fault::FaultNote>) {
        if let Some((tracker, _)) = self.fault.as_mut() {
            tracker.note(note);
        }
    }

    /// Name vendors from the `usb.ids` file at `path` (LINK-07). A missing,
    /// non-regular or oversized file leaves the manager on the built-in
    /// vendor table. Takes effect at the next [`Self::refresh`].
    pub fn with_usb_ids(mut self, path: &Path) -> Self {
        self.names.set_usb_ids(usbids::load(path));
        self
    }

    /// Name matching cables from the fingerprints file at `path` (LINK-08,
    /// [`crate::fingerprints`]). A missing, non-regular or oversized file
    /// loads nothing. Takes effect at the next [`Self::refresh`]. Needs the
    /// `cli` or `dbus` feature (the JSON parser).
    #[cfg(any(feature = "cli", feature = "dbus"))]
    pub fn with_fingerprints(mut self, path: &Path) -> Self {
        self.names.set_fingerprints(crate::fingerprints::load(path));
        self
    }

    /// Load the system name databases the environment points at: the first
    /// of the `usb.ids` files [`usbids::usb_ids_candidates`] lists that
    /// loads (an oversized or unreadable one is skipped, an explicit
    /// `$USBEEHIVE_USB_IDS` is the only candidate) and (with the `cli` or
    /// `dbus` feature) the cable fingerprints file at
    /// [`crate::fingerprints::fingerprints_path`] when it exists.
    /// [`Self::new`] and [`Self::with_sysfs`] read no name file; the CLI
    /// and the daemon call this.
    pub fn with_system_names(self) -> Self {
        let env = |k: &str| std::env::var(k).ok();
        let mut mgr = self;
        if let Some(ids) = usbids::usb_ids_candidates(env, Path::is_file)
            .iter()
            .find_map(|p| usbids::load(p))
        {
            mgr.names.set_usb_ids(Some(ids));
        }
        #[cfg(any(feature = "cli", feature = "dbus"))]
        let mgr = match crate::fingerprints::fingerprints_path(env).filter(|p| p.is_file()) {
            Some(p) => mgr.with_fingerprints(&p),
            None => mgr,
        };
        mgr
    }

    /// The name databases this manager builds summaries with.
    pub fn names(&self) -> &NameDb {
        &self.names
    }

    /// Re-read every backing directory and rebuild [`Snapshot::summaries`].
    ///
    /// Answers at once: a charger port running on battery gets its
    /// `on_battery_with_charger` verdict on this very refresh. Long-running
    /// callers that want the 5 s hold use [`Self::refresh_with_hold`].
    pub fn refresh(&mut self) {
        self.refresh_with_resume(false);
    }

    /// [`DeviceManager::refresh`], telling the fault tracker whether this
    /// refresh falls inside the suspend and resume window. With `resumed`
    /// set, fault baselines are rebased and nothing is counted, so a device
    /// the system re-enumerated on resume raises no hint. Without fault
    /// tracking the flag has no effect.
    pub fn refresh_with_resume(&mut self, resumed: bool) {
        let raw = self.read_raw();
        let mut summaries = raw.build(&self.names, false);
        self.track_faults(&mut summaries, resumed);
        self.snapshot = raw.into_snapshot(summaries);
    }

    /// [`Self::refresh`] with the on-battery hold (D-11): the
    /// `on_battery_with_charger` charging verdict appears only once its
    /// condition has held for the whole of `hold`.
    ///
    /// Reads sysfs once and builds the summaries as [`Self::refresh`] does.
    /// The condition is "some summary's battery-aware `charging` is
    /// [`crate::diagnostic::Bottleneck::OnBatteryWithCharger`]", one hold for
    /// every port. It feeds `hold.observe(condition, now)`; while the hold
    /// has not elapsed, the summaries are rebuilt from the same read with
    /// the verdict held back
    /// ([`BuildContext::with_on_battery_pending`]), so no second sysfs read
    /// can race the first. Devices5's `charging_diag` is the same either
    /// way.
    ///
    /// Returns the instant the caller should refresh again (the hold
    /// deadline), or `None` when no wake is needed.
    pub fn refresh_with_hold(&mut self, hold: &mut BatteryHold, now: Instant) -> Option<Instant> {
        self.refresh_with_hold_and_resume(hold, now, false)
    }

    /// [`Self::refresh_with_hold`] and [`Self::refresh_with_resume`] in one
    /// read: the on-battery hold decides the charging verdict, then the
    /// fault tracker (when enabled) observes the final summaries with
    /// `resumed`. The daemon refreshes through this.
    pub fn refresh_with_hold_and_resume(
        &mut self,
        hold: &mut BatteryHold,
        now: Instant,
        resumed: bool,
    ) -> Option<Instant> {
        let raw = self.read_raw();
        let mut summaries = raw.build(&self.names, false);
        let condition = summaries.iter().any(|s| {
            s.charging
                .as_ref()
                .is_some_and(|c| c.bottleneck == Bottleneck::OnBatteryWithCharger)
        });
        let (elapsed, wake) = hold.observe(condition, now);
        if condition && !elapsed {
            summaries = raw.build(&self.names, true);
        }
        self.track_faults(&mut summaries, resumed);
        self.snapshot = raw.into_snapshot(summaries);
        wake
    }

    /// Feed `summaries` to the fault tracker, when fault tracking is on, and
    /// fill their [`DeviceSummary::fault`] hints. Called once per refresh,
    /// on the final summaries.
    fn track_faults(&mut self, summaries: &mut [DeviceSummary], resumed: bool) {
        if let Some((tracker, origin)) = self.fault.as_mut() {
            // The tracker only compares observation times with each other,
            // so any monotonic origin will do.
            tracker.observe(summaries, resumed, origin.elapsed());
            tracker.apply(summaries);
        }
    }

    /// One read of every backing directory, before any summary is built,
    /// with the UCSI readings the current snapshot distrusts
    /// ([`BuildContext::ucsi_distrusted`]).
    fn read_raw(&self) -> RawRead {
        let supplies = self.sysfs.power_supplies();
        let mut net_adapters = self.sysfs.usb_net_adapters();
        carry_link_maxima(&mut net_adapters, &self.snapshot.net_adapters);
        let mut displays = self.sysfs.drm_connectors();
        for c in &mut displays {
            c.live = live_mode_for(&self.sysfs, c);
        }
        RawRead {
            usb_devices: self.sysfs.usb_devices(),
            typec_ports: self.sysfs.typec_ports(),
            pd_ports: self.sysfs.pd_ports(),
            thunderbolt_routers: self.sysfs.thunderbolt_routers(),
            battery: supplies.battery_state(),
            online_feeds: supplies.online_feeds,
            mains_online: supplies.mains_online,
            ucsi_distrusted: self
                .snapshot
                .summaries
                .iter()
                .filter_map(distrusted_ucsi_reading)
                .collect(),
            net_adapters,
            displays,
        }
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

/// Keep the last known `ethtool` maxima of every adapter in `current` that
/// has none this round, taken from the same adapter (same `ifname` on the
/// same `usb_bus_port`) in `previous`.
///
/// The probe answers `None` both for a permanent cause (no ethtool family,
/// `EOPNOTSUPP`) and a transient one (a timeout on a busy host, `EBUSY`
/// mid-resume, a rename race). Treating one failed round as "no maximum"
/// would clear `below_adapter_maximum` and raise it again on the next good
/// probe, each time a `VerdictChanged` signal and a Devices6 generation.
/// An adapter that was never probed successfully has nothing to carry, and
/// one that leaves the snapshot, or comes back under another name or
/// port, starts fresh.
fn carry_link_maxima(current: &mut [NetAdapter], previous: &[NetAdapter]) {
    for a in current
        .iter_mut()
        .filter(|a| a.adapter_max_mbps.is_none() && a.advertised_max_mbps.is_none())
    {
        if let Some(p) = previous
            .iter()
            .find(|p| p.ifname == a.ifname && p.usb_bus_port == a.usb_bus_port)
        {
            a.adapter_max_mbps = p.adapter_max_mbps;
            a.advertised_max_mbps = p.advertised_max_mbps;
        }
    }
}

/// The raw lists of one sysfs read, kept so the summaries can be rebuilt
/// from the same read.
struct RawRead {
    usb_devices: Vec<UsbDevice>,
    typec_ports: Vec<TypeCPort>,
    pd_ports: Vec<PowerDeliveryPort>,
    thunderbolt_routers: Vec<ThunderboltRouter>,
    battery: Option<BatteryState>,
    /// Online external supplies other than `Mains`.
    online_feeds: Vec<String>,
    /// Whether a `Mains` supply reads online (`None`: none published).
    mains_online: Option<bool>,
    /// UCSI readings the previous snapshot distrusted.
    ucsi_distrusted: Vec<(i32, u32)>,
    /// USB Ethernet interfaces, with the last known link maxima carried.
    net_adapters: Vec<NetAdapter>,
    /// Connected external DRM connectors, each with its live mode resolved.
    displays: Vec<DrmConnector>,
}

impl RawRead {
    /// The summaries of this read, vendors named from `names`, with the
    /// on-battery verdict held back when `on_battery_pending`.
    fn build(&self, names: &NameDb, on_battery_pending: bool) -> Vec<DeviceSummary> {
        let mut summaries = build_summaries_ctx(
            &self.usb_devices,
            &self.typec_ports,
            &self.pd_ports,
            &self.thunderbolt_routers,
            PowerContext {
                names: Some(names),
                battery: self.battery.as_ref(),
                online_feeds: &self.online_feeds,
                mains_online: self.mains_online,
                on_battery_pending,
                ucsi_distrusted: &self.ucsi_distrusted,
                net_adapters: &self.net_adapters,
            },
        );
        summaries.extend(display::summaries(&self.displays, &self.typec_ports));
        summaries
    }

    /// The snapshot of this read with `summaries`.
    fn into_snapshot(self, summaries: Vec<DeviceSummary>) -> Snapshot {
        Snapshot {
            usb_devices: self.usb_devices,
            typec_ports: self.typec_ports,
            pd_ports: self.pd_ports,
            thunderbolt_routers: self.thunderbolt_routers,
            summaries,
            net_adapters: self.net_adapters,
            displays: self.displays,
        }
    }
}

/// The live-mode outcome for a display read through `sysfs`. Only the live
/// handle ([`Sysfs::is_live`]) ever reads the live mode, whatever the build
/// (D-13a): the handle is checked before the `drm` feature, so replayed
/// output (`--sysfs-root`, captures, fixtures) is identical with and
/// without it.
fn live_mode_for(sysfs: &Sysfs, c: &DrmConnector) -> LiveMode {
    if !sysfs.is_live() {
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
/// `tb` carries the Thunderbolt / USB4 router list: every non-host router
/// and XDomain peer becomes a `tb:<route>` entry, and the list derives the
/// `transport.usb4` property on Type-C ports when both ends of the link
/// negotiated USB4. Pass `&[]` if you don't have the data.
///
/// Builds without power-supply state: no summary carries
/// [`DeviceSummary::battery`].
pub fn build_summaries(
    usb: &[UsbDevice],
    ports: &[TypeCPort],
    pd: &[PowerDeliveryPort],
    tb: &[ThunderboltRouter],
) -> Vec<DeviceSummary> {
    build_summaries_ctx(usb, ports, pd, tb, PowerContext::default())
}

/// [`build_summaries`] with name databases: vendor names come from `names`
/// (system `usb.ids` first, then the built-in table).
pub fn build_summaries_with(
    names: &NameDb,
    usb: &[UsbDevice],
    ports: &[TypeCPort],
    pd: &[PowerDeliveryPort],
    tb: &[ThunderboltRouter],
) -> Vec<DeviceSummary> {
    build_summaries_ctx(
        usb,
        ports,
        pd,
        tb,
        PowerContext {
            names: Some(names),
            ..PowerContext::default()
        },
    )
}

/// [`build_summaries`] plus the USB Ethernet interfaces `net`, which join
/// their USB device's summary as [`DeviceSummary::network`].
pub fn build_summaries_with_net(
    usb: &[UsbDevice],
    ports: &[TypeCPort],
    pd: &[PowerDeliveryPort],
    tb: &[ThunderboltRouter],
    net: &[NetAdapter],
) -> Vec<DeviceSummary> {
    build_summaries_ctx(
        usb,
        ports,
        pd,
        tb,
        PowerContext {
            net_adapters: net,
            ..PowerContext::default()
        },
    )
}

/// The live facts [`build_summaries_ctx`] hands to every summary through
/// [`BuildContext`]: the name databases, the power supplies and the USB
/// Ethernet interfaces.
#[derive(Default)]
struct PowerContext<'a> {
    /// [`BuildContext::names`]; `None` names vendors from the built-in
    /// table only.
    names: Option<&'a NameDb>,
    /// The system battery state, which every Type-C port summary carries.
    battery: Option<&'a BatteryState>,
    /// [`BuildContext::online_feeds`].
    online_feeds: &'a [String],
    /// [`BuildContext::mains_online`].
    mains_online: Option<bool>,
    /// [`BuildContext::on_battery_pending`].
    on_battery_pending: bool,
    /// [`BuildContext::ucsi_distrusted`].
    ucsi_distrusted: &'a [(i32, u32)],
    /// [`BuildContext::net_adapters`].
    net_adapters: &'a [NetAdapter],
}

/// [`build_summaries`] with the name databases ([`BuildContext::names`]),
/// the system battery state, the online supplies besides `Mains`
/// ([`BuildContext::online_feeds`]), the `Mains` supply state
/// ([`BuildContext::mains_online`]), the on-battery hold state
/// ([`BuildContext::on_battery_pending`]), the UCSI readings the previous
/// refresh distrusted ([`BuildContext::ucsi_distrusted`]) and the USB
/// Ethernet interfaces ([`BuildContext::net_adapters`]).
fn build_summaries_ctx(
    usb: &[UsbDevice],
    ports: &[TypeCPort],
    pd: &[PowerDeliveryPort],
    tb: &[ThunderboltRouter],
    power: PowerContext<'_>,
) -> Vec<DeviceSummary> {
    // Pass 1: index the whole snapshot once. Pass 2: build every summary
    // from its raw struct plus this shared, read-only context.
    let topo = Topology::build(usb, ports, pd, tb);
    let mut ctx = BuildContext::with_topology(&topo)
        .with_battery(power.battery)
        .with_online_feeds(power.online_feeds)
        .with_mains_online(power.mains_online)
        .with_on_battery_pending(power.on_battery_pending)
        .with_ucsi_distrusted(power.ucsi_distrusted)
        .with_net_adapters(power.net_adapters);
    ctx.names = power.names;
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
        // surfaces through the `thunderbolt` subsystem. `transport.usb4` is
        // the frozen Devices5 signal, system-wide on purpose: it fires when
        // the system has an active USB4 link AND this port has a partner.
        // The per-port answer is `DeviceSummary::usb4_active`.
        if usb4_link && tc.partner.is_some() {
            summary
                .properties
                .push((SYSTEM_USB4_PROPERTY_KEY.into(), "true".into()));
        }
        out.push(summary);
    }

    for d in usb {
        if d.is_root_hub {
            continue;
        }
        out.push(DeviceSummary::from_usb_device_in(d, &ctx));
    }

    // Thunderbolt routers and XDomain peers are their own `tb:` entries;
    // host routers are the local controller, not entries (D-03).
    for r in tb.iter().filter(|r| !r.is_host) {
        out.push(DeviceSummary::from_thunderbolt_router_in(r, &ctx));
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
    fn non_host_routers_become_tb_entries() {
        let host = ThunderboltRouter {
            route: "0-0".into(),
            is_host: true,
            generation: 4,
            ..Default::default()
        };
        let dock = ThunderboltRouter {
            route: "0-1".into(),
            generation: 3,
            ..Default::default()
        };
        let out = build_summaries(&[], &[], &[], &[host, dock]);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].id(), "tb:0-1");
        assert_eq!(out[0].category, Category::ThunderboltDevice);
    }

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
    fn an_unlinked_pd_node_pairs_with_no_port_even_as_the_only_one() {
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
        assert_eq!(summaries[0].power_delivery, None);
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

    /// `usb:1-1` before and after, differing only in the `net.*` property
    /// `key` (`before` to `after`).
    fn net_only_diff(key: &str, before: &str, after: &str) -> SnapshotDiff {
        let mut prev = usb_snapshot(&["1-1"]);
        let mut cur = usb_snapshot(&["1-1"]);
        prev.summaries[0]
            .properties
            .push((key.into(), before.into()));
        cur.summaries[0].properties.push((key.into(), after.into()));
        cur.diff(&prev)
    }

    #[test]
    fn ethernet_carrier_speed_or_name_change_is_state_changed_only() {
        for (key, before, after) in [
            ("net.carrier", "true", "false"),
            ("net.speed_mbps", "1000", "100"),
            ("net.ifname", "eth0", "enx00e04c680001"),
        ] {
            let diff = net_only_diff(key, before, after);
            assert_eq!(diff.state_changed, vec!["usb:1-1"], "{key}");
            // Devices5 is frozen: no `DeviceChanged` for a net fact.
            assert!(diff.changed.is_empty(), "{key}");
            assert!(!diff.is_empty(), "{key}");
            assert!(diff.has_generation_events(), "{key}");
        }
    }

    #[test]
    fn ethernet_counters_and_operstate_change_nothing() {
        for (key, before, after) in [
            ("net.rx_errors", "0", "7"),
            ("net.tx_errors", "0", "7"),
            ("net.operstate", "up", "down"),
        ] {
            let diff = net_only_diff(key, before, after);
            assert!(diff.is_empty(), "{key}: {diff:?}");
        }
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

    fn probed_adapter(ifname: &str, bus_port: &str, max: Option<u32>) -> NetAdapter {
        NetAdapter {
            ifname: ifname.into(),
            usb_bus_port: bus_port.into(),
            speed_mbps: Some(1000),
            carrier: Some(true),
            adapter_max_mbps: max,
            advertised_max_mbps: max,
            ..Default::default()
        }
    }

    #[test]
    fn link_maxima_carry_over_a_failed_probe_of_the_same_adapter() {
        let previous = [
            probed_adapter("enx0", "2-1", Some(2500)),
            probed_adapter("enx1", "2-2", Some(5000)),
        ];
        let mut current = [
            // Probe failed this round: keeps 2500.
            probed_adapter("enx0", "2-1", None),
            // Same name on another port: a different adapter.
            probed_adapter("enx1", "2-3", None),
            // Never seen before.
            probed_adapter("enx2", "2-4", None),
        ];
        carry_link_maxima(&mut current, &previous);
        assert_eq!(current[0].adapter_max_mbps, Some(2500));
        assert_eq!(current[0].advertised_max_mbps, Some(2500));
        assert_eq!(current[1].adapter_max_mbps, None);
        assert_eq!(current[2].adapter_max_mbps, None);

        // A fresh probe result wins over the previous one.
        let mut current = [probed_adapter("enx0", "2-1", Some(1000))];
        carry_link_maxima(&mut current, &previous);
        assert_eq!(current[0].adapter_max_mbps, Some(1000));
    }

    #[test]
    fn a_failed_probe_does_not_flap_below_adapter_maximum() {
        use std::fs;
        use std::os::unix::fs::symlink;
        let tmp = crate::sysfs::reader::tempdir_lite::TmpDir::new("usbee-mgr-net");
        let root = tmp.path();
        let usb = root.join("bus/usb/devices/2-1");
        let iface = usb.join("2-1:1.0");
        fs::create_dir_all(&iface).unwrap();
        for (k, v) in [
            ("idVendor", "0bda"),
            ("idProduct", "8156"),
            ("speed", "5000"),
        ] {
            fs::write(usb.join(k), v).unwrap();
        }
        symlink(root.join("bus/usb"), iface.join("subsystem")).unwrap();
        symlink("2-1/2-1:1.0", root.join("bus/usb/devices/2-1:1.0")).unwrap();
        let net = root.join("class/net/enx0");
        fs::create_dir_all(&net).unwrap();
        for (k, v) in [("type", "1"), ("speed", "1000"), ("carrier", "1")] {
            fs::write(net.join(k), v).unwrap();
        }
        symlink("../../../2-1:1.0", net.join("device")).unwrap();

        let verdict = |mgr: &DeviceManager| {
            mgr.devices()
                .iter()
                .find(|s| s.id() == "usb:2-1")
                .expect("usb:2-1")
                .verdicts()
                .into_iter()
                .find(|v| v.family == Family::Network)
                .map(|v| v.code)
        };

        let mut mgr = DeviceManager::with_sysfs(Sysfs::with_root(root));
        mgr.refresh();
        assert_eq!(mgr.snapshot().net_adapters.len(), 1);
        assert_eq!(verdict(&mgr), None, "a fixture root is never probed");

        // As if the last refresh's probe read a 2.5 Gbps adapter.
        mgr.snapshot.net_adapters[0].adapter_max_mbps = Some(2500);
        mgr.snapshot.net_adapters[0].advertised_max_mbps = Some(2500);
        // This refresh's probe gives nothing (a fixture root, like a
        // timed-out probe on `/sys`): the maxima and the verdict stay.
        mgr.refresh();
        assert_eq!(mgr.snapshot().net_adapters[0].adapter_max_mbps, Some(2500));
        assert_eq!(verdict(&mgr), Some("below_adapter_maximum"));
        mgr.refresh();
        assert_eq!(verdict(&mgr), Some("below_adapter_maximum"));

        // The adapter leaves: nothing is remembered for its return.
        fs::remove_dir_all(&net).unwrap();
        mgr.refresh();
        assert!(mgr.snapshot().net_adapters.is_empty());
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
    fn live_mode_is_not_live_on_a_replayed_handle() {
        // The handle is checked first: a replay is not_live in every build,
        // whatever the connector says, even when its path is `/sys`.
        for sysfs in [Sysfs::with_root("/tmp/capture"), Sysfs::with_root("/sys")] {
            for c in [
                drm_connector(Some(true), Some(129)),
                drm_connector(Some(false), None),
            ] {
                assert_eq!(live_mode_for(&sysfs, &c), LiveMode::NotLive);
            }
        }
    }

    #[cfg(not(feature = "drm"))]
    #[test]
    fn live_mode_on_sys_is_feature_disabled_without_drm() {
        let c = drm_connector(Some(true), Some(129));
        assert_eq!(
            live_mode_for(&Sysfs::linux(), &c),
            LiveMode::FeatureDisabled
        );
    }

    #[cfg(feature = "drm")]
    #[test]
    fn live_mode_on_sys_with_drm_decides_before_the_ioctl() {
        let sys = Sysfs::linux();
        assert_eq!(
            live_mode_for(&sys, &drm_connector(Some(false), Some(129))),
            LiveMode::NotDriven
        );
        assert_eq!(
            live_mode_for(&sys, &drm_connector(Some(true), None)),
            LiveMode::Unknown
        );
        assert_eq!(
            live_mode_for(&sys, &drm_connector(None, None)),
            LiveMode::Unknown
        );
    }

    /// One USB device `1-1` on bus 1 with `dev_num`, plus Type-C `port0`.
    fn numbered_snapshot(dev_num: u32, port_number: i32) -> Snapshot {
        let devs = [UsbDevice {
            bus_port: "1-1".into(),
            product: "Disk".into(),
            bus_num: 1,
            dev_num,
            ..Default::default()
        }];
        let ports = [TypeCPort {
            port_name: "port0".into(),
            port_number,
            ..Default::default()
        }];
        Snapshot {
            summaries: build_summaries(&devs, &ports, &[], &[]),
            ..Default::default()
        }
    }

    #[test]
    fn reenumeration_at_the_same_location_is_listed() {
        let prev = numbered_snapshot(2, 0);
        let cur = numbered_snapshot(5, 0);
        let diff = cur.diff(&prev);
        assert_eq!(diff.reenumerated, vec!["usb:1-1"]);
        assert!(diff.added.is_empty());
        assert!(diff.removed.is_empty());
        assert!(diff.has_generation_events());
        assert!(!diff.is_empty());

        let mut moved_bus = numbered_snapshot(2, 0);
        if let Some(d) = moved_bus.summaries[1].usb_device.as_mut() {
            d.bus_num = 3;
        }
        assert_eq!(moved_bus.diff(&prev).reenumerated, vec!["usb:1-1"]);
    }

    #[test]
    fn same_dev_num_is_not_a_reenumeration_and_type_c_is_never_listed() {
        let prev = numbered_snapshot(2, 0);
        let cur = numbered_snapshot(2, 1);
        let diff = cur.diff(&prev);
        assert!(diff.reenumerated.is_empty());
        assert!(numbered_snapshot(2, 0).diff(&prev).reenumerated.is_empty());
    }

    #[test]
    fn a_cleared_raised_only_verdict_does_not_advance_the_generation() {
        use crate::verdict::{Culprit, Severity, VerdictKey};
        let cleared = |family| SnapshotDiff {
            verdict_cleared: vec![VerdictChange {
                id: "usb:1-1".into(),
                family,
                key: VerdictKey {
                    code: "disconnect_storm",
                    severity: Severity::Warning,
                    culprit: Culprit::Unknown,
                },
            }],
            ..Default::default()
        };
        let fault = cleared(Family::Fault);
        assert!(!fault.has_generation_events());
        assert!(!fault.is_empty());
        assert!(cleared(Family::Charging).has_generation_events());
    }
}
