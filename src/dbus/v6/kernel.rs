//! The Devices6 `kernel` section (DBUS-V6-DESIGN-SPEC section 5, kernel
//! rows): workarounds the kernel applies to a USB device.
//!
//! `quirks` is an `as` of table 4.24 tokens, ascending by bit, from the
//! same [`crate::usb::UsbDevice::quirk_names`] the CLI and Devices5 use.
//! Every USB entry carries the key, an empty list when the kernel applied
//! no quirk. A name outside the table is the table's `unknown` row, never
//! sent raw.
//!
//! `over_current_count` (`u`) is the number of over-current events the
//! USB entry's hub port reported since the connection was first seen,
//! published on USB entries whose hub port counter is readable (0
//! included). It comes from [`DeviceSummary::fault`], so it is present only
//! where fault tracking runs (the daemon).
//!
//! `reenumeration_count` (`u`) is the number of re-enumeration events
//! while the port's partner stayed attached: refreshes in which at least
//! one device behind the partner came back with a new device number (a
//! dock whose devices all renumber together is one event). It is the only
//! key a Type-C port carries, and only a port with a partner, while fault
//! tracking runs (0 included); every other entry without a USB device has
//! no `kernel` section.

use super::{put, SectionMap};
use crate::summary::{BuildContext, DeviceSummary};

/// Build the `kernel` section of `s`: USB device and hub entries, and
/// Type-C ports with a partner while fault tracking runs.
pub(super) fn kernel(
    s: &DeviceSummary,
    _ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    let Some(dev) = s.usb_device.as_ref() else {
        return typec_port_kernel(s);
    };
    let quirks: Vec<String> = dev
        .quirk_names()
        .iter()
        .map(|name| quirk_token(name))
        .collect();
    let mut map = SectionMap::new();
    put(&mut map, "quirks", quirks);
    if let Some(n) = s.fault.and_then(|f| f.over_current_count) {
        put(&mut map, "over_current_count", n);
    }
    Some(("kernel", map))
}

/// The `kernel` section of a Type-C port: only `reenumeration_count`, and
/// only on a port with a partner and a fault hint (D-10).
fn typec_port_kernel(s: &DeviceSummary) -> Option<(&'static str, SectionMap)> {
    let port = s.typec_port.as_ref()?;
    port.partner.as_ref()?;
    let hint = s.fault?;
    let mut map = SectionMap::new();
    put(&mut map, "reenumeration_count", hint.reenumeration_count);
    Some(("kernel", map))
}

/// Spec table 4.24, from a [`crate::usb::quirk_names`] name. A bit this
/// build has no name for (`bit<N>`) becomes `bit_<N>`; anything else
/// outside the table is the table's `unknown` row.
pub(super) fn quirk_token(name: &str) -> String {
    let token = match name {
        "STRING_FETCH_255" => "string_fetch_255",
        "RESET_RESUME" => "reset_resume",
        "NO_SET_INTF" => "no_set_intf",
        "CONFIG_INTF_STRINGS" => "config_intf_strings",
        "RESET" => "reset",
        "HONOR_BNUMINTERFACES" => "honor_bnuminterfaces",
        "DELAY_INIT" => "delay_init",
        "LINEAR_UFRAME_INTR_BINTERVAL" => "linear_uframe_intr_binterval",
        "DEVICE_QUALIFIER" => "device_qualifier",
        "IGNORE_REMOTE_WAKEUP" => "ignore_remote_wakeup",
        "NO_LPM" => "no_lpm",
        "LINEAR_FRAME_INTR_BINTERVAL" => "linear_frame_intr_binterval",
        "DISCONNECT_SUSPEND" => "disconnect_suspend",
        "DELAY_CTRL_MSG" => "delay_ctrl_msg",
        "HUB_SLOW_RESET" => "hub_slow_reset",
        "ENDPOINT_IGNORE" => "endpoint_ignore",
        "SHORT_SET_ADDRESS_REQ_TIMEOUT" => "short_set_address_req_timeout",
        "NO_BOS" => "no_bos",
        "FORCE_ONE_CONFIG" => "force_one_config",
        other => {
            return other
                .strip_prefix("bit")
                .and_then(|n| n.parse::<u32>().ok())
                .filter(|&bit| bit < u32::BITS)
                .map_or_else(|| "unknown".to_string(), |bit| format!("bit_{bit}"));
        }
    };
    token.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fault::FaultHint;
    use crate::typec::{TypeCPartner, TypeCPort};
    use crate::usb::{quirk_names, UsbDevice, USB_QUIRK_NO_BOS, USB_QUIRK_NO_LPM};
    use zbus::zvariant::Value;

    fn quirks_of(quirks: u32) -> Value<'static> {
        let s = DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "1-1".into(),
            quirks,
            ..Default::default()
        });
        let (name, map) = kernel(&s, &BuildContext::default()).unwrap();
        assert_eq!(name, "kernel");
        map["quirks"].try_clone().unwrap().into()
    }

    fn strings(v: &[&str]) -> Value<'static> {
        Value::from(v.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn quirks_are_tokens_ascending_by_bit() {
        assert_eq!(
            quirks_of(USB_QUIRK_NO_BOS | USB_QUIRK_NO_LPM | (1 << 19)),
            strings(&["no_lpm", "no_bos", "bit_19"])
        );
    }

    #[test]
    fn no_quirk_is_an_empty_list_and_a_port_has_no_section() {
        assert_eq!(quirks_of(0), strings(&[]));
        let port = DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None);
        assert!(kernel(&port, &BuildContext::default()).is_none());
    }

    fn usb_with_fault(hint: Option<FaultHint>) -> DeviceSummary {
        let mut s = DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "1-1".into(),
            ..Default::default()
        });
        s.fault = hint;
        s
    }

    #[test]
    fn over_current_count_is_published_only_with_a_readable_counter() {
        let s = usb_with_fault(Some(FaultHint {
            over_current_count: Some(3),
            reenumeration_count: 0,
        }));
        let (_, map) = kernel(&s, &BuildContext::default()).unwrap();
        assert!(map.contains_key("quirks"));
        assert_eq!(
            u32::try_from(map["over_current_count"].try_clone().unwrap()).unwrap(),
            3
        );

        for hint in [
            None,
            Some(FaultHint {
                over_current_count: None,
                reenumeration_count: 0,
            }),
        ] {
            let (_, map) = kernel(&usb_with_fault(hint), &BuildContext::default()).unwrap();
            assert!(map.contains_key("quirks"));
            assert!(!map.contains_key("over_current_count"), "{hint:?}");
        }
    }

    #[test]
    fn reenumeration_count_is_published_on_a_port_with_a_partner() {
        let with_partner = TypeCPort {
            partner: Some(TypeCPartner::default()),
            ..Default::default()
        };
        let mut port = DeviceSummary::from_typec_port(&with_partner, None, None, None);
        port.fault = Some(FaultHint {
            over_current_count: None,
            reenumeration_count: 1,
        });
        let (name, map) = kernel(&port, &BuildContext::default()).unwrap();
        assert_eq!(name, "kernel");
        assert_eq!(map.len(), 1, "only reenumeration_count");
        assert_eq!(
            u32::try_from(map["reenumeration_count"].try_clone().unwrap()).unwrap(),
            1
        );
        // 0 is published too: the port is being watched.
        port.fault = Some(FaultHint::default());
        let (_, map) = kernel(&port, &BuildContext::default()).unwrap();
        assert_eq!(
            u32::try_from(map["reenumeration_count"].try_clone().unwrap()).unwrap(),
            0
        );

        // No hint (tracking off): no section.
        port.fault = None;
        assert!(kernel(&port, &BuildContext::default()).is_none());
        // No partner: no section, whatever the hint.
        let mut bare = DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None);
        bare.fault = Some(FaultHint::default());
        assert!(kernel(&bare, &BuildContext::default()).is_none());
    }

    #[test]
    fn every_known_bit_has_a_token_and_unmapped_names_are_unknown() {
        for name in quirk_names(u32::MAX) {
            let token = quirk_token(&name);
            assert_ne!(token, "unknown", "{name} unmapped");
            assert_eq!(token, token.to_ascii_lowercase());
        }
        assert_eq!(quirk_token("STRING_FETCH_255"), "string_fetch_255");
        assert_eq!(quirk_token("bit31"), "bit_31");
        assert_eq!(quirk_token("NEW_QUIRK"), "unknown");
        assert_eq!(quirk_token("bit"), "unknown");
        assert_eq!(quirk_token("bit99"), "unknown");
    }
}
