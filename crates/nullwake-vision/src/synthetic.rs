//! Synthetic-optics forward-model calibration and anti-hallucination harness (M10A).
//!
//! Renders known teletype text through controllable PSF blur, correlated silver-halide-like
//! grain, sub-pixel drift, and nonlinear exposure brackets to verify:
//!   1. Coarse-to-fine registration recovers known sub-pixel shifts (`MAE <= 0.25 px`).
//!   2. HDR bracket fusion improves PSNR over every individual bracket frame.
//!   3. High-SNR forward-rendered likelihood clearly separates true text from decoy text.
//!   4. Extreme low-SNR degradation triggers an explicit `"underdetermined"` verdict rather
//!      than hallucinating a confident match.

use nullwake_research::hash_json;
use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::hdr::{fuse_bracket_images, HdrFusionConfig};
use crate::raster::GrayImageU16;
use crate::register::{estimate_translation, RegistrationConfig};

/// Minimal 5×7 uppercase teletype bitmap font.
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [
            0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'B' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
        ],
        'C' => [
            0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
        ],
        'D' => [
            0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110,
        ],
        'E' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
        ],
        'F' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'G' => [
            0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
        ],
        'H' => [
            0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
        ],
        'I' => [
            0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        'J' => [
            0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100,
        ],
        'K' => [
            0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
        ],
        'L' => [
            0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
        ],
        'M' => [
            0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
        ],
        'N' => [
            0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
        ],
        'O' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'P' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
        ],
        'Q' => [
            0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
        ],
        'R' => [
            0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
        ],
        'S' => [
            0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        'T' => [
            0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'U' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        'V' => [
            0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
        ],
        'W' => [
            0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
        ],
        'X' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
        ],
        'Y' => [
            0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
        ],
        'Z' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
        ],
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b10000, 0b11110, 0b00001, 0b00001, 0b11110,
        ],
        '6' => [
            0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110,
        ],
        '.' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
        ],
        ',' => [
            0b00000, 0b00000, 0b00000, 0b00000, 0b00100, 0b00100, 0b01000,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        '"' => [
            0b01010, 0b01010, 0b01010, 0b00000, 0b00000, 0b00000, 0b00000,
        ],
        _ => [0; 7],
    }
}

/// Render uppercase teletype lines onto a bright paper canvas with dark ink (`[0.0, 1.0]`).
pub fn render_teletype_lines(width: u32, height: u32, lines: &[&str], scale: u32) -> Vec<f64> {
    let w = width as usize;
    let h = height as usize;
    let mut img = vec![0.82f64; w * h];
    let s = scale.max(1) as usize;
    let char_w = 6 * s;
    let line_h = 10 * s;
    let margin_x = (width as usize)
        .saturating_sub(lines.iter().map(|l| l.len()).max().unwrap_or(0) * char_w)
        / 2;
    let margin_y = (height as usize).saturating_sub(lines.len() * line_h) / 2;

    for (li, line) in lines.iter().enumerate() {
        let by = margin_y + li * line_h;
        for (ci, ch) in line.chars().enumerate() {
            let bx = margin_x + ci * char_w;
            let rows = glyph_5x7(ch);
            for (gy, &mask) in rows.iter().enumerate() {
                for gx in 0..5usize {
                    if (mask >> (4 - gx)) & 1 != 0 {
                        for sy in 0..s {
                            let y = by + gy * s + sy;
                            if y >= h {
                                continue;
                            }
                            for sx in 0..s {
                                let x = bx + gx * s + sx;
                                if x < w {
                                    img[y * w + x] = 0.22;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    img
}

/// Separable Gaussian blur with edge clamping.
pub fn gaussian_blur(src: &[f64], width: u32, height: u32, sigma: f64) -> Vec<f64> {
    if sigma <= 0.05 {
        return src.to_vec();
    }
    let radius = (sigma * 3.0).ceil() as isize;
    let mut kernel = Vec::with_capacity((2 * radius + 1) as usize);
    let mut ksum = 0.0;
    let inv_2s2 = 1.0 / (2.0 * sigma * sigma);
    for i in -radius..=radius {
        let v = (-(i as f64) * (i as f64) * inv_2s2).exp();
        kernel.push(v);
        ksum += v;
    }
    for v in &mut kernel {
        *v /= ksum;
    }

    let w = width as usize;
    let h = height as usize;
    let mut tmp = vec![0.0f64; w * h];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut acc = 0.0;
            for (ki, &kv) in kernel.iter().enumerate() {
                let ox = (x as isize + ki as isize - radius).clamp(0, (w - 1) as isize) as usize;
                acc += src[row + ox] * kv;
            }
            tmp[row + x] = acc;
        }
    }
    let mut out = vec![0.0f64; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (ki, &kv) in kernel.iter().enumerate() {
                let oy = (y as isize + ki as isize - radius).clamp(0, (h - 1) as isize) as usize;
                acc += tmp[oy * w + x] * kv;
            }
            out[y * w + x] = acc;
        }
    }
    out
}

fn box_muller(rng: &mut ChaCha8Rng) -> f64 {
    let u1: f64 = rng.gen::<f64>().max(1e-12);
    let u2: f64 = rng.gen::<f64>();
    (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
}

fn sample_f64_bilinear(src: &[f64], w: u32, h: u32, x: f64, y: f64) -> f64 {
    let xc = x.clamp(0.0, (w - 1) as f64);
    let yc = y.clamp(0.0, (h - 1) as f64);
    let x0 = xc.floor() as u32;
    let y0 = yc.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = xc - (x0 as f64);
    let fy = yc - (y0 as f64);
    let wi = w as usize;
    let p00 = src[(y0 as usize) * wi + (x0 as usize)];
    let p10 = src[(y0 as usize) * wi + (x1 as usize)];
    let p01 = src[(y1 as usize) * wi + (x0 as usize)];
    let p11 = src[(y1 as usize) * wi + (x1 as usize)];
    let top = p00 + (p10 - p00) * fx;
    let bot = p01 + (p11 - p01) * fx;
    top + (bot - top) * fy
}

fn f64_to_u16(src: &[f64], w: u32, h: u32) -> GrayImageU16 {
    let pixels = src
        .iter()
        .map(|&v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16)
        .collect();
    GrayImageU16 {
        width: w,
        height: h,
        pixels,
    }
}

fn ncc_f64(a: &[f64], b: &[f64]) -> f64 {
    let n = a.len() as f64;
    let ma = a.iter().sum::<f64>() / n;
    let mb = b.iter().sum::<f64>() / n;
    let mut num = 0.0;
    let mut da = 0.0;
    let mut db = 0.0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let xa = x - ma;
        let yb = y - mb;
        num += xa * yb;
        da += xa * xa;
        db += yb * yb;
    }
    let den = (da * db).sqrt();
    if den < 1e-12 {
        0.0
    } else {
        (num / den).clamp(-1.0, 1.0)
    }
}

fn psnr_db(truth: &[f64], test: &GrayImageU16) -> f64 {
    let n = truth.len() as f64;
    let mut mse = 0.0;
    for (&t, &p) in truth.iter().zip(test.pixels.iter()) {
        let d = t - (p as f64) / 65535.0;
        mse += d * d;
    }
    mse /= n;
    if mse < 1e-12 {
        120.0
    } else {
        -10.0 * mse.log10()
    }
}

/// Configuration for the M10A synthetic optical calibration benchmark.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyntheticCalibrationConfig {
    pub seed: u64,
    pub width: u32,
    pub height: u32,
    pub psf_sigma_px: f64,
    pub grain_sigma: f64,
    pub grain_blur_sigma: f64,
    pub bracket_shifts: Vec<(f64, f64)>,
    pub bracket_gammas: Vec<f64>,
}

impl Default for SyntheticCalibrationConfig {
    fn default() -> Self {
        Self {
            seed: 42,
            width: 320,
            height: 160,
            psf_sigma_px: 1.4,
            grain_sigma: 0.06,
            grain_blur_sigma: 0.8,
            bracket_shifts: vec![(-2.3, 1.7), (0.0, 0.0), (3.4, -2.6), (5.2, 3.1)],
            bracket_gammas: vec![1.65, 1.0, 0.72, 0.50],
        }
    }
}

/// Output metrics and pass/fail checks from the synthetic calibration suite.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyntheticCalibrationReport {
    pub seed: u64,
    pub config: SyntheticCalibrationConfig,
    pub registration_errors_px: Vec<f64>,
    pub registration_mae_px: f64,
    pub registration_max_err_px: f64,
    pub bracket_psnrs_db: Vec<f64>,
    pub best_single_bracket_psnr_db: f64,
    pub fused_hdr_psnr_db: f64,
    pub hdr_psnr_gain_db: f64,
    pub high_snr_true_ncc: f64,
    pub high_snr_decoy_ncc: f64,
    pub high_snr_margin: f64,
    pub low_snr_true_ncc: f64,
    pub low_snr_decoy_ncc: f64,
    pub low_snr_margin: f64,
    pub low_snr_floor_verdict: String,
    pub all_checks_passed: bool,
    pub fused_preview_pixel_sha256: String,
    pub report_digest: String,
}

/// Run the full M10A synthetic calibration suite and return `(report, fused_hdr_image)`.
pub fn run_synthetic_calibration_with_raster(
    cfg: &SyntheticCalibrationConfig,
) -> Result<(SyntheticCalibrationReport, GrayImageU16)> {
    let mut rng = ChaCha8Rng::seed_from_u64(cfg.seed);
    let w = cfg.width;
    let h = cfg.height;
    let n = (w as usize) * (h as usize);

    let true_lines = ["FORT WORTH, TEX.", "WEATHER BALLOONS"];
    let decoy_lines = ["HIGH SPEED CRAFT", "SECRET RECOVERY."];

    // Base clean blurred ground truth (normalized [0,1]).
    let true_clean = render_teletype_lines(w, h, &true_lines, 2);
    let decoy_clean = render_teletype_lines(w, h, &decoy_lines, 2);
    let true_blurred = gaussian_blur(&true_clean, w, h, cfg.psf_sigma_px);
    let decoy_blurred = gaussian_blur(&decoy_clean, w, h, cfg.psf_sigma_px);

    // Build spatially varying illumination gradient so brackets clip at opposite ends.
    let mut illum = vec![0.0f64; n];
    for y in 0..h {
        for x in 0..w {
            let fx = (x as f64) / ((w - 1).max(1) as f64);
            let fy = (y as f64) / ((h - 1).max(1) as f64);
            illum[(y as usize) * (w as usize) + (x as usize)] = 0.72 + 0.56 * fx - 0.14 * fy;
        }
    }
    let true_scene: Vec<f64> = true_blurred
        .iter()
        .zip(illum.iter())
        .map(|(&p, &g)| (p * g).clamp(0.0, 1.0))
        .collect();

    // Generate shifted, noisy, nonlinearly exposed brackets.
    // Convention: aligned(x, y) = moving(x + dx, y + dy) == reference(x, y).
    // So if we place reference content at (x - dx, y - dy) in `moving`, then moving(x + dx, y + dy) = ref(x, y).
    let steps = [55u32, 70u32, 80u32, 90u32];
    let mut frames = Vec::with_capacity(cfg.bracket_shifts.len());
    for (i, (&(dx, dy), &gamma)) in cfg
        .bracket_shifts
        .iter()
        .zip(cfg.bracket_gammas.iter())
        .enumerate()
    {
        let raw_noise: Vec<f64> = (0..n).map(|_| box_muller(&mut rng)).collect();
        let grain = gaussian_blur(&raw_noise, w, h, cfg.grain_blur_sigma);
        let mut frame_f = vec![0.0f64; n];
        for y in 0..h {
            for x in 0..w {
                let idx = (y as usize) * (w as usize) + (x as usize);
                let base = sample_f64_bilinear(&true_scene, w, h, (x as f64) - dx, (y as f64) - dy);
                let exposed = base.powf(gamma).clamp(0.0, 1.0);
                // Independent grain per bracket scan pass so HDR fusion demonstrably improves SNR.
                frame_f[idx] = (exposed + cfg.grain_sigma * grain[idx]).clamp(0.0, 1.0);
            }
        }
        let step = *steps.get(i).unwrap_or(&(55 + (i as u32) * 10));
        frames.push((
            step,
            format!("synth_{step}B.tif"),
            format!("synthetic-{step}"),
            f64_to_u16(&frame_f, w, h),
        ));
    }

    // 1. Verify registration accuracy against reference frame (index 1, step 70, shift (0,0)).
    let reg_cfg = RegistrationConfig {
        max_shift_px: 12,
        coarse_factor: 2,
        refine_radius_px: 3,
        roi: None,
    };
    let ref_img = &frames[1].3;
    let mut reg_errors = Vec::new();
    for (i, &(true_dx, true_dy)) in cfg.bracket_shifts.iter().enumerate() {
        if i == 1 {
            continue;
        }
        let res = estimate_translation(ref_img, &frames[i].3, &reg_cfg)?;
        let err = ((res.dx - true_dx).powi(2) + (res.dy - true_dy).powi(2)).sqrt();
        reg_errors.push((err * 10000.0).round() / 10000.0);
    }
    let reg_mae = reg_errors.iter().sum::<f64>() / (reg_errors.len() as f64);
    let reg_max = reg_errors.iter().cloned().fold(0.0f64, f64::max);

    // 2. Verify HDR fusion improves PSNR over every individual bracket frame.
    let hdr_cfg = HdrFusionConfig {
        reference_step: 70,
        clip_low_u16: 514,
        clip_high_u16: 65021,
        registration: reg_cfg,
        ..HdrFusionConfig::default()
    };
    let (fused, _) = fuse_bracket_images("SYNTH", &frames, &hdr_cfg)?;
    let bracket_psnrs: Vec<f64> = frames
        .iter()
        .map(|(_, _, _, im)| (psnr_db(&true_scene, im) * 1000.0).round() / 1000.0)
        .collect();
    let best_single = bracket_psnrs
        .iter()
        .cloned()
        .fold(f64::NEG_INFINITY, f64::max);
    let fused_psnr = (psnr_db(&true_scene, &fused) * 1000.0).round() / 1000.0;
    let hdr_gain = ((fused_psnr - best_single) * 1000.0).round() / 1000.0;

    // 3. High-SNR forward-model text likelihood check (true vs decoy) after high-pass flat-fielding
    // to remove the uneven illumination ramp without distorting character strokes.
    let fused_f: Vec<f64> = fused.pixels.iter().map(|&p| (p as f64) / 65535.0).collect();
    let high_pass = |img: &[f64]| -> Vec<f64> {
        let bg = gaussian_blur(img, w, h, 8.0);
        img.iter().zip(bg.iter()).map(|(&a, &b)| a - b).collect()
    };
    let fused_hp = high_pass(&fused_f);
    let true_hp = high_pass(&true_blurred);
    let decoy_hp = high_pass(&decoy_blurred);
    let hi_true = ncc_f64(&fused_hp, &true_hp);
    let hi_decoy = ncc_f64(&fused_hp, &decoy_hp);
    let hi_margin = hi_true - hi_decoy;

    // 4. Extreme low-SNR / heavy-defocus floor check (must refuse confident claim).
    let heavy_blur = gaussian_blur(&true_clean, w, h, 8.5);
    let heavy_raw_noise: Vec<f64> = (0..n).map(|_| box_muller(&mut rng)).collect();
    let heavy_grain = gaussian_blur(&heavy_raw_noise, w, h, 1.5);
    let low_snr_obs: Vec<f64> = heavy_blur
        .iter()
        .zip(heavy_grain.iter())
        .map(|(&p, &g)| (p + 0.55 * g).clamp(0.0, 1.0))
        .collect();
    let low_hp = high_pass(&low_snr_obs);
    let lo_true = ncc_f64(&low_hp, &true_hp);
    let lo_decoy = ncc_f64(&low_hp, &decoy_hp);
    let lo_margin = lo_true - lo_decoy;
    const MIN_IDENTIFIABLE_MARGIN: f64 = 0.15;
    let low_snr_verdict = if lo_margin.abs() < MIN_IDENTIFIABLE_MARGIN && lo_true < 0.25 {
        "underdetermined".to_string()
    } else {
        "identifiable".to_string()
    };

    let all_passed = reg_mae <= 0.25
        && fused_psnr > best_single
        && hi_margin >= MIN_IDENTIFIABLE_MARGIN
        && low_snr_verdict == "underdetermined";

    let mut report = SyntheticCalibrationReport {
        seed: cfg.seed,
        config: cfg.clone(),
        registration_errors_px: reg_errors,
        registration_mae_px: (reg_mae * 10000.0).round() / 10000.0,
        registration_max_err_px: (reg_max * 10000.0).round() / 10000.0,
        bracket_psnrs_db: bracket_psnrs,
        best_single_bracket_psnr_db: best_single,
        fused_hdr_psnr_db: fused_psnr,
        hdr_psnr_gain_db: hdr_gain,
        high_snr_true_ncc: (hi_true * 100000.0).round() / 100000.0,
        high_snr_decoy_ncc: (hi_decoy * 100000.0).round() / 100000.0,
        high_snr_margin: (hi_margin * 100000.0).round() / 100000.0,
        low_snr_true_ncc: (lo_true * 100000.0).round() / 100000.0,
        low_snr_decoy_ncc: (lo_decoy * 100000.0).round() / 100000.0,
        low_snr_margin: (lo_margin * 100000.0).round() / 100000.0,
        low_snr_floor_verdict: low_snr_verdict,
        all_checks_passed: all_passed,
        fused_preview_pixel_sha256: fused.canonical_pixel_sha256(),
        report_digest: String::new(),
    };
    report.report_digest = hash_json(&report)?;
    Ok((report, fused))
}

/// Run the M10A synthetic calibration suite and return only the report.
pub fn run_synthetic_calibration(
    cfg: &SyntheticCalibrationConfig,
) -> Result<SyntheticCalibrationReport> {
    let (report, _) = run_synthetic_calibration_with_raster(cfg)?;
    Ok(report)
}
