//! USB Ethernet adapters from `/sys/class/net`.
//!
//! [`Sysfs::usb_net_adapters`] walks `class/net` and keeps only the
//! interfaces that belong to a USB device (see [`crate::net`] for the join
//! rule). Qualification reads link **text** only and never follows the
//! interface's `device` link: its target's last component names the
//! device (`2-1:1.0`), and the bus comes from the USB bus's own listing,
//! `bus/usb/devices/<name>/subsystem` under this root. On `/sys` the
//! `device` link is relative (`../../../2-1:1.0`); on a fixture it may be
//! absolute or dangling. Either way only its text is read, so a
//! `--sysfs-root` never reaches a host path through it. A
//! `--capture-sysfs` capture has no `class/net` (D-20, see
//! [`Sysfs::capture_into`]), so it lists no adapter.
//!
//! Exclusions: a `wireless/` directory or a `phy80211` link marks a Wi-Fi
//! interface (a USB Wi-Fi dongle included); a `device` link to anything but
//! a USB interface directory marks a PCIe, platform or Thunderbolt NIC; no
//! `device` link at all marks a virtual one (bridge, veth, docker).
//!
//! With the `ethtool` feature, and only on a live root
//! ([`Sysfs::is_live`]), each qualifying adapter's `adapter_max_mbps` and
//! `advertised_max_mbps` come from an unprivileged generic-netlink
//! link-mode query (`sysfs/ethtool.rs`). Without the feature, on a
//! `--sysfs-root` or a fixture, both stay `None`, so fixture output never
//! depends on the host.
//!
//! Assumption (A4): every USB network driver binds its netdev to a USB
//! **interface** (`2-1:1.0`). A driver that binds it to the USB device
//! directory (`2-1`) instead gets no `network` section. Only human UAT on
//! real adapters confirms the assumption.

use std::path::Path;

use crate::net::NetAdapter;

use super::reader::{self, Sysfs};

/// `ARPHRD_ETHER`: the `type` of an Ethernet netdev.
const ARPHRD_ETHER: i64 = 1;

impl Sysfs {
    /// Every USB-backed Ethernet interface under this root's
    /// `class/net`, sorted by interface name.
    ///
    /// Returns an empty `Vec` when the directory is missing. Never panics:
    /// an unreadable value leaves its field `None`. With the `ethtool`
    /// feature on a live root, each adapter's link-mode maxima are filled
    /// too.
    pub fn usb_net_adapters(&self) -> Vec<NetAdapter> {
        let usb_devices = self.usb_devices_dir();
        let mut out: Vec<NetAdapter> = reader::subdirs(self.root().join("class/net"))
            .iter()
            .filter_map(|dir| read_adapter(dir, &usb_devices))
            .collect();
        out.sort_by(|a, b| a.ifname.cmp(&b.ifname));
        #[cfg(feature = "ethtool")]
        if self.is_live() {
            for a in &mut out {
                if let Some(modes) = super::ethtool::link_modes(&a.ifname) {
                    a.adapter_max_mbps = modes.supported_max_mbps;
                    a.advertised_max_mbps = modes.advertised_max_mbps;
                }
            }
        }
        out
    }
}

/// One `class/net/<if>` directory as a [`NetAdapter`], or `None` when it
/// does not qualify as a USB Ethernet interface. `usb_devices` is the
/// root's `bus/usb/devices`.
fn read_adapter(dir: &Path, usb_devices: &Path) -> Option<NetAdapter> {
    let ifname = dir.file_name()?.to_string_lossy().into_owned();
    if reader::read_int(dir.join("type")) != Some(ARPHRD_ETHER) {
        return None;
    }
    // `read_link` rather than `path_exists` for `phy80211`: a dangling
    // link still marks a Wi-Fi interface.
    if reader::path_exists(dir.join("wireless"))
        || reader::read_link(dir.join("phy80211")).is_some()
    {
        return None;
    }
    let device = reader::link_target_name(&reader::read_link(dir.join("device"))?)?;
    let usb_bus_port = usb_interface_parent(&device)?;
    if reader::resolve_link(usb_devices.join(&device).join("subsystem")).as_deref() != Some("usb") {
        return None;
    }
    let stats = dir.join("statistics");
    let speed_mbps = fold_speed(reader::read_int(dir.join("speed")));
    Some(NetAdapter {
        ifname,
        usb_bus_port: usb_bus_port.to_string(),
        speed_mbps,
        duplex: fold_duplex(speed_mbps, reader::read_attr(dir.join("duplex"))),
        carrier: fold_carrier(reader::read_int(dir.join("carrier"))),
        operstate: fold_token(reader::read_attr(dir.join("operstate"))),
        rx_errors: fold_counter(reader::read_attr(stats.join("rx_errors"))),
        tx_errors: fold_counter(reader::read_attr(stats.join("tx_errors"))),
        adapter_max_mbps: None,
        advertised_max_mbps: None,
    })
}

/// The USB device of an interface directory name `<bus_port>:<c>.<i>`
/// (`2-1:1.0` gives `2-1`); `None` for anything else.
fn usb_interface_parent(name: &str) -> Option<&str> {
    let (bus_port, iface) = name.split_once(':')?;
    let (config, number) = iface.split_once('.')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (super::typec::is_bus_port_name(bus_port) && digits(config) && digits(number))
        .then_some(bus_port)
}

/// `speed`: a positive value is the link speed; `-1`, `0`, garbage or an
/// unreadable file is no speed.
fn fold_speed(raw: Option<i64>) -> Option<u32> {
    raw.filter(|&v| v > 0)
        .map(|v| u32::try_from(v).unwrap_or(u32::MAX))
}

/// `duplex` / `operstate`: the kernel's `unknown` is no value.
fn fold_token(raw: Option<String>) -> Option<String> {
    raw.filter(|s| s != "unknown")
}

/// `duplex`: only with a negotiated link. Without one, `r8152` still
/// reports `half` from its PHY registers (seen on an RTL8153 with no cable),
/// which describes no link at all.
fn fold_duplex(speed_mbps: Option<u32>, raw: Option<String>) -> Option<String> {
    speed_mbps.and(fold_token(raw))
}

/// `carrier`: `1` up, `0` down, anything else unknown.
fn fold_carrier(raw: Option<i64>) -> Option<bool> {
    match raw {
        Some(1) => Some(true),
        Some(0) => Some(false),
        _ => None,
    }
}

/// An error counter (a kernel `u64`), saturating at `u32::MAX`.
fn fold_counter(raw: Option<String>) -> Option<u32> {
    let v: u64 = raw?.parse().ok()?;
    Some(u32::try_from(v).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interface_names_give_their_usb_device() {
        assert_eq!(usb_interface_parent("2-1:1.0"), Some("2-1"));
        assert_eq!(usb_interface_parent("3-2.4.1:2.13"), Some("3-2.4.1"));
        for name in [
            "2-1",          // a USB device directory (A4)
            "0000:26:00.0", // PCIe
            "usb2",         // a root hub
            "2-1:1",        // no interface number
            "2-1:a.0",
            "2-1:1.",
            ":1.0",
            "x-1:1.0",
            "",
        ] {
            assert_eq!(usb_interface_parent(name), None, "{name:?}");
        }
    }

    #[test]
    fn speed_folds_no_link_and_garbage_to_none() {
        assert_eq!(fold_speed(Some(2500)), Some(2500));
        assert_eq!(fold_speed(Some(10)), Some(10));
        assert_eq!(fold_speed(Some(-1)), None);
        assert_eq!(fold_speed(Some(0)), None);
        assert_eq!(fold_speed(None), None);
        assert_eq!(fold_speed(Some(i64::MAX)), Some(u32::MAX));
    }

    #[test]
    fn tokens_fold_unknown_to_none() {
        assert_eq!(fold_token(Some("full".into())).as_deref(), Some("full"));
        assert_eq!(fold_token(Some("half".into())).as_deref(), Some("half"));
        assert_eq!(
            fold_token(Some("lowerlayerdown".into())).as_deref(),
            Some("lowerlayerdown")
        );
        assert_eq!(fold_token(Some("unknown".into())), None);
        assert_eq!(fold_token(None), None);
    }

    #[test]
    fn duplex_needs_a_link_speed() {
        assert_eq!(
            fold_duplex(Some(1000), Some("full".into())).as_deref(),
            Some("full")
        );
        assert_eq!(fold_duplex(Some(1000), Some("unknown".into())), None);
        assert_eq!(fold_duplex(None, Some("half".into())), None);
        assert_eq!(fold_duplex(Some(100), None), None);
    }

    #[test]
    fn carrier_is_one_or_zero() {
        assert_eq!(fold_carrier(Some(1)), Some(true));
        assert_eq!(fold_carrier(Some(0)), Some(false));
        assert_eq!(fold_carrier(Some(2)), None);
        assert_eq!(fold_carrier(Some(-1)), None);
        assert_eq!(fold_carrier(None), None);
    }

    #[test]
    fn counters_saturate() {
        assert_eq!(fold_counter(Some("0".into())), Some(0));
        assert_eq!(fold_counter(Some("17".into())), Some(17));
        assert_eq!(fold_counter(Some("4294967295".into())), Some(u32::MAX));
        assert_eq!(fold_counter(Some("4294967296".into())), Some(u32::MAX));
        assert_eq!(
            fold_counter(Some("18446744073709551615".into())),
            Some(u32::MAX)
        );
        assert_eq!(fold_counter(Some("-1".into())), None);
        assert_eq!(fold_counter(Some("garbage".into())), None);
        assert_eq!(fold_counter(None), None);
    }
}
