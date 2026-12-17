//! M7C statistical baseline, epistemic classification, uncertainty accounting,
//! witness-lineage comparison, and locked-experiment execution tests.

use std::collections::BTreeMap;
use std::path::PathBuf;

use nullwake_research::{
    hash_bytes, CaseId, HypothesisRegistry, LockedExperimentDefinition, OutcomeClassification,
};
use nullwake_voynich::{
    compare_witness_baselines, compute_witness_baseline, currier_conservative_v1,
    eva_conservative_v1, eva_split_uncertain_space_v1, normalize_witness_bytes,
    run_locked_baseline_experiment, FolioId, LicenseStatus, MeasurementEvidentiaryStatus,
    MeasurementUnitLayer, PairwiseIndependence, SourceArtifact, SourceKind, TranscriptionAlphabet,
    TranscriptionFileFormat, TranscriptionLineage, TranscriptionWitness, VoynichCorpusCatalog,
    VoynichError, WitnessIndependenceKind, SOURCE_ARTIFACT_SCHEMA_VERSION, WITNESS_SCHEMA_VERSION,
};

fn case002_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

fn synthetic_witness_pair() -> (
    Vec<u8>,
    SourceArtifact,
    TranscriptionWitness,
    TranscriptionWitness,
    TranscriptionWitness,
) {
    let raw = b"#=IVTFF Eva- 2.0 M 5\n\
<f1r>      <! $Q=A $P=A $F=a $B=1 $I=T $L=A $H=1 $C=1 $X=V>\n\
<f1r.1,@P0>       <%>ab.cd.ab.e?f,[a:o]g.ab,cd<!note>\n\
<f1r.2,=Pt>       ab.{ch'y}.@254;x<$>\n"
        .to_vec();
    let sha = hash_bytes(&raw);
    let source = SourceArtifact {
        schema_version: SOURCE_ARTIFACT_SCHEMA_VERSION.into(),
        source_id: "SRC-SYN".into(),
        title: "Synthetic baseline fixture".into(),
        kind: SourceKind::TranscriptionExcerpt,
        source_url: "https://example.invalid/syn".into(),
        publisher_or_maintainer: "Test".into(),
        retrieval_date_utc: Some("2026-12-16T00:00:00Z".into()),
        version_or_revision: Some("1.0".into()),
        license_status: LicenseStatus::Cc0PublicDomainDedication,
        license_or_usage_conditions: "Test".into(),
        local_relative_path: None,
        content_sha256: Some(sha),
        upstream_full_file_sha256: None,
        excerpt_folio_scope: vec![FolioId::new("f1r").unwrap()],
        transcription_conventions: Some("EVA".into()),
        known_uncertainties: vec![],
        provenance_limitations: vec![],
        record_digest: None,
    };
    let w_primary = TranscriptionWitness {
        schema_version: WITNESS_SCHEMA_VERSION.into(),
        witness_id: "W-PRIM".into(),
        display_name: "Primary".into(),
        transcriber_attribution: "A".into(),
        source_id: "SRC-SYN".into(),
        alphabet: TranscriptionAlphabet::Eva,
        file_format: TranscriptionFileFormat::Ivtff20,
        lineage: TranscriptionLineage {
            independence_kind: WitnessIndependenceKind::IndependentPrimary,
            parent_witness_ids: vec![],
            lineage_basis: "Primary A".into(),
            derivation_operations: vec![],
        },
        ivtff_header_alphabet_code: Some("Eva-".into()),
        covered_folios: vec![FolioId::new("f1r").unwrap()],
        known_uncertainties: vec![],
        record_digest: None,
    };
    let mut w_derived = w_primary.clone();
    w_derived.witness_id = "W-DER".into();
    w_derived.lineage = TranscriptionLineage {
        independence_kind: WitnessIndependenceKind::DerivedFromSingleWitness,
        parent_witness_ids: vec!["W-PRIM".into()],
        lineage_basis: "Derived from W-PRIM".into(),
        derivation_operations: vec!["reformat".into()],
    };
    let mut w_unknown = w_primary.clone();
    w_unknown.witness_id = "W-UNK".into();
    w_unknown.lineage = TranscriptionLineage {
        independence_kind: WitnessIndependenceKind::Unknown,
        parent_witness_ids: vec![],
        lineage_basis: "Origin unknown".into(),
        derivation_operations: vec![],
    };
    (raw, source, w_primary, w_derived, w_unknown)
}

#[test]
fn deterministic_counts_uncertainty_buckets_and_normalization_sensitivity() {
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    let (raw, source, w_prim, _, _) = synthetic_witness_pair();
    let cons = eva_conservative_v1().unwrap();
    let split = eva_split_uncertain_space_v1().unwrap();

    let doc_cons = normalize_witness_bytes(cid.clone(), &raw, &w_prim, &source, &cons).unwrap();
    let m1 = compute_witness_baseline(&doc_cons, &[2, 3]).unwrap();
    let m2 = compute_witness_baseline(&doc_cons, &[2, 3]).unwrap();
    assert_eq!(m1, m2);
    assert_eq!(m1.measurement_digest, m2.measurement_digest);

    // Line 1: ab.cd.ab.e?f,[a:o]g.ab,cd -> 5 tokens under conservative:
    //   confirmed: ab, cd, ab (3 tokens)
    //   excluded:  e?f,[a:o]g (unknown '?' + ambiguous '[a:o]' + boundary ','), ab,cd (boundary ',')
    // Line 2: ab.{ch'y}.@254;x -> 3 tokens:
    //   confirmed: ab (1 token)
    //   excluded: {ch'y} (ambig), @254;x (ambig)
    assert_eq!(m1.total_raw_tokens, 8);
    assert_eq!(m1.total_confirmed_tokens, 4);
    assert_eq!(m1.uncertainty_exclusions.total_excluded_tokens, 4);
    assert_eq!(m1.uncertainty_exclusions.unknown_glyph_tokens, 1);
    assert_eq!(m1.uncertainty_exclusions.ambiguous_alternative_tokens, 3);
    assert_eq!(m1.uncertainty_exclusions.uncertain_boundary_tokens, 2);

    // Token frequencies: "ab" appears 3 times, "cd" appears 1 time.
    assert_eq!(m1.token_frequencies.token_counts["ab"], 3);
    assert_eq!(m1.token_frequencies.token_counts["cd"], 1);
    assert_eq!(m1.token_frequencies.unique_token_types, 2);
    assert_eq!(m1.token_frequencies.hapax_legomena_count, 1);
    assert_eq!(m1.token_frequencies.repeated_type_count, 1);

    // Token lengths: all 4 confirmed tokens have length 2.
    assert_eq!(m1.token_lengths.length_histogram[&2], 4);

    // Glyph frequencies & positions within confirmed tokens ("ab" x3, "cd" x1).
    assert_eq!(m1.glyph_frequencies.total_confirmed_symbols, 8);
    assert_eq!(m1.glyph_frequencies.total_counts["a"], 3);
    assert_eq!(m1.glyph_positions.symbol_positions["a"].token_initial, 3);
    assert_eq!(m1.glyph_positions.symbol_positions["b"].token_final, 3);

    // Character bigrams: "ab" x3, "cd" x1; trigrams: 0 (all confirmed tokens length 2).
    assert_eq!(m1.char_ngrams[&2].ngram_counts["ab"], 3);
    assert_eq!(m1.char_ngrams[&2].ngram_counts["cd"], 1);
    assert_eq!(m1.char_ngrams[&3].total_ngrams, 0);

    // Epistemic headers distinguish unit layers and evidentiary status.
    assert_eq!(
        m1.glyph_frequencies.provenance.unit_layer,
        MeasurementUnitLayer::TranscriptionSymbols
    );
    assert_eq!(
        m1.token_frequencies.provenance.unit_layer,
        MeasurementUnitLayer::NormalizedUnits
    );
    assert_eq!(
        m1.token_frequencies.provenance.evidentiary_status,
        MeasurementEvidentiaryStatus::AffectedByUncertainTranscription
    );

    // Switching normalization profile promotes ',' to '.' -> "ab,cd" splits into confirmed "ab" and "cd",
    // and "e?f,[a:o]g" splits into "e?f" (unk) and "[a:o]g" (ambig)!
    let doc_split = normalize_witness_bytes(cid, &raw, &w_prim, &source, &split).unwrap();
    let m_split = compute_witness_baseline(&doc_split, &[2, 3]).unwrap();
    assert_eq!(m_split.total_confirmed_tokens, 6);
    assert_eq!(m_split.uncertainty_exclusions.uncertain_boundary_tokens, 0);
    assert_ne!(m1.measurement_digest, m_split.measurement_digest);
}

#[test]
fn comparison_enforces_lineage_warnings_and_rejects_incompatible_inputs() {
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    let (raw, source, w_prim, w_der, w_unk) = synthetic_witness_pair();
    let cons = eva_conservative_v1().unwrap();
    let split = eva_split_uncertain_space_v1().unwrap();
    let currier = currier_conservative_v1().unwrap();

    let d_prim = normalize_witness_bytes(cid.clone(), &raw, &w_prim, &source, &cons).unwrap();
    let d_der = normalize_witness_bytes(cid.clone(), &raw, &w_der, &source, &cons).unwrap();
    let d_unk = normalize_witness_bytes(cid.clone(), &raw, &w_unk, &source, &cons).unwrap();
    let d_split = normalize_witness_bytes(cid.clone(), &raw, &w_prim, &source, &split).unwrap();

    let b_prim = compute_witness_baseline(&d_prim, &[2, 3]).unwrap();
    let b_der = compute_witness_baseline(&d_der, &[2, 3]).unwrap();
    let b_unk = compute_witness_baseline(&d_unk, &[2, 3]).unwrap();
    let b_split = compute_witness_baseline(&d_split, &[2, 3]).unwrap();

    let catalog = VoynichCorpusCatalog {
        schema_version: "1.0.0".into(),
        case_id: cid.clone(),
        corpus_id: "SYN".into(),
        title: "Syn".into(),
        folios: BTreeMap::new(),
        sources: BTreeMap::from([(source.source_id.clone(), source)]),
        witnesses: BTreeMap::from([
            (w_prim.witness_id.clone(), w_prim),
            (w_der.witness_id.clone(), w_der),
            (w_unk.witness_id.clone(), w_unk),
        ]),
        normalization_profiles: BTreeMap::from([
            (cons.profile_id.clone(), cons),
            (split.profile_id.clone(), split),
            (currier.profile_id.clone(), currier),
        ]),
        trust_limitation: "Test".into(),
        catalog_digest: None,
    };

    // Derived witness pair triggers Dependent + corroboration warning.
    let cmp_dep = compare_witness_baselines("CMP-DEP", &b_prim, &b_der, &catalog).unwrap();
    assert_eq!(
        cmp_dep.independence.relation,
        PairwiseIndependence::Dependent
    );
    assert!(cmp_dep.corroboration_warning.is_some());

    // Unknown witness pair triggers Unknown + corroboration warning.
    let cmp_unk = compare_witness_baselines("CMP-UNK", &b_prim, &b_unk, &catalog).unwrap();
    assert_eq!(cmp_unk.independence.relation, PairwiseIndependence::Unknown);
    assert!(cmp_unk.corroboration_warning.is_some());

    // Different normalization profiles rejected cleanly.
    let diff_prof = compare_witness_baselines("CMP-BAD-PROF", &b_prim, &b_split, &catalog);
    assert!(matches!(diff_prof, Err(VoynichError::Normalization(_))));

    // Different n-gram orders rejected cleanly.
    let b_bi_only = compute_witness_baseline(&d_prim, &[2]).unwrap();
    let diff_ngram = compare_witness_baselines("CMP-BAD-NG", &b_prim, &b_bi_only, &catalog);
    assert!(matches!(diff_ngram, Err(VoynichError::Validation(_))));
}

#[test]
fn locked_baseline_experiment_executes_deterministically_on_case002_fixture() {
    let root = case002_dir();
    let catalog = VoynichCorpusCatalog::load_json(&root.join("corpus_catalog.json")).unwrap();
    let hypotheses =
        HypothesisRegistry::load_json(&root.join("hypotheses/hypothesis_registry.json")).unwrap();
    let spec = LockedExperimentDefinition::load_json(
        &root.join("experiments/exp_m7c_baseline_v1.locked.json"),
    )
    .unwrap();

    let r1 = run_locked_baseline_experiment(&spec, &catalog, &hypotheses, &root).unwrap();
    let r2 = run_locked_baseline_experiment(&spec, &catalog, &hypotheses, &root).unwrap();
    assert_eq!(r1, r2);
    assert_eq!(r1.report_digest, r2.report_digest);
    r1.verify_digest().unwrap();

    assert_eq!(
        r1.outcome_classification,
        OutcomeClassification::InsufficientEvidence
    );
    assert!(r1.corpus_limitations.is_validation_fixture_only);
    assert_eq!(r1.corpus_limitations.included_folios.len(), 6);
    assert_eq!(r1.witness_baselines.len(), 7);
    assert_eq!(r1.witness_comparisons.len(), 2);

    // Cross-alphabet comparison between EVA (W-ZL3B) and Currier (W-CD2A) is rejected cleanly.
    let zl = &r1.witness_baselines["W-ZL3B@norm-eva-conservative-v1"];
    let cd = &r1.witness_baselines["W-CD2A@norm-currier-conservative-v1"];
    assert!(matches!(
        compare_witness_baselines("CMP-CROSS-ALPHA", zl, cd, &catalog),
        Err(VoynichError::Normalization(_))
    ));

    // Refuses to run an unlocked (Draft) experiment definition.
    let draft = spec
        .revise("exp-m7c-baseline-v2-draft", "test draft refusal")
        .unwrap();
    assert!(run_locked_baseline_experiment(&draft, &catalog, &hypotheses, &root).is_err());

    // Round-trip serialization preserves digest verification.
    let tmp = tempfile::tempdir().unwrap();
    let rep_path = tmp.path().join("report.json");
    r1.write_json(&rep_path).unwrap();
    let reloaded = nullwake_voynich::VoynichBaselineReport::load_json(&rep_path).unwrap();
    assert_eq!(reloaded, r1);
}
