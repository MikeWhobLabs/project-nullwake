//! M7C foundation tests: hypothesis registration, canonical no-float experiment locking,
//! revision lineage, tamper detection, and CASE-002 on-disk verification.

use std::collections::BTreeMap;
use std::path::PathBuf;

use nullwake_research::{
    hash_bytes, CanonicalParamValue, CaseId, ExperimentLifecycleState, HypothesisRegistry,
    LockedExperimentDefinition, MeasurementDefinitionRef, PlannedComparisonSpec, PredictionSpec,
    RegisteredHypothesis, ResearchError, CANONICAL_NO_FLOAT_DIGEST_STRATEGY,
    HYPOTHESIS_REGISTRY_SCHEMA_VERSION, LOCKED_EXPERIMENT_SCHEMA_VERSION,
    REGISTERED_HYPOTHESIS_SCHEMA_VERSION,
};

fn case002_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

fn sample_hypothesis(id: &str) -> RegisteredHypothesis {
    RegisteredHypothesis {
        schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
        hypothesis_id: id.into(),
        case_id: CaseId::new("CASE-002-VOYNICH").unwrap(),
        title: format!("Title for {id}"),
        description: "Test hypothesis family.".into(),
        mechanism_family: "mechanical_or_algorithmic_generation".into(),
        assumptions: vec!["Assumption A".into()],
        measurable_predictions: vec![PredictionSpec::NotYetSpecified {
            reason: "Broad family pending parameter specification.".into(),
        }],
        potential_falsifiers: vec!["Falsifier A".into()],
        required_evidence: vec!["Evidence A".into()],
        known_limitations: vec!["Limitation A".into()],
        registration_version: "1.0.0".into(),
        registered_at_utc: "2026-12-16T00:00:00Z".into(),
        revises: None,
        revision_reason: None,
        content_digest: None,
    }
}

fn sample_draft_experiment(hyp_digest: &str) -> LockedExperimentDefinition {
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    let prof_sha = hash_bytes(b"profile-v1");
    LockedExperimentDefinition {
        schema_version: LOCKED_EXPERIMENT_SCHEMA_VERSION.into(),
        case_id: cid,
        experiment_id: "exp-m7c-test-v1".into(),
        title: "M7C Test Baseline".into(),
        research_question: "Are baseline counts deterministic under locked specs?".into(),
        hypothesis_ids: vec!["H1-TEST".into(), "H2-TEST".into()],
        hypothesis_registry_digest: hyp_digest.to_string(),
        corpus_catalog_digest: hash_bytes(b"corpus-catalog"),
        source_ids: vec!["SRC-VOYNICHNU-ZL3B".into(), "SRC-VOYNICHNU-IT2A".into()],
        witness_ids: vec!["W-ZL3B".into(), "W-IT2A".into()],
        normalization_profile_ids: vec!["norm-eva-conservative-v1".into()],
        normalization_profile_digests: BTreeMap::from([(
            "norm-eva-conservative-v1".into(),
            prof_sha,
        )]),
        measurement_definitions: vec![MeasurementDefinitionRef {
            measurement_id: "M1-GLYPH-FREQ".into(),
            measurement_kind: "glyph_frequencies".into(),
            description: "Exact glyph counts".into(),
            parameters: BTreeMap::new(),
        }],
        parameters: BTreeMap::from([(
            "ngram_orders".into(),
            CanonicalParamValue::List(vec![
                CanonicalParamValue::Unsigned(2),
                CanonicalParamValue::Unsigned(3),
            ]),
        )]),
        inclusion_criteria: vec!["Include all 6 fixture folios.".into()],
        exclusion_criteria: vec!["Exclude tokens with '?' from confirmed counts.".into()],
        planned_comparisons: vec![PlannedComparisonSpec {
            comparison_id: "CMP-1".into(),
            left_witness_id: "W-ZL3B".into(),
            right_witness_id: "W-IT2A".into(),
            normalization_profile_id: "norm-eva-conservative-v1".into(),
            rationale: "Compare independent EVA witnesses.".into(),
        }],
        evaluation_criteria: vec!["Verify deterministic digest reproduction.".into()],
        implementation_version: "0.1.0".into(),
        lifecycle_state: ExperimentLifecycleState::Draft,
        lifecycle_history: vec![],
        revises: None,
        revision_reason: None,
        partition_id: None,
        partition_manifest_digest: None,
        evaluation_mode: None,
        random_seed: None,
        digest_strategy: CANONICAL_NO_FLOAT_DIGEST_STRATEGY.into(),
        trust_limitation: "Local digest integrity only.".into(),
        lock_digest: None,
    }
}

#[test]
fn hypothesis_registration_digests_roundtrip_and_tamper_detection() {
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    let mut reg = HypothesisRegistry::new(
        cid,
        "REG-TEST",
        "Test Registry",
        "Registers competing families without likelihood claims.",
        "Local digest only.",
    );
    reg.register(sample_hypothesis("H1-TEST")).unwrap();
    reg.register(sample_hypothesis("H2-TEST")).unwrap();
    let reg = reg.with_digest().unwrap();
    let reg_digest = reg.verify_embedded_digest().unwrap();
    assert_eq!(reg_digest.len(), 64);

    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("hypotheses.json");
    reg.write_json(&path).unwrap();
    let reloaded = HypothesisRegistry::load_json(&path).unwrap();
    assert_eq!(reloaded, reg);

    // Tampering with hypothesis description fails digest validation.
    let mut tampered = reloaded.clone();
    tampered
        .hypotheses
        .get_mut("H1-TEST")
        .unwrap()
        .description
        .push_str(" tampered");
    assert!(matches!(
        tampered.validate(),
        Err(ResearchError::IntegrityMismatch(_))
    ));
}

#[test]
fn locked_experiment_lifecycle_no_overwrite_revision_and_tamper_detection() {
    let hyp_digest = hash_bytes(b"hyp-reg");
    let draft = sample_draft_experiment(&hyp_digest);

    // Locking directly from Draft is forbidden (must Register first).
    assert!(matches!(
        draft.clone().lock("skip register", None, None),
        Err(ResearchError::LifecycleViolation(_))
    ));

    let registered = draft
        .register("registered before run", Some("investigator".into()), None)
        .unwrap();
    let locked = registered
        .lock(
            "locked prior to baseline",
            Some("investigator".into()),
            None,
        )
        .unwrap();
    let lock_digest = locked.verify_lock_digest().unwrap();
    assert_eq!(lock_digest.len(), 64);

    // Re-locking an already locked spec is rejected.
    assert!(matches!(
        locked.clone().lock("double lock", None, None),
        Err(ResearchError::LifecycleViolation(_))
    ));

    // Write once succeeds; overwriting an existing locked file is refused.
    let tmp = tempfile::tempdir().unwrap();
    let locked_path = tmp.path().join("exp.locked.json");
    locked.write_locked_no_overwrite(&locked_path).unwrap();
    assert!(matches!(
        locked.write_locked_no_overwrite(&locked_path),
        Err(ResearchError::LifecycleViolation(_))
    ));

    // Reloading verifies lock digest intact.
    let reloaded = LockedExperimentDefinition::load_json(&locked_path).unwrap();
    assert_eq!(reloaded, locked);
    assert_eq!(reloaded.verify_lock_digest().unwrap(), lock_digest);

    // Tampering with a parameter invalidates the lock digest on reload/validate.
    let mut tampered = reloaded.clone();
    tampered
        .parameters
        .insert("extra".into(), CanonicalParamValue::Bool(true));
    assert!(matches!(
        tampered.validate(),
        Err(ResearchError::IntegrityMismatch(_))
    ));

    // Revising creates a fresh Draft leaving original locked spec intact.
    let revised = locked
        .revise("exp-m7c-test-v2", "add trigram parameter")
        .unwrap();
    assert_eq!(revised.lifecycle_state, ExperimentLifecycleState::Draft);
    assert!(revised.lock_digest.is_none());
    assert_eq!(revised.revises.as_deref(), Some("exp-m7c-test-v1"));
    assert_eq!(locked.verify_lock_digest().unwrap(), lock_digest);
}

#[test]
fn on_disk_case002_hypotheses_and_locked_experiment_verify_cleanly() {
    let hyp_path = case002_dir().join("hypotheses/hypothesis_registry.json");
    let reg = HypothesisRegistry::load_json(&hyp_path).expect("load CASE-002 hypothesis registry");
    assert_eq!(reg.schema_version, HYPOTHESIS_REGISTRY_SCHEMA_VERSION);
    let reg_digest = reg.verify_embedded_digest().unwrap();
    assert_eq!(reg.list().len(), 3);
    assert!(reg.get("H1-MECHANICAL-GENERATION").is_some());
    assert!(reg.get("H2-ENCODED-NATURAL-LANGUAGE").is_some());
    assert!(reg.get("H3-HYBRID-MIXED-SYSTEM").is_some());
    for h in reg.list() {
        h.verify_embedded_digest().unwrap();
        assert!(matches!(
            h.measurable_predictions.as_slice(),
            [PredictionSpec::NotYetSpecified { .. }]
        ));
    }

    let exp_path = case002_dir().join("experiments/exp_m7c_baseline_v1.locked.json");
    let exp = LockedExperimentDefinition::load_json(&exp_path)
        .expect("load CASE-002 locked baseline experiment");
    assert_eq!(
        exp.lifecycle_state,
        ExperimentLifecycleState::PredictionsLocked
    );
    assert_eq!(exp.hypothesis_registry_digest, reg_digest);
    exp.verify_lock_digest().unwrap();
}
