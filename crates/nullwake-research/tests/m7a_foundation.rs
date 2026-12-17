//! M7A foundation tests for `nullwake-research`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use nullwake_research::{
    hash_bytes, hash_json, CaseDomain, CaseId, CaseManifest, CaseNamespace, CaseRegistry,
    CaseStatus, CatalogReference, ExecutionEnvironmentInfo, ExperimentLifecycleState,
    ExperimentResultEnvelope, InputArtifactRef, OutcomeClassification, ReproducibilityMetadata,
    ResearchError, ResearchExperimentSpec, CASE_MANIFEST_SCHEMA_VERSION, DEFAULT_INTEGRITY_NOTE,
    EXPERIMENT_SPEC_SCHEMA_VERSION, REPRODUCIBILITY_SCHEMA_VERSION, RESULT_ENVELOPE_SCHEMA_VERSION,
};

fn valid_voynich_manifest_without_digest() -> CaseManifest {
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    CaseManifest {
        schema_version: CASE_MANIFEST_SCHEMA_VERSION.into(),
        case_id: cid.clone(),
        title: "Voynich Manuscript Investigation".into(),
        subject: "Beinecke MS 408 (Voynich Manuscript) writing system".into(),
        summary: "Evidence-driven comparative evaluation of competing explanations.".into(),
        domain: CaseDomain::ManuscriptCorpusInvestigation,
        status: CaseStatus::Proposed,
        namespace: CaseNamespace::default_for(cid),
        created_utc: Some("2026-12-16T00:00:00Z".into()),
        updated_utc: None,
        epistemic_boundaries: vec![
            "Nullwake evaluates explanations; it does not manufacture certainty.".into(),
        ],
        catalog_refs: vec![],
        tags: vec!["voynich".into()],
        trust_limitation: "Local SHA-256 digest only; no external trust root.".into(),
        manifest_digest: None,
    }
}

#[test]
fn case_id_validation_enforces_safe_uppercase_identifiers() {
    assert!(CaseId::new("CASE-001-DYATLOV").is_ok());
    assert!(CaseId::new("CASE-002-VOYNICH").is_ok());
    assert!(CaseId::new("SYN_001").is_ok());

    for bad in [
        "",
        "C1",
        "case-002",
        "../CASE-002",
        "CASE/002",
        "CASE\\002",
        "CASE 002",
        "-CASE-002",
    ] {
        assert!(CaseId::new(bad).is_err(), "expected '{bad}' to be rejected");
    }
}

#[test]
fn namespace_isolation_and_traversal_guards() {
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    let ns = CaseNamespace::default_for(cid);
    assert_eq!(ns.data_dir_name, "CASE-002-VOYNICH");
    assert_eq!(ns.output_dir_name, "CASE-002-VOYNICH");

    let cases_root = PathBuf::from("cases");
    let runs_root = PathBuf::from("runs");
    assert_eq!(
        ns.case_root(&cases_root),
        PathBuf::from("cases/CASE-002-VOYNICH")
    );
    assert_eq!(
        ns.output_root(&runs_root),
        PathBuf::from("runs/CASE-002-VOYNICH")
    );
    let exp_dir = ns
        .experiment_output_dir(&runs_root, "exp-001-baseline")
        .unwrap();
    assert_eq!(
        exp_dir,
        PathBuf::from("runs/CASE-002-VOYNICH/exp-001-baseline")
    );

    for bad_exp in ["", ".", "..", "../escape", "a/b", "a\\b", "a:b", "exp 1"] {
        assert!(
            matches!(
                ns.experiment_output_dir(&runs_root, bad_exp),
                Err(ResearchError::NamespaceViolation(_))
            ),
            "expected '{bad_exp}' to trigger NamespaceViolation"
        );
    }
}

#[test]
fn case_manifest_digest_roundtrip_and_tamper_detection() {
    let manifest = valid_voynich_manifest_without_digest()
        .with_digest()
        .unwrap();
    let digest = manifest.verify_embedded_digest().unwrap();
    assert_eq!(digest.len(), 64);

    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("case_manifest.json");
    manifest.write_json(&path).unwrap();
    let loaded = CaseManifest::load_json(&path).unwrap();
    assert_eq!(loaded, manifest);

    let mut tampered = loaded.clone();
    tampered.summary.push_str(" tampered");
    assert!(matches!(
        tampered.validate(),
        Err(ResearchError::IntegrityMismatch(_))
    ));
}

#[test]
fn case_registry_rejects_duplicate_ids_and_namespace_collisions() {
    let mut reg = CaseRegistry::new();
    let m1 = valid_voynich_manifest_without_digest()
        .with_digest()
        .unwrap();
    reg.register(m1.clone()).unwrap();

    // Duplicate case_id rejected
    assert!(matches!(reg.register(m1), Err(ResearchError::Registry(_))));

    // Distinct case_id claiming the same output_dir_name rejected
    let cid2 = CaseId::new("CASE-003-OTHER").unwrap();
    let m2 = CaseManifest {
        schema_version: CASE_MANIFEST_SCHEMA_VERSION.into(),
        case_id: cid2.clone(),
        title: "Other Case".into(),
        subject: "Subject".into(),
        summary: "Summary".into(),
        domain: CaseDomain::GeneralInvestigation,
        status: CaseStatus::Proposed,
        namespace: CaseNamespace {
            case_id: cid2,
            data_dir_name: "CASE-003-OTHER".into(),
            output_dir_name: "CASE-002-VOYNICH".into(),
        },
        created_utc: None,
        updated_utc: None,
        epistemic_boundaries: vec!["Boundary".into()],
        catalog_refs: vec![],
        tags: vec![],
        trust_limitation: "Local digest only.".into(),
        manifest_digest: None,
    }
    .with_digest()
    .unwrap();

    assert!(matches!(
        reg.register(m2),
        Err(ResearchError::NamespaceViolation(_))
    ));
}

#[test]
fn catalog_reference_rejects_traversal_and_bad_digests() {
    let bad_path = CatalogReference {
        ref_id: "REF-1".into(),
        kind: "ingest".into(),
        relative_path: "../CASE-001-DYATLOV/ingest.json".into(),
        expected_digest: None,
        expected_file_sha256: None,
        locked: true,
        notes: None,
    };
    assert!(bad_path.validate().is_err());

    let bad_hex = CatalogReference {
        ref_id: "REF-2".into(),
        kind: "ingest".into(),
        relative_path: "sources/catalog.json".into(),
        expected_digest: Some("not-a-sha256".into()),
        expected_file_sha256: None,
        locked: false,
        notes: None,
    };
    assert!(bad_hex.validate().is_err());
}

#[test]
fn experiment_lifecycle_forward_dag_locking_and_revision() {
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    let sample_sha = hash_bytes(b"sample-input");
    let draft = ResearchExperimentSpec {
        schema_version: EXPERIMENT_SPEC_SCHEMA_VERSION.into(),
        case_id: cid,
        experiment_id: "exp-001-draft".into(),
        title: "Minimal Lifecycle Test".into(),
        research_question: "Does spec locking reject mutation?".into(),
        hypothesis_ids: vec!["H1-MECHANICAL".into()],
        hypothesis_catalog_digest: None,
        input_refs: vec![InputArtifactRef {
            input_id: "IN-1".into(),
            source_id: "SRC-1".into(),
            relative_path: "sources/sample.txt".into(),
            file_sha256: sample_sha,
            canonical_digest: None,
            role: "primary_witness".into(),
        }],
        parameters: BTreeMap::from([("n_gram".into(), serde_json::json!(2))]),
        seed: Some(42),
        split_id: Some("split-v1".into()),
        lifecycle_state: ExperimentLifecycleState::Draft,
        lifecycle_history: vec![],
        revises: None,
        revision_reason: None,
        known_limitations: vec!["Synthetic test only.".into()],
        spec_digest: None,
    }
    .with_digest()
    .unwrap();

    let registered = draft
        .clone()
        .transition_to(
            ExperimentLifecycleState::Registered,
            "registered prior to locking",
            Some("investigator".into()),
            None,
        )
        .unwrap();
    let locked = registered
        .lock_predictions("locked predictions before evaluation", None, None)
        .unwrap();
    assert!(locked.lifecycle_state.is_definition_immutable());

    // Illegal backward transition rejected
    let back_to_draft = locked.clone().transition_to(
        ExperimentLifecycleState::Draft,
        "attempt revert",
        None,
        None,
    );
    assert!(matches!(
        back_to_draft,
        Err(ResearchError::LifecycleViolation(_))
    ));

    // Locking without hypothesis_ids rejected
    let mut no_hyp = draft.clone();
    no_hyp.hypothesis_ids.clear();
    let no_hyp_reg = no_hyp
        .with_digest()
        .unwrap()
        .transition_to(ExperimentLifecycleState::Registered, "reg", None, None)
        .unwrap();
    assert!(matches!(
        no_hyp_reg.lock_predictions("try lock", None, None),
        Err(ResearchError::LifecycleViolation(_))
    ));

    // Full completion -> archival path
    let completed = locked
        .clone()
        .transition_to(ExperimentLifecycleState::Running, "run", None, None)
        .unwrap()
        .transition_to(ExperimentLifecycleState::Completed, "done", None, None)
        .unwrap()
        .transition_to(ExperimentLifecycleState::Archived, "archive", None, None)
        .unwrap();
    assert!(matches!(
        completed.transition_to(ExperimentLifecycleState::Invalidated, "late", None, None),
        Err(ResearchError::LifecycleViolation(_))
    ));

    // Revising creates a new Draft preserving original unchanged
    let revised = locked
        .revise("exp-001-rev2", "adjust parameter n_gram")
        .unwrap();
    assert_eq!(revised.lifecycle_state, ExperimentLifecycleState::Draft);
    assert_eq!(revised.revises.as_deref(), Some("exp-001-draft"));
    assert_ne!(revised.spec_digest, locked.spec_digest);
}

#[test]
fn result_envelope_semantic_digest_ignores_non_semantic_environment() {
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    let spec_digest = hash_json(&"spec-v1").unwrap();
    let repro = ReproducibilityMetadata {
        schema_version: REPRODUCIBILITY_SCHEMA_VERSION.into(),
        case_id: cid.clone(),
        experiment_id: "exp-001-env-test".into(),
        spec_digest,
        input_digests: BTreeMap::from([("witness-a".into(), hash_bytes(b"witness-a"))]),
        seed: Some(7),
        implementation_name: "nullwake-research".into(),
        implementation_version: "0.1.0".into(),
        algorithm_version: "m7a-test-1.0.0".into(),
        integrity_note: DEFAULT_INTEGRITY_NOTE.into(),
        trust_root: None,
    };

    let env_a = ExperimentResultEnvelope {
        schema_version: RESULT_ENVELOPE_SCHEMA_VERSION.into(),
        case_id: cid.clone(),
        experiment_id: "exp-001-env-test".into(),
        hypothesis_ids: vec!["H1".into()],
        lifecycle_state: ExperimentLifecycleState::Completed,
        reproducibility: repro.clone(),
        payload: serde_json::json!({"count": 100}),
        outcome_classification: OutcomeClassification::Inconclusive,
        known_limitations: vec!["Test limitation".into()],
        epistemic_note: "Statistical compatibility is not proof of causation.".into(),
        environment: Some(ExecutionEnvironmentInfo {
            os: "windows".into(),
            arch: "x86_64".into(),
            wall_clock_utc: Some("2026-12-16T10:00:00Z".into()),
            host_label: Some("host-alpha".into()),
        }),
        semantic_digest: None,
    }
    .with_semantic_digest()
    .unwrap();

    let mut env_b = env_a.clone();
    env_b.environment = Some(ExecutionEnvironmentInfo {
        os: "linux".into(),
        arch: "aarch64".into(),
        wall_clock_utc: Some("2026-12-17T12:34:56Z".into()),
        host_label: Some("host-beta".into()),
    });
    assert_eq!(
        env_a.compute_semantic_digest().unwrap(),
        env_b.compute_semantic_digest().unwrap()
    );
    assert!(env_b.verify_semantic_digest().is_ok());

    let mut tampered = env_a.clone();
    tampered.outcome_classification = OutcomeClassification::SupportedWithinTestedConstraints;
    assert!(matches!(
        tampered.verify_semantic_digest(),
        Err(ResearchError::IntegrityMismatch(_))
    ));
}

#[test]
fn workspace_case_002_voynich_manifest_on_disk_is_valid() {
    let manifest_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../cases/CASE-002-VOYNICH/case_manifest.json");
    let loaded = CaseManifest::load_json(&manifest_path).expect("load CASE-002 case_manifest.json");
    assert_eq!(loaded.case_id.as_str(), "CASE-002-VOYNICH");
    assert_eq!(loaded.domain, CaseDomain::ManuscriptCorpusInvestigation);
    assert_eq!(loaded.status, CaseStatus::Proposed);
    assert_eq!(loaded.namespace.data_dir_name, "CASE-002-VOYNICH");
    assert_eq!(loaded.namespace.output_dir_name, "CASE-002-VOYNICH");
    loaded
        .verify_embedded_digest()
        .expect("CASE-002 manifest_digest must match canonical digest");

    let cases_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases");
    let reg = CaseRegistry::discover_from_cases_dir(&cases_dir).expect("discover cases");
    assert!(reg.get("CASE-002-VOYNICH").is_some());
}
