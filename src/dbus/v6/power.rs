//! The Devices6 `power` section (DBUS-V6-DESIGN-SPEC section 5, power
//! rows): the PD contract of a Type-C port and the declared draw of a USB
//! device.
//!
//! No figure here is a measurement: UCSI publishes the contract's operating
//! point and a USB descriptor declares a maximum (CHG-04). Every enum goes
//! through an explicit `match` to its section 4 token (tables 4.5, 4.6,
//! 4.14); a key whose value is unknown is left out (spec section 3, rule 4).

use super::{dict_list, put, SectionMap};
use crate::power::{micro_to_milli, PdoType, PowerDataObject};
use crate::summary::{BuildContext, DeviceSummary, PowerRole};

/// Build the `power` section of `s`.
///
/// Type-C port entries: `role`, `requested_mw`, `sourcing_mw`,
/// `contract_mw`, `contract_mv`, `requested_ma`, `contract_trusted`,
/// `charger_max_mw`, `pdos`. USB device and hub entries: `source`,
/// `declared_max_ma`.
///
/// `requested_mw`, `contract_mv` and `requested_ma` come from the UCSI
/// reading, and `contract_trusted` is published whenever that reading would
/// give one of them. A reading the summary distrusts (a charging battery
/// draws more than it allows, or an unconfirmed vSafe5V reading: 5 V while
/// the charger offers 9 V or more to a battery-powered sink) publishes
/// `contract_trusted` false and leaves the three keys out, so "omitted as
/// untrusted" differs from "not known". A port without USB PD
/// (`typec.power_op_mode` default, `typec_1_5a` or `typec_3_0a`) has no
/// contract: it publishes neither the three keys nor `contract_trusted`.
/// All of it goes through the one gate,
/// `crate::summary::ucsi_contract_trust`.
///
/// The direction comes from [`DeviceSummary::live_power`]: a port that
/// powers a dual-role partner publishes role `source` and none of
/// `requested_mw`, `contract_mw` and `charger_max_mw`, although the partner
/// advertises source PDOs.
pub(super) fn power(
    s: &DeviceSummary,
    _ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    let mut map = SectionMap::new();

    if let Some(port) = &s.typec_port {
        // Never `s.power`: that one keeps the frozen Devices5 values.
        let live = s.live_power();
        if let Some(role) = power_role_token(live.power_role) {
            put(&mut map, "role", role);
        }
        let psy = port.power_supply.as_ref();
        // The same rule the `charging` verdict applies to its facts (D-11).
        // `None`: no PD contract at all.
        let trust = crate::summary::ucsi_contract_trust(s);
        let trusted = trust == Some(true);
        let mut has_reading = false;
        // The sink's RDO operating power: only the UCSI reading, never the
        // PDO estimate the summary falls back to for display.
        if live.power_role == PowerRole::Sink && live.power_in_mw > 0 {
            if let Some(mw) = psy
                .and_then(|p| p.negotiated_power_mw())
                .and_then(|mw| u32::try_from(mw).ok())
                .filter(|&mw| mw > 0)
            {
                has_reading = true;
                if trusted {
                    put(&mut map, "requested_mw", mw);
                }
            }
        }
        if live.power_out_mw > 0 {
            put(&mut map, "sourcing_mw", live.power_out_mw);
        }
        if live.contract_mw > 0 {
            put(&mut map, "contract_mw", live.contract_mw);
        }
        // The live operating point, only while the UCSI supply is online
        // (the Devices5 `pd_contract` rule).
        if let Some(psy) = psy.filter(|p| p.online) {
            if let Some(mv) = micro_to_milli(psy.voltage_now_uv) {
                has_reading = true;
                if trusted {
                    put(&mut map, "contract_mv", mv);
                }
            }
            if let Some(ma) = micro_to_milli(psy.current_now_ua) {
                has_reading = true;
                if trusted {
                    put(&mut map, "requested_ma", ma);
                }
            }
        }
        if let Some(trusted) = trust.filter(|_| has_reading) {
            put(&mut map, "contract_trusted", trusted);
        }
        if let Some(pd) = s
            .power_delivery
            .as_ref()
            .filter(|pd| !pd.source_capabilities.is_empty())
        {
            // What this port powers is no charger; `pdos` still states what
            // the partner advertises.
            if pd.max_source_power_mw > 0 && !s.is_sourcing() {
                put(&mut map, "charger_max_mw", pd.max_source_power_mw);
            }
            let pdos = pd.source_capabilities.iter().map(pdo_map).collect();
            if let Some(list) = dict_list(pdos) {
                map.insert("pdos".to_string(), list);
            }
        }
    } else if let Some(dev) = &s.usb_device {
        if let Some(self_powered) = dev.self_powered() {
            put(&mut map, "source", power_source_token(self_powered));
        }
        if dev.max_power_ma > 0 {
            put(&mut map, "declared_max_ma", dev.max_power_ma);
        }
    }

    Some(("power", map))
}

/// One `power.pdos[]` element. `max_voltage_mv` is absent for a fixed
/// supply (Devices5 sent `0`); every other key is always present.
fn pdo_map(p: &PowerDataObject) -> SectionMap {
    let mut m = SectionMap::new();
    put(&mut m, "index", p.index);
    put(&mut m, "kind", pdo_kind_token(p.r#type));
    put(&mut m, "voltage_mv", p.voltage_mv);
    if p.max_voltage_mv > 0 {
        put(&mut m, "max_voltage_mv", p.max_voltage_mv);
    }
    put(&mut m, "current_ma", p.current_ma);
    put(&mut m, "power_mw", p.power_mw);
    put(&mut m, "active", p.is_active);
    m
}

/// Spec table 4.5. `None` for [`PowerRole::Unknown`]: it means "no PD
/// information", an absent fact rather than an unmapped value, so it
/// publishes no key (spec section 3, rule 4; an empty port keeps no
/// `power` section). Every [`PowerRole`] variant is mapped.
pub(super) fn power_role_token(r: PowerRole) -> Option<&'static str> {
    match r {
        PowerRole::Source => Some("source"),
        PowerRole::Sink => Some("sink"),
        PowerRole::DualRole => Some("dual_role"),
        PowerRole::Unknown => None,
    }
}

/// Spec table 4.6. The key is never absent in a PDO element, so an
/// unrecognized PDO type is the table's own `unknown` row.
pub(super) fn pdo_kind_token(t: PdoType) -> &'static str {
    match t {
        PdoType::FixedSupply => "fixed",
        PdoType::Battery => "battery",
        PdoType::VariableSupply => "variable",
        PdoType::Pps => "pps",
        PdoType::Unknown => "unknown",
    }
}

/// Spec table 4.14, from configuration descriptor `bmAttributes` bit 6.
pub(super) fn power_source_token(self_powered: bool) -> &'static str {
    if self_powered {
        "self"
    } else {
        "bus"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::power::PowerDeliveryPort;
    use crate::typec::{TypeCPartner, TypeCPort, TypeCPowerSupply};
    use crate::usb::UsbDevice;
    use zbus::{OwnedVariant, Variant};

    fn get<'a>(map: &'a SectionMap, key: &str) -> Option<&'a Variant<'static>> {
        map.get(key).map(|v| &**v)
    }

    fn pdos(map: &SectionMap) -> Vec<SectionMap> {
        let list: Vec<OwnedVariant> = Vec::try_from(map["pdos"].try_clone().unwrap()).unwrap();
        list.into_iter()
            .map(|v| {
                std::collections::HashMap::<String, OwnedVariant>::try_from(v)
                    .unwrap()
                    .into_iter()
                    .collect()
            })
            .collect()
    }

    fn fixed(index: u32, mv: u32, ma: u32) -> PowerDataObject {
        PowerDataObject {
            r#type: PdoType::FixedSupply,
            voltage_mv: mv,
            current_ma: ma,
            power_mw: mv * ma / 1000,
            index,
            ..Default::default()
        }
    }

    /// A sink port on a 20 V contract from a 100 W charger, the UCSI supply
    /// online at 20 V and 3 A.
    fn charging_port() -> DeviceSummary {
        let port = TypeCPort {
            port_name: "port0".into(),
            port_type: "dual".into(),
            power_role: "source [sink]".into(),
            partner: Some(TypeCPartner::default()),
            power_supply: Some(TypeCPowerSupply {
                online: true,
                voltage_now_uv: Some(20_000_000),
                current_now_ua: Some(3_000_000),
                ..Default::default()
            }),
            ..Default::default()
        };
        let pd = PowerDeliveryPort {
            source_capabilities: vec![
                fixed(1, 5000, 3000),
                fixed(2, 9000, 3000),
                fixed(3, 20_000, 5000),
                PowerDataObject {
                    r#type: PdoType::Pps,
                    voltage_mv: 3300,
                    max_voltage_mv: 21_000,
                    current_ma: 5000,
                    power_mw: 100_000,
                    index: 4,
                    ..Default::default()
                },
            ],
            max_source_power_mw: 100_000,
            ..Default::default()
        };
        DeviceSummary::from_typec_port(&port, Some(pd), None, None)
    }

    #[test]
    fn charging_port_publishes_the_contract_and_the_pdo_list() {
        let s = charging_port();
        let (name, map) = power(&s, &BuildContext::default()).unwrap();
        assert_eq!(name, "power");
        assert_eq!(get(&map, "role"), Some(&Variant::from("sink")));
        assert_eq!(get(&map, "requested_mw"), Some(&Variant::U32(60_000)));
        assert_eq!(get(&map, "requested_ma"), Some(&Variant::U32(3000)));
        assert_eq!(get(&map, "contract_mv"), Some(&Variant::U32(20_000)));
        assert_eq!(get(&map, "contract_trusted"), Some(&Variant::Bool(true)));
        assert_eq!(get(&map, "contract_mw"), Some(&Variant::U32(100_000)));
        assert_eq!(get(&map, "charger_max_mw"), Some(&Variant::U32(100_000)));
        assert!(!map.contains_key("sourcing_mw"));
        assert!(!map.contains_key("source"), "a USB-only key");

        let list = pdos(&map);
        assert_eq!(list.len(), 4);
        let active: Vec<u32> = list
            .iter()
            .filter(|p| get(p, "active") == Some(&Variant::Bool(true)))
            .map(|p| u32::try_from(p["index"].try_clone().unwrap()).unwrap())
            .collect();
        assert_eq!(active, vec![3], "exactly the 20 V PDO is active");
        assert_eq!(get(&list[0], "kind"), Some(&Variant::from("fixed")));
        assert_eq!(get(&list[0], "voltage_mv"), Some(&Variant::U32(5000)));
        assert!(!list[0].contains_key("max_voltage_mv"));
        assert_eq!(get(&list[3], "kind"), Some(&Variant::from("pps")));
        assert_eq!(get(&list[3], "max_voltage_mv"), Some(&Variant::U32(21_000)));
    }

    #[test]
    fn ports_without_a_contract_publish_only_what_they_know() {
        // Nothing attached: the summary computes no role, so no keys at all
        // (the section is dropped).
        let empty = TypeCPort {
            port_name: "port0".into(),
            port_type: "dual".into(),
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&empty, None, None, None);
        let (_, map) = power(&s, &BuildContext::default()).unwrap();
        assert!(map.is_empty(), "{map:?}");

        // A partner without PD: the dual-role capability is all it knows.
        let attached = TypeCPort {
            partner: Some(TypeCPartner::default()),
            ..empty
        };
        let s = DeviceSummary::from_typec_port(&attached, None, None, None);
        let (_, map) = power(&s, &BuildContext::default()).unwrap();
        assert_eq!(get(&map, "role"), Some(&Variant::from("dual_role")));
        assert_eq!(map.len(), 1, "{map:?}");
    }

    #[test]
    fn usb_device_publishes_source_and_declared_draw() {
        let s = DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "1-1".into(),
            bm_attributes: 0x80,
            max_power_ma: 500,
            ..Default::default()
        });
        let (_, map) = power(&s, &BuildContext::default()).unwrap();
        assert_eq!(get(&map, "source"), Some(&Variant::from("bus")));
        assert_eq!(get(&map, "declared_max_ma"), Some(&Variant::U32(500)));
        assert!(!map.contains_key("role"));

        let unread = DeviceSummary::from_usb_device(&UsbDevice::default());
        let (_, map) = power(&unread, &BuildContext::default()).unwrap();
        assert!(map.is_empty());
    }

    #[test]
    fn tokens_follow_tables_4_5_4_6_and_4_14() {
        assert_eq!(power_role_token(PowerRole::DualRole), Some("dual_role"));
        assert_eq!(power_role_token(PowerRole::Unknown), None);
        assert_eq!(pdo_kind_token(PdoType::VariableSupply), "variable");
        assert_eq!(pdo_kind_token(PdoType::Battery), "battery");
        assert_eq!(pdo_kind_token(PdoType::Unknown), "unknown");
        assert_eq!(power_source_token(true), "self");
        assert_eq!(power_source_token(false), "bus");
        assert_eq!(micro_to_milli(Some(4_500_000)), Some(4500));
        assert_eq!(micro_to_milli(Some(0)), None);
        assert_eq!(micro_to_milli(Some(-1)), None);
        assert_eq!(micro_to_milli(None), None);
    }
}
