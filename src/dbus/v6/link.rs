//! The Devices6 `link` section (DBUS-V6-DESIGN-SPEC section 5, link rows):
//! the negotiated USB link and what the device's BOS says it could do.
//!
//! Every enum goes through an explicit `match` to its section 4 token
//! (table 4.22). A key whose value is unknown is left out, never sent as
//! `""`, `0` or a sentinel (spec section 3, rule 4). Thunderbolt link keys
//! (`rx_lanes`, `tb_generation`, ...) and the path ceilings
//! (`host_max_mbps`, `cable_max_mbps`, `authorized`) are Phase 5.

use super::{put, SectionMap};
use crate::summary::{BuildContext, DeviceSummary};

/// Build the `link` section of `s`.
///
/// Keys published today: `speed_mbps`, `usb_version`,
/// `capable_speed_mbps`, `capable_gen`, `capable_rx_lanes`,
/// `capable_tx_lanes`, `functional_floor_mbps`, `bos_suppressed` (every USB
/// entry, `false` when the kernel reads the BOS). Type-C port entries carry
/// no link facts today, so they get no section.
pub(super) fn link(
    s: &DeviceSummary,
    _ctx: &BuildContext<'_>,
) -> Option<(&'static str, SectionMap)> {
    let mut map = SectionMap::new();

    if s.link_speed_mbps > 0 {
        put(&mut map, "speed_mbps", s.link_speed_mbps);
    }
    if !s.usb_version.is_empty() {
        put(&mut map, "usb_version", s.usb_version.clone());
    }

    if let Some(a) = &s.data_rate {
        if a.capable_mbps > 0 {
            put(&mut map, "capable_speed_mbps", a.capable_mbps);
        }
        if let Some(token) = capable_gen_token(&a.capable_gen) {
            put(&mut map, "capable_gen", token);
        }
        if a.functional_floor_mbps > 0 {
            put(&mut map, "functional_floor_mbps", a.functional_floor_mbps);
        }
    }

    if let Some(dev) = &s.usb_device {
        if let Some((rx, tx)) = dev.bos.as_ref().and_then(|b| b.lane_counts()) {
            if rx > 0 {
                put(&mut map, "capable_rx_lanes", u32::from(rx));
            }
            if tx > 0 {
                put(&mut map, "capable_tx_lanes", u32::from(tx));
            }
        }
        // Same condition as the Devices5 `usb_bos_suppressed` flag, but a
        // known `false` is published (spec 3, rule 5).
        put(
            &mut map,
            "bos_suppressed",
            dev.bos.is_none() && dev.bos_suppressed_by_quirk(),
        );
    }

    Some(("link", map))
}

/// Spec table 4.22, from the SuperSpeedPlus sublink rollup
/// ([`crate::bos::BosDescriptors::gen_label`]). `None` for no capability;
/// a rollup outside the table is the table's `unknown` row.
pub(super) fn capable_gen_token(label: &str) -> Option<&'static str> {
    match label {
        "" => None,
        "Gen 1x1" => Some("gen1x1"),
        "Gen 1x2" => Some("gen1x2"),
        "Gen 2x1" => Some("gen2x1"),
        "Gen 2x2" => Some("gen2x2"),
        "Gen 3x1" => Some("gen3x1"),
        "Gen 3x2" => Some("gen3x2"),
        _ => Some("unknown"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typec::TypeCPort;
    use crate::usb::{UsbDevice, USB_QUIRK_NO_BOS};
    use zbus::zvariant::Value;

    fn get<'a>(map: &'a SectionMap, key: &str) -> Option<&'a Value<'static>> {
        map.get(key).map(|v| &**v)
    }

    /// BOS of a SuperSpeed device whose functional floor is High Speed.
    const BOS_SUPERSPEED: &[u8] = &[
        0x05, 0x0f, 0x16, 0x00, 0x02, //
        0x07, 0x10, 0x02, 0x06, 0x00, 0x00, 0x00, //
        0x0a, 0x10, 0x03, 0x02, 0x0e, 0x00, 0x02, 0x0a, 0xff, 0x07,
    ];

    fn usb(speed: u32, bos: Option<&[u8]>, quirks: u32) -> DeviceSummary {
        DeviceSummary::from_usb_device(&UsbDevice {
            bus_port: "1-1".into(),
            version: "3.20".into(),
            speed,
            bos: bos.and_then(crate::bos::parse),
            quirks,
            ..Default::default()
        })
    }

    #[test]
    fn superspeed_device_on_a_high_speed_link() {
        let s = usb(480, Some(BOS_SUPERSPEED), 0);
        let (name, map) = link(&s, &BuildContext::default()).unwrap();
        assert_eq!(name, "link");
        assert_eq!(get(&map, "speed_mbps"), Some(&Value::U32(480)));
        assert_eq!(get(&map, "usb_version"), Some(&Value::from("3.2")));
        assert_eq!(get(&map, "capable_speed_mbps"), Some(&Value::U32(5000)));
        assert_eq!(get(&map, "functional_floor_mbps"), Some(&Value::U32(480)));
        assert_eq!(get(&map, "bos_suppressed"), Some(&Value::Bool(false)));
        // No SuperSpeedPlus capability: no generation, no lane counts.
        for key in ["capable_gen", "capable_rx_lanes", "capable_tx_lanes"] {
            assert!(!map.contains_key(key), "{key} must be absent");
        }
    }

    #[test]
    fn no_bos_means_no_capability_keys_and_a_quirk_is_reported() {
        let plain = usb(480, None, 0);
        let (_, map) = link(&plain, &BuildContext::default()).unwrap();
        assert!(!map.contains_key("capable_speed_mbps"));
        assert_eq!(get(&map, "bos_suppressed"), Some(&Value::Bool(false)));

        let quirked = usb(480, None, USB_QUIRK_NO_BOS);
        let (_, map) = link(&quirked, &BuildContext::default()).unwrap();
        assert_eq!(get(&map, "bos_suppressed"), Some(&Value::Bool(true)));
    }

    #[test]
    fn unknown_speed_is_absent_and_a_typec_port_has_no_link_facts() {
        let s = usb(0, None, 0);
        let (_, map) = link(&s, &BuildContext::default()).unwrap();
        assert!(!map.contains_key("speed_mbps"));

        let port = DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None);
        let (_, map) = link(&port, &BuildContext::default()).unwrap();
        assert!(map.is_empty(), "{map:?}");
    }

    #[test]
    fn capable_gen_tokens_follow_table_4_22() {
        assert_eq!(capable_gen_token("Gen 1x1"), Some("gen1x1"));
        assert_eq!(capable_gen_token("Gen 2x2"), Some("gen2x2"));
        assert_eq!(capable_gen_token("Gen 3x2"), Some("gen3x2"));
        assert_eq!(capable_gen_token(""), None);
        // Unmapped: the table's `unknown` row, never the raw label.
        assert_eq!(capable_gen_token("Gen 2x4"), Some("unknown"));
    }
}
