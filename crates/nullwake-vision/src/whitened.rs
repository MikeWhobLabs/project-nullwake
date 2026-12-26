//! Empirical film-grain PSD estimation, physical & non-parametric 2D PSF inversion,
//! noise-whitened Fourier likelihood, 1947 typeface identification, and Shannon channel capacity (M11A).

use std::f64::consts::PI;
use std::fs;
use std::path::Path;

use nullwake_research::{hash_json, is_valid_sha256_hex};
use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::error::{Result, VisionError};
use crate::fft2d::{
    convolve2d_same, fft2d_inplace, hann_2d_window, next_pow2, real_to_complex_padded, Complex64,
};
use crate::png::write_png_u8;
use crate::raster::{GrayImageU16, Rect};
use crate::score::{
    calibrate_forward_optics, parallel_map, scale_rect, summarize_null, AnchorCalibrationSpec,
    CalibratedOptics, NullDistributionStats, SlotHypothesisSpec,
};
use crate::typeface::{
    render_sharp_phrase_ink_with_width, render_sharp_single_char_ink_with_width, TypefaceFamily,
};

pub const OPTICS_BENCHMARK_SCHEMA_VERSION: &str = "1.0.0";

/// Empirical 2D film-grain / paper-texture noise Power Spectral Density estimated from blank margins.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoisePsdModel {
    pub tile_size: usize,
    pub work_downsample: u32,
    pub tile_count: usize,
    pub total_variance: f64,
    pub median_psd: f64,
    pub psd_floor: f64,
    pub low_freq_frac: f64,
    pub mid_freq_frac: f64,
    pub high_freq_frac: f64,
    #[serde(skip_serializing)]
    pub psd_2d: Vec<f64>,
}

impl NoisePsdModel {
    /// Bilinear lookup of `S_n(fx, fy)` at normalized cycles/working-pixel in `[-0.5, 0.5]`.
    #[inline]
    pub fn psd_at_freq(&self, fx: f64, fy: f64) -> f64 {
        let n = self.tile_size;
        if n == 0 || self.psd_2d.len() != n * n {
            return self.psd_floor.max(1e-12);
        }
        let nf = n as f64;
        let wx = (fx.rem_euclid(1.0)) * nf;
        let wy = (fy.rem_euclid(1.0)) * nf;
        let x0 = wx.floor() as usize % n;
        let y0 = wy.floor() as usize % n;
        let x1 = (x0 + 1) % n;
        let y1 = (y0 + 1) % n;
        let tx = wx - wx.floor();
        let ty = wy - wy.floor();
        let v00 = self.psd_2d[y0 * n + x0];
        let v10 = self.psd_2d[y0 * n + x1];
        let v01 = self.psd_2d[y1 * n + x0];
        let v11 = self.psd_2d[y1 * n + x1];
        let v0 = v00 + (v10 - v00) * tx;
        let v1 = v01 + (v11 - v01) * tx;
        (v0 + (v1 - v0) * ty).max(self.psd_floor)
    }

    /// Construct a flat white-noise PSD model for synthetic sanity tests or fallback.
    pub fn white(variance: f64, tile_size: usize, work_downsample: u32) -> Self {
        let v = variance.max(1e-10);
        Self {
            tile_size,
            work_downsample,
            tile_count: 1,
            total_variance: v,
            median_psd: v,
            psd_floor: 0.15 * v,
            low_freq_frac: 0.02,
            mid_freq_frac: 0.18,
            high_freq_frac: 0.80,
            psd_2d: vec![v; tile_size * tile_size],
        }
    }
}

/// 4-parameter physical optical PSF (defocus pillbox * linear motion blur * isotropic Gaussian MTF).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PhysicalPsfParams {
    pub defocus_radius_px: f64,
    pub motion_len_px: f64,
    pub motion_angle_deg: f64,
    pub mtf_sigma_px: f64,
}

impl Default for PhysicalPsfParams {
    fn default() -> Self {
        Self {
            defocus_radius_px: 1.5,
            motion_len_px: 0.0,
            motion_angle_deg: 0.0,
            mtf_sigma_px: 1.2,
        }
    }
}

/// Normalized 2D PSF kernel with effective second-moment ellipse summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PsfKernel2D {
    pub radius: usize,
    pub width: usize,
    pub height: usize,
    pub weights: Vec<f64>,
    pub effective_sigma_x: f64,
    pub effective_sigma_y: f64,
    pub effective_angle_deg: f64,
}

/// Score returned by exact Fourier noise-whitened matched filtering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WhitenedScore {
    pub raw_ncc: f64,
    pub whitened_r: f64,
    pub whitened_snr: f64,
    pub log_likelihood_gain: f64,
    pub fitted_alpha: f64,
    pub best_x_full: f64,
    pub best_y_full: f64,
}

/// Per-typeface fit & strict out-of-sample held-out cross-validation row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypefaceBenchmarkRow {
    pub family: String,
    pub pitch_px_work: f64,
    pub height_px_work: f64,
    #[serde(default)]
    pub width_ratio: f64,
    pub fit_anchor_raw_ncc: f64,
    pub fit_anchor_whitened_r: f64,
    pub fit_anchor_whitened_snr: f64,
    pub fit_anchor_alpha: f64,
    pub heldout_raw_ncc: f64,
    pub heldout_whitened_r: f64,
    pub heldout_whitened_snr: f64,
    pub physical_psf: PhysicalPsfParams,
}

/// Cross-validated comparison of PSF models on the winning typeface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PsfComparisonRow {
    pub psf_model: String,
    pub reg_lambda: Option<f64>,
    pub effective_sigma_x: f64,
    pub effective_sigma_y: f64,
    pub effective_angle_deg: f64,
    pub fit_anchor_raw_ncc: f64,
    pub fit_anchor_whitened_r: f64,
    pub fit_anchor_whitened_snr: f64,
    pub heldout_raw_ncc: f64,
    pub heldout_whitened_r: f64,
    pub heldout_whitened_snr: f64,
}

/// Side-by-side raw NCC vs. noise-whitened likelihood score for one validation phrase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhraseWhitenedCheck {
    pub hypothesis_id: String,
    pub family: String,
    pub text: String,
    pub raw_ncc: f64,
    pub raw_null_stats: NullDistributionStats,
    pub raw_z: f64,
    pub whitened_r: f64,
    pub whitened_snr: f64,
    pub whitened_null_stats: NullDistributionStats,
    pub whitened_z: f64,
    pub log_likelihood_gain: f64,
    pub best_x_full: f64,
    pub best_y_full: f64,
}

/// Exact Shannon information capacity diagnostic for isolated A-Z characters under measured optics+noise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelCapacityReport {
    pub alphabet_size: usize,
    pub trials: usize,
    pub isolated_char_accuracy: f64,
    pub mutual_information_bits: f64,
    pub max_possible_bits: f64,
    pub mean_nearest_neighbor_snr: f64,
    pub median_pairwise_snr: f64,
    pub top_confusable_pairs: Vec<(String, String, f64)>,
}

/// Pre-registered, digest-locked M11A optics benchmark specification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpticsBenchmarkSpec {
    pub schema_version: String,
    pub case_id: String,
    pub experiment_id: String,
    pub seed: u64,
    pub null_samples: usize,
    pub margin_boxes_left: Vec<Rect>,
    pub margin_boxes_right: Vec<Rect>,
    pub left_anchor: AnchorCalibrationSpec,
    pub right_anchor: AnchorCalibrationSpec,
    pub validation_slot: SlotHypothesisSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub untouched_test_slot: Option<SlotHypothesisSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec_digest: Option<String>,
}

impl OpticsBenchmarkSpec {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != OPTICS_BENCHMARK_SCHEMA_VERSION {
            return Err(VisionError::InvalidParameter(format!(
                "unsupported optics benchmark schema_version '{}'; expected '{}'",
                self.schema_version, OPTICS_BENCHMARK_SCHEMA_VERSION
            )));
        }
        if self.margin_boxes_left.is_empty() || self.margin_boxes_right.is_empty() {
            return Err(VisionError::InvalidParameter(
                "optics benchmark requires non-empty left and right margin_boxes".into(),
            ));
        }
        if self.left_anchor.text.trim().is_empty() || self.right_anchor.text.trim().is_empty() {
            return Err(VisionError::InvalidParameter(
                "optics benchmark anchors must be non-empty".into(),
            ));
        }
        if self.validation_slot.candidates.is_empty() {
            return Err(VisionError::InvalidParameter(
                "validation_slot requires at least one candidate".into(),
            ));
        }
        if self.null_samples < 10 {
            return Err(VisionError::InvalidParameter(
                "null_samples must be >= 10".into(),
            ));
        }
        if let Some(d) = &self.spec_digest {
            if !is_valid_sha256_hex(d) {
                return Err(VisionError::InvalidParameter(
                    "spec_digest is not valid 64-char lowercase hex SHA-256".into(),
                ));
            }
            let computed = self.compute_digest()?;
            if d != &computed {
                return Err(VisionError::InvalidParameter(format!(
                    "spec_digest mismatch: embedded={d}, computed={computed}"
                )));
            }
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.spec_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.spec_digest = None;
        self.validate()?;
        self.spec_digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = fs::read(path)?;
        let spec: Self = serde_json::from_slice(&bytes)?;
        spec.validate()?;
        Ok(spec)
    }
}

/// Complete single-scan M11A optics benchmark report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SingleScanOpticsReport {
    pub scan_label: String,
    pub width: u32,
    pub height: u32,
    pub scale_vs_all: f64,
    pub work_downsample: u32,
    pub left_noise_psd: NoisePsdModel,
    pub right_noise_psd: NoisePsdModel,
    pub left_anchor_cal: CalibratedOptics,
    pub right_anchor_cal: CalibratedOptics,
    pub typeface_benchmarks: Vec<TypefaceBenchmarkRow>,
    pub winning_typeface: String,
    #[serde(default)]
    pub winning_pitch_work: f64,
    #[serde(default)]
    pub winning_height_work: f64,
    #[serde(default)]
    pub winning_width_ratio: f64,
    #[serde(default)]
    pub winning_alpha: f64,
    #[serde(default)]
    pub anchor_residual_scale_kappa: f64,
    pub psf_comparisons: Vec<PsfComparisonRow>,
    pub winning_psf_model: String,
    pub physical_psf_kernel: PsfKernel2D,
    pub empirical_psf_kernel: PsfKernel2D,
    #[serde(default)]
    pub winning_psf_kernel: Option<PsfKernel2D>,
    pub validation_checks: Vec<PhraseWhitenedCheck>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub untouched_test_checks: Vec<PhraseWhitenedCheck>,
    pub channel_capacity: ChannelCapacityReport,
}

/// Full dual-scan M11A report across `All` and optional `LR`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DualScanOpticsReport {
    pub schema: String,
    pub case_id: String,
    pub experiment_id: String,
    pub spec_digest: String,
    pub all_scan: SingleScanOpticsReport,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_scan: Option<SingleScanOpticsReport>,
}

/// Extract positive ink deviation `patch_mean - px / 65535.0` from a cropped `GrayImageU16`.
pub fn image_to_ink_f64(img: &GrayImageU16) -> Vec<f64> {
    let n = img.pixels.len().max(1) as f64;
    let mean = img
        .pixels
        .iter()
        .map(|&p| (p as f64) / 65535.0)
        .sum::<f64>()
        / n;
    img.pixels
        .iter()
        .map(|&p| mean - (p as f64) / 65535.0)
        .collect()
}

fn zero_mean_in_place(buf: &mut [f64]) {
    if buf.is_empty() {
        return;
    }
    let m = buf.iter().sum::<f64>() / (buf.len() as f64);
    for v in buf.iter_mut() {
        *v -= m;
    }
}

/// Estimate 2D noise PSD from blank-paper margin boxes using Welch overlapping Hann tiles.
pub fn estimate_noise_psd(
    img: &GrayImageU16,
    margin_boxes: &[Rect],
    work_ds: u32,
    tile_size: usize,
) -> Result<NoisePsdModel> {
    let ts = next_pow2(tile_size.clamp(16, 128));
    let stride = (ts / 2).max(1);
    let win = hann_2d_window(ts, ts);
    let mut accum = vec![0.0f64; ts * ts];
    let mut tile_count = 0usize;
    let mut var_sum = 0.0f64;

    for &rect in margin_boxes {
        let ds_img = img.crop(rect)?.downsample_box(work_ds.max(1))?;
        let w = ds_img.width as usize;
        let h = ds_img.height as usize;
        if w < ts || h < ts {
            continue;
        }
        let norm: Vec<f64> = ds_img
            .pixels
            .iter()
            .map(|&p| (p as f64) / 65535.0)
            .collect();

        let mut y0 = 0usize;
        while y0 + ts <= h {
            let mut x0 = 0usize;
            while x0 + ts <= w {
                let mut tile = vec![0.0f64; ts * ts];
                let mut sum = 0.0f64;
                for ty in 0..ts {
                    let srow = (y0 + ty) * w + x0;
                    let drow = ty * ts;
                    for tx in 0..ts {
                        let v = norm[srow + tx];
                        tile[drow + tx] = v;
                        sum += v;
                    }
                }
                let mean = sum / ((ts * ts) as f64);
                let mut tv = 0.0f64;
                let mut cbuf = vec![Complex64::default(); ts * ts];
                for i in 0..(ts * ts) {
                    let d = tile[i] - mean;
                    tv += d * d;
                    cbuf[i] = Complex64::new(d * win[i], 0.0);
                }
                var_sum += tv / ((ts * ts) as f64);
                fft2d_inplace(&mut cbuf, ts, ts, false)?;
                let inv_n = 1.0 / ((ts * ts) as f64);
                for i in 0..(ts * ts) {
                    accum[i] += cbuf[i].norm_sq() * inv_n;
                }
                tile_count += 1;
                x0 += stride;
            }
            y0 += stride;
        }
    }

    if tile_count == 0 {
        return Err(VisionError::InvalidParameter(
            "no margin boxes were large enough for a single PSD FFT tile".into(),
        ));
    }

    let inv_t = 1.0 / (tile_count as f64);
    for v in &mut accum {
        *v *= inv_t;
    }
    let total_var = var_sum * inv_t;

    // Gentle 3x3 wrap-around frequency smoothing (excluding DC bin).
    let mut smoothed = accum.clone();
    for y in 0..ts {
        for x in 0..ts {
            if x == 0 && y == 0 {
                continue;
            }
            let mut s = 0.0;
            let mut cnt = 0.0;
            for dy in -1isize..=1 {
                for dx in -1isize..=1 {
                    let nx = (x as isize + dx).rem_euclid(ts as isize) as usize;
                    let ny = (y as isize + dy).rem_euclid(ts as isize) as usize;
                    if nx == 0 && ny == 0 {
                        continue;
                    }
                    let wt = if dx == 0 && dy == 0 { 2.0 } else { 1.0 };
                    s += accum[ny * ts + nx] * wt;
                    cnt += wt;
                }
            }
            smoothed[y * ts + x] = s / cnt;
        }
    }
    // Set DC bin to neighbor average so lookup near zero never sees zero.
    smoothed[0] = 0.25 * (smoothed[1] + smoothed[ts - 1] + smoothed[ts] + smoothed[(ts - 1) * ts]);

    let mut non_dc: Vec<f64> = smoothed.iter().copied().skip(1).collect();
    non_dc.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_psd = non_dc[non_dc.len() / 2].max(1e-12);
    let psd_floor = (0.15 * median_psd).max(1e-12);

    // Band energy fractions (`low <= 0.08`, `0.08 < mid <= 0.25`, `high > 0.25` cyc/work-px).
    let mut e_low = 0.0;
    let mut e_mid = 0.0;
    let mut e_high = 0.0;
    for y in 0..ts {
        let fy = if y <= ts / 2 {
            (y as f64) / (ts as f64)
        } else {
            ((y as f64) - (ts as f64)) / (ts as f64)
        };
        for x in 0..ts {
            if x == 0 && y == 0 {
                continue;
            }
            let fx = if x <= ts / 2 {
                (x as f64) / (ts as f64)
            } else {
                ((x as f64) - (ts as f64)) / (ts as f64)
            };
            let r = (fx * fx + fy * fy).sqrt();
            let p = smoothed[y * ts + x];
            if r <= 0.08 {
                e_low += p;
            } else if r <= 0.25 {
                e_mid += p;
            } else {
                e_high += p;
            }
        }
    }
    let e_tot = (e_low + e_mid + e_high).max(1e-12);

    Ok(NoisePsdModel {
        tile_size: ts,
        work_downsample: work_ds.max(1),
        tile_count,
        total_variance: total_var,
        median_psd,
        psd_floor,
        low_freq_frac: (e_low / e_tot * 10000.0).round() / 10000.0,
        mid_freq_frac: (e_mid / e_tot * 10000.0).round() / 10000.0,
        high_freq_frac: (e_high / e_tot * 10000.0).round() / 10000.0,
        psd_2d: smoothed,
    })
}

fn kernel_stats(radius: usize, weights: Vec<f64>) -> PsfKernel2D {
    let w = 2 * radius + 1;
    let sum: f64 = weights.iter().sum();
    let norm: Vec<f64> = if sum > 1e-12 {
        weights.iter().map(|&v| v / sum).collect()
    } else {
        let mut d = vec![0.0; w * w];
        d[radius * w + radius] = 1.0;
        d
    };
    let c = radius as f64;
    let mut mx = 0.0;
    let mut my = 0.0;
    for y in 0..w {
        for x in 0..w {
            let wt = norm[y * w + x];
            mx += wt * (x as f64 - c);
            my += wt * (y as f64 - c);
        }
    }
    let mut cxx = 0.0;
    let mut cyy = 0.0;
    let mut cxy = 0.0;
    for y in 0..w {
        let dy = (y as f64 - c) - my;
        for x in 0..w {
            let dx = (x as f64 - c) - mx;
            let wt = norm[y * w + x];
            cxx += wt * dx * dx;
            cyy += wt * dy * dy;
            cxy += wt * dx * dy;
        }
    }
    let trace = cxx + cyy;
    let disc = ((cxx - cyy).powi(2) + 4.0 * cxy * cxy).sqrt();
    let l1 = (0.5 * (trace + disc)).max(0.0);
    let l2 = (0.5 * (trace - disc)).max(0.0);
    let angle = 0.5 * (2.0 * cxy).atan2(cxx - cyy).to_degrees();
    PsfKernel2D {
        radius,
        width: w,
        height: w,
        weights: norm,
        effective_sigma_x: (l1.sqrt() * 1000.0).round() / 1000.0,
        effective_sigma_y: (l2.sqrt() * 1000.0).round() / 1000.0,
        effective_angle_deg: (angle * 100.0).round() / 100.0,
    }
}

/// Render a 4-parameter physical PSF: pillbox defocus * linear motion blur * Gaussian MTF.
pub fn render_physical_psf(params: &PhysicalPsfParams, radius: usize) -> PsfKernel2D {
    let w = 2 * radius + 1;
    let c = radius as f64;
    let def_r = params.defocus_radius_px.max(0.0);
    let mot_l = params.motion_len_px.max(0.0);
    let th = params.motion_angle_deg.to_radians();
    let dx_m = th.cos();
    let dy_m = th.sin();
    let mtf_s = params.mtf_sigma_px.max(0.0);

    // 1. Supersampled circular pillbox disc (4x4 per pixel).
    let mut disc = vec![0.0f64; w * w];
    if def_r < 0.2 {
        disc[radius * w + radius] = 1.0;
    } else {
        let mut s = 0.0;
        for y in 0..w {
            for x in 0..w {
                let mut hit = 0.0;
                for sy in 0..4 {
                    let py = (y as f64) + (sy as f64 + 0.5) / 4.0 - 0.5 - c;
                    for sx in 0..4 {
                        let px = (x as f64) + (sx as f64 + 0.5) / 4.0 - 0.5 - c;
                        if px * px + py * py <= def_r * def_r {
                            hit += 1.0;
                        }
                    }
                }
                disc[y * w + x] = hit / 16.0;
                s += disc[y * w + x];
            }
        }
        if s > 1e-12 {
            for v in &mut disc {
                *v /= s;
            }
        } else {
            disc[radius * w + radius] = 1.0;
        }
    }

    // 2. Linear motion-blur segment kernel.
    let mut mot = vec![0.0f64; w * w];
    if mot_l < 0.2 {
        mot[radius * w + radius] = 1.0;
    } else {
        let samples = (mot_l * 6.0).ceil().max(8.0) as usize;
        for i in 0..=samples {
            let t = ((i as f64) / (samples as f64) - 0.5) * mot_l;
            let fx = c + t * dx_m;
            let fy = c + t * dy_m;
            let x0 = fx.floor() as isize;
            let y0 = fy.floor() as isize;
            let ax = fx - (x0 as f64);
            let ay = fy - (y0 as f64);
            for (oy, wy) in [(y0, 1.0 - ay), (y0 + 1, ay)] {
                if oy < 0 || oy >= w as isize {
                    continue;
                }
                for (ox, wx) in [(x0, 1.0 - ax), (x0 + 1, ax)] {
                    if ox < 0 || ox >= w as isize {
                        continue;
                    }
                    mot[(oy as usize) * w + (ox as usize)] += wx * wy;
                }
            }
        }
        let s: f64 = mot.iter().sum();
        if s > 1e-12 {
            for v in &mut mot {
                *v /= s;
            }
        }
    }

    // Convolve disc * motion.
    let mut combined = convolve2d_same(&disc, w, w, &mot, w, w);

    // 3. Convolve with isotropic Gaussian MTF.
    if mtf_s >= 0.15 {
        let mut g = vec![0.0f64; w * w];
        let inv = 1.0 / (2.0 * mtf_s * mtf_s);
        let mut gs = 0.0;
        for y in 0..w {
            let dy = (y as f64) - c;
            for x in 0..w {
                let dx = (x as f64) - c;
                let v = (-(dx * dx + dy * dy) * inv).exp();
                g[y * w + x] = v;
                gs += v;
            }
        }
        if gs > 1e-12 {
            for v in &mut g {
                *v /= gs;
            }
            combined = convolve2d_same(&combined, w, w, &g, w, w);
        }
    }

    kernel_stats(radius, combined)
}

/// Build an anisotropic Gaussian kernel for apples-to-apples M10C/M10D baseline comparison.
pub fn render_gaussian_psf(sx: f64, sy: f64, radius: usize) -> PsfKernel2D {
    let w = 2 * radius + 1;
    let c = radius as f64;
    let sxx = sx.max(0.2);
    let syy = sy.max(0.2);
    let mut g = vec![0.0f64; w * w];
    for y in 0..w {
        let dy = (y as f64) - c;
        for x in 0..w {
            let dx = (x as f64) - c;
            g[y * w + x] = (-0.5 * ((dx / sxx).powi(2) + (dy / syy).powi(2))).exp();
        }
    }
    kernel_stats(radius, g)
}

/// Solve for a non-parametric 2D PSF kernel `K(x,y)` via noise-whitened Wiener/Tikhonov deconvolution.
pub fn solve_nonparametric_psf(
    obs_ink: &[f64],
    sharp_ink: &[f64],
    w: usize,
    h: usize,
    psd: &NoisePsdModel,
    radius: usize,
    reg_lambda: f64,
) -> Result<PsfKernel2D> {
    let fw = next_pow2(w + 2 * radius);
    let fh = next_pow2(h + 2 * radius);
    let mut y0 = obs_ink.to_vec();
    let mut x0 = sharp_ink.to_vec();
    zero_mean_in_place(&mut y0);
    zero_mean_in_place(&mut x0);

    let mut y_fft = real_to_complex_padded(&y0, w, h, fw, fh);
    let mut x_fft = real_to_complex_padded(&x0, w, h, fw, fh);
    fft2d_inplace(&mut y_fft, fw, fh, false)?;
    fft2d_inplace(&mut x_fft, fw, fh, false)?;

    // Scale-invariant mean whitened signal power for dimensionless `reg_lambda`.
    let mut sum_xw = 0.0;
    let mut count = 0usize;
    for ky in 0..fh {
        let fy = if ky <= fh / 2 {
            (ky as f64) / (fh as f64)
        } else {
            ((ky as f64) - (fh as f64)) / (fh as f64)
        };
        for kx in 0..fw {
            if kx == 0 && ky == 0 {
                continue;
            }
            let fx = if kx <= fw / 2 {
                (kx as f64) / (fw as f64)
            } else {
                ((kx as f64) - (fw as f64)) / (fw as f64)
            };
            let sn = psd.psd_at_freq(fx, fy);
            sum_xw += x_fft[ky * fw + kx].norm_sq() / sn;
            count += 1;
        }
    }
    let mean_xw = (sum_xw / (count.max(1) as f64)).max(1e-12);

    let mut k_fft = vec![Complex64::default(); fw * fh];
    for ky in 0..fh {
        let fy = if ky <= fh / 2 {
            (ky as f64) / (fh as f64)
        } else {
            ((ky as f64) - (fh as f64)) / (fh as f64)
        };
        for kx in 0..fw {
            if kx == 0 && ky == 0 {
                continue;
            }
            let fx = if kx <= fw / 2 {
                (kx as f64) / (fw as f64)
            } else {
                ((kx as f64) - (fw as f64)) / (fw as f64)
            };
            let f2 = fx * fx + fy * fy;
            let sn = psd.psd_at_freq(fx, fy);
            let idx = ky * fw + kx;
            let xf = x_fft[idx];
            let yf = y_fft[idx];
            let num = (xf.conj() * yf).scale(1.0 / sn);
            let den = (xf.norm_sq() / sn) + reg_lambda.max(1e-4) * mean_xw * (1.0 + 16.0 * f2);
            k_fft[idx] = num.scale(1.0 / den);
        }
    }
    fft2d_inplace(&mut k_fft, fw, fh, true)?;

    let kw = 2 * radius + 1;
    let mut weights = vec![0.0f64; kw * kw];
    for dy in 0..kw {
        let wy = ((dy as isize) - (radius as isize)).rem_euclid(fh as isize) as usize;
        for dx in 0..kw {
            let wx = ((dx as isize) - (radius as isize)).rem_euclid(fw as isize) as usize;
            weights[dy * kw + dx] = k_fft[wy * fw + wx].re.max(0.0);
        }
    }
    Ok(kernel_stats(radius, weights))
}

/// Precomputed FFT-whitened observation patch for fast O(N log N) matched-filter template scoring.
pub struct WhitenedPatchContext {
    pub pw: usize,
    pub ph: usize,
    pub fft_w: usize,
    pub fft_h: usize,
    pub patch_ink: Vec<f64>,
    y_whitened_fft: Vec<Complex64>,
}

impl WhitenedPatchContext {
    pub fn new(
        patch_ink: Vec<f64>,
        pw: usize,
        ph: usize,
        max_tpl_w: usize,
        max_tpl_h: usize,
        psd: &NoisePsdModel,
    ) -> Result<Self> {
        let fft_w = next_pow2(pw + max_tpl_w.max(1));
        let fft_h = next_pow2(ph + max_tpl_h.max(1));
        let mut zm = patch_ink.clone();
        zero_mean_in_place(&mut zm);
        let mut y_fft = real_to_complex_padded(&zm, pw, ph, fft_w, fft_h);
        fft2d_inplace(&mut y_fft, fft_w, fft_h, false)?;

        for ky in 0..fft_h {
            let fy = if ky <= fft_h / 2 {
                (ky as f64) / (fft_h as f64)
            } else {
                ((ky as f64) - (fft_h as f64)) / (fft_h as f64)
            };
            for kx in 0..fft_w {
                if kx == 0 && ky == 0 {
                    y_fft[0] = Complex64::default();
                    continue;
                }
                let fx = if kx <= fft_w / 2 {
                    (kx as f64) / (fft_w as f64)
                } else {
                    ((kx as f64) - (fft_w as f64)) / (fft_w as f64)
                };
                let inv_sn = 1.0 / psd.psd_at_freq(fx, fy);
                let idx = ky * fft_w + kx;
                y_fft[idx] = y_fft[idx].scale(inv_sn);
            }
        }

        Ok(Self {
            pw,
            ph,
            fft_w,
            fft_h,
            patch_ink,
            y_whitened_fft: y_fft,
        })
    }

    /// Evaluate exact noise-whitened matched filter across `[x_min..=x_max, y_min..=y_max]`.
    pub fn match_template(
        &self,
        tpl_ink: &[f64],
        tw: usize,
        th: usize,
        psd: &NoisePsdModel,
        x_min: usize,
        x_max: usize,
        y_min: usize,
        y_max: usize,
    ) -> Result<(WhitenedScore, usize, usize)> {
        if tw >= self.pw || th >= self.ph || tw == 0 || th == 0 {
            return Ok((
                WhitenedScore {
                    raw_ncc: -1.0,
                    whitened_r: -1.0,
                    whitened_snr: 0.0,
                    log_likelihood_gain: 0.0,
                    fitted_alpha: 0.0,
                    best_x_full: 0.0,
                    best_y_full: 0.0,
                },
                0,
                0,
            ));
        }
        let mut tz = tpl_ink.to_vec();
        zero_mean_in_place(&mut tz);
        let mut m_fft = real_to_complex_padded(&tz, tw, th, self.fft_w, self.fft_h);
        fft2d_inplace(&mut m_fft, self.fft_w, self.fft_h, false)?;

        let mut corr = vec![Complex64::default(); self.fft_w * self.fft_h];
        for i in 0..(self.fft_w * self.fft_h) {
            corr[i] = self.y_whitened_fft[i] * m_fft[i].conj();
        }
        fft2d_inplace(&mut corr, self.fft_w, self.fft_h, true)?;

        let lim_x = self.pw - tw;
        let lim_y = self.ph - th;
        let x0 = x_min.min(lim_x);
        let x1 = x_max.min(lim_x);
        let y0 = y_min.min(lim_y);
        let y1 = y_max.min(lim_y);

        let mut best_dot = f64::NEG_INFINITY;
        let mut bx = x0;
        let mut by = y0;
        for y in y0..=y1 {
            let row = y * self.fft_w;
            for x in x0..=x1 {
                let v = corr[row + x].re;
                if v > best_dot {
                    best_dot = v;
                    bx = x;
                    by = y;
                }
            }
        }

        // Exact local sub-patch whitening metrics at `(bx, by)`.
        let mut sub = vec![0.0f64; tw * th];
        for ty in 0..th {
            let srow = (by + ty) * self.pw + bx;
            let drow = ty * tw;
            sub[drow..drow + tw].copy_from_slice(&self.patch_ink[srow..srow + tw]);
        }
        zero_mean_in_place(&mut sub);

        let mut num_raw = 0.0;
        let mut ss_raw = 0.0;
        let mut tt_raw = 0.0;
        for i in 0..(tw * th) {
            num_raw += sub[i] * tz[i];
            ss_raw += sub[i] * sub[i];
            tt_raw += tz[i] * tz[i];
        }
        let raw_ncc = if ss_raw > 1e-12 && tt_raw > 1e-12 {
            (num_raw / (ss_raw * tt_raw).sqrt()).clamp(-1.0, 1.0)
        } else {
            0.0
        };

        let score = compute_local_whitened_stats(&sub, &tz, tw, th, psd)?;
        Ok((
            WhitenedScore {
                raw_ncc: (raw_ncc * 100000.0).round() / 100000.0,
                whitened_r: score.whitened_r,
                whitened_snr: score.whitened_snr,
                log_likelihood_gain: score.log_likelihood_gain,
                fitted_alpha: score.fitted_alpha,
                best_x_full: bx as f64,
                best_y_full: by as f64,
            },
            bx,
            by,
        ))
    }
}

/// Exact Parseval-consistent whitened correlation, fitted contrast `alpha`, and SNR on aligned `(w, h)` arrays.
pub fn compute_local_whitened_stats(
    obs_zm: &[f64],
    tpl_zm: &[f64],
    w: usize,
    h: usize,
    psd: &NoisePsdModel,
) -> Result<WhitenedScore> {
    let fw = next_pow2(w);
    let fh = next_pow2(h);
    let mut yf = real_to_complex_padded(obs_zm, w, h, fw, fh);
    let mut mf = real_to_complex_padded(tpl_zm, w, h, fw, fh);
    fft2d_inplace(&mut yf, fw, fh, false)?;
    fft2d_inplace(&mut mf, fw, fh, false)?;

    let inv_n = 1.0 / ((fw * fh) as f64);
    let mut dot_w = 0.0;
    let mut e_obs_w = 0.0;
    let mut e_tpl_w = 0.0;
    let mut num_raw = 0.0;
    let mut ss_raw = 0.0;
    let mut tt_raw = 0.0;
    for i in 0..(w * h) {
        num_raw += obs_zm[i] * tpl_zm[i];
        ss_raw += obs_zm[i] * obs_zm[i];
        tt_raw += tpl_zm[i] * tpl_zm[i];
    }
    let raw_ncc = if ss_raw > 1e-12 && tt_raw > 1e-12 {
        (num_raw / (ss_raw * tt_raw).sqrt()).clamp(-1.0, 1.0)
    } else {
        0.0
    };

    for ky in 0..fh {
        let fy = if ky <= fh / 2 {
            (ky as f64) / (fh as f64)
        } else {
            ((ky as f64) - (fh as f64)) / (fh as f64)
        };
        for kx in 0..fw {
            if kx == 0 && ky == 0 {
                continue;
            }
            let fx = if kx <= fw / 2 {
                (kx as f64) / (fw as f64)
            } else {
                ((kx as f64) - (fw as f64)) / (fw as f64)
            };
            let inv_sn = 1.0 / psd.psd_at_freq(fx, fy);
            let idx = ky * fw + kx;
            let yv = yf[idx];
            let mv = mf[idx];
            dot_w += (yv.re * mv.re + yv.im * mv.im) * inv_sn * inv_n;
            e_obs_w += yv.norm_sq() * inv_sn * inv_n;
            e_tpl_w += mv.norm_sq() * inv_sn * inv_n;
        }
    }

    let whitened_r = if e_obs_w > 1e-12 && e_tpl_w > 1e-12 {
        (dot_w / (e_obs_w * e_tpl_w).sqrt()).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let fitted_alpha = if e_tpl_w > 1e-12 {
        (dot_w / e_tpl_w).max(0.0)
    } else {
        0.0
    };
    let llr = if e_tpl_w > 1e-12 {
        0.5 * dot_w.max(0.0).powi(2) / e_tpl_w
    } else {
        0.0
    };
    let snr = (2.0 * llr).sqrt();
    Ok(WhitenedScore {
        raw_ncc: (raw_ncc * 100000.0).round() / 100000.0,
        whitened_r: (whitened_r * 100000.0).round() / 100000.0,
        whitened_snr: (snr * 1000.0).round() / 1000.0,
        log_likelihood_gain: (llr * 1000.0).round() / 1000.0,
        fitted_alpha: (fitted_alpha * 100000.0).round() / 100000.0,
        best_x_full: 0.0,
        best_y_full: 0.0,
    })
}

/// Evaluate exact `26x26` isolated-letter Shannon channel capacity under measured optics + colored noise.
pub fn compute_channel_capacity(
    family: TypefaceFamily,
    kernel: &PsfKernel2D,
    pitch_px: f64,
    height_px: f64,
    alpha: f64,
    psd: &NoisePsdModel,
    trials: usize,
    seed: u64,
) -> Result<ChannelCapacityReport> {
    const ALPHA: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let k_n = ALPHA.len();
    let pad = kernel.radius.max(2);
    let eff_alpha = alpha.max(1e-4);

    let mut templates = Vec::with_capacity(k_n);
    let mut cw = 0usize;
    let mut ch = 0usize;
    for &b in ALPHA {
        let (tw, th, sharp) = render_sharp_single_char_ink_with_width(
            b as char,
            family,
            pitch_px,
            height_px,
            family.style().width_scale,
            pad,
            pad,
        );
        cw = tw as usize;
        ch = th as usize;
        let blurred = convolve2d_same(&sharp, cw, ch, &kernel.weights, kernel.width, kernel.height);
        let mut zm: Vec<f64> = blurred.iter().map(|&v| v * eff_alpha).collect();
        zero_mean_in_place(&mut zm);
        templates.push(zm);
    }

    let fw = next_pow2(cw);
    let fh = next_pow2(ch);
    let n_fft = (fw * fh) as f64;
    let inv_n = 1.0 / n_fft;

    let mut sn_grid = vec![psd.psd_floor; fw * fh];
    let mut sqrt_sn = vec![0.0f64; fw * fh];
    let mut inv_sn = vec![0.0f64; fw * fh];
    for ky in 0..fh {
        let fy = if ky <= fh / 2 {
            (ky as f64) / (fh as f64)
        } else {
            ((ky as f64) - (fh as f64)) / (fh as f64)
        };
        for kx in 0..fw {
            if kx == 0 && ky == 0 {
                continue;
            }
            let fx = if kx <= fw / 2 {
                (kx as f64) / (fw as f64)
            } else {
                ((kx as f64) - (fw as f64)) / (fw as f64)
            };
            let sn = psd.psd_at_freq(fx, fy);
            let idx = ky * fw + kx;
            sn_grid[idx] = sn;
            sqrt_sn[idx] = sn.sqrt();
            inv_sn[idx] = 1.0 / sn;
        }
    }

    let mut m_ffts = Vec::with_capacity(k_n);
    for tpl in &templates {
        let mut buf = real_to_complex_padded(tpl, cw, ch, fw, fh);
        fft2d_inplace(&mut buf, fw, fh, false)?;
        buf[0] = Complex64::default();
        m_ffts.push(buf);
    }

    // Exact 26x26 whitened Gram matrix.
    let mut gram = vec![vec![0.0f64; k_n]; k_n];
    for i in 0..k_n {
        for j in i..k_n {
            let mut g = 0.0;
            for f in 1..(fw * fh) {
                let a = m_ffts[i][f];
                let b = m_ffts[j][f];
                g += (a.re * b.re + a.im * b.im) * inv_sn[f] * inv_n;
            }
            gram[i][j] = g;
            gram[j][i] = g;
        }
    }

    let mut nn_snrs = Vec::with_capacity(k_n);
    let mut pair_snrs = Vec::new();
    let mut conf_pairs = Vec::new();
    for i in 0..k_n {
        let mut best_d = f64::INFINITY;
        for j in 0..k_n {
            if i == j {
                continue;
            }
            let d = (gram[i][i] + gram[j][j] - 2.0 * gram[i][j]).max(0.0).sqrt();
            if d < best_d {
                best_d = d;
            }
            if j > i {
                pair_snrs.push(d);
                conf_pairs.push((
                    (ALPHA[i] as char).to_string(),
                    (ALPHA[j] as char).to_string(),
                    (d * 1000.0).round() / 1000.0,
                ));
            }
        }
        nn_snrs.push(best_d);
    }
    pair_snrs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    conf_pairs.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
    conf_pairs.truncate(10);

    // Monte Carlo exact ML decoder in Fourier whitened space using exact spectrum noise realizations.
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut conf_mat = vec![vec![0usize; k_n]; k_n];
    let mut correct = 0usize;
    let total_trials = trials.max(260);
    let mut w_buf = vec![Complex64::default(); fw * fh];
    let mut y_buf = vec![Complex64::default(); fw * fh];

    for t in 0..total_trials {
        let true_idx = t % k_n;
        // Generate real standard-normal spatial white noise via Box-Muller -> Hermitian FFT spectrum.
        let n_pix = fw * fh;
        let mut p = 0usize;
        while p < n_pix {
            let u1 = rng.gen::<f64>().max(1e-12);
            let u2 = rng.gen::<f64>();
            let mag = (-2.0 * u1.ln()).sqrt();
            let ang = 2.0 * PI * u2;
            w_buf[p] = Complex64::new(mag * ang.cos(), 0.0);
            if p + 1 < n_pix {
                w_buf[p + 1] = Complex64::new(mag * ang.sin(), 0.0);
            }
            p += 2;
        }
        fft2d_inplace(&mut w_buf, fw, fh, false)?;
        for f in 1..n_pix {
            y_buf[f] = m_ffts[true_idx][f] + w_buf[f].scale(sqrt_sn[f]);
        }
        y_buf[0] = Complex64::default();

        let mut best_j = 0usize;
        let mut best_score = f64::NEG_INFINITY;
        for j in 0..k_n {
            let mut dot = 0.0;
            let mj = &m_ffts[j];
            for f in 1..n_pix {
                let yv = y_buf[f];
                let mv = mj[f];
                dot += (yv.re * mv.re + yv.im * mv.im) * inv_sn[f];
            }
            let sc = dot * inv_n - 0.5 * gram[j][j];
            if sc > best_score {
                best_score = sc;
                best_j = j;
            }
        }
        conf_mat[true_idx][best_j] += 1;
        if best_j == true_idx {
            correct += 1;
        }
    }

    // Exact empirical Mutual Information I(C; C_hat) in bits.
    let tf = total_trials as f64;
    let mut p_hat = vec![0.0f64; k_n];
    for j in 0..k_n {
        p_hat[j] = (0..k_n).map(|i| conf_mat[i][j]).sum::<usize>() as f64 / tf;
    }
    let mut mi = 0.0;
    for i in 0..k_n {
        let row_sum = conf_mat[i].iter().sum::<usize>() as f64;
        if row_sum <= 0.0 {
            continue;
        }
        let p_i = row_sum / tf;
        for j in 0..k_n {
            let c_ij = conf_mat[i][j] as f64;
            if c_ij <= 0.0 || p_hat[j] <= 0.0 {
                continue;
            }
            let p_ij = c_ij / tf;
            mi += p_ij * (p_ij / (p_i * p_hat[j])).log2();
        }
    }

    Ok(ChannelCapacityReport {
        alphabet_size: k_n,
        trials: total_trials,
        isolated_char_accuracy: ((correct as f64 / tf) * 10000.0).round() / 10000.0,
        mutual_information_bits: (mi.max(0.0) * 1000.0).round() / 1000.0,
        max_possible_bits: ((k_n as f64).log2() * 1000.0).round() / 1000.0,
        mean_nearest_neighbor_snr: ((nn_snrs.iter().sum::<f64>() / k_n as f64) * 1000.0).round()
            / 1000.0,
        median_pairwise_snr: (pair_snrs[pair_snrs.len() / 2] * 1000.0).round() / 1000.0,
        top_confusable_pairs: conf_pairs,
    })
}

fn save_kernel_png(path: &Path, kernel: &PsfKernel2D, scale: usize) -> Result<()> {
    let max_w = kernel
        .weights
        .iter()
        .copied()
        .fold(0.0f64, f64::max)
        .max(1e-12);
    let ow = kernel.width * scale;
    let oh = kernel.height * scale;
    let mut pixels = vec![0u8; ow * oh];
    for y in 0..kernel.height {
        for x in 0..kernel.width {
            let v = ((kernel.weights[y * kernel.width + x] / max_w).clamp(0.0, 1.0) * 255.0).round()
                as u8;
            for sy in 0..scale {
                for sx in 0..scale {
                    pixels[(y * scale + sy) * ow + (x * scale + sx)] = v;
                }
            }
        }
    }
    write_png_u8(path, ow as u32, oh as u32, &pixels)
}

fn save_psd_log_png(path: &Path, psd: &NoisePsdModel, scale: usize) -> Result<()> {
    let n = psd.tile_size;
    let mut vals = vec![0.0f64; n * n];
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    for y in 0..n {
        let sy = (y + n / 2) % n;
        for x in 0..n {
            let sx = (x + n / 2) % n;
            let lv = psd.psd_2d[sy * n + sx].max(1e-12).ln();
            vals[y * n + x] = lv;
            if lv < min_v {
                min_v = lv;
            }
            if lv > max_v {
                max_v = lv;
            }
        }
    }
    let span = (max_v - min_v).max(1e-6);
    let on = n * scale;
    let mut pixels = vec![0u8; on * on];
    for y in 0..n {
        for x in 0..n {
            let v = (((vals[y * n + x] - min_v) / span).clamp(0.0, 1.0) * 255.0).round() as u8;
            for sy in 0..scale {
                for sx in 0..scale {
                    pixels[(y * scale + sy) * on + (x * scale + sx)] = v;
                }
            }
        }
    }
    write_png_u8(path, on as u32, on as u32, &pixels)
}

fn save_anchor_fit_png(
    path: &Path,
    obs_sub: &[f64],
    model_sub: &[f64],
    w: usize,
    h: usize,
) -> Result<()> {
    let out_h = h * 3 + 4;
    let mut pixels = vec![128u8; w * out_h];
    let to_u8 = |arr: &[f64]| -> Vec<u8> {
        let min_v = arr.iter().copied().fold(f64::INFINITY, f64::min);
        let max_v = arr.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let span = (max_v - min_v).max(1e-6);
        arr.iter()
            .map(|&v| ((1.0 - (v - min_v) / span).clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect()
    };
    let res: Vec<f64> = obs_sub
        .iter()
        .zip(model_sub.iter())
        .map(|(&o, &m)| o - m)
        .collect();
    let r0 = to_u8(obs_sub);
    let r1 = to_u8(model_sub);
    let r2 = to_u8(&res);
    for y in 0..h {
        pixels[y * w..(y + 1) * w].copy_from_slice(&r0[y * w..(y + 1) * w]);
        let y1 = h + 2 + y;
        pixels[y1 * w..(y1 + 1) * w].copy_from_slice(&r1[y * w..(y + 1) * w]);
        let y2 = 2 * h + 4 + y;
        pixels[y2 * w..(y2 + 1) * w].copy_from_slice(&r2[y * w..(y + 1) * w]);
    }
    write_png_u8(path, w as u32, out_h as u32, &pixels)
}

fn fit_typeface_geometry_and_psf(
    obs_ctx: &WhitenedPatchContext,
    anchor_text: &str,
    family: TypefaceFamily,
    base_pitch_w: f64,
    base_height_w: f64,
    slope: f64,
    radius: usize,
    psd: &NoisePsdModel,
    search_x: (usize, usize),
    search_y: (usize, usize),
) -> Result<(
    f64,
    f64,
    f64,
    PhysicalPsfParams,
    PsfKernel2D,
    WhitenedScore,
    usize,
    usize,
    Vec<f64>,
    usize,
    usize,
)> {
    // Stage 1: Per-typeface geometry fit (pitch, height, width_ratio) using moderate Gaussian PSF.
    let init_k = render_physical_psf(
        &PhysicalPsfParams {
            defocus_radius_px: 2.5,
            motion_len_px: 0.0,
            motion_angle_deg: 0.0,
            mtf_sigma_px: 1.5,
        },
        radius,
    );
    let mut best_pitch = base_pitch_w;
    let mut best_height = base_height_w;
    let mut best_wr = family.style().width_scale;
    let mut best_geo_snr = f64::NEG_INFINITY;
    let mut best_xy = (search_x.0, search_y.0);

    for &ps in &[0.94, 0.97, 1.00, 1.03, 1.06] {
        for &hs in &[0.85, 0.95, 1.05, 1.15] {
            for &wr in &[0.58, 0.70, 0.82] {
                let p_try = (base_pitch_w * ps).max(3.5);
                let h_try = (base_height_w * hs).max(4.5);
                let (sw, sh, sh_ink) = render_sharp_phrase_ink_with_width(
                    anchor_text,
                    family,
                    p_try,
                    h_try,
                    wr,
                    radius,
                    radius,
                    slope,
                );
                let bl = convolve2d_same(
                    &sh_ink,
                    sw as usize,
                    sh as usize,
                    &init_k.weights,
                    init_k.width,
                    init_k.height,
                );
                let (sc, bx, by) = obs_ctx.match_template(
                    &bl,
                    sw as usize,
                    sh as usize,
                    psd,
                    search_x.0,
                    search_x.1,
                    search_y.0,
                    search_y.1,
                )?;
                if sc.whitened_snr > best_geo_snr {
                    best_geo_snr = sc.whitened_snr;
                    best_pitch = p_try;
                    best_height = h_try;
                    best_wr = wr;
                    best_xy = (bx, by);
                }
            }
        }
    }

    // Fine geometry refinement around the per-typeface coarse peak.
    for &(dp_f, dh_f, dw) in &[(0.02, 0.05, 0.05), (0.01, 0.025, 0.025)] {
        let dp = base_pitch_w * dp_f;
        let dh = base_height_w * dh_f;
        let cands = [
            (best_pitch + dp, best_height, best_wr),
            ((best_pitch - dp).max(3.5), best_height, best_wr),
            (best_pitch, best_height + dh, best_wr),
            (best_pitch, (best_height - dh).max(4.5), best_wr),
            (best_pitch, best_height, (best_wr + dw).min(0.88)),
            (best_pitch, best_height, (best_wr - dw).max(0.50)),
        ];
        for (p_try, h_try, wr_try) in cands {
            let (sw, sh, sh_ink) = render_sharp_phrase_ink_with_width(
                anchor_text,
                family,
                p_try,
                h_try,
                wr_try,
                radius,
                radius,
                slope,
            );
            let bl = convolve2d_same(
                &sh_ink,
                sw as usize,
                sh as usize,
                &init_k.weights,
                init_k.width,
                init_k.height,
            );
            let (sc, bx, by) = obs_ctx.match_template(
                &bl,
                sw as usize,
                sh as usize,
                psd,
                best_xy.0.saturating_sub(3).max(search_x.0),
                (best_xy.0 + 3).min(search_x.1),
                best_xy.1.saturating_sub(3).max(search_y.0),
                (best_xy.1 + 3).min(search_y.1),
            )?;
            if sc.whitened_snr > best_geo_snr + 1e-4 {
                best_geo_snr = sc.whitened_snr;
                best_pitch = p_try;
                best_height = h_try;
                best_wr = wr_try;
                best_xy = (bx, by);
            }
        }
    }

    // Stage 2: Widened 4-parameter physical PSF sweep using this typeface's own fitted geometry.
    let (sw, sh, sharp) = render_sharp_phrase_ink_with_width(
        anchor_text,
        family,
        best_pitch,
        best_height,
        best_wr,
        radius,
        radius,
        slope,
    );
    let swu = sw as usize;
    let shu = sh as usize;

    let mut best_p = PhysicalPsfParams {
        defocus_radius_px: 2.0,
        motion_len_px: 0.0,
        motion_angle_deg: 0.0,
        mtf_sigma_px: 1.8,
    };
    let mut best_score = WhitenedScore {
        raw_ncc: -1.0,
        whitened_r: -1.0,
        whitened_snr: -1.0,
        log_likelihood_gain: 0.0,
        fitted_alpha: 0.0,
        best_x_full: 0.0,
        best_y_full: 0.0,
    };
    let mut best_kernel = render_physical_psf(&best_p, radius);

    let max_def_cap = (radius as f64 * 0.90).max(10.5);
    let max_mot_cap = (radius as f64 * 1.15).max(12.0);
    for &def_r in &[0.0f64, 2.0, 4.0, 6.5, 9.0] {
        for &mot_l in &[0.0f64, 3.0, 6.0, 9.5] {
            let angles: &[f64] = if mot_l < 0.2 {
                &[0.0]
            } else {
                &[0.0, 45.0, 90.0, 135.0]
            };
            for &mtf_s in &[0.6, 1.8, 3.2] {
                for &ang in angles {
                    let p = PhysicalPsfParams {
                        defocus_radius_px: def_r.min(max_def_cap),
                        motion_len_px: mot_l.min(max_mot_cap),
                        motion_angle_deg: ang,
                        mtf_sigma_px: mtf_s,
                    };
                    let k = render_physical_psf(&p, radius);
                    let blurred = convolve2d_same(&sharp, swu, shu, &k.weights, k.width, k.height);
                    let (sc, bx, by) = obs_ctx.match_template(
                        &blurred,
                        swu,
                        shu,
                        psd,
                        best_xy.0.saturating_sub(4).max(search_x.0),
                        (best_xy.0 + 4).min(search_x.1),
                        best_xy.1.saturating_sub(4).max(search_y.0),
                        (best_xy.1 + 4).min(search_y.1),
                    )?;
                    if sc.whitened_snr > best_score.whitened_snr {
                        best_score = sc;
                        best_p = p;
                        best_xy = (bx, by);
                        best_kernel = k;
                    }
                }
            }
        }
    }

    // Fine coordinate refinement around best physical PSF parameters.
    let schedules = [
        (1.5, 2.0, 22.5, 0.8),
        (0.7, 1.0, 10.0, 0.35),
        (0.3, 0.4, 5.0, 0.15),
    ];
    for (dd, dm, da, ds) in schedules {
        let cands = [
            PhysicalPsfParams {
                defocus_radius_px: (best_p.defocus_radius_px + dd).min(max_def_cap),
                ..best_p
            },
            PhysicalPsfParams {
                defocus_radius_px: (best_p.defocus_radius_px - dd).max(0.0),
                ..best_p
            },
            PhysicalPsfParams {
                motion_len_px: (best_p.motion_len_px + dm).min(max_mot_cap),
                ..best_p
            },
            PhysicalPsfParams {
                motion_len_px: (best_p.motion_len_px - dm).max(0.0),
                ..best_p
            },
            PhysicalPsfParams {
                motion_angle_deg: (best_p.motion_angle_deg + da).rem_euclid(180.0),
                ..best_p
            },
            PhysicalPsfParams {
                motion_angle_deg: (best_p.motion_angle_deg - da).rem_euclid(180.0),
                ..best_p
            },
            PhysicalPsfParams {
                mtf_sigma_px: (best_p.mtf_sigma_px + ds).min(6.0),
                ..best_p
            },
            PhysicalPsfParams {
                mtf_sigma_px: (best_p.mtf_sigma_px - ds).max(0.15),
                ..best_p
            },
        ];
        for p in cands {
            let k = render_physical_psf(&p, radius);
            let blurred = convolve2d_same(&sharp, swu, shu, &k.weights, k.width, k.height);
            let (sc, bx, by) = obs_ctx.match_template(
                &blurred,
                swu,
                shu,
                psd,
                best_xy.0.saturating_sub(2).max(search_x.0),
                (best_xy.0 + 2).min(search_x.1),
                best_xy.1.saturating_sub(2).max(search_y.0),
                (best_xy.1 + 2).min(search_y.1),
            )?;
            if sc.whitened_snr > best_score.whitened_snr + 1e-4 {
                best_score = sc;
                best_p = p;
                best_xy = (bx, by);
                best_kernel = k;
            }
        }
    }

    Ok((
        best_pitch,
        best_height,
        best_wr,
        best_p,
        best_kernel,
        best_score,
        best_xy.0,
        best_xy.1,
        sharp,
        swu,
        shu,
    ))
}

fn eval_slot_raw_and_whitened(
    img: &GrayImageU16,
    slot: &SlotHypothesisSpec,
    scale_vs_all: f64,
    work_ds: u32,
    family: TypefaceFamily,
    pitch_w: f64,
    height_w: f64,
    width_ratio: f64,
    kernel: &PsfKernel2D,
    psd: &NoisePsdModel,
    null_samples: usize,
    seed: u64,
) -> Result<Vec<PhraseWhitenedCheck>> {
    let dsf = work_ds as f64;
    let radius = kernel.radius;
    let vbox = scale_rect(slot.search_box_all, scale_vs_all, img.width, img.height);
    let v_patch = img.crop(vbox)?.downsample_box(work_ds)?;
    let v_ink = image_to_ink_f64(&v_patch);
    let max_clen = slot
        .candidates
        .iter()
        .map(|c| c.text.chars().count())
        .max()
        .unwrap_or(10);
    let v_tw = (max_clen as f64 * pitch_w).ceil() as usize + 2 * radius + 4;
    let v_th = height_w.ceil() as usize + 2 * radius + 4;
    let v_ctx = WhitenedPatchContext::new(
        v_ink,
        v_patch.width as usize,
        v_patch.height as usize,
        v_tw,
        v_th,
        psd,
    )?;

    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut null_patterns: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    const AZ: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    for c in &slot.candidates {
        let pat: String = c
            .text
            .chars()
            .map(|ch| if ch == ' ' { ' ' } else { 'X' })
            .collect();
        null_patterns.entry(pat.clone()).or_insert_with(|| {
            (0..null_samples)
                .map(|_| {
                    pat.chars()
                        .map(|ch| {
                            if ch == ' ' {
                                ' '
                            } else {
                                AZ[rng.gen_range(0..AZ.len())] as char
                            }
                        })
                        .collect()
                })
                .collect()
        });
    }

    let eval_phrase = |txt: &str| -> Result<(WhitenedScore, usize, usize)> {
        let (tw, th, sh) = render_sharp_phrase_ink_with_width(
            txt,
            family,
            pitch_w,
            height_w,
            width_ratio,
            radius,
            radius,
            0.0,
        );
        let bl = convolve2d_same(
            &sh,
            tw as usize,
            th as usize,
            &kernel.weights,
            kernel.width,
            kernel.height,
        );
        v_ctx.match_template(
            &bl,
            tw as usize,
            th as usize,
            psd,
            0,
            v_patch.width as usize,
            0,
            v_patch.height as usize,
        )
    };

    let mut null_raw_map = std::collections::BTreeMap::new();
    let mut null_wh_map = std::collections::BTreeMap::new();
    for (pat, samples) in &null_patterns {
        let res = parallel_map(samples, |s| eval_phrase(s));
        let mut raws = Vec::with_capacity(res.len());
        let mut whs = Vec::with_capacity(res.len());
        for item in res {
            let (sc, _, _) = item?;
            raws.push(sc.raw_ncc);
            whs.push(sc.whitened_snr);
        }
        null_raw_map.insert(pat.clone(), summarize_null(raws));
        null_wh_map.insert(pat.clone(), summarize_null(whs));
    }

    let cand_res = parallel_map(&slot.candidates, |c| eval_phrase(&c.text));
    let mut checks = Vec::with_capacity(cand_res.len());
    for (c, item) in slot.candidates.iter().zip(cand_res.into_iter()) {
        let (sc, bx, by) = item?;
        let pat: String = c
            .text
            .chars()
            .map(|ch| if ch == ' ' { ' ' } else { 'X' })
            .collect();
        let nr = null_raw_map[&pat].clone();
        let nw = null_wh_map[&pat].clone();
        let rz = (sc.raw_ncc - nr.mean_ncc) / nr.std_ncc.max(0.01);
        let wz = (sc.whitened_snr - nw.mean_ncc) / nw.std_ncc.max(0.05);
        checks.push(PhraseWhitenedCheck {
            hypothesis_id: c.hypothesis_id.clone(),
            family: c.family.clone(),
            text: c.text.clone(),
            raw_ncc: sc.raw_ncc,
            raw_null_stats: nr,
            raw_z: (rz * 1000.0).round() / 1000.0,
            whitened_r: sc.whitened_r,
            whitened_snr: sc.whitened_snr,
            whitened_null_stats: nw,
            whitened_z: (wz * 1000.0).round() / 1000.0,
            log_likelihood_gain: sc.log_likelihood_gain,
            best_x_full: (vbox.x as f64) + (bx as f64) * dsf,
            best_y_full: (vbox.y as f64) + (by as f64) * dsf,
        });
    }
    checks.sort_by(|a, b| {
        b.whitened_z
            .partial_cmp(&a.whitened_z)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(checks)
}

fn eval_single_scan_optics(
    label: &str,
    img: &GrayImageU16,
    scale_vs_all: f64,
    spec: &OpticsBenchmarkSpec,
    out_dir: Option<&Path>,
) -> Result<SingleScanOpticsReport> {
    let left_cal = calibrate_forward_optics(img, &spec.left_anchor, scale_vs_all)?;
    let right_cal = calibrate_forward_optics(img, &spec.right_anchor, scale_vs_all)?;
    let work_ds = left_cal.work_downsample;
    let dsf = work_ds as f64;

    let left_boxes: Vec<Rect> = spec
        .margin_boxes_left
        .iter()
        .map(|&r| scale_rect(r, scale_vs_all, img.width, img.height))
        .collect();
    let right_boxes: Vec<Rect> = spec
        .margin_boxes_right
        .iter()
        .map(|&r| scale_rect(r, scale_vs_all, img.width, img.height))
        .collect();
    let tile_size = if img.height / work_ds >= 256 { 32 } else { 16 };
    let left_psd = estimate_noise_psd(img, &left_boxes, work_ds, tile_size)?;
    let right_psd = estimate_noise_psd(img, &right_boxes, work_ds, tile_size)?;

    // Widened unclipped kernel radius (>= 3 sigma of a 4 px Gaussian on All!).
    let radius = (left_cal.params_full_res.char_height_px / dsf * 0.55)
        .round()
        .clamp(5.0, 12.0) as usize;

    let left_box_s = scale_rect(
        spec.left_anchor.search_box_all,
        scale_vs_all,
        img.width,
        img.height,
    );
    let right_box_s = scale_rect(
        spec.right_anchor.search_box_all,
        scale_vs_all,
        img.width,
        img.height,
    );
    let left_patch = img.crop(left_box_s)?.downsample_box(work_ds)?;
    let right_patch = img.crop(right_box_s)?.downsample_box(work_ds)?;
    let left_ink = image_to_ink_f64(&left_patch);
    let right_ink = image_to_ink_f64(&right_patch);

    let max_lw = ((spec.left_anchor.text.chars().count() as f64)
        * left_cal.params_full_res.char_pitch_px
        * 1.10
        / dsf)
        .ceil() as usize
        + 2 * radius
        + 12;
    let max_lh =
        (left_cal.params_full_res.char_height_px * 1.25 / dsf).ceil() as usize + 2 * radius + 12;
    let max_rw = ((spec.right_anchor.text.chars().count() as f64)
        * right_cal.params_full_res.char_pitch_px
        * 1.10
        / dsf)
        .ceil() as usize
        + 2 * radius
        + 12;
    let max_rh =
        (right_cal.params_full_res.char_height_px * 1.25 / dsf).ceil() as usize + 2 * radius + 12;

    let left_ctx = WhitenedPatchContext::new(
        left_ink.clone(),
        left_patch.width as usize,
        left_patch.height as usize,
        max_lw,
        max_lh,
        &left_psd,
    )?;
    let right_ctx = WhitenedPatchContext::new(
        right_ink.clone(),
        right_patch.width as usize,
        right_patch.height as usize,
        max_rw,
        max_rh,
        &right_psd,
    )?;

    let lp_w = left_cal.params_full_res.char_pitch_px / dsf;
    let lh_w = left_cal.params_full_res.char_height_px / dsf;
    let rp_w = right_cal.params_full_res.char_pitch_px / dsf;
    let rh_w = right_cal.params_full_res.char_height_px / dsf;
    let rl_pitch_ratio = (rp_w / lp_w.max(1e-6)).clamp(0.85, 1.15);
    let rl_height_ratio = (rh_w / lh_w.max(1e-6)).clamp(0.75, 1.25);

    let l_ax = ((left_cal.anchor_x_full - left_box_s.x as f64) / dsf).round() as usize;
    let l_ay = ((left_cal.anchor_y_full - left_box_s.y as f64) / dsf).round() as usize;
    let r_ax = ((right_cal.anchor_x_full - right_box_s.x as f64) / dsf).round() as usize;
    let r_ay = ((right_cal.anchor_y_full - right_box_s.y as f64) / dsf).round() as usize;

    let l_sx = (l_ax.saturating_sub(16), l_ax.saturating_add(16));
    let l_sy = (l_ay.saturating_sub(12), l_ay.saturating_add(12));
    let r_sx = (r_ax.saturating_sub(20), r_ax.saturating_add(20));
    let r_sy = (r_ay.saturating_sub(14), r_ay.saturating_add(14));

    // Benchmark all 5 typeface families in parallel: EACH fits its own (pitch, height, width_ratio, PSF) on Train (left),
    // then transfers its own geometry proportionally to Val (right).
    let tf_results = parallel_map(TypefaceFamily::all(), |&fam| -> Result<_> {
        let (fit_pitch, fit_height, fit_wr, phys_p, phys_k, fit_sc, lbx, lby, l_sharp, lsw, lsh) =
            fit_typeface_geometry_and_psf(
                &left_ctx,
                &spec.left_anchor.text,
                fam,
                lp_w,
                lh_w,
                left_cal.params_full_res.local_slope,
                radius,
                &left_psd,
                l_sx,
                l_sy,
            )?;
        let (rsw, rsh, r_sharp) = render_sharp_phrase_ink_with_width(
            &spec.right_anchor.text,
            fam,
            fit_pitch * rl_pitch_ratio,
            fit_height * rl_height_ratio,
            fit_wr,
            radius,
            radius,
            right_cal.params_full_res.local_slope,
        );
        let r_blur = convolve2d_same(
            &r_sharp,
            rsw as usize,
            rsh as usize,
            &phys_k.weights,
            phys_k.width,
            phys_k.height,
        );
        let (held_sc, _, _) = right_ctx.match_template(
            &r_blur,
            rsw as usize,
            rsh as usize,
            &right_psd,
            r_sx.0,
            r_sx.1,
            r_sy.0,
            r_sy.1,
        )?;
        Ok((
            fam,
            TypefaceBenchmarkRow {
                family: fam.as_str().into(),
                pitch_px_work: (fit_pitch * 100.0).round() / 100.0,
                height_px_work: (fit_height * 100.0).round() / 100.0,
                width_ratio: (fit_wr * 1000.0).round() / 1000.0,
                fit_anchor_raw_ncc: fit_sc.raw_ncc,
                fit_anchor_whitened_r: fit_sc.whitened_r,
                fit_anchor_whitened_snr: fit_sc.whitened_snr,
                fit_anchor_alpha: fit_sc.fitted_alpha,
                heldout_raw_ncc: held_sc.raw_ncc,
                heldout_whitened_r: held_sc.whitened_r,
                heldout_whitened_snr: held_sc.whitened_snr,
                physical_psf: phys_p,
            },
            fit_pitch,
            fit_height,
            fit_wr,
            phys_k,
            lbx,
            lby,
            l_sharp,
            lsw,
            lsh,
            r_sharp,
            rsw as usize,
            rsh as usize,
        ))
    });

    let mut unpacked = Vec::with_capacity(tf_results.len());
    for r in tf_results {
        unpacked.push(r?);
    }
    unpacked.sort_by(|a, b| {
        b.1.heldout_whitened_snr
            .partial_cmp(&a.1.heldout_whitened_snr)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let (
        win_fam,
        win_row,
        win_pitch_w,
        win_height_w,
        win_wr,
        phys_kernel,
        lbx,
        lby,
        l_sharp,
        lsw,
        lsh,
        r_sharp,
        rsw,
        rsh,
    ) = unpacked[0].clone();
    let typeface_benchmarks: Vec<TypefaceBenchmarkRow> =
        unpacked.into_iter().map(|t| t.1).collect();

    // Extract exact aligned observed sub-patch for non-parametric PSF inversion & residual kappa.
    let mut obs_left_sub = vec![0.0f64; lsw * lsh];
    for y in 0..lsh {
        let sy = (lby + y).min(left_patch.height as usize - 1);
        for x in 0..lsw {
            let sx = (lbx + x).min(left_patch.width as usize - 1);
            obs_left_sub[y * lsw + x] = left_ink[sy * (left_patch.width as usize) + sx];
        }
    }

    // Compare PSF models strictly out-of-sample on the Val (right) anchor.
    let gauss_k = render_gaussian_psf(
        left_cal.params_full_res.psf_sigma_x / dsf,
        left_cal.params_full_res.psf_sigma_y / dsf,
        radius,
    );
    let mut psf_candidates: Vec<(String, Option<f64>, PsfKernel2D)> = vec![
        ("gaussian_aniso_m10d".into(), None, gauss_k),
        ("physical_defocus_motion".into(), None, phys_kernel.clone()),
    ];
    let mut best_emp_k = phys_kernel.clone();
    let mut best_emp_held = f64::NEG_INFINITY;
    for &lam in &[0.08, 0.25, 0.80] {
        let ek =
            solve_nonparametric_psf(&obs_left_sub, &l_sharp, lsw, lsh, &left_psd, radius, lam)?;
        psf_candidates.push((format!("nonparametric_wiener_{lam:.2}"), Some(lam), ek));
    }

    let mut psf_comparisons = Vec::with_capacity(psf_candidates.len());
    let mut win_psf_name = "physical_defocus_motion".to_string();
    let mut win_psf_kernel = phys_kernel.clone();
    let mut win_held_snr = f64::NEG_INFINITY;
    let mut win_alpha = win_row.fit_anchor_alpha;

    for (name, lam, k) in &psf_candidates {
        let l_blur = convolve2d_same(&l_sharp, lsw, lsh, &k.weights, k.width, k.height);
        let (fsc, _, _) = left_ctx
            .match_template(&l_blur, lsw, lsh, &left_psd, l_sx.0, l_sx.1, l_sy.0, l_sy.1)?;
        let r_blur = convolve2d_same(&r_sharp, rsw, rsh, &k.weights, k.width, k.height);
        let (hsc, _, _) = right_ctx.match_template(
            &r_blur, rsw, rsh, &right_psd, r_sx.0, r_sx.1, r_sy.0, r_sy.1,
        )?;
        if lam.is_some() && hsc.whitened_snr > best_emp_held {
            best_emp_held = hsc.whitened_snr;
            best_emp_k = k.clone();
        }
        if hsc.whitened_snr > win_held_snr {
            win_held_snr = hsc.whitened_snr;
            win_psf_name = name.clone();
            win_psf_kernel = k.clone();
            win_alpha = fsc.fitted_alpha;
        }
        psf_comparisons.push(PsfComparisonRow {
            psf_model: name.clone(),
            reg_lambda: *lam,
            effective_sigma_x: k.effective_sigma_x,
            effective_sigma_y: k.effective_sigma_y,
            effective_angle_deg: k.effective_angle_deg,
            fit_anchor_raw_ncc: fsc.raw_ncc,
            fit_anchor_whitened_r: fsc.whitened_r,
            fit_anchor_whitened_snr: fsc.whitened_snr,
            heldout_raw_ncc: hsc.raw_ncc,
            heldout_whitened_r: hsc.whitened_r,
            heldout_whitened_snr: hsc.whitened_snr,
        });
    }

    // Compute empirical whitened residual variance ratio kappa on fitted left anchor.
    let model_sub = convolve2d_same(
        &l_sharp,
        lsw,
        lsh,
        &win_psf_kernel.weights,
        win_psf_kernel.width,
        win_psf_kernel.height,
    );
    let scaled_model: Vec<f64> = model_sub.iter().map(|&v| v * win_alpha).collect();
    let mut residual: Vec<f64> = obs_left_sub
        .iter()
        .zip(scaled_model.iter())
        .map(|(&o, &m)| o - m)
        .collect();
    zero_mean_in_place(&mut residual);
    let rfw = next_pow2(lsw);
    let rfh = next_pow2(lsh);
    let mut r_fft = real_to_complex_padded(&residual, lsw, lsh, rfw, rfh);
    fft2d_inplace(&mut r_fft, rfw, rfh, false)?;
    let mut kappa_sum = 0.0;
    let mut kappa_cnt = 0usize;
    for ky in 0..rfh {
        let fy = if ky <= rfh / 2 {
            (ky as f64) / (rfh as f64)
        } else {
            ((ky as f64) - (rfh as f64)) / (rfh as f64)
        };
        for kx in 0..rfw {
            if kx == 0 && ky == 0 {
                continue;
            }
            let fx = if kx <= rfw / 2 {
                (kx as f64) / (rfw as f64)
            } else {
                ((kx as f64) - (rfw as f64)) / (rfw as f64)
            };
            let sn = left_psd.psd_at_freq(fx, fy);
            kappa_sum += r_fft[ky * rfw + kx].norm_sq() / ((lsw * lsh) as f64 * sn);
            kappa_cnt += 1;
        }
    }
    let anchor_residual_scale_kappa =
        ((kappa_sum / (kappa_cnt.max(1) as f64)) * 1000.0).round() / 1000.0;

    // Evaluate validation_slot (Line 2L — played NO role in geometry, font, or PSF selection!).
    let validation_checks = eval_slot_raw_and_whitened(
        img,
        &spec.validation_slot,
        scale_vs_all,
        work_ds,
        win_fam,
        win_pitch_w,
        win_height_w,
        win_wr,
        &win_psf_kernel,
        &left_psd,
        spec.null_samples,
        spec.seed,
    )?;

    // Evaluate optional untouched_test_slot (strictly untouched 3rd split — never seen in fit or val!).
    let untouched_test_checks = match &spec.untouched_test_slot {
        Some(tslot) => {
            let is_right = tslot.wing.as_deref() == Some("right");
            let t_psd = if is_right { &right_psd } else { &left_psd };
            let t_pitch = if is_right {
                win_pitch_w * rl_pitch_ratio
            } else {
                win_pitch_w
            };
            let t_height = if is_right {
                win_height_w * rl_height_ratio
            } else {
                win_height_w
            };
            eval_slot_raw_and_whitened(
                img,
                tslot,
                scale_vs_all,
                work_ds,
                win_fam,
                t_pitch,
                t_height,
                win_wr,
                &win_psf_kernel,
                t_psd,
                spec.null_samples,
                spec.seed.wrapping_add(999),
            )?
        }
        None => Vec::new(),
    };

    let channel_capacity = compute_channel_capacity(
        win_fam,
        &win_psf_kernel,
        win_pitch_w,
        win_height_w,
        win_alpha,
        &left_psd,
        2080,
        spec.seed.wrapping_add(777),
    )?;

    if let Some(dir) = out_dir {
        fs::create_dir_all(dir)?;
        save_psd_log_png(&dir.join(format!("psd_2d_log_{label}.png")), &left_psd, 8)?;
        save_kernel_png(
            &dir.join(format!("psf_physical_{label}.png")),
            &phys_kernel,
            10,
        )?;
        save_kernel_png(
            &dir.join(format!("psf_empirical_{label}.png")),
            &best_emp_k,
            10,
        )?;
        save_anchor_fit_png(
            &dir.join(format!("anchor_fit_{label}.png")),
            &obs_left_sub,
            &scaled_model,
            lsw,
            lsh,
        )?;
    }

    Ok(SingleScanOpticsReport {
        scan_label: label.to_string(),
        width: img.width,
        height: img.height,
        scale_vs_all,
        work_downsample: work_ds,
        left_noise_psd: left_psd,
        right_noise_psd: right_psd,
        left_anchor_cal: left_cal,
        right_anchor_cal: right_cal,
        typeface_benchmarks,
        winning_typeface: win_fam.as_str().into(),
        winning_pitch_work: (win_pitch_w * 1000.0).round() / 1000.0,
        winning_height_work: (win_height_w * 1000.0).round() / 1000.0,
        winning_width_ratio: (win_wr * 1000.0).round() / 1000.0,
        winning_alpha: (win_alpha * 100000.0).round() / 100000.0,
        anchor_residual_scale_kappa,
        psf_comparisons,
        winning_psf_model: win_psf_name,
        physical_psf_kernel: phys_kernel,
        empirical_psf_kernel: best_emp_k,
        winning_psf_kernel: Some(win_psf_kernel),
        validation_checks,
        untouched_test_checks,
        channel_capacity,
    })
}

/// Run the full M11A optics benchmark independently across `All` and optionally `LR`.
pub fn run_dual_scan_optics_benchmark(
    spec: &OpticsBenchmarkSpec,
    all_img: &GrayImageU16,
    lr_img: Option<&GrayImageU16>,
    lr_scale: f64,
    diag_out_dir: Option<&Path>,
) -> Result<DualScanOpticsReport> {
    spec.validate()?;
    let all_scan = eval_single_scan_optics("All", all_img, 1.0, spec, diag_out_dir)?;
    let lr_scan = match lr_img {
        Some(im) => Some(eval_single_scan_optics(
            "LR",
            im,
            lr_scale,
            spec,
            diag_out_dir,
        )?),
        None => None,
    };
    Ok(DualScanOpticsReport {
        schema: "nullwake.vision_m11a_optics.v1".into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        spec_digest: spec.spec_digest.clone().unwrap_or_default(),
        all_scan,
        lr_scan,
    })
}
