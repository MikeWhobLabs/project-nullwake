//! CLI integration tests for M8C comparative experiment commands and
//! preservation of M7A-M8B CLI compatibility.

use std::path::PathBuf;
use std::process::Command;

use nullwake_research::ExperimentReproducibilityManifest;
use nullwake_voynich::ComparativeExperimentReport;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_m8c_run_comparative_verify_comparative_and_reject_forgery() {
    let root = workspace_root();
    let case_dir = root.join("cases/CASE-002-VOYNICH");
    let rc_dir = case_dir.join("research_corpus");
    let cat_path = rc_dir.join("corpus_catalog_m8b_v1.json");
    let part_path = rc_dir.join("partitions/part_m8b_80f_quire_section_v1.json");
    let spec_path = rc_dir.join("experiments/exp_m8c_comparative_v1.locked.json");
    let tmp = tempfile::TempDir::new().unwrap();

    let r1 = tmp.path().join("m8c_rep_1.json");
    let m1 = tmp.path().join("m8c_man_1.json");
    let r2 = tmp.path().join("m8c_rep_2.json");
    let m2 = tmp.path().join("m8c_man_2.json");

    for (r, m, ts) in [
        (&r1, &m1, "2026-12-16T20:00:00Z"),
        (&r2, &m2, "2028-05-05T05:05:05Z"),
    ] {
        let out = Command::new(nullwake_bin())
            .args(["voynich", "run-comparative", "--catalog"])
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

    let rep1 = ComparativeExperimentReport::load_json(&r1).unwrap();
    let rep2 = ComparativeExperimentReport::load_json(&r2).unwrap();
    assert_eq!(rep1.report_digest, rep2.report_digest);

    let man1 = ExperimentReproducibilityManifest::load_json(&m1).unwrap();
    let man2 = ExperimentReproducibilityManifest::load_json(&m2).unwrap();
    assert_eq!(man1.deterministic_digest, man2.deterministic_digest);

    // Independent verifier succeeds on authentic outputs
    let ver_ok = Command::new(nullwake_bin())
        .args(["voynich", "verify-comparative", "--catalog"])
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
        ver_ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ver_ok.stderr)
    );
    assert!(String::from_utf8_lossy(&ver_ok.stdout).contains("verified=true"));

    // Corrupt report even with valid local re-hash -> rejected cleanly
    let mut tampered = rep1;
    tampered.stage_b_selected_h1_id = "H1-TAMPERED".into();
    tampered.report_digest = Some(tampered.compute_digest().unwrap());
    let r_bad = tmp.path().join("m8c_bad.json");
    tampered.write_json(&r_bad).unwrap();

    let mut man_bad = man1;
    man_bad.output_artifact_digests.insert(
        "comparative_report".into(),
        tampered.report_digest.clone().unwrap(),
    );
    man_bad.deterministic_digest = None;
    man_bad = man_bad.with_deterministic_digest().unwrap();
    let m_bad = tmp.path().join("m8c_man_bad.json");
    man_bad.write_json(&m_bad).unwrap();

    let ver_bad = Command::new(nullwake_bin())
        .args(["voynich", "verify-comparative", "--catalog"])
        .arg(&cat_path)
        .args(["--partition"])
        .arg(&part_path)
        .args(["--spec"])
        .arg(&spec_path)
        .args(["--report"])
        .arg(&r_bad)
        .args(["--manifest"])
        .arg(&m_bad)
        .args(["--case-dir"])
        .arg(&case_dir)
        .output()
        .unwrap();
    assert!(!ver_bad.status.success());

    // Verify M7D/M8B commands still intact
    let m8b_val = Command::new(nullwake_bin())
        .args(["voynich", "validate-experiment", "--spec"])
        .arg(rc_dir.join("experiments/exp_m8b_research_eval_v1.locked.json"))
        .output()
        .unwrap();
    assert!(m8b_val.status.success());
}
