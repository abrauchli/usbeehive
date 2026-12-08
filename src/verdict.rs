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

/// Verdict family (spec table 4.41). Families are added by later phases,
/// never renamed; [`Family::ALL`] fixes the publication order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    /// Charging bottleneck on a Type-C port.
    Charging,
    /// BOS capability against negotiated speed on one USB device.
    DataRate,
    /// Host, cable, hub and device ceilings against the active rate on one
    /// port. No producer yet: Phase 5 adds it.
    DataLink,
    /// Graded cable trust. No producer yet: Phase 5 adds it.
    CableTrust,
    /// USB network adapter throughput. No producer yet: Phase 6 adds it.
    Network,
    /// External monitor mode. No producer yet: Phase 7 adds it.
    Display,
    /// Mid-session fault hints, raised only. No producer yet: Phase 8 adds
    /// it.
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
const PRODUCERS: &[fn(&DeviceSummary) -> Option<VerdictRef>] = &[charging, data_rate, hub_power];

/// Build the envelope for a typed family value; `None` when it publishes no
/// verdict.
fn envelope<V: Verdict>(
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
fn known_uint(facts: &mut Vec<(String, FactValue)>, key: &str, value: u32) {
    if value > 0 {
        facts.push((key.to_string(), FactValue::UInt(value)));
    }
}

/// `data_rate` producer (spec 7.2): from [`DeviceSummary::data_rate`].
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
    envelope(a, a.summary.clone(), data_rate_v6_detail(a), facts)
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
    // wrong) gives no request figures either, as in `from_typec_port_in`.
    let psy = s
        .typec_port
        .as_ref()
        .and_then(|p| p.power_supply.as_ref())
        .filter(|_| crate::summary::distrusted_ucsi_reading(s).is_none());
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
    use crate::usb::UsbDevice;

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
}
