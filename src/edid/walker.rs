//! Enumerates every 128-byte block an EDID buffer carries.
//!
//! Ported from WhatCable (`Sources/WhatCableCore/Display/EDIDBlockWalker.swift`
//! at 96c118e2), MIT, Copyright (c) 2026 Darryl Morley.
//!
//! Block count: `len.saturating_sub(128) / 128` complete extension blocks.
//! Byte 126 of the base block is the EDID's own declared extension count,
//! but it never bounds the walk: real EDIDs under-declare it, hiding a
//! further real block. [`super::EdidInfo::declared_extension_count`] still
//! records the byte as a fact, never as a limit. A trailing partial block is
//! ignored.
//!
//! VTB-EXT (tag 0x10) is recorded as [`BlockKind::Unknown`]: upstream's
//! `EDIDVTBParser` is not ported (D-03).
//!
//! After the walk: the base block's first DTD is the preferred mode, else
//! the first DisplayID Type I / VII record flagged preferred; and a tiled
//! topology adds the composite mode (see [`tiled_composite`]). Every flagged
//! DisplayID record is also kept, and a topology of more than one tile
//! records the tile's size (both feed [`super::EdidInfo::top_mode`]).

use super::base_block::{self, BaseBlock};
use super::cta;
use super::displayid::{self, TiledTopology};
use super::mode::{DisplayIdTimingType, ModeSource};
use super::{BlockFact, BlockKind, EdidMode};

/// Length of every EDID block.
pub(crate) const BLOCK_LEN: usize = 128;

/// The walk's result (upstream `EDIDBlockWalker.Result`).
#[derive(Debug, Default)]
pub(crate) struct Walked {
    /// Base-block facts.
    pub(crate) base: BaseBlock,
    /// Base modes first, then per extension block in order.
    pub(crate) modes: Vec<EdidMode>,
    /// One fact per complete extension block, in order.
    pub(crate) blocks: Vec<BlockFact>,
    /// Every DisplayID Type I / VII record flagged preferred, in block order
    /// then record order.
    pub(crate) displayid_preferred: Vec<EdidMode>,
    /// One tile's size, `(width, height)`, from the first tiled topology
    /// when it has more than one tile.
    pub(crate) tile_size: Option<(u32, u32)>,
}

/// Walk the whole buffer (upstream `EDIDBlockWalker.walk`). Never panics: a
/// buffer shorter than one block gives an empty result.
pub(crate) fn walk(bytes: &[u8]) -> Walked {
    let base = base_block::parse(bytes);
    let mut out = Walked {
        modes: base.modes.clone(),
        base,
        blocks: Vec::new(),
        displayid_preferred: Vec::new(),
        tile_size: None,
    };
    if bytes.len() < BLOCK_LEN {
        return out;
    }
    // First block that carries each wins (upstream `displayIDPreferred`,
    // `tiledTopology`).
    let mut displayid_preferred = None;
    let mut tiled_topology = None;

    let blocks_present = bytes.len().saturating_sub(BLOCK_LEN) / BLOCK_LEN;
    for ext in 0..blocks_present {
        let start = BLOCK_LEN + BLOCK_LEN * ext;
        let Some(block) = bytes.get(start..start + BLOCK_LEN) else {
            break;
        };
        // Block numbers start at 1 for the first extension.
        let index = u32::try_from(ext + 1).unwrap_or(u32::MAX);
        let tag = block.first().copied().unwrap_or(0);
        let kind = match tag {
            // CTA-861: VICs (plain and 4:2:0-only), embedded DisplayID
            // timings and the CTA DTDs, in block order.
            0x02 => {
                out.modes.extend(cta::parse(bytes, start, index).modes);
                BlockKind::Cta
            }
            // DisplayID: every mode-naming data block, the preferred flag
            // and the tiled topology.
            0x70 => {
                let d = displayid::parse(bytes, start, index);
                out.modes.extend(d.modes);
                out.displayid_preferred.extend(d.preferred_all);
                displayid_preferred = displayid_preferred.or(d.preferred);
                tiled_topology = tiled_topology.or(d.tiled_topology);
                BlockKind::DisplayId {
                    version: block.get(1).copied().unwrap_or(0),
                }
            }
            // Block map: the tags it names add nothing the blocks' own tag
            // bytes do not; recorded as a fact only.
            0xF0 => BlockKind::BlockMap,
            // An all-zero block is padding; any other tag (VTB-EXT 0x10,
            // DI-EXT 0x40, LS-EXT 0x50, ...) is unknown.
            _ if block.iter().all(|&b| b == 0) => BlockKind::Padding,
            _ => BlockKind::Unknown { tag },
        };
        out.blocks.push(BlockFact {
            index,
            kind,
            checksum_ok: checksum_valid(block),
        });
    }

    if out.base.preferred.is_none() {
        out.base.preferred = displayid_preferred;
    }
    out.tile_size = tiled_topology
        .filter(|t| t.h_tiles.checked_mul(t.v_tiles).is_some_and(|n| n > 1))
        .map(|t| (t.tile_width, t.tile_height));
    if let Some(composite) = tiled_topology.and_then(|t| tiled_composite(&out.modes, t)) {
        out.modes.push(composite);
    }
    out
}

/// The tiled composite (upstream `EDIDBlockWalker.walk`, rule 4 revised):
/// with more than one tile, the highest-pixel-clock declared,
/// non-interlaced mode of exactly the tile's size, from any source, times
/// the topology (`h_tiles x v_tiles` streams, each carrying that mode).
/// Both inputs are declared bytes; `None` when no mode matches the tile or
/// a product does not fit.
fn tiled_composite(modes: &[EdidMode], t: TiledTopology) -> Option<EdidMode> {
    let tiles = t.h_tiles.checked_mul(t.v_tiles)?;
    if tiles <= 1 {
        return None;
    }
    let tile = modes
        .iter()
        .filter(|m| m.width == t.tile_width && m.height == t.tile_height && !m.interlaced)
        .fold(None::<&EdidMode>, |best, m| match best {
            Some(b) if m.pixel_clock_hz <= b.pixel_clock_hz => Some(b),
            _ => Some(m),
        })?;
    let from: Option<DisplayIdTimingType> = match tile.source {
        ModeSource::DisplayId { timing_type, .. } => Some(timing_type),
        _ => None,
    };
    Some(EdidMode {
        width: t.tile_width.checked_mul(t.h_tiles)?,
        height: t.tile_height.checked_mul(t.v_tiles)?,
        h_total: tile.h_total.checked_mul(t.h_tiles)?,
        v_total: tile.v_total.checked_mul(t.v_tiles)?,
        pixel_clock_hz: tile.pixel_clock_hz.checked_mul(u64::from(tiles))?,
        interlaced: false,
        ycbcr420_only: false,
        source: ModeSource::TiledComposite { tiles, from },
    })
}

/// The EDID checksum rule for one block: its 128 bytes sum to 0 mod 256
/// (upstream `checksumValid`). `false` for anything but a whole block.
pub(crate) fn checksum_valid(block: &[u8]) -> bool {
    block.len() == BLOCK_LEN && block.iter().fold(0u8, |acc, &b| acc.wrapping_add(b)) == 0
}
