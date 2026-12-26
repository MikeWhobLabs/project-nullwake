//! Deterministic forward-optics hypothesis scoring, empirical null testing,
//! dual-scan cross-validation, and blind character lattice decoding (M10C).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use nullwake_research::{hash_json, is_valid_sha256_hex};
use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::error::{Result, VisionError};
use crate::font::{render_phrase_template, render_single_char_template, ForwardOpticsParams};
use crate::raster::{GrayImageU16, Rect};

pub const HYPOTHESIS_SPEC_SCHEMA_VERSION: &str = "1.0.0";

/// Anchor text calibration specification (known legible phrase used to fit pitch/height/PSF).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnchorCalibrationSpec {
    pub anchor_id: String,
    pub text: String,
    pub search_box_all: Rect,
    pub pitch_min_px: f64,
    pub pitch_max_px: f64,
    pub height_min_px: f64,
    pub height_max_px: f64,
}

/// One competing candidate reading for a hypothesis slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlotCandidateSpec {
    pub hypothesis_id: String,
    pub family: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// One localized line/phrase slot holding competing readings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlotHypothesisSpec {
    pub slot_id: String,
    pub line_label: String,
    pub search_box_all: Rect,
    pub candidates: Vec<SlotCandidateSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wing: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pitch_scales: Vec<f64>,
}

/// Pre-registered, digest-locked M10C/M10D hypothesis specification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VisionHypothesisSpec {
    pub schema_version: String,
    pub case_id: String,
    pub experiment_id: String,
    pub seed: u64,
    pub null_samples: usize,
    pub anchor: AnchorCalibrationSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right_anchor: Option<AnchorCalibrationSpec>,
    pub slots: Vec<SlotHypothesisSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec_digest: Option<String>,
}

impl VisionHypothesisSpec {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != HYPOTHESIS_SPEC_SCHEMA_VERSION {
            return Err(VisionError::InvalidParameter(format!(
                "unsupported hypothesis spec schema_version '{}'; expected '{}'",
                self.schema_version, HYPOTHESIS_SPEC_SCHEMA_VERSION
            )));
        }
        if self.anchor.text.trim().is_empty() || self.slots.is_empty() {
            return Err(VisionError::InvalidParameter(
                "hypothesis spec requires non-empty anchor text and at least one slot".into(),
            ));
        }
        if let Some(ra) = &self.right_anchor {
            if ra.text.trim().is_empty() {
                return Err(VisionError::InvalidParameter(
                    "right_anchor text must be non-empty".into(),
                ));
            }
        }
        if self.null_samples < 10 {
            return Err(VisionError::InvalidParameter(
                "null_samples must be >= 10 for empirical null calibration".into(),
            ));
        }
        for slot in &self.slots {
            if slot.candidates.is_empty() {
                return Err(VisionError::InvalidParameter(format!(
                    "slot '{}' has no candidates",
                    slot.slot_id
                )));
            }
            if let Some(w) = &slot.wing {
                if w != "left" && w != "right" {
                    return Err(VisionError::InvalidParameter(format!(
                        "slot '{}' has invalid wing '{}'; expected 'left' or 'right'",
                        slot.slot_id, w
                    )));
                }
            }
            for &sc in &slot.pitch_scales {
                if !sc.is_finite() || !(0.85..=1.15).contains(&sc) {
                    return Err(VisionError::InvalidParameter(format!(
                        "slot '{}' pitch_scale {} out of allowed range [0.85, 1.15]",
                        slot.slot_id, sc
                    )));
                }
            }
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

/// Fitted forward-optics parameters returned by anchor calibration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalibratedOptics {
    pub anchor_id: String,
    pub anchor_text: String,
    pub work_downsample: u32,
    pub params_work: ForwardOpticsParams,
    pub params_full_res: ForwardOpticsParams,
    pub anchor_ncc: f64,
    pub anchor_x_full: f64,
    pub anchor_y_full: f64,
}

/// Empirical null distribution statistics for a `(length, space_pattern)` template class.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NullDistributionStats {
    pub sample_count: usize,
    pub mean_ncc: f64,
    pub std_ncc: f64,
    pub p95_ncc: f64,
    pub max_ncc: f64,
}

/// Scoring outcome for one candidate inside one slot on one scan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CandidateScore {
    pub hypothesis_id: String,
    pub family: String,
    pub text: String,
    pub best_ncc: f64,
    pub best_x_full: f64,
    pub best_y_full: f64,
    pub null_stats: NullDistributionStats,
    pub z_score: f64,
    pub delta_vs_p95: f64,
}

/// Single-scan slot verdict with ranked candidates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlotEvaluationResult {
    pub slot_id: String,
    pub line_label: String,
    pub search_box: Rect,
    pub work_downsample: u32,
    pub verdict: String,
    pub winning_hypothesis_id: String,
    pub delta_z_top2: f64,
    pub delta_ncc_top2: f64,
    pub ranked_candidates: Vec<CandidateScore>,
}

/// Complete single-scan M10C/M10D evaluation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SingleScanEvaluation {
    pub scan_label: String,
    pub width: u32,
    pub height: u32,
    pub scale_vs_all: f64,
    pub calibrated_optics: CalibratedOptics,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right_calibrated_optics: Option<CalibratedOptics>,
    pub slots: Vec<SlotEvaluationResult>,
}

/// Cross-scan consensus verdict for a single slot across `All` and `LR`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DualScanSlotVerdict {
    pub slot_id: String,
    pub line_label: String,
    pub dual_verdict: String,
    pub all_winner: String,
    pub all_z: f64,
    pub all_ncc: f64,
    pub all_delta_z: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_winner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_z: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_ncc: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_delta_z: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_align_diff_px_all: Option<f64>,
}

/// Full dual-scan M10C report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DualScanEvaluationReport {
    pub schema: String,
    pub case_id: String,
    pub experiment_id: String,
    pub spec_digest: String,
    pub all_scan: SingleScanEvaluation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_scan: Option<SingleScanEvaluation>,
    pub consensus: Vec<DualScanSlotVerdict>,
}

/// Per-cell top-3 blind character match vote.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindCellVote {
    pub col_index: usize,
    pub x_center_full: f64,
    pub emitted_char: String,
    pub top_candidates: Vec<(String, f64)>,
}

/// Blind character lattice readout for one line strip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlindLineReadout {
    pub line_label: String,
    pub search_box: Rect,
    pub best_x_phase_full: f64,
    pub best_y_center_full: f64,
    pub mean_top1_ncc: f64,
    pub blind_text: String,
    pub cells: Vec<BlindCellVote>,
}

/// Precomputed 2D integral-image index for O(1) patch variance and SIMD-friendly NCC evaluation.
pub(crate) struct PatchCorrelationIndex {
    pub pw: usize,
    pub ph: usize,
    pub pixels: Vec<f32>,
    stride: usize,
    integ_sum: Vec<f64>,
    integ_sq: Vec<f64>,
}

impl PatchCorrelationIndex {
    pub fn from_image(img: &GrayImageU16) -> Self {
        let pw = img.width as usize;
        let ph = img.height as usize;
        let stride = pw + 1;
        let mut pixels = Vec::with_capacity(pw * ph);
        let mut integ_sum = vec![0.0f64; (ph + 1) * stride];
        let mut integ_sq = vec![0.0f64; (ph + 1) * stride];

        for y in 0..ph {
            let mut row_s = 0.0f64;
            let mut row_sq = 0.0f64;
            let img_row = y * pw;
            let cur_row = (y + 1) * stride;
            let prev_row = y * stride;
            for x in 0..pw {
                let pv = (img.pixels[img_row + x] as f32) / 65535.0;
                pixels.push(pv);
                let pf = pv as f64;
                row_s += pf;
                row_sq += pf * pf;
                integ_sum[cur_row + x + 1] = integ_sum[prev_row + x + 1] + row_s;
                integ_sq[cur_row + x + 1] = integ_sq[prev_row + x + 1] + row_sq;
            }
        }

        Self {
            pw,
            ph,
            pixels,
            stride,
            integ_sum,
            integ_sq,
        }
    }

    #[inline]
    pub fn eval_ncc_at(&self, ox: usize, oy: usize, tpl: &[f32], tw: usize, th: usize) -> f64 {
        let x1 = ox + tw;
        let y1 = oy + th;
        let s = self.stride;
        let r0 = oy * s;
        let r1 = y1 * s;
        let sum = self.integ_sum[r1 + x1] - self.integ_sum[r0 + x1] - self.integ_sum[r1 + ox]
            + self.integ_sum[r0 + ox];
        let sum_sq = self.integ_sq[r1 + x1] - self.integ_sq[r0 + x1] - self.integ_sq[r1 + ox]
            + self.integ_sq[r0 + ox];
        let tn = (tw * th) as f64;
        let var = (sum_sq - (sum * sum) / tn).max(0.0);
        if var < 1e-12 {
            return 0.0;
        }
        let mut dot = 0.0f64;
        for ty in 0..th {
            let p_start = (oy + ty) * self.pw + ox;
            let p_row = &self.pixels[p_start..p_start + tw];
            let t_row = &tpl[ty * tw..(ty + 1) * tw];
            let mut rdot = 0.0f32;
            for i in 0..tw {
                rdot += p_row[i] * t_row[i];
            }
            dot += rdot as f64;
        }
        (dot / var.sqrt()).clamp(-1.0, 1.0)
    }

    pub fn best_match_in_window(
        &self,
        tpl: &[f32],
        tw: usize,
        th: usize,
        x_min: usize,
        x_max: usize,
        y_min: usize,
        y_max: usize,
        step_x: usize,
        step_y: usize,
        refine: bool,
    ) -> (f64, usize, usize) {
        if tw >= self.pw || th >= self.ph || tw == 0 || th == 0 {
            return (-1.0, 0, 0);
        }
        let lim_x = self.pw - tw;
        let lim_y = self.ph - th;
        let x0 = x_min.min(lim_x);
        let x1 = x_max.min(lim_x);
        let y0 = y_min.min(lim_y);
        let y1 = y_max.min(lim_y);
        if x0 > x1 || y0 > y1 {
            return (-1.0, x0, y0);
        }

        let sx = step_x.max(1);
        let sy = step_y.max(1);
        let mut best_s = f64::NEG_INFINITY;
        let mut best_x = x0;
        let mut best_y = y0;

        let mut y = y0;
        while y <= y1 {
            let mut x = x0;
            while x <= x1 {
                let s = self.eval_ncc_at(x, y, tpl, tw, th);
                if s > best_s {
                    best_s = s;
                    best_x = x;
                    best_y = y;
                }
                x += sx;
            }
            y += sy;
        }

        if refine && (sx > 1 || sy > 1) {
            let rx0 = best_x.saturating_sub(sx).max(x0);
            let rx1 = (best_x + sx).min(x1);
            let ry0 = best_y.saturating_sub(sy).max(y0);
            let ry1 = (best_y + sy).min(y1);
            for yy in ry0..=ry1 {
                for xx in rx0..=rx1 {
                    let s = self.eval_ncc_at(xx, yy, tpl, tw, th);
                    if s > best_s {
                        best_s = s;
                        best_x = xx;
                        best_y = yy;
                    }
                }
            }
        }

        if best_s.is_finite() {
            (best_s, best_x, best_y)
        } else {
            (-1.0, x0, y0)
        }
    }

    pub fn best_match_full(
        &self,
        tpl: &[f32],
        tw: usize,
        th: usize,
        step_x: usize,
        step_y: usize,
        refine: bool,
    ) -> (f64, usize, usize) {
        self.best_match_in_window(tpl, tw, th, 0, self.pw, 0, self.ph, step_x, step_y, refine)
    }
}

/// Deterministic order-preserving parallel map using `std::thread::scope` (zero external crates).
pub(crate) fn parallel_map<T, R, F>(items: &[T], f: F) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(&T) -> R + Sync,
{
    if items.is_empty() {
        return Vec::new();
    }
    let n_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(items.len())
        .max(1);
    if n_threads <= 1 || items.len() < 4 {
        return items.iter().map(&f).collect();
    }
    let chunk_size = (items.len() + n_threads - 1) / n_threads;
    let chunks: Vec<&[T]> = items.chunks(chunk_size).collect();
    let f_ref = &f;
    let nested: Vec<Vec<R>> = std::thread::scope(|scope| {
        let handles: Vec<_> = chunks
            .into_iter()
            .map(|ch| scope.spawn(move || ch.iter().map(f_ref).collect::<Vec<R>>()))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("worker thread panicked"))
            .collect()
    });
    let mut out = Vec::with_capacity(items.len());
    for part in nested {
        out.extend(part);
    }
    out
}

fn best_template_match_multiscale(
    idx: &PatchCorrelationIndex,
    text: &str,
    base_params: &ForwardOpticsParams,
    pitch_scales: &[f64],
    step_x: usize,
    step_y: usize,
    refine: bool,
) -> (f64, usize, usize, f64) {
    let default_scales = [1.0f64];
    let scales = if pitch_scales.is_empty() {
        &default_scales[..]
    } else {
        pitch_scales
    };
    let mut best_s = f64::NEG_INFINITY;
    let mut best_x = 0usize;
    let mut best_y = 0usize;
    let mut best_sc = 1.0f64;
    for &sc in scales {
        let p = ForwardOpticsParams {
            char_pitch_px: (base_params.char_pitch_px * sc).max(3.0),
            ..*base_params
        };
        let (tw, th, tpl) = render_phrase_template(text, &p);
        let (s, x, y) = idx.best_match_full(&tpl, tw as usize, th as usize, step_x, step_y, refine);
        if s > best_s {
            best_s = s;
            best_x = x;
            best_y = y;
            best_sc = sc;
        }
    }
    if best_s.is_finite() {
        (best_s, best_x, best_y, best_sc)
    } else {
        (-1.0, 0, 0, 1.0)
    }
}

pub(crate) fn to_norm_f32(img: &GrayImageU16) -> Vec<f32> {
    img.pixels.iter().map(|&p| (p as f32) / 65535.0).collect()
}

pub(crate) fn scale_rect(r: Rect, scale: f64, max_w: u32, max_h: u32) -> Rect {
    let x = (r.x as f64 * scale)
        .round()
        .clamp(0.0, (max_w.saturating_sub(2)) as f64) as u32;
    let y = (r.y as f64 * scale)
        .round()
        .clamp(0.0, (max_h.saturating_sub(2)) as f64) as u32;
    let w = ((r.width as f64 * scale).round() as u32)
        .max(2)
        .min(max_w.saturating_sub(x));
    let h = ((r.height as f64 * scale).round() as u32)
        .max(2)
        .min(max_h.saturating_sub(y));
    Rect {
        x,
        y,
        width: w,
        height: h,
    }
}

/// Calibrate fixed-pitch teletype geometry & PSF blur against a known legible anchor phrase.
pub fn calibrate_forward_optics(
    img: &GrayImageU16,
    anchor: &AnchorCalibrationSpec,
    scale_vs_all: f64,
) -> Result<CalibratedOptics> {
    let box_s = scale_rect(anchor.search_box_all, scale_vs_all, img.width, img.height);
    let ds = (box_s.height / 72).clamp(1, 8);
    let patch_img = img.crop(box_s)?.downsample_box(ds)?;
    let patch_idx = PatchCorrelationIndex::from_image(&patch_img);

    let eff_scale = scale_vs_all / (ds as f64);
    let p_min = (anchor.pitch_min_px * eff_scale).max(4.0);
    let p_max = (anchor.pitch_max_px * eff_scale).max(p_min + 1.0);
    let h_min = (anchor.height_min_px * eff_scale).max(5.0);
    let h_max = (anchor.height_max_px * eff_scale).max(h_min + 1.0);

    let mut best_s = f64::NEG_INFINITY;
    let mut best_p = ForwardOpticsParams {
        char_pitch_px: 0.5 * (p_min + p_max),
        char_height_px: 0.5 * (h_min + h_max),
        glyph_width_ratio: 0.72,
        psf_sigma_x: 1.5,
        psf_sigma_y: 1.5,
        local_slope: 0.0,
    };
    let mut best_xy = (0usize, 0usize);

    // Stage 1: Coarse sweep over pitch, height, and isotropic PSF sigma.
    let p_steps = 8usize;
    let h_steps = 5usize;
    for pi in 0..=p_steps {
        let pitch = p_min + (p_max - p_min) * (pi as f64) / (p_steps as f64);
        for hi in 0..=h_steps {
            let ch_h = h_min + (h_max - h_min) * (hi as f64) / (h_steps as f64);
            for &sig in &[0.9, 1.8, 2.8] {
                let params = ForwardOpticsParams {
                    char_pitch_px: pitch,
                    char_height_px: ch_h,
                    glyph_width_ratio: 0.72,
                    psf_sigma_x: sig,
                    psf_sigma_y: sig,
                    local_slope: 0.0,
                };
                let (tw, th, tpl) = render_phrase_template(&anchor.text, &params);
                let (s, x, y) =
                    patch_idx.best_match_full(&tpl, tw as usize, th as usize, 2, 2, true);
                if s > best_s {
                    best_s = s;
                    best_p = params;
                    best_xy = (x, y);
                }
            }
        }
    }

    // Stage 2: Fine coordinate refinement over pitch, height, anisotropic PSF, width ratio, slope.
    let mut p_cur = best_p;
    let schedules = [
        (1.5, 1.5, 0.5, 0.06, 0.015),
        (0.75, 0.75, 0.25, 0.03, 0.008),
        (0.35, 0.35, 0.15, 0.02, 0.004),
    ];
    for (dp, dh, dsig, drat, dsl) in schedules {
        for _ in 0..3 {
            let mut improved = false;
            let cands = [
                ForwardOpticsParams {
                    char_pitch_px: (p_cur.char_pitch_px + dp).min(p_max),
                    ..p_cur
                },
                ForwardOpticsParams {
                    char_pitch_px: (p_cur.char_pitch_px - dp).max(p_min),
                    ..p_cur
                },
                ForwardOpticsParams {
                    char_height_px: (p_cur.char_height_px + dh).min(h_max),
                    ..p_cur
                },
                ForwardOpticsParams {
                    char_height_px: (p_cur.char_height_px - dh).max(h_min),
                    ..p_cur
                },
                ForwardOpticsParams {
                    psf_sigma_x: (p_cur.psf_sigma_x + dsig).min(5.0),
                    ..p_cur
                },
                ForwardOpticsParams {
                    psf_sigma_x: (p_cur.psf_sigma_x - dsig).max(0.4),
                    ..p_cur
                },
                ForwardOpticsParams {
                    psf_sigma_y: (p_cur.psf_sigma_y + dsig).min(5.0),
                    ..p_cur
                },
                ForwardOpticsParams {
                    psf_sigma_y: (p_cur.psf_sigma_y - dsig).max(0.4),
                    ..p_cur
                },
                ForwardOpticsParams {
                    glyph_width_ratio: (p_cur.glyph_width_ratio + drat).min(0.88),
                    ..p_cur
                },
                ForwardOpticsParams {
                    glyph_width_ratio: (p_cur.glyph_width_ratio - drat).max(0.55),
                    ..p_cur
                },
                ForwardOpticsParams {
                    local_slope: (p_cur.local_slope + dsl).min(0.06),
                    ..p_cur
                },
                ForwardOpticsParams {
                    local_slope: (p_cur.local_slope - dsl).max(-0.06),
                    ..p_cur
                },
            ];
            for cand in cands {
                let (tw, th, tpl) = render_phrase_template(&anchor.text, &cand);
                let (s, x, y) =
                    patch_idx.best_match_full(&tpl, tw as usize, th as usize, 1, 1, false);
                if s > best_s + 1e-5 {
                    best_s = s;
                    p_cur = cand;
                    best_xy = (x, y);
                    improved = true;
                }
            }
            if !improved {
                break;
            }
        }
    }

    let dsf = ds as f64;
    let params_full_res = ForwardOpticsParams {
        char_pitch_px: (p_cur.char_pitch_px * dsf * 100.0).round() / 100.0,
        char_height_px: (p_cur.char_height_px * dsf * 100.0).round() / 100.0,
        glyph_width_ratio: (p_cur.glyph_width_ratio * 1000.0).round() / 1000.0,
        psf_sigma_x: (p_cur.psf_sigma_x * dsf * 100.0).round() / 100.0,
        psf_sigma_y: (p_cur.psf_sigma_y * dsf * 100.0).round() / 100.0,
        local_slope: (p_cur.local_slope * 10000.0).round() / 10000.0,
    };

    Ok(CalibratedOptics {
        anchor_id: anchor.anchor_id.clone(),
        anchor_text: anchor.text.clone(),
        work_downsample: ds,
        params_work: ForwardOpticsParams {
            char_pitch_px: (p_cur.char_pitch_px * 1000.0).round() / 1000.0,
            char_height_px: (p_cur.char_height_px * 1000.0).round() / 1000.0,
            glyph_width_ratio: (p_cur.glyph_width_ratio * 1000.0).round() / 1000.0,
            psf_sigma_x: (p_cur.psf_sigma_x * 1000.0).round() / 1000.0,
            psf_sigma_y: (p_cur.psf_sigma_y * 1000.0).round() / 1000.0,
            local_slope: (p_cur.local_slope * 10000.0).round() / 10000.0,
        },
        params_full_res,
        anchor_ncc: (best_s * 100000.0).round() / 100000.0,
        anchor_x_full: (box_s.x as f64) + (best_xy.0 as f64) * dsf,
        anchor_y_full: (box_s.y as f64) + (best_xy.1 as f64) * dsf,
    })
}

fn space_mask_pattern(text: &str) -> String {
    text.chars()
        .map(|c| if c == ' ' { ' ' } else { 'X' })
        .collect()
}

fn random_matched_string(pattern: &str, rng: &mut ChaCha8Rng) -> String {
    const ALPHA: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    pattern
        .chars()
        .map(|c| {
            if c == ' ' {
                ' '
            } else {
                ALPHA[rng.gen_range(0..ALPHA.len())] as char
            }
        })
        .collect()
}

pub(crate) fn summarize_null(mut samples: Vec<f64>) -> NullDistributionStats {
    if samples.is_empty() {
        return NullDistributionStats {
            sample_count: 0,
            mean_ncc: 0.0,
            std_ncc: 0.01,
            p95_ncc: 0.0,
            max_ncc: 0.0,
        };
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = samples.len();
    let nf = n as f64;
    let mean = samples.iter().sum::<f64>() / nf;
    let var = samples
        .iter()
        .map(|&v| (v - mean) * (v - mean))
        .sum::<f64>()
        / nf;
    let std = var.sqrt();
    let p95_idx = ((n - 1) * 95) / 100;
    NullDistributionStats {
        sample_count: n,
        mean_ncc: (mean * 100000.0).round() / 100000.0,
        std_ncc: (std * 100000.0).round() / 100000.0,
        p95_ncc: (samples[p95_idx] * 100000.0).round() / 100000.0,
        max_ncc: (samples[n - 1] * 100000.0).round() / 100000.0,
    }
}

/// Evaluate all competing candidates for one slot against matched empirical null strings.
pub fn score_hypothesis_slot(
    img: &GrayImageU16,
    slot: &SlotHypothesisSpec,
    optics_full_res: &ForwardOpticsParams,
    scale_vs_all: f64,
    null_samples: usize,
    seed: u64,
) -> Result<SlotEvaluationResult> {
    let box_s = scale_rect(slot.search_box_all, scale_vs_all, img.width, img.height);
    let ds = (box_s.height / 72).clamp(1, 8);
    let patch_img = img.crop(box_s)?.downsample_box(ds)?;
    let patch_idx = PatchCorrelationIndex::from_image(&patch_img);

    let dsf = ds as f64;
    let local_params = ForwardOpticsParams {
        char_pitch_px: (optics_full_res.char_pitch_px / dsf).max(3.0),
        char_height_px: (optics_full_res.char_height_px / dsf).max(4.0),
        glyph_width_ratio: optics_full_res.glyph_width_ratio,
        psf_sigma_x: (optics_full_res.psf_sigma_x / dsf).max(0.3),
        psf_sigma_y: (optics_full_res.psf_sigma_y / dsf).max(0.3),
        local_slope: 0.0, // already V-fold rectified; allow tiny 2D shift search
    };

    // Pre-generate all distinct space-mask patterns' null strings serially for exact RNG determinism.
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut null_strings: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for cand in &slot.candidates {
        let pat = space_mask_pattern(&cand.text);
        null_strings.entry(pat.clone()).or_insert_with(|| {
            (0..null_samples)
                .map(|_| random_matched_string(&pat, &mut rng))
                .collect()
        });
    }

    let mut null_cache: BTreeMap<String, NullDistributionStats> = BTreeMap::new();
    for (pat, samples) in &null_strings {
        let scores = parallel_map(samples, |s_rand| {
            let (ns, _, _, _) = best_template_match_multiscale(
                &patch_idx,
                s_rand,
                &local_params,
                &slot.pitch_scales,
                2,
                2,
                true,
            );
            ns
        });
        null_cache.insert(pat.clone(), summarize_null(scores));
    }

    let cand_evals = parallel_map(&slot.candidates, |cand| {
        best_template_match_multiscale(
            &patch_idx,
            &cand.text,
            &local_params,
            &slot.pitch_scales,
            2,
            2,
            true,
        )
    });

    let mut ranked = Vec::with_capacity(slot.candidates.len());
    for (cand, (best_ncc, bx, by, _)) in slot.candidates.iter().zip(cand_evals.into_iter()) {
        let pat = space_mask_pattern(&cand.text);
        let null_stats = null_cache[&pat].clone();
        let denom = null_stats.std_ncc.max(0.01);
        let z = (best_ncc - null_stats.mean_ncc) / denom;
        let dv95 = best_ncc - null_stats.p95_ncc;
        ranked.push(CandidateScore {
            hypothesis_id: cand.hypothesis_id.clone(),
            family: cand.family.clone(),
            text: cand.text.clone(),
            best_ncc: (best_ncc * 100000.0).round() / 100000.0,
            best_x_full: (box_s.x as f64) + (bx as f64) * dsf,
            best_y_full: (box_s.y as f64) + (by as f64) * dsf,
            null_stats,
            z_score: (z * 1000.0).round() / 1000.0,
            delta_vs_p95: (dv95 * 100000.0).round() / 100000.0,
        });
    }

    ranked.sort_by(|a, b| {
        b.z_score
            .partial_cmp(&a.z_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let top = &ranked[0];
    let (delta_z, delta_ncc) = if ranked.len() >= 2 {
        (
            top.z_score - ranked[1].z_score,
            top.best_ncc - ranked[1].best_ncc,
        )
    } else {
        (top.z_score, top.best_ncc)
    };
    let verdict = if top.z_score < 3.0 {
        "UNDERDETERMINED"
    } else if delta_z >= 1.5 && delta_ncc >= 0.03 {
        "SUPPORTED"
    } else {
        "CONTESTED_ABOVE_NOISE"
    };

    Ok(SlotEvaluationResult {
        slot_id: slot.slot_id.clone(),
        line_label: slot.line_label.clone(),
        search_box: box_s,
        work_downsample: ds,
        verdict: verdict.to_string(),
        winning_hypothesis_id: top.hypothesis_id.clone(),
        delta_z_top2: (delta_z * 1000.0).round() / 1000.0,
        delta_ncc_top2: (delta_ncc * 100000.0).round() / 100000.0,
        ranked_candidates: ranked,
    })
}

fn evaluate_single_scan(
    label: &str,
    img: &GrayImageU16,
    scale_vs_all: f64,
    spec: &VisionHypothesisSpec,
) -> Result<SingleScanEvaluation> {
    let cal_left = calibrate_forward_optics(img, &spec.anchor, scale_vs_all)?;
    let cal_right = match &spec.right_anchor {
        Some(ra) => Some(calibrate_forward_optics(img, ra, scale_vs_all)?),
        None => None,
    };
    let mut slots = Vec::with_capacity(spec.slots.len());
    for (idx, slot) in spec.slots.iter().enumerate() {
        let slot_seed = spec.seed.wrapping_add((idx as u64 + 1) * 100_003);
        let slot_optics = if slot.wing.as_deref() == Some("right") {
            cal_right
                .as_ref()
                .map(|c| &c.params_full_res)
                .unwrap_or(&cal_left.params_full_res)
        } else {
            &cal_left.params_full_res
        };
        let res = score_hypothesis_slot(
            img,
            slot,
            slot_optics,
            scale_vs_all,
            spec.null_samples,
            slot_seed,
        )?;
        slots.push(res);
    }
    Ok(SingleScanEvaluation {
        scan_label: label.to_string(),
        width: img.width,
        height: img.height,
        scale_vs_all,
        calibrated_optics: cal_left,
        right_calibrated_optics: cal_right,
        slots,
    })
}

/// Evaluate a locked hypothesis spec independently on `All` and optionally `LR` mosaic.
pub fn evaluate_dual_scan_experiment(
    spec: &VisionHypothesisSpec,
    all_img: &GrayImageU16,
    lr_img: Option<&GrayImageU16>,
    lr_scale: f64,
) -> Result<DualScanEvaluationReport> {
    spec.validate()?;
    let all_scan = evaluate_single_scan("All", all_img, 1.0, spec)?;
    let lr_scan = match lr_img {
        Some(im) => Some(evaluate_single_scan("LR", im, lr_scale, spec)?),
        None => None,
    };

    let char_pitch_all = all_scan.calibrated_optics.params_full_res.char_pitch_px;
    let mut consensus = Vec::with_capacity(all_scan.slots.len());
    for (i, a_slot) in all_scan.slots.iter().enumerate() {
        let a_top = &a_slot.ranked_candidates[0];
        if let Some(lrs) = &lr_scan {
            let l_slot = &lrs.slots[i];
            let l_top = &l_slot.ranked_candidates[0];
            let x_diff = (l_top.best_x_full / lr_scale - a_top.best_x_full).abs();
            let aligned = x_diff <= 1.5 * char_pitch_all;
            let both_sig = a_top.z_score >= 3.0 && l_top.z_score >= 3.0;
            let same_winner = a_slot.winning_hypothesis_id == l_slot.winning_hypothesis_id;
            let dual_verdict = if !both_sig {
                if a_top.z_score < 3.0 && l_top.z_score < 3.0 {
                    "UNDERDETERMINED"
                } else {
                    "SCAN_DISAGREEMENT"
                }
            } else if same_winner
                && aligned
                && a_slot.delta_z_top2 >= 1.0
                && l_slot.delta_z_top2 >= 1.0
            {
                "CROSS_SCAN_SUPPORTED"
            } else if aligned
                && (!same_winner || a_slot.delta_z_top2 < 1.0 || l_slot.delta_z_top2 < 1.0)
            {
                "CONTESTED_ABOVE_NOISE"
            } else {
                "SCAN_DISAGREEMENT"
            };
            consensus.push(DualScanSlotVerdict {
                slot_id: a_slot.slot_id.clone(),
                line_label: a_slot.line_label.clone(),
                dual_verdict: dual_verdict.to_string(),
                all_winner: a_slot.winning_hypothesis_id.clone(),
                all_z: a_top.z_score,
                all_ncc: a_top.best_ncc,
                all_delta_z: a_slot.delta_z_top2,
                lr_winner: Some(l_slot.winning_hypothesis_id.clone()),
                lr_z: Some(l_top.z_score),
                lr_ncc: Some(l_top.best_ncc),
                lr_delta_z: Some(l_slot.delta_z_top2),
                x_align_diff_px_all: Some((x_diff * 100.0).round() / 100.0),
            });
        } else {
            consensus.push(DualScanSlotVerdict {
                slot_id: a_slot.slot_id.clone(),
                line_label: a_slot.line_label.clone(),
                dual_verdict: a_slot.verdict.clone(),
                all_winner: a_slot.winning_hypothesis_id.clone(),
                all_z: a_top.z_score,
                all_ncc: a_top.best_ncc,
                all_delta_z: a_slot.delta_z_top2,
                lr_winner: None,
                lr_z: None,
                lr_ncc: None,
                lr_delta_z: None,
                x_align_diff_px_all: None,
            });
        }
    }

    Ok(DualScanEvaluationReport {
        schema: "nullwake.vision_m10c_scores.v1".into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        spec_digest: spec.spec_digest.clone().unwrap_or_default(),
        all_scan,
        lr_scan,
        consensus,
    })
}

/// Zero-prior per-character lattice decoder using calibrated optical teletype templates.
pub fn decode_blind_line_lattice(
    img: &GrayImageU16,
    line_label: &str,
    search_box: Rect,
    optics_full_res: &ForwardOpticsParams,
) -> Result<BlindLineReadout> {
    search_box.validate_within(img.width, img.height)?;
    let ds = (search_box.height / 64).clamp(1, 8);
    let dsf = ds as f64;
    let patch_img = img.crop(search_box)?.downsample_box(ds)?;
    let patch_f = to_norm_f32(&patch_img);
    let pw = patch_img.width as usize;
    let ph = patch_img.height as usize;

    let local_p = ForwardOpticsParams {
        char_pitch_px: (optics_full_res.char_pitch_px / dsf).max(3.0),
        char_height_px: (optics_full_res.char_height_px / dsf).max(4.0),
        glyph_width_ratio: optics_full_res.glyph_width_ratio,
        psf_sigma_x: (optics_full_res.psf_sigma_x / dsf).max(0.3),
        psf_sigma_y: (optics_full_res.psf_sigma_y / dsf).max(0.3),
        local_slope: 0.0,
    };

    const CHARSET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ .,\"-";
    let templates: Vec<(char, usize, usize, Vec<f32>)> = CHARSET
        .chars()
        .map(|ch| {
            let (tw, th, t) = render_single_char_template(ch, &local_p);
            (ch, tw as usize, th as usize, t)
        })
        .collect();
    let tw = templates[0].1;
    let th = templates[0].2;
    let pitch = local_p.char_pitch_px;
    let tn = (tw * th) as f64;

    let cell_ncc = |ox: usize, oy: usize, tpl: &[f32]| -> f64 {
        if ox + tw > pw || oy + th > ph {
            return -1.0;
        }
        let mut s = 0.0f64;
        let mut ss = 0.0f64;
        let mut d = 0.0f64;
        for ty in 0..th {
            let pr = (oy + ty) * pw + ox;
            let tr = ty * tw;
            for tx in 0..tw {
                let pv = patch_f[pr + tx] as f64;
                s += pv;
                ss += pv * pv;
                d += pv * (tpl[tr + tx] as f64);
            }
        }
        let var = (ss - s * s / tn).max(0.0);
        if var < 1e-12 {
            0.0
        } else {
            (d / var.sqrt()).clamp(-1.0, 1.0)
        }
    };

    // Sweep phase `(x_phase, y0)` to lock onto the best fixed-pitch character lattice.
    let mut best_mean = f64::NEG_INFINITY;
    let mut best_phase = 0.0f64;
    let mut best_oy = 0usize;
    let max_oy = ph.saturating_sub(th);
    let phase_steps = 8usize;
    let y_step = (max_oy / 16).max(1);

    for pi in 0..phase_steps {
        let phase = pitch * (pi as f64) / (phase_steps as f64);
        let mut oy = 0usize;
        while oy <= max_oy {
            let mut sum_top = 0.0f64;
            let mut cols = 0usize;
            let mut c_idx = 0usize;
            loop {
                let ox_f = phase + (c_idx as f64) * pitch;
                let ox = ox_f.round() as usize;
                if ox + tw > pw {
                    break;
                }
                let mut top = f64::NEG_INFINITY;
                for &(ch, _, _, ref tpl) in &templates {
                    if ch == ' ' {
                        continue;
                    }
                    let sc = cell_ncc(ox, oy, tpl);
                    if sc > top {
                        top = sc;
                    }
                }
                sum_top += top;
                cols += 1;
                c_idx += 1;
            }
            if cols > 0 {
                let m = sum_top / (cols as f64);
                if m > best_mean {
                    best_mean = m;
                    best_phase = phase;
                    best_oy = oy;
                }
            }
            oy += y_step;
        }
    }

    // Decode top-3 votes at every cell along the locked lattice.
    let mut cells = Vec::new();
    let mut blind_text = String::new();
    let mut c_idx = 0usize;
    loop {
        let ox_f = best_phase + (c_idx as f64) * pitch;
        let ox = ox_f.round() as usize;
        if ox + tw > pw {
            break;
        }
        // Check cell contrast to identify likely blank spaces cleanly.
        let mut cs = 0.0f64;
        let mut css = 0.0f64;
        for ty in 0..th {
            let pr = (best_oy + ty) * pw + ox;
            for tx in 0..tw {
                let pv = patch_f[pr + tx] as f64;
                cs += pv;
                css += pv * pv;
            }
        }
        let cell_std = ((css / tn - (cs / tn).powi(2)).max(0.0)).sqrt();
        let mut votes: Vec<(char, f64)> = templates
            .iter()
            .filter(|(ch, _, _, _)| *ch != ' ')
            .map(|&(ch, _, _, ref tpl)| (ch, cell_ncc(ox, best_oy, tpl)))
            .collect();
        votes.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let top1 = votes[0];
        let top2 = votes[1];
        let emitted = if cell_std < 0.025 {
            ' '
        } else if top1.1 >= 0.28 && (top1.1 - top2.1) >= 0.03 {
            top1.0
        } else {
            '?'
        };
        blind_text.push(emitted);
        cells.push(BlindCellVote {
            col_index: c_idx,
            x_center_full: (search_box.x as f64) + (ox_f + 0.5 * (tw as f64)) * dsf,
            emitted_char: emitted.to_string(),
            top_candidates: votes
                .iter()
                .take(3)
                .map(|&(ch, sc)| (ch.to_string(), (sc * 10000.0).round() / 10000.0))
                .collect(),
        });
        c_idx += 1;
    }

    Ok(BlindLineReadout {
        line_label: line_label.to_string(),
        search_box,
        best_x_phase_full: (best_phase * dsf * 100.0).round() / 100.0,
        best_y_center_full: (search_box.y as f64) + ((best_oy as f64) + 0.5 * (th as f64)) * dsf,
        mean_top1_ncc: (best_mean * 100000.0).round() / 100000.0,
        blind_text,
        cells,
    })
}
