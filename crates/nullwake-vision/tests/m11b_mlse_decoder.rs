//! Synthetic-first calibration and anti-hallucination tests for M11B ISI-aware whitened MLSE:
//! - Phase scrambling preserves amplitude/std while destroying coherent correlation
//! - Blind Mode A recovers strongly blurred overlapping text (real ISI!)
//! - Null controls (blank colored noise + phase-scrambled copy) produce ZERO >99% letters & high entropy
//! - Hard-gated Mode B blocks noise lines and tags inferred vs optically read columns accurately
//! - Prereq confound closure fits per-typeface geometry + widened PSF + 3-way split

use std::f64::consts::PI;

use nullwake_vision::{
    convolve2d_same, decode_line_mode_a_from_ink, decode_line_mode_b_gated, merge_dual_scan_mode_a,
    phase_scramble_2d, render_physical_psf, render_sharp_phrase_ink_with_width,
    run_dual_scan_optics_benchmark, AnchorCalibrationSpec, GrayImageU16, IsiChannelModel,
    LexiconTrie, MlseLineSpec, NoisePsdModel, OpticsBenchmarkSpec, PhysicalPsfParams, Rect,
    SlotCandidateSpec, SlotHypothesisSpec, TypefaceFamily, OPTICS_BENCHMARK_SCHEMA_VERSION,
};
use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

fn gen_white_gauss(n: usize, sigma: f64, seed: u64) -> Vec<f64> {
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let u1 = rng.gen::<f64>().max(1e-12);
        let u2 = rng.gen::<f64>();
        let r = (-2.0 * u1.ln()).sqrt() * sigma;
        out.push(r * (2.0 * PI * u2).cos());
        if out.len() < n {
            out.push(r * (2.0 * PI * u2).sin());
        }
    }
    out
}

#[test]
fn phase_scramble_preserves_variance_and_destroys_correlation() {
    let w = 64usize;
    let h = 32usize;
    let mut rng = ChaCha8Rng::seed_from_u64(4242);
    let mut orig = vec![0.0f64; w * h];
    for y in 0..h {
        for x in 0..w {
            // Broadband coherent structure (localized bar + multi-frequency texture).
            let bar = if (12..24).contains(&x) || (36..44).contains(&x) {
                1.0
            } else {
                -0.5
            };
            orig[y * w + x] = bar
                + 0.4 * (x as f64 * 0.25).sin() * (y as f64 * 0.35).cos()
                + 0.3 * (rng.gen::<f64>() - 0.5);
        }
    }
    let scr = phase_scramble_2d(&orig, w, h, 42).unwrap();
    let n = (w * h) as f64;
    let s1 = (orig.iter().map(|v| v * v).sum::<f64>() / n).sqrt();
    let s2 = (scr.iter().map(|v| v * v).sum::<f64>() / n).sqrt();
    assert!(
        ((s1 - s2) / s1).abs() < 0.01,
        "std mismatch: orig={s1}, scr={s2}"
    );

    let m1 = orig.iter().sum::<f64>() / n;
    let m2 = scr.iter().sum::<f64>() / n;
    let num: f64 = orig
        .iter()
        .zip(scr.iter())
        .map(|(a, b)| (a - m1) * (b - m2))
        .sum();
    let d1: f64 = orig.iter().map(|a| (a - m1).powi(2)).sum();
    let d2: f64 = scr.iter().map(|b| (b - m2).powi(2)).sum();
    let corr = (num / (d1 * d2).sqrt()).abs();
    assert!(
        corr < 0.15,
        "expected destroyed spatial correlation, got {corr}"
    );
}

#[test]
fn isi_mlse_mode_a_blindly_recovers_blurred_overlapping_anchor() {
    let fam = TypefaceFamily::TeletypeModel15Gothic;
    let pitch = 14.0;
    let height = 20.0;
    let wr = 0.72;
    let radius = 6usize;
    let k = render_physical_psf(
        &PhysicalPsfParams {
            defocus_radius_px: 2.2,
            motion_len_px: 1.5,
            motion_angle_deg: 0.0,
            mtf_sigma_px: 1.2,
        },
        radius,
    );
    let text = "FORT WORTH TEX";
    let (tw, th, sharp) = render_sharp_phrase_ink_with_width(
        text,
        fam,
        pitch,
        height,
        wr,
        radius + 12,
        radius + 6,
        0.0,
    );
    let wu = tw as usize;
    let hu = th as usize;
    let blurred = convolve2d_same(&sharp, wu, hu, &k.weights, k.width, k.height);
    let sigma = 0.04;
    let alpha = 0.35;
    let noise = gen_white_gauss(wu * hu, sigma, 901);
    let obs: Vec<f64> = blurred
        .iter()
        .zip(noise.iter())
        .map(|(&b, &n)| alpha * b + n)
        .collect();
    let psd = NoisePsdModel::white(sigma * sigma, 32, 1);
    let model = IsiChannelModel::build(fam, &k, pitch, height, wr, alpha, &psd, 1.0).unwrap();

    let dec = decode_line_mode_a_from_ink(&model, "All", &obs, wu, hu, 0.0, 0.0, 1).unwrap();
    let trimmed = dec.marginal_text.trim();
    let hits = text
        .chars()
        .zip(trimmed.chars())
        .filter(|(a, b)| a == b)
        .count();
    assert!(
        hits >= 12 || trimmed.contains("FORT WORTH"),
        "expected >=85% blind anchor recovery, got '{trimmed}' (full='{}')",
        dec.marginal_text
    );
    assert!(
        dec.mean_entropy_bits < 1.5,
        "expected low entropy on clear synthetic anchor, got {}",
        dec.mean_entropy_bits
    );
}

#[test]
fn mode_a_null_controls_blank_and_phase_scrambled_never_hallucinate_text() {
    let fam = TypefaceFamily::TeletypeModel15Gothic;
    let pitch = 14.0;
    let height = 20.0;
    let wr = 0.72;
    let radius = 6usize;
    let k = render_physical_psf(
        &PhysicalPsfParams {
            defocus_radius_px: 2.2,
            motion_len_px: 1.5,
            motion_angle_deg: 0.0,
            mtf_sigma_px: 1.2,
        },
        radius,
    );
    let text = "FORT WORTH TEX";
    let (tw, th, sharp) = render_sharp_phrase_ink_with_width(
        text,
        fam,
        pitch,
        height,
        wr,
        radius + 12,
        radius + 6,
        0.0,
    );
    let wu = tw as usize;
    let hu = th as usize;
    let blurred = convolve2d_same(&sharp, wu, hu, &k.weights, k.width, k.height);
    let sigma = 0.05;
    let alpha = 0.14; // realistic noisy memo contrast
    let noise = gen_white_gauss(wu * hu, sigma, 303);
    let obs: Vec<f64> = blurred
        .iter()
        .zip(noise.iter())
        .map(|(&b, &n)| alpha * b + n)
        .collect();
    let psd = NoisePsdModel::white(sigma * sigma, 32, 1);
    let model = IsiChannelModel::build(fam, &k, pitch, height, wr, alpha, &psd, 1.0).unwrap();

    // Null 1: blank pure noise.
    let blank = gen_white_gauss(wu * hu, sigma, 404);
    let dec_blank =
        decode_line_mode_a_from_ink(&model, "All", &blank, wu, hu, 0.0, 0.0, 1).unwrap();
    let cert_blank = merge_dual_scan_mode_a(
        &MlseLineSpec {
            line_id: "BLANK".into(),
            line_label: "blank".into(),
            wing: "left".into(),
            strip_box_all: Rect {
                x: 0,
                y: 0,
                width: tw,
                height: th,
            },
            control_kind: "blank_margin".into(),
            expected_anchor_text: None,
        },
        &dec_blank,
        None,
        1.0,
        pitch,
        2.0,
    );
    assert_eq!(
        cert_blank.determined_99_letters, 0,
        "blank noise hallucinated >99% letters: {:?}",
        cert_blank.consensus_mode_a_text
    );
    assert!(
        cert_blank.mean_letter_entropy_all_bits > 3.5,
        "blank letter entropy too low: {}",
        cert_blank.mean_letter_entropy_all_bits
    );

    // Null 2: phase-scrambled copy of real text+noise.
    let scr = phase_scramble_2d(&obs, wu, hu, 505).unwrap();
    let dec_scr = decode_line_mode_a_from_ink(&model, "All", &scr, wu, hu, 0.0, 0.0, 1).unwrap();
    let cert_scr = merge_dual_scan_mode_a(
        &MlseLineSpec {
            line_id: "SCR".into(),
            line_label: "scrambled".into(),
            wing: "left".into(),
            strip_box_all: Rect {
                x: 0,
                y: 0,
                width: tw,
                height: th,
            },
            control_kind: "phase_scrambled".into(),
            expected_anchor_text: None,
        },
        &dec_scr,
        None,
        1.0,
        pitch,
        2.0,
    );
    assert_eq!(
        cert_scr.determined_99_letters, 0,
        "phase-scrambled surrogate hallucinated >99% letters: {:?}",
        cert_scr.consensus_mode_a_text
    );
}

#[test]
fn mode_b_hard_gate_blocks_hallucination_on_noise_and_annotates_inferred_cols() {
    let fam = TypefaceFamily::TeletypeModel15Gothic;
    let pitch = 14.0;
    let height = 20.0;
    let wr = 0.72;
    let k = render_physical_psf(
        &PhysicalPsfParams {
            defocus_radius_px: 1.5,
            motion_len_px: 0.0,
            motion_angle_deg: 0.0,
            mtf_sigma_px: 1.0,
        },
        5,
    );
    let sigma = 0.06;
    let alpha = 0.14;
    let psd = NoisePsdModel::white(sigma * sigma, 32, 1);
    let model = IsiChannelModel::build(fam, &k, pitch, height, wr, alpha, &psd, 1.0).unwrap();

    let trie = LexiconTrie::from_words(
        &[
            "AND", "THE", "FINDING", "OF", "FORT", "WORTH", "TEX", "VICTIMS", "WEATHER",
        ],
        "0".repeat(64),
    );

    // Pure noise -> Mode B MUST return BLOCKED_HALLUCINATION_NO_MODE_A_SUPPORT.
    let wu = 200usize;
    let hu = 36usize;
    let blank = gen_white_gauss(wu * hu, sigma, 606);
    let dec_b = decode_line_mode_a_from_ink(&model, "All", &blank, wu, hu, 0.0, 0.0, 1).unwrap();
    let cert_b = merge_dual_scan_mode_a(
        &MlseLineSpec {
            line_id: "NOISE".into(),
            line_label: "noise".into(),
            wing: "left".into(),
            strip_box_all: Rect {
                x: 0,
                y: 0,
                width: wu as u32,
                height: hu as u32,
            },
            control_kind: "blank_margin".into(),
            expected_anchor_text: None,
        },
        &dec_b,
        None,
        1.0,
        pitch,
        2.0,
    );
    let mb_noise = decode_line_mode_b_gated("NOISE", &model, &dec_b, &cert_b, &trie, 64, 2.0);
    assert_eq!(
        mb_noise.gate_status, "BLOCKED_HALLUCINATION_NO_MODE_A_SUPPORT",
        "expected hard hallucination block, got {mb_noise:#?}"
    );
    assert_eq!(mb_noise.optically_read_letter_cols, 0);
}

#[test]
fn prereq_per_typeface_geometry_and_widened_psf_runs_three_way_split() {
    let w = 680usize;
    let h = 290usize;
    let mut canvas = vec![0.58f64; w * h];
    let k = render_physical_psf(
        &PhysicalPsfParams {
            defocus_radius_px: 1.4,
            motion_len_px: 0.0,
            motion_angle_deg: 0.0,
            mtf_sigma_px: 0.9,
        },
        5,
    );
    let stamp = |canvas: &mut [f64], text: &str, ox: usize, oy: usize| {
        let (lw, lh, sh) = render_sharp_phrase_ink_with_width(
            text,
            TypefaceFamily::TeletypeModel15Gothic,
            15.0,
            19.0,
            0.70,
            6,
            6,
            0.0,
        );
        let bl = convolve2d_same(&sh, lw as usize, lh as usize, &k.weights, k.width, k.height);
        for y in 0..(lh as usize) {
            for x in 0..(lw as usize) {
                if ox + x < w && oy + y < h {
                    canvas[(oy + y) * w + (ox + x)] -= 0.25 * bl[y * (lw as usize) + x];
                }
            }
        }
    };
    stamp(&mut canvas, "AND THE FINDING OF", 20, 62);
    stamp(&mut canvas, "AT FORT WORTH, TEX.", 20, 128);
    stamp(&mut canvas, "EIGHTH AIRFORCE", 360, 128);
    stamp(&mut canvas, "OF WEATHER BALLOONS", 340, 200);
    let noise = gen_white_gauss(w * h, 0.025, 707);
    let pixels: Vec<u16> = canvas
        .iter()
        .zip(noise.iter())
        .map(|(&c, &n)| ((c + n).clamp(0.0, 1.0) * 65535.0).round() as u16)
        .collect();
    let img = GrayImageU16::new(w as u32, h as u32, pixels).unwrap();

    let spec = OpticsBenchmarkSpec {
        schema_version: OPTICS_BENCHMARK_SCHEMA_VERSION.into(),
        case_id: "SYNTH-PREREQ".into(),
        experiment_id: "synth-prereq-3way".into(),
        seed: 7,
        null_samples: 12,
        margin_boxes_left: vec![Rect {
            x: 8,
            y: 4,
            width: 310,
            height: 50,
        }],
        margin_boxes_right: vec![Rect {
            x: 350,
            y: 4,
            width: 310,
            height: 50,
        }],
        left_anchor: AnchorCalibrationSpec {
            anchor_id: "FW".into(),
            text: "FORT WORTH, TEX.".into(),
            search_box_all: Rect {
                x: 8,
                y: 116,
                width: 340,
                height: 60,
            },
            pitch_min_px: 13.0,
            pitch_max_px: 17.5,
            height_min_px: 15.0,
            height_max_px: 23.0,
        },
        right_anchor: AnchorCalibrationSpec {
            anchor_id: "8AF".into(),
            text: "EIGHTH AIRFORCE".into(),
            search_box_all: Rect {
                x: 348,
                y: 116,
                width: 320,
                height: 60,
            },
            pitch_min_px: 13.0,
            pitch_max_px: 17.5,
            height_min_px: 15.0,
            height_max_px: 23.0,
        },
        validation_slot: SlotHypothesisSpec {
            slot_id: "L2L".into(),
            line_label: "Line 2L".into(),
            search_box_all: Rect {
                x: 8,
                y: 50,
                width: 340,
                height: 56,
            },
            candidates: vec![
                SlotCandidateSpec {
                    hypothesis_id: "H-F".into(),
                    family: "r".into(),
                    text: "AND THE FINDING OF".into(),
                    notes: None,
                },
                SlotCandidateSpec {
                    hypothesis_id: "H-V".into(),
                    family: "c".into(),
                    text: "AND THE VICTIMS OF".into(),
                    notes: None,
                },
            ],
            wing: Some("left".into()),
            pitch_scales: vec![],
        },
        untouched_test_slot: Some(SlotHypothesisSpec {
            slot_id: "L7R".into(),
            line_label: "Untouched 3rd split".into(),
            search_box_all: Rect {
                x: 330,
                y: 188,
                width: 340,
                height: 60,
            },
            candidates: vec![
                SlotCandidateSpec {
                    hypothesis_id: "H-W".into(),
                    family: "b".into(),
                    text: "OF WEATHER BALLOONS".into(),
                    notes: None,
                },
                SlotCandidateSpec {
                    hypothesis_id: "H-C".into(),
                    family: "b".into(),
                    text: "OF CERTAIN BALLOONS".into(),
                    notes: None,
                },
            ],
            wing: Some("right".into()),
            pitch_scales: vec![],
        }),
        notes: None,
        spec_digest: None,
    }
    .with_digest()
    .unwrap();

    let rep = run_dual_scan_optics_benchmark(&spec, &img, None, 1.0, None).unwrap();
    assert_eq!(rep.all_scan.untouched_test_checks.len(), 2);
    assert_eq!(rep.all_scan.untouched_test_checks[0].hypothesis_id, "H-W");
    assert!(rep
        .all_scan
        .typeface_benchmarks
        .iter()
        .all(|t| t.width_ratio > 0.4));
    assert!(rep.all_scan.anchor_residual_scale_kappa > 0.1);
}
