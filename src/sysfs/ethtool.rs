//! `ethtool` feature: one unprivileged generic-netlink link-mode query per USB network adapter,
//! bytes coded by [`crate::net::ethtool`].
//! The 200 ms socket timeouts don't bound the kernel's work: the request runs inside `send()` and
//! may resume a USB device, blocking for seconds (and the daemon's D-Bus replies with it).
//! Every failure gives `None` with no log line, since the daemon may probe every 5 s. Run only on a
//! live root: it asks the host kernel.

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

/// Neither timeout bounds the request handler, which runs inside `send()` (module docs).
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

    // No wall-clock bound: a real probe may block inside `send()`, and a load-dependent bound
    // flakes on CI.

    #[test]
    fn the_ethtool_family_resolves() {
        // Proves a round trip reaches the kernel, so the `None` tests can't pass vacuously; skipped
        // in a sandbox.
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

    /// Needs a wired Ethernet driver that reports link modes (`cargo test --features ethtool --
    /// --ignored`); CI VMs may have none.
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
