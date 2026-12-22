//! CLI end-to-end tests for M8E-A `check-m8e-corpus`, `bind-m8e-spec`,
//! `run-m8e-eval`, and `verify-m8e-eval`.

use std::path::PathBuf;
use std::process::Command;

use nullwake_research::ExperimentReproducibilityManifest;
use nullwake_voynich::M8eEvaluationReport;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn nullwake_bin() -> &'static str {
    env!("CARGO_BIN_EXE_nullwake")
}

#[test]
fn cli_m8e_check_run_verify_and_reject_tamper_and_exposure() {
    let root = workspace_root();
    let case_dir = root.join("cases/CASE-002-VOYNICH");
    let pkg_dir = case_dir.join("m8e_evaluator_package");
    let syn_dir = pkg_dir.join("synthetic_fixture");

    let pkg_path = pkg_dir.join("frozen_model_package.json");
    let exp_path = pkg_dir.join("evidence_exposure_inventory.json");
    let syn_spec = syn_dir.join("exp_m8e_synth_val_v1.locked.json");
    let syn_cat = syn_dir.join("corpus_catalog_synth_v1.json");
    let syn_part = syn_dir.join("part_synth_6f_3q_v1.json");

    // 1. check-m8e-corpus fails on synthetic without --allow-synthetic-fixture
    let rej_small = Command::new(nullwake_bin())
        .args(["voynich", "check-m8e-corpus", "--catalog"])
        .arg(&syn_cat)
        .args(["--partition"])
        .arg(&syn_part)
        .args(["--exposure-inventory"])
        .arg(&exp_path)
        .args(["--primary-witness", "W-SYNTH-P1"])
        .output()
        .unwrap();
    assert!(!rej_small.status.success());

    // 2. check-m8e-corpus rejects exposed M8B corpus
    let rc_dir = case_dir.join("research_corpus");
    let rej_m8b = Command::new(nullwake_bin())
        .args(["voynich", "check-m8e-corpus", "--catalog"])
        .arg(rc_dir.join("corpus_catalog_m8b_v1.json"))
        .args(["--partition"])
        .arg(rc_dir.join("partitions/part_m8b_80f_quire_section_v1.json"))
        .args(["--exposure-inventory"])
        .arg(&exp_path)
        .args(["--primary-witness", "W-ZL3B"])
        .output()
        .unwrap();
    assert!(!rej_m8b.status.success());

    // 3. check-m8e-corpus succeeds on synthetic fixture with --allow-synthetic-fixture
    let ok_chk = Command::new(nullwake_bin())
        .args(["voynich", "check-m8e-corpus", "--catalog"])
        .arg(&syn_cat)
        .args(["--partition"])
        .arg(&syn_part)
        .args(["--exposure-inventory"])
        .arg(&exp_path)
        .args([
            "--primary-witness",
            "W-SYNTH-P1",
            "--allow-synthetic-fixture",
        ])
        .output()
        .unwrap();
    assert!(
        ok_chk.status.success(),
        "{}",
        String::from_utf8_lossy(&ok_chk.stderr)
    );

    // 4. run-m8e-eval twice with different timestamps -> identical deterministic digests
    let tmp = tempfile::TempDir::new().unwrap();
    let r1 = tmp.path().join("m8e_rep_1.json");
    let m1 = tmp.path().join("m8e_man_1.json");
    let r2 = tmp.path().join("m8e_rep_2.json");
    let m2 = tmp.path().join("m8e_man_2.json");

    for (r, m, ts) in [
        (&r1, &m1, "2026-12-16T22:00:00Z"),
        (&r2, &m2, "2031-05-01T00:00:00Z"),
    ] {
        let out = Command::new(nullwake_bin())
            .args(["voynich", "run-m8e-eval", "--package"])
            .arg(&pkg_path)
            .args(["--exposure-inventory"])
            .arg(&exp_path)
            .args(["--spec"])
            .arg(&syn_spec)
            .args(["--catalog"])
            .arg(&syn_cat)
            .args(["--partition"])
            .arg(&syn_part)
            .args([
                "--primary-witness",
                "W-SYNTH-P1",
                "--allow-synthetic-fixture",
                "--report-out",
            ])
            .arg(r)
            .args(["--manifest-out"])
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

    let rep1 = M8eEvaluationReport::load_json(&r1).unwrap();
    let rep2 = M8eEvaluationReport::load_json(&r2).unwrap();
    assert_eq!(rep1.report_digest, rep2.report_digest);
    let man1 = ExperimentReproducibilityManifest::load_json(&m1).unwrap();
    let man2 = ExperimentReproducibilityManifest::load_json(&m2).unwrap();
    assert_eq!(man1.deterministic_digest, man2.deterministic_digest);

    // 5. verify-m8e-eval succeeds on stored report & manifest
    let ver_ok = Command::new(nullwake_bin())
        .args(["voynich", "verify-m8e-eval", "--package"])
        .arg(&pkg_path)
        .args(["--exposure-inventory"])
        .arg(&exp_path)
        .args(["--spec"])
        .arg(&syn_spec)
        .args(["--catalog"])
        .arg(&syn_cat)
        .args(["--partition"])
        .arg(&syn_part)
        .args([
            "--primary-witness",
            "W-SYNTH-P1",
            "--allow-synthetic-fixture",
            "--report",
        ])
        .arg(&r1)
        .args(["--manifest"])
        .arg(&m1)
        .output()
        .unwrap();
    assert!(
        ver_ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ver_ok.stderr)
    );

    // 6. verify-m8e-eval rejects tampered report even with recomputed report_digest
    let mut forged = rep1.clone();
    forged.aggregate_comparisons[0].aggregate_distance_ppm += 42;
    forged.report_digest = Some(forged.compute_digest().unwrap());
    let r_forged = tmp.path().join("m8e_rep_forged.json");
    forged.write_json(&r_forged).unwrap();

    let ver_fail = Command::new(nullwake_bin())
        .args(["voynich", "verify-m8e-eval", "--package"])
        .arg(&pkg_path)
        .args(["--exposure-inventory"])
        .arg(&exp_path)
        .args(["--spec"])
        .arg(&syn_spec)
        .args(["--catalog"])
        .arg(&syn_cat)
        .args(["--partition"])
        .arg(&syn_part)
        .args([
            "--primary-witness",
            "W-SYNTH-P1",
            "--allow-synthetic-fixture",
            "--report",
        ])
        .arg(&r_forged)
        .args(["--manifest"])
        .arg(&m1)
        .output()
        .unwrap();
    assert!(!ver_fail.status.success());

    // 7. bind-m8e-spec creates a ConfirmatoryHeldOut spec from the Exploratory protocol
    let bound_out = tmp.path().join("bound_m8e.locked.json");
    let bind_ok = Command::new(nullwake_bin())
        .args(["voynich", "bind-m8e-spec", "--protocol-spec"])
        .arg(pkg_dir.join("exp_m8e_independent_eval_v1.locked.json"))
        .args(["--catalog"])
        .arg(&syn_cat)
        .args(["--partition"])
        .arg(&syn_part)
        .args([
            "--primary-witness",
            "W-SYNTH-P1",
            "--experiment-id",
            "exp-m8e-cli-bound-v1",
            "--timestamp-utc",
            "2026-12-16T22:05:00Z",
            "--output",
        ])
        .arg(&bound_out)
        .output()
        .unwrap();
    assert!(
        bind_ok.status.success(),
        "{}",
        String::from_utf8_lossy(&bind_ok.stderr)
    );
}

#[test]
fn cli_m8e_build_package_reproduces_frozen_digest_and_guards_overwrite() {
    let root = workspace_root();
    let rc_dir = root.join("cases/CASE-002-VOYNICH/research_corpus");
    let tmp = tempfile::TempDir::new().unwrap();
    let out_path = tmp.path().join("frozen_model_package.json");

    // 1. Builds exact frozen package matching canonical digest & raw file SHA-256
    let ok = Command::new(nullwake_bin())
        .args(["voynich", "build-m8e-package", "--research-dir"])
        .arg(&rc_dir)
        .args(["--output"])
        .arg(&out_path)
        .args([
            "--expected-package-digest",
            "17f535f7af9bc8f4fa1b4965621882d00aa58355bd51ee4d124a6e76c7b412f8",
        ])
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let stdout = String::from_utf8_lossy(&ok.stdout);
    assert!(
        stdout.contains(
            "package_digest=17f535f7af9bc8f4fa1b4965621882d00aa58355bd51ee4d124a6e76c7b412f8"
        ),
        "unexpected stdout: {stdout}"
    );
    assert!(
        stdout.contains(
            "file_sha256=b603d2ea2bde24d6e583c48132cd8c0595ab2405b93fdd3211e3dee1f8ca35ef"
        ),
        "unexpected stdout: {stdout}"
    );

    // 2. Refuses overwrite without --overwrite
    let no_ov = Command::new(nullwake_bin())
        .args(["voynich", "build-m8e-package", "--research-dir"])
        .arg(&rc_dir)
        .args(["--output"])
        .arg(&out_path)
        .output()
        .unwrap();
    assert!(!no_ov.status.success());

    // 3. Succeeds with --overwrite
    let with_ov = Command::new(nullwake_bin())
        .args(["voynich", "build-m8e-package", "--research-dir"])
        .arg(&rc_dir)
        .args(["--output"])
        .arg(&out_path)
        .arg("--overwrite")
        .output()
        .unwrap();
    assert!(
        with_ov.status.success(),
        "{}",
        String::from_utf8_lossy(&with_ov.stderr)
    );

    // 4. Bogus expected digest fails cleanly and does NOT create output file
    let bad_path = tmp.path().join("should_not_exist.json");
    let bad = Command::new(nullwake_bin())
        .args(["voynich", "build-m8e-package", "--research-dir"])
        .arg(&rc_dir)
        .args(["--output"])
        .arg(&bad_path)
        .args([
            "--expected-package-digest",
            "0000000000000000000000000000000000000000000000000000000000000000",
        ])
        .output()
        .unwrap();
    assert!(!bad.status.success());
    assert!(!bad_path.exists());
}
