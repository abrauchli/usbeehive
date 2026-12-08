//! Decoders for the ten DisplayID timing record layouts.
//!
//! Ported from WhatCable
//! (`Sources/WhatCableCore/Display/EDIDDisplayIDTimingDecoders.swift` at
//! 96c118e2), MIT, Copyright (c) 2026 Darryl Morley.
//! Byte layouts from edid-decode (v4l-utils,
//! `utils/edid-decode/parse-displayid-block.cpp`, commit
//! f341ed8e3742118a86619e5f499017db2de30d94), MIT; see
//! THIRD_PARTY_NOTICES.md.
//!
//! Each decoder takes one record's own bytes (`x[0]` is byte 0 of the
//! record) and returns the mode it declares, or `None` when the slice is
//! too short or the record is invalid. No walking happens here: the
//! DisplayID section walker and the CTA embedded-DisplayID walker both call
//! these. Only fields that reach [`EdidMode`] are read.
//!
//! Interlaced records (Types I, II, VI carry a flag) keep `height` as the
//! frame's active lines and `v_total` as `vact + vblank`, straight off the
//! record; [`EdidMode::refresh_hz`] doubles the frame rate to the field
//! rate edid-decode prints.

use super::base_block;
use super::formulas::{self, CvtBlanking};
use super::mode::{DisplayIdTimingType, EdidMode, ModeSource};
use super::tables;

/// A pixel clock above this many kHz exceeds the Type I / VII format's
/// maximum (`parse_displayid_type_1_7_timing`); no mode is carried for it.
const MAX_TYPE_I_VII_CLOCK_KHZ: u64 = 16_777_216;

fn source(
    block: u32,
    timing_type: DisplayIdTimingType,
    index: u32,
    embedded_in_cta: bool,
) -> ModeSource {
    ModeSource::DisplayId {
        block,
        timing_type,
        index,
        embedded_in_cta,
    }
}

/// Little-endian 16-bit field at `x[i]`, `x[i + 1]`.
fn le16(x: &[u8], i: usize) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes([*x.get(i)?, *x.get(i + 1)?])))
}

/// Little-endian 24-bit field at `x[i]` to `x[i + 2]`.
fn le24(x: &[u8], i: usize) -> Option<u64> {
    Some(u64::from(*x.get(i)?) | u64::from(*x.get(i + 1)?) << 8 | u64::from(*x.get(i + 2)?) << 16)
}

/// Type I (tag 0x03, DisplayID 1.x, 10 kHz clock units) and Type VII (tag
/// 0x22, DisplayID 2.x, 1 kHz units): 20 bytes, plus 0 to 7 extra bytes for
/// Type VII revision 2 records, which are not read
/// (`parse_displayid_type_1_7_timing`, upstream `typeIorVII`). Byte 3 bit 4
/// is the interlaced flag. Any other clock unit gives `None`.
pub(crate) fn type_i_or_vii(
    x: &[u8],
    clock_unit_hz: u64,
    block: u32,
    index: u32,
    embedded_in_cta: bool,
) -> Option<EdidMode> {
    let x = x.get(..20)?;
    let timing_type = match clock_unit_hz {
        10_000 => DisplayIdTimingType::TypeI,
        1_000 => DisplayIdTimingType::TypeVII,
        _ => return None,
    };
    let clock_units = 1 + le24(x, 0)?;
    if clock_units * clock_unit_hz / 1000 > MAX_TYPE_I_VII_CLOCK_KHZ {
        return None;
    }
    let hact = 1 + le16(x, 4)?;
    let hblank = 1 + le16(x, 6)?;
    let vact = 1 + le16(x, 12)?;
    let vblank = 1 + le16(x, 14)?;
    Some(EdidMode {
        width: hact,
        height: vact,
        h_total: hact + hblank,
        v_total: vact + vblank,
        pixel_clock_hz: clock_units * clock_unit_hz,
        interlaced: x[3] & 0x10 != 0,
        ycbcr420_only: false,
        source: source(block, timing_type, index, embedded_in_cta),
    })
}

/// Whether a Type I / VII record declares itself preferred: byte 3 bit 7,
/// read only when the data block's revision (`revision_byte & 0x07`) is
/// below 2; in revision 2 the bit means YCbCr 4:2:0 instead
/// (`if (block_rev < 2 && (x[3] & 0x80))`, upstream
/// `typeIorVIIPreferredFlag`).
pub(crate) fn type_i_or_vii_preferred_flag(x: &[u8], revision_byte: u8) -> bool {
    revision_byte & 0x07 < 2 && x.get(3).is_some_and(|b| b & 0x80 != 0)
}

/// Type II (tag 0x04), 11 bytes, 10 kHz units; horizontal values in 8-pixel
/// steps with an 8 offset (`parse_displayid_type_2_timing`, upstream
/// `typeII`).
pub(crate) fn type_ii(x: &[u8], block: u32, index: u32) -> Option<EdidMode> {
    let x = x.get(..11)?;
    let clock_units = 1 + le24(x, 0)?;
    let hact = 8 + 8 * (u32::from(x[4]) | u32::from(x[5] & 0x01) << 8);
    let hblank = 8 + 8 * u32::from((x[5] & 0xFE) >> 1);
    let vact = 1 + (u32::from(x[7]) | u32::from(x[8] & 0x0F) << 8);
    let vblank = 1 + u32::from(x[9]);
    Some(EdidMode {
        width: hact,
        height: vact,
        h_total: hact + hblank,
        v_total: vact + vblank,
        pixel_clock_hz: clock_units * 10_000,
        interlaced: x[3] & 0x10 != 0,
        ycbcr420_only: false,
        source: source(block, DisplayIdTimingType::TypeII, index, false),
    })
}

/// Type III (tag 0x05), 3 bytes, CVT: byte 0 bits 3-0 the aspect code the
/// height comes from, bits 6-4 equal to 1 select reduced blanking v1; byte 1
/// the width in 8-pixel steps plus 8; byte 2 bits 6-0 the refresh minus 1
/// (`parse_displayid_type_3_timing`, upstream `typeIII`).
pub(crate) fn type_iii(x: &[u8], block: u32, index: u32) -> Option<EdidMode> {
    let x = x.get(..3)?;
    let (h_ratio, v_ratio) = aspect_ratio(x[0] & 0x0F);
    let blanking = if (x[0] & 0x70) >> 4 == 1 {
        CvtBlanking::ReducedV1
    } else {
        CvtBlanking::Standard
    };
    let hact = 8 + 8 * u32::from(x[1]);
    let vact = hact * v_ratio / h_ratio;
    let refresh = 1 + u32::from(x[2] & 0x7F);
    cvt_mode(
        hact,
        vact,
        refresh,
        blanking,
        source(block, DisplayIdTimingType::TypeIII, index, false),
    )
}

/// Type IV (tag 0x06) and Type VIII (tag 0x23): a DMT id, a VIC or an HDMI
/// VIC (`code_type` 0, 1, 2; `parse_displayid_type_4_8_timing`, upstream
/// `typeIVorVIII`). HDMI VICs have no bundled table, and an id missing from
/// the DMT or VIC table gives nothing.
pub(crate) fn type_iv_or_viii(
    code_type: u8,
    id: u16,
    timing_type: DisplayIdTimingType,
    block: u32,
    index: u32,
    embedded_in_cta: bool,
) -> Option<EdidMode> {
    let id = u8::try_from(id).ok()?;
    let (width, height, h_total, v_total, khz, interlaced) = match code_type {
        0 => {
            let t = tables::dmt_by_id(id)?;
            (
                t.width,
                t.height,
                t.h_total,
                t.v_total,
                t.pixel_clock_khz,
                t.interlaced,
            )
        }
        1 => {
            let t = tables::vic(id)?;
            (
                t.width,
                t.height,
                t.h_total,
                t.v_total,
                t.pixel_clock_khz,
                t.interlaced,
            )
        }
        _ => return None,
    };
    Some(EdidMode {
        width,
        height,
        h_total,
        v_total,
        pixel_clock_hz: u64::from(khz) * 1000,
        interlaced,
        ycbcr420_only: false,
        source: source(block, timing_type, index, embedded_in_cta),
    })
}

/// Type V (tag 0x11), 7 bytes, always CVT reduced blanking v2
/// (`parse_displayid_type_5_timing`, upstream `typeV`).
pub(crate) fn type_v(x: &[u8], block: u32, index: u32) -> Option<EdidMode> {
    let x = x.get(..7)?;
    cvt_mode(
        1 + le16(x, 2)?,
        1 + le16(x, 4)?,
        1 + u32::from(x[6]),
        CvtBlanking::ReducedV2 {
            video_optimised: false,
        },
        source(block, DisplayIdTimingType::TypeV, index, false),
    )
}

/// Type VI (tag 0x13), 14 bytes (17 when byte 2 bit 6 adds the image-size
/// bytes; only the first 14 carry timing), 1 kHz units
/// (`parse_displayid_type_6_timing`, upstream `typeVI`).
pub(crate) fn type_vi(x: &[u8], block: u32, index: u32) -> Option<EdidMode> {
    let x = x.get(..14)?;
    let pixel_clock_khz =
        1 + (u64::from(x[0]) | u64::from(x[1]) << 8 | u64::from(x[2] & 0x3F) << 16);
    let hact = 1 + (u32::from(x[3]) | u32::from(x[4] & 0x3F) << 8);
    let vact = 1 + (u32::from(x[5]) | u32::from(x[6] & 0x3F) << 8);
    let hblank = 1 + (u32::from(x[7]) | u32::from(x[9] & 0x0F) << 8);
    let vblank = 1 + u32::from(x[11]);
    Some(EdidMode {
        width: hact,
        height: vact,
        h_total: hact + hblank,
        v_total: vact + vblank,
        pixel_clock_hz: pixel_clock_khz * 1000,
        interlaced: x[13] & 0x80 != 0,
        ycbcr420_only: false,
        source: source(block, DisplayIdTimingType::TypeVI, index, false),
    })
}

/// Type IX (tag 0x24), 6 bytes, CVT; byte 0 bits 2-0: 1 reduced blanking
/// v1, 2 v2, anything else standard (`parse_displayid_type_9_timing`,
/// upstream `typeIX`).
pub(crate) fn type_ix(x: &[u8], block: u32, index: u32) -> Option<EdidMode> {
    let x = x.get(..6)?;
    let blanking = match x[0] & 0x07 {
        1 => CvtBlanking::ReducedV1,
        2 => CvtBlanking::ReducedV2 {
            video_optimised: false,
        },
        _ => CvtBlanking::Standard,
    };
    cvt_mode(
        1 + le16(x, 1)?,
        1 + le16(x, 3)?,
        1 + u32::from(x[5]),
        blanking,
        source(block, DisplayIdTimingType::TypeIX, index, false),
    )
}

/// Type X (tag 0x2A), 6 to 8 bytes (`record_size` = 6 + the block revision
/// bits 6-4), CVT (`parse_displayid_type_10_timing`, upstream `typeX`):
///
/// - byte 0 bits 2-0: 1 RBv1, 2 RBv2, 3 RBv3, else standard blanking;
/// - byte 0 bit 4: with RBv2 the video-optimised rate, with RBv3 a 160
///   pixel horizontal blank instead of 80;
/// - byte 0 bit 3: with RBv3, early vsync;
/// - refresh is 1 + byte 5, plus byte 6 bits 1-0 as bits 9-8 in longer
///   records;
/// - byte 7 bit 0 (8-byte records): the 300 us minimum vertical blank
///   instead of 460 us;
/// - with RBv3 and a longer record: byte 6 bits 4-2 adjust the horizontal
///   blank by 8-pixel steps, bits 7-5 add 20 us (300 us base) or 35 us
///   (460 us base) each to the minimum vertical blank.
pub(crate) fn type_x(
    x: &[u8],
    record_size: usize,
    block: u32,
    index: u32,
    embedded_in_cta: bool,
) -> Option<EdidMode> {
    if !(6..=8).contains(&record_size) {
        return None;
    }
    let x = x.get(..record_size)?;
    let hact = 1 + le16(x, 1)?;
    let vact = 1 + le16(x, 3)?;
    let alternate = x[0] & 0x10 != 0;
    let early_vsync = x[0] & 0x08 != 0;
    let extra = x.get(6).copied().filter(|_| record_size > 6);
    let refresh = 1 + u32::from(x[5]) + extra.map_or(0, |b| u32::from(b & 0x03) << 8);

    let blanking = match x[0] & 0x07 {
        1 => CvtBlanking::ReducedV1,
        2 => CvtBlanking::ReducedV2 {
            video_optimised: alternate,
        },
        3 => {
            let mut h_blank: i64 = if alternate { 160 } else { 80 };
            let alt_min_v_blank = x.get(7).is_some_and(|b| b & 0x01 != 0);
            let mut v_blank_min: i64 = if alt_min_v_blank { 300 } else { 460 };
            if let Some(b6) = extra {
                let delta = i64::from((b6 >> 2) & 0x07);
                h_blank = if h_blank == 80 {
                    80 + 8 * delta
                } else if delta <= 5 {
                    160 + 8 * delta
                } else {
                    160 - (delta - 5) * 8
                };
                v_blank_min += i64::from((b6 >> 5) & 0x07) * if alt_min_v_blank { 20 } else { 35 };
            }
            CvtBlanking::ReducedV3 {
                h_blank,
                v_blank_min,
                early_vsync,
                alternate,
            }
        }
        _ => CvtBlanking::Standard,
    };
    cvt_mode(
        hact,
        vact,
        refresh,
        blanking,
        source(block, DisplayIdTimingType::TypeX, index, embedded_in_cta),
    )
}

/// The DisplayID aspect-ratio code table (Types I, VII and III). Code 8 is
/// undefined and 9 to 15 reserved; edid-decode's Type III derives the height
/// from 1:1 for them, and so does this.
fn aspect_ratio(code: u8) -> (u32, u32) {
    match code {
        1 => (5, 4),
        2 => (4, 3),
        3 => (15, 9),
        4 => (16, 9),
        5 => (16, 10),
        6 => (64, 27),
        7 => (256, 135),
        _ => (1, 1),
    }
}

/// `None` when the CVT formula has no finite timing for the record's
/// figures: the record yields no mode, and nothing is put in its place.
fn cvt_mode(
    width: u32,
    height: u32,
    refresh_hz: u32,
    blanking: CvtBlanking,
    source: ModeSource,
) -> Option<EdidMode> {
    let t = formulas::cvt(width, height, f64::from(refresh_hz), blanking, false)?;
    base_block::mode_from_timing(width, height, t, source)
}

#[cfg(test)]
mod tests {
    //! Upstream `EDIDDisplayIDTimingDecoderTests.swift`; every expected value
    //! there was read from edid-decode on the same bytes.

    use super::*;
    use crate::edid::test_vectors::hex;

    fn shape(m: Option<EdidMode>) -> String {
        match m {
            None => "none".into(),
            Some(m) => format!(
                "{}x{}{} h {} v {} {} kHz",
                m.width,
                m.height,
                if m.interlaced { "i" } else { "" },
                m.h_total,
                m.v_total,
                m.pixel_clock_hz / 1000
            ),
        }
    }

    fn want(w: u32, h: u32, h_total: u32, v_total: u32, khz: u64, interlaced: bool) -> String {
        format!(
            "{w}x{h}{} h {h_total} v {v_total} {khz} kHz",
            if interlaced { "i" } else { "" }
        )
    }

    const TYPE_I_INTERLACED: &str = "001d00147f07170157002b0037042c0003000900";
    const TYPE_II: &str = "013a0000ef44a437042c34";
    const TYPE_V: &str = "0000ff099f053b";
    const TYPE_VI_14: &str = "1344027f0737041757012b2c0304";
    const TYPE_VI_17: &str = "5baf43ff099f059f2f001f280204aa5f01";
    const TYPE_IX: &str = "02ff099f053b01ff0e6f083b007f07af043b";
    const TYPE_X_XIAOMI: &str = "01ff0e6f088f01ff099f059f01ff099f058f007f0737049f007f0737048f";
    const TYPE_X_RB3: &str = "1bff0e6f08ef680103ff099f05673d00127f0737043b0000137f073704771800";

    /// `typeIMAG274Q`
    #[test]
    fn type_i_mag274q() {
        let m = type_i_or_vii(
            &hex("a7230104ff099f002f001f009f05540002000400"),
            10_000,
            2,
            3,
            false,
        );
        assert_eq!(
            shape(m.clone()),
            want(2560, 1440, 2720, 1525, 746_640, false)
        );
        let m = m.unwrap();
        assert_eq!(m.source, source(2, DisplayIdTimingType::TypeI, 3, false));
        assert_eq!(m.refresh_hz().round(), 180.0);
    }

    /// `typeVIIHG573T42` and `typeVIIExtraBytesIgnored`
    #[test]
    fn type_vii_hg573t42_and_extra_bytes() {
        let rec = hex("3f461084ff0e9f002f801f006f083d0002000400");
        let m = type_i_or_vii(&rec, 1_000, 2, 0, false);
        assert_eq!(
            shape(m.clone()),
            want(3840, 2160, 4000, 2222, 1_066_560, false)
        );
        assert_eq!(
            m.unwrap().source,
            source(2, DisplayIdTimingType::TypeVII, 0, false)
        );
        let longer = [rec, vec![0xAB, 0xCD]].concat();
        let m = type_i_or_vii(&longer, 1_000, 1, 0, true);
        assert_eq!(
            shape(m.clone()),
            want(3840, 2160, 4000, 2222, 1_066_560, false)
        );
        assert_eq!(
            m.unwrap().source,
            source(1, DisplayIdTimingType::TypeVII, 0, true)
        );
    }

    /// `typeIInterlaced`, `typeIPixelClockCap`, `typeIShort`
    #[test]
    fn type_i_interlaced_cap_and_short() {
        let rec = hex(TYPE_I_INTERLACED);
        let m = type_i_or_vii(&rec, 10_000, 1, 0, false);
        assert_eq!(shape(m.clone()), want(1920, 1080, 2200, 1125, 74_250, true));
        assert_eq!(m.unwrap().refresh_hz().round(), 60.0);

        let mut capped = rec.clone();
        capped[..3].copy_from_slice(&[0xFF, 0xFF, 0xFF]);
        assert_eq!(type_i_or_vii(&capped, 10_000, 1, 0, false), None);

        assert_eq!(type_i_or_vii(&rec[..19], 10_000, 1, 0, false), None);
        assert_eq!(type_i_or_vii(&rec[..19], 1_000, 1, 0, false), None);
        assert_eq!(type_i_or_vii(&rec, 100, 1, 0, false), None);
    }

    /// `typeII`, `typeIIShort`
    #[test]
    fn type_ii_record() {
        let rec = hex(TYPE_II);
        let m = type_ii(&rec, 1, 0);
        assert_eq!(
            shape(m.clone()),
            want(1920, 1080, 2200, 1125, 148_500, false)
        );
        assert_eq!(
            m.unwrap().source,
            source(1, DisplayIdTimingType::TypeII, 0, false)
        );
        assert_eq!(type_ii(&rec[..10], 1, 0), None);
    }

    /// `typeIIIReducedBlanking`, `typeIIIStandardBlanking`, `typeIIIShort`
    #[test]
    fn type_iii_records() {
        let m = type_iii(&hex("14ef3b"), 1, 0);
        assert_eq!(
            shape(m.clone()),
            want(1920, 1080, 2080, 1111, 138_500, false)
        );
        assert_eq!(
            m.unwrap().source,
            source(1, DisplayIdTimingType::TypeIII, 0, false)
        );
        let m = type_iii(&hex("05d13b"), 1, 1);
        assert_eq!(shape(m), want(1680, 1050, 2240, 1089, 146_250, false));
        assert_eq!(type_iii(&[0x14, 0xEF], 1, 0), None);
    }

    /// `typeVIIIDMT`, `typeIVVIC`, `typeVIIIHDMIVIC`, `typeIVUnknownID`
    #[test]
    fn type_iv_and_viii_codes() {
        let m = type_iv_or_viii(0, 0x52, DisplayIdTimingType::TypeVIII, 1, 0, false);
        assert_eq!(
            shape(m.clone()),
            want(1920, 1080, 2200, 1125, 148_500, false)
        );
        assert_eq!(
            m.unwrap().source,
            source(1, DisplayIdTimingType::TypeVIII, 0, false)
        );
        let m = type_iv_or_viii(1, 97, DisplayIdTimingType::TypeIV, 1, 2, true);
        assert_eq!(
            shape(m.clone()),
            want(3840, 2160, 4400, 2250, 594_000, false)
        );
        assert_eq!(
            m.unwrap().source,
            source(1, DisplayIdTimingType::TypeIV, 2, true)
        );
        let t = DisplayIdTimingType::TypeIV;
        assert_eq!(type_iv_or_viii(2, 1, t, 1, 0, false), None);
        assert_eq!(type_iv_or_viii(0, 0, t, 1, 0, false), None);
        assert_eq!(type_iv_or_viii(1, 0, t, 1, 0, false), None);
        assert_eq!(type_iv_or_viii(3, 0x52, t, 1, 0, false), None);
        assert_eq!(type_iv_or_viii(0, 0x152, t, 1, 0, false), None);
    }

    /// `typeV`, `typeVShort`
    #[test]
    fn type_v_record() {
        let rec = hex(TYPE_V);
        let m = type_v(&rec, 1, 0);
        assert_eq!(
            shape(m.clone()),
            want(2560, 1440, 2640, 1481, 234_590, false)
        );
        assert_eq!(
            m.unwrap().source,
            source(1, DisplayIdTimingType::TypeV, 0, false)
        );
        assert_eq!(type_v(&rec[..6], 1, 0), None);
    }

    /// `typeVI14Bytes`, `typeVI17Bytes`, `typeVIShort`
    #[test]
    fn type_vi_records() {
        let rec = hex(TYPE_VI_14);
        let m = type_vi(&rec, 1, 0);
        assert_eq!(
            shape(m.clone()),
            want(1920, 1080, 2200, 1125, 148_500, false)
        );
        assert_eq!(
            m.unwrap().source,
            source(1, DisplayIdTimingType::TypeVI, 0, false)
        );
        let m = type_vi(&hex(TYPE_VI_17), 1, 1);
        assert_eq!(shape(m), want(2560, 1440, 2720, 1481, 241_500, false));
        assert_eq!(type_vi(&rec[..13], 1, 0), None);
    }

    /// `typeIXReducedV2`, `typeIXReducedV1`, `typeIXStandard`, `typeIXShort`
    #[test]
    fn type_ix_records() {
        let rec = hex(TYPE_IX);
        let m = type_ix(&rec[0..6], 1, 0);
        assert_eq!(
            shape(m.clone()),
            want(2560, 1440, 2640, 1481, 234_590, false)
        );
        assert_eq!(
            m.unwrap().source,
            source(1, DisplayIdTimingType::TypeIX, 0, false)
        );
        assert_eq!(
            shape(type_ix(&rec[6..12], 1, 1)),
            want(3840, 2160, 4000, 2222, 533_250, false)
        );
        assert_eq!(
            shape(type_ix(&rec[12..18], 1, 2)),
            want(1920, 1200, 2592, 1245, 193_250, false)
        );
        assert_eq!(type_ix(&rec[..5], 1, 0), None);
    }

    /// `typeXXiaomi`
    #[test]
    fn type_x_xiaomi() {
        let rec = hex(TYPE_X_XIAOMI);
        let expected = [
            want(3840, 2160, 4000, 2314, 1_332_750, false),
            want(2560, 1440, 2720, 1555, 676_500, false),
            want(2560, 1440, 2720, 1543, 604_250, false),
            want(1920, 1080, 2672, 1188, 507_500, false),
            want(1920, 1080, 2672, 1177, 452_500, false),
        ];
        for (i, w) in expected.iter().enumerate() {
            let idx = u32::try_from(i).unwrap();
            let m = type_x(&rec[i * 6..i * 6 + 6], 6, 2, idx, false);
            assert_eq!(&shape(m.clone()), w, "record {i}");
            assert_eq!(
                m.unwrap().source,
                source(2, DisplayIdTimingType::TypeX, idx, false)
            );
        }
    }

    /// `typeXReducedV3Alternate`, `typeXReducedV3NineBitRefresh`,
    /// `typeXReducedV2VideoOptimised`, `typeXReducedV3DeltaAboveFive`
    #[test]
    fn type_x_reduced_v2_and_v3() {
        let rec = hex(TYPE_X_RB3);
        let cases = [
            want(3840, 2160, 4016, 2365, 2_279_482, false),
            want(2560, 1440, 2696, 1753, 1_701_392, false),
            want(1920, 1080, 2000, 1111, 133_186, false),
            want(1920, 1080, 2072, 1144, 284_445, false),
        ];
        for (i, w) in cases.iter().enumerate() {
            let idx = u32::try_from(i).unwrap();
            assert_eq!(
                &shape(type_x(&rec[i * 8..i * 8 + 8], 8, 1, idx, false)),
                w,
                "record {i}"
            );
        }
    }

    /// `typeXShort`
    #[test]
    fn type_x_short_or_bad_size() {
        let rec = hex(TYPE_X_XIAOMI);
        assert_eq!(type_x(&rec[..5], 6, 1, 0, false), None);
        assert_eq!(type_x(&rec[..6], 8, 1, 0, false), None);
        assert_eq!(
            type_x(&[&rec[..6], &[0, 0, 0]].concat(), 9, 1, 0, false),
            None
        );
    }

    /// `type_i_or_vii_preferred_flag` reads the revision from the low three
    /// bits of the revision byte.
    #[test]
    fn preferred_flag_masks_the_revision() {
        let rec = hex("d0bc0088ff099f0007801f003f0b510000000700");
        assert!(type_i_or_vii_preferred_flag(&rec, 0x00));
        assert!(type_i_or_vii_preferred_flag(&rec, 0x09));
        assert!(!type_i_or_vii_preferred_flag(&rec, 0x02));
        assert!(!type_i_or_vii_preferred_flag(&rec[..3], 0x00));
    }
}
