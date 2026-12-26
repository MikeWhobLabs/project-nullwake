//! Deterministic coarse-to-fine translation registration via normalized cross-correlation (NCC).
//!
//! Shift convention: `aligned(x, y) = moving(x + dx, y + dy)` aligns to `reference(x, y)`.

use serde::{Deserialize, Serialize};

use crate::error::{Result, VisionError};
use crate::raster::{GrayImageU16, Rect};

/// Configuration for coarse-to-fine translation estimation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegistrationConfig {
    pub max_shift_px: u32,
    pub coarse_factor: u32,
    pub refine_radius_px: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roi: Option<Rect>,
}

impl Default for RegistrationConfig {
    fn default() -> Self {
        Self {
            max_shift_px: 24,
            coarse_factor: 4,
            refine_radius_px: 4,
            roi: None,
        }
    }
}

/// Estimated sub-pixel translation and quality diagnostics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegistrationResult {
    pub dx: f64,
    pub dy: f64,
    pub int_dx: i32,
    pub int_dy: i32,
    pub ncc_before: f64,
    pub ncc_after: f64,
    pub hit_search_boundary: bool,
    pub roi_used: Rect,
}

fn choose_roi(width: u32, height: u32, cfg: &RegistrationConfig) -> Result<Rect> {
    if let Some(r) = cfg.roi {
        r.validate_within(width, height)?;
        return Ok(r);
    }
    let m = cfg.max_shift_px;
    let avail_w = width
        .checked_sub(2 * m)
        .filter(|&v| v >= 16)
        .unwrap_or(width);
    let avail_h = height
        .checked_sub(2 * m)
        .filter(|&v| v >= 16)
        .unwrap_or(height);
    let rw = (width / 2).min(2048).min(avail_w).max(1);
    let rh = (height / 2).min(2048).min(avail_h).max(1);
    let rx = (width - rw) / 2;
    let ry = (height - rh) / 2;
    Ok(Rect {
        x: rx,
        y: ry,
        width: rw,
        height: rh,
    })
}

/// Compute NCC between `reference(roi)` and `moving(roi + (dx, dy))` over overlapping in-bounds pixels.
pub fn compute_ncc_shift(
    reference: &GrayImageU16,
    moving: &GrayImageU16,
    roi: Rect,
    dx: i32,
    dy: i32,
) -> f64 {
    let w = reference.width as i32;
    let h = reference.height as i32;
    let x0 = (roi.x as i32).max(-dx).max(0);
    let y0 = (roi.y as i32).max(-dy).max(0);
    let x1 = ((roi.x + roi.width) as i32).min(w - dx).min(w);
    let y1 = ((roi.y + roi.height) as i32).min(h - dy).min(h);
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }

    let rw = reference.width as usize;
    let mw = moving.width as usize;
    let mut sum_r = 0.0f64;
    let mut sum_m = 0.0f64;
    let mut sum_rr = 0.0f64;
    let mut sum_mm = 0.0f64;
    let mut sum_rm = 0.0f64;
    let mut count = 0u64;

    for y in y0..y1 {
        let r_row = (y as usize) * rw;
        let m_row = ((y + dy) as usize) * mw;
        for x in x0..x1 {
            let rv = reference.pixels[r_row + (x as usize)] as f64;
            let mv = moving.pixels[m_row + ((x + dx) as usize)] as f64;
            sum_r += rv;
            sum_m += mv;
            sum_rr += rv * rv;
            sum_mm += mv * mv;
            sum_rm += rv * mv;
            count += 1;
        }
    }
    if count < 4 {
        return 0.0;
    }
    let n = count as f64;
    let num = sum_rm - (sum_r * sum_m) / n;
    let vr = (sum_rr - (sum_r * sum_r) / n).max(0.0);
    let vm = (sum_mm - (sum_m * sum_m) / n).max(0.0);
    let den = (vr * vm).sqrt();
    if den < 1e-12 {
        return 0.0;
    }
    (num / den).clamp(-1.0, 1.0)
}

/// 1D parabolic sub-pixel peak offset from equally spaced samples `(f(-1), f(0), f(+1))`.
fn parabolic_offset(fm: f64, f0: f64, fp: f64) -> f64 {
    let denom = 2.0 * (fm - 2.0 * f0 + fp);
    if denom.abs() < 1e-12 {
        return 0.0;
    }
    ((fm - fp) / denom).clamp(-0.5, 0.5)
}

/// Estimate sub-pixel translation mapping `moving(x + dx, y + dy)` onto `reference(x, y)`.
pub fn estimate_translation(
    reference: &GrayImageU16,
    moving: &GrayImageU16,
    cfg: &RegistrationConfig,
) -> Result<RegistrationResult> {
    if reference.width != moving.width || reference.height != moving.height {
        return Err(VisionError::DimensionMismatch(format!(
            "cannot register {}x{} against {}x{}",
            moving.width, moving.height, reference.width, reference.height
        )));
    }
    let roi = choose_roi(reference.width, reference.height, cfg)?;
    let ncc_before = compute_ncc_shift(reference, moving, roi, 0, 0);

    let max_s = cfg.max_shift_px as i32;
    let factor = cfg.coarse_factor.max(1);
    let (init_dx, init_dy) = if factor > 1
        && roi.width / factor >= 32
        && roi.height / factor >= 32
        && max_s >= factor as i32
    {
        // Expand coarse crop slightly to accommodate shift cleanly inside downsampled coordinates.
        let pad = (cfg.max_shift_px).min(roi.x).min(roi.y);
        let pad_x1 = (cfg.max_shift_px).min(reference.width - (roi.x + roi.width));
        let pad_y1 = (cfg.max_shift_px).min(reference.height - (roi.y + roi.height));
        let p = pad.min(pad_x1).min(pad_y1);
        let ext = Rect {
            x: roi.x - p,
            y: roi.y - p,
            width: roi.width + 2 * p,
            height: roi.height + 2 * p,
        };
        let ref_c = reference.crop(ext)?.downsample_box(factor)?;
        let mov_c = moving.crop(ext)?.downsample_box(factor)?;
        let c_max = ((cfg.max_shift_px + factor - 1) / factor) as i32;
        let cp = (p / factor)
            .min(ref_c.width.saturating_sub(8) / 2)
            .min(ref_c.height.saturating_sub(8) / 2);
        let c_roi = Rect {
            x: cp,
            y: cp,
            width: ref_c.width.saturating_sub(2 * cp).max(8),
            height: ref_c.height.saturating_sub(2 * cp).max(8),
        };

        let mut best_score = f64::NEG_INFINITY;
        let mut best_cd = (0i32, 0i32);
        for dy in -c_max..=c_max {
            for dx in -c_max..=c_max {
                let s = compute_ncc_shift(&ref_c, &mov_c, c_roi, dx, dy);
                if s > best_score {
                    best_score = s;
                    best_cd = (dx, dy);
                }
            }
        }
        (
            (best_cd.0 * (factor as i32)).clamp(-max_s, max_s),
            (best_cd.1 * (factor as i32)).clamp(-max_s, max_s),
        )
    } else {
        (0, 0)
    };

    // Full-resolution refinement around coarse estimate (or full range if coarse was skipped).
    let ref_rad = if factor > 1 && roi.width / factor >= 32 && roi.height / factor >= 32 {
        cfg.refine_radius_px as i32
    } else {
        max_s
    };
    let rx0 = (init_dx - ref_rad).max(-max_s);
    let rx1 = (init_dx + ref_rad).min(max_s);
    let ry0 = (init_dy - ref_rad).max(-max_s);
    let ry1 = (init_dy + ref_rad).min(max_s);

    let mut best_score = f64::NEG_INFINITY;
    let mut best_d = (init_dx, init_dy);
    for dy in ry0..=ry1 {
        for dx in rx0..=rx1 {
            let s = compute_ncc_shift(reference, moving, roi, dx, dy);
            if s > best_score {
                best_score = s;
                best_d = (dx, dy);
            }
        }
    }

    let (int_dx, int_dy) = best_d;
    let hit_boundary = int_dx.abs() >= max_s || int_dy.abs() >= max_s;

    // 1D parabolic sub-pixel refinement using neighboring integer NCC values.
    let s_xm = compute_ncc_shift(reference, moving, roi, int_dx - 1, int_dy);
    let s_xp = compute_ncc_shift(reference, moving, roi, int_dx + 1, int_dy);
    let s_ym = compute_ncc_shift(reference, moving, roi, int_dx, int_dy - 1);
    let s_yp = compute_ncc_shift(reference, moving, roi, int_dx, int_dy + 1);

    let sub_dx = parabolic_offset(s_xm, best_score, s_xp);
    let sub_dy = parabolic_offset(s_ym, best_score, s_yp);
    let dx = (int_dx as f64) + sub_dx;
    let dy = (int_dy as f64) + sub_dy;

    Ok(RegistrationResult {
        dx: (dx * 10000.0).round() / 10000.0,
        dy: (dy * 10000.0).round() / 10000.0,
        int_dx,
        int_dy,
        ncc_before: (ncc_before * 100000.0).round() / 100000.0,
        ncc_after: (best_score * 100000.0).round() / 100000.0,
        hit_search_boundary: hit_boundary,
        roi_used: roi,
    })
}

/// Per-quadrant local translation estimate used to diagnose stage tilt, scale, or non-rigid drift.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuadrantShift {
    pub label: String,
    pub dx: i32,
    pub dy: i32,
    pub ncc: f64,
}

/// Evaluate local shifts in 4 inner quadrants (`TL`, `TR`, `BL`, `BR`) around `(base_dx, base_dy)`.
pub fn estimate_quadrant_shifts(
    reference: &GrayImageU16,
    moving: &GrayImageU16,
    base_dx: i32,
    base_dy: i32,
    local_radius: i32,
) -> Vec<QuadrantShift> {
    let w = reference.width;
    let h = reference.height;
    let q_specs = [
        ("TL", w / 6, h / 6, w / 2, h / 2),
        ("TR", w / 2, h / 6, (5 * w) / 6, h / 2),
        ("BL", w / 6, h / 2, w / 2, (5 * h) / 6),
        ("BR", w / 2, h / 2, (5 * w) / 6, (5 * h) / 6),
    ];
    let rad = local_radius.max(0);
    let mut out = Vec::with_capacity(4);
    for (label, x0, y0, x1, y1) in q_specs {
        let rw = x1.saturating_sub(x0);
        let rh = y1.saturating_sub(y0);
        if rw < 8 || rh < 8 {
            continue;
        }
        // Cap each quadrant evaluation at 1024x1024 centered inside the quadrant for speed.
        let cw = rw.min(1024);
        let ch = rh.min(1024);
        let roi = Rect {
            x: x0 + (rw - cw) / 2,
            y: y0 + (rh - ch) / 2,
            width: cw,
            height: ch,
        };
        let mut best_s = f64::NEG_INFINITY;
        let mut best_d = (base_dx, base_dy);
        for dy in (base_dy - rad)..=(base_dy + rad) {
            for dx in (base_dx - rad)..=(base_dx + rad) {
                let s = compute_ncc_shift(reference, moving, roi, dx, dy);
                if s > best_s {
                    best_s = s;
                    best_d = (dx, dy);
                }
            }
        }
        out.push(QuadrantShift {
            label: label.to_string(),
            dx: best_d.0,
            dy: best_d.1,
            ncc: (best_s * 100000.0).round() / 100000.0,
        });
    }
    out
}

/// Resample `moving` via bilinear interpolation so `out(x, y) = moving(x + dx, y + dy)`.
pub fn warp_translate_bilinear(moving: &GrayImageU16, dx: f64, dy: f64) -> GrayImageU16 {
    let w = moving.width;
    let h = moving.height;
    let mut out = Vec::with_capacity((w as usize) * (h as usize));
    for y in 0..h {
        let sy = (y as f64) + dy;
        for x in 0..w {
            let sx = (x as f64) + dx;
            let v = moving.sample_bilinear(sx, sy);
            out.push((v * 65535.0).round().clamp(0.0, 65535.0) as u16);
        }
    }
    GrayImageU16 {
        width: w,
        height: h,
        pixels: out,
    }
}
