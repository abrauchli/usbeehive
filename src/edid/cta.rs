//! CTA-861 extension block (EDID extension tag 0x02) decoding.
//!
//! Ported from WhatCable (`Sources/WhatCableCore/Display/EDIDCTAParser.swift`
//! at 96c118e2), MIT, Copyright (c) 2026 Darryl Morley.
//! Byte layouts from edid-decode (v4l-utils,
//! `utils/edid-decode/parse-cta-block.cpp`, commit
//! f341ed8e3742118a86619e5f499017db2de30d94), MIT; see
//! THIRD_PARTY_NOTICES.md.
//!
//! Block header (`parse_cta_block`): byte 1 revision, byte 2 `d` (offset of
//! the first DTD from the block start; below 4 or above 127 means no data
//! blocks and no DTDs), byte 3 flags. Data blocks run from byte 4 to `d - 1`
//! and are walked only when the block's revision is 3 or higher (revision 1
//! and 2 blocks carry DTDs only). Each data block's header byte is
//! `tag = b >> 5`, `length = b & 0x1F`; tag 7 with `length > 0` is extended,
//! and the next byte (counted in `length`) is the extended tag. DTDs run from
//! byte `d` in 18-byte steps until an all-zero slot or byte 127 (the block's
//! checksum, never walked into); a display descriptor in a slot is skipped,
//! not a stop.
//!
//! Not decoded (musk M-0007, nothing in this phase reads them): the Video
//! Format Preference block (extended tag 0x0D) and every data block that
//! names no mode (audio, vendor, colorimetry, HDR, the 4:2:0 capability map).

use std::ops::Range;

use super::base_block;
use super::displayid_timing;
use super::mode::{DisplayIdTimingType, EdidMode, ModeSource};
use super::tables;

/// One CTA walk's modes (upstream `EDIDCTAParser.Result`, preference lists
/// left out).
#[derive(Debug, Default)]
pub(crate) struct CtaResult {
    /// Every mode the walk found, in declaration order.
    pub(crate) modes: Vec<EdidMode>,
}

/// Walk one CTA-861 block whose tag byte is at `base` (upstream
/// `EDIDCTAParser.parse`). A block cut short by the buffer is walked only
/// as far as its bytes go.
pub(crate) fn parse(bytes: &[u8], base: usize, block: u32) -> CtaResult {
    let mut out = CtaResult::default();
    let Some(&[_, revision, d, _]) = bytes.get(base..base.saturating_add(4)) else {
        return out;
    };
    let d = usize::from(d);
    // Byte 127 is the block's own checksum; data blocks and DTDs never read
    // into it.
    let block_end = base.saturating_add(127).min(bytes.len());
    if !(4..=127).contains(&d) {
        return out;
    }

    // `parse_cta_block`: `if (version >= 3) { for (i = 4; i < offset; ...) cta_block(...); }`.
    if revision >= 3 {
        let data_end = (base + d).min(block_end);
        if base + 4 <= data_end {
            data_blocks(bytes, base + 4..data_end, block, &mut out);
        }
    }

    // The DTD loop stops only on an all-zero 18-byte slot (`if (memchk(detailed,
    // 18)) break;`); a display descriptor (bytes 0-1 zero, the rest not)
    // yields no mode and the walk continues past it.
    let mut off = base + d;
    let mut index = 0u32;
    while off + base_block::DESCRIPTOR_LEN <= block_end {
        let Some(slot) = bytes.get(off..off + base_block::DESCRIPTOR_LEN) else {
            break;
        };
        if slot.iter().all(|&b| b == 0) {
            break;
        }
        if let Some(mode) = base_block::detailed_timing(slot, block, index) {
            out.modes.push(EdidMode {
                source: ModeSource::CtaDetailedTiming { block, index },
                ..mode
            });
            index += 1;
        }
        off += base_block::DESCRIPTOR_LEN;
    }
    out
}

/// Walk a run of CTA data blocks (upstream `EDIDCTAParser.dataBlocks`): a
/// CTA block's body from byte 4 to `d - 1`, or a DisplayID 0x81 payload,
/// which is the same bare run without the 4-byte CTA header.
///
/// `cta_block`: `length = x[0] & 0x1f`, `tag = x[0] >> 5`; the step
/// `off + 1 + length` is the same whether or not the block is extended. A
/// data block running past `range` stops the walk.
pub(crate) fn data_blocks(bytes: &[u8], range: Range<usize>, block: u32, into: &mut CtaResult) {
    let mut off = range.start;
    while off < range.end {
        let Some(&header) = bytes.get(off) else {
            break;
        };
        let tag = header >> 5;
        let length = usize::from(header & 0x1F);

        let mut payload_start = off + 1;
        let mut extended = None;
        if tag == 0x07 && length > 0 {
            let Some(&ext) = bytes.get(payload_start) else {
                break;
            };
            extended = Some(ext);
            payload_start += 1;
        }

        let next = off + 1 + length;
        if next > range.end || payload_start > next {
            break;
        }
        let Some(p) = bytes.get(payload_start..next) else {
            break;
        };

        match (tag, extended) {
            // Video Data Block: `cta_svd(x, length, false)`.
            (0x02, None) => svd(p, block, false, into),
            // YCbCr 4:2:0 Video Data Block (extended tag 0x0E):
            // `cta_svd(x, length, true)`.
            (_, Some(0x0E)) => svd(p, block, true, into),
            // DisplayID Type VII VTDB: `cta_displayid_type_7`.
            (_, Some(0x22)) => type_vii_vtdb(p, block, into),
            // DisplayID Type VIII VTDB: `cta_displayid_type_8`.
            (_, Some(0x23)) => type_viii_vtdb(p, block, into),
            // DisplayID Type X VTDB: `cta_displayid_type_10`.
            (_, Some(0x2A)) => type_x_vtdb(p, block, into),
            // Every other block names no mode and is skipped by length alone.
            _ => {}
        }
        off = next;
    }
}

/// Short Video Descriptors (`cta_svd`, upstream `svd`). `(svd & 0x7f) == 0`
/// is a filler entry. When `(svd - 1) & 0x40 != 0` (65 to 127, 193 to 255)
/// the whole byte is the VIC with no native bit; otherwise `vic = svd &
/// 0x7f`, `native = svd & 0x80`. A VIC missing from the table gives nothing.
fn svd(p: &[u8], block: u32, ycbcr420_only: bool, into: &mut CtaResult) {
    for &byte in p {
        if byte & 0x7F == 0 {
            continue;
        }
        // `byte` is not 0 here, so `byte - 1` cannot underflow.
        let (vic, native) = if (byte - 1) & 0x40 != 0 {
            (byte, false)
        } else {
            (byte & 0x7F, byte & 0x80 != 0)
        };
        let Some(t) = tables::vic(vic) else {
            continue;
        };
        into.modes.push(EdidMode {
            width: t.width,
            height: t.height,
            h_total: t.h_total,
            v_total: t.v_total,
            pixel_clock_hz: u64::from(t.pixel_clock_khz) * 1000,
            interlaced: t.interlaced,
            ycbcr420_only,
            source: ModeSource::CtaVic {
                block,
                vic,
                native,
                ycbcr420_only,
            },
        });
    }
}

/// `cta_displayid_type_7`: byte 0 is the revision, then exactly one record
/// of `20 + ((rev & 0x70) >> 4)` bytes in 1 kHz units. A payload shorter
/// than the revision byte plus that record is an empty data block
/// (`if (length < 21U + ((x[0] & 0x70) >> 4))`) and gives nothing.
fn type_vii_vtdb(p: &[u8], block: u32, into: &mut CtaResult) {
    let Some((&revision, record)) = p.split_first() else {
        return;
    };
    if p.len() < 21 + usize::from((revision & 0x70) >> 4) {
        return;
    }
    if let Some(mode) = displayid_timing::type_i_or_vii(record, 1_000, block, 0, true) {
        into.modes.push(mode);
    }
}

/// `cta_displayid_type_8`: byte 0 is the revision; bit 3 selects 2-byte
/// ids, bits 7-6 the code type. edid-decode decodes this CTA-embedded
/// variant only for code type 0 (DMT); any other code type gives nothing
/// for the whole block.
fn type_viii_vtdb(p: &[u8], block: u32, into: &mut CtaResult) {
    let Some((&revision, ids)) = p.split_first() else {
        return;
    };
    if (revision & 0xC0) >> 6 != 0 {
        return;
    }
    let step = if revision & 0x08 != 0 { 2 } else { 1 };
    for (index, id) in ids.chunks_exact(step).enumerate() {
        let id = match *id {
            [lo, hi] => u16::from_le_bytes([lo, hi]),
            [b] => u16::from(b),
            _ => continue,
        };
        let index = u32::try_from(index).unwrap_or(u32::MAX);
        if let Some(mode) = displayid_timing::type_iv_or_viii(
            0,
            id,
            DisplayIdTimingType::TypeVIII,
            block,
            index,
            true,
        ) {
            into.modes.push(mode);
        }
    }
}

/// `cta_displayid_type_10`: byte 0 is the revision, record size
/// `6 + ((rev & 0x70) >> 4)` (6 to 8), then records back to back.
fn type_x_vtdb(p: &[u8], block: u32, into: &mut CtaResult) {
    let Some((&revision, records)) = p.split_first() else {
        return;
    };
    let record_size = 6 + usize::from((revision & 0x70) >> 4);
    if !(6..=8).contains(&record_size) {
        return;
    }
    for (index, record) in records.chunks_exact(record_size).enumerate() {
        let index = u32::try_from(index).unwrap_or(u32::MAX);
        if let Some(mode) = displayid_timing::type_x(record, record_size, block, index, true) {
            into.modes.push(mode);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edid::test_vectors::{hex, CTA_TIMINGS_TEST, M1MAX_CORPUS, SAMSUNG};

    fn vics(modes: &[EdidMode]) -> Vec<(u8, bool, bool)> {
        modes
            .iter()
            .filter_map(|m| match m.source {
                ModeSource::CtaVic {
                    vic,
                    native,
                    ycbcr420_only,
                    ..
                } => Some((vic, native, ycbcr420_only)),
                _ => None,
            })
            .collect()
    }

    fn dtds(modes: &[EdidMode]) -> Vec<&EdidMode> {
        modes
            .iter()
            .filter(|m| matches!(m.source, ModeSource::CtaDetailedTiming { .. }))
            .collect()
    }

    /// 07-RESEARCH "Real-hardware sanity": the host's Samsung CTA block.
    #[test]
    fn samsung_cta_block() {
        let r = parse(SAMSUNG, 128, 1);
        assert_eq!(
            vics(&r.modes),
            [16, 31, 4, 19, 3, 18, 93, 96, 97]
                .iter()
                .map(|&v| (v, v == 16, false))
                .collect::<Vec<_>>()
        );
        let d = dtds(&r.modes);
        assert_eq!(d.len(), 4);
        assert_eq!(
            (d[0].width, d[0].height, d[0].pixel_clock_hz),
            (3440, 1440, 543_500_000)
        );
        assert_eq!((d[0].h_total, d[0].v_total), (3600, 1510));
        assert_eq!(
            d[0].source,
            ModeSource::CtaDetailedTiming { block: 1, index: 0 }
        );
        assert_eq!((d[1].width, d[1].height), (2560, 1440));
        assert_eq!((d[2].width, d[2].height), (1920, 1080));
        assert_eq!((d[3].width, d[3].height), (3440, 1440));
    }

    /// Upstream `ctaTimingsTestVideoDataBlockVICs`.
    #[test]
    fn cta_timings_video_data_block() {
        let bytes = hex(CTA_TIMINGS_TEST);
        let r = parse(&bytes, 256, 2);
        let plain: Vec<_> = vics(&r.modes).into_iter().filter(|v| !v.2).collect();
        let mut got: Vec<u8> = plain.iter().map(|v| v.0).collect();
        got.sort_unstable();
        let mut want = vec![
            97, 96, 95, 94, 93, 16, 31, 4, 19, 34, 33, 32, 5, 20, 2, 17, 1,
        ];
        want.sort_unstable();
        assert_eq!(got, want);
        assert!(plain.iter().all(|v| !v.1), "none native");
        let vic97 = r
            .modes
            .iter()
            .find(|m| {
                matches!(
                    m.source,
                    ModeSource::CtaVic {
                        vic: 97,
                        ycbcr420_only: false,
                        ..
                    }
                )
            })
            .unwrap();
        assert_eq!(
            (vic97.width, vic97.height, vic97.pixel_clock_hz),
            (3840, 2160, 594_000_000)
        );
    }

    /// Upstream `ctaTimingsTestY420VDB`.
    #[test]
    fn cta_timings_y420vdb() {
        let bytes = hex(CTA_TIMINGS_TEST);
        let r = parse(&bytes, 256, 2);
        let v = vics(&r.modes);
        assert!(v.contains(&(114, false, true)));
        assert!(!v.contains(&(114, false, false)));
        let m = r.modes.iter().find(|m| m.ycbcr420_only).unwrap();
        assert_eq!(
            (m.width, m.height, m.pixel_clock_hz),
            (3840, 2160, 594_000_000)
        );
    }

    /// Upstream `ctaTimingsTestDTDs`.
    #[test]
    fn cta_timings_dtds_in_both_blocks() {
        let bytes = hex(CTA_TIMINGS_TEST);
        let b2 = parse(&bytes, 256, 2);
        let b3 = parse(&bytes, 384, 3);
        let d2 = dtds(&b2.modes);
        assert_eq!(
            (d2[0].width, d2[0].height, d2[0].pixel_clock_hz),
            (3840, 2160, 533_250_000)
        );
        let d3 = dtds(&b3.modes);
        assert_eq!(
            (d3[0].width, d3[0].height, d3[0].pixel_clock_hz),
            (1280, 720, 74_500_000)
        );
        assert_eq!(
            d3[0].source,
            ModeSource::CtaDetailedTiming { block: 3, index: 0 }
        );
    }

    /// Upstream `ctaSyntheticSVDBytes`: natives, the whole-byte VIC case and
    /// the zero-VIC skip.
    #[test]
    fn synthetic_svd_bytes() {
        let mut block = [0u8; 128];
        block[..9].copy_from_slice(&[0x02, 0x03, 9, 0x00, 0x44, 0x85, 0xC1, 0x80, 0x90]);
        let r = parse(&block, 0, 9);
        assert_eq!(
            vics(&r.modes),
            vec![(5, true, false), (193, false, false), (16, true, false)]
        );
        assert!(r.modes[0].interlaced);
        assert_eq!(r.modes[0].pixel_clock_hz, 74_250_000);
        assert_eq!(
            (
                r.modes[1].width,
                r.modes[1].height,
                r.modes[1].pixel_clock_hz
            ),
            (5120, 2160, 1_485_000_000)
        );
    }

    /// Upstream `ctaCorpusM1MaxY420VDB`.
    #[test]
    fn m1max_corpus_y420_vics() {
        let bytes = hex(M1MAX_CORPUS);
        let r = parse(&bytes, 128, 1);
        let mut y420: Vec<u8> = vics(&r.modes)
            .into_iter()
            .filter(|v| v.2)
            .map(|v| v.0)
            .collect();
        y420.sort_unstable();
        assert_eq!(y420, vec![96, 97, 101, 102]);
        assert!(r.modes.iter().filter(|m| m.ycbcr420_only).all(|m| matches!(
            m.source,
            ModeSource::CtaVic {
                ycbcr420_only: true,
                ..
            }
        )));
    }

    /// Revision 1 and 2 blocks carry DTDs only; `d` outside 4..=127 means
    /// nothing at all.
    #[test]
    fn revision_and_d_gates() {
        let mut block = [0u8; 128];
        block[..9].copy_from_slice(&[0x02, 0x02, 9, 0x00, 0x44, 0x85, 0xC1, 0x80, 0x90]);
        assert!(parse(&block, 0, 1).modes.is_empty());
        for d in [0u8, 3, 128, 255] {
            block[1] = 3;
            block[2] = d;
            assert!(parse(&block, 0, 1).modes.is_empty(), "d {d}");
        }
    }

    /// A data block whose length runs past `d` stops the walk.
    #[test]
    fn a_data_block_past_its_range_stops_the_walk() {
        let mut block = [0u8; 128];
        // VDB of length 4 (one VIC), then a VDB claiming 9 bytes in a 7-byte range.
        block[..12].copy_from_slice(&[0x02, 0x03, 12, 0, 0x41, 0x10, 0x49, 0x04, 0, 0, 0, 0]);
        let r = parse(&block, 0, 1);
        assert_eq!(vics(&r.modes), vec![(16, false, false)]);
    }

    /// Upstream `ctaEloDTDAfterDisplayDescriptorsIsWalked`: a display
    /// descriptor in the DTD area is skipped, not a stop.
    #[test]
    fn a_dtd_after_a_display_descriptor_is_walked() {
        let bytes = hex(crate::edid::test_vectors::ELO_4600L);
        let r = parse(&bytes, 128, 1);
        let d = dtds(&r.modes);
        assert_eq!(d.len(), 2);
        assert_eq!(
            (d[0].width, d[0].height, d[0].pixel_clock_hz),
            (512, 1680, 74_250_000)
        );
        assert_eq!(
            (d[1].width, d[1].height, d[1].v_total, d[1].pixel_clock_hz),
            (32, 0, 0, 82_680_000)
        );
        assert_eq!(
            d[1].source,
            ModeSource::CtaDetailedTiming { block: 1, index: 1 }
        );
    }

    /// Upstream `ctaTimingsTestEmbeddedDisplayIDVTDBs`.
    #[test]
    fn cta_timings_embedded_vtdbs() {
        let bytes = hex(CTA_TIMINGS_TEST);
        let r = parse(&bytes, 256, 2);
        let find = |t: DisplayIdTimingType| {
            r.modes
                .iter()
                .find(|m| {
                    m.source
                        == ModeSource::DisplayId {
                            block: 2,
                            timing_type: t,
                            index: 0,
                            embedded_in_cta: true,
                        }
                })
                .map(|m| (m.width, m.height, m.pixel_clock_hz))
        };
        assert_eq!(
            find(DisplayIdTimingType::TypeVII),
            Some((5120, 2160, 693_264_000))
        );
        assert_eq!(
            find(DisplayIdTimingType::TypeVIII),
            Some((1920, 1200, 317_000_000))
        );
        assert_eq!(
            find(DisplayIdTimingType::TypeX),
            Some((5120, 1440, 383_240_000))
        );
    }

    /// Upstream `ctaEmbeddedTypeVIIShortBlockYieldsNoMode`: a Type VII VTDB
    /// shorter than its revision's record size is an empty data block.
    #[test]
    fn a_short_embedded_type_vii_gives_nothing() {
        let mut block = [0u8; 128];
        let data = [&[0xE0 | 22, 0x22, 0x70][..], &[0x11; 20]].concat();
        block[..4].copy_from_slice(&[0x02, 0x03, u8::try_from(4 + data.len()).unwrap(), 0]);
        block[4..4 + data.len()].copy_from_slice(&data);
        assert!(parse(&block, 0, 1).modes.is_empty());
        // The same record with revision 0 (no extra bytes) decodes.
        block[6] = 0x00;
        assert_eq!(parse(&block, 0, 1).modes.len(), 1);
    }

    /// A non-DMT code type in a CTA-embedded Type VIII block gives nothing
    /// for the whole block.
    #[test]
    fn an_embedded_type_viii_with_a_vic_code_type_gives_nothing() {
        let mut block = [0u8; 128];
        block[..8].copy_from_slice(&[0x02, 0x03, 8, 0, 0xE3, 0x23, 0x40, 97]);
        assert!(parse(&block, 0, 1).modes.is_empty());
        block[6] = 0x00;
        block[7] = 0x52;
        assert_eq!(parse(&block, 0, 1).modes[0].pixel_clock_hz, 148_500_000);
    }
}
