//! USB Ethernet adapters from `/sys/class/net`.
//!
//! [`Sysfs::usb_net_adapters`] walks `class/net` and keeps only the
//! interfaces that belong to a USB device (see [`crate::net`] for the join
//! rule). Qualification reads link **text** only, never a canonical path:
//! the kernel follows the intermediate `device` link during path lookup,
//! so `<if>/device/subsystem` names the bus of the device the interface
//! hangs off. That works the same on `/sys`, on a capture and on a fixture
//! with dangling links.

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
    /// an unreadable value leaves its field `None`.
    pub fn usb_net_adapters(&self) -> Vec<NetAdapter> {
        let mut out: Vec<NetAdapter> = reader::subdirs(self.root().join("class/net"))
            .iter()
            .filter_map(|dir| read_adapter(dir))
            .collect();
        out.sort_by(|a, b| a.ifname.cmp(&b.ifname));
        out
    }
}

/// One `class/net/<if>` directory as a [`NetAdapter`], or `None` when it
/// does not qualify as a USB Ethernet interface.
fn read_adapter(dir: &Path) -> Option<NetAdapter> {
    let ifname = dir.file_name()?.to_string_lossy().into_owned();
    if reader::read_int(dir.join("type")) != Some(ARPHRD_ETHER) {
        return None;
    }
    let device = reader::link_target_name(&reader::read_link(dir.join("device"))?)?;
    let usb_bus_port = usb_interface_parent(&device)?;
    if reader::resolve_link(dir.join("device/subsystem")).as_deref() != Some("usb") {
        return None;
    }
    let stats = dir.join("statistics");
    Some(NetAdapter {
        ifname,
        usb_bus_port: usb_bus_port.to_string(),
        speed_mbps: fold_speed(reader::read_int(dir.join("speed"))),
        duplex: fold_token(reader::read_attr(dir.join("duplex"))),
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
