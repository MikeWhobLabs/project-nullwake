//! ISI-aware 2D noise-whitened MLSE sequence decoder (M11B):
//! - Mode A: exact Forward-Backward per-column posteriors & entropy (zero lexicon prior)
//! - Mode B: hard-gated English + 1947 USAAF lexicon beam search with `log10 BF`
//! - Mandatory null controls (`blank_margin`, `phase_scrambled`) & blind anchor recovery

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use nullwake_research::{hash_bytes, hash_json, is_valid_sha256_hex};
use serde::{Deserialize, Serialize};

use crate::error::{Result, VisionError};
use crate::fft2d::{
    convolve2d_same, fft2d_inplace, next_pow2, phase_scramble_2d, real_to_complex_padded, Complex64,
};
use crate::raster::{GrayImageU16, Rect};
use crate::score::scale_rect;
use crate::typeface::{render_sharp_single_char_ink_with_width, TypefaceFamily};
use crate::whitened::{
    image_to_ink_f64, run_dual_scan_optics_benchmark, DualScanOpticsReport, NoisePsdModel,
    OpticsBenchmarkSpec, PsfKernel2D, SingleScanOpticsReport,
};

pub const MLSE_SPEC_SCHEMA_VERSION: &str = "1.0.0";
pub const MLSE_ALPHABET: &[u8; 27] = b" ABCDEFGHIJKLMNOPQRSTUVWXYZ";
pub const ALPHABET_SIZE: usize = 27;

#[inline]
fn symbol_char(idx: usize) -> char {
    MLSE_ALPHABET[idx] as char
}

#[inline]
fn logsumexp(vals: &[f64]) -> f64 {
    let m = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !m.is_finite() {
        return f64::NEG_INFINITY;
    }
    let s: f64 = vals.iter().map(|&v| (v - m).exp()).sum();
    m + s.ln()
}

/// One line strip (or null/anchor control) to decode blindly under M11B.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MlseLineSpec {
    pub line_id: String,
    pub line_label: String,
    pub wing: String,
    pub strip_box_all: Rect,
    /// `"real_line" | "blind_anchor" | "blank_margin" | "phase_scrambled"`
    pub control_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_anchor_text: Option<String>,
}

/// Pre-registered, digest-locked M11B MLSE evaluation spec (embeds M11A-v2 prereq optics).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MlseDecodeSpec {
    pub schema_version: String,
    pub case_id: String,
    pub experiment_id: String,
    pub seed: u64,
    pub optics: OpticsBenchmarkSpec,
    pub lexicon_relative_path: String,
    pub lexicon_sha256: String,
    pub beam_width: usize,
    pub entropy_gate_bits: f64,
    pub lines: Vec<MlseLineSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec_digest: Option<String>,
}

impl MlseDecodeSpec {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != MLSE_SPEC_SCHEMA_VERSION {
            return Err(VisionError::InvalidParameter(format!(
                "unsupported mlse spec schema_version '{}'; expected '{}'",
                self.schema_version, MLSE_SPEC_SCHEMA_VERSION
            )));
        }
        self.optics.validate()?;
        if !is_valid_sha256_hex(&self.lexicon_sha256) {
            return Err(VisionError::InvalidParameter(
                "lexicon_sha256 must be 64-char lowercase hex".into(),
            ));
        }
        if self.beam_width < 16 {
            return Err(VisionError::InvalidParameter(
                "beam_width must be >= 16".into(),
            ));
        }
        if !(0.2..=4.5).contains(&self.entropy_gate_bits) {
            return Err(VisionError::InvalidParameter(
                "entropy_gate_bits must be in [0.2, 4.5]".into(),
            ));
        }
        if self.lines.is_empty() {
            return Err(VisionError::InvalidParameter(
                "mlse spec requires at least one line".into(),
            ));
        }
        for ln in &self.lines {
            if ln.wing != "left" && ln.wing != "right" {
                return Err(VisionError::InvalidParameter(format!(
                    "line '{}' has invalid wing '{}'",
                    ln.line_id, ln.wing
                )));
            }
            if !matches!(
                ln.control_kind.as_str(),
                "real_line" | "blind_anchor" | "blank_margin" | "phase_scrambled"
            ) {
                return Err(VisionError::InvalidParameter(format!(
                    "line '{}' has invalid control_kind '{}'",
                    ln.line_id, ln.control_kind
                )));
            }
        }
        if let Some(d) = &self.spec_digest {
            if !is_valid_sha256_hex(d) {
                return Err(VisionError::InvalidParameter(
                    "spec_digest is not valid 64-char lowercase hex".into(),
                ));
            }
            let comp = self.compute_digest()?;
            if d != &comp {
                return Err(VisionError::InvalidParameter(format!(
                    "spec_digest mismatch: embedded={d}, computed={comp}"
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

/// Exact ISI-aware 2D whitened factor-graph parameters for one calibrated wing/scan.
pub struct IsiChannelModel {
    pub family: TypefaceFamily,
    pub pitch_px: f64,
    pub pitch_int: usize,
    pub height_px: f64,
    pub width_ratio: f64,
    pub alpha: f64,
    pub kappa_eff: f64,
    pub cell_w: usize,
    pub cell_h: usize,
    pub psd: NoisePsdModel,
    pub templates: Vec<Vec<f64>>, // 27 blurred positive-ink templates (0 = all zeros space)
    pub q: [f64; ALPHABET_SIZE],  // self-energy alpha^2 * ||phi(a)||^2_{W,eff}
    pub j1: [[f64; ALPHABET_SIZE]; ALPHABET_SIZE], // lag-1 ISI overlap alpha^2 * <phi_0(a), phi_1(b)>_{W,eff}
    pub lag2_to_lag1_ratio: f64,
}

impl IsiChannelModel {
    pub fn build(
        family: TypefaceFamily,
        kernel: &PsfKernel2D,
        pitch_px: f64,
        height_px: f64,
        width_ratio: f64,
        alpha: f64,
        psd: &NoisePsdModel,
        kappa: f64,
    ) -> Result<Self> {
        let pad = kernel.radius.max(2);
        let eff_alpha = alpha.max(1e-5);
        let kappa_eff = kappa.max(1.0);
        let pitch_int = pitch_px.round().max(3.0) as usize;

        let mut cell_w = 0usize;
        let mut cell_h = 0usize;
        let mut templates = Vec::with_capacity(ALPHABET_SIZE);
        for &b in MLSE_ALPHABET {
            let ch = b as char;
            let (tw, th, sharp) = render_sharp_single_char_ink_with_width(
                ch,
                family,
                pitch_px,
                height_px,
                width_ratio,
                pad,
                pad,
            );
            cell_w = tw as usize;
            cell_h = th as usize;
            if ch == ' ' {
                templates.push(vec![0.0; cell_w * cell_h]);
            } else {
                let bl = convolve2d_same(
                    &sharp,
                    cell_w,
                    cell_h,
                    &kernel.weights,
                    kernel.width,
                    kernel.height,
                );
                templates.push(bl);
            }
        }

        // Compute q[a] and lag-1 overlap J1[a][b] on a full-line-scale FFT canvas so DC zeroing matches strip evaluation.
        let fw1 = next_pow2(cell_w + pitch_int).max(512);
        let fh1 = next_pow2(cell_h).max(128);
        let n1 = (fw1 * fh1) as f64;
        let inv_n1 = 1.0 / n1;

        let mut inv_sn1 = vec![0.0f64; fw1 * fh1];
        for ky in 0..fh1 {
            let fy = if ky <= fh1 / 2 {
                (ky as f64) / (fh1 as f64)
            } else {
                ((ky as f64) - (fh1 as f64)) / (fh1 as f64)
            };
            for kx in 0..fw1 {
                if kx == 0 && ky == 0 {
                    continue;
                }
                let fx = if kx <= fw1 / 2 {
                    (kx as f64) / (fw1 as f64)
                } else {
                    ((kx as f64) - (fw1 as f64)) / (fw1 as f64)
                };
                inv_sn1[ky * fw1 + kx] = 1.0 / (kappa_eff * psd.psd_at_freq(fx, fy));
            }
        }

        let mut f0 = Vec::with_capacity(ALPHABET_SIZE);
        let mut f1 = Vec::with_capacity(ALPHABET_SIZE);
        for a in 0..ALPHABET_SIZE {
            let mut b0 = real_to_complex_padded(&templates[a], cell_w, cell_h, fw1, fh1);
            fft2d_inplace(&mut b0, fw1, fh1, false)?;
            b0[0] = Complex64::default();

            let mut shifted = vec![0.0f64; fw1 * fh1];
            if a != 0 {
                for y in 0..cell_h {
                    let srow = y * cell_w;
                    let drow = y * fw1 + pitch_int;
                    shifted[drow..drow + cell_w]
                        .copy_from_slice(&templates[a][srow..srow + cell_w]);
                }
            }
            let mut b1 = real_to_complex_padded(&shifted, fw1, fh1, fw1, fh1);
            fft2d_inplace(&mut b1, fw1, fh1, false)?;
            b1[0] = Complex64::default();

            f0.push(b0);
            f1.push(b1);
        }

        let a2 = eff_alpha * eff_alpha;
        let mut q = [0.0f64; ALPHABET_SIZE];
        let mut j1 = [[0.0f64; ALPHABET_SIZE]; ALPHABET_SIZE];
        let mut max_j1 = 0.0f64;
        for a in 1..ALPHABET_SIZE {
            let mut e = 0.0;
            for k in 1..(fw1 * fh1) {
                e += f0[a][k].norm_sq() * inv_sn1[k];
            }
            q[a] = a2 * e * inv_n1;
            for b in 1..ALPHABET_SIZE {
                let mut dot = 0.0;
                for k in 1..(fw1 * fh1) {
                    let va = f0[a][k];
                    let vb = f1[b][k];
                    dot += (va.re * vb.re + va.im * vb.im) * inv_sn1[k];
                }
                let val = a2 * dot * inv_n1;
                j1[a][b] = val;
                if val.abs() > max_j1 {
                    max_j1 = val.abs();
                }
            }
        }

        // Lag-2 diagnostic on a representative heavy glyph (`M` vs `M`) to verify 1st-order ISI dominance.
        let fw2 = next_pow2(cell_w + 2 * pitch_int);
        let m_idx = 13usize; // 'M'
        let mut s2 = vec![0.0f64; fw2 * fh1];
        for y in 0..cell_h {
            let srow = y * cell_w;
            let drow = y * fw2 + 2 * pitch_int;
            s2[drow..drow + cell_w].copy_from_slice(&templates[m_idx][srow..srow + cell_w]);
        }
        let mut b0_2 = real_to_complex_padded(&templates[m_idx], cell_w, cell_h, fw2, fh1);
        let mut b2_2 = real_to_complex_padded(&s2, fw2, fh1, fw2, fh1);
        fft2d_inplace(&mut b0_2, fw2, fh1, false)?;
        fft2d_inplace(&mut b2_2, fw2, fh1, false)?;
        let mut j2 = 0.0;
        for ky in 0..fh1 {
            let fy = if ky <= fh1 / 2 {
                (ky as f64) / (fh1 as f64)
            } else {
                ((ky as f64) - (fh1 as f64)) / (fh1 as f64)
            };
            for kx in 0..fw2 {
                if kx == 0 && ky == 0 {
                    continue;
                }
                let fx = if kx <= fw2 / 2 {
                    (kx as f64) / (fw2 as f64)
                } else {
                    ((kx as f64) - (fw2 as f64)) / (fw2 as f64)
                };
                let inv_sn = 1.0 / (kappa_eff * psd.psd_at_freq(fx, fy));
                let idx = ky * fw2 + kx;
                j2 += (b0_2[idx].re * b2_2[idx].re + b0_2[idx].im * b2_2[idx].im) * inv_sn;
            }
        }
        let j2_val = (a2 * j2 / ((fw2 * fh1) as f64)).abs();
        let lag2_ratio = if max_j1 > 1e-9 {
            ((j2_val / max_j1) * 1000.0).round() / 1000.0
        } else {
            0.0
        };

        Ok(Self {
            family,
            pitch_px,
            pitch_int,
            height_px,
            width_ratio,
            alpha: eff_alpha,
            kappa_eff,
            cell_w,
            cell_h,
            psd: psd.clone(),
            templates,
            q,
            j1,
            lag2_to_lag1_ratio: lag2_ratio,
        })
    }

    /// Precompute exact 2D whitened unary evidence `u(x, y, a)` for all 26 letters across a strip.
    pub fn compute_unary_maps(
        &self,
        strip_ink: &[f64],
        sw: usize,
        sh: usize,
    ) -> Result<(usize, usize, Vec<Vec<f64>>)> {
        let fw = next_pow2(sw + self.cell_w);
        let fh = next_pow2(sh + self.cell_h);
        let mut y_fft = real_to_complex_padded(strip_ink, sw, sh, fw, fh);
        fft2d_inplace(&mut y_fft, fw, fh, false)?;
        for ky in 0..fh {
            let fy = if ky <= fh / 2 {
                (ky as f64) / (fh as f64)
            } else {
                ((ky as f64) - (fh as f64)) / (fh as f64)
            };
            for kx in 0..fw {
                if kx == 0 && ky == 0 {
                    y_fft[0] = Complex64::default();
                    continue;
                }
                let fx = if kx <= fw / 2 {
                    (kx as f64) / (fw as f64)
                } else {
                    ((kx as f64) - (fw as f64)) / (fw as f64)
                };
                let inv_sn = 1.0 / (self.kappa_eff * self.psd.psd_at_freq(fx, fy));
                y_fft[ky * fw + kx] = y_fft[ky * fw + kx].scale(inv_sn);
            }
        }

        let mut maps = Vec::with_capacity(ALPHABET_SIZE);
        maps.push(vec![]); // space has u == 0
        for a in 1..ALPHABET_SIZE {
            let mut m_fft =
                real_to_complex_padded(&self.templates[a], self.cell_w, self.cell_h, fw, fh);
            fft2d_inplace(&mut m_fft, fw, fh, false)?;
            let mut corr = vec![Complex64::default(); fw * fh];
            for k in 1..(fw * fh) {
                corr[k] = y_fft[k] * m_fft[k].conj();
            }
            fft2d_inplace(&mut corr, fw, fh, true)?;
            let mut umap = vec![0.0f64; sw * sh];
            for y in 0..sh {
                let srow = y * fw;
                let drow = y * sw;
                for x in 0..sw {
                    umap[drow + x] = self.alpha * corr[srow + x].re;
                }
            }
            maps.push(umap);
        }
        Ok((sw, sh, maps))
    }

    fn extract_column_potentials(
        &self,
        unary_maps: &[Vec<f64>],
        sw: usize,
        x_phase: f64,
        y_row: usize,
    ) -> (Vec<f64>, Vec<[f64; ALPHABET_SIZE]>) {
        let mut xs = Vec::new();
        let mut pots = Vec::new();
        let max_x = sw.saturating_sub(self.cell_w);
        let mut c = 0usize;
        loop {
            let xf = x_phase + (c as f64) * self.pitch_px;
            let xi = xf.round() as usize;
            if xi > max_x {
                break;
            }
            let mut psi = [0.0f64; ALPHABET_SIZE];
            for a in 1..ALPHABET_SIZE {
                psi[a] = unary_maps[a][y_row * sw + xi] - 0.5 * self.q[a];
            }
            xs.push(xf);
            pots.push(psi);
            c += 1;
        }
        (xs, pots)
    }

    fn forward_log_z(&self, pots: &[[f64; ALPHABET_SIZE]]) -> f64 {
        if pots.is_empty() {
            return f64::NEG_INFINITY;
        }
        let log_prior = -(ALPHABET_SIZE as f64).ln();
        let mut alpha_prev = [0.0f64; ALPHABET_SIZE];
        for a in 0..ALPHABET_SIZE {
            alpha_prev[a] = log_prior + pots[0][a];
        }
        for t in 1..pots.len() {
            let mut alpha_cur = [0.0f64; ALPHABET_SIZE];
            for b in 0..ALPHABET_SIZE {
                let mut terms = [0.0f64; ALPHABET_SIZE];
                for a in 0..ALPHABET_SIZE {
                    terms[a] = alpha_prev[a] - self.j1[a][b];
                }
                alpha_cur[b] = log_prior + pots[t][b] + logsumexp(&terms);
            }
            alpha_prev = alpha_cur;
        }
        logsumexp(&alpha_prev)
    }
}

/// Single-scan Mode A posterior for one column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModeAColumnPosterior {
    pub col_index: usize,
    pub x_center_full: f64,
    pub top_char: String,
    pub top_prob: f64,
    pub entropy_bits: f64,
    pub ink_prob: f64,
    pub letter_only_entropy_bits: f64,
    pub top_5: Vec<(String, f64)>,
    pub probs_27: Vec<f64>,
}

/// Complete single-scan Mode A decoding output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SingleScanModeADecode {
    pub scan_label: String,
    pub grid_x_phase_full: f64,
    pub grid_y_full: f64,
    pub log_evidence: f64,
    pub marginal_text: String,
    pub viterbi_text: String,
    pub mean_entropy_bits: f64,
    pub mean_letter_entropy_bits: f64,
    #[serde(default)]
    pub kappa_strip: f64,
    #[serde(default)]
    pub inv_gamma: f64,
    pub columns: Vec<ModeAColumnPosterior>,
    #[serde(skip_serializing)]
    pub pots: Vec<[f64; ALPHABET_SIZE]>,
}

/// Blindly align `(x_phase, y_row)` and run exact Forward-Backward Mode A decoding (zero lexicon prior).
pub fn decode_line_mode_a(
    model: &IsiChannelModel,
    scan_label: &str,
    strip_img: &GrayImageU16,
    origin_x_full: f64,
    origin_y_full: f64,
    work_ds: u32,
) -> Result<SingleScanModeADecode> {
    let sw = strip_img.width as usize;
    let sh = strip_img.height as usize;
    if sw <= model.cell_w + 1 || sh <= model.cell_h {
        return Err(VisionError::InvalidParameter(format!(
            "line strip {sw}x{sh} smaller than cell template {}x{}",
            model.cell_w, model.cell_h
        )));
    }
    let ink = image_to_ink_f64(strip_img);
    decode_line_mode_a_from_ink(
        model,
        scan_label,
        &ink,
        sw,
        sh,
        origin_x_full,
        origin_y_full,
        work_ds,
    )
}

pub fn decode_line_mode_a_from_ink(
    model: &IsiChannelModel,
    scan_label: &str,
    ink: &[f64],
    sw: usize,
    sh: usize,
    origin_x_full: f64,
    origin_y_full: f64,
    work_ds: u32,
) -> Result<SingleScanModeADecode> {
    let dsf = work_ds as f64;
    let (_, _, unary_maps) = model.compute_unary_maps(ink, sw, sh)?;
    let max_y = sh.saturating_sub(model.cell_h);

    // Blind phase search maximizing exact log marginal evidence Z(x_phase, y).
    let mut best_log_z = f64::NEG_INFINITY;
    let mut best_phase = 0.0;
    let mut best_y = 0usize;
    let y_step = (max_y / 14).clamp(1, 2);
    for pi in 0..8 {
        let ph = model.pitch_px * (pi as f64) / 8.0;
        let mut y = 0usize;
        while y <= max_y {
            let (_, pots) = model.extract_column_potentials(&unary_maps, sw, ph, y);
            let lz = model.forward_log_z(&pots);
            if lz > best_log_z {
                best_log_z = lz;
                best_phase = ph;
                best_y = y;
            }
            y += y_step;
        }
    }

    let (xs, pots_raw) = model.extract_column_potentials(&unary_maps, sw, best_phase, best_y);
    let t_len = pots_raw.len();
    let log_prior = -(ALPHABET_SIZE as f64).ln();

    // Helper: exact Viterbi MAP path under given `(pots, j1_scale)`.
    let run_viterbi = |pots_in: &[[f64; ALPHABET_SIZE]], j1_scale: f64| -> Vec<usize> {
        let mut vit = vec![[0.0f64; ALPHABET_SIZE]; t_len];
        let mut back = vec![[0usize; ALPHABET_SIZE]; t_len];
        for a in 0..ALPHABET_SIZE {
            vit[0][a] = log_prior + pots_in[0][a];
        }
        for t in 1..t_len {
            for b in 0..ALPHABET_SIZE {
                let mut best_v = f64::NEG_INFINITY;
                let mut best_a = 0usize;
                for a in 0..ALPHABET_SIZE {
                    let v = vit[t - 1][a] - model.j1[a][b] * j1_scale;
                    if v > best_v {
                        best_v = v;
                        best_a = a;
                    }
                }
                vit[t][b] = best_v + log_prior + pots_in[t][b];
                back[t][b] = best_a;
            }
        }
        let mut path = vec![0usize; t_len];
        let mut last_b = 0usize;
        let mut last_v = f64::NEG_INFINITY;
        for b in 0..ALPHABET_SIZE {
            if vit[t_len - 1][b] > last_v {
                last_v = vit[t_len - 1][b];
                last_b = b;
            }
        }
        path[t_len - 1] = last_b;
        for t in (1..t_len).rev() {
            path[t - 1] = back[t][path[t]];
        }
        path
    };

    // Precompute representative glyph power spectrum `W_glyph(f)` on the residual FFT canvas
    // so `gamma_band` measures unexplained variance strictly inside the matched-filter passband.
    let fw_r = next_pow2(sw);
    let fh_r = next_pow2(sh);
    let mut glyph_pow = vec![0.0f64; fw_r * fh_r];
    let rep_syms = [5usize, 8, 15, 13]; // E, H, O, M
    for &sym in &rep_syms {
        let mut g_fft = real_to_complex_padded(
            &model.templates[sym],
            model.cell_w,
            model.cell_h,
            fw_r,
            fh_r,
        );
        fft2d_inplace(&mut g_fft, fw_r, fh_r, false)?;
        for k in 1..(fw_r * fh_r) {
            glyph_pow[k] += g_fft[k].norm_sq();
        }
    }
    for v in &mut glyph_pow {
        *v *= 1.0 / (rep_syms.len() as f64);
    }

    // 2-iteration empirical-Bayes fixed point for template-band residual variance ratio `gamma_band`.
    let n_strip = (sw * sh) as f64;
    let mut gamma_eff = 1.0f64;
    for _ in 0..2 {
        let inv_g = 1.0 / gamma_eff;
        let pots_cur: Vec<[f64; ALPHABET_SIZE]> = pots_raw
            .iter()
            .map(|row| {
                let mut out = [0.0f64; ALPHABET_SIZE];
                for a in 0..ALPHABET_SIZE {
                    out[a] = row[a] * inv_g;
                }
                out
            })
            .collect();
        let vit_cur = run_viterbi(&pots_cur, inv_g);
        let mut pred_ink = vec![0.0f64; sw * sh];
        for (t, &sym) in vit_cur.iter().enumerate() {
            if sym == 0 {
                continue;
            }
            let ox = xs[t].round() as usize;
            let tpl = &model.templates[sym];
            for ty in 0..model.cell_h {
                let py = best_y + ty;
                if py >= sh {
                    break;
                }
                let drow = py * sw;
                let srow = ty * model.cell_w;
                for tx in 0..model.cell_w {
                    let px = ox + tx;
                    if px >= sw {
                        break;
                    }
                    pred_ink[drow + px] += model.alpha * tpl[srow + tx];
                }
            }
        }
        let mut res: Vec<f64> = ink
            .iter()
            .zip(pred_ink.iter())
            .map(|(&o, &m)| o - m)
            .collect();
        let res_mean = res.iter().sum::<f64>() / n_strip;
        for v in &mut res {
            *v -= res_mean;
        }
        let mut r_fft = real_to_complex_padded(&res, sw, sh, fw_r, fh_r);
        fft2d_inplace(&mut r_fft, fw_r, fh_r, false)?;

        let mut num_g = 0.0;
        let mut den_g = 0.0;
        for ky in 0..fh_r {
            let fy = if ky <= fh_r / 2 {
                (ky as f64) / (fh_r as f64)
            } else {
                ((ky as f64) - (fh_r as f64)) / (fh_r as f64)
            };
            for kx in 0..fw_r {
                if kx == 0 && ky == 0 {
                    continue;
                }
                let fx = if kx <= fw_r / 2 {
                    (kx as f64) / (fw_r as f64)
                } else {
                    ((kx as f64) - (fw_r as f64)) / (fw_r as f64)
                };
                let idx = ky * fw_r + kx;
                let sn = model.kappa_eff * model.psd.psd_at_freq(fx, fy);
                let gp = glyph_pow[idx];
                let w_bin = gp / sn;
                num_g += (w_bin / sn) * (r_fft[idx].norm_sq() / n_strip);
                den_g += w_bin;
            }
        }
        gamma_eff = if den_g > 1e-12 {
            (num_g / den_g).max(1.0)
        } else {
            1.0
        };
    }
    let inv_gamma = 1.0 / gamma_eff;
    let kappa_strip = ((model.kappa_eff * gamma_eff) * 1000.0).round() / 1000.0;

    // Pass 2: Calibrated Forward-Backward and Viterbi under empirical-Bayes residual variance `gamma_eff`.
    let pots: Vec<[f64; ALPHABET_SIZE]> = pots_raw
        .iter()
        .map(|row| {
            let mut out = [0.0f64; ALPHABET_SIZE];
            for a in 0..ALPHABET_SIZE {
                out[a] = row[a] * inv_gamma;
            }
            out
        })
        .collect();

    let mut fwd = vec![[0.0f64; ALPHABET_SIZE]; t_len];
    for a in 0..ALPHABET_SIZE {
        fwd[0][a] = log_prior + pots[0][a];
    }
    for t in 1..t_len {
        for b in 0..ALPHABET_SIZE {
            let mut terms = [0.0f64; ALPHABET_SIZE];
            for a in 0..ALPHABET_SIZE {
                terms[a] = fwd[t - 1][a] - model.j1[a][b] * inv_gamma;
            }
            fwd[t][b] = log_prior + pots[t][b] + logsumexp(&terms);
        }
    }

    let mut bwd = vec![[0.0f64; ALPHABET_SIZE]; t_len];
    for t in (0..t_len.saturating_sub(1)).rev() {
        for a in 0..ALPHABET_SIZE {
            let mut terms = [0.0f64; ALPHABET_SIZE];
            for b in 0..ALPHABET_SIZE {
                terms[b] = -model.j1[a][b] * inv_gamma + log_prior + pots[t + 1][b] + bwd[t + 1][b];
            }
            bwd[t][a] = logsumexp(&terms);
        }
    }

    let vit_path = run_viterbi(&pots, inv_gamma);
    let viterbi_text: String = vit_path.iter().map(|&i| symbol_char(i)).collect();

    // Marginal posteriors + exact entropies.
    let mut columns = Vec::with_capacity(t_len);
    let mut marginal_text = String::with_capacity(t_len);
    let mut h_sum = 0.0;
    let mut hl_sum = 0.0;

    for t in 0..t_len {
        let mut lp = [0.0f64; ALPHABET_SIZE];
        for a in 0..ALPHABET_SIZE {
            lp[a] = fwd[t][a] + bwd[t][a];
        }
        let norm = logsumexp(&lp);
        let mut probs = [0.0f64; ALPHABET_SIZE];
        let mut h_bits = 0.0;
        let mut ranked: Vec<(usize, f64)> = Vec::with_capacity(ALPHABET_SIZE);
        for a in 0..ALPHABET_SIZE {
            let p = (lp[a] - norm).exp().clamp(0.0, 1.0);
            probs[a] = p;
            if p > 1e-15 {
                h_bits -= p * p.log2();
            }
            ranked.push((a, p));
        }
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let top_idx = ranked[0].0;
        let top_prob = ranked[0].1;
        let top_ch = symbol_char(top_idx);
        marginal_text.push(top_ch);

        let ink_prob = (1.0 - probs[0]).clamp(0.0, 1.0);
        let hl_bits = if ink_prob > 1e-9 {
            let mut h = 0.0;
            for a in 1..ALPHABET_SIZE {
                let pl = probs[a] / ink_prob;
                if pl > 1e-15 {
                    h -= pl * pl.log2();
                }
            }
            h
        } else {
            (26.0f64).log2()
        };

        h_sum += h_bits;
        hl_sum += hl_bits;

        columns.push(ModeAColumnPosterior {
            col_index: t,
            x_center_full: ((origin_x_full + (xs[t] + 0.5 * model.cell_w as f64) * dsf) * 100.0)
                .round()
                / 100.0,
            top_char: top_ch.to_string(),
            top_prob: (top_prob * 100000.0).round() / 100000.0,
            entropy_bits: (h_bits * 1000.0).round() / 1000.0,
            ink_prob: (ink_prob * 100000.0).round() / 100000.0,
            letter_only_entropy_bits: (hl_bits * 1000.0).round() / 1000.0,
            top_5: ranked
                .iter()
                .take(5)
                .map(|&(idx, p)| {
                    (
                        symbol_char(idx).to_string(),
                        (p * 10000.0).round() / 10000.0,
                    )
                })
                .collect(),
            probs_27: probs
                .iter()
                .map(|&p| (p * 100000.0).round() / 100000.0)
                .collect(),
        });
    }

    Ok(SingleScanModeADecode {
        scan_label: scan_label.to_string(),
        grid_x_phase_full: ((origin_x_full + best_phase * dsf) * 100.0).round() / 100.0,
        grid_y_full: ((origin_y_full + best_y as f64 * dsf) * 100.0).round() / 100.0,
        log_evidence: (best_log_z * 1000.0).round() / 1000.0,
        marginal_text,
        viterbi_text,
        mean_entropy_bits: ((h_sum / t_len as f64) * 1000.0).round() / 1000.0,
        mean_letter_entropy_bits: ((hl_sum / t_len as f64) * 1000.0).round() / 1000.0,
        kappa_strip,
        inv_gamma,
        columns,
        pots,
    })
}

/// Dual-scan merged column certificate (strictly no tie-breaking on disagreement).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DualScanModeAColumn {
    pub col_index: usize,
    pub x_center_full_all: f64,
    pub all_char: String,
    pub all_prob: f64,
    pub all_entropy_bits: f64,
    pub all_letter_entropy_bits: f64,
    pub all_top_5: Vec<(String, f64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_char: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_prob: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_entropy_bits: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_letter_entropy_bits: Option<f64>,
    /// `"DETERMINED_99" | "LOW_ENTROPY_AGREED" | "UNDERDETERMINED"`
    pub status: String,
    pub agreed: bool,
}

/// Per-line Mode A identifiability certificate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LineIdentifiabilityCertificate {
    pub line_id: String,
    pub line_label: String,
    pub wing: String,
    pub control_kind: String,
    pub is_null_control: bool,
    pub total_columns: usize,
    pub determined_99_all: usize,
    pub determined_99_letters: usize,
    pub low_entropy_agreed_all: usize,
    pub low_entropy_agreed_letters: usize,
    pub undetermined_columns: usize,
    pub mean_entropy_all_bits: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_entropy_lr_bits: Option<f64>,
    pub mean_letter_entropy_all_bits: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_letter_entropy_lr_bits: Option<f64>,
    pub consensus_mode_a_text: String,
    pub all_marginal_text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lr_marginal_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_anchor_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_char_match_rate: Option<f64>,
    pub columns: Vec<DualScanModeAColumn>,
}

/// Merge independent `All` and `LR` Mode A decodes without tie-breaking.
pub fn merge_dual_scan_mode_a(
    line: &MlseLineSpec,
    all_dec: &SingleScanModeADecode,
    lr_dec: Option<&SingleScanModeADecode>,
    lr_scale: f64,
    pitch_all_full: f64,
    entropy_gate_bits: f64,
) -> LineIdentifiabilityCertificate {
    let tol = 0.45 * pitch_all_full;
    let mut columns = Vec::with_capacity(all_dec.columns.len());
    let mut consensus = String::with_capacity(all_dec.columns.len());
    let mut d99_all = 0usize;
    let mut d99_let = 0usize;
    let mut le_all = 0usize;
    let mut le_let = 0usize;
    let mut und = 0usize;

    for ac in &all_dec.columns {
        let matched_lr = lr_dec.and_then(|ld| {
            ld.columns
                .iter()
                .map(|lc| ((lc.x_center_full / lr_scale - ac.x_center_full).abs(), lc))
                .filter(|&(dx, _)| dx <= tol)
                .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(_, lc)| lc)
        });

        let (agreed, status) = match matched_lr {
            Some(lc) => {
                let same = ac.top_char == lc.top_char;
                if same && ac.top_prob >= 0.99 && lc.top_prob >= 0.99 {
                    (true, "DETERMINED_99")
                } else if same
                    && ac.entropy_bits < entropy_gate_bits
                    && lc.entropy_bits < entropy_gate_bits
                {
                    (true, "LOW_ENTROPY_AGREED")
                } else {
                    (false, "UNDERDETERMINED")
                }
            }
            None => {
                if lr_dec.is_some() {
                    (false, "UNDERDETERMINED")
                } else if ac.top_prob >= 0.99 {
                    (true, "DETERMINED_99")
                } else if ac.entropy_bits < entropy_gate_bits {
                    (true, "LOW_ENTROPY_AGREED")
                } else {
                    (false, "UNDERDETERMINED")
                }
            }
        };

        let is_letter = ac.top_char != " ";
        match status {
            "DETERMINED_99" => {
                d99_all += 1;
                le_all += 1;
                if is_letter {
                    d99_let += 1;
                    le_let += 1;
                }
                consensus.push_str(&ac.top_char);
            }
            "LOW_ENTROPY_AGREED" => {
                le_all += 1;
                if is_letter {
                    le_let += 1;
                }
                consensus.push_str(&ac.top_char);
            }
            _ => {
                und += 1;
                consensus.push('?');
            }
        }

        columns.push(DualScanModeAColumn {
            col_index: ac.col_index,
            x_center_full_all: ac.x_center_full,
            all_char: ac.top_char.clone(),
            all_prob: ac.top_prob,
            all_entropy_bits: ac.entropy_bits,
            all_letter_entropy_bits: ac.letter_only_entropy_bits,
            all_top_5: ac.top_5.clone(),
            lr_char: matched_lr.map(|l| l.top_char.clone()),
            lr_prob: matched_lr.map(|l| l.top_prob),
            lr_entropy_bits: matched_lr.map(|l| l.entropy_bits),
            lr_letter_entropy_bits: matched_lr.map(|l| l.letter_only_entropy_bits),
            status: status.to_string(),
            agreed,
        });
    }

    // Best aligned substring letter match rate for blind anchor check.
    let anchor_rate = line.expected_anchor_text.as_ref().map(|exp| {
        let exp_b: Vec<u8> = exp
            .to_ascii_uppercase()
            .bytes()
            .filter(|&b| b == b' ' || b.is_ascii_uppercase())
            .collect();
        let got_b: Vec<u8> = all_dec.marginal_text.bytes().collect();
        if exp_b.is_empty() || got_b.is_empty() {
            return 0.0;
        }
        let mut best_hits = 0usize;
        let len_e = exp_b.len();
        let len_g = got_b.len();
        let max_off = len_g as isize;
        let min_off = -(len_e as isize);
        for off in min_off..=max_off {
            let mut hits = 0usize;
            for i in 0..len_e {
                let gi = i as isize + off;
                if gi >= 0 && (gi as usize) < len_g && got_b[gi as usize] == exp_b[i] {
                    hits += 1;
                }
            }
            if hits > best_hits {
                best_hits = hits;
            }
        }
        ((best_hits as f64 / len_e as f64) * 1000.0).round() / 1000.0
    });

    LineIdentifiabilityCertificate {
        line_id: line.line_id.clone(),
        line_label: line.line_label.clone(),
        wing: line.wing.clone(),
        control_kind: line.control_kind.clone(),
        is_null_control: matches!(
            line.control_kind.as_str(),
            "blank_margin" | "phase_scrambled"
        ),
        total_columns: all_dec.columns.len(),
        determined_99_all: d99_all,
        determined_99_letters: d99_let,
        low_entropy_agreed_all: le_all,
        low_entropy_agreed_letters: le_let,
        undetermined_columns: und,
        mean_entropy_all_bits: all_dec.mean_entropy_bits,
        mean_entropy_lr_bits: lr_dec.map(|d| d.mean_entropy_bits),
        mean_letter_entropy_all_bits: all_dec.mean_letter_entropy_bits,
        mean_letter_entropy_lr_bits: lr_dec.map(|d| d.mean_letter_entropy_bits),
        consensus_mode_a_text: consensus,
        all_marginal_text: all_dec.marginal_text.clone(),
        lr_marginal_text: lr_dec.map(|d| d.marginal_text.clone()),
        expected_anchor_text: line.expected_anchor_text.clone(),
        anchor_char_match_rate: anchor_rate,
        columns,
    }
}

/// Prefix trie built from an uppercase English + 1947 USAAF lexicon file.
#[derive(Debug, Clone)]
pub struct LexiconTrie {
    children: Vec<[u32; 26]>,
    is_end: Vec<bool>,
    pub word_count: usize,
    pub sha256: String,
}

impl LexiconTrie {
    pub fn from_words(words: &[&str], sha256: String) -> Self {
        let mut children = vec![[u32::MAX; 26]];
        let mut is_end = vec![false];
        let mut seen = HashSet::new();
        for &raw in words {
            let clean: String = raw
                .trim()
                .to_ascii_uppercase()
                .chars()
                .filter(|c| c.is_ascii_uppercase())
                .collect();
            if clean.is_empty() || !seen.insert(clean.clone()) {
                continue;
            }
            let mut node = 0usize;
            for b in clean.bytes() {
                let ci = (b - b'A') as usize;
                let nxt = children[node][ci];
                if nxt == u32::MAX {
                    let id = children.len() as u32;
                    children[node][ci] = id;
                    children.push([u32::MAX; 26]);
                    is_end.push(false);
                    node = id as usize;
                } else {
                    node = nxt as usize;
                }
            }
            is_end[node] = true;
        }
        Self {
            children,
            is_end,
            word_count: seen.len(),
            sha256,
        }
    }

    pub fn load_file(path: &Path) -> Result<Self> {
        let bytes = fs::read(path)?;
        let sha = hash_bytes(&bytes);
        let text = String::from_utf8_lossy(&bytes);
        let words: Vec<&str> = text
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        if words.is_empty() {
            return Err(VisionError::InvalidParameter(format!(
                "lexicon '{}' contains zero words",
                path.display()
            )));
        }
        Ok(Self::from_words(&words, sha))
    }
}

/// Hard-gated Mode B column pairing every character with its Mode A entropy & attribution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GatedModeBColumn {
    pub col_index: usize,
    pub mode_b_char: String,
    pub mode_a_char: String,
    pub mode_a_entropy_all: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode_a_entropy_lr: Option<f64>,
    pub dual_scan_agreed: bool,
    /// `"OPTICALLY_READ" | "LEXICON_INFERRED"`
    pub attribution: String,
}

/// Hard-gated Mode B output for one line (cannot emit inferred text as optically read).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModeBGatedResult {
    pub line_id: String,
    /// `"BLOCKED_HALLUCINATION_NO_MODE_A_SUPPORT" | "GATED_PARTIAL_READ" | "GATED_HIGH_CONFIDENCE"`
    pub gate_status: String,
    pub top_raw_text: String,
    /// UPPERCASE = `OPTICALLY_READ` (dual-scan Mode A below entropy gate), lowercase = `LEXICON_INFERRED`.
    pub annotated_text: String,
    pub top_candidates: Vec<(String, f64)>,
    pub log10_bf_top1_vs_top2: f64,
    pub optically_read_letter_cols: usize,
    pub lexicon_inferred_letter_cols: usize,
    pub columns: Vec<GatedModeBColumn>,
}

#[derive(Clone)]
struct BeamState {
    node: usize,
    prev_sym: usize,
    in_word: bool,
    score: f64,
    text: Vec<u8>,
}

/// Run Mode B full-line lexicon beam search and enforce the hard Mode A entropy gate.
pub fn decode_line_mode_b_gated(
    line_id: &str,
    model: &IsiChannelModel,
    all_dec: &SingleScanModeADecode,
    cert: &LineIdentifiabilityCertificate,
    trie: &LexiconTrie,
    beam_width: usize,
    entropy_gate_bits: f64,
) -> ModeBGatedResult {
    let bw = beam_width.max(16);
    let mut beam = vec![BeamState {
        node: 0,
        prev_sym: 0,
        in_word: false,
        score: 0.0,
        text: Vec::with_capacity(all_dec.pots.len()),
    }];

    let j1_scale = if all_dec.inv_gamma > 0.0 {
        all_dec.inv_gamma
    } else {
        1.0
    };
    for psi in &all_dec.pots {
        let mut next: Vec<BeamState> = Vec::with_capacity(beam.len() * 6);
        for st in &beam {
            // Option 1: Space (allowed if not in a word, or at the end of a valid lexicon word).
            if !st.in_word || trie.is_end[st.node] {
                let mut t = st.text.clone();
                t.push(b' ');
                next.push(BeamState {
                    node: 0,
                    prev_sym: 0,
                    in_word: false,
                    score: st.score + psi[0] - model.j1[st.prev_sym][0] * j1_scale,
                    text: t,
                });
            }
            // Option 2: Extend trie word with A-Z.
            for ci in 0..26 {
                let nxt = trie.children[st.node][ci];
                if nxt == u32::MAX {
                    continue;
                }
                let sym = ci + 1;
                let mut t = st.text.clone();
                t.push(b'A' + ci as u8);
                next.push(BeamState {
                    node: nxt as usize,
                    prev_sym: sym,
                    in_word: true,
                    score: st.score + psi[sym] - model.j1[st.prev_sym][sym] * j1_scale,
                    text: t,
                });
            }
        }
        if next.is_empty() {
            break;
        }
        next.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        // Deduplicate identical `(node, prev_sym, text)`? Text is already unique per path step.
        next.truncate(bw);
        beam = next;
    }

    // Prefer paths that end cleanly on a space or completed word.
    let mut completed: Vec<BeamState> = beam
        .iter()
        .filter(|s| !s.in_word || trie.is_end[s.node])
        .cloned()
        .collect();
    if completed.is_empty() {
        completed = beam;
    }
    completed.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut top_candidates = Vec::new();
    let mut seen_txt = HashSet::new();
    for st in &completed {
        let s = String::from_utf8_lossy(&st.text).to_string();
        if seen_txt.insert(s.clone()) {
            top_candidates.push((s, (st.score * 1000.0).round() / 1000.0));
            if top_candidates.len() >= 5 {
                break;
            }
        }
    }

    let top_raw_text = top_candidates
        .first()
        .map(|x| x.0.clone())
        .unwrap_or_default();
    let log10_bf = if top_candidates.len() >= 2 {
        (((top_candidates[0].1 - top_candidates[1].1) / 10.0f64.ln()) * 1000.0).round() / 1000.0
    } else {
        0.0
    };

    // Enforce HARD MODE A ENTROPY GATE on every single emitted column.
    let b_chars: Vec<char> = top_raw_text.chars().collect();
    let mut columns = Vec::with_capacity(b_chars.len());
    let mut annotated = String::with_capacity(b_chars.len());
    let mut read_letters = 0usize;
    let mut inf_letters = 0usize;

    for (i, &bch) in b_chars.iter().enumerate() {
        let ccol = cert.columns.get(i);
        let a_ch = ccol.map(|c| c.all_char.as_str()).unwrap_or("?");
        let h_all = ccol.map(|c| c.all_entropy_bits).unwrap_or(4.755);
        let h_lr = ccol.and_then(|c| c.lr_entropy_bits);
        let agreed = ccol.map(|c| c.agreed).unwrap_or(false);
        let lr_ok = match h_lr {
            Some(hl) => hl < entropy_gate_bits,
            None => true,
        };
        let is_read = agreed && h_all < entropy_gate_bits && lr_ok;
        let attr = if is_read {
            "OPTICALLY_READ"
        } else {
            "LEXICON_INFERRED"
        };
        if bch != ' ' {
            if is_read {
                read_letters += 1;
                annotated.push(bch.to_ascii_uppercase());
            } else {
                inf_letters += 1;
                annotated.push(bch.to_ascii_lowercase());
            }
        } else {
            annotated.push(' ');
        }
        columns.push(GatedModeBColumn {
            col_index: i,
            mode_b_char: bch.to_string(),
            mode_a_char: a_ch.to_string(),
            mode_a_entropy_all: h_all,
            mode_a_entropy_lr: h_lr,
            dual_scan_agreed: agreed,
            attribution: attr.to_string(),
        });
    }

    let total_letters = read_letters + inf_letters;
    let gate_status = if read_letters == 0 {
        "BLOCKED_HALLUCINATION_NO_MODE_A_SUPPORT"
    } else if total_letters > 0 && read_letters * 2 >= total_letters {
        "GATED_HIGH_CONFIDENCE"
    } else {
        "GATED_PARTIAL_READ"
    };

    ModeBGatedResult {
        line_id: line_id.to_string(),
        gate_status: gate_status.to_string(),
        top_raw_text,
        annotated_text: annotated,
        top_candidates,
        log10_bf_top1_vs_top2: log10_bf,
        optically_read_letter_cols: read_letters,
        lexicon_inferred_letter_cols: inf_letters,
        columns,
    }
}

/// Complete M11B report combining prereq optics, null tests, blind anchors, Mode A certificates, and gated Mode B.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MlseDualScanReport {
    pub schema: String,
    pub case_id: String,
    pub experiment_id: String,
    pub spec_digest: String,
    pub lexicon_relative_path: String,
    pub lexicon_sha256: String,
    pub lexicon_word_count: usize,
    pub entropy_gate_bits: f64,
    pub null_gate_passed: bool,
    pub lag2_to_lag1_isi_ratio_all: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lag2_to_lag1_isi_ratio_lr: Option<f64>,
    pub prereq_optics: DualScanOpticsReport,
    pub certificates: Vec<LineIdentifiabilityCertificate>,
    pub mode_b_results: Vec<ModeBGatedResult>,
}

fn build_channel_for_wing(opt: &SingleScanOpticsReport, wing: &str) -> Result<IsiChannelModel> {
    let fam = TypefaceFamily::from_name(&opt.winning_typeface).ok_or_else(|| {
        VisionError::InvalidParameter(format!(
            "unknown winning_typeface '{}'",
            opt.winning_typeface
        ))
    })?;
    let kernel = opt
        .winning_psf_kernel
        .as_ref()
        .unwrap_or(&opt.physical_psf_kernel);
    let lp = opt.left_anchor_cal.params_full_res.char_pitch_px;
    let rp = opt.right_anchor_cal.params_full_res.char_pitch_px;
    let lh = opt.left_anchor_cal.params_full_res.char_height_px;
    let rh = opt.right_anchor_cal.params_full_res.char_height_px;
    let rl_p = (rp / lp.max(1e-6)).clamp(0.85, 1.15);
    let rl_h = (rh / lh.max(1e-6)).clamp(0.75, 1.25);

    let (pitch_w, height_w, psd) = if wing == "right" {
        (
            opt.winning_pitch_work * rl_p,
            opt.winning_height_work * rl_h,
            &opt.right_noise_psd,
        )
    } else {
        (
            opt.winning_pitch_work,
            opt.winning_height_work,
            &opt.left_noise_psd,
        )
    };
    let wr = if opt.winning_width_ratio > 0.1 {
        opt.winning_width_ratio
    } else {
        fam.style().width_scale
    };
    IsiChannelModel::build(
        fam,
        kernel,
        pitch_w,
        height_w,
        wr,
        opt.winning_alpha,
        psd,
        opt.anchor_residual_scale_kappa,
    )
}

/// Run complete M11B pipeline (prereq confound closure + Mode A + gated Mode B + null tests).
pub fn run_m11b_mlse_pipeline(
    spec: &MlseDecodeSpec,
    all_img: &GrayImageU16,
    lr_img: Option<&GrayImageU16>,
    lr_scale: f64,
    trie: &LexiconTrie,
    diag_out_dir: Option<&Path>,
) -> Result<MlseDualScanReport> {
    spec.validate()?;
    if trie.sha256 != spec.lexicon_sha256 {
        return Err(VisionError::InvalidParameter(format!(
            "lexicon SHA-256 mismatch: expected {}, got {}",
            spec.lexicon_sha256, trie.sha256
        )));
    }

    let prereq_optics =
        run_dual_scan_optics_benchmark(&spec.optics, all_img, lr_img, lr_scale, diag_out_dir)?;

    let all_left_m = build_channel_for_wing(&prereq_optics.all_scan, "left")?;
    let all_right_m = build_channel_for_wing(&prereq_optics.all_scan, "right")?;
    let lr_models = match &prereq_optics.lr_scan {
        Some(ls) => Some((
            build_channel_for_wing(ls, "left")?,
            build_channel_for_wing(ls, "right")?,
            ls.work_downsample,
        )),
        None => None,
    };

    let mut certificates = Vec::with_capacity(spec.lines.len());
    let mut mode_b_results = Vec::with_capacity(spec.lines.len());
    let mut null_gate_passed = true;

    for (idx, line) in spec.lines.iter().enumerate() {
        let a_model = if line.wing == "right" {
            &all_right_m
        } else {
            &all_left_m
        };
        let a_ds = prereq_optics.all_scan.work_downsample;
        let a_rect = scale_rect(line.strip_box_all, 1.0, all_img.width, all_img.height);
        let a_patch = all_img.crop(a_rect)?.downsample_box(a_ds)?;
        let a_ink_raw = image_to_ink_f64(&a_patch);
        let a_ink = if line.control_kind == "phase_scrambled" {
            phase_scramble_2d(
                &a_ink_raw,
                a_patch.width as usize,
                a_patch.height as usize,
                spec.seed.wrapping_add((idx as u64 + 1) * 7919),
            )?
        } else {
            a_ink_raw
        };
        let all_dec = decode_line_mode_a_from_ink(
            a_model,
            "All",
            &a_ink,
            a_patch.width as usize,
            a_patch.height as usize,
            a_rect.x as f64,
            a_rect.y as f64,
            a_ds,
        )?;

        let lr_dec = match (lr_img, &lr_models) {
            (Some(lim), Some((l_left_m, l_right_m, l_ds))) => {
                let lm = if line.wing == "right" {
                    l_right_m
                } else {
                    l_left_m
                };
                let l_rect = scale_rect(line.strip_box_all, lr_scale, lim.width, lim.height);
                let l_patch = lim.crop(l_rect)?.downsample_box(*l_ds)?;
                let l_ink_raw = image_to_ink_f64(&l_patch);
                let l_ink = if line.control_kind == "phase_scrambled" {
                    phase_scramble_2d(
                        &l_ink_raw,
                        l_patch.width as usize,
                        l_patch.height as usize,
                        spec.seed.wrapping_add((idx as u64 + 1) * 104729),
                    )?
                } else {
                    l_ink_raw
                };
                Some(decode_line_mode_a_from_ink(
                    lm,
                    "LR",
                    &l_ink,
                    l_patch.width as usize,
                    l_patch.height as usize,
                    l_rect.x as f64,
                    l_rect.y as f64,
                    *l_ds,
                )?)
            }
            _ => None,
        };

        let pitch_all_full = a_model.pitch_px * (a_ds as f64);
        let cert = merge_dual_scan_mode_a(
            line,
            &all_dec,
            lr_dec.as_ref(),
            lr_scale,
            pitch_all_full,
            spec.entropy_gate_bits,
        );
        if cert.is_null_control && cert.determined_99_letters > 0 {
            null_gate_passed = false;
        }
        let mb = decode_line_mode_b_gated(
            &line.line_id,
            a_model,
            &all_dec,
            &cert,
            trie,
            spec.beam_width,
            spec.entropy_gate_bits,
        );
        certificates.push(cert);
        mode_b_results.push(mb);
    }

    Ok(MlseDualScanReport {
        schema: "nullwake.vision_m11b_mlse.v1".into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        spec_digest: spec.spec_digest.clone().unwrap_or_default(),
        lexicon_relative_path: spec.lexicon_relative_path.clone(),
        lexicon_sha256: trie.sha256.clone(),
        lexicon_word_count: trie.word_count,
        entropy_gate_bits: spec.entropy_gate_bits,
        null_gate_passed,
        lag2_to_lag1_isi_ratio_all: all_left_m.lag2_to_lag1_ratio,
        lag2_to_lag1_isi_ratio_lr: lr_models.as_ref().map(|(l, _, _)| l.lag2_to_lag1_ratio),
        prereq_optics,
        certificates,
        mode_b_results,
    })
}

/// Helper to build a BTreeMap summary of null controls for quick CLI assertions.
pub fn summarize_null_controls(report: &MlseDualScanReport) -> BTreeMap<String, (usize, f64)> {
    report
        .certificates
        .iter()
        .filter(|c| c.is_null_control)
        .map(|c| {
            (
                c.line_id.clone(),
                (c.determined_99_letters, c.mean_letter_entropy_all_bits),
            )
        })
        .collect()
}
