//! The netdev behind a USB Ethernet adapter, feeding the `network` verdict family.
//! Only Ethernet interfaces (`type` 1, not wireless) whose `device` is a USB interface directory
//! join, to that USB device. Pure model; sysfs reads live in `sysfs/net.rs`.

pub mod ethtool;

use std::time::{Duration, Instant};

use serde::Serialize;

/// Re-read interval while a USB network adapter is present.
pub const NET_REFRESH_INTERVAL: Duration = Duration::from_secs(5);

/// The kernel sends no uevent for carrier or speed changes, so request a timer refresh while a USB
/// adapter is present.
pub fn next_refresh(adapters: &[NetAdapter], now: Instant) -> Option<Instant> {
    (!adapters.is_empty()).then(|| now + NET_REFRESH_INTERVAL)
}

/// One USB-backed Ethernet interface; anything unreadable is `None` (a down interface refuses
/// `speed`, `duplex`, `carrier`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NetAdapter {
    /// Kernel interface name (`enp0s20f0u1`, `enx…`, `eth0`). User-settable,
    /// so renderers escape it.
    pub ifname: String,
    /// `bus_port` of the interface's USB device (`2-1`, `3-2.4`).
    pub usb_bus_port: String,
    /// `speed` in Mbps; `None` for `-1`, `0` (no link) or a refused read.
    pub speed_mbps: Option<u32>,
    /// `full` or `half`; `None` for `unknown`, unreadable or no link.
    pub duplex: Option<String>,
    /// `carrier`; `None` when refused (interface down).
    pub carrier: Option<bool>,
    /// RFC 2863 operstate token; the kernel's `unknown` is `None`.
    pub operstate: Option<String>,
    /// Receive errors (`statistics/rx_errors`), saturating at `u32::MAX`.
    pub rx_errors: Option<u32>,
    /// Transmit errors (`statistics/tx_errors`), saturating at `u32::MAX`.
    pub tx_errors: Option<u32>,
    /// Best supported link mode in Mbps from the `ethtool` probe; the manager keeps the last value
    /// across a failed probe.
    pub adapter_max_mbps: Option<u32>,
    /// Best advertised link mode in Mbps, kept like `adapter_max_mbps`.
    pub advertised_max_mbps: Option<u32>,
}

impl NetAdapter {
    /// Speed as `2.5 Gbps` or `100 Mbps`; `None` when unknown.
    pub fn speed_label(&self) -> Option<String> {
        self.speed_mbps.map(crate::bos::rate_str)
    }
}

/// The adapter of USB device `bus_port`; among several the pick is deterministic: carrier up, then
/// speed, then ifname.
pub fn pick_for_usb<'a>(adapters: &'a [NetAdapter], bus_port: &str) -> Option<&'a NetAdapter> {
    adapters
        .iter()
        .filter(|a| a.usb_bus_port == bus_port)
        .min_by(|a, b| {
            let up = |n: &NetAdapter| n.carrier == Some(true);
            up(b)
                .cmp(&up(a))
                .then_with(|| b.speed_mbps.cmp(&a.speed_mbps))
                .then_with(|| a.ifname.cmp(&b.ifname))
        })
}

/// Spec table 4.33; the kernel's `unknown` publishes no key.
pub(crate) fn duplex_token(kernel: &str) -> Option<&'static str> {
    match kernel {
        "full" => Some("full"),
        "half" => Some("half"),
        "" | "unknown" => None,
        _ => Some("unknown"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(ifname: &str, bus_port: &str, speed: Option<u32>) -> NetAdapter {
        NetAdapter {
            ifname: ifname.into(),
            usb_bus_port: bus_port.into(),
            speed_mbps: speed,
            carrier: Some(true),
            ..Default::default()
        }
    }

    #[test]
    fn next_refresh_only_while_an_adapter_is_present() {
        let now = Instant::now();
        assert_eq!(NET_REFRESH_INTERVAL, Duration::from_secs(5));
        assert_eq!(next_refresh(&[], now), None);
        assert_eq!(
            next_refresh(&[adapter("e", "2-1", None)], now),
            Some(now + Duration::from_secs(5))
        );
    }

    #[test]
    fn speed_label_uses_rate_prose() {
        assert_eq!(
            adapter("e", "2-1", Some(2500)).speed_label().as_deref(),
            Some("2.5 Gbps")
        );
        assert_eq!(
            adapter("e", "2-1", Some(1000)).speed_label().as_deref(),
            Some("1 Gbps")
        );
        assert_eq!(
            adapter("e", "2-1", Some(100)).speed_label().as_deref(),
            Some("100 Mbps")
        );
        assert_eq!(adapter("e", "2-1", None).speed_label(), None);
    }

    #[test]
    fn pick_for_usb_matches_bus_port_exactly() {
        let list = [
            adapter("a", "2-1", Some(1000)),
            adapter("b", "2-1.1", Some(1000)),
        ];
        assert_eq!(
            pick_for_usb(&list, "2-1").map(|a| a.ifname.as_str()),
            Some("a")
        );
        assert_eq!(
            pick_for_usb(&list, "2-1.1").map(|a| a.ifname.as_str()),
            Some("b")
        );
        assert!(pick_for_usb(&list, "2-2").is_none());
        assert!(pick_for_usb(&[], "2-1").is_none());
    }

    /// Picks `bus_port`'s adapter from `list` in both input orders and
    /// checks they agree.
    fn pick_both_orders(list: &[NetAdapter]) -> String {
        let mut rev = list.to_vec();
        rev.reverse();
        let a = pick_for_usb(list, "2-1").map(|a| a.ifname.clone());
        let b = pick_for_usb(&rev, "2-1").map(|a| a.ifname.clone());
        assert_eq!(a, b, "pick depends on input order");
        a.unwrap_or_default()
    }

    #[test]
    fn pick_for_usb_is_deterministic() {
        // Carrier up beats a faster link that is down.
        let mut down = adapter("a", "2-1", Some(2500));
        down.carrier = Some(false);
        let up = adapter("b", "2-1", Some(100));
        assert_eq!(pick_both_orders(&[down.clone(), up.clone()]), "b");

        // Unknown carrier counts as not up.
        let mut unknown = adapter("a", "2-1", Some(2500));
        unknown.carrier = None;
        assert_eq!(pick_both_orders(&[unknown, up.clone()]), "b");

        // Both up: the higher speed; a known speed beats an unknown one.
        let fast = adapter("z", "2-1", Some(1000));
        assert_eq!(pick_both_orders(&[up.clone(), fast.clone()]), "z");
        let none = adapter("a", "2-1", None);
        assert_eq!(pick_both_orders(&[none, up]), "b");

        // Same carrier and speed: the smaller ifname.
        let x = adapter("enp0s20f0u1i2", "2-1", Some(1000));
        let y = adapter("enp0s20f0u1i1", "2-1", Some(1000));
        assert_eq!(pick_both_orders(&[x, y, fast]), "enp0s20f0u1i1");
    }
}
