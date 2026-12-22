//! Non-Pliny CLI ergonomics tests for `nullwake voynich build-m8e-package`
//! (runs in default CI without external Pliny plaintext).

use std::process::Command;

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_build_m8e_package_missing_pliny_gives_actionable_error() {
    let tmp = tempfile::TempDir::new().unwrap();
    let out_path = tmp.path().join("frozen_model_package.json");

    let output = Command::new(nullwake_bin())
        .args(["voynich", "build-m8e-package", "--research-dir"])
        .arg(tmp.path())
        .args(["--output"])
        .arg(&out_path)
        .output()
        .expect("run build-m8e-package");

    assert!(
        !output.status.success(),
        "expected failure when Pliny control is missing"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("reconstruct_pliny_control.py"),
        "missing script guidance in stderr: {stderr}"
    );
    assert!(
        stderr.contains("DATA_PROVENANCE.md"),
        "missing DATA_PROVENANCE.md guidance in stderr: {stderr}"
    );
    assert!(
        !out_path.exists(),
        "output file must not be created on error"
    );
}

#[test]
fn cli_build_m8e_package_refuses_overwrite_without_flag() {
    let tmp = tempfile::TempDir::new().unwrap();
    let out_path = tmp.path().join("existing.json");
    let sentinel = b"do-not-overwrite";
    std::fs::write(&out_path, sentinel).unwrap();

    let output = Command::new(nullwake_bin())
        .args(["voynich", "build-m8e-package", "--research-dir"])
        .arg(tmp.path())
        .args(["--output"])
        .arg(&out_path)
        .output()
        .expect("run build-m8e-package");

    assert!(
        !output.status.success(),
        "expected failure without --overwrite"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--overwrite"),
        "missing --overwrite guidance in stderr: {stderr}"
    );
    assert_eq!(std::fs::read(&out_path).unwrap(), sentinel);
}
