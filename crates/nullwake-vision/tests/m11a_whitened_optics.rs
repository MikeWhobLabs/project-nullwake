//! Synthetic-first calibration and anti-hallucination tests for M11A:
//! - 2D FFT Parseval & roundtrip identity
//! - Noise-whitened matched filter beats raw NCC under strongly colored film-grain/ramp noise
//! - Typeface identification separates 1947 Pica serif from monoline Gothic & legacy bitmap
//! - Exact Shannon channel capacity scales monotonically with SNR

use std::f64::consts::PI;

use nullwake_vision::{
    compute_channel_capacity, compute_local_whitened_stats, convolve2d_same, estimate_noise_psd,
    fft2d_inplace, render_physical_psf, render_sharp_phrase_ink, Complex64, GrayImageU16,
    NoisePsdModel, PhysicalPsfParams, Rect, TypefaceFamily,
};
use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

fn gen_colored_noise(w: usize, h: usize, low_amp: f64, high_amp: f64, seed: u64) -> Vec<f64> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut buf = vec![0.0f64; w * h];
    // Strong low-frequency diagonal wave + slight sinusoidal texture + white grain.
    for y in 0..h {
        let yf = y as f64;
        for x in 0..w {
            let xf = x as f64;
            let ph1 = 2.0 * PI * (xf / 90.0 + yf / 110.0);
            let ph2 = 2.0 * PI * (xf / 45.0 - yf / 70.0);
            let wht = {
                let u1 = rng.gen::<f64>().max(1e-12);
                let u2 = rng.gen::<f64>();
                (-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()
            };
            buf[y * w + x] = low_amp * (0.7 * ph1.sin() + 0.5 * ph2.cos()) + high_amp * wht;
        }
    }
    buf
}

fn ink_to_u16_image(w: u32, h: u32, ink_plus_noise: &[f64]) -> GrayImageU16 {
    let pixels: Vec<u16> = ink_plus_noise
        .iter()
        .map(|&v| ((0.55 - v).clamp(0.0, 1.0) * 65535.0).round() as u16)
        .collect();
    GrayImageU16::new(w, h, pixels).unwrap()
}

#[test]
fn fft2d_parseval_and_roundtrip_exact() {
    let w = 32usize;
    let h = 16usize;
    let mut rng = ChaCha8Rng::seed_from_u64(1234);
    let orig: Vec<Complex64> = (0..w * h)
        .map(|_| Complex64::new(rng.gen::<f64>() * 2.0 - 1.0, 0.0))
        .collect();
    let e_space: f64 = orig.iter().map(|c| c.norm_sq()).sum();

    let mut freq = orig.clone();
    fft2d_inplace(&mut freq, w, h, false).unwrap();
    let e_freq: f64 = freq.iter().map(|c| c.norm_sq()).sum::<f64>() / ((w * h) as f64);
    assert!(
        (e_space - e_freq).abs() < 1e-9,
        "Parseval mismatch: space={e_space}, freq={e_freq}"
    );

    fft2d_inplace(&mut freq, w, h, true).unwrap();
    let max_err = orig
        .iter()
        .zip(freq.iter())
        .map(|(a, b)| ((a.re - b.re).powi(2) + (a.im - b.im).powi(2)).sqrt())
        .fold(0.0f64, f64::max);
    assert!(max_err < 1e-10, "roundtrip max_err={max_err}");
}

#[test]
fn whitened_likelihood_beats_raw_ncc_under_colored_grain() {
    let (tw, th, sharp) = render_sharp_phrase_ink(
        "FORT WORTH, TEX.",
        TypefaceFamily::TeletypeModel15Gothic,
        18.0,
        22.0,
        8,
        8,
        0.0,
    );
    let w = tw as usize;
    let h = th as usize;
    let k = render_physical_psf(
        &PhysicalPsfParams {
            defocus_radius_px: 1.4,
            motion_len_px: 1.0,
            motion_angle_deg: 0.0,
            mtf_sigma_px: 0.8,
        },
        5,
    );
    let tpl = convolve2d_same(&sharp, w, h, &k.weights, k.width, k.height);

    // Estimate PSD from a large blank colored-noise margin with matching statistics.
    let margin_w = 256usize;
    let margin_h = 128usize;
    let margin_noise = gen_colored_noise(margin_w, margin_h, 0.14, 0.015, 42);
    let margin_img = ink_to_u16_image(margin_w as u32, margin_h as u32, &margin_noise);
    let psd = estimate_noise_psd(
        &margin_img,
        &[Rect {
            x: 0,
            y: 0,
            width: margin_w as u32,
            height: margin_h as u32,
        }],
        1,
        32,
    )
    .unwrap();
    assert!(
        psd.low_freq_frac > 0.50,
        "expected low-freq dominated PSD, got {}",
        psd.low_freq_frac
    );

    // Real signal buried under strong low-freq wave (alpha = 0.08).
    let sig_noise = gen_colored_noise(w, h, 0.14, 0.015, 99);
    let obs: Vec<f64> = tpl
        .iter()
        .zip(sig_noise.iter())
        .map(|(&t, &n)| 0.08 * t + n)
        .collect();
    let m_obs = obs.iter().sum::<f64>() / obs.len() as f64;
    let m_tpl = tpl.iter().sum::<f64>() / tpl.len() as f64;
    let obs_zm: Vec<f64> = obs.iter().map(|&v| v - m_obs).collect();
    let tpl_zm: Vec<f64> = tpl.iter().map(|&v| v - m_tpl).collect();
    let sc = compute_local_whitened_stats(&obs_zm, &tpl_zm, w, h, &psd).unwrap();
    assert!(
        sc.whitened_r > sc.raw_ncc + 0.15,
        "expected whitened_r ({}) >> raw_ncc ({})",
        sc.whitened_r,
        sc.raw_ncc
    );
    assert!(
        sc.whitened_snr >= 6.0,
        "expected strong SNR, got {}",
        sc.whitened_snr
    );

    // Pure colored noise (no ink) must stay near noise floor.
    let pure_n = gen_colored_noise(w, h, 0.14, 0.015, 123);
    let m_pn = pure_n.iter().sum::<f64>() / pure_n.len() as f64;
    let pn_zm: Vec<f64> = pure_n.iter().map(|&v| v - m_pn).collect();
    let sc_null = compute_local_whitened_stats(&pn_zm, &tpl_zm, w, h, &psd).unwrap();
    assert!(
        sc_null.whitened_snr < 3.0,
        "anti-hallucination floor failed on pure noise: snr={}",
        sc_null.whitened_snr
    );
}

#[test]
fn typeface_identification_separates_pica_serif_from_gothic_teletype() {
    let text = "EIGHTH AIRFORCE";
    let psf = render_physical_psf(
        &PhysicalPsfParams {
            defocus_radius_px: 1.2,
            motion_len_px: 2.2,
            motion_angle_deg: 25.0,
            mtf_sigma_px: 0.7,
        },
        5,
    );
    let (w, h, true_sharp) = render_sharp_phrase_ink(
        text,
        TypefaceFamily::Typewriter1947PicaSerif,
        20.0,
        24.0,
        8,
        8,
        0.0,
    );
    let wu = w as usize;
    let hu = h as usize;
    let true_blur = convolve2d_same(&true_sharp, wu, hu, &psf.weights, psf.width, psf.height);
    let noise = gen_colored_noise(wu, hu, 0.02, 0.025, 314);
    let mut obs: Vec<f64> = true_blur
        .iter()
        .zip(noise.iter())
        .map(|(&t, &n)| 0.25 * t + n)
        .collect();
    let mo = obs.iter().sum::<f64>() / obs.len() as f64;
    for v in &mut obs {
        *v -= mo;
    }
    let psd = NoisePsdModel::white(0.025 * 0.025 + 0.0002, 32, 1);

    let score_family = |fam: TypefaceFamily| -> f64 {
        let (_, _, sh) = render_sharp_phrase_ink(text, fam, 20.0, 24.0, 8, 8, 0.0);
        let mut bl = convolve2d_same(&sh, wu, hu, &psf.weights, psf.width, psf.height);
        let mb = bl.iter().sum::<f64>() / bl.len() as f64;
        for v in &mut bl {
            *v -= mb;
        }
        compute_local_whitened_stats(&obs, &bl, wu, hu, &psd)
            .unwrap()
            .whitened_snr
    };

    let s_pica = score_family(TypefaceFamily::Typewriter1947PicaSerif);
    let s_gothic = score_family(TypefaceFamily::TeletypeModel15Gothic);
    let s_wu = score_family(TypefaceFamily::WesternUnionCondensed);
    let s_legacy = score_family(TypefaceFamily::LegacyBitmap11x15);

    assert!(
        s_pica > s_gothic && s_pica > s_wu && s_pica > s_legacy,
        "expected PicaSerif to win: pica={s_pica:.2} gothic={s_gothic:.2} wu={s_wu:.2} legacy={s_legacy:.2}"
    );
}

#[test]
fn channel_capacity_scales_monotonically_with_snr() {
    let k = render_physical_psf(
        &PhysicalPsfParams {
            defocus_radius_px: 1.5,
            motion_len_px: 0.0,
            motion_angle_deg: 0.0,
            mtf_sigma_px: 1.0,
        },
        5,
    );
    let psd_low_noise = NoisePsdModel::white(0.05 * 0.05, 32, 1);
    let psd_high_noise = NoisePsdModel::white(1.25 * 1.25, 32, 1);

    let cap_hi = compute_channel_capacity(
        TypefaceFamily::TeletypeModel15Gothic,
        &k,
        18.0,
        22.0,
        0.25,
        &psd_low_noise,
        1040,
        11,
    )
    .unwrap();
    let cap_lo = compute_channel_capacity(
        TypefaceFamily::TeletypeModel15Gothic,
        &k,
        18.0,
        22.0,
        0.25,
        &psd_high_noise,
        1040,
        11,
    )
    .unwrap();

    assert!(
        cap_hi.mutual_information_bits >= 3.5,
        "high-SNR MI too low: {}",
        cap_hi.mutual_information_bits
    );
    assert!(
        cap_lo.mutual_information_bits <= 1.2,
        "heavy-noise MI too high: {}",
        cap_lo.mutual_information_bits
    );
    assert!(cap_hi.isolated_char_accuracy > cap_lo.isolated_char_accuracy + 0.5);
}
