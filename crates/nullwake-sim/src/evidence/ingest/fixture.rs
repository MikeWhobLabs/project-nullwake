//! Synthetic ingestion fixtures — never enter CASE-001 as historical evidence.

use std::path::Path;

use crate::error::Result;
use crate::evidence::epistemic::EpistemicClass;
use crate::evidence::provenance::ProvenanceRelation;
use crate::evidence::unknown::FieldPresence;

use super::acquisition::{import_local_bytes, AcquisitionRecord, ArtifactKindHint};
use super::artifact::ArtifactStore;
use super::extraction::{stage_candidate_claim, CandidateClaim, ExtractionMethod};
use super::ingest_catalog::{IngestCatalog, IngestEntityRef, IngestProvenanceEdge};
use super::locator::{ImageRegion, PageSemantics, SourceLocator};
use super::review::{apply_review_transition, ReviewState};
use super::transcription::{correct_transcription, Transcription, TranscriptionMethod};
use super::translation::{Translation, TranslationMethod};

pub const SYN_INGEST_CASE_ID: &str = "CASE-SYN-INGEST-001";

/// Build a complete synthetic ingestion catalog under `store_root`.
pub fn case_syn_ingest_001(store_root: &Path) -> Result<IngestCatalog> {
    let mut store = ArtifactStore::open(store_root)?;
    let mut cat = IngestCatalog::new(SYN_INGEST_CASE_ID);
    cat.title = Some("Synthetic ingestion fixture (fictional; not historical)".into());
    cat.artifact_store_root = Some(store_root.display().to_string());

    // Original document bytes
    let original = b"SYNTHETIC ORIGINAL DOCUMENT\nPage 1\nWitness stated the temperature was around midnight.\nIllegible: [???]\n";
    let (art_orig, acq_a) = import_local_bytes(
        &mut store,
        original,
        AcquisitionRecord {
            schema_version: super::acquisition::ACQUISITION_SCHEMA_VERSION.into(),
            acquisition_id: "ACQ-SYN-A".into(),
            artifact_id: String::new(),
            requested_url: Some("https://example.invalid/synth/original.txt".into()),
            resolved_url: Some("https://example.invalid/synth/original.txt".into()),
            redirect_chain: vec![],
            http_status: Some(200),
            content_type: Some("text/plain".into()),
            content_length: None,
            acquired_filename: Some("original.txt".into()),
            retrieval_timestamp_utc: "2099-01-01T00:00:00Z".into(),
            retrieval_method: "local_import".into(),
            tool_version: Some(env!("CARGO_PKG_VERSION").into()),
            host_or_custodian: Some("synthetic fixture host".into()),
            archive_collection_id: Some("SYN-COL-1".into()),
            document_title: Some("Synthetic original".into()),
            claimed_original_creator: Some("Fictional clerk".into()),
            claimed_creation_date: Some("1959 (fictional)".into()),
            publication_or_reproduction_date: Some("2099".into()),
            access_status: Some("synthetic_only".into()),
            rights_or_license: Some("CC0 synthetic fixture".into()),
            artifact_kind_hint: ArtifactKindHint::SyntheticFixture,
            retrieval_notes: vec!["Fictional fixture. Not a historical document.".into()],
            parent_source_refs: vec![],
            digest: None,
        },
        Some("text/plain".into()),
        Some("original.txt".into()),
    )?;
    cat.insert_artifact(art_orig.clone())?;
    cat.insert_acquisition(acq_a)?;

    // Digitized image (different bytes = distinct artifact)
    let scan = b"PNG-SYNTHETIC-SCAN-BYTES-NOT-A-REAL-IMAGE";
    let (art_scan, acq_scan) = import_local_bytes(
        &mut store,
        scan,
        AcquisitionRecord {
            schema_version: super::acquisition::ACQUISITION_SCHEMA_VERSION.into(),
            acquisition_id: "ACQ-SYN-SCAN".into(),
            artifact_id: String::new(),
            requested_url: Some("https://example.invalid/synth/scan.bin".into()),
            resolved_url: Some("https://example.invalid/synth/scan.bin".into()),
            redirect_chain: vec![],
            http_status: Some(200),
            content_type: Some("application/octet-stream".into()),
            content_length: None,
            acquired_filename: Some("scan.bin".into()),
            retrieval_timestamp_utc: "2099-01-01T00:01:00Z".into(),
            retrieval_method: "local_import".into(),
            tool_version: Some(env!("CARGO_PKG_VERSION").into()),
            host_or_custodian: Some("synthetic fixture host".into()),
            archive_collection_id: Some("SYN-COL-1".into()),
            document_title: Some("Synthetic scan".into()),
            claimed_original_creator: None,
            claimed_creation_date: None,
            publication_or_reproduction_date: Some("2099".into()),
            access_status: Some("synthetic_only".into()),
            rights_or_license: Some("CC0 synthetic fixture".into()),
            artifact_kind_hint: ArtifactKindHint::Scan,
            retrieval_notes: vec!["Digitized synthetic image bytes.".into()],
            parent_source_refs: vec!["ACQ-SYN-A".into()],
            digest: None,
        },
        Some("application/octet-stream".into()),
        Some("scan.bin".into()),
    )?;
    cat.insert_artifact(art_scan.clone())?;
    cat.insert_acquisition(acq_scan)?;

    // Duplicate content via second URL → shared artifact, separate acquisition
    let (art_dup, acq_b) = import_local_bytes(
        &mut store,
        original,
        AcquisitionRecord {
            schema_version: super::acquisition::ACQUISITION_SCHEMA_VERSION.into(),
            acquisition_id: "ACQ-SYN-B-DUP".into(),
            artifact_id: String::new(),
            requested_url: Some("https://mirror.example.invalid/synth/original.txt".into()),
            resolved_url: Some("https://mirror.example.invalid/synth/original.txt".into()),
            redirect_chain: vec![],
            http_status: Some(200),
            content_type: Some("text/plain".into()),
            content_length: None,
            acquired_filename: Some("original-mirror.txt".into()),
            retrieval_timestamp_utc: "2099-01-01T00:02:00Z".into(),
            retrieval_method: "local_import".into(),
            tool_version: Some(env!("CARGO_PKG_VERSION").into()),
            host_or_custodian: Some("synthetic mirror".into()),
            archive_collection_id: None,
            document_title: Some("Synthetic original (mirror)".into()),
            claimed_original_creator: None,
            claimed_creation_date: None,
            publication_or_reproduction_date: None,
            access_status: Some("synthetic_only".into()),
            rights_or_license: Some("CC0 synthetic fixture".into()),
            artifact_kind_hint: ArtifactKindHint::UnknownReproduction,
            retrieval_notes: vec![
                "Identical bytes to ACQ-SYN-A; not independent corroboration.".into(),
            ],
            parent_source_refs: vec![],
            digest: None,
        },
        Some("text/plain".into()),
        Some("original-mirror.txt".into()),
    )?;
    assert_eq!(art_dup.artifact_id, art_orig.artifact_id);
    cat.insert_artifact(art_dup)?;
    cat.insert_acquisition(acq_b)?;

    // Changed content → new artifact
    let changed = b"SYNTHETIC ORIGINAL DOCUMENT\nMODIFIED LATER\n";
    let (art_changed, acq_changed) = import_local_bytes(
        &mut store,
        changed,
        AcquisitionRecord {
            schema_version: super::acquisition::ACQUISITION_SCHEMA_VERSION.into(),
            acquisition_id: "ACQ-SYN-CHANGED".into(),
            artifact_id: String::new(),
            requested_url: Some("https://example.invalid/synth/original.txt".into()),
            resolved_url: Some("https://example.invalid/synth/original.txt".into()),
            redirect_chain: vec![],
            http_status: Some(200),
            content_type: Some("text/plain".into()),
            content_length: None,
            acquired_filename: Some("original-v2.txt".into()),
            retrieval_timestamp_utc: "2099-06-01T00:00:00Z".into(),
            retrieval_method: "local_import".into(),
            tool_version: Some(env!("CARGO_PKG_VERSION").into()),
            host_or_custodian: Some("synthetic fixture host".into()),
            archive_collection_id: None,
            document_title: Some("Synthetic original (later fetch)".into()),
            claimed_original_creator: None,
            claimed_creation_date: None,
            publication_or_reproduction_date: None,
            access_status: Some("synthetic_only".into()),
            rights_or_license: Some("CC0 synthetic fixture".into()),
            artifact_kind_hint: ArtifactKindHint::UnknownReproduction,
            retrieval_notes: vec![
                "Later fetch returned different bytes; new artifact identity.".into(),
            ],
            parent_source_refs: vec![],
            digest: None,
        },
        Some("text/plain".into()),
        Some("original-v2.txt".into()),
    )?;
    assert_ne!(art_changed.artifact_id, art_orig.artifact_id);
    cat.insert_artifact(art_changed)?;
    cat.insert_acquisition(acq_changed)?;

    // Unavailable original
    cat.acquisition_failures
        .push(super::acquisition::AcquisitionFailure {
            acquisition_id: "ACQ-SYN-MISSING".into(),
            requested_url: Some("https://example.invalid/synth/missing-page.pdf".into()),
            failure_reason: "HTTP 404 — page unavailable".into(),
            retrieval_timestamp_utc: "2099-01-01T00:03:00Z".into(),
            notes: vec!["Do not invent missing page content.".into()],
        });

    // Locators
    let loc_text = SourceLocator {
        schema_version: super::locator::LOCATOR_SCHEMA_VERSION.into(),
        locator_id: "LOC-SYN-P1".into(),
        artifact_id: art_orig.artifact_id.clone(),
        document_id: Some("DOC-SYN-1".into()),
        page: Some(PageSemantics {
            internal_index_0: Some(0),
            displayed_page_1: Some(1),
            printed_page_label: Some("1".into()),
        }),
        image_or_scan_id: None,
        text_span_start: Some(28),
        text_span_end: Some(80),
        paragraph_or_line_id: Some("p1-l2".into()),
        image_region: None,
        original_language_passage: Some(
            "Witness stated the temperature was around midnight.".into(),
        ),
        locator_status: "resolved".into(),
        revises: None,
        revision_reason: None,
        notes: None,
        digest: None,
    }
    .with_digest()?;
    cat.insert_locator(loc_text)?;

    let loc_img = SourceLocator {
        schema_version: super::locator::LOCATOR_SCHEMA_VERSION.into(),
        locator_id: "LOC-SYN-IMG".into(),
        artifact_id: art_scan.artifact_id.clone(),
        document_id: Some("DOC-SYN-SCAN".into()),
        page: Some(PageSemantics {
            internal_index_0: Some(0),
            displayed_page_1: Some(1),
            printed_page_label: None,
        }),
        image_or_scan_id: Some("scan-0".into()),
        text_span_start: None,
        text_span_end: None,
        paragraph_or_line_id: None,
        image_region: Some(ImageRegion {
            x0: 0.1,
            y0: 0.1,
            x1: 0.4,
            y1: 0.3,
            coordinate_space: "normalized_0_1".into(),
            reference_width_px: None,
            reference_height_px: None,
        }),
        original_language_passage: None,
        locator_status: "pending_manual_inspection".into(),
        revises: None,
        revision_reason: None,
        notes: Some("Image region requires manual inspection.".into()),
        digest: None,
    }
    .with_digest()?;
    cat.insert_locator(loc_img)?;

    // Transcription with illegible span
    let tx1 = Transcription {
        schema_version: super::transcription::TRANSCRIPTION_SCHEMA_VERSION.into(),
        transcription_id: "TX-SYN-1".into(),
        artifact_id: art_orig.artifact_id.clone(),
        locator_id: "LOC-SYN-P1".into(),
        original_language: "en".into(),
        method: TranscriptionMethod::Manual,
        tool_and_version: None,
        transcribed_text: "Witness stated the temperature was around midnight. Illegible: [???]"
            .into(),
        uncertain_or_illegible_spans: vec!["[???]".into()],
        editor_or_proposer: Some("synthetic-agent".into()),
        review_status: ReviewState::TranscriptionPendingReview,
        revises: None,
        revision_reason: None,
        notes: Some("Preserve illegible honestly.".into()),
        digest: None,
    }
    .with_digest()?;
    cat.insert_transcription(tx1.clone())?;

    let tx2 = correct_transcription(
        &tx1,
        "TX-SYN-1-CORR",
        "Witness stated the temperature was around midnight. Illegible: [???]",
        "minor punctuation only; no invented readings",
        Some("synthetic-editor".into()),
    )?;
    cat.insert_transcription(tx2)?;

    // Competing translations
    let tr1 = Translation {
        schema_version: super::translation::TRANSLATION_SCHEMA_VERSION.into(),
        translation_id: "TR-SYN-A".into(),
        source_transcription_id: "TX-SYN-1".into(),
        source_language: "en".into(),
        target_language: "ru".into(),
        method: TranslationMethod::Human,
        translator_or_tool: Some("fictional-translator-A".into()),
        translated_text: "Свидетель заявил, что температура была около полуночи.".into(),
        ambiguous_terminology: vec!["around midnight".into()],
        untranslated_segments: vec![],
        alternative_rendering: None,
        review_status: ReviewState::TranslationPendingReview,
        revises: None,
        revision_reason: None,
        notes: Some("Ambiguous temporal phrase retained.".into()),
        digest: None,
    }
    .with_digest()?;
    let tr2 = Translation {
        schema_version: super::translation::TRANSLATION_SCHEMA_VERSION.into(),
        translation_id: "TR-SYN-B".into(),
        source_transcription_id: "TX-SYN-1".into(),
        source_language: "en".into(),
        target_language: "ru".into(),
        method: TranslationMethod::MachineGenerated,
        translator_or_tool: Some("machine-mt-v0".into()),
        translated_text: "Свидетель сказал, что было около 00:00.".into(),
        ambiguous_terminology: vec![
            "machine rendered 'around midnight' as 00:00 — precision laundering risk".into(),
        ],
        untranslated_segments: vec![],
        alternative_rendering: Some("около полуночи".into()),
        review_status: ReviewState::TranslationPendingReview,
        revises: None,
        revision_reason: None,
        notes: Some("Competing translation; no automatic winner.".into()),
        digest: None,
    }
    .with_digest()?;
    cat.insert_translation(tr1)?;
    cat.insert_translation(tr2)?;

    // Candidate claim — pending review (approximate time preserved)
    let claim = stage_candidate_claim(CandidateClaim {
        schema_version: super::extraction::CANDIDATE_CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CC-SYN-TEMP-MIDNIGHT".into(),
        artifact_id: art_orig.artifact_id.clone(),
        locator_id: "LOC-SYN-P1".into(),
        original_language_span: Some("Witness stated the temperature was around midnight.".into()),
        transcription_id: Some("TX-SYN-1".into()),
        translation_id: Some("TR-SYN-A".into()),
        subject: "witness_report.temperature_timing".into(),
        predicate: "reported_as".into(),
        object_or_value: "around midnight".into(),
        units: None,
        time_qualifier: FieldPresence::Approximate {
            value: crate::evidence::time::TemporalQualifier::Approximate {
                description: "around midnight".into(),
                anchor: None,
            },
            notes: Some("Do not collapse to 00:00:00".into()),
        },
        location_qualifier: FieldPresence::NotRecorded {
            notes: Some("location not stated in passage".into()),
        },
        epistemic_class: EpistemicClass::ReportedSecondhand,
        extraction_method: ExtractionMethod::AutomatedProposed,
        extraction_uncertainty: vec![
            "Document records a report; does not establish the temperature or time as fact.".into(),
        ],
        review_status: ReviewState::ClaimPendingReview,
        provenance_notes: vec![],
        stable_claim_id: None,
        revises: None,
        revision_reason: None,
        digest: None,
    })?;
    cat.insert_candidate_claim(claim)?;

    // Fictional review approval (explicitly labeled synthetic — not real human).
    // Event + stored status move together via apply_candidate_claim_review.
    let ev = apply_review_transition(
        ReviewState::ClaimPendingReview,
        ReviewState::ReviewedWithLimitations,
        "candidate_claim",
        "CC-SYN-TEMP-MIDNIGHT",
        "synthetic fixture approval only — NOT a real historical review",
        Some("FICTIONAL-REVIEWER-SYNTH".into()),
        true,
        Some("2099-01-02T00:00:00Z".into()),
        "REV-SYN-1",
    )?;
    cat.apply_candidate_claim_review(ev)?;
    // Second claim stays pending (no review event).
    let claim2 = stage_candidate_claim(CandidateClaim {
        schema_version: super::extraction::CANDIDATE_CLAIM_SCHEMA_VERSION.into(),
        claim_id: "CC-SYN-PENDING".into(),
        artifact_id: art_orig.artifact_id.clone(),
        locator_id: "LOC-SYN-P1".into(),
        original_language_span: Some("Illegible: [???]".into()),
        transcription_id: Some("TX-SYN-1".into()),
        translation_id: None,
        subject: "passage.illegible".into(),
        predicate: "contains".into(),
        object_or_value: "[???]".into(),
        units: None,
        time_qualifier: FieldPresence::Unknown { notes: None },
        location_qualifier: FieldPresence::Unknown { notes: None },
        epistemic_class: EpistemicClass::Unknown,
        extraction_method: ExtractionMethod::Manual,
        extraction_uncertainty: vec!["Illegible span — no invented reading.".into()],
        review_status: ReviewState::ClaimPendingReview,
        provenance_notes: vec![],
        stable_claim_id: None,
        revises: None,
        revision_reason: None,
        digest: None,
    })?;
    cat.insert_candidate_claim(claim2)?;

    // Provenance edges
    cat.insert_edge(IngestProvenanceEdge {
        from: IngestEntityRef::Artifact {
            id: art_scan.artifact_id.clone(),
        },
        to: IngestEntityRef::Artifact {
            id: art_orig.artifact_id.clone(),
        },
        relation: ProvenanceRelation::DigitizedFrom,
        notes: Some("synthetic scan of synthetic original".into()),
    })?;
    cat.insert_edge(IngestProvenanceEdge {
        from: IngestEntityRef::Transcription {
            id: "TX-SYN-1".into(),
        },
        to: IngestEntityRef::Artifact {
            id: art_orig.artifact_id.clone(),
        },
        relation: ProvenanceRelation::Transcribes,
        notes: None,
    })?;
    cat.insert_edge(IngestProvenanceEdge {
        from: IngestEntityRef::Translation {
            id: "TR-SYN-A".into(),
        },
        to: IngestEntityRef::Transcription {
            id: "TX-SYN-1".into(),
        },
        relation: ProvenanceRelation::Translates,
        notes: None,
    })?;
    cat.insert_edge(IngestProvenanceEdge {
        from: IngestEntityRef::Translation {
            id: "TR-SYN-B".into(),
        },
        to: IngestEntityRef::Transcription {
            id: "TX-SYN-1".into(),
        },
        relation: ProvenanceRelation::Translates,
        notes: Some("competing translation".into()),
    })?;
    cat.insert_edge(IngestProvenanceEdge {
        from: IngestEntityRef::Acquisition {
            id: "ACQ-SYN-B-DUP".into(),
        },
        to: IngestEntityRef::Acquisition {
            id: "ACQ-SYN-A".into(),
        },
        relation: ProvenanceRelation::Reproduces,
        notes: Some("same bytes; not independent".into()),
    })?;

    // Sync store index into catalog (already inserted)
    for a in store.index().values() {
        cat.insert_artifact(a.clone())?;
    }

    cat.with_digest()
}
