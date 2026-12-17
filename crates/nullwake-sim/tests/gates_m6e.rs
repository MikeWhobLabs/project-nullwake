//! M6E gates â€” historical source acquisition, preservation, and evidence ingestion (001â€“065).

use std::time::Instant;

use std::collections::BTreeMap;

use nullwake_sim::config::ExperimentConfig;
use nullwake_sim::engine::SimulationEngine;
use nullwake_sim::evidence::epistemic::EpistemicClass;
use nullwake_sim::evidence::independence::{assess_independence, IndependenceKind};
use nullwake_sim::evidence::ingest::*;
use nullwake_sim::evidence::provenance::{EntityRef, ProvenanceEdge, ProvenanceRelation};
use nullwake_sim::evidence::source::{AccessibilityStatus, SourceCategory, SourceRecord};
use nullwake_sim::evidence::unknown::FieldPresence;
use nullwake_sim::evidence::SOURCE_SCHEMA_VERSION;
use nullwake_sim::hashutil::hash_bytes;
use nullwake_sim::hypothesis::{case_syn_001_h_evidence, case_syn_001_hypotheses};

fn syn_dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn syn() -> (tempfile::TempDir, IngestCatalog) {
    let dir = syn_dir();
    let cat = case_syn_ingest_001(dir.path()).unwrap();
    (dir, cat)
}

#[test]
fn gate_a_m6d_baseline_fixtures() {
    let hyp = case_syn_001_hypotheses().unwrap();
    let ev = case_syn_001_h_evidence().unwrap();
    assert!(!hyp.hypotheses.is_empty());
    assert!(!ev.evidence.is_empty());
}

#[test]
fn exp001_source_acquisition_metadata() {
    let (_dir, cat) = syn();
    let acq = cat.acquisitions.get("ACQ-SYN-A").unwrap();
    assert!(acq.requested_url.is_some());
    assert!(acq.resolved_url.is_some());
    assert_eq!(acq.http_status, Some(200));
    assert!(!acq.retrieval_timestamp_utc.is_empty());
    assert!(!acq.retrieval_method.is_empty());
    assert!(acq.digest.is_some());
    assert_eq!(acq.artifact_kind_hint, ArtifactKindHint::SyntheticFixture);
}

#[test]
fn exp002_immutable_artifact_storage() {
    let dir = syn_dir();
    let mut store = ArtifactStore::open(dir.path()).unwrap();
    let bytes = b"immutable-bytes-v1";
    let a = store
        .store_bytes(bytes, Some("text/plain".into()), Some("a.txt".into()), None)
        .unwrap();
    assert!(store.verify_digest(&a.artifact_id).unwrap());
    let on_disk = store.read_bytes(&a.artifact_id).unwrap();
    assert_eq!(on_disk, bytes);
    assert_eq!(a.sha256, hash_bytes(bytes));
    assert_eq!(a.artifact_id, SourceArtifact::id_from_digest(&a.sha256));
}

#[test]
fn exp003_duplicate_content() {
    let (_dir, cat) = syn();
    let a = &cat.acquisitions["ACQ-SYN-A"];
    let b = &cat.acquisitions["ACQ-SYN-B-DUP"];
    assert_eq!(a.artifact_id, b.artifact_id);
    assert_ne!(a.acquisition_id, b.acquisition_id);
    assert_ne!(a.requested_url, b.requested_url);
}

#[test]
fn exp004_changed_website_content() {
    let (_dir, cat) = syn();
    let orig = &cat.acquisitions["ACQ-SYN-A"];
    let changed = &cat.acquisitions["ACQ-SYN-CHANGED"];
    assert_ne!(orig.artifact_id, changed.artifact_id);
    assert_eq!(orig.requested_url, changed.requested_url);
}

#[test]
fn exp005_source_lineage_tracing() {
    let (_dir, cat) = syn();
    let tr = cat.translations.get("TR-SYN-A").unwrap();
    let tx = cat.transcriptions.get(&tr.source_transcription_id).unwrap();
    assert!(cat.artifacts.contains_key(&tx.artifact_id));
    let has_translates = cat.edges.iter().any(|e| {
        e.relation == ProvenanceRelation::Translates
            && matches!(&e.from, IngestEntityRef::Translation { id } if id == "TR-SYN-A")
    });
    let has_transcribes = cat.edges.iter().any(|e| {
        e.relation == ProvenanceRelation::Transcribes
            && matches!(&e.from, IngestEntityRef::Transcription { id } if id == "TX-SYN-1")
    });
    let has_digitized = cat
        .edges
        .iter()
        .any(|e| e.relation == ProvenanceRelation::DigitizedFrom);
    assert!(has_translates && has_transcribes && has_digitized);
}

#[test]
fn exp006_source_independence() {
    // Two websites repeating the same account with a Reproduces edge are Dependent, not Independent.
    let mut sources = BTreeMap::new();
    for (id, title) in [("S-MIRROR-A", "mirror A"), ("S-MIRROR-B", "mirror B")] {
        sources.insert(
            id.to_string(),
            SourceRecord {
                schema_version: SOURCE_SCHEMA_VERSION.into(),
                source_id: id.into(),
                category: SourceCategory::SecondarySummary,
                title: title.into(),
                originator: None,
                creation: FieldPresence::Unknown { notes: None },
                acquisition_date: FieldPresence::Unknown { notes: None },
                original_reference: None,
                document_locator: None,
                source_language: Some("en".into()),
                content_digest: None,
                parent_sources: if id == "S-MIRROR-B" {
                    vec!["S-MIRROR-A".into()]
                } else {
                    vec![]
                },
                provenance_notes: Some("same historical account; URLs differ".into()),
                accessibility: AccessibilityStatus::Available,
                record_digest: None,
            },
        );
    }
    let edges = vec![
        ProvenanceEdge::new(
            EntityRef::evidence("EV-MIRROR-B"),
            EntityRef::evidence("EV-MIRROR-A"),
            ProvenanceRelation::Quotes,
        ),
        ProvenanceEdge::new(
            EntityRef::source("S-MIRROR-B"),
            EntityRef::source("S-MIRROR-A"),
            ProvenanceRelation::Reproduces,
        ),
    ];
    let report = assess_independence(
        &"EV-MIRROR-A".into(),
        Some(&"S-MIRROR-A".into()),
        &"EV-MIRROR-B".into(),
        Some(&"S-MIRROR-B".into()),
        &sources,
        &edges,
    );
    assert_ne!(report.kind, IndependenceKind::Independent, "{report:?}");
}

#[test]
fn exp007_page_locator_validation() {
    let (_dir, cat) = syn();
    let loc = cat.locators.get("LOC-SYN-P1").unwrap();
    let page = loc.page.as_ref().unwrap();
    assert_eq!(page.internal_index_0, Some(0));
    assert_eq!(page.displayed_page_1, Some(1));
    assert_eq!(page.printed_page_label.as_deref(), Some("1"));
    // Distinct semantics: values happen to align here but fields remain separate.
    assert!(page.internal_index_0.unwrap() + 1 == page.displayed_page_1.unwrap());
}

#[test]
fn exp008_image_region_locator() {
    let (_dir, cat) = syn();
    let loc = cat.locators.get("LOC-SYN-IMG").unwrap();
    let r = loc.image_region.as_ref().unwrap();
    assert_eq!(r.coordinate_space, "normalized_0_1");
    validate_locator(
        loc,
        &cat.artifacts.keys().cloned().collect::<Vec<_>>(),
        Some(1),
    )
    .unwrap();
}

#[test]
fn exp009_invalid_locator() {
    let (_dir, cat) = syn();
    let ids: Vec<_> = cat.artifacts.keys().cloned().collect();
    let bad_page = SourceLocator {
        schema_version: LOCATOR_SCHEMA_VERSION.into(),
        locator_id: "LOC-BAD-PAGE".into(),
        artifact_id: ids[0].clone(),
        document_id: None,
        page: Some(PageSemantics {
            internal_index_0: Some(99),
            displayed_page_1: Some(100),
            printed_page_label: None,
        }),
        image_or_scan_id: None,
        text_span_start: None,
        text_span_end: None,
        paragraph_or_line_id: Some("x".into()),
        image_region: None,
        original_language_passage: None,
        locator_status: "resolved".into(),
        revises: None,
        revision_reason: None,
        notes: None,
        digest: None,
    };
    assert!(validate_locator(&bad_page, &ids, Some(1)).is_err());

    let bad_img = SourceLocator {
        schema_version: LOCATOR_SCHEMA_VERSION.into(),
        locator_id: "LOC-BAD-IMG".into(),
        artifact_id: ids[0].clone(),
        document_id: None,
        page: None,
        image_or_scan_id: None,
        text_span_start: None,
        text_span_end: None,
        paragraph_or_line_id: None,
        image_region: Some(ImageRegion {
            x0: 0.0,
            y0: 0.0,
            x1: 2.0,
            y1: 0.5,
            coordinate_space: "normalized_0_1".into(),
            reference_width_px: None,
            reference_height_px: None,
        }),
        original_language_passage: None,
        locator_status: "resolved".into(),
        revises: None,
        revision_reason: None,
        notes: None,
        digest: None,
    };
    assert!(bad_img.validate().is_err());

    let bad_art = SourceLocator {
        schema_version: LOCATOR_SCHEMA_VERSION.into(),
        locator_id: "LOC-BAD-ART".into(),
        artifact_id: "sha256:deadbeef".into(),
        document_id: None,
        page: None,
        image_or_scan_id: None,
        text_span_start: Some(0),
        text_span_end: Some(1),
        paragraph_or_line_id: None,
        image_region: None,
        original_language_passage: None,
        locator_status: "resolved".into(),
        revises: None,
        revision_reason: None,
        notes: None,
        digest: None,
    };
    assert!(validate_locator(&bad_art, &ids, None).is_err());
}

#[test]
fn exp010_transcription_preservation() {
    let (_dir, cat) = syn();
    let tx = cat.transcriptions.get("TX-SYN-1").unwrap();
    assert!(!tx.uncertain_or_illegible_spans.is_empty());
    assert!(tx.transcribed_text.contains("[???]"));
    assert_eq!(tx.original_language, "en");
}

#[test]
fn exp011_transcription_correction() {
    let (_dir, cat) = syn();
    let orig = cat.transcriptions.get("TX-SYN-1").unwrap();
    let corr = cat.transcriptions.get("TX-SYN-1-CORR").unwrap();
    assert_eq!(corr.revises.as_deref(), Some("TX-SYN-1"));
    assert!(corr.revision_reason.is_some());
    assert_ne!(corr.transcription_id, orig.transcription_id);
    assert!(cat.transcriptions.contains_key("TX-SYN-1"));
}

#[test]
fn exp012_translation_lineage() {
    let (_dir, cat) = syn();
    let tr = cat.translations.get("TR-SYN-A").unwrap();
    assert_eq!(tr.source_transcription_id, "TX-SYN-1");
    assert_eq!(tr.source_language, "en");
    assert_eq!(tr.target_language, "ru");
    assert!(!tr.ambiguous_terminology.is_empty());
}

#[test]
fn exp013_competing_translations() {
    let (_dir, cat) = syn();
    assert!(cat.translations.contains_key("TR-SYN-A"));
    assert!(cat.translations.contains_key("TR-SYN-B"));
    let a = &cat.translations["TR-SYN-A"];
    let b = &cat.translations["TR-SYN-B"];
    assert_ne!(a.translated_text, b.translated_text);
    assert_eq!(a.method, TranslationMethod::Human);
    assert_eq!(b.method, TranslationMethod::MachineGenerated);
    // No automatic winner field
    assert_eq!(a.review_status, ReviewState::TranslationPendingReview);
    assert_eq!(b.review_status, ReviewState::TranslationPendingReview);
}

#[test]
fn exp014_candidate_claim_extraction() {
    let (_dir, cat) = syn();
    let c = cat.candidate_claims.get("CC-SYN-TEMP-MIDNIGHT").unwrap();
    assert!(!c.subject.is_empty());
    assert!(!c.predicate.is_empty());
    assert!(!c.object_or_value.is_empty());
    assert!(!c.locator_id.is_empty());
    assert!(!c.extraction_uncertainty.is_empty());
    assert!(matches!(
        c.time_qualifier,
        FieldPresence::Approximate { .. }
    ));
}

#[test]
fn exp015_no_automatic_claim_promotion() {
    let (_dir, cat) = syn();
    let c = cat.candidate_claims.get("CC-SYN-TEMP-MIDNIGHT").unwrap();
    // Fixture applies an explicit fictional human review â€” status is promoted.
    assert_eq!(c.review_status, ReviewState::ReviewedWithLimitations);
    assert_eq!(c.extraction_method, ExtractionMethod::AutomatedProposed);
    // stage_candidate_claim still forces pending (no self-promotion at staging).
    let staged = stage_candidate_claim(CandidateClaim {
        schema_version: CANDIDATE_CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CC-FORCE".into(),
        artifact_id: c.artifact_id.clone(),
        locator_id: c.locator_id.clone(),
        original_language_span: None,
        transcription_id: None,
        translation_id: None,
        subject: "s".into(),
        predicate: "p".into(),
        object_or_value: "o".into(),
        units: None,
        time_qualifier: FieldPresence::Unknown { notes: None },
        location_qualifier: FieldPresence::Unknown { notes: None },
        epistemic_class: EpistemicClass::Unknown,
        extraction_method: ExtractionMethod::AutomatedProposed,
        extraction_uncertainty: vec![],
        review_status: ReviewState::Reviewed, // attempt to cheat
        provenance_notes: vec![],
        stable_claim_id: None,
        revises: None,
        revision_reason: None,
        digest: None,
    })
    .unwrap();
    assert_eq!(staged.review_status, ReviewState::ClaimPendingReview);

    // Reviewed* without a human event fails catalog validation.
    let mut orphan = cat.clone();
    let mut bad = orphan.candidate_claims["CC-SYN-PENDING"].clone();
    bad.claim_id = "CC-BAD-LIMIT".into();
    bad.review_status = ReviewState::ReviewedWithLimitations;
    bad.digest = None;
    orphan
        .candidate_claims
        .insert(bad.claim_id.clone(), bad.with_digest().unwrap());
    let report = validate_ingest_catalog(&orphan).unwrap();
    assert!(!report.ok);
    assert!(report
        .errors
        .iter()
        .any(|e| e.contains("without attributable human review event")));
}

#[test]
fn exp016_review_transition_validation() {
    assert!(apply_review_transition(
        ReviewState::Acquired,
        ReviewState::Reviewed,
        "artifact",
        "x",
        "skip ahead",
        Some("agent".into()),
        false,
        None,
        "REV-BAD-1",
    )
    .is_err());
    assert!(apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::Reviewed,
        "candidate_claim",
        "x",
        "auto mark",
        Some("bot".into()),
        false, // automated
        None,
        "REV-BAD-2",
    )
    .is_err());
    let ok = apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::ReviewedWithLimitations,
        "candidate_claim",
        "x",
        "human limited review",
        Some("FICTIONAL-REVIEWER-SYNTH".into()),
        true,
        Some("2099-01-02T00:00:00Z".into()),
        "REV-OK-1",
    )
    .unwrap();
    assert!(ok.human_reviewer);
    assert!(!ok.trust_limitation.is_empty());
}

#[test]
fn exp017_review_revision_preservation() {
    let (_dir, cat) = syn();
    let ev = cat.review_events.iter().find(|e| e.event_id == "REV-SYN-1");
    assert!(ev.is_some());
    let ev = ev.unwrap();
    assert_eq!(ev.from_state, ReviewState::ClaimPendingReview);
    assert_eq!(ev.to_state, ReviewState::ReviewedWithLimitations);
    assert!(ev.digest.is_some());
    // Stored status tracks the human review event projection.
    assert_eq!(
        cat.candidate_claims["CC-SYN-TEMP-MIDNIGHT"].review_status,
        ReviewState::ReviewedWithLimitations
    );
    // A separate claim remains pending.
    assert_eq!(
        cat.candidate_claims["CC-SYN-PENDING"].review_status,
        ReviewState::ClaimPendingReview
    );
}

#[test]
fn exp018_temporal_uncertainty() {
    let (_dir, cat) = syn();
    let c = &cat.candidate_claims["CC-SYN-TEMP-MIDNIGHT"];
    match &c.time_qualifier {
        FieldPresence::Approximate { value, notes } => {
            let s = format!("{value:?}");
            assert!(s.contains("midnight") || s.contains("around"));
            assert!(notes.as_ref().unwrap().contains("00:00:00"));
        }
        other => panic!("expected Approximate, got {other:?}"),
    }
    assert_ne!(c.object_or_value, "00:00:00");
}

#[test]
fn exp019_spatial_uncertainty() {
    let (_dir, cat) = syn();
    let c = &cat.candidate_claims["CC-SYN-TEMP-MIDNIGHT"];
    assert!(matches!(
        c.location_qualifier,
        FieldPresence::NotRecorded { .. }
    ));
}

#[test]
fn exp020_measurement_units() {
    // Explicit derived conversion remains a separate note â€” original units retained.
    let dir = syn_dir();
    let mut store = ArtifactStore::open(dir.path()).unwrap();
    let (art, acq) = import_local_bytes(
        &mut store,
        b"temp was -30 C approximately",
        AcquisitionRecord {
            schema_version: ACQUISITION_SCHEMA_VERSION.into(),
            acquisition_id: "ACQ-UNITS".into(),
            artifact_id: String::new(),
            requested_url: None,
            resolved_url: None,
            redirect_chain: vec![],
            http_status: None,
            content_type: Some("text/plain".into()),
            content_length: None,
            acquired_filename: Some("units.txt".into()),
            retrieval_timestamp_utc: "2099-01-01T00:00:00Z".into(),
            retrieval_method: "local_import".into(),
            tool_version: None,
            host_or_custodian: None,
            archive_collection_id: None,
            document_title: None,
            claimed_original_creator: None,
            claimed_creation_date: None,
            publication_or_reproduction_date: None,
            access_status: None,
            rights_or_license: None,
            artifact_kind_hint: ArtifactKindHint::SyntheticFixture,
            retrieval_notes: vec![],
            parent_source_refs: vec![],
            digest: None,
        },
        Some("text/plain".into()),
        Some("units.txt".into()),
    )
    .unwrap();
    let mut cat = IngestCatalog::new("UNITS");
    cat.insert_artifact(art.clone()).unwrap();
    cat.insert_acquisition(acq).unwrap();
    let loc = SourceLocator {
        schema_version: LOCATOR_SCHEMA_VERSION.into(),
        locator_id: "LOC-U".into(),
        artifact_id: art.artifact_id.clone(),
        document_id: None,
        page: None,
        image_or_scan_id: None,
        text_span_start: Some(0),
        text_span_end: Some(10),
        paragraph_or_line_id: None,
        image_region: None,
        original_language_passage: Some("temp was -30 C approximately".into()),
        locator_status: "resolved".into(),
        revises: None,
        revision_reason: None,
        notes: None,
        digest: None,
    }
    .with_digest()
    .unwrap();
    cat.insert_locator(loc).unwrap();
    let claim = stage_candidate_claim(CandidateClaim {
        schema_version: CANDIDATE_CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CC-UNITS".into(),
        artifact_id: art.artifact_id,
        locator_id: "LOC-U".into(),
        original_language_span: Some("temp was -30 C approximately".into()),
        transcription_id: None,
        translation_id: None,
        subject: "temperature".into(),
        predicate: "reported_as".into(),
        object_or_value: "approximately -30".into(),
        units: Some("deg_C".into()),
        time_qualifier: FieldPresence::Unknown { notes: None },
        location_qualifier: FieldPresence::Unknown { notes: None },
        epistemic_class: EpistemicClass::ReportedSecondhand,
        extraction_method: ExtractionMethod::Manual,
        extraction_uncertainty: vec![
            "Derived Fahrenheit conversion would be a separate transformation, not a replacement."
                .into(),
        ],
        review_status: ReviewState::ClaimPendingReview,
        provenance_notes: vec![],
        stable_claim_id: None,
        revises: None,
        revision_reason: None,
        digest: None,
    })
    .unwrap();
    assert_eq!(claim.units.as_deref(), Some("deg_C"));
    assert!(!claim.object_or_value.contains("Â°F"));
}

#[test]
fn exp021_negative_versus_missing_evidence() {
    let (_dir, cat) = syn();
    assert!(!cat.acquisition_failures.is_empty());
    let miss = cat
        .acquisition_failures
        .iter()
        .find(|f| f.acquisition_id == "ACQ-SYN-MISSING")
        .unwrap();
    assert!(miss.failure_reason.contains("404") || miss.failure_reason.contains("unavailable"));
    // NegativeObservation is a distinct PresenceKind from SourceUnavailable
    use nullwake_sim::evidence::unknown::PresenceKind;
    assert_ne!(
        PresenceKind::NegativeObservation,
        PresenceKind::SourceUnavailable
    );
}

#[test]
fn exp022_dependent_corroboration() {
    let (_dir, cat) = syn();
    let edge = cat
        .edges
        .iter()
        .find(|e| e.relation == ProvenanceRelation::Reproduces)
        .unwrap();
    assert!(matches!(
        (&edge.from, &edge.to),
        (
            IngestEntityRef::Acquisition { .. },
            IngestEntityRef::Acquisition { .. }
        )
    ));
}

#[test]
fn exp023_conflicting_claims() {
    // Competing translations as unresolved alternatives â€” no winner.
    let (_dir, cat) = syn();
    assert!(cat.translations.len() >= 2);
    // At least one pending claim remains alongside the reviewed synthetic claim.
    let pending: Vec<_> = cat
        .candidate_claims
        .values()
        .filter(|c| matches!(c.review_status, ReviewState::ClaimPendingReview))
        .collect();
    assert!(!pending.is_empty());
    assert!(cat
        .candidate_claims
        .values()
        .any(|c| matches!(c.review_status, ReviewState::ReviewedWithLimitations)));
}

#[test]
fn exp024_deterministic_offline_rebuild() {
    let (dir, cat) = syn();
    let d1 = cat.offline_rebuild_digest().unwrap();
    let path = dir.path().join("ingest_catalog.json");
    cat.write_json(&path).unwrap();
    let loaded = IngestCatalog::load_json(&path).unwrap();
    let d2 = loaded.offline_rebuild_digest().unwrap();
    assert_eq!(d1, d2);
    assert_eq!(cat.catalog_digest.as_ref().unwrap(), &d1);
}

#[test]
fn exp025_integrity_and_tampering() {
    let (_dir, cat) = syn();
    let manifest = IngestCatalogManifest::from_catalog(&cat).unwrap();
    assert!(cat.verify_manifest(&manifest).unwrap());

    let mut tampered = cat.clone();
    tampered
        .candidate_claims
        .get_mut("CC-SYN-TEMP-MIDNIGHT")
        .unwrap()
        .object_or_value = "TAMPERED".into();
    assert!(!tampered.verify_manifest(&manifest).unwrap());

    let mut tampered_tx = cat.clone();
    tampered_tx
        .transcriptions
        .get_mut("TX-SYN-1")
        .unwrap()
        .transcribed_text = "TAMPERED TX".into();
    assert!(!tampered_tx.verify_manifest(&manifest).unwrap());

    let mut tampered_loc = cat.clone();
    tampered_loc
        .locators
        .get_mut("LOC-SYN-P1")
        .unwrap()
        .text_span_start = Some(9999);
    assert!(!tampered_loc.verify_manifest(&manifest).unwrap());
}

#[test]
fn exp026_untrusted_document_handling() {
    let dir = syn_dir();
    let mut store = ArtifactStore::open(dir.path()).unwrap();
    assert!(store
        .store_bytes(b"", None, Some("empty.txt".into()), None)
        .is_err());
    assert!(store
        .store_bytes(b"x", None, Some("../escape.txt".into()), None)
        .is_err());
    assert!(store
        .store_bytes(b"x", None, Some("/abs.txt".into()), None)
        .is_err());
    let oversized = vec![0u8; MAX_ARTIFACT_BYTES + 1];
    assert!(store
        .store_bytes(&oversized, None, Some("big.bin".into()), None)
        .is_err());
}

#[test]
fn exp027_simulation_isolation() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../configs/examples/m5e_exp001_integrated_baseline.toml");
    let cfg = ExperimentConfig::load_toml(&root).unwrap();
    let before = SimulationEngine::run(&cfg).unwrap();
    let hash_before = before.final_state_hash.clone();

    let dir = syn_dir();
    let _ingest = case_syn_ingest_001(dir.path()).unwrap();

    let after = SimulationEngine::run(&cfg).unwrap();
    assert_eq!(after.final_state_hash, hash_before);
}

#[test]
fn exp028_hypothesis_isolation() {
    let hyp_before = case_syn_001_hypotheses().unwrap();
    let d_before = hyp_before.compute_digest().unwrap();
    let sets_before: Vec<_> = hyp_before.prediction_sets.keys().cloned().collect();

    let dir = syn_dir();
    let _ = case_syn_ingest_001(dir.path()).unwrap();

    let hyp_after = case_syn_001_hypotheses().unwrap();
    assert_eq!(hyp_after.compute_digest().unwrap(), d_before);
    let sets_after: Vec<_> = hyp_after.prediction_sets.keys().cloned().collect();
    assert_eq!(sets_before, sets_after);
}

#[test]
fn exp032_complete_ingestion_report() {
    let (dir, cat) = syn();
    let report = validate_ingest_catalog(&cat).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    assert!(report.pending_human_review_count >= 1);
    let manifest = IngestCatalogManifest::from_catalog(&cat).unwrap();
    assert!(manifest.integrity_note.contains("authenticity"));
    cat.write_json(&dir.path().join("report_catalog.json"))
        .unwrap();
    let summary = serde_json::json!({
        "catalog_id": cat.catalog_id,
        "digest": cat.catalog_digest,
        "artifacts": cat.artifacts.len(),
        "acquisitions": cat.acquisitions.len(),
        "failures": cat.acquisition_failures.len(),
        "transcriptions": cat.transcriptions.len(),
        "translations": cat.translations.len(),
        "claims": cat.candidate_claims.len(),
        "pending_review": report.pending_human_review_count,
        "edges": cat.edges.len(),
    });
    assert!(summary["artifacts"].as_u64().unwrap() >= 2);
}

#[test]
fn acceptance_integrity_vs_authenticity() {
    let note = IngestCatalogManifest::INTEGRITY_NOTE;
    assert!(note.contains("authenticity"));
    assert!(note.contains("reviewer identity") || note.contains("credibility"));
}

#[test]
fn acceptance_fictional_reviewer_labeled() {
    let (_dir, cat) = syn();
    let ev = cat
        .review_events
        .iter()
        .find(|e| e.event_id == "REV-SYN-1")
        .unwrap();
    assert!(ev.actor_label.as_ref().unwrap().contains("FICTIONAL"));
    assert_eq!(
        ev.attestation_level,
        ReviewAttestationLevel::RecordedAttested
    );
    assert!(!matches!(
        ev.attestation_level,
        ReviewAttestationLevel::Authenticated
    ));
}

#[test]
fn audit_review_attestation_levels_distinct() {
    // Pending vs recorded/attested vs authenticated must not be conflated.
    let ok = apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::Reviewed,
        "candidate_claim",
        "CC-ATT",
        "explicit human decision",
        Some("real-operator-label".into()),
        true,
        Some("2026-11-20T18:00:00Z".into()),
        "REV-ATT-1",
    )
    .unwrap();
    assert!(ok.human_reviewer);
    assert_eq!(
        ok.attestation_level,
        ReviewAttestationLevel::RecordedAttested
    );
    assert!(
        ok.trust_limitation.contains("not cryptographic")
            || ok.trust_limitation.contains("recorded")
    );

    // apply_review_transition never emits Authenticated.
    assert_ne!(ok.attestation_level, ReviewAttestationLevel::Authenticated);

    let pending = classify_review_attestation("CC-NONE", ReviewState::ClaimPendingReview, &[]);
    assert_eq!(pending, ReviewAttestationLevel::Pending);

    let recorded = classify_review_attestation("CC-ATT", ReviewState::Reviewed, &[ok]);
    assert_eq!(recorded, ReviewAttestationLevel::RecordedAttested);
}

#[test]
fn audit_catalog_rejects_reviewed_without_event() {
    let (dir, mut cat) = syn();
    let mut claim = cat.candidate_claims["CC-SYN-PENDING"].clone();
    claim.claim_id = "CC-ORPHAN-REVIEWED".into();
    claim.extraction_method = ExtractionMethod::Manual;
    claim.review_status = ReviewState::ReviewedWithLimitations;
    claim.digest = None;
    claim.provenance_notes.clear();
    // Bypass stage_candidate_claim — insert a self-promoted claim.
    cat.candidate_claims
        .insert(claim.claim_id.clone(), claim.with_digest().unwrap());
    let report = validate_ingest_catalog(&cat).unwrap();
    assert!(
        !report.ok,
        "must reject Reviewed* without human review event"
    );
    assert!(report
        .errors
        .iter()
        .any(|e| e.contains("without attributable")));
    let _ = dir;
}

fn norm_region(x0: f64, y0: f64, x1: f64, y1: f64) -> ImageRegion {
    ImageRegion {
        x0,
        y0,
        x1,
        y1,
        coordinate_space: "normalized_0_1".into(),
        reference_width_px: Some(1000),
        reference_height_px: Some(1000),
    }
}

#[test]
fn exp040_geometry_valid_can_fail_passage_coverage() {
    let locator = norm_region(0.10, 0.05, 0.88, 0.18); // heading only
    let required_date = norm_region(0.05, 0.18, 0.40, 0.24); // date below crop
    let geom = assess_locator_geometry(&locator);
    let cov = assess_passage_coverage_by_region(&locator, &required_date).unwrap();
    let verified = matches!(geom, LocatorGeometryValidity::Valid)
        && matches!(cov, PassageCoverageStatus::FullyVisible);
    assert!(matches!(geom, LocatorGeometryValidity::Valid));
    assert_eq!(cov, PassageCoverageStatus::Absent);
    assert!(!verified);
}

#[test]
fn exp041_missing_date_crop_not_verified_support() {
    let locator = norm_region(0.12, 0.05, 0.88, 0.22);
    let date_passage = norm_region(0.04, 0.20, 0.35, 0.26);
    let a = machine_assisted_region_assessment(
        "LOC-SYN-DOC-DATE",
        Some("CC-SYN-DOC-DATE".into()),
        &locator,
        &date_passage,
        vec!["date required for document-date claim".into()],
    )
    .unwrap();
    assert!(!a.is_passage_verified_support());
    assert!(a.gate_error_for_known_gap().is_some());
}

#[test]
fn exp042_clipped_location_sentence_flagged() {
    let locator = norm_region(0.10, 0.28, 0.90, 0.35); // clips bottom of sentence
    let required = norm_region(0.10, 0.28, 0.90, 0.40);
    let status = assess_passage_coverage_by_region(&locator, &required).unwrap();
    assert_eq!(status, PassageCoverageStatus::PartiallyVisible);
}

#[test]
fn exp043_negative_finding_clip_flagged() {
    let locator = norm_region(0.20, 0.72, 0.85, 0.75); // missing sentence start
    let required = norm_region(0.05, 0.72, 0.95, 0.75);
    let a = machine_assisted_region_assessment("LOC-SYN-NOBODY", None, &locator, &required, vec![])
        .unwrap();
    assert_eq!(a.passage_coverage, PassageCoverageStatus::PartiallyVisible);
    assert!(a.gate_error_for_known_gap().is_some());
}

#[test]
fn exp044_endorsement_missing_date_flagged() {
    let locator = norm_region(0.05, 0.02, 0.55, 0.14); // extension text, no April 30 line
    let required = norm_region(0.05, 0.02, 0.55, 0.21); // includes date line
    let status = assess_passage_coverage_by_region(&locator, &required).unwrap();
    assert_eq!(status, PassageCoverageStatus::PartiallyVisible);
}

#[test]
fn exp054_passage_assessment_gates_known_gaps() {
    let dir = syn_dir();
    let cat = case_syn_ingest_001(dir.path()).unwrap();
    let base = validate_ingest_catalog(&cat).unwrap();
    assert!(base.ok);
    assert!(base.passage_coverage_unassessed_count > 0);
    let bad = machine_assisted_region_assessment(
        "LOC-SYN-IMG",
        None,
        &norm_region(0.1, 0.1, 0.3, 0.2),
        &norm_region(0.1, 0.1, 0.9, 0.4),
        vec![],
    )
    .unwrap();
    let gated = apply_passage_assessments(base, &[bad]);
    assert!(!gated.ok);
    assert!(!gated.errors.is_empty());
}

#[test]
fn exp067_assisted_pending_without_review_event() {
    let (_dir, mut cat) = syn();
    // Use the still-pending synthetic claim.
    let claim = cat.candidate_claims["CC-SYN-PENDING"].clone();
    assert_eq!(claim.review_status, ReviewState::ClaimPendingReview);
    assert!(matches!(claim.extraction_method, ExtractionMethod::Manual));
    // Insert an Assisted pending claim.
    let mut assisted = claim.clone();
    assisted.claim_id = "CC-SYN-ASSISTED-PENDING".into();
    assisted.extraction_method = ExtractionMethod::Assisted;
    assisted.digest = None;
    cat.insert_candidate_claim(assisted).unwrap();
    let report = validate_ingest_catalog(&cat).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    assert_eq!(
        cat.candidate_claims["CC-SYN-ASSISTED-PENDING"].review_status,
        ReviewState::ClaimPendingReview
    );
}

#[test]
fn exp068_assisted_human_acceptance_with_limitations() {
    let (_dir, mut cat) = syn();
    let base = cat.candidate_claims["CC-SYN-PENDING"].clone();
    let mut assisted = base;
    assisted.claim_id = "CC-SYN-ASSISTED-ACCEPT".into();
    assisted.extraction_method = ExtractionMethod::Assisted;
    assisted.review_status = ReviewState::ClaimPendingReview;
    assisted.digest = None;
    cat.insert_candidate_claim(assisted).unwrap();

    let ev = apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::ReviewedWithLimitations,
        "candidate_claim",
        "CC-SYN-ASSISTED-ACCEPT",
        "FICTIONAL synthetic acceptance with limitations",
        Some("FICTIONAL-REVIEWER-D045".into()),
        true,
        None,
        "REV-SYN-D045-ACCEPT",
    )
    .unwrap();
    cat.apply_candidate_claim_review(ev).unwrap();
    let claim = &cat.candidate_claims["CC-SYN-ASSISTED-ACCEPT"];
    assert_eq!(claim.review_status, ReviewState::ReviewedWithLimitations);
    assert_eq!(claim.extraction_method, ExtractionMethod::Assisted);
    assert_eq!(
        cat.review_events
            .iter()
            .filter(|e| e.event_id == "REV-SYN-D045-ACCEPT")
            .count(),
        1
    );
    let report = validate_ingest_catalog(&cat).unwrap();
    assert!(report.ok, "{:?}", report.errors);
    assert_eq!(
        classify_review_attestation(
            "CC-SYN-ASSISTED-ACCEPT",
            ReviewState::ReviewedWithLimitations,
            &cat.review_events
        ),
        ReviewAttestationLevel::RecordedAttested
    );
    assert!(cat.trust_root.is_none());
}

#[test]
fn exp069_reviewed_without_event_rejected() {
    let (_dir, mut cat) = syn();
    let mut claim = cat.candidate_claims["CC-SYN-PENDING"].clone();
    claim.claim_id = "CC-SYN-ORPHAN-REVIEWED".into();
    claim.extraction_method = ExtractionMethod::Assisted;
    claim.review_status = ReviewState::ReviewedWithLimitations;
    claim.digest = None;
    cat.candidate_claims
        .insert(claim.claim_id.clone(), claim.with_digest().unwrap());
    let report = validate_ingest_catalog(&cat).unwrap();
    assert!(!report.ok);
    assert!(report
        .errors
        .iter()
        .any(|e| e.contains("without attributable human review event")));
}

#[test]
fn exp070_wrong_claim_or_revision_cannot_promote() {
    let (_dir, mut cat) = syn();
    let base = cat.candidate_claims["CC-SYN-PENDING"].clone();
    let mut a = base.clone();
    a.claim_id = "CC-SYN-TARGET-A".into();
    a.extraction_method = ExtractionMethod::Assisted;
    a.digest = None;
    cat.insert_candidate_claim(a).unwrap();
    let mut b = base;
    b.claim_id = "CC-SYN-TARGET-B".into();
    b.extraction_method = ExtractionMethod::Assisted;
    b.digest = None;
    cat.insert_candidate_claim(b).unwrap();

    let ev = apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::ReviewedWithLimitations,
        "candidate_claim",
        "CC-SYN-DOES-NOT-EXIST",
        "wrong subject",
        Some("FICTIONAL-REVIEWER-D045".into()),
        true,
        None,
        "REV-SYN-D045-WRONG",
    )
    .unwrap();
    assert!(cat.apply_candidate_claim_review(ev).is_err());

    // Event for A must not change B.
    let ev_a = apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::ReviewedWithLimitations,
        "candidate_claim",
        "CC-SYN-TARGET-A",
        "accept A only",
        Some("FICTIONAL-REVIEWER-D045".into()),
        true,
        None,
        "REV-SYN-D045-A",
    )
    .unwrap();
    cat.apply_candidate_claim_review(ev_a).unwrap();
    assert_eq!(
        cat.candidate_claims["CC-SYN-TARGET-A"].review_status,
        ReviewState::ReviewedWithLimitations
    );
    assert_eq!(
        cat.candidate_claims["CC-SYN-TARGET-B"].review_status,
        ReviewState::ClaimPendingReview
    );
}

#[test]
fn exp071_rejection_and_deferral() {
    let (_dir, mut cat) = syn();
    let base = cat.candidate_claims["CC-SYN-PENDING"].clone();
    let mut rejectable = base.clone();
    rejectable.claim_id = "CC-SYN-REJECT-ME".into();
    rejectable.extraction_method = ExtractionMethod::Assisted;
    rejectable.digest = None;
    cat.insert_candidate_claim(rejectable).unwrap();
    let mut deferred = base;
    deferred.claim_id = "CC-SYN-DEFER-ME".into();
    deferred.extraction_method = ExtractionMethod::Assisted;
    deferred.digest = None;
    cat.insert_candidate_claim(deferred).unwrap();

    let rej = apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::Rejected,
        "candidate_claim",
        "CC-SYN-REJECT-ME",
        "FICTIONAL synthetic rejection",
        Some("FICTIONAL-REVIEWER-D045".into()),
        true,
        None,
        "REV-SYN-D045-REJECT",
    )
    .unwrap();
    cat.apply_candidate_claim_review(rej).unwrap();
    assert_eq!(
        cat.candidate_claims["CC-SYN-REJECT-ME"].review_status,
        ReviewState::Rejected
    );
    // Deferral = no event; remains pending.
    assert_eq!(
        cat.candidate_claims["CC-SYN-DEFER-ME"].review_status,
        ReviewState::ClaimPendingReview
    );
    // Non-human rejection refused.
    assert!(apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::Rejected,
        "candidate_claim",
        "CC-SYN-DEFER-ME",
        "bot reject",
        Some("bot".into()),
        false,
        None,
        "REV-SYN-D045-BOT-REJECT",
    )
    .is_err());
}

#[test]
fn exp072_duplicate_event_ids_rejected() {
    let (_dir, mut cat) = syn();
    let base = cat.candidate_claims["CC-SYN-PENDING"].clone();
    let mut a = base;
    a.claim_id = "CC-SYN-DUP-TARGET".into();
    a.extraction_method = ExtractionMethod::Assisted;
    a.digest = None;
    cat.insert_candidate_claim(a).unwrap();
    let ev = apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::ReviewedWithLimitations,
        "candidate_claim",
        "CC-SYN-DUP-TARGET",
        "first",
        Some("FICTIONAL-REVIEWER-D045".into()),
        true,
        None,
        "REV-SYN-D045-DUP",
    )
    .unwrap();
    cat.apply_candidate_claim_review(ev.clone()).unwrap();
    // Identical replay is idempotent.
    cat.apply_candidate_claim_review(ev.clone()).unwrap();
    assert_eq!(
        cat.review_events
            .iter()
            .filter(|e| e.event_id == "REV-SYN-D045-DUP")
            .count(),
        1
    );
    let mut different = ev;
    different.reason = "different rationale same id".into();
    different.digest = None;
    let different = different.with_digest().unwrap();
    assert!(cat.apply_candidate_claim_review(different).is_err());
}

#[test]
fn exp073_conflicting_review_histories_fail() {
    let (_dir, mut cat) = syn();
    let base = cat.candidate_claims["CC-SYN-PENDING"].clone();
    let mut a = base;
    a.claim_id = "CC-SYN-CONFLICT".into();
    a.extraction_method = ExtractionMethod::Assisted;
    a.digest = None;
    cat.insert_candidate_claim(a).unwrap();
    let ev1 = apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::ReviewedWithLimitations,
        "candidate_claim",
        "CC-SYN-CONFLICT",
        "accept",
        Some("FICTIONAL-REVIEWER-D045".into()),
        true,
        None,
        "REV-SYN-D045-C1",
    )
    .unwrap();
    cat.apply_candidate_claim_review(ev1).unwrap();
    // Second event claims from pending again (conflict with prior to_state).
    let ev2 = apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::Rejected,
        "candidate_claim",
        "CC-SYN-CONFLICT",
        "conflict",
        Some("FICTIONAL-REVIEWER-D045".into()),
        true,
        None,
        "REV-SYN-D045-C2",
    )
    .unwrap();
    assert!(cat.apply_candidate_claim_review(ev2).is_err());
}

#[test]
fn exp074_serialize_reload_rebuild_equivalence() {
    let (dir, mut cat) = syn();
    let base = cat.candidate_claims["CC-SYN-PENDING"].clone();
    let mut a = base;
    a.claim_id = "CC-SYN-RELOAD".into();
    a.extraction_method = ExtractionMethod::Assisted;
    a.digest = None;
    cat.insert_candidate_claim(a).unwrap();
    let ev = apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::ReviewedWithLimitations,
        "candidate_claim",
        "CC-SYN-RELOAD",
        "reload test",
        Some("FICTIONAL-REVIEWER-D045".into()),
        true,
        None,
        "REV-SYN-D045-RELOAD",
    )
    .unwrap();
    cat.apply_candidate_claim_review(ev).unwrap();
    let cat = cat.with_digest().unwrap();
    let d1 = cat.offline_rebuild_digest().unwrap();
    let path = dir.path().join("reviewed.json");
    cat.write_json(&path).unwrap();
    let loaded = IngestCatalog::load_json(&path).unwrap();
    assert_eq!(
        loaded.candidate_claims["CC-SYN-RELOAD"].review_status,
        ReviewState::ReviewedWithLimitations
    );
    assert_eq!(loaded.offline_rebuild_digest().unwrap(), d1);
    assert_eq!(loaded.offline_rebuild_digest().unwrap(), d1);
    assert_eq!(
        loaded
            .review_events
            .iter()
            .filter(|e| e.event_id == "REV-SYN-D045-RELOAD")
            .count(),
        1
    );
}

#[test]
fn exp075_partial_batch_reconcile_after_event_only_append() {
    let (_dir, mut cat) = syn();
    let base = cat.candidate_claims["CC-SYN-PENDING"].clone();
    let mut a = base;
    a.claim_id = "CC-SYN-PARTIAL".into();
    a.extraction_method = ExtractionMethod::Assisted;
    a.digest = None;
    cat.insert_candidate_claim(a).unwrap();
    let ev = apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::ReviewedWithLimitations,
        "candidate_claim",
        "CC-SYN-PARTIAL",
        "partial failure simulation",
        Some("FICTIONAL-REVIEWER-D045".into()),
        true,
        None,
        "REV-SYN-D045-PARTIAL",
    )
    .unwrap();
    // Simulate legacy bug: append event without updating status.
    cat.push_review_event(ev).unwrap();
    assert_eq!(
        cat.candidate_claims["CC-SYN-PARTIAL"].review_status,
        ReviewState::ClaimPendingReview
    );
    let report = validate_ingest_catalog(&cat).unwrap();
    assert!(!report.ok);
    assert!(report.errors.iter().any(|e| e.contains("out of sync")));
    let reconciled = cat.reconcile_candidate_claim_review_projections().unwrap();
    assert!(reconciled.contains(&"CC-SYN-PARTIAL".to_string()));
    assert_eq!(
        cat.candidate_claims["CC-SYN-PARTIAL"].review_status,
        ReviewState::ReviewedWithLimitations
    );
    let report2 = validate_ingest_catalog(&cat).unwrap();
    assert!(report2.ok, "{:?}", report2.errors);
}

#[test]
fn exp077_no_trust_root_no_authenticated() {
    let ok = apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::ReviewedWithLimitations,
        "candidate_claim",
        "CC-X",
        "human",
        Some("FICTIONAL-REVIEWER-D045".into()),
        true,
        None,
        "REV-AUTH-CHECK",
    )
    .unwrap();
    assert_eq!(
        ok.attestation_level,
        ReviewAttestationLevel::RecordedAttested
    );
    assert_ne!(ok.attestation_level, ReviewAttestationLevel::Authenticated);
}

#[test]
fn bench_ingest_scaling() {
    let mut times = Vec::new();
    for n in [10usize, 100, 1000] {
        let dir = syn_dir();
        let mut store = ArtifactStore::open(dir.path()).unwrap();
        let t0 = Instant::now();
        for i in 0..n {
            let bytes = format!("record-{i}-payload").into_bytes();
            let _ = store
                .store_bytes(
                    &bytes,
                    Some("text/plain".into()),
                    Some(format!("r{i}.txt")),
                    None,
                )
                .unwrap();
        }
        // Verify digests
        for id in store.index().keys() {
            assert!(store.verify_digest(id).unwrap());
        }
        times.push((n, t0.elapsed()));
        eprintln!(
            "m6e_bench records={n} elapsed_ms={}",
            times.last().unwrap().1.as_secs_f64() * 1000.0
        );
    }
    assert!(times[0].1 <= times[2].1 || times[2].1.as_millis() < 60_000);
}

#[test]
fn bench_catalog_rebuild() {
    let (dir, cat) = syn();
    let t0 = Instant::now();
    for _ in 0..100 {
        let _ = cat.offline_rebuild_digest().unwrap();
    }
    let elapsed = t0.elapsed();
    eprintln!(
        "m6e_bench offline_rebuild_100x elapsed_ms={}",
        elapsed.as_secs_f64() * 1000.0
    );
    let _ = dir;
    assert!(elapsed.as_secs() < 30);
}
