//! EDID (Extended Display Identification Data) decoding.
//!
//! Ported from WhatCable (`Sources/WhatCableCore/Display/EDIDInfo.swift` at
//! 96c118e2), MIT, Copyright (c) 2026 Darryl Morley.
//! Byte layouts from edid-decode (v4l-utils,
//! `utils/edid-decode/parse-base-block.cpp`, commit
//! f341ed8e3742118a86619e5f499017db2de30d94), MIT; see
//! THIRD_PARTY_NOTICES.md.
//!
//! Everything here is pure: [`parse`] takes `&[u8]` (a monitor's EDID as the
//! kernel exposes it in `/sys/class/drm/<connector>/edid`) and does no IO, so
//! the module is compiled in every feature configuration.
//!
//! # Untrusted input
//!
//! EDID bytes come from the monitor, or from an adapter that rewrites them.
//! [`parse`] never panics: every read is bounds-checked, an over- or
//! under-declared extension count never bounds the walk, and a bad checksum
//! is a recorded flag ([`EdidInfo::base_checksum_ok`],
//! [`BlockFact::checksum_ok`]), not a failure.
//!
//! # Privacy
//!
//! [`EdidInfo`] has no serial field: the ID serial number (base-block bytes
//! 12 to 15) and the 0xFF serial-string descriptor are never decoded.
//!
//! ```
//! // The 128-byte base block of a Lenovo G34w-10 (upstream WhatCable test
//! // data, serial descriptor zeroed).
//! let hex = concat!(
//!     "00ffffffffffff0030aea16600000000341d010380502178b6ee95a3544c9926",
//!     "0f5054afef0081c081809500a9c0b300d1c0714f818af57c70a0d0a029503020",
//!     "35001d4e3100001a000000ff0000000000000000000000000000000000fd0030",
//!     "6417a03c000a202020202020000000fc004c454e20473334772d31300a2001bd",
//! );
//! let bytes: Vec<u8> = (0..hex.len())
//!     .step_by(2)
//!     .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
//!     .collect();
//! let info = usbeehive::edid::parse(&bytes).unwrap();
//! assert_eq!(info.monitor_name.as_deref(), Some("LEN G34w-10"));
//! assert_eq!(info.pnp_id.as_deref(), Some("LEN"));
//! let preferred = info.preferred.unwrap();
//! assert_eq!((preferred.width, preferred.height), (3440, 1440));
//! ```

mod base_block;
mod cta;
mod established;
mod formulas;
mod mode;
mod tables;
#[cfg(test)]
pub(crate) mod test_vectors;
mod walker;

use serde::Serialize;

pub use mode::{Derivation, DisplayIdTimingType, EdidMode, ModeSource};

/// The fixed 8-byte header every EDID base block starts with.
const HEADER: [u8; 8] = [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];

/// Parsed facts from a monitor's EDID (upstream `EDIDInfo`).
///
/// Holds no raw bytes and no serial number (D-06).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EdidInfo {
    /// Three-letter PnP manufacturer id from bytes 8-9, e.g. `SAM`. `None`
    /// unless all three 5-bit letters are in `A..=Z`.
    pub pnp_id: Option<String>,
    /// EDID structure version and revision from bytes 18-19, e.g. `1.3`.
    pub edid_version: Option<String>,
    /// Monitor name from the 0xFC descriptor, printable ASCII only.
    pub monitor_name: Option<String>,
    /// Every declared mode, in block order then descriptor order.
    /// Duplicates across formats are kept.
    pub modes: Vec<EdidMode>,
    /// The mode the EDID declares preferred: the base block's first
    /// detailed timing; `None` when it declares none.
    pub preferred: Option<EdidMode>,
    /// The base block's own checksum holds.
    pub base_checksum_ok: bool,
    /// One fact per complete extension block present in the buffer, in
    /// order (the base block is [`Self::base_checksum_ok`]).
    pub blocks: Vec<BlockFact>,
    /// Byte 126: the extension count the EDID declares. A fact only; the
    /// walk covers the blocks actually present.
    pub declared_extension_count: u8,
    /// The base block's 0xFD descriptor.
    pub range_limits: Option<RangeLimits>,
    /// Standard timings declared without a formula the EDID licenses
    /// (upstream `undecodedStandardTimings`). Facts without a timing.
    pub undecoded_standard_timings: Vec<StandardTimingId>,
}

/// Why [`parse`] produced no [`EdidInfo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdidError {
    /// Fewer than 128 bytes: not even a base block.
    TooShort,
    /// The 8-byte EDID header is wrong.
    BadHeader,
}

impl std::fmt::Display for EdidError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EdidError::TooShort => f.write_str("EDID shorter than one 128-byte block"),
            EdidError::BadHeader => f.write_str("EDID header is not 00 FF FF FF FF FF FF 00"),
        }
    }
}

impl std::error::Error for EdidError {}

/// One extension block's kind and checksum (upstream `EDIDInfo.BlockInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlockFact {
    /// Block number; 1 is the first extension.
    pub index: u32,
    /// What the block's tag says it is.
    pub kind: BlockKind,
    /// The block's own 128 bytes sum to 0 mod 256.
    pub checksum_ok: bool,
}

/// An extension block's kind, by its tag byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    /// Tag 0x02: CTA-861.
    Cta,
    /// Tag 0x70: DisplayID, with the structure version byte.
    DisplayId {
        /// DisplayID version byte (0x12 = 1.2, 0x20 = 2.0).
        version: u8,
    },
    /// Tag 0xF0: block map.
    BlockMap,
    /// An all-zero block.
    Padding,
    /// Any other tag (VTB-EXT 0x10 included: not decoded).
    Unknown {
        /// The tag byte.
        tag: u8,
    },
}

/// The 0xFD Display Range Limits descriptor (upstream
/// `EDIDInfo.RangeLimits`): the range of signals the panel accepts, not a
/// mode it has.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RangeLimits {
    /// Minimum vertical rate, Hz.
    pub min_vertical_hz: u16,
    /// Maximum vertical rate, Hz.
    pub max_vertical_hz: u16,
    /// Minimum horizontal rate, kHz.
    pub min_horizontal_khz: u16,
    /// Maximum horizontal rate, kHz.
    pub max_horizontal_khz: u16,
    /// Byte 9 x 10 MHz; `None` when byte 9 is 0.
    pub max_pixel_clock_hz: Option<u64>,
    /// Byte 10: which timing formula the EDID licenses.
    pub timing_support: TimingSupport,
}

/// Byte 10 of the 0xFD descriptor (upstream `RangeLimits.TimingSupport`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TimingSupport {
    /// 0x00, or 0x02 over an all-zero curve block: the default GTF curve.
    DefaultGtf,
    /// 0x01: range limits only, no formula.
    RangeLimitsOnly,
    /// 0x02: the secondary GTF curve.
    SecondaryGtf {
        /// Byte 12 x 2, kHz.
        start_frequency_khz: u16,
        /// Byte 13 / 2, percent.
        c: f64,
        /// Bytes 14-15, %/kHz.
        m: u16,
        /// Byte 16.
        k: u8,
        /// Byte 17 / 2, percent.
        j: f64,
    },
    /// 0x04: CVT.
    Cvt {
        /// CVT version, e.g. `1.1`.
        version: String,
        /// Maximum active pixels per line; `None` when not given.
        max_active_pixels_per_line: Option<u32>,
        /// Standard blanking supported.
        standard_blanking: bool,
        /// Reduced blanking supported.
        reduced_blanking: bool,
        /// Preferred vertical refresh, Hz.
        preferred_refresh_hz: Option<u8>,
        /// Byte 9's clock less byte 12's 0.25 MHz steps, Hz.
        real_max_pixel_clock_hz: Option<u64>,
    },
    /// Any other byte value.
    Unknown {
        /// The raw byte.
        byte: u8,
    },
}

/// A standard timing with no licensed formula: its identity only (upstream
/// `EDIDInfo.StandardTimingID`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StandardTimingId {
    /// Active width.
    pub width: u32,
    /// Active height.
    pub height: u32,
    /// Refresh, Hz.
    pub refresh_hz: u32,
    /// Standard-timing slot index.
    pub source_index: u8,
}

impl EdidInfo {
    /// The mode the display's own picture tops out at (D-05a, which
    /// supersedes D-05): the mode a "below the monitor's maximum" check
    /// compares against.
    ///
    /// Candidates are modes with width, height, horizontal and vertical
    /// totals above zero that are not YCbCr 4:2:0-only. When the EDID names
    /// a [`Self::preferred`] mode, only candidates with its width and height
    /// count; if none has them, every candidate does. The winner is the first
    /// candidate no later one beats on upstream WhatCable's `isHigherPriority`
    /// chain: picture pixels per second at the refresh rounded to whole hertz
    /// (halved for interlaced), then picture area, rounded refresh, pixel
    /// clock and exact refresh.
    ///
    /// Why not the whole list, as upstream ranks it: a CTA Video Data Block
    /// lists TV formats the monitor's scaler accepts. A 3440x1440 ultrawide
    /// declares VIC 97 (3840x2160 at 60 Hz), whose pixel rate edges out its
    /// native 3440x1440 at 100 Hz, so a user at native 100 Hz would read as
    /// below maximum. macOS drops such modes with the display node's own list;
    /// Linux has none, so the native picture is the filter (07-RESEARCH
    /// Pitfall 1).
    pub fn top_mode(&self) -> Option<&EdidMode> {
        let candidates = || {
            self.modes.iter().filter(|m| {
                m.width > 0 && m.height > 0 && m.h_total > 0 && m.v_total > 0 && !m.ycbcr420_only
            })
        };
        let native = self.preferred.as_ref().and_then(|p| {
            rank(candidates().filter(|m| m.width == p.width && m.height == p.height))
        });
        native.or_else(|| rank(candidates()))
    }
}

/// The first mode no later one beats on [`is_higher_priority`]: a full tie
/// keeps the earlier mode.
fn rank<'a>(modes: impl Iterator<Item = &'a EdidMode>) -> Option<&'a EdidMode> {
    modes.fold(None, |best, m| match best {
        Some(b) if !is_higher_priority(m, b) => Some(b),
        _ => Some(m),
    })
}

/// `a` beats `b` on upstream's top-mode chain (WhatCable
/// `EDIDInfo.isHigherPriority`), field by field: picture pixels per second
/// at the refresh rounded to whole hertz (width x height x rounded refresh,
/// halved for interlaced; blanking left out), picture area, rounded refresh,
/// pixel clock, exact refresh. Not the clock first: it counts blanking, so
/// the same picture at a lower refresh can carry the higher clock (CTA 4K50
/// at 594 MHz against CVT-RB 4K60 at 533.25 MHz). Refresh is rounded so
/// that two entries for one mode are told apart by clock, and rounding keeps
/// the chain a strict ordering. A full tie is `false`.
pub(crate) fn is_higher_priority(a: &EdidMode, b: &EdidMode) -> bool {
    let a_refresh = a.refresh_hz().round();
    let b_refresh = b.refresh_hz().round();
    // Widened before multiplying: u32 x u32 can overflow u32.
    let a_area = u64::from(a.width) * u64::from(a.height);
    let b_area = u64::from(b.width) * u64::from(b.height);
    let rate = |area: u64, refresh: f64, interlaced: bool| {
        area as f64 * refresh / if interlaced { 2.0 } else { 1.0 }
    };
    let a_rate = rate(a_area, a_refresh, a.interlaced);
    let b_rate = rate(b_area, b_refresh, b.interlaced);
    if a_rate != b_rate {
        return a_rate > b_rate;
    }
    if a_area != b_area {
        return a_area > b_area;
    }
    if a_refresh != b_refresh {
        return a_refresh > b_refresh;
    }
    if a.pixel_clock_hz != b.pixel_clock_hz {
        return a.pixel_clock_hz > b.pixel_clock_hz;
    }
    a.refresh_hz() > b.refresh_hz()
}

/// Parse a whole EDID buffer: the base block plus every complete extension
/// block present (upstream `EDIDInfo.init?(_:)`).
///
/// Under 128 bytes gives [`EdidError::TooShort`], a wrong header
/// [`EdidError::BadHeader`]. Anything else is a best-effort `Ok`, even with
/// no mode or a bad checksum (upstream returns nil when no mode is found;
/// a display entry still wants the name and version).
pub fn parse(bytes: &[u8]) -> Result<EdidInfo, EdidError> {
    let base = bytes.get(..walker::BLOCK_LEN).ok_or(EdidError::TooShort)?;
    if base.get(..8) != Some(&HEADER[..]) {
        return Err(EdidError::BadHeader);
    }
    let walked = walker::walk(bytes);
    Ok(EdidInfo {
        pnp_id: pnp_id(base),
        edid_version: base.get(18..20).map(|v| format!("{}.{}", v[0], v[1])),
        monitor_name: walked.base.monitor_name,
        modes: walked.modes,
        preferred: walked.base.preferred,
        base_checksum_ok: walker::checksum_valid(base),
        blocks: walked.blocks,
        declared_extension_count: base.get(126).copied().unwrap_or(0),
        range_limits: walked.base.range_limits,
        undecoded_standard_timings: walked.base.undecoded,
    })
}

/// Bytes 8-9, big-endian: three 5-bit letters, 1 = `A`.
fn pnp_id(base: &[u8]) -> Option<String> {
    let v = u16::from_be_bytes([*base.get(8)?, *base.get(9)?]);
    [(v >> 10) & 0x1F, (v >> 5) & 0x1F, v & 0x1F]
        .iter()
        .map(|&n| {
            (1..=26)
                .contains(&n)
                .then(|| char::from(b'A' + (n as u8) - 1))
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod testutil {
    //! Byte builders for EDID tests (upstream `EDIDTestBuilder.swift` and
    //! `EDIDInfoTests.hexBytes`, MIT).

    pub(crate) use super::test_vectors::{hex, G34W_BASE};

    /// A 128-byte base block: header, version, established bytes 35-37,
    /// standard timings (unused slots `01 01`), the four descriptors (empty
    /// slots zero). Checksum not set; see [`with_checksum`].
    pub(crate) fn base_block(
        version: (u8, u8),
        established: (u8, u8, u8),
        standard: &[(u8, u8)],
        descriptors: &[[u8; 18]],
    ) -> Vec<u8> {
        let mut b = vec![0u8; 128];
        b[..8].copy_from_slice(&super::HEADER);
        b[18] = version.0;
        b[19] = version.1;
        b[35] = established.0;
        b[36] = established.1;
        b[37] = established.2;
        for i in 0..8 {
            let (b1, b2) = standard.get(i).copied().unwrap_or((0x01, 0x01));
            b[38 + i * 2] = b1;
            b[39 + i * 2] = b2;
        }
        for (d, off) in descriptors.iter().zip([54usize, 72, 90, 108]) {
            b[off..off + 18].copy_from_slice(d);
        }
        b
    }

    /// An 18-byte display descriptor: three zero bytes, the tag, then up to
    /// 14 payload bytes.
    pub(crate) fn descriptor(tag: u8, payload: &[u8]) -> [u8; 18] {
        let mut d = [0u8; 18];
        d[3] = tag;
        for (i, &b) in payload.iter().take(14).enumerate() {
            d[4 + i] = b;
        }
        d
    }

    /// Set the last byte so the buffer sums to 0 mod 256.
    pub(crate) fn with_checksum(mut b: Vec<u8>) -> Vec<u8> {
        if let Some(last) = b.len().checked_sub(1) {
            b[last] = 0;
            let sum = b.iter().fold(0u8, |a, &x| a.wrapping_add(x));
            b[last] = 0u8.wrapping_sub(sum);
        }
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use test_vectors::SAMSUNG;

    #[test]
    fn samsung_parses_to_name_pnp_id_version_and_checksums() {
        assert_eq!(SAMSUNG.len(), 256);
        let info = parse(SAMSUNG).expect("Samsung EDID parses");
        assert_eq!(info.monitor_name.as_deref(), Some("LS34A650U"));
        assert_eq!(info.pnp_id.as_deref(), Some("SAM"));
        assert_eq!(info.edid_version.as_deref(), Some("1.3"));
        assert!(info.base_checksum_ok);
        assert_eq!(info.declared_extension_count, 1);
        assert_eq!(
            info.blocks,
            vec![BlockFact {
                index: 1,
                kind: BlockKind::Cta,
                checksum_ok: true
            }]
        );
    }

    #[test]
    fn samsung_preferred_is_the_first_detailed_timing() {
        let info = parse(SAMSUNG).unwrap();
        let p = info.preferred.expect("preferred mode");
        assert_eq!((p.width, p.height), (3440, 1440));
        assert_eq!(p.pixel_clock_hz, 319_750_000);
        assert!((p.refresh_hz() - 59.97).abs() < 0.01, "{}", p.refresh_hz());
        assert_eq!(p.source, ModeSource::DetailedTiming { block: 0, index: 0 });
        assert!(info.modes.contains(&p));
    }

    #[test]
    fn samsung_range_limits() {
        let r = parse(SAMSUNG).unwrap().range_limits.expect("0xFD");
        assert_eq!((r.min_vertical_hz, r.max_vertical_hz), (50, 100));
        assert_eq!((r.min_horizontal_khz, r.max_horizontal_khz), (30, 151));
        assert_eq!(r.max_pixel_clock_hz, Some(600_000_000));
        assert_eq!(r.timing_support, TimingSupport::DefaultGtf);
    }

    /// D-06: an injected ID serial and serial-string descriptor never reach
    /// the model.
    #[test]
    fn serial_bytes_never_reach_the_model() {
        let mut bytes = SAMSUNG.to_vec();
        bytes[12..16].copy_from_slice(b"NAB0");
        assert_eq!(&bytes[108..113], &[0, 0, 0, 0xFF, 0]);
        bytes[113..126].copy_from_slice(b"SECRET1234567");
        let info = parse(&bytes).expect("still parses");
        assert!(!info.base_checksum_ok);
        let dbg = format!("{info:?}");
        assert!(!dbg.contains("SECRET1234567"), "{dbg}");
        assert!(!dbg.contains("NAB0"), "{dbg}");
        assert!(!dbg.contains("SECRET"), "{dbg}");
    }

    /// D-04: no prefix of the fixture panics.
    #[test]
    fn every_prefix_returns_without_panic() {
        for len in 0..=SAMSUNG.len() {
            let r = parse(&SAMSUNG[..len]);
            if len < 128 {
                assert_eq!(r, Err(EdidError::TooShort), "len {len}");
            } else {
                assert!(r.is_ok(), "len {len}");
            }
        }
    }

    #[test]
    fn a_trailing_partial_block_is_ignored() {
        let info = parse(&SAMSUNG[..200]).unwrap();
        assert!(info.blocks.is_empty());
        assert_eq!(info.declared_extension_count, 1);
    }

    #[test]
    fn bad_header_is_an_error() {
        let mut bytes = SAMSUNG.to_vec();
        bytes[0] = 0x01;
        assert_eq!(parse(&bytes), Err(EdidError::BadHeader));
        assert_eq!(parse(&[0xFF; 128]), Err(EdidError::BadHeader));
    }

    #[test]
    fn extension_kinds_and_checksums() {
        let mut bytes = SAMSUNG[..128].to_vec();
        let mut displayid = vec![0u8; 128];
        displayid[0] = 0x70;
        displayid[1] = 0x12;
        bytes.extend(testutil::with_checksum(displayid));
        let mut vtb = vec![0u8; 128];
        vtb[0] = 0x10;
        bytes.extend(vtb); // checksum left wrong on purpose
        bytes.extend([0u8; 128]);
        let mut map = vec![0u8; 128];
        map[0] = 0xF0;
        bytes.extend(testutil::with_checksum(map));
        let kinds: Vec<_> = parse(&bytes)
            .unwrap()
            .blocks
            .into_iter()
            .map(|b| (b.index, b.kind, b.checksum_ok))
            .collect();
        assert_eq!(
            kinds,
            vec![
                (1, BlockKind::DisplayId { version: 0x12 }, true),
                (2, BlockKind::Unknown { tag: 0x10 }, false),
                (3, BlockKind::Padding, true),
                (4, BlockKind::BlockMap, true),
            ]
        );
    }

    /// Upstream `parsesPreferredMode`, `parsesMaxCapability`,
    /// `parsesNameAndVersion`.
    #[test]
    fn g34w_base_block() {
        let info = parse(&testutil::hex(testutil::G34W_BASE)).unwrap();
        assert_eq!(info.monitor_name.as_deref(), Some("LEN G34w-10"));
        assert_eq!(info.edid_version.as_deref(), Some("1.3"));
        assert!(info.base_checksum_ok);
        let p = info.preferred.unwrap();
        assert_eq!(
            (p.width, p.height, p.pixel_clock_hz),
            (3440, 1440, 319_890_000)
        );
        assert_eq!(p.refresh_hz().round(), 60.0);
        let r = info.range_limits.unwrap();
        assert_eq!(r.max_vertical_hz, 100);
        assert_eq!(r.max_pixel_clock_hz, Some(600_000_000));
    }

    fn range_limits_of(version: (u8, u8), fd_payload: &[u8]) -> RangeLimits {
        let fd = testutil::descriptor(0xFD, fd_payload);
        let bytes = testutil::with_checksum(testutil::base_block(version, (0, 0, 0), &[], &[fd]));
        parse(&bytes).unwrap().range_limits.expect("0xFD")
    }

    /// Upstream `baseBlockSyntheticCVTRangeLimitsStandardTiming`,
    /// `baseBlockSyntheticSecondaryGTFStandardTiming`,
    /// `baseBlockSyntheticZeroedSecondaryGTFCurveUsesDefaultCurve` and
    /// `baseBlockUnknownRangeLimitsFromCorpus` (timing-support decode only).
    #[test]
    fn range_limits_timing_support() {
        let cvt = range_limits_of(
            (1, 4),
            &[
                0x00, 40, 90, 20, 100, 20, 0x04, 0x11, 0x00, 0x00, 0x00, 0x18, 0x00, 60,
            ],
        );
        assert_eq!(
            cvt.timing_support,
            TimingSupport::Cvt {
                version: "1.1".into(),
                max_active_pixels_per_line: None,
                standard_blanking: true,
                reduced_blanking: true,
                preferred_refresh_hz: Some(60),
                real_max_pixel_clock_hz: None,
            }
        );
        assert_eq!(cvt.max_pixel_clock_hz, Some(200_000_000));

        let secondary = range_limits_of(
            (1, 3),
            &[
                0x00, 0x30, 0xA0, 0x1E, 0x79, 0x1C, 0x02, 0x00, 0x28, 0x50, 0x10, 0x0E, 0x80, 0x46,
            ],
        );
        assert_eq!(
            secondary.timing_support,
            TimingSupport::SecondaryGtf {
                start_frequency_khz: 80,
                c: 40.0,
                m: 3600,
                k: 128,
                j: 35.0
            }
        );

        let zeroed = range_limits_of(
            (1, 3),
            &[
                0x00, 0x30, 0xA0, 0x1E, 0x79, 0x1C, 0x02, 0, 0, 0, 0, 0, 0, 0,
            ],
        );
        assert_eq!(zeroed.timing_support, TimingSupport::DefaultGtf);

        let unknown = range_limits_of((1, 4), &[0x00, 0x2F, 0x4B, 0x18, 0x54, 0x13, 0xFF]);
        assert_eq!(
            unknown.timing_support,
            TimingSupport::Unknown { byte: 0xFF }
        );
        assert_eq!((unknown.min_vertical_hz, unknown.max_vertical_hz), (47, 75));
        assert_eq!(
            (unknown.min_horizontal_khz, unknown.max_horizontal_khz),
            (24, 84)
        );
        assert_eq!(unknown.max_pixel_clock_hz, Some(190_000_000));

        // EDID 1.4 offset flags add 255 to the rates.
        let offsets = range_limits_of((1, 4), &[0x0F, 1, 2, 3, 4, 0, 0x01]);
        assert_eq!(
            (offsets.min_vertical_hz, offsets.max_vertical_hz),
            (256, 257)
        );
        assert_eq!(
            (offsets.min_horizontal_khz, offsets.max_horizontal_khz),
            (258, 259)
        );
        assert_eq!(offsets.max_pixel_clock_hz, None);
        assert_eq!(offsets.timing_support, TimingSupport::RangeLimitsOnly);
    }

    #[test]
    fn pnp_id_rejects_out_of_range_letters() {
        let mut b = vec![0u8; 10];
        assert_eq!(pnp_id(&b), None); // 0 is not a letter
        b[8] = 0x7F; // first letter 31
        b[9] = 0xFF;
        assert_eq!(pnp_id(&b), None);
        b[8] = 0x30; // 0x30AE = LEN
        b[9] = 0xAE;
        assert_eq!(pnp_id(&b).as_deref(), Some("LEN"));
    }

    fn mode(w: u32, h: u32, totals: (u32, u32), clock_hz: u64, source: ModeSource) -> EdidMode {
        EdidMode {
            width: w,
            height: h,
            h_total: totals.0,
            v_total: totals.1,
            pixel_clock_hz: clock_hz,
            interlaced: false,
            ycbcr420_only: false,
            source,
        }
    }

    fn dtd(index: u32) -> ModeSource {
        ModeSource::DetailedTiming { block: 0, index }
    }

    fn info_with(modes: Vec<EdidMode>, preferred: Option<EdidMode>) -> EdidInfo {
        EdidInfo {
            pnp_id: None,
            edid_version: None,
            monitor_name: None,
            modes,
            preferred,
            base_checksum_ok: true,
            blocks: Vec::new(),
            declared_extension_count: 0,
            range_limits: None,
            undecoded_standard_timings: Vec::new(),
        }
    }

    /// Upstream `EDIDInfo.topMode`: the whole list ranked by
    /// `isHigherPriority`, no native-picture or 4:2:0 filter.
    fn upstream_top(modes: &[EdidMode]) -> Option<&EdidMode> {
        rank(
            modes
                .iter()
                .filter(|m| m.width > 0 && m.height > 0 && m.h_total > 0 && m.v_total > 0),
        )
    }

    fn g34w_full() -> Vec<u8> {
        [
            test_vectors::hex(test_vectors::G34W_BASE),
            test_vectors::hex(test_vectors::G34W_EXTENSION),
        ]
        .concat()
    }

    /// 07-RESEARCH "Real-hardware sanity": the CTA block's VICs and DTDs.
    #[test]
    fn samsung_modes_include_the_cta_vics_and_dtds() {
        let info = parse(SAMSUNG).unwrap();
        let vics: Vec<(u8, bool, bool)> = info
            .modes
            .iter()
            .filter_map(|m| match m.source {
                ModeSource::CtaVic {
                    block: 1,
                    vic,
                    native,
                    ycbcr420_only,
                } => Some((vic, native, ycbcr420_only)),
                _ => None,
            })
            .collect();
        assert_eq!(
            vics,
            [16, 31, 4, 19, 3, 18, 93, 96, 97]
                .iter()
                .map(|&v| (v, v == 16, false))
                .collect::<Vec<_>>()
        );
        let dtds: Vec<&EdidMode> = info
            .modes
            .iter()
            .filter(|m| matches!(m.source, ModeSource::CtaDetailedTiming { block: 1, .. }))
            .collect();
        assert_eq!(dtds.len(), 4);
        let first = dtds[0];
        assert_eq!((first.width, first.height), (3440, 1440));
        assert_eq!(first.pixel_clock_hz, 543_500_000);
        assert_eq!((first.h_total, first.v_total), (3600, 1510));
    }

    /// D-05a: the Samsung top mode is its native 3440x1440 at 100 Hz, not
    /// VIC 97's scaled 3840x2160, which upstream's whole-list chain picks.
    #[test]
    fn samsung_top_mode_is_the_native_100_hz_picture() {
        let info = parse(SAMSUNG).unwrap();
        let top = info.top_mode().expect("top mode");
        assert_eq!((top.width, top.height), (3440, 1440));
        assert_eq!(top.pixel_clock_hz, 543_500_000);
        assert!(
            (top.refresh_hz() - 99.98).abs() < 0.01,
            "{}",
            top.refresh_hz()
        );
        assert_eq!(
            top.source,
            ModeSource::CtaDetailedTiming { block: 1, index: 0 }
        );

        let upstream = upstream_top(&info.modes).unwrap();
        assert_eq!((upstream.width, upstream.height), (3840, 2160));
        assert!(matches!(
            upstream.source,
            ModeSource::CtaVic { vic: 97, .. }
        ));
    }

    /// A Y420VDB VIC is 4:2:0-only and never the top, even with the most
    /// pixels; upstream's whole-list chain would pick it.
    #[test]
    fn a_ycbcr420_only_vic_is_never_the_top() {
        // No DTD (so no preferred mode), Established Timing 640x480@60, and a
        // CTA block whose only data block is a Y420VDB naming VIC 97.
        let mut base = testutil::base_block((1, 4), (0x20, 0, 0), &[], &[]);
        base[126] = 1;
        let mut cta = vec![0u8; 128];
        cta[..7].copy_from_slice(&[0x02, 0x03, 7, 0x00, 0xE2, 0x0E, 97]);
        let bytes = [testutil::with_checksum(base), testutil::with_checksum(cta)].concat();
        let info = parse(&bytes).unwrap();
        assert!(info.preferred.is_none());
        let vic97 = info.modes.iter().find(|m| m.ycbcr420_only).expect("VIC 97");
        assert_eq!(
            vic97.source,
            ModeSource::CtaVic {
                block: 1,
                vic: 97,
                native: false,
                ycbcr420_only: true
            }
        );
        assert_eq!(upstream_top(&info.modes), Some(vic97));
        let top = info.top_mode().unwrap();
        assert_eq!((top.width, top.height), (640, 480));
    }

    /// D-05a fallback: with no preferred mode every non-4:2:0 mode with a
    /// picture and totals ranks; a 128x0 detailed timing stays in `modes`
    /// but is never the top.
    #[test]
    fn without_a_preferred_mode_all_whole_modes_rank() {
        let p1080 = mode(1920, 1080, (2200, 1125), 148_500_000, dtd(0));
        let zero_high = mode(128, 0, (144, 0), 640_000_000, dtd(1));
        let p720 = mode(1280, 720, (1650, 750), 74_250_000, dtd(2));
        let info = info_with(vec![zero_high.clone(), p720, p1080.clone()], None);
        assert!(info.modes.contains(&zero_high));
        assert_eq!(info.top_mode(), Some(&p1080));
    }

    /// D-05a fallback: a preferred picture no candidate shares (a 4:2:0-only
    /// preferred, here) falls back to every candidate.
    #[test]
    fn a_preferred_picture_no_candidate_has_falls_back_to_all() {
        let mut preferred = mode(3840, 2160, (4400, 2250), 594_000_000, dtd(0));
        preferred.ycbcr420_only = true;
        let p1080 = mode(1920, 1080, (2200, 1125), 148_500_000, dtd(1));
        let info = info_with(vec![preferred.clone(), p1080.clone()], Some(preferred));
        assert_eq!(info.top_mode(), Some(&p1080));
    }

    /// Upstream `topModePrefersRefreshOverClock` (#677): the same picture at
    /// a higher refresh beats a higher clock that only carries blanking.
    #[test]
    fn ranking_prefers_refresh_over_clock() {
        let rb60 = mode(3840, 2160, (4000, 2222), 533_250_000, dtd(0));
        let cta50 = mode(
            3840,
            2160,
            (5280, 2250),
            594_000_000,
            ModeSource::CtaVic {
                block: 1,
                vic: 96,
                native: false,
                ycbcr420_only: false,
            },
        );
        let modes = vec![rb60.clone(), cta50];
        assert_eq!(upstream_top(&modes), Some(&rb60));
        assert_eq!(info_with(modes, Some(rb60.clone())).top_mode(), Some(&rb60));
    }

    /// Upstream `sameModeTwinsRankByClock`: two entries for one 4K60 are told
    /// apart by clock, not by thousandths of a hertz.
    #[test]
    fn ranking_tells_twins_apart_by_clock() {
        let dtd60 = mode(3840, 2160, (4000, 2222), 533_290_000, dtd(0));
        let vic97 = mode(
            3840,
            2160,
            (4400, 2250),
            594_000_000,
            ModeSource::CtaVic {
                block: 1,
                vic: 97,
                native: false,
                ycbcr420_only: false,
            },
        );
        assert!(dtd60.refresh_hz() > vic97.refresh_hz(), "fixture guard");
        let modes = vec![dtd60.clone(), vic97.clone()];
        assert_eq!(upstream_top(&modes), Some(&vic97));
        assert_eq!(info_with(modes, Some(dtd60)).top_mode(), Some(&vic97));
    }

    /// Upstream `topModeIsOrderIndependent`, plus: a full tie keeps the
    /// earlier mode.
    #[test]
    fn ranking_never_depends_on_list_order() {
        let a = mode(1920, 1080, (2200, 1350), 177_012_000, dtd(0));
        let b = mode(1920, 1080, (2200, 1125), 148_500_000, dtd(1));
        let c = mode(1920, 1080, (2080, 1111), 139_577_000, dtd(2));
        let orders = [
            [&a, &b, &c],
            [&c, &a, &b],
            [&b, &c, &a],
            [&c, &b, &a],
            [&a, &c, &b],
            [&b, &a, &c],
        ];
        let tops: Vec<EdidMode> = orders
            .iter()
            .map(|o| {
                let modes: Vec<EdidMode> = o.iter().map(|&m| m.clone()).collect();
                upstream_top(&modes).unwrap().clone()
            })
            .collect();
        assert!(tops.windows(2).all(|w| w[0] == w[1]), "{tops:?}");

        let first = mode(1920, 1080, (2200, 1125), 148_500_000, dtd(0));
        let twin = mode(1920, 1080, (2200, 1125), 148_500_000, dtd(1));
        assert!(!is_higher_priority(&twin, &first));
        assert_eq!(upstream_top(&[first.clone(), twin]), Some(&first));
    }

    /// Upstream `parsesFullBlockWithExtension`, `scansAllDetailedTimings`,
    /// `ceilingIsNotAMode` and `ctaG34wVICsAndDTDs`.
    #[test]
    fn g34w_with_its_cta_extension() {
        let bytes = g34w_full();
        assert_eq!(bytes.len(), 256);
        let info = parse(&bytes).unwrap();
        assert_eq!(info.preferred.as_ref().map(|p| p.width), Some(3440));
        assert_eq!(
            info.range_limits.as_ref().unwrap().max_pixel_clock_hz,
            Some(600_000_000)
        );

        let mut vics: Vec<(u8, bool)> = info
            .modes
            .iter()
            .filter_map(|m| match m.source {
                ModeSource::CtaVic {
                    block: 1,
                    vic,
                    native,
                    ycbcr420_only: false,
                } => Some((vic, native)),
                _ => None,
            })
            .collect();
        assert_eq!(vics.len(), 11);
        assert_eq!(
            vics.iter().filter(|v| v.1).map(|v| v.0).collect::<Vec<_>>(),
            vec![16]
        );
        vics.sort_unstable();
        assert_eq!(
            vics.iter().map(|v| v.0).collect::<Vec<_>>(),
            vec![1, 2, 3, 4, 5, 16, 18, 19, 20, 31, 78]
        );
        let clocks: Vec<u64> = info
            .modes
            .iter()
            .filter(|m| matches!(m.source, ModeSource::CtaDetailedTiming { block: 1, .. }))
            .map(|m| m.pixel_clock_hz)
            .collect();
        assert_eq!(
            clocks,
            vec![533_160_000, 85_500_000, 241_700_000, 266_580_000]
        );

        let up = upstream_top(&info.modes).unwrap();
        assert_eq!(
            (up.width, up.height, up.pixel_clock_hz),
            (3440, 1440, 533_160_000)
        );
        assert_eq!(info.top_mode(), Some(up));
    }

    /// Upstream `extensionModeBecomesTopTiming`: a 640 MHz 128x64 CTA DTD
    /// tops the whole list, while D-05a keeps the native 3440x1440 picture.
    #[test]
    fn a_tiny_fast_cta_dtd_tops_upstream_but_not_the_native_rank() {
        let mut bytes = test_vectors::hex(test_vectors::G34W_BASE);
        let mut ext = vec![0u8; 128];
        ext[..11].copy_from_slice(&[0x02, 0x03, 0x04, 0, 0x00, 0xFA, 0x80, 0x10, 0, 0x40, 0x08]);
        bytes.extend(ext);
        let info = parse(&bytes).unwrap();
        assert_eq!(
            upstream_top(&info.modes).unwrap().pixel_clock_hz,
            640_000_000
        );
        assert_eq!(
            info.range_limits.as_ref().unwrap().max_pixel_clock_hz,
            Some(600_000_000)
        );
        let top = info.top_mode().unwrap();
        assert_eq!((top.width, top.height), (3440, 1440));
    }

    /// Upstream `parsesLGUltraFine`.
    #[test]
    fn lg_ultrafine() {
        let info = parse(&test_vectors::hex(test_vectors::LG_ULTRAFINE)).unwrap();
        assert_eq!(info.monitor_name.as_deref(), Some("LG UltraFine"));
        let p = info.preferred.as_ref().unwrap();
        assert_eq!((p.width, p.height), (3840, 2160));
        let r = info.range_limits.as_ref().unwrap();
        assert_eq!(r.max_vertical_hz, 60);
        assert_eq!(r.max_pixel_clock_hz, Some(600_000_000));
    }

    #[test]
    fn edid_error_displays() {
        assert!(EdidError::TooShort.to_string().contains("128"));
        assert!(EdidError::BadHeader.to_string().contains("header"));
    }
}
