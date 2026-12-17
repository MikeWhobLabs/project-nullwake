//! Provenance-based independence checks.
//!
//! Default when lineage is insufficient: `unknown`, never `independent`.
//! Differing source IDs alone do not establish independence.
//! No probabilistic corroboration scoring.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use super::provenance::{EntityRef, ProvenanceEdge, ProvenanceRelation};
use super::record::EvidenceId;
use super::source::{SourceId, SourceRecord};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndependenceKind {
    Independent,
    Dependent,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndependenceReport {
    pub evidence_a: EvidenceId,
    pub evidence_b: EvidenceId,
    pub kind: IndependenceKind,
    pub explanation: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared_origins: Vec<String>,
}

/// Assess independence of two evidence records given sources and provenance edges.
pub fn assess_independence(
    evidence_a: &EvidenceId,
    source_a: Option<&SourceId>,
    evidence_b: &EvidenceId,
    source_b: Option<&SourceId>,
    sources: &BTreeMap<SourceId, SourceRecord>,
    edges: &[ProvenanceEdge],
) -> IndependenceReport {
    let (ea, eb) = if evidence_a <= evidence_b {
        (evidence_a.clone(), evidence_b.clone())
    } else {
        (evidence_b.clone(), evidence_a.clone())
    };

    if ea == eb {
        return IndependenceReport {
            evidence_a: ea,
            evidence_b: eb,
            kind: IndependenceKind::Dependent,
            explanation: "same evidence record".into(),
            shared_origins: Vec::new(),
        };
    }

    let origins_a = collect_origins(evidence_a, source_a, sources, edges);
    let origins_b = collect_origins(evidence_b, source_b, sources, edges);

    if origins_a.is_empty() || origins_b.is_empty() {
        return IndependenceReport {
            evidence_a: ea,
            evidence_b: eb,
            kind: IndependenceKind::Unknown,
            explanation: "insufficient lineage to determine independence".into(),
            shared_origins: Vec::new(),
        };
    }

    let shared: Vec<String> = origins_a.intersection(&origins_b).cloned().collect();
    if !shared.is_empty() {
        return IndependenceReport {
            evidence_a: ea,
            evidence_b: eb,
            kind: IndependenceKind::Dependent,
            explanation: "records share one or more origin sources via provenance".into(),
            shared_origins: shared,
        };
    }

    // Direct quotes/summarizes between the two evidence records
    let a_ref = EntityRef::evidence(evidence_a.clone());
    let b_ref = EntityRef::evidence(evidence_b.clone());
    for e in edges {
        let dep = matches!(
            e.relation,
            ProvenanceRelation::Quotes
                | ProvenanceRelation::Summarizes
                | ProvenanceRelation::Transcribes
                | ProvenanceRelation::DerivedFrom
                | ProvenanceRelation::DependsOn
                | ProvenanceRelation::DigitizedFrom
                | ProvenanceRelation::Reproduces
                | ProvenanceRelation::Translates
        );
        if dep && ((e.from == a_ref && e.to == b_ref) || (e.from == b_ref && e.to == a_ref)) {
            return IndependenceReport {
                evidence_a: ea,
                evidence_b: eb,
                kind: IndependenceKind::Dependent,
                explanation: format!("direct {:?} provenance link between records", e.relation),
                shared_origins: Vec::new(),
            };
        }
    }

    // Distinct source IDs without shared lineage → still unknown unless both are root
    // and have no parents and no connecting edges. Conservative: unknown unless we can
    // affirm independence via explicit annotation (not implemented) or clearly disjoint roots.
    // Spec: "Do not infer independence simply because source IDs differ."
    // "The default when lineage is insufficient must be unknown."
    //
    // We only return Independent when both have fully known root sets, no parents beyond
    // themselves, and no shared origins — AND neither source has parent_sources empty with
    // category secondary_summary (those always need lineage).
    let sa = source_a.and_then(|id| sources.get(id));
    let sb = source_b.and_then(|id| sources.get(id));
    match (sa, sb) {
        (Some(a), Some(b))
            if a.parent_sources.is_empty()
                && b.parent_sources.is_empty()
                && !is_derivative_category(a.category)
                && !is_derivative_category(b.category)
                && a.source_id != b.source_id =>
        {
            IndependenceReport {
                evidence_a: ea,
                evidence_b: eb,
                kind: IndependenceKind::Independent,
                explanation:
                    "distinct root sources with empty parent lists and non-derivative categories"
                        .into(),
                shared_origins: Vec::new(),
            }
        }
        _ => IndependenceReport {
            evidence_a: ea,
            evidence_b: eb,
            kind: IndependenceKind::Unknown,
            explanation:
                "lineage insufficient or derivative categories present — independence unknown"
                    .into(),
            shared_origins: Vec::new(),
        },
    }
}

fn is_derivative_category(c: super::source::SourceCategory) -> bool {
    matches!(
        c,
        super::source::SourceCategory::SecondarySummary
            | super::source::SourceCategory::DerivedAnalysis
            | super::source::SourceCategory::LaterRecollection
    )
}

fn collect_origins(
    evidence_id: &EvidenceId,
    source_id: Option<&SourceId>,
    sources: &BTreeMap<SourceId, SourceRecord>,
    edges: &[ProvenanceEdge],
) -> BTreeSet<String> {
    let mut origins = BTreeSet::new();
    let mut stack: Vec<EntityRef> = Vec::new();
    if let Some(sid) = source_id {
        stack.push(EntityRef::source(sid.clone()));
        origins.insert(sid.clone());
    }
    stack.push(EntityRef::evidence(evidence_id.clone()));

    let mut seen = BTreeSet::new();
    while let Some(cur) = stack.pop() {
        if !seen.insert(cur.clone()) {
            continue;
        }
        for e in edges {
            if e.from == cur && e.relation.is_derivation() {
                if let EntityRef::Source { id } = &e.to {
                    origins.insert(id.clone());
                }
                stack.push(e.to.clone());
            }
        }
        if let EntityRef::Source { id } = &cur {
            if let Some(src) = sources.get(id) {
                for p in &src.parent_sources {
                    origins.insert(p.clone());
                    stack.push(EntityRef::source(p.clone()));
                }
            }
        }
    }
    origins
}
