//! M8D.1 mechanical dose-response, intermittent scheduling, state-space
//! accounting, budget enforcement, model freezing, and independent verification tests.

use std::path::PathBuf;

use nullwake_research::{
    HypothesisRegistry, LockedExperimentDefinition, OutcomeClassification, PartitionManifest,
    PartitionRole, VolatileExecutionInfo,
};
use nullwake_voynich::{
    analyze_dose_state_space, build_m8d1_dose_response_suite, fit_h1_wheel_candidates_on_dev,
    run_m8d1_dose_response_experiment, verify_m8d1_dose_response_bundle, DevelopmentValidationView,
    DoseArm, DoseConfig, DoseGenerator, GradedBoundaryRule, IntermittentLocalRule,
    VoynichCorpusCatalog, VoynichError, MAX_M8D1_CANDIDATE_BUDGET,
};

fn case002_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

fn research_dir() -> PathBuf {
    case002_dir().join("research_corpus")
}

#[test]
fn m8d1_intermittent_schedules_state_space_and_budget_enforcement() {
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
    let c4 = fit_h1_wheel_candidates_on_dev(dev_doc)
        .into_iter()
        .find(|c| c.candidate_id == "H1-C4-VOLVELLE-NUDGE15")
        .unwrap();

    // 1. Bounded suite count strictly <= MAX_M8D1_CANDIDATE_BUDGET (18)
    let suite = build_m8d1_dose_response_suite(dev_doc, &c4).unwrap();
    assert_eq!(suite.len(), MAX_M8D1_CANDIDATE_BUDGET);

    // Exactly 17 deterministic + 1 segregated stochastic
    let det_cnt = suite.iter().filter(|c| !c.is_stochastic).count();
    let stoch_cnt = suite.iter().filter(|c| c.is_stochastic).count();
    assert_eq!(det_cnt, 17);
    assert_eq!(stoch_cnt, 1);

    // 2. Intermittent local scheduling fires cleanly at exact period & carry-trigger notch
    let p4 = suite
        .iter()
        .find(|c| c.candidate_id == "M8D1-A-250")
        .unwrap()
        .clone();
    let mut g = DoseGenerator::new(p4.clone(), 0).unwrap();
    let (slice_a, local_cnt) = g.generate_corpus(&[8], 40, 2).unwrap();
    // 40 lines * 8 = 320 tokens; period=4 -> exactly 80 local steps
    assert_eq!(local_cnt, 80);

    // Deterministic execution reproduces bit-for-bit
    let mut g2 = DoseGenerator::new(p4, 0).unwrap();
    let (slice_b, _) = g2.generate_corpus(&[8], 40, 2).unwrap();
    assert_eq!(slice_a.doc.output_digest, slice_b.doc.output_digest);

    // Carry-triggered notch fires whenever suffix index == 8 (9th slot) without external counter
    let carry = suite
        .iter()
        .find(|c| c.candidate_id == "M8D1-A-CARRY-TRIG")
        .unwrap()
        .clone();
    let mut gc = DoseGenerator::new(carry.clone(), 0).unwrap();
    let (_, carry_hits) = gc.generate_corpus(&[8], 45, 2).unwrap();
    assert!(carry_hits > 0 && carry_hits < 360);

    // 3. State-space accounting distinguishes mathematical reachability vs stochastic None
    let ss_det = analyze_dose_state_space(&carry, 0).unwrap();
    assert!(ss_det.mathematically_reachable_ring_states.is_some());
    assert_eq!(ss_det.auxiliary_counter_states, 1);

    let stoch = suite
        .iter()
        .find(|c| c.candidate_id == "M8D1-A-STOCH-125")
        .unwrap();
    let ss_stoch = analyze_dose_state_space(stoch, 0).unwrap();
    assert!(ss_stoch.is_stochastic);
    assert!(ss_stoch.mathematically_reachable_ring_states.is_none());
    assert!(ss_stoch.empirically_visited_ring_states_2500 > 0);
    assert!(!ss_stoch.passes_state_space_gate);

    // 4. Budget guards reject mismatching stochastic flag, >44 slots, invalid sub-arc
    let mut bad_stoch = DoseConfig {
        is_stochastic: false, // mismatch!
        ..stoch.clone()
    };
    assert!(matches!(
        bad_stoch.validate_budget(),
        Err(VoynichError::Validation(_))
    ));
    bad_stoch.is_stochastic = true;
    bad_stoch.local_rule = IntermittentLocalRule::PeriodicSingleRing {
        period: 8,
        ring_order: vec![2],
    };
    assert!(matches!(
        bad_stoch.validate_budget(),
        Err(VoynichError::Validation(_))
    ));

    let subarc = suite
        .iter()
        .find(|c| c.candidate_id == "M8D1-B-SUBARC3")
        .unwrap()
        .clone();
    assert_eq!(subarc.arm, DoseArm::ArmBBoundary);
    let mut bad_arc = subarc;
    bad_arc.boundary_rule = GradedBoundaryRule::CyclicSubArcReset {
        arc_size: 99,
        core_offset: 1,
    };
    assert!(matches!(
        bad_arc.validate_budget(),
        Err(VoynichError::Validation(_))
    ));
}

#[test]
fn m8d1_full_dose_response_runs_verifies_on_disk_and_rejects_tamper() {
    let case_dir = case002_dir();
    let dir = research_dir();
    let cat = VoynichCorpusCatalog::load_json(&dir.join("corpus_catalog_m8b_v1.json")).unwrap();
    let hyp = HypothesisRegistry::load_json(
        &case_dir.join("hypotheses/hypothesis_registry_m8d1_v3.json"),
    )
    .unwrap();
    let part =
        PartitionManifest::load_json(&dir.join("partitions/part_m8b_80f_quire_section_v1.json"))
            .unwrap();
    let spec = LockedExperimentDefinition::load_json(
        &dir.join("experiments/exp_m8d1_dose_response_v1.locked.json"),
    )
    .unwrap();

    assert_eq!(
        hyp.verify_embedded_digest().unwrap(),
        "9084932ba884d72bc70e337bea9b077f9f731ac5896fd7676ea7406fb54e3760"
    );
    assert_eq!(
        spec.verify_lock_digest().unwrap(),
        "550ba8b5fa948d1fd6241354fde9114af6a866c45744bbcb1e54e5990e0a90d5"
    );

    let (rep, man) = run_m8d1_dose_response_experiment(
        &spec,
        &cat,
        &hyp,
        &part,
        &dir,
        VolatileExecutionInfo {
            executed_at_utc: "2026-12-16T20:50:00Z".into(),
            os: "test".into(),
            arch: "test".into(),
            host_label: None,
            git_commit: None,
            tool_command: None,
        },
    )
    .unwrap();

    assert_eq!(rep.preregistered_candidate_count, MAX_M8D1_CANDIDATE_BUDGET);
    assert_eq!(rep.deterministic_results.len(), 17);
    assert_eq!(rep.stochastic_results.len(), 1);
    assert!(rep
        .frozen_model_digests
        .contains_key(&rep.selected_final_model_id));
    assert_eq!(
        rep.outcome_classification,
        OutcomeClassification::Inconclusive
    );
    assert!(rep.h3_deferred_spec.deferred_in_m8c);

    // Pliny external input bytes explicitly separated from H2 generator bytes
    let h2_cx = rep
        .complexity_records
        .iter()
        .find(|c| c.model_id == "H2-VERBOSE-CIPHER-V1")
        .unwrap();
    assert!(h2_cx.external_input_data_bytes > 0);
    assert!(h2_cx.generator_description_bytes < h2_cx.total_with_external_bytes);

    // Authentic independent verification passes
    verify_m8d1_dose_response_bundle(&spec, &cat, &hyp, &part, &dir, &rep, &man).unwrap();

    // Tamper 1: mutate selected model outcome with recomputed forged digest -> rejected!
    let mut forged = rep.clone();
    forged.deterministic_results[0]
        .val_comparison
        .aggregate_distance_ppm = 1;
    let d = forged.compute_digest().unwrap();
    forged.report_digest = Some(d);
    assert!(matches!(
        verify_m8d1_dose_response_bundle(&spec, &cat, &hyp, &part, &dir, &forged, &man),
        Err(VoynichError::IntegrityMismatch(_))
    ));

    // Tamper 2: exceeding budget rejected if lock spec tampered
    let mut bad_spec = spec.clone();
    bad_spec.lock_digest = Some("0".repeat(64));
    assert!(
        verify_m8d1_dose_response_bundle(&bad_spec, &cat, &hyp, &part, &dir, &rep, &man).is_err()
    );
}
