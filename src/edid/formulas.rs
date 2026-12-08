//! VESA GTF 1.1 and CVT 1.2 / 2.0 timing formulas.
//!
//! Ported from WhatCable (`Sources/WhatCableCore/Display/EDIDTimingFormulas.swift`
//! at 96c118e2), MIT, Copyright (c) 2026 Darryl Morley.
//! Formulas from edid-decode (v4l-utils, `utils/edid-decode/calc-gtf-cvt.cpp`,
//! commit f341ed8e3742118a86619e5f499017db2de30d94), MIT, Copyright
//! 2006-2012 Red Hat, Inc., Copyright 2018-2021 Cisco Systems, Inc. and/or
//! its affiliates; see THIRD_PARTY_NOTICES.md.
//!
//! The port keeps edid-decode's constants, its choice of round / floor /
//! ceil at each step (Swift `rounded()` is [`f64::round`], half away from
//! zero) and its integer-versus-float arithmetic, so the numbers are the
//! numbers `edid-decode --gtf` / `--cvt` print. Only the vertical-refresh
//! input form is ported (`gtf_ip_vert_freq`), without margins.
//!
//! Every float-to-integer step goes through [`exact_int`]: an EDID can steer
//! the formulas to NaN or infinity (a secondary GTF curve with K = 0 and
//! J = 100% gives an infinite horizontal blank), and Rust's `as` would
//! silently saturate where Swift traps. A formula with no finite answer
//! returns `None`, never a substitute.

/// Totals for one computed mode (upstream `EDIDTimingFormulas.Timing`).
/// `v_total` is the frame total: for interlaced modes twice the field total
/// plus one (the half line each field carries).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Timing {
    pub(crate) h_total: i64,
    pub(crate) v_total: i64,
    pub(crate) pixel_clock_khz: i64,
}

/// Which CVT blanking variant to compute (edid-decode's `rb` argument plus
/// its modifiers; upstream `CVTBlanking`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))] // v2 and v3 are used by DisplayID (plan 07-03)
pub(crate) enum CvtBlanking {
    /// Standard blanking (`RB_NONE`).
    Standard,
    /// Reduced blanking v1 (`RB_CVT_V1`).
    ReducedV1,
    /// Reduced blanking v2 (`RB_CVT_V2`); `video_optimised` is edid-decode's
    /// `alt`: the 1000/1001 rate.
    ReducedV2 { video_optimised: bool },
    /// Reduced blanking v3 (`RB_CVT_V3`). `h_blank` is `rb_h_blank` (0 =
    /// not given); `v_blank_min` is `rb_v_blank` in microseconds;
    /// `early_vsync` is `early_vsync_rqd`; `alternate` picks a 160 pixel
    /// horizontal blank.
    ReducedV3 {
        h_blank: i64,
        v_blank_min: i64,
        early_vsync: bool,
        alternate: bool,
    },
}

/// The secondary GTF curve from a 0xFD descriptor (byte 10 = 0x02).
/// `c` and `j` are already halved from their bytes (upstream
/// `GTFSecondaryCurve`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GtfSecondaryCurve {
    pub(crate) c: f64,
    pub(crate) m: f64,
    pub(crate) k: f64,
    pub(crate) j: f64,
    pub(crate) start_frequency_khz: u32,
}

const CELL_GRAN: f64 = 8.0;
const GTF_MIN_PORCH: f64 = 1.0;
const GTF_V_SYNC_RQD: f64 = 3.0;
const GTF_H_SYNC_PERC: f64 = 8.0;
const GTF_MIN_V_SYNC_BP: f64 = 550.0;

/// `Int(d)` without the trap (upstream `exactInt`): `None` when `d` is not
/// finite or its magnitude is 2^53 or more (the last integer an `f64` holds
/// exactly, which also keeps the few additions [`timing`] makes inside
/// `i64`). Truncates toward zero, as Swift's `Int(_:)` does.
pub(crate) fn exact_int(d: f64) -> Option<i64> {
    (d.is_finite() && d.abs() < 9_007_199_254_740_992.0).then_some(d as i64)
}

/// Refresh inputs every formula accepts. Not in upstream: a non-finite or
/// non-positive rate has no timing, and refusing it up front keeps garbage
/// (an infinite rate gives a negative clock) out of the result.
fn valid_refresh(refresh_hz: f64) -> bool {
    refresh_hz.is_finite() && refresh_hz > 0.0
}

/// GTF timing for the given active size and frame rate (upstream `gtf`).
///
/// With `secondary`, the default curve is computed first; if its horizontal
/// frequency is at or above the curve's start frequency the mode is
/// recomputed with the secondary parameters (VESA GTF 1.1 section 4.3, and
/// edid-decode's `--gtf ...,secondary`).
pub(crate) fn gtf(
    width: u32,
    height: u32,
    refresh_hz: f64,
    interlaced: bool,
    secondary: Option<&GtfSecondaryCurve>,
) -> Option<Timing> {
    if !valid_refresh(refresh_hz) {
        return None;
    }
    let primary = calc_gtf_mode(
        width, height, refresh_hz, interlaced, 40.0, 600.0, 128.0, 20.0,
    )?;
    let Some(curve) = secondary else {
        return Some(primary);
    };
    let hor_freq_khz = primary.pixel_clock_khz as f64 / primary.h_total as f64;
    if hor_freq_khz < f64::from(curve.start_frequency_khz) {
        return Some(primary);
    }
    calc_gtf_mode(
        width, height, refresh_hz, interlaced, curve.c, curve.m, curve.k, curve.j,
    )
}

/// edid-decode `calc_gtf_mode` for `ip_parm == gtf_ip_vert_freq`,
/// `margins_rqd == false` (upstream `calcGTFMode`).
#[allow(clippy::too_many_arguments)]
fn calc_gtf_mode(
    h_pixels: u32,
    v_lines: u32,
    ip_freq_rqd: f64,
    int_rqd: bool,
    c: f64,
    m: f64,
    k: f64,
    j: f64,
) -> Option<Timing> {
    // C' and M' are part of the Blanking Duty Cycle computation.
    let c_prime = ((c - j) * k / 256.0) + j;
    let m_prime = k / 256.0 * m;

    let h_pixels_rnd = (f64::from(h_pixels) / CELL_GRAN).round() * CELL_GRAN;
    let v_lines_rnd = if int_rqd {
        (f64::from(v_lines) / 2.0).round()
    } else {
        f64::from(v_lines)
    };
    let hor_margin = 0.0;
    let vert_margin = 0.0;
    let interlace = if int_rqd { 0.5 } else { 0.0 };
    let total_active_pixels = h_pixels_rnd + hor_margin * 2.0;

    // Vertical field rate.
    let v_field_rate_rqd = if int_rqd {
        ip_freq_rqd * 2.0
    } else {
        ip_freq_rqd
    };
    let h_period_est = ((1.0 / v_field_rate_rqd) - GTF_MIN_V_SYNC_BP / 1_000_000.0)
        / (v_lines_rnd + vert_margin * 2.0 + GTF_MIN_PORCH + interlace)
        * 1_000_000.0;
    let v_sync_bp = (GTF_MIN_V_SYNC_BP / h_period_est).round();
    let total_v_lines = v_lines_rnd + vert_margin * 2.0 + v_sync_bp + interlace + GTF_MIN_PORCH;
    let v_field_rate_est = 1.0 / h_period_est / total_v_lines * 1_000_000.0;
    let h_period = h_period_est / (v_field_rate_rqd / v_field_rate_est);
    let ideal_duty_cycle = c_prime - (m_prime * h_period / 1000.0);
    let h_blank_pixels =
        (total_active_pixels * ideal_duty_cycle / (100.0 - ideal_duty_cycle) / (2.0 * CELL_GRAN))
            .round()
            * 2.0
            * CELL_GRAN;
    let total_pixels = total_active_pixels + h_blank_pixels;
    let pixel_freq = total_pixels / h_period;

    let v_back_porch = v_sync_bp - GTF_V_SYNC_RQD;

    // `> 0.0` is false for NaN, as Swift's `>` is.
    if !(h_blank_pixels > 0.0 && total_pixels > 0.0 && h_period > 0.0) {
        return None;
    }
    let vbp = exact_int(v_back_porch)?;
    let pixclk_khz = exact_int((1000.0 * pixel_freq).round())?;
    let hsync =
        exact_int((GTF_H_SYNC_PERC / 100.0 * total_pixels / CELL_GRAN).round() * CELL_GRAN)?;
    let half_blank = exact_int(h_blank_pixels / 2.0)?;
    let hact = exact_int(h_pixels_rnd)?;
    let vact_field = exact_int(v_lines_rnd)?;
    let vsync = GTF_V_SYNC_RQD as i64;
    let vfp = GTF_MIN_PORCH as i64;
    let hfp = half_blank - hsync;
    let hbp = hfp + hsync;

    Some(timing(
        hact, vact_field, int_rqd, hfp, hsync, hbp, 0, vfp, vsync, vbp, 0, pixclk_khz,
    ))
}

const CVT_MIN_V_SYNC_BP: f64 = 550.0;
const CVT_MIN_V_PORCH: f64 = 3.0;
/// Minimum vertical back porch for CVT and CVT RBv1.
const CVT_MIN_VB_PORCH: f64 = 7.0;
/// Fixed vertical back porch for CVT RBv2 and RBv3.
const CVT_FIXED_VB_PORCH: f64 = 6.0;
const CVT_C_PRIME: f64 = 30.0;
const CVT_M_PRIME: f64 = 300.0;
const CVT_RB_MIN_V_BLANK: f64 = 460.0;
const CVT_RB_ALT_MIN_V_BLANK: f64 = 300.0;

/// edid-decode's `rb` levels, ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rb {
    None,
    CvtV1,
    CvtV2,
    CvtV3,
}

/// CVT timing for the given active size, frame rate and blanking variant
/// (upstream `cvt`).
pub(crate) fn cvt(
    width: u32,
    height: u32,
    refresh_hz: f64,
    blanking: CvtBlanking,
    interlaced: bool,
) -> Option<Timing> {
    if !valid_refresh(refresh_hz) {
        return None;
    }
    let (rb, alt, rb_h_blank, rb_v_blank, early_vsync) = match blanking {
        CvtBlanking::Standard => (Rb::None, false, 0, 460, false),
        CvtBlanking::ReducedV1 => (Rb::CvtV1, false, 0, 460, false),
        CvtBlanking::ReducedV2 { video_optimised } => (Rb::CvtV2, video_optimised, 0, 460, false),
        CvtBlanking::ReducedV3 {
            h_blank,
            v_blank_min,
            early_vsync,
            alternate,
        } => (Rb::CvtV3, alternate, h_blank, v_blank_min, early_vsync),
    };
    calc_cvt_mode(
        width,
        height,
        refresh_hz,
        rb,
        interlaced,
        alt,
        rb_h_blank,
        rb_v_blank,
        early_vsync,
    )
}

/// edid-decode `calc_cvt_mode` with `margins_rqd == false` (upstream
/// `calcCVTMode`). For RBv2 `alt` means video-optimised (59.94 instead of
/// 60 Hz); for RBv3 it means a 160 pixel horizontal blank instead of 80.
#[allow(clippy::too_many_arguments)]
fn calc_cvt_mode(
    h_pixels: u32,
    v_lines: u32,
    ip_freq_rqd: f64,
    rb: Rb,
    int_rqd: bool,
    alt: bool,
    rb_h_blank: i64,
    rb_v_blank_in: i64,
    early_vsync_rqd: bool,
) -> Option<Timing> {
    let hact = i64::from(h_pixels);
    let vact = i64::from(v_lines);

    let mut rb_v_blank = rb_v_blank_in;
    if rb == Rb::CvtV3 {
        let v = rb_v_blank as f64;
        if v < CVT_RB_ALT_MIN_V_BLANK {
            rb_v_blank = CVT_RB_ALT_MIN_V_BLANK as i64;
        } else if v > CVT_RB_ALT_MIN_V_BLANK + 140.0 && v < CVT_RB_MIN_V_BLANK {
            rb_v_blank = CVT_RB_MIN_V_BLANK as i64;
        } else if v > CVT_RB_MIN_V_BLANK + 460.0 {
            rb_v_blank = (CVT_RB_MIN_V_BLANK + 460.0) as i64;
        }
    }

    let cell_gran = if rb == Rb::CvtV2 { 1.0 } else { CELL_GRAN };
    let h_pixels_rnd = (f64::from(h_pixels) / cell_gran).floor() * cell_gran;
    let v_lines_rnd = if int_rqd {
        (f64::from(v_lines) / 2.0).floor()
    } else {
        f64::from(v_lines)
    };
    let hor_margin = 0.0;
    let vert_margin = 0.0;
    let interlace = if int_rqd { 0.5 } else { 0.0 };
    let total_active_pixels = h_pixels_rnd + hor_margin * 2.0;
    let v_field_rate_rqd = if int_rqd {
        ip_freq_rqd * 2.0
    } else {
        ip_freq_rqd
    };
    let clock_step = if rb >= Rb::CvtV2 { 0.001 } else { 0.25 };
    let mut h_blank = if rb == Rb::CvtV1 || (rb == Rb::CvtV3 && alt) {
        160.0
    } else {
        80.0
    };
    let rb_v_f_porch = if rb == Rb::CvtV1 { 3.0 } else { 1.0 };
    let refresh_multiplier = if rb == Rb::CvtV2 && alt {
        1000.0 / 1001.0
    } else {
        1.0
    };
    let rb_min_v_blank = if rb == Rb::CvtV3 {
        rb_v_blank as f64
    } else {
        CVT_RB_MIN_V_BLANK
    };
    let mut h_sync = 32.0;

    if rb == Rb::CvtV3 && rb_h_blank != 0 {
        // edid-decode: below 80 -> 80, above 200 -> 200.
        h_blank = ((rb_h_blank & !7) as f64).clamp(80.0, 200.0);
    }

    // VSync width from the aspect ratio (integer division, as in C). 5:4
    // (lines a multiple of 4) and 15:9 are two branches upstream, both 7.
    let mut v_sync = if vact * 4 / 3 == hact {
        4.0
    } else if vact * 16 / 9 == hact {
        5.0
    } else if vact * 16 / 10 == hact {
        6.0
    } else if (vact % 4 == 0 && vact * 5 / 4 == hact) || vact * 15 / 9 == hact {
        7.0
    } else {
        // Custom.
        10.0
    };

    if rb >= Rb::CvtV2 {
        v_sync = 8.0;
    }

    let v_sync_bp: f64;
    let v_blank: f64;
    let pixel_freq: f64;

    if rb == Rb::None {
        let h_period_est = ((1.0 / v_field_rate_rqd) - CVT_MIN_V_SYNC_BP / 1_000_000.0)
            / (v_lines_rnd + vert_margin * 2.0 + CVT_MIN_V_PORCH + interlace)
            * 1_000_000.0;
        let mut bp = (CVT_MIN_V_SYNC_BP / h_period_est).floor() + 1.0;
        if bp < v_sync + CVT_MIN_VB_PORCH {
            bp = v_sync + CVT_MIN_VB_PORCH;
        }
        v_sync_bp = bp;
        v_blank = v_sync_bp + CVT_MIN_V_PORCH;
        let mut ideal_duty_cycle = CVT_C_PRIME - (CVT_M_PRIME * h_period_est / 1000.0);
        if ideal_duty_cycle < 20.0 {
            ideal_duty_cycle = 20.0;
        }
        h_blank = (total_active_pixels * ideal_duty_cycle
            / (100.0 - ideal_duty_cycle)
            / (2.0 * CELL_GRAN))
            .floor()
            * 2.0
            * CELL_GRAN;
        let total_pixels = total_active_pixels + h_blank;
        h_sync = (total_pixels * 0.08 / CELL_GRAN).floor() * CELL_GRAN;
        pixel_freq = ((total_pixels / h_period_est) / clock_step).floor() * clock_step;
    } else {
        let h_period_est =
            ((1_000_000.0 / v_field_rate_rqd) - rb_min_v_blank) / (v_lines_rnd + vert_margin * 2.0);
        let vbi_lines = (rb_min_v_blank / h_period_est).floor() + 1.0;
        let mut rb_vb_porch = if rb == Rb::CvtV1 {
            CVT_MIN_VB_PORCH
        } else {
            CVT_FIXED_VB_PORCH
        };
        let rb_min_vbi = rb_v_f_porch + v_sync + rb_vb_porch;
        v_blank = if vbi_lines < rb_min_vbi {
            rb_min_vbi
        } else {
            vbi_lines
        };
        let total_v_lines = v_blank + v_lines_rnd + vert_margin * 2.0 + interlace;
        if rb == Rb::CvtV3 && early_vsync_rqd {
            rb_vb_porch = (vbi_lines / 2.0).floor();
            if v_blank - rb_vb_porch - v_sync < rb_v_f_porch {
                rb_vb_porch = v_blank - v_sync - rb_v_f_porch;
            }
        }
        v_sync_bp = if rb == Rb::CvtV1 {
            v_blank - rb_v_f_porch
        } else {
            v_sync + rb_vb_porch
        };
        let total_pixels = h_blank + total_active_pixels;
        let freq = v_field_rate_rqd * total_v_lines * total_pixels * refresh_multiplier;
        pixel_freq = if rb == Rb::CvtV3 {
            ((freq / 1_000_000.0) / clock_step).ceil() * clock_step
        } else {
            ((freq / 1_000_000.0) / clock_step).floor() * clock_step
        };
    }

    if !(h_blank > 0.0 && h_blank + total_active_pixels > 0.0) {
        return None;
    }
    let vbp = exact_int(v_sync_bp - v_sync)?;
    let vsync = exact_int(v_sync)?;
    let v_blank_lines = exact_int(v_blank)?;
    let pixclk_khz = exact_int((1000.0 * pixel_freq).round())?;
    let hsync = exact_int(h_sync)?;
    let h_blank_pixels = exact_int(h_blank)?;
    let half_blank = exact_int(h_blank / 2.0)?;
    let vact_field = exact_int(v_lines_rnd)?;
    let vfp = v_blank_lines - vbp - vsync;
    let hfp = if rb >= Rb::CvtV2 {
        8
    } else {
        half_blank - hsync
    };
    let hbp = h_blank_pixels - hfp - hsync;

    Some(timing(
        hact, vact_field, int_rqd, hfp, hsync, hbp, 0, vfp, vsync, vbp, 0, pixclk_khz,
    ))
}

/// Folds edid-decode's per-field porches into totals (upstream `timing`):
/// `h_total = hact + hfp + hsync + hbp + 2 * hborder`; progressive
/// `v_total = vact + vblank`; interlaced `v_total = 2 * (vact_field +
/// vblank) + 1`. Every input is bounded by [`exact_int`] (or is a `u32`),
/// so the sums stay inside `i64`.
#[allow(clippy::too_many_arguments)]
fn timing(
    hact: i64,
    vact_field: i64,
    interlaced: bool,
    hfp: i64,
    hsync: i64,
    hbp: i64,
    hborder: i64,
    vfp: i64,
    vsync: i64,
    vbp: i64,
    vborder: i64,
    pixclk_khz: i64,
) -> Timing {
    let h_total = hact + hfp + hsync + hbp + 2 * hborder;
    let v_blank = vfp + vsync + vbp + 2 * vborder;
    let v_total = if interlaced {
        2 * (vact_field + v_blank) + 1
    } else {
        vact_field + v_blank
    };
    Timing {
        h_total,
        v_total,
        pixel_clock_khz: pixclk_khz,
    }
}

#[cfg(test)]
mod tests {
    //! Vectors from upstream `EDIDTimingFormulasTests.swift` (MIT); each was
    //! produced by edid-decode at f341ed8e (the command is in the comment).
    use super::*;

    fn check(t: Option<Timing>, pixel_clock_khz: i64, h_total: i64, v_total: i64) {
        assert_eq!(
            t,
            Some(Timing {
                h_total,
                v_total,
                pixel_clock_khz
            })
        );
    }

    const fn v3(h_blank: i64, v_blank_min: i64, early_vsync: bool, alternate: bool) -> CvtBlanking {
        CvtBlanking::ReducedV3 {
            h_blank,
            v_blank_min,
            early_vsync,
            alternate,
        }
    }

    /// `edid-decode --cvt w=2560,h=1440,fps=60` (upstream `cvtStandard`).
    #[test]
    fn cvt_standard() {
        check(
            cvt(2560, 1440, 60.0, CvtBlanking::Standard, false),
            312_250,
            3488,
            1493,
        );
    }

    /// `--cvt w=2560,h=1440,fps=60,rb=1` (upstream `cvtRB1`).
    #[test]
    fn cvt_rb1() {
        check(
            cvt(2560, 1440, 60.0, CvtBlanking::ReducedV1, false),
            241_500,
            2720,
            1481,
        );
    }

    /// `--cvt w=2560,h=1440,fps=60,rb=2` (upstream `cvtRB2`).
    #[test]
    fn cvt_rb2() {
        let b = CvtBlanking::ReducedV2 {
            video_optimised: false,
        };
        check(cvt(2560, 1440, 60.0, b, false), 234_590, 2640, 1481);
    }

    /// `--cvt w=3840,h=2160,fps=120,rb=3` (upstream `cvtRB3`).
    #[test]
    fn cvt_rb3() {
        check(
            cvt(3840, 2160, 120.0, v3(80, 460, false, false), false),
            1_075_805,
            3920,
            2287,
        );
    }

    /// `--gtf w=1280,h=1024,fps=85` (upstream `gtf`).
    #[test]
    fn gtf_1280x1024_85() {
        check(gtf(1280, 1024, 85.0, false, None), 159_358, 1744, 1075);
    }

    /// `--gtf w=1600,h=1200,fps=60` (upstream `gtf2`).
    #[test]
    fn gtf_1600x1200_60() {
        check(gtf(1600, 1200, 60.0, false, None), 160_963, 2160, 1242);
    }

    const VESA_13_CURVE: GtfSecondaryCurve = GtfSecondaryCurve {
        c: 40.0,
        m: 3600.0,
        k: 128.0,
        j: 35.0,
        start_frequency_khz: 80,
    };

    /// `--gtf w=1800,h=1440,fps=75,secondary vesa-edid-1.3.test` (upstream
    /// `gtfSecondaryAboveStart`).
    #[test]
    fn gtf_secondary_above_start() {
        check(
            gtf(1800, 1440, 75.0, false, Some(&VESA_13_CURVE)),
            258_817,
            2296,
            1503,
        );
    }

    /// `--gtf w=1152,h=864,fps=85,secondary` (upstream
    /// `gtfSecondaryBelowStart`).
    #[test]
    fn gtf_secondary_below_start() {
        check(
            gtf(1152, 864, 85.0, false, Some(&VESA_13_CURVE)),
            119_651,
            1552,
            907,
        );
    }

    /// `--gtf w=1920,h=1080,fps=60,interlaced`: frame rate 30 in (upstream
    /// `gtfInterlaced`).
    #[test]
    fn gtf_interlaced() {
        check(gtf(1920, 1080, 30.0, true, None), 81_642, 2432, 1119);
    }

    /// `--cvt w=1920,h=1080,fps=60,interlaced=1` (upstream `cvtInterlaced`).
    #[test]
    fn cvt_interlaced() {
        check(
            cvt(1920, 1080, 30.0, CvtBlanking::Standard, true),
            82_000,
            2432,
            1125,
        );
    }

    /// `--cvt w=1920,h=1080,fps=60,rb=2,alt=1` (upstream
    /// `cvtRB2VideoOptimised`).
    #[test]
    fn cvt_rb2_video_optimised() {
        let b = CvtBlanking::ReducedV2 {
            video_optimised: true,
        };
        check(cvt(1920, 1080, 60.0, b, false), 133_186, 2000, 1111);
    }

    /// `--cvt w=3840,h=2160,fps=60,rb=3,alt=1` (upstream `cvtRB3Alternate`).
    #[test]
    fn cvt_rb3_alternate() {
        check(
            cvt(3840, 2160, 60.0, v3(0, 460, false, true), false),
            533_280,
            4000,
            2222,
        );
    }

    /// `--cvt w=3840,h=2160,fps=60,rb=3,hblank=120` (upstream `cvtRB3HBlank`).
    #[test]
    fn cvt_rb3_hblank() {
        check(
            cvt(3840, 2160, 60.0, v3(120, 460, false, false), false),
            527_948,
            3960,
            2222,
        );
    }

    /// `--cvt w=3840,h=2160,fps=144,rb=3,early-vsync` (upstream
    /// `cvtRB3EarlyVSync`).
    #[test]
    fn cvt_rb3_early_vsync() {
        check(
            cvt(3840, 2160, 144.0, v3(0, 460, true, false), false),
            1_306_207,
            3920,
            2314,
        );
    }

    /// `--cvt w=3840,h=2160,fps=60,rb=3,vblank=600` (upstream `cvtRB3VBlank`).
    #[test]
    fn cvt_rb3_vblank() {
        check(
            cvt(3840, 2160, 60.0, v3(0, 600, false, false), false),
            527_084,
            3920,
            2241,
        );
    }

    /// `--cvt w=1366,h=768,fps=60` (upstream `cvtStandard1366`).
    #[test]
    fn cvt_standard_1366() {
        check(
            cvt(1366, 768, 60.0, CvtBlanking::Standard, false),
            84_750,
            1782,
            798,
        );
    }

    /// `--cvt w=1366,h=768,fps=60,rb=2` (upstream `cvtRB21366`).
    #[test]
    fn cvt_rb2_1366() {
        let b = CvtBlanking::ReducedV2 {
            video_optimised: false,
        };
        check(cvt(1366, 768, 60.0, b, false), 68_540, 1446, 790);
    }

    /// `--gtf w=1366,h=768,fps=60` rounds the width to 1368 (upstream
    /// `gtf1366`).
    #[test]
    fn gtf_1366() {
        check(gtf(1366, 768, 60.0, false, None), 85_860, 1800, 795);
    }

    /// `--cvt w=1280,h=1024,fps=75,rb=1` (upstream `cvtRB1FiveFour`).
    #[test]
    fn cvt_rb1_five_four() {
        check(
            cvt(1280, 1024, 75.0, CvtBlanking::ReducedV1, false),
            114_500,
            1440,
            1061,
        );
    }

    #[test]
    fn exact_int_guards() {
        assert_eq!(exact_int(f64::NAN), None);
        assert_eq!(exact_int(f64::INFINITY), None);
        assert_eq!(exact_int(f64::NEG_INFINITY), None);
        assert_eq!(exact_int(1e300), None);
        assert_eq!(exact_int(-1e19), None);
        assert_eq!(exact_int(9_007_199_254_740_992.0), None);
        assert_eq!(
            exact_int(9_007_199_254_740_991.0),
            Some(9_007_199_254_740_991)
        );
        assert_eq!(exact_int(-2.7), Some(-2));
        assert_eq!(exact_int(2.7), Some(2));
        assert_eq!(exact_int(0.0), Some(0));
    }

    /// Non-finite or non-positive inputs give `None`, never a panic.
    #[test]
    fn degenerate_inputs_give_none() {
        let blankings = [
            CvtBlanking::Standard,
            CvtBlanking::ReducedV1,
            CvtBlanking::ReducedV2 {
                video_optimised: true,
            },
            v3(0, 460, true, true),
        ];
        for r in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -60.0] {
            for interlaced in [false, true] {
                assert_eq!(gtf(1920, 1080, r, interlaced, None), None, "gtf {r}");
                assert_eq!(gtf(1920, 1080, r, interlaced, Some(&VESA_13_CURVE)), None);
                for b in blankings {
                    assert_eq!(cvt(1920, 1080, r, b, interlaced), None, "cvt {r} {b:?}");
                }
            }
        }
        // A secondary curve with K = 0 and J = 100% has an infinite blank
        // (upstream `edidInfoDegenerateSecondaryGTFCurveDoesNotTrap`).
        let degenerate = GtfSecondaryCurve {
            c: 40.0,
            m: 600.0,
            k: 0.0,
            j: 100.0,
            start_frequency_khz: 0,
        };
        assert_eq!(gtf(1800, 1440, 75.0, false, Some(&degenerate)), None);
    }

    /// Extreme sizes and rates never panic (arithmetic stays in i64 / f64).
    #[test]
    fn extreme_inputs_do_not_panic() {
        let blankings = [
            CvtBlanking::Standard,
            CvtBlanking::ReducedV1,
            CvtBlanking::ReducedV2 {
                video_optimised: false,
            },
            v3(i64::MAX, i64::MIN, true, false),
            v3(i64::MIN, i64::MAX, false, true),
        ];
        for (w, h) in [
            (0, 0),
            (1, 1),
            (u32::MAX, u32::MAX),
            (0, u32::MAX),
            (u32::MAX, 0),
        ] {
            for r in [f64::MIN_POSITIVE, 1e-300, 1.0, 60.0, 1e300, f64::MAX] {
                for interlaced in [false, true] {
                    let _ = gtf(w, h, r, interlaced, None);
                    let _ = gtf(w, h, r, interlaced, Some(&VESA_13_CURVE));
                    for b in blankings {
                        let _ = cvt(w, h, r, b, interlaced);
                    }
                }
            }
        }
    }
}
