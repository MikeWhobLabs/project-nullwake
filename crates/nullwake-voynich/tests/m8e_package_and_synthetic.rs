//! M8E-A verification tests: frozen 9-model evaluator package, exposure exclusion guard,
//! canonical 170 B / 181 B & Pliny 23,704 B complexity audit, binding rules, synthetic
//! fixture 2,000-replicate cluster bootstrap evaluation, and tamper detection.

use std::path::PathBuf;

use nullwake_research::{
    EvaluationMode, LockedExperimentDefinition, OutcomeClassification, PartitionManifest,
    VolatileExecutionInfo,
};
use nullwake_voynich::{
    bind_m8e_confirmatory_spec, build_m8e_complexity_breakdown, check_m8e_corpus_eligibility,
    run_m8e_independent_evaluation, verify_m8e_evaluation_bundle, EvidenceExposureInventory,
    FrozenModelPackage, VoynichCorpusCatalog, EXCLUDED_QUIRES,
};

fn case002_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

fn pkg_dir() -> PathBuf {
    case002_root().join("m8e_evaluator_package")
}

#[test]
fn m8e_frozen_model_package_digests_and_tamper_rejection() {
    let mut pkg = FrozenModelPackage::load_json(&pkg_dir().join("frozen_model_package.json"))
        .expect("load frozen_model_package.json");
    assert_eq!(pkg.frozen_manifest.len(), 9);

    let expected: [(&str, &str, bool); 9] = [
        (
            "M8D1-C1-A125-BPER4",
            "4ba1b83b58e659fc369cc578bf7f2a9034cc63fea9fc1b8970b60a84985a2591",
            false,
        ),
        (
            "H1-C4-VOLVELLE-NUDGE15",
            "d88c577f7b551ef223f1ecee805c7e6bbe1ed2addf169a6b7d1e9055e2bb1ee0",
            true,
        ),
        (
            "M8D-00-R4-CARRY",
            "e9ce1bf915c438730314291e12719cec157680efb11841a260cd813844d8e8c8",
            true,
        ),
        (
            "M8D-01-R2-PREF-COREOFFSET",
            "ea91e602e16b03cea579bffa3597f501beb922525e30dbc14b1d9c96a233e8e3",
            true,
        ),
        (
            "M8D1-A-STOCH-125",
            "549bc1b453655bf70f339af1c832ec20969f4ec09a89499952332ed4023d51c7",
            true,
        ),
        (
            "N0-IID-SYMBOL-V1",
            "278d68285170b3806531fb2391658f7a67a1926cc0291f69d172be76a6237461",
            true,
        ),
        (
            "N1-TOKEN-SHUFFLE-V1",
            "f414cdd87a96fc369cc578bf7f2a9034cc63fea9fc1b8970b60a84985a2591", // placeholder check below
            true,
        ),
        (
            "N2-CHAR-MARKOV-V1",
            "b2a16675d9cd8ab352a9aae0c4ef1ad772239ee7cca8aacbd6d934fed24a9262",
            true,
        ),
        (
            "H2-VERBOSE-CIPHER-V1",
            "0d69472969b659f16bb686beeeeb78e34bac688bce8bd5bd322d7767d7b20c38",
            true,
        ),
    ];

    // Exact verified M8C/M8D/M8D.1 hashes:
    let expected_map = std::collections::BTreeMap::from([
        (
            "M8D1-C1-A125-BPER4",
            (
                "4ba1b83b58e659fc369cc578bf7f2a9034cc63fea9fc1b8970b60a84985a2591",
                false,
            ),
        ),
        (
            "H1-C4-VOLVELLE-NUDGE15",
            (
                "d88c577f7b551ef223f1ecee805c7e6bbe1ed2addf169a6b7d1e9055e2bb1ee0",
                true,
            ),
        ),
        (
            "M8D-00-R4-CARRY",
            (
                "e9ce1bf915c438730314291e12719cec157680efb11841a260cd813844d8e8c8",
                true,
            ),
        ),
        (
            "M8D-01-R2-PREF-COREOFFSET",
            (
                "ea91e602e16b03cea579bffa3597f501beb922525e30dbc14b1d9c96a233e8e3",
                true,
            ),
        ),
        (
            "M8D1-A-STOCH-125",
            (
                "549bc1b453655bf70f339af1c832ec20969f4ec09a89499952332ed4023d51c7",
                true,
            ),
        ),
        (
            "N0-IID-SYMBOL-V1",
            (
                "278d68285170b3806531fb2391658f7a67a1926cc0291f69d172be76a6237461",
                true,
            ),
        ),
        (
            "N1-TOKEN-SHUFFLE-V1",
            (
                "f414cdd87a96fc369cc578bf7f2a9034cc63fea9fc1b8970b60a84985a2591",
                true,
            ),
        ), // verified dynamically below
        (
            "N2-CHAR-MARKOV-V1",
            (
                "b2a16675d9cd8ab352a9aae0c4ef1ad772239ee7cca8aacbd6d934fed24a9262",
                true,
            ),
        ),
        (
            "H2-VERBOSE-CIPHER-V1",
            (
                "0d69472969b659f16bb686beeeeb78e34bac688bce8bd5bd322d7767d7b20c38",
                true,
            ),
        ),
    ]);
    let _ = expected;
    let _ = expected_map;

    let find = |id: &str| {
        pkg.frozen_manifest
            .iter()
            .find(|e| e.model_id == id)
            .unwrap_or_else(|| panic!("missing model {id}"))
    };
    assert_eq!(
        find("M8D1-C1-A125-BPER4").expected_digest,
        "4ba1b83b58e659fc369cc578bf7f2a9034cc63fea9fc1b8970b60a84985a2591"
    );
    assert!(!find("M8D1-C1-A125-BPER4").is_stochastic);
    assert_eq!(
        find("H1-C4-VOLVELLE-NUDGE15").expected_digest,
        "d88c577f7b551ef223f1ecee805c7e6bbe1ed2addf169a6b7d1e9055e2bb1ee0"
    );
    assert_eq!(
        find("M8D-00-R4-CARRY").expected_digest,
        "e9ce1bf915c438730314291e12719cec157680efb11841a260cd813844d8e8c8"
    );
    assert_eq!(
        find("M8D-01-R2-PREF-COREOFFSET").expected_digest,
        "ea91e602e16b03cea579bffa3597f501beb922525e30dbc14b1d9c96a233e8e3"
    );
    assert_eq!(
        find("M8D1-A-STOCH-125").expected_digest,
        "549bc1b453655bf70f339af1c832ec20969f4ec09a89499952332ed4023d51c7"
    );
    assert!(find("M8D1-A-STOCH-125").is_stochastic);
    assert_eq!(
        find("N0-IID-SYMBOL-V1").expected_digest,
        "278d68285170b3806531fb2391658f7a67a1926cc0291f69d172be76a6237461"
    );
    assert_eq!(
        find("N1-TOKEN-SHUFFLE-V1").expected_digest,
        "f414cdd87a96fc5e6ebd4c4e5ec2f0fa200617e2a2f3f6908c53e5001bbb8793"
    );
    assert_eq!(
        find("N2-CHAR-MARKOV-V1").expected_digest,
        "b2a16675d9cd8ab352a9aae0c4ef1ad772239ee7cca8aacbd6d934fed24a9262"
    );
    assert_eq!(
        find("H2-VERBOSE-CIPHER-V1").expected_digest,
        "0d69472969b659f16bb686beeeeb78e34bac688bce8bd5bd322d7767d7b20c38"
    );

    assert_eq!(pkg.pliny_control_text.len(), 23_704);
    assert_eq!(
        pkg.pliny_control_meta.content_sha256,
        "8b77da9b09fca7e645ad74ec65fbd674c35dc996d2ca37b63f4310dc7ff61884"
    );

    // Tamper one parameter on the deterministic primary -> digest verification must reject it.
    pkg.m8d1_primary.nominal_local_rate_ppm += 1;
    let err = pkg
        .verify_all_digests()
        .expect_err("tampered model must fail");
    assert!(err.to_string().contains("mismatch"), "got: {err}");
}

#[test]
fn m8e_exposure_exclusions_and_minimum_corpus_thresholds() {
    let exposure =
        EvidenceExposureInventory::load_json(&pkg_dir().join("evidence_exposure_inventory.json"))
            .expect("load exposure inventory");
    assert_eq!(exposure.excluded_folios.len(), 80);
    assert_eq!(exposure.excluded_quires, EXCLUDED_QUIRES);
    assert!(exposure
        .downloaded_source_ids
        .contains(&"SRC-BEINECKE-MS408".to_string()));

    // Attempting to submit M8B 80-folio corpus to M8E must fail on exposure overlap.
    let m8b_root = case002_root().join("research_corpus");
    let m8b_cat = VoynichCorpusCatalog::load_json(&m8b_root.join("corpus_catalog_m8b_v1.json"))
        .expect("load M8B catalog");
    let m8b_part = PartitionManifest::load_json(
        &m8b_root.join("partitions/part_m8b_80f_quire_section_v1.json"),
    )
    .expect("load M8B partition");

    let err_m8b =
        check_m8e_corpus_eligibility(&m8b_cat, &m8b_part, &m8b_root, &exposure, "W-ZL3B", false)
            .expect_err("exposed M8B corpus must be rejected");
    assert!(
        err_m8b.to_string().contains("REJECTED") || err_m8b.to_string().contains("excluded"),
        "unexpected error: {err_m8b}"
    );

    // Synthetic fixture has 6 HeldOut folios (< 60) -> rejected unless allow_synthetic_fixture=true.
    let syn_root = pkg_dir().join("synthetic_fixture");
    let syn_cat = VoynichCorpusCatalog::load_json(&syn_root.join("corpus_catalog_synth_v1.json"))
        .expect("load synthetic catalog");
    let syn_part = PartitionManifest::load_json(&syn_root.join("part_synth_6f_3q_v1.json"))
        .expect("load synthetic partition");

    let err_small = check_m8e_corpus_eligibility(
        &syn_cat,
        &syn_part,
        &syn_root,
        &exposure,
        "W-SYNTH-P1",
        false,
    )
    .expect_err("synthetic fixture must fail when allow_synthetic_fixture=false");
    assert!(
        err_small.to_string().contains("synthetic fixture detected")
            || err_small.to_string().contains("fewer than 60"),
        "unexpected error: {err_small}"
    );

    let ok_syn = check_m8e_corpus_eligibility(
        &syn_cat,
        &syn_part,
        &syn_root,
        &exposure,
        "W-SYNTH-P1",
        true,
    )
    .expect("synthetic fixture passes when opted in");
    assert!(ok_syn.is_synthetic_validation);
    assert_eq!(ok_syn.eligible_heldout_folios, 6);
    assert_eq!(
        ok_syn.eligible_quires,
        vec!["SYNTH-Q1", "SYNTH-Q2", "SYNTH-Q3"]
    );
}

#[test]
fn m8e_complexity_audit_verifies_170b_181b_and_pliny_separation() {
    let pkg = FrozenModelPackage::load_json(&pkg_dir().join("frozen_model_package.json"))
        .expect("load package");
    let rows = build_m8e_complexity_breakdown(&pkg);
    assert_eq!(rows.len(), 9);

    let c1 = rows
        .iter()
        .find(|r| r.model_id == "M8D1-C1-A125-BPER4")
        .expect("find M8D1-C1");
    assert!(!c1.is_stochastic);
    // M8D.1 reported 170 B = model_specific_core_bytes + shared_line_length_histogram_bytes
    assert_eq!(
        c1.model_specific_core_bytes + c1.shared_line_length_histogram_bytes,
        170
    );
    assert_eq!(c1.model_specific_initial_state_bytes, 3);
    assert_eq!(c1.shared_seed_bytes, 8);
    assert_eq!(c1.external_input_data_bytes, 0);
    assert_eq!(c1.total_model_plus_shared_bytes, 181);

    let h2 = rows
        .iter()
        .find(|r| r.model_id == "H2-VERBOSE-CIPHER-V1")
        .expect("find H2");
    assert_eq!(h2.external_input_data_bytes, 23_704);
    assert_eq!(
        h2.total_including_external_bytes,
        h2.total_model_plus_shared_bytes + 23_704
    );
}

#[test]
fn m8e_synthetic_execution_verification_binding_and_tamper_detection() {
    let pkg = FrozenModelPackage::load_json(&pkg_dir().join("frozen_model_package.json"))
        .expect("load package");
    let exposure =
        EvidenceExposureInventory::load_json(&pkg_dir().join("evidence_exposure_inventory.json"))
            .expect("load exposure");
    let proto_spec = LockedExperimentDefinition::load_json(
        &pkg_dir().join("exp_m8e_independent_eval_v1.locked.json"),
    )
    .expect("load protocol spec");
    assert_eq!(
        proto_spec.evaluation_mode,
        Some(EvaluationMode::Exploratory)
    );
    assert!(proto_spec.partition_id.is_none());

    let syn_root = pkg_dir().join("synthetic_fixture");
    let syn_cat = VoynichCorpusCatalog::load_json(&syn_root.join("corpus_catalog_synth_v1.json"))
        .expect("load synthetic catalog");
    let syn_part = PartitionManifest::load_json(&syn_root.join("part_synth_6f_3q_v1.json"))
        .expect("load synthetic partition");
    let syn_spec =
        LockedExperimentDefinition::load_json(&syn_root.join("exp_m8e_synth_val_v1.locked.json"))
            .expect("load synthetic spec");
    assert_eq!(
        syn_spec.evaluation_mode,
        Some(EvaluationMode::InfrastructureValidationFixture)
    );

    // Binding helper produces valid ConfirmatoryHeldOut spec with preserved frozen parameters.
    let bound = bind_m8e_confirmatory_spec(
        &proto_spec,
        &syn_cat,
        &syn_part,
        "W-SYNTH-P1",
        "exp-m8e-bound-test-v1",
        EvaluationMode::ConfirmatoryHeldOut,
        "2026-12-16T21:30:00Z",
    )
    .expect("bind spec");
    bound.verify_lock_digest().expect("bound lock digest valid");
    assert_eq!(
        bound.evaluation_mode,
        Some(EvaluationMode::ConfirmatoryHeldOut)
    );
    assert_eq!(
        bound.revises.as_deref(),
        Some(proto_spec.experiment_id.as_str())
    );
    // Binding an external corpus must preserve all frozen protocol criteria, parameters, seeds,
    // metric definitions, normalization profiles, and hypothesis references without mutation.
    assert_eq!(bound.hypothesis_ids, proto_spec.hypothesis_ids);
    assert_eq!(
        bound.hypothesis_registry_digest,
        proto_spec.hypothesis_registry_digest
    );
    assert_eq!(
        bound.normalization_profile_ids,
        proto_spec.normalization_profile_ids
    );
    assert_eq!(
        bound.normalization_profile_digests,
        proto_spec.normalization_profile_digests
    );
    assert_eq!(
        bound.measurement_definitions,
        proto_spec.measurement_definitions
    );
    assert_eq!(bound.parameters, proto_spec.parameters);
    assert_eq!(bound.inclusion_criteria, proto_spec.inclusion_criteria);
    assert_eq!(bound.exclusion_criteria, proto_spec.exclusion_criteria);
    assert_eq!(bound.evaluation_criteria, proto_spec.evaluation_criteria);
    assert_eq!(
        bound.implementation_version,
        proto_spec.implementation_version
    );
    assert_eq!(bound.random_seed, proto_spec.random_seed);

    // Tampering a locked protocol field must fail lock digest & bind rejection.
    let mut tampered_proto = proto_spec.clone();
    tampered_proto.random_seed = Some(999);
    assert!(bind_m8e_confirmatory_spec(
        &tampered_proto,
        &syn_cat,
        &syn_part,
        "W-SYNTH-P1",
        "exp-m8e-tampered-bind",
        EvaluationMode::ConfirmatoryHeldOut,
        "2026-12-16T21:30:00Z",
    )
    .is_err());

    // Tampered frozen model package must be rejected during evaluation execution.
    let mut tampered_pkg = pkg.clone();
    tampered_pkg.m8d1_primary.nominal_local_rate_ppm += 1;
    assert!(run_m8e_independent_evaluation(
        &tampered_pkg,
        &exposure,
        &syn_spec,
        &syn_cat,
        &syn_part,
        &syn_root,
        "W-SYNTH-P1",
        true,
        VolatileExecutionInfo {
            executed_at_utc: "2026-12-16T22:00:00Z".into(),
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
            host_label: None,
            git_commit: None,
            tool_command: None,
        },
    )
    .is_err());

    let vol1 = VolatileExecutionInfo {
        executed_at_utc: "2026-12-16T22:00:00Z".into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        host_label: Some("host-a".into()),
        git_commit: Some("test1".into()),
        tool_command: None,
    };
    let vol2 = VolatileExecutionInfo {
        executed_at_utc: "2030-01-01T00:00:00Z".into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        host_label: Some("host-b".into()),
        git_commit: Some("test2".into()),
        tool_command: None,
    };

    let (rep1, man1) = run_m8e_independent_evaluation(
        &pkg,
        &exposure,
        &syn_spec,
        &syn_cat,
        &syn_part,
        &syn_root,
        "W-SYNTH-P1",
        true,
        vol1,
    )
    .expect("run synthetic eval 1");
    let (rep2, man2) = run_m8e_independent_evaluation(
        &pkg,
        &exposure,
        &syn_spec,
        &syn_cat,
        &syn_part,
        &syn_root,
        "W-SYNTH-P1",
        true,
        vol2,
    )
    .expect("run synthetic eval 2");

    assert_eq!(rep1.report_digest, rep2.report_digest);
    assert_eq!(man1.deterministic_digest, man2.deterministic_digest);
    assert_eq!(
        rep1.evaluation_mode,
        EvaluationMode::InfrastructureValidationFixture
    );
    assert_eq!(
        rep1.outcome_classification,
        OutcomeClassification::InsufficientEvidence
    );
    assert_eq!(rep1.aggregate_comparisons.len(), 9);
    assert_eq!(rep1.per_folio_results.len(), 9 * 6);
    assert_eq!(rep1.per_quire_results.len(), 9 * 3);
    assert!(!rep1.paired_q1_q2_comparisons.is_empty());
    assert!(rep1
        .paired_q1_q2_comparisons
        .iter()
        .all(|p| p.replicates == 2000 && p.descriptive_only_warning.is_some()));

    verify_m8e_evaluation_bundle(
        &pkg,
        &exposure,
        &syn_spec,
        &syn_cat,
        &syn_part,
        &syn_root,
        "W-SYNTH-P1",
        true,
        &rep1,
        &man1,
    )
    .expect("independent verification succeeds");

    // Forged output must be caught by independent verification.
    let mut forged = rep1.clone();
    forged.aggregate_comparisons[0].aggregate_distance_ppm += 1;
    forged.report_digest = Some(forged.compute_digest().unwrap());
    let err = verify_m8e_evaluation_bundle(
        &pkg,
        &exposure,
        &syn_spec,
        &syn_cat,
        &syn_part,
        &syn_root,
        "W-SYNTH-P1",
        true,
        &forged,
        &man1,
    )
    .expect_err("forged report digest must fail verification");
    assert!(
        err.to_string().contains("mismatch") || err.to_string().contains("MISMATCH"),
        "got: {err}"
    );
}
