//! Synthetic-first calibration and anti-hallucination tests for M10C hypothesis scoring.

use nullwake_vision::{
    calibrate_forward_optics, decode_blind_line_lattice, evaluate_dual_scan_experiment,
    gaussian_blur, render_phrase_gray, AnchorCalibrationSpec, ForwardOpticsParams, GrayImageU16,
    Rect, SlotCandidateSpec, SlotHypothesisSpec, VisionHypothesisSpec,
    HYPOTHESIS_SPEC_SCHEMA_VERSION,
};
use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

fn synth_noisy_memo(
    lines: &[&str],
    params: &ForwardOpticsParams,
    noise_sigma: f64,
    seed: u64,
) -> GrayImageU16 {
    let w = 640u32;
    let h = 180u32;
    let mut canvas = vec![0.52f64; (w * h) as usize];
    for (li, text) in lines.iter().enumerate() {
        let (lw, lh, gray) = render_phrase_gray(text, params);
        let ox = 40usize;
        let oy = 24 + li * 64;
        for y in 0..(lh as usize) {
            if oy + y >= h as usize {
                continue;
            }
            for x in 0..(lw as usize) {
                if ox + x >= w as usize {
                    continue;
                }
                let ink = 1.0 - gray[y * (lw as usize) + x];
                canvas[(oy + y) * (w as usize) + (ox + x)] -= 0.16 * ink;
            }
        }
    }
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let raw_n: Vec<f64> = (0..(w * h)).map(|_| rng.gen::<f64>() * 2.0 - 1.0).collect();
    let corr_n = gaussian_blur(&raw_n, w, h, 1.0);
    let pixels: Vec<u16> = canvas
        .iter()
        .zip(corr_n.iter())
        .map(|(&c, &n)| ((c + noise_sigma * n).clamp(0.0, 1.0) * 65535.0).round() as u16)
        .collect();
    GrayImageU16::new(w, h, pixels).unwrap()
}

#[test]
fn anchor_calibration_and_slot_scoring_separates_viewing_from_victims_and_finding() {
    let true_p = ForwardOpticsParams {
        char_pitch_px: 18.0,
        char_height_px: 20.0,
        glyph_width_ratio: 0.72,
        psf_sigma_x: 1.4,
        psf_sigma_y: 1.4,
        local_slope: 0.0,
    };
    let img = synth_noisy_memo(
        &["AND THE VIEWING OF THE RANCH", "AT FORT WORTH, TEX."],
        &true_p,
        0.10,
        77,
    );

    let spec = VisionHypothesisSpec {
        schema_version: HYPOTHESIS_SPEC_SCHEMA_VERSION.into(),
        case_id: "SYNTH-M10C".into(),
        experiment_id: "synth-m10c-sep".into(),
        seed: 42,
        null_samples: 30,
        anchor: AnchorCalibrationSpec {
            anchor_id: "FW".into(),
            text: "FORT WORTH, TEX.".into(),
            search_box_all: Rect {
                x: 20,
                y: 72,
                width: 480,
                height: 60,
            },
            pitch_min_px: 15.0,
            pitch_max_px: 21.0,
            height_min_px: 16.0,
            height_max_px: 24.0,
        },
        right_anchor: None,
        slots: vec![SlotHypothesisSpec {
            slot_id: "S1".into(),
            line_label: "Line 1".into(),
            search_box_all: Rect {
                x: 20,
                y: 10,
                width: 520,
                height: 58,
            },
            wing: None,
            pitch_scales: vec![],
            candidates: vec![
                SlotCandidateSpec {
                    hypothesis_id: "H-VIEWING".into(),
                    family: "inspection".into(),
                    text: "AND THE VIEWING OF".into(),
                    notes: None,
                },
                SlotCandidateSpec {
                    hypothesis_id: "H-VICTIMS".into(),
                    family: "crash_bodies".into(),
                    text: "AND THE VICTIMS OF".into(),
                    notes: None,
                },
                SlotCandidateSpec {
                    hypothesis_id: "H-FINDING".into(),
                    family: "routine".into(),
                    text: "AND THE FINDING OF".into(),
                    notes: None,
                },
            ],
        }],
        notes: None,
        spec_digest: None,
    }
    .with_digest()
    .unwrap();

    let rep = evaluate_dual_scan_experiment(&spec, &img, None, 1.0).unwrap();
    assert!(
        rep.all_scan.calibrated_optics.anchor_ncc >= 0.55,
        "anchor NCC too low: {}",
        rep.all_scan.calibrated_optics.anchor_ncc
    );
    let slot = &rep.all_scan.slots[0];
    assert_eq!(slot.winning_hypothesis_id, "H-VIEWING", "got {slot:#?}");
    assert_eq!(slot.verdict, "SUPPORTED", "got {slot:#?}");
    assert!(slot.ranked_candidates[0].z_score >= 3.0);
}

#[test]
fn heavy_noise_slot_reports_underdetermined() {
    let true_p = ForwardOpticsParams {
        char_pitch_px: 18.0,
        char_height_px: 20.0,
        glyph_width_ratio: 0.72,
        psf_sigma_x: 1.4,
        psf_sigma_y: 1.4,
        local_slope: 0.0,
    };
    // Pure heavy noise on slot 1 (no ink signal at all!) — anti-hallucination control.
    let img = synth_noisy_memo(&["", "AT FORT WORTH, TEX."], &true_p, 0.35, 99);
    let spec = VisionHypothesisSpec {
        schema_version: HYPOTHESIS_SPEC_SCHEMA_VERSION.into(),
        case_id: "SYNTH-M10C".into(),
        experiment_id: "synth-m10c-null".into(),
        seed: 123,
        null_samples: 30,
        anchor: AnchorCalibrationSpec {
            anchor_id: "FW".into(),
            text: "FORT WORTH, TEX.".into(),
            search_box_all: Rect {
                x: 20,
                y: 72,
                width: 480,
                height: 60,
            },
            pitch_min_px: 16.0,
            pitch_max_px: 20.0,
            height_min_px: 18.0,
            height_max_px: 22.0,
        },
        right_anchor: None,
        slots: vec![SlotHypothesisSpec {
            slot_id: "NOISE".into(),
            line_label: "Blank noisy line".into(),
            search_box_all: Rect {
                x: 20,
                y: 10,
                width: 460,
                height: 54,
            },
            wing: None,
            pitch_scales: vec![],
            candidates: vec![
                SlotCandidateSpec {
                    hypothesis_id: "A".into(),
                    family: "a".into(),
                    text: "VICTIMS OF WRECK".into(),
                    notes: None,
                },
                SlotCandidateSpec {
                    hypothesis_id: "B".into(),
                    family: "b".into(),
                    text: "VIEWING OF RANCH".into(),
                    notes: None,
                },
            ],
        }],
        notes: None,
        spec_digest: None,
    }
    .with_digest()
    .unwrap();

    let rep = evaluate_dual_scan_experiment(&spec, &img, None, 1.0).unwrap();
    assert_eq!(
        rep.all_scan.slots[0].verdict, "UNDERDETERMINED",
        "got {:#?}",
        rep.all_scan.slots[0]
    );
}

#[test]
fn blind_lattice_recovers_high_snr_phrase_without_dictionary() {
    let true_p = ForwardOpticsParams {
        char_pitch_px: 20.0,
        char_height_px: 22.0,
        glyph_width_ratio: 0.72,
        psf_sigma_x: 1.1,
        psf_sigma_y: 1.1,
        local_slope: 0.0,
    };
    let img = synth_noisy_memo(&["FORT WORTH", "AT FORT WORTH, TEX."], &true_p, 0.03, 5);
    let cal = calibrate_forward_optics(
        &img,
        &AnchorCalibrationSpec {
            anchor_id: "FW".into(),
            text: "FORT WORTH, TEX.".into(),
            search_box_all: Rect {
                x: 20,
                y: 72,
                width: 480,
                height: 60,
            },
            pitch_min_px: 18.0,
            pitch_max_px: 22.0,
            height_min_px: 18.0,
            height_max_px: 26.0,
        },
        1.0,
    )
    .unwrap();
    let ro = decode_blind_line_lattice(
        &img,
        "L1",
        Rect {
            x: 36,
            y: 14,
            width: 220,
            height: 46,
        },
        &cal.params_full_res,
    )
    .unwrap();
    let target = "FORTWORTH";
    let matched = target
        .chars()
        .filter(|&ch| ro.blind_text.contains(ch))
        .count();
    assert!(
        matched >= 7,
        "expected >= 7/9 chars recovered blindly, got '{}'",
        ro.blind_text
    );
}
