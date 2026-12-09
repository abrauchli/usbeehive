//! The Devices6 `typec` section (DBUS-V6-DESIGN-SPEC section 5, typec
//! rows): the Type-C port's roles, mode and alternate modes, and on USB
//! device and hub entries the Billboard facts that explain why an
//! alternate mode is (not) up.
//!
//! Every enum goes through an explicit `match` to its section 4 token
//! (tables 4.15-4.20, 4.25). An empty kernel string (and the kernel's own
//! `unknown` orientation, or an undefined product type) publishes no key;
//! any other value outside a table is that table's `unknown` row (spec
//! section 4).
//! Flags known to be `false` are published (spec section 3, rule 5).
//! `dp_lanes` and `dp_pin_assignment` come from the entered, configured
//! DisplayPort altmode only (absent when none is entered).

use super::{dict_list, put, SectionMap};
use crate::bos::{AltModeState, BillboardCapability};
use crate::pd::{decode_id_header, ProductType};
use crate::summary::{BuildContext, DeviceSummary};
use crate::typec::{bracketed, TypeCPartner, TypeCPort};

/// VESA DisplayPort SVID.
const SVID_DP: u16 = 0xFF01;
/// Intel Thunderbolt SVID.
const SVID_TB: u16 = 0x8087;

/// Build the `typec` section of `s`.
///
/// Type-C port entries: `port_number`, `data_role`, `power_role`,
/// `port_type`, `power_op_mode`, `orientation`, `pd_revision` (only with
/// USB PD in use, [`TypeCPort::uses_usb_pd`]), and with a partner `dp_active`, `dp_advertised`, `tb_active`, `tb_advertised`,
/// `dp_pin_assignment` and `dp_lanes` (entered DisplayPort mode only),
/// `usb4_active`, `altmodes`, `partner_ufp_type`, `partner_dfp_type`. USB
/// device and hub entries with a Billboard capability: `billboard_altmodes`,
/// `billboard_state`, `billboard_failures`. Anything else has no section.
pub(super) fn typec(
    s: &DeviceSummary,
    ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    if let Some(port) = &s.typec_port {
        return Some(("typec", port_keys(port, ctx)));
    }
    let bb = s.usb_device.as_ref()?.bos.as_ref()?.billboard()?;
    Some(("typec", billboard_keys(bb)))
}

fn port_keys(port: &TypeCPort, ctx: &BuildContext<'_>) -> SectionMap {
    let mut map = SectionMap::new();
    if let Ok(n) = u32::try_from(port.port_number) {
        put(&mut map, "port_number", n);
    }
    if let Some(t) = data_role_token(&port.current_data_role()) {
        put(&mut map, "data_role", t);
    }
    if let Some(t) = power_role_token(&port.current_power_role()) {
        put(&mut map, "power_role", t);
    }
    if let Some(t) = port_type_token(&bracketed(&port.port_type)) {
        put(&mut map, "port_type", t);
    }
    if let Some(t) = power_op_mode_token(&port.power_op_mode) {
        put(&mut map, "power_op_mode", t);
    }
    if let Some(t) = orientation_token(&port.orientation) {
        put(&mut map, "orientation", t);
    }
    // A port on Type-C current whose partner shows no PD evidence runs no
    // USB PD: its PD revision would imply a PD link that does not exist.
    if !port.pd_revision.is_empty() && port.uses_usb_pd() {
        put(&mut map, "pd_revision", port.pd_revision.clone());
    }
    if let Some(partner) = &port.partner {
        partner_keys(&mut map, partner, ctx);
    }
    map
}

/// The keys that exist only with a partner attached.
fn partner_keys(map: &mut SectionMap, partner: &TypeCPartner, ctx: &BuildContext<'_>) {
    // `*_active`: the kernel reports the mode entered. `*_advertised`: the
    // partner offers the mode at all, entered or not (spec row: "partner
    // advertises DisplayPort").
    for (svid, active_key, advertised_key) in [
        (SVID_DP, "dp_active", "dp_advertised"),
        (SVID_TB, "tb_active", "tb_advertised"),
    ] {
        let mut modes = partner.altmodes.iter().filter(|a| a.svid == svid);
        let advertised = modes.clone().next().is_some();
        put(map, active_key, modes.any(|a| a.active));
        put(map, advertised_key, advertised);
    }
    // DisplayPort pin and lanes (spec rows typec.dp_pin_assignment,
    // typec.dp_lanes): only for an entered DP mode whose configuration is
    // not USB. The token is table 4.40; unmapped pins are `unknown`.
    let entered = partner
        .altmodes
        .iter()
        .find_map(|a| a.dp_entered_pin().map(|pin| (a, pin)));
    if let Some((dp, pin)) = entered {
        put(map, "dp_pin_assignment", crate::typec::dp_pin_token(pin));
        if let Some(lanes) = dp.dp_lanes() {
            put(map, "dp_lanes", lanes);
        }
    }
    // USB4 is no altmode: the same system-wide signal Devices5
    // `transport.usb4` uses. Unknown without a topology.
    if let Some(topo) = ctx.topology {
        put(map, "usb4_active", topo.system_has_usb4_link());
    }
    if !partner.altmodes.is_empty() {
        let modes = partner
            .altmodes
            .iter()
            .map(|a| {
                let mut m = SectionMap::new();
                put(&mut m, "svid", u32::from(a.svid));
                put(&mut m, "mode", a.mode);
                put(&mut m, "active", a.active);
                m
            })
            .collect();
        if let Some(list) = dict_list(modes) {
            map.insert("altmodes".to_string(), list);
        }
    }
    if let Some(&hdr) = partner.identity.as_ref().and_then(|id| id.vdos.first()) {
        let hdr = decode_id_header(hdr);
        if let Some(t) = hdr.ufp_product_type.and_then(partner_ufp_type_token) {
            put(map, "partner_ufp_type", t);
        }
        if let Some(t) = hdr.dfp_product_type.and_then(partner_dfp_type_token) {
            put(map, "partner_dfp_type", t);
        }
    }
}

/// The Billboard keys of a USB device or hub.
fn billboard_keys(bb: &BillboardCapability) -> SectionMap {
    let mut map = SectionMap::new();
    let modes = bb
        .alt_modes
        .iter()
        .map(|m| {
            let mut e = SectionMap::new();
            put(&mut e, "svid", u32::from(m.svid));
            put(&mut e, "mode", u32::from(m.mode));
            put(&mut e, "state", billboard_state_token(m.state));
            e
        })
        .collect();
    if let Some(list) = dict_list(modes) {
        map.insert("billboard_altmodes".to_string(), list);
    }
    if let Some(state) = bb.overall_state() {
        put(&mut map, "billboard_state", billboard_state_token(state));
    }
    // An empty list means the device reports no failure (spec row).
    let failures: Vec<String> = bb
        .failure_reasons()
        .into_iter()
        .map(|r| billboard_failure_token(r).to_string())
        .collect();
    put(&mut map, "billboard_failures", failures);
    map
}

/// Spec table 4.15, from the bracketed kernel `data_role`.
pub(super) fn data_role_token(kernel: &str) -> Option<&'static str> {
    match kernel {
        "host" => Some("host"),
        "device" => Some("device"),
        "" => None,
        _ => Some("unknown"),
    }
}

/// Spec table 4.16, from the bracketed kernel `power_role`.
pub(super) fn power_role_token(kernel: &str) -> Option<&'static str> {
    match kernel {
        "source" => Some("source"),
        "sink" => Some("sink"),
        "" => None,
        _ => Some("unknown"),
    }
}

/// Spec table 4.16, from the bracketed kernel `port_type`.
pub(super) fn port_type_token(kernel: &str) -> Option<&'static str> {
    match kernel {
        "source" => Some("source"),
        "sink" => Some("sink"),
        "dual" | "drp" => Some("dual_role"),
        "" => None,
        _ => Some("unknown"),
    }
}

/// Spec table 4.17, from the kernel `power_operation_mode`.
pub(super) fn power_op_mode_token(kernel: &str) -> Option<&'static str> {
    match kernel {
        "default" => Some("default"),
        "1.5A" => Some("typec_1_5a"),
        "3.0A" => Some("typec_3_0a"),
        "usb_power_delivery" => Some("usb_power_delivery"),
        "" => None,
        _ => Some("unknown"),
    }
}

/// Spec table 4.18, from the kernel `orientation`; the kernel's own
/// `unknown` publishes no key.
pub(super) fn orientation_token(kernel: &str) -> Option<&'static str> {
    match kernel {
        "normal" => Some("normal"),
        "reverse" => Some("reverse"),
        "" | "unknown" => None,
        _ => Some("unknown"),
    }
}

/// Spec table 4.19.
pub(super) fn billboard_state_token(s: AltModeState) -> &'static str {
    match s {
        AltModeState::Successful => "successful",
        AltModeState::Unsuccessful => "unsuccessful",
        AltModeState::NotAttempted => "not_attempted",
        AltModeState::UnspecifiedError => "unspecified_error",
    }
}

/// Spec table 4.20, from [`BillboardCapability::failure_reasons`]. An
/// unmapped reason is the table's `unknown` row.
pub(super) fn billboard_failure_token(reason: &str) -> &'static str {
    match reason {
        "no_usb_pd" => "no_usb_pd",
        "no_battery" => "no_battery",
        _ => "unknown",
    }
}

/// Spec table 4.25 for the partner's (SOP) UFP product type.
///
/// The ID Header decoder shares one UFP table between SOP and SOP', so a
/// partner's type 3 decodes as [`ProductType::PassiveCable`]: on SOP that
/// value is a PSD (USB-PD R3.1 Table 6.30). Type 4 is reserved on SOP.
/// `None` for an undefined field; a DFP-only type in the UFP field (or a
/// future variant) is the table's `unknown` row.
pub(super) fn partner_ufp_type_token(t: ProductType) -> Option<&'static str> {
    match t {
        ProductType::Hub => Some("hub"),
        ProductType::Peripheral => Some("peripheral"),
        ProductType::PassiveCable => Some("psd"),
        ProductType::Ama => Some("ama"),
        ProductType::Vpd => Some("vpd"),
        ProductType::ActiveCable | ProductType::Other => Some("other"),
        ProductType::Undefined => None,
        ProductType::Host | ProductType::PowerBrick => Some("unknown"),
        // `ProductType` is non-exhaustive: a future variant has no token yet.
        #[allow(unreachable_patterns)]
        _ => Some("unknown"),
    }
}

/// Spec table 4.25 for the partner's DFP product type (FIX-05). `None` for
/// an undefined field; a UFP-only type in the DFP field is `unknown`.
pub(super) fn partner_dfp_type_token(t: ProductType) -> Option<&'static str> {
    match t {
        ProductType::Undefined => None,
        ProductType::Hub => Some("hub"),
        ProductType::Host => Some("host"),
        ProductType::PowerBrick => Some("power_brick"),
        ProductType::Other => Some("other"),
        _ => Some("unknown"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::Topology;
    use crate::typec::{TypeCAltMode, TypeCIdentity};
    use crate::usb::UsbDevice;
    use zbus::{OwnedVariant, Variant};

    fn get<'a>(map: &'a SectionMap, key: &str) -> Option<&'a Variant<'static>> {
        map.get(key).map(|v| &**v)
    }

    fn list(map: &SectionMap, key: &str) -> Vec<SectionMap> {
        let l: Vec<OwnedVariant> = Vec::try_from(map[key].try_clone().unwrap()).unwrap();
        l.into_iter()
            .map(|v| {
                std::collections::HashMap::<String, OwnedVariant>::try_from(v)
                    .unwrap()
                    .into_iter()
                    .collect()
            })
            .collect()
    }

    fn port(partner: Option<TypeCPartner>) -> TypeCPort {
        TypeCPort {
            port_name: "port1".into(),
            port_number: 1,
            data_role: "host [device]".into(),
            power_role: "source [sink]".into(),
            port_type: "[dual] source sink".into(),
            power_op_mode: "usb_power_delivery".into(),
            orientation: "unknown".into(),
            pd_revision: "3.1".into(),
            partner,
            ..Default::default()
        }
    }

    #[test]
    fn port_roles_and_modes_are_tokens() {
        let s = DeviceSummary::from_typec_port(&port(None), None, None, None);
        let (name, map) = typec(&s, &BuildContext::default()).unwrap();
        assert_eq!(name, "typec");
        assert_eq!(get(&map, "port_number"), Some(&Variant::U32(1)));
        assert_eq!(get(&map, "data_role"), Some(&Variant::from("device")));
        assert_eq!(get(&map, "power_role"), Some(&Variant::from("sink")));
        assert_eq!(get(&map, "port_type"), Some(&Variant::from("dual_role")));
        assert_eq!(
            get(&map, "power_op_mode"),
            Some(&Variant::from("usb_power_delivery"))
        );
        assert_eq!(get(&map, "pd_revision"), Some(&Variant::from("3.1")));
        // Kernel `unknown` orientation and no partner: no such keys.
        for key in [
            "orientation",
            "dp_active",
            "dp_advertised",
            "tb_active",
            "usb4_active",
            "altmodes",
            "partner_ufp_type",
        ] {
            assert!(!map.contains_key(key), "{key} must be absent");
        }
    }

    #[test]
    fn unmapped_kernel_values_publish_unknown_and_empty_ones_no_key() {
        let odd = TypeCPort {
            data_role: "[dual]".into(),
            power_op_mode: "5.0A".into(),
            orientation: "sideways".into(),
            port_type: String::new(),
            ..port(None)
        };
        let s = DeviceSummary::from_typec_port(&odd, None, None, None);
        let (_, map) = typec(&s, &BuildContext::default()).unwrap();
        // Spec section 4: a value the daemon cannot map is `unknown`, never
        // the raw kernel string and never a missing key.
        assert_eq!(get(&map, "data_role"), Some(&Variant::from("unknown")));
        assert_eq!(get(&map, "power_op_mode"), Some(&Variant::from("unknown")));
        assert_eq!(get(&map, "orientation"), Some(&Variant::from("unknown")));
        // An empty kernel attribute is an absent fact: no key.
        assert!(!map.contains_key("port_type"), "{map:?}");
        assert_eq!(get(&map, "power_role"), Some(&Variant::from("sink")));
    }

    #[test]
    fn partner_flags_altmodes_and_product_types() {
        let partner = TypeCPartner {
            altmodes: vec![
                TypeCAltMode {
                    svid: SVID_DP,
                    mode: 1,
                    active: true,
                    ..Default::default()
                },
                TypeCAltMode {
                    svid: SVID_TB,
                    mode: 1,
                    active: false,
                    ..Default::default()
                },
            ],
            // UFP peripheral (2 << 27), DFP power brick (3 << 23).
            identity: Some(TypeCIdentity {
                vdos: vec![(2 << 27) | (3 << 23) | 0x05AC],
                ..Default::default()
            }),
            ..Default::default()
        };
        let p = port(Some(partner));
        let s = DeviceSummary::from_typec_port(&p, None, None, None);
        let ports = [p];
        let topo = Topology::build(&[], &ports, &[], &[]);
        let (_, map) = typec(&s, &BuildContext::with_topology(&topo)).unwrap();
        assert_eq!(get(&map, "dp_active"), Some(&Variant::Bool(true)));
        assert_eq!(get(&map, "dp_advertised"), Some(&Variant::Bool(true)));
        assert_eq!(get(&map, "tb_active"), Some(&Variant::Bool(false)));
        assert_eq!(get(&map, "tb_advertised"), Some(&Variant::Bool(true)));
        assert_eq!(get(&map, "usb4_active"), Some(&Variant::Bool(false)));
        let modes = list(&map, "altmodes");
        assert_eq!(modes.len(), 2);
        assert_eq!(get(&modes[0], "svid"), Some(&Variant::U32(0xFF01)));
        assert_eq!(get(&modes[0], "mode"), Some(&Variant::U32(1)));
        assert_eq!(get(&modes[0], "active"), Some(&Variant::Bool(true)));
        assert_eq!(
            get(&map, "partner_ufp_type"),
            Some(&Variant::from("peripheral"))
        );
        assert_eq!(
            get(&map, "partner_dfp_type"),
            Some(&Variant::from("power_brick"))
        );
    }

    /// `typec` section of a port whose partner has one DP altmode.
    fn dp_section(active: bool, pin: &str, configuration: &str) -> SectionMap {
        let partner = TypeCPartner {
            altmodes: vec![TypeCAltMode {
                svid: SVID_DP,
                mode: 1,
                active,
                dp_pin_assignment: Some(pin.into()),
                dp_configuration: Some(configuration.into()),
                dp_hpd: Some(true),
            }],
            ..Default::default()
        };
        let s = DeviceSummary::from_typec_port(&port(Some(partner)), None, None, None);
        typec(&s, &BuildContext::default()).unwrap().1
    }

    #[test]
    fn dp_lanes_and_pin_for_entered_mode() {
        let map = dp_section(true, "C", "source");
        assert_eq!(get(&map, "dp_lanes"), Some(&Variant::U32(4)));
        assert_eq!(get(&map, "dp_pin_assignment"), Some(&Variant::from("c")));
        let map = dp_section(true, "D", "source");
        assert_eq!(get(&map, "dp_lanes"), Some(&Variant::U32(2)));
        assert_eq!(get(&map, "dp_pin_assignment"), Some(&Variant::from("d")));
    }

    #[test]
    fn dp_pin_without_lane_count_or_unmapped() {
        let map = dp_section(true, "A", "source");
        assert_eq!(get(&map, "dp_pin_assignment"), Some(&Variant::from("a")));
        assert!(!map.contains_key("dp_lanes"), "{map:?}");
        let map = dp_section(true, "Z", "sink");
        assert_eq!(
            get(&map, "dp_pin_assignment"),
            Some(&Variant::from("unknown"))
        );
        assert!(!map.contains_key("dp_lanes"), "{map:?}");
    }

    #[test]
    fn dp_keys_absent_when_advertised_or_usb_configured() {
        for map in [
            dp_section(false, "C", "source"),
            dp_section(true, "C", "USB"),
        ] {
            assert!(!map.contains_key("dp_lanes"), "{map:?}");
            assert!(!map.contains_key("dp_pin_assignment"), "{map:?}");
        }
    }

    #[test]
    fn a_partner_without_altmodes_publishes_known_false_flags() {
        let s =
            DeviceSummary::from_typec_port(&port(Some(TypeCPartner::default())), None, None, None);
        let (_, map) = typec(&s, &BuildContext::default()).unwrap();
        for key in ["dp_active", "dp_advertised", "tb_active", "tb_advertised"] {
            assert_eq!(get(&map, key), Some(&Variant::Bool(false)), "{key}");
        }
        assert!(!map.contains_key("altmodes"));
        assert!(!map.contains_key("usb4_active"), "unknown without topology");
    }

    /// BOS with one Billboard capability: DisplayPort mode 1, configuration
    /// unsuccessful, no USB PD communication.
    fn billboard_bos() -> Vec<u8> {
        let mut cap = vec![
            0x00, 0x10, 0x0D, // bLength (patched), CAPABILITY, BILLBOARD
            0x00, // iAdditionalInfoURL
            0x01, // bNumberOfAlternateOrUSB4Modes
            0x00, // bPreferredAlternateOrUSB4Mode
            0x00, 0x00, // VCONN Power
        ];
        let mut configured = [0u8; 32];
        configured[0] = 0b10; // mode 0: unsuccessful
        cap.extend_from_slice(&configured);
        cap.extend_from_slice(&[0x10, 0x01]); // bcdVersion 1.10
        cap.push(0x01); // bAdditionalFailureInfo: no USB PD
        cap.push(0x00); // bReserved
        cap.extend_from_slice(&[0x01, 0xFF, 0x01, 0x00]); // wSVID FF01, mode 1, iAlternateModeString
        cap[0] = cap.len() as u8;
        let total = (5 + cap.len()) as u16;
        let mut bos = vec![0x05, 0x0F, total as u8, (total >> 8) as u8, 0x01];
        bos.extend_from_slice(&cap);
        bos
    }

    #[test]
    fn billboard_device_carries_billboard_keys_and_a_plain_device_none() {
        let bos = crate::bos::parse(&billboard_bos()).expect("BOS parses");
        assert!(bos.billboard().is_some(), "{bos:?}");
        let s = DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "1-1".into(),
            bos: Some(bos),
            ..Default::default()
        });
        let (_, map) = typec(&s, &BuildContext::default()).unwrap();
        assert_eq!(
            get(&map, "billboard_state"),
            Some(&Variant::from("unsuccessful"))
        );
        let modes = list(&map, "billboard_altmodes");
        assert_eq!(modes.len(), 1);
        assert_eq!(get(&modes[0], "svid"), Some(&Variant::U32(0xFF01)));
        assert_eq!(
            get(&modes[0], "state"),
            Some(&Variant::from("unsuccessful"))
        );
        assert_eq!(
            get(&map, "billboard_failures"),
            Some(&Variant::from(vec!["no_usb_pd".to_string()]))
        );
        for key in ["port_number", "data_role", "dp_active"] {
            assert!(!map.contains_key(key), "{key} is a Type-C port key");
        }

        let plain = DeviceSummary::from_usb_device(&UsbDevice::default());
        assert!(typec(&plain, &BuildContext::default()).is_none());
    }

    #[test]
    fn tokens_follow_tables_4_15_to_4_20_and_4_25() {
        assert_eq!(data_role_token("host"), Some("host"));
        assert_eq!(data_role_token("dual"), Some("unknown"));
        assert_eq!(data_role_token(""), None);
        assert_eq!(power_role_token("source"), Some("source"));
        assert_eq!(power_role_token(""), None);
        assert_eq!(power_role_token("dual"), Some("unknown"));
        assert_eq!(port_type_token("drp"), Some("dual_role"));
        assert_eq!(port_type_token("sink"), Some("sink"));
        assert_eq!(port_type_token("weird"), Some("unknown"));
        assert_eq!(power_op_mode_token("1.5A"), Some("typec_1_5a"));
        assert_eq!(power_op_mode_token("3.0A"), Some("typec_3_0a"));
        assert_eq!(power_op_mode_token("default"), Some("default"));
        assert_eq!(power_op_mode_token("5A"), Some("unknown"));
        assert_eq!(power_op_mode_token(""), None);
        assert_eq!(orientation_token("reverse"), Some("reverse"));
        assert_eq!(orientation_token("unknown"), None);
        assert_eq!(orientation_token(""), None);
        assert_eq!(orientation_token("sideways"), Some("unknown"));
        assert_eq!(
            billboard_state_token(AltModeState::NotAttempted),
            "not_attempted"
        );
        assert_eq!(
            billboard_state_token(AltModeState::UnspecifiedError),
            "unspecified_error"
        );
        assert_eq!(billboard_failure_token("no_battery"), "no_battery");
        assert_eq!(billboard_failure_token("other"), "unknown");
        assert_eq!(partner_ufp_type_token(ProductType::Hub), Some("hub"));
        assert_eq!(
            partner_ufp_type_token(ProductType::PassiveCable),
            Some("psd")
        );
        assert_eq!(partner_ufp_type_token(ProductType::Undefined), None);
        assert_eq!(
            partner_ufp_type_token(ProductType::PowerBrick),
            Some("unknown")
        );
        assert_eq!(partner_dfp_type_token(ProductType::Host), Some("host"));
        assert_eq!(
            partner_dfp_type_token(ProductType::Peripheral),
            Some("unknown")
        );
        assert_eq!(partner_dfp_type_token(ProductType::Undefined), None);
    }
}
