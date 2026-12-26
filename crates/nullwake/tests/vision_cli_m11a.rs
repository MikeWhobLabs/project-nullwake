//! CLI integration test for M11A `nullwake vision calibrate-optics`.

use std::fs;
use std::process::Command;

use nullwake_vision::{
    convolve2d_same, render_physical_psf, render_sharp_phrase_ink, write_tiff_u16,
    AnchorCalibrationSpec, GrayImageU16, OpticsBenchmarkSpec, PhysicalPsfParams, Rect,
    SlotCandidateSpec, SlotHypothesisSpec, TypefaceFamily, OPTICS_BENCHMARK_SCHEMA_VERSION,
};

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_vision_calibrate_optics_runs_and_emits_reports() {
    let tmp = tempfile::tempdir().unwrap();
    let w = 680usize;
    let h = 240usize;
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
        let (lw, lh, sh) = render_sharp_phrase_ink(
            text,
            TypefaceFamily::TeletypeModel15Gothic,
            16.0,
            20.0,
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

    stamp(&mut canvas, "AND THE FINDING OF", 24, 66);
    stamp(&mut canvas, "AT FORT WORTH, TEX.", 24, 128);
    stamp(&mut canvas, "EIGHTH AIRFORCE", 360, 128);

    let mut state: u64 = 19470710;
    let pixels: Vec<u16> = canvas
        .iter()
        .map(|&c| {
            state = state.wrapping_add(0x9e3779b97f4a7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
            z = z ^ (z >> 31);
            let u = ((z >> 11) as f64) / ((1u64 << 53) as f64);
            let n = (u - 0.5) * 0.05;
            ((c + n).clamp(0.0, 1.0) * 65535.0).round() as u16
        })
        .collect();
    let img = GrayImageU16::new(w as u32, h as u32, pixels).unwrap();
    let tif_path = tmp.path().join("synth_all.tif");
    write_tiff_u16(&tif_path, &img).unwrap();

    let spec = OpticsBenchmarkSpec {
        schema_version: OPTICS_BENCHMARK_SCHEMA_VERSION.into(),
        case_id: "SYNTH-M11A".into(),
        experiment_id: "cli-m11a-smoke".into(),
        seed: 1947,
        null_samples: 15,
        margin_boxes_left: vec![Rect {
            x: 10,
            y: 4,
            width: 300,
            height: 50,
        }],
        margin_boxes_right: vec![Rect {
            x: 350,
            y: 4,
            width: 300,
            height: 50,
        }],
        left_anchor: AnchorCalibrationSpec {
            anchor_id: "FW".into(),
            text: "FORT WORTH, TEX.".into(),
            search_box_all: Rect {
                x: 8,
                y: 112,
                width: 340,
                height: 60,
            },
            pitch_min_px: 13.5,
            pitch_max_px: 18.5,
            height_min_px: 16.0,
            height_max_px: 24.0,
        },
        right_anchor: AnchorCalibrationSpec {
            anchor_id: "8AF".into(),
            text: "EIGHTH AIRFORCE".into(),
            search_box_all: Rect {
                x: 348,
                y: 112,
                width: 320,
                height: 60,
            },
            pitch_min_px: 13.5,
            pitch_max_px: 18.5,
            height_min_px: 16.0,
            height_max_px: 24.0,
        },
        validation_slot: SlotHypothesisSpec {
            slot_id: "VAL-L2L".into(),
            line_label: "Validation line".into(),
            search_box_all: Rect {
                x: 8,
                y: 52,
                width: 340,
                height: 56,
            },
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
            wing: Some("left".into()),
            pitch_scales: vec![],
        },
        untouched_test_slot: None,
        notes: None,
        spec_digest: None,
    }
    .with_digest()
    .unwrap();

    let spec_path = tmp.path().join("optics_spec.json");
    fs::write(&spec_path, serde_json::to_vec_pretty(&spec).unwrap()).unwrap();
    let out_dir = tmp.path().join("out");

    let out = Command::new(nullwake_bin())
        .args([
            "vision",
            "calibrate-optics",
            "--spec",
            spec_path.to_str().unwrap(),
            "--all",
            tif_path.to_str().unwrap(),
            "--output",
            out_dir.to_str().unwrap(),
        ])
        .output()
        .expect("run calibrate-optics");
    assert!(
        out.status.success(),
        "calibrate-optics failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.starts_with("OK  All:"),
        "unexpected stdout: {stdout}"
    );
    assert!(out_dir.join("m11a_optics_report.json").is_file());
    assert!(out_dir.join("m11a_optics_summary.md").is_file());
    assert!(out_dir.join("psd_2d_log_All.png").is_file());
    assert!(out_dir.join("psf_physical_All.png").is_file());
    assert!(out_dir.join("psf_empirical_All.png").is_file());
    assert!(out_dir.join("anchor_fit_All.png").is_file());
}
