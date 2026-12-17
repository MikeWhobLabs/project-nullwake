//! M8C comparative generative experiment tests:
//! mechanical wheel transitions, budget enforcement, deterministic generation,
//! H2 lossless Latin cipher reversibility, Development-only fitting, model freeze
//! integrity, 6-stage execution, and independent verification + tamper rejection.

use std::path::PathBuf;

use nullwake_research::{
    HypothesisRegistry, LockedExperimentDefinition, OutcomeClassification, PartitionManifest,
    PartitionRole, VolatileExecutionInfo,
};
use nullwake_voynich::{
    fit_h1_wheel_candidates_on_dev, normalize_classical_latin, run_m8c_comparative_experiment,
    verify_m8c_comparative_bundle, DevelopmentValidationView, H1WheelConfig, H1WheelGenerator,
    H2VerboseCipherModel, LineResetMode, VoynichCorpusCatalog, VoynichError,
};

fn case002_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

fn research_dir() -> PathBuf {
    case002_dir().join("research_corpus")
}

#[test]
fn h1_wheel_transitions_line_resets_determinism_and_budget_enforcement() {
    // 1. Deterministic state transitions + wrap + carry + ResetPrefixRing
    let cfg = H1WheelConfig {
        candidate_id: "test-wheel".into(),
        model_version: "1.0.0".into(),
        ring_prefix: vec!["q".into(), "o".into(), "d".into()],
        ring_core: vec!["k".into(), "ch".into()],
        ring_suffix: vec!["y".into(), "in".into()],
        ring_mod: vec![],
        steps: [1, 0, 1, 0],
        coupled_carry: true,
        operator_nudge_prob_ppm: 0,
        line_reset_mode: LineResetMode::ResetPrefixRing,
        mod_period: 0,
        fallback_tokens_per_line: 6,
    };
    let mut g1 = H1WheelGenerator::new(cfg.clone(), 42).unwrap();
    let mut g2 = H1WheelGenerator::new(cfg.clone(), 42).unwrap();

    // First token on line triggers ResetPrefixRing -> idx[0] = 0 ("q")
    let t1_a = g1.next_token(0, 0);
    let t1_b = g2.next_token(0, 0);
    assert_eq!(t1_a, t1_b);
    assert!(t1_a.starts_with('q'));

    let out_a = H1WheelGenerator::new(cfg.clone(), 9)
        .unwrap()
        .generate_corpus(&[6, 7], 20, 4)
        .unwrap();
    let out_b = H1WheelGenerator::new(cfg, 9)
        .unwrap()
        .generate_corpus(&[6, 7], 20, 4)
        .unwrap();
    assert_eq!(out_a.doc.output_digest, out_b.doc.output_digest);

    // 2. Budget guards reject >12 slots/ring, >4 char slots, >44 total slots, >50% nudge.
    let mut bad_long_slot = H1WheelGenerator::new(
        H1WheelConfig {
            candidate_id: "ok".into(),
            model_version: "1.0.0".into(),
            ring_prefix: vec!["o".into(), "d".into()],
            ring_core: vec!["ke".into(), "ch".into()],
            ring_suffix: vec!["dy".into()],
            ring_mod: vec![],
            steps: [1, 1, 1, 0],
            coupled_carry: false,
            operator_nudge_prob_ppm: 0,
            line_reset_mode: LineResetMode::None,
            mod_period: 0,
            fallback_tokens_per_line: 6,
        },
        0,
    )
    .unwrap()
    .config;

    bad_long_slot.ring_core.push("qokeedy".into()); // 7 chars > 4 max!
    assert!(matches!(
        bad_long_slot.validate_budget(),
        Err(VoynichError::Validation(_))
    ));

    bad_long_slot.ring_core.pop();
    bad_long_slot.operator_nudge_prob_ppm = 600_000; // > 500_000 cap
    assert!(matches!(
        bad_long_slot.validate_budget(),
        Err(VoynichError::Validation(_))
    ));

    bad_long_slot.operator_nudge_prob_ppm = 0;
    bad_long_slot.ring_prefix = vec!["a".into(); 13]; // > 12 max per ring
    assert!(matches!(
        bad_long_slot.validate_budget(),
        Err(VoynichError::Validation(_))
    ));
}

#[test]
fn h2_verbose_cipher_is_losslessly_reversible_on_pliny_latin() {
    let dir = research_dir();
    let cat = VoynichCorpusCatalog::load_json(&dir.join("corpus_catalog_m8b_v1.json")).unwrap();
    let part =
        PartitionManifest::load_json(&dir.join("partitions/part_m8b_80f_quire_section_v1.json"))
            .unwrap();
    let view = DevelopmentValidationView::load(
        &cat,
        &part,
        &dir,
        &["W-ZL3B".into()],
        &["norm-eva-conservative-v1".into()],
    )
    .unwrap();
    let dev_doc = view
        .document(
            PartitionRole::Development,
            "W-ZL3B",
            "norm-eva-conservative-v1",
        )
        .unwrap();

    let h2 = H2VerboseCipherModel::build_on_dev(dev_doc, "SRC-PLINY", &"0".repeat(64)).unwrap();
    let raw_latin =
        std::fs::read_to_string(dir.join("controls/pliny_nh20_latin_excerpt.txt")).unwrap();
    let norm_words = normalize_classical_latin(&raw_latin);
    assert!(norm_words.len() >= 3000);

    let encoded = h2.encode_latin_words(&norm_words, 7).unwrap();
    let decoded = h2.decode_tokens(&encoded).unwrap();
    assert_eq!(decoded, norm_words);

    // Every candidate emitted by Dev grid satisfies complexity budget cleanly.
    for cfg in fit_h1_wheel_candidates_on_dev(dev_doc) {
        assert!(cfg.validate_budget().is_ok());
    }
}

#[test]
fn m8c_six_stage_comparative_experiment_runs_and_rejects_tampering() {
    let dir = research_dir();
    let cat = VoynichCorpusCatalog::load_json(&dir.join("corpus_catalog_m8b_v1.json")).unwrap();
    let part =
        PartitionManifest::load_json(&dir.join("partitions/part_m8b_80f_quire_section_v1.json"))
            .unwrap();
    let spec = LockedExperimentDefinition::load_json(
        &dir.join("experiments/exp_m8c_comparative_v1.locked.json"),
    )
    .unwrap();
    let hypotheses =
        HypothesisRegistry::load_json(&case002_dir().join("hypotheses/hypothesis_registry.json"))
            .unwrap();

    let v1 = VolatileExecutionInfo {
        executed_at_utc: "2026-12-16T19:50:00Z".into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        host_label: Some("HOST-A".into()),
        git_commit: None,
        tool_command: Some("m8c-test".into()),
    };
    let v2 = VolatileExecutionInfo {
        executed_at_utc: "2030-01-01T00:00:00Z".into(),
        os: "linux".into(),
        arch: "aarch64".into(),
        host_label: Some("HOST-B".into()),
        git_commit: Some("abc".into()),
        tool_command: Some("rerun".into()),
    };

    let (r1, m1) =
        run_m8c_comparative_experiment(&spec, &cat, &hypotheses, &part, &dir, v1).unwrap();
    let (r2, m2) =
        run_m8c_comparative_experiment(&spec, &cat, &hypotheses, &part, &dir, v2).unwrap();

    assert_eq!(r1.report_digest, r2.report_digest);
    assert_eq!(m1.deterministic_digest, m2.deterministic_digest);
    assert!(r1.stage_a_validation.all_generators_deterministic);
    assert!(r1.stage_a_validation.h1_budget_rejection_verified);
    assert!(r1.stage_a_validation.h2_lossless_reversibility_verified);
    assert!(r1.stage_a_validation.synthetic_discrimination_verified);
    assert_eq!(r1.stage_b_h1_search_results.len(), 6);
    assert_eq!(r1.stage_b_dev_comparisons.len(), 5);
    assert_eq!(r1.stage_c_val_comparisons.len(), 5);
    assert_eq!(r1.stage_e_cross_section_held_out.len(), 5);
    assert_eq!(r1.stage_d_frozen_model_digests.len(), 5);
    assert!(r1.h3_deferred_spec.deferred_in_m8c);
    assert_eq!(
        r1.outcome_classification,
        OutcomeClassification::Inconclusive
    );

    // Positive independent re-execution verification passes.
    verify_m8c_comparative_bundle(&spec, &cat, &hypotheses, &part, &dir, &r1, &m1).unwrap();

    // Tampered / forged report (even re-hashed consistently!) must be rejected by re-execution.
    let mut forged = r1.clone();
    forged.stage_e_cross_section_held_out[0].aggregate_distance_ppm = 1;
    let f_dig = forged.compute_digest().unwrap();
    forged.report_digest = Some(f_dig.clone());

    let mut forged_man = m1;
    forged_man
        .output_artifact_digests
        .insert("comparative_report".into(), f_dig);
    forged_man.deterministic_digest = None;
    forged_man = forged_man.with_deterministic_digest().unwrap();

    assert!(matches!(
        verify_m8c_comparative_bundle(&spec, &cat, &hypotheses, &part, &dir, &forged, &forged_man),
        Err(VoynichError::IntegrityMismatch(_))
    ));
}
