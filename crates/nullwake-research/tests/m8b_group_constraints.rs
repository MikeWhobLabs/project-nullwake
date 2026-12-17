//! M8B unit tests for domain-neutral multi-axis grouping constraints,
//! unknown group handling policies, InfrastructureValidationFixture mode, and
//! backward compatibility with M7D/M8A manifests.

use std::collections::BTreeMap;
use std::path::PathBuf;

use nullwake_research::{
    hash_bytes, CaseId, EvaluationMode, GroupingConstraint, LockedExperimentDefinition,
    PartitionGroupingRule, PartitionItem, PartitionManifest, PartitionRole, ResearchError,
    UnknownGroupPolicy, PARTITION_MANIFEST_SCHEMA_VERSION,
};

fn case002_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

#[test]
fn partition_manifest_enforces_multi_axis_declared_groups_and_preserves_m7d_m8a_digests() {
    let dir = case002_dir();

    // Locked M7D & M8A manifests stay 100% digest-compatible after adding M8B optional fields.
    let m7d_part =
        PartitionManifest::load_json(&dir.join("partitions/part_m7d_6f_section_v1.json")).unwrap();
    assert_eq!(
        m7d_part.verify_digest().unwrap(),
        "57b44952aed8009f453bb6348d689f18b92a637e82ff58df0dcdb850e6bd8e8c"
    );
    assert_eq!(
        m7d_part.effective_groupings(),
        vec![GroupingConstraint::Folio, GroupingConstraint::Section]
    );

    let m8a_part =
        PartitionManifest::load_json(&dir.join("partitions/part_m8a_6f_quire_corrected_v2.json"))
            .unwrap();
    assert_eq!(
        m8a_part.verify_digest().unwrap(),
        "7f470233b4d34142462596b534f7712960e42c6cea4215d578b92cd5ab710ca4"
    );
    assert_eq!(
        m8a_part.effective_groupings(),
        vec![GroupingConstraint::Folio]
    );

    let m7d_exp = LockedExperimentDefinition::load_json(
        &dir.join("experiments/exp_m7d_heldout_v1.locked.json"),
    )
    .unwrap();
    assert_eq!(
        m7d_exp.verify_lock_digest().unwrap(),
        "5924924f3bd350833d996b611ab54ede99bff393a1d5c299d563996e258f927e"
    );

    // M8B 80-folio partition loads cleanly and enforces 4 explicit constraints.
    let m8b_part = PartitionManifest::load_json(
        &dir.join("research_corpus/partitions/part_m8b_80f_quire_section_v1.json"),
    )
    .unwrap();
    m8b_part.verify_digest().unwrap();
    assert_eq!(
        m8b_part.enforced_groupings,
        vec![
            GroupingConstraint::Folio,
            GroupingConstraint::Bifolium,
            GroupingConstraint::Quire,
            GroupingConstraint::Section,
        ]
    );

    // Duplicate enforced constraint must fail validation.
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    let mut parts = BTreeMap::new();
    parts.insert(
        PartitionRole::Development,
        vec![PartitionItem {
            unit_id: "f1r".into(),
            group_key: "f1r".into(),
            witness_ids: vec!["W-ZL3B".into()],
            declared_groups: BTreeMap::from([(GroupingConstraint::Quire, "Q1".into())]),
        }],
    );
    parts.insert(
        PartitionRole::HeldOut,
        vec![PartitionItem {
            unit_id: "f2r".into(),
            group_key: "f2r".into(),
            witness_ids: vec!["W-ZL3B".into()],
            declared_groups: BTreeMap::from([(GroupingConstraint::Quire, "Q1".into())]),
        }],
    );
    let mut m = PartitionManifest {
        schema_version: PARTITION_MANIFEST_SCHEMA_VERSION.into(),
        case_id: cid,
        partition_id: "part-dup-check".into(),
        grouping_rule: PartitionGroupingRule::FolioLevel,
        corpus_catalog_digest: hash_bytes(b"cat"),
        partitions: parts,
        notes: vec![],
        enforced_groupings: vec![GroupingConstraint::Folio, GroupingConstraint::Quire],
        unknown_group_policy: Some(UnknownGroupPolicy::RejectUnknown),
        partition_digest: None,
    };
    // Declared Quire "Q1" spanning Development and HeldOut fails immediately.
    assert!(matches!(m.validate(), Err(ResearchError::Validation(_))));

    // Duplicate entry in enforced_groupings fails.
    m.partitions.get_mut(&PartitionRole::HeldOut).unwrap()[0]
        .declared_groups
        .insert(GroupingConstraint::Quire, "Q13".into());
    m.enforced_groupings = vec![GroupingConstraint::Quire, GroupingConstraint::Quire];
    assert!(matches!(m.validate(), Err(ResearchError::Validation(_))));

    // New EvaluationMode serializes cleanly without touching existing variants.
    let mode_json =
        serde_json::to_string(&EvaluationMode::InfrastructureValidationFixture).unwrap();
    assert_eq!(mode_json, "\"infrastructure_validation_fixture\"");
}
