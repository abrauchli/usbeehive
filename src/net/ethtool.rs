//! Pure encode / decode of the two generic-netlink messages behind the
//! `ethtool` feature's link-mode probe (NET-02).
//!
//! The probe asks the kernel's `ethtool` generic-netlink family for an
//! interface's link modes, the same query `ethtool <ifname>` makes, and
//! needs no privileges: the kernel ethtool-netlink documentation states
//! "Most 'get' type requests are allowed for anyone", while every `set`
//! and `action` request needs `CAP_NET_ADMIN`. Only two GET messages are
//! ever encoded here:
//!
//! 1. [`encode_family_request`]: `CTRL_CMD_GETFAMILY` for the family name
//!    `"ethtool"`, answered with its numeric id ([`parse_family_id`]).
//! 2. [`encode_linkmodes_request`]: `ETHTOOL_MSG_LINKMODES_GET` for one
//!    interface name with compact bitsets, answered with the interface's
//!    `OURS` bitset ([`parse_link_modes`]).
//!
//! # Wire format
//!
//! Sources: the uapi headers `linux/netlink.h` (`struct nlmsghdr`, the
//! `NLM_F_*` flags, `NLMSG_ERROR`, `struct nlattr`, `NLA_F_NESTED`,
//! 4-byte alignment), `linux/genetlink.h` (`struct genlmsghdr`,
//! `GENL_ID_CTRL`, the `CTRL_CMD_*` and `CTRL_ATTR_*` enums),
//! `linux/ethtool.h` (`enum ethtool_link_mode_bit_indices`) and
//! `linux/ethtool_netlink_generated.h` (message, header, bitset and
//! link-modes attribute numbers), plus the kernel's
//! `Documentation/networking/ethtool-netlink.rst`.
//!
//! A message is a 16-byte `nlmsghdr` (`len` u32, `type` u16, `flags` u16,
//! `seq` u32, `pid` u32), a 4-byte `genlmsghdr` (`cmd`, `version`,
//! reserved u16) and a run of attributes, each a 4-byte `nlattr` (`len`
//! u16 counting the header, `type` u16) followed by its payload, padded to
//! 4 bytes. Every multi-byte field is in host byte order. Replies set
//! `NLA_F_NESTED` on nested attribute types, so every type is masked with
//! `0x3fff` before it is compared.
//!
//! Requests carry `NLM_F_REQUEST` only, never `NLM_F_ACK`: the ACK would
//! arrive as a second datagram and could be read in place of the next
//! reply. An error still comes back as an `NLMSG_ERROR` message.
//!
//! For `ETHTOOL_A_LINKMODES_OURS` the documentation says "value represents
//! advertised modes and mask represents supported modes". In the compact
//! form a bitset carries `SIZE` (u32, the number of valid bits), `VALUE`
//! and `MASK` (u32 words, bit `n` in word `n / 32`).
//!
//! Every parser here bounds-checks each length before it slices and
//! returns `None` for anything unexpected: an error reply, a truncated or
//! garbage buffer, a reply to another sequence number or a bitset with no
//! speed bit. Nothing here panics or touches a socket; the socket shell is
//! `sysfs/ethtool.rs` (feature `ethtool`).

/// `NLM_F_REQUEST` (`linux/netlink.h`): the message is a request.
pub const NLM_F_REQUEST: u16 = 0x01;
/// `NLMSG_ERROR` (`linux/netlink.h`): an error (or ACK) message type.
pub const NLMSG_ERROR: u16 = 0x02;
/// `NLMSG_DONE` (`linux/netlink.h`): end of a multipart dump.
pub const NLMSG_DONE: u16 = 0x03;
/// `NLA_F_NESTED` (`linux/netlink.h`): the attribute holds attributes.
pub const NLA_F_NESTED: u16 = 1 << 15;
/// `NLA_TYPE_MASK` (`linux/netlink.h`): the type bits of `nla_type`,
/// without `NLA_F_NESTED` and `NLA_F_NET_BYTEORDER`.
pub const NLA_TYPE_MASK: u16 = 0x3fff;
/// Size of `struct nlmsghdr` (`linux/netlink.h`).
pub const NLMSG_HDRLEN: usize = 16;
/// Size of `struct genlmsghdr` (`linux/genetlink.h`).
pub const GENL_HDRLEN: usize = 4;
/// Size of `struct nlattr` (`linux/netlink.h`).
pub const NLA_HDRLEN: usize = 4;

/// `GENL_ID_CTRL` (`linux/genetlink.h`, `NLMSG_MIN_TYPE`): the
/// generic-netlink controller family.
pub const GENL_ID_CTRL: u16 = 0x10;
/// `CTRL_CMD_NEWFAMILY` (`linux/genetlink.h`): the controller's reply.
pub const CTRL_CMD_NEWFAMILY: u8 = 1;
/// `CTRL_CMD_GETFAMILY` (`linux/genetlink.h`): look a family up by name.
pub const CTRL_CMD_GETFAMILY: u8 = 3;
/// `CTRL_ATTR_FAMILY_ID` (`linux/genetlink.h`, u16).
pub const CTRL_ATTR_FAMILY_ID: u16 = 1;
/// `CTRL_ATTR_FAMILY_NAME` (`linux/genetlink.h`, NUL-terminated string).
pub const CTRL_ATTR_FAMILY_NAME: u16 = 2;
/// Version sent in the controller request's `genlmsghdr`.
pub const CTRL_VERSION: u8 = 1;

/// `ETHTOOL_GENL_NAME` (`linux/ethtool_netlink_generated.h`).
pub const ETHTOOL_GENL_NAME: &str = "ethtool";
/// `ETHTOOL_GENL_VERSION` (`linux/ethtool_netlink_generated.h`).
pub const ETHTOOL_GENL_VERSION: u8 = 1;
/// `ETHTOOL_MSG_LINKMODES_GET` (user to kernel).
pub const ETHTOOL_MSG_LINKMODES_GET: u8 = 4;
/// `ETHTOOL_MSG_LINKMODES_GET_REPLY` (kernel to user).
pub const ETHTOOL_MSG_LINKMODES_GET_REPLY: u8 = 4;
/// `ETHTOOL_A_LINKMODES_HEADER` (nested request / reply header).
pub const ETHTOOL_A_LINKMODES_HEADER: u16 = 1;
/// `ETHTOOL_A_LINKMODES_OURS` (nested bitset: advertised and supported).
pub const ETHTOOL_A_LINKMODES_OURS: u16 = 3;
/// `ETHTOOL_A_HEADER_DEV_NAME` (NUL-terminated interface name).
pub const ETHTOOL_A_HEADER_DEV_NAME: u16 = 2;
/// `ETHTOOL_A_HEADER_FLAGS` (u32 of `ETHTOOL_FLAG_*`).
pub const ETHTOOL_A_HEADER_FLAGS: u16 = 3;
/// `ETHTOOL_FLAG_COMPACT_BITSETS`: bitsets as `VALUE` / `MASK` words.
pub const ETHTOOL_FLAG_COMPACT_BITSETS: u32 = 1;
/// `ETHTOOL_A_BITSET_SIZE` (u32: number of valid bits).
pub const ETHTOOL_A_BITSET_SIZE: u16 = 2;
/// `ETHTOOL_A_BITSET_VALUE` (u32 words: for `OURS`, the advertised modes).
pub const ETHTOOL_A_BITSET_VALUE: u16 = 4;
/// `ETHTOOL_A_BITSET_MASK` (u32 words: for `OURS`, the supported modes).
pub const ETHTOOL_A_BITSET_MASK: u16 = 5;

/// `IFNAMSIZ` (`linux/if.h`): an interface name is at most 15 bytes plus
/// its NUL.
pub const IFNAMSIZ: usize = 16;

/// The best link modes of one interface, from its `OURS` bitset.
///
/// Each value is the highest speed among the set mode bits that
/// [`link_mode_mbps`] knows; `None` when no set bit carries a speed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LinkModes {
    /// Highest **supported** mode (the bitset's `MASK`) in Mbps: what the
    /// adapter can do.
    pub supported_max_mbps: Option<u32>,
    /// Highest **advertised** mode (the bitset's `VALUE`) in Mbps: what
    /// the adapter currently offers its link partner.
    pub advertised_max_mbps: Option<u32>,
}

/// Speed in Mbps of one `enum ethtool_link_mode_bit_indices` bit
/// (`linux/ethtool.h`, bits 0 to 124); `None` for the special bits (port,
/// pause, FEC, autoneg) and for every bit this table does not know.
///
/// The speeds are each mode name's numeric prefix. Bit 20
/// (`10000baseR_FEC`) counts as 10000, as in the kernel's own
/// `link_mode_params[]` (`net/ethtool/common.c`).
pub fn link_mode_mbps(bit: u32) -> Option<u32> {
    Some(match bit {
        0 | 1 | 92 | 99..=102 => 10,
        2 | 3 | 67 | 90 | 91 => 100,
        4 | 5 | 17 | 41 | 68 => 1_000,
        15 | 47 => 2_500,
        48 => 5_000,
        12 | 18..=20 | 42..=46 => 10_000,
        21 | 22 => 20_000,
        31..=33 => 25_000,
        23..=26 => 40_000,
        34 | 35 | 40 | 52..=56 => 50_000,
        27..=30 => 56_000,
        36..=39 | 57..=61 | 75..=79 => 100_000,
        62..=66 | 80..=84 | 103..=108 => 200_000,
        69..=73 | 85..=89 | 109..=114 => 400_000,
        93..=98 | 115..=120 => 800_000,
        121..=124 => 1_600_000,
        // 6..=11, 13, 14, 16, 49..=51, 74: Autoneg, TP, AUI, MII, FIBRE,
        // BNC, Pause, Asym_Pause, Backplane, FEC_NONE, FEC_RS, FEC_BASER,
        // FEC_LLRS. Anything above 124 is newer than this table.
        _ => return None,
    })
}

/// The `CTRL_CMD_GETFAMILY` request for the `ethtool` family, with
/// sequence number `seq`.
pub fn encode_family_request(seq: u32) -> Vec<u8> {
    let mut name = ETHTOOL_GENL_NAME.as_bytes().to_vec();
    name.push(0);
    let mut attrs = Vec::new();
    put_attr(&mut attrs, CTRL_ATTR_FAMILY_NAME, &name);
    encode_message(GENL_ID_CTRL, seq, CTRL_CMD_GETFAMILY, CTRL_VERSION, &attrs)
}

/// The `ETHTOOL_MSG_LINKMODES_GET` request for interface `ifname` on the
/// `ethtool` family id `family`, with sequence number `seq` and compact
/// bitsets.
///
/// `None` when `ifname` is empty, longer than 15 bytes or holds a NUL.
pub fn encode_linkmodes_request(family: u16, seq: u32, ifname: &str) -> Option<Vec<u8>> {
    if ifname.is_empty() || ifname.len() >= IFNAMSIZ || ifname.as_bytes().contains(&0) {
        return None;
    }
    let mut name = ifname.as_bytes().to_vec();
    name.push(0);
    let mut header = Vec::new();
    put_attr(&mut header, ETHTOOL_A_HEADER_DEV_NAME, &name);
    put_attr(
        &mut header,
        ETHTOOL_A_HEADER_FLAGS,
        &ETHTOOL_FLAG_COMPACT_BITSETS.to_ne_bytes(),
    );
    let mut attrs = Vec::new();
    put_attr(
        &mut attrs,
        ETHTOOL_A_LINKMODES_HEADER | NLA_F_NESTED,
        &header,
    );
    Some(encode_message(
        family,
        seq,
        ETHTOOL_MSG_LINKMODES_GET,
        ETHTOOL_GENL_VERSION,
        &attrs,
    ))
}

/// Whether the datagram `reply` answers sequence number `seq`: it holds a
/// well-formed message with that `nlmsg_seq`, a reply or an error.
///
/// A receive loop stops on the first answer and parses it, so an error
/// reply ends the probe at once instead of waiting for the receive
/// timeout.
pub fn is_answer(reply: &[u8], seq: u32) -> bool {
    messages(reply).is_some_and(|msgs| msgs.iter().any(|m| m.seq == seq))
}

/// The `ethtool` family id from the controller's reply to
/// [`encode_family_request`] with sequence number `seq`.
///
/// `None` for an error reply, a reply to another sequence number and any
/// truncated or malformed buffer.
pub fn parse_family_id(reply: &[u8], seq: u32) -> Option<u16> {
    let msg = answer(reply, seq, GENL_ID_CTRL, CTRL_CMD_NEWFAMILY)?;
    let id = attrs(msg)?
        .into_iter()
        .find(|&(ty, _)| ty == CTRL_ATTR_FAMILY_ID)?
        .1;
    let id = u16::from_ne_bytes(id.get(..2)?.try_into().ok()?);
    // Generic-netlink family ids start above the controller's own.
    (id >= GENL_ID_CTRL).then_some(id)
}

/// The supported and advertised maxima from the `ethtool` family's reply
/// to [`encode_linkmodes_request`] (family id `family`, sequence number
/// `seq`).
///
/// `None` for an error reply (`EOPNOTSUPP` from a device without link
/// modes, `ENODEV` from a missing interface), a reply to another sequence
/// number, any truncated or malformed buffer and a bitset with no speed
/// bit in either `VALUE` or `MASK` (a bridge or veth reports empty ones).
/// Bits at or above the bitset's `SIZE` and bits [`link_mode_mbps`] does
/// not know are ignored.
pub fn parse_link_modes(reply: &[u8], family: u16, seq: u32) -> Option<LinkModes> {
    let msg = answer(reply, seq, family, ETHTOOL_MSG_LINKMODES_GET_REPLY)?;
    let ours = attrs(msg)?
        .into_iter()
        .find(|&(ty, _)| ty == ETHTOOL_A_LINKMODES_OURS)?
        .1;
    let bitset = attrs(ours)?;
    let size = bitset
        .iter()
        .find(|&&(ty, _)| ty == ETHTOOL_A_BITSET_SIZE)
        .and_then(|&(_, p)| Some(u32::from_ne_bytes(p.get(..4)?.try_into().ok()?)))?;
    let max_of = |want: u16| {
        bitset
            .iter()
            .find(|&&(ty, _)| ty == want)
            .and_then(|&(_, words)| max_mbps(words, size))
    };
    let modes = LinkModes {
        supported_max_mbps: max_of(ETHTOOL_A_BITSET_MASK),
        advertised_max_mbps: max_of(ETHTOOL_A_BITSET_VALUE),
    };
    (modes != LinkModes::default()).then_some(modes)
}

/// One netlink message of a datagram.
struct Message<'a> {
    ty: u16,
    seq: u32,
    /// Everything after the `nlmsghdr`, up to `nlmsg_len`.
    payload: &'a [u8],
}

/// Split a datagram into its messages; `None` when any header is short,
/// claims less than its own size or runs past the end.
fn messages(buf: &[u8]) -> Option<Vec<Message<'_>>> {
    let mut out = Vec::new();
    let mut rest = buf;
    while !rest.is_empty() {
        let len = usize::try_from(u32::from_ne_bytes(rest.get(..4)?.try_into().ok()?)).ok()?;
        if len < NLMSG_HDRLEN || len > rest.len() {
            return None;
        }
        let ty = u16::from_ne_bytes(rest.get(4..6)?.try_into().ok()?);
        let seq = u32::from_ne_bytes(rest.get(8..12)?.try_into().ok()?);
        out.push(Message {
            ty,
            seq,
            payload: rest.get(NLMSG_HDRLEN..len)?,
        });
        rest = rest.get(align4(len).min(rest.len())..)?;
    }
    (!out.is_empty()).then_some(out)
}

/// The attribute bytes of the message answering `seq` in `reply`, when it
/// has type `ty` and genetlink command `cmd`. An `NLMSG_ERROR` (or
/// `NLMSG_DONE`) answer, or an answer of another type or command, gives
/// `None`.
fn answer(reply: &[u8], seq: u32, ty: u16, cmd: u8) -> Option<&[u8]> {
    let msg = messages(reply)?.into_iter().find(|m| m.seq == seq)?;
    if msg.ty != ty || msg.ty == NLMSG_ERROR || msg.ty == NLMSG_DONE {
        return None;
    }
    (*msg.payload.first()? == cmd).then_some(())?;
    msg.payload.get(GENL_HDRLEN..)
}

/// Split a run of attributes into `(type & NLA_TYPE_MASK, payload)`
/// pairs; `None` when any attribute is short or runs past the end.
fn attrs(buf: &[u8]) -> Option<Vec<(u16, &[u8])>> {
    let mut out = Vec::new();
    let mut rest = buf;
    while !rest.is_empty() {
        let len = usize::from(u16::from_ne_bytes(rest.get(..2)?.try_into().ok()?));
        if len < NLA_HDRLEN || len > rest.len() {
            return None;
        }
        let ty = u16::from_ne_bytes(rest.get(2..4)?.try_into().ok()?) & NLA_TYPE_MASK;
        out.push((ty, rest.get(NLA_HDRLEN..len)?));
        rest = rest.get(align4(len).min(rest.len())..)?;
    }
    Some(out)
}

/// The highest [`link_mode_mbps`] over the bits set in the u32 words
/// `words`, counting only bits below `size`.
fn max_mbps(words: &[u8], size: u32) -> Option<u32> {
    words
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .flat_map(|(i, w)| {
            let word = u32::from_ne_bytes([w[0], w[1], w[2], w[3]]);
            (0..32u32)
                .filter(move |b| word & (1 << b) != 0)
                .filter_map(move |b| u32::try_from(i).ok()?.checked_mul(32)?.checked_add(b))
        })
        .filter(|&bit| bit < size)
        .filter_map(link_mode_mbps)
        .max()
}

/// Round `len` up to the 4-byte netlink alignment.
fn align4(len: usize) -> usize {
    len.saturating_add(3) & !3
}

/// Append attribute `ty` with `payload`, padded to 4 bytes.
fn put_attr(buf: &mut Vec<u8>, ty: u16, payload: &[u8]) {
    let len = NLA_HDRLEN + payload.len();
    buf.extend_from_slice(&u16::try_from(len).unwrap_or(u16::MAX).to_ne_bytes());
    buf.extend_from_slice(&ty.to_ne_bytes());
    buf.extend_from_slice(payload);
    buf.resize(buf.len() + (align4(len) - len), 0);
}

/// A complete request: `nlmsghdr` (`NLM_F_REQUEST`, pid 0), `genlmsghdr`
/// and `attrs`.
fn encode_message(ty: u16, seq: u32, cmd: u8, version: u8, attrs: &[u8]) -> Vec<u8> {
    let len = NLMSG_HDRLEN + GENL_HDRLEN + attrs.len();
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(&u32::try_from(len).unwrap_or(u32::MAX).to_ne_bytes());
    out.extend_from_slice(&ty.to_ne_bytes());
    out.extend_from_slice(&NLM_F_REQUEST.to_ne_bytes());
    out.extend_from_slice(&seq.to_ne_bytes());
    out.extend_from_slice(&0u32.to_ne_bytes());
    out.extend_from_slice(&[cmd, version, 0, 0]);
    out.extend_from_slice(attrs);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dev box's PCIe `enp38s0` (igb, link down), captured unprivileged
    /// in 06-RESEARCH.md: family 0x17, seq 2.
    const LIVE_ENP38S0: &str = "\
8000000017000000020000006ab13700040100001800018008000100020000000c000200656e703338733000\
050002000100000034000380080002007d00000014000400ef200000000000000000000000000000140005\
00ef20000000000000000000000000000008000500ffffffff05000600ff00000005000a0000000000";

    /// The kernel's EOPNOTSUPP answer for `wlo1` (06-RESEARCH.md): an
    /// `NLMSG_ERROR` with -95 and the echoed request.
    const ERROR_WLO1: &str = "\
400000000200000002000000c3b13700a1ffffff2c000000170001000200000000000000040100001800018009000200776c6f31000000000800030001000000";

    /// The request echoed in [`ERROR_WLO1`] after its error code.
    const REQUEST_WLO1: &str =
        "2c000000170001000200000000000000040100001800018009000200776c6f31000000000800030001000000";

    // The captures are little-endian; the codec uses host byte order.
    #[cfg(target_endian = "little")]
    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    fn attr(ty: u16, payload: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        put_attr(&mut v, ty, payload);
        v
    }

    fn words(bits: &[u32], n: usize) -> Vec<u8> {
        let mut w = vec![0u32; n];
        for &b in bits {
            w[(b / 32) as usize] |= 1 << (b % 32);
        }
        w.iter().flat_map(|x| x.to_ne_bytes()).collect()
    }

    /// A LINKMODES reply whose `OURS` bitset has `size` bits, `value` and
    /// `mask` set, written as `n` words each.
    fn reply(size: u32, value: &[u32], mask: &[u32], n: usize) -> Vec<u8> {
        let mut bitset = attr(ETHTOOL_A_BITSET_SIZE, &size.to_ne_bytes());
        bitset.extend(attr(ETHTOOL_A_BITSET_VALUE, &words(value, n)));
        bitset.extend(attr(ETHTOOL_A_BITSET_MASK, &words(mask, n)));
        let mut attrs = attr(
            ETHTOOL_A_LINKMODES_HEADER | NLA_F_NESTED,
            &attr(ETHTOOL_A_HEADER_DEV_NAME, b"enx0\0"),
        );
        attrs.extend(attr(ETHTOOL_A_LINKMODES_OURS | NLA_F_NESTED, &bitset));
        let mut m = encode_message(0x17, 2, ETHTOOL_MSG_LINKMODES_GET_REPLY, 1, &attrs);
        m[6..8].copy_from_slice(&0u16.to_ne_bytes());
        m
    }

    #[test]
    #[cfg(target_endian = "little")]
    fn linkmodes_request_matches_the_kernel_echo() {
        let req = encode_linkmodes_request(0x17, 2, "wlo1").unwrap();
        assert_eq!(req, hex(REQUEST_WLO1));
        assert_eq!(u16::from_ne_bytes([req[6], req[7]]), NLM_F_REQUEST);
        assert!(hex(ERROR_WLO1).ends_with(&req));
    }

    #[test]
    fn family_request_layout() {
        let req = encode_family_request(7);
        assert_eq!(req.len(), 32);
        assert_eq!(u32::from_ne_bytes(req[0..4].try_into().unwrap()), 32);
        assert_eq!(u16::from_ne_bytes([req[4], req[5]]), GENL_ID_CTRL);
        assert_eq!(u16::from_ne_bytes([req[6], req[7]]), 0x0001);
        assert_eq!(u32::from_ne_bytes(req[8..12].try_into().unwrap()), 7);
        assert_eq!(u32::from_ne_bytes(req[12..16].try_into().unwrap()), 0);
        assert_eq!(&req[16..20], &[CTRL_CMD_GETFAMILY, 1, 0, 0]);
        assert_eq!(u16::from_ne_bytes([req[20], req[21]]), 12);
        assert_eq!(
            u16::from_ne_bytes([req[22], req[23]]),
            CTRL_ATTR_FAMILY_NAME
        );
        assert_eq!(&req[24..32], b"ethtool\0");
    }

    #[test]
    fn linkmodes_request_rejects_bad_names() {
        assert!(encode_linkmodes_request(0x17, 2, "").is_none());
        assert!(encode_linkmodes_request(0x17, 2, "abcdefghijklmnop").is_none());
        assert!(encode_linkmodes_request(0x17, 2, "a\0b").is_none());
        assert!(encode_linkmodes_request(0x17, 2, "abcdefghijklmno").is_some());
    }

    #[test]
    #[cfg(target_endian = "little")]
    fn live_reply_gives_gigabit() {
        let live = hex(LIVE_ENP38S0);
        assert_eq!(
            parse_link_modes(&live, 0x17, 2),
            Some(LinkModes {
                supported_max_mbps: Some(1000),
                advertised_max_mbps: Some(1000),
            })
        );
        assert!(is_answer(&live, 2));
        assert!(!is_answer(&live, 3));
    }

    #[test]
    #[cfg(target_endian = "little")]
    fn bad_replies_give_none() {
        let live = hex(LIVE_ENP38S0);
        let error = hex(ERROR_WLO1);
        assert_eq!(parse_link_modes(&error, 0x17, 2), None);
        assert!(is_answer(&error, 2), "an error reply ends the wait");
        for n in 0..live.len() {
            assert_eq!(parse_link_modes(&live[..n], 0x17, 2), None, "prefix {n}");
            assert_eq!(parse_family_id(&live[..n], 2), None, "prefix {n}");
        }
        assert_eq!(parse_link_modes(&live, 0x17, 3), None);
        assert_eq!(parse_link_modes(&live, 0x18, 2), None);
        assert_eq!(parse_link_modes(&[0xff; 64], 0x17, 2), None);
        assert_eq!(parse_family_id(&[0xff; 64], 2), None);
        assert!(!is_answer(&[0xff; 64], 2));
        assert_eq!(parse_link_modes(&[], 0x17, 2), None);
        assert_eq!(parse_family_id(&[], 2), None);
        assert!(!is_answer(&[], 2));
    }

    #[test]
    fn synthesized_bitsets() {
        let max = |r: Vec<u8>| parse_link_modes(&r, 0x17, 2);
        let both = |m: u32| {
            Some(LinkModes {
                supported_max_mbps: Some(m),
                advertised_max_mbps: Some(m),
            })
        };
        assert_eq!(max(reply(125, &[5, 47], &[5, 47], 4)), both(2500));
        assert_eq!(max(reply(125, &[48], &[48], 4)), both(5000));
        // Only Autoneg and Pause: no speed at all.
        assert_eq!(max(reply(125, &[6, 13], &[6, 13], 4)), None);
        // docker0 / veth: empty VALUE and MASK.
        assert_eq!(max(reply(0, &[], &[], 0)), None);
        // A bit newer than the table is ignored even inside SIZE.
        assert_eq!(max(reply(141, &[140], &[140], 5)), None);
        // A bit at or above SIZE is ignored.
        assert_eq!(max(reply(40, &[47], &[47], 2)), None);
        // Advertising less than supported.
        assert_eq!(
            max(reply(125, &[5], &[5, 47], 4)),
            Some(LinkModes {
                supported_max_mbps: Some(2500),
                advertised_max_mbps: Some(1000),
            })
        );
        // A trailing partial word is skipped, not read past.
        let mut mask = words(&[5], 1);
        mask.push(0xff);
        let mut bitset = attr(ETHTOOL_A_BITSET_SIZE, &125u32.to_ne_bytes());
        bitset.extend(attr(ETHTOOL_A_BITSET_MASK, &mask));
        let attrs = attr(ETHTOOL_A_LINKMODES_OURS | NLA_F_NESTED, &bitset);
        let m = encode_message(0x17, 2, ETHTOOL_MSG_LINKMODES_GET_REPLY, 1, &attrs);
        assert_eq!(
            max(m),
            Some(LinkModes {
                supported_max_mbps: Some(1000),
                advertised_max_mbps: None,
            })
        );
        // No SIZE attribute: nothing is trusted.
        let attrs = attr(
            ETHTOOL_A_LINKMODES_OURS | NLA_F_NESTED,
            &attr(ETHTOOL_A_BITSET_MASK, &words(&[5], 1)),
        );
        let m = encode_message(0x17, 2, ETHTOOL_MSG_LINKMODES_GET_REPLY, 1, &attrs);
        assert_eq!(max(m), None);
    }

    #[test]
    fn family_reply_parses_with_nested_flags() {
        let ok = |attrs: Vec<u8>| {
            let mut m = encode_message(GENL_ID_CTRL, 1, CTRL_CMD_NEWFAMILY, 2, &attrs);
            m[6..8].copy_from_slice(&0u16.to_ne_bytes());
            m
        };
        let mut attrs = attr(CTRL_ATTR_FAMILY_NAME, b"ethtool\0");
        attrs.extend(attr(CTRL_ATTR_FAMILY_ID, &23u16.to_ne_bytes()));
        let reply = ok(attrs.clone());
        assert_eq!(parse_family_id(&reply, 1), Some(23));
        assert_eq!(parse_family_id(&reply, 2), None);
        assert!(is_answer(&reply, 1));

        let mut nested = attr(CTRL_ATTR_FAMILY_ID | NLA_F_NESTED, &23u16.to_ne_bytes());
        nested.extend(attr(7 | NLA_F_NESTED, &attr(1, &[0; 4])));
        assert_eq!(parse_family_id(&ok(nested), 1), Some(23));

        // Two messages in one datagram: the answer to `seq` is found.
        let mut two = ok(attr(CTRL_ATTR_FAMILY_ID, &30u16.to_ne_bytes()));
        two[8..12].copy_from_slice(&9u32.to_ne_bytes());
        two.extend(reply);
        assert_eq!(parse_family_id(&two, 1), Some(23));
        assert_eq!(parse_family_id(&two, 9), Some(30));

        // No family id attribute, or a malformed one.
        assert_eq!(parse_family_id(&ok(Vec::new()), 1), None);
        assert_eq!(
            parse_family_id(&ok(attr(CTRL_ATTR_FAMILY_ID, &[1])), 1),
            None
        );
        let mut bad = attr(CTRL_ATTR_FAMILY_ID, &23u16.to_ne_bytes());
        bad[0] = 3;
        assert_eq!(parse_family_id(&ok(bad), 1), None);
    }

    #[test]
    fn link_mode_table() {
        let cases = [
            (0, Some(10)),
            (3, Some(100)),
            (5, Some(1000)),
            (6, None),
            (15, Some(2500)),
            (47, Some(2500)),
            (48, Some(5000)),
            (12, Some(10_000)),
            (20, Some(10_000)),
            (124, Some(1_600_000)),
            (125, None),
            (u32::MAX, None),
        ];
        for (bit, want) in cases {
            assert_eq!(link_mode_mbps(bit), want, "bit {bit}");
        }
        for bit in [6, 7, 8, 9, 10, 11, 13, 14, 16, 49, 50, 51, 74] {
            assert_eq!(link_mode_mbps(bit), None, "special bit {bit}");
        }
        // Every bit 0..=124 that is not special has a speed.
        let special = [6, 7, 8, 9, 10, 11, 13, 14, 16, 49, 50, 51, 74];
        for bit in 0..=124 {
            assert_eq!(
                link_mode_mbps(bit).is_some(),
                !special.contains(&bit),
                "bit {bit}"
            );
        }
    }
}
