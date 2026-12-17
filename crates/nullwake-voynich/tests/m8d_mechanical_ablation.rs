//! M8D controlled 2×2 mechanical ablation, periodicity, complexity accounting,
//! factorial contrast, matched-size vocabulary, and independent verification tests.

use std::path::PathBuf;

use nullwake_research::{
    HypothesisRegistry, LockedExperimentDefinition, OutcomeClassification, PartitionManifest,
    PartitionRole, VolatileExecutionInfo,
};
use nullwake_voynich::{
    analyze_state_space_and_periodicity, compute_matched_vocab_comparison,
    fit_h1_wheel_candidates_on_dev, run_m8d_ablation_experiment, verify_m8d_ablation_bundle,
    AdvancementRule, BoundaryResetRule, DevelopmentValidationView, FactorialCell,
    FactorialEffectContrasts, H1WheelGenerator, M8dWheelConfig, M8dWheelGenerator,
    VoynichCorpusCatalog, VoynichError, MATCHED_FIXED_VOCAB_WINDOW,
};

fn case002_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

fn research_dir() -> PathBuf {
    case002_dir().join("research_corpus")
}

#[test]
fn m8d_factorial_rules_isolation_periodicity_and_budget_guards() {
    // 1. All 4 single-ring rules mutate strictly 1 ring per non-wrap token (0 on inactive rings)
    let base_alt = M8dWheelConfig {
        candidate_id: "TEST-ALT".into(),
        model_version: "1.0.0".into(),
        cell: FactorialCell::M8d10,
        ring_prefix: vec!["q".into(), "o".into(), "d".into()],
        ring_core: vec!["k".into(), "t".into(), "ch".into()],
        ring_suffix: vec!["y".into(), "n".into(), "l".into()],
        ring_mod: vec![],
        advancement_rule: AdvancementRule::SingleRingAlternating {
            ring_order: vec![2, 0, 1],
            step: 1,
        },
        boundary_reset_rule: BoundaryResetRule::None,
        operator_nudge_prob_ppm: 0,
        mod_period: 0,
        fallback_tokens_per_line: 8,
    };
    let mut g_alt = M8dWheelGenerator::new(base_alt.clone(), 0).unwrap();
    for step in 0..9 {
        let before = g_alt.current_indices();
        let _ = g_alt.next_token(step % 8, step);
        let after = g_alt.current_indices();
        let changed: usize = (0..3).filter(|&k| before[k] != after[k]).count();
        assert_eq!(
            changed, 1,
            "SingleRingAlternating must mutate strictly 1 ring"
        );
    }

    // FixedSchedule, CarryOdometer, PeriodicCore also validate & generate cleanly
    for (id, rule) in [
        (
            "TEST-SCHED",
            AdvancementRule::SingleRingFixedSchedule {
                schedule: vec![2, 0, 2, 1],
                step: 1,
            },
        ),
        ("TEST-ODO", AdvancementRule::SingleRingCarryOdometer),
        (
            "TEST-PER",
            AdvancementRule::SingleRingPeriodicCore {
                affix_order: [2, 0],
                core_period: 4,
            },
        ),
    ] {
        let mut cfg = base_alt.clone();
        cfg.candidate_id = id.into();
        cfg.advancement_rule = rule;
        cfg.validate_budget().unwrap();
        let mut g = M8dWheelGenerator::new(cfg, 7).unwrap();
        let slice = g.generate_corpus(&[6, 7], 16, 4).unwrap();
        assert_eq!(slice.doc.total_lines, 16);
    }

    // 2. All 4 boundary reset rules fire strictly when pos_in_line == 0
    for (cid, brule) in [
        ("BND-0", BoundaryResetRule::ResetPrefixToZero),
        (
            "BND-CO",
            BoundaryResetRule::ResetPrefixWithCoreOffset {
                prefix_slot: 0,
                core_offset: 1,
            },
        ),
        (
            "BND-PS",
            BoundaryResetRule::ResetPrefixAndSuffixToFixed {
                prefix_slot: 0,
                suffix_slot: 0,
            },
        ),
        (
            "BND-ALL",
            BoundaryResetRule::ResetAllToFixed { slots: [0, 0, 0] },
        ),
    ] {
        let mut cfg = base_alt.clone();
        cfg.candidate_id = cid.into();
        cfg.cell = FactorialCell::M8d11;
        cfg.boundary_reset_rule = brule.clone();
        cfg.validate_budget().unwrap();
        let mut g = M8dWheelGenerator::new(cfg, 3).unwrap();
        g.set_indices_for_analysis([2, 1, 2, 0]);
        let tok0 = g.next_token(0, 0);
        assert!(
            tok0.starts_with('q'),
            "{cid} failed line-start prefix reset"
        );
    }

    // 3. Periodicity analyzer detects short cycle on deterministic ResetAllToFixed
    let reset_all = M8dWheelConfig {
        candidate_id: "PERIODIC-SHORT".into(),
        cell: FactorialCell::M8d01,
        advancement_rule: AdvancementRule::SimultaneousFixed {
            steps: [1, 1, 1, 0],
            coupled_carry: false,
        },
        boundary_reset_rule: BoundaryResetRule::ResetAllToFixed { slots: [0, 0, 0] },
        ..base_alt.clone()
    };
    let rec = analyze_state_space_and_periodicity(&reset_all, 0).unwrap();
    assert!(rec.short_cycle_detected);
    assert_eq!(rec.deterministic_cycle_length, 8);
    assert_eq!(rec.mean_transition_out_degree_milli, 1000);

    // Non-reset alternating exceeds ResetAllToFixed cycle, and coprime >200-state machine avoids short cycles
    let rec_alt = analyze_state_space_and_periodicity(&base_alt, 0).unwrap();
    assert!(rec_alt.deterministic_cycle_length > rec.deterministic_cycle_length);

    let coprime_alt = M8dWheelConfig {
        candidate_id: "ALT-LONG-CYCLE".into(),
        ring_prefix: vec![
            "q".into(),
            "o".into(),
            "d".into(),
            "y".into(),
            "s".into(),
            "l".into(),
            "k".into(),
        ],
        ring_core: vec!["k".into(), "t".into(), "ch".into(), "sh".into(), "p".into()],
        ring_suffix: vec![
            "y".into(),
            "n".into(),
            "l".into(),
            "r".into(),
            "m".into(),
            "d".into(),
            "s".into(),
            "e".into(),
            "o".into(),
        ],
        ..base_alt.clone()
    };
    let rec_long = analyze_state_space_and_periodicity(&coprime_alt, 0).unwrap();
    assert!(!rec_long.short_cycle_detected);
    assert!(rec_long.deterministic_cycle_length >= 315);

    let mut nudged = base_alt.clone();
    nudged.operator_nudge_prob_ppm = 150_000;
    let rec_nudge = analyze_state_space_and_periodicity(&nudged, 0).unwrap();
    assert_eq!(rec_nudge.mean_transition_out_degree_milli, 2000);

    // 4. Budget & factorial isolation rejection checks
    let mut wrong_a = base_alt.clone();
    wrong_a.cell = FactorialCell::M8d00;
    assert!(matches!(
        wrong_a.validate_budget(),
        Err(VoynichError::Validation(_))
    ));

    let mut wrong_b = base_alt.clone();
    wrong_b.boundary_reset_rule = BoundaryResetRule::ResetPrefixToZero; // expects M8d11
    assert!(matches!(
        wrong_b.validate_budget(),
        Err(VoynichError::Validation(_))
    ));

    let mut over_slots = base_alt;
    over_slots.ring_prefix = vec!["a".into(); 13];
    assert!(matches!(
        over_slots.validate_budget(),
        Err(VoynichError::Validation(_))
    ));
}

#[test]
fn m8d_00_reproduces_m8c_bit_for_bit_and_contrasts_and_matched_vocab_work() {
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
    let val_doc = view
        .document(
            PartitionRole::Validation,
            "W-ZL3B",
            "norm-eva-conservative-v1",
        )
        .unwrap();

    // Verify M8D-00 matches M8C H1-C4-VOLVELLE-NUDGE15 bit-for-bit
    let cands = fit_h1_wheel_candidates_on_dev(dev_doc);
    let c4 = cands
        .into_iter()
        .find(|c| c.candidate_id == "H1-C4-VOLVELLE-NUDGE15")
        .unwrap();
    let line_lens = vec![7, 8, 9, 10];
    let s_m8c = H1WheelGenerator::new(c4.clone(), 0)
        .unwrap()
        .generate_corpus(&line_lens, 400, 20)
        .unwrap();
    let cfg_m8d = M8dWheelConfig::from_m8c(&c4, FactorialCell::M8d00, "H1-C4-VOLVELLE-NUDGE15");
    let s_m8d = M8dWheelGenerator::new(cfg_m8d, 0)
        .unwrap()
        .generate_corpus(&line_lens, 400, 20)
        .unwrap();
    assert_eq!(s_m8c.doc.output_digest, s_m8d.doc.output_digest);

    // Matched-size TTR/hapax comparison uses exact min prefix & 1991 window
    let mv = compute_matched_vocab_comparison("H1-C4", "Val", &s_m8d.doc, val_doc);
    assert_eq!(mv.raw_target_tokens, MATCHED_FIXED_VOCAB_WINDOW);
    assert_eq!(mv.matched_window_n, MATCHED_FIXED_VOCAB_WINDOW);
    assert!(mv.fixed_1991_model_ttr_ppm.is_some());
    assert_eq!(mv.fixed_1991_target_ttr_ppm, Some(mv.raw_target_ttr_ppm));

    // Exact 2x2 factorial main effects & interaction contrast arithmetic
    let fx = FactorialEffectContrasts::from_cells("Dev", "det", "test_metric", 10, 30, 20, 60);
    // Main A = ((30-10) + (60-20))/2 = 30
    // Main B = ((20-10) + (60-30))/2 = 20
    // Interaction = (60-30) - (20-10) = 20
    assert_eq!(fx.main_effect_a_single_ring, 30);
    assert_eq!(fx.main_effect_b_boundary_reset, 20);
    assert_eq!(fx.interaction_ab, 20);
}

#[test]
fn m8d_full_ablation_runs_verifies_on_disk_and_rejects_tampering() {
    let case_dir = case002_dir();
    let dir = research_dir();
    let cat = VoynichCorpusCatalog::load_json(&dir.join("corpus_catalog_m8b_v1.json")).unwrap();
    let hyp =
        HypothesisRegistry::load_json(&case_dir.join("hypotheses/hypothesis_registry_m8d_v2.json"))
            .unwrap();
    let part =
        PartitionManifest::load_json(&dir.join("partitions/part_m8b_80f_quire_section_v1.json"))
            .unwrap();
    let spec = LockedExperimentDefinition::load_json(
        &dir.join("experiments/exp_m8d_ablation_v1.locked.json"),
    )
    .unwrap();

    // Registered M8D digests match expected locked files cleanly
    assert_eq!(
        hyp.verify_embedded_digest().unwrap(),
        "a6ffe7f9c3c413d6b703cff3c7edd2942f8737660746978b554dd73301ea7494"
    );
    assert_eq!(
        spec.verify_lock_digest().unwrap(),
        "53d404a9e302df0714b980211aea5ade259df3cbea40151825811cc85bc64604"
    );

    let (rep, man) = run_m8d_ablation_experiment(
        &spec,
        &cat,
        &hyp,
        &part,
        &dir,
        VolatileExecutionInfo {
            executed_at_utc: "2026-12-16T20:20:00Z".into(),
            os: "test".into(),
            arch: "test".into(),
            host_label: None,
            git_commit: None,
            tool_command: None,
        },
    )
    .unwrap();

    assert!(rep.stage_a_m8c_reproduction.exact_bit_for_bit_match);
    assert!(
        rep.stage_b_synthetic_tests
            .single_ring_only_mutates_one_ring_verified
    );
    assert!(
        rep.stage_b_synthetic_tests
            .boundary_reset_applies_only_at_line_start_verified
    );
    assert!(
        rep.stage_b_synthetic_tests
            .reset_all_short_cycle_detected_verified
    );
    assert!(
        rep.stage_b_synthetic_tests
            .budget_and_factor_isolation_rejection_verified
    );
    assert_eq!(rep.stage_d_refit_search_log.len(), 16);
    assert_eq!(rep.stage_d_selected_configs.len(), 4);
    assert_eq!(rep.stage_e_validation_comparisons.len(), 4);
    assert_eq!(rep.stage_g_heldout_q13_comparisons.len(), 4);
    assert_eq!(
        rep.outcome_classification,
        OutcomeClassification::Inconclusive
    );
    assert!(rep.h3_deferred_spec.deferred_in_m8c);

    // Authentic independent verification succeeds
    verify_m8d_ablation_bundle(&spec, &cat, &hyp, &part, &dir, &rep, &man).unwrap();

    // Tamper 1: alter reported metric even with self-consistent recomputed digest -> rejected!
    let mut forged_rep = rep.clone();
    forged_rep.stage_e_validation_comparisons[0]
        .comparison
        .aggregate_distance_ppm = 1;
    let forged_dig = forged_rep.compute_digest().unwrap();
    forged_rep.report_digest = Some(forged_dig);
    assert!(matches!(
        verify_m8d_ablation_bundle(&spec, &cat, &hyp, &part, &dir, &forged_rep, &man),
        Err(VoynichError::IntegrityMismatch(_))
    ));

    // Tamper 2: alter locked spec digest -> rejected!
    let mut bad_spec = spec.clone();
    bad_spec.lock_digest = Some("0".repeat(64));
    assert!(verify_m8d_ablation_bundle(&bad_spec, &cat, &hyp, &part, &dir, &rep, &man).is_err());
}
