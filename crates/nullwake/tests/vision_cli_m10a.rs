//! CLI integration tests for M10A `nullwake vision` and `CASE-003-ROSWELL-RAMEY` registration.

use std::path::PathBuf;
use std::process::Command;

use nullwake_research::CaseManifest;
use nullwake_vision::{write_tiff_u8, GrayImageU16, SyntheticCalibrationReport};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_case_registry_includes_case003() {
    let cases_dir = workspace_root().join("cases");
    let list_out = Command::new(nullwake_bin())
        .args(["case", "list", "--cases-dir"])
        .arg(&cases_dir)
        .output()
        .expect("run case list");
    assert!(
        list_out.status.success(),
        "case list failed: {}",
        String::from_utf8_lossy(&list_out.stderr)
    );
    let stdout = String::from_utf8_lossy(&list_out.stdout);
    assert!(
        stdout.contains("CASE-003-ROSWELL-RAMEY"),
        "missing CASE-003 in:\n{stdout}"
    );

    let manifest_path = cases_dir.join("CASE-003-ROSWELL-RAMEY/case_manifest.json");
    let val_out = Command::new(nullwake_bin())
        .args(["case", "validate", "--manifest"])
        .arg(&manifest_path)
        .output()
        .expect("run case validate");
    assert!(
        val_out.status.success(),
        "case validate failed: {}",
        String::from_utf8_lossy(&val_out.stderr)
    );
    let m = CaseManifest::load_json(&manifest_path).unwrap();
    m.verify_embedded_digest().unwrap();
}

#[test]
fn cli_vision_validate_catalog_without_raw_bytes() {
    let catalog_path = workspace_root().join("cases/CASE-003-ROSWELL-RAMEY/vision_catalog.json");
    let out = Command::new(nullwake_bin())
        .args(["vision", "validate-catalog", "--catalog"])
        .arg(&catalog_path)
        .output()
        .expect("run vision validate-catalog");
    assert!(
        out.status.success(),
        "validate-catalog failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.starts_with("OK  case_id=CASE-003-ROSWELL-RAMEY artifacts=23"));
}

#[test]
fn cli_vision_calibrate_synthetic_is_deterministic_and_passes() {
    let r1 = Command::new(nullwake_bin())
        .args(["vision", "calibrate-synthetic", "--seed", "42"])
        .output()
        .expect("run calibrate-synthetic #1");
    assert!(
        r1.status.success(),
        "calibrate-synthetic failed: {}",
        String::from_utf8_lossy(&r1.stderr)
    );
    let r2 = Command::new(nullwake_bin())
        .args(["vision", "calibrate-synthetic", "--seed", "42"])
        .output()
        .expect("run calibrate-synthetic #2");
    assert!(r2.status.success());
    assert_eq!(
        r1.stdout, r2.stdout,
        "calibration output must be deterministic"
    );
    let parsed: SyntheticCalibrationReport = serde_json::from_slice(&r1.stdout).unwrap();
    assert!(parsed.all_checks_passed);
    assert_eq!(parsed.low_snr_floor_verdict, "underdetermined");
}

#[test]
fn cli_vision_inspect_tiff_reads_canonical_file() {
    let tmp = tempfile::tempdir().unwrap();
    let img = GrayImageU16::from_u8(4, 4, &(0..16u8).collect::<Vec<_>>()).unwrap();
    let path = tmp.path().join("sample.tif");
    write_tiff_u8(&path, &img).unwrap();

    let out = Command::new(nullwake_bin())
        .args(["vision", "inspect-tiff", "--file"])
        .arg(&path)
        .output()
        .expect("run inspect-tiff");
    assert!(
        out.status.success(),
        "inspect-tiff failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val["metadata"]["width"], 4);
    assert_eq!(val["metadata"]["height"], 4);
    assert_eq!(
        val["canonical_pixel_sha256"].as_str().unwrap(),
        img.canonical_pixel_sha256()
    );
}
