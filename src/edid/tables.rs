//! VESA DMT and CTA-861 VIC timing tables.
//!
//! Generated from WhatCable `data/edid-timings/vesa-dmt.csv` and
//! `cta-861-vic.csv` at 96c118e2 (MIT; transcribed from VESA DMT 1.13 and
//! CTA-861-H, cross-checked against edid-decode, nothing copied). Do not edit
//! by hand: regenerate the `DMT` and `VIC` rows from those CSVs (one row per
//! CSV line, CSV order) and check them against upstream's
//! `EDIDTimingTables.generated.swift`. The CSVs' `reduced_blanking`,
//! `cvt_code`, `refresh_hz`, `v_freq_hz` and `source_page` columns are not
//! carried: no decoder reads them.
//!
//! Lookups ported from WhatCable
//! (`Sources/WhatCableCore/Display/EDIDTimingTables+Lookup.swift` at
//! 96c118e2), MIT, Copyright (c) 2026 Darryl Morley.

/// One VESA DMT timing (upstream `EDIDTimingTables.DMTTiming`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DmtTiming {
    /// DMT id, 0x01 to 0x58.
    pub(crate) id: u8,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) h_total: u32,
    /// Frame total.
    pub(crate) v_total: u32,
    pub(crate) pixel_clock_khz: u32,
    pub(crate) interlaced: bool,
    /// EDID 2-byte standard timing code, big-endian as printed in the spec.
    pub(crate) std_code: Option<u16>,
}

/// One CTA-861 Video Identification Code timing (upstream
/// `EDIDTimingTables.VICTiming`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))] // read by the CTA parser (plan 07-03)
pub(crate) struct VicTiming {
    pub(crate) vic: u8,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) h_total: u32,
    /// Frame total for interlaced (1125 for VIC 5).
    pub(crate) v_total: u32,
    pub(crate) pixel_clock_khz: u32,
    pub(crate) interlaced: bool,
}

/// Look up a DMT timing by its id.
pub(crate) fn dmt_by_id(id: u8) -> Option<&'static DmtTiming> {
    DMT.iter().find(|t| t.id == id)
}

/// Look up a DMT timing by its EDID 2-byte standard timing code (upstream
/// `dmt(standardCode:)`).
pub(crate) fn dmt_by_std_code(code: u16) -> Option<&'static DmtTiming> {
    DMT.iter().find(|t| t.std_code == Some(code))
}

/// Look up a CTA-861 timing by its VIC.
#[cfg_attr(not(test), allow(dead_code))] // used by the CTA parser (plan 07-03)
pub(crate) fn vic(n: u8) -> Option<&'static VicTiming> {
    VIC.iter().find(|t| t.vic == n)
}

#[rustfmt::skip]
pub(crate) const DMT: &[DmtTiming] = &[
    DmtTiming { id: 0x01, width: 640, height: 350, h_total: 832, v_total: 445, pixel_clock_khz: 31500, interlaced: false, std_code: None },
    DmtTiming { id: 0x02, width: 640, height: 400, h_total: 832, v_total: 445, pixel_clock_khz: 31500, interlaced: false, std_code: Some(0x3119) },
    DmtTiming { id: 0x03, width: 720, height: 400, h_total: 936, v_total: 446, pixel_clock_khz: 35500, interlaced: false, std_code: None },
    DmtTiming { id: 0x04, width: 640, height: 480, h_total: 800, v_total: 525, pixel_clock_khz: 25175, interlaced: false, std_code: Some(0x3140) },
    DmtTiming { id: 0x05, width: 640, height: 480, h_total: 832, v_total: 520, pixel_clock_khz: 31500, interlaced: false, std_code: Some(0x314C) },
    DmtTiming { id: 0x06, width: 640, height: 480, h_total: 840, v_total: 500, pixel_clock_khz: 31500, interlaced: false, std_code: Some(0x314F) },
    DmtTiming { id: 0x07, width: 640, height: 480, h_total: 832, v_total: 509, pixel_clock_khz: 36000, interlaced: false, std_code: Some(0x3159) },
    DmtTiming { id: 0x08, width: 800, height: 600, h_total: 1024, v_total: 625, pixel_clock_khz: 36000, interlaced: false, std_code: None },
    DmtTiming { id: 0x09, width: 800, height: 600, h_total: 1056, v_total: 628, pixel_clock_khz: 40000, interlaced: false, std_code: Some(0x4540) },
    DmtTiming { id: 0x0A, width: 800, height: 600, h_total: 1040, v_total: 666, pixel_clock_khz: 50000, interlaced: false, std_code: Some(0x454C) },
    DmtTiming { id: 0x0B, width: 800, height: 600, h_total: 1056, v_total: 625, pixel_clock_khz: 49500, interlaced: false, std_code: Some(0x454F) },
    DmtTiming { id: 0x0C, width: 800, height: 600, h_total: 1048, v_total: 631, pixel_clock_khz: 56250, interlaced: false, std_code: Some(0x4559) },
    DmtTiming { id: 0x0D, width: 800, height: 600, h_total: 960, v_total: 636, pixel_clock_khz: 73250, interlaced: false, std_code: None },
    DmtTiming { id: 0x0E, width: 848, height: 480, h_total: 1088, v_total: 517, pixel_clock_khz: 33750, interlaced: false, std_code: None },
    DmtTiming { id: 0x0F, width: 1024, height: 768, h_total: 1264, v_total: 817, pixel_clock_khz: 44900, interlaced: true, std_code: None },
    DmtTiming { id: 0x10, width: 1024, height: 768, h_total: 1344, v_total: 806, pixel_clock_khz: 65000, interlaced: false, std_code: Some(0x6140) },
    DmtTiming { id: 0x11, width: 1024, height: 768, h_total: 1328, v_total: 806, pixel_clock_khz: 75000, interlaced: false, std_code: Some(0x614A) },
    DmtTiming { id: 0x12, width: 1024, height: 768, h_total: 1312, v_total: 800, pixel_clock_khz: 78750, interlaced: false, std_code: Some(0x614F) },
    DmtTiming { id: 0x13, width: 1024, height: 768, h_total: 1376, v_total: 808, pixel_clock_khz: 94500, interlaced: false, std_code: Some(0x6159) },
    DmtTiming { id: 0x14, width: 1024, height: 768, h_total: 1184, v_total: 813, pixel_clock_khz: 115500, interlaced: false, std_code: None },
    DmtTiming { id: 0x15, width: 1152, height: 864, h_total: 1600, v_total: 900, pixel_clock_khz: 108000, interlaced: false, std_code: Some(0x714F) },
    DmtTiming { id: 0x16, width: 1280, height: 768, h_total: 1440, v_total: 790, pixel_clock_khz: 68250, interlaced: false, std_code: None },
    DmtTiming { id: 0x17, width: 1280, height: 768, h_total: 1664, v_total: 798, pixel_clock_khz: 79500, interlaced: false, std_code: None },
    DmtTiming { id: 0x18, width: 1280, height: 768, h_total: 1696, v_total: 805, pixel_clock_khz: 102250, interlaced: false, std_code: None },
    DmtTiming { id: 0x19, width: 1280, height: 768, h_total: 1712, v_total: 809, pixel_clock_khz: 117500, interlaced: false, std_code: None },
    DmtTiming { id: 0x1A, width: 1280, height: 768, h_total: 1440, v_total: 813, pixel_clock_khz: 140250, interlaced: false, std_code: None },
    DmtTiming { id: 0x1B, width: 1280, height: 800, h_total: 1440, v_total: 823, pixel_clock_khz: 71000, interlaced: false, std_code: None },
    DmtTiming { id: 0x1C, width: 1280, height: 800, h_total: 1680, v_total: 831, pixel_clock_khz: 83500, interlaced: false, std_code: Some(0x8100) },
    DmtTiming { id: 0x1D, width: 1280, height: 800, h_total: 1696, v_total: 838, pixel_clock_khz: 106500, interlaced: false, std_code: Some(0x810F) },
    DmtTiming { id: 0x1E, width: 1280, height: 800, h_total: 1712, v_total: 843, pixel_clock_khz: 122500, interlaced: false, std_code: Some(0x8119) },
    DmtTiming { id: 0x1F, width: 1280, height: 800, h_total: 1440, v_total: 847, pixel_clock_khz: 146250, interlaced: false, std_code: None },
    DmtTiming { id: 0x20, width: 1280, height: 960, h_total: 1800, v_total: 1000, pixel_clock_khz: 108000, interlaced: false, std_code: Some(0x8140) },
    DmtTiming { id: 0x21, width: 1280, height: 960, h_total: 1728, v_total: 1011, pixel_clock_khz: 148500, interlaced: false, std_code: Some(0x8159) },
    DmtTiming { id: 0x22, width: 1280, height: 960, h_total: 1440, v_total: 1017, pixel_clock_khz: 175500, interlaced: false, std_code: None },
    DmtTiming { id: 0x23, width: 1280, height: 1024, h_total: 1688, v_total: 1066, pixel_clock_khz: 108000, interlaced: false, std_code: Some(0x8180) },
    DmtTiming { id: 0x24, width: 1280, height: 1024, h_total: 1688, v_total: 1066, pixel_clock_khz: 135000, interlaced: false, std_code: Some(0x818F) },
    DmtTiming { id: 0x25, width: 1280, height: 1024, h_total: 1728, v_total: 1072, pixel_clock_khz: 157500, interlaced: false, std_code: Some(0x8199) },
    DmtTiming { id: 0x26, width: 1280, height: 1024, h_total: 1440, v_total: 1084, pixel_clock_khz: 187250, interlaced: false, std_code: None },
    DmtTiming { id: 0x27, width: 1360, height: 768, h_total: 1792, v_total: 795, pixel_clock_khz: 85500, interlaced: false, std_code: None },
    DmtTiming { id: 0x28, width: 1360, height: 768, h_total: 1520, v_total: 813, pixel_clock_khz: 148250, interlaced: false, std_code: None },
    DmtTiming { id: 0x29, width: 1400, height: 1050, h_total: 1560, v_total: 1080, pixel_clock_khz: 101000, interlaced: false, std_code: None },
    DmtTiming { id: 0x2A, width: 1400, height: 1050, h_total: 1864, v_total: 1089, pixel_clock_khz: 121750, interlaced: false, std_code: Some(0x9040) },
    DmtTiming { id: 0x2B, width: 1400, height: 1050, h_total: 1896, v_total: 1099, pixel_clock_khz: 156000, interlaced: false, std_code: Some(0x904F) },
    DmtTiming { id: 0x2C, width: 1400, height: 1050, h_total: 1912, v_total: 1105, pixel_clock_khz: 179500, interlaced: false, std_code: Some(0x9059) },
    DmtTiming { id: 0x2D, width: 1400, height: 1050, h_total: 1560, v_total: 1112, pixel_clock_khz: 208000, interlaced: false, std_code: None },
    DmtTiming { id: 0x2E, width: 1440, height: 900, h_total: 1600, v_total: 926, pixel_clock_khz: 88750, interlaced: false, std_code: None },
    DmtTiming { id: 0x2F, width: 1440, height: 900, h_total: 1904, v_total: 934, pixel_clock_khz: 106500, interlaced: false, std_code: Some(0x9500) },
    DmtTiming { id: 0x30, width: 1440, height: 900, h_total: 1936, v_total: 942, pixel_clock_khz: 136750, interlaced: false, std_code: Some(0x950F) },
    DmtTiming { id: 0x31, width: 1440, height: 900, h_total: 1952, v_total: 948, pixel_clock_khz: 157000, interlaced: false, std_code: Some(0x9519) },
    DmtTiming { id: 0x32, width: 1440, height: 900, h_total: 1600, v_total: 953, pixel_clock_khz: 182750, interlaced: false, std_code: None },
    DmtTiming { id: 0x33, width: 1600, height: 1200, h_total: 2160, v_total: 1250, pixel_clock_khz: 162000, interlaced: false, std_code: Some(0xA940) },
    DmtTiming { id: 0x34, width: 1600, height: 1200, h_total: 2160, v_total: 1250, pixel_clock_khz: 175500, interlaced: false, std_code: Some(0xA945) },
    DmtTiming { id: 0x35, width: 1600, height: 1200, h_total: 2160, v_total: 1250, pixel_clock_khz: 189000, interlaced: false, std_code: Some(0xA94A) },
    DmtTiming { id: 0x36, width: 1600, height: 1200, h_total: 2160, v_total: 1250, pixel_clock_khz: 202500, interlaced: false, std_code: Some(0xA94F) },
    DmtTiming { id: 0x37, width: 1600, height: 1200, h_total: 2160, v_total: 1250, pixel_clock_khz: 229500, interlaced: false, std_code: Some(0xA959) },
    DmtTiming { id: 0x38, width: 1600, height: 1200, h_total: 1760, v_total: 1271, pixel_clock_khz: 268250, interlaced: false, std_code: None },
    DmtTiming { id: 0x39, width: 1680, height: 1050, h_total: 1840, v_total: 1080, pixel_clock_khz: 119000, interlaced: false, std_code: None },
    DmtTiming { id: 0x3A, width: 1680, height: 1050, h_total: 2240, v_total: 1089, pixel_clock_khz: 146250, interlaced: false, std_code: Some(0xB300) },
    DmtTiming { id: 0x3B, width: 1680, height: 1050, h_total: 2272, v_total: 1099, pixel_clock_khz: 187000, interlaced: false, std_code: Some(0xB30F) },
    DmtTiming { id: 0x3C, width: 1680, height: 1050, h_total: 2288, v_total: 1105, pixel_clock_khz: 214750, interlaced: false, std_code: Some(0xB319) },
    DmtTiming { id: 0x3D, width: 1680, height: 1050, h_total: 1840, v_total: 1112, pixel_clock_khz: 245500, interlaced: false, std_code: None },
    DmtTiming { id: 0x3E, width: 1792, height: 1344, h_total: 2448, v_total: 1394, pixel_clock_khz: 204750, interlaced: false, std_code: Some(0xC140) },
    DmtTiming { id: 0x3F, width: 1792, height: 1344, h_total: 2456, v_total: 1417, pixel_clock_khz: 261000, interlaced: false, std_code: Some(0xC14F) },
    DmtTiming { id: 0x40, width: 1792, height: 1344, h_total: 1952, v_total: 1423, pixel_clock_khz: 333250, interlaced: false, std_code: None },
    DmtTiming { id: 0x41, width: 1856, height: 1392, h_total: 2528, v_total: 1439, pixel_clock_khz: 218250, interlaced: false, std_code: Some(0xC940) },
    DmtTiming { id: 0x42, width: 1856, height: 1392, h_total: 2560, v_total: 1500, pixel_clock_khz: 288000, interlaced: false, std_code: Some(0xC94F) },
    DmtTiming { id: 0x43, width: 1856, height: 1392, h_total: 2016, v_total: 1474, pixel_clock_khz: 356500, interlaced: false, std_code: None },
    DmtTiming { id: 0x44, width: 1920, height: 1200, h_total: 2080, v_total: 1235, pixel_clock_khz: 154000, interlaced: false, std_code: None },
    DmtTiming { id: 0x45, width: 1920, height: 1200, h_total: 2592, v_total: 1245, pixel_clock_khz: 193250, interlaced: false, std_code: Some(0xD100) },
    DmtTiming { id: 0x46, width: 1920, height: 1200, h_total: 2608, v_total: 1255, pixel_clock_khz: 245250, interlaced: false, std_code: Some(0xD10F) },
    DmtTiming { id: 0x47, width: 1920, height: 1200, h_total: 2624, v_total: 1262, pixel_clock_khz: 281250, interlaced: false, std_code: Some(0xD119) },
    DmtTiming { id: 0x48, width: 1920, height: 1200, h_total: 2080, v_total: 1271, pixel_clock_khz: 317000, interlaced: false, std_code: None },
    DmtTiming { id: 0x49, width: 1920, height: 1440, h_total: 2600, v_total: 1500, pixel_clock_khz: 234000, interlaced: false, std_code: Some(0xD140) },
    DmtTiming { id: 0x4A, width: 1920, height: 1440, h_total: 2640, v_total: 1500, pixel_clock_khz: 297000, interlaced: false, std_code: Some(0xD14F) },
    DmtTiming { id: 0x4B, width: 1920, height: 1440, h_total: 2080, v_total: 1525, pixel_clock_khz: 380500, interlaced: false, std_code: None },
    DmtTiming { id: 0x4C, width: 2560, height: 1600, h_total: 2720, v_total: 1646, pixel_clock_khz: 268500, interlaced: false, std_code: None },
    DmtTiming { id: 0x4D, width: 2560, height: 1600, h_total: 3504, v_total: 1658, pixel_clock_khz: 348500, interlaced: false, std_code: None },
    DmtTiming { id: 0x4E, width: 2560, height: 1600, h_total: 3536, v_total: 1672, pixel_clock_khz: 443250, interlaced: false, std_code: None },
    DmtTiming { id: 0x4F, width: 2560, height: 1600, h_total: 3536, v_total: 1682, pixel_clock_khz: 505250, interlaced: false, std_code: None },
    DmtTiming { id: 0x50, width: 2560, height: 1600, h_total: 2720, v_total: 1694, pixel_clock_khz: 552750, interlaced: false, std_code: None },
    DmtTiming { id: 0x51, width: 1366, height: 768, h_total: 1792, v_total: 798, pixel_clock_khz: 85500, interlaced: false, std_code: None },
    DmtTiming { id: 0x52, width: 1920, height: 1080, h_total: 2200, v_total: 1125, pixel_clock_khz: 148500, interlaced: false, std_code: Some(0xD1C0) },
    DmtTiming { id: 0x53, width: 1600, height: 900, h_total: 1800, v_total: 1000, pixel_clock_khz: 108000, interlaced: false, std_code: Some(0xA9C0) },
    DmtTiming { id: 0x54, width: 2048, height: 1152, h_total: 2250, v_total: 1200, pixel_clock_khz: 162000, interlaced: false, std_code: Some(0xE1C0) },
    DmtTiming { id: 0x55, width: 1280, height: 720, h_total: 1650, v_total: 750, pixel_clock_khz: 74250, interlaced: false, std_code: Some(0x81C0) },
    DmtTiming { id: 0x56, width: 1366, height: 768, h_total: 1500, v_total: 800, pixel_clock_khz: 72000, interlaced: false, std_code: None },
    DmtTiming { id: 0x57, width: 4096, height: 2160, h_total: 4176, v_total: 2222, pixel_clock_khz: 556744, interlaced: false, std_code: None },
    DmtTiming { id: 0x58, width: 4096, height: 2160, h_total: 4176, v_total: 2222, pixel_clock_khz: 556188, interlaced: false, std_code: None },
];

#[rustfmt::skip]
#[cfg_attr(not(test), allow(dead_code))] // read by the CTA parser (plan 07-03)
pub(crate) const VIC: &[VicTiming] = &[
    VicTiming { vic: 1, width: 640, height: 480, h_total: 800, v_total: 525, pixel_clock_khz: 25175, interlaced: false },
    VicTiming { vic: 2, width: 720, height: 480, h_total: 858, v_total: 525, pixel_clock_khz: 27000, interlaced: false },
    VicTiming { vic: 3, width: 720, height: 480, h_total: 858, v_total: 525, pixel_clock_khz: 27000, interlaced: false },
    VicTiming { vic: 4, width: 1280, height: 720, h_total: 1650, v_total: 750, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 5, width: 1920, height: 1080, h_total: 2200, v_total: 1125, pixel_clock_khz: 74250, interlaced: true },
    VicTiming { vic: 6, width: 1440, height: 480, h_total: 1716, v_total: 525, pixel_clock_khz: 27000, interlaced: true },
    VicTiming { vic: 7, width: 1440, height: 480, h_total: 1716, v_total: 525, pixel_clock_khz: 27000, interlaced: true },
    VicTiming { vic: 8, width: 1440, height: 240, h_total: 1716, v_total: 262, pixel_clock_khz: 27000, interlaced: false },
    VicTiming { vic: 9, width: 1440, height: 240, h_total: 1716, v_total: 262, pixel_clock_khz: 27000, interlaced: false },
    VicTiming { vic: 10, width: 2880, height: 480, h_total: 3432, v_total: 525, pixel_clock_khz: 54000, interlaced: true },
    VicTiming { vic: 11, width: 2880, height: 480, h_total: 3432, v_total: 525, pixel_clock_khz: 54000, interlaced: true },
    VicTiming { vic: 12, width: 2880, height: 240, h_total: 3432, v_total: 262, pixel_clock_khz: 54000, interlaced: false },
    VicTiming { vic: 13, width: 2880, height: 240, h_total: 3432, v_total: 262, pixel_clock_khz: 54000, interlaced: false },
    VicTiming { vic: 14, width: 1440, height: 480, h_total: 1716, v_total: 525, pixel_clock_khz: 54000, interlaced: false },
    VicTiming { vic: 15, width: 1440, height: 480, h_total: 1716, v_total: 525, pixel_clock_khz: 54000, interlaced: false },
    VicTiming { vic: 16, width: 1920, height: 1080, h_total: 2200, v_total: 1125, pixel_clock_khz: 148500, interlaced: false },
    VicTiming { vic: 17, width: 720, height: 576, h_total: 864, v_total: 625, pixel_clock_khz: 27000, interlaced: false },
    VicTiming { vic: 18, width: 720, height: 576, h_total: 864, v_total: 625, pixel_clock_khz: 27000, interlaced: false },
    VicTiming { vic: 19, width: 1280, height: 720, h_total: 1980, v_total: 750, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 20, width: 1920, height: 1080, h_total: 2640, v_total: 1125, pixel_clock_khz: 74250, interlaced: true },
    VicTiming { vic: 21, width: 1440, height: 576, h_total: 1728, v_total: 625, pixel_clock_khz: 27000, interlaced: true },
    VicTiming { vic: 22, width: 1440, height: 576, h_total: 1728, v_total: 625, pixel_clock_khz: 27000, interlaced: true },
    VicTiming { vic: 23, width: 1440, height: 288, h_total: 1728, v_total: 312, pixel_clock_khz: 27000, interlaced: false },
    VicTiming { vic: 24, width: 1440, height: 288, h_total: 1728, v_total: 312, pixel_clock_khz: 27000, interlaced: false },
    VicTiming { vic: 25, width: 2880, height: 576, h_total: 3456, v_total: 625, pixel_clock_khz: 54000, interlaced: true },
    VicTiming { vic: 26, width: 2880, height: 576, h_total: 3456, v_total: 625, pixel_clock_khz: 54000, interlaced: true },
    VicTiming { vic: 27, width: 2880, height: 288, h_total: 3456, v_total: 312, pixel_clock_khz: 54000, interlaced: false },
    VicTiming { vic: 28, width: 2880, height: 288, h_total: 3456, v_total: 312, pixel_clock_khz: 54000, interlaced: false },
    VicTiming { vic: 29, width: 1440, height: 576, h_total: 1728, v_total: 625, pixel_clock_khz: 54000, interlaced: false },
    VicTiming { vic: 30, width: 1440, height: 576, h_total: 1728, v_total: 625, pixel_clock_khz: 54000, interlaced: false },
    VicTiming { vic: 31, width: 1920, height: 1080, h_total: 2640, v_total: 1125, pixel_clock_khz: 148500, interlaced: false },
    VicTiming { vic: 32, width: 1920, height: 1080, h_total: 2750, v_total: 1125, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 33, width: 1920, height: 1080, h_total: 2640, v_total: 1125, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 34, width: 1920, height: 1080, h_total: 2200, v_total: 1125, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 35, width: 2880, height: 480, h_total: 3432, v_total: 525, pixel_clock_khz: 108000, interlaced: false },
    VicTiming { vic: 36, width: 2880, height: 480, h_total: 3432, v_total: 525, pixel_clock_khz: 108000, interlaced: false },
    VicTiming { vic: 37, width: 2880, height: 576, h_total: 3456, v_total: 625, pixel_clock_khz: 108000, interlaced: false },
    VicTiming { vic: 38, width: 2880, height: 576, h_total: 3456, v_total: 625, pixel_clock_khz: 108000, interlaced: false },
    VicTiming { vic: 39, width: 1920, height: 1080, h_total: 2304, v_total: 1250, pixel_clock_khz: 72000, interlaced: true },
    VicTiming { vic: 40, width: 1920, height: 1080, h_total: 2640, v_total: 1125, pixel_clock_khz: 148500, interlaced: true },
    VicTiming { vic: 41, width: 1280, height: 720, h_total: 1980, v_total: 750, pixel_clock_khz: 148500, interlaced: false },
    VicTiming { vic: 42, width: 720, height: 576, h_total: 864, v_total: 625, pixel_clock_khz: 54000, interlaced: false },
    VicTiming { vic: 43, width: 720, height: 576, h_total: 864, v_total: 625, pixel_clock_khz: 54000, interlaced: false },
    VicTiming { vic: 44, width: 1440, height: 576, h_total: 1728, v_total: 625, pixel_clock_khz: 54000, interlaced: true },
    VicTiming { vic: 45, width: 1440, height: 576, h_total: 1728, v_total: 625, pixel_clock_khz: 54000, interlaced: true },
    VicTiming { vic: 46, width: 1920, height: 1080, h_total: 2200, v_total: 1125, pixel_clock_khz: 148500, interlaced: true },
    VicTiming { vic: 47, width: 1280, height: 720, h_total: 1650, v_total: 750, pixel_clock_khz: 148500, interlaced: false },
    VicTiming { vic: 48, width: 720, height: 480, h_total: 858, v_total: 525, pixel_clock_khz: 54000, interlaced: false },
    VicTiming { vic: 49, width: 720, height: 480, h_total: 858, v_total: 525, pixel_clock_khz: 54000, interlaced: false },
    VicTiming { vic: 50, width: 1440, height: 480, h_total: 1716, v_total: 525, pixel_clock_khz: 54000, interlaced: true },
    VicTiming { vic: 51, width: 1440, height: 480, h_total: 1716, v_total: 525, pixel_clock_khz: 54000, interlaced: true },
    VicTiming { vic: 52, width: 720, height: 576, h_total: 864, v_total: 625, pixel_clock_khz: 108000, interlaced: false },
    VicTiming { vic: 53, width: 720, height: 576, h_total: 864, v_total: 625, pixel_clock_khz: 108000, interlaced: false },
    VicTiming { vic: 54, width: 1440, height: 576, h_total: 1728, v_total: 625, pixel_clock_khz: 108000, interlaced: true },
    VicTiming { vic: 55, width: 1440, height: 576, h_total: 1728, v_total: 625, pixel_clock_khz: 108000, interlaced: true },
    VicTiming { vic: 56, width: 720, height: 480, h_total: 858, v_total: 525, pixel_clock_khz: 108000, interlaced: false },
    VicTiming { vic: 57, width: 720, height: 480, h_total: 858, v_total: 525, pixel_clock_khz: 108000, interlaced: false },
    VicTiming { vic: 58, width: 1440, height: 480, h_total: 1716, v_total: 525, pixel_clock_khz: 108000, interlaced: true },
    VicTiming { vic: 59, width: 1440, height: 480, h_total: 1716, v_total: 525, pixel_clock_khz: 108000, interlaced: true },
    VicTiming { vic: 60, width: 1280, height: 720, h_total: 3300, v_total: 750, pixel_clock_khz: 59400, interlaced: false },
    VicTiming { vic: 61, width: 1280, height: 720, h_total: 3960, v_total: 750, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 62, width: 1280, height: 720, h_total: 3300, v_total: 750, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 63, width: 1920, height: 1080, h_total: 2200, v_total: 1125, pixel_clock_khz: 297000, interlaced: false },
    VicTiming { vic: 64, width: 1920, height: 1080, h_total: 2640, v_total: 1125, pixel_clock_khz: 297000, interlaced: false },
    VicTiming { vic: 65, width: 1280, height: 720, h_total: 3300, v_total: 750, pixel_clock_khz: 59400, interlaced: false },
    VicTiming { vic: 66, width: 1280, height: 720, h_total: 3960, v_total: 750, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 67, width: 1280, height: 720, h_total: 3300, v_total: 750, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 68, width: 1280, height: 720, h_total: 1980, v_total: 750, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 69, width: 1280, height: 720, h_total: 1650, v_total: 750, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 70, width: 1280, height: 720, h_total: 1980, v_total: 750, pixel_clock_khz: 148500, interlaced: false },
    VicTiming { vic: 71, width: 1280, height: 720, h_total: 1650, v_total: 750, pixel_clock_khz: 148500, interlaced: false },
    VicTiming { vic: 72, width: 1920, height: 1080, h_total: 2750, v_total: 1125, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 73, width: 1920, height: 1080, h_total: 2640, v_total: 1125, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 74, width: 1920, height: 1080, h_total: 2200, v_total: 1125, pixel_clock_khz: 74250, interlaced: false },
    VicTiming { vic: 75, width: 1920, height: 1080, h_total: 2640, v_total: 1125, pixel_clock_khz: 148500, interlaced: false },
    VicTiming { vic: 76, width: 1920, height: 1080, h_total: 2200, v_total: 1125, pixel_clock_khz: 148500, interlaced: false },
    VicTiming { vic: 77, width: 1920, height: 1080, h_total: 2640, v_total: 1125, pixel_clock_khz: 297000, interlaced: false },
    VicTiming { vic: 78, width: 1920, height: 1080, h_total: 2200, v_total: 1125, pixel_clock_khz: 297000, interlaced: false },
    VicTiming { vic: 79, width: 1680, height: 720, h_total: 3300, v_total: 750, pixel_clock_khz: 59400, interlaced: false },
    VicTiming { vic: 80, width: 1680, height: 720, h_total: 3168, v_total: 750, pixel_clock_khz: 59400, interlaced: false },
    VicTiming { vic: 81, width: 1680, height: 720, h_total: 2640, v_total: 750, pixel_clock_khz: 59400, interlaced: false },
    VicTiming { vic: 82, width: 1680, height: 720, h_total: 2200, v_total: 750, pixel_clock_khz: 82500, interlaced: false },
    VicTiming { vic: 83, width: 1680, height: 720, h_total: 2200, v_total: 750, pixel_clock_khz: 99000, interlaced: false },
    VicTiming { vic: 84, width: 1680, height: 720, h_total: 2000, v_total: 825, pixel_clock_khz: 165000, interlaced: false },
    VicTiming { vic: 85, width: 1680, height: 720, h_total: 2000, v_total: 825, pixel_clock_khz: 198000, interlaced: false },
    VicTiming { vic: 86, width: 2560, height: 1080, h_total: 3750, v_total: 1100, pixel_clock_khz: 99000, interlaced: false },
    VicTiming { vic: 87, width: 2560, height: 1080, h_total: 3200, v_total: 1125, pixel_clock_khz: 90000, interlaced: false },
    VicTiming { vic: 88, width: 2560, height: 1080, h_total: 3520, v_total: 1125, pixel_clock_khz: 118800, interlaced: false },
    VicTiming { vic: 89, width: 2560, height: 1080, h_total: 3300, v_total: 1125, pixel_clock_khz: 185625, interlaced: false },
    VicTiming { vic: 90, width: 2560, height: 1080, h_total: 3000, v_total: 1100, pixel_clock_khz: 198000, interlaced: false },
    VicTiming { vic: 91, width: 2560, height: 1080, h_total: 2970, v_total: 1250, pixel_clock_khz: 371250, interlaced: false },
    VicTiming { vic: 92, width: 2560, height: 1080, h_total: 3300, v_total: 1250, pixel_clock_khz: 495000, interlaced: false },
    VicTiming { vic: 93, width: 3840, height: 2160, h_total: 5500, v_total: 2250, pixel_clock_khz: 297000, interlaced: false },
    VicTiming { vic: 94, width: 3840, height: 2160, h_total: 5280, v_total: 2250, pixel_clock_khz: 297000, interlaced: false },
    VicTiming { vic: 95, width: 3840, height: 2160, h_total: 4400, v_total: 2250, pixel_clock_khz: 297000, interlaced: false },
    VicTiming { vic: 96, width: 3840, height: 2160, h_total: 5280, v_total: 2250, pixel_clock_khz: 594000, interlaced: false },
    VicTiming { vic: 97, width: 3840, height: 2160, h_total: 4400, v_total: 2250, pixel_clock_khz: 594000, interlaced: false },
    VicTiming { vic: 98, width: 4096, height: 2160, h_total: 5500, v_total: 2250, pixel_clock_khz: 297000, interlaced: false },
    VicTiming { vic: 99, width: 4096, height: 2160, h_total: 5280, v_total: 2250, pixel_clock_khz: 297000, interlaced: false },
    VicTiming { vic: 100, width: 4096, height: 2160, h_total: 4400, v_total: 2250, pixel_clock_khz: 297000, interlaced: false },
    VicTiming { vic: 101, width: 4096, height: 2160, h_total: 5280, v_total: 2250, pixel_clock_khz: 594000, interlaced: false },
    VicTiming { vic: 102, width: 4096, height: 2160, h_total: 4400, v_total: 2250, pixel_clock_khz: 594000, interlaced: false },
    VicTiming { vic: 103, width: 3840, height: 2160, h_total: 5500, v_total: 2250, pixel_clock_khz: 297000, interlaced: false },
    VicTiming { vic: 104, width: 3840, height: 2160, h_total: 5280, v_total: 2250, pixel_clock_khz: 297000, interlaced: false },
    VicTiming { vic: 105, width: 3840, height: 2160, h_total: 4400, v_total: 2250, pixel_clock_khz: 297000, interlaced: false },
    VicTiming { vic: 106, width: 3840, height: 2160, h_total: 5280, v_total: 2250, pixel_clock_khz: 594000, interlaced: false },
    VicTiming { vic: 107, width: 3840, height: 2160, h_total: 4400, v_total: 2250, pixel_clock_khz: 594000, interlaced: false },
    VicTiming { vic: 108, width: 1280, height: 720, h_total: 2500, v_total: 750, pixel_clock_khz: 90000, interlaced: false },
    VicTiming { vic: 109, width: 1280, height: 720, h_total: 2500, v_total: 750, pixel_clock_khz: 90000, interlaced: false },
    VicTiming { vic: 110, width: 1680, height: 720, h_total: 2750, v_total: 750, pixel_clock_khz: 99000, interlaced: false },
    VicTiming { vic: 111, width: 1920, height: 1080, h_total: 2750, v_total: 1125, pixel_clock_khz: 148500, interlaced: false },
    VicTiming { vic: 112, width: 1920, height: 1080, h_total: 2750, v_total: 1125, pixel_clock_khz: 148500, interlaced: false },
    VicTiming { vic: 113, width: 2560, height: 1080, h_total: 3750, v_total: 1100, pixel_clock_khz: 198000, interlaced: false },
    VicTiming { vic: 114, width: 3840, height: 2160, h_total: 5500, v_total: 2250, pixel_clock_khz: 594000, interlaced: false },
    VicTiming { vic: 115, width: 4096, height: 2160, h_total: 5500, v_total: 2250, pixel_clock_khz: 594000, interlaced: false },
    VicTiming { vic: 116, width: 3840, height: 2160, h_total: 5500, v_total: 2250, pixel_clock_khz: 594000, interlaced: false },
    VicTiming { vic: 117, width: 3840, height: 2160, h_total: 5280, v_total: 2250, pixel_clock_khz: 1188000, interlaced: false },
    VicTiming { vic: 118, width: 3840, height: 2160, h_total: 4400, v_total: 2250, pixel_clock_khz: 1188000, interlaced: false },
    VicTiming { vic: 119, width: 3840, height: 2160, h_total: 5280, v_total: 2250, pixel_clock_khz: 1188000, interlaced: false },
    VicTiming { vic: 120, width: 3840, height: 2160, h_total: 4400, v_total: 2250, pixel_clock_khz: 1188000, interlaced: false },
    VicTiming { vic: 121, width: 5120, height: 2160, h_total: 7500, v_total: 2200, pixel_clock_khz: 396000, interlaced: false },
    VicTiming { vic: 122, width: 5120, height: 2160, h_total: 7200, v_total: 2200, pixel_clock_khz: 396000, interlaced: false },
    VicTiming { vic: 123, width: 5120, height: 2160, h_total: 6000, v_total: 2200, pixel_clock_khz: 396000, interlaced: false },
    VicTiming { vic: 124, width: 5120, height: 2160, h_total: 6250, v_total: 2475, pixel_clock_khz: 742500, interlaced: false },
    VicTiming { vic: 125, width: 5120, height: 2160, h_total: 6600, v_total: 2250, pixel_clock_khz: 742500, interlaced: false },
    VicTiming { vic: 126, width: 5120, height: 2160, h_total: 5500, v_total: 2250, pixel_clock_khz: 742500, interlaced: false },
    VicTiming { vic: 127, width: 5120, height: 2160, h_total: 6600, v_total: 2250, pixel_clock_khz: 1485000, interlaced: false },
    VicTiming { vic: 193, width: 5120, height: 2160, h_total: 5500, v_total: 2250, pixel_clock_khz: 1485000, interlaced: false },
    VicTiming { vic: 194, width: 7680, height: 4320, h_total: 11000, v_total: 4500, pixel_clock_khz: 1188000, interlaced: false },
    VicTiming { vic: 195, width: 7680, height: 4320, h_total: 10800, v_total: 4400, pixel_clock_khz: 1188000, interlaced: false },
    VicTiming { vic: 196, width: 7680, height: 4320, h_total: 9000, v_total: 4400, pixel_clock_khz: 1188000, interlaced: false },
    VicTiming { vic: 197, width: 7680, height: 4320, h_total: 11000, v_total: 4500, pixel_clock_khz: 2376000, interlaced: false },
    VicTiming { vic: 198, width: 7680, height: 4320, h_total: 10800, v_total: 4400, pixel_clock_khz: 2376000, interlaced: false },
    VicTiming { vic: 199, width: 7680, height: 4320, h_total: 9000, v_total: 4400, pixel_clock_khz: 2376000, interlaced: false },
    VicTiming { vic: 200, width: 7680, height: 4320, h_total: 10560, v_total: 4500, pixel_clock_khz: 4752000, interlaced: false },
    VicTiming { vic: 201, width: 7680, height: 4320, h_total: 8800, v_total: 4500, pixel_clock_khz: 4752000, interlaced: false },
    VicTiming { vic: 202, width: 7680, height: 4320, h_total: 11000, v_total: 4500, pixel_clock_khz: 1188000, interlaced: false },
    VicTiming { vic: 203, width: 7680, height: 4320, h_total: 10800, v_total: 4400, pixel_clock_khz: 1188000, interlaced: false },
    VicTiming { vic: 204, width: 7680, height: 4320, h_total: 9000, v_total: 4400, pixel_clock_khz: 1188000, interlaced: false },
    VicTiming { vic: 205, width: 7680, height: 4320, h_total: 11000, v_total: 4500, pixel_clock_khz: 2376000, interlaced: false },
    VicTiming { vic: 206, width: 7680, height: 4320, h_total: 10800, v_total: 4400, pixel_clock_khz: 2376000, interlaced: false },
    VicTiming { vic: 207, width: 7680, height: 4320, h_total: 9000, v_total: 4400, pixel_clock_khz: 2376000, interlaced: false },
    VicTiming { vic: 208, width: 7680, height: 4320, h_total: 10560, v_total: 4500, pixel_clock_khz: 4752000, interlaced: false },
    VicTiming { vic: 209, width: 7680, height: 4320, h_total: 8800, v_total: 4500, pixel_clock_khz: 4752000, interlaced: false },
    VicTiming { vic: 210, width: 10240, height: 4320, h_total: 12500, v_total: 4950, pixel_clock_khz: 1485000, interlaced: false },
    VicTiming { vic: 211, width: 10240, height: 4320, h_total: 13500, v_total: 4400, pixel_clock_khz: 1485000, interlaced: false },
    VicTiming { vic: 212, width: 10240, height: 4320, h_total: 11000, v_total: 4500, pixel_clock_khz: 1485000, interlaced: false },
    VicTiming { vic: 213, width: 10240, height: 4320, h_total: 12500, v_total: 4950, pixel_clock_khz: 2970000, interlaced: false },
    VicTiming { vic: 214, width: 10240, height: 4320, h_total: 13500, v_total: 4400, pixel_clock_khz: 2970000, interlaced: false },
    VicTiming { vic: 215, width: 10240, height: 4320, h_total: 11000, v_total: 4500, pixel_clock_khz: 2970000, interlaced: false },
    VicTiming { vic: 216, width: 10240, height: 4320, h_total: 13200, v_total: 4500, pixel_clock_khz: 5940000, interlaced: false },
    VicTiming { vic: 217, width: 10240, height: 4320, h_total: 11000, v_total: 4500, pixel_clock_khz: 5940000, interlaced: false },
    VicTiming { vic: 218, width: 4096, height: 2160, h_total: 5280, v_total: 2250, pixel_clock_khz: 1188000, interlaced: false },
    VicTiming { vic: 219, width: 4096, height: 2160, h_total: 4400, v_total: 2250, pixel_clock_khz: 1188000, interlaced: false },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream `EDIDTimingTablesTests.vic219` and `dmt58` (row counts).
    #[test]
    fn row_counts() {
        assert_eq!(DMT.len(), 88);
        assert_eq!(VIC.len(), 154);
    }

    #[test]
    fn ids_are_unique_and_sorted() {
        assert!(DMT.windows(2).all(|w| w[0].id < w[1].id));
        assert!(VIC.windows(2).all(|w| w[0].vic < w[1].vic));
        let mut codes: Vec<u16> = DMT.iter().filter_map(|t| t.std_code).collect();
        let n = codes.len();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), n, "standard codes are unique");
    }

    /// Upstream `EDIDTimingTablesTests.vic97`.
    #[test]
    fn vic_97_is_4k60() {
        let t = vic(97).unwrap();
        assert_eq!((t.width, t.height), (3840, 2160));
        assert_eq!((t.h_total, t.v_total), (4400, 2250));
        assert_eq!(t.pixel_clock_khz, 594_000);
        assert!(!t.interlaced);
    }

    /// Upstream `EDIDTimingTablesTests.vic5` and `vic219`.
    #[test]
    fn vic_5_and_219() {
        let t = vic(5).unwrap();
        assert!(t.interlaced);
        assert_eq!(
            (t.h_total, t.v_total, t.pixel_clock_khz),
            (2200, 1125, 74_250)
        );
        let t = vic(219).unwrap();
        assert_eq!((t.width, t.pixel_clock_khz), (4096, 1_188_000));
        assert!(vic(0).is_none());
        assert!(vic(128).is_none());
        assert!(vic(192).is_none());
    }

    /// Upstream `EDIDTimingTablesTests.dmt10` and `dmt52`.
    #[test]
    fn dmt_lookups() {
        let t = dmt_by_id(0x10).unwrap();
        assert_eq!(
            (t.width, t.height, t.h_total, t.v_total),
            (1024, 768, 1344, 806)
        );
        assert_eq!((t.pixel_clock_khz, t.std_code), (65_000, Some(0x6140)));
        assert_eq!(dmt_by_std_code(0x6140).map(|t| t.id), Some(0x10));
        let t = dmt_by_id(0x52).unwrap();
        assert_eq!(
            (t.h_total, t.v_total, t.pixel_clock_khz),
            (2200, 1125, 148_500)
        );
        assert_eq!(dmt_by_std_code(0xD1C0).map(|t| t.id), Some(0x52));
        let t = dmt_by_id(0x58).unwrap();
        assert_eq!(t.pixel_clock_khz, 556_188);
        assert!(dmt_by_id(0x00).is_none());
        assert!(dmt_by_id(0x59).is_none());
        assert!(dmt_by_std_code(0x0101).is_none());
    }
}
