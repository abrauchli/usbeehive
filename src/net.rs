//! USB network adapters: the Linux netdev behind a USB Ethernet adapter.
//!
//! A [`NetAdapter`] holds what the kernel publishes under
//! `/sys/class/net/<ifname>` for one USB-backed Ethernet interface: link
//! speed, duplex, carrier, operational state and error counters. It is
//! attached to its USB device's summary as
//! [`crate::DeviceSummary::network`], which feeds the `network` verdict
//! family (`usb_link_limits`: the Ethernet link is faster than the USB link
//! carrying it).
//!
//! The join rule: an interface qualifies when its `type` is 1 (Ethernet),
//! it has no `wireless/` directory and no `phy80211` link, and its `device`
//! link names a USB **interface** directory (`<bus_port>:<config>.<iface>`,
//! such as `2-1:1.0`) whose `subsystem` is `usb`. The adapter then belongs
//! to the USB device `<bus_port>` (`2-1`). Wireless, PCIe, Thunderbolt,
//! virtual (bridge, veth, docker) and non-Ethernet interfaces join nothing.
//!
//! This module is the pure model. Every sysfs read lives in
//! `sysfs/net.rs` (`Sysfs::usb_net_adapters`, `sysfs` feature). The
//! [`ethtool`] submodule encodes and decodes the generic-netlink link-mode
//! query behind the `ethtool` feature; it is always built so its tests run
//! on byte fixtures.

pub mod ethtool;

use std::time::{Duration, Instant};

use serde::Serialize;

/// How often the daemon re-reads the snapshot while a USB network adapter
/// is present (D-13): about 5 s, so a carrier or Ethernet speed change
/// reaches Devices6 within that time.
pub const NET_REFRESH_INTERVAL: Duration = Duration::from_secs(5);

/// The next timer refresh a watch loop should request, given the adapters
/// of the latest snapshot: `now + NET_REFRESH_INTERVAL` when there is at
/// least one, `None` otherwise.
///
/// The kernel sends no uevent when an Ethernet link's carrier or speed
/// changes (only on add, remove and rename), so without this wake the
/// `network` facts and the `usb_link_limits` verdict would stay stale until
/// the next USB event. `adapters` is a snapshot's `net_adapters`, which
/// holds only USB-qualified Ethernet interfaces: PCIe, wireless and virtual
/// NICs never start the timer.
pub fn next_refresh(adapters: &[NetAdapter], now: Instant) -> Option<Instant> {
    (!adapters.is_empty()).then(|| now + NET_REFRESH_INTERVAL)
}

/// One USB-backed Ethernet interface, as read from `/sys/class/net`.
///
/// Every value the kernel could not report is `None`, never `0` or `""`:
/// an interface that is administratively down refuses to read `speed`,
/// `duplex` and `carrier`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NetAdapter {
    /// Kernel interface name (`enp0s20f0u1`, `enx…`, `eth0`). User-settable,
    /// so renderers escape it.
    pub ifname: String,
    /// Bus-port name of the USB device the interface belongs to (`2-1`,
    /// `3-2.4`): the part before the `:` of its USB interface directory.
    pub usb_bus_port: String,
    /// Negotiated Ethernet link speed in Mbps (`speed`). `None` when the
    /// kernel reports `-1` or `0` (no link) or refuses the read.
    pub speed_mbps: Option<u32>,
    /// Negotiated duplex, the kernel token (`full`, `half`). The kernel's
    /// `unknown`, an unreadable file and any value without a known
    /// `speed_mbps` (no link) fold to `None`.
    pub duplex: Option<String>,
    /// Physical link present (`carrier`): `1` is `true`, `0` is `false`.
    /// `None` when the read is refused (interface administratively down) or
    /// the value is anything else.
    pub carrier: Option<bool>,
    /// RFC 2863 operational state, the kernel token (`up`, `down`,
    /// `dormant`, `lowerlayerdown`, …). The kernel's `unknown` folds to
    /// `None`.
    pub operstate: Option<String>,
    /// Receive errors (`statistics/rx_errors`), saturating at `u32::MAX`.
    pub rx_errors: Option<u32>,
    /// Transmit errors (`statistics/tx_errors`), saturating at `u32::MAX`.
    pub tx_errors: Option<u32>,
    /// The adapter's best **supported** link mode in Mbps. Only the NET-02
    /// `ethtool` probe fills it; `None` otherwise. A `DeviceManager` keeps
    /// the last probed value while the same adapter stays present, so one
    /// failed probe does not clear it.
    pub adapter_max_mbps: Option<u32>,
    /// The adapter's best **advertised** link mode in Mbps. Only the NET-02
    /// `ethtool` probe fills it; `None` otherwise. A `DeviceManager` keeps
    /// the last probed value while the same adapter stays present, so one
    /// failed probe does not clear it.
    pub advertised_max_mbps: Option<u32>,
}

impl NetAdapter {
    /// The Ethernet link speed in the CLI and D-Bus prose style (`2.5 Gbps`,
    /// `100 Mbps`); `None` when the speed is unknown.
    pub fn speed_label(&self) -> Option<String> {
        self.speed_mbps.map(crate::bos::rate_str)
    }
}

/// The adapter that belongs to the USB device `bus_port`, if any.
///
/// A dual-port adapter, or a phone exposing two network functions, carries
/// more than one interface on one USB device, but a summary holds one. The
/// pick is deterministic so a refresh never flips between them: carrier up
/// first, then the higher speed, then the lexically smaller ifname.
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

/// Devices6 `network.duplex`, spec table 4.33, from the kernel `duplex`; the kernel's own `unknown`
/// publishes no key.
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
