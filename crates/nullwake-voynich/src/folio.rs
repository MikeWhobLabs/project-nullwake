//! Manuscript folio identifiers and section classifications.

use std::fmt;

use nullwake_research::GroupingConstraint;
use serde::{Deserialize, Deserializer, Serialize};

use crate::error::{Result, VoynichError};

/// Validated Voynich manuscript folio identifier (e.g. `f1r`, `f75r`, `f85v2`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct FolioId(String);

impl FolioId {
    /// Validate and construct a `FolioId`.
    ///
    /// Rules: starts with `'f'`, 1..=3 digits (first digit `'1'..='9'`), `'r'` or `'v'`,
    /// and an optional single foldout panel digit `'1'..='9'`.
    pub fn new(raw: impl Into<String>) -> Result<Self> {
        let s = raw.into();
        let bytes = s.as_bytes();
        if bytes.len() < 3 || bytes[0] != b'f' {
            return Err(VoynichError::Validation(format!(
                "invalid folio_id '{s}': expected 'f<num><r|v>[panel]'"
            )));
        }
        let mut idx = 1usize;
        let digit_start = idx;
        while idx < bytes.len() && bytes[idx].is_ascii_digit() {
            idx += 1;
        }
        let digit_len = idx - digit_start;
        if digit_len == 0 || digit_len > 3 || bytes[digit_start] == b'0' {
            return Err(VoynichError::Validation(format!(
                "invalid folio_id '{s}': folio number must be 1..=999 without leading zero"
            )));
        }
        if idx >= bytes.len() || !matches!(bytes[idx], b'r' | b'v') {
            return Err(VoynichError::Validation(format!(
                "invalid folio_id '{s}': expected 'r' or 'v' after folio number"
            )));
        }
        idx += 1;
        if idx < bytes.len() {
            if idx + 1 != bytes.len() || !matches!(bytes[idx], b'1'..=b'9') {
                return Err(VoynichError::Validation(format!(
                    "invalid folio_id '{s}': trailing panel suffix must be a single digit 1..=9"
                )));
            }
        }
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for FolioId {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        FolioId::new(raw).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for FolioId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for FolioId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Codicological/illustration section classification (interpretive scholarly convention).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManuscriptSection {
    TextOnly,
    Herbal,
    Astronomical,
    Astrological,
    Cosmological,
    Biological,
    Pharmaceutical,
    StarsRecipes,
    Unknown,
}

impl ManuscriptSection {
    /// Map IVTFF `$I` illustration codes to `ManuscriptSection`.
    pub fn from_ivtff_code(code: &str) -> Self {
        match code {
            "T" => Self::TextOnly,
            "H" => Self::Herbal,
            "A" => Self::Astronomical,
            "Z" => Self::Astrological,
            "C" => Self::Cosmological,
            "B" => Self::Biological,
            "P" => Self::Pharmaceutical,
            "S" => Self::StarsRecipes,
            _ => Self::Unknown,
        }
    }
}

/// Result of resolving an enforced grouping axis from catalog metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupResolution {
    Known(String),
    UnknownOrDisputed(String),
}

fn is_unknown_tag(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.is_empty()
        || trimmed == "?"
        || trimmed == "@"
        || trimmed.eq_ignore_ascii_case("unknown")
        || trimmed.eq_ignore_ascii_case("disputed")
}

/// Descriptive folio record separating physical folio identity from interpretive tags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolioMetadata {
    pub folio_id: FolioId,
    pub section: ManuscriptSection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub illustration_type: Option<ManuscriptSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codicological_section: Option<ManuscriptSection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quire: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bifolium_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currier_language_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub davis_hand_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beinecke_reference_url: Option<String>,
    pub interpretive_metadata_note: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metadata_uncertainties: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

impl FolioMetadata {
    pub fn validate(&self) -> Result<()> {
        if self.interpretive_metadata_note.trim().is_empty() {
            return Err(VoynichError::Validation(format!(
                "folio '{}' requires an explicit interpretive_metadata_note",
                self.folio_id
            )));
        }
        Ok(())
    }

    pub fn effective_codicological_section(&self) -> ManuscriptSection {
        self.codicological_section.unwrap_or(self.section)
    }

    /// Resolve a grouping axis strictly from independently recorded catalog metadata.
    pub fn resolved_group_value(&self, constraint: GroupingConstraint) -> GroupResolution {
        match constraint {
            GroupingConstraint::Folio => GroupResolution::Known(self.folio_id.as_str().to_string()),
            GroupingConstraint::Bifolium => match &self.bifolium_id {
                Some(b) if !is_unknown_tag(b) => GroupResolution::Known(b.trim().to_string()),
                _ => GroupResolution::UnknownOrDisputed(format!(
                    "bifolium_id missing or unknown for folio '{}'",
                    self.folio_id
                )),
            },
            GroupingConstraint::Quire => match &self.quire {
                Some(q) if !is_unknown_tag(q) => GroupResolution::Known(q.trim().to_string()),
                _ => GroupResolution::UnknownOrDisputed(format!(
                    "quire missing or unknown for folio '{}'",
                    self.folio_id
                )),
            },
            GroupingConstraint::Section => {
                let sec = self.effective_codicological_section();
                if sec == ManuscriptSection::Unknown {
                    GroupResolution::UnknownOrDisputed(format!(
                        "section is unknown for folio '{}'",
                        self.folio_id
                    ))
                } else {
                    let s = serde_json::to_value(sec)
                        .ok()
                        .and_then(|v| v.as_str().map(|s| s.to_string()))
                        .unwrap_or_else(|| format!("{sec:?}"));
                    GroupResolution::Known(s)
                }
            }
            GroupingConstraint::ScribalHand => match &self.davis_hand_tag {
                Some(h) if !is_unknown_tag(h) => GroupResolution::Known(h.trim().to_string()),
                _ => GroupResolution::UnknownOrDisputed(format!(
                    "davis_hand_tag missing, uncertain, or disputed for folio '{}'",
                    self.folio_id
                )),
            },
            GroupingConstraint::CurrierLanguage => match &self.currier_language_tag {
                Some(l) if !is_unknown_tag(l) => GroupResolution::Known(l.trim().to_string()),
                _ => GroupResolution::UnknownOrDisputed(format!(
                    "currier_language_tag missing, uncertain, or disputed for folio '{}'",
                    self.folio_id
                )),
            },
        }
    }
}
