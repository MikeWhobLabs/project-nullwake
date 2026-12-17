//! Historical ingestion catalog — frozen artifacts + transformations + pending reviews.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::evidence::provenance::ProvenanceRelation;
use crate::hashutil::hash_json;

use super::acquisition::{AcquisitionFailure, AcquisitionRecord};
use super::artifact::SourceArtifact;
use super::extraction::CandidateClaim;
use super::locator::SourceLocator;
use super::review::{ReviewEvent, ReviewState};
use super::transcription::Transcription;
use super::translation::Translation;

pub const INGEST_CATALOG_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum IngestEntityRef {
    Artifact { id: String },
    Acquisition { id: String },
    Locator { id: String },
    Transcription { id: String },
    Translation { id: String },
    CandidateClaim { id: String },
    Source { id: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IngestProvenanceEdge {
    pub from: IngestEntityRef,
    pub to: IngestEntityRef,
    pub relation: ProvenanceRelation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestCatalogManifest {
    pub schema_version: String,
    pub catalog_digest: String,
    pub artifact_count: usize,
    pub acquisition_count: usize,
    pub candidate_claim_count: usize,
    pub integrity_note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_root: Option<String>,
}

impl IngestCatalogManifest {
    pub const INTEGRITY_NOTE: &'static str =
        "Digests establish catalog/artifact integrity against a retained reference only. \
         They do not prove historical authenticity, reviewer identity, or source credibility.";

    pub fn from_catalog(cat: &IngestCatalog) -> Result<Self> {
        Ok(Self {
            schema_version: INGEST_CATALOG_SCHEMA_VERSION.into(),
            catalog_digest: cat.compute_digest()?,
            artifact_count: cat.artifacts.len(),
            acquisition_count: cat.acquisitions.len(),
            candidate_claim_count: cat.candidate_claims.len(),
            integrity_note: Self::INTEGRITY_NOTE.into(),
            trust_root: cat.trust_root.clone(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IngestCatalog {
    pub schema_version: String,
    pub catalog_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub artifacts: BTreeMap<String, SourceArtifact>,
    #[serde(default)]
    pub acquisitions: BTreeMap<String, AcquisitionRecord>,
    #[serde(default)]
    pub acquisition_failures: Vec<AcquisitionFailure>,
    #[serde(default)]
    pub locators: BTreeMap<String, SourceLocator>,
    #[serde(default)]
    pub transcriptions: BTreeMap<String, Transcription>,
    #[serde(default)]
    pub translations: BTreeMap<String, Translation>,
    #[serde(default)]
    pub candidate_claims: BTreeMap<String, CandidateClaim>,
    #[serde(default)]
    pub review_events: Vec<ReviewEvent>,
    #[serde(default)]
    pub edges: Vec<IngestProvenanceEdge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_store_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog_digest: Option<String>,
}

impl IngestCatalog {
    pub fn new(catalog_id: impl Into<String>) -> Self {
        Self {
            schema_version: INGEST_CATALOG_SCHEMA_VERSION.into(),
            catalog_id: catalog_id.into(),
            title: None,
            artifacts: BTreeMap::new(),
            acquisitions: BTreeMap::new(),
            acquisition_failures: Vec::new(),
            locators: BTreeMap::new(),
            transcriptions: BTreeMap::new(),
            translations: BTreeMap::new(),
            candidate_claims: BTreeMap::new(),
            review_events: Vec::new(),
            edges: Vec::new(),
            artifact_store_root: None,
            trust_root: None,
            catalog_digest: None,
        }
    }

    pub fn insert_artifact(&mut self, a: SourceArtifact) -> Result<()> {
        a.validate()?;
        if self.artifacts.contains_key(&a.artifact_id) {
            // Identical content OK — verify digest match
            let existing = &self.artifacts[&a.artifact_id];
            if existing.sha256 != a.sha256 {
                return Err(NullwakeError::Validation(
                    "artifact_id collision with different digest".into(),
                ));
            }
            return Ok(());
        }
        self.artifacts.insert(a.artifact_id.clone(), a);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn insert_acquisition(&mut self, rec: AcquisitionRecord) -> Result<()> {
        let rec = rec.with_digest()?;
        if !self.artifacts.contains_key(&rec.artifact_id) {
            return Err(NullwakeError::Validation(format!(
                "acquisition {} references missing artifact {}",
                rec.acquisition_id, rec.artifact_id
            )));
        }
        if self.acquisitions.contains_key(&rec.acquisition_id) {
            return Err(NullwakeError::Validation(format!(
                "duplicate acquisition_id '{}'",
                rec.acquisition_id
            )));
        }
        self.acquisitions.insert(rec.acquisition_id.clone(), rec);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn insert_locator(&mut self, loc: SourceLocator) -> Result<()> {
        let loc = loc.with_digest()?;
        if !self.artifacts.contains_key(&loc.artifact_id) {
            return Err(NullwakeError::Validation(format!(
                "locator {} references missing artifact {}",
                loc.locator_id, loc.artifact_id
            )));
        }
        self.locators.insert(loc.locator_id.clone(), loc);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn insert_transcription(&mut self, t: Transcription) -> Result<()> {
        let t = t.with_digest()?;
        if !self.artifacts.contains_key(&t.artifact_id) {
            return Err(NullwakeError::Validation(format!(
                "transcription references missing artifact {}",
                t.artifact_id
            )));
        }
        if !self.locators.contains_key(&t.locator_id) {
            return Err(NullwakeError::Validation(format!(
                "transcription references missing locator {}",
                t.locator_id
            )));
        }
        self.transcriptions.insert(t.transcription_id.clone(), t);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn insert_translation(&mut self, t: Translation) -> Result<()> {
        let t = t.with_digest()?;
        if !self.transcriptions.contains_key(&t.source_transcription_id) {
            return Err(NullwakeError::Validation(format!(
                "translation references missing transcription {}",
                t.source_transcription_id
            )));
        }
        self.translations.insert(t.translation_id.clone(), t);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn insert_candidate_claim(&mut self, c: CandidateClaim) -> Result<()> {
        let c = c.with_digest()?;
        if !self.artifacts.contains_key(&c.artifact_id)
            || !self.locators.contains_key(&c.locator_id)
        {
            return Err(NullwakeError::Validation(
                "candidate claim requires existing artifact and locator".into(),
            ));
        }
        self.candidate_claims.insert(c.claim_id.clone(), c);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn insert_edge(&mut self, edge: IngestProvenanceEdge) -> Result<()> {
        self.edges.push(edge);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn push_review_event(&mut self, ev: ReviewEvent) -> Result<()> {
        let ev = ev.with_digest()?;
        if self.review_events.iter().any(|e| e.event_id == ev.event_id) {
            return Err(NullwakeError::Validation(format!(
                "duplicate review event_id '{}'",
                ev.event_id
            )));
        }
        self.review_events.push(ev);
        self.catalog_digest = None;
        Ok(())
    }

    /// Append a candidate-claim review event and update the stored claim status.
    ///
    /// Stored `review_status` is the authoritative projection; `review_events` are the
    /// attestation authority. Both must move together. Idempotent when the same
    /// `event_id` is replayed with identical event content.
    pub fn apply_candidate_claim_review(&mut self, ev: ReviewEvent) -> Result<ReviewEvent> {
        let ev = ev.with_digest()?;
        if ev.subject_kind != "candidate_claim" {
            return Err(NullwakeError::Validation(format!(
                "apply_candidate_claim_review requires subject_kind=candidate_claim, got '{}'",
                ev.subject_kind
            )));
        }
        if let Some(existing) = self
            .review_events
            .iter()
            .find(|e| e.event_id == ev.event_id)
        {
            if existing == &ev {
                return Ok(existing.clone());
            }
            return Err(NullwakeError::Validation(format!(
                "review event_id '{}' already exists with different content",
                ev.event_id
            )));
        }
        let claim = self.candidate_claims.get(&ev.subject_id).ok_or_else(|| {
            NullwakeError::Validation(format!(
                "review event {} targets unknown candidate claim {}",
                ev.event_id, ev.subject_id
            ))
        })?;
        if claim.review_status != ev.from_state {
            return Err(NullwakeError::Validation(format!(
                "review event {} from_state {:?} does not match claim {} status {:?}",
                ev.event_id, ev.from_state, ev.subject_id, claim.review_status
            )));
        }
        if matches!(
            ev.to_state,
            ReviewState::Reviewed | ReviewState::ReviewedWithLimitations | ReviewState::Rejected
        ) && !ev.human_reviewer
        {
            return Err(NullwakeError::Validation(
                "candidate-claim terminal review requires human_reviewer=true".into(),
            ));
        }
        // Preserve extraction_method; only status changes.
        let mut updated = claim.clone();
        updated.review_status = ev.to_state;
        updated.digest = None;
        let updated = updated.with_digest()?;
        self.candidate_claims
            .insert(updated.claim_id.clone(), updated);
        self.review_events.push(ev.clone());
        self.catalog_digest = None;
        Ok(ev)
    }

    /// Recover stored claim statuses from review events when an event was appended
    /// but the projection update did not land (partial failure recovery).
    ///
    /// Does not invent events. Returns reconciled claim ids.
    pub fn reconcile_candidate_claim_review_projections(&mut self) -> Result<Vec<String>> {
        let mut projected: BTreeMap<String, ReviewState> = BTreeMap::new();
        let mut prior: BTreeMap<String, ReviewState> = BTreeMap::new();
        for ev in &self.review_events {
            if ev.subject_kind != "candidate_claim" {
                continue;
            }
            if let Some(prev) = prior.get(&ev.subject_id) {
                if *prev != ev.from_state {
                    return Err(NullwakeError::Validation(format!(
                        "conflicting review history for {}: event {} from_state {:?} ≠ prior to_state {:?}",
                        ev.subject_id, ev.event_id, ev.from_state, prev
                    )));
                }
            }
            prior.insert(ev.subject_id.clone(), ev.to_state);
            projected.insert(ev.subject_id.clone(), ev.to_state);
        }
        let mut reconciled = Vec::new();
        for (subject_id, state) in projected {
            let Some(claim) = self.candidate_claims.get(&subject_id).cloned() else {
                return Err(NullwakeError::Validation(format!(
                    "review events reference missing candidate claim {subject_id}"
                )));
            };
            if claim.review_status != state {
                let mut updated = claim;
                updated.review_status = state;
                updated.digest = None;
                let updated = updated.with_digest()?;
                self.candidate_claims
                    .insert(updated.claim_id.clone(), updated);
                reconciled.push(subject_id);
                self.catalog_digest = None;
            }
        }
        Ok(reconciled)
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut c = self.clone();
        c.catalog_digest = None;
        hash_json(&c)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.catalog_digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn verify_manifest(&self, manifest: &IngestCatalogManifest) -> Result<bool> {
        Ok(self.compute_digest()? == manifest.catalog_digest
            && self.artifacts.len() == manifest.artifact_count
            && self.acquisitions.len() == manifest.acquisition_count
            && self.candidate_claims.len() == manifest.candidate_claim_count)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }

    /// Deterministic offline rebuild: re-serialize and re-digest without network.
    pub fn offline_rebuild_digest(&self) -> Result<String> {
        self.compute_digest()
    }
}
