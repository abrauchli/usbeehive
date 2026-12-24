//! Thunderbolt / USB4 router data model.
//!
//! Plain-data type corresponding to entries under
//! `/sys/bus/thunderbolt/devices/`. Enumeration lives in the
//! `sysfs` module (feature `sysfs`).
//!
//! USB4 cannot be detected as a Type-C alternate mode — it's negotiated at
//! the USB-PD enter-mode layer and surfaces through the `thunderbolt`
//! subsystem instead. A router with `generation == 4` is the kernel's
//! signal that the link speaks the USB4 protocol (TBT4 is USB4 with Intel
//! branding); `generation == 3` is TBT3-only.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Serialize;

/// One entry under `/sys/bus/thunderbolt/devices/`.
///
/// The kernel publishes every router on every Thunderbolt / USB4 domain
/// here. Host adapters carry a `-0` route suffix (`0-0`, `1-0`, …) and
/// represent the local controller; non-host routers are devices reachable
/// through the host (`0-1`, `0-301`, …).
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct ThunderboltRouter {
    /// Absolute sysfs path of the router directory.
    pub sysfs_path: PathBuf,
    /// Kernel-assigned device name `"<domain>-<route>"`, the route in hex
    /// (kernel `"%u-%llx"`): `"0-0"` host, `"0-1"`, `"0-301"` behind it.
    pub route: String,
    /// Numeric domain index parsed from the route prefix.
    pub domain: u32,
    /// `true` when this router is a host adapter (route ends with `-0`).
    pub is_host: bool,
    /// Router generation. `1` = original Thunderbolt, `2` = TBT2, `3` = TBT3,
    /// `4` = USB4 (Intel markets this as Thunderbolt 4). `0` when unreadable.
    pub generation: u8,
    /// Vendor ID from the `vendor` attribute.
    pub vendor_id: u16,
    /// Device ID from the `device` attribute.
    pub device_id: u16,
    /// `vendor_name` attribute.
    pub vendor_name: String,
    /// `device_name` attribute.
    pub device_name: String,
    /// `unique_id` attribute — stable across reboots.
    pub unique_id: String,
    /// Regular files under the router directory, without the private ones
    /// (`key`, `unique_id`, `boot_acl`), which are never read into it.
    pub raw_attributes: BTreeMap<String, String>,
    /// Receive lane speed in Mbps per lane, from `rx_speed` (`"20.0 Gb/s"`).
    /// `None` when absent or unreadable: the host router has none.
    pub rx_lane_speed_mbps: Option<u32>,
    /// Transmit lane speed in Mbps per lane, from `tx_speed`.
    pub tx_lane_speed_mbps: Option<u32>,
    /// Receive lanes in use, from `rx_lanes` (1 single, 2 bonded).
    pub rx_lanes: Option<u32>,
    /// Transmit lanes in use, from `tx_lanes`.
    pub tx_lanes: Option<u32>,
    /// `authorized` attribute. `None` when absent, which is not `false`: the
    /// kernel hides it at the `nopcie` and `dponly` security levels, and an
    /// XDomain peer never has it.
    pub authorized: Option<bool>,
    /// `true` when the router has a `key` file (secure-connect level). Only
    /// its presence is checked; its content is never read.
    pub key_present: bool,
    /// `true` for an XDomain (host-to-host) peer rather than a router.
    pub xdomain: bool,
    /// The router's `usb4_port<N>` children, in adapter order. On a host
    /// router their `connector` link names the Type-C port behind lane
    /// adapter N.
    pub usb4_ports: Vec<Usb4Port>,
}

/// One `usb4_port<N>` child of a router (kernel
/// `Documentation/ABI/testing/sysfs-bus-thunderbolt`).
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct Usb4Port {
    /// The lane adapter number N from the directory name.
    pub adapter: u32,
    /// Basename of the `connector` link target (`"port0"`): the Type-C
    /// port wired to this adapter. `None` when the kernel has no link.
    pub connector: Option<String>,
}

/// Ceiling in Mbps of a router of `generation` (D-10): generation 1 gives
/// 10000, 2 gives 20000, 3 gives 40000. Generation 4 covers both USB4 v1
/// (40 Gbps) and v2 (80 Gbps), so it maps to 80000 only when a link in the
/// domain was seen at 40 Gb/s per lane (`lane_40g_seen`), and to `None`
/// otherwise (Pitfall 7: never 40000 blindly). Anything else is `None`.
pub fn tb_generation_ceiling_mbps(generation: u8, lane_40g_seen: bool) -> Option<u32> {
    match generation {
        1 => Some(10_000),
        2 => Some(20_000),
        3 => Some(40_000),
        4 if lane_40g_seen => Some(80_000),
        _ => None,
    }
}

impl ThunderboltRouter {
    /// `true` when this router negotiated the USB4 protocol
    /// (i.e. `generation >= 4`). TBT3-only routers return `false`.
    pub fn supports_usb4(&self) -> bool {
        self.generation >= 4
    }

    /// Aggregate receive link rate in Mbps: per-lane speed times lanes.
    /// `None` when either is unknown (or the product overflows).
    pub fn link_mbps(&self) -> Option<u32> {
        self.rx_lane_speed_mbps?.checked_mul(self.rx_lanes?)
    }

    /// [`tb_class`] of this router from its generation and rx lane speed.
    pub fn class(&self) -> Option<TbClass> {
        tb_class(self.generation, self.rx_lane_speed_mbps)
    }

    /// The English label of [`Self::class`] for this router
    /// ([`TbClass::label_for_generation`]).
    pub fn class_label(&self) -> Option<&'static str> {
        self.class()
            .map(|c| c.label_for_generation(self.generation))
    }
}

/// Per-lane Mbps from a kernel `rx_speed` / `tx_speed` value
/// (`"20.0 Gb/s\n"` gives `20000`). Anything else gives `None`, never a
/// panic: a missing unit, a non-number, a non-finite, zero, negative or
/// implausibly large (>= 1000 Gb/s) value.
pub fn parse_tb_lane_speed_mbps(raw: &str) -> Option<u32> {
    let num = raw.trim().strip_suffix("Gb/s")?.trim();
    let gbps: f64 = num.parse().ok()?;
    if !(gbps.is_finite() && gbps > 0.0 && gbps < 1000.0) {
        return None;
    }
    Some((gbps * 1000.0).round() as u32)
}

/// Thunderbolt / USB4 link class (DBUS-V6-DESIGN-SPEC 4.37).
///
/// A class, never a brand: USB4 at 40 Gbps is "Thunderbolt 4 class", but
/// only Intel certification makes a product Thunderbolt 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TbClass {
    /// Thunderbolt 1 or 2 (router generation 1 or 2).
    Legacy,
    /// 10 Gbps per lane.
    Gen2,
    /// 20 Gbps per lane (USB4 40 Gbps over two lanes, Thunderbolt 3/4 class).
    Gen3,
    /// 40 Gbps per lane (USB4 v2 80 Gbps, Thunderbolt 5 class).
    Gen4,
    /// A readable lane speed that matches none of the above.
    Unknown,
}

impl TbClass {
    /// English label. "Thunderbolt 4" and "Thunderbolt 5" only ever appear
    /// followed by "class".
    pub fn label(self) -> &'static str {
        match self {
            TbClass::Legacy => "Thunderbolt 1/2 class",
            TbClass::Gen2 => "USB4 20 Gbps class",
            TbClass::Gen3 => "USB4 40 Gbps (Thunderbolt 4 class)",
            TbClass::Gen4 => "USB4 80 Gbps (Thunderbolt 5 class)",
            TbClass::Unknown => "unknown class",
        }
    }

    /// [`Self::label`] for a router of `generation`. A generation 3 router
    /// is Thunderbolt 3 only, not USB4 (the module docs): it reads
    /// "Thunderbolt 3 (40 Gbps) class", never "USB4" or "Thunderbolt 4". The
    /// token ([`TbClass`] itself) stays the lane speed's class; only the
    /// English changes. Generation 4 and a peer (generation 0) keep the USB4
    /// labels, and so do legacy and unknown classes.
    pub fn label_for_generation(self, generation: u8) -> &'static str {
        match (generation, self) {
            (3, TbClass::Gen2) => "Thunderbolt 3 (20 Gbps) class",
            (3, TbClass::Gen3) => "Thunderbolt 3 (40 Gbps) class",
            // A Thunderbolt 3 router has no 40 Gb/s lane: never "USB4 v2".
            (3, TbClass::Gen4) => "Thunderbolt 3 class",
            _ => self.label(),
        }
    }
}

/// Link class from a router `generation` and its per-lane speed in Mbps.
///
/// Generation 1 or 2 is [`TbClass::Legacy`] whatever the speed. Otherwise
/// the lane speed decides (generation 4 covers both USB4 v1 and v2, so it
/// never implies a speed): 10000, 20000 and 40000 map to Gen2, Gen3 and
/// Gen4, any other readable speed to [`TbClass::Unknown`], and no speed to
/// `None`. An XDomain peer (generation 0) is classed by speed alone.
pub fn tb_class(generation: u8, lane_mbps: Option<u32>) -> Option<TbClass> {
    if matches!(generation, 1 | 2) {
        return Some(TbClass::Legacy);
    }
    Some(match lane_mbps? {
        10_000 => TbClass::Gen2,
        20_000 => TbClass::Gen3,
        40_000 => TbClass::Gen4,
        _ => TbClass::Unknown,
    })
}

/// Sentinel for "the local system has at least one USB4-capable host
/// adapter AND at least one non-host router has negotiated USB4."
///
/// USB4 is link-local, and the kernel can tie a router to a Type-C port
/// through the host's `usb4_port<N>/connector`:
/// [`Topology::usb4_active`](crate::topology::Topology::usb4_active) answers
/// for one port that way. This is the system-wide signal it falls back on
/// for kernels that publish no such link, and what the frozen Devices5
/// property `transport.usb4` states.
pub fn system_has_usb4_link(routers: &[ThunderboltRouter]) -> bool {
    let host_supports = routers.iter().any(|r| r.is_host && r.supports_usb4());
    if !host_supports {
        return false;
    }
    routers.iter().any(|r| !r.is_host && r.supports_usb4())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn router(route: &str, is_host: bool, generation: u8) -> ThunderboltRouter {
        ThunderboltRouter {
            route: route.into(),
            is_host,
            generation,
            ..Default::default()
        }
    }

    #[test]
    fn supports_usb4_requires_generation_4() {
        assert!(router("0-0", true, 4).supports_usb4());
        assert!(!router("0-0", true, 3).supports_usb4());
        assert!(!router("0-0", true, 0).supports_usb4());
    }

    #[test]
    fn system_has_usb4_link_needs_both_sides() {
        // Just a USB4 host, no devices → no active link.
        assert!(!system_has_usb4_link(&[router("0-0", true, 4)]));
        // USB4 device but a TBT3-only host → no USB4 link (host can't drive it).
        assert!(!system_has_usb4_link(&[
            router("0-0", true, 3),
            router("0-1", false, 4),
        ]));
        // Both sides USB4 → link active.
        assert!(system_has_usb4_link(&[
            router("0-0", true, 4),
            router("0-1", false, 4),
        ]));
    }

    #[test]
    fn parse_tb_lane_speed_reads_kernel_text() {
        assert_eq!(parse_tb_lane_speed_mbps("20.0 Gb/s\n"), Some(20_000));
        assert_eq!(parse_tb_lane_speed_mbps("10.0 Gb/s"), Some(10_000));
        assert_eq!(parse_tb_lane_speed_mbps("40.0 Gb/s"), Some(40_000));
        for bad in [
            "",
            "fast",
            "-1.0 Gb/s",
            "NaN Gb/s",
            "inf Gb/s",
            "20.0",
            "0.0 Gb/s",
        ] {
            assert_eq!(parse_tb_lane_speed_mbps(bad), None, "{bad:?}");
        }
        assert_eq!(parse_tb_lane_speed_mbps("1e9 Gb/s"), None);
    }

    #[test]
    fn tb_class_from_generation_and_lane_speed() {
        assert_eq!(tb_class(1, Some(20_000)), Some(TbClass::Legacy));
        assert_eq!(tb_class(2, None), Some(TbClass::Legacy));
        assert_eq!(tb_class(3, Some(20_000)), Some(TbClass::Gen3));
        assert_eq!(tb_class(4, Some(40_000)), Some(TbClass::Gen4));
        assert_eq!(tb_class(4, Some(10_000)), Some(TbClass::Gen2));
        assert_eq!(tb_class(3, None), None);
        assert_eq!(tb_class(4, Some(12_345)), Some(TbClass::Unknown));
        assert_eq!(tb_class(0, Some(20_000)), Some(TbClass::Gen3));
    }

    #[test]
    fn tb_class_labels_never_claim_a_brand() {
        assert_eq!(TbClass::Gen3.label(), "USB4 40 Gbps (Thunderbolt 4 class)");
        for c in [
            TbClass::Legacy,
            TbClass::Gen2,
            TbClass::Gen3,
            TbClass::Gen4,
            TbClass::Unknown,
        ] {
            let l = c.label();
            for brand in ["Thunderbolt 4", "Thunderbolt 5"] {
                if let Some(i) = l.find(brand) {
                    assert!(l[i + brand.len()..].starts_with(" class"), "{l}");
                }
            }
        }
    }

    #[test]
    fn a_generation_3_router_is_labeled_thunderbolt_3_never_usb4() {
        let mut r = router("0-1", false, 3);
        r.rx_lane_speed_mbps = Some(20_000);
        assert_eq!(r.class_label(), Some("Thunderbolt 3 (40 Gbps) class"));
        r.rx_lane_speed_mbps = Some(10_000);
        assert_eq!(r.class_label(), Some("Thunderbolt 3 (20 Gbps) class"));
        // The token's class does not change, only the English.
        assert_eq!(r.class(), Some(TbClass::Gen2));
        for (generation, lane, label) in [
            (4, 20_000, "USB4 40 Gbps (Thunderbolt 4 class)"),
            (4, 10_000, "USB4 20 Gbps class"),
            (4, 40_000, "USB4 80 Gbps (Thunderbolt 5 class)"),
            (0, 20_000, "USB4 40 Gbps (Thunderbolt 4 class)"),
            (2, 20_000, "Thunderbolt 1/2 class"),
        ] {
            let mut r = router("0-1", false, generation);
            r.rx_lane_speed_mbps = Some(lane);
            assert_eq!(r.class_label(), Some(label), "gen {generation} {lane}");
        }
        // Whatever the speed, a generation 3 router never reads USB4 or
        // Thunderbolt 4/5.
        for lane in [10_000, 20_000, 40_000, 12_345] {
            let mut r = router("0-1", false, 3);
            r.rx_lane_speed_mbps = Some(lane);
            let l = r.class_label().unwrap();
            for banned in ["USB4", "Thunderbolt 4", "Thunderbolt 5"] {
                assert!(!l.contains(banned), "{l}");
            }
        }
    }

    #[test]
    fn link_mbps_multiplies_lane_speed_by_lanes() {
        let mut r = router("0-1", false, 3);
        assert_eq!(r.link_mbps(), None);
        r.rx_lane_speed_mbps = Some(20_000);
        assert_eq!(r.link_mbps(), None);
        r.rx_lanes = Some(2);
        assert_eq!(r.link_mbps(), Some(40_000));
        r.rx_lane_speed_mbps = Some(u32::MAX);
        assert_eq!(r.link_mbps(), None);
    }

    #[test]
    fn generation_ceiling_never_guesses_generation_4() {
        assert_eq!(tb_generation_ceiling_mbps(1, false), Some(10_000));
        assert_eq!(tb_generation_ceiling_mbps(2, false), Some(20_000));
        assert_eq!(tb_generation_ceiling_mbps(3, false), Some(40_000));
        assert_eq!(tb_generation_ceiling_mbps(3, true), Some(40_000));
        assert_eq!(tb_generation_ceiling_mbps(4, false), None);
        assert_eq!(tb_generation_ceiling_mbps(4, true), Some(80_000));
        assert_eq!(tb_generation_ceiling_mbps(0, true), None);
        assert_eq!(tb_generation_ceiling_mbps(5, true), None);
    }

    #[test]
    fn system_has_usb4_link_ignores_tbt3_partner_under_usb4_host() {
        // Backwards-compat dock — TBT3 partner on a USB4 host. Link runs at
        // TBT3, not USB4.
        assert!(!system_has_usb4_link(&[
            router("0-0", true, 4),
            router("0-1", false, 3),
        ]));
    }
}
