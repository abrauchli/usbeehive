//! Decodes the 128-byte EDID base block.
//!
//! Ported from WhatCable (`Sources/WhatCableCore/Display/EDIDBaseBlockParser.swift`
//! at 96c118e2), MIT, Copyright (c) 2026 Darryl Morley.
//! Byte layouts from edid-decode (v4l-utils,
//! `utils/edid-decode/parse-base-block.cpp`, commit
//! f341ed8e3742118a86619e5f499017db2de30d94), MIT, Copyright 2006-2012 Red
//! Hat, Inc., Copyright 2018-2020 Cisco Systems, Inc.; see
//! THIRD_PARTY_NOTICES.md.
//!
//! Every mode the base block declares: the up to four Detailed Timing
//! Descriptors, plus the 0xFD Display Range Limits descriptor in full and the
//! 0xFC monitor name.
//!
//! Privacy (D-06): the ID serial number (bytes 12 to 15) is never read, and
//! the 0xFF serial-string descriptor is skipped without decoding its payload.

use super::{EdidMode, ModeSource, RangeLimits, StandardTimingId, TimingSupport};

/// Byte offsets of the four 18-byte descriptor slots.
const DESCRIPTOR_OFFSETS: [usize; 4] = [54, 72, 90, 108];

/// Length of one descriptor slot.
pub(crate) const DESCRIPTOR_LEN: usize = 18;

/// Base-block decode result (upstream `EDIDBaseBlockParser.Result`).
#[derive(Debug, Default, Clone)]
pub(crate) struct BaseBlock {
    /// Every mode the base block declares, in decode order.
    pub(crate) modes: Vec<EdidMode>,
    /// Standard timings without a formula the EDID licenses.
    pub(crate) undecoded: Vec<StandardTimingId>,
    /// The 0xFD descriptor.
    pub(crate) range_limits: Option<RangeLimits>,
    /// The 0xFC descriptor.
    pub(crate) monitor_name: Option<String>,
    /// The first detailed timing descriptor.
    pub(crate) preferred: Option<EdidMode>,
}

/// Decode the base block, bytes 0..128 of `bytes` (upstream
/// `EDIDBaseBlockParser.parse`). A buffer shorter than 128 bytes gives an
/// empty result.
pub(crate) fn parse(bytes: &[u8]) -> BaseBlock {
    let mut out = BaseBlock::default();
    let Some(b) = bytes
        .get(..128)
        .and_then(|s| <&[u8; 128]>::try_from(s).ok())
    else {
        return out;
    };

    let edid_major = b[18];
    let edid_minor = b[19];
    let is_edid14 = edid_major == 1 && edid_minor >= 4;

    // Display Range Limits (0xFD) and the monitor name (0xFC) in one pass,
    // before anything that depends on the range limits.
    for d in descriptors(b) {
        if !is_display_descriptor(d) {
            continue;
        }
        match d[3] {
            0xFD => out.range_limits = Some(range_limits(d, is_edid14)),
            0xFC => out.monitor_name = d.get(5..).and_then(decode_descriptor_string),
            // 0xFF (serial string) is never decoded (D-06).
            _ => {}
        }
    }

    // Detailed Timing Descriptors in slot order; the index only advances on a
    // real DTD.
    let mut dtd_index = 0u32;
    for d in descriptors(b) {
        if is_display_descriptor(d) {
            continue;
        }
        let Some(mode) = detailed_timing(d, 0, dtd_index) else {
            continue;
        };
        if out.preferred.is_none() {
            out.preferred = Some(mode.clone());
        }
        out.modes.push(mode);
        dtd_index += 1;
    }

    out
}

/// The four descriptor slots as fixed 18-byte arrays.
fn descriptors(b: &[u8; 128]) -> impl Iterator<Item = &[u8; DESCRIPTOR_LEN]> {
    DESCRIPTOR_OFFSETS.iter().filter_map(move |&off| {
        b.get(off..off + DESCRIPTOR_LEN)
            .and_then(|s| <&[u8; DESCRIPTOR_LEN]>::try_from(s).ok())
    })
}

/// Bytes 0-2 zero mark a display descriptor rather than a detailed timing.
fn is_display_descriptor(d: &[u8; DESCRIPTOR_LEN]) -> bool {
    d[0] == 0 && d[1] == 0 && d[2] == 0
}

/// Decode one 18-byte detailed timing descriptor starting at `d[0]`
/// (upstream `detailedTiming`). `None` when the slice is shorter than 18
/// bytes or the pixel clock is below 10 MHz (including 0, a display
/// descriptor), which edid-decode treats as invalid data
/// (`detailed_timings`, parse-base-block.cpp).
///
/// `h_total = hact + hblank` and `v_total = vact + vblank` straight off the
/// bytes: the border term cancels in edid-decode's own total.
pub(crate) fn detailed_timing(d: &[u8], block: u32, index: u32) -> Option<EdidMode> {
    let d: &[u8; DESCRIPTOR_LEN] = d.get(..DESCRIPTOR_LEN)?.try_into().ok()?;
    let pclk_khz = u32::from(u16::from_le_bytes([d[0], d[1]])) * 10;
    if pclk_khz < 10_000 {
        return None;
    }
    let h_active = u32::from(d[2]) | (u32::from(d[4] & 0xF0) << 4);
    let h_blank = u32::from(d[3]) | (u32::from(d[4] & 0x0F) << 8);
    let v_field = u32::from(d[5]) | (u32::from(d[7] & 0xF0) << 4);
    let v_blank = u32::from(d[6]) | (u32::from(d[7] & 0x0F) << 8);
    let interlaced = d[17] & 0x80 != 0;
    let (height, v_total) = if interlaced {
        // Two fields plus the half line each carries (VIC 5: 2 * (540 + 22) + 1 = 1125).
        (2 * v_field, 2 * (v_field + v_blank) + 1)
    } else {
        (v_field, v_field + v_blank)
    };
    Some(EdidMode {
        width: h_active,
        height,
        h_total: h_active + h_blank,
        v_total,
        pixel_clock_hz: u64::from(pclk_khz) * 1000,
        interlaced,
        ycbcr420_only: false,
        source: ModeSource::DetailedTiming { block, index },
    })
}

/// 0xFD Display Range Limits (upstream `rangeLimits`, edid-decode
/// `detailed_display_range_limits`). `d[0]` is the zero that marks the slot a
/// display descriptor.
fn range_limits(d: &[u8; DESCRIPTOR_LEN], is_edid14: bool) -> RangeLimits {
    let (mut v_max_off, mut v_min_off, mut h_max_off, mut h_min_off) = (0u16, 0u16, 0u16, 0u16);
    if is_edid14 {
        let flags = d[4];
        if flags & 0x02 != 0 {
            v_max_off = 255;
            if flags & 0x01 != 0 {
                v_min_off = 255;
            }
        }
        if flags & 0x08 != 0 {
            h_max_off = 255;
            if flags & 0x04 != 0 {
                h_min_off = 255;
            }
        }
    }
    let pclk_10mhz = u64::from(d[9]);
    let max_pixel_clock_hz = (pclk_10mhz != 0).then_some(pclk_10mhz * 10_000_000);

    let timing_support = match d[10] {
        0x00 => TimingSupport::DefaultGtf,
        0x01 => TimingSupport::RangeLimitsOnly,
        // An all-zero curve block is no curve (edid-decode
        // `supports_sec_gtf = !memchk(x + 12, 6)`): the default curve applies.
        0x02 if d[12..18].iter().all(|&b| b == 0) => TimingSupport::DefaultGtf,
        0x02 => TimingSupport::SecondaryGtf {
            start_frequency_khz: u16::from(d[12]) * 2,
            c: f64::from(d[13]) / 2.0,
            m: u16::from_le_bytes([d[14], d[15]]),
            k: d[16],
            j: f64::from(d[17]) / 2.0,
        },
        0x04 => {
            let raw_offset = u64::from((d[12] & 0xFC) >> 2);
            // (pclk * 10 MHz - raw * 0.25 MHz) in Hz, exact in integers.
            let real_max_pixel_clock_hz = (raw_offset != 0 && pclk_10mhz != 0)
                .then(|| (pclk_10mhz * 10_000_000).saturating_sub(raw_offset * 250_000));
            let max_active = ((u32::from(d[12] & 0x03) << 8) | u32::from(d[13])) * 8;
            TimingSupport::Cvt {
                version: format!("{}.{}", (d[11] & 0xF0) >> 4, d[11] & 0x0F),
                max_active_pixels_per_line: (max_active != 0).then_some(max_active),
                standard_blanking: d[15] & 0x08 != 0,
                reduced_blanking: d[15] & 0x10 != 0,
                preferred_refresh_hz: (d[17] != 0).then_some(d[17]),
                real_max_pixel_clock_hz,
            }
        }
        other => TimingSupport::Unknown { byte: other },
    };

    RangeLimits {
        min_vertical_hz: u16::from(d[5]) + v_min_off,
        max_vertical_hz: u16::from(d[6]) + v_max_off,
        min_horizontal_khz: u16::from(d[7]) + h_min_off,
        max_horizontal_khz: u16::from(d[8]) + h_max_off,
        max_pixel_clock_hz,
        timing_support,
    }
}

/// Decode a 13-byte descriptor text payload (upstream
/// `decodeDescriptorString`): printable ASCII 0x20-0x7E only, stopping at the
/// first other byte (the 0x0A terminator, or a hostile non-ASCII byte), then
/// trimmed. `None` when nothing printable remains.
fn decode_descriptor_string(raw: &[u8]) -> Option<String> {
    let s: String = raw
        .iter()
        .take(13)
        .take_while(|b| (0x20..=0x7E).contains(*b))
        .map(|&b| char::from(b))
        .collect();
    let trimmed = s.trim_matches(' ');
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// VIC 5's numbers as a DTD (upstream
    /// `baseBlockSyntheticInterlacedDTD`).
    #[test]
    fn interlaced_dtd_reports_the_frame_total_and_field_rate() {
        let dtd: [u8; 18] = [
            0x01, 0x1D, 0x80, 0x18, 0x71, 0x1C, 0x16, 0x20, 0x58, 0x2C, 0x25, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x9E,
        ];
        let m = detailed_timing(&dtd, 0, 0).expect("valid DTD");
        assert_eq!(
            (m.width, m.height, m.h_total, m.v_total),
            (1920, 1080, 2200, 1125)
        );
        assert!(m.interlaced);
        assert!((m.refresh_hz() - 60.0).abs() < 0.001);
    }

    #[test]
    fn dtd_below_10_mhz_or_short_is_none() {
        let mut dtd = [0u8; 18];
        dtd[0] = 0xE7; // 999 * 10 kHz = 9.99 MHz
        dtd[1] = 0x03;
        assert!(detailed_timing(&dtd, 0, 0).is_none());
        assert!(detailed_timing(&[0x01, 0x1D, 0x80], 0, 0).is_none());
    }

    #[test]
    fn descriptor_string_stops_at_non_ascii_and_trims() {
        assert_eq!(
            decode_descriptor_string(b"LS34A650U\n   ").as_deref(),
            Some("LS34A650U")
        );
        // Upstream `monitorNameIgnoresHighBytes`: a leading Latin-1 byte gives nothing.
        assert_eq!(decode_descriptor_string(b"\xE9EN G34w-10\n "), None);
        assert_eq!(decode_descriptor_string(b"  "), None);
        assert_eq!(
            decode_descriptor_string(b"AB\x1b[31mCD\n  ").as_deref(),
            Some("AB")
        );
    }
}
