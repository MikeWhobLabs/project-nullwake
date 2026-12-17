//! CLI integration tests for M7A `nullwake case` subcommands and backward compatibility.

use std::path::PathBuf;
use std::process::Command;

use nullwake_research::CaseManifest;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_case_list_and_inspect_show_case002() {
    let root = workspace_root();
    let cases_dir = root.join("cases");

    let list_out = Command::new(nullwake_bin())
        .args(["case", "list", "--cases-dir"])
        .arg(&cases_dir)
        .output()
        .expect("run nullwake case list");
    assert!(
        list_out.status.success(),
        "case list failed: {}",
        String::from_utf8_lossy(&list_out.stderr)
    );
    let stdout = String::from_utf8_lossy(&list_out.stdout);
    assert!(
        stdout.contains("CASE-002-VOYNICH"),
        "missing CASE-002 in:\n{stdout}"
    );

    let insp2 = Command::new(nullwake_bin())
        .args([
            "case",
            "inspect",
            "--case",
            "CASE-002-VOYNICH",
            "--cases-dir",
        ])
        .arg(&cases_dir)
        .output()
        .expect("inspect CASE-002");
    assert!(insp2.status.success());
    let m2: CaseManifest =
        serde_json::from_slice(&insp2.stdout).expect("parse CASE-002 inspect JSON");
    assert_eq!(m2.case_id.as_str(), "CASE-002-VOYNICH");
    assert_eq!(m2.namespace.output_dir_name, "CASE-002-VOYNICH");
    m2.verify_embedded_digest().unwrap();
}

#[test]
fn cli_case_validate_accepts_valid_and_rejects_tampered_manifest() {
    let root = workspace_root();
    let manifest_path = root.join("cases/CASE-002-VOYNICH/case_manifest.json");

    let ok_out = Command::new(nullwake_bin())
        .args(["case", "validate", "--manifest"])
        .arg(&manifest_path)
        .output()
        .expect("validate CASE-002 manifest");
    assert!(
        ok_out.status.success(),
        "validate failed: {}",
        String::from_utf8_lossy(&ok_out.stderr)
    );
    let ok_stdout = String::from_utf8_lossy(&ok_out.stdout);
    assert!(ok_stdout.starts_with("OK  case_id=CASE-002-VOYNICH"));
    assert!(ok_stdout.contains("embedded_digest=true"));

    let mut tampered = CaseManifest::load_json(&manifest_path).unwrap();
    tampered.summary.push_str(" tampered");
    let tmp = tempfile::tempdir().unwrap();
    let bad_path = tmp.path().join("tampered_manifest.json");
    std::fs::write(&bad_path, serde_json::to_vec_pretty(&tampered).unwrap()).unwrap();

    let bad_out = Command::new(nullwake_bin())
        .args(["case", "validate", "--manifest"])
        .arg(&bad_path)
        .output()
        .expect("validate tampered manifest");
    assert!(!bad_out.status.success(), "tampered manifest must fail");
}

#[test]
fn cli_existing_validate_contract_is_preserved() {
    let root = workspace_root();
    let cfg = root.join("configs/examples/synthetic_flat_env.toml");
    let out = Command::new(nullwake_bin())
        .args(["validate", "--config"])
        .arg(&cfg)
        .output()
        .expect("run existing validate");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.starts_with("OK  experiment_id="));
}
