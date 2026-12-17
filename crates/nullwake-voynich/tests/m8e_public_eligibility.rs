//! Public M8E eligibility, exposure-exclusion, locked-protocol, and synthetic-fixture tests
//! that execute cleanly without the blocked Pliny NH 20 plaintext control file.

use std::path::PathBuf;

use nullwake_research::{EvaluationMode, LockedExperimentDefinition, PartitionManifest};
use nullwake_voynich::{
    bind_m8e_confirmatory_spec, check_m8e_corpus_eligibility, EvidenceExposureInventory,
    VoynichCorpusCatalog, EXCLUDED_QUIRES,
};

fn case002_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

fn pkg_dir() -> PathBuf {
    case002_root().join("m8e_evaluator_package")
}

#[test]
fn m8e_public_exposure_inventory_protocol_and_binding_without_pliny() {
    let exposure =
        EvidenceExposureInventory::load_json(&pkg_dir().join("evidence_exposure_inventory.json"))
            .expect("load exposure inventory");
    assert_eq!(exposure.excluded_folios.len(), 80);
    assert_eq!(exposure.excluded_quires, EXCLUDED_QUIRES);
    assert_eq!(
        exposure.inventory_digest.as_deref(),
        Some("b01633b6b341a9a04064a6d9851b98e5f9525e613e94e8c2078436c10b2959bb")
    );

    let proto_spec = LockedExperimentDefinition::load_json(
        &pkg_dir().join("exp_m8e_independent_eval_v1.locked.json"),
    )
    .expect("load protocol spec");
    assert_eq!(
        proto_spec.verify_lock_digest().unwrap(),
        "38f585ed67184b6617ee88d0f8036047923f0b7e3962b46d4714311504cd45fb"
    );
    assert_eq!(
        proto_spec.evaluation_mode,
        Some(EvaluationMode::Exploratory)
    );
    assert!(proto_spec.partition_id.is_none());

    // M8B exposed 80-folio corpus must be rejected against the frozen exposure exclusion inventory.
    let m8b_root = case002_root().join("research_corpus");
    let m8b_cat = VoynichCorpusCatalog::load_json(&m8b_root.join("corpus_catalog_m8b_v1.json"))
        .expect("load M8B catalog");
    let m8b_part = PartitionManifest::load_json(
        &m8b_root.join("partitions/part_m8b_80f_quire_section_v1.json"),
    )
    .expect("load M8B partition");
    let err_m8b =
        check_m8e_corpus_eligibility(&m8b_cat, &m8b_part, &m8b_root, &exposure, "W-ZL3B", false)
            .expect_err("exposed M8B corpus must be rejected");
    assert!(
        err_m8b.to_string().contains("REJECTED") || err_m8b.to_string().contains("excluded"),
        "got: {err_m8b}"
    );

    // Synthetic validation fixture passes only with allow_synthetic_fixture=true.
    let syn_root = pkg_dir().join("synthetic_fixture");
    let syn_cat = VoynichCorpusCatalog::load_json(&syn_root.join("corpus_catalog_synth_v1.json"))
        .expect("load synthetic catalog");
    let syn_part = PartitionManifest::load_json(&syn_root.join("part_synth_6f_3q_v1.json"))
        .expect("load synthetic partition");
    assert!(check_m8e_corpus_eligibility(
        &syn_cat,
        &syn_part,
        &syn_root,
        &exposure,
        "W-SYNTH-P1",
        false
    )
    .is_err());

    let ok_syn = check_m8e_corpus_eligibility(
        &syn_cat,
        &syn_part,
        &syn_root,
        &exposure,
        "W-SYNTH-P1",
        true,
    )
    .expect("synthetic fixture passes");
    assert!(ok_syn.is_synthetic_validation);
    assert_eq!(ok_syn.eligible_heldout_folios, 6);
    assert_eq!(
        ok_syn.eligible_quires,
        vec!["SYNTH-Q1", "SYNTH-Q2", "SYNTH-Q3"]
    );

    // Binding helper produces a valid ConfirmatoryHeldOut spec preserving all frozen settings.
    let bound = bind_m8e_confirmatory_spec(
        &proto_spec,
        &syn_cat,
        &syn_part,
        "W-SYNTH-P1",
        "exp-m8e-public-bound-check-v1",
        EvaluationMode::ConfirmatoryHeldOut,
        "2026-12-16T22:00:00Z",
    )
    .expect("bind protocol spec");
    bound.verify_lock_digest().expect("bound spec digest valid");
    assert_eq!(bound.parameters, proto_spec.parameters);
    assert_eq!(bound.evaluation_criteria, proto_spec.evaluation_criteria);
    assert_eq!(bound.random_seed, proto_spec.random_seed);
}
