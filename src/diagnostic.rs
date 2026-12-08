//! Charging-bottleneck diagnostic.
//!
//! Looks at a [`PowerDeliveryPort`] (charger advertisement + active contract)
//! plus the optional cable view, and produces a [`ChargingDiagnostic`] that
//! identifies the limiting factor.
//!
//! Two entry points: [`ChargingDiagnostic::evaluate`] is the frozen
//! classifier whose text Devices5 publishes (`charging_diag`), and
//! [`ChargingDiagnostic::evaluate_with_battery`] is its battery-aware sibling
//! for the CLI and Devices6 (`charging`). The sibling runs an ordered rule
//! list over the base classification; the first rule that answers wins.

use serde::Serialize;

use crate::battery::{BatteryState, BatteryStatus};
use crate::cable::CableInfo;
use crate::power::PowerDeliveryPort;

/// Categorical reason a USB-C port may not be charging at full speed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Bottleneck {
    /// No charger detected (or no source PDOs).
    NoCharger,
    /// Charger is offering less than expected.
    ChargerLimit,
    /// Cable e-marker advertises lower wattage than the charger can deliver.
    CableLimit,
    /// Contract current pinned at 3A while the selected PDO offers more
    /// and no cable e-marker is visible — cables without an e-marker are
    /// limited to 3A by spec.
    CableNoEMarker,
    /// The negotiated contract is well below what the charger can deliver.
    DeviceLimit,
    /// The contract is healthy but the sink is requesting much less than
    /// it allows — typically a battery charge limit or thermal policy on
    /// the sink side, not a cable or charger problem.
    SinkLimit,
    /// Charging is at the charger's maximum.
    Fine,
    /// The system battery is full and the charger keeps it topped up. Only
    /// from [`ChargingDiagnostic::evaluate_with_battery`].
    BatteryFull,
}

/// Everything [`ChargingDiagnostic::evaluate_with_battery`] looks at.
///
/// `#[non_exhaustive]` so a later rule can add an input without reshaping
/// the callers: outside this crate, start from [`ChargingInputs::default()`]
/// and set fields on it.
#[derive(Debug, Default, Clone, Copy)]
#[non_exhaustive]
pub struct ChargingInputs<'a> {
    /// The port's USB PD view (charger advertisement and active contract).
    /// `None` without a PD port: then only the battery rules can answer.
    pub pd_port: Option<&'a PowerDeliveryPort>,
    /// The decoded cable, if its e-marker was read.
    pub cable: Option<&'a CableInfo>,
    /// RDO operating power in mW (UCSI `voltage_now × current_now`), the
    /// draw ceiling the sink requested; `0` = unknown.
    pub requested_mw: u32,
    /// RDO operating current in mA (UCSI `current_now`); `0` = unknown.
    pub requested_ma: u32,
    /// The system battery state, `None` without a system battery.
    pub battery: Option<&'a BatteryState>,
    /// `true` when this port itself has a charger (the summary status is
    /// charging). The battery rules only speak for a charger port.
    pub port_has_charger: bool,
    /// `true` while the daemon or `--watch` on-battery hold has not yet
    /// elapsed: `on_battery_with_charger` is held back meanwhile. One-shot
    /// callers leave it `false` and get the answer at once.
    pub on_battery_pending: bool,
}

/// One battery-aware charging rule: given the inputs and the base
/// classification, return the verdict it decides on, or `None` to pass.
type ChargingRule =
    fn(&ChargingInputs<'_>, Option<&ChargingDiagnostic>) -> Option<ChargingDiagnostic>;

/// The battery-aware charging rules, in precedence order. The first rule
/// that returns `Some` decides; when none does, the base classification
/// stands.
const CHARGING_RULES: &[ChargingRule] = &[battery_explains];

/// The battery explains the charging state: a full battery on a charger
/// port.
fn battery_explains(
    inputs: &ChargingInputs<'_>,
    _base: Option<&ChargingDiagnostic>,
) -> Option<ChargingDiagnostic> {
    let battery = inputs.battery?;
    if !inputs.port_has_charger {
        return None;
    }
    match battery.status {
        BatteryStatus::Full => Some(ChargingDiagnostic {
            bottleneck: Bottleneck::BatteryFull,
            summary: "Battery full".into(),
            detail: match battery.capacity_pct {
                Some(pct) => {
                    format!("The battery is full at {pct}%; the charger keeps it topped up")
                }
                None => "The battery is full; the charger keeps it topped up".into(),
            },
            is_warning: false,
        }),
        _ => None,
    }
}

/// Result of [`ChargingDiagnostic::evaluate`].
#[derive(Debug, Clone, Serialize)]
pub struct ChargingDiagnostic {
    /// Categorical bottleneck classification.
    pub bottleneck: Bottleneck,
    /// One-line headline (`"Cable is limiting charging speed"`).
    pub summary: String,
    /// Optional second-line detail.
    pub detail: String,
    /// `true` when the bottleneck is user-actionable (i.e. swap the cable).
    pub is_warning: bool,
}

impl ChargingDiagnostic {
    /// Compute a diagnostic for `pd_port`, optionally informed by `cable`
    /// and the sink's requested operating power.
    ///
    /// `requested_mw` is the RDO operating power (`voltage_now ×
    /// current_now` off the UCSI power-supply) — the draw ceiling the sink
    /// asked for, **not** a measured flow. Pass `0` when unavailable.
    /// It distinguishes "the negotiation came out low" (cable/charger
    /// problem — what this app exists to catch) from "the contract is
    /// fine but the sink is asking for less" (benign sink policy, e.g. a
    /// battery charge limit).
    ///
    /// `requested_ma` is the RDO operating current in mA (`current_now`
    /// off the UCSI power-supply), `0` = unknown. A request pinned right
    /// at 3A while the selected PDO offers more — with no cable e-marker
    /// visible — is the signature of a non-e-marked cable, which the spec
    /// caps at 3A.
    ///
    /// Returns `None` when no source capabilities are advertised — without
    /// that we have no charger reference to compare against.
    pub fn evaluate(
        pd_port: &PowerDeliveryPort,
        cable: Option<&CableInfo>,
        requested_mw: u32,
        requested_ma: u32,
    ) -> Option<ChargingDiagnostic> {
        if pd_port.source_capabilities.is_empty() {
            return None;
        }
        let charger_max_w = pd_port.max_source_power_mw / 1000;
        if charger_max_w == 0 {
            return None;
        }

        let active_pdo = pd_port.source_capabilities.iter().find(|p| p.is_active);
        let active_w = active_pdo
            .map(|p| p.power_mw / 1000)
            .filter(|w| *w > 0)
            .unwrap_or(charger_max_w);
        let active_ma = active_pdo.map(|p| p.current_ma).unwrap_or(0);

        let cable_max_w = cable.map(|c| c.max_watts).unwrap_or(0);
        let requested_w = requested_mw / 1000;

        if cable_max_w > 0 && cable_max_w < charger_max_w {
            Some(ChargingDiagnostic {
                bottleneck: Bottleneck::CableLimit,
                summary: "Cable is limiting charging speed".into(),
                detail: format!(
                    "Cable rated for {cable_max_w}W, but charger can deliver {charger_max_w}W"
                ),
                is_warning: true,
            })
        } else if cable.and_then(|c| c.current_rating).is_none()
            && active_ma > 3_100
            && (2_900..=3_100).contains(&requested_ma)
        {
            // Request pinned at 3A against a >3A PDO with no e-marker
            // rating in sight (covers cable-absent too). Phrase as "not
            // visible", never "missing" — some UCSI firmwares simply
            // don't populate cable nodes.
            // Sitting after CableLimit is safe: cable.rs sets max_watts and
            // current_rating together, so max_watts > 0 implies a rating is
            // present. Pinned by cable.rs::max_watts_implies_current_rating_is_set.
            Some(ChargingDiagnostic {
                bottleneck: Bottleneck::CableNoEMarker,
                summary: "Cable may be limiting current to 3A".into(),
                detail: format!(
                    "Contract offers {:.1}A but the device draws 3.0A and no cable e-marker \
                     is visible — cables without an e-marker are limited to 3A",
                    active_ma as f64 / 1000.0
                ),
                is_warning: true,
            })
        } else if active_w > 0 && (active_w as f64) < (charger_max_w as f64) * 0.8 {
            Some(ChargingDiagnostic {
                bottleneck: Bottleneck::DeviceLimit,
                summary: format!("Contract limited to {active_w}W"),
                detail: format!(
                    "Negotiated {active_w}W of the {charger_max_w}W the charger offers — \
                     often the device's own policy (battery charge limit or thermal)"
                ),
                is_warning: false,
            })
        } else if requested_w > 0 && (requested_w as f64) < (active_w as f64) * 0.8 {
            // Contract is healthy — the sink itself is asking for less.
            Some(ChargingDiagnostic {
                bottleneck: Bottleneck::SinkLimit,
                summary: format!("Device is limiting its draw to {requested_w}W"),
                detail: format!(
                    "Contract allows {active_w}W; the device requests up to {requested_w}W — \
                     often a battery charge limit or thermal policy"
                ),
                is_warning: false,
            })
        } else {
            Some(ChargingDiagnostic {
                bottleneck: Bottleneck::Fine,
                summary: format!("Charging at up to {active_w}W"),
                detail: String::new(),
                is_warning: false,
            })
        }
    }

    /// The battery-aware sibling of [`Self::evaluate`], for the CLI and
    /// Devices6.
    ///
    /// The base is [`Self::evaluate`] on `inputs.pd_port` (`None` without a
    /// PD port); then the ordered battery rules run and the first that
    /// answers replaces the base. Without a battery, or on a port without a
    /// charger, the result is the base.
    pub fn evaluate_with_battery(inputs: &ChargingInputs<'_>) -> Option<ChargingDiagnostic> {
        let base = inputs.pd_port.and_then(|pd| {
            Self::evaluate(pd, inputs.cable, inputs.requested_mw, inputs.requested_ma)
        });
        CHARGING_RULES
            .iter()
            .find_map(|rule| rule(inputs, base.as_ref()))
            .or(base)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::{PdoType, PowerDataObject};

    fn pdo(power_mw: u32, active: bool) -> PowerDataObject {
        PowerDataObject {
            r#type: PdoType::FixedSupply,
            power_mw,
            is_active: active,
            ..Default::default()
        }
    }

    fn pd(caps: Vec<PowerDataObject>) -> PowerDeliveryPort {
        let max = caps.iter().map(|p| p.power_mw).max().unwrap_or(0);
        PowerDeliveryPort {
            source_capabilities: caps,
            max_source_power_mw: max,
            ..Default::default()
        }
    }

    #[test]
    fn no_source_caps_returns_none() {
        assert!(ChargingDiagnostic::evaluate(&PowerDeliveryPort::default(), None, 0, 0).is_none());
    }

    #[test]
    fn zero_charger_returns_none() {
        let port = pd(vec![pdo(0, false)]);
        assert!(ChargingDiagnostic::evaluate(&port, None, 0, 0).is_none());
    }

    #[test]
    fn cable_limit_flagged_with_warning() {
        let port = pd(vec![pdo(100_000, true)]);
        let cable = CableInfo {
            max_watts: 60,
            ..Default::default()
        };
        let d = ChargingDiagnostic::evaluate(&port, Some(&cable), 0, 0).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::CableLimit);
        assert!(d.is_warning);
        assert!(d.detail.contains("60W"));
    }

    #[test]
    fn device_limit_when_active_below_80pct() {
        let port = pd(vec![pdo(100_000, false), pdo(15_000, true)]);
        let d = ChargingDiagnostic::evaluate(&port, None, 0, 0).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::DeviceLimit);
        assert!(!d.is_warning);
        assert!(d.summary.contains("15W"));
    }

    #[test]
    fn fine_when_active_meets_charger() {
        let port = pd(vec![pdo(60_000, true)]);
        let d = ChargingDiagnostic::evaluate(&port, None, 0, 0).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::Fine);
        assert!(d.summary.contains("60W"));
    }

    #[test]
    fn fine_when_no_active_pdo_uses_max() {
        let port = pd(vec![pdo(100_000, false)]);
        let cable = CableInfo {
            max_watts: 240,
            ..Default::default()
        };
        let d = ChargingDiagnostic::evaluate(&port, Some(&cable), 0, 0).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::Fine);
        assert!(d.summary.contains("100W"));
    }

    #[test]
    fn sink_limit_when_request_far_below_healthy_contract() {
        // 65W charger, full 65W contract negotiated, but the sink only
        // requests 15W in its RDO (e.g. a laptop with an 80% battery
        // charge limit). Benign — must not raise is_warning.
        let port = pd(vec![pdo(65_000, true)]);
        let d = ChargingDiagnostic::evaluate(&port, None, 15_000, 0).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::SinkLimit);
        assert!(!d.is_warning);
        assert!(d.summary.contains("15W"));
        assert!(d.detail.contains("65W"));
    }

    #[test]
    fn sink_limit_not_raised_when_request_near_contract() {
        // Requesting 60W of a 65W contract (> 80%) is Fine, not SinkLimit.
        let port = pd(vec![pdo(65_000, true)]);
        let d = ChargingDiagnostic::evaluate(&port, None, 60_000, 0).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::Fine);
    }

    #[test]
    fn cable_limit_wins_over_sink_limit() {
        // A bad cable is the actionable fact even when the sink also
        // happens to be requesting little.
        let port = pd(vec![pdo(100_000, true)]);
        let cable = CableInfo {
            max_watts: 60,
            ..Default::default()
        };
        let d = ChargingDiagnostic::evaluate(&port, Some(&cable), 10_000, 0).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::CableLimit);
        assert!(d.is_warning);
    }

    #[test]
    fn device_limit_wins_over_sink_limit() {
        // Contract itself is low (15W of 100W) — that's the dominant
        // story even if the request is lower still.
        let port = pd(vec![pdo(100_000, false), pdo(15_000, true)]);
        let d = ChargingDiagnostic::evaluate(&port, None, 5_000, 0).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::DeviceLimit);
    }

    fn pdo_with_current(power_mw: u32, current_ma: u32, active: bool) -> PowerDataObject {
        PowerDataObject {
            r#type: PdoType::FixedSupply,
            current_ma,
            power_mw,
            is_active: active,
            ..Default::default()
        }
    }

    #[test]
    fn cable_no_emarker_flagged_when_request_pinned_at_3a() {
        // 20V/5A active PDO, no cable e-marker visible, sink draws exactly
        // 3.0A — the signature of a non-e-marked cable (3A by spec).
        let port = pd(vec![pdo_with_current(100_000, 5_000, true)]);
        let d = ChargingDiagnostic::evaluate(&port, None, 60_000, 3_000).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::CableNoEMarker);
        assert!(d.is_warning);
        assert!(d.summary.contains("3A"));
        assert!(d.detail.contains("5.0A"));
    }

    #[test]
    fn cable_no_emarker_not_raised_when_emarker_rating_present() {
        // Same pinned-3A picture but the cable carries a (low) e-marker
        // rating — the existing CableLimit rule owns this case.
        use crate::pd::CableCurrent;
        let port = pd(vec![pdo_with_current(100_000, 5_000, true)]);
        let cable = CableInfo {
            current_rating: Some(CableCurrent::ThreeAmp),
            max_watts: 60,
            ..Default::default()
        };
        let d = ChargingDiagnostic::evaluate(&port, Some(&cable), 60_000, 3_000).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::CableLimit);
    }

    #[test]
    fn cable_no_emarker_not_raised_when_request_above_3a() {
        // 3.25A flowing proves the cable isn't 3A-limited — no hint.
        let port = pd(vec![pdo_with_current(100_000, 5_000, true)]);
        let d = ChargingDiagnostic::evaluate(&port, None, 65_000, 3_250).unwrap();
        assert_ne!(d.bottleneck, Bottleneck::CableNoEMarker);
    }

    #[test]
    fn cable_no_emarker_not_raised_when_pdo_offers_only_3a() {
        // A 3A contract fully consumed is Fine, not a cable hint.
        let port = pd(vec![pdo_with_current(60_000, 3_000, true)]);
        let d = ChargingDiagnostic::evaluate(&port, None, 60_000, 3_000).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::Fine);
    }

    #[test]
    fn device_limit_detail_carries_benign_hint() {
        // On the live laptop a 5V/3A contract of a 65W advertisement is
        // diagnosed DeviceLimit — it must not read as a cable accusation.
        let port = pd(vec![pdo(65_000, false), pdo(15_000, true)]);
        let d = ChargingDiagnostic::evaluate(&port, None, 0, 0).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::DeviceLimit);
        assert!(d.detail.contains("battery charge limit or thermal"));
    }

    // ---- evaluate_with_battery -------------------------------------------

    /// The golden 140 W EPR charger: 5/9/15 V at 3 A, 20/28 V at 5 A, no
    /// PDO active.
    fn charger_140w() -> PowerDeliveryPort {
        pd(vec![
            pdo_with_current(15_000, 3_000, false),
            pdo_with_current(27_000, 3_000, false),
            pdo_with_current(45_000, 3_000, false),
            pdo_with_current(100_000, 5_000, false),
            pdo_with_current(140_000, 5_000, false),
        ])
    }

    fn epr_cable() -> CableInfo {
        CableInfo {
            max_watts: 240,
            ..Default::default()
        }
    }

    fn battery(status: BatteryStatus, capacity: Option<u8>) -> BatteryState {
        BatteryState {
            name: "BAT0".into(),
            status,
            capacity_pct: capacity,
            ac_online: Some(true),
            ..Default::default()
        }
    }

    fn inputs<'a>(
        pd_port: &'a PowerDeliveryPort,
        cable: Option<&'a CableInfo>,
        battery: Option<&'a BatteryState>,
    ) -> ChargingInputs<'a> {
        ChargingInputs {
            pd_port: Some(pd_port),
            cable,
            battery,
            port_has_charger: true,
            ..Default::default()
        }
    }

    #[test]
    fn full_battery_on_a_charger_port_is_battery_full() {
        let port = charger_140w();
        let cable = epr_cable();
        let bat = battery(BatteryStatus::Full, Some(100));
        let d = ChargingDiagnostic::evaluate_with_battery(&inputs(&port, Some(&cable), Some(&bat)))
            .unwrap();
        assert_eq!(d.bottleneck, Bottleneck::BatteryFull);
        assert!(!d.is_warning);
        assert_eq!(d.summary, "Battery full");
        assert!(d.detail.contains("100%"), "{}", d.detail);
    }

    #[test]
    fn no_battery_gives_exactly_the_legacy_answer() {
        let port = charger_140w();
        let cable = epr_cable();
        for (requested_mw, requested_ma) in [(0, 0), (15_000, 750), (60_000, 3_000)] {
            let mut i = inputs(&port, Some(&cable), None);
            i.requested_mw = requested_mw;
            i.requested_ma = requested_ma;
            let new = ChargingDiagnostic::evaluate_with_battery(&i).unwrap();
            let old = ChargingDiagnostic::evaluate(&port, Some(&cable), requested_mw, requested_ma)
                .unwrap();
            assert_eq!(new.bottleneck, old.bottleneck);
            assert_eq!(new.summary, old.summary);
            assert_eq!(new.detail, old.detail);
            assert_eq!(new.is_warning, old.is_warning);
        }
    }
}
