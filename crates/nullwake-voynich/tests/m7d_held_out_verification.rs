//! M7D held-out evaluation and independent verification tests for CASE-002.
//! Includes deterministic stability verification, 7-section auditable report
//! verification, and all 7 mandatory negative tamper/substitution tests (including
//! forged self-consistent re-hashed report/manifest rejection) in isolated tempdirs.

use std::path::{Path, PathBuf};

use nullwake_research::{
    CanonicalParamValue, CaseManifest, ExperimentLifecycleState, ExperimentReproducibilityManifest,
    HypothesisRegistry, LockedExperimentDefinition, OutcomeClassification, PartitionGroupingRule,
    PartitionItem, PartitionManifest, PartitionRole, VolatileExecutionInfo,
};
use nullwake_voynich::{
    run_held_out_experiment, validate_partition_against_corpus, verify_held_out_bundle, FolioId,
    HeldOutEvaluationReport, VoynichCorpusCatalog, VoynichError,
};
use tempfile::TempDir;

fn case002_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

struct CaseFixtureCopy {
    _temp: TempDir,
    case_root: PathBuf,
    catalog: VoynichCorpusCatalog,
    hypotheses: HypothesisRegistry,
    partition: PartitionManifest,
    spec: LockedExperimentDefinition,
    report: HeldOutEvaluationReport,
    manifest: ExperimentReproducibilityManifest,
}

impl CaseFixtureCopy {
    fn new() -> Self {
        let temp = TempDir::new().unwrap();
        let case_root = temp.path().join("CASE-002-VOYNICH");
        copy_dir_recursive(&case002_dir(), &case_root);

        let catalog =
            VoynichCorpusCatalog::load_json(&case_root.join("corpus_catalog.json")).unwrap();
        let hypotheses =
            HypothesisRegistry::load_json(&case_root.join("hypotheses/hypothesis_registry.json"))
                .unwrap();
        let partition =
            PartitionManifest::load_json(&case_root.join("partitions/part_m7d_6f_section_v1.json"))
                .unwrap();
        let spec = LockedExperimentDefinition::load_json(
            &case_root.join("experiments/exp_m7d_heldout_v1.locked.json"),
        )
        .unwrap();

        let volatile = VolatileExecutionInfo {
            executed_at_utc: "2026-12-16T18:00:00Z".into(),
            os: "windows".into(),
            arch: "x86_64".into(),
            host_label: Some("TEST-HOST".into()),
            git_commit: Some("1cf86ab".into()),
            tool_command: Some("m7d-test".into()),
        };

        let (report, manifest) = run_held_out_experiment(
            &spec,
            &catalog,
            &hypotheses,
            &partition,
            &case_root,
            volatile,
        )
        .unwrap();

        Self {
            _temp: temp,
            case_root,
            catalog,
            hypotheses,
            partition,
            spec,
            report,
            manifest,
        }
    }
}

#[test]
fn held_out_experiment_runs_deterministically_and_verifies_independently() {
    let fx = CaseFixtureCopy::new();

    // Case manifest stays consistent and validation summary checks out.
    let _cm = CaseManifest::load_json(&fx.case_root.join("case_manifest.json")).unwrap();
    let part_summary = validate_partition_against_corpus(&fx.partition, &fx.catalog).unwrap();
    assert!(part_summary.ok);
    assert_eq!(part_summary.total_folios, 6);

    // 7-section report assertions & conservative fixture classification.
    assert_eq!(
        fx.report.evaluation_results.outcome_classification,
        OutcomeClassification::InsufficientEvidence
    );
    assert!(fx.report.evaluation_results.is_validation_fixture_only);
    assert_eq!(fx.report.partition_overlap_check.dev_val_overlap_count, 0);
    assert_eq!(
        fx.report.partition_overlap_check.dev_held_out_overlap_count,
        0
    );
    assert_eq!(
        fx.report.partition_overlap_check.val_held_out_overlap_count,
        0
    );
    assert_eq!(
        fx.report.partition_overlap_check.cross_role_shared_sections,
        0
    );
    assert!(
        !fx.report
            .partition_overlap_check
            .cross_witness_folio_leakage_detected
    );

    // Verify all 3 partition roles were measured without folio leakage.
    assert_eq!(fx.report.direct_observations.len(), 3);
    assert_eq!(fx.report.normalization_dependent_measurements.len(), 3);
    assert_eq!(fx.report.interpretation_dependent_measurements.len(), 3);
    assert_eq!(fx.report.hypothesis_predictions.len(), 3);
    assert!(!fx.report.known_limitations.is_empty());
    assert!(!fx.report.unsupported_conclusions.is_empty());

    // HeldOut role must contain only f75r!
    let held_obs = &fx.report.direct_observations[&PartitionRole::HeldOut];
    for obs in held_obs.values() {
        assert_eq!(obs.folios, vec![FolioId::new("f75r").unwrap()]);
    }

    // Re-running with completely different volatile metadata produces identical deterministic digests.
    let other_volatile = VolatileExecutionInfo {
        executed_at_utc: "2030-01-01T00:00:00Z".into(),
        os: "linux".into(),
        arch: "aarch64".into(),
        host_label: Some("INDEPENDENT-VERIFIER".into()),
        git_commit: Some("other".into()),
        tool_command: Some("rerun".into()),
    };
    let (report2, manifest2) = run_held_out_experiment(
        &fx.spec,
        &fx.catalog,
        &fx.hypotheses,
        &fx.partition,
        &fx.case_root,
        other_volatile,
    )
    .unwrap();
    assert_eq!(fx.report.report_digest, report2.report_digest);
    assert_eq!(
        fx.manifest.deterministic_digest,
        manifest2.deterministic_digest
    );

    // Independent verifier accepts valid report + manifest even with differing volatile metadata.
    let verification = verify_held_out_bundle(
        &fx.spec,
        &fx.catalog,
        &fx.hypotheses,
        &fx.partition,
        &fx.case_root,
        &report2,
        &manifest2,
    )
    .unwrap();
    assert!(verification.verified);
    assert!(verification.volatile_metadata_ignored);
    assert_eq!(verification.verified_partitions, 3);
}

#[test]
fn partition_validation_rejects_mismatched_catalog_section_group_key() {
    let fx = CaseFixtureCopy::new();
    let mut bad_part = fx.partition.clone();
    bad_part
        .partitions
        .get_mut(&PartitionRole::HeldOut)
        .unwrap()[0]
        .group_key = "cosmological".into(); // f75r is biological in catalog, cosmological does not collide with dev/val
    bad_part = bad_part.with_digest().unwrap();

    assert!(matches!(
        validate_partition_against_corpus(&bad_part, &fx.catalog),
        Err(VoynichError::Validation(_))
    ));
}

#[test]
fn negative_1_input_bytes_tampered_fails_verification() {
    let fx = CaseFixtureCopy::new();
    let raw_path = fx
        .case_root
        .join("sources/raw/ZL3b-n_excerpt_m7b.ivtff.txt");
    let mut bytes = std::fs::read(&raw_path).unwrap();
    bytes.extend_from_slice(b"# tampered byte\n");
    std::fs::write(&raw_path, bytes).unwrap();

    let err = verify_held_out_bundle(
        &fx.spec,
        &fx.catalog,
        &fx.hypotheses,
        &fx.partition,
        &fx.case_root,
        &fx.report,
        &fx.manifest,
    )
    .unwrap_err();
    assert!(
        matches!(
            err,
            VoynichError::Validation(_) | VoynichError::IntegrityMismatch(_)
        ),
        "unexpected error: {err}"
    );
    assert!(err.to_string().contains("integrity"));
}

#[test]
fn negative_2_partition_membership_changed_fails_verification() {
    let fx = CaseFixtureCopy::new();
    let mut modified_part = fx.partition.clone();
    // Swap f76r from validation to held_out (still valid FolioLevel partition with fresh digest).
    modified_part.grouping_rule = PartitionGroupingRule::FolioLevel;
    modified_part
        .partitions
        .get_mut(&PartitionRole::Validation)
        .unwrap()
        .retain(|i| i.unit_id != "f76r");
    modified_part
        .partitions
        .get_mut(&PartitionRole::HeldOut)
        .unwrap()
        .push(PartitionItem {
            unit_id: "f76r".into(),
            group_key: "f76r".into(),
            witness_ids: vec!["W-ZL3B".into()],
            declared_groups: std::collections::BTreeMap::new(),
        });
    let re_digested = modified_part.with_digest().unwrap();

    let err = verify_held_out_bundle(
        &fx.spec,
        &fx.catalog,
        &fx.hypotheses,
        &re_digested,
        &fx.case_root,
        &fx.report,
        &fx.manifest,
    )
    .unwrap_err();
    assert!(matches!(err, VoynichError::IntegrityMismatch(_)));
}

#[test]
fn negative_3_experiment_parameters_changed_fails_verification() {
    let fx = CaseFixtureCopy::new();

    // Case A: parameter modified on locked spec directly -> lock digest mismatch.
    let mut bad_param_spec = fx.spec.clone();
    bad_param_spec.parameters.insert(
        "ngram_orders".into(),
        CanonicalParamValue::List(vec![CanonicalParamValue::Unsigned(2)]),
    );
    assert!(verify_held_out_bundle(
        &bad_param_spec,
        &fx.catalog,
        &fx.hypotheses,
        &fx.partition,
        &fx.case_root,
        &fx.report,
        &fx.manifest,
    )
    .is_err());

    // Case B: parameter modified cleanly and re-locked into a new spec -> output mismatch against stored bundle!
    let mut relocked = bad_param_spec
        .revise("exp-m7d-heldout-v2", "re-locked param change")
        .unwrap();
    relocked = relocked
        .register("reg", None, None)
        .unwrap()
        .lock("lock", None, None)
        .unwrap();
    let err = verify_held_out_bundle(
        &relocked,
        &fx.catalog,
        &fx.hypotheses,
        &fx.partition,
        &fx.case_root,
        &fx.report,
        &fx.manifest,
    )
    .unwrap_err();
    assert!(matches!(err, VoynichError::IntegrityMismatch(_)));
}

#[test]
fn negative_4_normalization_profile_changed_fails_verification() {
    let fx = CaseFixtureCopy::new();
    let mut altered_catalog = fx.catalog.clone();
    altered_catalog
        .normalization_profiles
        .get_mut("norm-eva-conservative-v1")
        .unwrap()
        .description = "silently modified normalization profile".into();

    let err = verify_held_out_bundle(
        &fx.spec,
        &altered_catalog,
        &fx.hypotheses,
        &fx.partition,
        &fx.case_root,
        &fx.report,
        &fx.manifest,
    )
    .unwrap_err();
    assert!(matches!(err, VoynichError::IntegrityMismatch(_)));
}

#[test]
fn negative_5_witness_substituted_fails_verification() {
    let fx = CaseFixtureCopy::new();
    // Overwrite W-IT2A raw witness bytes with W-ZL3B bytes on disk!
    let zl_bytes = std::fs::read(
        fx.case_root
            .join("sources/raw/ZL3b-n_excerpt_m7b.ivtff.txt"),
    )
    .unwrap();
    std::fs::write(
        fx.case_root
            .join("sources/raw/IT2a-n_excerpt_m7b.ivtff.txt"),
        zl_bytes,
    )
    .unwrap();

    let err = verify_held_out_bundle(
        &fx.spec,
        &fx.catalog,
        &fx.hypotheses,
        &fx.partition,
        &fx.case_root,
        &fx.report,
        &fx.manifest,
    )
    .unwrap_err();
    assert!(
        matches!(
            err,
            VoynichError::Validation(_) | VoynichError::IntegrityMismatch(_)
        ),
        "unexpected error: {err}"
    );
    assert!(err.to_string().contains("integrity"));
}

#[test]
fn negative_6_output_tampered_and_self_consistent_forgery_both_fail_verification() {
    let fx = CaseFixtureCopy::new();

    // Case A: Raw output tampering without updating report_digest -> immediate digest mismatch.
    let mut raw_tampered = fx.report.clone();
    raw_tampered.evaluation_results.outcome_classification =
        OutcomeClassification::SupportedWithinTestedConstraints;
    let err_a = verify_held_out_bundle(
        &fx.spec,
        &fx.catalog,
        &fx.hypotheses,
        &fx.partition,
        &fx.case_root,
        &raw_tampered,
        &fx.manifest,
    )
    .unwrap_err();
    assert!(matches!(err_a, VoynichError::IntegrityMismatch(_)));

    // Case B: Attacker modifies report outcome AND re-computes report_digest AND updates manifest
    // output_artifact_digests + manifest.deterministic_digest so all stored hashes look internally consistent.
    // Verification MUST STILL FAIL because verify_held_out_bundle re-executes and compares canonical outputs!
    let mut forged_report = raw_tampered;
    let forged_report_digest = forged_report.compute_digest().unwrap();
    forged_report.report_digest = Some(forged_report_digest.clone());

    let mut forged_manifest = fx.manifest.clone();
    forged_manifest
        .output_artifact_digests
        .insert("held_out_report".into(), forged_report_digest);
    forged_manifest.deterministic_digest = None;
    forged_manifest = forged_manifest.with_deterministic_digest().unwrap();

    let err_b = verify_held_out_bundle(
        &fx.spec,
        &fx.catalog,
        &fx.hypotheses,
        &fx.partition,
        &fx.case_root,
        &forged_report,
        &forged_manifest,
    )
    .unwrap_err();
    assert!(matches!(err_b, VoynichError::IntegrityMismatch(_)));
}

#[test]
fn negative_7_corrupted_lock_digest_fails_verification() {
    let fx = CaseFixtureCopy::new();
    let mut corrupted_spec = fx.spec.clone();
    corrupted_spec.lock_digest = Some("f".repeat(64));

    let err = verify_held_out_bundle(
        &corrupted_spec,
        &fx.catalog,
        &fx.hypotheses,
        &fx.partition,
        &fx.case_root,
        &fx.report,
        &fx.manifest,
    )
    .unwrap_err();
    assert!(matches!(err, VoynichError::Research(_)));
}

#[test]
fn ensure_locked_state_enforced() {
    let mut fx = CaseFixtureCopy::new();
    fx.spec.lifecycle_state = ExperimentLifecycleState::Draft;
    fx.spec.lock_digest = None;
    assert!(run_held_out_experiment(
        &fx.spec,
        &fx.catalog,
        &fx.hypotheses,
        &fx.partition,
        &fx.case_root,
        fx.manifest.volatile_metadata.clone(),
    )
    .is_err());
}
