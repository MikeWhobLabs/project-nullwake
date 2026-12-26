//! Synthetic-first calibration and anti-hallucination tests for M10D per-wing optics
//! and fixed-position single-word dictionary sweeps.

use nullwake_vision::{
    evaluate_dual_scan_experiment, evaluate_dual_scan_word_sweeps, gaussian_blur,
    render_phrase_gray, AnchorCalibrationSpec, ForwardOpticsParams, GrayImageU16, Rect,
    SlotCandidateSpec, SlotHypothesisSpec, VisionHypothesisSpec, VisionWordSweepSpec,
    WordSweepSlotSpec, HYPOTHESIS_SPEC_SCHEMA_VERSION, WORD_SWEEP_SPEC_SCHEMA_VERSION,
};
use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

fn render_placed_lines(
    w: u32,
    h: u32,
    items: &[(&str, usize, usize, ForwardOpticsParams)],
    noise_sigma: f64,
    seed: u64,
) -> GrayImageU16 {
    let mut canvas = vec![0.52f64; (w * h) as usize];
    for &(text, ox, oy, ref p) in items {
        let (lw, lh, gray) = render_phrase_gray(text, p);
        for y in 0..(lh as usize) {
            if oy + y >= h as usize {
                continue;
            }
            for x in 0..(lw as usize) {
                if ox + x >= w as usize {
                    continue;
                }
                let ink = 1.0 - gray[y * (lw as usize) + x];
                canvas[(oy + y) * (w as usize) + (ox + x)] -= 0.18 * ink;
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

fn synth_lexicon_35() -> Vec<String> {
    [
        "FINDING", "VIEWING", "VICTIMS", "LANDING", "REMAINS", "TESTING", "WEATHER", "MEANING",
        "MISSING", "SHIPPED", "HANDLED", "REPORTS", "RECORDS", "CAPTURE", "SIGHTED", "SAUCERS",
        "BALLOON", "OBJECTS", "MATTERS", "FIGURES", "NUMBERS", "LETTERS", "FOLDERS", "SOURCES",
        "REASONS", "RESULTS", "DETAILS", "SYSTEMS", "MEMBERS", "OFFICER", "CAPTAIN", "GENERAL",
        "COMMAND", "SERVICE", "CONTROL",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

#[test]
fn per_wing_calibration_recovers_foreshortened_right_wing_pitch() {
    let left_p = ForwardOpticsParams {
        char_pitch_px: 18.0,
        char_height_px: 20.0,
        glyph_width_ratio: 0.72,
        psf_sigma_x: 1.3,
        psf_sigma_y: 1.3,
        local_slope: 0.0,
    };
    let right_p = ForwardOpticsParams {
        char_pitch_px: 16.5,
        char_height_px: 20.0,
        glyph_width_ratio: 0.72,
        psf_sigma_x: 1.3,
        psf_sigma_y: 1.3,
        local_slope: 0.0,
    };

    let img = render_placed_lines(
        1040,
        160,
        &[
            ("AT FORT WORTH, TEX.", 30, 20, left_p),
            ("EIGHTH AIRFORCE", 520, 20, right_p),
            ("OF WEATHER BALLOONS WHICH WERE", 500, 92, right_p),
        ],
        0.08,
        1947,
    );

    let spec = VisionHypothesisSpec {
        schema_version: HYPOTHESIS_SPEC_SCHEMA_VERSION.into(),
        case_id: "SYNTH-M10D".into(),
        experiment_id: "synth-m10d-per-wing".into(),
        seed: 101,
        null_samples: 30,
        anchor: AnchorCalibrationSpec {
            anchor_id: "L".into(),
            text: "FORT WORTH, TEX.".into(),
            search_box_all: Rect {
                x: 10,
                y: 5,
                width: 460,
                height: 60,
            },
            pitch_min_px: 15.5,
            pitch_max_px: 20.5,
            height_min_px: 17.0,
            height_max_px: 23.0,
        },
        right_anchor: Some(AnchorCalibrationSpec {
            anchor_id: "R".into(),
            text: "EIGHTH AIRFORCE".into(),
            search_box_all: Rect {
                x: 490,
                y: 5,
                width: 420,
                height: 60,
            },
            pitch_min_px: 14.0,
            pitch_max_px: 19.5,
            height_min_px: 17.0,
            height_max_px: 23.0,
        }),
        slots: vec![SlotHypothesisSpec {
            slot_id: "R-SLOT".into(),
            line_label: "Right wing long phrase".into(),
            search_box_all: Rect {
                x: 480,
                y: 78,
                width: 550,
                height: 60,
            },
            wing: Some("right".into()),
            pitch_scales: vec![0.97, 1.0, 1.03],
            candidates: vec![
                SlotCandidateSpec {
                    hypothesis_id: "H-WEATHER".into(),
                    family: "balloon".into(),
                    text: "OF WEATHER BALLOONS WHICH WERE".into(),
                    notes: None,
                },
                SlotCandidateSpec {
                    hypothesis_id: "H-CERTAIN".into(),
                    family: "balloon".into(),
                    text: "OF CERTAIN BALLOONS WHICH WERE".into(),
                    notes: None,
                },
                SlotCandidateSpec {
                    hypothesis_id: "H-TARGET".into(),
                    family: "balloon".into(),
                    text: "OF TARGET BALLOONS WHICH WERE".into(),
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
    let rcal = rep
        .all_scan
        .right_calibrated_optics
        .as_ref()
        .expect("right_calibrated_optics missing");
    assert!(
        (rcal.params_full_res.char_pitch_px - 16.5).abs() <= 1.0,
        "right pitch out of tolerance: {}",
        rcal.params_full_res.char_pitch_px
    );
    let slot = &rep.all_scan.slots[0];
    assert_eq!(slot.winning_hypothesis_id, "H-WEATHER", "got {slot:#?}");
    assert_eq!(slot.verdict, "SUPPORTED", "got {slot:#?}");
}

#[test]
fn fixed_position_word_sweep_recovers_planted_word_from_broad_lexicon() {
    let p = ForwardOpticsParams {
        char_pitch_px: 18.0,
        char_height_px: 20.0,
        glyph_width_ratio: 0.72,
        psf_sigma_x: 1.3,
        psf_sigma_y: 1.3,
        local_slope: 0.0,
    };
    let img = render_placed_lines(
        640,
        160,
        &[
            ("AND THE LANDING OF", 40, 20, p),
            ("AT FORT WORTH, TEX.", 40, 88, p),
        ],
        0.09,
        55,
    );

    let spec = VisionWordSweepSpec {
        schema_version: WORD_SWEEP_SPEC_SCHEMA_VERSION.into(),
        case_id: "SYNTH-M10D".into(),
        experiment_id: "synth-m10d-sweep".into(),
        seed: 202,
        null_samples: 40,
        anchor: AnchorCalibrationSpec {
            anchor_id: "FW".into(),
            text: "FORT WORTH, TEX.".into(),
            search_box_all: Rect {
                x: 16,
                y: 72,
                width: 480,
                height: 60,
            },
            pitch_min_px: 15.5,
            pitch_max_px: 20.5,
            height_min_px: 17.0,
            height_max_px: 23.0,
        },
        right_anchor: None,
        sweeps: vec![WordSweepSlotSpec {
            sweep_id: "SW1".into(),
            line_label: "Line 1 gap".into(),
            wing: Some("left".into()),
            prefix: "AND THE ".into(),
            suffix: " OF".into(),
            anchor_x_all: 40.0,
            anchor_y_all: 20.0,
            anchor_mode: "phrase_start".into(),
            jitter_x_px: 8,
            jitter_y_px: 6,
            pitch_scales: vec![],
            word_list: synth_lexicon_35(),
        }],
        notes: None,
        spec_digest: None,
    }
    .with_digest()
    .unwrap();

    let rep = evaluate_dual_scan_word_sweeps(&spec, &img, None, 1.0).unwrap();
    let sw = &rep.all_scan.sweeps[0];
    assert_eq!(sw.top_word, "LANDING", "top 3: {:?}", &sw.ranked_words[..3]);
    assert!(
        sw.ranked_words[0].z_gap >= 3.5,
        "z_gap too low: {}",
        sw.ranked_words[0].z_gap
    );
    assert_eq!(sw.verdict, "SUPPORTED", "got {sw:#?}");
}

#[test]
fn word_sweep_on_pure_noise_reports_underdetermined() {
    let p = ForwardOpticsParams {
        char_pitch_px: 18.0,
        char_height_px: 20.0,
        glyph_width_ratio: 0.72,
        psf_sigma_x: 1.3,
        psf_sigma_y: 1.3,
        local_slope: 0.0,
    };
    let img = render_placed_lines(640, 160, &[("AT FORT WORTH, TEX.", 40, 88, p)], 0.18, 777);

    let spec = VisionWordSweepSpec {
        schema_version: WORD_SWEEP_SPEC_SCHEMA_VERSION.into(),
        case_id: "SYNTH-M10D".into(),
        experiment_id: "synth-m10d-sweep-noise".into(),
        seed: 303,
        null_samples: 40,
        anchor: AnchorCalibrationSpec {
            anchor_id: "FW".into(),
            text: "FORT WORTH, TEX.".into(),
            search_box_all: Rect {
                x: 16,
                y: 72,
                width: 480,
                height: 60,
            },
            pitch_min_px: 15.5,
            pitch_max_px: 20.5,
            height_min_px: 17.0,
            height_max_px: 23.0,
        },
        right_anchor: None,
        sweeps: vec![WordSweepSlotSpec {
            sweep_id: "NOISE-SW".into(),
            line_label: "Blank noise".into(),
            wing: Some("left".into()),
            prefix: "AND THE ".into(),
            suffix: " OF".into(),
            anchor_x_all: 40.0,
            anchor_y_all: 20.0,
            anchor_mode: "phrase_start".into(),
            jitter_x_px: 8,
            jitter_y_px: 6,
            pitch_scales: vec![],
            word_list: synth_lexicon_35(),
        }],
        notes: None,
        spec_digest: None,
    }
    .with_digest()
    .unwrap();

    let rep = evaluate_dual_scan_word_sweeps(&spec, &img, None, 1.0).unwrap();
    let sw = &rep.all_scan.sweeps[0];
    assert_eq!(sw.verdict, "UNDERDETERMINED", "got {sw:#?}");
}
