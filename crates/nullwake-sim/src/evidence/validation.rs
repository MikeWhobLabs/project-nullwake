//! Catalog integrity and consistency checks.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};

use super::catalog::EvidenceCatalog;
use super::catalog::CATALOG_SCHEMA_VERSION;
use super::provenance::{has_derivation_cycle, EntityRef};
use super::record::SourceRef;
use super::source::SOURCE_SCHEMA_VERSION;
use super::{CLAIM_SCHEMA_VERSION, EVIDENCE_SCHEMA_VERSION, PROVENANCE_SCHEMA_VERSION};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogIssue {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub ok: bool,
    pub issues: Vec<CatalogIssue>,
}

impl ValidationReport {
    pub fn is_ok(&self) -> bool {
        self.ok
    }
}

pub fn validate_catalog(catalog: &EvidenceCatalog) -> Result<ValidationReport> {
    let mut issues = Vec::new();

    if catalog.schema_version != CATALOG_SCHEMA_VERSION {
        issues.push(CatalogIssue {
            code: "schema_version".into(),
            message: format!(
                "unsupported catalog schema_version '{}'; expected '{}'",
                catalog.schema_version, CATALOG_SCHEMA_VERSION
            ),
        });
    }
    if catalog.catalog_id.trim().is_empty() {
        issues.push(CatalogIssue {
            code: "catalog_id".into(),
            message: "empty catalog_id".into(),
        });
    }

    for (id, src) in &catalog.sources {
        if id != &src.source_id {
            issues.push(CatalogIssue {
                code: "source_key_mismatch".into(),
                message: format!("map key '{id}' != source_id '{}'", src.source_id),
            });
        }
        if let Err(e) = src.validate() {
            issues.push(CatalogIssue {
                code: "source_invalid".into(),
                message: e.to_string(),
            });
        }
        if src.schema_version != SOURCE_SCHEMA_VERSION {
            issues.push(CatalogIssue {
                code: "source_schema".into(),
                message: format!("source '{id}' schema {}", src.schema_version),
            });
        }
        for p in &src.parent_sources {
            if !catalog.sources.contains_key(p) {
                issues.push(CatalogIssue {
                    code: "dangling_parent_source".into(),
                    message: format!("source '{id}' parent '{p}' missing"),
                });
            }
        }
        if let Some(d) = &src.record_digest {
            let computed = src.compute_digest()?;
            if d != &computed {
                issues.push(CatalogIssue {
                    code: "source_digest_mismatch".into(),
                    message: format!("source '{id}' digest mismatch"),
                });
            }
        }
    }

    for (id, ev) in &catalog.evidence {
        if id != &ev.evidence_id {
            issues.push(CatalogIssue {
                code: "evidence_key_mismatch".into(),
                message: format!("map key '{id}' != evidence_id '{}'", ev.evidence_id),
            });
        }
        if let Err(e) = ev.validate() {
            issues.push(CatalogIssue {
                code: "evidence_invalid".into(),
                message: e.to_string(),
            });
        }
        if ev.schema_version != EVIDENCE_SCHEMA_VERSION {
            issues.push(CatalogIssue {
                code: "evidence_schema".into(),
                message: format!("evidence '{id}' schema {}", ev.schema_version),
            });
        }
        if let SourceRef::Source(sid) = &ev.source {
            if !catalog.sources.contains_key(sid) {
                issues.push(CatalogIssue {
                    code: "dangling_source_ref".into(),
                    message: format!("evidence '{id}' source '{sid}' missing"),
                });
            }
        }
        if let Some(prev) = &ev.corrects {
            if !catalog.evidence.contains_key(prev) {
                issues.push(CatalogIssue {
                    code: "dangling_corrects".into(),
                    message: format!("evidence '{id}' corrects '{prev}' missing"),
                });
            }
        }
        if let Some(d) = &ev.digest {
            let computed = ev.compute_digest()?;
            if d != &computed {
                issues.push(CatalogIssue {
                    code: "evidence_digest_mismatch".into(),
                    message: format!("evidence '{id}' digest mismatch"),
                });
            }
        }
    }

    for (id, claim) in &catalog.claims {
        if id != &claim.claim_id {
            issues.push(CatalogIssue {
                code: "claim_key_mismatch".into(),
                message: format!("map key '{id}' != claim_id '{}'", claim.claim_id),
            });
        }
        if let Err(e) = claim.validate() {
            issues.push(CatalogIssue {
                code: "claim_invalid".into(),
                message: e.to_string(),
            });
        }
        if claim.schema_version != CLAIM_SCHEMA_VERSION {
            issues.push(CatalogIssue {
                code: "claim_schema".into(),
                message: format!("claim '{id}' schema {}", claim.schema_version),
            });
        }
        for eid in claim
            .supporting_evidence
            .iter()
            .chain(claim.disputing_evidence.iter())
        {
            if !catalog.evidence.contains_key(eid) {
                issues.push(CatalogIssue {
                    code: "dangling_claim_evidence".into(),
                    message: format!("claim '{id}' refs evidence '{eid}' missing"),
                });
            }
        }
        if let Some(prev) = &claim.supersedes {
            if !catalog.claims.contains_key(prev) {
                issues.push(CatalogIssue {
                    code: "dangling_supersedes".into(),
                    message: format!("claim '{id}' supersedes '{prev}' missing"),
                });
            }
        }
        if let Some(d) = &claim.digest {
            let computed = claim.compute_digest()?;
            if d != &computed {
                issues.push(CatalogIssue {
                    code: "claim_digest_mismatch".into(),
                    message: format!("claim '{id}' digest mismatch"),
                });
            }
        }
    }

    for edge in &catalog.edges {
        if edge.schema_version != PROVENANCE_SCHEMA_VERSION {
            issues.push(CatalogIssue {
                code: "edge_schema".into(),
                message: format!("edge schema {}", edge.schema_version),
            });
        }
        if let Err(e) = edge.validate_endpoints_distinct() {
            issues.push(CatalogIssue {
                code: "edge_invalid".into(),
                message: e.to_string(),
            });
        }
        for endpoint in [&edge.from, &edge.to] {
            let ok = match endpoint {
                EntityRef::Source { id } => catalog.sources.contains_key(id),
                EntityRef::Evidence { id } => catalog.evidence.contains_key(id),
                EntityRef::Claim { id } => catalog.claims.contains_key(id),
            };
            if !ok {
                issues.push(CatalogIssue {
                    code: "dangling_edge".into(),
                    message: format!("edge endpoint missing: {endpoint:?}"),
                });
            }
        }
    }

    if has_derivation_cycle(&catalog.edges) {
        issues.push(CatalogIssue {
            code: "derivation_cycle".into(),
            message: "derivation provenance graph contains a cycle".into(),
        });
    }

    if let Some(d) = &catalog.catalog_digest {
        let computed = catalog.compute_digest()?;
        if d != &computed {
            issues.push(CatalogIssue {
                code: "catalog_digest_mismatch".into(),
                message: "embedded catalog_digest does not match content".into(),
            });
        }
    }

    issues.sort_by(|a, b| (&a.code, &a.message).cmp(&(&b.code, &b.message)));
    Ok(ValidationReport {
        ok: issues.is_empty(),
        issues,
    })
}

/// Fail-fast helper for CLI.
pub fn validate_or_err(catalog: &EvidenceCatalog) -> Result<()> {
    let report = validate_catalog(catalog)?;
    if report.ok {
        Ok(())
    } else {
        let msg = report
            .issues
            .iter()
            .map(|i| format!("{}: {}", i.code, i.message))
            .collect::<Vec<_>>()
            .join("; ");
        Err(NullwakeError::Validation(msg))
    }
}
