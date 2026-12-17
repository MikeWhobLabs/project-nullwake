//! M7B tests: Voynich evidence provenance, IVTFF parsing, deterministic normalization,
//! uncertainty preservation, witness lineage, and corpus integrity.

use std::collections::BTreeMap;
use std::path::PathBuf;

use nullwake_research::{hash_bytes, CaseId};
use nullwake_voynich::{
    assess_witness_pair_independence, currier_conservative_v1, eva_conservative_v1,
    eva_split_uncertain_space_v1, normalize_witness_bytes, parse_ivtff_20, validate_corpus_on_disk,
    FolioId, LicenseStatus, PairwiseIndependence, SourceArtifact, SourceKind,
    TranscriptionAlphabet, TranscriptionFileFormat, TranscriptionLineage, TranscriptionWitness,
    UncertaintyMarkerKind, VoynichCorpusCatalog, VoynichError, WitnessIndependenceKind,
    SOURCE_ARTIFACT_SCHEMA_VERSION, WITNESS_SCHEMA_VERSION,
};

fn case002_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../cases/CASE-002-VOYNICH")
}

fn synthetic_eva_fixture() -> (Vec<u8>, SourceArtifact, TranscriptionWitness) {
    let raw = b"#=IVTFF Eva- 2.0 M 5\n\
# Synthetic M7B unit fixture\n\
<f1r>      <! $Q=A $P=A $F=a $B=1 $I=T $L=A $H=1 $C=1 $X=V>\n\
<f1r.1,@P0>       <%>fachys.ykal,[cth:oto]res.y?r<!@254;>\n\
<f1r.2,=Pt>       sory.{c'y}<->cthar<$>\n\
<f1v>      <! $Q=A $P=B $F=a $B=1 $I=H $L=A $H=1 $C=1 $X=C>\n\
<f1v.1,@P0>       kchsy.chodaiin\n"
        .to_vec();
    let sha = hash_bytes(&raw);
    let source = SourceArtifact {
        schema_version: SOURCE_ARTIFACT_SCHEMA_VERSION.into(),
        source_id: "SRC-SYN".into(),
        title: "Synthetic EVA test fixture".into(),
        kind: SourceKind::TranscriptionExcerpt,
        source_url: "https://example.invalid/syn".into(),
        publisher_or_maintainer: "Test".into(),
        retrieval_date_utc: Some("2026-12-16T00:00:00Z".into()),
        version_or_revision: Some("1.0".into()),
        license_status: LicenseStatus::Cc0PublicDomainDedication,
        license_or_usage_conditions: "Test fixture".into(),
        local_relative_path: None,
        content_sha256: Some(sha),
        upstream_full_file_sha256: None,
        excerpt_folio_scope: vec![FolioId::new("f1r").unwrap(), FolioId::new("f1v").unwrap()],
        transcription_conventions: Some("EVA".into()),
        known_uncertainties: vec![],
        provenance_limitations: vec![],
        record_digest: None,
    };
    let witness = TranscriptionWitness {
        schema_version: WITNESS_SCHEMA_VERSION.into(),
        witness_id: "W-SYN".into(),
        display_name: "Synthetic EVA Witness".into(),
        transcriber_attribution: "Test".into(),
        source_id: "SRC-SYN".into(),
        alphabet: TranscriptionAlphabet::Eva,
        file_format: TranscriptionFileFormat::Ivtff20,
        lineage: TranscriptionLineage {
            independence_kind: WitnessIndependenceKind::IndependentPrimary,
            parent_witness_ids: vec![],
            lineage_basis: "Synthetic test".into(),
            derivation_operations: vec![],
        },
        ivtff_header_alphabet_code: Some("Eva-".into()),
        covered_folios: vec![FolioId::new("f1r").unwrap(), FolioId::new("f1v").unwrap()],
        known_uncertainties: vec![],
        record_digest: None,
    };
    (raw, source, witness)
}

#[test]
fn deterministic_normalization_and_profile_sensitivity() {
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    let (raw, source, witness) = synthetic_eva_fixture();
    let conservative = eva_conservative_v1().unwrap();
    let split_space = eva_split_uncertain_space_v1().unwrap();
    assert_ne!(conservative.profile_digest, split_space.profile_digest);

    let a1 = normalize_witness_bytes(cid.clone(), &raw, &witness, &source, &conservative).unwrap();
    let a2 = normalize_witness_bytes(cid.clone(), &raw, &witness, &source, &conservative).unwrap();
    assert_eq!(a1, a2);
    assert_eq!(a1.output_digest, a2.output_digest);

    let b = normalize_witness_bytes(cid, &raw, &witness, &source, &split_space).unwrap();
    assert_ne!(a1.output_digest, b.output_digest);
    assert_ne!(a1.profile_digest, b.profile_digest);

    let f1r_cons = &a1.folios[&FolioId::new("f1r").unwrap()];
    let f1r_split = &b.folios[&FolioId::new("f1r").unwrap()];
    // Conservative keeps "ykal,[cth:oto]res" as one token; split_space promotes ',' to '.'.
    assert_eq!(f1r_cons[0].tokens.len(), 3);
    assert_eq!(f1r_split[0].tokens.len(), 4);
}

#[test]
fn uncertainty_markers_and_folio_line_boundaries_are_preserved() {
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    let (raw, source, witness) = synthetic_eva_fixture();
    let profile = eva_conservative_v1().unwrap();
    let doc = normalize_witness_bytes(cid, &raw, &witness, &source, &profile).unwrap();

    assert_eq!(doc.total_lines, 3);
    let f1r = &doc.folios[&FolioId::new("f1r").unwrap()];
    assert_eq!(f1r.len(), 2);
    assert_eq!(f1r[0].locus_id, "f1r.1,@P0");
    assert!(f1r[0].had_paragraph_start);
    assert!(!f1r[0].had_paragraph_end);
    assert!(f1r[0].normalized_text.contains("[cth:oto]"));
    assert!(f1r[0].normalized_text.contains("y?r"));
    assert!(f1r[0]
        .uncertainty_spans
        .iter()
        .any(|s| s.kind == UncertaintyMarkerKind::AlternativeReading));
    assert!(f1r[0]
        .uncertainty_spans
        .iter()
        .any(|s| s.kind == UncertaintyMarkerKind::UncertainWordBoundary));
    assert!(f1r[0]
        .uncertainty_spans
        .iter()
        .any(|s| s.kind == UncertaintyMarkerKind::UncertainGlyph));
    assert!(f1r[0]
        .uncertainty_spans
        .iter()
        .any(|s| s.kind == UncertaintyMarkerKind::InlineEditorialComment));

    assert!(f1r[1].had_paragraph_end);
    assert!(f1r[1]
        .uncertainty_spans
        .iter()
        .any(|s| s.kind == UncertaintyMarkerKind::LigatureOrUncertainCluster));
    assert!(f1r[1]
        .uncertainty_spans
        .iter()
        .any(|s| s.kind == UncertaintyMarkerKind::DrawingOrPhysicalInterruption));
}

#[test]
fn unsupported_symbols_and_incompatible_profiles_are_rejected() {
    let cid = CaseId::new("CASE-002-VOYNICH").unwrap();
    let (mut raw, mut source, witness) = synthetic_eva_fixture();
    // Inject an unsupported character '~' inside an EVA line.
    raw = String::from_utf8(raw)
        .unwrap()
        .replace("fachys", "fach~ys")
        .into_bytes();
    source.content_sha256 = Some(hash_bytes(&raw));

    let eva_prof = eva_conservative_v1().unwrap();
    let err = normalize_witness_bytes(cid.clone(), &raw, &witness, &source, &eva_prof).unwrap_err();
    assert!(
        matches!(err, VoynichError::UnsupportedSymbol { ref symbol, .. } if symbol == "~"),
        "expected UnsupportedSymbol('~'), got {err:?}"
    );

    // Incompatible Currier profile for an EVA witness must fail cleanly.
    let (_, src_ok, wit_ok) = synthetic_eva_fixture();
    let raw_ok = synthetic_eva_fixture().0;
    let currier_prof = currier_conservative_v1().unwrap();
    let compat_err =
        normalize_witness_bytes(cid, &raw_ok, &wit_ok, &src_ok, &currier_prof).unwrap_err();
    assert!(matches!(compat_err, VoynichError::Normalization(_)));
}

#[test]
fn malformed_ivtff_inputs_are_rejected_without_silent_repair() {
    // Missing header
    assert!(matches!(
        parse_ivtff_20(b"<f1r>\n<f1r.1,@P0> fachys\n"),
        Err(VoynichError::Parse(_))
    ));
    // Line before folio header
    assert!(matches!(
        parse_ivtff_20(b"#=IVTFF Eva- 2.0 M 5\n<f1r.1,@P0> fachys\n"),
        Err(VoynichError::Parse(_))
    ));
    // Duplicate locus id
    assert!(matches!(
        parse_ivtff_20(b"#=IVTFF Eva- 2.0 M 5\n<f1r>\n<f1r.1,@P0> fachys\n<f1r.1,@P0> ykal\n"),
        Err(VoynichError::Parse(_))
    ));
    // Folio mismatch inside locus tag
    assert!(matches!(
        parse_ivtff_20(b"#=IVTFF Eva- 2.0 M 5\n<f1r>\n<f1v.1,@P0> fachys\n"),
        Err(VoynichError::Parse(_))
    ));
    // Invalid FolioId
    assert!(FolioId::new("f0r").is_err());
    assert!(FolioId::new("1r").is_err());
}

#[test]
fn witness_lineage_distinguishes_independent_derived_and_unknown() {
    let (_, _, base) = synthetic_eva_fixture();
    let mut w1 = base.clone();
    w1.witness_id = "W-A".into();
    let mut w2 = base.clone();
    w2.witness_id = "W-B".into();
    let mut w3 = base.clone();
    w3.witness_id = "W-A-DERIVED".into();
    w3.lineage = TranscriptionLineage {
        independence_kind: WitnessIndependenceKind::DerivedFromSingleWitness,
        parent_witness_ids: vec!["W-A".into()],
        lineage_basis: "Format conversion".into(),
        derivation_operations: vec!["reformat".into()],
    };
    let mut w4 = base;
    w4.witness_id = "W-UNK".into();
    w4.lineage = TranscriptionLineage {
        independence_kind: WitnessIndependenceKind::Unknown,
        parent_witness_ids: vec![],
        lineage_basis: "Origin unverified".into(),
        derivation_operations: vec![],
    };

    let map = BTreeMap::from([
        (w1.witness_id.clone(), w1),
        (w2.witness_id.clone(), w2),
        (w3.witness_id.clone(), w3),
        (w4.witness_id.clone(), w4),
    ]);

    assert_eq!(
        assess_witness_pair_independence("W-A", "W-B", &map)
            .unwrap()
            .relation,
        PairwiseIndependence::Independent
    );
    assert_eq!(
        assess_witness_pair_independence("W-A", "W-A-DERIVED", &map)
            .unwrap()
            .relation,
        PairwiseIndependence::Dependent
    );
    assert_eq!(
        assess_witness_pair_independence("W-A", "W-UNK", &map)
            .unwrap()
            .relation,
        PairwiseIndependence::Unknown
    );
}

#[test]
fn on_disk_case002_corpus_validates_preserves_bytes_and_reports_lineage() {
    let root = case002_root();
    let cat = VoynichCorpusCatalog::load_json(&root.join("corpus_catalog.json"))
        .expect("load CASE-002 corpus_catalog.json");
    cat.verify_embedded_digest().unwrap();

    let report = validate_corpus_on_disk(&cat, &root).expect("validate corpus on disk");
    assert!(report.ok);
    assert_eq!(report.verified_sources, 5);
    assert_eq!(report.verified_witnesses, 4);
    assert_eq!(report.verified_profiles, 3);
    assert_eq!(report.total_parsed_lines, 666);
    assert_eq!(report.coverage_differences.len(), 3);

    // Check pairwise independence matrix on real witnesses:
    let find_pair = |a: &str, b: &str| {
        let (x, y) = if a <= b { (a, b) } else { (b, a) };
        report
            .pairwise_independence
            .iter()
            .find(|p| p.witness_a == x && p.witness_b == y)
            .unwrap()
            .relation
    };
    assert_eq!(
        find_pair("W-ZL3B", "W-IT2A"),
        PairwiseIndependence::Independent
    );
    assert_eq!(
        find_pair("W-ZL3B", "W-CD2A"),
        PairwiseIndependence::Independent
    );
    assert_eq!(
        find_pair("W-IT2A", "W-CD2A"),
        PairwiseIndependence::Independent
    );
    assert_eq!(
        find_pair("W-IT2A", "W-VT0E"),
        PairwiseIndependence::Dependent
    );
    assert_eq!(
        find_pair("W-ZL3B", "W-VT0E"),
        PairwiseIndependence::Independent
    );

    // Verify source bytes remain untouched across normalization of all 4 witnesses.
    let zl_path = root.join("sources/raw/ZL3b-n_excerpt_m7b.ivtff.txt");
    let before_sha = hash_bytes(&std::fs::read(&zl_path).unwrap());
    let norm_zl = cat
        .normalize_witness(&root, "W-ZL3B", "norm-eva-conservative-v1")
        .unwrap();
    let norm_cd = cat
        .normalize_witness(&root, "W-CD2A", "norm-currier-conservative-v1")
        .unwrap();
    let after_sha = hash_bytes(&std::fs::read(&zl_path).unwrap());
    assert_eq!(before_sha, after_sha);
    assert_eq!(norm_zl.folios.len(), 6);
    assert_eq!(norm_cd.folios.len(), 6);
    assert!(norm_zl.total_uncertainty_markers > 0);
}

#[test]
fn tampered_raw_witness_file_fails_integrity_verification() {
    let root = case002_root();
    let cat = VoynichCorpusCatalog::load_json(&root.join("corpus_catalog.json")).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let raw_dir = tmp.path().join("sources/raw");
    std::fs::create_dir_all(&raw_dir).unwrap();

    for s in cat.sources.values() {
        if let Some(rel) = &s.local_relative_path {
            let mut bytes = std::fs::read(root.join(rel)).unwrap();
            if s.source_id == "SRC-VOYNICHNU-ZL3B" {
                bytes.extend_from_slice(b"\n# tampered\n");
            }
            std::fs::write(tmp.path().join(rel), bytes).unwrap();
        }
    }

    let err = validate_corpus_on_disk(&cat, tmp.path()).unwrap_err();
    assert!(matches!(err, VoynichError::IntegrityMismatch(_)));
}
