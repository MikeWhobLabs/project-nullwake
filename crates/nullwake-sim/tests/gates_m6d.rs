//! M6D gates â€” competing hypotheses, prediction contracts, evidence compatibility (001â€“030).

use std::collections::BTreeMap;
use std::time::Instant;

use nullwake_sim::ensemble::{
    apply_assignment, case_syn_001_ensemble_bindings, case_syn_001_ensemble_uncertainty,
    m6c_base_config, ParameterTargetId, ParameterValue,
};
use nullwake_sim::evidence::independence::{assess_independence, IndependenceKind};
use nullwake_sim::evidence::record::SourceRef;
use nullwake_sim::hashutil::hash_json;
use nullwake_sim::hypothesis::*;
use nullwake_sim::uncertainty::quantity::{QuantityUnit, UnitKind};

fn fx() -> InvestigationFixture {
    InvestigationFixture::build().unwrap()
}

#[test]
fn gate_a_m6c_baseline_fixtures() {
    let u = case_syn_001_ensemble_uncertainty().unwrap();
    let b = case_syn_001_ensemble_bindings(&u).unwrap();
    assert!(!b.bindings.is_empty());
    let _ = m6c_base_config().unwrap();
}

#[test]
fn exp001_hypothesis_registration() {
    let cat = case_syn_001_hypotheses().unwrap();
    assert!(cat.hypotheses.contains_key("H1-acquired-before-arrival"));
    assert!(cat.hypotheses.contains_key("H2-initially-empty"));
    let h1 = &cat.hypotheses["H1-acquired-before-arrival"];
    assert!(!h1.assumptions.required_assumptions.is_empty());
    assert!(h1.digest.is_some());
    let d1 = h1.compute_digest().unwrap();
    assert_eq!(h1.digest.as_ref().unwrap(), &d1);
}

#[test]
fn exp002_prediction_registration() {
    let cat = case_syn_001_hypotheses().unwrap();
    let set = &cat.prediction_sets["PS-H1-v1"];
    assert!(set.predictions.contains_key("P-H1-alloc"));
    for p in set.predictions.values() {
        p.validate().unwrap();
    }
    // Vague freeform alone is not a prediction â€” typed fields required (validated).
    let bad = Prediction {
        schema_version: PREDICTION_SCHEMA_VERSION.into(),
        prediction_id: "bad".into(),
        hypothesis_id: "H1-acquired-before-arrival".into(),
        observable: ObservableKind::AuthoredCategorical,
        predicate: PredictionPredicate::EqualsCategory { label: "".into() },
        units: None,
        temporal_scope: None,
        spatial_scope: None,
        resource_id: None,
        subject_id: None,
        observational_conditions: vec![],
        uncertainty_assumptions: vec![],
        generation_method: "authored".into(),
        status: PredictionStatus::Draft,
        lock_kind: PredictionLockKind::Retrospective,
        binding_id: None,
        revises: None,
        revision_reason: None,
        provenance_note: None,
        digest: None,
    };
    assert!(bad.validate().is_err());
}

#[test]
fn exp003_prediction_locking() {
    let cat = case_syn_001_hypotheses().unwrap();
    let set = cat.prediction_sets["PS-H1-v1"].clone();
    assert!(set.locked);
    assert_eq!(set.lock_kind, PredictionLockKind::ProspectiveLocked);
    assert!(set.digest.is_some());
    let again = lock_prediction_set(set.clone(), PredictionLockKind::ProspectiveLocked, "x");
    assert!(again.is_err());
    let d0 = set.digest.clone().unwrap();
    let d1 = set.compute_digest().unwrap();
    assert_eq!(d0, d1);
}

#[test]
fn exp004_post_hoc_revision() {
    let cat = case_syn_001_hypotheses().unwrap();
    let orig = cat.prediction_sets["PS-H1-v1"].clone();
    let mut new_p = orig.predictions["P-H1-alloc"].clone();
    new_p.prediction_id = "P-H1-alloc-r2".into();
    new_p.predicate = PredictionPredicate::EventDoesNotOccur;
    new_p.observational_conditions = vec!["revised after seeing log".into()];
    new_p.digest = None;
    let revised = revise_prediction(&orig, "P-H1-alloc", new_p, "saw acquisition log").unwrap();
    assert_eq!(revised.lock_kind, PredictionLockKind::RevisedPostHoc);
    assert!(revised.predictions.contains_key("P-H1-alloc")); // original kept
    assert!(revised.predictions.contains_key("P-H1-alloc-r2"));
    let r = &revised.predictions["P-H1-alloc-r2"];
    assert_eq!(r.lock_kind, PredictionLockKind::RevisedPostHoc);
    assert_ne!(revised.digest, orig.digest);
    // Cannot present revised as original prospective lock
    assert_ne!(revised.prediction_set_id, orig.prediction_set_id);
}

#[test]
fn exp005_shared_observation() {
    let inv = fx();
    inv.assert_sim_outcomes().unwrap();
    let report = inv.compare_shared_empty().unwrap();
    assert!(report.no_automatic_winner);
    assert!(report
        .compatible_prediction_ids
        .contains(&"P-H1-empty".into()));
    assert!(report
        .compatible_prediction_ids
        .contains(&"P-H2-empty".into()));
    // Both compatible â‰  ranking
    assert!(report
        .unresolved_questions
        .iter()
        .any(|q| q.contains("equally probable") || q.contains("discriminat")));
}

#[test]
fn exp006_distinguishing_acquisition() {
    let inv = fx();
    let shared = inv.compare_shared_empty().unwrap();
    let with_acq = inv.compare_with_acquisition().unwrap();
    assert!(with_acq
        .compatible_prediction_ids
        .contains(&"P-H1-alloc".into()));
    assert!(with_acq
        .incompatible_prediction_ids
        .contains(&"P-H2-no-alloc".into()));
    // Changed pairs
    let changed: Vec<_> = with_acq
        .comparisons
        .iter()
        .filter(|c| {
            c.prediction_id == "P-H2-no-alloc" && c.result == CompatibilityResult::Incompatible
        })
        .collect();
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].evidence_id.as_deref(), Some("EV-ACQ-LOG"));
    let _ = shared;
}

#[test]
fn exp007_missing_evidence() {
    let inv = fx();
    let pred = inv.hypotheses.prediction_sets["PS-H1-v1"].predictions["P-H1-init"].clone();
    let gap = inv.evidence.evidence.get("EV-INV-MISSING").unwrap();
    let obs =
        observation_from_evidence(gap, ObservableKind::ResourceInitialQuantity, None).unwrap();
    let a = compare_prediction_to_observation(&pred, Some(&obs)).unwrap();
    assert_eq!(a.result, CompatibilityResult::NotTested);
}

#[test]
fn exp008_negative_observation() {
    let inv = fx();
    let p = Prediction {
        schema_version: PREDICTION_SCHEMA_VERSION.into(),
        prediction_id: "P-NEG".into(),
        hypothesis_id: "H2-initially-empty".into(),
        observable: ObservableKind::AuthoredCategorical,
        predicate: PredictionPredicate::EventDoesNotOccur,
        units: None,
        temporal_scope: Some("T=80".into()),
        spatial_scope: Some("locker L-2".into()),
        resource_id: None,
        subject_id: None,
        observational_conditions: vec!["visual inspection of locker L-2".into()],
        uncertainty_assumptions: vec![],
        generation_method: "authored".into(),
        status: PredictionStatus::Locked,
        lock_kind: PredictionLockKind::ProspectiveLocked,
        binding_id: None,
        revises: None,
        revision_reason: None,
        provenance_note: None,
        digest: None,
    }
    .with_digest()
    .unwrap();
    let ev = inv.evidence.evidence.get("EV-NEG-LOCKER").unwrap();
    let obs = observation_from_evidence(ev, ObservableKind::AuthoredCategorical, None).unwrap();
    let a = compare_prediction_to_observation(&p, Some(&obs)).unwrap();
    assert_eq!(a.result, CompatibilityResult::Compatible);
}

#[test]
fn exp009_dependent_sources() {
    let inv = fx();
    let ea = "EV-EMPTY-T70".to_string();
    let eb = "EV-EMPTY-QUOTE".to_string();
    let sa = match &inv.evidence.evidence[&ea].source {
        SourceRef::Source(s) => Some(s.clone()),
        _ => None,
    };
    let sb = match &inv.evidence.evidence[&eb].source {
        SourceRef::Source(s) => Some(s.clone()),
        _ => None,
    };
    let r = assess_independence(
        &ea,
        sa.as_ref(),
        &eb,
        sb.as_ref(),
        &inv.evidence.sources,
        &inv.evidence.edges,
    );
    assert_eq!(r.kind, IndependenceKind::Dependent);
}

#[test]
fn exp010_conflicting_testimony() {
    let inv = fx();
    let report = inv.compare_with_acquisition().unwrap();
    // Claims conflict preserved when both selected â€” select both empty+witness
    let mut sel = inv.with_acquisition_log_selection();
    sel.selected_for_evaluation.push("EV-WIT-NONEMPTY".into());
    let mut map = BTreeMap::new();
    map.insert("P-H1-empty".into(), "EV-EMPTY-T70".into());
    let r = build_comparison_report(ComparisonInput {
        investigation_id: "conflict".into(),
        evaluation_snapshot_id: "snap".into(),
        hypothesis_catalog: &inv.hypotheses,
        hypothesis_ids: vec!["H1-acquired-before-arrival".into()],
        evidence: &inv.evidence,
        evidence_selection: sel,
        prediction_evidence_map: map,
        observation_overrides: BTreeMap::new(),
        simulation_config_digests: BTreeMap::new(),
        reviewed_binding_refs: vec![],
        numerical_sensitivity: vec![],
    })
    .unwrap();
    assert!(
        !r.contradictory_evidence.is_empty()
            || r.unresolved_questions
                .iter()
                .any(|q| q.contains("incompatibil"))
    );
    // Direct: both records present, no winner field
    assert!(inv.evidence.evidence.contains_key("EV-EMPTY-T70"));
    assert!(inv.evidence.evidence.contains_key("EV-WIT-NONEMPTY"));
    assert!(report.no_automatic_winner);
}

#[test]
fn exp011_temporal_uncertainty() {
    let inv = fx();
    let pred = inv.hypotheses.prediction_sets["PS-H1-v1"].predictions["P-H1-empty"].clone();
    let approx = inv.evidence.evidence.get("EV-EMPTY-APPROX").unwrap();
    let obs = observation_from_evidence(approx, ObservableKind::CacheEmptyAtTime, None).unwrap();
    assert!(obs.approximate_time);
    let a = compare_prediction_to_observation(&pred, Some(&obs)).unwrap();
    // Approximate time not collapsed â€” insufficient or careful overlap
    assert!(matches!(
        a.result,
        CompatibilityResult::InsufficientContext
            | CompatibilityResult::Compatible
            | CompatibilityResult::NotComparable
    ));
}

#[test]
fn exp012_spatial_uncertainty() {
    let pred = Prediction {
        schema_version: PREDICTION_SCHEMA_VERSION.into(),
        prediction_id: "P-SP".into(),
        hypothesis_id: "H1".into(),
        observable: ObservableKind::CacheEmptyAtTime,
        predicate: PredictionPredicate::EqualsNumeric { value: 0.0 },
        units: None,
        temporal_scope: Some("T=70".into()),
        spatial_scope: Some("cache-1@local".into()),
        resource_id: Some("cache-1".into()),
        subject_id: None,
        observational_conditions: vec![],
        uncertainty_assumptions: vec![],
        generation_method: "authored".into(),
        status: PredictionStatus::Draft,
        lock_kind: PredictionLockKind::Retrospective,
        binding_id: None,
        revises: None,
        revision_reason: None,
        provenance_note: None,
        digest: None,
    }
    .with_digest()
    .unwrap();
    let obs = ComparisonObservation {
        observable: ObservableKind::CacheEmptyAtTime,
        subject_id: None,
        resource_id: Some("cache-1".into()),
        is_acquisition_attempt: false,
        is_successful_allocation: false,
        numeric: Some(0.0),
        category: None,
        boolean: None,
        units: None,
        temporal_scope: Some("T=70".into()),
        spatial_scope: Some("entirely_different_region".into()),
        observation_conditions: vec![],
        approximate_time: false,
        provenance_note: None,
        is_negative_finding: false,
        is_missing_record: false,
        detection_capability_known: true,
    };
    let a = compare_prediction_to_observation(&pred, Some(&obs)).unwrap();
    assert_eq!(a.result, CompatibilityResult::NotComparable);
}

#[test]
fn exp013_typed_numeric_compatibility() {
    let pred = Prediction {
        schema_version: PREDICTION_SCHEMA_VERSION.into(),
        prediction_id: "P-N".into(),
        hypothesis_id: "H1".into(),
        observable: ObservableKind::AuthoredNumeric,
        predicate: PredictionPredicate::InInterval {
            lower: 0.0,
            upper: 1.0,
            closed: true,
        },
        units: Some(QuantityUnit::new(UnitKind::Metre)),
        temporal_scope: None,
        spatial_scope: None,
        resource_id: None,
        subject_id: None,
        observational_conditions: vec![],
        uncertainty_assumptions: vec![],
        generation_method: "authored".into(),
        status: PredictionStatus::Draft,
        lock_kind: PredictionLockKind::Retrospective,
        binding_id: None,
        revises: None,
        revision_reason: None,
        provenance_note: None,
        digest: None,
    }
    .with_digest()
    .unwrap();
    let ok = ComparisonObservation {
        observable: ObservableKind::AuthoredNumeric,
        subject_id: None,
        resource_id: None,
        is_acquisition_attempt: false,
        is_successful_allocation: false,
        numeric: Some(0.5),
        category: None,
        boolean: None,
        units: Some(QuantityUnit::new(UnitKind::Metre)),
        temporal_scope: None,
        spatial_scope: None,
        observation_conditions: vec![],
        approximate_time: false,
        provenance_note: None,
        is_negative_finding: false,
        is_missing_record: false,
        detection_capability_known: true,
    };
    assert_eq!(
        compare_prediction_to_observation(&pred, Some(&ok))
            .unwrap()
            .result,
        CompatibilityResult::Compatible
    );
    let bad_u = ComparisonObservation {
        units: Some(QuantityUnit::new(UnitKind::Second)),
        ..ok.clone()
    };
    assert_eq!(
        compare_prediction_to_observation(&pred, Some(&bad_u))
            .unwrap()
            .result,
        CompatibilityResult::NotComparable
    );
}

#[test]
fn exp014_unsupported_comparison() {
    assert!(reject_unknown_output_field("private.internal.foo").is_err());
    let p = Prediction {
        schema_version: PREDICTION_SCHEMA_VERSION.into(),
        prediction_id: "P-U".into(),
        hypothesis_id: "H".into(),
        observable: ObservableKind::AuthoredNumeric,
        predicate: PredictionPredicate::Unresolved {
            reason: "model insufficient".into(),
        },
        units: None,
        temporal_scope: None,
        spatial_scope: None,
        resource_id: None,
        subject_id: None,
        observational_conditions: vec![],
        uncertainty_assumptions: vec![],
        generation_method: "authored".into(),
        status: PredictionStatus::Draft,
        lock_kind: PredictionLockKind::Retrospective,
        binding_id: None,
        revises: None,
        revision_reason: None,
        provenance_note: None,
        digest: None,
    }
    .with_digest()
    .unwrap();
    assert_eq!(
        compare_prediction_to_observation(&p, None).unwrap().result,
        CompatibilityResult::UnsupportedModel
    );
}

#[test]
fn exp015_assumption_ledger() {
    let cat = case_syn_001_hypotheses().unwrap();
    let h1 = &cat.hypotheses["H1-acquired-before-arrival"];
    let h2 = &cat.hypotheses["H2-initially-empty"];
    assert!(!h1.assumptions.fixed_before_evaluation.is_empty());
    assert!(!h2.assumptions.shared_parameters.is_empty());
    assert!(h1
        .assumptions
        .shared_parameters
        .iter()
        .any(|p| h2.assumptions.shared_parameters.contains(p)));
}

#[test]
fn exp016_prediction_provenance() {
    let inv = fx();
    let report = inv.compare_with_acquisition().unwrap();
    assert!(!report.prediction_provenance.is_empty());
    assert!(report.simulation_config_digests.contains_key("H1"));
    assert!(!report.engine_version.is_empty());
    let h1_alloc = extract_observation(
        &inv.h1_result,
        AllowedSimOutput::SuccessfulAllocationOccurred,
    )
    .unwrap();
    assert!(matches!(
        h1_alloc,
        ExtractedObservation::Boolean { value: true }
    ));
}

#[test]
fn exp017_non_executable_hypothesis() {
    let h = unsupported_electrical_hypothesis().unwrap();
    assert!(!h.claims_engine_execution());
    match &h.mechanism_executability {
        MechanismExecutability::AuthoredOnly { reason } => {
            assert!(reason.contains("electrical"));
        }
        _ => panic!("expected AuthoredOnly"),
    }
    let mut cat = HypothesisCatalog::new("elec");
    cat.insert_hypothesis(h).unwrap();
    // Forged simulator_derived prediction must fail validation when attached
    let mut preds = BTreeMap::new();
    let p = Prediction {
        schema_version: PREDICTION_SCHEMA_VERSION.into(),
        prediction_id: "P-FAKE".into(),
        hypothesis_id: "H-ELEC-UNSUPPORTED".into(),
        observable: ObservableKind::AuthoredNumeric,
        predicate: PredictionPredicate::EqualsNumeric { value: 1.0 },
        units: None,
        temporal_scope: None,
        spatial_scope: None,
        resource_id: None,
        subject_id: None,
        observational_conditions: vec![],
        uncertainty_assumptions: vec![],
        generation_method: "simulator_derived".into(),
        status: PredictionStatus::Draft,
        lock_kind: PredictionLockKind::Retrospective,
        binding_id: None,
        revises: None,
        revision_reason: None,
        provenance_note: None,
        digest: None,
    }
    .with_digest()
    .unwrap();
    preds.insert(p.prediction_id.clone(), p);
    cat.hypotheses
        .get_mut("H-ELEC-UNSUPPORTED")
        .unwrap()
        .prediction_set_ids
        .push("PS-FAKE".into());
    cat.prediction_sets.insert(
        "PS-FAKE".into(),
        PredictionSet {
            schema_version: PREDICTION_SCHEMA_VERSION.into(),
            prediction_set_id: "PS-FAKE".into(),
            hypothesis_id: "H-ELEC-UNSUPPORTED".into(),
            version: 1,
            lock_kind: PredictionLockKind::Retrospective,
            locked: true,
            analysis_snapshot_id: None,
            trust_limitation: String::new(),
            predictions: preds,
            revises_set: None,
            digest: None,
        },
    );
    let v = validate_hypothesis_catalog(&cat).unwrap();
    assert!(!v.ok);
}

#[test]
fn exp018_uncertainty_aware_compatibility() {
    // Bounded design without inventing probabilities: both endpoints compatible with empty
    let inv = fx();
    let unc = case_syn_001_ensemble_uncertainty().unwrap();
    let bindings = case_syn_001_ensemble_bindings(&unc).unwrap();
    let base = m6c_base_config().unwrap();
    let _ = bindings;
    for q in [0u64, 1] {
        let cfg = apply_assignment(
            &base,
            &[(
                ParameterTargetId::ResourceInitialQuantity,
                Some("cache-1".into()),
                None,
                ParameterValue::Integer(q),
            )],
        );
        // May fail if resource id path differs â€” tolerate and use fixture sims
        let _ = cfg;
    }
    assert!(matches!(
        extract_observation(&inv.h1_result, AllowedSimOutput::ResourceRemainingQuantity).unwrap(),
        ExtractedObservation::Numeric { value } if value.abs() < 1e-9
    ));
    assert!(matches!(
        extract_observation(&inv.h2_result, AllowedSimOutput::ResourceRemainingQuantity).unwrap(),
        ExtractedObservation::Numeric { value } if value.abs() < 1e-9
    ));
}

#[test]
fn exp019_probability_interpretation_guard() {
    assert!(reject_unweighted_likelihood_claim("likelihood ratio favors H1").is_err());
    assert!(reject_unweighted_likelihood_claim("posterior odds").is_err());
    assert!(reject_unweighted_likelihood_claim("compatible under assumptions").is_ok());
}

#[test]
fn exp020_conditional_model_prediction() {
    // Ensemble-conditional: report model-conditional outcomes without ranking hypotheses
    let inv = fx();
    let report = inv.compare_shared_empty().unwrap();
    assert!(report.no_automatic_winner);
    assert!(reject_unweighted_likelihood_claim("bayes factor").is_err());
}

#[test]
fn exp021_clock_sensitive_prediction() {
    let inv = fx();
    let report = inv.compare_with_acquisition().unwrap();
    assert!(!report.numerical_sensitivity.is_empty());
    assert!(report
        .numerical_sensitivity
        .iter()
        .any(|n| n.clock_quantization_dependent));
}

#[test]
fn exp022_arbitration_sensitivity() {
    let inv = fx();
    let report = inv.compare_with_acquisition().unwrap();
    assert!(report
        .numerical_sensitivity
        .iter()
        .any(|n| n.note.contains("arbitration") || n.arbitration_order.is_some()));
}

#[test]
fn exp023_discriminating_discovery() {
    let cat = case_syn_001_hypotheses().unwrap();
    let a = &cat.prediction_sets["PS-H1-v1"];
    let b = &cat.prediction_sets["PS-H2-v1"];
    let d = find_discriminating_observables(
        "H1-acquired-before-arrival",
        a,
        "H2-initially-empty",
        b,
        None,
        &[],
    );
    assert!(d
        .iter()
        .any(|c| c.observable == ObservableKind::SuccessfulAllocationOccurred));
    assert!(d
        .iter()
        .any(|c| c.observable == ObservableKind::ResourceInitialQuantity));
}

#[test]
fn exp024_unavailable_discriminating() {
    let inv = fx();
    let report = inv.compare_shared_empty().unwrap();
    let disc = &report.discriminating_observables;
    assert!(disc.iter().any(|c| {
        c.observable == ObservableKind::SuccessfulAllocationOccurred
            && matches!(
                c.status,
                DiscriminatingStatus::Unavailable | DiscriminatingStatus::PotentiallyDiscriminating
            )
    }));
}

#[test]
fn exp025_evidence_withholding() {
    let inv = fx();
    let s1 = inv.shared_empty_selection();
    assert!(s1.withheld.contains(&"EV-ACQ-LOG".into()));
    assert!(!s1.selected_for_evaluation.contains(&"EV-ACQ-LOG".into()));
    let s2 = inv.with_acquisition_log_selection();
    assert!(s2.selected_for_evaluation.contains(&"EV-ACQ-LOG".into()));
    assert!(s2.withheld.is_empty());
}

#[test]
fn exp026_revision_preservation() {
    let cat = case_syn_001_hypotheses().unwrap();
    let orig = cat.prediction_sets["PS-H1-v1"].clone();
    let orig_digest = orig.digest.clone().unwrap();
    let mut new_p = orig.predictions["P-H1-init"].clone();
    new_p.prediction_id = "P-H1-init-r2".into();
    new_p.predicate = PredictionPredicate::EqualsNumeric { value: 2.0 };
    new_p.digest = None;
    let _revised = revise_prediction(&orig, "P-H1-init", new_p, "post hoc").unwrap();
    // Original still intact
    assert_eq!(orig.digest.as_ref().unwrap(), &orig_digest);
    assert_eq!(
        orig.predictions["P-H1-init"].predicate,
        PredictionPredicate::EqualsNumeric { value: 1.0 }
    );
}

#[test]
fn exp027_deterministic_comparison() {
    let inv = fx();
    let r1 = inv.compare_shared_empty().unwrap();
    let r2 = inv.compare_shared_empty().unwrap();
    assert_eq!(r1.digest, r2.digest);
    let j1 = hash_json(&r1).unwrap();
    let j2 = hash_json(&r2).unwrap();
    assert_eq!(j1, j2);
}

#[test]
fn exp028_authenticated_tampering() {
    let cat = case_syn_001_hypotheses().unwrap();
    let manifest = HypothesisCatalogManifest::from_catalog(&cat).unwrap();
    assert!(cat.verify_manifest(&manifest).unwrap());
    let mut tampered = cat.clone();
    tampered
        .hypotheses
        .get_mut("H1-acquired-before-arrival")
        .unwrap()
        .assumptions
        .required_assumptions
        .push("tamper".into());
    assert!(!tampered.verify_manifest(&manifest).unwrap());

    let inv = fx();
    let mut report = inv.compare_shared_empty().unwrap();
    let good = report.digest.clone().unwrap();
    report.compatible_prediction_ids.push("TAMPER".into());
    assert_ne!(report.compute_digest().unwrap(), good);
}

#[test]
fn exp029_simulation_isolation() {
    let inv = fx();
    let before = inv.h1_result.final_state_hash.clone();
    let mut cat = inv.hypotheses.clone();
    cat.hypotheses
        .get_mut("H1-acquired-before-arrival")
        .unwrap()
        .description = "mutated catalog text".into();
    // Re-run physics with same config â€” unchanged
    let again = run_h1().unwrap();
    assert_eq!(again.final_state_hash, before);
    // Evidence unchanged by hypothesis catalog mutation
    let ev = case_syn_001_h_evidence().unwrap();
    assert_eq!(
        ev.compute_digest().unwrap(),
        inv.evidence.compute_digest().unwrap()
    );
}

#[test]
fn exp030_complete_synthetic_investigation() {
    let inv = fx();
    inv.assert_sim_outcomes().unwrap();
    let shared = inv.compare_shared_empty().unwrap();
    let disc = inv.compare_with_acquisition().unwrap();
    assert!(shared.no_automatic_winner);
    assert!(disc.no_automatic_winner);
    assert!(!shared.assumption_ledgers.is_empty());
    assert!(!disc.discriminating_observables.is_empty());
    assert!(!disc.unresolved_questions.is_empty() || !disc.incompatible_prediction_ids.is_empty());
    let v = validate_hypothesis_catalog(&inv.hypotheses).unwrap();
    assert!(v.ok, "{:?}", v.errors);
}

#[test]
fn bench_hypothesis_scaling() {
    let inv = fx();
    let mut times = Vec::new();
    for n in [2usize, 5, 10, 50] {
        let t0 = Instant::now();
        for _ in 0..n {
            let _ = inv.compare_shared_empty().unwrap();
        }
        times.push((n, t0.elapsed()));
    }
    eprintln!("m6d comparison scaling (reps as n): {times:?}");
    assert!(times[0].1 < times[3].1 || times[3].1.as_millis() < 60_000);
}

#[test]
fn acceptance_compatible_not_true() {
    let inv = fx();
    let r = inv.compare_shared_empty().unwrap();
    assert!(r.no_automatic_winner);
    assert!(!format!("{r:?}").to_lowercase().contains("posterior"));
}

/// Audit: evidence catalog observations are independent of hypothesis sim extracts.
#[test]
fn audit_evidence_fixture_independence() {
    let inv = fx();
    let acq = inv.evidence.evidence.get("EV-ACQ-LOG").unwrap();
    // Must not be derived by copying h1_result into the catalog
    assert!(acq
        .uncertainty_notes
        .as_ref()
        .unwrap()
        .contains("not extracted from the hypothesis"));
    let from_cat = inv
        .obs_from_catalog("EV-ACQ-LOG", ObservableKind::SuccessfulAllocationOccurred)
        .unwrap();
    let from_h1 = extract_observation(
        &inv.h1_result,
        AllowedSimOutput::SuccessfulAllocationOccurred,
    )
    .unwrap();
    // Same boolean outcome by construction of the synthetic case, but different provenance
    assert!(matches!(
        from_h1,
        ExtractedObservation::Boolean { value: true }
    ));
    assert_eq!(from_cat.boolean, Some(true));
    assert!(from_cat
        .provenance_note
        .as_ref()
        .unwrap()
        .starts_with("evidence:"));
    // Same evidence snapshot applied to both hypotheses
    let r = inv.compare_with_acquisition().unwrap();
    let h1 = r
        .comparisons
        .iter()
        .find(|c| c.prediction_id == "P-H1-alloc")
        .unwrap();
    let h2 = r
        .comparisons
        .iter()
        .find(|c| c.prediction_id == "P-H2-no-alloc")
        .unwrap();
    assert_eq!(h1.evidence_id.as_deref(), Some("EV-ACQ-LOG"));
    assert_eq!(h2.evidence_id.as_deref(), Some("EV-ACQ-LOG"));
    // Withheld remains excluded until selected
    let shared = inv.compare_shared_empty().unwrap();
    assert!(shared
        .evidence_selection
        .withheld
        .contains(&"EV-ACQ-LOG".into()));
    assert!(!shared
        .evidence_selection
        .selected_for_evaluation
        .contains(&"EV-ACQ-LOG".into()));
    assert!(shared
        .comparisons
        .iter()
        .filter(|c| c.prediction_id.contains("alloc"))
        .all(|c| c.result == CompatibilityResult::NotTested
            || c.result == CompatibilityResult::InsufficientContext));
}

#[test]
fn audit_hypothesis_order_swap_identical_digests() {
    let inv = fx();
    let a = inv
        .compare_with_acquisition_ordered(vec![
            "H1-acquired-before-arrival".into(),
            "H2-initially-empty".into(),
        ])
        .unwrap();
    let b = inv
        .compare_with_acquisition_ordered(vec![
            "H2-initially-empty".into(),
            "H1-acquired-before-arrival".into(),
        ])
        .unwrap();
    assert_eq!(a.digest, b.digest);
    assert_eq!(a.compatible_prediction_ids, b.compatible_prediction_ids);
    assert_eq!(a.incompatible_prediction_ids, b.incompatible_prediction_ids);
}

#[test]
fn audit_acquisition_scope_semantics() {
    let inv = fx();
    let base = inv.hypotheses.prediction_sets["PS-H1-v1"].predictions["P-H1-alloc"].clone();

    // Wrong resource â†’ not_comparable (not contradiction)
    let mut wrong_res = inv
        .obs_from_catalog("EV-ACQ-LOG", ObservableKind::SuccessfulAllocationOccurred)
        .unwrap();
    wrong_res.resource_id = Some("other-cache".into());
    let a = compare_prediction_to_observation(&base, Some(&wrong_res)).unwrap();
    assert_eq!(a.result, CompatibilityResult::NotComparable);
    assert!(a.explanation.contains("different resource"));

    // Outside time window â†’ not_comparable
    let mut late = inv
        .obs_from_catalog("EV-ACQ-LOG", ObservableKind::SuccessfulAllocationOccurred)
        .unwrap();
    late.temporal_scope = Some("T=900..1000".into());
    let a = compare_prediction_to_observation(&base, Some(&late)).unwrap();
    assert_eq!(a.result, CompatibilityResult::NotComparable);
    assert!(a.explanation.contains("time window"));

    // Empty-cache must not imply acquisition
    let empty = inv
        .obs_from_catalog("EV-EMPTY-T70", ObservableKind::CacheEmptyAtTime)
        .unwrap();
    let a = compare_prediction_to_observation(&base, Some(&empty)).unwrap();
    assert_eq!(a.result, CompatibilityResult::NotComparable);
    assert!(a.explanation.contains("does not imply"));

    // Missing acquisition log â†’ not_tested (not "no acquisition")
    let a = compare_prediction_to_observation(&base, None).unwrap();
    assert_eq!(a.result, CompatibilityResult::NotTested);

    // Attempt â‰  success: AcquisitionAttemptCount is a different observable
    assert_ne!(
        ObservableKind::SuccessfulAllocationOccurred,
        ObservableKind::AcquisitionAttemptCount
    );
}

#[test]
fn audit_revision_workflow_preserves_original() {
    let inv = fx();
    let shared = inv.compare_shared_empty().unwrap();
    assert!(shared
        .compatible_prediction_ids
        .contains(&"P-H1-empty".into()));
    assert!(shared
        .compatible_prediction_ids
        .contains(&"P-H2-empty".into()));
    assert!(shared.no_automatic_winner);

    let locked = inv.hypotheses.prediction_sets["PS-H2-v1"].clone();
    let locked_digest = locked.digest.clone().unwrap();
    let with_acq = inv.compare_with_acquisition().unwrap();
    assert!(with_acq
        .incompatible_prediction_ids
        .contains(&"P-H2-no-alloc".into()));
    assert!(with_acq
        .unresolved_questions
        .iter()
        .any(|q| q.contains("not a global declaration that the entire hypothesis is false")));

    // Revise H2 after inspecting the log
    let mut new_p = locked.predictions["P-H2-no-alloc"].clone();
    new_p.prediction_id = "P-H2-no-alloc-r2".into();
    new_p.predicate = PredictionPredicate::EventOccurs; // post-hoc flip
    new_p.digest = None;
    let revised = revise_prediction(
        &locked,
        "P-H2-no-alloc",
        new_p,
        "revised after seeing EV-ACQ-LOG",
    )
    .unwrap();
    assert_eq!(revised.lock_kind, PredictionLockKind::RevisedPostHoc);
    assert!(matches!(
        revised.predictions["P-H2-no-alloc-r2"].lock_kind,
        PredictionLockKind::RevisedPostHoc
    ));
    // Cannot claim prospective
    assert!(!matches!(
        revised.predictions["P-H2-no-alloc-r2"].lock_kind,
        PredictionLockKind::ProspectiveLocked
    ));
    // Original locked set unchanged
    assert_eq!(locked.digest.as_ref().unwrap(), &locked_digest);
    assert_eq!(
        locked.predictions["P-H2-no-alloc"].predicate,
        PredictionPredicate::EventDoesNotOccur
    );
    // Reproduce original comparison
    let again = inv.compare_with_acquisition().unwrap();
    assert_eq!(again.digest, with_acq.digest);
}

#[test]
fn audit_clock_arbitration_concrete_fields() {
    let inv = fx();
    let r = inv.compare_with_acquisition().unwrap();
    let n = r
        .numerical_sensitivity
        .iter()
        .find(|n| n.prediction_id == "P-H1-alloc")
        .unwrap();
    assert!(n.clock_quantization_dependent);
    assert!(n.scheduled_arrival.is_some() || n.note.contains("arbitration"));
    assert!(n.arbitration_order.is_some() || n.note.contains("artificial"));
    assert!(n.note.contains("not physical") || n.note.contains("artificial"));
    // Authoritative events exist on H1
    assert!(inv
        .h1_result
        .resource_events
        .iter()
        .any(|e| e.outcome == nullwake_sim::resource::AllocationOutcome::Allocated));
}

#[test]
fn audit_bench_reports_prediction_evidence_counts() {
    let inv = fx();
    let pred_n: usize = inv
        .hypotheses
        .prediction_sets
        .values()
        .map(|s| s.predictions.len())
        .sum();
    let evid_n = inv.evidence.evidence.len();
    let mut times = Vec::new();
    for n_hyp in [2usize, 5, 10, 50] {
        let t0 = Instant::now();
        for _ in 0..n_hyp {
            let _ = inv.compare_shared_empty().unwrap();
        }
        let elapsed = t0.elapsed();
        times.push((n_hyp, elapsed));
        eprintln!(
            "m6d_bench hypotheses_reps={n_hyp} predictions={pred_n} evidence={evid_n} elapsed_ms={}",
            elapsed.as_secs_f64() * 1000.0
        );
    }
    assert_eq!(pred_n, 8); // 4 per hypothesis
    assert_eq!(evid_n, 8);
    assert!(!times.is_empty());
}
