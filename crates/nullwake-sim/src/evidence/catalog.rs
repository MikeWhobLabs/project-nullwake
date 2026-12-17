//! Append-only evidence catalog with deterministic serialization and digests.
//!
//! Isolated from authoritative simulation physics.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_bytes;

use super::claim::{Claim, ClaimId};
use super::conflict::{detect_conflicts, ConflictReport};
use super::independence::{assess_independence, IndependenceReport};
use super::provenance::{
    has_derivation_cycle, trace_derivation, EntityRef, ProvenanceEdge, ProvenanceRelation,
};
use super::record::{EvidenceId, EvidenceRecord, SourceRef};
use super::source::{SourceId, SourceRecord};
use super::unknown::PresenceKind;
use super::validation::{validate_catalog, ValidationReport};

pub const CATALOG_SCHEMA_VERSION: &str = "1.0.0";

/// Trusted digest over a catalog (integrity, not authenticity).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceCatalogManifest {
    pub schema_version: String,
    pub catalog_digest: String,
    pub source_count: usize,
    pub evidence_count: usize,
    pub claim_count: usize,
    pub edge_count: usize,
    /// Explicit limitation: content digests ≠ authenticated authorship.
    pub integrity_note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_root: Option<String>,
}

impl EvidenceCatalogManifest {
    pub const INTEGRITY_NOTE: &'static str =
        "Content digests establish integrity against a known digest only. \
         They do not establish authenticity, authorship, or evidentiary credibility. \
         No authenticated trust root is configured for M6A synthetic catalogs unless \
         trust_root is explicitly set by an external process.";

    pub fn from_catalog(catalog: &EvidenceCatalog) -> Result<Self> {
        let digest = catalog.compute_digest()?;
        Ok(Self {
            schema_version: CATALOG_SCHEMA_VERSION.to_string(),
            catalog_digest: digest,
            source_count: catalog.sources.len(),
            evidence_count: catalog.evidence.len(),
            claim_count: catalog.claims.len(),
            edge_count: catalog.edges.len(),
            integrity_note: Self::INTEGRITY_NOTE.to_string(),
            trust_root: catalog.trust_root.clone(),
        })
    }
}

/// Versioned evidence catalog (JSON bundle).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvidenceCatalog {
    pub schema_version: String,
    pub catalog_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub sources: BTreeMap<SourceId, SourceRecord>,
    #[serde(default)]
    pub evidence: BTreeMap<EvidenceId, EvidenceRecord>,
    #[serde(default)]
    pub claims: BTreeMap<ClaimId, Claim>,
    #[serde(default)]
    pub edges: Vec<ProvenanceEdge>,
    /// Optional external trust root label (absent ⇒ integrity-only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trust_root: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog_digest: Option<String>,
}

impl EvidenceCatalog {
    pub fn new(catalog_id: impl Into<String>) -> Self {
        Self {
            schema_version: CATALOG_SCHEMA_VERSION.to_string(),
            catalog_id: catalog_id.into(),
            title: None,
            sources: BTreeMap::new(),
            evidence: BTreeMap::new(),
            claims: BTreeMap::new(),
            edges: Vec::new(),
            trust_root: None,
            catalog_digest: None,
        }
    }

    pub fn insert_source(&mut self, source: SourceRecord) -> Result<()> {
        let source = source.with_digest()?;
        if self.sources.contains_key(&source.source_id) {
            return Err(NullwakeError::Validation(format!(
                "duplicate source_id '{}'",
                source.source_id
            )));
        }
        self.sources.insert(source.source_id.clone(), source);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn insert_evidence(&mut self, record: EvidenceRecord) -> Result<()> {
        let record = record.with_digest()?;
        if self.evidence.contains_key(&record.evidence_id) {
            return Err(NullwakeError::Validation(format!(
                "duplicate evidence_id '{}'",
                record.evidence_id
            )));
        }
        if let SourceRef::Source(sid) = &record.source {
            if !self.sources.contains_key(sid) {
                return Err(NullwakeError::Validation(format!(
                    "evidence '{}': dangling source reference '{}'",
                    record.evidence_id, sid
                )));
            }
        }
        if let Some(prev) = &record.corrects {
            if !self.evidence.contains_key(prev) {
                return Err(NullwakeError::Validation(format!(
                    "evidence '{}': corrects unknown evidence '{}'",
                    record.evidence_id, prev
                )));
            }
            self.edges.push(
                ProvenanceEdge::new(
                    EntityRef::evidence(record.evidence_id.clone()),
                    EntityRef::evidence(prev.clone()),
                    ProvenanceRelation::Corrects,
                )
                .with_notes(
                    record
                        .correction_reason
                        .clone()
                        .unwrap_or_else(|| "correction".into()),
                ),
            );
        }
        self.evidence.insert(record.evidence_id.clone(), record);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn insert_claim(&mut self, claim: Claim) -> Result<()> {
        let claim = claim.with_digest()?;
        if self.claims.contains_key(&claim.claim_id) {
            return Err(NullwakeError::Validation(format!(
                "duplicate claim_id '{}'",
                claim.claim_id
            )));
        }
        for eid in claim
            .supporting_evidence
            .iter()
            .chain(claim.disputing_evidence.iter())
        {
            if !self.evidence.contains_key(eid) {
                return Err(NullwakeError::Validation(format!(
                    "claim '{}': dangling evidence reference '{}'",
                    claim.claim_id, eid
                )));
            }
        }
        if let Some(prev) = &claim.supersedes {
            if !self.claims.contains_key(prev) {
                return Err(NullwakeError::Validation(format!(
                    "claim '{}': supersedes unknown claim '{}'",
                    claim.claim_id, prev
                )));
            }
        }
        // Auto-link support/dispute edges for provenance completeness
        for eid in &claim.supporting_evidence {
            self.edges.push(ProvenanceEdge::new(
                EntityRef::claim(claim.claim_id.clone()),
                EntityRef::evidence(eid.clone()),
                ProvenanceRelation::Supports,
            ));
        }
        for eid in &claim.disputing_evidence {
            self.edges.push(ProvenanceEdge::new(
                EntityRef::claim(claim.claim_id.clone()),
                EntityRef::evidence(eid.clone()),
                ProvenanceRelation::Disputes,
            ));
        }
        self.claims.insert(claim.claim_id.clone(), claim);
        self.catalog_digest = None;
        Ok(())
    }

    pub fn insert_edge(&mut self, edge: ProvenanceEdge) -> Result<()> {
        edge.validate_endpoints_distinct()?;
        self.require_entity(&edge.from)?;
        self.require_entity(&edge.to)?;
        self.edges.push(edge);
        if has_derivation_cycle(&self.edges) {
            self.edges.pop();
            return Err(NullwakeError::Validation(
                "provenance edge would create a derivation cycle".into(),
            ));
        }
        self.catalog_digest = None;
        Ok(())
    }

    fn require_entity(&self, r: &EntityRef) -> Result<()> {
        let ok = match r {
            EntityRef::Source { id } => self.sources.contains_key(id),
            EntityRef::Evidence { id } => self.evidence.contains_key(id),
            EntityRef::Claim { id } => self.claims.contains_key(id),
        };
        if !ok {
            return Err(NullwakeError::Validation(format!(
                "dangling provenance endpoint {:?}",
                r
            )));
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<ValidationReport> {
        validate_catalog(self)
    }

    pub fn list_sources(&self) -> Vec<&SourceRecord> {
        self.sources.values().collect()
    }

    pub fn list_evidence(&self) -> Vec<&EvidenceRecord> {
        self.evidence.values().collect()
    }

    pub fn get_claim(&self, id: &str) -> Option<&Claim> {
        self.claims.get(id)
    }

    pub fn find_claims(&self, subject: Option<&str>, claim_type: Option<&str>) -> Vec<&Claim> {
        self.claims
            .values()
            .filter(|c| subject.map(|s| c.subject == s).unwrap_or(true))
            .filter(|c| {
                claim_type
                    .map(|t| {
                        format!("{:?}", c.claim_type)
                            .to_lowercase()
                            .contains(&t.to_lowercase())
                            || match &c.claim_type {
                                super::claim::ClaimType::Other(s) => s == t,
                                _ => {
                                    let snake = serde_json::to_value(&c.claim_type)
                                        .ok()
                                        .and_then(|v| v.as_str().map(|s| s.to_string()));
                                    snake.as_deref() == Some(t)
                                }
                            }
                    })
                    .unwrap_or(true)
            })
            .collect()
    }

    pub fn trace_provenance(&self, start: &EntityRef) -> Vec<(ProvenanceRelation, EntityRef)> {
        trace_derivation(&self.edges, start)
    }

    pub fn report_conflicts(&self) -> Vec<ConflictReport> {
        let claims: Vec<Claim> = self.claims.values().cloned().collect();
        detect_conflicts(&claims, false)
    }

    pub fn report_unknown_fields(&self) -> Vec<(String, String, PresenceKind)> {
        let mut out = Vec::new();
        for (id, e) in &self.evidence {
            for f in &e.unknown_fields {
                out.push((format!("evidence:{id}"), f.clone(), PresenceKind::Unknown));
            }
            out.push((
                format!("evidence:{id}"),
                "event_time".into(),
                e.event_time.presence_kind(),
            ));
            out.push((
                format!("evidence:{id}"),
                "observation_time".into(),
                e.observation_time.presence_kind(),
            ));
            out.push((
                format!("evidence:{id}"),
                "recording_time".into(),
                e.recording_time.presence_kind(),
            ));
            out.push((
                format!("evidence:{id}"),
                "location".into(),
                e.location.presence_kind(),
            ));
        }
        out.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
        out
    }

    pub fn assess_pair_independence(
        &self,
        evidence_a: &str,
        evidence_b: &str,
    ) -> Result<IndependenceReport> {
        let ea = self
            .evidence
            .get(evidence_a)
            .ok_or_else(|| NullwakeError::Validation(format!("unknown evidence '{evidence_a}'")))?;
        let eb = self
            .evidence
            .get(evidence_b)
            .ok_or_else(|| NullwakeError::Validation(format!("unknown evidence '{evidence_b}'")))?;
        let sa = match &ea.source {
            SourceRef::Source(id) => Some(id),
            SourceRef::SourceUnknown { .. } => None,
        };
        let sb = match &eb.source {
            SourceRef::Source(id) => Some(id),
            SourceRef::SourceUnknown { .. } => None,
        };
        Ok(assess_independence(
            &ea.evidence_id,
            sa,
            &eb.evidence_id,
            sb,
            &self.sources,
            &self.edges,
        ))
    }

    /// Canonical JSON bytes: edges sorted; maps already BTreeMap-ordered.
    pub fn canonical_bytes(&self) -> Result<Vec<u8>> {
        let mut canon = self.clone();
        canon.catalog_digest = None;
        canon.edges.sort_by(|a, b| {
            (&a.from, &a.to, a.relation, &a.notes).cmp(&(&b.from, &b.to, b.relation, &b.notes))
        });
        Ok(serde_json::to_vec(&canon)?)
    }

    pub fn compute_digest(&self) -> Result<String> {
        Ok(hash_bytes(&self.canonical_bytes()?))
    }

    pub fn with_digest(mut self) -> Result<Self> {
        let report = self.validate()?;
        if !report.is_ok() {
            return Err(NullwakeError::Validation(format!(
                "catalog validation failed: {} issues",
                report.issues.len()
            )));
        }
        self.catalog_digest = Some(self.compute_digest()?);
        Ok(self)
    }

    pub fn verify_manifest(&self, trusted: &EvidenceCatalogManifest) -> Result<()> {
        let current = EvidenceCatalogManifest::from_catalog(self)?;
        if current.catalog_digest != trusted.catalog_digest {
            return Err(NullwakeError::Validation(format!(
                "catalog digest mismatch: {} != trusted {}",
                current.catalog_digest, trusted.catalog_digest
            )));
        }
        if current.source_count != trusted.source_count
            || current.evidence_count != trusted.evidence_count
            || current.claim_count != trusted.claim_count
            || current.edge_count != trusted.edge_count
        {
            return Err(NullwakeError::Validation(
                "catalog manifest counts mismatch trusted".into(),
            ));
        }
        Ok(())
    }

    pub fn to_json_pretty(&self) -> Result<String> {
        let mut canon = self.clone();
        canon.edges.sort_by(|a, b| {
            (&a.from, &a.to, a.relation, &a.notes).cmp(&(&b.from, &b.to, b.relation, &b.notes))
        });
        Ok(serde_json::to_string_pretty(&canon)?)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        std::fs::write(path, self.to_json_pretty()?)?;
        Ok(())
    }

    pub fn read_json(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)?;
        let cat: Self = serde_json::from_str(&text)?;
        Ok(cat)
    }

    /// Human-readable case report (deterministic).
    pub fn evidence_report(&self) -> Result<String> {
        let mut lines = Vec::new();
        lines.push(format!("# Evidence report: {}", self.catalog_id));
        if let Some(t) = &self.title {
            lines.push(format!("title: {t}"));
        }
        lines.push(format!("schema_version: {}", self.schema_version));
        let digest = self.compute_digest()?;
        lines.push(format!("catalog_digest: {digest}"));
        lines.push(format!(
            "counts: sources={} evidence={} claims={} edges={}",
            self.sources.len(),
            self.evidence.len(),
            self.claims.len(),
            self.edges.len()
        ));
        lines.push(EvidenceCatalogManifest::INTEGRITY_NOTE.to_string());
        lines.push("## Sources".into());
        for s in self.list_sources() {
            lines.push(format!(
                "- {} [{}] {}",
                s.source_id,
                serde_json::to_value(s.category)
                    .ok()
                    .and_then(|v| v.as_str().map(|x| x.to_string()))
                    .unwrap_or_default(),
                s.title
            ));
        }
        lines.push("## Evidence".into());
        for e in self.list_evidence() {
            lines.push(format!(
                "- {} type={:?} epistemic={:?}",
                e.evidence_id, e.record_type, e.epistemic_class
            ));
        }
        lines.push("## Claims".into());
        for c in self.claims.values() {
            lines.push(format!(
                "- {} subject={} status={:?} epistemic={:?}",
                c.claim_id, c.subject, c.status, c.provenance.epistemic_class
            ));
        }
        lines.push("## Conflicts".into());
        let conflicts = self.report_conflicts();
        if conflicts.is_empty() {
            lines.push("- (none)".into());
        } else {
            for c in &conflicts {
                lines.push(format!(
                    "- {} vs {}: {:?} — {}",
                    c.claim_a, c.claim_b, c.classification, c.explanation
                ));
            }
        }
        lines.push("## Unresolved / unknown fields (non-known)".into());
        for (entity, field, kind) in self.report_unknown_fields() {
            if kind != PresenceKind::Known {
                lines.push(format!("- {entity}.{field}: {kind:?}"));
            }
        }
        Ok(lines.join("\n"))
    }
}

/// Verify catalog against trusted manifest; used by CLI and gates.
pub fn verify_catalog_manifest(
    catalog: &EvidenceCatalog,
    trusted: &EvidenceCatalogManifest,
) -> Result<()> {
    catalog.verify_manifest(trusted)
}
