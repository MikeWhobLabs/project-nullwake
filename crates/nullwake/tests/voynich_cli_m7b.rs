//! CLI integration tests for M7B `nullwake voynich` commands and backward compatibility.

use std::path::PathBuf;
use std::process::Command;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_voynich_sources_witness_validate_provenance_and_normalize() {
    let root = workspace_root();
    let case_dir = root.join("cases/CASE-002-VOYNICH");

    let list_out = Command::new(nullwake_bin())
        .args(["voynich", "list-sources", "--case-dir"])
        .arg(&case_dir)
        .output()
        .expect("list-sources");
    assert!(
        list_out.status.success(),
        "{}",
        String::from_utf8_lossy(&list_out.stderr)
    );
    let list_stdout = String::from_utf8_lossy(&list_out.stdout);
    assert!(list_stdout.contains("SRC-BEINECKE-MS408"));
    assert!(list_stdout.contains("SRC-VOYNICHNU-ZL3B"));
    assert!(list_stdout.contains("SRC-VOYNICHNU-IT2A"));
    assert!(list_stdout.contains("SRC-VOYNICHNU-VT0E"));
    assert!(list_stdout.contains("SRC-VOYNICHNU-CD2A"));

    let insp_out = Command::new(nullwake_bin())
        .args([
            "voynich",
            "inspect-witness",
            "--witness",
            "W-VT0E",
            "--case-dir",
        ])
        .arg(&case_dir)
        .output()
        .expect("inspect-witness");
    assert!(insp_out.status.success());
    let insp_json: serde_json::Value = serde_json::from_slice(&insp_out.stdout).unwrap();
    assert_eq!(insp_json["witness_id"], "W-VT0E");
    assert_eq!(
        insp_json["lineage"]["independence_kind"],
        "derived_from_single_witness"
    );

    let val_out = Command::new(nullwake_bin())
        .args(["voynich", "validate-corpus", "--case-dir"])
        .arg(&case_dir)
        .output()
        .expect("validate-corpus");
    assert!(
        val_out.status.success(),
        "{}",
        String::from_utf8_lossy(&val_out.stderr)
    );
    let val_stdout = String::from_utf8_lossy(&val_out.stdout);
    assert!(val_stdout.contains("OK  corpus_id=VOYNICH-M7B-PILOT-6F"));
    assert!(val_stdout.contains("witnesses=4"));

    let prov_out = Command::new(nullwake_bin())
        .args(["voynich", "provenance", "--case-dir"])
        .arg(&case_dir)
        .output()
        .expect("provenance");
    assert!(prov_out.status.success());
    let prov_json: serde_json::Value = serde_json::from_slice(&prov_out.stdout).unwrap();
    assert_eq!(prov_json["corpus_id"], "VOYNICH-M7B-PILOT-6F");
    assert!(!prov_json["pairwise_independence"]
        .as_array()
        .unwrap()
        .is_empty());

    let tmp = tempfile::tempdir().unwrap();
    let norm_out_path = tmp.path().join("zl3b_norm.json");
    let norm_out = Command::new(nullwake_bin())
        .args([
            "voynich",
            "normalize",
            "--witness",
            "W-ZL3B",
            "--profile",
            "norm-eva-conservative-v1",
            "--case-dir",
        ])
        .arg(&case_dir)
        .args(["--output"])
        .arg(&norm_out_path)
        .output()
        .expect("normalize");
    assert!(
        norm_out.status.success(),
        "{}",
        String::from_utf8_lossy(&norm_out.stderr)
    );
    assert!(norm_out_path.is_file());
    let norm_stdout = String::from_utf8_lossy(&norm_out.stdout);
    assert!(norm_stdout.contains("OK  witness=W-ZL3B profile=norm-eva-conservative-v1"));
}

#[test]
fn cli_m7a_case_commands_remain_intact_after_m7b() {
    let root = workspace_root();
    let out = Command::new(nullwake_bin())
        .args(["case", "validate", "--manifest"])
        .arg(root.join("cases/CASE-002-VOYNICH/case_manifest.json"))
        .output()
        .expect("case validate");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.starts_with("OK  case_id=CASE-002-VOYNICH"));
    assert!(stdout.contains("embedded_digest=true"));
}
