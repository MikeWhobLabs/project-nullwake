//! Streaming HDR exposure-bracket registration and radiometric fusion.
//!
//! Designed for very large archival TIFFs (80–100+ MP per bracket): frames are loaded,
//! registered, tone-mapped onto the reference radiometric scale, accumulated in `f32`
//! buffers, and dropped one at a time.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{Result, VisionError};
use crate::raster::{GrayImageU16, RasterStats};
use crate::register::{
    estimate_quadrant_shifts, estimate_translation, QuadrantShift, RegistrationConfig,
    RegistrationResult,
};
use crate::tiff::read_tiff;

/// Configuration for streaming HDR bracket fusion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HdrFusionConfig {
    pub reference_step: u32,
    pub clip_low_u16: u16,
    pub clip_high_u16: u16,
    #[serde(default)]
    pub registration: RegistrationConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_ncc_after: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_residual_mad: Option<f64>,
    #[serde(default)]
    pub diagnose_quadrants: bool,
}

impl Default for HdrFusionConfig {
    fn default() -> Self {
        Self {
            reference_step: 70,
            clip_low_u16: 514,    // ~2 / 255
            clip_high_u16: 65021, // ~253 / 255
            registration: RegistrationConfig::default(),
            min_ncc_after: None,
            max_residual_mad: None,
            diagnose_quadrants: false,
        }
    }
}

/// Per-frame registration and tone-alignment diagnostic.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameFusionDiagnostic {
    pub filename: String,
    pub brightness_step: u32,
    pub raw_file_sha256: String,
    pub registration: RegistrationResult,
    pub unclipped_fraction: f64,
    pub tone_scale: f64,
    pub tone_offset: f64,
    pub residual_mad_vs_ref: f64,
    pub included_in_fusion: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclusion_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quadrant_shifts: Vec<QuadrantShift>,
}

/// Complete summary of a fused bracket series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HdrFusionSummary {
    pub series: String,
    pub reference_step: u32,
    pub width: u32,
    pub height: u32,
    pub frame_count: usize,
    pub included_frame_count: usize,
    pub coverage_pct: f64,
    pub fused_pixel_sha256: String,
    pub fused_stats: RasterStats,
    pub frames: Vec<FrameFusionDiagnostic>,
}

fn check_quality_gate(cfg: &HdrFusionConfig, ncc_after: f64, residual_mad: f64) -> Option<String> {
    if let Some(min_ncc) = cfg.min_ncc_after {
        if ncc_after < min_ncc {
            return Some(format!(
                "ncc_after {ncc_after:.5} < min_ncc_after {min_ncc:.5}"
            ));
        }
    }
    if let Some(max_mad) = cfg.max_residual_mad {
        if residual_mad > max_mad {
            return Some(format!(
                "residual_mad {residual_mad:.5} > max_residual_mad {max_mad:.5}"
            ));
        }
    }
    None
}

/// Smooth triangular/parabolic midtone hat weight in `[0.0, 1.0]`, zero outside `[clip_low, clip_high]`.
#[inline]
fn hat_weight(v_u16: u16, clip_low: u16, clip_high: u16) -> f32 {
    if v_u16 <= clip_low || v_u16 >= clip_high {
        return 0.0;
    }
    let v = (v_u16 as f32) / 65535.0;
    let d = 2.0 * v - 1.0;
    (1.0 - d * d).max(0.0)
}

/// Fit monotonic affine tone map `ref_hat = scale * mov + offset` over mutually unclipped ROI pixels.
fn fit_affine_tone_map(
    reference: &GrayImageU16,
    moving: &GrayImageU16,
    reg: &RegistrationResult,
    clip_low: u16,
    clip_high: u16,
) -> (f64, f64, f64) {
    let roi = reg.roi_used;
    let w = reference.width;
    let h = reference.height;
    let mut sum_r = 0.0f64;
    let mut sum_m = 0.0f64;
    let mut sum_rr = 0.0f64;
    let mut sum_mm = 0.0f64;
    let mut count = 0u64;
    let total_roi = (roi.width as u64) * (roi.height as u64);

    // Use nearest/bilinear sampled moving pixels aligned to reference ROI.
    let stride = if total_roi > 262_144 { 2 } else { 1 };
    let mut y = roi.y;
    while y < roi.y + roi.height {
        let sy = (y as f64) + reg.dy;
        if sy >= 0.0 && sy <= (h - 1) as f64 {
            let mut x = roi.x;
            while x < roi.x + roi.width {
                let sx = (x as f64) + reg.dx;
                if sx >= 0.0 && sx <= (w - 1) as f64 {
                    let rv = reference.get(x, y);
                    let mv_f = moving.sample_bilinear(sx, sy);
                    let mv_u16 = (mv_f * 65535.0).round().clamp(0.0, 65535.0) as u16;
                    if rv > clip_low && rv < clip_high && mv_u16 > clip_low && mv_u16 < clip_high {
                        let r_f = (rv as f64) / 65535.0;
                        sum_r += r_f;
                        sum_m += mv_f;
                        sum_rr += r_f * r_f;
                        sum_mm += mv_f * mv_f;
                        count += 1;
                    }
                }
                x += stride;
            }
        }
        y += stride;
    }

    if count < 16 {
        return (1.0, 0.0, 0.0);
    }
    let n = count as f64;
    let mean_r = sum_r / n;
    let mean_m = sum_m / n;
    let var_r = (sum_rr / n - mean_r * mean_r).max(0.0);
    let var_m = (sum_mm / n - mean_m * mean_m).max(0.0);
    let std_r = var_r.sqrt();
    let std_m = var_m.sqrt();
    if std_m < 1e-6 || std_r < 1e-6 {
        return (1.0, mean_r - mean_m, 0.0);
    }
    // Variance-matching affine alignment preserves monotonic tone and matches contrast scale cleanly.
    let scale = (std_r / std_m).clamp(0.05, 20.0);
    let offset = mean_r - scale * mean_m;

    // Estimate residual MAD on ROI using strided pass.
    let mut mad_sum = 0.0f64;
    let mut mad_n = 0u64;
    let mut y = roi.y;
    while y < roi.y + roi.height {
        let sy = (y as f64) + reg.dy;
        if sy >= 0.0 && sy <= (h - 1) as f64 {
            let mut x = roi.x;
            while x < roi.x + roi.width {
                let sx = (x as f64) + reg.dx;
                if sx >= 0.0 && sx <= (w - 1) as f64 {
                    let rv = reference.get(x, y);
                    let mv_f = moving.sample_bilinear(sx, sy);
                    let mv_u16 = (mv_f * 65535.0).round().clamp(0.0, 65535.0) as u16;
                    if rv > clip_low && rv < clip_high && mv_u16 > clip_low && mv_u16 < clip_high {
                        let r_f = (rv as f64) / 65535.0;
                        let mapped = (scale * mv_f + offset).clamp(0.0, 1.0);
                        mad_sum += (mapped - r_f).abs();
                        mad_n += 1;
                    }
                }
                x += stride;
            }
        }
        y += stride;
    }
    let mad = if mad_n > 0 {
        mad_sum / (mad_n as f64)
    } else {
        0.0
    };
    (scale, offset, mad)
}

fn accumulate_frame(
    moving: &GrayImageU16,
    reg: &RegistrationResult,
    scale: f64,
    offset: f64,
    clip_low: u16,
    clip_high: u16,
    weighted_sum: &mut [f32],
    weight_sum: &mut [f32],
) -> f64 {
    let w = moving.width;
    let h = moving.height;
    let total = (w as usize) * (h as usize);
    let mut unclipped = 0u64;
    let s32 = scale as f32;
    let o32 = offset as f32;
    let is_identity = reg.dx.abs() < 1e-6 && reg.dy.abs() < 1e-6;

    if is_identity {
        for i in 0..total {
            let p = moving.pixels[i];
            let wt = hat_weight(p, clip_low, clip_high);
            if wt > 0.0 {
                let v = (p as f32) / 65535.0;
                let mapped = (s32 * v + o32).clamp(0.0, 1.0);
                weighted_sum[i] += wt * mapped;
                weight_sum[i] += wt;
                unclipped += 1;
            }
        }
    } else {
        for y in 0..h {
            let sy = (y as f64) + reg.dy;
            let row = (y as usize) * (w as usize);
            if sy < 0.0 || sy > (h - 1) as f64 {
                continue;
            }
            for x in 0..w {
                let sx = (x as f64) + reg.dx;
                if sx < 0.0 || sx > (w - 1) as f64 {
                    continue;
                }
                let vf = moving.sample_bilinear(sx, sy);
                let v_u16 = (vf * 65535.0).round().clamp(0.0, 65535.0) as u16;
                let wt = hat_weight(v_u16, clip_low, clip_high);
                if wt > 0.0 {
                    let mapped = (s32 * (vf as f32) + o32).clamp(0.0, 1.0);
                    let idx = row + (x as usize);
                    weighted_sum[idx] += wt * mapped;
                    weight_sum[idx] += wt;
                    unclipped += 1;
                }
            }
        }
    }

    (unclipped as f64) / (total as f64)
}

fn finalize_accumulator(
    reference: &GrayImageU16,
    weighted_sum: &[f32],
    weight_sum: &[f32],
) -> (GrayImageU16, f64) {
    let total = reference.pixels.len();
    let mut out = Vec::with_capacity(total);
    let mut covered = 0u64;
    for i in 0..total {
        let ws = weight_sum[i];
        if ws > 0.0 {
            let v = (weighted_sum[i] / ws).clamp(0.0, 1.0);
            out.push((v * 65535.0).round().clamp(0.0, 65535.0) as u16);
            covered += 1;
        } else {
            out.push(reference.pixels[i]);
        }
    }
    let coverage_pct = ((covered as f64) * 10000.0 / (total as f64)).round() / 100.0;
    (
        GrayImageU16 {
            width: reference.width,
            height: reference.height,
            pixels: out,
        },
        coverage_pct,
    )
}

/// Fuse a brightness-bracket series already loaded in memory (for fast unit tests and synthetic calibration).
pub fn fuse_bracket_images(
    series: &str,
    frames: &[(u32, String, String, GrayImageU16)],
    cfg: &HdrFusionConfig,
) -> Result<(GrayImageU16, HdrFusionSummary)> {
    if frames.is_empty() {
        return Err(VisionError::InvalidParameter(
            "HDR fusion requires at least one frame".into(),
        ));
    }
    let ref_idx = frames
        .iter()
        .position(|(step, _, _, _)| *step == cfg.reference_step)
        .ok_or_else(|| {
            VisionError::InvalidParameter(format!(
                "reference_step {} not found in series '{series}'",
                cfg.reference_step
            ))
        })?;
    let (_, _, _, ref_img) = &frames[ref_idx];
    let w = ref_img.width;
    let h = ref_img.height;
    let total = (w as usize) * (h as usize);

    let mut weighted_sum = vec![0.0f32; total];
    let mut weight_sum = vec![0.0f32; total];
    let mut diagnostics = Vec::with_capacity(frames.len());

    for (idx, (step, name, sha, img)) in frames.iter().enumerate() {
        if img.width != w || img.height != h {
            return Err(VisionError::DimensionMismatch(format!(
                "frame '{name}' ({}x{}) does not match reference ({w}x{h})",
                img.width, img.height
            )));
        }
        if idx == ref_idx {
            let reg = RegistrationResult {
                dx: 0.0,
                dy: 0.0,
                int_dx: 0,
                int_dy: 0,
                ncc_before: 1.0,
                ncc_after: 1.0,
                hit_search_boundary: false,
                roi_used: estimate_translation(ref_img, ref_img, &cfg.registration)?.roi_used,
            };
            let unclipped = accumulate_frame(
                img,
                &reg,
                1.0,
                0.0,
                cfg.clip_low_u16,
                cfg.clip_high_u16,
                &mut weighted_sum,
                &mut weight_sum,
            );
            diagnostics.push(FrameFusionDiagnostic {
                filename: name.clone(),
                brightness_step: *step,
                raw_file_sha256: sha.clone(),
                registration: reg,
                unclipped_fraction: (unclipped * 100000.0).round() / 100000.0,
                tone_scale: 1.0,
                tone_offset: 0.0,
                residual_mad_vs_ref: 0.0,
                included_in_fusion: true,
                exclusion_reason: None,
                quadrant_shifts: Vec::new(),
            });
        } else {
            let reg = estimate_translation(ref_img, img, &cfg.registration)?;
            let (scale, offset, mad) =
                fit_affine_tone_map(ref_img, img, &reg, cfg.clip_low_u16, cfg.clip_high_u16);
            let q_shifts = if cfg.diagnose_quadrants {
                estimate_quadrant_shifts(ref_img, img, reg.int_dx, reg.int_dy, 4)
            } else {
                Vec::new()
            };
            let exclusion = check_quality_gate(cfg, reg.ncc_after, mad);
            let included = exclusion.is_none();
            let unclipped = if included {
                accumulate_frame(
                    img,
                    &reg,
                    scale,
                    offset,
                    cfg.clip_low_u16,
                    cfg.clip_high_u16,
                    &mut weighted_sum,
                    &mut weight_sum,
                )
            } else {
                0.0
            };
            diagnostics.push(FrameFusionDiagnostic {
                filename: name.clone(),
                brightness_step: *step,
                raw_file_sha256: sha.clone(),
                registration: reg,
                unclipped_fraction: (unclipped * 100000.0).round() / 100000.0,
                tone_scale: (scale * 100000.0).round() / 100000.0,
                tone_offset: (offset * 100000.0).round() / 100000.0,
                residual_mad_vs_ref: (mad * 100000.0).round() / 100000.0,
                included_in_fusion: included,
                exclusion_reason: exclusion,
                quadrant_shifts: q_shifts,
            });
        }
    }

    let included_frame_count = diagnostics.iter().filter(|d| d.included_in_fusion).count();
    let (fused, coverage_pct) = finalize_accumulator(ref_img, &weighted_sum, &weight_sum);
    let summary = HdrFusionSummary {
        series: series.to_string(),
        reference_step: cfg.reference_step,
        width: w,
        height: h,
        frame_count: frames.len(),
        included_frame_count,
        coverage_pct,
        fused_pixel_sha256: fused.canonical_pixel_sha256(),
        fused_stats: fused.stats(),
        frames: diagnostics,
    };
    Ok((fused, summary))
}

/// Stream a brightness-bracket series from disk (one moving frame resident at a time).
pub fn fuse_bracket_paths(
    series: &str,
    frames: &[(u32, PathBuf)],
    cfg: &HdrFusionConfig,
) -> Result<(GrayImageU16, HdrFusionSummary)> {
    if frames.is_empty() {
        return Err(VisionError::InvalidParameter(
            "HDR fusion requires at least one frame".into(),
        ));
    }
    let ref_pos = frames
        .iter()
        .position(|(step, _)| *step == cfg.reference_step)
        .ok_or_else(|| {
            VisionError::InvalidParameter(format!(
                "reference_step {} not found in series '{series}'",
                cfg.reference_step
            ))
        })?;

    let (ref_step, ref_path) = &frames[ref_pos];
    let ref_artifact = read_tiff(ref_path)?;
    let w = ref_artifact.image.width;
    let h = ref_artifact.image.height;
    let total = (w as usize) * (h as usize);

    let mut weighted_sum = vec![0.0f32; total];
    let mut weight_sum = vec![0.0f32; total];
    let mut diagnostics = Vec::with_capacity(frames.len());

    // Reference ROI computed once (cheap).
    let ref_reg_roi =
        estimate_translation(&ref_artifact.image, &ref_artifact.image, &cfg.registration)?.roi_used;

    for (idx, (step, path)) in frames.iter().enumerate() {
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown.tif")
            .to_string();
        if idx == ref_pos {
            let reg = RegistrationResult {
                dx: 0.0,
                dy: 0.0,
                int_dx: 0,
                int_dy: 0,
                ncc_before: 1.0,
                ncc_after: 1.0,
                hit_search_boundary: false,
                roi_used: ref_reg_roi,
            };
            let unclipped = accumulate_frame(
                &ref_artifact.image,
                &reg,
                1.0,
                0.0,
                cfg.clip_low_u16,
                cfg.clip_high_u16,
                &mut weighted_sum,
                &mut weight_sum,
            );
            diagnostics.push(FrameFusionDiagnostic {
                filename,
                brightness_step: *ref_step,
                raw_file_sha256: ref_artifact.metadata.raw_file_sha256.clone(),
                registration: reg,
                unclipped_fraction: (unclipped * 100000.0).round() / 100000.0,
                tone_scale: 1.0,
                tone_offset: 0.0,
                residual_mad_vs_ref: 0.0,
                included_in_fusion: true,
                exclusion_reason: None,
                quadrant_shifts: Vec::new(),
            });
            continue;
        }

        let mov = read_tiff(path)?;
        if mov.image.width != w || mov.image.height != h {
            return Err(VisionError::DimensionMismatch(format!(
                "frame '{filename}' ({}x{}) does not match reference ({w}x{h})",
                mov.image.width, mov.image.height
            )));
        }
        let reg = estimate_translation(&ref_artifact.image, &mov.image, &cfg.registration)?;
        let (scale, offset, mad) = fit_affine_tone_map(
            &ref_artifact.image,
            &mov.image,
            &reg,
            cfg.clip_low_u16,
            cfg.clip_high_u16,
        );
        let q_shifts = if cfg.diagnose_quadrants {
            estimate_quadrant_shifts(&ref_artifact.image, &mov.image, reg.int_dx, reg.int_dy, 4)
        } else {
            Vec::new()
        };
        let exclusion = check_quality_gate(cfg, reg.ncc_after, mad);
        let included = exclusion.is_none();
        let unclipped = if included {
            accumulate_frame(
                &mov.image,
                &reg,
                scale,
                offset,
                cfg.clip_low_u16,
                cfg.clip_high_u16,
                &mut weighted_sum,
                &mut weight_sum,
            )
        } else {
            0.0
        };
        diagnostics.push(FrameFusionDiagnostic {
            filename,
            brightness_step: *step,
            raw_file_sha256: mov.metadata.raw_file_sha256,
            registration: reg,
            unclipped_fraction: (unclipped * 100000.0).round() / 100000.0,
            tone_scale: (scale * 100000.0).round() / 100000.0,
            tone_offset: (offset * 100000.0).round() / 100000.0,
            residual_mad_vs_ref: (mad * 100000.0).round() / 100000.0,
            included_in_fusion: included,
            exclusion_reason: exclusion,
            quadrant_shifts: q_shifts,
        });
        // `mov` dropped here before next bracket frame is loaded.
    }

    let included_frame_count = diagnostics.iter().filter(|d| d.included_in_fusion).count();
    let (fused, coverage_pct) =
        finalize_accumulator(&ref_artifact.image, &weighted_sum, &weight_sum);
    let summary = HdrFusionSummary {
        series: series.to_string(),
        reference_step: cfg.reference_step,
        width: w,
        height: h,
        frame_count: frames.len(),
        included_frame_count,
        coverage_pct,
        fused_pixel_sha256: fused.canonical_pixel_sha256(),
        fused_stats: fused.stats(),
        frames: diagnostics,
    };
    Ok((fused, summary))
}
