//! Established Timings I, II and III: the fixed bitmaps whose bit position
//! alone names the mode.
//!
//! Ported from WhatCable
//! (`Sources/WhatCableCore/Display/EDIDEstablishedTimings.swift` at
//! 96c118e2), MIT, Copyright (c) 2026 Darryl Morley.
//! Byte layouts and the `established_timings3_dmt_ids[]` table from
//! edid-decode (v4l-utils, `utils/edid-decode/parse-base-block.cpp`, commit
//! f341ed8e3742118a86619e5f499017db2de30d94), MIT, Copyright 2006-2012 Red
//! Hat, Inc., Copyright 2018-2020 Cisco Systems, Inc.; see
//! THIRD_PARTY_NOTICES.md.
//!
//! The five non-DMT ("legacy") rows carry edid-decode's own totals for those
//! named IBM and Apple modes (numeric cross-check against the kernel's
//! `drm_edid.c` / `macmodes.c` only, nothing taken from the kernel).

use super::tables;

/// What an Established Timings I/II bit names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LegacyTiming {
    /// A DMT timing: totals come from [`tables::DMT`], so the two never drift.
    Dmt(u8),
    /// A pre-DMT IBM/Apple mode with edid-decode's own totals (progressive).
    Fixed {
        width: u32,
        height: u32,
        h_total: u32,
        v_total: u32,
        pixel_clock_khz: u32,
    },
}

/// One Established Timings I/II bit (upstream `EDIDEstablishedTimings.Legacy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Legacy {
    /// Base-block byte, 35 to 37.
    pub(crate) byte: u8,
    /// Bit, 7 to 0.
    pub(crate) bit: u8,
    pub(crate) timing: LegacyTiming,
}

/// Resolved totals of an established timing: (width, height, h_total,
/// v_total, pixel_clock_khz, interlaced).
pub(crate) type Totals = (u32, u32, u32, u32, u32, bool);

impl Legacy {
    /// The DMT id, `None` for the legacy rows.
    pub(crate) fn dmt_id(&self) -> Option<u8> {
        match self.timing {
            LegacyTiming::Dmt(id) => Some(id),
            LegacyTiming::Fixed { .. } => None,
        }
    }

    /// Totals for this bit; `None` only if a DMT id were missing from the
    /// table (a unit test pins that every id resolves).
    pub(crate) fn totals(&self) -> Option<Totals> {
        match self.timing {
            LegacyTiming::Dmt(id) => dmt_totals(id),
            LegacyTiming::Fixed {
                width,
                height,
                h_total,
                v_total,
                pixel_clock_khz,
            } => Some((width, height, h_total, v_total, pixel_clock_khz, false)),
        }
    }
}

/// Totals of a DMT id.
pub(crate) fn dmt_totals(id: u8) -> Option<Totals> {
    tables::dmt_by_id(id).map(|t| {
        (
            t.width,
            t.height,
            t.h_total,
            t.v_total,
            t.pixel_clock_khz,
            t.interlaced,
        )
    })
}

const fn dmt(byte: u8, bit: u8, id: u8) -> Legacy {
    Legacy {
        byte,
        bit,
        timing: LegacyTiming::Dmt(id),
    }
}

const fn fixed(
    byte: u8,
    bit: u8,
    width: u32,
    height: u32,
    h_total: u32,
    v_total: u32,
    pixel_clock_khz: u32,
) -> Legacy {
    Legacy {
        byte,
        bit,
        timing: LegacyTiming::Fixed {
            width,
            height,
            h_total,
            v_total,
            pixel_clock_khz,
        },
    }
}

/// The 17 Established Timings I/II bits, byte 35 bit 7 down to byte 37 bit 7
/// (byte 37 bits 6 to 0 are manufacturer-reserved). Upstream
/// `EDIDEstablishedTimings.legacy`.
pub(crate) const LEGACY: [Legacy; 17] = [
    // Byte 35, bit 7 to 0.
    fixed(35, 7, 720, 400, 900, 449, 28_320), // IBM 720x400@70
    fixed(35, 6, 720, 400, 900, 449, 35_500), // IBM 720x400@88
    dmt(35, 5, 0x04),
    fixed(35, 4, 640, 480, 864, 525, 30_240), // Apple 640x480@67
    dmt(35, 3, 0x05),
    dmt(35, 2, 0x06),
    dmt(35, 1, 0x08),
    dmt(35, 0, 0x09),
    // Byte 36, bit 7 to 0.
    dmt(36, 7, 0x0A),
    dmt(36, 6, 0x0B),
    fixed(36, 5, 832, 624, 1152, 667, 57_284), // Apple 832x624@75
    dmt(36, 4, 0x0F),
    dmt(36, 3, 0x10),
    dmt(36, 2, 0x11),
    dmt(36, 1, 0x12),
    dmt(36, 0, 0x24),
    // Byte 37, bit 7 only.
    fixed(37, 7, 1152, 870, 1456, 915, 100_000), // Apple 1152x870@75
];

/// Established Timings III (EDID 1.4, descriptor tag 0xF7): 44 DMT ids, one
/// per bit of descriptor bytes 6 to 11, bit 7 first (edid-decode
/// `established_timings3_dmt_ids[]`). Bits 44 to 47 are reserved.
pub(crate) const III_DMT_IDS: [u8; 44] = [
    // Descriptor byte 6, bit 7 to 0.
    0x01, 0x02, 0x03, 0x07, 0x0E, 0x0C, 0x13, 0x15, //
    // Descriptor byte 7.
    0x16, 0x17, 0x18, 0x19, 0x20, 0x21, 0x23, 0x25, //
    // Descriptor byte 8.
    0x27, 0x2E, 0x2F, 0x30, 0x31, 0x29, 0x2A, 0x2B, //
    // Descriptor byte 9.
    0x2C, 0x39, 0x3A, 0x3B, 0x3C, 0x33, 0x34, 0x35, //
    // Descriptor byte 10.
    0x36, 0x37, 0x3E, 0x3F, 0x41, 0x42, 0x44, 0x45, //
    // Descriptor byte 11, bit 7 to 4.
    0x46, 0x47, 0x49, 0x4A,
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream's `preconditionFailure` on a missing DMT id, as a test.
    #[test]
    fn every_established_dmt_id_resolves() {
        for l in LEGACY {
            assert!(l.totals().is_some(), "byte {} bit {}", l.byte, l.bit);
        }
        for id in III_DMT_IDS {
            assert!(tables::dmt_by_id(id).is_some(), "DMT 0x{id:02X}");
        }
        // Five, though upstream's doc comments say "four".
        assert_eq!(LEGACY.iter().filter(|l| l.dmt_id().is_none()).count(), 5);
    }

    #[test]
    fn bits_are_in_descending_order() {
        let order: Vec<(u8, u8)> = LEGACY.iter().map(|l| (l.byte, 7 - l.bit)).collect();
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(order, sorted);
    }

    /// DMT 0x0F (byte 36 bit 4) is the one interlaced established timing.
    #[test]
    fn dmt_0x0f_is_interlaced() {
        let l = LEGACY.iter().find(|l| l.dmt_id() == Some(0x0F)).unwrap();
        assert_eq!(l.totals(), Some((1024, 768, 1264, 817, 44_900, true)));
    }
}
