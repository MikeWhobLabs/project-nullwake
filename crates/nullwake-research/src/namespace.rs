//! Case-specific filesystem namespaces preventing cross-case collisions.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::case_id::CaseId;
use crate::error::{ResearchError, Result};

/// Validate a single safe path segment (no traversal, separators, whitespace, or drive prefixes).
pub fn validate_safe_segment(label: &str, segment: &str) -> Result<()> {
    if segment.is_empty() || segment.len() > 96 {
        return Err(ResearchError::NamespaceViolation(format!(
            "{label} '{segment}' must be 1..=96 bytes"
        )));
    }
    if segment == "." || segment == ".." {
        return Err(ResearchError::NamespaceViolation(format!(
            "{label} '{segment}' cannot be '.' or '..'"
        )));
    }
    if !segment
        .bytes()
        .all(|b| matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
    {
        return Err(ResearchError::NamespaceViolation(format!(
            "{label} '{segment}' contains disallowed path characters (allowed: A-Z, a-z, 0-9, '-', '_')"
        )));
    }
    Ok(())
}

/// Isolated on-disk data and output directory namespace for a registered case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseNamespace {
    pub case_id: CaseId,
    pub data_dir_name: String,
    pub output_dir_name: String,
}

impl CaseNamespace {
    pub fn default_for(case_id: CaseId) -> Self {
        let seg = case_id.as_str().to_string();
        Self {
            case_id,
            data_dir_name: seg.clone(),
            output_dir_name: seg,
        }
    }

    pub fn validate(&self) -> Result<()> {
        validate_safe_segment("data_dir_name", &self.data_dir_name)?;
        validate_safe_segment("output_dir_name", &self.output_dir_name)?;
        Ok(())
    }

    pub fn case_root(&self, cases_root: &Path) -> PathBuf {
        cases_root.join(&self.data_dir_name)
    }

    pub fn output_root(&self, runs_root: &Path) -> PathBuf {
        runs_root.join(&self.output_dir_name)
    }

    pub fn experiment_output_dir(&self, runs_root: &Path, experiment_id: &str) -> Result<PathBuf> {
        self.validate()?;
        validate_safe_segment("experiment_id", experiment_id)?;
        Ok(self.output_root(runs_root).join(experiment_id))
    }
}
