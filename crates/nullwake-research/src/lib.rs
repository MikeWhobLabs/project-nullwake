//! Domain-neutral multi-case research foundation for Project Nullwake (M7A).
//!
//! Intentionally independent of `nullwake-sim` physical simulation types so
//! non-physical investigative domains (such as manuscript corpus analysis) can
//! share case registration, namespace isolation, experiment lifecycle locking,
//! reproducibility metadata, and auditable result envelopes without coupling to
//! Dyatlov-specific physics.

pub mod case_id;
pub mod digest;
pub mod envelope;
pub mod error;
pub mod experiment;
pub mod hypothesis;
pub mod lifecycle;
pub mod locked_experiment;
pub mod manifest;
pub mod manifest_repro;
pub mod namespace;
pub mod partition;
pub mod reproducibility;

pub use case_id::{CaseDomain, CaseId, CaseStatus};
pub use digest::{hash_bytes, hash_json, is_valid_sha256_hex};
pub use envelope::{
    ExperimentResultEnvelope, OutcomeClassification, RESULT_ENVELOPE_SCHEMA_VERSION,
};
pub use error::{ResearchError, Result};
pub use experiment::{InputArtifactRef, ResearchExperimentSpec, EXPERIMENT_SPEC_SCHEMA_VERSION};
pub use hypothesis::{
    HypothesisRegistry, PredictionSpec, RegisteredHypothesis, HYPOTHESIS_REGISTRY_SCHEMA_VERSION,
    REGISTERED_HYPOTHESIS_SCHEMA_VERSION,
};
pub use lifecycle::{validate_transition, ExperimentLifecycleState, LifecycleTransitionRecord};
pub use locked_experiment::{
    CanonicalParamValue, EvaluationMode, LockedExperimentDefinition, MeasurementDefinitionRef,
    PlannedComparisonSpec, CANONICAL_NO_FLOAT_DIGEST_STRATEGY, LOCKED_EXPERIMENT_SCHEMA_VERSION,
};
pub use manifest::{
    validate_relative_path, CaseManifest, CaseRegistry, CatalogReference,
    CASE_MANIFEST_SCHEMA_VERSION,
};
pub use manifest_repro::{
    ExperimentReproducibilityManifest, VolatileExecutionInfo,
    REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION,
};
pub use namespace::{validate_safe_segment, CaseNamespace};
pub use partition::{
    GroupingConstraint, PartitionGroupingRule, PartitionItem, PartitionManifest, PartitionRole,
    UnknownGroupPolicy, PARTITION_MANIFEST_SCHEMA_VERSION,
};
pub use reproducibility::{
    ExecutionEnvironmentInfo, ReproducibilityMetadata, DEFAULT_INTEGRITY_NOTE,
    REPRODUCIBILITY_SCHEMA_VERSION,
};

pub const RESEARCH_API_VERSION: &str = "1.0.0";
