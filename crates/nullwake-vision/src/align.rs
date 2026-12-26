//! Coarse-to-fine similarity alignment of `2×` passes (`L`, `R`) to `All` and feathered mosaic builder.

use serde::{Deserialize, Serialize};

use crate::error::{Result, VisionError};
use crate::flatten::box_blur_3pass_f32;
use crate::raster::{GrayImageU16, Rect};

/// Similarity transform mapping pass pixel `(x_s, y_s)` into `All` pixel `(x_all, y_all)`:
///   `x_all = tx + (x_s * cos(θ) - y_s * sin(θ)) / scale`
///   `y_all = ty + (x_s * sin(θ) + y_s * cos(θ)) / scale`
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SimilarityTransform {
    pub scale: f64,
    pub angle_deg: f64,
    pub tx: f64,
    pub ty: f64,
}

impl SimilarityTransform {
    #[inline]
    pub fn forward(&self, x_s: f64, y_s: f64) -> (f64, f64) {
        let th = self.angle_deg.to_radians();
        let (s, c) = th.sin_cos();
        let inv_sc = 1.0 / self.scale;
        (
            self.tx + (x_s * c - y_s * s) * inv_sc,
            self.ty + (x_s * s + y_s * c) * inv_sc,
        )
    }

    #[inline]
    pub fn inverse(&self, x_all: f64, y_all: f64) -> (f64, f64) {
        let th = self.angle_deg.to_radians();
        let (s, c) = th.sin_cos();
        let dx = (x_all - self.tx) * self.scale;
        let dy = (y_all - self.ty) * self.scale;
        (dx * c + dy * s, -dx * s + dy * c)
    }
}

/// Search parameters for aligning a zoomed pass onto `All`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimilaritySearchConfig {
    pub scale_min: f64,
    pub scale_max: f64,
    pub scale_step: f64,
    pub angle_min_deg: f64,
    pub angle_max_deg: f64,
    pub angle_step_deg: f64,
    pub coarse_all_width: u32,
}

impl Default for SimilaritySearchConfig {
    fn default() -> Self {
        Self {
            scale_min: 1.45,
            scale_max: 2.15,
            scale_step: 0.03,
            angle_min_deg: -2.5,
            angle_max_deg: 2.5,
            angle_step_deg: 0.5,
            coarse_all_width: 420,
        }
    }
}

/// Alignment result for one zoomed pass relative to `All`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlignmentReport {
    pub transform: SimilarityTransform,
    pub coarse_ncc: f64,
    pub refined_ncc: f64,
    pub overlap_all_rect: Rect,
}

/// Diagnostics for the fused `L` + `R` high-resolution mosaic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MosaicReport {
    pub width: u32,
    pub height: u32,
    pub target_scale_vs_all: f64,
    pub all_origin_x: f64,
    pub all_origin_y: f64,
    pub right_tone_scale: f64,
    pub right_tone_offset: f64,
    pub overlap_pixels: u64,
    pub pixel_sha256: String,
}

fn eval_ncc_transform(
    all_ds: &GrayImageU16,
    all_x_scale: f64,
    all_y_scale: f64,
    pass_ds: &GrayImageU16,
    pass_x_scale: f64,
    pass_y_scale: f64,
    tf: &SimilarityTransform,
    sample_step: u32,
) -> f64 {
    let pw = pass_ds.width;
    let ph = pass_ds.height;
    let aw = (all_ds.width - 1) as f64;
    let ah = (all_ds.height - 1) as f64;
    // Use inner 60% of pass_ds to avoid scanner borders / unshared margins.
    let x0 = pw / 5;
    let x1 = (pw * 4) / 5;
    let y0 = ph / 5;
    let y1 = (ph * 4) / 5;
    let st = sample_step.max(1);

    let mut sa = 0.0f64;
    let mut sp = 0.0f64;
    let mut saa = 0.0f64;
    let mut spp = 0.0f64;
    let mut sap = 0.0f64;
    let mut cnt = 0u64;

    let mut y = y0;
    while y < y1 {
        let ys = (y as f64) * pass_y_scale;
        let mut x = x0;
        while x < x1 {
            let xs = (x as f64) * pass_x_scale;
            let (xa, ya) = tf.forward(xs, ys);
            let xd = xa / all_x_scale;
            let yd = ya / all_y_scale;
            if xd >= 0.0 && xd <= aw && yd >= 0.0 && yd <= ah {
                let av = all_ds.sample_bilinear(xd, yd);
                let pv = (pass_ds.get(x, y) as f64) / 65535.0;
                sa += av;
                sp += pv;
                saa += av * av;
                spp += pv * pv;
                sap += av * pv;
                cnt += 1;
            }
            x += st;
        }
        y += st;
    }
    if cnt < 64 {
        return -1.0;
    }
    let n = cnt as f64;
    let num = sap - sa * sp / n;
    let va = (saa - sa * sa / n).max(0.0);
    let vp = (spp - sp * sp / n).max(0.0);
    let den = (va * vp).sqrt();
    if den < 1e-12 {
        -1.0
    } else {
        (num / den).clamp(-1.0, 1.0)
    }
}

fn overlap_rect_in_all(
    all_dims: (u32, u32),
    pass_dims: (u32, u32),
    tf: &SimilarityTransform,
) -> Rect {
    let corners = [
        tf.forward(0.0, 0.0),
        tf.forward(pass_dims.0 as f64, 0.0),
        tf.forward(0.0, pass_dims.1 as f64),
        tf.forward(pass_dims.0 as f64, pass_dims.1 as f64),
    ];
    let min_x = corners
        .iter()
        .map(|c| c.0)
        .fold(f64::INFINITY, f64::min)
        .floor()
        .clamp(0.0, (all_dims.0 - 1) as f64) as u32;
    let max_x = corners
        .iter()
        .map(|c| c.0)
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil()
        .clamp(0.0, all_dims.0 as f64) as u32;
    let min_y = corners
        .iter()
        .map(|c| c.1)
        .fold(f64::INFINITY, f64::min)
        .floor()
        .clamp(0.0, (all_dims.1 - 1) as f64) as u32;
    let max_y = corners
        .iter()
        .map(|c| c.1)
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil()
        .clamp(0.0, all_dims.1 as f64) as u32;
    Rect {
        x: min_x,
        y: min_y,
        width: max_x.saturating_sub(min_x).max(1),
        height: max_y.saturating_sub(min_y).max(1),
    }
}

fn smooth_gray_u16(img: &GrayImageU16, radius: u32) -> Result<GrayImageU16> {
    let norm: Vec<f32> = img.pixels.iter().map(|&p| (p as f32) / 65535.0).collect();
    let blurred = box_blur_3pass_f32(&norm, img.width, img.height, radius);
    let pixels = blurred
        .into_iter()
        .map(|v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16)
        .collect();
    GrayImageU16::new(img.width, img.height, pixels)
}

/// Estimate similarity transform aligning `pass_img` (`2×` zoom) onto `all_img`.
pub fn estimate_similarity_to_all(
    all_img: &GrayImageU16,
    pass_img: &GrayImageU16,
    cfg: &SimilaritySearchConfig,
) -> Result<AlignmentReport> {
    let coarse_w = cfg.coarse_all_width.min(all_img.width).max(64);
    let all_c_raw = all_img.resize_max_width_bilinear(coarse_w)?;
    let all_c = smooth_gray_u16(&all_c_raw, 1)?;
    let all_c_factor = (all_img.width as f64) / (all_c.width as f64);

    // Precompute coarse pass downsampled & lightly blurred so sharp strokes have a wide basin.
    let pass_c_w = (pass_img.width as f64 / (all_c_factor * cfg.scale_min))
        .round()
        .clamp(48.0, 400.0) as u32;
    let pass_c_raw = pass_img.resize_max_width_bilinear(pass_c_w)?;
    let pass_c = smooth_gray_u16(&pass_c_raw, 1)?;
    let pass_c_factor = (pass_img.width as f64) / (pass_c.width as f64);

    let mut best_coarse = f64::NEG_INFINITY;
    let mut best_tf = SimilarityTransform {
        scale: cfg.scale_min,
        angle_deg: 0.0,
        tx: 0.0,
        ty: 0.0,
    };

    // Coarse grid over (scale, angle, tx, ty) in downsampled All coordinates.
    let pw = pass_c.width as f64;
    let ph = pass_c.height as f64;

    let mut sc = cfg.scale_min;
    while sc <= cfg.scale_max + 1e-9 {
        let approx_w_c = (pass_img.width as f64) / (sc * all_c_factor);
        let approx_h_c = (pass_img.height as f64) / (sc * all_c_factor);
        let min_tx = -(approx_w_c * 0.45);
        let max_tx = (all_c.width as f64) - approx_w_c * 0.55;
        let min_ty = -(approx_h_c * 0.45);
        let max_ty = (all_c.height as f64) - approx_h_c * 0.55;

        let mut ang = cfg.angle_min_deg;
        while ang <= cfg.angle_max_deg + 1e-9 {
            let (sa_r, ca_r) = ang.to_radians().sin_cos();
            let eff_inv = pass_c_factor / (sc * all_c_factor);
            // Sample ~28x20 interior grid for aliasing-resistant coarse NCC scoring.
            let mut tx_pts = Vec::with_capacity(600);
            let y0 = (ph * 0.2) as usize;
            let y1 = (ph * 0.8) as usize;
            let x0 = (pw * 0.2) as usize;
            let x1 = (pw * 0.8) as usize;
            let sy = ((y1 - y0) / 20).max(1);
            let sx = ((x1 - x0) / 28).max(1);
            for yy in (y0..y1).step_by(sy) {
                for xx in (x0..x1).step_by(sx) {
                    let u = ((xx as f64) * ca_r - (yy as f64) * sa_r) * eff_inv;
                    let v = ((xx as f64) * sa_r + (yy as f64) * ca_r) * eff_inv;
                    let pv = (pass_c.get(xx as u32, yy as u32) as f64) / 65535.0;
                    tx_pts.push((u, v, pv));
                }
            }
            if tx_pts.len() >= 16 {
                let aw_max = (all_c.width - 1) as f64;
                let ah_max = (all_c.height - 1) as f64;
                let t_step = (coarse_w as f64 / 120.0).clamp(1.0, 2.5);
                let min_cnt = (tx_pts.len() as u64) * 3 / 4;
                let mut ty_c = min_ty;
                while ty_c <= max_ty {
                    let mut tx_c = min_tx;
                    while tx_c <= max_tx {
                        let mut sa = 0.0;
                        let mut sp = 0.0;
                        let mut saa = 0.0;
                        let mut spp = 0.0;
                        let mut sap = 0.0;
                        let mut cnt = 0u64;
                        for &(u, v, pv) in &tx_pts {
                            let ax = tx_c + u;
                            let ay = ty_c + v;
                            if ax >= 0.0 && ax <= aw_max && ay >= 0.0 && ay <= ah_max {
                                let av = all_c.sample_bilinear(ax, ay);
                                sa += av;
                                sp += pv;
                                saa += av * av;
                                spp += pv * pv;
                                sap += av * pv;
                                cnt += 1;
                            }
                        }
                        if cnt >= min_cnt {
                            let cf = cnt as f64;
                            let num = sap - sa * sp / cf;
                            let va = (saa - sa * sa / cf).max(0.0);
                            let vp = (spp - sp * sp / cf).max(0.0);
                            let den = (va * vp).sqrt();
                            if den > 1e-12 {
                                let score = (num / den).clamp(-1.0, 1.0);
                                if score > best_coarse {
                                    best_coarse = score;
                                    best_tf = SimilarityTransform {
                                        scale: sc,
                                        angle_deg: ang,
                                        tx: tx_c * all_c_factor,
                                        ty: ty_c * all_c_factor,
                                    };
                                }
                            }
                        }
                        tx_c += t_step;
                    }
                    ty_c += t_step;
                }
            }
            ang += cfg.angle_step_deg;
        }
        sc += cfg.scale_step;
    }

    // Fine coordinate-descent refinement at matched physical resolution (~1600 px `All` width),
    // lightly smoothed so uncorrelated film grain does not depress NCC.
    let med_w = 1600u32.min(all_img.width).max(coarse_w);
    let all_m = all_img.resize_max_width_bilinear(med_w)?;
    let all_m_sm = smooth_gray_u16(&all_m, 1)?;
    let all_m_x_scale = (all_img.width as f64) / (all_m_sm.width as f64);
    let all_m_y_scale = (all_img.height as f64) / (all_m_sm.height as f64);

    let pass_m_w = ((pass_img.width as f64) / (all_m_x_scale * best_tf.scale.max(0.5)))
        .round()
        .clamp(128.0, 1600.0) as u32;
    let pass_m = smooth_gray_u16(&pass_img.resize_max_width_bilinear(pass_m_w)?, 1)?;
    let pass_m_x_scale = (pass_img.width as f64) / (pass_m.width as f64);
    let pass_m_y_scale = (pass_img.height as f64) / (pass_m.height as f64);
    let sample_step = (pass_m.width / 120).max(1);

    // Local ±2 grid snap around the coarse peak at `all_c_factor` spacing.
    let mut cur_tf = best_tf;
    let mut cur_ncc = eval_ncc_transform(
        &all_m_sm,
        all_m_x_scale,
        all_m_y_scale,
        &pass_m,
        pass_m_x_scale,
        pass_m_y_scale,
        &cur_tf,
        sample_step,
    );
    for dy_i in -2..=2 {
        for dx_i in -2..=2 {
            let cand = SimilarityTransform {
                scale: best_tf.scale,
                angle_deg: best_tf.angle_deg,
                tx: best_tf.tx + (dx_i as f64) * all_c_factor,
                ty: best_tf.ty + (dy_i as f64) * all_c_factor,
            };
            let s = eval_ncc_transform(
                &all_m_sm,
                all_m_x_scale,
                all_m_y_scale,
                &pass_m,
                pass_m_x_scale,
                pass_m_y_scale,
                &cand,
                sample_step,
            );
            if s > cur_ncc {
                cur_ncc = s;
                cur_tf = cand;
            }
        }
    }

    let s0 = (all_c_factor * 3.0).max(4.0);
    let schedules = [
        (s0, 0.03, 0.5),
        (s0 * 0.5, 0.015, 0.25),
        ((s0 * 0.25).max(2.0), 0.008, 0.12),
        (1.5, 0.004, 0.06),
        (0.75, 0.002, 0.03),
        (0.35, 0.001, 0.015),
    ];
    for (dt, ds, da) in schedules {
        for _ in 0..4 {
            let mut improved = false;
            // Refine tx, ty, scale, angle_deg greedily.
            for (dtx, dty, dsc, dan) in [
                (dt, 0.0, 0.0, 0.0),
                (-dt, 0.0, 0.0, 0.0),
                (0.0, dt, 0.0, 0.0),
                (0.0, -dt, 0.0, 0.0),
                (0.0, 0.0, ds, 0.0),
                (0.0, 0.0, -ds, 0.0),
                (0.0, 0.0, 0.0, da),
                (0.0, 0.0, 0.0, -da),
            ] {
                let cand = SimilarityTransform {
                    scale: (cur_tf.scale + dsc).max(0.5),
                    angle_deg: cur_tf.angle_deg + dan,
                    tx: cur_tf.tx + dtx,
                    ty: cur_tf.ty + dty,
                };
                let s = eval_ncc_transform(
                    &all_m_sm,
                    all_m_x_scale,
                    all_m_y_scale,
                    &pass_m,
                    pass_m_x_scale,
                    pass_m_y_scale,
                    &cand,
                    sample_step,
                );
                if s > cur_ncc + 1e-6 {
                    cur_ncc = s;
                    cur_tf = cand;
                    improved = true;
                }
            }
            if !improved {
                break;
            }
        }
    }

    let rounded_tf = SimilarityTransform {
        scale: (cur_tf.scale * 100000.0).round() / 100000.0,
        angle_deg: (cur_tf.angle_deg * 10000.0).round() / 10000.0,
        tx: (cur_tf.tx * 100.0).round() / 100.0,
        ty: (cur_tf.ty * 100.0).round() / 100.0,
    };
    let overlap_all_rect = overlap_rect_in_all(
        (all_img.width, all_img.height),
        (pass_img.width, pass_img.height),
        &rounded_tf,
    );

    Ok(AlignmentReport {
        transform: rounded_tf,
        coarse_ncc: (best_coarse * 100000.0).round() / 100000.0,
        refined_ncc: (cur_ncc * 100000.0).round() / 100000.0,
        overlap_all_rect,
    })
}

/// Directly refine `right_tf` against `left` over their shared overlap in `All` coordinates
/// so the center mosaic seam locks cleanly. Returns `(refined_right_tf, ncc_before, ncc_after)`.
pub fn refine_right_to_left_overlap(
    left: &GrayImageU16,
    left_tf: &SimilarityTransform,
    right: &GrayImageU16,
    right_tf: &SimilarityTransform,
) -> Result<(SimilarityTransform, f64, f64)> {
    let left_ds = smooth_gray_u16(&left.resize_max_width_bilinear(1600)?, 1)?;
    let right_ds = smooth_gray_u16(&right.resize_max_width_bilinear(1600)?, 1)?;
    let lx_s = (left.width as f64) / (left_ds.width as f64);
    let ly_s = (left.height as f64) / (left_ds.height as f64);
    let rx_s = (right.width as f64) / (right_ds.width as f64);
    let ry_s = (right.height as f64) / (right_ds.height as f64);

    let l_max_x = (left_ds.width - 1) as f64;
    let l_max_y = (left_ds.height - 1) as f64;
    let r_w = right_ds.width;
    let r_h = right_ds.height;
    let step = (r_w / 140).max(2);

    let score_lr = |rtf: &SimilarityTransform| -> f64 {
        let mut sl = 0.0f64;
        let mut sr = 0.0f64;
        let mut sll = 0.0f64;
        let mut srr = 0.0f64;
        let mut slr = 0.0f64;
        let mut cnt = 0u64;
        let mut y = 0u32;
        while y < r_h {
            let yr = (y as f64) * ry_s;
            let mut x = 0u32;
            while x < r_w {
                let xr = (x as f64) * rx_s;
                let (xa, ya) = rtf.forward(xr, yr);
                let (xl, yl) = left_tf.inverse(xa, ya);
                let lxd = xl / lx_s;
                let lyd = yl / ly_s;
                if lxd >= 0.0 && lxd <= l_max_x && lyd >= 0.0 && lyd <= l_max_y {
                    let lv = left_ds.sample_bilinear(lxd, lyd);
                    let rv = (right_ds.get(x, y) as f64) / 65535.0;
                    sl += lv;
                    sr += rv;
                    sll += lv * lv;
                    srr += rv * rv;
                    slr += lv * rv;
                    cnt += 1;
                }
                x += step;
            }
            y += step;
        }
        if cnt < 64 {
            return -1.0;
        }
        let n = cnt as f64;
        let num = slr - sl * sr / n;
        let vl = (sll - sl * sl / n).max(0.0);
        let vr = (srr - sr * sr / n).max(0.0);
        let den = (vl * vr).sqrt();
        if den < 1e-12 {
            -1.0
        } else {
            (num / den).clamp(-1.0, 1.0)
        }
    };

    let ncc_before = score_lr(right_tf);
    let mut cur_tf = *right_tf;
    let mut cur_ncc = ncc_before;
    let schedules = [
        (12.0, 0.01, 0.25),
        (6.0, 0.005, 0.12),
        (3.0, 0.002, 0.06),
        (1.5, 0.001, 0.03),
        (0.5, 0.0005, 0.015),
    ];
    for (dt, ds, da) in schedules {
        for _ in 0..4 {
            let mut improved = false;
            for (dtx, dty, dsc, dan) in [
                (dt, 0.0, 0.0, 0.0),
                (-dt, 0.0, 0.0, 0.0),
                (0.0, dt, 0.0, 0.0),
                (0.0, -dt, 0.0, 0.0),
                (0.0, 0.0, ds, 0.0),
                (0.0, 0.0, -ds, 0.0),
                (0.0, 0.0, 0.0, da),
                (0.0, 0.0, 0.0, -da),
            ] {
                let cand = SimilarityTransform {
                    scale: (cur_tf.scale + dsc).max(0.5),
                    angle_deg: cur_tf.angle_deg + dan,
                    tx: cur_tf.tx + dtx,
                    ty: cur_tf.ty + dty,
                };
                let s = score_lr(&cand);
                if s > cur_ncc + 1e-6 {
                    cur_ncc = s;
                    cur_tf = cand;
                    improved = true;
                }
            }
            if !improved {
                break;
            }
        }
    }

    let rounded = SimilarityTransform {
        scale: (cur_tf.scale * 100000.0).round() / 100000.0,
        angle_deg: (cur_tf.angle_deg * 10000.0).round() / 10000.0,
        tx: (cur_tf.tx * 100.0).round() / 100.0,
        ty: (cur_tf.ty * 100.0).round() / 100.0,
    };
    Ok((
        rounded,
        (ncc_before * 100000.0).round() / 100000.0,
        (cur_ncc * 100000.0).round() / 100000.0,
    ))
}

/// Build a tone-matched, edge-feathered high-resolution mosaic from `L` and `R` aligned to `All`.
pub fn build_lr_mosaic(
    all_dims: (u32, u32),
    left: &GrayImageU16,
    left_tf: &SimilarityTransform,
    right: &GrayImageU16,
    right_tf: &SimilarityTransform,
    target_scale: f64,
) -> Result<(GrayImageU16, MosaicReport)> {
    if target_scale <= 0.1 {
        return Err(VisionError::InvalidParameter(
            "mosaic target_scale must be > 0.1".into(),
        ));
    }
    // Union bounding box in All coords, clamped to All frame.
    let mut min_ax = f64::INFINITY;
    let mut min_ay = f64::INFINITY;
    let mut max_ax = f64::NEG_INFINITY;
    let mut max_ay = f64::NEG_INFINITY;
    for (img, tf) in [(left, left_tf), (right, right_tf)] {
        for (cx, cy) in [
            (0.0, 0.0),
            (img.width as f64, 0.0),
            (0.0, img.height as f64),
            (img.width as f64, img.height as f64),
        ] {
            let (ax, ay) = tf.forward(cx, cy);
            min_ax = min_ax.min(ax);
            min_ay = min_ay.min(ay);
            max_ax = max_ax.max(ax);
            max_ay = max_ay.max(ay);
        }
    }
    let ox = min_ax.floor().max(0.0);
    let oy = min_ay.floor().max(0.0);
    let mx = max_ax.ceil().min(all_dims.0 as f64);
    let my = max_ay.ceil().min(all_dims.1 as f64);
    let out_w = ((mx - ox) * target_scale).round().max(1.0) as u32;
    let out_h = ((my - oy) * target_scale).round().max(1.0) as u32;

    let lw = (left.width - 1) as f64;
    let lh = (left.height - 1) as f64;
    let rw = (right.width - 1) as f64;
    let rh = (right.height - 1) as f64;

    // Pass 1: Fit affine tone match right -> left over overlap region (strided by 4 px for speed)
    // and measure horizontal midpoint `x_seam` for narrow cosine feather blending.
    let mut sl = 0.0f64;
    let mut sr = 0.0f64;
    let mut sll = 0.0f64;
    let mut srr = 0.0f64;
    let mut cnt = 0u64;
    let mut min_ov_x = out_w;
    let mut max_ov_x = 0u32;
    let mut y = 0u32;
    while y < out_h {
        let ay = oy + (y as f64) / target_scale;
        let mut x = 0u32;
        while x < out_w {
            let ax = ox + (x as f64) / target_scale;
            let (lx, ly) = left_tf.inverse(ax, ay);
            let (rx, ry) = right_tf.inverse(ax, ay);
            if lx >= 0.0
                && lx <= lw
                && ly >= 0.0
                && ly <= lh
                && rx >= 0.0
                && rx <= rw
                && ry >= 0.0
                && ry <= rh
            {
                let lv = left.sample_bilinear(lx, ly);
                let rv = right.sample_bilinear(rx, ry);
                sl += lv;
                sr += rv;
                sll += lv * lv;
                srr += rv * rv;
                cnt += 1;
                if x < min_ov_x {
                    min_ov_x = x;
                }
                if x > max_ov_x {
                    max_ov_x = x;
                }
            }
            x += 4;
        }
        y += 4;
    }

    let x_seam = if min_ov_x <= max_ov_x {
        0.5 * ((min_ov_x + max_ov_x) as f64)
    } else {
        0.5 * (out_w as f64)
    };
    const SEAM_HALF_WIDTH: f64 = 64.0;

    let (r_scale, r_off) = if cnt >= 64 {
        let n = cnt as f64;
        let ml = sl / n;
        let mr = sr / n;
        let std_l = (sll / n - ml * ml).max(0.0).sqrt();
        let std_r = (srr / n - mr * mr).max(0.0).sqrt();
        if std_r > 1e-6 && std_l > 1e-6 {
            let sc = (std_l / std_r).clamp(0.5, 2.0);
            (sc, ml - sc * mr)
        } else {
            (1.0, ml - mr)
        }
    } else {
        (1.0, 0.0)
    };

    // Pass 2: Render mosaic with narrow ±64 px cosine feather around `x_seam` inside overlap
    // (preserves maximum sharpness outside the tiny blend band while avoiding a hard seam).
    let mut pixels = Vec::with_capacity((out_w as usize) * (out_h as usize));
    let mut overlap_pixels = 0u64;
    for y in 0..out_h {
        let ay = oy + (y as f64) / target_scale;
        for x in 0..out_w {
            let ax = ox + (x as f64) / target_scale;
            let (lx, ly) = left_tf.inverse(ax, ay);
            let (rx, ry) = right_tf.inverse(ax, ay);
            let in_l = lx >= 0.0 && lx <= lw && ly >= 0.0 && ly <= lh;
            let in_r = rx >= 0.0 && rx <= rw && ry >= 0.0 && ry <= rh;
            let val = match (in_l, in_r) {
                (true, true) => {
                    overlap_pixels += 1;
                    let lv = left.sample_bilinear(lx, ly);
                    let rv = (r_scale * right.sample_bilinear(rx, ry) + r_off).clamp(0.0, 1.0);
                    let xf = x as f64;
                    if xf <= x_seam - SEAM_HALF_WIDTH {
                        lv
                    } else if xf >= x_seam + SEAM_HALF_WIDTH {
                        rv
                    } else {
                        let t = (xf - (x_seam - SEAM_HALF_WIDTH)) / (2.0 * SEAM_HALF_WIDTH);
                        let wr = 0.5 - 0.5 * (std::f64::consts::PI * t).cos();
                        lv * (1.0 - wr) + rv * wr
                    }
                }
                (true, false) => left.sample_bilinear(lx, ly),
                (false, true) => (r_scale * right.sample_bilinear(rx, ry) + r_off).clamp(0.0, 1.0),
                (false, false) => 0.0,
            };
            pixels.push((val * 65535.0).round().clamp(0.0, 65535.0) as u16);
        }
    }

    let mosaic = GrayImageU16::new(out_w, out_h, pixels)?;
    let sha = mosaic.canonical_pixel_sha256();
    Ok((
        mosaic,
        MosaicReport {
            width: out_w,
            height: out_h,
            target_scale_vs_all: (target_scale * 100000.0).round() / 100000.0,
            all_origin_x: (ox * 100.0).round() / 100.0,
            all_origin_y: (oy * 100.0).round() / 100.0,
            right_tone_scale: (r_scale * 100000.0).round() / 100000.0,
            right_tone_offset: (r_off * 100000.0).round() / 100000.0,
            overlap_pixels,
            pixel_sha256: sha,
        },
    ))
}
