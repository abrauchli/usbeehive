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

use crate::bos::{rate_str, DataRateAssessment, DataRateVerdict};
use crate::summary::DeviceSummary;

/// Verdict family (spec table 4.41). Families are added by later phases,
/// never renamed; [`Family::ALL`] fixes the publication order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
    /// The fingerprint a verdict transition is judged on: code, severity
    /// and culprit. A change of `summary`, `detail` or `facts` alone is not
    /// a transition.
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

/// The part of a verdict whose change is a transition (D-10): code,
/// severity and culprit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VerdictKey {
    /// Code token.
    pub code: &'static str,
    /// Severity.
    pub severity: Severity,
    /// Culprit.
    pub culprit: Culprit,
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

    fn culprit(&self) -> Culprit {
        match self.verdict {
            DataRateVerdict::AtCapability | DataRateVerdict::Unknown => Culprit::None,
            DataRateVerdict::BelowCapability | DataRateVerdict::Degraded => Culprit::Unknown,
        }
    }
}

/// Devices6 `detail` for a data-rate assessment: the finding with its
/// figures, without the remedy the Devices5 `detail` carries.
pub fn data_rate_v6_detail(a: &DataRateAssessment) -> String {
    match a.verdict {
        DataRateVerdict::AtCapability | DataRateVerdict::Unknown => String::new(),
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

/// Every verdict producer, one per produced family. Each feature phase
/// appends one line here (and one arm to [`Family`] if the family is new);
/// the snapshot diff needs no change.
const PRODUCERS: &[fn(&DeviceSummary) -> Option<VerdictRef>] = &[data_rate];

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
    envelope(a, a.summary.clone(), data_rate_v6_detail(a), facts)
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
}
