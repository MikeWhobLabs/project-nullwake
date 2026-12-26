//! CLI integration tests for M10B `nullwake vision rectify-memo`.

use std::process::Command;

use nullwake_vision::{gaussian_blur, render_teletype_lines, write_tiff_u16, GrayImageU16};

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_vision_rectify_memo_runs_end_to_end_on_synthetic_tiff() {
    let tmp = tempfile::tempdir().unwrap();
    let w = 360u32;
    let h = 200u32;
    let base = render_teletype_lines(
        w,
        h,
        &[
            "FORT WORTH, TEXAS",
            "",
            "WEATHER BALLOON..",
            "",
            "EIGHTH AIR FORCE.",
        ],
        2,
    );
    let blurred = gaussian_blur(&base, w, h, 0.9);
    let mut pixels = vec![0u16; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let dy = 8.0 * (std::f64::consts::TAU * (x as f64) / (w as f64)).sin();
            let sy = ((y as f64) - dy).round().clamp(0.0, (h - 1) as f64) as usize;
            pixels[(y * w + x) as usize] =
                (blurred[sy * (w as usize) + (x as usize)] * 65535.0).round() as u16;
        }
    }
    let img = GrayImageU16::new(w, h, pixels).unwrap();
    let in_path = tmp.path().join("synth_curved.tif");
    let out_dir = tmp.path().join("rect_out");
    write_tiff_u16(&in_path, &img).unwrap();

    let out = Command::new(nullwake_bin())
        .args([
            "vision",
            "rectify-memo",
            "--input",
            in_path.to_str().unwrap(),
            "--output",
            out_dir.to_str().unwrap(),
            "--flatten-radius",
            "20",
            "--strips",
            "10",
            "--max-strip-dy",
            "24",
            "--min-line-pitch",
            "26",
            "--char-pitch-min",
            "8",
            "--char-pitch-max",
            "22",
        ])
        .output()
        .expect("run rectify-memo");
    assert!(
        out.status.success(),
        "rectify-memo failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.starts_with("OK  rectified=360x200 lines=3"),
        "unexpected stdout: {stdout}"
    );
    assert!(out_dir.join("rectified_flat_u16.tif").is_file());
    assert!(out_dir.join("rectified_flat_preview.png").is_file());
    assert!(out_dir.join("rectified_layout_overlay.png").is_file());
    assert!(out_dir
        .join("rectification_and_layout_report.json")
        .is_file());
}
