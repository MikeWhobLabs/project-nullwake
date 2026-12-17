//! Voynich corpus catalog and full disk/provenance integrity verification.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nullwake_research::{hash_json, CaseId};
use serde::{Deserialize, Serialize};

use crate::error::{Result, VoynichError};
use crate::folio::{FolioId, FolioMetadata};
use crate::ivtff::parse_ivtff_20;
use crate::normalize::{normalize_witness_bytes, NormalizationProfile, NormalizedWitnessDocument};
use crate::source::SourceArtifact;
use crate::witness::{
    assess_witness_pair_independence, TranscriptionWitness, WitnessIndependenceAssessment,
};

pub const CORPUS_CATALOG_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoynichCorpusCatalog {
    pub schema_version: String,
    pub case_id: CaseId,
    pub corpus_id: String,
    pub title: String,
    #[serde(default)]
    pub folios: BTreeMap<FolioId, FolioMetadata>,
    #[serde(default)]
    pub sources: BTreeMap<String, SourceArtifact>,
    #[serde(default)]
    pub witnesses: BTreeMap<String, TranscriptionWitness>,
    #[serde(default)]
    pub normalization_profiles: BTreeMap<String, NormalizationProfile>,
    pub trust_limitation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog_digest: Option<String>,
}

impl VoynichCorpusCatalog {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != CORPUS_CATALOG_SCHEMA_VERSION {
            return Err(VoynichError::Validation(format!(
                "unsupported corpus catalog schema_version '{}'; expected '{}'",
                self.schema_version, CORPUS_CATALOG_SCHEMA_VERSION
            )));
        }
        if self.case_id.as_str() != "CASE-002-VOYNICH" {
            return Err(VoynichError::Validation(format!(
                "Voynich corpus catalog must use case_id 'CASE-002-VOYNICH', got '{}'",
                self.case_id
            )));
        }
        if self.corpus_id.trim().is_empty()
            || self.title.trim().is_empty()
            || self.trust_limitation.trim().is_empty()
        {
            return Err(VoynichError::Validation(
                "corpus_id, title, and trust_limitation are required".into(),
            ));
        }
        if self.folios.is_empty() || self.sources.is_empty() || self.witnesses.is_empty() {
            return Err(VoynichError::Validation(
                "corpus catalog requires at least one folio, source, and witness".into(),
            ));
        }
        for (k, f) in &self.folios {
            if k != &f.folio_id {
                return Err(VoynichError::Validation(format!(
                    "folio map key '{}' != folio_id '{}'",
                    k, f.folio_id
                )));
            }
            f.validate()?;
        }

        let mut seen_local_paths = BTreeSet::new();
        for (k, s) in &self.sources {
            if k != &s.source_id {
                return Err(VoynichError::Validation(format!(
                    "source map key '{}' != source_id '{}'",
                    k, s.source_id
                )));
            }
            s.validate()?;
            if let Some(rel) = &s.local_relative_path {
                if !seen_local_paths.insert(rel.clone()) {
                    return Err(VoynichError::Validation(format!(
                        "duplicate local_relative_path '{rel}' across sources"
                    )));
                }
            }
        }

        for (k, w) in &self.witnesses {
            if k != &w.witness_id {
                return Err(VoynichError::Validation(format!(
                    "witness map key '{}' != witness_id '{}'",
                    k, w.witness_id
                )));
            }
            w.validate()?;
            if !self.sources.contains_key(&w.source_id) {
                return Err(VoynichError::Validation(format!(
                    "witness '{}' references unknown source '{}'",
                    w.witness_id, w.source_id
                )));
            }
            for f in &w.covered_folios {
                if !self.folios.contains_key(f) {
                    return Err(VoynichError::Validation(format!(
                        "witness '{}' references unregistered folio '{}'",
                        w.witness_id, f
                    )));
                }
            }
            for p in &w.lineage.parent_witness_ids {
                if !self.witnesses.contains_key(p) {
                    return Err(VoynichError::Provenance(format!(
                        "witness '{}' lineage references unknown parent '{}'",
                        w.witness_id, p
                    )));
                }
            }
        }

        for (k, p) in &self.normalization_profiles {
            if k != &p.profile_id {
                return Err(VoynichError::Normalization(format!(
                    "profile map key '{}' != profile_id '{}'",
                    k, p.profile_id
                )));
            }
            p.validate()?;
        }

        if let Some(embedded) = &self.catalog_digest {
            let computed = self.compute_digest()?;
            if embedded != &computed {
                return Err(VoynichError::IntegrityMismatch(format!(
                    "corpus catalog digest mismatch: embedded={}, computed={}",
                    embedded, computed
                )));
            }
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.catalog_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.catalog_digest = None;
        self.validate()?;
        self.catalog_digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn verify_embedded_digest(&self) -> Result<String> {
        let embedded = self
            .catalog_digest
            .as_ref()
            .ok_or_else(|| VoynichError::Validation("corpus catalog_digest is unset".into()))?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(VoynichError::IntegrityMismatch(format!(
                "corpus catalog digest mismatch: embedded={}, computed={}",
                embedded, computed
            )));
        }
        Ok(computed)
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let cat: Self = serde_json::from_slice(&bytes)?;
        cat.validate()?;
        Ok(cat)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        self.validate()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(self)?;
        std::fs::write(path, bytes)?;
        Ok(())
    }

    /// Normalize a single witness by ID using a registered profile ID without mutating raw bytes.
    pub fn normalize_witness(
        &self,
        case_root: &Path,
        witness_id: &str,
        profile_id: &str,
    ) -> Result<NormalizedWitnessDocument> {
        self.validate()?;
        let witness = self
            .witnesses
            .get(witness_id)
            .ok_or_else(|| VoynichError::Validation(format!("unknown witness '{witness_id}'")))?;
        let source = self.sources.get(&witness.source_id).ok_or_else(|| {
            VoynichError::Validation(format!("unknown source '{}'", witness.source_id))
        })?;
        let profile = self.normalization_profiles.get(profile_id).ok_or_else(|| {
            VoynichError::Normalization(format!("unknown normalization profile '{profile_id}'"))
        })?;
        let rel = source.local_relative_path.as_ref().ok_or_else(|| {
            VoynichError::Validation(format!(
                "source '{}' has no local_relative_path to normalize",
                source.source_id
            ))
        })?;
        let raw_bytes = std::fs::read(case_root.join(rel))?;
        normalize_witness_bytes(self.case_id.clone(), &raw_bytes, witness, source, profile)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageDifference {
    pub folio_id: FolioId,
    pub witness_line_counts: BTreeMap<String, usize>,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusValidationReport {
    pub ok: bool,
    pub catalog_digest: String,
    pub verified_sources: usize,
    pub verified_witnesses: usize,
    pub verified_profiles: usize,
    pub total_parsed_lines: usize,
    pub coverage_differences: Vec<CoverageDifference>,
    pub pairwise_independence: Vec<WitnessIndependenceAssessment>,
    pub errors: Vec<String>,
}

/// Validate catalog, raw source hashes, IVTFF witness parsing, normalization compatibility,
/// and cross-witness provenance/coverage on disk.
pub fn validate_corpus_on_disk(
    catalog: &VoynichCorpusCatalog,
    case_root: &Path,
) -> Result<CorpusValidationReport> {
    catalog.validate()?;
    let catalog_digest = catalog.compute_digest()?;

    let mut verified_sources = 0usize;
    for source in catalog.sources.values() {
        source.verify_local_file(case_root)?;
        verified_sources += 1;
    }

    let mut per_folio_counts: BTreeMap<FolioId, BTreeMap<String, usize>> = BTreeMap::new();
    let mut total_parsed_lines = 0usize;
    let mut verified_witnesses = 0usize;

    for witness in catalog.witnesses.values() {
        let source = &catalog.sources[&witness.source_id];
        let rel = source.local_relative_path.as_ref().ok_or_else(|| {
            VoynichError::Validation(format!(
                "witness '{}' points to non-local source '{}'",
                witness.witness_id, source.source_id
            ))
        })?;
        let raw_bytes = std::fs::read(case_root.join(rel))?;
        let parsed = parse_ivtff_20(&raw_bytes)?;
        if let Some(expected_code) = &witness.ivtff_header_alphabet_code {
            if &parsed.header.alphabet_code != expected_code {
                return Err(VoynichError::Validation(format!(
                    "witness '{}' header alphabet mismatch: expected '{}', got '{}'",
                    witness.witness_id, expected_code, parsed.header.alphabet_code
                )));
            }
        }
        for folio_id in &witness.covered_folios {
            if !parsed.folios.contains_key(folio_id) {
                return Err(VoynichError::Validation(format!(
                    "witness '{}' declared folio '{}' missing in raw file",
                    witness.witness_id, folio_id
                )));
            }
            let count = parsed
                .lines
                .iter()
                .filter(|l| &l.folio_id == folio_id)
                .count();
            per_folio_counts
                .entry(folio_id.clone())
                .or_default()
                .insert(witness.witness_id.clone(), count);
        }
        total_parsed_lines += parsed.lines.len();

        // Confirm at least one compatible normalization profile runs cleanly without unsupported symbols.
        let matching_profile = catalog
            .normalization_profiles
            .values()
            .find(|p| p.target_alphabets.contains(&witness.alphabet))
            .ok_or_else(|| {
                VoynichError::Normalization(format!(
                    "no registered normalization profile supports witness '{}' ({:?})",
                    witness.witness_id, witness.alphabet
                ))
            })?;
        let _ = normalize_witness_bytes(
            catalog.case_id.clone(),
            &raw_bytes,
            witness,
            source,
            matching_profile,
        )?;
        verified_witnesses += 1;
    }

    let witness_ids: Vec<String> = catalog.witnesses.keys().cloned().collect();
    let mut pairwise_independence = Vec::new();
    for i in 0..witness_ids.len() {
        for j in (i + 1)..witness_ids.len() {
            pairwise_independence.push(assess_witness_pair_independence(
                &witness_ids[i],
                &witness_ids[j],
                &catalog.witnesses,
            )?);
        }
    }

    let mut coverage_differences = Vec::new();
    for (folio_id, counts) in per_folio_counts {
        let distinct: BTreeSet<usize> = counts.values().copied().collect();
        if distinct.len() > 1 {
            coverage_differences.push(CoverageDifference {
                folio_id,
                witness_line_counts: counts,
                note: "Witnesses differ in locus/line segmentation count; preserved without silent alignment.".into(),
            });
        }
    }

    Ok(CorpusValidationReport {
        ok: true,
        catalog_digest,
        verified_sources,
        verified_witnesses,
        verified_profiles: catalog.normalization_profiles.len(),
        total_parsed_lines,
        coverage_differences,
        pairwise_independence,
        errors: vec![],
    })
}
