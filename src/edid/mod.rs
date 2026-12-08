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
mod established;
mod formulas;
mod mode;
mod tables;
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

    /// The Lenovo G34w-10 base block from upstream `EDIDInfoTests.g34wBaseBlock`
    /// (EDID 1.3, default-GTF 0xFD), 0xFF serial descriptor zeroed and the
    /// checksum fixed.
    pub(crate) const G34W_BASE: &str = concat!(
        "00ffffffffffff0030aea16600000000341d010380502178b6ee95a3544c9926",
        "0f5054afef0081c081809500a9c0b300d1c0714f818af57c70a0d0a029503020",
        "35001d4e3100001a000000ff0000000000000000000000000000000000fd0030",
        "6417a03c000a202020202020000000fc004c454e20473334772d31300a2001bd",
    );

    /// Decode a hex string, ignoring whitespace.
    pub(crate) fn hex(s: &str) -> Vec<u8> {
        let s: String = s.split_whitespace().collect();
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
            .collect()
    }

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

    /// This host's Samsung LS34A650U, serial bytes and the 0xFF descriptor
    /// zeroed, both checksums fixed (07-RESEARCH "Real-hardware sanity").
    const SAMSUNG: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/edid/samsung-ls34a650u.bin"
    ));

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

    #[test]
    fn edid_error_displays() {
        assert!(EdidError::TooShort.to_string().contains("128"));
        assert!(EdidError::BadHeader.to_string().contains("header"));
    }
}
