//! Directed provenance graph for sources, evidence, claims, and interpretations.
//!
//! Relationship semantics:
//! - `derived_from` — output computed/derived from input (creates derivation DAG edge)
//! - `quotes` — verbatim or near-verbatim quotation
//! - `transcribes` — transcription of another record
//! - `summarizes` — secondary summary of earlier material
//! - `supports` — evidentiary support for a claim (not a derivation)
//! - `disputes` — evidentiary dispute of a claim
//! - `corrects` — revision that corrects a prior record (original retained)
//! - `supersedes` — later record replaces prior for forward use (original retained)
//! - `depends_on` — soft dependency without asserting derivation of content
//! - `digitized_from` — digital scan/reproduction of a claimed physical original (M6E)
//! - `reproduces` — archive/web reproduction of another digital artifact (M6E)
//! - `translates` — translation of an original-language span (M6E)
//! - `references` — soft citation without asserting content derivation (M6E)
//!
//! Derivation relations (`derived_from`, `quotes`, `transcribes`, `summarizes`,
//! `corrects`, `supersedes`, `depends_on`, `digitized_from`, `reproduces`, `translates`)
//! must form a DAG.
//! Support/dispute edges are non-derivation and do not create causal dependencies.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};

use super::claim::ClaimId;
use super::record::EvidenceId;
use super::source::SourceId;

pub const PROVENANCE_SCHEMA_VERSION: &str = "1.0.0";

/// Endpoint identity in the provenance graph.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum EntityRef {
    Source { id: SourceId },
    Evidence { id: EvidenceId },
    Claim { id: ClaimId },
}

impl EntityRef {
    pub fn source(id: impl Into<String>) -> Self {
        Self::Source { id: id.into() }
    }
    pub fn evidence(id: impl Into<String>) -> Self {
        Self::Evidence { id: id.into() }
    }
    pub fn claim(id: impl Into<String>) -> Self {
        Self::Claim { id: id.into() }
    }

    pub fn id_str(&self) -> &str {
        match self {
            Self::Source { id } | Self::Evidence { id } | Self::Claim { id } => id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProvenanceRelation {
    DerivedFrom,
    Quotes,
    Transcribes,
    Summarizes,
    Supports,
    Disputes,
    Corrects,
    Supersedes,
    DependsOn,
    DigitizedFrom,
    Reproduces,
    Translates,
    References,
}

impl ProvenanceRelation {
    /// Relations that participate in the derivation DAG (cycle checks).
    pub fn is_derivation(self) -> bool {
        matches!(
            self,
            Self::DerivedFrom
                | Self::Quotes
                | Self::Transcribes
                | Self::Summarizes
                | Self::Corrects
                | Self::Supersedes
                | Self::DependsOn
                | Self::DigitizedFrom
                | Self::Reproduces
                | Self::Translates
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvenanceEdge {
    pub schema_version: String,
    pub from: EntityRef,
    pub to: EntityRef,
    pub relation: ProvenanceRelation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

impl ProvenanceEdge {
    pub fn new(from: EntityRef, to: EntityRef, relation: ProvenanceRelation) -> Self {
        Self {
            schema_version: PROVENANCE_SCHEMA_VERSION.to_string(),
            from,
            to,
            relation,
            notes: None,
        }
    }

    pub fn with_notes(mut self, notes: impl Into<String>) -> Self {
        self.notes = Some(notes.into());
        self
    }

    pub fn validate_endpoints_distinct(&self) -> Result<()> {
        if self.from == self.to {
            return Err(NullwakeError::Validation(
                "provenance edge must not be a self-loop".into(),
            ));
        }
        if self.schema_version != PROVENANCE_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported provenance schema_version '{}'",
                self.schema_version
            )));
        }
        Ok(())
    }
}

/// Detect cycles among derivation edges using DFS.
pub fn has_derivation_cycle(edges: &[ProvenanceEdge]) -> bool {
    use std::collections::{BTreeMap, BTreeSet};

    let mut adj: BTreeMap<&EntityRef, Vec<&EntityRef>> = BTreeMap::new();
    for e in edges {
        if e.relation.is_derivation() {
            // Edge from → to means "from depends on / derives from to"
            // Traversal for cycles: from → to
            adj.entry(&e.from).or_default().push(&e.to);
        }
    }

    let mut visited = BTreeSet::new();
    let mut stack = BTreeSet::new();

    fn dfs<'a>(
        node: &'a EntityRef,
        adj: &BTreeMap<&'a EntityRef, Vec<&'a EntityRef>>,
        visited: &mut BTreeSet<&'a EntityRef>,
        stack: &mut BTreeSet<&'a EntityRef>,
    ) -> bool {
        if !visited.insert(node) {
            return false;
        }
        stack.insert(node);
        if let Some(nexts) = adj.get(node) {
            for n in nexts {
                if stack.contains(n) {
                    return true;
                }
                if dfs(n, adj, visited, stack) {
                    return true;
                }
            }
        }
        stack.remove(node);
        false
    }

    let nodes: BTreeSet<&EntityRef> = adj.keys().copied().collect();
    for n in nodes {
        if dfs(n, &adj, &mut visited, &mut stack) {
            return true;
        }
    }
    false
}

/// Deterministic depth-first provenance trace from a start entity along derivation edges.
pub fn trace_derivation(
    edges: &[ProvenanceEdge],
    start: &EntityRef,
) -> Vec<(ProvenanceRelation, EntityRef)> {
    use std::collections::BTreeSet;

    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut stack = vec![start.clone()];

    while let Some(cur) = stack.pop() {
        if !seen.insert(cur.clone()) {
            continue;
        }
        let mut nexts: Vec<_> = edges
            .iter()
            .filter(|e| e.relation.is_derivation() && e.from == cur)
            .collect();
        nexts.sort_by(|a, b| (a.relation, &a.to, &a.notes).cmp(&(b.relation, &b.to, &b.notes)));
        for e in nexts {
            out.push((e.relation, e.to.clone()));
            stack.push(e.to.clone());
        }
    }
    out
}
