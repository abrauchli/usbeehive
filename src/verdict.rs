//! Generic verdict envelope (Devices6 design spec 7.1, MODEL-02).
//!
//! Every verdict family (charging, data rate, hub power, and the families
//! later phases add) shares one shape, [`VerdictRef`]: `family`, `code`,
//! `severity`, `culprit`, `summary`, `detail` and typed `facts`. A client
//! renders, mutes and notifies on all of them with one code path, and a new
//! family adds codes and one producer, never a new shape.
//!
//! The typed family values stay on [`DeviceSummary`]
//! ([`DeviceSummary::charging_diag`], [`DeviceSummary::data_rate`], …). The
//! envelope is derived from them on demand by [`DeviceSummary::verdicts`]
//! and never stored, so a test or a caller that mutates a typed field can
//! never leave a stale envelope behind.
//!
//! Wire tokens come from explicit `match` arms (`wire_token`), never from
//! the Rust variant names, so renaming a variant cannot change the wire.
//!
//! `summary` and `detail` state the finding and leave remedies to the client
//! (spec 7.1): "Linked at 480 Mbps", not "move it to a faster port". Facts
//! the daemon could not read are left out, never sent as `0`.

use serde::Serialize;

use crate::bos::{hub_version_label, rate_str, DataRateAssessment, DataRateVerdict};
use crate::diagnostic::{Bottleneck, ChargingDiagnostic};
use crate::summary::DeviceSummary;
use crate::usb::UsbDevice;

/// Verdict family (spec table 4.41). Families are added by later phases,
/// never renamed; [`Family::ALL`] fixes the publication order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    /// Charging bottleneck on a Type-C port.
    Charging,
    /// BOS capability against negotiated speed on one USB device.
    DataRate,
    /// Host, cable, hub and device ceilings against the active rate on one
    /// port, published on the entry attached to the port
    /// ([`crate::datalink`]).
    DataLink,
    /// Graded cable trust on a Type-C port ([`crate::trust`]).
    CableTrust,
    /// USB network adapter throughput against its USB link, and against
    /// the adapter's own maximum when built with `ethtool`.
    Network,
    /// External monitor mode: the live KMS mode against the monitor's EDID
    /// top mode, on `display` entries. Never names the cable.
    Display,
    /// Mid-session fault hints (LIVE-02): hub-port over-current and
    /// re-enumeration under an attached Type-C partner. Raised only: never
    /// `cleared` ([`Family::is_raised_only`]).
    Fault,
    /// Bus-powered hub budget against the children's declared draw.
    HubPower,
}

impl Family {
    /// Every family, in spec table 4.41 order. Verdicts are listed in this
    /// order.
    pub const ALL: [Family; 8] = [
        Family::Charging,
        Family::DataRate,
        Family::DataLink,
        Family::CableTrust,
        Family::Network,
        Family::Display,
        Family::Fault,
        Family::HubPower,
    ];

    /// The family's wire token (spec table 4.41).
    pub fn wire_token(self) -> &'static str {
        match self {
            Family::Charging => "charging",
            Family::DataRate => "data_rate",
            Family::DataLink => "data_link",
            Family::CableTrust => "cable_trust",
            Family::Network => "network",
            Family::Display => "display",
            Family::Fault => "fault",
            Family::HubPower => "hub_power",
        }
    }

    /// `true` for a raised-only family (spec 8.1): its verdict is raised
    /// and updated, but disappears with its entry or its connection and
    /// never fires `cleared`. Only [`Family::Fault`].
    pub fn is_raised_only(self) -> bool {
        matches!(self, Family::Fault)
    }

    /// Position of this family in [`Family::ALL`].
    pub fn index(self) -> usize {
        Family::ALL
            .iter()
            .position(|f| *f == self)
            .unwrap_or(Family::ALL.len())
    }
}

/// Verdict severity (spec table 4.42). `warning` is the only severity that
/// deserves a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// Nothing worth publishing: a producer that returns this severity
    /// publishes no verdict. Has no wire token.
    Fine,
    /// A finding with nothing to act on.
    Info,
    /// Something holds the connection below what it could do; worth
    /// showing, not worth interrupting for.
    Notice,
    /// Actionable now; badge and notification are appropriate.
    Warning,
}

impl Severity {
    /// The severity's wire token (spec table 4.42); `None` for
    /// [`Severity::Fine`], which is never published.
    pub fn wire_token(self) -> Option<&'static str> {
        match self {
            Severity::Fine => None,
            Severity::Info => Some("info"),
            Severity::Notice => Some("notice"),
            Severity::Warning => Some("warning"),
        }
    }
}

/// Which party a verdict points at (spec table 4.43).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Culprit {
    /// No party limits anything.
    None,
    /// This computer's port, controller or security policy.
    Host,
    /// The cable.
    Cable,
    /// The attached device, or for charging this computer's PD policy as
    /// the contract's sink.
    Device,
    /// A hub on the path.
    Hub,
    /// The charger (PD source).
    Charger,
    /// The sink's own request inside a healthy contract.
    Sink,
    /// The system battery state or its charge policy.
    Battery,
    /// A network or display adapter.
    Adapter,
    /// The monitor.
    Monitor,
    /// A limit exists but the daemon cannot tell which party causes it.
    Unknown,
}

impl Culprit {
    /// The culprit's wire token (spec table 4.43).
    pub fn wire_token(self) -> &'static str {
        match self {
            Culprit::None => "none",
            Culprit::Host => "host",
            Culprit::Cable => "cable",
            Culprit::Device => "device",
            Culprit::Hub => "hub",
            Culprit::Charger => "charger",
            Culprit::Sink => "sink",
            Culprit::Battery => "battery",
            Culprit::Adapter => "adapter",
            Culprit::Monitor => "monitor",
            Culprit::Unknown => "unknown",
        }
    }
}

/// One typed fact behind a verdict (spec 7.1 `facts`).
#[derive(Debug, Clone, PartialEq)]
pub enum FactValue {
    /// A token or string (`s`).
    Str(String),
    /// A flag (`b`).
    Bool(bool),
    /// An unsigned number with the unit in its key (`u`).
    UInt(u32),
    /// A signed number with the unit in its key (`i`).
    Int(i32),
    /// A floating-point number with the unit in its key (`d`).
    Float(f64),
}

/// One verdict of one family on one entry: the envelope of spec 7.1,
/// without `since_generation`, which the daemon tracks across refreshes.
#[derive(Debug, Clone, PartialEq)]
pub struct VerdictRef {
    /// The verdict family.
    pub family: Family,
    /// Code token from the family's code table (spec 4.7, 4.8, 4.47).
    pub code: &'static str,
    /// Severity.
    pub severity: Severity,
    /// The party the verdict points at.
    pub culprit: Culprit,
    /// One line of advisory English prose, free of remedies.
    pub summary: String,
    /// Second line of advisory English prose, `""` when there is nothing
    /// more to say.
    pub detail: String,
    /// The typed facts behind the verdict, in a fixed order. A fact the
    /// daemon could not read is absent, never `0`.
    pub facts: Vec<(String, FactValue)>,
}

impl VerdictRef {
    /// The verdict's code, severity and culprit. Only a change of code or
    /// severity is a transition ([`VerdictKey::is_transition_from`]); a
    /// change of `culprit`, `summary`, `detail` or `facts` alone is not.
    pub fn key(&self) -> VerdictKey {
        VerdictKey {
            code: self.code,
            severity: self.severity,
            culprit: self.culprit,
        }
    }

    /// The fact stored under `key`, if any.
    pub fn fact(&self, key: &str) -> Option<&FactValue> {
        self.facts.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

/// The fingerprint of a verdict in a transition (D-10): code, severity and
/// culprit. Only code and severity decide whether a change is a transition
/// (spec 7.1 `since_generation`, 8.1 `updated`); the culprit rides along.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VerdictKey {
    /// Code token.
    pub code: &'static str,
    /// Severity.
    pub severity: Severity,
    /// Culprit.
    pub culprit: Culprit,
}

impl VerdictKey {
    /// `true` when going from `old` to `self` is a verdict transition: the
    /// code or the severity changed. A culprit-only change is not one, so it
    /// neither fires `updated` nor moves `since_generation`.
    pub fn is_transition_from(&self, old: &VerdictKey) -> bool {
        self.code != old.code || self.severity != old.severity
    }
}

/// One verdict transition in a snapshot diff, keyed by (`id`, `family`).
///
/// For a raised or updated verdict `key` is the new fingerprint; for a
/// cleared one it is the last fingerprint before the verdict disappeared.
/// The full envelope is re-derived from the snapshot at emit time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerdictChange {
    /// Entry id ([`DeviceSummary::id`]).
    pub id: String,
    /// Verdict family.
    pub family: Family,
    /// Code, severity and culprit.
    pub key: VerdictKey,
}

/// A typed family value that can be published as a verdict.
pub trait Verdict {
    /// The family this value belongs to.
    fn family(&self) -> Family;
    /// The code token, or `None` when the value publishes no verdict.
    fn code(&self) -> Option<&'static str>;
    /// The verdict severity.
    fn severity(&self) -> Severity;
    /// The party the verdict points at.
    fn culprit(&self) -> Culprit;
}

impl Verdict for DataRateAssessment {
    fn family(&self) -> Family {
        Family::DataRate
    }

    fn code(&self) -> Option<&'static str> {
        match self.verdict {
            DataRateVerdict::AtCapability => Some("at_capability"),
            DataRateVerdict::BelowCapability => Some("below_capability"),
            DataRateVerdict::Degraded => Some("degraded"),
            DataRateVerdict::Unknown => None,
        }
    }

    fn severity(&self) -> Severity {
        match self.verdict {
            DataRateVerdict::AtCapability | DataRateVerdict::BelowCapability => Severity::Info,
            DataRateVerdict::Degraded => Severity::Warning,
            DataRateVerdict::Unknown => Severity::Fine,
        }
    }

    /// The culprit [`DataRateAssessment::evaluate`] set, or the hub
    /// [`crate::bos::attribute`] named.
    fn culprit(&self) -> Culprit {
        match self.verdict {
            DataRateVerdict::Unknown => Culprit::None,
            _ => self.culprit,
        }
    }
}

/// Devices6 `detail` for a data-rate assessment: the finding with its
/// figures, without the remedy the Devices5 `detail` carries.
pub fn data_rate_v6_detail(a: &DataRateAssessment) -> String {
    match a.verdict {
        DataRateVerdict::AtCapability | DataRateVerdict::Unknown => String::new(),
        DataRateVerdict::BelowCapability | DataRateVerdict::Degraded if a.companion_missing => {
            "Only the USB 2 half of the hub above enumerated; its SuperSpeed link (cable or host port) did not come up".to_string()
        }
        DataRateVerdict::BelowCapability | DataRateVerdict::Degraded
            if a.culprit == Culprit::Hub =>
        {
            let capable = rate_str(a.capable_mbps);
            let hub = a.limiting_hub_id.as_deref().unwrap_or("above it");
            // The hub's rate is stated only when known (spec 7.1: facts,
            // not guesses); a full-speed hub is a USB 1.1 hub at 12 Mbps.
            match a.limiting_hub_mbps {
                Some(mbps) => format!(
                    "The device advertises up to {capable} but sits behind the {} hub {hub}, which carries at most {}",
                    hub_version_label(mbps),
                    rate_str(mbps)
                ),
                None => format!("The device advertises up to {capable} but sits behind the hub {hub}"),
            }
        }
        DataRateVerdict::BelowCapability => {
            if a.functional_floor_mbps > 0 {
                format!(
                    "The vendor declares full function from {}",
                    rate_str(a.functional_floor_mbps)
                )
            } else {
                "The device declares no minimum speed for full function".to_string()
            }
        }
        DataRateVerdict::Degraded => {
            let gen = if a.capable_gen.is_empty() {
                String::new()
            } else {
                format!(" ({})", a.capable_gen)
            };
            format!(
                "The device advertises up to {}{gen}",
                rate_str(a.capable_mbps)
            )
        }
    }
}

impl Verdict for ChargingDiagnostic {
    fn family(&self) -> Family {
        Family::Charging
    }

    /// `no_charger` and `charger_limit` are reserved by the spec (D-09) and
    /// never produced: `evaluate` emits neither today.
    fn code(&self) -> Option<&'static str> {
        match self.bottleneck {
            Bottleneck::NoCharger | Bottleneck::ChargerLimit => None,
            Bottleneck::CableLimit => Some("cable_limit"),
            Bottleneck::CableNoEMarker => Some("cable_no_emarker"),
            Bottleneck::DeviceLimit => Some("device_limit"),
            Bottleneck::SinkLimit => Some("sink_limit"),
            Bottleneck::Fine => Some("fine"),
            Bottleneck::BatteryFull => Some("battery_full"),
            Bottleneck::ChargeLimitReached => Some("charge_limit_reached"),
            Bottleneck::ChargePaused => Some("charge_paused"),
            Bottleneck::FirmwareChargeLimit => Some("firmware_charge_limit"),
            Bottleneck::ChargingOnHold => Some("charging_on_hold"),
            Bottleneck::NotCharging => Some("not_charging"),
            Bottleneck::OnBatteryWithCharger => Some("on_battery_with_charger"),
        }
    }

    fn severity(&self) -> Severity {
        match self.bottleneck {
            Bottleneck::CableLimit
            | Bottleneck::CableNoEMarker
            | Bottleneck::OnBatteryWithCharger => Severity::Warning,
            Bottleneck::DeviceLimit | Bottleneck::ChargerLimit | Bottleneck::ChargingOnHold => {
                Severity::Notice
            }
            Bottleneck::SinkLimit
            | Bottleneck::Fine
            | Bottleneck::NoCharger
            | Bottleneck::BatteryFull
            | Bottleneck::ChargeLimitReached
            | Bottleneck::ChargePaused
            | Bottleneck::FirmwareChargeLimit
            | Bottleneck::NotCharging => Severity::Info,
        }
    }

    fn culprit(&self) -> Culprit {
        match self.bottleneck {
            Bottleneck::CableLimit | Bottleneck::CableNoEMarker => Culprit::Cable,
            Bottleneck::DeviceLimit => Culprit::Device,
            Bottleneck::SinkLimit => Culprit::Sink,
            Bottleneck::ChargerLimit => Culprit::Charger,
            Bottleneck::BatteryFull
            | Bottleneck::ChargeLimitReached
            | Bottleneck::ChargePaused
            | Bottleneck::FirmwareChargeLimit
            | Bottleneck::ChargingOnHold
            | Bottleneck::NotCharging => Culprit::Battery,
            Bottleneck::OnBatteryWithCharger => Culprit::Unknown,
            Bottleneck::Fine | Bottleneck::NoCharger => Culprit::None,
        }
    }
}

/// Every verdict producer, one per produced family. Each feature phase
/// appends one line here (and one arm to [`Family`] if the family is new);
/// the snapshot diff needs no change.
const PRODUCERS: &[fn(&DeviceSummary) -> Option<VerdictRef>] = &[
    charging,
    data_rate,
    hub_power,
    crate::datalink::producer,
    crate::trust::producer,
    network,
    display,
    fault,
];

/// Build the envelope for a typed family value; `None` when it publishes no
/// verdict.
pub(crate) fn envelope<V: Verdict>(
    v: &V,
    summary: String,
    detail: String,
    facts: Vec<(String, FactValue)>,
) -> Option<VerdictRef> {
    Some(VerdictRef {
        family: v.family(),
        code: v.code()?,
        severity: v.severity(),
        culprit: v.culprit(),
        summary,
        detail,
        facts,
    })
}

/// Push an unsigned fact whose `0` means unknown; unknown facts are left
/// out (spec 7.1).
pub(crate) fn known_uint(facts: &mut Vec<(String, FactValue)>, key: &str, value: u32) {
    if value > 0 {
        facts.push((key.to_string(), FactValue::UInt(value)));
    }
}

/// `data_rate` producer (spec 7.2): from [`DeviceSummary::data_rate`].
///
/// `below_capability` and `degraded` verdicts on a USB entry also carry
/// `bandwidth_sensitive` from [`UsbDevice::bandwidth_sensitive`] when the
/// device's interface classes are known (true or false, absent otherwise).
fn data_rate(s: &DeviceSummary) -> Option<VerdictRef> {
    let a = s.data_rate.as_ref()?;
    let mut facts = Vec::new();
    known_uint(&mut facts, "negotiated_mbps", a.negotiated_mbps);
    known_uint(&mut facts, "capable_mbps", a.capable_mbps);
    known_uint(&mut facts, "functional_floor_mbps", a.functional_floor_mbps);
    if let Some(hub) = &a.limiting_hub_id {
        facts.push(("limiting_hub_id".to_string(), FactValue::Str(hub.clone())));
    }
    if a.companion_missing {
        facts.push(("companion_missing".to_string(), FactValue::Bool(true)));
    }
    if matches!(
        a.verdict,
        DataRateVerdict::BelowCapability | DataRateVerdict::Degraded
    ) {
        if let Some(b) = s
            .usb_device
            .as_ref()
            .and_then(UsbDevice::bandwidth_sensitive)
        {
            facts.push(("bandwidth_sensitive".to_string(), FactValue::Bool(b)));
        }
    }
    envelope(a, a.summary.clone(), data_rate_v6_detail(a), facts)
}

/// `fault` producer (spec 7.2): from [`DeviceSummary::fault`], which only
/// fault tracking fills (the daemon, never the one-shot CLI). Raised only
/// ([`Family::is_raised_only`]). The wording is hedged (ROADMAP Phase 8
/// SC3): it reports what the kernel counted during this session, names no
/// cause, suggests no remedy and states no number (the count is a fact).
fn fault(s: &DeviceSummary) -> Option<VerdictRef> {
    let hint = s.fault.as_ref()?;
    // Over-current wins when both apply (D-11).
    let (code, severity, summary, detail, fact) = match hint.over_current_count {
        Some(n) if n > 0 => (
            "over_current",
            Severity::Warning,
            "The hub port reported an over-current condition during this session",
            "Read from the kernel's over-current counter for this hub port since the \
             connection was first seen",
            ("over_current_count", n),
        ),
        _ if hint.reenumeration_count > 0 => (
            "reenumerated",
            Severity::Notice,
            "The connection was re-established during this session",
            "The device enumerated again at the same location while the Type-C partner \
             stayed attached",
            ("reenumeration_count", hint.reenumeration_count),
        ),
        _ => return None,
    };
    Some(VerdictRef {
        family: Family::Fault,
        code,
        severity,
        culprit: Culprit::Unknown,
        summary: summary.to_string(),
        detail: detail.to_string(),
        facts: vec![(fact.0.to_string(), FactValue::UInt(fact.1))],
    })
}

/// `charging` producer (spec 7.2): from the battery-aware
/// [`DeviceSummary::charging`], falling back to
/// [`DeviceSummary::charging_diag`] when only that is set (a summary built
/// by hand).
///
/// [`ChargingDiagnostic`] carries no figures, so the facts are recomputed
/// from the same summary inputs `from_typec_port_in` hands to
/// [`ChargingDiagnostic::evaluate_with_battery`]: the cable's e-marker
/// watts, the charger's highest source PDO, the active PDO (the contract),
/// the UCSI power-supply request (none while the summary distrusts that
/// UCSI reading) and [`DeviceSummary::battery`]. The
/// diagnostic's own text states findings without remedies, so it is reused
/// as is.
fn charging(s: &DeviceSummary) -> Option<VerdictRef> {
    let d = s.charging.as_ref().or(s.charging_diag.as_ref())?;
    let cable_max_mw = s
        .cable
        .as_ref()
        .map_or(0, |c| c.max_watts.saturating_mul(1000));
    let pd = s.power_delivery.as_ref();
    let charger_max_mw = pd.map_or(0, |p| p.max_source_power_mw);
    let contract_ma = pd
        .and_then(|p| p.source_capabilities.iter().find(|o| o.is_active))
        .map_or(0, |o| o.current_ma);
    // A UCSI reading the summary distrusted (a charging battery proved it
    // wrong, or an unconfirmed vSafe5V reading) gives no request figures
    // either, as in `from_typec_port_in`; nor does a port without USB PD,
    // which has no contract.
    let psy = s
        .typec_port
        .as_ref()
        .and_then(|p| p.power_supply.as_ref())
        .filter(|_| crate::summary::ucsi_contract_trust(s) == Some(true));
    let requested_mw = psy
        .and_then(|p| p.negotiated_power_mw())
        .and_then(|mw| u32::try_from(mw).ok())
        .unwrap_or(0);
    let requested_ma = psy
        .and_then(|p| p.current_now_ua)
        .and_then(|ua| u32::try_from(ua / 1000).ok())
        .unwrap_or(0);
    let contract_mw = s.power.contract_mw;

    let wanted: &[(&str, u32)] = match d.bottleneck {
        Bottleneck::CableLimit => &[
            ("cable_max_mw", cable_max_mw),
            ("charger_max_mw", charger_max_mw),
        ],
        Bottleneck::CableNoEMarker => {
            &[("contract_ma", contract_ma), ("requested_ma", requested_ma)]
        }
        Bottleneck::DeviceLimit => &[
            ("contract_mw", contract_mw),
            ("charger_max_mw", charger_max_mw),
        ],
        Bottleneck::SinkLimit => &[("requested_mw", requested_mw), ("contract_mw", contract_mw)],
        Bottleneck::Fine => &[("contract_mw", contract_mw)],
        // Battery codes: their facts come from `battery_facts` below.
        Bottleneck::NoCharger
        | Bottleneck::ChargerLimit
        | Bottleneck::BatteryFull
        | Bottleneck::ChargeLimitReached
        | Bottleneck::ChargePaused
        | Bottleneck::FirmwareChargeLimit
        | Bottleneck::ChargingOnHold
        | Bottleneck::NotCharging
        | Bottleneck::OnBatteryWithCharger => &[],
    };
    let mut facts = Vec::new();
    for (key, value) in wanted {
        known_uint(&mut facts, key, *value);
    }
    battery_facts(&mut facts, d.bottleneck, s.battery.as_ref());
    if d.bottleneck == Bottleneck::OnBatteryWithCharger {
        known_uint(&mut facts, "charger_max_mw", charger_max_mw);
        known_uint(&mut facts, "requested_mw", requested_mw);
    }
    envelope(d, d.summary.clone(), d.detail.clone(), facts)
}

/// The battery facts of a battery charging code (spec 7.1, 7.2), in table
/// order. Tokens come from the 4.26-4.28 `wire_token` maps; a percentage of
/// `0` is a real value and kept, an unread one is left out.
fn battery_facts(
    facts: &mut Vec<(String, FactValue)>,
    bottleneck: Bottleneck,
    battery: Option<&crate::battery::BatteryState>,
) {
    let Some(b) = battery else {
        return;
    };
    let status = || {
        (
            "battery_status".to_string(),
            FactValue::Str(b.status.wire_token().to_string()),
        )
    };
    let capacity = b
        .capacity_pct
        .map(|pct| ("capacity_pct".to_string(), FactValue::UInt(pct.into())));
    let threshold = b.charge_end_threshold_pct.map(|pct| {
        (
            "charge_end_threshold_pct".to_string(),
            FactValue::UInt(pct.into()),
        )
    });
    // Only the start threshold the band used: an ignored one (at or above
    // the end threshold, or 0) is not what the verdict is about.
    let start = crate::diagnostic::usable_start_threshold(b).map(|pct| {
        (
            "charge_start_threshold_pct".to_string(),
            FactValue::UInt(pct.into()),
        )
    });
    let charge_type = b.charge_type.map(|t| {
        (
            "charge_type".to_string(),
            FactValue::Str(t.wire_token().to_string()),
        )
    });
    let behaviour = b.charge_behaviour.map(|t| {
        (
            "charge_behaviour".to_string(),
            FactValue::Str(t.wire_token().to_string()),
        )
    });
    match bottleneck {
        Bottleneck::BatteryFull | Bottleneck::NotCharging => {
            facts.push(status());
            facts.extend(capacity);
        }
        Bottleneck::ChargeLimitReached => {
            facts.extend(capacity);
            facts.extend(threshold);
        }
        Bottleneck::ChargePaused => {
            facts.extend(capacity);
            facts.extend(start);
            facts.extend(threshold);
        }
        Bottleneck::FirmwareChargeLimit => {
            facts.extend(charge_type);
            facts.extend(capacity);
        }
        Bottleneck::ChargingOnHold => facts.extend(behaviour),
        Bottleneck::OnBatteryWithCharger => facts.push(status()),
        _ => {}
    }
}

/// `hub_power` producer (spec 7.2): a bus-powered hub's budget against the
/// `bMaxPower` its children declare. Published only when both figures are
/// known; the committed figure is a declared maximum, not the actual
/// draw, which is why over budget is a `notice`.
fn hub_power(s: &DeviceSummary) -> Option<VerdictRef> {
    let dev = s.usb_device.as_ref()?;
    let budget = dev.hub_power_budget_ma()?;
    let committed = dev.hub_power_committed_ma()?;
    let (code, severity, culprit, summary, detail) = if committed <= budget {
        (
            "within_budget",
            Severity::Info,
            Culprit::None,
            format!(
                "Children declare {committed} mA of the {budget} mA this bus-powered hub can offer"
            ),
            String::new(),
        )
    } else {
        (
            "over_budget",
            Severity::Notice,
            Culprit::Hub,
            format!(
                "Children declare {committed} mA, more than the {budget} mA this bus-powered hub can offer"
            ),
            "The figures are the children's declared maxima (bMaxPower), not their actual draw"
                .to_string(),
        )
    };
    Some(VerdictRef {
        family: Family::HubPower,
        code,
        severity,
        culprit,
        summary,
        detail,
        // Both figures are known here; a committed 0 (only self-powered
        // children) is a real value, not an unknown one.
        facts: vec![
            ("budget_ma".to_string(), FactValue::UInt(budget)),
            ("committed_ma".to_string(), FactValue::UInt(committed)),
        ],
    })
}

/// `network` producer (spec 7.2), at most one verdict:
///
/// - `usb_link_limits` (D-06): the Ethernet link is faster than the USB
///   link carrying it. Fires only with carrier up, both speeds known and
///   the Ethernet speed strictly above the USB speed: the verdict comes
///   from sysfs alone and must never blame USB on a guess. The culprit is
///   `hub` (with `limiting_hub_id`) only when the entry's own `data_rate`
///   attribution names a hub (D-07); otherwise `unknown`.
/// - `below_adapter_maximum` (D-11, D-19, NET-02): otherwise, with carrier
///   up, the Ethernet link is below the adapter's best **advertised** mode
///   (`ethtool` feature). Notice, culprit `unknown`: the cable, the switch
///   or router port and the link partner are named together, none blamed.
///   A link equal to an advertised maximum that the local side capped
///   below the supported one raises nothing (Pitfall 7). The
///   `advertised_max_mbps` fact is the maximum the summary compares with,
///   the `adapter_max_mbps` fact the supported maximum (spec 7.1).
///
/// The USB limit wins: when both hold, only `usb_link_limits` is raised.
fn network(s: &DeviceSummary) -> Option<VerdictRef> {
    let n = s.network.as_ref()?;
    if n.carrier != Some(true) {
        return None;
    }
    let net = n.speed_mbps?;
    let usb = s.link_speed_mbps;
    if usb == 0 || net <= usb {
        return below_adapter_maximum(n, net);
    }
    let mut facts = vec![
        ("net_speed_mbps".to_string(), FactValue::UInt(net)),
        ("usb_speed_mbps".to_string(), FactValue::UInt(usb)),
    ];
    if let Some(max) = n.adapter_max_mbps {
        facts.push(("adapter_max_mbps".to_string(), FactValue::UInt(max)));
    }
    let hub = s
        .data_rate
        .as_ref()
        .filter(|a| a.culprit == Culprit::Hub)
        .and_then(|a| a.limiting_hub_id.as_deref());
    let (culprit, detail) = match hub {
        Some(id) => {
            facts.push((
                "limiting_hub_id".to_string(),
                FactValue::Str(id.to_string()),
            ));
            (
                Culprit::Hub,
                format!(
                    "The hub {id} on the USB path holds the link at {}, less than the Ethernet link",
                    rate_str(usb)
                ),
            )
        }
        None => (
            Culprit::Unknown,
            "The USB link carries less than the Ethernet link".to_string(),
        ),
    };
    Some(VerdictRef {
        family: Family::Network,
        code: "usb_link_limits",
        severity: Severity::Notice,
        culprit,
        summary: format!(
            "Ethernet linked at {} over a {} USB link",
            rate_str(net),
            rate_str(usb)
        ),
        detail,
        facts,
    })
}

/// The `below_adapter_maximum` half of [`network`]: `n` has carrier up
/// and a link at `net` Mbps that is not limited by USB.
fn below_adapter_maximum(n: &crate::net::NetAdapter, net: u32) -> Option<VerdictRef> {
    let advertised = n.advertised_max_mbps.filter(|&m| net < m)?;
    let mut facts = vec![
        ("net_speed_mbps".to_string(), FactValue::UInt(net)),
        (
            "advertised_max_mbps".to_string(),
            FactValue::UInt(advertised),
        ),
    ];
    if let Some(max) = n.adapter_max_mbps {
        facts.push(("adapter_max_mbps".to_string(), FactValue::UInt(max)));
    }
    let summary = if n.adapter_max_mbps.is_some_and(|max| max > advertised) {
        format!(
            "Ethernet linked at {}, below the {} the adapter advertises",
            rate_str(net),
            rate_str(advertised)
        )
    } else {
        format!(
            "Ethernet linked at {}, below the adapter's {} maximum",
            rate_str(net),
            rate_str(advertised)
        )
    };
    Some(VerdictRef {
        family: Family::Network,
        code: "below_adapter_maximum",
        severity: Severity::Notice,
        culprit: Culprit::Unknown,
        summary,
        detail: "The cable, the switch or router port, or the link partner can each hold \
                 an Ethernet link below the adapter's maximum"
            .to_string(),
        facts,
    })
}

/// Usable bandwidth of two DisplayPort HBR3 lanes, bits per second: 2 lanes
/// x 8.1 Gbit/s x 0.8 (8b/10b coding).
///
/// `adapter_limit` compares the top mode's pixel clock at 24 bits per pixel
/// (8 bits per color, RGB, uncompressed) against it. The rule is specific to
/// Linux: pin assignment D (2 lanes, USB 3 alongside) is the partner's or
/// adapter's choice, and the kernel reports it. Upstream WhatCable's
/// `adapterLimit` means a DP-to-HDMI converter instead and is never derived
/// from lanes.
const TWO_LANE_HBR3_BPS: f64 = 2.0 * 8.1e9 * 0.8;

/// `3440×1440 at 100 Hz`: the mode in words, refresh rounded to whole hertz
/// (the facts keep the exact value).
fn mode_words(width_px: u32, height_px: u32, refresh_hz: f64) -> String {
    format!("{width_px}×{height_px} at {refresh_hz:.0} Hz")
}

/// `display` producer (spec 7.2, DISP-03): the live mode against the
/// monitor's EDID top mode ([`crate::display::DisplayInfo`]).
///
/// - `fine` (`info`, culprit `none`): the live mode has at least the top
///   mode's pixels and its refresh within 1 Hz; or, on a tiled display
///   ([`crate::display::DisplayInfo::tile_size_px`]), exactly one declared
///   tile at that refresh, since such a monitor may be driven one tile per
///   connector (D-26), but only while as many connectors run a tile of the
///   same monitor model as the top mode spans tiles
///   ([`crate::display::DisplayInfo::tiles_live`]). One tile with the
///   others dark is half the picture: `below_monitor_maximum`.
/// - `adapter_limit` (`notice`): below the top mode on a Type-C port the
///   kernel's `typec_connector` link joins ([`crate::display::DisplayJoin`];
///   a heuristic join never raises it), whose DisplayPort runs on 2 lanes,
///   and the top mode needs more than 2 HBR3 lanes carry
///   ([`TWO_LANE_HBR3_BPS`]). Culprit `adapter` only when the port's
///   partner declares itself an Alternate Mode Adapter; otherwise the pin
///   assignment may be the monitor's own choice (a USB-C monitor with a USB
///   hub), so the culprit is `unknown`.
/// - `below_monitor_maximum` (`notice`, culprit `unknown`): below the top
///   mode for any other reason.
/// - `unknown_mode` (`info`, culprit `unknown`): the live mode was not read
///   (no `drm` feature, no access, no pipe driving the monitor, a replayed
///   tree), or no EDID was read, or the EDID declares no usable mode. It
///   carries the `max_*` facts when the top mode is known and the `live_*`
///   facts when the live mode was read.
///
/// The cable is never named: link rate and DSC are not readable without
/// root, so nothing here can prove it. The daemon refreshes the live mode on
/// hotplug and `Refresh` only; a resolution change alone sends no uevent.
fn display(s: &DeviceSummary) -> Option<VerdictRef> {
    use crate::display::LiveMode;

    let d = s.display.as_ref()?;
    let top = d.top_mode.as_ref();
    let mut facts = Vec::new();
    let push_top = |facts: &mut Vec<(String, FactValue)>| {
        if let Some(t) = top {
            facts.push(("max_width_px".to_string(), FactValue::UInt(t.width_px)));
            facts.push(("max_height_px".to_string(), FactValue::UInt(t.height_px)));
            facts.push(("max_refresh_hz".to_string(), FactValue::Float(t.refresh_hz)));
        }
    };

    let (code, severity, culprit, summary, detail) = match (d.live, top) {
        (
            LiveMode::Read {
                width_px,
                height_px,
                refresh_hz,
            },
            Some(t),
        ) => {
            let live_words = mode_words(width_px, height_px, refresh_hz);
            let top_pixels = u64::from(width_px) * u64::from(height_px)
                >= u64::from(t.width_px) * u64::from(t.height_px);
            let top_refresh = refresh_hz >= t.refresh_hz - 1.0;
            let at_top = top_pixels && top_refresh;
            // D-26 tile guard: a tiled monitor driven one tile per connector
            // runs exactly the declared tile on each. One tile alone is half
            // the picture, so every tile the top mode spans must be live on
            // some connector (WR-02).
            let one_tile = !at_top
                && d.tile_size_px.is_some_and(|tile| {
                    crate::display::runs_one_tile(d.live, t, tile)
                        && crate::display::tile_count(t, tile).is_some_and(|n| d.tiles_live >= n)
                });
            if !at_top && !one_tile {
                push_top(&mut facts);
            }
            facts.push(("live_width_px".to_string(), FactValue::UInt(width_px)));
            facts.push(("live_height_px".to_string(), FactValue::UInt(height_px)));
            facts.push(("live_refresh_hz".to_string(), FactValue::Float(refresh_hz)));
            if at_top {
                (
                    "fine",
                    Severity::Info,
                    Culprit::None,
                    format!("Running at the monitor's top mode, {live_words}"),
                    String::new(),
                )
            } else if one_tile {
                (
                    "fine",
                    Severity::Info,
                    Culprit::None,
                    format!("Running one tile of the monitor's tiled picture, {live_words}"),
                    String::new(),
                )
            } else {
                if let Some(lanes) = d.dp_lanes {
                    facts.push(("dp_lanes".to_string(), FactValue::UInt(lanes)));
                }
                // At least the top mode's pixels but a lower refresh: the
                // shortfall is the refresh, and "up to" a smaller picture
                // would be false.
                let summary = if top_pixels {
                    format!(
                        "Running {live_words}; the monitor's native picture runs {}×{} at up \
                         to {:.0} Hz",
                        t.width_px, t.height_px, t.refresh_hz
                    )
                } else {
                    format!(
                        "Running {live_words}; the monitor reports up to {}",
                        mode_words(t.width_px, t.height_px, t.refresh_hz)
                    )
                };
                if d.dp_lanes == Some(2)
                    && d.typec_join == Some(crate::display::DisplayJoin::KernelLink)
                    && t.pixel_clock_hz as f64 * 24.0 > TWO_LANE_HBR3_BPS
                {
                    let (culprit, chooser) = if d.dp_partner_is_adapter {
                        (Culprit::Adapter, "the adapter on this USB-C port")
                    } else {
                        (
                            Culprit::Unknown,
                            "the device on this USB-C port, an adapter or the monitor itself,",
                        )
                    };
                    (
                        "adapter_limit",
                        Severity::Notice,
                        culprit,
                        summary,
                        format!(
                            "DisplayPort runs on 2 lanes here: {chooser} chose pin assignment \
                             D, sharing the connector with USB data. Uncompressed at 8 bits \
                             per color the monitor's top mode needs more than 2 lanes carry, \
                             so that lane choice may be the limit"
                        ),
                    )
                } else {
                    (
                        "below_monitor_maximum",
                        Severity::Notice,
                        Culprit::Unknown,
                        summary,
                        "The selected mode, this computer's graphics, an adapter or the link \
                         may hold it there; the link rate and compression are not readable \
                         without root"
                            .to_string(),
                    )
                }
            }
        }
        (live, top) => {
            push_top(&mut facts);
            let summary = match (top, live) {
                (Some(t), _) => format!(
                    "The monitor reports up to {}; the live mode is unknown",
                    mode_words(t.width_px, t.height_px, t.refresh_hz)
                ),
                (
                    None,
                    LiveMode::Read {
                        width_px,
                        height_px,
                        refresh_hz,
                    },
                ) => {
                    facts.push(("live_width_px".to_string(), FactValue::UInt(width_px)));
                    facts.push(("live_height_px".to_string(), FactValue::UInt(height_px)));
                    facts.push(("live_refresh_hz".to_string(), FactValue::Float(refresh_hz)));
                    format!(
                        "Running {}; the monitor's top mode is unknown",
                        mode_words(width_px, height_px, refresh_hz)
                    )
                }
                (None, _) => "Display connected; its top mode is unknown".to_string(),
            };
            let detail = match (top, live) {
                (None, _) if !d.has_edid => "No EDID was read from the monitor",
                (None, _) => "The monitor's EDID declares no usable mode",
                (_, LiveMode::FeatureDisabled) => {
                    "The live mode was not read (built without the drm feature)"
                }
                (_, LiveMode::NotPermitted) => {
                    "The live mode could not be read: no access to the display device"
                }
                (_, LiveMode::NotDriven) => "No display pipe drives this monitor (off or asleep)",
                (_, LiveMode::NotLive) => "Read from a captured tree; the live mode was not read",
                (_, LiveMode::Unknown | LiveMode::Read { .. }) => "The live mode was not read",
            };
            (
                "unknown_mode",
                Severity::Info,
                Culprit::Unknown,
                summary,
                detail.to_string(),
            )
        }
    };
    Some(VerdictRef {
        family: Family::Display,
        code,
        severity,
        culprit,
        summary,
        detail,
        facts,
    })
}

impl DeviceSummary {
    /// Every verdict this entry carries, at most one per family, in
    /// [`Family::ALL`] order. Derived on demand from the typed fields and
    /// never stored.
    pub fn verdicts(&self) -> Vec<VerdictRef> {
        let mut out: Vec<VerdictRef> = PRODUCERS
            .iter()
            .filter_map(|produce| produce(self))
            .filter(|v| v.severity != Severity::Fine)
            .collect();
        out.sort_by_key(|v| v.family.index());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usb::{UsbDevice, UsbInterface};

    const REMEDY_WORDS: [&str; 5] = ["move ", "try ", "use a", "replace", "plug "];

    fn assert_remedy_free(text: &str) {
        let lower = text.to_lowercase();
        for w in REMEDY_WORDS {
            assert!(!lower.contains(w), "remedy '{w}' in: {text}");
        }
    }

    fn assessment(verdict: DataRateVerdict, floor: u32) -> DataRateAssessment {
        let (negotiated, warning) = match verdict {
            DataRateVerdict::AtCapability => (10_000, false),
            DataRateVerdict::Degraded => (480, true),
            _ => (5_000, false),
        };
        DataRateAssessment {
            verdict,
            negotiated_mbps: negotiated,
            capable_mbps: 10_000,
            functional_floor_mbps: floor,
            capable_gen: "Gen 2x1".into(),
            summary: "Linked at some rate".into(),
            detail: "Devices5 text".into(),
            is_warning: warning,
            culprit: match verdict {
                DataRateVerdict::AtCapability => Culprit::None,
                _ => Culprit::Unknown,
            },
            limiting_hub_id: None,
            limiting_hub_mbps: None,
            companion_missing: false,
        }
    }

    fn usb_summary() -> DeviceSummary {
        DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "1-1".into(),
            ..Default::default()
        })
    }

    #[test]
    fn family_tokens_in_spec_order() {
        let tokens: Vec<&str> = Family::ALL.iter().map(|f| f.wire_token()).collect();
        assert_eq!(
            tokens,
            [
                "charging",
                "data_rate",
                "data_link",
                "cable_trust",
                "network",
                "display",
                "fault",
                "hub_power"
            ]
        );
        for (i, f) in Family::ALL.iter().enumerate() {
            assert_eq!(f.index(), i);
        }
    }

    #[test]
    fn culprit_tokens_match_spec_and_serde() {
        let all = [
            (Culprit::None, "none"),
            (Culprit::Host, "host"),
            (Culprit::Cable, "cable"),
            (Culprit::Device, "device"),
            (Culprit::Hub, "hub"),
            (Culprit::Charger, "charger"),
            (Culprit::Sink, "sink"),
            (Culprit::Battery, "battery"),
            (Culprit::Adapter, "adapter"),
            (Culprit::Monitor, "monitor"),
            (Culprit::Unknown, "unknown"),
        ];
        for (c, token) in all {
            assert_eq!(c.wire_token(), token);
            assert_eq!(serde_json::to_string(&c).unwrap(), format!("\"{token}\""));
        }
        assert_eq!(serde_json::to_string(&Culprit::Hub).unwrap(), "\"hub\"");
    }

    #[test]
    fn severity_tokens() {
        assert_eq!(Severity::Fine.wire_token(), None);
        assert_eq!(Severity::Info.wire_token(), Some("info"));
        assert_eq!(Severity::Notice.wire_token(), Some("notice"));
        assert_eq!(Severity::Warning.wire_token(), Some("warning"));
    }

    #[test]
    fn data_rate_codes_severities_and_culprits() {
        let cases = [
            (
                DataRateVerdict::AtCapability,
                "at_capability",
                Severity::Info,
                Culprit::None,
            ),
            (
                DataRateVerdict::BelowCapability,
                "below_capability",
                Severity::Info,
                Culprit::Unknown,
            ),
            (
                DataRateVerdict::Degraded,
                "degraded",
                Severity::Warning,
                Culprit::Unknown,
            ),
        ];
        for (verdict, code, severity, culprit) in cases {
            let mut s = usb_summary();
            s.data_rate = Some(assessment(verdict, 5_000));
            let v = s.verdicts();
            assert_eq!(v.len(), 1);
            assert_eq!(v[0].family, Family::DataRate);
            assert_eq!(v[0].code, code);
            assert_eq!(v[0].severity, severity);
            assert_eq!(v[0].culprit, culprit);
            assert_eq!(v[0].summary, "Linked at some rate");
        }

        let mut s = usb_summary();
        s.data_rate = Some(assessment(DataRateVerdict::Unknown, 0));
        assert!(s.verdicts().is_empty());
        s.data_rate = None;
        assert!(s.verdicts().is_empty());
    }

    #[test]
    fn data_rate_facts_omit_unknown_floor() {
        let mut s = usb_summary();
        s.data_rate = Some(assessment(DataRateVerdict::Degraded, 5_000));
        let v = &s.verdicts()[0];
        assert_eq!(v.fact("negotiated_mbps"), Some(&FactValue::UInt(480)));
        assert_eq!(v.fact("capable_mbps"), Some(&FactValue::UInt(10_000)));
        assert_eq!(
            v.fact("functional_floor_mbps"),
            Some(&FactValue::UInt(5_000))
        );

        s.data_rate = Some(assessment(DataRateVerdict::BelowCapability, 0));
        let v = &s.verdicts()[0];
        assert_eq!(v.facts.len(), 2);
        assert!(v.fact("functional_floor_mbps").is_none());
    }

    /// A USB summary whose device has one interface per class in `classes`
    /// (all of them read: `bNumInterfaces` equals the count).
    fn summary_with_classes(classes: &[u8], verdict: DataRateVerdict) -> DeviceSummary {
        let interfaces = classes
            .iter()
            .enumerate()
            .map(|(n, &class_code)| UsbInterface {
                number: n as u32,
                class_code,
                ..Default::default()
            })
            .collect();
        let mut s = DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "1-1".into(),
            interfaces,
            num_interfaces: classes.len() as u32,
            ..Default::default()
        });
        s.data_rate = Some(assessment(verdict, 0));
        s
    }

    /// The `data_rate` verdict of `classes` under `verdict`, after checking
    /// that its code, severity and culprit match the interface-less summary
    /// (the fact is additive).
    fn data_rate_verdict_with_classes(classes: &[u8], verdict: DataRateVerdict) -> VerdictRef {
        let mut bare = usb_summary();
        bare.data_rate = Some(assessment(verdict, 0));
        let bare = bare.verdicts().remove(0);
        let v = summary_with_classes(classes, verdict).verdicts().remove(0);
        assert_eq!(v.family, Family::DataRate);
        assert_eq!(v.code, bare.code);
        assert_eq!(v.severity, bare.severity);
        assert_eq!(v.culprit, bare.culprit);
        v
    }

    const LOWER_RATE_VERDICTS: [DataRateVerdict; 2] =
        [DataRateVerdict::BelowCapability, DataRateVerdict::Degraded];

    #[test]
    fn bandwidth_sensitive_false_for_audio_only() {
        for verdict in LOWER_RATE_VERDICTS {
            let v = data_rate_verdict_with_classes(&[0x01, 0x01], verdict);
            assert_eq!(v.fact("bandwidth_sensitive"), Some(&FactValue::Bool(false)));
        }
    }

    #[test]
    fn bandwidth_sensitive_false_for_hid_only() {
        for verdict in LOWER_RATE_VERDICTS {
            let v = data_rate_verdict_with_classes(&[0x03], verdict);
            assert_eq!(v.fact("bandwidth_sensitive"), Some(&FactValue::Bool(false)));
        }
    }

    #[test]
    fn bandwidth_sensitive_false_for_audio_and_hid() {
        for verdict in LOWER_RATE_VERDICTS {
            let v = data_rate_verdict_with_classes(&[0x01, 0x01, 0x03], verdict);
            assert_eq!(v.fact("bandwidth_sensitive"), Some(&FactValue::Bool(false)));
        }
    }

    #[test]
    fn bandwidth_sensitive_true_for_audio_and_video() {
        for verdict in LOWER_RATE_VERDICTS {
            let v = data_rate_verdict_with_classes(&[0x01, 0x0E], verdict);
            assert_eq!(v.fact("bandwidth_sensitive"), Some(&FactValue::Bool(true)));
        }
    }

    #[test]
    fn bandwidth_sensitive_absent_when_classes_unknown() {
        for verdict in LOWER_RATE_VERDICTS {
            let v = data_rate_verdict_with_classes(&[], verdict);
            assert!(v.fact("bandwidth_sensitive").is_none());
        }
    }

    #[test]
    fn bandwidth_sensitive_never_on_at_capability() {
        let v = data_rate_verdict_with_classes(&[0x01, 0x01], DataRateVerdict::AtCapability);
        assert_eq!(v.code, "at_capability");
        assert!(v.fact("bandwidth_sensitive").is_none());
    }

    #[test]
    fn data_rate_v6_detail_has_no_remedy() {
        for verdict in [
            DataRateVerdict::AtCapability,
            DataRateVerdict::BelowCapability,
            DataRateVerdict::Degraded,
            DataRateVerdict::Unknown,
        ] {
            for floor in [0, 5_000] {
                assert_remedy_free(&data_rate_v6_detail(&assessment(verdict, floor)));
            }
        }
        // The figures stay; the Devices5 remedy does not.
        let degraded = assessment(DataRateVerdict::Degraded, 5_000);
        assert_eq!(
            data_rate_v6_detail(&degraded),
            "The device advertises up to 10 Gbps (Gen 2x1)"
        );
    }

    #[test]
    fn data_rate_hub_culprit_and_limiting_hub_fact() {
        for verdict in [DataRateVerdict::BelowCapability, DataRateVerdict::Degraded] {
            let mut a = assessment(verdict, 5_000);
            a.culprit = Culprit::Hub;
            a.limiting_hub_id = Some("usb:2-1".into());
            a.limiting_hub_mbps = Some(480);
            let mut s = usb_summary();
            s.data_rate = Some(a.clone());
            let v = &s.verdicts()[0];
            assert_eq!(v.culprit, Culprit::Hub);
            assert_eq!(
                v.fact("limiting_hub_id"),
                Some(&FactValue::Str("usb:2-1".into()))
            );
            assert!(v.fact("companion_missing").is_none());
            assert!(v.detail.contains("usb:2-1"), "{}", v.detail);
            assert!(v.detail.contains("USB 2.0 hub"), "{}", v.detail);
            assert!(v.detail.contains("480 Mbps"), "{}", v.detail);
            assert_remedy_free(&v.detail);

            // WR-03: a full-speed hub is a USB 1.1 hub carrying 12 Mbps.
            a.limiting_hub_mbps = Some(12);
            let detail = data_rate_v6_detail(&a);
            assert_eq!(
                detail,
                "The device advertises up to 10 Gbps but sits behind the \
                 USB 1.1 hub usb:2-1, which carries at most 12 Mbps"
            );

            // An unknown hub rate is not stated.
            a.limiting_hub_mbps = None;
            let detail = data_rate_v6_detail(&a);
            assert!(!detail.contains("Mbps"), "{detail}");
            assert!(!detail.contains("USB 2.0"), "{detail}");
        }
    }

    #[test]
    fn data_rate_companion_missing_fact_only_when_true() {
        let mut a = assessment(DataRateVerdict::Degraded, 5_000);
        a.companion_missing = true;
        let mut s = usb_summary();
        s.data_rate = Some(a);
        let v = &s.verdicts()[0];
        assert_eq!(v.culprit, Culprit::Unknown);
        assert_eq!(v.fact("companion_missing"), Some(&FactValue::Bool(true)));
        assert!(v.fact("limiting_hub_id").is_none());

        assert!(v.detail.contains("Only the USB 2 half"), "{}", v.detail);
        assert!(v.detail.contains("SuperSpeed link"), "{}", v.detail);
        assert_remedy_free(&v.detail);

        s.data_rate = Some(assessment(DataRateVerdict::Degraded, 5_000));
        let v = &s.verdicts()[0];
        assert!(v.fact("companion_missing").is_none());
    }

    // ---- charging -------------------------------------------------------

    use crate::cable::CableInfo;
    use crate::power::{PdoType, PowerDataObject, PowerDeliveryPort};
    use crate::typec::{TypeCPartner, TypeCPort, TypeCPowerSupply};

    fn pdo(voltage_mv: u32, current_ma: u32, active: bool) -> PowerDataObject {
        PowerDataObject {
            r#type: PdoType::FixedSupply,
            voltage_mv,
            current_ma,
            power_mw: voltage_mv * current_ma / 1000,
            is_active: active,
            ..Default::default()
        }
    }

    fn charger(caps: Vec<PowerDataObject>) -> PowerDeliveryPort {
        let max = caps.iter().map(|p| p.power_mw).max().unwrap_or(0);
        PowerDeliveryPort {
            source_capabilities: caps,
            max_source_power_mw: max,
            ..Default::default()
        }
    }

    fn port(psy: Option<(i64, i64)>) -> TypeCPort {
        TypeCPort {
            port_number: 0,
            partner: Some(TypeCPartner::default()),
            power_supply: psy.map(|(uv, ua)| TypeCPowerSupply {
                online: true,
                voltage_now_uv: Some(uv),
                current_now_ua: Some(ua),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// The single charging verdict of a Type-C summary built the way
    /// `summary/typec.rs` tests build one.
    fn charging_verdict(
        psy: Option<(i64, i64)>,
        pd: PowerDeliveryPort,
        cable: Option<CableInfo>,
    ) -> VerdictRef {
        let s = DeviceSummary::from_typec_port(&port(psy), Some(pd), cable, None);
        let v = s.verdicts();
        assert_eq!(v.len(), 1, "one charging verdict expected");
        assert_eq!(v[0].family, Family::Charging);
        assert_remedy_free(&v[0].summary);
        assert_remedy_free(&v[0].detail);
        v[0].clone()
    }

    fn uint_facts(v: &VerdictRef) -> Vec<(&str, u32)> {
        v.facts
            .iter()
            .map(|(k, f)| match f {
                FactValue::UInt(n) => (k.as_str(), *n),
                _ => panic!("charging facts are unsigned"),
            })
            .collect()
    }

    #[test]
    fn charging_cable_limit() {
        let cable = CableInfo {
            max_watts: 60,
            ..Default::default()
        };
        let v = charging_verdict(None, charger(vec![pdo(20_000, 5_000, true)]), Some(cable));
        assert_eq!(v.key().code, "cable_limit");
        assert_eq!(v.severity, Severity::Warning);
        assert_eq!(v.culprit, Culprit::Cable);
        assert_eq!(
            uint_facts(&v),
            [("cable_max_mw", 60_000), ("charger_max_mw", 100_000)]
        );
    }

    #[test]
    fn charging_cable_no_emarker() {
        // 65 W charger, 20 V / 3.25 A contract, request pinned at 3.0 A,
        // no cable node.
        let v = charging_verdict(
            Some((20_000_000, 3_000_000)),
            charger(vec![pdo(20_000, 3_250, true)]),
            None,
        );
        assert_eq!(v.code, "cable_no_emarker");
        assert_eq!(v.severity, Severity::Warning);
        assert_eq!(v.culprit, Culprit::Cable);
        assert_eq!(
            uint_facts(&v),
            [("contract_ma", 3_250), ("requested_ma", 3_000)]
        );
    }

    #[test]
    fn charging_device_limit() {
        let v = charging_verdict(
            None,
            charger(vec![pdo(20_000, 5_000, false), pdo(5_000, 3_000, true)]),
            None,
        );
        assert_eq!(v.code, "device_limit");
        assert_eq!(v.severity, Severity::Notice);
        assert_eq!(v.culprit, Culprit::Device);
        assert_eq!(
            uint_facts(&v),
            [("contract_mw", 15_000), ("charger_max_mw", 100_000)]
        );
    }

    #[test]
    fn charging_sink_limit() {
        // 65 W contract (inferred from the live 20 V), 0.75 A requested.
        let v = charging_verdict(
            Some((20_000_000, 750_000)),
            charger(vec![pdo(20_000, 3_250, false)]),
            None,
        );
        assert_eq!(v.code, "sink_limit");
        assert_eq!(v.severity, Severity::Info);
        assert_eq!(v.culprit, Culprit::Sink);
        assert_eq!(
            uint_facts(&v),
            [("requested_mw", 15_000), ("contract_mw", 65_000)]
        );
    }

    #[test]
    fn charging_fine() {
        let v = charging_verdict(None, charger(vec![pdo(20_000, 3_000, true)]), None);
        assert_eq!(v.code, "fine");
        assert_eq!(v.severity, Severity::Info);
        assert_eq!(v.culprit, Culprit::None);
        assert_eq!(uint_facts(&v), [("contract_mw", 60_000)]);
    }

    #[test]
    fn charging_unknown_facts_are_omitted_not_zero() {
        // No PDO is marked active and no power supply infers one: the
        // contract is unknown, so `fine` carries no `contract_mw` at all.
        let v = charging_verdict(None, charger(vec![pdo(20_000, 5_000, false)]), None);
        assert_eq!(v.code, "fine");
        assert!(v.facts.is_empty());

        // Cable limit without a readable charger maximum keeps only the
        // cable figure.
        let mut s = DeviceSummary::from_typec_port(&port(None), None, None, None);
        s.charging_diag = Some(ChargingDiagnostic {
            bottleneck: Bottleneck::CableLimit,
            summary: "Cable is limiting charging speed".into(),
            detail: String::new(),
            is_warning: true,
        });
        s.cable = Some(CableInfo {
            max_watts: 60,
            ..Default::default()
        });
        let v = &s.verdicts()[0];
        assert_eq!(uint_facts(v), [("cable_max_mw", 60_000)]);
        assert!(v.facts.iter().all(|(_, f)| *f != FactValue::UInt(0)));
    }

    #[test]
    fn reserved_charging_codes_publish_nothing() {
        for bottleneck in [Bottleneck::NoCharger, Bottleneck::ChargerLimit] {
            let mut s = DeviceSummary::from_typec_port(&port(None), None, None, None);
            s.charging_diag = Some(ChargingDiagnostic {
                bottleneck,
                summary: String::new(),
                detail: String::new(),
                is_warning: false,
            });
            assert!(s.verdicts().is_empty());
        }
    }

    // ---- charging, battery-aware ------------------------------------------

    use crate::battery::{BatteryState, BatteryStatus, ChargeBehaviour, ChargeType};
    use crate::summary::BuildContext;

    fn bat(status: BatteryStatus, capacity: Option<u8>, end: Option<u8>) -> BatteryState {
        BatteryState {
            name: "BAT0".into(),
            status,
            capacity_pct: capacity,
            charge_end_threshold_pct: end,
            ac_online: Some(true),
            ..Default::default()
        }
    }

    /// The charging verdict of a 140 W charger port (no PDO active) with
    /// the UCSI request `psy` and the system battery `b`.
    fn battery_verdict(psy: Option<(i64, i64)>, b: &BatteryState) -> VerdictRef {
        let pd = charger(vec![
            pdo(5_000, 3_000, false),
            pdo(20_000, 5_000, false),
            pdo(28_000, 5_000, false),
        ]);
        let ctx = BuildContext::default().with_battery(Some(b));
        let s = DeviceSummary::from_typec_port_in(&port(psy), Some(pd), None, None, &ctx);
        let v: Vec<VerdictRef> = s
            .verdicts()
            .into_iter()
            .filter(|v| v.family == Family::Charging)
            .collect();
        assert_eq!(v.len(), 1, "one charging verdict expected");
        assert_remedy_free(&v[0].summary);
        assert_remedy_free(&v[0].detail);
        v[0].clone()
    }

    fn str_fact(s: &str) -> Option<FactValue> {
        Some(FactValue::Str(s.into()))
    }

    #[test]
    fn charging_battery_full() {
        let v = battery_verdict(None, &bat(BatteryStatus::Full, Some(100), None));
        assert_eq!(v.code, "battery_full");
        assert_eq!(v.severity, Severity::Info);
        assert_eq!(v.culprit, Culprit::Battery);
        let keys: Vec<&str> = v.facts.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["battery_status", "capacity_pct"]);
        assert_eq!(v.fact("battery_status").cloned(), str_fact("full"));
        assert_eq!(v.fact("capacity_pct"), Some(&FactValue::UInt(100)));
    }

    #[test]
    fn charging_charge_limit_reached() {
        let v = battery_verdict(None, &bat(BatteryStatus::NotCharging, Some(80), Some(80)));
        assert_eq!(v.code, "charge_limit_reached");
        assert_eq!(v.severity, Severity::Info);
        assert_eq!(v.culprit, Culprit::Battery);
        assert_eq!(
            uint_facts(&v),
            [("capacity_pct", 80), ("charge_end_threshold_pct", 80)]
        );
    }

    #[test]
    fn charging_charge_paused() {
        let mut b = bat(BatteryStatus::NotCharging, Some(78), Some(80));
        b.charge_start_threshold_pct = Some(75);
        let v = battery_verdict(None, &b);
        assert_eq!(v.code, "charge_paused");
        assert_eq!(v.severity, Severity::Info);
        assert_eq!(v.culprit, Culprit::Battery);
        assert_eq!(v.summary, "Charging paused");
        assert_eq!(
            uint_facts(&v),
            [
                ("capacity_pct", 78),
                ("charge_start_threshold_pct", 75),
                ("charge_end_threshold_pct", 80)
            ]
        );

        // Without a start threshold the hedged band publishes no start fact.
        let v = battery_verdict(None, &bat(BatteryStatus::Discharging, Some(79), Some(80)));
        assert_eq!(v.code, "charge_paused");
        assert_eq!(
            uint_facts(&v),
            [("capacity_pct", 79), ("charge_end_threshold_pct", 80)]
        );
    }

    #[test]
    fn charging_firmware_charge_limit() {
        let mut b = bat(BatteryStatus::NotCharging, Some(79), None);
        b.charge_type = Some(ChargeType::LongLife);
        let v = battery_verdict(None, &b);
        assert_eq!(v.code, "firmware_charge_limit");
        assert_eq!(v.severity, Severity::Info);
        assert_eq!(v.culprit, Culprit::Battery);
        let keys: Vec<&str> = v.facts.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["charge_type", "capacity_pct"]);
        assert_eq!(v.fact("charge_type").cloned(), str_fact("long_life"));
        assert_eq!(v.fact("capacity_pct"), Some(&FactValue::UInt(79)));
    }

    #[test]
    fn charging_charging_on_hold() {
        let mut b = bat(BatteryStatus::NotCharging, Some(55), None);
        b.charge_behaviour = Some(ChargeBehaviour::InhibitCharge);
        let v = battery_verdict(None, &b);
        assert_eq!(v.code, "charging_on_hold");
        assert_eq!(v.severity, Severity::Notice);
        assert_eq!(v.culprit, Culprit::Battery);
        assert_eq!(v.facts.len(), 1);
        assert_eq!(
            v.fact("charge_behaviour").cloned(),
            str_fact("inhibit_charge")
        );
    }

    #[test]
    fn charging_not_charging() {
        let v = battery_verdict(None, &bat(BatteryStatus::NotCharging, Some(60), None));
        assert_eq!(v.code, "not_charging");
        assert_eq!(v.severity, Severity::Info);
        assert_eq!(v.culprit, Culprit::Battery);
        assert_eq!(v.fact("battery_status").cloned(), str_fact("not_charging"));
        assert_eq!(v.fact("capacity_pct"), Some(&FactValue::UInt(60)));
    }

    #[test]
    fn charging_on_battery_with_charger() {
        // A 20 V / 0.75 A request: 15 W.
        let b = bat(BatteryStatus::Discharging, Some(60), None);
        let v = battery_verdict(Some((20_000_000, 750_000)), &b);
        assert_eq!(v.code, "on_battery_with_charger");
        assert_eq!(v.severity, Severity::Warning);
        assert_eq!(v.culprit, Culprit::Unknown);
        let keys: Vec<&str> = v.facts.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["battery_status", "charger_max_mw", "requested_mw"]);
        assert_eq!(v.fact("battery_status").cloned(), str_fact("discharging"));
        assert_eq!(v.fact("charger_max_mw"), Some(&FactValue::UInt(140_000)));
        assert_eq!(v.fact("requested_mw"), Some(&FactValue::UInt(15_000)));

        // An unknown request is left out, not sent as 0.
        let v = battery_verdict(None, &b);
        assert_eq!(v.code, "on_battery_with_charger");
        assert!(v.fact("requested_mw").is_none());
    }

    #[test]
    fn charging_zero_percent_facts_are_kept() {
        // 0 % is a reading, not an unknown.
        let v = battery_verdict(None, &bat(BatteryStatus::NotCharging, Some(0), Some(0)));
        assert_eq!(v.code, "charge_limit_reached");
        assert_eq!(
            uint_facts(&v),
            [("capacity_pct", 0), ("charge_end_threshold_pct", 0)]
        );
    }

    // ---- hub_power ------------------------------------------------------

    fn hub(bm_attributes: u32, children_ma: &[u32]) -> DeviceSummary {
        let children = children_ma
            .iter()
            .map(|ma| UsbDevice {
                max_power_ma: *ma,
                bm_attributes: 0xa0,
                ..Default::default()
            })
            .collect();
        DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "1-1".into(),
            speed: 480,
            is_hub: true,
            bm_attributes,
            children,
            ..Default::default()
        })
    }

    #[test]
    fn hub_power_within_budget() {
        let v = hub(0xa0, &[100, 148]).verdicts();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].family, Family::HubPower);
        assert_eq!(v[0].code, "within_budget");
        assert_eq!(v[0].severity, Severity::Info);
        assert_eq!(v[0].culprit, Culprit::None);
        assert_eq!(v[0].fact("budget_ma"), Some(&FactValue::UInt(500)));
        assert_eq!(v[0].fact("committed_ma"), Some(&FactValue::UInt(248)));
        assert!(v[0].summary.contains("declare"));
    }

    #[test]
    fn hub_power_over_budget() {
        let v = hub(0xa0, &[500, 100]).verdicts();
        assert_eq!(v[0].code, "over_budget");
        assert_eq!(v[0].severity, Severity::Notice);
        assert_eq!(v[0].culprit, Culprit::Hub);
        assert_eq!(v[0].fact("committed_ma"), Some(&FactValue::UInt(600)));
        assert!(v[0].summary.contains("declare"));
        assert!(v[0].detail.contains("bMaxPower"), "{}", v[0].detail);
        assert!(v[0].detail.contains("declared maxima"), "{}", v[0].detail);
        assert_remedy_free(&v[0].summary);
        assert_remedy_free(&v[0].detail);
    }

    /// CHG-04 (D-13): no hub_power text calls a figure delivered or
    /// measured; they are declared maxima.
    #[test]
    fn hub_power_never_says_delivered_or_measured() {
        for children in [&[100, 148][..], &[500, 100][..]] {
            let v = &hub(0xa0, children).verdicts()[0];
            for t in [&v.summary, &v.detail] {
                assert_remedy_free(t);
                let lower = t.to_lowercase();
                for word in lower.split(|c: char| !c.is_alphanumeric()) {
                    assert!(
                        word != "delivered" && word != "measured",
                        "'{word}' in: {t}"
                    );
                }
            }
        }
    }

    #[test]
    fn hub_power_needs_a_bus_powered_hub_with_children() {
        // Self-powered: no budget.
        assert!(hub(0xe0, &[100]).verdicts().is_empty());
        // No children: nothing committed.
        assert!(hub(0xa0, &[]).verdicts().is_empty());
        // bmAttributes unread: power source unknown.
        assert!(hub(0, &[100]).verdicts().is_empty());
    }

    // ---- network --------------------------------------------------------

    use crate::net::NetAdapter;

    /// A USB summary at `usb` Mbps carrying an Ethernet interface at `net`
    /// Mbps with carrier up.
    fn net_summary(usb: u32, net: Option<u32>) -> DeviceSummary {
        let mut s = DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "2-1".into(),
            speed: usb,
            ..Default::default()
        });
        s.network = Some(NetAdapter {
            ifname: "enp0s20f0u1".into(),
            usb_bus_port: "2-1".into(),
            speed_mbps: net,
            carrier: Some(true),
            ..Default::default()
        });
        s
    }

    fn network_verdict(s: &DeviceSummary) -> Option<VerdictRef> {
        s.verdicts()
            .into_iter()
            .find(|v| v.family == Family::Network)
    }

    #[test]
    fn network_usb_link_limits_2g5_on_480() {
        let v = network_verdict(&net_summary(480, Some(2500))).expect("verdict");
        assert_eq!(v.code, "usb_link_limits");
        assert_eq!(v.severity, Severity::Notice);
        assert_eq!(v.culprit, Culprit::Unknown);
        assert_eq!(
            v.facts,
            [
                ("net_speed_mbps".to_string(), FactValue::UInt(2500)),
                ("usb_speed_mbps".to_string(), FactValue::UInt(480)),
            ]
        );
        assert_eq!(
            v.summary,
            "Ethernet linked at 2.5 Gbps over a 480 Mbps USB link"
        );
        assert_remedy_free(&v.summary);
        assert_remedy_free(&v.detail);
    }

    #[test]
    fn network_usb_link_limits_1g_on_480() {
        let v = network_verdict(&net_summary(480, Some(1000))).expect("verdict");
        assert_eq!(v.code, "usb_link_limits");
        assert_eq!(
            v.summary,
            "Ethernet linked at 1 Gbps over a 480 Mbps USB link"
        );
    }

    #[test]
    fn network_adapter_max_is_a_third_fact() {
        let mut s = net_summary(480, Some(2500));
        if let Some(n) = s.network.as_mut() {
            n.adapter_max_mbps = Some(2500);
        }
        let v = network_verdict(&s).expect("verdict");
        assert_eq!(v.facts.len(), 3);
        assert_eq!(v.facts[2].0, "adapter_max_mbps");
        assert_eq!(v.fact("adapter_max_mbps"), Some(&FactValue::UInt(2500)));
    }

    #[test]
    fn network_no_verdict_cases() {
        // Ethernet at or below the USB link (strict comparison).
        for (usb, net) in [(480, 100), (5000, 1000), (5000, 5000), (480, 480)] {
            let s = net_summary(usb, Some(net));
            assert!(network_verdict(&s).is_none(), "{net} on {usb}");
        }
        // Unknown Ethernet speed, unknown USB speed.
        assert!(network_verdict(&net_summary(480, None)).is_none());
        assert!(network_verdict(&net_summary(0, Some(2500))).is_none());
        // Carrier down or unknown.
        for carrier in [Some(false), None] {
            let mut s = net_summary(480, Some(2500));
            if let Some(n) = s.network.as_mut() {
                n.carrier = carrier;
            }
            assert!(network_verdict(&s).is_none(), "carrier {carrier:?}");
        }
        // No adapter at all.
        let mut s = net_summary(480, Some(2500));
        s.network = None;
        assert!(network_verdict(&s).is_none());
    }

    /// `net_summary` with the `ethtool` maxima filled in.
    fn probed(
        usb: u32,
        net: u32,
        advertised: Option<u32>,
        supported: Option<u32>,
    ) -> DeviceSummary {
        let mut s = net_summary(usb, Some(net));
        if let Some(n) = s.network.as_mut() {
            n.advertised_max_mbps = advertised;
            n.adapter_max_mbps = supported;
        }
        s
    }

    #[test]
    fn network_below_adapter_maximum() {
        let v = network_verdict(&probed(5000, 1000, Some(2500), Some(2500))).expect("verdict");
        assert_eq!(v.code, "below_adapter_maximum");
        assert_eq!(v.severity, Severity::Notice);
        assert_eq!(v.culprit, Culprit::Unknown);
        assert_eq!(
            v.facts,
            [
                ("net_speed_mbps".to_string(), FactValue::UInt(1000)),
                ("advertised_max_mbps".to_string(), FactValue::UInt(2500)),
                ("adapter_max_mbps".to_string(), FactValue::UInt(2500)),
            ]
        );
        assert_eq!(
            v.summary,
            "Ethernet linked at 1 Gbps, below the adapter's 2.5 Gbps maximum"
        );
        for word in ["cable", "switch", "router"] {
            assert!(v.detail.contains(word), "{word}: {}", v.detail);
        }
        assert_remedy_free(&v.summary);
        assert_remedy_free(&v.detail);

        // Advertising less than supported, link still below the advertised
        // maximum: the summary and `advertised_max_mbps` quote the
        // advertised maximum, `adapter_max_mbps` keeps the supported one.
        let v = network_verdict(&probed(5000, 100, Some(1000), Some(2500))).expect("verdict");
        assert_eq!(v.code, "below_adapter_maximum");
        assert_eq!(v.fact("advertised_max_mbps"), Some(&FactValue::UInt(1000)));
        assert_eq!(v.fact("adapter_max_mbps"), Some(&FactValue::UInt(2500)));
        assert_eq!(
            v.summary,
            "Ethernet linked at 100 Mbps, below the 1 Gbps the adapter advertises"
        );
        assert_remedy_free(&v.summary);

        // No supported maximum: that fact is left out.
        let v = network_verdict(&probed(5000, 1000, Some(2500), None)).expect("verdict");
        assert_eq!(v.facts.len(), 2);
        assert!(v.fact("adapter_max_mbps").is_none());

        // Unknown USB speed cannot raise usb_link_limits.
        let v = network_verdict(&probed(0, 1000, Some(2500), Some(2500))).expect("verdict");
        assert_eq!(v.code, "below_adapter_maximum");
    }

    #[test]
    fn network_below_adapter_maximum_no_verdict_cases() {
        // A link equal to a capped advertised maximum (D-19, Pitfall 7).
        assert!(network_verdict(&probed(5000, 1000, Some(1000), Some(2500))).is_none());
        // At the maximum, or no advertised maximum.
        assert!(network_verdict(&probed(5000, 2500, Some(2500), Some(2500))).is_none());
        assert!(network_verdict(&probed(5000, 1000, None, Some(2500))).is_none());
        // Carrier down or unknown.
        for carrier in [Some(false), None] {
            let mut s = probed(5000, 1000, Some(2500), Some(2500));
            if let Some(n) = s.network.as_mut() {
                n.carrier = carrier;
            }
            assert!(network_verdict(&s).is_none(), "carrier {carrier:?}");
        }
        // Unknown Ethernet speed.
        let mut s = probed(5000, 1000, Some(2500), Some(2500));
        if let Some(n) = s.network.as_mut() {
            n.speed_mbps = None;
        }
        assert!(network_verdict(&s).is_none());
    }

    #[test]
    fn network_usb_limit_wins_over_adapter_maximum() {
        let s = probed(480, 1000, Some(2500), Some(2500));
        let v: Vec<_> = s
            .verdicts()
            .into_iter()
            .filter(|v| v.family == Family::Network)
            .collect();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].code, "usb_link_limits");
        assert_eq!(
            v[0].facts,
            [
                ("net_speed_mbps".to_string(), FactValue::UInt(1000)),
                ("usb_speed_mbps".to_string(), FactValue::UInt(480)),
                ("adapter_max_mbps".to_string(), FactValue::UInt(2500)),
            ]
        );
    }

    #[test]
    fn network_hub_culprit_follows_data_rate() {
        let mut s = net_summary(480, Some(1000));
        let mut a = assessment(DataRateVerdict::Degraded, 0);
        a.culprit = Culprit::Hub;
        a.limiting_hub_id = Some("usb:2-1".into());
        a.limiting_hub_mbps = Some(480);
        s.data_rate = Some(a.clone());
        let v = network_verdict(&s).expect("verdict");
        assert_eq!(v.culprit, Culprit::Hub);
        assert_eq!(
            v.facts,
            [
                ("net_speed_mbps".to_string(), FactValue::UInt(1000)),
                ("usb_speed_mbps".to_string(), FactValue::UInt(480)),
                (
                    "limiting_hub_id".to_string(),
                    FactValue::Str("usb:2-1".into())
                ),
            ]
        );
        assert!(v.detail.contains("usb:2-1"), "{}", v.detail);
        assert_remedy_free(&v.summary);
        assert_remedy_free(&v.detail);

        // A hub after the adapter maximum.
        if let Some(n) = s.network.as_mut() {
            n.adapter_max_mbps = Some(2500);
        }
        let keys: Vec<String> = network_verdict(&s)
            .expect("verdict")
            .facts
            .into_iter()
            .map(|(k, _)| k)
            .collect();
        assert_eq!(
            keys,
            [
                "net_speed_mbps",
                "usb_speed_mbps",
                "adapter_max_mbps",
                "limiting_hub_id"
            ]
        );

        // An unknown data-rate culprit names no hub.
        a.culprit = Culprit::Unknown;
        s.data_rate = Some(a.clone());
        let v = network_verdict(&s).expect("verdict");
        assert_eq!(v.culprit, Culprit::Unknown);
        assert!(v.fact("limiting_hub_id").is_none());
        assert_remedy_free(&v.detail);

        // A hub culprit without an id names no hub either.
        a.culprit = Culprit::Hub;
        a.limiting_hub_id = None;
        s.data_rate = Some(a);
        let v = network_verdict(&s).expect("verdict");
        assert_eq!(v.culprit, Culprit::Unknown);
        assert!(v.fact("limiting_hub_id").is_none());
    }

    // ---- display --------------------------------------------------------

    use crate::display::{DisplayMode, DrmConnector, LiveMode};

    /// The Samsung LS34A650U's top mode: 3440×1440 at 99.98 Hz, 543.5 MHz.
    const SAMSUNG_TOP: DisplayMode = DisplayMode {
        width_px: 3440,
        height_px: 1440,
        refresh_hz: 99.98,
        pixel_clock_hz: 543_500_000,
    };

    /// A display entry with the given top mode, live mode and DP lanes.
    fn display_summary(
        top: Option<DisplayMode>,
        live: LiveMode,
        dp_lanes: Option<u32>,
    ) -> DeviceSummary {
        let c = DrmConnector {
            name: "card0-DP-1".into(),
            connector_type: "DP".into(),
            connector: "DP-1".into(),
            connector_id: Some(98),
            enabled: Some(true),
            edid: None,
            typec_link: None,
            live,
        };
        let mut s = crate::display::summaries(&[c], &[]).remove(0);
        let d = s.display.as_mut().unwrap();
        d.top_mode = top;
        d.dp_lanes = dp_lanes;
        d.typec_join = dp_lanes.map(|_| crate::display::DisplayJoin::KernelLink);
        s
    }

    fn read(width_px: u32, height_px: u32, refresh_hz: f64) -> LiveMode {
        LiveMode::Read {
            width_px,
            height_px,
            refresh_hz,
        }
    }

    fn display_verdict(s: &DeviceSummary) -> VerdictRef {
        let v = s.verdicts();
        assert_eq!(v.len(), 1, "one display verdict expected: {v:?}");
        assert_eq!(v[0].family, Family::Display);
        v[0].clone()
    }

    fn fact_keys(v: &VerdictRef) -> Vec<&str> {
        v.facts.iter().map(|(k, _)| k.as_str()).collect()
    }

    #[test]
    fn display_fine_at_the_top_mode() {
        let s = display_summary(Some(SAMSUNG_TOP), read(3440, 1440, 99.98), Some(2));
        let v = display_verdict(&s);
        assert_eq!(v.code, "fine");
        assert_eq!(v.severity, Severity::Info);
        assert_eq!(v.culprit, Culprit::None);
        assert_eq!(
            fact_keys(&v),
            ["live_width_px", "live_height_px", "live_refresh_hz"]
        );
        assert_eq!(v.fact("live_width_px"), Some(&FactValue::UInt(3440)));
        assert_eq!(v.fact("live_refresh_hz"), Some(&FactValue::Float(99.98)));
        assert_eq!(
            v.summary,
            "Running at the monitor's top mode, 3440×1440 at 100 Hz"
        );
        // Within 1 Hz of the top refresh is still the top mode.
        let s = display_summary(Some(SAMSUNG_TOP), read(3440, 1440, 99.0), None);
        assert_eq!(display_verdict(&s).code, "fine");
    }

    /// Apple Studio Display: top 5120x2880 at 60 Hz, a 2x1 tiled display.
    const STUDIO_TOP: DisplayMode = DisplayMode {
        width_px: 5120,
        height_px: 2880,
        refresh_hz: 60.0,
        pixel_clock_hz: 964_800_000,
    };

    /// A Studio Display entry; `tiles_live` is what `display::summaries`
    /// counts across the connectors.
    fn studio_tiles(live: LiveMode, tile: Option<(u32, u32)>, tiles_live: u32) -> DeviceSummary {
        let mut s = display_summary(Some(STUDIO_TOP), live, None);
        let d = s.display.as_mut().unwrap();
        d.tile_size_px = tile;
        d.tiles_live = tiles_live;
        s
    }

    /// A Studio Display entry with both tiles live.
    fn studio_summary(live: LiveMode, tile: Option<(u32, u32)>) -> DeviceSummary {
        studio_tiles(live, tile, 2)
    }

    #[test]
    fn display_one_tile_with_the_other_dark_is_below_the_maximum() {
        // WR-02: a 2x1 tiled monitor driven over one stream at the tile mode
        // shows half its picture.
        let s = studio_tiles(read(2560, 2880, 60.0), Some((2560, 2880)), 1);
        let v = display_verdict(&s);
        assert_eq!(v.code, "below_monitor_maximum");
        assert_eq!(v.severity, Severity::Notice);
        assert_eq!(
            v.summary,
            "Running 2560×2880 at 60 Hz; the monitor reports up to 5120×2880 at 60 Hz"
        );
        // A 2x2 split needs all four tiles live.
        let s = studio_tiles(read(2560, 1440, 60.0), Some((2560, 1440)), 2);
        assert_eq!(display_verdict(&s).code, "below_monitor_maximum");
        let s = studio_tiles(read(2560, 1440, 60.0), Some((2560, 1440)), 4);
        assert_eq!(display_verdict(&s).code, "fine");
        // A tile that does not divide the top mode proves nothing.
        let s = studio_tiles(read(1700, 2880, 60.0), Some((1700, 2880)), 3);
        assert_eq!(display_verdict(&s).code, "below_monitor_maximum");
    }

    #[test]
    fn display_fine_when_the_live_mode_is_one_declared_tile() {
        let s = studio_summary(read(2560, 2880, 59.99), Some((2560, 2880)));
        let v = display_verdict(&s);
        assert_eq!(v.code, "fine");
        assert_eq!(v.severity, Severity::Info);
        assert_eq!(v.culprit, Culprit::None);
        assert_eq!(
            fact_keys(&v),
            ["live_width_px", "live_height_px", "live_refresh_hz"]
        );
        assert_eq!(
            v.summary,
            "Running one tile of the monitor's tiled picture, 2560×2880 at 60 Hz"
        );
        // A tile at a refresh more than 1 Hz short is still below.
        let s = studio_summary(read(2560, 2880, 30.0), Some((2560, 2880)));
        assert_eq!(display_verdict(&s).code, "below_monitor_maximum");
    }

    #[test]
    fn display_tiled_monitor_below_and_at_the_whole_picture() {
        let s = studio_summary(read(1920, 1080, 60.0), Some((2560, 2880)));
        let v = display_verdict(&s);
        assert_eq!(v.code, "below_monitor_maximum");
        assert_eq!(
            v.summary,
            "Running 1920×1080 at 60 Hz; the monitor reports up to 5120×2880 at 60 Hz"
        );
        let s = studio_summary(read(5120, 2880, 60.0), Some((2560, 2880)));
        let v = display_verdict(&s);
        assert_eq!(v.code, "fine");
        assert_eq!(
            v.summary,
            "Running at the monitor's top mode, 5120×2880 at 60 Hz"
        );
    }

    #[test]
    fn display_tile_guard_needs_a_declared_tile() {
        let s = studio_summary(read(2560, 2880, 60.0), None);
        assert_eq!(display_verdict(&s).code, "below_monitor_maximum");
    }

    #[test]
    fn display_adapter_limit_on_two_lanes() {
        // 543.5 MHz x 24 bit = 13.04 Gbit/s > 12.96 Gbit/s on 2 HBR3 lanes.
        let mut s = display_summary(Some(SAMSUNG_TOP), read(2560, 1440, 59.95), Some(2));
        s.display.as_mut().unwrap().dp_partner_is_adapter = true;
        let v = display_verdict(&s);
        assert_eq!(v.code, "adapter_limit");
        assert_eq!(v.severity, Severity::Notice);
        assert_eq!(v.culprit, Culprit::Adapter);
        assert!(
            v.detail.contains("the adapter on this USB-C port"),
            "{}",
            v.detail
        );
        assert_eq!(
            fact_keys(&v),
            [
                "max_width_px",
                "max_height_px",
                "max_refresh_hz",
                "live_width_px",
                "live_height_px",
                "live_refresh_hz",
                "dp_lanes"
            ]
        );
        assert_eq!(v.fact("dp_lanes"), Some(&FactValue::UInt(2)));
        assert_eq!(v.fact("max_width_px"), Some(&FactValue::UInt(3440)));
        assert_eq!(v.fact("live_width_px"), Some(&FactValue::UInt(2560)));
        assert_eq!(
            v.summary,
            "Running 2560×1440 at 60 Hz; the monitor reports up to 3440×1440 at 100 Hz"
        );
    }

    #[test]
    fn display_adapter_limit_hedges_when_the_partner_is_no_adapter() {
        // A USB-C monitor with a hub picks pin D itself: no adapter to name.
        let s = display_summary(Some(SAMSUNG_TOP), read(2560, 1440, 59.95), Some(2));
        let v = display_verdict(&s);
        assert_eq!(v.code, "adapter_limit");
        assert_eq!(v.culprit, Culprit::Unknown);
        assert!(
            v.detail.contains("an adapter or the monitor itself"),
            "{}",
            v.detail
        );
    }

    #[test]
    fn display_adapter_limit_needs_a_kernel_link() {
        for adapter in [false, true] {
            let mut s = display_summary(Some(SAMSUNG_TOP), read(2560, 1440, 59.95), Some(2));
            let d = s.display.as_mut().unwrap();
            d.typec_join = Some(crate::display::DisplayJoin::Heuristic);
            d.dp_partner_is_adapter = adapter;
            let v = display_verdict(&s);
            assert_eq!(v.code, "below_monitor_maximum");
            assert_eq!(v.culprit, Culprit::Unknown);
            assert_eq!(v.fact("dp_lanes"), Some(&FactValue::UInt(2)));
        }
    }

    #[test]
    fn display_below_monitor_maximum_otherwise() {
        for lanes in [Some(4), None] {
            let s = display_summary(Some(SAMSUNG_TOP), read(2560, 1440, 59.95), lanes);
            let v = display_verdict(&s);
            assert_eq!(v.code, "below_monitor_maximum");
            assert_eq!(v.severity, Severity::Notice);
            assert_eq!(v.culprit, Culprit::Unknown);
            assert_eq!(v.fact("dp_lanes"), lanes.map(FactValue::UInt).as_ref());
        }
        // A top mode 2 HBR3 lanes carry: 3440x1440 at 59.97 Hz, 319.75 MHz.
        let top = DisplayMode {
            refresh_hz: 59.97,
            pixel_clock_hz: 319_750_000,
            ..SAMSUNG_TOP
        };
        let s = display_summary(Some(top), read(2560, 1440, 59.95), Some(2));
        let v = display_verdict(&s);
        assert_eq!(v.code, "below_monitor_maximum");
        assert_eq!(v.fact("dp_lanes"), Some(&FactValue::UInt(2)));
    }

    #[test]
    fn display_refresh_shortfall_never_claims_a_smaller_maximum() {
        // More pixels than the top mode, lower refresh (the Samsung's VIC 97).
        let s = display_summary(Some(SAMSUNG_TOP), read(3840, 2160, 60.0), None);
        let v = display_verdict(&s);
        assert_eq!(v.code, "below_monitor_maximum");
        assert_eq!(
            v.summary,
            "Running 3840×2160 at 60 Hz; the monitor's native picture runs 3440×1440 at up \
             to 100 Hz"
        );
        // The same pixels at a lower refresh.
        let s = display_summary(Some(SAMSUNG_TOP), read(3440, 1440, 60.0), None);
        let v = display_verdict(&s);
        assert_eq!(v.code, "below_monitor_maximum");
        assert_eq!(
            v.summary,
            "Running 3440×1440 at 60 Hz; the monitor's native picture runs 3440×1440 at up \
             to 100 Hz"
        );
        // More pixels at the top refresh is still fine.
        let s = display_summary(Some(SAMSUNG_TOP), read(3840, 2160, 100.0), None);
        assert_eq!(display_verdict(&s).code, "fine");
    }

    #[test]
    fn display_unknown_mode_when_the_live_mode_was_not_read() {
        for (live, needle) in [
            (LiveMode::FeatureDisabled, "drm feature"),
            (LiveMode::NotPermitted, "no access"),
            (LiveMode::NotDriven, "off or asleep"),
            (LiveMode::NotLive, "captured tree"),
            (LiveMode::Unknown, "not read"),
        ] {
            let s = display_summary(Some(SAMSUNG_TOP), live, Some(2));
            let v = display_verdict(&s);
            assert_eq!(v.code, "unknown_mode");
            assert_eq!(v.severity, Severity::Info);
            assert_eq!(v.culprit, Culprit::Unknown);
            assert_eq!(
                fact_keys(&v),
                ["max_width_px", "max_height_px", "max_refresh_hz"]
            );
            assert!(v.detail.contains(needle), "{live:?}: {}", v.detail);
        }
        // No top mode and no live mode: unknown_mode without facts.
        let s = display_summary(None, LiveMode::NotLive, None);
        let v = display_verdict(&s);
        assert_eq!(v.code, "unknown_mode");
        assert!(v.facts.is_empty());
        assert_eq!(v.summary, "Display connected; its top mode is unknown");
    }

    #[test]
    fn display_unknown_top_mode_keeps_a_read_live_mode() {
        let s = display_summary(None, read(1920, 1080, 60.0), None);
        let v = display_verdict(&s);
        assert_eq!(v.code, "unknown_mode");
        assert_eq!(
            fact_keys(&v),
            ["live_width_px", "live_height_px", "live_refresh_hz"]
        );
        assert_eq!(v.fact("live_width_px"), Some(&FactValue::UInt(1920)));
        assert_eq!(
            v.summary,
            "Running 1920×1080 at 60 Hz; the monitor's top mode is unknown"
        );
    }

    #[test]
    fn display_without_an_edid_says_so() {
        for (has_edid, detail) in [
            (false, "No EDID was read from the monitor"),
            (true, "The monitor's EDID declares no usable mode"),
        ] {
            for live in [read(1920, 1080, 60.0), LiveMode::NotLive] {
                let mut s = display_summary(None, live, None);
                s.display.as_mut().unwrap().has_edid = has_edid;
                assert_eq!(display_verdict(&s).detail, detail);
            }
        }
    }

    #[test]
    fn no_display_verdict_names_the_cable() {
        let lives = [
            read(3440, 1440, 99.98),
            read(2560, 1440, 59.95),
            LiveMode::NotPermitted,
            LiveMode::NotDriven,
            LiveMode::FeatureDisabled,
            LiveMode::NotLive,
            LiveMode::Unknown,
        ];
        for top in [Some(SAMSUNG_TOP), None] {
            for live in lives {
                for (lanes, adapter) in [
                    (None, false),
                    (Some(2), false),
                    (Some(2), true),
                    (Some(4), false),
                ] {
                    let mut s = display_summary(top, live, lanes);
                    s.display.as_mut().unwrap().dp_partner_is_adapter = adapter;
                    let v = display_verdict(&s);
                    for text in [&v.summary, &v.detail] {
                        assert!(!text.to_lowercase().contains("cable"), "{text}");
                        assert_remedy_free(text);
                    }
                    assert_ne!(v.culprit, Culprit::Cable);
                }
            }
        }
    }

    #[test]
    fn non_display_entries_carry_no_display_verdict() {
        assert!(usb_summary()
            .verdicts()
            .iter()
            .all(|v| v.family != Family::Display));
    }

    #[test]
    fn verdicts_follow_family_order() {
        let mut s = hub(0xa0, &[100]);
        s.data_rate = Some(assessment(DataRateVerdict::AtCapability, 0));
        s.charging_diag = Some(ChargingDiagnostic {
            bottleneck: Bottleneck::Fine,
            summary: "Charging".into(),
            detail: String::new(),
            is_warning: false,
        });
        let families: Vec<Family> = s.verdicts().iter().map(|v| v.family).collect();
        assert_eq!(
            families,
            [Family::Charging, Family::DataRate, Family::HubPower]
        );
    }

    fn usb_with_fault(hint: Option<crate::fault::FaultHint>) -> DeviceSummary {
        let mut s = usb_summary();
        s.fault = hint;
        s
    }

    fn fault_verdict(s: &DeviceSummary) -> Option<VerdictRef> {
        s.verdicts().into_iter().find(|v| v.family == Family::Fault)
    }

    #[test]
    fn fault_over_current_is_a_warning_with_an_unknown_culprit() {
        let s = usb_with_fault(Some(crate::fault::FaultHint {
            over_current_count: Some(2),
            reenumeration_count: 0,
        }));
        let v = fault_verdict(&s).expect("fault verdict");
        assert_eq!(v.code, "over_current");
        assert_eq!(v.severity, Severity::Warning);
        assert_eq!(v.culprit, Culprit::Unknown);
        assert_eq!(v.fact("over_current_count"), Some(&FactValue::UInt(2)));
    }

    #[test]
    fn fault_publishes_nothing_without_a_rise() {
        assert!(fault_verdict(&usb_with_fault(None)).is_none());
        let quiet = usb_with_fault(Some(crate::fault::FaultHint {
            over_current_count: Some(0),
            reenumeration_count: 0,
        }));
        assert!(fault_verdict(&quiet).is_none());
    }

    fn hint(over_current: Option<u32>, reenumerations: u32) -> Option<crate::fault::FaultHint> {
        Some(crate::fault::FaultHint {
            over_current_count: over_current,
            reenumeration_count: reenumerations,
        })
    }

    #[test]
    fn fault_reenumerated_is_a_notice_with_an_unknown_culprit() {
        let v = fault_verdict(&usb_with_fault(hint(None, 1))).expect("fault verdict");
        assert_eq!(v.code, "reenumerated");
        assert_eq!(v.severity, Severity::Notice);
        assert_eq!(v.culprit, Culprit::Unknown);
        assert_eq!(v.fact("reenumeration_count"), Some(&FactValue::UInt(1)));
        assert!(v.fact("over_current_count").is_none());
        // A readable counter that did not rise leaves the notice in place.
        let v = fault_verdict(&usb_with_fault(hint(Some(0), 1))).unwrap();
        assert_eq!(v.code, "reenumerated");
    }

    #[test]
    fn fault_over_current_wins_over_a_reenumeration() {
        let v = fault_verdict(&usb_with_fault(hint(Some(1), 3))).unwrap();
        assert_eq!(v.code, "over_current");
        assert_eq!(v.severity, Severity::Warning);
        assert!(v.fact("reenumeration_count").is_none());
    }

    #[test]
    fn fault_wording_is_hedged_remedy_free_and_states_no_number() {
        for (h, code, phrase) in [
            (
                hint(Some(2), 0),
                "over_current",
                "reported an over-current condition",
            ),
            (
                hint(None, 1),
                "reenumerated",
                "re-established during this session",
            ),
        ] {
            let v = fault_verdict(&usb_with_fault(h)).unwrap();
            assert_eq!(v.code, code);
            assert!(v.summary.contains(phrase), "{}", v.summary);
            for text in [&v.summary, &v.detail] {
                assert!(!text.is_empty());
                assert_remedy_free(text);
                assert!(!text.to_lowercase().contains("dropped"), "{text}");
                assert!(!text.bytes().any(|b| b.is_ascii_digit()), "{text}");
            }
        }
    }

    #[test]
    fn only_fault_is_raised_only() {
        for family in Family::ALL {
            assert_eq!(
                family.is_raised_only(),
                family == Family::Fault,
                "{family:?}"
            );
        }
    }
}
