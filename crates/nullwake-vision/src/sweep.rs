//! Fixed-position single-word dictionary sweeps with gap-matched empirical null controls
//! and per-wing dual-scan consensus (M10D).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use nullwake_research::{hash_json, is_valid_sha256_hex};
use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::error::{Result, VisionError};
use crate::font::{render_phrase_template, ForwardOpticsParams};
use crate::raster::{GrayImageU16, Rect};
use crate::score::{
    calibrate_forward_optics, parallel_map, summarize_null, AnchorCalibrationSpec,
    CalibratedOptics, NullDistributionStats, PatchCorrelationIndex,
};

pub const WORD_SWEEP_SPEC_SCHEMA_VERSION: &str = "1.0.0";

fn default_anchor_mode() -> String {
    "phrase_start".to_string()
}

/// One locked phrase frame with a single-word substitution gap to sweep.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WordSweepSlotSpec {
    pub sweep_id: String,
    pub line_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wing: Option<String>,
    pub prefix: String,
    pub suffix: String,
    pub anchor_x_all: f64,
    pub anchor_y_all: f64,
    #[serde(default = "default_anchor_mode")]
    pub anchor_mode: String,
    pub jitter_x_px: u32,
    pub jitter_y_px: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pitch_scales: Vec<f64>,
    pub word_list: Vec<String>,
}

/// Pre-registered, digest-locked M10D word-sweep specification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VisionWordSweepSpec {
    pub schema_version: String,
    pub case_id: String,
    pub experiment_id: String,
    pub seed: u64,
    pub null_samples: usize,
    pub anchor: AnchorCalibrationSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right_anchor: Option<AnchorCalibrationSpec>,
    pub sweeps: Vec<WordSweepSlotSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec_digest: Option<String>,
}

impl VisionWordSweepSpec {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != WORD_SWEEP_SPEC_SCHEMA_VERSION {
            return Err(VisionError::InvalidParameter(format!(
                "unsupported word sweep spec schema_version '{}'; expected '{}'",
                self.schema_version, WORD_SWEEP_SPEC_SCHEMA_VERSION
            )));
        }
        if self.anchor.text.trim().is_empty() || self.sweeps.is_empty() {
            return Err(VisionError::InvalidParameter(
                "word sweep spec requires non-empty anchor text and at least one sweep".into(),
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
        for sw in &self.sweeps {
            if sw.word_list.is_empty() {
                return Err(VisionError::InvalidParameter(format!(
                    "sweep '{}' has empty word_list",
                    sw.sweep_id
                )));
            }
            if let Some(w) = &sw.wing {
                if w != "left" && w != "right" {
                    return Err(VisionError::InvalidParameter(format!(
                        "sweep '{}' has invalid wing '{}'; expected 'left' or 'right'",
                        sw.sweep_id, w
                    )));
                }
            }
            if sw.anchor_mode != "phrase_start" && sw.anchor_mode != "suffix_start" {
                return Err(VisionError::InvalidParameter(format!(
                    "sweep '{}' has invalid anchor_mode '{}'; expected 'phrase_start' or 'suffix_start'",
                    sw.sweep_id, sw.anchor_mode
                )));
            }
            for &sc in &sw.pitch_scales {
                if !sc.is_finite() || !(0.85..=1.15).contains(&sc) {
                    return Err(VisionError::InvalidParameter(format!(
                        "sweep '{}' pitch_scale {} out of allowed range [0.85, 1.15]",
                        sw.sweep_id, sc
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

/// Score for one candidate word substituted into a locked frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WordCandidateScore {
    pub word: String,
    pub full_text: String,
    pub word_len: usize,
    pub best_ncc: f64,
    pub best_x_full: f64,
    pub best_y_full: f64,
    pub best_pitch_scale: f64,
    pub gap_null_stats: NullDistributionStats,
    pub z_gap: f64,
    pub delta_vs_p95: f64,
}

/// Single-scan result for one fixed-position word sweep slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WordSweepSlotResult {
    pub sweep_id: String,
    pub line_label: String,
    pub wing: String,
    pub work_downsample: u32,
    pub tested_words: usize,
    pub verdict: String,
    pub top_word: String,
    pub delta_z_top2: f64,
    pub delta_ncc_top2: f64,
    pub ranked_words: Vec<WordCandidateScore>,
}

/// Complete single-scan word sweep run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SingleScanWordSweep {
    pub scan_label: String,
    pub width: u32,
    pub height: u32,
    pub scale_vs_all: f64,
    pub calibrated_optics: CalibratedOptics,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right_calibrated_optics: Option<CalibratedOptics>,
    pub sweeps: Vec<WordSweepSlotResult>,
}

/// Combined rank entry across `All` and `LR` scans.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombinedWordRank {
    pub word: String,
    pub mean_z_gap: f64,
    pub all_z_gap: f64,
    pub all_rank: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_z_gap: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_rank: Option<usize>,
    pub all_ncc: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_ncc: Option<f64>,
}

/// Dual-scan consensus for one word sweep slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DualScanWordConsensus {
    pub sweep_id: String,
    pub line_label: String,
    pub dual_verdict: String,
    pub all_top_word: String,
    pub all_z_gap: f64,
    pub all_ncc: f64,
    pub all_delta_z: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_top_word: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_z_gap: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_ncc: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_delta_z: Option<f64>,
    pub combined_top_words: Vec<CombinedWordRank>,
}

/// Full dual-scan M10D word-sweep report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DualScanWordSweepReport {
    pub schema: String,
    pub case_id: String,
    pub experiment_id: String,
    pub spec_digest: String,
    pub all_scan: SingleScanWordSweep,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_scan: Option<SingleScanWordSweep>,
    pub consensus: Vec<DualScanWordConsensus>,
}

fn gap_pattern(word: &str) -> String {
    word.chars()
        .map(|c| if c == ' ' { ' ' } else { 'X' })
        .collect()
}

fn random_gap_word(pattern: &str, rng: &mut ChaCha8Rng) -> String {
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

/// Evaluate one word-sweep slot on a single scan with gap-matched empirical null controls.
pub fn score_word_sweep_slot(
    img: &GrayImageU16,
    sweep: &WordSweepSlotSpec,
    optics_full_res: &ForwardOpticsParams,
    scale_vs_all: f64,
    null_samples: usize,
    seed: u64,
) -> Result<WordSweepSlotResult> {
    let wing = sweep.wing.clone().unwrap_or_else(|| "left".to_string());
    let ds = ((optics_full_res.char_height_px / 22.0).round() as u32).clamp(1, 8);
    let dsf = ds as f64;

    // Deduplicate words while preserving deterministic order (uppercase normalized).
    let mut seen = BTreeSet::new();
    let mut words = Vec::with_capacity(sweep.word_list.len());
    for raw in &sweep.word_list {
        let w = raw.to_ascii_uppercase();
        if !w.is_empty() && seen.insert(w.clone()) {
            words.push(w);
        }
    }
    if words.is_empty() {
        return Err(VisionError::InvalidParameter(format!(
            "sweep '{}' contains no non-empty words after deduplication",
            sweep.sweep_id
        )));
    }

    let default_scales = [1.0f64];
    let scales = if sweep.pitch_scales.is_empty() {
        &default_scales[..]
    } else {
        &sweep.pitch_scales[..]
    };
    let max_scale = scales.iter().copied().fold(1.0f64, f64::max);
    let min_scale = scales.iter().copied().fold(1.0f64, f64::min);

    let prefix_len = sweep.prefix.chars().count();
    let suffix_len = sweep.suffix.chars().count();
    let max_word_len = words.iter().map(|w| w.chars().count()).max().unwrap_or(1);
    let max_total_len = prefix_len + max_word_len + suffix_len;

    let anchor_x_full = sweep.anchor_x_all * scale_vs_all;
    let anchor_y_full = sweep.anchor_y_all * scale_vs_all;
    let jitter_x_full = (sweep.jitter_x_px as f64) * scale_vs_all;
    let jitter_y_full = (sweep.jitter_y_px as f64) * scale_vs_all;

    let pitch_full = optics_full_res.char_pitch_px;
    let psf_pad_x_full = (optics_full_res.psf_sigma_x * 6.0).max(16.0);
    let psf_pad_y_full = (optics_full_res.psf_sigma_y * 6.0).max(16.0);

    let (crop_x0_f, crop_x1_f) = if sweep.anchor_mode == "suffix_start" {
        let min_start =
            anchor_x_full - ((prefix_len + max_word_len) as f64) * pitch_full * max_scale;
        let max_end = anchor_x_full + (suffix_len as f64) * pitch_full * max_scale;
        (
            min_start - jitter_x_full - psf_pad_x_full,
            max_end + jitter_x_full + psf_pad_x_full,
        )
    } else {
        let _ = min_scale;
        (
            anchor_x_full - jitter_x_full - psf_pad_x_full,
            anchor_x_full
                + (max_total_len as f64) * pitch_full * max_scale
                + jitter_x_full
                + psf_pad_x_full,
        )
    };
    let crop_y0_f = anchor_y_full - jitter_y_full - psf_pad_y_full;
    let crop_y1_f =
        anchor_y_full + optics_full_res.char_height_px + jitter_y_full + 2.0 * psf_pad_y_full;

    let cx0 = crop_x0_f
        .floor()
        .clamp(0.0, (img.width.saturating_sub(2)) as f64) as u32;
    let cy0 = crop_y0_f
        .floor()
        .clamp(0.0, (img.height.saturating_sub(2)) as f64) as u32;
    let cx1 = crop_x1_f.ceil().clamp((cx0 + 2) as f64, img.width as f64) as u32;
    let cy1 = crop_y1_f.ceil().clamp((cy0 + 2) as f64, img.height as f64) as u32;

    let crop_rect = Rect {
        x: cx0,
        y: cy0,
        width: cx1 - cx0,
        height: cy1 - cy0,
    };
    let patch_img = img.crop(crop_rect)?.downsample_box(ds)?;
    let patch_idx = PatchCorrelationIndex::from_image(&patch_img);

    let local_base = ForwardOpticsParams {
        char_pitch_px: (optics_full_res.char_pitch_px / dsf).max(3.0),
        char_height_px: (optics_full_res.char_height_px / dsf).max(4.0),
        glyph_width_ratio: optics_full_res.glyph_width_ratio,
        psf_sigma_x: (optics_full_res.psf_sigma_x / dsf).max(0.3),
        psf_sigma_y: (optics_full_res.psf_sigma_y / dsf).max(0.3),
        local_slope: 0.0,
    };

    let jitter_x_work = (jitter_x_full / dsf).ceil() as usize;
    let jitter_y_work = (jitter_y_full / dsf).ceil() as usize;
    let anchor_x_work = (anchor_x_full - (crop_rect.x as f64)) / dsf;
    let anchor_y_work = (anchor_y_full - (crop_rect.y as f64)) / dsf;

    let eval_phrase = |text: &str, word_len: usize| -> (f64, usize, usize, f64) {
        let mut best_s = f64::NEG_INFINITY;
        let mut best_x = 0usize;
        let mut best_y = 0usize;
        let mut best_sc = 1.0f64;

        for &sc in scales {
            let p = ForwardOpticsParams {
                char_pitch_px: (local_base.char_pitch_px * sc).max(3.0),
                ..local_base
            };
            let (tw, th, tpl) = render_phrase_template(text, &p);
            let exp_x = if sweep.anchor_mode == "suffix_start" {
                anchor_x_work - ((prefix_len + word_len) as f64) * p.char_pitch_px
            } else {
                anchor_x_work
            };
            let exp_y = anchor_y_work;
            let x_center = exp_x.round().max(0.0) as usize;
            let y_center = exp_y.round().max(0.0) as usize;
            let x_min = x_center.saturating_sub(jitter_x_work);
            let x_max = x_center.saturating_add(jitter_x_work);
            let y_min = y_center.saturating_sub(jitter_y_work);
            let y_max = y_center.saturating_add(jitter_y_work);

            let (s, ox, oy) = patch_idx.best_match_in_window(
                &tpl,
                tw as usize,
                th as usize,
                x_min,
                x_max,
                y_min,
                y_max,
                2,
                2,
                true,
            );
            if s > best_s {
                best_s = s;
                best_x = ox;
                best_y = oy;
                best_sc = sc;
            }
        }
        if best_s.is_finite() {
            (best_s, best_x, best_y, best_sc)
        } else {
            (-1.0, 0, 0, 1.0)
        }
    };

    // Pre-generate all distinct gap patterns' null words serially for exact RNG determinism.
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut null_words_by_pat: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for word in &words {
        let pat = gap_pattern(word);
        null_words_by_pat.entry(pat.clone()).or_insert_with(|| {
            (0..null_samples)
                .map(|_| random_gap_word(&pat, &mut rng))
                .collect()
        });
    }

    let mut null_cache: BTreeMap<String, NullDistributionStats> = BTreeMap::new();
    for (pat, rand_words) in &null_words_by_pat {
        let wlen = pat.chars().count();
        let scores = parallel_map(rand_words, |rw| {
            let rtext = format!("{}{}{}", sweep.prefix, rw, sweep.suffix);
            let (ns, _, _, _) = eval_phrase(&rtext, wlen);
            ns
        });
        null_cache.insert(pat.clone(), summarize_null(scores));
    }

    let word_evals = parallel_map(&words, |word| {
        let wlen = word.chars().count();
        let full_text = format!("{}{}{}", sweep.prefix, word, sweep.suffix);
        eval_phrase(&full_text, wlen)
    });

    let mut ranked = Vec::with_capacity(words.len());
    for (word, (best_ncc, bx, by, best_sc)) in words.iter().zip(word_evals.into_iter()) {
        let wlen = word.chars().count();
        let full_text = format!("{}{}{}", sweep.prefix, word, sweep.suffix);
        let pat = gap_pattern(word);
        let gap_null_stats = null_cache[&pat].clone();

        let denom = gap_null_stats.std_ncc.max(0.005);
        let z_gap = (best_ncc - gap_null_stats.mean_ncc) / denom;
        let dv95 = best_ncc - gap_null_stats.p95_ncc;

        ranked.push(WordCandidateScore {
            word: word.clone(),
            full_text,
            word_len: wlen,
            best_ncc: (best_ncc * 100000.0).round() / 100000.0,
            best_x_full: (crop_rect.x as f64) + (bx as f64) * dsf,
            best_y_full: (crop_rect.y as f64) + (by as f64) * dsf,
            best_pitch_scale: best_sc,
            gap_null_stats,
            z_gap: (z_gap * 1000.0).round() / 1000.0,
            delta_vs_p95: (dv95 * 100000.0).round() / 100000.0,
        });
    }

    ranked.sort_by(|a, b| {
        b.z_gap
            .partial_cmp(&a.z_gap)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                b.best_ncc
                    .partial_cmp(&a.best_ncc)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });

    let top = &ranked[0];
    let (delta_z, delta_ncc) = if ranked.len() >= 2 {
        (
            top.z_gap - ranked[1].z_gap,
            top.best_ncc - ranked[1].best_ncc,
        )
    } else {
        (top.z_gap, top.best_ncc)
    };
    let verdict = if top.z_gap >= 3.5 && delta_z >= 1.0 && delta_ncc >= 0.015 {
        "SUPPORTED"
    } else if top.z_gap >= 3.0 {
        "CONTESTED_ABOVE_NOISE"
    } else {
        "UNDERDETERMINED"
    };

    Ok(WordSweepSlotResult {
        sweep_id: sweep.sweep_id.clone(),
        line_label: sweep.line_label.clone(),
        wing,
        work_downsample: ds,
        tested_words: words.len(),
        verdict: verdict.to_string(),
        top_word: top.word.clone(),
        delta_z_top2: (delta_z * 1000.0).round() / 1000.0,
        delta_ncc_top2: (delta_ncc * 100000.0).round() / 100000.0,
        ranked_words: ranked,
    })
}

fn evaluate_single_scan_sweeps(
    label: &str,
    img: &GrayImageU16,
    scale_vs_all: f64,
    spec: &VisionWordSweepSpec,
) -> Result<SingleScanWordSweep> {
    let cal_left = calibrate_forward_optics(img, &spec.anchor, scale_vs_all)?;
    let cal_right = match &spec.right_anchor {
        Some(ra) => Some(calibrate_forward_optics(img, ra, scale_vs_all)?),
        None => None,
    };

    let mut sweeps = Vec::with_capacity(spec.sweeps.len());
    for (idx, sw) in spec.sweeps.iter().enumerate() {
        let sw_seed = spec.seed.wrapping_add((idx as u64 + 1) * 100_003);
        let opt = if sw.wing.as_deref() == Some("right") {
            cal_right
                .as_ref()
                .map(|c| &c.params_full_res)
                .unwrap_or(&cal_left.params_full_res)
        } else {
            &cal_left.params_full_res
        };
        let res = score_word_sweep_slot(img, sw, opt, scale_vs_all, spec.null_samples, sw_seed)?;
        sweeps.push(res);
    }

    Ok(SingleScanWordSweep {
        scan_label: label.to_string(),
        width: img.width,
        height: img.height,
        scale_vs_all,
        calibrated_optics: cal_left,
        right_calibrated_optics: cal_right,
        sweeps,
    })
}

/// Evaluate a locked word-sweep spec independently across `All` and optionally `LR`.
pub fn evaluate_dual_scan_word_sweeps(
    spec: &VisionWordSweepSpec,
    all_img: &GrayImageU16,
    lr_img: Option<&GrayImageU16>,
    lr_scale: f64,
) -> Result<DualScanWordSweepReport> {
    spec.validate()?;
    let all_scan = evaluate_single_scan_sweeps("All", all_img, 1.0, spec)?;
    let lr_scan = match lr_img {
        Some(im) => Some(evaluate_single_scan_sweeps("LR", im, lr_scale, spec)?),
        None => None,
    };

    let mut consensus = Vec::with_capacity(all_scan.sweeps.len());
    for (i, a_sw) in all_scan.sweeps.iter().enumerate() {
        let a_top = &a_sw.ranked_words[0];
        if let Some(lrs) = &lr_scan {
            let l_sw = &lrs.sweeps[i];
            let l_top = &l_sw.ranked_words[0];
            let same_top = a_sw.top_word == l_sw.top_word;
            let dual_verdict = if a_top.z_gap >= 3.5
                && l_top.z_gap >= 3.5
                && same_top
                && a_sw.delta_z_top2 >= 0.8
                && l_sw.delta_z_top2 >= 0.8
            {
                "CROSS_SCAN_SUPPORTED"
            } else if a_top.z_gap >= 3.0 && l_top.z_gap >= 3.0 {
                "CONTESTED_ABOVE_NOISE"
            } else if a_top.z_gap >= 3.0 || l_top.z_gap >= 3.0 {
                "SCAN_DISAGREEMENT"
            } else {
                "UNDERDETERMINED"
            };

            let lr_map: BTreeMap<&str, (usize, &WordCandidateScore)> = l_sw
                .ranked_words
                .iter()
                .enumerate()
                .map(|(r, c)| (c.word.as_str(), (r + 1, c)))
                .collect();

            let mut combined: Vec<CombinedWordRank> = a_sw
                .ranked_words
                .iter()
                .enumerate()
                .map(|(r, ac)| {
                    let (lr_rank, lr_z, lr_ncc) = match lr_map.get(ac.word.as_str()) {
                        Some(&(lr_r, lc)) => (Some(lr_r), Some(lc.z_gap), Some(lc.best_ncc)),
                        None => (None, None, None),
                    };
                    let mean_z = match lr_z {
                        Some(lz) => ((0.5 * (ac.z_gap + lz)) * 1000.0).round() / 1000.0,
                        None => ac.z_gap,
                    };
                    CombinedWordRank {
                        word: ac.word.clone(),
                        mean_z_gap: mean_z,
                        all_z_gap: ac.z_gap,
                        all_rank: r + 1,
                        lr_z_gap: lr_z,
                        lr_rank,
                        all_ncc: ac.best_ncc,
                        lr_ncc,
                    }
                })
                .collect();
            combined.sort_by(|a, b| {
                b.mean_z_gap
                    .partial_cmp(&a.mean_z_gap)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            combined.truncate(15);

            consensus.push(DualScanWordConsensus {
                sweep_id: a_sw.sweep_id.clone(),
                line_label: a_sw.line_label.clone(),
                dual_verdict: dual_verdict.to_string(),
                all_top_word: a_sw.top_word.clone(),
                all_z_gap: a_top.z_gap,
                all_ncc: a_top.best_ncc,
                all_delta_z: a_sw.delta_z_top2,
                lr_top_word: Some(l_sw.top_word.clone()),
                lr_z_gap: Some(l_top.z_gap),
                lr_ncc: Some(l_top.best_ncc),
                lr_delta_z: Some(l_sw.delta_z_top2),
                combined_top_words: combined,
            });
        } else {
            let combined: Vec<CombinedWordRank> = a_sw
                .ranked_words
                .iter()
                .enumerate()
                .take(15)
                .map(|(r, ac)| CombinedWordRank {
                    word: ac.word.clone(),
                    mean_z_gap: ac.z_gap,
                    all_z_gap: ac.z_gap,
                    all_rank: r + 1,
                    lr_z_gap: None,
                    lr_rank: None,
                    all_ncc: ac.best_ncc,
                    lr_ncc: None,
                })
                .collect();
            consensus.push(DualScanWordConsensus {
                sweep_id: a_sw.sweep_id.clone(),
                line_label: a_sw.line_label.clone(),
                dual_verdict: a_sw.verdict.clone(),
                all_top_word: a_sw.top_word.clone(),
                all_z_gap: a_top.z_gap,
                all_ncc: a_top.best_ncc,
                all_delta_z: a_sw.delta_z_top2,
                lr_top_word: None,
                lr_z_gap: None,
                lr_ncc: None,
                lr_delta_z: None,
                combined_top_words: combined,
            });
        }
    }

    Ok(DualScanWordSweepReport {
        schema: "nullwake.vision_m10d_word_sweeps.v1".into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        spec_digest: spec.spec_digest.clone().unwrap_or_default(),
        all_scan,
        lr_scan,
        consensus,
    })
}
