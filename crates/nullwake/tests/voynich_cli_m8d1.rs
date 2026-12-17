//! CLI end-to-end tests for M8D.1 `run-m8d1-dose-response` and `verify-m8d1-dose-response`.

use std::path::PathBuf;
use std::process::Command;

use nullwake_research::ExperimentReproducibilityManifest;
use nullwake_voynich::M8d1DoseResponseReport;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_m8d1_run_dose_response_verify_and_reject_forgery() {
    let root = workspace_root();
    let case_dir = root.join("cases/CASE-002-VOYNICH");
    let rc_dir = case_dir.join("research_corpus");
    let cat_path = rc_dir.join("corpus_catalog_m8b_v1.json");
    let part_path = rc_dir.join("partitions/part_m8b_80f_quire_section_v1.json");
    let spec_path = rc_dir.join("experiments/exp_m8d1_dose_response_v1.locked.json");
    let tmp = tempfile::TempDir::new().unwrap();

    let r1 = tmp.path().join("m8d1_rep_1.json");
    let m1 = tmp.path().join("m8d1_man_1.json");
    let r2 = tmp.path().join("m8d1_rep_2.json");
    let m2 = tmp.path().join("m8d1_man_2.json");

    for (r, m, ts) in [
        (&r1, &m1, "2026-12-16T21:00:00Z"),
        (&r2, &m2, "2029-01-01T00:00:00Z"),
    ] {
        let out = Command::new(nullwake_bin())
            .args(["voynich", "run-m8d1-dose-response", "--catalog"])
            .arg(&cat_path)
            .args(["--partition"])
            .arg(&part_path)
            .args(["--spec"])
            .arg(&spec_path)
            .args(["--case-dir"])
            .arg(&case_dir)
            .args(["--output"])
            .arg(r)
            .args(["--manifest-output"])
            .arg(m)
            .args(["--timestamp-utc", ts])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let rep1 = M8d1DoseResponseReport::load_json(&r1).unwrap();
    let rep2 = M8d1DoseResponseReport::load_json(&r2).unwrap();
    assert_eq!(rep1.report_digest, rep2.report_digest);

    let man1 = ExperimentReproducibilityManifest::load_json(&m1).unwrap();
    let man2 = ExperimentReproducibilityManifest::load_json(&m2).unwrap();
    assert_eq!(man1.deterministic_digest, man2.deterministic_digest);

    let ok = Command::new(nullwake_bin())
        .args(["voynich", "verify-m8d1-dose-response", "--catalog"])
        .arg(&cat_path)
        .args(["--partition"])
        .arg(&part_path)
        .args(["--spec"])
        .arg(&spec_path)
        .args(["--report"])
        .arg(&r1)
        .args(["--manifest"])
        .arg(&m1)
        .args(["--case-dir"])
        .arg(&case_dir)
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(String::from_utf8_lossy(&ok.stdout).contains("verified=true"));

    // Mutated report must be rejected
    let mut bad = rep1;
    bad.outcome_rationale = "forged".into();
    bad.report_digest = Some(bad.compute_digest().unwrap());
    let bad_path = tmp.path().join("m8d1_forged.json");
    bad.write_json(&bad_path).unwrap();

    let fail = Command::new(nullwake_bin())
        .args(["voynich", "verify-m8d1-dose-response", "--catalog"])
        .arg(&cat_path)
        .args(["--partition"])
        .arg(&part_path)
        .args(["--spec"])
        .arg(&spec_path)
        .args(["--report"])
        .arg(&bad_path)
        .args(["--manifest"])
        .arg(&m1)
        .args(["--case-dir"])
        .arg(&case_dir)
        .output()
        .unwrap();
    assert!(!fail.status.success());
}
