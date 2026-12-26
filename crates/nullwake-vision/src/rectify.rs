//! Curved-paper Radon/shear-steered V-fold modeling + residual spline surface rectification.

use serde::{Deserialize, Serialize};

use crate::error::{Result, VisionError};
use crate::mask::OcclusionMask;
use crate::raster::{GrayImageU16, Rect};

/// Piecewise-linear (with C1 quadratic hinge) fold model estimated via Radon/shear projection energy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoldModel {
    pub mode: String,
    pub x_fold: f64,
    pub slope_left: f64,
    pub slope_right: f64,
    pub blend_half_width: f64,
    pub center_offset: f64,
    pub single_slope_energy: f64,
    pub chosen_energy: f64,
}

impl FoldModel {
    #[inline]
    fn eval_raw(&self, x_in_roi: f64) -> f64 {
        let u = x_in_roi - self.x_fold;
        let b = self.blend_half_width;
        if b <= 1e-6 {
            return if u < 0.0 {
                self.slope_left * u
            } else {
                self.slope_right * u
            };
        }
        if u <= -b {
            self.slope_left * u
        } else if u >= b {
            self.slope_right * u
        } else {
            let s = u + b;
            -self.slope_left * b
                + self.slope_left * s
                + (self.slope_right - self.slope_left) * (s * s) / (4.0 * b)
        }
    }

    #[inline]
    pub fn eval_fold_dy(&self, x_in_roi: f64) -> f64 {
        self.eval_raw(x_in_roi) - self.center_offset
    }

    fn centered(
        mode: &str,
        roi_w: u32,
        x_fold: f64,
        slope_left: f64,
        slope_right: f64,
        blend_half_width: f64,
        single_slope_energy: f64,
        chosen_energy: f64,
    ) -> Self {
        let mut m = Self {
            mode: mode.to_string(),
            x_fold: (x_fold * 100.0).round() / 100.0,
            slope_left: (slope_left * 100000.0).round() / 100000.0,
            slope_right: (slope_right * 100000.0).round() / 100000.0,
            blend_half_width: (blend_half_width * 100.0).round() / 100.0,
            center_offset: 0.0,
            single_slope_energy: (single_slope_energy * 1e7).round() / 1e7,
            chosen_energy: (chosen_energy * 1e7).round() / 1e7,
        };
        let n = roi_w.max(1);
        let mean = (0..n).map(|x| m.eval_raw(x as f64)).sum::<f64>() / (n as f64);
        m.center_offset = (mean * 1000.0).round() / 1000.0;
        m
    }
}

/// Single tracked residual baseline vertical offset sample along the ROI width.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaveControlPoint {
    pub x: f64,
    pub dy: f64,
    pub strip_ncc: f64,
    pub valid_fraction: f64,
}

/// Configuration for automatic fold + strip-wise text-wave tracking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RectificationConfig {
    pub roi: Rect,
    pub num_strips: u32,
    pub max_strip_dy_px: i32,
    pub vertical_margin_px: u32,
}

/// Combined smooth vertical baseline rectification surface `dy(x) = fold_dy(x) + wave_dy(x)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RectificationModel {
    pub roi: Rect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fold_model: Option<FoldModel>,
    pub anchor_strip_index: usize,
    pub control_points: Vec<WaveControlPoint>,
    pub out_width: u32,
    pub out_height: u32,
}

fn high_pass_1d(src: &[f64], radius: usize) -> Vec<f64> {
    let n = src.len();
    if n == 0 || radius == 0 {
        return src.to_vec();
    }
    let mut out = vec![0.0f64; n];
    for i in 0..n {
        let lo = i.saturating_sub(radius);
        let hi = (i + radius).min(n - 1);
        let mut s = 0.0;
        for &v in &src[lo..=hi] {
            s += v;
        }
        out[i] = src[i] - s / ((hi - lo + 1) as f64);
    }
    out
}

fn profile_variance(p: &[f64]) -> f64 {
    if p.is_empty() {
        return 0.0;
    }
    let m = p.iter().sum::<f64>() / (p.len() as f64);
    p.iter().map(|&v| (v - m) * (v - m)).sum::<f64>() / (p.len() as f64)
}

fn downsample_mask_box(mask: &OcclusionMask, factor: u32) -> Result<OcclusionMask> {
    if factor <= 1 {
        return Ok(mask.clone());
    }
    let nw = mask.width / factor;
    let nh = mask.height / factor;
    let f = factor as usize;
    let sw = mask.width as usize;
    let area = f * f;
    let mut valid = Vec::with_capacity((nw as usize) * (nh as usize));
    for oy in 0..(nh as usize) {
        for ox in 0..(nw as usize) {
            let mut cnt = 0usize;
            for ky in 0..f {
                let row = (oy * f + ky) * sw + ox * f;
                for kx in 0..f {
                    if mask.valid[row + kx] != 0 {
                        cnt += 1;
                    }
                }
            }
            valid.push(if cnt * 2 >= area { 1 } else { 0 });
        }
    }
    Ok(OcclusionMask {
        width: nw,
        height: nh,
        valid,
    })
}

/// Evaluate best linear shear slope `m` over horizontal sub-range `[x0, x1)` by maximizing
/// high-pass vertical projection variance (Radon text-line energy).
fn best_wing_shear(
    ds_img: &GrayImageU16,
    ds_mask: Option<&OcclusionMask>,
    x0: usize,
    x1: usize,
    hp_rad: usize,
    slopes: &[f64],
) -> (f64, f64) {
    let h = ds_img.height as usize;
    let span = x1.saturating_sub(x0);
    if span < 8 || h < 16 {
        return (0.0, 0.0);
    }
    let x_mid = 0.5 * ((x0 + x1) as f64);
    let min_cov = (span / 5).max(3);
    let mut best_m = 0.0;
    let mut best_e = -1.0f64;
    let mut prof = vec![0.0f64; h];
    let mut valid_row = vec![false; h];

    let max_y = (ds_img.height - 1) as f64;
    for &m in slopes {
        let mut usable = 0usize;
        for y in 0..h {
            let yf = y as f64;
            let mut sum = 0.0f64;
            let mut cnt = 0usize;
            for x in x0..x1 {
                let sy = yf + m * ((x as f64) - x_mid);
                if sy < 0.0 || sy > max_y {
                    continue;
                }
                let syi = sy.round() as u32;
                let ok = ds_mask.map(|mk| mk.is_valid(x as u32, syi)).unwrap_or(true);
                if ok {
                    sum += ds_img.sample_bilinear(x as f64, sy);
                    cnt += 1;
                }
            }
            if cnt >= min_cov {
                prof[y] = sum / (cnt as f64);
                valid_row[y] = true;
                usable += 1;
            } else {
                prof[y] = 0.5;
                valid_row[y] = false;
            }
        }
        if usable < 12 {
            continue;
        }
        let hp = high_pass_1d(&prof, hp_rad);
        let vals: Vec<f64> = hp
            .iter()
            .zip(valid_row.iter())
            .filter_map(|(&v, &ok)| ok.then_some(v))
            .collect();
        let energy = profile_variance(&vals);
        if energy > best_e {
            best_e = energy;
            best_m = m;
        }
    }
    (best_m, best_e.max(0.0))
}

/// Estimate global tilt or piecewise-linear V-fold hinge & wing slopes via Radon shear energy.
pub fn estimate_fold_model(
    flat_img: &GrayImageU16,
    mask: Option<&OcclusionMask>,
    roi: Rect,
) -> Result<FoldModel> {
    roi.validate_within(flat_img.width, flat_img.height)?;
    let roi_img = flat_img.crop(roi)?;
    let ds_factor = (roi.width / 800).clamp(1, 8);
    let ds_img = roi_img.downsample_box(ds_factor)?;
    let ds_mask = match mask {
        Some(m) => Some(downsample_mask_box(&m.crop(roi)?, ds_factor)?),
        None => None,
    };

    let ds_w = ds_img.width as usize;
    let ds_h = ds_img.height as usize;
    let hp_rad = (ds_h / 20).clamp(3, 18);

    // Slope grid: [-0.28 ..= +0.28] step 0.005 (~ +/- 15.6 deg)
    let mut slopes = Vec::with_capacity(113);
    let mut si = -56i32;
    while si <= 56 {
        slopes.push((si as f64) * 0.005);
        si += 1;
    }

    let (m_global, e_global) = best_wing_shear(&ds_img, ds_mask.as_ref(), 0, ds_w, hp_rad, &slopes);

    let mut best_combo = -1.0f64;
    let mut best_xf_ds = ds_w / 2;
    let mut best_ml = m_global;
    let mut best_mr = m_global;

    for k in 0..12 {
        let frac = 0.28 + (k as f64) * 0.04;
        let xf = ((frac * (ds_w as f64)).round() as usize).clamp(16, ds_w.saturating_sub(16));
        let (ml, el) = best_wing_shear(&ds_img, ds_mask.as_ref(), 0, xf, hp_rad, &slopes);
        let (mr, er) = best_wing_shear(&ds_img, ds_mask.as_ref(), xf, ds_w, hp_rad, &slopes);
        let combo = ((xf as f64) * el + ((ds_w - xf) as f64) * er) / (ds_w as f64);
        if combo > best_combo {
            best_combo = combo;
            best_xf_ds = xf;
            best_ml = ml;
            best_mr = mr;
        }
    }

    let blend_hw = (0.03 * (roi.width as f64)).max(4.0);
    if best_combo >= 1.15 * e_global && (best_mr - best_ml).abs() >= 0.03 {
        let x_fold_roi = (best_xf_ds as f64) * (ds_factor as f64);
        Ok(FoldModel::centered(
            "v_fold", roi.width, x_fold_roi, best_ml, best_mr, blend_hw, e_global, best_combo,
        ))
    } else {
        Ok(FoldModel::centered(
            "single_slope",
            roi.width,
            0.5 * (roi.width as f64),
            m_global,
            m_global,
            0.0,
            e_global,
            e_global,
        ))
    }
}

/// NCC between `ref_p[y]` and `mov_p[y + d]` over overlapping interior rows.
fn best_1d_shift(ref_p: &[f64], mov_p: &[f64], max_dy: i32) -> (i32, f64) {
    let n = ref_p.len() as i32;
    let mut best_s = f64::NEG_INFINITY;
    let mut best_d = 0i32;
    for d in -max_dy..=max_dy {
        let y0 = 0.max(-d);
        let y1 = n.min(n - d);
        if y1 - y0 < 16 {
            continue;
        }
        let mut sr = 0.0;
        let mut sm = 0.0;
        let mut srr = 0.0;
        let mut smm = 0.0;
        let mut srm = 0.0;
        let cnt = (y1 - y0) as f64;
        for y in y0..y1 {
            let rv = ref_p[y as usize];
            let mv = mov_p[(y + d) as usize];
            sr += rv;
            sm += mv;
            srr += rv * rv;
            smm += mv * mv;
            srm += rv * mv;
        }
        let num = srm - sr * sm / cnt;
        let vr = (srr - sr * sr / cnt).max(0.0);
        let vm = (smm - sm * sm / cnt).max(0.0);
        let den = (vr * vm).sqrt();
        let score = if den < 1e-12 { 0.0 } else { num / den };
        if score > best_s {
            best_s = score;
            best_d = d;
        }
    }
    if best_s.is_finite() {
        (best_d, best_s)
    } else {
        (0, 0.0)
    }
}

/// Fit Radon/shear fold model, unwarp the gross crease/tilt, and track residual text-row wave.
pub fn estimate_text_wave(
    flat_img: &GrayImageU16,
    mask: Option<&OcclusionMask>,
    cfg: &RectificationConfig,
) -> Result<RectificationModel> {
    cfg.roi.validate_within(flat_img.width, flat_img.height)?;
    if let Some(m) = mask {
        if m.width != flat_img.width || m.height != flat_img.height {
            return Err(VisionError::DimensionMismatch(
                "occlusion mask dimensions do not match image".into(),
            ));
        }
    }

    // 1. Estimate piecewise-linear fold / global slope via Radon shear energy.
    let fold = estimate_fold_model(flat_img, mask, cfg.roi)?;

    // 2. Build intermediate fold-unwarped image & mask for clean residual strip tracking.
    let fold_only = RectificationModel {
        roi: cfg.roi,
        fold_model: Some(fold.clone()),
        anchor_strip_index: 0,
        control_points: Vec::new(),
        out_width: cfg.roi.width,
        out_height: cfg.roi.height,
    };
    let work_img = fold_only.rectify_image(flat_img)?;
    let work_mask = match mask {
        Some(m) => Some(fold_only.rectify_mask(m)?),
        None => None,
    };

    // 3. Track residual gentle curvature across overlapping horizontal strips.
    let ns = cfg.num_strips.max(2) as usize;
    let rw = cfg.roi.width as usize;
    let rh = cfg.roi.height as usize;
    let step = (rw as f64) / (ns as f64);
    let half_w = (step * 0.75).max(8.0);
    let hp_rad = (rh / 24).clamp(4, 32);

    let mut centers = Vec::with_capacity(ns);
    let mut profiles: Vec<Vec<f64>> = Vec::with_capacity(ns);
    let mut valid_fracs = Vec::with_capacity(ns);
    let mut variances = Vec::with_capacity(ns);

    for i in 0..ns {
        let cx = (i as f64 + 0.5) * step;
        let sx0 = ((cx - half_w).floor().max(0.0) as usize).min(rw - 1);
        let sx1 = ((cx + half_w).ceil().min(rw as f64) as usize).max(sx0 + 1);
        let mut prof = vec![0.0f64; rh];
        let mut valid_cells = 0u64;
        let total_cells = ((sx1 - sx0) * rh) as u64;
        for ry in 0..rh {
            let mut sum = 0.0f64;
            let mut cnt = 0u64;
            for rx in sx0..sx1 {
                let ok = work_mask
                    .as_ref()
                    .map(|m| m.is_valid(rx as u32, ry as u32))
                    .unwrap_or(true);
                if ok {
                    sum += (work_img.get(rx as u32, ry as u32) as f64) / 65535.0;
                    cnt += 1;
                }
            }
            valid_cells += cnt;
            prof[ry] = if cnt > 0 { sum / (cnt as f64) } else { 0.5 };
        }
        let hp = high_pass_1d(&prof, hp_rad);
        let vf = (valid_cells as f64) / (total_cells.max(1) as f64);
        let var = if vf >= 0.20 {
            profile_variance(&hp)
        } else {
            0.0
        };
        centers.push(cx);
        profiles.push(hp);
        valid_fracs.push(vf);
        variances.push(var);
    }

    let lo_idx = ns / 5;
    let hi_idx = (ns * 4 / 5).max(lo_idx + 1).min(ns);
    let mut anchor = lo_idx;
    let mut best_var = -1.0f64;
    for i in lo_idx..hi_idx {
        if variances[i] > best_var {
            best_var = variances[i];
            anchor = i;
        }
    }

    let mut dy = vec![0.0f64; ns];
    let mut nccs = vec![0.0f64; ns];
    nccs[anchor] = 1.0;

    let max_res = (cfg.max_strip_dy_px / 3).max(20);
    let pair_max = (max_res / 2).max(12).min(max_res);

    let mut prev_good = anchor;
    for i in (anchor + 1)..ns {
        if valid_fracs[i] < 0.20 {
            dy[i] = dy[prev_good];
            nccs[i] = 0.0;
            continue;
        }
        let (rel_d, score) = best_1d_shift(&profiles[prev_good], &profiles[i], pair_max);
        if score >= 0.15 {
            dy[i] = (dy[prev_good] + rel_d as f64).clamp(-(max_res as f64), max_res as f64);
            nccs[i] = score;
            prev_good = i;
        } else {
            dy[i] = dy[prev_good];
            nccs[i] = score;
        }
    }

    prev_good = anchor;
    for i in (0..anchor).rev() {
        if valid_fracs[i] < 0.20 {
            dy[i] = dy[prev_good];
            nccs[i] = 0.0;
            continue;
        }
        let (rel_d, score) = best_1d_shift(&profiles[prev_good], &profiles[i], pair_max);
        if score >= 0.15 {
            dy[i] = (dy[prev_good] + rel_d as f64).clamp(-(max_res as f64), max_res as f64);
            nccs[i] = score;
            prev_good = i;
        } else {
            dy[i] = dy[prev_good];
            nccs[i] = score;
        }
    }

    let mut sorted = dy.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med = sorted[sorted.len() / 2];
    for v in &mut dy {
        *v -= med;
    }

    let mut sm = dy.clone();
    for i in 1..(ns - 1) {
        sm[i] = 0.25 * dy[i - 1] + 0.5 * dy[i] + 0.25 * dy[i + 1];
    }

    let control_points: Vec<WaveControlPoint> = (0..ns)
        .map(|i| WaveControlPoint {
            x: (centers[i] * 100.0).round() / 100.0,
            dy: (sm[i] * 1000.0).round() / 1000.0,
            strip_ncc: (nccs[i] * 10000.0).round() / 10000.0,
            valid_fraction: (valid_fracs[i] * 10000.0).round() / 10000.0,
        })
        .collect();

    Ok(RectificationModel {
        roi: cfg.roi,
        fold_model: Some(fold),
        anchor_strip_index: anchor,
        control_points,
        out_width: cfg.roi.width,
        out_height: cfg.roi.height,
    })
}

impl RectificationModel {
    fn eval_residual_dy(&self, x_in_roi: f64) -> f64 {
        let pts = &self.control_points;
        if pts.is_empty() {
            return 0.0;
        }
        if pts.len() == 1 || x_in_roi <= pts[0].x {
            return pts[0].dy;
        }
        if x_in_roi >= pts[pts.len() - 1].x {
            return pts[pts.len() - 1].dy;
        }
        let mut idx = 0usize;
        while idx + 1 < pts.len() && x_in_roi > pts[idx + 1].x {
            idx += 1;
        }
        let p1 = &pts[idx];
        let p2 = &pts[idx + 1];
        let span = (p2.x - p1.x).max(1e-9);
        let t = ((x_in_roi - p1.x) / span).clamp(0.0, 1.0);
        let p0_y = if idx > 0 { pts[idx - 1].dy } else { p1.dy };
        let p3_y = if idx + 2 < pts.len() {
            pts[idx + 2].dy
        } else {
            p2.dy
        };
        let t2 = t * t;
        let t3 = t2 * t;
        0.5 * ((2.0 * p1.dy)
            + (-p0_y + p2.dy) * t
            + (2.0 * p0_y - 5.0 * p1.dy + 4.0 * p2.dy - p3_y) * t2
            + (-p0_y + 3.0 * p1.dy - 3.0 * p2.dy + p3_y) * t3)
    }

    /// Total vertical offset combining fold/tilt model and residual Catmull-Rom wave spline.
    pub fn eval_dy(&self, x_in_roi: f64) -> f64 {
        let f = self
            .fold_model
            .as_ref()
            .map(|fm| fm.eval_fold_dy(x_in_roi))
            .unwrap_or(0.0);
        f + self.eval_residual_dy(x_in_roi)
    }

    /// Single-pass bilinear rectification: `out(ox, oy) = img(roi.x + ox, roi.y + oy + eval_dy(ox))`.
    pub fn rectify_image(&self, img: &GrayImageU16) -> Result<GrayImageU16> {
        let w = self.out_width;
        let h = self.out_height;
        let dys: Vec<f64> = (0..w).map(|ox| self.eval_dy(ox as f64)).collect();
        let mut pixels = Vec::with_capacity((w as usize) * (h as usize));
        for oy in 0..h {
            let base_y = (self.roi.y as f64) + (oy as f64);
            for ox in 0..w {
                let sx = (self.roi.x as f64) + (ox as f64);
                let sy = base_y + dys[ox as usize];
                let v = img.sample_bilinear(sx, sy);
                pixels.push((v * 65535.0).round().clamp(0.0, 65535.0) as u16);
            }
        }
        GrayImageU16::new(w, h, pixels)
    }

    /// Single-pass nearest-neighbor warp of an occlusion mask into the identical rectified grid.
    pub fn rectify_mask(&self, mask: &OcclusionMask) -> Result<OcclusionMask> {
        let w = self.out_width;
        let h = self.out_height;
        let dys: Vec<f64> = (0..w).map(|ox| self.eval_dy(ox as f64)).collect();
        let mut valid = Vec::with_capacity((w as usize) * (h as usize));
        let mw = mask.width as i32;
        let mh = mask.height as i32;
        for oy in 0..h {
            let base_y = (self.roi.y as f64) + (oy as f64);
            for ox in 0..w {
                let sx = (self.roi.x as i32) + (ox as i32);
                let sy = (base_y + dys[ox as usize]).round() as i32;
                if sx >= 0 && sx < mw && sy >= 0 && sy < mh {
                    valid.push(if mask.is_valid(sx as u32, sy as u32) {
                        1
                    } else {
                        0
                    });
                } else {
                    valid.push(0);
                }
            }
        }
        Ok(OcclusionMask {
            width: w,
            height: h,
            valid,
        })
    }
}
