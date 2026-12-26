//! Strongly typed case identifiers, domains, and status values.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};

use crate::error::{ResearchError, Result};

/// Unique, filesystem-safe identifier for an investigative case (e.g. `CASE-002-VOYNICH`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct CaseId(String);

impl CaseId {
    /// Validate and construct a `CaseId`.
    ///
    /// Rules: length 3..=64, starts with ASCII uppercase letter or digit,
    /// and contains only ASCII uppercase letters `A-Z`, digits `0-9`, `-`, or `_`.
    pub fn new(raw: impl Into<String>) -> Result<Self> {
        let s = raw.into();
        if s.len() < 3 || s.len() > 64 {
            return Err(ResearchError::Validation(format!(
                "case_id '{s}' must be between 3 and 64 characters"
            )));
        }
        let mut chars = s.bytes();
        let Some(first) = chars.next() else {
            return Err(ResearchError::Validation("case_id cannot be empty".into()));
        };
        if !matches!(first, b'A'..=b'Z' | b'0'..=b'9') {
            return Err(ResearchError::Validation(format!(
                "case_id '{s}' must start with an ASCII uppercase letter or digit"
            )));
        }
        if !s
            .bytes()
            .all(|b| matches!(b, b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_'))
        {
            return Err(ResearchError::Validation(format!(
                "case_id '{s}' contains invalid characters (allowed: A-Z, 0-9, '-', '_')"
            )));
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for CaseId {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        CaseId::new(raw).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for CaseId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for CaseId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseDomain {
    HistoricalPhysicalReconstruction,
    ManuscriptCorpusInvestigation,
    ForensicOpticalInvestigation,
    ComparativeAnalysis,
    GeneralInvestigation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseStatus {
    Proposed,
    Active,
    BaselineFrozen,
    Archived,
}
