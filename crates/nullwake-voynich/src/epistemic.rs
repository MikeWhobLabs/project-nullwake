//! Explicit evidentiary status and uncertainty-exclusion accounting (M7C).
//!
//! Classifications describe how a measurement depends on transcription,
//! normalization, or interpretive assumptions — never whether a hypothesis is true.

use serde::{Deserialize, Serialize};

/// Evidentiary dependency classification of a statistical measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeasurementEvidentiaryStatus {
    DirectCountFromTranscription,
    AffectedByNormalization,
    AffectedByUncertainTranscription,
    InterpretationDependent,
    UnsupportedOrUnavailable,
}

/// Explicitly distinguishes transcription symbols from normalized units and manuscript glyph claims.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeasurementUnitLayer {
    TranscriptionSymbols,
    NormalizedUnits,
    ManuscriptGlyphInterpretation,
}

/// Separate accounting for unknown, ambiguous, uncertain-boundary, and missing observations.
///
/// These categories are never merged into a single undifferentiated bucket.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UncertaintyExclusionCounts {
    /// Tokens containing `?` (illegible / unknown glyph reading).
    pub unknown_glyph_tokens: u64,
    /// Tokens containing `[alt:alt]`, `{...}`, or `@nnn;` (ambiguous or rare glyph encodings).
    pub ambiguous_alternative_tokens: u64,
    /// Tokens containing `,` (uncertain word boundary preserved under conservative profiles).
    pub uncertain_boundary_tokens: u64,
    /// Explicit count of missing observations / unexamined folios or loci.
    pub missing_observations: u64,
    /// Distinct tokens excluded from confirmed counts due to >=1 uncertainty marker.
    pub total_excluded_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeasurementProvenanceHeader {
    pub measurement_id: String,
    pub evidentiary_status: MeasurementEvidentiaryStatus,
    pub unit_layer: MeasurementUnitLayer,
    #[serde(default)]
    pub assumptions: Vec<String>,
    pub uncertainty_exclusions: UncertaintyExclusionCounts,
}
