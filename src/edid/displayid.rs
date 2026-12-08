//! DisplayID extension block (EDID extension tag 0x70) decoding.
//!
//! Ported from WhatCable (`Sources/WhatCableCore/Display/EDIDDisplayIDParser.swift`
//! at 96c118e2), MIT, Copyright (c) 2026 Darryl Morley.
//! Byte layouts from edid-decode (v4l-utils,
//! `utils/edid-decode/parse-displayid-block.cpp`, commit
//! f341ed8e3742118a86619e5f499017db2de30d94), MIT; see
//! THIRD_PARTY_NOTICES.md.
//!
//! Section header at block bytes 1-4 (version, length, product type,
//! extension count). Data blocks (tag, revision, payload length, payload)
//! start at block byte 5 and run until `5 + length` or a zero tag with zero
//! length. The section length is capped at 121 (`parse_displayid_block`), so
//! a corrupt length never reads a neighbouring block; a data block whose
//! payload would run past the section is corrupt and stops the whole section
//! rather than being skipped alone.
//!
//! A data block decodes by its own tag, whatever the section version says
//! (edid-decode warns on a mismatch and decodes anyway). DisplayID 1.x and
//! 2.0 tags are both handled.
//!
//! Not decoded (musk M-0007, nothing in this phase reads them): the video
//! timing range limits (0x09) and dynamic range limits (0x25) blocks, the
//! section checksum (the block's own checksum is recorded by the walker), and
//! the tile location inside a tiled topology.

use super::cta;
use super::displayid_timing as timing;
use super::mode::{DisplayIdTimingType, EdidMode};

/// edid-decode's cap on the section length: 5 header bytes plus up to 121
/// data-block bytes and the section checksum fill bytes 0 to 126.
const MAX_SECTION_LEN: usize = 121;

/// A Tiled Display Topology block (tags 0x12 and 0x28), reduced to what the
/// tiled composite needs (upstream `EDIDInfo.TiledTopology`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TiledTopology {
    /// Horizontal tile count, 1 to 64.
    pub(crate) h_tiles: u32,
    /// Vertical tile count, 1 to 64.
    pub(crate) v_tiles: u32,
    /// One tile's width, pixels.
    pub(crate) tile_width: u32,
    /// One tile's height, lines.
    pub(crate) tile_height: u32,
}

/// One DisplayID block's results (upstream `EDIDDisplayIDParser.Result`).
#[derive(Debug, Default)]
pub(crate) struct DisplayIdResult {
    /// Every mode the section declares, in data-block order.
    pub(crate) modes: Vec<EdidMode>,
    /// The first tiled topology block.
    pub(crate) tiled_topology: Option<TiledTopology>,
    /// The first Type I or VII record with its preferred flag set.
    pub(crate) preferred: Option<EdidMode>,
    /// Every Type I or VII record with its preferred flag set, in record
    /// order (the first is also [`Self::preferred`]).
    pub(crate) preferred_all: Vec<EdidMode>,
}

/// Record index as the mode source carries it.
fn idx(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

/// Walk one DisplayID block whose 0x70 tag byte is at `base` (upstream
/// `EDIDDisplayIDParser.parse`).
pub(crate) fn parse(bytes: &[u8], base: usize, block: u32) -> DisplayIdResult {
    let mut out = DisplayIdResult::default();
    let Some(&declared) = bytes.get(base.saturating_add(2)) else {
        return out;
    };
    if base.saturating_add(5) > bytes.len() {
        return out;
    }
    let section_end = base + 5 + usize::from(declared).min(MAX_SECTION_LEN);

    let mut off = base + 5;
    while off + 3 <= section_end {
        let Some(&[tag, revision, length]) = bytes.get(off..off + 3) else {
            break;
        };
        if tag == 0 && length == 0 {
            break; // section end marker
        }
        let payload_end = off + 3 + usize::from(length);
        // A payload that does not fit inside the section is rejected whole
        // and ends the walk.
        if payload_end > section_end {
            break;
        }
        let Some(payload) = bytes.get(off + 3..payload_end) else {
            break;
        };
        data_block(bytes, tag, revision, payload, off + 3, block, &mut out);
        off = payload_end;
    }
    out
}

/// Decode one data block's payload by tag (upstream `decodeDataBlock`).
/// `payload_start` is the payload's offset in `bytes`, for the 0x81 CTA run.
fn data_block(
    bytes: &[u8],
    tag: u8,
    revision: u8,
    p: &[u8],
    payload_start: usize,
    block: u32,
    out: &mut DisplayIdResult,
) {
    let code_type = (revision & 0xC0) >> 6;
    match tag {
        // Type I (1.x, 20-byte records, 10 kHz) and Type VII (2.0, 20 bytes
        // plus the revision's extra-byte count, 1 kHz).
        0x03 | 0x22 => {
            let (size, unit) = if tag == 0x03 {
                (20, 10_000)
            } else {
                (20 + usize::from((revision & 0x70) >> 4), 1_000)
            };
            for (i, record) in p.chunks_exact(size).enumerate() {
                let Some(mode) = timing::type_i_or_vii(record, unit, block, idx(i), false) else {
                    continue;
                };
                if timing::type_i_or_vii_preferred_flag(record, revision) {
                    if out.preferred.is_none() {
                        out.preferred = Some(mode.clone());
                    }
                    out.preferred_all.push(mode.clone());
                }
                out.modes.push(mode);
            }
        }
        // Type II, 11-byte records.
        0x04 => push_records(p, 11, out, |r, i| timing::type_ii(r, block, i)),
        // Type III, 3-byte records.
        0x05 => push_records(p, 3, out, |r, i| timing::type_iii(r, block, i)),
        // Type IV: one id byte each; code type from revision bits 7-6.
        0x06 => {
            for (i, &id) in p.iter().enumerate() {
                out.modes.extend(timing::type_iv_or_viii(
                    code_type,
                    u16::from(id),
                    DisplayIdTimingType::TypeIV,
                    block,
                    idx(i),
                    false,
                ));
            }
        }
        // Type VIII: 1- or 2-byte ids (revision bit 3).
        0x23 => {
            let step = if revision & 0x08 != 0 { 2 } else { 1 };
            for (i, id) in p.chunks_exact(step).enumerate() {
                let id = match *id {
                    [lo, hi] => u16::from_le_bytes([lo, hi]),
                    [b] => u16::from(b),
                    _ => continue,
                };
                out.modes.extend(timing::type_iv_or_viii(
                    code_type,
                    id,
                    DisplayIdTimingType::TypeVIII,
                    block,
                    idx(i),
                    false,
                ));
            }
        }
        // VESA DMT bitmap (up to 10 bytes) and CTA VIC bitmap (up to 8):
        // bit i of byte i/8, LSB first, names id i + 1.
        0x07 | 0x08 => {
            let (max_bytes, code, kind) = if tag == 0x07 {
                (10, 0, DisplayIdTimingType::VesaDmtBitmap)
            } else {
                (8, 1, DisplayIdTimingType::CtaVicBitmap)
            };
            for (byte_i, &byte) in p.iter().take(max_bytes).enumerate() {
                for bit in 0..8 {
                    if byte & (1 << bit) == 0 {
                        continue;
                    }
                    let i = byte_i * 8 + bit;
                    let id = u16::try_from(i + 1).unwrap_or(u16::MAX);
                    out.modes.extend(timing::type_iv_or_viii(
                        code,
                        id,
                        kind,
                        block,
                        idx(i),
                        false,
                    ));
                }
            }
        }
        // Type V, 7-byte records.
        0x11 => push_records(p, 7, out, |r, i| timing::type_v(r, block, i)),
        // Tiled display topology, 22-byte record (x3 to x24).
        0x12 | 0x28 => {
            if out.tiled_topology.is_none() {
                if let Some(&[_, p1, _, p3, p4, p5, p6, p7]) = p.get(..8) {
                    if p.len() >= 22 {
                        out.tiled_topology = Some(TiledTopology {
                            h_tiles: 1 + u32::from((p1 >> 4) | ((p3 >> 2) & 0x30)),
                            v_tiles: 1 + u32::from((p1 & 0x0F) | (p3 & 0x30)),
                            tile_width: 1 + u32::from(u16::from_le_bytes([p4, p5])),
                            tile_height: 1 + u32::from(u16::from_le_bytes([p6, p7])),
                        });
                    }
                }
            }
        }
        // Type VI: 14 bytes, or 17 when the record's byte 2 bit 6 is set.
        0x13 => {
            let mut i = 0;
            let mut index = 0;
            while let Some(&b2) = p.get(i + 2).filter(|_| i + 14 <= p.len()) {
                let size = if b2 & 0x40 != 0 { 17 } else { 14 };
                let Some(record) = p.get(i..i + size) else {
                    break;
                };
                out.modes.extend(timing::type_vi(record, block, index));
                i += size;
                index += 1;
            }
        }
        // Type IX, 6-byte records.
        0x24 => push_records(p, 6, out, |r, i| timing::type_ix(r, block, i)),
        // Type X, 6 to 8 bytes (6 + revision bits 6-4).
        0x2A => {
            let size = 6 + usize::from((revision & 0x70) >> 4);
            if (6..=8).contains(&size) {
                push_records(p, size, out, |r, i| {
                    timing::type_x(r, size, block, i, false)
                });
            }
        }
        // CTA-861 DisplayID Data Block: a bare run of CTA data blocks
        // (`parse_displayid_cta_data_block`).
        0x81 => {
            let mut run = cta::CtaResult::default();
            cta::data_blocks(
                bytes,
                payload_start..payload_start + p.len(),
                block,
                &mut run,
            );
            out.modes.extend(run.modes);
        }
        // Every other tag (range limits included, see the module doc) is
        // skipped by its payload length alone.
        _ => {}
    }
}

/// Decode back-to-back fixed-size records; a trailing partial record is
/// ignored.
fn push_records(
    p: &[u8],
    size: usize,
    out: &mut DisplayIdResult,
    decode: impl Fn(&[u8], u32) -> Option<EdidMode>,
) {
    for (i, record) in p.chunks_exact(size).enumerate() {
        out.modes.extend(decode(record, idx(i)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edid::mode::ModeSource;
    use crate::edid::test_vectors::{hex, DISPLAYID_V1_BLOCK, DISPLAYID_V2_BLOCK};
    use crate::edid::testutil::displayid_block;

    fn kinds(r: &DisplayIdResult) -> Vec<(DisplayIdTimingType, u32)> {
        r.modes
            .iter()
            .filter_map(|m| match m.source {
                ModeSource::DisplayId {
                    timing_type, index, ..
                } => Some((timing_type, index)),
                _ => None,
            })
            .collect()
    }

    /// Upstream `v1BlockMatchesOracleBytes`: the builder reproduces the
    /// bytes edid-decode read, and the walk finds every record in them.
    #[test]
    fn v1_block_walks_types_i_ii_iii_v_vi() {
        let built = displayid_block(
            0x12,
            &[
                (0x03, 0x00, hex("001d00147f07170157002b0037042c0003000900")),
                (0x04, 0x00, hex("013a0000ef44a437042c34")),
                (0x05, 0x00, hex("14ef3b05d13b")),
                (0x11, 0x00, hex("0000ff099f053b")),
                (
                    0x13,
                    0x00,
                    hex("1344027f0737041757012b2c03045baf43ff099f059f2f001f280204aa5f01"),
                ),
            ],
        );
        assert_eq!(built, hex(DISPLAYID_V1_BLOCK));
        let r = parse(&built, 0, 1);
        use DisplayIdTimingType::*;
        assert_eq!(
            kinds(&r),
            vec![
                (TypeI, 0),
                (TypeII, 0),
                (TypeIII, 0),
                (TypeIII, 1),
                (TypeV, 0),
                (TypeVI, 0),
                (TypeVI, 1)
            ]
        );
        assert!(r.preferred.is_none());
    }

    /// Upstream `v2BlockMatchesOracleBytes`: Types IX, X and VIII (DMT, VIC;
    /// the HDMI VIC gives nothing).
    #[test]
    fn v2_block_walks_types_ix_x_viii() {
        let built = displayid_block(
            0x20,
            &[
                (0x24, 0x00, hex("02ff099f053b01ff0e6f083b007f07af043b")),
                (
                    0x2A,
                    0x00,
                    hex("01ff0e6f088f01ff099f059f01ff099f058f007f0737049f007f0737048f"),
                ),
                (
                    0x2A,
                    0x20,
                    hex("1bff0e6f08ef680103ff099f05673d00127f0737043b0000137f073704771800"),
                ),
                (0x23, 0x00, vec![0x52]),
                (0x23, 0x40, vec![97]),
                (0x23, 0x80, vec![1]),
            ],
        );
        assert_eq!(built, hex(DISPLAYID_V2_BLOCK));
        let r = parse(&built, 0, 1);
        let counts = |t| kinds(&r).iter().filter(|k| k.0 == t).count();
        assert_eq!(counts(DisplayIdTimingType::TypeIX), 3);
        assert_eq!(counts(DisplayIdTimingType::TypeX), 9);
        assert_eq!(counts(DisplayIdTimingType::TypeVIII), 2);
        let viii: Vec<u64> = r
            .modes
            .iter()
            .filter(|m| {
                matches!(
                    m.source,
                    ModeSource::DisplayId {
                        timing_type: DisplayIdTimingType::TypeVIII,
                        ..
                    }
                )
            })
            .map(|m| m.pixel_clock_hz)
            .collect();
        assert_eq!(viii, vec![148_500_000, 594_000_000]);
    }

    /// Upstream `displayIDTypeVIIIAndTypeIXSynthetic` (2-byte VIC ids) and
    /// `displayIDCtaVICBitmapSynthetic`.
    #[test]
    fn two_byte_ids_and_the_cta_vic_bitmap() {
        let b = displayid_block(
            0x20,
            &[
                (0x23, 0x48, vec![97, 0, 118, 0]),
                (0x24, 0x00, vec![0x02, 0xFF, 0x09, 0x9F, 0x05, 0x8F]),
            ],
        );
        let r = parse(&b, 0, 1);
        let clocks: Vec<u64> = r.modes.iter().map(|m| m.pixel_clock_hz).collect();
        assert_eq!(clocks, vec![594_000_000, 1_188_000_000, 586_586_000]);
        assert_eq!((r.modes[2].h_total, r.modes[2].v_total), (2640, 1543));

        let mut bitmap = vec![0u8; 8];
        bitmap[1] |= 1 << 7; // VIC 16
        bitmap[7] |= 1 << 7; // VIC 64
        let r = parse(&displayid_block(0x13, &[(0x08, 0x00, bitmap)]), 0, 1);
        let clocks: Vec<u64> = r.modes.iter().map(|m| m.pixel_clock_hz).collect();
        assert_eq!(clocks, vec![148_500_000, 297_000_000]);
        assert_eq!(kinds(&r)[1], (DisplayIdTimingType::CtaVicBitmap, 63));
    }

    /// A 0x81 block runs its payload through the CTA data-block walk.
    #[test]
    fn a_cta_data_block_run_decodes_vics() {
        let r = parse(
            &displayid_block(0x20, &[(0x81, 0x00, vec![0x42, 0x10, 0x61])]),
            0,
            1,
        );
        let vics: Vec<u8> = r
            .modes
            .iter()
            .filter_map(|m| match m.source {
                ModeSource::CtaVic { vic, block: 1, .. } => Some(vic),
                _ => None,
            })
            .collect();
        assert_eq!(vics, vec![16, 97]);
    }

    /// A tiled topology block reads its tile counts and size.
    #[test]
    fn tiled_topology() {
        let payload = [
            vec![0x00, 0x10, 0x00, 0x00, 0xFF, 0x09, 0x9F, 0x05],
            vec![0; 14],
        ]
        .concat();
        let r = parse(&displayid_block(0x12, &[(0x12, 0x00, payload)]), 0, 1);
        assert_eq!(
            r.tiled_topology,
            Some(TiledTopology {
                h_tiles: 2,
                v_tiles: 1,
                tile_width: 2560,
                tile_height: 1440
            })
        );
        // Shorter than 22 bytes: no topology.
        let r = parse(
            &displayid_block(0x12, &[(0x12, 0x00, vec![0, 0x10, 0, 0, 0xFF, 9, 0x9F, 5])]),
            0,
            1,
        );
        assert_eq!(r.tiled_topology, None);
    }

    /// A block too short for a section header gives nothing.
    #[test]
    fn a_truncated_header_gives_nothing() {
        for len in 0..6 {
            let b = [0x70u8, 0x12, 0x17, 0x03, 0x00, 0x03];
            assert!(parse(&b[..len], 0, 1).modes.is_empty(), "len {len}");
        }
    }
}
