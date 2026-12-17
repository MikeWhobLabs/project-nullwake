//! M6A evidence domain: sources, records, claims, provenance, and epistemic boundaries.
//!
//! This module is intentionally separate from authoritative simulation state.
//! Adding or editing evidence must not mutate agent positions, environment fields,
//! terrain, thermal state, resources, or simulation time.
//!
//! Distinct from crate-root `provenance::Provenance`, which annotates *simulation*
//! parameter provenance. Evidence-catalog provenance lives here.

pub mod catalog;
pub mod claim;
pub mod conflict;
pub mod epistemic;
pub mod fixture;
pub mod independence;
pub mod ingest;
pub mod provenance;
pub mod record;
pub mod source;
pub mod space;
pub mod time;
pub mod unknown;
pub mod validation;

pub use catalog::{EvidenceCatalog, EvidenceCatalogManifest, CATALOG_SCHEMA_VERSION};
pub use claim::{
    Claim, ClaimId, ClaimProvenance, ClaimStatus, ClaimType, ClaimValue, CLAIM_SCHEMA_VERSION,
};
pub use conflict::{
    compare_claims, ComparisonMethod, ComparisonOutcome, ConflictClassification, ConflictReport,
};
pub use epistemic::{EpistemicClass, EpistemicNote, EpistemicTransition};
pub use fixture::case_syn_001;
pub use independence::{assess_independence, IndependenceKind, IndependenceReport};
pub use provenance::{EntityRef, ProvenanceEdge, ProvenanceRelation, PROVENANCE_SCHEMA_VERSION};
pub use record::{
    EvidenceContent, EvidenceId, EvidenceRecord, EvidenceRecordType, SourceRef,
    EVIDENCE_SCHEMA_VERSION,
};
pub use source::{
    AccessibilityStatus, SourceCategory, SourceId, SourceRecord, SOURCE_SCHEMA_VERSION,
};
pub use space::{CoordinateRef, LocationQualifier};
pub use time::{CalendarDate, TemporalQualifier, TimeInstant, TimeReferenceFrame};
pub use unknown::{FieldPresence, PresenceKind};
pub use validation::{CatalogIssue, ValidationReport};
