//! Fast deterministic local illumination flattening via 3-pass separable box-blur flat-fielding.

use serde::{Deserialize, Serialize};

use crate::error::{Result, VisionError};
use crate::raster::GrayImageU16;

/// Background removal mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlattenMode {
    /// Divisive flat-field (`v / bg`), neutralizing multiplicative exposure/crease steps.
    Ratio,
    /// Additive high-pass (`v - bg`), neutralizing additive bias/veiling glare.
    Subtractive,
}

/// Configuration for local illumination flattening.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlattenConfig {
    pub radius_px: u32,
    pub mode: FlattenMode,
    pub output_gain: f64,
}

impl Default for FlattenConfig {
    fn default() -> Self {
        Self {
            radius_px: 75,
            mode: FlattenMode::Ratio,
            output_gain: 1.0,
        }
    }
}

/// Quantitative before/after background uniformity report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlattenStats {
    pub mode: FlattenMode,
    pub radius_px: u32,
    pub output_gain: f64,
    pub background_std_before: f64,
    pub background_std_after: f64,
    pub background_std_reduction_pct: f64,
    pub output_pixel_sha256: String,
}

fn box_blur_1pass_h(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let win = (2 * r + 1) as f64;
    let inv = 1.0 / win;
    for y in 0..h {
        let row = y * w;
        let mut sum = 0.0f64;
        for i in -(r as isize)..=(r as isize) {
            let xi = i.clamp(0, (w - 1) as isize) as usize;
            sum += src[row + xi] as f64;
        }
        dst[row] = (sum * inv) as f32;
        for x in 1..w {
            let add_x = (x + r).min(w - 1);
            let rem_x = x.saturating_sub(r + 1);
            sum += (src[row + add_x] as f64) - (src[row + rem_x] as f64);
            dst[row + x] = (sum * inv) as f32;
        }
    }
}

fn box_blur_1pass_v(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let win = (2 * r + 1) as f64;
    let inv = 1.0 / win;
    let mut col_sum = vec![0.0f64; w];
    for i in -(r as isize)..=(r as isize) {
        let yi = i.clamp(0, (h - 1) as isize) as usize;
        let row = yi * w;
        for x in 0..w {
            col_sum[x] += src[row + x] as f64;
        }
    }
    for x in 0..w {
        dst[x] = (col_sum[x] * inv) as f32;
    }
    for y in 1..h {
        let add_row = (y + r).min(h - 1) * w;
        let rem_row = y.saturating_sub(r + 1) * w;
        let dst_row = y * w;
        for x in 0..w {
            col_sum[x] += (src[add_row + x] as f64) - (src[rem_row + x] as f64);
            dst[dst_row + x] = (col_sum[x] * inv) as f32;
        }
    }
}

/// Exact `O(1)`-per-pixel separable 3-pass box blur (Gaussian approximation) with clamped borders.
pub fn box_blur_3pass_f32(src: &[f32], width: u32, height: u32, radius: u32) -> Vec<f32> {
    if radius == 0 || width <= 1 || height <= 1 {
        return src.to_vec();
    }
    let w = width as usize;
    let h = height as usize;
    let r = radius as usize;
    let mut cur = src.to_vec();
    let mut tmp = vec![0.0f32; w * h];
    for _ in 0..3 {
        box_blur_1pass_h(&cur, &mut tmp, w, h, r);
        box_blur_1pass_v(&tmp, &mut cur, w, h, r);
    }
    cur
}

fn slice_std(vals: &[f32]) -> f64 {
    let n = vals.len() as f64;
    if n <= 1.0 {
        return 0.0;
    }
    let mean = vals.iter().map(|&v| v as f64).sum::<f64>() / n;
    let var = vals
        .iter()
        .map(|&v| {
            let d = (v as f64) - mean;
            d * d
        })
        .sum::<f64>()
        / n;
    var.sqrt()
}

/// Flatten uneven illumination / fold exposure steps into a mid-gray-centered canonical raster.
pub fn flatten_illumination(
    img: &GrayImageU16,
    cfg: &FlattenConfig,
) -> Result<(GrayImageU16, FlattenStats)> {
    if cfg.radius_px == 0 {
        return Err(VisionError::InvalidParameter(
            "flatten radius_px must be >= 1".into(),
        ));
    }
    let norm: Vec<f32> = img.pixels.iter().map(|&p| (p as f32) / 65535.0).collect();
    let bg = box_blur_3pass_f32(&norm, img.width, img.height, cfg.radius_px);
    let bg_std_before = slice_std(&bg);

    let gain = cfg.output_gain as f32;
    let mut out_f = Vec::with_capacity(norm.len());
    for (&v, &b) in norm.iter().zip(bg.iter()) {
        let fv = match cfg.mode {
            FlattenMode::Ratio => {
                let denom = b.max(0.05);
                (0.5 + gain * ((v / denom) - 1.0) * 0.5).clamp(0.0, 1.0)
            }
            FlattenMode::Subtractive => (0.5 + gain * (v - b)).clamp(0.0, 1.0),
        };
        out_f.push(fv);
    }

    let bg_after = box_blur_3pass_f32(&out_f, img.width, img.height, cfg.radius_px);
    let bg_std_after = slice_std(&bg_after);
    let reduction_pct = if bg_std_before > 1e-9 {
        (1.0 - bg_std_after / bg_std_before) * 100.0
    } else {
        0.0
    };

    let pixels: Vec<u16> = out_f
        .iter()
        .map(|&v| (v * 65535.0).round().clamp(0.0, 65535.0) as u16)
        .collect();
    let out_img = GrayImageU16::new(img.width, img.height, pixels)?;
    let sha = out_img.canonical_pixel_sha256();
    Ok((
        out_img,
        FlattenStats {
            mode: cfg.mode,
            radius_px: cfg.radius_px,
            output_gain: cfg.output_gain,
            background_std_before: (bg_std_before * 100000.0).round() / 100000.0,
            background_std_after: (bg_std_after * 100000.0).round() / 100000.0,
            background_std_reduction_pct: (reduction_pct * 100.0).round() / 100.0,
            output_pixel_sha256: sha,
        },
    ))
}
