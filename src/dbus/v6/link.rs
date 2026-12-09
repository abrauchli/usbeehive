//! The Devices6 `link` section (DBUS-V6-DESIGN-SPEC section 5, link rows):
//! the negotiated USB link and what the device's BOS says it could do.
//!
//! Every enum goes through an explicit `match` to its section 4 token
//! (table 4.22). A key whose value is unknown is left out, never sent as
//! `""`, `0` or a sentinel (spec section 3, rule 4). Thunderbolt entries
//! carry the Thunderbolt link keys (`rx_lanes`, `tx_lanes`,
//! `rx_lane_speed_mbps`, `tx_lane_speed_mbps`, `tb_generation`, `tb_class`,
//! `xdomain`, table 4.37, and `authorized` when the kernel publishes it,
//! spec row 1000). The path ceilings `host_max_mbps` and `cable_max_mbps`
//! come from the data link ([`crate::datalink`]) on the entry attached to a
//! Type-C port.

use super::{put, SectionMap};
use crate::summary::{BuildContext, Category, DeviceSummary};
use crate::thunderbolt::{TbClass, ThunderboltRouter};

/// Build the `link` section of `s`.
///
/// Keys published today: `speed_mbps`, `usb_version`,
/// `capable_speed_mbps`, `capable_gen`, `capable_rx_lanes`,
/// `capable_tx_lanes`, `functional_floor_mbps`, `bos_suppressed` (every USB
/// entry, `false` when the kernel reads the BOS). Thunderbolt entries add
/// `rx_lanes`, `tx_lanes`, `rx_lane_speed_mbps`, `tx_lane_speed_mbps` (each
/// when the kernel publishes it), `tb_generation` (not on an XDomain peer),
/// `tb_class` (when a lane speed or a legacy generation classes it),
/// `xdomain` (always) and `authorized` (only when the kernel publishes the
/// attribute). The entry attached to a Type-C port adds
/// `host_max_mbps` and `cable_max_mbps` from its data link, each when
/// known. Type-C port entries carry no link facts, so their section is
/// empty (D-04: the data link lives on the attached entry).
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

    if let Some(r) = &s.tb_router {
        put_tb_link(&mut map, r);
    }

    if s.category != Category::TypeCPort {
        if let Some(v) = &s.data_link {
            for (key, value) in [
                ("host_max_mbps", v.ceilings.host),
                ("cable_max_mbps", v.ceilings.cable),
            ] {
                if let Some(value) = value.filter(|&m| m > 0) {
                    put(&mut map, key, value);
                }
            }
        }
    }

    Some(("link", map))
}

/// The Thunderbolt link keys of a router or XDomain peer entry.
fn put_tb_link(map: &mut SectionMap, r: &ThunderboltRouter) {
    for (key, value) in [
        ("rx_lanes", r.rx_lanes),
        ("tx_lanes", r.tx_lanes),
        ("rx_lane_speed_mbps", r.rx_lane_speed_mbps),
        ("tx_lane_speed_mbps", r.tx_lane_speed_mbps),
    ] {
        if let Some(v) = value {
            put(map, key, v);
        }
    }
    // Kernel `0` is unreadable, and an XDomain peer has no generation.
    if r.generation > 0 {
        put(map, "tb_generation", u32::from(r.generation));
    }
    if let Some(c) = r.class() {
        put(map, "tb_class", tb_class_token(c));
    }
    put(map, "xdomain", r.xdomain);
    // Only when the kernel publishes it: absent is not `false` (Pitfall 3).
    if let Some(a) = r.authorized {
        put(map, "authorized", a);
    }
}

/// Spec table 4.37.
pub(super) fn tb_class_token(c: TbClass) -> &'static str {
    match c {
        TbClass::Legacy => "legacy",
        TbClass::Gen2 => "gen2_class",
        TbClass::Gen3 => "gen3_class",
        TbClass::Gen4 => "gen4_class",
        TbClass::Unknown => "unknown",
    }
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
    use zbus::Variant;

    fn get<'a>(map: &'a SectionMap, key: &str) -> Option<&'a Variant<'static>> {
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
        assert_eq!(get(&map, "speed_mbps"), Some(&Variant::U32(480)));
        assert_eq!(get(&map, "usb_version"), Some(&Variant::from("3.2")));
        assert_eq!(get(&map, "capable_speed_mbps"), Some(&Variant::U32(5000)));
        assert_eq!(get(&map, "functional_floor_mbps"), Some(&Variant::U32(480)));
        assert_eq!(get(&map, "bos_suppressed"), Some(&Variant::Bool(false)));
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
        assert_eq!(get(&map, "bos_suppressed"), Some(&Variant::Bool(false)));

        let quirked = usb(480, None, USB_QUIRK_NO_BOS);
        let (_, map) = link(&quirked, &BuildContext::default()).unwrap();
        assert_eq!(get(&map, "bos_suppressed"), Some(&Variant::Bool(true)));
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

    fn tb(generation: u8, lane: Option<u32>, lanes: Option<u32>, xdomain: bool) -> DeviceSummary {
        DeviceSummary::from_thunderbolt_router_in(
            &ThunderboltRouter {
                route: "0-1".into(),
                generation,
                rx_lane_speed_mbps: lane,
                tx_lane_speed_mbps: lane,
                rx_lanes: lanes,
                tx_lanes: lanes,
                xdomain,
                ..Default::default()
            },
            &BuildContext::default(),
        )
    }

    #[test]
    fn thunderbolt_router_link_keys() {
        let (_, map) = link(
            &tb(3, Some(20_000), Some(2), false),
            &BuildContext::default(),
        )
        .unwrap();
        assert_eq!(get(&map, "rx_lanes"), Some(&Variant::U32(2)));
        assert_eq!(get(&map, "tx_lanes"), Some(&Variant::U32(2)));
        assert_eq!(get(&map, "rx_lane_speed_mbps"), Some(&Variant::U32(20_000)));
        assert_eq!(get(&map, "tx_lane_speed_mbps"), Some(&Variant::U32(20_000)));
        assert_eq!(get(&map, "tb_generation"), Some(&Variant::U32(3)));
        assert_eq!(get(&map, "tb_class"), Some(&Variant::from("gen3_class")));
        assert_eq!(get(&map, "xdomain"), Some(&Variant::Bool(false)));
        assert_eq!(get(&map, "speed_mbps"), Some(&Variant::U32(40_000)));
        // USB-only keys stay off a router.
        assert!(!map.contains_key("bos_suppressed"));
    }

    #[test]
    fn thunderbolt_unknown_facts_are_absent() {
        let (_, map) = link(&tb(3, None, None, false), &BuildContext::default()).unwrap();
        for key in [
            "rx_lanes",
            "rx_lane_speed_mbps",
            "tx_lane_speed_mbps",
            "tb_class",
            "speed_mbps",
        ] {
            assert!(!map.contains_key(key), "{key} must be absent");
        }
        assert_eq!(get(&map, "tb_generation"), Some(&Variant::U32(3)));

        let (_, map) = link(&tb(2, None, None, false), &BuildContext::default()).unwrap();
        assert_eq!(get(&map, "tb_class"), Some(&Variant::from("legacy")));

        // XDomain: classed by speed only, no generation key.
        let (_, map) = link(
            &tb(0, Some(20_000), Some(2), true),
            &BuildContext::default(),
        )
        .unwrap();
        assert_eq!(get(&map, "xdomain"), Some(&Variant::Bool(true)));
        assert!(!map.contains_key("tb_generation"));
        assert_eq!(get(&map, "tb_class"), Some(&Variant::from("gen3_class")));
    }

    #[test]
    fn path_ceilings_come_from_the_data_link_on_the_attached_entry() {
        let v = crate::datalink::classify(
            &crate::datalink::Ceilings {
                active: 5000,
                host: Some(10_000),
                cable: Some(5000),
                device: None,
                hub: None,
            },
            &crate::datalink::LinkPath::default(),
        );
        let mut s = usb(5000, None, 0);
        s.data_link = v.clone();
        let (_, map) = link(&s, &BuildContext::default()).unwrap();
        assert_eq!(get(&map, "host_max_mbps"), Some(&Variant::U32(10_000)));
        assert_eq!(get(&map, "cable_max_mbps"), Some(&Variant::U32(5000)));

        // Unknown ceilings are absent.
        let mut bare = usb(5000, None, 0);
        bare.data_link = crate::datalink::classify(
            &crate::datalink::Ceilings {
                active: 5000,
                ..Default::default()
            },
            &crate::datalink::LinkPath::default(),
        );
        let (_, map) = link(&bare, &BuildContext::default()).unwrap();
        assert!(!map.contains_key("host_max_mbps"));
        assert!(!map.contains_key("cable_max_mbps"));

        // The port keeps the outcome but publishes no ceilings.
        let mut port = DeviceSummary::from_typec_port(&TypeCPort::default(), None, None, None);
        port.data_link = v;
        let (_, map) = link(&port, &BuildContext::default()).unwrap();
        assert!(map.is_empty(), "{map:?}");
    }

    #[test]
    fn tb_class_tokens_follow_table_4_37() {
        assert_eq!(tb_class_token(TbClass::Legacy), "legacy");
        assert_eq!(tb_class_token(TbClass::Gen2), "gen2_class");
        assert_eq!(tb_class_token(TbClass::Gen3), "gen3_class");
        assert_eq!(tb_class_token(TbClass::Gen4), "gen4_class");
        assert_eq!(tb_class_token(TbClass::Unknown), "unknown");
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
