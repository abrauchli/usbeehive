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

use super::base_block::{self, BaseBlock};
use super::cta;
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
}

/// Walk the whole buffer (upstream `EDIDBlockWalker.walk`). Never panics: a
/// buffer shorter than one block gives an empty result.
pub(crate) fn walk(bytes: &[u8]) -> Walked {
    let base = base_block::parse(bytes);
    let mut out = Walked {
        modes: base.modes.clone(),
        base,
        blocks: Vec::new(),
    };
    if bytes.len() < BLOCK_LEN {
        return out;
    }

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
            // DisplayID: decoded by the DisplayID parser (plan 07-03).
            0x70 => BlockKind::DisplayId {
                version: block.get(1).copied().unwrap_or(0),
            },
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
    out
}

/// The EDID checksum rule for one block: its 128 bytes sum to 0 mod 256
/// (upstream `checksumValid`). `false` for anything but a whole block.
pub(crate) fn checksum_valid(block: &[u8]) -> bool {
    block.len() == BLOCK_LEN && block.iter().fold(0u8, |acc, &b| acc.wrapping_add(b)) == 0
}
