//! The Devices6 `verdicts` section: one verdict envelope per family
//! (DBUS-V6-DESIGN-SPEC section 7.1), built entirely from
//! [`DeviceSummary::verdicts`], so a new family needs no edit here (D-13).

use std::collections::BTreeMap;

use zbus::{Array, Dict, OwnedVariant, Type, Variant};

use super::{append_or_report, ov, SectionMap};
use crate::summary::DeviceSummary;
use crate::verdict::{FactValue, Family, VerdictRef};

/// The spec 7.1 envelope of `v` as an `a{sv}`.
///
/// `family`, `code`, `severity`, `culprit` and `summary` are always present,
/// `detail` only when non-empty, `facts` always (possibly empty), and
/// `since_generation` is the `Generation` in which this code and severity
/// began.
pub fn verdict_map(v: &VerdictRef, since_generation: u32) -> SectionMap {
    let mut map = SectionMap::new();
    let mut put = |key: &str, value: Option<OwnedVariant>| {
        if let Some(value) = value {
            map.insert(key.to_string(), value);
        }
    };
    put("family", ov(v.family.wire_token()));
    put("code", ov(v.code));
    // `Severity::Fine` never reaches here: `verdicts()` drops it.
    put("severity", ov(v.severity.wire_token().unwrap_or("unknown")));
    put("culprit", ov(v.culprit.wire_token()));
    put("summary", ov(v.summary.clone()));
    if !v.detail.is_empty() {
        put("detail", ov(v.detail.clone()));
    }
    let facts: SectionMap = v
        .facts
        .iter()
        .filter_map(|(k, f)| fact_value(f).map(|f| (k.clone(), f)))
        .collect();
    put("facts", ov(Variant::Dict(Dict::from(facts))));
    put("since_generation", ov(since_generation));
    map
}

/// A fact as its spec type: `s`, `b`, `u`, `i` or `d`.
fn fact_value(f: &FactValue) -> Option<OwnedVariant> {
    match f {
        FactValue::Str(s) => ov(s.clone()),
        FactValue::Bool(b) => ov(*b),
        FactValue::UInt(u) => ov(*u),
        FactValue::Int(i) => ov(*i),
        FactValue::Float(d) => ov(*d),
    }
}

/// The `verdicts` section of `s` as an `aa{sv}`, in [`Family::ALL`] order,
/// or `None` when `s` has no verdict (spec 2.2: never an empty section).
///
/// `since` is the daemon's per-(id, family) `since_generation`; a verdict
/// missing from it carries `generation`.
pub(super) fn verdicts_section(
    s: &DeviceSummary,
    since: &BTreeMap<(String, Family), u32>,
    generation: u32,
) -> Option<OwnedVariant> {
    let verdicts = s.verdicts();
    if verdicts.is_empty() {
        return None;
    }
    let id = s.id();
    let mut list = Array::new(<SectionMap as Type>::SIGNATURE);
    for v in &verdicts {
        let since = since
            .get(&(id.clone(), v.family))
            .copied()
            .unwrap_or(generation);
        if let Some(dict) = ov(Variant::Dict(Dict::from(verdict_map(v, since)))) {
            append_or_report(&mut list, dict.into(), "verdicts");
        }
    }
    ov(Variant::Array(list))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verdict::{Culprit, Severity};
    use std::collections::HashMap;

    fn verdict(detail: &str, facts: Vec<(String, FactValue)>) -> VerdictRef {
        VerdictRef {
            family: Family::DataRate,
            code: "below_capability",
            severity: Severity::Info,
            culprit: Culprit::Unknown,
            summary: "Linked below its rated speed".into(),
            detail: detail.into(),
            facts,
        }
    }

    fn s(map: &SectionMap, key: &str) -> String {
        String::try_from(map[key].try_clone().unwrap()).unwrap()
    }

    #[test]
    fn envelope_keys_and_types() {
        let v = verdict(
            "Linked at 480 Mbps",
            vec![
                ("negotiated_mbps".into(), FactValue::UInt(480)),
                ("limiting_hub_id".into(), FactValue::Str("usb:2-1".into())),
                ("companion_missing".into(), FactValue::Bool(true)),
                ("delta".into(), FactValue::Int(-3)),
                ("ratio".into(), FactValue::Float(0.5)),
            ],
        );
        let map = verdict_map(&v, 7);
        assert_eq!(
            map.keys().map(String::as_str).collect::<Vec<_>>(),
            [
                "code",
                "culprit",
                "detail",
                "facts",
                "family",
                "severity",
                "since_generation",
                "summary"
            ]
        );
        assert_eq!(s(&map, "family"), "data_rate");
        assert_eq!(s(&map, "code"), "below_capability");
        assert_eq!(s(&map, "severity"), "info");
        assert_eq!(s(&map, "culprit"), "unknown");
        assert_eq!(s(&map, "detail"), "Linked at 480 Mbps");
        assert_eq!(*map["since_generation"], Variant::U32(7));

        assert_eq!(map["facts"].value_signature().to_string(), "a{sv}");
        let facts: HashMap<String, OwnedVariant> =
            HashMap::try_from(map["facts"].try_clone().unwrap()).unwrap();
        assert_eq!(*facts["negotiated_mbps"], Variant::U32(480));
        assert_eq!(*facts["limiting_hub_id"], Variant::from("usb:2-1"));
        assert_eq!(*facts["companion_missing"], Variant::Bool(true));
        assert_eq!(*facts["delta"], Variant::I32(-3));
        assert_eq!(*facts["ratio"], Variant::F64(0.5));
    }

    fn summary_with_two_verdicts() -> DeviceSummary {
        use crate::bos::{DataRateAssessment, DataRateVerdict};
        use crate::diagnostic::{Bottleneck, ChargingDiagnostic};
        use crate::usb::UsbDevice;
        let mut s = DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "1-1".into(),
            ..Default::default()
        });
        s.data_rate = Some(DataRateAssessment {
            verdict: DataRateVerdict::AtCapability,
            negotiated_mbps: 5000,
            capable_mbps: 5000,
            functional_floor_mbps: 0,
            capable_gen: String::new(),
            summary: "At capability".into(),
            detail: String::new(),
            is_warning: false,
            culprit: Culprit::None,
            limiting_hub_id: None,
            limiting_hub_mbps: None,
            companion_missing: false,
        });
        s.charging_diag = Some(ChargingDiagnostic {
            bottleneck: Bottleneck::CableLimit,
            summary: "Cable is limiting".into(),
            detail: String::new(),
            is_warning: true,
        });
        s
    }

    #[test]
    fn two_verdicts_are_listed_in_family_order_with_their_since() {
        let s = summary_with_two_verdicts();
        let mut since = BTreeMap::new();
        since.insert(("usb:1-1".to_string(), Family::DataRate), 3);
        let section = verdicts_section(&s, &since, 9).expect("two verdicts");
        let list: Vec<OwnedVariant> = Vec::try_from(section).unwrap();
        let maps: Vec<HashMap<String, OwnedVariant>> = list
            .into_iter()
            .map(|v| HashMap::try_from(v).unwrap())
            .collect();
        let family = |m: &HashMap<String, OwnedVariant>| {
            String::try_from(m["family"].try_clone().unwrap()).unwrap()
        };
        assert_eq!(
            maps.iter().map(family).collect::<Vec<_>>(),
            ["charging", "data_rate"]
        );
        // Missing from `since`: the current generation.
        assert_eq!(*maps[0]["since_generation"], Variant::U32(9));
        assert_eq!(*maps[1]["since_generation"], Variant::U32(3));
    }

    #[test]
    fn no_verdict_means_no_section() {
        let s = DeviceSummary::from_usb_device(&crate::usb::UsbDevice {
            bus_port: "1-1".into(),
            ..Default::default()
        });
        assert!(verdicts_section(&s, &BTreeMap::new(), 1).is_none());
    }

    #[test]
    fn empty_detail_is_absent_and_facts_are_always_present() {
        let map = verdict_map(&verdict("", Vec::new()), 1);
        assert!(!map.contains_key("detail"));
        let facts: HashMap<String, OwnedVariant> =
            HashMap::try_from(map["facts"].try_clone().unwrap()).unwrap();
        assert!(facts.is_empty());
    }
}
