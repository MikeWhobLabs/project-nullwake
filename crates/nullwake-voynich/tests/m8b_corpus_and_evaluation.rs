//! M8B corpus expansion, multi-axis partition constraint enforcement,
//! research evaluation metrics, correlated block-bootstrap uncertainty, and
//! access-separated Dev/Val vs. Locked Held-Out protocol tests.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use nullwake_research::{
    GroupingConstraint, HypothesisRegistry, LockedExperimentDefinition, OutcomeClassification,
    PartitionGroupingRule, PartitionItem, PartitionManifest, PartitionRole, UnknownGroupPolicy,
    VolatileExecutionInfo, PARTITION_MANIFEST_SCHEMA_VERSION,
};
use nullwake_voynich::{
    compute_research_metrics, validate_corpus_on_disk, validate_partition_against_corpus,
    verify_research_evaluation_bundle, DevelopmentValidationView, EvaluationConfig, FolioId,
    LockedHeldOutEvaluationRunner, PairwiseIndependence, VoynichCorpusCatalog, VoynichError,
};
use tempfile::TempDir;

fn case002_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

fn research_dir() -> PathBuf {
    case002_dir().join("research_corpus")
}

fn load_m8b_catalog() -> VoynichCorpusCatalog {
    VoynichCorpusCatalog::load_json(&research_dir().join("corpus_catalog_m8b_v1.json")).unwrap()
}

fn make_partition(
    cat: &VoynichCorpusCatalog,
    id: &str,
    dev: &[&str],
    val: &[&str],
    held: &[&str],
    enforced: Vec<GroupingConstraint>,
    policy: UnknownGroupPolicy,
) -> PartitionManifest {
    let to_items = |ids: &[&str]| -> Vec<PartitionItem> {
        ids.iter()
            .map(|fid_s| {
                let fid = FolioId::new(*fid_s).unwrap();
                let witness_ids: Vec<String> = cat
                    .witnesses
                    .iter()
                    .filter(|(_, w)| w.covered_folios.contains(&fid))
                    .map(|(wid, _)| wid.clone())
                    .collect();
                PartitionItem {
                    unit_id: fid.as_str().to_string(),
                    group_key: fid.as_str().to_string(),
                    witness_ids,
                    declared_groups: BTreeMap::new(),
                }
            })
            .collect()
    };
    let mut parts = BTreeMap::new();
    parts.insert(PartitionRole::Development, to_items(dev));
    if !val.is_empty() {
        parts.insert(PartitionRole::Validation, to_items(val));
    }
    parts.insert(PartitionRole::HeldOut, to_items(held));

    PartitionManifest {
        schema_version: PARTITION_MANIFEST_SCHEMA_VERSION.into(),
        case_id: cat.case_id.clone(),
        partition_id: id.into(),
        grouping_rule: PartitionGroupingRule::FolioLevel,
        corpus_catalog_digest: cat.verify_embedded_digest().unwrap(),
        partitions: parts,
        notes: vec!["M8B test partition".into()],
        enforced_groupings: enforced,
        unknown_group_policy: Some(policy),
        partition_digest: None,
    }
    .with_digest()
    .unwrap()
}

#[test]
fn partition_enforces_quire_bifolium_hand_currier_and_rejects_self_declared_lies() {
    let cat = load_m8b_catalog();

    // 1. Quire leakage: Q1 folios split across Development (f1r) and HeldOut (f8v) must fail.
    let quire_leak = make_partition(
        &cat,
        "test-quire-leak",
        &["f1r", "f1v"],
        &[],
        &["f8v", "f75r"],
        vec![GroupingConstraint::Quire],
        UnknownGroupPolicy::RejectUnknown,
    );
    assert!(matches!(
        validate_partition_against_corpus(&quire_leak, &cat),
        Err(VoynichError::Validation(_))
    ));

    // 2. Bifolium leakage: f1r and f8v share bifolium Q1-B1! Splitting across Dev/HeldOut must fail.
    let bifolium_leak = make_partition(
        &cat,
        "test-bifolium-leak",
        &["f1r", "f1v"],
        &[],
        &["f8r", "f8v"],
        vec![GroupingConstraint::Bifolium],
        UnknownGroupPolicy::RejectUnknown,
    );
    assert!(matches!(
        validate_partition_against_corpus(&bifolium_leak, &cat),
        Err(VoynichError::Validation(_))
    ));

    // 3. Scribal-hand grouping: f1r (Hand 1, Q1) vs f99r (Hand 1, Q19) split across Dev/Val must fail when ScribalHand is enforced.
    let hand_leak = make_partition(
        &cat,
        "test-hand-leak",
        &["f1r", "f1v"],
        &["f99r"],
        &["f75r"],
        vec![GroupingConstraint::Quire, GroupingConstraint::ScribalHand],
        UnknownGroupPolicy::RejectUnknown,
    );
    assert!(matches!(
        validate_partition_against_corpus(&hand_leak, &cat),
        Err(VoynichError::Validation(_))
    ));

    // 4. Currier-language grouping: f1r (Currier A) vs f99r (Currier A) split across Dev/HeldOut must fail.
    let currier_leak = make_partition(
        &cat,
        "test-currier-leak",
        &["f1r"],
        &[],
        &["f99r"],
        vec![GroupingConstraint::CurrierLanguage],
        UnknownGroupPolicy::RejectUnknown,
    );
    assert!(matches!(
        validate_partition_against_corpus(&currier_leak, &cat),
        Err(VoynichError::Validation(_))
    ));

    // 5. Unknown metadata handling on Q11 (f71r has CurrierLanguage = None):
    // Under RejectUnknown -> rejected! Under AllowExplicitUnknown -> accepted & recorded explicitly!
    let mut unk_part = make_partition(
        &cat,
        "test-unknown-currier",
        &["f1r", "f1v"],
        &["f71r"],
        &["f75r", "f76r"],
        vec![
            GroupingConstraint::Quire,
            GroupingConstraint::CurrierLanguage,
        ],
        UnknownGroupPolicy::RejectUnknown,
    );
    assert!(matches!(
        validate_partition_against_corpus(&unk_part, &cat),
        Err(VoynichError::Validation(_))
    ));

    unk_part.unknown_group_policy = Some(UnknownGroupPolicy::AllowExplicitUnknown);
    unk_part.partition_digest = None;
    unk_part = unk_part.with_digest().unwrap();
    let summary = validate_partition_against_corpus(&unk_part, &cat).unwrap();
    assert!(summary.ok);
    assert_eq!(
        summary.unknown_metadata_folios[&GroupingConstraint::CurrierLanguage],
        vec!["f71r:validation".to_string()]
    );

    // 6. Never trust self-declared labels: falsely claiming f75r is Q1 must fail even inside Valid partition.
    let mut lying = make_partition(
        &cat,
        "test-lying-label",
        &["f1r"],
        &[],
        &["f75r"],
        vec![GroupingConstraint::Quire],
        UnknownGroupPolicy::RejectUnknown,
    );
    lying.partitions.get_mut(&PartitionRole::HeldOut).unwrap()[0]
        .declared_groups
        .insert(GroupingConstraint::Quire, "Q1".into());
    lying.partition_digest = None;
    lying = lying.with_digest().unwrap();
    assert!(matches!(
        validate_partition_against_corpus(&lying, &cat),
        Err(VoynichError::Validation(_))
    ));
}

#[test]
fn on_disk_80_folio_corpus_validates_enforces_lineage_and_rejects_substitution() {
    let dir = research_dir();
    let cat = load_m8b_catalog();
    assert_eq!(cat.folios.len(), 80);

    let disk_report = validate_corpus_on_disk(&cat, &dir).unwrap();
    assert!(disk_report.ok);
    assert_eq!(disk_report.verified_witnesses, 4);

    // Lineage assertions: W-IT2A vs W-VT0E must be Dependent; W-ZL3B vs W-IT2A Independent.
    let dep = disk_report
        .pairwise_independence
        .iter()
        .find(|p| {
            (p.witness_a == "W-IT2A" && p.witness_b == "W-VT0E")
                || (p.witness_a == "W-VT0E" && p.witness_b == "W-IT2A")
        })
        .unwrap();
    assert_eq!(dep.relation, PairwiseIndependence::Dependent);

    let indep = disk_report
        .pairwise_independence
        .iter()
        .find(|p| {
            (p.witness_a == "W-ZL3B" && p.witness_b == "W-IT2A")
                || (p.witness_a == "W-IT2A" && p.witness_b == "W-ZL3B")
        })
        .unwrap();
    assert_eq!(indep.relation, PairwiseIndependence::Independent);

    // Witness substitution negative test on isolated TempDir copy.
    let temp = TempDir::new().unwrap();
    let copy_dir = temp.path().join("rc");
    copy_dir_recursive(&dir, &copy_dir);
    let zl_bytes =
        std::fs::read(copy_dir.join("sources/raw/ZL3b-n_excerpt_m8b_80f.ivtff.txt")).unwrap();
    std::fs::write(
        copy_dir.join("sources/raw/IT2a-n_excerpt_m8b_80f.ivtff.txt"),
        zl_bytes,
    )
    .unwrap();
    assert!(matches!(
        validate_corpus_on_disk(&cat, &copy_dir),
        Err(VoynichError::IntegrityMismatch(_)) | Err(VoynichError::Validation(_))
    ));
}

fn copy_dir_recursive(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

#[test]
fn research_metrics_bootstrap_and_access_isolation_work_deterministically() {
    let dir = research_dir();
    let cat = load_m8b_catalog();
    let part =
        PartitionManifest::load_json(&dir.join("partitions/part_m8b_80f_quire_section_v1.json"))
            .unwrap();

    // 1. DevelopmentValidationView structurally isolates HeldOut folios (Q13: 20 folios).
    let view = DevelopmentValidationView::load(
        &cat,
        &part,
        &dir,
        &[
            "W-ZL3B".into(),
            "W-IT2A".into(),
            "W-VT0E".into(),
            "W-CD2A".into(),
        ],
        &[
            "norm-eva-conservative-v1".into(),
            "norm-currier-conservative-v1".into(),
        ],
    )
    .unwrap();
    assert_eq!(view.held_out_count(), 20);
    assert!(view
        .document(PartitionRole::HeldOut, "W-ZL3B", "norm-eva-conservative-v1")
        .is_err());
    assert!(view.accessible_folios(PartitionRole::HeldOut).is_err());

    let dev_folios = view.accessible_folios(PartitionRole::Development).unwrap();
    let held_set: BTreeSet<FolioId> = part
        .units_for(PartitionRole::HeldOut)
        .into_iter()
        .map(|i| FolioId::new(&i.unit_id).unwrap())
        .collect();
    assert!(dev_folios.is_disjoint(&held_set));

    // Check unknown Currier classification preserved in Validation view (Q11 is in Validation).
    let val_doc = view
        .document(
            PartitionRole::Validation,
            "W-ZL3B",
            "norm-eva-conservative-v1",
        )
        .unwrap();
    let m1 = compute_research_metrics(val_doc, &cat, 0, 50, 0).unwrap();
    let m2 = compute_research_metrics(val_doc, &cat, 0, 50, 0).unwrap();
    assert_eq!(m1, m2);
    assert!(m1.uncertainty_exclusions.total_excluded_tokens > 0);
    assert!(m1
        .section_variation
        .by_currier_language
        .iter()
        .any(|g| g.group_label == "unknown" && g.is_unknown_or_disputed));
    // Validation contains only 2 quires (Q11 & Q19) -> quire bootstrap must flag insufficient_sample_size!
    assert!(
        !m1.bootstrap_uncertainty
            .quire_bootstrap
            .sufficient_sample_size
    );
    assert!(
        m1.bootstrap_uncertainty
            .folio_bootstrap
            .sufficient_sample_size
    );

    // 2. Execute locked M8B evaluation spec & verify via independent re-execution.
    let spec = LockedExperimentDefinition::load_json(
        &dir.join("experiments/exp_m8b_research_eval_v1.locked.json"),
    )
    .unwrap();
    let hypotheses =
        HypothesisRegistry::load_json(&case002_dir().join("hypotheses/hypothesis_registry.json"))
            .unwrap();
    let cfg = EvaluationConfig::default_m8b();
    let volatile = VolatileExecutionInfo {
        executed_at_utc: "2026-12-16T18:30:00Z".into(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        host_label: Some("M8B-TEST".into()),
        git_commit: None,
        tool_command: Some("m8b-test".into()),
    };

    let (report, manifest) = LockedHeldOutEvaluationRunner::execute(
        &spec,
        &cat,
        &hypotheses,
        &part,
        &dir,
        &cfg,
        volatile,
    )
    .unwrap();

    assert_eq!(
        report.outcome_classification,
        OutcomeClassification::InsufficientEvidence
    );
    assert!(!report.missing_partition_coverage.is_empty()); // W-CD2A omits Q11, Q17, Q19!
    assert!(report
        .per_partition_metrics
        .contains_key(&PartitionRole::HeldOut));

    verify_research_evaluation_bundle(&spec, &cat, &hypotheses, &part, &dir, &report, &manifest)
        .unwrap();

    // Tampered report (even re-hashed!) fails verify_research_evaluation_bundle!
    let mut forged = report.clone();
    forged.outcome_classification = OutcomeClassification::SupportedWithinTestedConstraints;
    forged.report_digest = Some(forged.compute_digest().unwrap());
    assert!(matches!(
        verify_research_evaluation_bundle(
            &spec,
            &cat,
            &hypotheses,
            &part,
            &dir,
            &forged,
            &manifest
        ),
        Err(VoynichError::IntegrityMismatch(_))
    ));
}
