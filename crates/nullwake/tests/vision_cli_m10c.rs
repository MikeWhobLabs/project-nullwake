//! CLI integration test for M10C `nullwake vision score-hypotheses`.

use std::fs;
use std::process::Command;

use nullwake_vision::{
    render_phrase_gray, write_tiff_u16, AnchorCalibrationSpec, ForwardOpticsParams, GrayImageU16,
    Rect, SlotCandidateSpec, SlotHypothesisSpec, VisionHypothesisSpec,
    HYPOTHESIS_SPEC_SCHEMA_VERSION,
};

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_vision_score_hypotheses_runs_and_emits_reports() {
    let tmp = tempfile::tempdir().unwrap();
    let params = ForwardOpticsParams {
        char_pitch_px: 18.0,
        char_height_px: 20.0,
        glyph_width_ratio: 0.72,
        psf_sigma_x: 1.2,
        psf_sigma_y: 1.2,
        local_slope: 0.0,
    };
    let w = 540u32;
    let h = 140u32;
    let mut canvas = vec![0.55f64; (w * h) as usize];
    for (li, line) in ["AND THE FINDING OF", "AT FORT WORTH, TEX."]
        .iter()
        .enumerate()
    {
        let (lw, lh, gray) = render_phrase_gray(line, &params);
        let oy = 20 + li * 60;
        for y in 0..(lh as usize) {
            for x in 0..(lw as usize) {
                if 30 + x < w as usize && oy + y < h as usize {
                    canvas[(oy + y) * (w as usize) + (30 + x)] -=
                        0.25 * (1.0 - gray[y * (lw as usize) + x]);
                }
            }
        }
    }
    let img = GrayImageU16::new(
        w,
        h,
        canvas
            .iter()
            .map(|&v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16)
            .collect(),
    )
    .unwrap();
    let tif_path = tmp.path().join("synth_all.tif");
    write_tiff_u16(&tif_path, &img).unwrap();

    let spec = VisionHypothesisSpec {
        schema_version: HYPOTHESIS_SPEC_SCHEMA_VERSION.into(),
        case_id: "SYNTH-CLI".into(),
        experiment_id: "cli-m10c-smoke".into(),
        seed: 7,
        null_samples: 20,
        anchor: AnchorCalibrationSpec {
            anchor_id: "FW".into(),
            text: "FORT WORTH, TEX.".into(),
            search_box_all: Rect {
                x: 10,
                y: 65,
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
            slot_id: "S1".into(),
            line_label: "Line 1".into(),
            search_box_all: Rect {
                x: 10,
                y: 5,
                width: 480,
                height: 58,
            },
            wing: None,
            pitch_scales: vec![],
            candidates: vec![
                SlotCandidateSpec {
                    hypothesis_id: "H-FINDING".into(),
                    family: "routine".into(),
                    text: "AND THE FINDING OF".into(),
                    notes: None,
                },
                SlotCandidateSpec {
                    hypothesis_id: "H-VICTIMS".into(),
                    family: "crash_bodies".into(),
                    text: "AND THE VICTIMS OF".into(),
                    notes: None,
                },
            ],
        }],
        notes: None,
        spec_digest: None,
    }
    .with_digest()
    .unwrap();

    let spec_path = tmp.path().join("spec.json");
    fs::write(&spec_path, serde_json::to_vec_pretty(&spec).unwrap()).unwrap();
    let out_dir = tmp.path().join("out");

    let out = Command::new(nullwake_bin())
        .args([
            "vision",
            "score-hypotheses",
            "--spec",
            spec_path.to_str().unwrap(),
            "--all",
            tif_path.to_str().unwrap(),
            "--emit-line-strips",
            "--output",
            out_dir.to_str().unwrap(),
        ])
        .output()
        .expect("run score-hypotheses");
    assert!(
        out.status.success(),
        "score-hypotheses failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.starts_with("OK  slots=1"),
        "unexpected stdout: {stdout}"
    );
    assert!(out_dir.join("m10c_hypothesis_scores.json").is_file());
    assert!(out_dir.join("m10c_summary.md").is_file());
    assert!(out_dir.join("blind_lattice_readout.json").is_file());
    assert!(out_dir.join("line_strips/S1_All.png").is_file());
}
