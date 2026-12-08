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
//! `sysfs/net.rs` (`Sysfs::usb_net_adapters`, `sysfs` feature).

use serde::Serialize;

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
    /// `unknown` and an unreadable file both fold to `None`.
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
    /// `ethtool` probe fills it; `None` otherwise.
    pub adapter_max_mbps: Option<u32>,
    /// The adapter's best **advertised** link mode in Mbps. Only the NET-02
    /// `ethtool` probe fills it; `None` otherwise.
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
pub fn pick_for_usb<'a>(adapters: &'a [NetAdapter], bus_port: &str) -> Option<&'a NetAdapter> {
    adapters.iter().find(|a| a.usb_bus_port == bus_port)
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
}
