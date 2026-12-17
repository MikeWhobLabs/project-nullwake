//! Provenance and uncertainty metadata for scientific inputs.
//!
//! Historical values must never be silently treated as exact facts.

use serde::{Deserialize, Serialize};

/// How a value relates to empirical observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceClass {
    /// Directly documented observation from a primary source.
    DocumentedObservation,
    /// Measurement derived from documented observations by a stated method.
    DerivedMeasurement,
    /// Scientific estimate with stated method and uncertainty.
    ScientificEstimate,
    /// Explicit experimental assumption for a controlled run.
    ExperimentalAssumption,
    /// Speculative hypothesis parameter under test.
    SpeculativeHypothesis,
    /// Synthetic fixture for engine validation; not historical.
    SyntheticFixture,
}

/// Qualitative confidence label. Prefer quantitative uncertainty when available.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    High,
    Medium,
    Low,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Uncertainty {
    /// Optional absolute half-width in the quantity's native unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absolute: Option<f64>,
    /// Optional relative half-width (0.1 = ±10%).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    pub evidence_class: EvidenceClass,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_citation: Option<String>,
    #[serde(default)]
    pub confidence: Confidence,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncertainty: Option<Uncertainty>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

impl Provenance {
    pub fn synthetic(notes: impl Into<String>) -> Self {
        Self {
            evidence_class: EvidenceClass::SyntheticFixture,
            source_id: None,
            source_citation: None,
            confidence: Confidence::Unknown,
            uncertainty: None,
            notes: Some(notes.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_roundtrips_json() {
        let p = Provenance::synthetic("flat terrain fixture");
        let s = serde_json::to_string(&p).unwrap();
        let back: Provenance = serde_json::from_str(&s).unwrap();
        assert_eq!(p, back);
        assert_eq!(back.evidence_class, EvidenceClass::SyntheticFixture);
    }
}
