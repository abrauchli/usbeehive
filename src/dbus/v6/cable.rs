//! The Devices6 `cable` section (DBUS-V6-DESIGN-SPEC section 5, cable
//! rows): what the cable's e-marker claims, read from the typed
//! [`CableInfo`] (no property-string parsing).
//!
//! Every value here is the cable's own claim; `trust` says how far to
//! believe it. Every enum goes through an explicit `match` to its section 4
//! token (tables 4.9-4.11). `emarker_read` is `true` or absent, never
//! `false`: UCSI may hide cable nodes, so "not visible" is not "missing".
//! `epr_capable`, `plug_type` and `latency_max_ns` (LINK-04) come from the
//! Cable VDO; `emarker_chip_vendor` (LINK-06) replaces `vendor` when the VID
//! is an e-marker chip maker's. `vendor_source` (spec 4.38) says whether
//! `vendor` came from the system `usb.ids` or the built-in table;
//! `fingerprint_name` (LINK-08) is a name from the user's fingerprints file.

use super::identity::vendor_source_token;
use super::{put, SectionMap};
use crate::cable::CableInfo;
use crate::pd::{CableCurrent, CablePlug, CableSpeed};
use crate::summary::{BuildContext, DeviceSummary};
use crate::typec::TypeCIdentity;
use crate::usbids::VendorSource;
use crate::vendor;

/// The cable's SOP' identity, when its VDOs were read.
pub(super) fn cable_identity(s: &DeviceSummary) -> Option<&TypeCIdentity> {
    s.typec_port
        .as_ref()?
        .cable
        .as_ref()?
        .identity
        .as_ref()
        .filter(|id| !id.vdos.is_empty())
}

/// Build the `cable` section of `s`: Type-C port entries with a cable
/// attached.
///
/// Keys: `speed`, `speed_mbps`, `current`, `max_current_ma`,
/// `max_power_mw`, `max_vbus_mv`, `epr_capable`, `plug_type`,
/// `latency_max_ns`, `type`, `vendor` and `vendor_source` or
/// `emarker_chip_vendor`, `fingerprint_name`, `vendor_id`, `product_id`,
/// `emarker_read`, `vpd`.
pub(super) fn cable(
    s: &DeviceSummary,
    _ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    let c: &CableInfo = s.cable.as_ref()?;
    let mut map = SectionMap::new();

    // A VPD has no cable speed, current or power: the decoder leaves them
    // unset, so these keys are absent for it.
    if let Some(speed) = c.speed {
        put(&mut map, "speed", cable_speed_token(speed));
        if let Some(mbps) = cable_speed_mbps(speed) {
            put(&mut map, "speed_mbps", mbps);
        }
    }
    if let Some(current) = c.current_rating {
        put(&mut map, "current", cable_current_token(current));
        if let Some(ma) = cable_current_ma(current) {
            put(&mut map, "max_current_ma", ma);
        }
    }
    if c.max_watts > 0 {
        put(&mut map, "max_power_mw", c.max_watts.saturating_mul(1000));
    }
    if let Some(volts) = c.max_vbus_volts {
        put(&mut map, "max_vbus_mv", volts.saturating_mul(1000));
    }
    // Whenever a Cable VDO was decoded: the PD 2.0 layout has no EPR bit,
    // so `false` there is the e-marker's real answer.
    if c.vdo_layout.is_some() {
        put(&mut map, "epr_capable", c.epr_capable);
    }
    if let Some(plug) = c.vdo_plug {
        put(&mut map, "plug_type", plug_token(plug));
    }
    if let Some(ns) = c.latency_max_ns {
        put(&mut map, "latency_max_ns", ns);
    }
    if c.is_active {
        put(&mut map, "type", "active");
    } else if c.is_passive {
        put(&mut map, "type", "passive");
    }
    // An e-marker chip maker's VID names the silicon, not the cable brand
    // (D-16): `emarker_chip_vendor` instead of `vendor`.
    if let Some(chip) = c.emarker_chip_vendor {
        put(&mut map, "emarker_chip_vendor", chip);
    } else if c.vendor_id != 0 {
        let (name, source) = match &c.vendor_db {
            Some(v) => (v.name.clone(), v.source),
            None => (c.vendor_name.clone(), VendorSource::BuiltinTable),
        };
        if !name.is_empty() && !vendor::is_hex_fallback(&name) {
            put(&mut map, "vendor", name);
            put(&mut map, "vendor_source", vendor_source_token(source));
        }
    }
    // A name from the user's fingerprints file: never a trust signal and
    // no vendor source of its own (D-23).
    if let Some(name) = c.fingerprint_name.as_deref().filter(|n| !n.is_empty()) {
        put(&mut map, "fingerprint_name", name.to_string());
    }

    if let Some(id) = cable_identity(s) {
        // The e-marker's own declaration: zero is a declared answer here
        // (it is what the `zero_vid` trust flag is about).
        put(&mut map, "vendor_id", u32::from(id.vendor_id));
        put(&mut map, "product_id", u32::from(id.product_id));
        put(&mut map, "emarker_read", true);
        put(&mut map, "vpd", c.vpd.is_some());
    }

    Some(("cable", map))
}

/// Spec table 4.10.
pub(super) fn cable_speed_token(s: CableSpeed) -> &'static str {
    match s {
        CableSpeed::Usb20 => "usb2_0",
        CableSpeed::Usb32Gen1 => "usb3_2_gen1",
        CableSpeed::Usb32Gen2 => "usb3_2_gen2",
        CableSpeed::Usb4Gen3 => "usb4_gen3",
        CableSpeed::Usb4Gen4 => "usb4_gen4",
        CableSpeed::Reserved(_) => "reserved",
    }
}

/// Headline aggregate of a cable speed in Mbps; `None` for a reserved
/// encoding.
pub(super) fn cable_speed_mbps(s: CableSpeed) -> Option<u32> {
    match s {
        CableSpeed::Usb20 => Some(480),
        CableSpeed::Usb32Gen1 => Some(5_000),
        CableSpeed::Usb32Gen2 => Some(10_000),
        CableSpeed::Usb4Gen3 => Some(40_000),
        CableSpeed::Usb4Gen4 => Some(80_000),
        CableSpeed::Reserved(_) => None,
    }
}

/// Spec table 4.39.
pub(super) fn plug_token(p: CablePlug) -> &'static str {
    match p {
        CablePlug::TypeC => "type_c",
        CablePlug::Captive => "captive",
        CablePlug::Reserved => "reserved",
    }
}

/// Spec table 4.11.
pub(super) fn cable_current_token(c: CableCurrent) -> &'static str {
    match c {
        CableCurrent::UsbDefault => "usb_default",
        CableCurrent::ThreeAmp => "three_amp",
        CableCurrent::FiveAmp => "five_amp",
        CableCurrent::Reserved(_) => "reserved",
    }
}

/// A cable current rating in mA; `None` for the reserved encoding.
pub(super) fn cable_current_ma(c: CableCurrent) -> Option<u32> {
    match c {
        CableCurrent::UsbDefault => Some(900),
        CableCurrent::ThreeAmp => Some(3_000),
        CableCurrent::FiveAmp => Some(5_000),
        CableCurrent::Reserved(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typec::{TypeCCable, TypeCPort};
    use zbus::zvariant::Value;

    fn get<'a>(map: &'a SectionMap, key: &str) -> Option<&'a Value<'static>> {
        map.get(key).map(|v| &**v)
    }

    const APPLE_VID: u32 = 0x05AC;
    const PASSIVE_HDR: u32 = 3 << 27;
    const VPD_HDR: u32 = 6 << 27;

    /// A port with a cable of this kernel `type` and these VDOs (`None`:
    /// no identity directory).
    fn with_cable(kernel_type: &str, vdos: Option<Vec<u32>>) -> DeviceSummary {
        let cable = TypeCCable {
            r#type: kernel_type.into(),
            plug_type: "type-c".into(),
            identity: vdos.map(|vdos| TypeCIdentity {
                vendor_id: vdos.first().map(|h| (h & 0xFFFF) as u16).unwrap_or(0),
                product_id: 0x1234,
                vdos,
            }),
            pd_revision: "3.1".into(),
            ..Default::default()
        };
        let info = CableInfo::from_typec_cable(&cable);
        let port = TypeCPort {
            port_name: "port0".into(),
            cable: Some(cable),
            ..Default::default()
        };
        DeviceSummary::from_typec_port(&port, None, Some(info), None)
    }

    #[test]
    fn emarked_epr_cable_publishes_every_claim() {
        // 10 Gbps, 5 A, 50 V, EPR capable, 2 m (20 ns), Type-C plug.
        let vdo = 2 | (2 << 5) | (3 << 9) | (2 << 13) | (1 << 17) | (2 << 18);
        let s = with_cable("passive", Some(vec![PASSIVE_HDR | APPLE_VID, 0, 0, vdo]));
        let (name, map) = cable(&s, &BuildContext::default()).unwrap();
        assert_eq!(name, "cable");
        assert_eq!(get(&map, "speed"), Some(&Value::from("usb3_2_gen2")));
        assert_eq!(get(&map, "speed_mbps"), Some(&Value::U32(10_000)));
        assert_eq!(get(&map, "current"), Some(&Value::from("five_amp")));
        assert_eq!(get(&map, "max_current_ma"), Some(&Value::U32(5000)));
        assert_eq!(get(&map, "max_power_mw"), Some(&Value::U32(240_000)));
        assert_eq!(get(&map, "max_vbus_mv"), Some(&Value::U32(50_000)));
        assert_eq!(get(&map, "epr_capable"), Some(&Value::Bool(true)));
        assert_eq!(get(&map, "plug_type"), Some(&Value::from("type_c")));
        assert_eq!(get(&map, "latency_max_ns"), Some(&Value::U32(20)));
        assert_eq!(get(&map, "type"), Some(&Value::from("passive")));
        assert_eq!(get(&map, "vendor"), Some(&Value::from("Apple")));
        assert_eq!(get(&map, "vendor_id"), Some(&Value::U32(0x05AC)));
        assert_eq!(get(&map, "product_id"), Some(&Value::U32(0x1234)));
        assert_eq!(get(&map, "emarker_read"), Some(&Value::Bool(true)));
        assert_eq!(get(&map, "vpd"), Some(&Value::Bool(false)));
    }

    #[test]
    fn vpd_identity_has_no_cable_ratings() {
        let s = with_cable(
            "passive",
            Some(vec![VPD_HDR | APPLE_VID, 0, 0, 0x1234_5679]),
        );
        let (_, map) = cable(&s, &BuildContext::default()).unwrap();
        assert_eq!(get(&map, "vpd"), Some(&Value::Bool(true)));
        assert_eq!(get(&map, "emarker_read"), Some(&Value::Bool(true)));
        for key in [
            "speed",
            "speed_mbps",
            "current",
            "max_current_ma",
            "max_power_mw",
        ] {
            assert!(!map.contains_key(key), "{key} must be absent on a VPD");
        }
    }

    #[test]
    fn cable_without_identity_publishes_only_the_kernel_type() {
        let s = with_cable("active", None);
        let (_, map) = cable(&s, &BuildContext::default()).unwrap();
        assert_eq!(get(&map, "type"), Some(&Value::from("active")));
        assert_eq!(map.len(), 1, "{map:?}");
        assert!(!map.contains_key("emarker_read"), "never a known false");

        let none = DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None);
        assert!(cable(&none, &BuildContext::default()).is_none());
    }

    #[test]
    fn reserved_encodings_are_tokens_without_numbers() {
        // Reserved speed 5, reserved current 3.
        let s = with_cable(
            "passive",
            Some(vec![PASSIVE_HDR | APPLE_VID, 0, 0, 5 | (3 << 5)]),
        );
        let (_, map) = cable(&s, &BuildContext::default()).unwrap();
        assert_eq!(get(&map, "speed"), Some(&Value::from("reserved")));
        assert_eq!(get(&map, "current"), Some(&Value::from("reserved")));
        for key in ["speed_mbps", "max_current_ma", "max_power_mw"] {
            assert!(!map.contains_key(key), "{key} must be absent");
        }
    }

    #[test]
    fn latency_and_plug_keys_follow_the_vdo() {
        // Captive plug, latency 8 (open-ended): no latency key.
        let vdo = 2 | (1 << 5) | (8 << 13) | (3 << 18);
        let s = with_cable("passive", Some(vec![PASSIVE_HDR | APPLE_VID, 0, 0, vdo]));
        let (_, map) = cable(&s, &BuildContext::default()).unwrap();
        assert_eq!(get(&map, "plug_type"), Some(&Value::from("captive")));
        assert_eq!(get(&map, "epr_capable"), Some(&Value::Bool(false)));
        assert!(!map.contains_key("latency_max_ns"));
        assert_eq!(plug_token(CablePlug::Reserved), "reserved");

        // A VPD has no Cable VDO: none of the three keys.
        let s = with_cable(
            "passive",
            Some(vec![VPD_HDR | APPLE_VID, 0, 0, 0x1234_5679]),
        );
        let (_, map) = cable(&s, &BuildContext::default()).unwrap();
        for key in ["epr_capable", "plug_type", "latency_max_ns"] {
            assert!(!map.contains_key(key), "{key} must be absent on a VPD");
        }
    }

    #[test]
    fn chip_maker_vid_publishes_the_chip_vendor_not_a_vendor() {
        // VIA Labs is in the built-in table, but 0x2109 is VIA's e-marker
        // silicon VID: the chip maker, never the cable brand.
        for (vid, chip) in [(0x315C_u32, "CPS"), (0x2109, "VIA")] {
            let s = with_cable("passive", Some(vec![PASSIVE_HDR | vid, 0, 0, 2 | (1 << 5)]));
            let (_, map) = cable(&s, &BuildContext::default()).unwrap();
            assert_eq!(get(&map, "emarker_chip_vendor"), Some(&Value::from(chip)));
            assert!(!map.contains_key("vendor"));
        }
        let s = with_cable("passive", Some(vec![PASSIVE_HDR | APPLE_VID, 0, 0, 2]));
        let (_, map) = cable(&s, &BuildContext::default()).unwrap();
        assert!(!map.contains_key("emarker_chip_vendor"));
    }

    #[test]
    fn tokens_follow_tables_4_10_and_4_11() {
        assert_eq!(cable_speed_token(CableSpeed::Usb20), "usb2_0");
        assert_eq!(cable_speed_token(CableSpeed::Usb32Gen1), "usb3_2_gen1");
        assert_eq!(cable_speed_token(CableSpeed::Usb4Gen3), "usb4_gen3");
        assert_eq!(cable_speed_token(CableSpeed::Usb4Gen4), "usb4_gen4");
        assert_eq!(cable_speed_mbps(CableSpeed::Usb4Gen4), Some(80_000));
        assert_eq!(cable_speed_mbps(CableSpeed::Reserved(6)), None);
        assert_eq!(cable_current_token(CableCurrent::UsbDefault), "usb_default");
        assert_eq!(cable_current_token(CableCurrent::ThreeAmp), "three_amp");
        assert_eq!(cable_current_ma(CableCurrent::UsbDefault), Some(900));
        assert_eq!(cable_current_ma(CableCurrent::Reserved(3)), None);
    }
}
