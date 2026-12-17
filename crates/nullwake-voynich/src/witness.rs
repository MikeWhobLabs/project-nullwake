//! Transcription witnesses, separating alphabet, file format, and witness lineage.

use std::collections::{BTreeMap, BTreeSet};

use nullwake_research::hash_json;
use serde::{Deserialize, Serialize};

use crate::error::{Result, VoynichError};
use crate::folio::FolioId;

pub const WITNESS_SCHEMA_VERSION: &str = "1.0.0";

/// Symbol convention / transliteration alphabet (distinct from file format and witness).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptionAlphabet {
    Eva,
    EvaBasic,
    Currier,
    Fsg,
    V101,
    Other(String),
}

/// Serialization file format (distinct from alphabet and witness independence).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptionFileFormat {
    Ivtff20,
    Ivtff17,
    PlainText,
    Other(String),
}

/// Derivation status of a transcription witness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WitnessIndependenceKind {
    IndependentPrimary,
    DerivedFromSingleWitness,
    CompositeMultiParent,
    Unknown,
}

/// Explicit derivation lineage record preventing format conversions from masquerading as independent witnesses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptionLineage {
    pub independence_kind: WitnessIndependenceKind,
    #[serde(default)]
    pub parent_witness_ids: Vec<String>,
    pub lineage_basis: String,
    #[serde(default)]
    pub derivation_operations: Vec<String>,
}

impl TranscriptionLineage {
    pub fn validate(&self, witness_id: &str) -> Result<()> {
        if self.lineage_basis.trim().is_empty() {
            return Err(VoynichError::Provenance(format!(
                "witness '{witness_id}' requires non-empty lineage_basis"
            )));
        }
        for parent in &self.parent_witness_ids {
            if parent == witness_id {
                return Err(VoynichError::Provenance(format!(
                    "witness '{witness_id}' cannot list itself as a parent"
                )));
            }
        }
        match self.independence_kind {
            WitnessIndependenceKind::IndependentPrimary => {
                if !self.parent_witness_ids.is_empty() {
                    return Err(VoynichError::Provenance(format!(
                        "IndependentPrimary witness '{witness_id}' cannot declare parent_witness_ids"
                    )));
                }
            }
            WitnessIndependenceKind::DerivedFromSingleWitness => {
                if self.parent_witness_ids.len() != 1 {
                    return Err(VoynichError::Provenance(format!(
                        "DerivedFromSingleWitness '{witness_id}' must declare exactly 1 parent_witness_id"
                    )));
                }
            }
            WitnessIndependenceKind::CompositeMultiParent => {
                if self.parent_witness_ids.len() < 2 {
                    return Err(VoynichError::Provenance(format!(
                        "CompositeMultiParent '{witness_id}' must declare at least 2 parent_witness_ids"
                    )));
                }
            }
            WitnessIndependenceKind::Unknown => {}
        }
        Ok(())
    }
}

/// Registered transcription witness bound to an immutable source artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptionWitness {
    pub schema_version: String,
    pub witness_id: String,
    pub display_name: String,
    pub transcriber_attribution: String,
    pub source_id: String,
    pub alphabet: TranscriptionAlphabet,
    pub file_format: TranscriptionFileFormat,
    pub lineage: TranscriptionLineage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ivtff_header_alphabet_code: Option<String>,
    #[serde(default)]
    pub covered_folios: Vec<FolioId>,
    #[serde(default)]
    pub known_uncertainties: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record_digest: Option<String>,
}

impl TranscriptionWitness {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != WITNESS_SCHEMA_VERSION {
            return Err(VoynichError::Validation(format!(
                "witness '{}' unsupported schema_version '{}'; expected '{}'",
                self.witness_id, self.schema_version, WITNESS_SCHEMA_VERSION
            )));
        }
        if self.witness_id.trim().is_empty()
            || self.display_name.trim().is_empty()
            || self.transcriber_attribution.trim().is_empty()
            || self.source_id.trim().is_empty()
        {
            return Err(VoynichError::Validation(format!(
                "witness '{}' requires non-empty witness_id, display_name, transcriber_attribution, and source_id",
                self.witness_id
            )));
        }
        if self.covered_folios.is_empty() {
            return Err(VoynichError::Validation(format!(
                "witness '{}' must declare at least one covered folio",
                self.witness_id
            )));
        }
        self.lineage.validate(&self.witness_id)?;
        if let Some(embedded) = &self.record_digest {
            let computed = self.compute_digest()?;
            if embedded != &computed {
                return Err(VoynichError::IntegrityMismatch(format!(
                    "witness '{}' record_digest mismatch: embedded={}, computed={}",
                    self.witness_id, embedded, computed
                )));
            }
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.record_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.record_digest = None;
        self.validate()?;
        self.record_digest = Some(self.compute_digest()?);
        Ok(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairwiseIndependence {
    Independent,
    Dependent,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WitnessIndependenceAssessment {
    pub witness_a: String,
    pub witness_b: String,
    pub relation: PairwiseIndependence,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared_ancestor_ids: Vec<String>,
    pub explanation: String,
}

fn collect_lineage_roots(
    start_id: &str,
    witnesses: &BTreeMap<String, TranscriptionWitness>,
) -> Result<(BTreeSet<String>, BTreeSet<String>, bool)> {
    let mut visited = BTreeSet::new();
    let mut active_path = BTreeSet::new();
    let mut roots = BTreeSet::new();
    let mut saw_unknown = false;

    fn dfs(
        id: &str,
        witnesses: &BTreeMap<String, TranscriptionWitness>,
        visited: &mut BTreeSet<String>,
        active_path: &mut BTreeSet<String>,
        roots: &mut BTreeSet<String>,
        saw_unknown: &mut bool,
    ) -> Result<()> {
        if active_path.contains(id) {
            return Err(VoynichError::Provenance(format!(
                "witness lineage cycle detected at '{id}'"
            )));
        }
        let w = witnesses.get(id).ok_or_else(|| {
            VoynichError::Provenance(format!("witness lineage references unknown witness '{id}'"))
        })?;
        if !visited.insert(id.to_string()) {
            return Ok(());
        }
        active_path.insert(id.to_string());
        match w.lineage.independence_kind {
            WitnessIndependenceKind::IndependentPrimary => {
                roots.insert(id.to_string());
            }
            WitnessIndependenceKind::Unknown => {
                *saw_unknown = true;
                if w.lineage.parent_witness_ids.is_empty() {
                    roots.insert(id.to_string());
                } else {
                    for p in &w.lineage.parent_witness_ids {
                        dfs(p, witnesses, visited, active_path, roots, saw_unknown)?;
                    }
                }
            }
            WitnessIndependenceKind::DerivedFromSingleWitness
            | WitnessIndependenceKind::CompositeMultiParent => {
                for p in &w.lineage.parent_witness_ids {
                    dfs(p, witnesses, visited, active_path, roots, saw_unknown)?;
                }
            }
        }
        active_path.remove(id);
        Ok(())
    }

    dfs(
        start_id,
        witnesses,
        &mut visited,
        &mut active_path,
        &mut roots,
        &mut saw_unknown,
    )?;
    Ok((visited, roots, saw_unknown))
}

/// Assess whether two transcription witnesses have independent provenance.
pub fn assess_witness_pair_independence(
    a_id: &str,
    b_id: &str,
    witnesses: &BTreeMap<String, TranscriptionWitness>,
) -> Result<WitnessIndependenceAssessment> {
    let (wa, wb) = if a_id <= b_id {
        (a_id.to_string(), b_id.to_string())
    } else {
        (b_id.to_string(), a_id.to_string())
    };

    if wa == wb {
        return Ok(WitnessIndependenceAssessment {
            witness_a: wa.clone(),
            witness_b: wb,
            relation: PairwiseIndependence::Dependent,
            shared_ancestor_ids: vec![wa],
            explanation: "identical witness".into(),
        });
    }

    let (visited_a, roots_a, unknown_a) = collect_lineage_roots(&wa, witnesses)?;
    let (visited_b, roots_b, unknown_b) = collect_lineage_roots(&wb, witnesses)?;

    let shared_ancestors: Vec<String> = visited_a.intersection(&visited_b).cloned().collect();
    if !shared_ancestors.is_empty() {
        return Ok(WitnessIndependenceAssessment {
            witness_a: wa,
            witness_b: wb,
            relation: PairwiseIndependence::Dependent,
            shared_ancestor_ids: shared_ancestors,
            explanation: "witnesses share derivation lineage or parent witness".into(),
        });
    }

    let shared_roots: Vec<String> = roots_a.intersection(&roots_b).cloned().collect();
    if !shared_roots.is_empty() {
        return Ok(WitnessIndependenceAssessment {
            witness_a: wa,
            witness_b: wb,
            relation: PairwiseIndependence::Dependent,
            shared_ancestor_ids: shared_roots,
            explanation: "witnesses trace to a shared primary root".into(),
        });
    }

    if unknown_a || unknown_b {
        return Ok(WitnessIndependenceAssessment {
            witness_a: wa,
            witness_b: wb,
            relation: PairwiseIndependence::Unknown,
            shared_ancestor_ids: vec![],
            explanation: "at least one witness has unknown lineage; independence not claimed"
                .into(),
        });
    }

    Ok(WitnessIndependenceAssessment {
        witness_a: wa,
        witness_b: wb,
        relation: PairwiseIndependence::Independent,
        shared_ancestor_ids: vec![],
        explanation: "witnesses trace to disjoint IndependentPrimary transcription roots".into(),
    })
}
