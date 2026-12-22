//! Integration tests for M9B faithful Naibbe cipher & deterministic-wheel H3 hybrids.

use std::path::PathBuf;

use nullwake_research::{
    HypothesisRegistry, LockedExperimentDefinition, OutcomeClassification, PartitionManifest,
    PartitionRole, VolatileExecutionInfo,
};
use nullwake_voynich::{
    default_m9b_hypothesis_registry, default_m9b_locked_experiment, encrypt_naibbe_stochastic,
    encrypt_naibbe_wheel_scheduled, eval_protocol::subset_doc_for_role_partial_aware,
    normalize_naibbe_latin, normalize_naibbe_latin_words, run_m9b_naibbe_hybrid_experiment,
    verify_m9b_naibbe_hybrid_bundle, CompactVolvelleCipherModel, LatinControlMetadata,
    NaibbeBigramCatalog, NaibbeCipherConfig, NaibbeTableSet, VoynichCorpusCatalog,
    WheelNaibbeConfig, EXPECTED_GRESHKO_CSV_SHA256,
};

fn case002_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

#[test]
fn greshko_naibbe_csv_loads_verifies_sha256_and_414_cells() {
    let rc_dir = case002_root().join("research_corpus");
    let meta_path = rc_dir.join("controls/naibbe_tables_greshko_2025_meta.json");
    let (meta, tables) = NaibbeTableSet::load_greshko_csv(&meta_path, &rc_dir).unwrap();
    assert_eq!(meta.content_sha256, EXPECTED_GRESHKO_CSV_SHA256);
    assert_eq!(meta.entry_count, 414);
    assert!(meta.external_voynich_b_prior_exposure);
    assert!(tables.external_voynich_b_prior_exposure);
    assert_eq!(tables.entries.len(), 414);
    tables.validate().unwrap();
}

#[test]
fn all_five_cipher_and_hybrid_models_are_deterministic_and_lossless_on_pliny() {
    let rc_dir = case002_root().join("research_corpus");
    let catalog =
        VoynichCorpusCatalog::load_json(&rc_dir.join("corpus_catalog_m8b_v1.json")).unwrap();
    let partition =
        PartitionManifest::load_json(&rc_dir.join("partitions/part_m8b_80f_quire_section_v1.json"))
            .unwrap();
    let full_zl = catalog
        .normalize_witness(&rc_dir, "W-ZL3B", "norm-eva-conservative-v1")
        .unwrap();
    let dev_doc =
        subset_doc_for_role_partial_aware(&full_zl, &partition, PartitionRole::Development)
            .unwrap()
            .unwrap()
            .doc;
    let dev_doc = &dev_doc;

    let (latin_meta, latin_text) = LatinControlMetadata::load_and_verify(
        &rc_dir.join("controls/pliny_nh20_latin_control_meta.json"),
        &rc_dir,
    )
    .unwrap();
    assert_eq!(latin_meta.word_count, 3500);
    let cleaned = normalize_naibbe_latin(&latin_text);
    let words = normalize_naibbe_latin_words(&latin_text);
    assert_eq!(words.len(), 3500);

    // Published Greshko tables
    let (_, g_tables) = NaibbeTableSet::load_greshko_csv(
        &rc_dir.join("controls/naibbe_tables_greshko_2025_meta.json"),
        &rc_dir,
    )
    .unwrap();
    let g_cat = NaibbeBigramCatalog::build(&g_tables).unwrap();

    // Dev-fitted tables (zero Voynich-B prior exposure)
    let d_tables = NaibbeTableSet::fit_strictly_on_dev(dev_doc).unwrap();
    assert!(!d_tables.external_voynich_b_prior_exposure);
    assert_eq!(d_tables.entries.len(), 414);
    let d_cat = NaibbeBigramCatalog::build(&d_tables).unwrap();

    // 1. H2-NAIBBE-V2-78 (Published)
    let (t1, s1) = encrypt_naibbe_stochastic(
        &cleaned,
        &g_tables,
        &g_cat,
        &NaibbeCipherConfig::greshko_78_card(),
        0,
    )
    .unwrap();
    let (t2, _) = encrypt_naibbe_stochastic(
        &cleaned,
        &g_tables,
        &g_cat,
        &NaibbeCipherConfig::greshko_78_card(),
        0,
    )
    .unwrap();
    assert_eq!(t1, t2);
    assert!(
        s1.lossless_roundtrip_verified,
        "H2-NAIBBE-V2-78 roundtrip failed: {s1:?}"
    );

    // 2. H2-NAIBBE-DEV-FIT (Dev-only)
    let (dt, ds) = encrypt_naibbe_stochastic(
        &cleaned,
        &d_tables,
        &d_cat,
        &NaibbeCipherConfig::dev_fit_78_card(),
        0,
    )
    .unwrap();
    assert!(!dt.is_empty());
    assert!(
        ds.lossless_roundtrip_verified,
        "H2-NAIBBE-DEV-FIT roundtrip failed: {ds:?}"
    );

    // 3. H3-A-NAIBBE-WHEEL-SCHEDULE (Published, zero PRNG)
    let ll = vec![8usize, 7, 9, 6];
    let (wl1, ws1) = encrypt_naibbe_wheel_scheduled(
        &cleaned,
        &g_tables,
        &g_cat,
        &WheelNaibbeConfig::h3a_published(),
        &ll,
    )
    .unwrap();
    let (wl2, _) = encrypt_naibbe_wheel_scheduled(
        &cleaned,
        &g_tables,
        &g_cat,
        &WheelNaibbeConfig::h3a_published(),
        &ll,
    )
    .unwrap();
    assert_eq!(wl1, wl2);
    assert!(
        ws1.lossless_roundtrip_verified,
        "H3-A roundtrip failed: {ws1:?}"
    );

    // 4. H3-B-DEV-NAIBBE-WHEEL (Dev-only, zero PRNG)
    let (_, wbs) = encrypt_naibbe_wheel_scheduled(
        &cleaned,
        &d_tables,
        &d_cat,
        &WheelNaibbeConfig::h3b_dev_fit(),
        &ll,
    )
    .unwrap();
    assert!(
        wbs.lossless_roundtrip_verified,
        "H3-B roundtrip failed: {wbs:?}"
    );

    // 5. H3-C-COMPACT-VOLVELLE-CIPHER (Dev-only, zero PRNG, 3500/3500 words)
    let h3c = CompactVolvelleCipherModel::fit_on_dev(dev_doc).unwrap();
    assert!(h3c.generator_description_bytes() < 500);
    let enc_lines = h3c.encode_words_to_lines(&words, &ll, 0).unwrap();
    let dec_words = h3c.decode_lines_to_words(&enc_lines, 0).unwrap();
    assert_eq!(dec_words, words);
}

#[test]
fn m9b_locked_artifacts_execute_verify_and_reject_tamper() {
    let case_dir = case002_root();
    let rc_dir = case_dir.join("research_corpus");
    let catalog =
        VoynichCorpusCatalog::load_json(&rc_dir.join("corpus_catalog_m8b_v1.json")).unwrap();
    let partition =
        PartitionManifest::load_json(&rc_dir.join("partitions/part_m8b_80f_quire_section_v1.json"))
            .unwrap();

    // Verify on-disk locked artifacts match Rust defaults
    let hyp_disk =
        HypothesisRegistry::load_json(&case_dir.join("hypotheses/hypothesis_registry_m9b_v4.json"))
            .unwrap();
    let hyp_def = default_m9b_hypothesis_registry().unwrap();
    assert_eq!(
        hyp_disk.verify_embedded_digest().unwrap(),
        hyp_def.verify_embedded_digest().unwrap()
    );

    let spec_disk = LockedExperimentDefinition::load_json(
        &rc_dir.join("experiments/exp_m9b_naibbe_hybrid_v1.locked.json"),
    )
    .unwrap();
    let spec_def = default_m9b_locked_experiment(&catalog, &partition, &hyp_disk).unwrap();
    assert_eq!(
        spec_disk.verify_lock_digest().unwrap(),
        spec_def.verify_lock_digest().unwrap()
    );

    let vol = VolatileExecutionInfo {
        executed_at_utc: "test-run".into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        host_label: None,
        git_commit: None,
        tool_command: Some("cargo test m9b_naibbe_hybrid".into()),
    };
    let (report, manifest) =
        run_m9b_naibbe_hybrid_experiment(&spec_disk, &catalog, &hyp_disk, &partition, &rc_dir, vol)
            .unwrap();
    assert_eq!(report.model_results.len(), 12);
    assert_eq!(report.mechanism_contrasts.len(), 5);
    assert_eq!(
        report.outcome_classification,
        OutcomeClassification::Inconclusive
    );

    verify_m9b_naibbe_hybrid_bundle(
        &spec_disk, &catalog, &hyp_disk, &partition, &rc_dir, &report, &manifest,
    )
    .unwrap();

    let mut forged = report.clone();
    forged.outcome_rationale = "forged".into();
    forged.report_digest = Some(forged.compute_digest().unwrap());
    assert!(verify_m9b_naibbe_hybrid_bundle(
        &spec_disk, &catalog, &hyp_disk, &partition, &rc_dir, &forged, &manifest,
    )
    .is_err());
}
