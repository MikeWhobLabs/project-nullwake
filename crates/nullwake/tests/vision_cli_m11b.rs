//! CLI integration test for M11B `nullwake vision decode-mlse`.

use std::fs;
use std::process::Command;

use nullwake_research::hash_bytes;
use nullwake_vision::{
    convolve2d_same, render_physical_psf, render_sharp_phrase_ink_with_width, write_tiff_u16,
    AnchorCalibrationSpec, GrayImageU16, MlseDecodeSpec, MlseLineSpec, OpticsBenchmarkSpec,
    PhysicalPsfParams, Rect, SlotCandidateSpec, SlotHypothesisSpec, TypefaceFamily,
    MLSE_SPEC_SCHEMA_VERSION, OPTICS_BENCHMARK_SCHEMA_VERSION,
};

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_vision_decode_mlse_runs_end_to_end() {
    let tmp = tempfile::tempdir().unwrap();
    let w = 680usize;
    let h = 250usize;
    let mut canvas = vec![0.58f64; w * h];
    let psf = render_physical_psf(
        &PhysicalPsfParams {
            defocus_radius_px: 1.2,
            motion_len_px: 0.0,
            motion_angle_deg: 0.0,
            mtf_sigma_px: 0.9,
        },
        4,
    );
    let stamp = |canvas: &mut [f64], text: &str, ox: usize, oy: usize| {
        let (lw, lh, sh) = render_sharp_phrase_ink_with_width(
            text,
            TypefaceFamily::TeletypeModel15Gothic,
            15.0,
            19.0,
            0.72,
            5,
            5,
            0.0,
        );
        let bl = convolve2d_same(
            &sh,
            lw as usize,
            lh as usize,
            &psf.weights,
            psf.width,
            psf.height,
        );
        for y in 0..(lh as usize) {
            for x in 0..(lw as usize) {
                if ox + x < w && oy + y < h {
                    canvas[(oy + y) * w + (ox + x)] -= 0.25 * bl[y * (lw as usize) + x];
                }
            }
        }
    };
    stamp(&mut canvas, "AND THE FINDING OF", 24, 68);
    stamp(&mut canvas, "AT FORT WORTH, TEX.", 24, 132);
    stamp(&mut canvas, "EIGHTH AIRFORCE", 360, 132);

    let mut st: u64 = 1947;
    let pixels: Vec<u16> = canvas
        .iter()
        .map(|&c| {
            st = st.wrapping_add(0x9e3779b97f4a7c15);
            let mut z = st;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
            z = z ^ (z >> 31);
            let u = ((z >> 11) as f64) / ((1u64 << 53) as f64);
            ((c + (u - 0.5) * 0.04).clamp(0.0, 1.0) * 65535.0).round() as u16
        })
        .collect();
    let tif_path = tmp.path().join("synth_all.tif");
    write_tiff_u16(
        &tif_path,
        &GrayImageU16::new(w as u32, h as u32, pixels).unwrap(),
    )
    .unwrap();

    let lex_dir = tmp.path().join("lexicons");
    fs::create_dir_all(&lex_dir).unwrap();
    let lex_bytes =
        b"AND\nTHE\nFINDING\nOF\nFORT\nWORTH\nTEX\nEIGHTH\nAIRFORCE\nVICTIMS\nWEATHER\n";
    fs::write(lex_dir.join("lex.txt"), lex_bytes).unwrap();
    let lex_sha = hash_bytes(lex_bytes);

    let optics = OpticsBenchmarkSpec {
        schema_version: OPTICS_BENCHMARK_SCHEMA_VERSION.into(),
        case_id: "SYNTH-M11B".into(),
        experiment_id: "cli-m11b-opt".into(),
        seed: 7,
        null_samples: 10,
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
                y: 120,
                width: 340,
                height: 56,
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
                y: 120,
                width: 320,
                height: 56,
            },
            pitch_min_px: 13.0,
            pitch_max_px: 17.5,
            height_min_px: 15.0,
            height_max_px: 23.0,
        },
        validation_slot: SlotHypothesisSpec {
            slot_id: "L2L".into(),
            line_label: "L2L".into(),
            search_box_all: Rect {
                x: 8,
                y: 54,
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
        untouched_test_slot: None,
        notes: None,
        spec_digest: None,
    }
    .with_digest()
    .unwrap();

    let spec = MlseDecodeSpec {
        schema_version: MLSE_SPEC_SCHEMA_VERSION.into(),
        case_id: "SYNTH-M11B".into(),
        experiment_id: "cli-m11b-smoke".into(),
        seed: 7,
        optics,
        lexicon_relative_path: "lexicons/lex.txt".into(),
        lexicon_sha256: lex_sha,
        beam_width: 64,
        entropy_gate_bits: 2.0,
        lines: vec![
            MlseLineSpec {
                line_id: "NULL-BLANK".into(),
                line_label: "Blank margin".into(),
                wing: "left".into(),
                strip_box_all: Rect {
                    x: 10,
                    y: 4,
                    width: 300,
                    height: 48,
                },
                control_kind: "blank_margin".into(),
                expected_anchor_text: None,
            },
            MlseLineSpec {
                line_id: "ANCHOR-FW".into(),
                line_label: "Blind anchor".into(),
                wing: "left".into(),
                strip_box_all: Rect {
                    x: 16,
                    y: 122,
                    width: 310,
                    height: 48,
                },
                control_kind: "blind_anchor".into(),
                expected_anchor_text: Some("AT FORT WORTH TEX".into()),
            },
        ],
        notes: None,
        spec_digest: None,
    }
    .with_digest()
    .unwrap();

    let spec_path = tmp.path().join("mlse_spec.json");
    fs::write(&spec_path, serde_json::to_vec_pretty(&spec).unwrap()).unwrap();
    let out_dir = tmp.path().join("out");

    let out = Command::new(nullwake_bin())
        .args([
            "vision",
            "decode-mlse",
            "--spec",
            spec_path.to_str().unwrap(),
            "--all",
            tif_path.to_str().unwrap(),
            "--case-dir",
            tmp.path().to_str().unwrap(),
            "--output",
            out_dir.to_str().unwrap(),
        ])
        .output()
        .expect("run decode-mlse");
    assert!(
        out.status.success(),
        "decode-mlse failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("null_gate=PASS"),
        "unexpected stdout: {stdout}"
    );
    assert!(out_dir.join("m11b_mlse_report.json").is_file());
    assert!(out_dir
        .join("m11b_identifiability_certificate.md")
        .is_file());
}
