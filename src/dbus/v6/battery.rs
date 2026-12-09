//! The Devices6 `battery` section (DBUS-V6-DESIGN-SPEC section 2.1 and the
//! `battery.*` rows of section 5): the system battery, carried on every
//! `typec_port` entry while one exists (CHG-01).
//!
//! Keys: `battery.name`, `battery.status` (table 4.26),
//! `battery.capacity_pct`, `battery.charge_end_threshold_pct`,
//! `battery.charge_start_threshold_pct`,
//! `battery.charge_behaviour` (table 4.27), `battery.charge_type` (table
//! 4.28) and `battery.ac_online`. An absent fact gives no key; an unmapped
//! kernel value was already mapped to `unknown` by [`crate::battery`].
//! `charge_start_threshold_pct` is published as the driver reads it,
//! including 0, which thinkpad_acpi reads when the firmware default applies
//! (charging starts anywhere below the end threshold). The `charging`
//! verdict treats 0, like a start at or above the end threshold, as no
//! start threshold and leaves it out of its facts.
//! Several batteries arrive aggregated
//! ([`crate::battery::PowerSupplies::battery_state`]).

use super::{put, SectionMap};
use crate::summary::{BuildContext, DeviceSummary};

/// Build the `battery` section of `s`: Type-C port entries while a system
/// battery exists, read from [`DeviceSummary::battery`].
pub(super) fn battery(
    s: &DeviceSummary,
    _ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    let b = s.battery.as_ref()?;
    let mut map = SectionMap::new();
    put(&mut map, "name", b.name.as_str());
    put(&mut map, "status", b.status.wire_token());
    if let Some(pct) = b.capacity_pct {
        put(&mut map, "capacity_pct", u32::from(pct));
    }
    if let Some(pct) = b.charge_end_threshold_pct {
        put(&mut map, "charge_end_threshold_pct", u32::from(pct));
    }
    if let Some(pct) = b.charge_start_threshold_pct {
        put(&mut map, "charge_start_threshold_pct", u32::from(pct));
    }
    if let Some(behaviour) = b.charge_behaviour {
        put(&mut map, "charge_behaviour", behaviour.wire_token());
    }
    if let Some(charge_type) = b.charge_type {
        put(&mut map, "charge_type", charge_type.wire_token());
    }
    if let Some(online) = b.ac_online {
        put(&mut map, "ac_online", online);
    }
    Some(("battery", map))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battery::{BatteryState, BatteryStatus, ChargeBehaviour, ChargeType};
    use crate::typec::TypeCPort;
    use crate::usb::UsbDevice;
    use zbus::Variant;

    fn port_with(battery: Option<BatteryState>) -> DeviceSummary {
        let mut s = DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None);
        s.battery = battery;
        s
    }

    fn value(map: &SectionMap, key: &str) -> Variant<'static> {
        map[key].try_clone().unwrap().into()
    }

    #[test]
    fn every_known_fact_is_a_key_with_its_token() {
        let s = port_with(Some(BatteryState {
            name: "BAT0".into(),
            status: BatteryStatus::NotCharging,
            capacity_pct: Some(80),
            charge_start_threshold_pct: Some(75),
            charge_end_threshold_pct: Some(0),
            charge_behaviour: Some(ChargeBehaviour::InhibitChargeAwake),
            charge_type: Some(ChargeType::LongLife),
            ac_online: Some(false),
            // Not a Devices6 battery key (spec table 4): never published.
            charge_power_mw: Some(29_076),
        }));
        let (name, map) = battery(&s, &BuildContext::default()).unwrap();
        assert_eq!(name, "battery");
        assert_eq!(value(&map, "name"), Variant::from("BAT0"));
        assert_eq!(value(&map, "status"), Variant::from("not_charging"));
        assert_eq!(value(&map, "capacity_pct"), Variant::from(80u32));
        assert_eq!(
            value(&map, "charge_start_threshold_pct"),
            Variant::from(75u32)
        );
        assert_eq!(value(&map, "charge_end_threshold_pct"), Variant::from(0u32));
        assert_eq!(
            value(&map, "charge_behaviour"),
            Variant::from("inhibit_charge_awake")
        );
        assert_eq!(value(&map, "charge_type"), Variant::from("long_life"));
        assert_eq!(value(&map, "ac_online"), Variant::from(false));
        assert!(!map.contains_key("charge_power_mw"));
    }

    #[test]
    fn absent_facts_give_no_key() {
        let s = port_with(Some(BatteryState {
            name: "BAT1".into(),
            ..Default::default()
        }));
        let (_, map) = battery(&s, &BuildContext::default()).unwrap();
        assert_eq!(map.keys().collect::<Vec<_>>(), vec!["name", "status"]);
        assert_eq!(value(&map, "status"), Variant::from("unknown"));
    }

    #[test]
    fn no_battery_or_a_usb_device_has_no_section() {
        assert!(battery(&port_with(None), &BuildContext::default()).is_none());
        let usb = DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "1-1".into(),
            ..Default::default()
        });
        assert!(battery(&usb, &BuildContext::default()).is_none());
    }
}
