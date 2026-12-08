//! One declared display mode and where the EDID declared it.
//!
//! Ported from WhatCable (`Sources/WhatCableCore/Display/EDIDMode.swift` at
//! 96c118e2), MIT, Copyright (c) 2026 Darryl Morley.
//!
//! A mode is a declared fact, not a decision: nothing here picks a "best"
//! mode. [`EdidMode::source`] says which EDID structure declared it, with
//! enough coordinates to trace it back to its bytes.

use serde::Serialize;

/// One mode a display has declared, from any format an EDID can carry it
/// in (upstream `EDIDMode`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EdidMode {
    /// Active pixels per line.
    pub width: u32,
    /// Active lines per frame (interlaced: both fields).
    pub height: u32,
    /// Horizontal total (active plus blanking), in pixels.
    pub h_total: u32,
    /// Vertical frame total, in lines. For interlaced modes this is twice
    /// the field total plus the half line each field carries (VIC 5: 1125).
    pub v_total: u32,
    /// Pixel clock in hertz.
    pub pixel_clock_hz: u64,
    /// Interlaced scan.
    pub interlaced: bool,
    /// The mode is declared for YCbCr 4:2:0 only (a CTA Y420VDB entry).
    pub ycbcr420_only: bool,
    /// Where the mode was declared.
    pub source: ModeSource,
}

impl EdidMode {
    /// Field rate for interlaced modes, frame rate otherwise: the number
    /// people call "refresh" and the number edid-decode prints (upstream
    /// `refreshHz`). `0.0` when either total is zero.
    pub fn refresh_hz(&self) -> f64 {
        if self.h_total == 0 || self.v_total == 0 {
            return 0.0;
        }
        // Widened to f64 before multiplying: u32 x u32 can overflow u32.
        let frame =
            self.pixel_clock_hz as f64 / (f64::from(self.h_total) * f64::from(self.v_total));
        if self.interlaced {
            frame * 2.0
        } else {
            frame
        }
    }
}

/// How a standard timing's mode was derived (upstream
/// `EDIDMode.Derivation`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Derivation {
    /// Found in the VESA DMT table by its 2-byte code.
    Dmt,
    /// Computed by the CVT formula, standard blanking.
    Cvt,
    /// Computed by the CVT formula, reduced blanking.
    CvtReducedBlanking,
    /// Computed by the default GTF curve.
    Gtf,
    /// Computed by the secondary GTF curve of the 0xFD descriptor.
    GtfSecondary,
}

/// Which DisplayID timing-block format a [`ModeSource::DisplayId`] came
/// from (upstream `EDIDMode.DisplayIDTimingType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayIdTimingType {
    /// Type I detailed timing.
    TypeI,
    /// Type II detailed timing.
    TypeII,
    /// Type III short timing.
    TypeIII,
    /// Type IV DMT id code.
    TypeIV,
    /// Type V short timing.
    TypeV,
    /// Type VI detailed timing.
    TypeVI,
    /// Type VII detailed timing (DisplayID 2.x).
    TypeVII,
    /// Type VIII enumerated timing code.
    TypeVIII,
    /// Type IX formula-based timing.
    TypeIX,
    /// Type X formula-based timing.
    TypeX,
    /// Tag 0x07: VESA DMT bitmap.
    VesaDmtBitmap,
    /// Tag 0x08: CTA VIC bitmap.
    CtaVicBitmap,
}

/// Where a mode was declared: which EDID structure, and enough of its
/// coordinates to trace it back to bytes (upstream `EDIDMode.Source`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModeSource {
    /// Base block bytes 35-37 (`byte` is the absolute base-block offset,
    /// `bit` 7 to 0), or the 0xF7 descriptor (`byte` 6 to 11 within the
    /// descriptor, offset by 1000 so the two never collide: 1006 to 1011).
    EstablishedTiming {
        /// Byte offset (35-37, or 1006-1011 for Established Timings III).
        byte: u16,
        /// Bit, 7 to 0.
        bit: u8,
        /// DMT id, `None` for the five legacy pre-DMT rows.
        dmt_id: Option<u8>,
    },
    /// Base slots 0 to 7, the 0xFA descriptor's six as 8 to 13.
    StandardTiming {
        /// Slot index.
        index: u8,
        /// How the timing was derived.
        derivation: Derivation,
        /// DMT id when the code is in the DMT table.
        dmt_id: Option<u8>,
    },
    /// 18-byte detailed timing descriptor. `block` 0 is the base block;
    /// `index` counts DTDs within that block from 0.
    DetailedTiming {
        /// EDID block number.
        block: u32,
        /// DTD index within the block.
        index: u32,
    },
    /// 0xF8 descriptor CVT 3-byte code; one entry per supported refresh.
    CvtCode {
        /// EDID block number.
        block: u32,
        /// Code index within the descriptor.
        index: u32,
        /// Refresh rate the code's bit names.
        refresh_hz: u8,
        /// Reduced blanking (v1).
        reduced_blanking: bool,
    },
    /// CTA-861 Short Video Descriptor.
    CtaVic {
        /// EDID block number.
        block: u32,
        /// Video Identification Code.
        vic: u8,
        /// The SVD's native flag.
        native: bool,
        /// The entry came from the YCbCr 4:2:0 Video Data Block.
        ycbcr420_only: bool,
    },
    /// CTA-861 extension block detailed timing descriptor.
    CtaDetailedTiming {
        /// EDID block number.
        block: u32,
        /// DTD index within the block.
        index: u32,
    },
    /// DisplayID data block; `embedded_in_cta` when it came through CTA
    /// extended tags 0x22, 0x23 or 0x2A.
    DisplayId {
        /// EDID block number.
        block: u32,
        /// DisplayID timing format.
        timing_type: DisplayIdTimingType,
        /// Record index within the data block.
        index: u32,
        /// Carried inside a CTA-861 block.
        embedded_in_cta: bool,
    },
    /// A multi-tile panel's composite: the tile's mode times the topology.
    /// Derived from two declared facts, not declared itself.
    TiledComposite {
        /// Number of tiles.
        tiles: u32,
        /// DisplayID format of the tile's own entry, if it came from one.
        from: Option<DisplayIdTimingType>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(h_total: u32, v_total: u32, pixel_clock_hz: u64, interlaced: bool) -> EdidMode {
        EdidMode {
            width: 1920,
            height: 1080,
            h_total,
            v_total,
            pixel_clock_hz,
            interlaced,
            ycbcr420_only: false,
            source: ModeSource::DetailedTiming { block: 0, index: 0 },
        }
    }

    /// Upstream `EDIDModeTests.interlacedRefresh`.
    #[test]
    fn refresh_is_the_field_rate_for_interlaced_modes() {
        let m = mode(2200, 1125, 74_250_000, true);
        assert!((m.refresh_hz() - 60.0).abs() < 0.001);
    }

    #[test]
    fn refresh_is_zero_without_totals() {
        assert_eq!(mode(0, 1125, 148_500_000, false).refresh_hz(), 0.0);
        assert_eq!(mode(2200, 0, 148_500_000, false).refresh_hz(), 0.0);
        assert_eq!(mode(0, 0, 0, true).refresh_hz(), 0.0);
    }

    #[test]
    fn refresh_does_not_overflow_on_large_totals() {
        let m = mode(u32::MAX, u32::MAX, u64::MAX, false);
        assert!(m.refresh_hz().is_finite());
    }
}
