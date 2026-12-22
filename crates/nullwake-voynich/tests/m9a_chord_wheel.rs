//! Integration tests for M9A Chord-Wheel grammar & 24-device formal enumeration.

use std::path::PathBuf;

use nullwake_research::{
    HypothesisRegistry, LockedExperimentDefinition, OutcomeClassification, PartitionManifest,
    PartitionRole, VolatileExecutionInfo,
};
use nullwake_voynich::{
    analyze_chord_wheel_state_space, default_m9a_hypothesis_registry,
    default_m9a_locked_experiment, enumerate_m9a_chord_wheel_suite,
    eval_protocol::subset_doc_for_role_partial_aware, run_m9a_chord_wheel_experiment,
    verify_m9a_chord_wheel_bundle, ChordWheelGenerator, ChordWheelTier, VoynichCorpusCatalog,
    MAX_M9A_CANDIDATE_BUDGET, MIN_M9A_THEO_VOCAB_GATE,
};

fn case002_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

#[test]
fn enumeration_budget_tier1_vocab_ceiling_and_determinism() {
    let rc_dir = case002_root().join("research_corpus");
    let catalog =
        VoynichCorpusCatalog::load_json(&rc_dir.join("corpus_catalog_m8b_v1.json")).unwrap();
    let partition =
        PartitionManifest::load_json(&rc_dir.join("partitions/part_m8b_80f_quire_section_v1.json"))
            .unwrap();
    let full_zl = catalog
        .normalize_witness(&rc_dir, "W-ZL3B", "norm-eva-conservative-v1")
        .unwrap();
    let dev_doc =
        subset_doc_for_role_partial_aware(&full_zl, &partition, PartitionRole::Development)
            .unwrap()
            .unwrap()
            .doc;

    let suite1 = enumerate_m9a_chord_wheel_suite(&dev_doc).unwrap();
    let suite2 = enumerate_m9a_chord_wheel_suite(&dev_doc).unwrap();
    assert_eq!(suite1.len(), MAX_M9A_CANDIDATE_BUDGET);
    assert_eq!(suite1, suite2);

    let mut t1_cnt = 0usize;
    let mut t2_cnt = 0usize;
    let mut t3_cnt = 0usize;
    for cw in &suite1 {
        cw.validate_budget().unwrap();
        let ss = analyze_chord_wheel_state_space(cw, 0).unwrap();
        match cw.tier {
            ChordWheelTier::Tier1SingleMask => {
                t1_cnt += 1;
                let max_cap = cw.base_core.len() * cw.cutouts.len();
                assert!(ss.distinct_producible_tokens_theoretical <= max_cap);
                assert!(ss.distinct_producible_tokens_theoretical <= 64);
                assert!(!ss.passes_state_space_gate);
            }
            ChordWheelTier::Tier2DualDisk => {
                t2_cnt += 1;
                assert!(ss.distinct_producible_tokens_theoretical <= 176);
                assert!(!ss.passes_state_space_gate);
            }
            ChordWheelTier::Tier3TripleDiskWindowed => {
                t3_cnt += 1;
                assert!(ss.distinct_producible_tokens_theoretical >= MIN_M9A_THEO_VOCAB_GATE);
            }
        }
    }
    assert_eq!(t1_cnt, 12);
    assert_eq!(t2_cnt, 12);
    assert_eq!(t3_cnt, 12);

    // Determinism check on a Tier-3 device
    let mut g1 = ChordWheelGenerator::new(suite1[24].clone(), 7).unwrap();
    let mut g2 = ChordWheelGenerator::new(suite1[24].clone(), 7).unwrap();
    let s1 = g1.generate_corpus(&[8, 7, 9], 20, 4).unwrap();
    let s2 = g2.generate_corpus(&[8, 7, 9], 20, 4).unwrap();
    assert_eq!(s1.doc.folios, s2.doc.folios);
}

#[test]
fn m9a_locked_artifacts_execute_verify_and_reject_tamper() {
    let case_dir = case002_root();
    let rc_dir = case_dir.join("research_corpus");
    let catalog =
        VoynichCorpusCatalog::load_json(&rc_dir.join("corpus_catalog_m8b_v1.json")).unwrap();
    let partition =
        PartitionManifest::load_json(&rc_dir.join("partitions/part_m8b_80f_quire_section_v1.json"))
            .unwrap();

    let hyp_disk =
        HypothesisRegistry::load_json(&case_dir.join("hypotheses/hypothesis_registry_m9a_v5.json"))
            .unwrap();
    let hyp_def = default_m9a_hypothesis_registry().unwrap();
    assert_eq!(
        hyp_disk.verify_embedded_digest().unwrap(),
        hyp_def.verify_embedded_digest().unwrap()
    );

    let spec_disk = LockedExperimentDefinition::load_json(
        &rc_dir.join("experiments/exp_m9a_chord_wheel_enum_v1.locked.json"),
    )
    .unwrap();
    let spec_def = default_m9a_locked_experiment(&catalog, &partition, &hyp_disk).unwrap();
    assert_eq!(
        spec_disk.verify_lock_digest().unwrap(),
        spec_def.verify_lock_digest().unwrap()
    );

    let vol = VolatileExecutionInfo {
        executed_at_utc: "test-run".into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        host_label: None,
        git_commit: None,
        tool_command: Some("cargo test m9a_chord_wheel".into()),
    };
    let (report, manifest) =
        run_m9a_chord_wheel_experiment(&spec_disk, &catalog, &hyp_disk, &partition, &rc_dir, vol)
            .unwrap();
    assert_eq!(report.enumerated_count, 36);
    assert_eq!(report.candidates.len(), 36);
    assert_eq!(
        report.outcome_classification,
        OutcomeClassification::Inconclusive
    );
    assert!(report.candidates.iter().any(|c| c.selected_tier3_finalist));
    assert!(report.candidates.iter().any(|c| c.best_tier2_dual_disk));
    assert!(report.candidates.iter().any(|c| c.best_tier1_single_mask));

    verify_m9a_chord_wheel_bundle(
        &spec_disk, &catalog, &hyp_disk, &partition, &rc_dir, &report, &manifest,
    )
    .unwrap();

    let mut forged = report.clone();
    forged.outcome_rationale = "forged".into();
    forged.report_digest = Some(forged.compute_digest().unwrap());
    assert!(verify_m9a_chord_wheel_bundle(
        &spec_disk, &catalog, &hyp_disk, &partition, &rc_dir, &forged, &manifest,
    )
    .is_err());
}
