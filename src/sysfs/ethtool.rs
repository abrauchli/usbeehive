//! The `ethtool` feature's socket shell: one unprivileged generic-netlink
//! round trip per USB network adapter (NET-02).
//!
//! [`link_modes`] opens a `NETLINK_GENERIC` socket through `rustix`'s safe
//! API (no unsafe code here), looks up the `ethtool` family id and asks for
//! the interface's link modes. All bytes are built and parsed by the pure
//! codec in [`crate::net::ethtool`].
//!
//! Bounds: the socket has a 200 ms send and receive timeout
//! (`SO_SNDTIMEO`, `SO_RCVTIMEO`) and each request reads at most 4
//! datagrams, so waiting for socket buffer space or for a reply that never
//! comes ends after 200 ms. That does **not** bound the kernel's own work:
//! a generic-netlink request is handled synchronously inside the sender's
//! `send()`, which takes `rtnl_lock` and calls the driver's
//! `get_link_ksettings`. On `r8152`, `ax88179` or `cdc_ether` that can mean
//! a USB runtime resume and control transfers, whose USB-core timeout is
//! seconds, so a wedged or just-unplugged adapter can block one probe for
//! that long, and no socket option shortens it. The daemon refreshes under
//! its state mutex, so such a stall delays its D-Bus replies too. Every
//! failure, a missing family, a refused or unsupported request (`EPERM`,
//! `EOPNOTSUPP`), a vanished interface (`ENODEV`), a timeout or an
//! unparsable reply, gives `None` and no log line: the daemon may probe
//! every 5 s.
//!
//! Callers run this only on a live root ([`super::reader::Sysfs::is_live`]):
//! it asks the host kernel, not the sysfs tree.

use std::os::fd::OwnedFd;
use std::time::Duration;

use rustix::net::netlink::{self, SocketAddrNetlink};
use rustix::net::sockopt::{self, Timeout};
use rustix::net::{
    bind, recv, send, socket_with, AddressFamily, RecvFlags, SendFlags, SocketFlags, SocketType,
};

use crate::net::ethtool::{
    encode_family_request, encode_linkmodes_request, is_answer, parse_family_id, parse_link_modes,
    LinkModes,
};

/// `SO_SNDTIMEO` and `SO_RCVTIMEO` of the probe socket. Neither bounds
/// the request's handler, which runs inside `send()` (see the module docs).
const SOCKET_TIMEOUT: Duration = Duration::from_millis(200);

/// Datagrams read per request before giving up.
const MAX_DATAGRAMS: usize = 4;

/// Receive buffer: a LINKMODES reply is about 128 bytes, a controller
/// reply under 2 KiB.
const BUF_LEN: usize = 8192;

/// Sequence numbers of the two requests (each probe has its own socket).
const SEQ_FAMILY: u32 = 1;
const SEQ_LINKMODES: u32 = 2;

/// The supported and advertised maxima of interface `ifname`, read over
/// generic netlink without privileges; `None` on any failure.
pub(crate) fn link_modes(ifname: &str) -> Option<LinkModes> {
    let fd = open_socket()?;
    let mut buf = vec![0u8; BUF_LEN];
    let family = family_id(&fd, &mut buf)?;
    let request = encode_linkmodes_request(family, SEQ_LINKMODES, ifname)?;
    round_trip(&fd, &request, SEQ_LINKMODES, &mut buf)
        .and_then(|reply| parse_link_modes(reply, family, SEQ_LINKMODES))
}

/// A bound `NETLINK_GENERIC` socket with both [`SOCKET_TIMEOUT`]s set;
/// `None` when the host refuses one (no netlink, a sandbox).
fn open_socket() -> Option<OwnedFd> {
    let fd = socket_with(
        AddressFamily::NETLINK,
        SocketType::RAW,
        SocketFlags::CLOEXEC,
        Some(netlink::GENERIC),
    )
    .ok()?;
    bind(&fd, &SocketAddrNetlink::new(0, 0)).ok()?;
    sockopt::set_socket_timeout(&fd, Timeout::Send, Some(SOCKET_TIMEOUT)).ok()?;
    sockopt::set_socket_timeout(&fd, Timeout::Recv, Some(SOCKET_TIMEOUT)).ok()?;
    Some(fd)
}

/// The `ethtool` generic-netlink family id, asked of the controller.
fn family_id(fd: &OwnedFd, buf: &mut [u8]) -> Option<u16> {
    round_trip(fd, &encode_family_request(SEQ_FAMILY), SEQ_FAMILY, buf)
        .and_then(|reply| parse_family_id(reply, SEQ_FAMILY))
}

/// Send `request` and return the first of at most [`MAX_DATAGRAMS`]
/// datagrams that answers `seq`; `None` on a send or receive error,
/// including either socket timeout.
fn round_trip<'b>(fd: &OwnedFd, request: &[u8], seq: u32, buf: &'b mut [u8]) -> Option<&'b [u8]> {
    if send(fd, request, SendFlags::empty()).ok()? != request.len() {
        return None;
    }
    let mut len = None;
    for _ in 0..MAX_DATAGRAMS {
        let (n, _) = recv(fd, &mut *buf, RecvFlags::empty()).ok()?;
        if is_answer(buf.get(..n)?, seq) {
            len = Some(n);
            break;
        }
    }
    buf.get(..len?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sysfs::reader;

    // No wall-clock bound here: a probe of a real device may legitimately
    // block inside `send()` (module docs), and a load-dependent bound
    // flakes on CI. A probe that hung for good would hang the test.

    #[test]
    fn the_ethtool_family_resolves() {
        // Pins one full round trip, so the `None` tests below cannot pass
        // because nothing ever reaches the kernel. Skipped where the host
        // refuses a netlink socket (a sandbox).
        let Some(fd) = open_socket() else {
            eprintln!("skipped: no NETLINK_GENERIC socket on this host");
            return;
        };
        let mut buf = vec![0u8; BUF_LEN];
        assert!(family_id(&fd, &mut buf).is_some());
    }

    #[test]
    fn loopback_has_no_link_modes() {
        // EOPNOTSUPP from the kernel.
        assert_eq!(link_modes("lo"), None);
    }

    #[test]
    fn a_missing_interface_has_no_link_modes() {
        // ENODEV from the kernel; 15 bytes, the longest valid name.
        assert_eq!(link_modes("usbeehivenoif00"), None);
    }

    #[test]
    fn an_invalid_name_never_reaches_the_kernel() {
        assert_eq!(link_modes(""), None);
        assert_eq!(link_modes("abcdefghijklmnop"), None);
    }

    /// Every wired Ethernet interface backed by a device (USB, PCIe or
    /// platform; no Wi-Fi, no bridge, veth or other virtual one).
    fn wired_ethernet() -> Vec<String> {
        reader::subdirs("/sys/class/net")
            .into_iter()
            .filter(|dir| {
                reader::read_int(dir.join("type")) == Some(1)
                    && reader::read_link(dir.join("device")).is_some()
                    && !reader::path_exists(dir.join("wireless"))
                    && reader::read_link(dir.join("phy80211")).is_none()
            })
            .filter_map(|dir| Some(dir.file_name()?.to_string_lossy().into_owned()))
            .collect()
    }

    /// Needs a host with a wired Ethernet interface whose driver reports
    /// link modes (`cargo test --features ethtool -- --ignored`); CI VMs
    /// may have none.
    #[test]
    #[ignore = "needs a wired Ethernet interface on the host"]
    fn a_wired_interface_has_link_modes() {
        let ifnames = wired_ethernet();
        assert!(!ifnames.is_empty(), "no wired Ethernet interface");
        for ifname in ifnames {
            let modes = link_modes(&ifname).unwrap_or_else(|| panic!("{ifname}: no link modes"));
            assert!(modes.supported_max_mbps.is_some(), "{ifname}: {modes:?}");
        }
    }
}
