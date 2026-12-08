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
//! Every mode the base block declares: Established Timings I, II and III,
//! the 8 Standard Timing slots (plus the 6 more a 0xFA descriptor can add),
//! the up to four Detailed Timing Descriptors and the CVT 3-byte codes of a
//! 0xF8 descriptor, plus the 0xFD Display Range Limits descriptor in full and
//! the 0xFC monitor name. Non-DMT standard timings and CVT codes compute
//! through [`super::formulas`].
//!
//! Privacy (D-06): the ID serial number (bytes 12 to 15) is never read, and
//! the 0xFF serial-string descriptor is skipped without decoding its payload.

use super::established;
use super::formulas;
use super::tables;
use super::{Derivation, EdidMode, ModeSource, RangeLimits, StandardTimingId, TimingSupport};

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

    // Established Timings I & II: bytes 35, 36, 37 bit 7, bit order 7 to 0.
    for legacy in established::LEGACY {
        let Some(&byte) = b.get(usize::from(legacy.byte)) else {
            continue;
        };
        if byte & (1 << legacy.bit) == 0 {
            continue;
        }
        let Some(totals) = legacy.totals() else {
            continue;
        };
        out.modes.push(mode_from_totals(
            totals,
            ModeSource::EstablishedTiming {
                byte: u16::from(legacy.byte),
                bit: legacy.bit,
                dmt_id: legacy.dmt_id(),
            },
        ));
    }

    // Display Range Limits (0xFD) and the monitor name (0xFC) in one pass,
    // before the standard timings, whose derivation depends on 0xFD.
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

    // Detailed Timing Descriptors and the other display descriptors (0xF7,
    // 0xF8, 0xFA), in slot order. The DTD index only advances on a real DTD.
    let mut dtd_index = 0u32;
    for d in descriptors(b) {
        if is_display_descriptor(d) {
            match d[3] {
                0xF7 => out.modes.extend(established_iii_modes(d)),
                0xF8 => out.modes.extend(cvt_descriptor_modes(d)),
                0xFA => append_standard_timings(&d[5..17], 8, edid_minor, &mut out),
                _ => {}
            }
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

    // Standard Timings, bytes 38-53, slots 0-7.
    append_standard_timings(&b[38..54], 0, edid_minor, &mut out);

    out
}

/// A mode from resolved established/DMT totals.
fn mode_from_totals(totals: established::Totals, source: ModeSource) -> EdidMode {
    let (width, height, h_total, v_total, pixel_clock_khz, interlaced) = totals;
    EdidMode {
        width,
        height,
        h_total,
        v_total,
        pixel_clock_hz: u64::from(pixel_clock_khz) * 1000,
        interlaced,
        ycbcr420_only: false,
        source,
    }
}

/// A mode from formula totals; `None` when a total or the clock does not
/// fit the model (negative or past `u32`), which a finite formula result
/// for byte-sized inputs never is.
fn mode_from_timing(
    width: u32,
    height: u32,
    t: formulas::Timing,
    source: ModeSource,
) -> Option<EdidMode> {
    Some(EdidMode {
        width,
        height,
        h_total: u32::try_from(t.h_total).ok()?,
        v_total: u32::try_from(t.v_total).ok()?,
        pixel_clock_hz: u64::try_from(t.pixel_clock_khz).ok()?.checked_mul(1000)?,
        interlaced: false,
        ycbcr420_only: false,
        source,
    })
}

/// Decode the 2-byte standard-timing pairs in `pairs` (base slots, or a
/// 0xFA descriptor's six), labelled from `start_index` (upstream
/// `appendStandardTimings`).
fn append_standard_timings(pairs: &[u8], start_index: u8, edid_minor: u8, out: &mut BaseBlock) {
    for (i, pair) in pairs.chunks_exact(2).enumerate() {
        let index = start_index.saturating_add(u8::try_from(i).unwrap_or(u8::MAX));
        match standard_timing(
            pair[0],
            pair[1],
            index,
            edid_minor,
            out.range_limits.as_ref(),
        ) {
            Some(StdTiming::Mode(mode)) => out.modes.push(mode),
            Some(StdTiming::Undecoded(id)) => out.undecoded.push(id),
            None => {}
        }
    }
}

/// A standard timing decodes to a mode, or to a bare fact with no formula
/// behind it (upstream `Either<EDIDMode, StandardTimingID>`).
#[derive(Debug, Clone, PartialEq)]
enum StdTiming {
    Mode(EdidMode),
    Undecoded(StandardTimingId),
}

/// Decode one 2-byte standard timing (upstream `standardTiming`). `None`
/// for the unused code (`byte1 <= 0x01`).
///
/// A DMT match always wins. Otherwise EDID 1.4 uses the formula the 0xFD
/// descriptor declares (CVT, default GTF, or the secondary GTF curve above
/// its start frequency) and has none with a range-limits-only or missing
/// descriptor; EDID 1.2 and 1.3 assume GTF (the secondary curve when 0xFD
/// declares one); below 1.2 there is no formula. A formula with no finite
/// answer leaves the timing undecoded. Upstream's `gtfOnly` argument serves
/// only the VTB-EXT parser, which is not ported.
fn standard_timing(
    byte1: u8,
    byte2: u8,
    index: u8,
    edid_minor: u8,
    range_limits: Option<&RangeLimits>,
) -> Option<StdTiming> {
    if byte1 <= 0x01 {
        return None;
    }

    if let Some(dmt) = tables::dmt_by_std_code(u16::from_be_bytes([byte1, byte2])) {
        return Some(StdTiming::Mode(mode_from_totals(
            established::dmt_totals(dmt.id)?,
            ModeSource::StandardTiming {
                index,
                derivation: Derivation::Dmt,
                dmt_id: Some(dmt.id),
            },
        )));
    }

    let hact = (u32::from(byte1) + 31) * 8;
    let (hratio, vratio) = match (byte2 >> 6) & 0x03 {
        0x00 if edid_minor >= 3 => (16, 10),
        0x00 => (1, 1),
        0x01 => (4, 3),
        0x02 => (5, 4),
        _ => (16, 9),
    };
    let vact = hact * vratio / hratio;
    let refresh = u32::from(byte2 & 0x3F) + 60;

    let undecoded = StdTiming::Undecoded(StandardTimingId {
        width: hact,
        height: vact,
        refresh_hz: refresh,
        source_index: index,
    });
    let to_mode = |timing: Option<formulas::Timing>, derivation: Derivation| {
        timing
            .and_then(|t| {
                mode_from_timing(
                    hact,
                    vact,
                    t,
                    ModeSource::StandardTiming {
                        index,
                        derivation,
                        dmt_id: None,
                    },
                )
            })
            .map_or(undecoded.clone(), StdTiming::Mode)
    };
    let rate = f64::from(refresh);

    let support = range_limits.map(|r| &r.timing_support);
    let decoded = if edid_minor >= 4 {
        match support {
            Some(TimingSupport::Cvt { .. }) => to_mode(
                formulas::cvt(hact, vact, rate, formulas::CvtBlanking::Standard, false),
                Derivation::Cvt,
            ),
            Some(TimingSupport::DefaultGtf) => to_mode(
                formulas::gtf(hact, vact, rate, false, None),
                Derivation::Gtf,
            ),
            Some(TimingSupport::SecondaryGtf { .. }) => {
                gtf_applying_secondary(hact, vact, rate, support)
                    .map_or(undecoded.clone(), |(t, d)| to_mode(Some(t), d))
            }
            Some(TimingSupport::RangeLimitsOnly | TimingSupport::Unknown { .. }) | None => {
                undecoded.clone()
            }
        }
    } else if edid_minor == 2 || edid_minor == 3 {
        if let Some(TimingSupport::SecondaryGtf { .. }) = support {
            gtf_applying_secondary(hact, vact, rate, support)
                .map_or(undecoded.clone(), |(t, d)| to_mode(Some(t), d))
        } else {
            to_mode(
                formulas::gtf(hact, vact, rate, false, None),
                Derivation::Gtf,
            )
        }
    } else {
        undecoded.clone()
    };
    Some(decoded)
}

/// Default GTF curve first, then the secondary curve when its start
/// frequency licenses it (upstream `gtfApplyingSecondary`), returning which
/// curve was used. `None` when the licensed curve has no finite timing; the
/// default curve is not substituted for it.
fn gtf_applying_secondary(
    width: u32,
    height: u32,
    refresh_hz: f64,
    support: Option<&TimingSupport>,
) -> Option<(formulas::Timing, Derivation)> {
    let Some(&TimingSupport::SecondaryGtf {
        start_frequency_khz,
        c,
        m,
        k,
        j,
    }) = support
    else {
        return None;
    };
    let curve = formulas::GtfSecondaryCurve {
        c,
        m: f64::from(m),
        k: f64::from(k),
        j,
        start_frequency_khz: u32::from(start_frequency_khz),
    };
    let primary = formulas::gtf(width, height, refresh_hz, false, None)?;
    let hor_freq_khz = primary.pixel_clock_khz as f64 / primary.h_total as f64;
    if hor_freq_khz < f64::from(curve.start_frequency_khz) {
        return Some((primary, Derivation::Gtf));
    }
    let secondary = formulas::gtf(width, height, refresh_hz, false, Some(&curve))?;
    Some((secondary, Derivation::GtfSecondary))
}

/// Decode one CVT 3-byte code into up to five modes, one per supported
/// refresh bit in byte 2 (upstream `cvtCodeModes`, edid-decode
/// `detailed_cvt_descriptor`). A refresh whose CVT timing has no finite
/// answer yields no mode.
fn cvt_code_modes(code: [u8; 3], block: u32, index: u32) -> Vec<EdidMode> {
    let [b0, b1, b2] = code;
    let vact = ((u32::from(b0) | (u32::from(b1 & 0xF0) << 4)) + 1) * 2;
    let (hratio, vratio) = match b1 & 0x0C {
        0x00 => (4, 3),
        0x04 => (16, 9),
        0x08 => (16, 10),
        _ => (15, 9),
    };
    let hact = 8 * ((vact * hratio / vratio) / 8);

    // (bit in byte 2, refresh Hz, reduced blanking v1)
    const RATES: [(u8, u8, bool); 5] = [
        (0x10, 50, false),
        (0x08, 60, false),
        (0x04, 75, false),
        (0x02, 85, false),
        (0x01, 60, true),
    ];
    RATES
        .iter()
        .filter(|(bit, _, _)| b2 & bit != 0)
        .filter_map(|&(_, refresh_hz, reduced_blanking)| {
            let blanking = if reduced_blanking {
                formulas::CvtBlanking::ReducedV1
            } else {
                formulas::CvtBlanking::Standard
            };
            let t = formulas::cvt(hact, vact, f64::from(refresh_hz), blanking, false)?;
            mode_from_timing(
                hact,
                vact,
                t,
                ModeSource::CvtCode {
                    block,
                    index,
                    refresh_hz,
                    reduced_blanking,
                },
            )
        })
        .collect()
}

/// 0xF8 CVT 3-byte Timing Codes (upstream `cvtDescriptorModes`): byte 5
/// must be version 1, then four codes at bytes 6, 9, 12 and 15. An all-zero
/// code after the first is absent.
fn cvt_descriptor_modes(d: &[u8; DESCRIPTOR_LEN]) -> Vec<EdidMode> {
    if d[5] != 1 {
        return Vec::new();
    }
    (0..4u32)
        .filter_map(|i| {
            let off = 6 + 3 * i as usize;
            let code: [u8; 3] = d.get(off..off + 3)?.try_into().ok()?;
            (i == 0 || code != [0, 0, 0]).then_some((i, code))
        })
        .flat_map(|(i, code)| cvt_code_modes(code, 0, i))
        .collect()
}

/// 0xF7 Established Timings III (upstream `establishedIIIModes`): descriptor
/// bytes 6-11 are a 48-bit map read bit 7 first, indexed like
/// [`established::III_DMT_IDS`].
fn established_iii_modes(d: &[u8; DESCRIPTOR_LEN]) -> Vec<EdidMode> {
    established::III_DMT_IDS
        .iter()
        .enumerate()
        .filter_map(|(i, &id)| {
            let descriptor_byte = 6 + i / 8;
            let bit = 7 - (i % 8) as u8;
            if d.get(descriptor_byte)? & (1 << bit) == 0 {
                return None;
            }
            Some(mode_from_totals(
                established::dmt_totals(id)?,
                // Offset by 1000 so this never collides with a byte 35-37
                // established timing: 1006 to 1011.
                ModeSource::EstablishedTiming {
                    byte: 1000 + descriptor_byte as u16,
                    bit,
                    dmt_id: Some(id),
                },
            ))
        })
        .collect()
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

    use crate::edid::testutil::{base_block, descriptor, hex, with_checksum, G34W_BASE};

    fn mode(
        (width, height, h_total, v_total): (u32, u32, u32, u32),
        khz: u64,
        interlaced: bool,
        source: ModeSource,
    ) -> EdidMode {
        EdidMode {
            width,
            height,
            h_total,
            v_total,
            pixel_clock_hz: khz * 1000,
            interlaced,
            ycbcr420_only: false,
            source,
        }
    }

    fn est(
        dims: (u32, u32, u32, u32),
        khz: u64,
        byte: u16,
        bit: u8,
        dmt_id: Option<u8>,
    ) -> EdidMode {
        mode(
            dims,
            khz,
            false,
            ModeSource::EstablishedTiming { byte, bit, dmt_id },
        )
    }

    fn std_dmt(index: u8, dims: (u32, u32, u32, u32), khz: u64, dmt_id: u8) -> EdidMode {
        mode(
            dims,
            khz,
            false,
            ModeSource::StandardTiming {
                index,
                derivation: Derivation::Dmt,
                dmt_id: Some(dmt_id),
            },
        )
    }

    /// Upstream `baseBlockG34wEstablishedTimings` (bytes 35-37 = af ef 00),
    /// expected values from edid-decode.
    #[test]
    fn g34w_established_timings() {
        let r = parse(&hex(G34W_BASE));
        let established: Vec<&EdidMode> = r
            .modes
            .iter()
            .filter(|m| matches!(m.source, ModeSource::EstablishedTiming { .. }))
            .collect();
        assert_eq!(established.len(), 13);
        let expected = [
            est((720, 400, 900, 449), 28_320, 35, 7, None), // IBM 720x400@70
            est((640, 480, 800, 525), 25_175, 35, 5, Some(0x04)),
            est((640, 480, 832, 520), 31_500, 35, 3, Some(0x05)),
            est((640, 480, 840, 500), 31_500, 35, 2, Some(0x06)),
            est((800, 600, 1024, 625), 36_000, 35, 1, Some(0x08)),
            est((800, 600, 1056, 628), 40_000, 35, 0, Some(0x09)),
            est((800, 600, 1040, 666), 50_000, 36, 7, Some(0x0A)),
            est((800, 600, 1056, 625), 49_500, 36, 6, Some(0x0B)),
            est((832, 624, 1152, 667), 57_284, 36, 5, None), // Apple 832x624@75
            est((1024, 768, 1344, 806), 65_000, 36, 3, Some(0x10)),
            est((1024, 768, 1328, 806), 75_000, 36, 2, Some(0x11)),
            est((1024, 768, 1312, 800), 78_750, 36, 1, Some(0x12)),
            est((1280, 1024, 1688, 1066), 135_000, 36, 0, Some(0x24)),
        ];
        for want in &expected {
            assert!(established.contains(&want), "missing {want:?}");
        }
    }

    /// Upstream `baseBlockEstablishedTimingDMT0x0FIsInterlaced`.
    #[test]
    fn established_dmt_0x0f_is_interlaced_at_86_96_hz() {
        let r = parse(&with_checksum(base_block(
            (1, 3),
            (0x00, 0x10, 0x00),
            &[],
            &[],
        )));
        let m = r
            .modes
            .iter()
            .find(|m| {
                m.source
                    == ModeSource::EstablishedTiming {
                        byte: 36,
                        bit: 4,
                        dmt_id: Some(0x0F),
                    }
            })
            .expect("DMT 0x0F");
        assert_eq!(
            (m.width, m.height, m.h_total, m.v_total),
            (1024, 768, 1264, 817)
        );
        assert!(m.interlaced);
        assert_eq!(m.pixel_clock_hz, 44_900_000);
        assert!((m.refresh_hz() - 86.957532).abs() < 0.01);
    }

    /// Upstream `baseBlockG34wStandardTimings`, DMT part.
    #[test]
    fn g34w_standard_timings_in_dmt() {
        let r = parse(&hex(G34W_BASE));
        let expected = [
            std_dmt(0, (1280, 720, 1650, 750), 74_250, 0x55),
            std_dmt(1, (1280, 1024, 1688, 1066), 108_000, 0x23),
            std_dmt(2, (1440, 900, 1904, 934), 106_500, 0x2F),
            std_dmt(3, (1600, 900, 1800, 1000), 108_000, 0x53),
            std_dmt(4, (1680, 1050, 2240, 1089), 146_250, 0x3A),
            std_dmt(5, (1920, 1080, 2200, 1125), 148_500, 0x52),
            std_dmt(6, (1152, 864, 1600, 900), 108_000, 0x15),
        ];
        for want in &expected {
            assert!(r.modes.contains(want), "missing {want:?}");
        }
    }

    /// Upstream `edidInfoNoDTDEstablishedAndStandardOnly`: established and
    /// standard timings alone, no preferred mode.
    #[test]
    fn established_and_standard_only() {
        let bytes = with_checksum(base_block((1, 3), (0x20, 0x00, 0x00), &[(0xD1, 0xC0)], &[]));
        let info = crate::edid::parse(&bytes).unwrap();
        assert!(info.preferred.is_none());
        assert_eq!(info.modes.len(), 2);
        assert_eq!(
            info.modes[1],
            std_dmt(0, (1920, 1080, 2200, 1125), 148_500, 0x52)
        );
    }

    /// Upstream `baseBlockSyntheticEstablishedIIICVTAndFAStandardTimings`:
    /// the 0xF7 and 0xFA parts.
    #[test]
    fn established_iii_and_fa_standard_timings() {
        let f7 = descriptor(
            0xF7,
            &[
                0x00, 0x01, 0x00, 0x82, 0x00, 0x00, 0x02, 0x00, 0, 0, 0, 0, 0, 0,
            ],
        );
        let fa = descriptor(
            0xFA,
            &[
                0x00, 0xD1, 0xC0, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00,
            ],
        );
        let r = parse(&with_checksum(base_block(
            (1, 4),
            (0, 0, 0),
            &[],
            &[f7, fa],
        )));
        let est3 = |dims, khz, id, byte: u16, bit| est(dims, khz, 1000 + byte, bit, Some(id));
        assert!(r
            .modes
            .contains(&est3((1280, 768, 1440, 790), 68_250, 0x16, 7, 7)));
        assert!(r
            .modes
            .contains(&est3((1280, 1024, 1688, 1066), 108_000, 0x23, 7, 1)));
        assert!(r
            .modes
            .contains(&est3((1920, 1200, 2080, 1235), 154_000, 0x44, 10, 1)));
        assert!(r
            .modes
            .contains(&std_dmt(8, (1920, 1080, 2200, 1125), 148_500, 0x52)));
        assert_eq!(r.modes.len(), 4);
    }

    /// The Samsung fixture's standard timings are all in DMT; its CTA block
    /// adds no mode yet (plan 07-03).
    #[test]
    fn samsung_standard_timings_and_no_cta_modes() {
        let samsung: &[u8] = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/edid/samsung-ls34a650u.bin"
        ));
        let info = crate::edid::parse(samsung).unwrap();
        let std: Vec<Option<u8>> = info
            .modes
            .iter()
            .filter_map(|m| match m.source {
                ModeSource::StandardTiming {
                    derivation: Derivation::Dmt,
                    dmt_id,
                    ..
                } => Some(dmt_id),
                _ => None,
            })
            .collect();
        assert_eq!(
            std,
            [0x15, 0x1C, 0x55, 0x23, 0x2F, 0x53, 0x3A]
                .map(Some)
                .to_vec()
        );
        assert!(info.undecoded_standard_timings.is_empty());
        assert!(info.modes.iter().all(|m| match m.source {
            ModeSource::DetailedTiming { block, .. } => block == 0,
            ModeSource::CtaVic { .. } | ModeSource::CtaDetailedTiming { .. } => false,
            _ => true,
        }));
    }

    fn std_formula(
        index: u8,
        dims: (u32, u32, u32, u32),
        khz: u64,
        derivation: Derivation,
    ) -> EdidMode {
        mode(
            dims,
            khz,
            false,
            ModeSource::StandardTiming {
                index,
                derivation,
                dmt_id: None,
            },
        )
    }

    /// Upstream `baseBlockG34wStandardTimings`, the non-DMT slot: `81 8a`
    /// on an EDID 1.3 block decodes through GTF
    /// (`edid-decode --gtf w=1280,h=1024,fps=70`).
    #[test]
    fn g34w_non_dmt_standard_timing_uses_gtf() {
        let r = parse(&hex(G34W_BASE));
        assert!(r.modes.contains(&std_formula(
            7,
            (1280, 1024, 1728, 1066),
            128_943,
            Derivation::Gtf
        )));
        assert!(r.undecoded.is_empty());
    }

    /// Upstream `baseBlockSyntheticCVTRangeLimitsStandardTiming`: EDID 1.4
    /// with a CVT 0xFD descriptor decodes `81 0a` through CVT
    /// (`edid-decode --cvt w=1280,h=800,fps=70`).
    #[test]
    fn cvt_range_limits_drive_a_non_dmt_standard_timing() {
        let fd = descriptor(
            0xFD,
            &[
                0x00, 40, 90, 20, 100, 20, 0x04, 0x11, 0x00, 0x00, 0x00, 0x18, 0x00, 60,
            ],
        );
        let r = parse(&with_checksum(base_block(
            (1, 4),
            (0, 0, 0),
            &[(0x81, 0x0A)],
            &[fd],
        )));
        assert!(r.modes.contains(&std_formula(
            0,
            (1280, 800, 1696, 836),
            99_000,
            Derivation::Cvt
        )));
    }

    /// Upstream `baseBlockSyntheticSecondaryGTFStandardTiming`: the
    /// secondary curve applies above its start frequency.
    #[test]
    fn secondary_gtf_applies_above_its_start_frequency() {
        let fd = descriptor(
            0xFD,
            &[
                0x00, 0x30, 0xA0, 0x1E, 0x79, 0x1C, 0x02, 0x00, 0x28, 0x50, 0x10, 0x0E, 0x80, 0x46,
            ],
        );
        let r = parse(&with_checksum(base_block(
            (1, 3),
            (0, 0, 0),
            &[(0xC2, 0x8F)],
            &[fd],
        )));
        assert!(r.modes.contains(&std_formula(
            0,
            (1800, 1440, 2296, 1503),
            258_817,
            Derivation::GtfSecondary
        )));
    }

    /// Upstream `edidInfoDegenerateSecondaryGTFCurveDoesNotTrap`: a curve
    /// with no finite timing leaves the standard timing undecoded.
    #[test]
    fn degenerate_secondary_curve_leaves_the_timing_undecoded() {
        let fd = descriptor(
            0xFD,
            &[
                0x00, 0x30, 0xA0, 0x1E, 0x79, 0x1C, 0x02, 0x00, 0x00, 80, 0x58, 0x02, 0, 200,
            ],
        );
        let dtd: [u8; 18] = [
            0x01, 0x1D, 0x80, 0x18, 0x71, 0x1C, 0x16, 0x20, 0x58, 0x2C, 0x25, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x9E,
        ];
        let bytes = with_checksum(base_block((1, 3), (0, 0, 0), &[(0xC2, 0x8F)], &[dtd, fd]));
        let info = crate::edid::parse(&bytes).unwrap();
        assert_eq!(
            info.range_limits.unwrap().timing_support,
            TimingSupport::SecondaryGtf {
                start_frequency_khz: 0,
                c: 40.0,
                m: 600,
                k: 0,
                j: 100.0
            }
        );
        assert_eq!(
            info.undecoded_standard_timings,
            vec![StandardTimingId {
                width: 1800,
                height: 1440,
                refresh_hz: 75,
                source_index: 0
            }]
        );
        assert!(!info
            .modes
            .iter()
            .any(|m| m.width == 1800 && m.height == 1440));
    }

    /// Upstream `baseBlockSyntheticZeroedSecondaryGTFCurveUsesDefaultCurve`
    /// (`edid-decode --gtf w=1920,h=1080,fps=108`).
    #[test]
    fn zeroed_secondary_curve_uses_the_default_curve() {
        let fd = descriptor(
            0xFD,
            &[
                0x00, 0x30, 0xA0, 0x1E, 0x79, 0x1C, 0x02, 0, 0, 0, 0, 0, 0, 0,
            ],
        );
        let r = parse(&with_checksum(base_block(
            (1, 3),
            (0, 0, 0),
            &[(0xD1, 0xF0)],
            &[fd],
        )));
        assert!(r.modes.contains(&std_formula(
            0,
            (1920, 1080, 2656, 1149),
            329_588,
            Derivation::Gtf
        )));
    }

    /// EDID 1.4 without a formula-bearing 0xFD, and EDID below 1.2, leave a
    /// non-DMT standard timing undecoded; aspect bits 00 read 1:1 below 1.3.
    #[test]
    fn standard_timing_without_a_licensed_formula_is_undecoded() {
        let id = |width, height| StandardTimingId {
            width,
            height,
            refresh_hz: 75,
            source_index: 0,
        };
        let r = parse(&with_checksum(base_block(
            (1, 4),
            (0, 0, 0),
            &[(0xC2, 0x8F)],
            &[],
        )));
        assert_eq!(r.undecoded, vec![id(1800, 1440)]);
        let limits_only = descriptor(0xFD, &[0x00, 0x30, 0xA0, 0x1E, 0x79, 0x1C, 0x01]);
        let r = parse(&with_checksum(base_block(
            (1, 4),
            (0, 0, 0),
            &[(0xC2, 0x8F)],
            &[limits_only],
        )));
        assert_eq!(r.undecoded, vec![id(1800, 1440)]);
        let r = parse(&with_checksum(base_block(
            (1, 1),
            (0, 0, 0),
            &[(0xC2, 0x0F)],
            &[],
        )));
        assert_eq!(r.undecoded, vec![id(1800, 1800)]);
        // EDID 1.2 assumes GTF.
        let r = parse(&with_checksum(base_block(
            (1, 2),
            (0, 0, 0),
            &[(0xC2, 0x0F)],
            &[],
        )));
        assert!(r.undecoded.is_empty());
        assert_eq!(r.modes.len(), 1);
        assert_eq!((r.modes[0].width, r.modes[0].height), (1800, 1800));
    }

    /// Upstream `baseBlockSyntheticEstablishedIIICVTAndFAStandardTimings`:
    /// the 0xF8 part (`edid-decode --cvt w=1920,h=1080,fps=<N>[,rb=1]`).
    #[test]
    fn cvt_3_byte_codes_decode_to_cvt_modes() {
        let f8 = descriptor(
            0xF8,
            &[0x00, 0x01, 0x1B, 0x24, 0x1F, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        );
        let r = parse(&with_checksum(base_block((1, 4), (0, 0, 0), &[], &[f8])));
        let cvt = |dims, khz, refresh_hz, reduced_blanking| {
            mode(
                dims,
                khz,
                false,
                ModeSource::CvtCode {
                    block: 0,
                    index: 0,
                    refresh_hz,
                    reduced_blanking,
                },
            )
        };
        let expected = [
            cvt((1920, 1080, 2544, 1114), 141_500, 50, false),
            cvt((1920, 1080, 2576, 1120), 173_000, 60, false),
            cvt((1920, 1080, 2608, 1130), 220_750, 75, false),
            cvt((1920, 1080, 2624, 1137), 253_250, 85, false),
            cvt((1920, 1080, 2080, 1111), 138_500, 60, true),
        ];
        assert_eq!(r.modes, expected.to_vec());

        // A descriptor version other than 1 is skipped whole.
        let f8_v2 = descriptor(0xF8, &[0x00, 0x02, 0x1B, 0x24, 0x1F]);
        let r = parse(&with_checksum(base_block((1, 4), (0, 0, 0), &[], &[f8_v2])));
        assert!(r.modes.is_empty());
    }
}
