//! CLI integration tests for M8B multi-axis partition validation,
//! access-separated Dev/Val evaluation, locked 80-folio corpus evaluation,
//! and preservation of M7A-M8A CLI behavior.

use std::path::PathBuf;
use std::process::Command;

use nullwake_research::ExperimentReproducibilityManifest;
use nullwake_voynich::ResearchEvaluationReport;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_m8b_validate_partition_dev_val_isolation_and_locked_evaluation() {
    let root = workspace_root();
    let case_dir = root.join("cases/CASE-002-VOYNICH");
    let rc_dir = case_dir.join("research_corpus");
    let cat_path = rc_dir.join("corpus_catalog_m8b_v1.json");
    let part_path = rc_dir.join("partitions/part_m8b_80f_quire_section_v1.json");
    let spec_path = rc_dir.join("experiments/exp_m8b_research_eval_v1.locked.json");
    let tmp = tempfile::TempDir::new().unwrap();

    // 1. validate-partition against 80-folio M8B catalog
    let vp = Command::new(nullwake_bin())
        .args(["voynich", "validate-partition", "--partition"])
        .arg(&part_path)
        .args(["--catalog"])
        .arg(&cat_path)
        .output()
        .unwrap();
    assert!(
        vp.status.success(),
        "{}",
        String::from_utf8_lossy(&vp.stderr)
    );
    assert!(String::from_utf8_lossy(&vp.stdout).contains("total_folios=80"));

    // 2. evaluate-corpus --dev-val-only never includes HeldOut
    let dev_val_out = tmp.path().join("dev_val.json");
    let dv = Command::new(nullwake_bin())
        .args(["voynich", "evaluate-corpus", "--catalog"])
        .arg(&cat_path)
        .args(["--partition"])
        .arg(&part_path)
        .args(["--case-dir"])
        .arg(&case_dir)
        .args([
            "--bootstrap-seed",
            "0",
            "--bootstrap-replicates",
            "40",
            "--dev-val-only",
            "--output",
        ])
        .arg(&dev_val_out)
        .output()
        .unwrap();
    assert!(
        dv.status.success(),
        "{}",
        String::from_utf8_lossy(&dv.stderr)
    );
    let dv_stdout = String::from_utf8_lossy(&dv.stdout);
    assert!(dv_stdout.contains("held_out_excluded=20"));
    assert!(dv_stdout.contains("roles_evaluated=2"));

    // 3. evaluate-corpus locked run twice with different timestamps -> identical deterministic digests!
    let r1 = tmp.path().join("m8b_report_1.json");
    let m1 = tmp.path().join("m8b_manifest_1.json");
    let r2 = tmp.path().join("m8b_report_2.json");
    let m2 = tmp.path().join("m8b_manifest_2.json");

    for (r, m, ts) in [
        (&r1, &m1, "2026-12-16T18:30:00Z"),
        (&r2, &m2, "2027-01-01T00:00:00Z"),
    ] {
        let out = Command::new(nullwake_bin())
            .args(["voynich", "evaluate-corpus", "--catalog"])
            .arg(&cat_path)
            .args(["--partition"])
            .arg(&part_path)
            .args(["--spec"])
            .arg(&spec_path)
            .args(["--case-dir"])
            .arg(&case_dir)
            .args([
                "--bootstrap-seed",
                "0",
                "--bootstrap-replicates",
                "40",
                "--output",
            ])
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

    let rep1 = ResearchEvaluationReport::load_json(&r1).unwrap();
    let rep2 = ResearchEvaluationReport::load_json(&r2).unwrap();
    assert_eq!(rep1.report_digest, rep2.report_digest);

    let man1 = ExperimentReproducibilityManifest::load_json(&m1).unwrap();
    let man2 = ExperimentReproducibilityManifest::load_json(&m2).unwrap();
    assert_eq!(man1.deterministic_digest, man2.deterministic_digest);

    // 4. M7D / M8A artifacts remain untouched and valid.
    let m7d_val = Command::new(nullwake_bin())
        .args(["voynich", "validate-experiment", "--spec"])
        .arg(case_dir.join("experiments/exp_m7d_heldout_v1.locked.json"))
        .output()
        .unwrap();
    assert!(m7d_val.status.success());

    let m8a_val = Command::new(nullwake_bin())
        .args(["voynich", "validate-experiment", "--spec"])
        .arg(case_dir.join("experiments/exp_m8a_fixture_v2.draft.json"))
        .output()
        .unwrap();
    assert!(m8a_val.status.success());
}
