//! Rectified text-line baseline and fixed-pitch teletype column extraction.

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::mask::OcclusionMask;
use crate::raster::GrayImageU16;

/// Extracted horizontal text line metadata on a rectified flat-fielded memo image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetectedLine {
    pub line_index: usize,
    pub y_center_px: f64,
    pub y_top_px: u32,
    pub y_bot_px: u32,
    pub trough_depth: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_char_pitch_px: Option<f64>,
    pub char_pitch_strength: f64,
    pub valid_width_px: u32,
    pub line_snr: f64,
}

/// Complete line and fixed-pitch layout extraction report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoLayoutReport {
    pub width: u32,
    pub height: u32,
    pub detected_lines: Vec<DetectedLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub median_line_pitch_px: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub median_char_pitch_px: Option<f64>,
    pub valid_mask_fraction: f64,
}

fn smooth_1d(src: &[f64], radius: usize) -> Vec<f64> {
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
        out[i] = s / ((hi - lo + 1) as f64);
    }
    out
}

fn median_of(mut vals: Vec<f64>) -> Option<f64> {
    if vals.is_empty() {
        return None;
    }
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let m = vals.len() / 2;
    if vals.len() % 2 == 1 {
        Some(vals[m])
    } else {
        Some(0.5 * (vals[m - 1] + vals[m]))
    }
}

/// Detect dark typed-text line rows and estimate fixed-pitch teletype character advance.
pub fn extract_memo_layout(
    rectified_flat: &GrayImageU16,
    mask: Option<&OcclusionMask>,
    min_line_pitch_px: u32,
    char_pitch_range_px: (u32, u32),
) -> Result<MemoLayoutReport> {
    let w = rectified_flat.width as usize;
    let h = rectified_flat.height as usize;
    let min_pitch = min_line_pitch_px.max(8) as usize;

    // 1. Vertical mean intensity profile over unmasked pixels.
    let mut row_mean = vec![0.5f64; h];
    let mut row_valid = vec![0usize; h];
    for y in 0..h {
        let mut s = 0.0f64;
        let mut c = 0usize;
        for x in 0..w {
            let ok = mask.map(|m| m.is_valid(x as u32, y as u32)).unwrap_or(true);
            if ok {
                s += (rectified_flat.get(x as u32, y as u32) as f64) / 65535.0;
                c += 1;
            }
        }
        row_valid[y] = c;
        if c > 0 {
            row_mean[y] = s / (c as f64);
        }
    }

    let smooth_r = (min_pitch / 10).clamp(2, 12);
    let sm = smooth_1d(&row_mean, smooth_r);
    let bg = smooth_1d(&sm, (min_pitch / 2).max(10));
    let resid: Vec<f64> = sm.iter().zip(bg.iter()).map(|(&a, &b)| b - a).collect(); // positive = dark ink line

    let r_mean = resid.iter().sum::<f64>() / (h.max(1) as f64);
    let r_std =
        (resid.iter().map(|&v| (v - r_mean).powi(2)).sum::<f64>() / (h.max(1) as f64)).sqrt();
    let threshold = 0.35 * r_std;

    // Collect local maxima of darkness residual with minimum valid row coverage.
    let min_row_cov = (w / 6).max(4);
    let mut candidates: Vec<(usize, f64)> = Vec::new();
    for y in 2..(h.saturating_sub(2)) {
        if row_valid[y] < min_row_cov {
            continue;
        }
        let v = resid[y];
        if v <= threshold {
            continue;
        }
        if v >= resid[y - 1] && v >= resid[y + 1] && v >= resid[y - 2] && v >= resid[y + 2] {
            candidates.push((y, v));
        }
    }

    // Greedy non-maximum suppression separated by `min_pitch`.
    candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut chosen: Vec<(usize, f64)> = Vec::new();
    for (y, score) in candidates {
        if chosen
            .iter()
            .all(|&(cy, _)| (y as isize - cy as isize).unsigned_abs() >= min_pitch)
        {
            chosen.push((y, score));
        }
    }
    chosen.sort_by_key(|&(y, _)| y);

    // Estimate median inter-line pitch for band sizing.
    let line_gaps: Vec<f64> = chosen
        .windows(2)
        .map(|pair| (pair[1].0 - pair[0].0) as f64)
        .collect();
    let med_line_pitch = median_of(line_gaps);
    let band_half = (med_line_pitch.unwrap_or(min_pitch as f64) * 0.32)
        .round()
        .max(3.0) as usize;

    // 2. Per-line horizontal autocorrelation for fixed-pitch teletype character advance.
    let (lag_lo, lag_hi) = (
        char_pitch_range_px.0.max(2) as usize,
        char_pitch_range_px.1.max(char_pitch_range_px.0 + 1) as usize,
    );
    let mut lines = Vec::with_capacity(chosen.len());
    let mut pitch_samples = Vec::new();

    for (idx, &(yc, depth)) in chosen.iter().enumerate() {
        let y_top = yc.saturating_sub(band_half);
        let y_bot = (yc + band_half).min(h - 1);
        let mut col_dark = vec![0.0f64; w];
        let mut col_ok = vec![false; w];
        let mut col_samples: Vec<f64> = Vec::with_capacity(y_bot - y_top + 1);
        let mut valid_w = 0u32;
        for x in 0..w {
            col_samples.clear();
            for y in y_top..=y_bot {
                let ok = mask.map(|m| m.is_valid(x as u32, y as u32)).unwrap_or(true);
                if ok {
                    col_samples
                        .push(1.0 - (rectified_flat.get(x as u32, y as u32) as f64) / 65535.0);
                }
            }
            if !col_samples.is_empty() {
                col_samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let p90_idx = ((col_samples.len() - 1) * 90) / 100;
                col_dark[x] = col_samples[p90_idx];
                col_ok[x] = true;
                valid_w += 1;
            }
        }

        // Mean-center valid column profile.
        let valid_vals: Vec<f64> = col_dark
            .iter()
            .zip(col_ok.iter())
            .filter_map(|(&v, &ok)| ok.then_some(v))
            .collect();
        let cm = if valid_vals.is_empty() {
            0.0
        } else {
            valid_vals.iter().sum::<f64>() / (valid_vals.len() as f64)
        };
        for x in 0..w {
            col_dark[x] = if col_ok[x] { col_dark[x] - cm } else { 0.0 };
        }

        // Bandpass-filter column p90 darkness envelope to preserve crisp inter-character gaps
        // while suppressing slow word-group envelope drift.
        let lp_r = lag_lo / 12;
        let hp_r = (lag_hi / 3).max(4);
        let col_lp = if lp_r > 0 {
            smooth_1d(&col_dark, lp_r)
        } else {
            col_dark.clone()
        };
        let col_hp = smooth_1d(&col_dark, hp_r);
        let col_bp: Vec<f64> = (0..w)
            .map(|x| {
                if col_ok[x] {
                    col_lp[x] - col_hp[x]
                } else {
                    0.0
                }
            })
            .collect();

        // Autocorrelation over candidate character-pitch lags (extending to 2*max_lag for
        // 2nd-harmonic comb reinforcement).
        let max_lag = lag_hi.min(w / 3);
        let search_lo = lag_lo.saturating_sub(1);
        let ac_max_lag = (2 * max_lag).min(w / 3);
        let mut ac_by_lag = vec![0.0f64; ac_max_lag + 2];
        for lag in search_lo..=ac_max_lag {
            let mut num = 0.0;
            let mut da = 0.0;
            let mut db = 0.0;
            let mut pairs = 0u64;
            for x in 0..(w - lag) {
                if col_ok[x] && col_ok[x + lag] {
                    let a = col_bp[x];
                    let b = col_bp[x + lag];
                    num += a * b;
                    da += a * a;
                    db += b * b;
                    pairs += 1;
                }
            }
            ac_by_lag[lag] = if pairs >= 20 {
                let den = (da * db).sqrt();
                if den > 1e-12 {
                    num / den
                } else {
                    0.0
                }
            } else {
                0.0
            };
        }

        let mut best_lag = None;
        let mut best_score = f64::NEG_INFINITY;
        let mut best_ac = f64::NEG_INFINITY;
        for lag in lag_lo..=max_lag {
            let v = ac_by_lag[lag];
            if v >= ac_by_lag[lag.saturating_sub(1)] && v >= ac_by_lag[lag + 1] {
                let h2 = if 2 * lag <= ac_max_lag {
                    ac_by_lag[2 * lag].max(0.0)
                } else {
                    0.0
                };
                let score = v + 0.35 * h2;
                if score > best_score {
                    best_score = score;
                    best_ac = v;
                    best_lag = Some(lag as f64);
                }
            }
        }
        let pitch_strength = if best_ac.is_finite() { best_ac } else { 0.0 };
        let est_pitch = if pitch_strength >= 0.10 {
            if let Some(l) = best_lag {
                pitch_samples.push(l);
            }
            best_lag
        } else {
            None
        };
        let line_snr = if r_std > 1e-9 { depth / r_std } else { 0.0 };

        lines.push(DetectedLine {
            line_index: idx,
            y_center_px: yc as f64,
            y_top_px: y_top as u32,
            y_bot_px: y_bot as u32,
            trough_depth: (depth * 100000.0).round() / 100000.0,
            estimated_char_pitch_px: est_pitch,
            char_pitch_strength: (pitch_strength * 10000.0).round() / 10000.0,
            valid_width_px: valid_w,
            line_snr: (line_snr * 1000.0).round() / 1000.0,
        });
    }

    Ok(MemoLayoutReport {
        width: rectified_flat.width,
        height: rectified_flat.height,
        detected_lines: lines,
        median_line_pitch_px: med_line_pitch.map(|v| (v * 100.0).round() / 100.0),
        median_char_pitch_px: median_of(pitch_samples).map(|v| (v * 100.0).round() / 100.0),
        valid_mask_fraction: mask.map(|m| m.valid_fraction()).unwrap_or(1.0),
    })
}

/// Render an 8-bit grayscale diagnostic overlay marking detected baselines and dimmed masked pixels.
pub fn render_layout_overlay_u8(
    rectified_flat: &GrayImageU16,
    mask: Option<&OcclusionMask>,
    layout: &MemoLayoutReport,
) -> Vec<u8> {
    let w = rectified_flat.width as usize;
    let h = rectified_flat.height as usize;
    let mut out = rectified_flat.to_u8_percentile_stretch(1.0, 99.0);
    if let Some(m) = mask {
        for i in 0..out.len() {
            if m.valid[i] == 0 {
                out[i] /= 2;
            }
        }
    }
    for line in &layout.detected_lines {
        let yc = line.y_center_px.round() as usize;
        if yc < h {
            for x in 0..w {
                if (x / 16) % 2 == 0 {
                    out[yc * w + x] = 255;
                } else {
                    out[yc * w + x] = 0;
                }
            }
        }
    }
    out
}
