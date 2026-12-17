//! CLI integration tests for M7C `nullwake voynich` hypothesis, experiment locking,
//! baseline execution, and report inspection commands.

use std::path::PathBuf;
use std::process::Command;

use nullwake_research::LockedExperimentDefinition;
use nullwake_voynich::VoynichBaselineReport;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_voynich_hypotheses_experiment_locking_baseline_and_report() {
    let root = workspace_root();
    let case_dir = root.join("cases/CASE-002-VOYNICH");
    let locked_spec_path = case_dir.join("experiments/exp_m7c_baseline_v1.locked.json");

    // 1. list-hypotheses
    let list_out = Command::new(nullwake_bin())
        .args(["voynich", "list-hypotheses", "--case-dir"])
        .arg(&case_dir)
        .output()
        .expect("list-hypotheses");
    assert!(
        list_out.status.success(),
        "{}",
        String::from_utf8_lossy(&list_out.stderr)
    );
    let list_stdout = String::from_utf8_lossy(&list_out.stdout);
    assert!(list_stdout.contains("H1-MECHANICAL-GENERATION"));
    assert!(list_stdout.contains("H2-ENCODED-NATURAL-LANGUAGE"));
    assert!(list_stdout.contains("H3-HYBRID-MIXED-SYSTEM"));

    // 2. inspect-hypothesis
    let insp_out = Command::new(nullwake_bin())
        .args([
            "voynich",
            "inspect-hypothesis",
            "--hypothesis",
            "H1-MECHANICAL-GENERATION",
            "--case-dir",
        ])
        .arg(&case_dir)
        .output()
        .expect("inspect-hypothesis");
    assert!(insp_out.status.success());
    let insp_json: serde_json::Value = serde_json::from_slice(&insp_out.stdout).unwrap();
    assert_eq!(insp_json["hypothesis_id"], "H1-MECHANICAL-GENERATION");

    // 3. validate-experiment on locked spec
    let val_out = Command::new(nullwake_bin())
        .args(["voynich", "validate-experiment", "--spec"])
        .arg(&locked_spec_path)
        .output()
        .expect("validate-experiment");
    assert!(val_out.status.success());
    let val_stdout = String::from_utf8_lossy(&val_out.stdout);
    assert!(val_stdout.contains("OK  experiment_id=exp-m7c-baseline-v1"));
    assert!(val_stdout.contains("locked=true"));

    // 4. lock-experiment from a Draft revision in tempdir & refuse overwrite
    let locked = LockedExperimentDefinition::load_json(&locked_spec_path).unwrap();
    let draft = locked.revise("exp-m7c-cli-draft", "CLI lock test").unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let draft_path = tmp.path().join("draft.json");
    let out_locked_path = tmp.path().join("locked.json");
    draft.write_json(&draft_path).unwrap();

    let lock_out = Command::new(nullwake_bin())
        .args(["voynich", "lock-experiment", "--spec"])
        .arg(&draft_path)
        .args(["--output"])
        .arg(&out_locked_path)
        .args(["--reason", "test CLI locking"])
        .output()
        .expect("lock-experiment");
    assert!(
        lock_out.status.success(),
        "{}",
        String::from_utf8_lossy(&lock_out.stderr)
    );
    assert!(out_locked_path.is_file());

    // Attempting to overwrite an existing locked file must fail.
    let lock_overwrite = Command::new(nullwake_bin())
        .args(["voynich", "lock-experiment", "--spec"])
        .arg(&draft_path)
        .args(["--output"])
        .arg(&out_locked_path)
        .args(["--reason", "attempt overwrite"])
        .output()
        .expect("lock-experiment overwrite");
    assert!(!lock_overwrite.status.success());

    // 5. run-baseline & inspect-report
    let report_path = tmp.path().join("baseline_report.json");
    let run_out = Command::new(nullwake_bin())
        .args(["voynich", "run-baseline", "--spec"])
        .arg(&locked_spec_path)
        .args(["--case-dir"])
        .arg(&case_dir)
        .args(["--output"])
        .arg(&report_path)
        .output()
        .expect("run-baseline");
    assert!(
        run_out.status.success(),
        "{}",
        String::from_utf8_lossy(&run_out.stderr)
    );
    let run_stdout = String::from_utf8_lossy(&run_out.stdout);
    assert!(run_stdout.contains("OK  experiment_id=exp-m7c-baseline-v1"));
    assert!(run_stdout.contains("baselines=7"));

    let insp_rep = Command::new(nullwake_bin())
        .args(["voynich", "inspect-report", "--report"])
        .arg(&report_path)
        .output()
        .expect("inspect-report");
    assert!(insp_rep.status.success());
    let parsed_rep: VoynichBaselineReport = serde_json::from_slice(&insp_rep.stdout).unwrap();
    parsed_rep.verify_digest().unwrap();
}

#[test]
fn cli_m7a_and_m7b_commands_remain_intact() {
    let root = workspace_root();
    let case_out = Command::new(nullwake_bin())
        .args(["case", "validate", "--manifest"])
        .arg(root.join("cases/CASE-002-VOYNICH/case_manifest.json"))
        .output()
        .expect("case validate");
    assert!(
        case_out.status.success(),
        "{}",
        String::from_utf8_lossy(&case_out.stderr)
    );

    let corp_out = Command::new(nullwake_bin())
        .args(["voynich", "validate-corpus", "--case-dir"])
        .arg(root.join("cases/CASE-002-VOYNICH"))
        .output()
        .expect("validate-corpus");
    assert!(
        corp_out.status.success(),
        "{}",
        String::from_utf8_lossy(&corp_out.stderr)
    );
}
