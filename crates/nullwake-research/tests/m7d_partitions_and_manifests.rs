//! M7D foundation tests: partition disjointness, cross-witness leakage guards,
//! section-level grouping, reproducibility manifest volatile metadata isolation,
//! locked evaluation-mode enforcement, and on-disk CASE-002 verification.

use std::collections::BTreeMap;
use std::path::PathBuf;

use nullwake_research::{
    hash_bytes, CanonicalParamValue, CaseId, CaseManifest, EvaluationMode,
    ExperimentLifecycleState, ExperimentReproducibilityManifest, LockedExperimentDefinition,
    MeasurementDefinitionRef, PartitionGroupingRule, PartitionItem, PartitionManifest,
    PartitionRole, PlannedComparisonSpec, ResearchError, VolatileExecutionInfo,
    CANONICAL_NO_FLOAT_DIGEST_STRATEGY, LOCKED_EXPERIMENT_SCHEMA_VERSION,
    PARTITION_MANIFEST_SCHEMA_VERSION, REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION,
};

fn case002_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

fn sample_partition(grouping_rule: PartitionGroupingRule) -> PartitionManifest {
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    let mut partitions = BTreeMap::new();
    partitions.insert(
        PartitionRole::Development,
        vec![
            PartitionItem {
                unit_id: "f1v".into(),
                group_key: "herbal".into(),
                witness_ids: vec!["W-ZL3B".into(), "W-IT2A".into()],
                declared_groups: BTreeMap::new(),
            },
            PartitionItem {
                unit_id: "f2r".into(),
                group_key: "herbal".into(),
                witness_ids: vec!["W-ZL3B".into(), "W-IT2A".into()],
                declared_groups: BTreeMap::new(),
            },
        ],
    );
    partitions.insert(
        PartitionRole::Validation,
        vec![PartitionItem {
            unit_id: "f1r".into(),
            group_key: "text_only".into(),
            witness_ids: vec!["W-ZL3B".into(), "W-IT2A".into()],
            declared_groups: BTreeMap::new(),
        }],
    );
    partitions.insert(
        PartitionRole::HeldOut,
        vec![PartitionItem {
            unit_id: "f75r".into(),
            group_key: "biological".into(),
            witness_ids: vec!["W-ZL3B".into(), "W-IT2A".into()],
            declared_groups: BTreeMap::new(),
        }],
    );
    PartitionManifest {
        schema_version: PARTITION_MANIFEST_SCHEMA_VERSION.into(),
        case_id: cid,
        partition_id: "part-test-v1".into(),
        grouping_rule,
        corpus_catalog_digest: hash_bytes(b"corpus-catalog"),
        partitions,
        notes: vec!["Test partition".into()],
        enforced_groupings: vec![],
        unknown_group_policy: None,
        partition_digest: None,
    }
}

#[test]
fn partition_enforces_disjointness_and_prevents_cross_witness_folio_leakage() {
    // 1. Overlapping canonical folio between development and held_out must be rejected.
    let mut overlapping = sample_partition(PartitionGroupingRule::FolioLevel);
    overlapping
        .partitions
        .get_mut(&PartitionRole::HeldOut)
        .unwrap()
        .push(PartitionItem {
            unit_id: "f1v".into(),
            group_key: "herbal".into(),
            witness_ids: vec!["W-VT0E".into()],
            declared_groups: BTreeMap::new(),
        });
    assert!(matches!(
        overlapping.validate(),
        Err(ResearchError::Validation(_))
    ));

    // 2. Duplicate unit within same role is rejected.
    let mut dup_same = sample_partition(PartitionGroupingRule::FolioLevel);
    dup_same
        .partitions
        .get_mut(&PartitionRole::Development)
        .unwrap()
        .push(PartitionItem {
            unit_id: "f1v".into(),
            group_key: "herbal".into(),
            witness_ids: vec!["W-IT2A".into()],
            declared_groups: BTreeMap::new(),
        });
    assert!(matches!(
        dup_same.validate(),
        Err(ResearchError::Validation(_))
    ));

    // 3. Attempting to bypass folio disjointness by putting witness prefixes on unit_id is rejected.
    let mut witness_prefixed = sample_partition(PartitionGroupingRule::FolioLevel);
    witness_prefixed
        .partitions
        .get_mut(&PartitionRole::HeldOut)
        .unwrap()
        .push(PartitionItem {
            unit_id: "W-VT0E:f1v".into(),
            group_key: "herbal".into(),
            witness_ids: vec!["W-VT0E".into()],
            declared_groups: BTreeMap::new(),
        });
    assert!(matches!(
        witness_prefixed.validate(),
        Err(ResearchError::Validation(_) | ResearchError::NamespaceViolation(_))
    ));
}

#[test]
fn section_level_grouping_rejects_split_sections_while_folio_level_allows() {
    let mut split_section = sample_partition(PartitionGroupingRule::SectionLevel);
    split_section
        .partitions
        .get_mut(&PartitionRole::HeldOut)
        .unwrap()
        .push(PartitionItem {
            unit_id: "f76r".into(),
            group_key: "text_only".into(),
            witness_ids: vec!["W-ZL3B".into()],
            declared_groups: BTreeMap::new(),
        });
    assert!(matches!(
        split_section.validate(),
        Err(ResearchError::Validation(_))
    ));

    split_section.grouping_rule = PartitionGroupingRule::FolioLevel;
    let digested = split_section.with_digest().expect("folio_level valid");
    assert!(digested.verify_digest().is_ok());

    // Tampering after digest computation fails verify_digest.
    let mut tampered = digested;
    tampered.notes.push("post-lock tamper".into());
    assert!(matches!(
        tampered.verify_digest(),
        Err(ResearchError::IntegrityMismatch(_))
    ));
}

#[test]
fn locked_experiment_enforces_confirmatory_partition_binding_and_mode_immutability() {
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    let prof_sha = hash_bytes(b"profile");
    let mut draft = LockedExperimentDefinition {
        schema_version: LOCKED_EXPERIMENT_SCHEMA_VERSION.into(),
        case_id: cid,
        experiment_id: "exp-m7d-test-v1".into(),
        title: "Test M7D Confirmatory Spec".into(),
        research_question: "Does confirmatory mode require partition lock?".into(),
        hypothesis_ids: vec!["H1-TEST".into()],
        hypothesis_registry_digest: hash_bytes(b"hyp"),
        corpus_catalog_digest: hash_bytes(b"cat"),
        source_ids: vec!["SRC-1".into()],
        witness_ids: vec!["W-ZL3B".into()],
        normalization_profile_ids: vec!["norm-eva-conservative-v1".into()],
        normalization_profile_digests: BTreeMap::from([(
            "norm-eva-conservative-v1".into(),
            prof_sha,
        )]),
        measurement_definitions: vec![MeasurementDefinitionRef {
            measurement_id: "M1".into(),
            measurement_kind: "glyph_frequencies".into(),
            description: "Exact counts".into(),
            parameters: BTreeMap::new(),
        }],
        parameters: BTreeMap::from([(
            "ngram_orders".into(),
            CanonicalParamValue::List(vec![CanonicalParamValue::Unsigned(2)]),
        )]),
        inclusion_criteria: vec!["Include 6 folios.".into()],
        exclusion_criteria: vec!["Exclude '?'.".into()],
        planned_comparisons: vec![PlannedComparisonSpec {
            comparison_id: "CMP-1".into(),
            left_witness_id: "W-ZL3B".into(),
            right_witness_id: "W-ZL3B".into(),
            normalization_profile_id: "norm-eva-conservative-v1".into(),
            rationale: "Self check".into(),
        }],
        evaluation_criteria: vec!["Insufficient evidence default.".into()],
        implementation_version: "0.1.0".into(),
        lifecycle_state: ExperimentLifecycleState::Draft,
        lifecycle_history: vec![],
        revises: None,
        revision_reason: None,
        partition_id: None,
        partition_manifest_digest: None,
        evaluation_mode: Some(EvaluationMode::ConfirmatoryHeldOut),
        random_seed: Some(0),
        digest_strategy: CANONICAL_NO_FLOAT_DIGEST_STRATEGY.into(),
        trust_limitation: "Local SHA-256 only.".into(),
        lock_digest: None,
    };

    // ConfirmatoryHeldOut without partition_id / partition_manifest_digest must fail.
    assert!(matches!(
        draft.validate(),
        Err(ResearchError::Validation(_))
    ));

    // Exploratory mode without partition locks cleanly, then cannot be mutated into ConfirmatoryHeldOut.
    draft.evaluation_mode = Some(EvaluationMode::Exploratory);
    let locked = draft
        .register("register exploratory", None, None)
        .unwrap()
        .lock("lock exploratory", None, None)
        .unwrap();
    let mut retroactively_promoted = locked;
    retroactively_promoted.evaluation_mode = Some(EvaluationMode::ConfirmatoryHeldOut);
    retroactively_promoted.partition_id = Some("part-test-v1".into());
    retroactively_promoted.partition_manifest_digest = Some(hash_bytes(b"part"));
    assert!(matches!(
        retroactively_promoted.verify_lock_digest(),
        Err(ResearchError::IntegrityMismatch(_))
    ));
}

#[test]
fn reproducibility_manifest_ignores_volatile_metadata_and_detects_semantic_tamper() {
    let base = |executed_at: &str, os: &str, host: Option<&str>, commit: Option<&str>| {
        ExperimentReproducibilityManifest {
            schema_version: REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION.into(),
            case_id: CaseId::new("CASE-002-VOYNICH").unwrap(),
            experiment_id: "exp-m7d-heldout-v1".into(),
            experiment_lock_digest: hash_bytes(b"lock"),
            hypothesis_registry_digest: hash_bytes(b"hyp"),
            corpus_catalog_digest: hash_bytes(b"cat"),
            partition_id: Some("part-m7d-6f-section-v1".into()),
            partition_manifest_digest: Some(hash_bytes(b"part")),
            input_source_digests: BTreeMap::from([("W-ZL3B".into(), hash_bytes(b"raw"))]),
            normalization_profile_digests: BTreeMap::from([(
                "norm-eva-conservative-v1".into(),
                hash_bytes(b"prof"),
            )]),
            implementation_version: "0.1.0".into(),
            random_seed: Some(0),
            output_artifact_digests: BTreeMap::from([(
                "held_out_report".into(),
                hash_bytes(b"report"),
            )]),
            known_limitations: vec!["6-folio validation fixture only".into()],
            volatile_metadata: VolatileExecutionInfo {
                executed_at_utc: executed_at.into(),
                os: os.into(),
                arch: "x86_64".into(),
                host_label: host.map(str::to_string),
                git_commit: commit.map(str::to_string),
                tool_command: Some("nullwake voynich run-held-out".into()),
            },
            deterministic_digest: None,
        }
        .with_deterministic_digest()
        .unwrap()
    };

    let m1 = base(
        "2026-12-16T10:00:00Z",
        "windows",
        Some("WORKSTATION-A"),
        Some("1cf86ab"),
    );
    let mut m2 = base(
        "2026-12-17T23:59:59Z",
        "linux",
        Some("CI-RUNNER-9"),
        Some("deadbee"),
    );
    assert_eq!(m1.deterministic_digest, m2.deterministic_digest);

    // Semantic change triggers mismatch.
    m2.random_seed = Some(42);
    assert!(matches!(
        m2.verify_deterministic_digest(),
        Err(ResearchError::IntegrityMismatch(_))
    ));
}

#[test]
fn on_disk_case002_m7c_lock_and_m7d_artifacts_verify_cleanly() {
    let dir = case002_dir();
    let case_manifest = CaseManifest::load_json(&dir.join("case_manifest.json")).unwrap();
    case_manifest.verify_embedded_digest().unwrap();

    // M7C locked spec remains byte-identical & digest-identical after M7D extensions.
    let m7c = LockedExperimentDefinition::load_json(
        &dir.join("experiments/exp_m7c_baseline_v1.locked.json"),
    )
    .unwrap();
    assert_eq!(
        m7c.verify_lock_digest().unwrap(),
        "6471a039e5460e3aef56732eed5ff1ecbfaa1b1c1796d4f8a5f5453347ec4f22"
    );
    assert!(m7c.partition_id.is_none());

    let partition =
        PartitionManifest::load_json(&dir.join("partitions/part_m7d_6f_section_v1.json")).unwrap();
    let part_digest = partition.verify_digest().unwrap();
    assert_eq!(
        part_digest,
        "57b44952aed8009f453bb6348d689f18b92a637e82ff58df0dcdb850e6bd8e8c"
    );

    let m7d = LockedExperimentDefinition::load_json(
        &dir.join("experiments/exp_m7d_heldout_v1.locked.json"),
    )
    .unwrap();
    assert_eq!(
        m7d.verify_lock_digest().unwrap(),
        "5924924f3bd350833d996b611ab54ede99bff393a1d5c299d563996e258f927e"
    );
    assert_eq!(m7d.partition_id.as_deref(), Some("part-m7d-6f-section-v1"));
    assert_eq!(
        m7d.partition_manifest_digest.as_deref(),
        Some(part_digest.as_str())
    );
    assert_eq!(
        m7d.evaluation_mode,
        Some(EvaluationMode::ConfirmatoryHeldOut)
    );
}
