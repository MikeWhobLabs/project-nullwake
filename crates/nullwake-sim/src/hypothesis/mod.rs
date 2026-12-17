//! M6D: competing hypotheses, prediction contracts, evidence compatibility.
//!
//! Compatible ≠ true. Missing evidence ≠ contradiction. Prospective ≠ retrospective.
//! A simulated prediction is not evidence. No automatic ranking or credibility scores.

pub mod compatibility;
pub mod discriminating;
pub mod fixture;
pub mod hypothesis_catalog;
pub mod hypothesis_comparison;
pub mod hypothesis_def;
pub mod prediction;
pub mod prediction_binding;
pub mod validation;

pub use compatibility::{
    compare_prediction_to_observation, observation_from_evidence,
    reject_unweighted_likelihood_claim, ComparisonObservation, CompatibilityAssessment,
    CompatibilityResult, COMPATIBILITY_SCHEMA_VERSION,
};
pub use discriminating::{
    find_discriminating_observables, DiscriminatingCandidate, DiscriminatingStatus,
};
pub use fixture::{
    case_syn_001_h_evidence, case_syn_001_hypotheses, h1_config, h2_config, run_h1, run_h2,
    unsupported_electrical_hypothesis, InvestigationFixture,
};
pub use hypothesis_catalog::{
    HypothesisCatalog, HypothesisCatalogManifest, HYPOTHESIS_CATALOG_SCHEMA_VERSION,
};
pub use hypothesis_comparison::{
    build_comparison_report, ComparisonInput, ComparisonReport, EvidenceSelectionSnapshot,
    NumericalSensitivityNote, COMPARISON_REPORT_SCHEMA_VERSION,
};
pub use hypothesis_def::{
    AssumptionLedger, Hypothesis, HypothesisStatus, MechanismExecutability,
    HYPOTHESIS_SCHEMA_VERSION,
};
pub use prediction::{
    lock_prediction_set, revise_prediction, ObservableKind, Prediction, PredictionLockKind,
    PredictionPredicate, PredictionSet, PredictionStatus, PREDICTION_SCHEMA_VERSION,
};
pub use prediction_binding::{
    extract_observation, reject_unknown_output_field, AllowedSimOutput, ExtractedObservation,
    PredictionBinding, PREDICTION_BINDING_SCHEMA_VERSION,
};
pub use validation::{validate_hypothesis_catalog, HypothesisValidationReport};
