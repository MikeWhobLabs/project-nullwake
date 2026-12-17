//! M6E historical source acquisition, preservation, and evidence ingestion.
//!
//! Pipeline: Discovery → Acquisition → Immutable Artifact → Identification →
//! Transcription → Translation → Proposed Claim → Review → Evidence Catalog
//!
//! Source availability ≠ authenticity. Transcription ≠ original. Translation ≠ observation.
//! Proposed claim ≠ established fact. Automated tests ≠ human review.

pub mod acquisition;
pub mod artifact;
pub mod extraction;
pub mod fixture;
pub mod ingest_catalog;
pub mod locator;
pub mod passage_coverage;
pub mod provenance_path;
pub mod review;
pub mod transcription;
pub mod translation;
pub mod validation;

pub use acquisition::{
    import_local_bytes, AcquisitionFailure, AcquisitionRecord, ArtifactKindHint,
    ACQUISITION_SCHEMA_VERSION,
};
pub use artifact::{ArtifactStore, SourceArtifact, ARTIFACT_SCHEMA_VERSION, MAX_ARTIFACT_BYTES};
pub use extraction::{
    correct_candidate_claim, stage_candidate_claim, CandidateClaim, ExtractionMethod,
    CANDIDATE_CLAIM_SCHEMA_VERSION,
};
pub use fixture::{case_syn_ingest_001, SYN_INGEST_CASE_ID};
pub use ingest_catalog::{
    IngestCatalog, IngestCatalogManifest, IngestEntityRef, IngestProvenanceEdge,
    INGEST_CATALOG_SCHEMA_VERSION,
};
pub use locator::{
    revise_locator, validate_locator, ImageRegion, PageSemantics, SourceLocator,
    LOCATOR_SCHEMA_VERSION,
};
pub use passage_coverage::{
    assert_automation_cannot_attest_human, assess_locator_geometry,
    assess_passage_coverage_by_region, machine_assisted_region_assessment,
    HumanSourceVerificationStatus, LocatorGeometryValidity, PassageCoverageAssessment,
    PassageCoverageStatus,
};
pub use provenance_path::{
    active_historical_pending_claims, fail_if_transcription_uses_deficient_prior_locator,
    resolve_supporting_source_path, validate_passage_present_in_active_locator,
    SupportingSourcePath,
};
pub use review::{
    apply_review_transition, classify_review_attestation, ReviewAttestationLevel, ReviewDecision,
    ReviewEvent, ReviewState, REVIEW_SCHEMA_VERSION,
};
pub use transcription::{
    correct_transcription, revise_transcription, Transcription, TranscriptionMethod,
    TRANSCRIPTION_SCHEMA_VERSION,
};
pub use translation::{Translation, TranslationMethod, TRANSLATION_SCHEMA_VERSION};
pub use validation::{apply_passage_assessments, validate_ingest_catalog, IngestValidationReport};
