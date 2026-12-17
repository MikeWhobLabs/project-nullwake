//! CLI integration tests for M7D `nullwake voynich` partition creation/validation,
//! held-out execution, independent report verification, reproducibility manifest
//! inspection, and preservation of M7A-M7C CLI behavior.

use std::path::PathBuf;
use std::process::Command;

use nullwake_research::ExperimentReproducibilityManifest;
use nullwake_voynich::HeldOutEvaluationReport;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_voynich_partition_held_out_verify_and_manifest_inspection() {
    let root = workspace_root();
    let case_dir = root.join("cases/CASE-002-VOYNICH");
    let spec_path = case_dir.join("experiments/exp_m7d_heldout_v1.locked.json");
    let part_path = case_dir.join("partitions/part_m7d_6f_section_v1.json");
    let tmp = tempfile::TempDir::new().unwrap();

    // 1. create-partition (valid section_level) & validate-partition in temp dir.
    let created_part = tmp.path().join("custom_part.json");
    let cp_out = Command::new(nullwake_bin())
        .args([
            "voynich",
            "create-partition",
            "--partition-id",
            "part-cli-test-v1",
            "--grouping",
            "section_level",
            "--dev",
            "f1v,f2r,f2v",
            "--val",
            "f1r,f76r",
            "--held-out",
            "f75r",
            "--case-dir",
        ])
        .arg(&case_dir)
        .args(["--output"])
        .arg(&created_part)
        .output()
        .unwrap();
    assert!(
        cp_out.status.success(),
        "{}",
        String::from_utf8_lossy(&cp_out.stderr)
    );

    let vp_out = Command::new(nullwake_bin())
        .args(["voynich", "validate-partition", "--partition"])
        .arg(&part_path)
        .args(["--case-dir"])
        .arg(&case_dir)
        .output()
        .unwrap();
    assert!(vp_out.status.success());

    // Invalid cross-section partition via create-partition must fail non-zero.
    let bad_part = tmp.path().join("bad_part.json");
    let bad_cp = Command::new(nullwake_bin())
        .args([
            "voynich",
            "create-partition",
            "--partition-id",
            "part-bad-v1",
            "--grouping",
            "section_level",
            "--dev",
            "f1v,f2r,f2v,f1r",
            "--held-out",
            "f75r,f76r",
            "--case-dir",
        ])
        .arg(&case_dir)
        .args(["--output"])
        .arg(&bad_part)
        .output()
        .unwrap();
    assert!(!bad_cp.status.success());
    assert!(!bad_part.exists());

    // 2. run-held-out twice with different --timestamp-utc volatile timestamps.
    let r1 = tmp.path().join("report_1.json");
    let m1 = tmp.path().join("manifest_1.json");
    let r2 = tmp.path().join("report_2.json");
    let m2 = tmp.path().join("manifest_2.json");

    let run1 = Command::new(nullwake_bin())
        .args(["voynich", "run-held-out", "--spec"])
        .arg(&spec_path)
        .args(["--partition"])
        .arg(&part_path)
        .args(["--case-dir"])
        .arg(&case_dir)
        .args(["--output"])
        .arg(&r1)
        .args(["--manifest-output"])
        .arg(&m1)
        .args(["--timestamp-utc", "2026-12-16T01:00:00Z"])
        .output()
        .unwrap();
    assert!(
        run1.status.success(),
        "{}",
        String::from_utf8_lossy(&run1.stderr)
    );

    let run2 = Command::new(nullwake_bin())
        .args(["voynich", "run-held-out", "--spec"])
        .arg(&spec_path)
        .args(["--partition"])
        .arg(&part_path)
        .args(["--case-dir"])
        .arg(&case_dir)
        .args(["--output"])
        .arg(&r2)
        .args(["--manifest-output"])
        .arg(&m2)
        .args(["--timestamp-utc", "2026-12-17T02:00:00Z"])
        .output()
        .unwrap();
    assert!(run2.status.success());

    let rep1 = HeldOutEvaluationReport::load_json(&r1).unwrap();
    let rep2 = HeldOutEvaluationReport::load_json(&r2).unwrap();
    assert_eq!(rep1.report_digest, rep2.report_digest);

    let man1 = ExperimentReproducibilityManifest::load_json(&m1).unwrap();
    let man2 = ExperimentReproducibilityManifest::load_json(&m2).unwrap();
    assert_eq!(man1.deterministic_digest, man2.deterministic_digest);
    assert_ne!(
        man1.volatile_metadata.executed_at_utc,
        man2.volatile_metadata.executed_at_utc
    );

    // 3. inspect-manifest
    let insp = Command::new(nullwake_bin())
        .args(["voynich", "inspect-manifest", "--manifest"])
        .arg(&m1)
        .output()
        .unwrap();
    assert!(insp.status.success());
    let insp_json: serde_json::Value = serde_json::from_slice(&insp.stdout).unwrap();
    assert_eq!(insp_json["experiment_id"], "exp-m7d-heldout-v1");

    // 4. verify-report succeeds on untouched report + manifest.
    let ver_ok = Command::new(nullwake_bin())
        .args(["voynich", "verify-report", "--spec"])
        .arg(&spec_path)
        .args(["--partition"])
        .arg(&part_path)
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

    // 5. verify-report rejects forged/re-hashed tampered report!
    let mut forged = rep1;
    forged.known_limitations.push("tampered claim".into());
    forged.report_digest = Some(forged.compute_digest().unwrap());
    let r_tampered = tmp.path().join("report_forged.json");
    forged.write_json(&r_tampered).unwrap();

    let mut forged_man = man1;
    forged_man.output_artifact_digests.insert(
        "held_out_report".into(),
        forged.report_digest.clone().unwrap(),
    );
    forged_man.deterministic_digest = None;
    forged_man = forged_man.with_deterministic_digest().unwrap();
    let m_tampered = tmp.path().join("manifest_forged.json");
    forged_man.write_json(&m_tampered).unwrap();

    let ver_bad = Command::new(nullwake_bin())
        .args(["voynich", "verify-report", "--spec"])
        .arg(&spec_path)
        .args(["--partition"])
        .arg(&part_path)
        .args(["--report"])
        .arg(&r_tampered)
        .args(["--manifest"])
        .arg(&m_tampered)
        .args(["--case-dir"])
        .arg(&case_dir)
        .output()
        .unwrap();
    assert!(!ver_bad.status.success());
}

#[test]
fn cli_m7a_m7b_m7c_commands_remain_intact_after_m7d() {
    let root = workspace_root();
    let cases_dir = root.join("cases");
    let case_dir = cases_dir.join("CASE-002-VOYNICH");

    let case_list = Command::new(nullwake_bin())
        .args(["case", "list", "--cases-dir"])
        .arg(&cases_dir)
        .output()
        .unwrap();
    assert!(case_list.status.success());
    assert!(String::from_utf8_lossy(&case_list.stdout).contains("CASE-002-VOYNICH"));

    let case_val = Command::new(nullwake_bin())
        .args(["case", "validate", "--manifest"])
        .arg(case_dir.join("case_manifest.json"))
        .output()
        .unwrap();
    assert!(case_val.status.success());

    let val_corpus = Command::new(nullwake_bin())
        .args(["voynich", "validate-corpus", "--case-dir"])
        .arg(&case_dir)
        .output()
        .unwrap();
    assert!(val_corpus.status.success());

    let list_hyp = Command::new(nullwake_bin())
        .args(["voynich", "list-hypotheses", "--case-dir"])
        .arg(&case_dir)
        .output()
        .unwrap();
    assert!(list_hyp.status.success());

    let m7c_exp = Command::new(nullwake_bin())
        .args(["voynich", "validate-experiment", "--spec"])
        .arg(case_dir.join("experiments/exp_m7c_baseline_v1.locked.json"))
        .output()
        .unwrap();
    assert!(m7c_exp.status.success());
}
