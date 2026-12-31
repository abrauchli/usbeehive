//! Charging-bottleneck diagnostic: [`ChargingDiagnostic::evaluate`] is the frozen Devices5
//! classifier; [`ChargingDiagnostic::evaluate_with_battery`] adds ordered battery rules for the CLI
//! and Devices6.
//! UCSI figures are the negotiated contract and request, never metered: the text says "offers",
//! "negotiated" and "requests".

use serde::Serialize;

use crate::battery::{BatteryState, BatteryStatus, ChargeBehaviour, ChargeType};
use crate::cable::CableInfo;
use crate::power::{watts_label, PowerDeliveryPort};

/// Categorical reason a USB-C port may not be charging at full speed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Bottleneck {
    /// No charger detected (or no source PDOs).
    NoCharger,
    /// Charger is offering less than expected.
    ChargerLimit,
    /// Cable e-marker advertises lower wattage than the charger offers.
    CableLimit,
    /// Contract pinned at 3A below a larger PDO with no e-marker visible: such cables are limited
    /// to 3A by spec.
    CableNoEMarker,
    /// The negotiated contract is well below what the charger offers.
    DeviceLimit,
    /// Healthy contract but the sink requests much less: a charge limit or thermal policy, not
    /// cable or charger.
    SinkLimit,
    /// Charging is at the charger's maximum.
    Fine,
    /// Full battery kept topped up; battery-aware only.
    BatteryFull,
    /// At or above a charge end threshold below 100 % and not charging; battery-aware only.
    ChargeLimitReached,
    /// Not charging below the end threshold, at or above the start threshold (without one, within
    /// [`AT_LIMIT_TOLERANCE_PCT`] points); battery-aware only.
    ChargePaused,
    /// Long Life charge type without a numeric threshold: likely a firmware battery-saver (hedged);
    /// battery-aware only.
    FirmwareChargeLimit,
    /// The charge behaviour inhibits or reverses charging; battery-aware only.
    ChargingOnHold,
    /// Not charging on a charger with no limit or hold to explain it (hedged); battery-aware only.
    NotCharging,
    /// Charger connected but running on battery; held back while `on_battery_pending`.
    /// Battery-aware only.
    OnBatteryWithCharger,
}

/// Points below the end threshold still read as "charging paused" without a usable start threshold.
pub const AT_LIMIT_TOLERANCE_PCT: u8 = 5;

/// Inputs of [`ChargingDiagnostic::evaluate_with_battery`]; `#[non_exhaustive]`, so start from
/// `default()` and set fields.
#[derive(Debug, Default, Clone, Copy)]
#[non_exhaustive]
pub struct ChargingInputs<'a> {
    /// The port's USB PD view; without one only the battery rules can answer.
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
    /// This port itself has a charger (charging status, role not `source`); battery rules apply
    /// only then.
    pub port_has_charger: bool,
    /// The on-battery hold has not elapsed yet; one-shot callers leave it `false`.
    pub on_battery_pending: bool,
    /// A `Mains` supply exists and none is online although this port's UCSI supply is; a discharge
    /// then warns ahead of any limit or pause.
    pub mains_offline: bool,
}

type ChargingRule =
    fn(&ChargingInputs<'_>, Option<&ChargingDiagnostic>) -> Option<ChargingDiagnostic>;

/// In precedence order (spec 7.2): the first `Some` decides, else the base classification stands.
const CHARGING_RULES: &[ChargingRule] = &[
    cable_warning_wins,
    on_battery_with_charger,
    battery_explains,
    not_charging,
];

/// An end threshold below 100 % is a limit; many drivers (thinkpad_acpi, asus-wmi, huawei-wmi)
/// publish 100 when none is set.
fn end_limit(battery: &BatteryState) -> Option<u8> {
    battery.charge_end_threshold_pct.filter(|end| *end < 100)
}

/// A start threshold of 0 (thinkpad_acpi's firmware default) or not below the end threshold is
/// unusable.
pub(crate) fn usable_start_threshold(battery: &BatteryState) -> Option<u8> {
    let end = end_limit(battery)?;
    battery
        .charge_start_threshold_pct
        .filter(|start| *start > 0 && *start < end)
}

fn at_limit(battery: &BatteryState) -> bool {
    match (battery.capacity_pct, end_limit(battery)) {
        (Some(capacity), Some(end)) => capacity >= end,
        _ => false,
    }
}

/// Discharging never reaches below [`AT_LIMIT_TOLERANCE_PCT`] points under the limit: firmware that
/// paused runs from AC and reads `Not charging`.
fn in_hold_band(battery: &BatteryState) -> bool {
    let (Some(capacity), Some(end)) = (battery.capacity_pct, end_limit(battery)) else {
        return false;
    };
    let hedged = end.saturating_sub(AT_LIMIT_TOLERANCE_PCT);
    let start = usable_start_threshold(battery);
    let low = match battery.status {
        BatteryStatus::NotCharging => start.unwrap_or(hedged),
        _ => start.map_or(hedged, |start| start.max(hedged)),
    };
    capacity < end && capacity >= low
}

/// Without AC power neither the limit nor the hold band explains a discharge.
fn on_battery_without_ac(battery: &BatteryState, inputs: &ChargingInputs<'_>) -> bool {
    battery.status == BatteryStatus::Discharging && inputs.mains_offline
}

fn holds_charge(battery: &BatteryState) -> bool {
    battery
        .charge_behaviour
        .is_some_and(ChargeBehaviour::holds_charge)
}

/// `Unknown` is never a fault and `Charging` needs no explanation.
fn battery_on_charger<'a>(inputs: &ChargingInputs<'a>) -> Option<&'a BatteryState> {
    let battery = inputs.battery?;
    let explainable = !matches!(
        battery.status,
        BatteryStatus::Unknown | BatteryStatus::Charging
    );
    (inputs.port_has_charger && explainable).then_some(battery)
}

/// A cable warning wins over every battery code.
fn cable_warning_wins(
    _inputs: &ChargingInputs<'_>,
    base: Option<&ChargingDiagnostic>,
) -> Option<ChargingDiagnostic> {
    base.filter(|d| {
        matches!(
            d.bottleneck,
            Bottleneck::CableLimit | Bottleneck::CableNoEMarker
        )
    })
    .cloned()
}

/// A reached limit or hold band explains a discharge only while on AC; a hold setting and the
/// pending hold always do.
fn on_battery_with_charger(
    inputs: &ChargingInputs<'_>,
    _base: Option<&ChargingDiagnostic>,
) -> Option<ChargingDiagnostic> {
    let battery = battery_on_charger(inputs)?;
    let limit_explains =
        !on_battery_without_ac(battery, inputs) && (at_limit(battery) || in_hold_band(battery));
    if battery.status != BatteryStatus::Discharging
        || holds_charge(battery)
        || limit_explains
        || inputs.on_battery_pending
    {
        return None;
    }
    let charger_max_mw = inputs.pd_port.map_or(0, |p| p.max_source_power_mw);
    let capacity = battery
        .capacity_pct
        .map_or(String::new(), |pct| format!(" at {pct}%"));
    let charger = if charger_max_mw > 0 {
        format!("the charger offers {}", watts_label(charger_max_mw))
    } else {
        "a charger is connected".to_string()
    };
    Some(ChargingDiagnostic {
        bottleneck: Bottleneck::OnBatteryWithCharger,
        summary: "Charger connected but running on battery".into(),
        detail: format!("The battery is discharging{capacity} while {charger}"),
        is_warning: true,
    })
}

/// Order: hold setting, reached limit, paused band, full, Long Life without threshold. Without AC,
/// a discharge never reads limit or paused.
fn battery_explains(
    inputs: &ChargingInputs<'_>,
    _base: Option<&ChargingDiagnostic>,
) -> Option<ChargingDiagnostic> {
    let battery = battery_on_charger(inputs)?;
    if let Some(behaviour) = battery.charge_behaviour.filter(|b| b.holds_charge()) {
        return Some(charging_on_hold(behaviour));
    }
    let without_ac = on_battery_without_ac(battery, inputs);
    match battery.status {
        BatteryStatus::Discharging | BatteryStatus::NotCharging
            if !without_ac && at_limit(battery) =>
        {
            Some(charge_limit_reached(battery))
        }
        BatteryStatus::Discharging | BatteryStatus::NotCharging
            if !without_ac && in_hold_band(battery) =>
        {
            Some(charge_paused(battery))
        }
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
        BatteryStatus::NotCharging
            if battery.charge_end_threshold_pct.is_none()
                && battery.charge_type == Some(ChargeType::LongLife) =>
        {
            let at = battery
                .capacity_pct
                .map_or(String::new(), |pct| format!(" at {pct}%"));
            Some(ChargingDiagnostic {
                bottleneck: Bottleneck::FirmwareChargeLimit,
                summary: "Likely a battery-saver limit set by firmware".into(),
                detail: format!(
                    "The battery is not charging{at} and reports the Long Life charge type; \
                     that usually means firmware caps the charge"
                ),
                is_warning: false,
            })
        }
        _ => None,
    }
}

fn charge_limit_reached(battery: &BatteryState) -> ChargingDiagnostic {
    let capacity = battery.capacity_pct.unwrap_or_default();
    let end = battery.charge_end_threshold_pct.unwrap_or_default();
    ChargingDiagnostic {
        bottleneck: Bottleneck::ChargeLimitReached,
        summary: "Charge limit reached".into(),
        detail: format!(
            "The battery is at {capacity}% with a charge limit of {end}%; charging pauses at the limit"
        ),
        is_warning: false,
    }
}

fn charge_paused(battery: &BatteryState) -> ChargingDiagnostic {
    let capacity = battery.capacity_pct.unwrap_or_default();
    let end = battery.charge_end_threshold_pct.unwrap_or_default();
    let detail = match usable_start_threshold(battery) {
        Some(start) => format!(
            "The battery is at {capacity}%; charging resumes below {start}% and stops at {end}%"
        ),
        None => format!(
            "The battery is at {capacity}%, just under its {end}% limit; \
             charging usually resumes a few points lower"
        ),
    };
    ChargingDiagnostic {
        bottleneck: Bottleneck::ChargePaused,
        summary: "Charging paused".into(),
        detail,
        is_warning: false,
    }
}

fn charging_on_hold(behaviour: ChargeBehaviour) -> ChargingDiagnostic {
    let setting = match behaviour {
        ChargeBehaviour::InhibitCharge => "inhibit charge",
        ChargeBehaviour::InhibitChargeAwake => "inhibit charge while awake",
        ChargeBehaviour::ForceDischarge => "force discharge",
        ChargeBehaviour::Auto | ChargeBehaviour::Unknown => "a setting that holds charge",
    };
    ChargingDiagnostic {
        bottleneck: Bottleneck::ChargingOnHold,
        summary: "Charging on hold".into(),
        detail: format!(
            "The battery charge behavior is set to {setting}, so the battery does not charge"
        ),
        is_warning: false,
    }
}

fn not_charging(
    inputs: &ChargingInputs<'_>,
    _base: Option<&ChargingDiagnostic>,
) -> Option<ChargingDiagnostic> {
    let battery = battery_on_charger(inputs)?;
    if battery.status != BatteryStatus::NotCharging {
        return None;
    }
    let at = battery
        .capacity_pct
        .map_or(String::new(), |pct| format!(" at {pct}%"));
    Some(ChargingDiagnostic {
        bottleneck: Bottleneck::NotCharging,
        summary: "Not charging".into(),
        detail: format!(
            "The battery is not charging{at} and no charge limit or hold setting explains it; \
             usually firmware or thermal policy"
        ),
        is_warning: false,
    })
}

#[derive(Debug, Clone, Copy)]
struct Classification {
    bottleneck: Bottleneck,
    cable_max_w: u32,
    charger_max_mw: u32,
    active_mw: u32,
    active_ma: u32,
    requested_mw: u32,
}

/// Compares whole watts, so `charging_diag` and `charging` always name the same bottleneck.
fn classify(
    pd_port: &PowerDeliveryPort,
    cable: Option<&CableInfo>,
    requested_mw: u32,
    requested_ma: u32,
) -> Option<Classification> {
    if pd_port.source_capabilities.is_empty() {
        return None;
    }
    let charger_max_w = pd_port.max_source_power_mw / 1000;
    if charger_max_w == 0 {
        return None;
    }

    let active_pdo = pd_port.source_capabilities.iter().find(|p| p.is_active);
    let active_mw = active_pdo
        .map(|p| p.power_mw)
        .filter(|mw| *mw >= 1000)
        .unwrap_or(pd_port.max_source_power_mw);
    let active_w = active_mw / 1000;
    let active_ma = active_pdo.map(|p| p.current_ma).unwrap_or(0);

    let cable_max_w = cable.map(|c| c.max_watts).unwrap_or(0);
    let requested_w = requested_mw / 1000;

    let bottleneck = if cable_max_w > 0 && cable_max_w < charger_max_w {
        Bottleneck::CableLimit
    } else if cable.and_then(|c| c.current_rating).is_none()
        && active_ma > 3_100
        && (2_900..=3_100).contains(&requested_ma)
    {
        // Say "not visible", never "missing": some UCSI firmwares omit cable nodes. After
        // `CableLimit` this is safe, as `max_watts > 0` implies a rating.
        Bottleneck::CableNoEMarker
    } else if active_w > 0 && (active_w as f64) < (charger_max_w as f64) * 0.8 {
        Bottleneck::DeviceLimit
    } else if requested_w > 0 && (requested_w as f64) < (active_w as f64) * 0.8 {
        Bottleneck::SinkLimit
    } else {
        Bottleneck::Fine
    };
    Some(Classification {
        bottleneck,
        cable_max_w,
        charger_max_mw: pd_port.max_source_power_mw,
        active_mw,
        active_ma,
        requested_mw,
    })
}

/// The frozen Devices5 text, byte for byte (whole watts): never reword it.
fn legacy_text(c: &Classification) -> ChargingDiagnostic {
    let Classification {
        bottleneck,
        cable_max_w,
        charger_max_mw,
        active_mw,
        active_ma,
        requested_mw,
    } = *c;
    let [charger_max_w, active_w, requested_w] =
        [charger_max_mw, active_mw, requested_mw].map(|mw| mw / 1000);
    let (summary, detail) = match bottleneck {
        Bottleneck::CableLimit => (
            "Cable is limiting charging speed".to_string(),
            format!("Cable rated for {cable_max_w}W, but charger can deliver {charger_max_w}W"),
        ),
        Bottleneck::CableNoEMarker => (
            "Cable may be limiting current to 3A".to_string(),
            format!(
                "Contract offers {:.1}A but the device draws 3.0A and no cable e-marker \
                 is visible — cables without an e-marker are limited to 3A",
                active_ma as f64 / 1000.0
            ),
        ),
        Bottleneck::DeviceLimit => (
            format!("Contract limited to {active_w}W"),
            format!(
                "Negotiated {active_w}W of the {charger_max_w}W the charger offers — \
                 often the device's own policy (battery charge limit or thermal)"
            ),
        ),
        Bottleneck::SinkLimit => (
            format!("Device is limiting its draw to {requested_w}W"),
            format!(
                "Contract allows {active_w}W; the device requests up to {requested_w}W — \
                 often a battery charge limit or thermal policy"
            ),
        ),
        _ => (format!("Charging at up to {active_w}W"), String::new()),
    };
    ChargingDiagnostic {
        bottleneck,
        summary,
        detail,
        is_warning: is_cable_warning(bottleneck),
    }
}

/// CLI and Devices6 wording: "offers" and "requests", no charge-limit hedge, exact watts.
fn text(c: &Classification) -> ChargingDiagnostic {
    let Classification {
        bottleneck,
        cable_max_w,
        charger_max_mw,
        active_mw,
        active_ma,
        requested_mw,
    } = *c;
    let [charger_max, active, requested] =
        [charger_max_mw, active_mw, requested_mw].map(watts_label);
    let (summary, detail) = match bottleneck {
        Bottleneck::CableLimit => (
            "Cable is limiting charging speed".to_string(),
            format!("Cable rated for {cable_max_w}W; the charger offers {charger_max}"),
        ),
        Bottleneck::CableNoEMarker => (
            "Cable may be limiting current to 3A".to_string(),
            format!(
                "Contract offers {:.1}A but the device requests 3.0A and no cable e-marker \
                 is visible — cables without an e-marker are limited to 3A",
                active_ma as f64 / 1000.0
            ),
        ),
        Bottleneck::DeviceLimit => (
            format!("Contract limited to {active}"),
            format!(
                "Negotiated {active} of the {charger_max} the charger offers; \
                 the device sets its own draw"
            ),
        ),
        Bottleneck::SinkLimit => (
            format!("Device is limiting its draw to {requested}"),
            format!(
                "Contract allows {active}; the device requests up to {requested} \
                 and sets its own draw"
            ),
        ),
        _ => (format!("Charging at up to {active}"), String::new()),
    };
    ChargingDiagnostic {
        bottleneck,
        summary,
        detail,
        is_warning: is_cable_warning(bottleneck),
    }
}

fn is_cable_warning(bottleneck: Bottleneck) -> bool {
    matches!(
        bottleneck,
        Bottleneck::CableLimit | Bottleneck::CableNoEMarker
    )
}

/// Result of [`ChargingDiagnostic::evaluate`] and
/// [`ChargingDiagnostic::evaluate_with_battery`].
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
    /// The frozen Devices5 diagnostic; `requested_mw` and `requested_ma` are the RDO request from
    /// UCSI (0 = unknown), not a measured flow. `None` without source capabilities.
    pub fn evaluate(
        pd_port: &PowerDeliveryPort,
        cable: Option<&CableInfo>,
        requested_mw: u32,
        requested_ma: u32,
    ) -> Option<ChargingDiagnostic> {
        classify(pd_port, cable, requested_mw, requested_ma).map(|c| legacy_text(&c))
    }

    /// Battery-aware sibling of [`Self::evaluate`] for the CLI and Devices6: the same base
    /// classification, replaced by the first battery rule that answers.
    pub fn evaluate_with_battery(inputs: &ChargingInputs<'_>) -> Option<ChargingDiagnostic> {
        let base = inputs
            .pd_port
            .and_then(|pd| classify(pd, inputs.cable, inputs.requested_mw, inputs.requested_ma))
            .map(|c| text(&c));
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
        // A benign sink-side limit (e.g. an 80 % charge limit) must not warn.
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
        // A bad cable wins even when the sink also requests little.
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
        // A low contract dominates a lower request.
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
        // Sink draws exactly 3.0A on a 5A PDO with no e-marker: the non-e-marked signature.
        let port = pd(vec![pdo_with_current(100_000, 5_000, true)]);
        let d = ChargingDiagnostic::evaluate(&port, None, 60_000, 3_000).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::CableNoEMarker);
        assert!(d.is_warning);
        assert!(d.summary.contains("3A"));
        assert!(d.detail.contains("5.0A"));
    }

    #[test]
    fn cable_no_emarker_not_raised_when_emarker_rating_present() {
        // With a low e-marker rating the CableLimit rule owns this case.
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
        // A 5V/3A contract of a 65W charger is DeviceLimit, not a cable accusation.
        let port = pd(vec![pdo(65_000, false), pdo(15_000, true)]);
        let d = ChargingDiagnostic::evaluate(&port, None, 0, 0).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::DeviceLimit);
        assert!(d.detail.contains("battery charge limit or thermal"));
    }

    /// 140 W EPR charger: 5/9/15 V at 3 A, 20/28 V at 5 A, no PDO active.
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
    fn no_battery_gives_the_legacy_classification() {
        // Without a battery only the detail is reworded.
        let charger = charger_140w();
        let spr = CableInfo {
            max_watts: 100,
            ..Default::default()
        };
        let low = pd(vec![
            pdo_with_current(100_000, 5_000, false),
            pdo_with_current(15_000, 3_000, true),
        ]);
        let five_amp = pd(vec![pdo_with_current(100_000, 5_000, true)]);
        let cases: [(&PowerDeliveryPort, Option<&CableInfo>, u32, u32); 5] = [
            (&charger, Some(&spr), 0, 0),
            (&five_amp, None, 60_000, 3_000),
            (&low, None, 0, 0),
            (&five_amp, None, 15_000, 750),
            (&charger, None, 0, 0),
        ];
        for (port, cable, requested_mw, requested_ma) in cases {
            let mut i = inputs(port, cable, None);
            i.requested_mw = requested_mw;
            i.requested_ma = requested_ma;
            let new = ChargingDiagnostic::evaluate_with_battery(&i).unwrap();
            let old =
                ChargingDiagnostic::evaluate(port, cable, requested_mw, requested_ma).unwrap();
            assert_eq!(new.bottleneck, old.bottleneck);
            assert_eq!(new.summary, old.summary);
            assert_eq!(new.is_warning, old.is_warning);
            if old.bottleneck == Bottleneck::Fine {
                assert_eq!(new.detail, old.detail);
            }
        }
    }

    /// A battery on AC with the given status, capacity and end threshold.
    fn bat(status: BatteryStatus, capacity: u8, end: Option<u8>) -> BatteryState {
        BatteryState {
            charge_end_threshold_pct: end,
            ..battery(status, Some(capacity))
        }
    }

    /// `evaluate_with_battery` on the 140 W charger (no cable read, nothing
    /// requested) with `port_has_charger` true.
    fn with_battery(b: &BatteryState) -> ChargingDiagnostic {
        let port = charger_140w();
        ChargingDiagnostic::evaluate_with_battery(&inputs(&port, None, Some(b))).unwrap()
    }

    /// With `mains_offline` and `on_battery_pending` set.
    fn with_mains(b: &BatteryState, mains_offline: bool, pending: bool) -> Option<Bottleneck> {
        let port = charger_140w();
        let mut i = inputs(&port, None, Some(b));
        i.mains_offline = mains_offline;
        i.on_battery_pending = pending;
        ChargingDiagnostic::evaluate_with_battery(&i).map(|d| d.bottleneck)
    }

    /// A battery with 75-80 % thresholds (Lenovo).
    fn lenovo_bat(status: BatteryStatus, capacity: u8) -> BatteryState {
        BatteryState {
            charge_start_threshold_pct: Some(75),
            ..bat(status, capacity, Some(80))
        }
    }

    #[test]
    fn discharging_without_ac_is_on_battery_ahead_of_limit_and_paused() {
        for capacity in [81, 78] {
            let b = lenovo_bat(BatteryStatus::Discharging, capacity);
            assert_eq!(
                with_mains(&b, true, false),
                Some(Bottleneck::OnBatteryWithCharger),
                "{capacity}%"
            );
            let port = charger_140w();
            let mut i = inputs(&port, None, Some(&b));
            i.mains_offline = true;
            assert!(
                ChargingDiagnostic::evaluate_with_battery(&i)
                    .unwrap()
                    .is_warning
            );
        }
    }

    #[test]
    fn discharging_on_ac_keeps_limit_and_paused() {
        // On AC (or with no Mains fact) the limit and the hold band explain a discharge.
        assert_eq!(
            with_mains(&lenovo_bat(BatteryStatus::Discharging, 81), false, false),
            Some(Bottleneck::ChargeLimitReached)
        );
        assert_eq!(
            with_mains(&lenovo_bat(BatteryStatus::Discharging, 78), false, false),
            Some(Bottleneck::ChargePaused)
        );
    }

    #[test]
    fn not_charging_without_ac_is_still_the_limit() {
        assert_eq!(
            with_mains(&lenovo_bat(BatteryStatus::NotCharging, 81), true, false),
            Some(Bottleneck::ChargeLimitReached)
        );
    }

    #[test]
    fn a_pending_hold_without_ac_reads_neither_limit_nor_on_battery() {
        let got = with_mains(&lenovo_bat(BatteryStatus::Discharging, 81), true, true);
        assert_ne!(got, Some(Bottleneck::ChargeLimitReached));
        assert_ne!(got, Some(Bottleneck::OnBatteryWithCharger));
    }

    #[test]
    fn a_holding_charge_behaviour_without_ac_keeps_its_hold_verdict() {
        let b = BatteryState {
            charge_behaviour: Some(ChargeBehaviour::InhibitCharge),
            ..lenovo_bat(BatteryStatus::Discharging, 81)
        };
        assert_eq!(
            with_mains(&b, true, false),
            Some(Bottleneck::ChargingOnHold)
        );
    }

    #[test]
    fn not_charging_at_the_threshold_is_charge_limit_reached() {
        let d = with_battery(&bat(BatteryStatus::NotCharging, 80, Some(80)));
        assert_eq!(d.bottleneck, Bottleneck::ChargeLimitReached);
        assert_eq!(d.summary, "Charge limit reached");
        assert!(d.detail.contains("80%"), "{}", d.detail);
        assert!(!d.is_warning);
    }

    #[test]
    fn five_points_below_the_threshold_without_a_start_is_charge_paused() {
        // Without a start threshold the band is hedged.
        let d = with_battery(&bat(BatteryStatus::NotCharging, 75, Some(80)));
        assert_eq!(d.bottleneck, Bottleneck::ChargePaused);
        let d = with_battery(&bat(BatteryStatus::NotCharging, 74, Some(80)));
        assert_eq!(d.bottleneck, Bottleneck::NotCharging);
        assert!(!d.is_warning);
    }

    fn bat_band(status: BatteryStatus, capacity: u8, start: u8, end: u8) -> BatteryState {
        BatteryState {
            charge_start_threshold_pct: Some(start),
            ..bat(status, capacity, Some(end))
        }
    }

    #[test]
    fn at_the_end_threshold_with_a_start_is_still_charge_limit_reached() {
        let d = with_battery(&bat_band(BatteryStatus::NotCharging, 80, 75, 80));
        assert_eq!(d.bottleneck, Bottleneck::ChargeLimitReached);
        assert_eq!(d.summary, "Charge limit reached");
    }

    #[test]
    fn between_start_and_end_not_charging_is_charge_paused() {
        // ThinkPad case: 78 % with a 75 % start and an 80 % end.
        let d = with_battery(&bat_band(BatteryStatus::NotCharging, 78, 75, 80));
        assert_eq!(d.bottleneck, Bottleneck::ChargePaused);
        assert_eq!(d.summary, "Charging paused");
        assert_eq!(
            d.detail,
            "The battery is at 78%; charging resumes below 75% and stops at 80%"
        );
        assert!(!d.is_warning);
        // At the start threshold itself the band still holds.
        let d = with_battery(&bat_band(BatteryStatus::NotCharging, 75, 75, 80));
        assert_eq!(d.bottleneck, Bottleneck::ChargePaused);
    }

    #[test]
    fn between_start_and_end_discharging_is_charge_paused_not_on_battery() {
        let d = with_battery(&bat_band(BatteryStatus::Discharging, 78, 75, 80));
        assert_eq!(d.bottleneck, Bottleneck::ChargePaused);
        assert!(!d.is_warning);
    }

    #[test]
    fn below_the_start_threshold_the_band_does_not_apply() {
        let d = with_battery(&bat_band(BatteryStatus::NotCharging, 74, 75, 80));
        assert_eq!(d.bottleneck, Bottleneck::NotCharging);
        let d = with_battery(&bat_band(BatteryStatus::Discharging, 74, 75, 80));
        assert_eq!(d.bottleneck, Bottleneck::OnBatteryWithCharger);
        // A low start threshold widens the band past the five points.
        let d = with_battery(&bat_band(BatteryStatus::NotCharging, 60, 50, 80));
        assert_eq!(d.bottleneck, Bottleneck::ChargePaused);
    }

    #[test]
    fn a_wide_band_does_not_hide_discharging_on_a_charger() {
        // A wide 40/80 band covers only a paused charge: discharging at 60 % is on battery.
        let d = with_battery(&bat_band(BatteryStatus::Discharging, 60, 40, 80));
        assert_eq!(d.bottleneck, Bottleneck::OnBatteryWithCharger);
        assert!(d.is_warning);
        let d = with_battery(&bat_band(BatteryStatus::NotCharging, 60, 40, 80));
        assert_eq!(d.bottleneck, Bottleneck::ChargePaused);
        // Right under the limit the hedged band still holds.
        let d = with_battery(&bat_band(BatteryStatus::Discharging, 76, 40, 80));
        assert_eq!(d.bottleneck, Bottleneck::ChargePaused);
        // A start threshold inside the five points narrows the discharging
        // band: below it, firmware would already charge again.
        let d = with_battery(&bat_band(BatteryStatus::Discharging, 77, 78, 80));
        assert_eq!(d.bottleneck, Bottleneck::OnBatteryWithCharger);
        let d = with_battery(&bat_band(BatteryStatus::Discharging, 78, 78, 80));
        assert_eq!(d.bottleneck, Bottleneck::ChargePaused);
    }

    #[test]
    fn without_a_start_threshold_the_band_is_hedged() {
        for status in [BatteryStatus::Discharging, BatteryStatus::NotCharging] {
            let d = with_battery(&bat(status, 79, Some(80)));
            assert_eq!(d.bottleneck, Bottleneck::ChargePaused, "{status:?}");
            assert_eq!(d.summary, "Charging paused");
            assert_eq!(
                d.detail,
                "The battery is at 79%, just under its 80% limit; \
                 charging usually resumes a few points lower"
            );
        }
        // Outside the five points the on-battery warning stands.
        let d = with_battery(&bat(BatteryStatus::Discharging, 70, Some(80)));
        assert_eq!(d.bottleneck, Bottleneck::OnBatteryWithCharger);
    }

    #[test]
    fn a_start_threshold_at_or_above_the_end_or_zero_is_ignored() {
        // An unusable start threshold falls back to the hedged five points.
        for start in [80, 90, 0] {
            let d = with_battery(&bat_band(BatteryStatus::NotCharging, 77, start, 80));
            assert_eq!(d.bottleneck, Bottleneck::ChargePaused, "{start}");
            assert!(d.detail.contains("usually"), "{start}: {}", d.detail);
            let d = with_battery(&bat_band(BatteryStatus::Discharging, 70, start, 80));
            assert_eq!(d.bottleneck, Bottleneck::OnBatteryWithCharger, "{start}");
        }
        // End 100 is no limit, whatever the start threshold.
        let d = with_battery(&bat_band(BatteryStatus::Discharging, 97, 95, 100));
        assert_eq!(d.bottleneck, Bottleneck::OnBatteryWithCharger);
        let d = with_battery(&bat_band(BatteryStatus::NotCharging, 97, 95, 100));
        assert_eq!(d.bottleneck, Bottleneck::NotCharging);
    }

    #[test]
    fn a_100_percent_end_threshold_is_no_limit() {
        // Many drivers publish 100 with no limit set, so 97 % discharging is on battery.
        let d = with_battery(&bat(BatteryStatus::Discharging, 97, Some(100)));
        assert_eq!(d.bottleneck, Bottleneck::OnBatteryWithCharger);
        assert!(d.is_warning);
        // Not charging there is unexplained, not "at the limit".
        let d = with_battery(&bat(BatteryStatus::NotCharging, 97, Some(100)));
        assert_eq!(d.bottleneck, Bottleneck::NotCharging);
        // A real limit just below 100 still counts.
        let d = with_battery(&bat(BatteryStatus::NotCharging, 99, Some(99)));
        assert_eq!(d.bottleneck, Bottleneck::ChargeLimitReached);
        let d = with_battery(&bat(BatteryStatus::NotCharging, 95, Some(99)));
        assert_eq!(d.bottleneck, Bottleneck::ChargePaused);
    }

    #[test]
    fn discharging_just_under_the_limit_is_charge_paused() {
        // Some firmware discharges on AC while at the limit.
        let d = with_battery(&bat(BatteryStatus::Discharging, 79, Some(80)));
        assert_eq!(d.bottleneck, Bottleneck::ChargePaused);
        assert!(!d.is_warning);
        let d = with_battery(&bat(BatteryStatus::Discharging, 80, Some(80)));
        assert_eq!(d.bottleneck, Bottleneck::ChargeLimitReached);
        assert!(!d.is_warning);
    }

    #[test]
    fn long_life_without_threshold_is_firmware_charge_limit() {
        let mut b = bat(BatteryStatus::NotCharging, 79, None);
        b.charge_type = Some(ChargeType::LongLife);
        let d = with_battery(&b);
        assert_eq!(d.bottleneck, Bottleneck::FirmwareChargeLimit);
        assert!(d.summary.starts_with("Likely"), "{}", d.summary);
        assert!(d.detail.contains("usually"), "{}", d.detail);
        // A numeric threshold is the stronger fact: not the firmware code.
        b.charge_end_threshold_pct = Some(100);
        assert_eq!(with_battery(&b).bottleneck, Bottleneck::NotCharging);
    }

    #[test]
    fn holding_behaviours_are_charging_on_hold() {
        let mut b = bat(BatteryStatus::NotCharging, 55, None);
        b.charge_behaviour = Some(ChargeBehaviour::InhibitCharge);
        let d = with_battery(&b);
        assert_eq!(d.bottleneck, Bottleneck::ChargingOnHold);
        assert!(d.detail.contains("inhibit charge"), "{}", d.detail);

        let mut b = bat(BatteryStatus::Discharging, 60, None);
        b.charge_behaviour = Some(ChargeBehaviour::ForceDischarge);
        let d = with_battery(&b);
        assert_eq!(d.bottleneck, Bottleneck::ChargingOnHold);
        assert!(d.detail.contains("force discharge"), "{}", d.detail);
        assert!(!d.is_warning);

        // A hold wins over a reached limit and over a full battery.
        let mut b = bat(BatteryStatus::Full, 100, Some(80));
        b.charge_behaviour = Some(ChargeBehaviour::InhibitChargeAwake);
        let d = with_battery(&b);
        assert_eq!(d.bottleneck, Bottleneck::ChargingOnHold);
        assert!(d.detail.contains("while awake"), "{}", d.detail);
    }

    #[test]
    fn discharging_on_a_charger_is_on_battery_with_charger() {
        let b = bat(BatteryStatus::Discharging, 60, None);
        let d = with_battery(&b);
        assert_eq!(d.bottleneck, Bottleneck::OnBatteryWithCharger);
        assert!(d.is_warning);
        assert_eq!(d.summary, "Charger connected but running on battery");
        assert!(d.detail.contains("60%"), "{}", d.detail);
        assert!(d.detail.contains("140W"), "{}", d.detail);

        // While the hold is pending the base code stands.
        let port = charger_140w();
        let mut i = inputs(&port, None, Some(&b));
        i.on_battery_pending = true;
        let d = ChargingDiagnostic::evaluate_with_battery(&i).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::Fine);
    }

    #[test]
    fn unknown_and_charging_add_no_battery_code() {
        for status in [BatteryStatus::Unknown, BatteryStatus::Charging] {
            let d = with_battery(&bat(status, 80, Some(80)));
            assert_eq!(d.bottleneck, Bottleneck::Fine, "{status:?}");
            assert_eq!(d.summary, "Charging at up to 140W");
        }
    }

    #[test]
    fn port_without_a_charger_keeps_the_base() {
        let port = charger_140w();
        let b = bat(BatteryStatus::Full, 100, None);
        let mut i = inputs(&port, None, Some(&b));
        i.port_has_charger = false;
        assert_eq!(
            ChargingDiagnostic::evaluate_with_battery(&i)
                .unwrap()
                .bottleneck,
            Bottleneck::Fine
        );
        // Without a PD port there is no base at all.
        i.pd_port = None;
        assert!(ChargingDiagnostic::evaluate_with_battery(&i).is_none());
        // A UCSI-only charger port (no PD port) still gets the battery code.
        i.port_has_charger = true;
        assert_eq!(
            ChargingDiagnostic::evaluate_with_battery(&i)
                .unwrap()
                .bottleneck,
            Bottleneck::BatteryFull
        );
    }

    #[test]
    fn cable_warnings_win_over_battery_codes() {
        let port = charger_140w();
        let spr = CableInfo {
            max_watts: 100,
            ..Default::default()
        };
        for b in [
            bat(BatteryStatus::Full, 100, None),
            bat(BatteryStatus::Discharging, 60, None),
            bat(BatteryStatus::NotCharging, 80, Some(80)),
        ] {
            let d = ChargingDiagnostic::evaluate_with_battery(&inputs(&port, Some(&spr), Some(&b)))
                .unwrap();
            assert_eq!(d.bottleneck, Bottleneck::CableLimit, "{:?}", b.status);
            assert!(d.is_warning);
        }
        // The no-e-marker hint too.
        let five_amp = pd(vec![pdo_with_current(100_000, 5_000, true)]);
        let b = bat(BatteryStatus::NotCharging, 80, Some(80));
        let mut i = inputs(&five_amp, None, Some(&b));
        i.requested_mw = 60_000;
        i.requested_ma = 3_000;
        assert_eq!(
            ChargingDiagnostic::evaluate_with_battery(&i)
                .unwrap()
                .bottleneck,
            Bottleneck::CableNoEMarker
        );
    }

    #[test]
    fn battery_codes_replace_device_and_sink_limit() {
        let low = pd(vec![
            pdo_with_current(100_000, 5_000, false),
            pdo_with_current(15_000, 3_000, true),
        ]);
        let b = bat(BatteryStatus::NotCharging, 80, Some(80));
        let d = ChargingDiagnostic::evaluate_with_battery(&inputs(&low, None, Some(&b))).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::ChargeLimitReached);

        let healthy = pd(vec![pdo_with_current(65_000, 3_250, true)]);
        let mut i = inputs(&healthy, None, Some(&b));
        i.requested_mw = 15_000;
        assert_eq!(
            ChargingDiagnostic::evaluate_with_battery(&i)
                .unwrap()
                .bottleneck,
            Bottleneck::ChargeLimitReached
        );
    }

    #[test]
    fn new_base_text_says_offers_without_the_hedge() {
        let charger = charger_140w();
        let spr = CableInfo {
            max_watts: 100,
            ..Default::default()
        };
        let d =
            ChargingDiagnostic::evaluate_with_battery(&inputs(&charger, Some(&spr), None)).unwrap();
        assert_eq!(d.detail, "Cable rated for 100W; the charger offers 140W");

        let low = pd(vec![
            pdo_with_current(100_000, 5_000, false),
            pdo_with_current(15_000, 3_000, true),
        ]);
        let d = ChargingDiagnostic::evaluate_with_battery(&inputs(&low, None, None)).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::DeviceLimit);
        assert!(d.detail.contains("sets its own draw"), "{}", d.detail);
        assert!(!d.detail.contains("battery charge limit"), "{}", d.detail);

        let healthy = pd(vec![pdo_with_current(65_000, 3_250, true)]);
        let mut i = inputs(&healthy, None, None);
        i.requested_mw = 15_000;
        let d = ChargingDiagnostic::evaluate_with_battery(&i).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::SinkLimit);
        assert!(d.detail.contains("sets its own draw"), "{}", d.detail);
        assert!(!d.detail.contains("battery charge limit"), "{}", d.detail);

        let five_amp = pd(vec![pdo_with_current(100_000, 5_000, true)]);
        let mut i = inputs(&five_amp, None, None);
        i.requested_mw = 60_000;
        i.requested_ma = 3_000;
        let d = ChargingDiagnostic::evaluate_with_battery(&i).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::CableNoEMarker);
        assert!(d.detail.contains("requests 3.0A"), "{}", d.detail);
    }

    /// The battery-aware text prints fractions of a watt, the frozen text cuts them.
    #[test]
    fn new_texts_print_exact_watts_and_the_frozen_ones_whole_watts() {
        let small = pd(vec![pdo(7_500, true)]);
        let low = pd(vec![pdo(22_500, false), pdo(7_500, true)]);
        let healthy = pd(vec![pdo(22_500, true)]);
        let cable_15w = CableInfo {
            max_watts: 15,
            ..Default::default()
        };
        // Port, cable, requested mW, bottleneck, then what the new and the frozen texts hold.
        type Texts = (&'static str, &'static [&'static str]);
        let cases: [(_, Option<&CableInfo>, u32, _, Texts, Texts); 4] = [
            (
                &small,
                None,
                0,
                Bottleneck::Fine,
                ("Charging at up to 7.5W", &[]),
                ("Charging at up to 7W", &[]),
            ),
            (
                &low,
                None,
                0,
                Bottleneck::DeviceLimit,
                ("Contract limited to 7.5W", &["7.5W of the 22.5W"]),
                ("Contract limited to 7W", &["7W of the 22W"]),
            ),
            (
                &healthy,
                None,
                7_500,
                Bottleneck::SinkLimit,
                (
                    "Device is limiting its draw to 7.5W",
                    &["allows 22.5W", "up to 7.5W"],
                ),
                (
                    "Device is limiting its draw to 7W",
                    &["allows 22W", "up to 7W"],
                ),
            ),
            (
                &healthy,
                Some(&cable_15w),
                0,
                Bottleneck::CableLimit,
                (
                    "Cable is limiting charging speed",
                    &["rated for 15W", "the charger offers 22.5W"],
                ),
                (
                    "Cable is limiting charging speed",
                    &["rated for 15W", "charger can deliver 22W"],
                ),
            ),
        ];
        let check = |d: ChargingDiagnostic, bottleneck, (summary, details): Texts| {
            assert_eq!(d.bottleneck, bottleneck);
            assert_eq!(d.summary, summary);
            for t in details {
                assert!(d.detail.contains(t), "{t}: {}", d.detail);
            }
        };
        for (port, cable, requested_mw, bottleneck, _, frozen) in cases {
            let d = ChargingDiagnostic::evaluate(port, cable, requested_mw, 0).unwrap();
            check(d, bottleneck, frozen);
        }
        for (port, cable, requested_mw, bottleneck, new, _) in cases {
            let mut i = inputs(port, cable, None);
            i.requested_mw = requested_mw;
            let d = ChargingDiagnostic::evaluate_with_battery(&i).unwrap();
            check(d, bottleneck, new);
        }
    }

    #[test]
    fn a_discharging_battery_names_the_exact_charger_watts() {
        let port = pd(vec![pdo(7_500, true)]);
        let b = bat(BatteryStatus::Discharging, 60, None);
        let d = ChargingDiagnostic::evaluate_with_battery(&inputs(&port, None, Some(&b))).unwrap();
        assert_eq!(d.bottleneck, Bottleneck::OnBatteryWithCharger);
        assert!(
            d.detail.ends_with("the charger offers 7.5W"),
            "{}",
            d.detail
        );
    }

    /// Every text the battery-aware path can produce.
    fn every_new_text() -> Vec<ChargingDiagnostic> {
        let mut out = Vec::new();
        let figures = Classification {
            bottleneck: Bottleneck::Fine,
            cable_max_w: 100,
            charger_max_mw: 140_000,
            active_mw: 15_000,
            active_ma: 5_000,
            requested_mw: 15_000,
        };
        for bottleneck in [
            Bottleneck::CableLimit,
            Bottleneck::CableNoEMarker,
            Bottleneck::DeviceLimit,
            Bottleneck::SinkLimit,
            Bottleneck::Fine,
        ] {
            out.push(text(&Classification {
                bottleneck,
                ..figures
            }));
        }
        let mut statuses = Vec::new();
        for status in [
            BatteryStatus::Full,
            BatteryStatus::NotCharging,
            BatteryStatus::Discharging,
        ] {
            for (capacity, end) in [(80, Some(80)), (50, Some(80)), (79, None)] {
                statuses.push(bat(status, capacity, end));
            }
        }
        let mut long_life = bat(BatteryStatus::NotCharging, 79, None);
        long_life.charge_type = Some(ChargeType::LongLife);
        statuses.push(long_life);
        for behaviour in [
            ChargeBehaviour::InhibitCharge,
            ChargeBehaviour::InhibitChargeAwake,
            ChargeBehaviour::ForceDischarge,
        ] {
            let mut b = bat(BatteryStatus::NotCharging, 55, None);
            b.charge_behaviour = Some(behaviour);
            statuses.push(b);
        }
        let mut no_capacity = bat(BatteryStatus::Discharging, 0, None);
        no_capacity.capacity_pct = None;
        statuses.push(no_capacity);
        for b in &statuses {
            out.push(with_battery(b));
            // And without a PD port (no charger figure).
            let i = ChargingInputs {
                battery: Some(b),
                port_has_charger: true,
                ..Default::default()
            };
            out.extend(ChargingDiagnostic::evaluate_with_battery(&i));
        }
        out
    }

    #[test]
    fn new_texts_never_say_delivered_or_measured_and_carry_no_remedy() {
        const REMEDY_WORDS: [&str; 5] = ["move ", "try ", "use a", "replace", "plug "];
        let texts = every_new_text();
        let codes: std::collections::HashSet<_> = texts
            .iter()
            .map(|d| format!("{:?}", d.bottleneck))
            .collect();
        assert_eq!(
            codes.len(),
            11,
            "every new-path bottleneck covered: {codes:?}"
        );
        for d in texts {
            for t in [&d.summary, &d.detail] {
                let lower = t.to_lowercase();
                for word in lower.split(|c: char| !c.is_alphanumeric()) {
                    assert!(
                        word != "delivered" && word != "measured",
                        "'{word}' in: {t}"
                    );
                }
                for w in REMEDY_WORDS {
                    assert!(!lower.contains(w), "remedy '{w}' in: {t}");
                }
            }
        }
    }
}
