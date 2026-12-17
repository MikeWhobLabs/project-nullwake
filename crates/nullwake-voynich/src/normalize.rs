//! Deterministic, versioned normalization pipeline preserving raw witness bytes
//! and explicit uncertainty markers.

use std::collections::BTreeMap;

use nullwake_research::{hash_bytes, hash_json, CaseId};
use serde::{Deserialize, Serialize};

use crate::error::{Result, VoynichError};
use crate::folio::FolioId;
use crate::ivtff::parse_ivtff_20;
use crate::source::SourceArtifact;
use crate::uncertainty::{UncertaintyMarkerKind, UncertaintySpan};
use crate::witness::{TranscriptionAlphabet, TranscriptionFileFormat, TranscriptionWitness};

pub const NORMALIZATION_PROFILE_SCHEMA_VERSION: &str = "1.0.0";
pub const NORMALIZED_DOC_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NormalizationTransform {
    StripParagraphBoundaryTags,
    StripInlineEditorialComments,
    ReplaceDrawingInterruptionWithSeparator,
    PreserveAlternativeReadingsBracketed,
    PreserveUncertainWordBoundaryDistinct,
    PromoteUncertainWordBoundaryToSeparator,
    ValidateAlphabetSymbolsStrict,
}

/// Versioned, content-addressed normalization rule set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizationProfile {
    pub schema_version: String,
    pub profile_id: String,
    pub profile_version: String,
    pub target_alphabets: Vec<TranscriptionAlphabet>,
    pub transforms: Vec<NormalizationTransform>,
    pub allowed_glyph_chars: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_digest: Option<String>,
}

impl NormalizationProfile {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != NORMALIZATION_PROFILE_SCHEMA_VERSION {
            return Err(VoynichError::Normalization(format!(
                "profile '{}' unsupported schema_version '{}'; expected '{}'",
                self.profile_id, self.schema_version, NORMALIZATION_PROFILE_SCHEMA_VERSION
            )));
        }
        if self.profile_id.trim().is_empty()
            || self.profile_version.trim().is_empty()
            || self.allowed_glyph_chars.is_empty()
            || self.target_alphabets.is_empty()
            || self.transforms.is_empty()
        {
            return Err(VoynichError::Normalization(format!(
                "profile '{}' requires non-empty id, version, target_alphabets, transforms, and allowed_glyph_chars",
                self.profile_id
            )));
        }
        let has_preserve = self
            .transforms
            .contains(&NormalizationTransform::PreserveUncertainWordBoundaryDistinct);
        let has_promote = self
            .transforms
            .contains(&NormalizationTransform::PromoteUncertainWordBoundaryToSeparator);
        if has_preserve && has_promote {
            return Err(VoynichError::Normalization(format!(
                "profile '{}' cannot both preserve and promote uncertain word boundaries",
                self.profile_id
            )));
        }
        if let Some(embedded) = &self.profile_digest {
            let computed = self.compute_digest()?;
            if embedded != &computed {
                return Err(VoynichError::IntegrityMismatch(format!(
                    "profile '{}' digest mismatch: embedded={}, computed={}",
                    self.profile_id, embedded, computed
                )));
            }
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.profile_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn with_digest(mut self) -> Result<Self> {
        self.profile_digest = None;
        self.validate()?;
        self.profile_digest = Some(self.compute_digest()?);
        Ok(self)
    }
}

/// Conservative EVA / Basic-EVA profile: preserves `,` as an uncertain word boundary
/// and keeps `[a:b]`, `?`, `{...}`, and `@nnn;` intact.
pub fn eva_conservative_v1() -> Result<NormalizationProfile> {
    NormalizationProfile {
        schema_version: NORMALIZATION_PROFILE_SCHEMA_VERSION.into(),
        profile_id: "norm-eva-conservative-v1".into(),
        profile_version: "1.0.0".into(),
        target_alphabets: vec![TranscriptionAlphabet::Eva, TranscriptionAlphabet::EvaBasic],
        transforms: vec![
            NormalizationTransform::StripParagraphBoundaryTags,
            NormalizationTransform::StripInlineEditorialComments,
            NormalizationTransform::ReplaceDrawingInterruptionWithSeparator,
            NormalizationTransform::PreserveAlternativeReadingsBracketed,
            NormalizationTransform::PreserveUncertainWordBoundaryDistinct,
            NormalizationTransform::ValidateAlphabetSymbolsStrict,
        ],
        allowed_glyph_chars: "abcdefghijklmnopqrstuvwxyz'".into(),
        description: "Conservative EVA normalization preserving uncertain word boundaries (','), '?' markers, '[alt:alt]' readings, '{...}' clusters, and '@nnn;' codes.".into(),
        profile_digest: None,
    }
    .with_digest()
}

/// Alternative EVA profile treating uncertain word boundaries (',') as word separators ('.').
pub fn eva_split_uncertain_space_v1() -> Result<NormalizationProfile> {
    NormalizationProfile {
        schema_version: NORMALIZATION_PROFILE_SCHEMA_VERSION.into(),
        profile_id: "norm-eva-split-uncertain-space-v1".into(),
        profile_version: "1.0.0".into(),
        target_alphabets: vec![TranscriptionAlphabet::Eva, TranscriptionAlphabet::EvaBasic],
        transforms: vec![
            NormalizationTransform::StripParagraphBoundaryTags,
            NormalizationTransform::StripInlineEditorialComments,
            NormalizationTransform::ReplaceDrawingInterruptionWithSeparator,
            NormalizationTransform::PreserveAlternativeReadingsBracketed,
            NormalizationTransform::PromoteUncertainWordBoundaryToSeparator,
            NormalizationTransform::ValidateAlphabetSymbolsStrict,
        ],
        allowed_glyph_chars: "abcdefghijklmnopqrstuvwxyz'".into(),
        description: "Sensitivity EVA profile promoting uncertain word boundaries (',') to '.' token separators while preserving '[alt:alt]' and '?' markers.".into(),
        profile_digest: None,
    }
    .with_digest()
}

/// Conservative Currier-alphabet profile preserving '?' and ',' markers.
pub fn currier_conservative_v1() -> Result<NormalizationProfile> {
    NormalizationProfile {
        schema_version: NORMALIZATION_PROFILE_SCHEMA_VERSION.into(),
        profile_id: "norm-currier-conservative-v1".into(),
        profile_version: "1.0.0".into(),
        target_alphabets: vec![TranscriptionAlphabet::Currier],
        transforms: vec![
            NormalizationTransform::StripParagraphBoundaryTags,
            NormalizationTransform::StripInlineEditorialComments,
            NormalizationTransform::ReplaceDrawingInterruptionWithSeparator,
            NormalizationTransform::PreserveAlternativeReadingsBracketed,
            NormalizationTransform::PreserveUncertainWordBoundaryDistinct,
            NormalizationTransform::ValidateAlphabetSymbolsStrict,
        ],
        allowed_glyph_chars: "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".into(),
        description: "Conservative Currier normalization preserving '?' and ',' uncertainty markers and validating A-Z/0-9 symbols strictly.".into(),
        profile_digest: None,
    }
    .with_digest()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedLine {
    pub folio_id: FolioId,
    pub locus_id: String,
    pub line_number: u32,
    pub locus_type: String,
    pub original_raw_text: String,
    pub normalized_text: String,
    pub tokens: Vec<String>,
    pub uncertainty_spans: Vec<UncertaintySpan>,
    pub had_paragraph_start: bool,
    pub had_paragraph_end: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedWitnessDocument {
    pub schema_version: String,
    pub case_id: CaseId,
    pub witness_id: String,
    pub source_id: String,
    pub source_raw_sha256: String,
    pub alphabet: TranscriptionAlphabet,
    pub file_format: TranscriptionFileFormat,
    pub profile_id: String,
    pub profile_version: String,
    pub profile_digest: String,
    pub applied_transforms: Vec<NormalizationTransform>,
    pub folios: BTreeMap<FolioId, Vec<NormalizedLine>>,
    pub total_lines: usize,
    pub total_uncertainty_markers: usize,
    pub output_digest: String,
}

fn validate_glyph_slice(
    slice: &str,
    base_offset: usize,
    allowed: &str,
    folio: &FolioId,
    locus: &str,
) -> Result<()> {
    let bytes = slice.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'.' | b',' | b'?' | b':' => {
                i += 1;
            }
            b'@' => {
                let rel_end =
                    slice[i..]
                        .find(';')
                        .ok_or_else(|| VoynichError::UnsupportedSymbol {
                            folio: folio.as_str().to_string(),
                            locus: locus.to_string(),
                            byte_offset: base_offset + i,
                            symbol: "@".into(),
                        })?;
                let code = &slice[i + 1..i + rel_end];
                if code.is_empty() || !code.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(VoynichError::UnsupportedSymbol {
                        folio: folio.as_str().to_string(),
                        locus: locus.to_string(),
                        byte_offset: base_offset + i,
                        symbol: slice[i..i + rel_end + 1].to_string(),
                    });
                }
                i += rel_end + 1;
            }
            b'{' => {
                let rel_end = slice[i..].find('}').ok_or_else(|| {
                    VoynichError::Parse(format!(
                        "{folio}:{locus} unclosed nested '{{' at offset {}",
                        base_offset + i
                    ))
                })?;
                validate_glyph_slice(
                    &slice[i + 1..i + rel_end],
                    base_offset + i + 1,
                    allowed,
                    folio,
                    locus,
                )?;
                i += rel_end + 1;
            }
            _ => {
                let ch = slice[i..]
                    .chars()
                    .next()
                    .ok_or_else(|| VoynichError::Parse("unexpected end of UTF-8 slice".into()))?;
                if !allowed.contains(ch) {
                    return Err(VoynichError::UnsupportedSymbol {
                        folio: folio.as_str().to_string(),
                        locus: locus.to_string(),
                        byte_offset: base_offset + i,
                        symbol: ch.to_string(),
                    });
                }
                i += ch.len_utf8();
            }
        }
    }
    Ok(())
}

fn normalize_line_text(
    raw_text: &str,
    folio: &FolioId,
    locus: &str,
    profile: &NormalizationProfile,
) -> Result<(String, Vec<String>, Vec<UncertaintySpan>, bool, bool)> {
    let strip_para = profile
        .transforms
        .contains(&NormalizationTransform::StripParagraphBoundaryTags);
    let strip_comments = profile
        .transforms
        .contains(&NormalizationTransform::StripInlineEditorialComments);
    let replace_draw = profile
        .transforms
        .contains(&NormalizationTransform::ReplaceDrawingInterruptionWithSeparator);
    let promote_comma = profile
        .transforms
        .contains(&NormalizationTransform::PromoteUncertainWordBoundaryToSeparator);
    let strict_validate = profile
        .transforms
        .contains(&NormalizationTransform::ValidateAlphabetSymbolsStrict);

    let bytes = raw_text.as_bytes();
    let mut i = 0usize;
    let mut out = String::with_capacity(raw_text.len());
    let mut spans = Vec::new();
    let mut had_para_start = false;
    let mut had_para_end = false;

    while i < bytes.len() {
        match bytes[i] {
            b'<' => {
                let rel_end = raw_text[i..].find('>').ok_or_else(|| {
                    VoynichError::Parse(format!("{folio}:{locus} unclosed '<' at offset {i}"))
                })?;
                let tag = &raw_text[i..i + rel_end + 1];
                if tag == "<%>" {
                    had_para_start = true;
                    if !strip_para {
                        out.push_str(tag);
                    }
                } else if tag == "<$>" {
                    had_para_end = true;
                    if !strip_para {
                        out.push_str(tag);
                    }
                } else if tag.starts_with("<!") {
                    spans.push(UncertaintySpan {
                        kind: UncertaintyMarkerKind::InlineEditorialComment,
                        raw_marker: tag.to_string(),
                        byte_offset: i,
                    });
                    if !strip_comments {
                        out.push_str(tag);
                    }
                } else if tag == "<->" || tag == "<~>" {
                    spans.push(UncertaintySpan {
                        kind: UncertaintyMarkerKind::DrawingOrPhysicalInterruption,
                        raw_marker: tag.to_string(),
                        byte_offset: i,
                    });
                    if replace_draw {
                        if !out.ends_with('.') && !out.is_empty() {
                            out.push('.');
                        }
                    } else {
                        out.push_str(tag);
                    }
                } else {
                    return Err(VoynichError::UnsupportedSymbol {
                        folio: folio.as_str().to_string(),
                        locus: locus.to_string(),
                        byte_offset: i,
                        symbol: tag.to_string(),
                    });
                }
                i += rel_end + 1;
            }
            b'[' => {
                let rel_end = raw_text[i..].find(']').ok_or_else(|| {
                    VoynichError::Parse(format!("{folio}:{locus} unclosed '[' at offset {i}"))
                })?;
                let marker = &raw_text[i..i + rel_end + 1];
                let inner = &marker[1..marker.len() - 1];
                if !inner.contains(':') {
                    return Err(VoynichError::Parse(format!(
                        "{folio}:{locus} alternative reading '{marker}' missing ':'"
                    )));
                }
                if strict_validate {
                    validate_glyph_slice(inner, i + 1, &profile.allowed_glyph_chars, folio, locus)?;
                }
                spans.push(UncertaintySpan {
                    kind: UncertaintyMarkerKind::AlternativeReading,
                    raw_marker: marker.to_string(),
                    byte_offset: i,
                });
                out.push_str(marker);
                i += rel_end + 1;
            }
            b'{' => {
                let rel_end = raw_text[i..].find('}').ok_or_else(|| {
                    VoynichError::Parse(format!("{folio}:{locus} unclosed '{{' at offset {i}"))
                })?;
                let marker = &raw_text[i..i + rel_end + 1];
                let inner = &marker[1..marker.len() - 1];
                if strict_validate {
                    validate_glyph_slice(inner, i + 1, &profile.allowed_glyph_chars, folio, locus)?;
                }
                spans.push(UncertaintySpan {
                    kind: UncertaintyMarkerKind::LigatureOrUncertainCluster,
                    raw_marker: marker.to_string(),
                    byte_offset: i,
                });
                out.push_str(marker);
                i += rel_end + 1;
            }
            b'@' => {
                let rel_end =
                    raw_text[i..]
                        .find(';')
                        .ok_or_else(|| VoynichError::UnsupportedSymbol {
                            folio: folio.as_str().to_string(),
                            locus: locus.to_string(),
                            byte_offset: i,
                            symbol: "@".into(),
                        })?;
                let marker = &raw_text[i..i + rel_end + 1];
                let code = &marker[1..marker.len() - 1];
                if code.is_empty() || !code.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(VoynichError::UnsupportedSymbol {
                        folio: folio.as_str().to_string(),
                        locus: locus.to_string(),
                        byte_offset: i,
                        symbol: marker.to_string(),
                    });
                }
                spans.push(UncertaintySpan {
                    kind: UncertaintyMarkerKind::HighAsciiOrRareGlyph,
                    raw_marker: marker.to_string(),
                    byte_offset: i,
                });
                out.push_str(marker);
                i += rel_end + 1;
            }
            b'?' => {
                spans.push(UncertaintySpan {
                    kind: UncertaintyMarkerKind::UncertainGlyph,
                    raw_marker: "?".into(),
                    byte_offset: i,
                });
                out.push('?');
                i += 1;
            }
            b',' => {
                spans.push(UncertaintySpan {
                    kind: UncertaintyMarkerKind::UncertainWordBoundary,
                    raw_marker: ",".into(),
                    byte_offset: i,
                });
                out.push(if promote_comma { '.' } else { ',' });
                i += 1;
            }
            b'.' => {
                out.push('.');
                i += 1;
            }
            _ => {
                let ch = raw_text[i..]
                    .chars()
                    .next()
                    .ok_or_else(|| VoynichError::Parse("unexpected end of UTF-8 slice".into()))?;
                if strict_validate && !profile.allowed_glyph_chars.contains(ch) {
                    return Err(VoynichError::UnsupportedSymbol {
                        folio: folio.as_str().to_string(),
                        locus: locus.to_string(),
                        byte_offset: i,
                        symbol: ch.to_string(),
                    });
                }
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }

    let cleaned = out.trim_matches('.').to_string();
    let tokens: Vec<String> = cleaned
        .split('.')
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect();

    Ok((cleaned, tokens, spans, had_para_start, had_para_end))
}

/// Deterministically normalize raw witness bytes under a declared `NormalizationProfile`.
pub fn normalize_witness_bytes(
    case_id: CaseId,
    raw_bytes: &[u8],
    witness: &TranscriptionWitness,
    source: &SourceArtifact,
    profile: &NormalizationProfile,
) -> Result<NormalizedWitnessDocument> {
    witness.validate()?;
    source.validate()?;
    profile.validate()?;

    if witness.source_id != source.source_id {
        return Err(VoynichError::Validation(format!(
            "witness '{}' references source '{}', not '{}'",
            witness.witness_id, witness.source_id, source.source_id
        )));
    }
    let raw_sha = hash_bytes(raw_bytes);
    if let Some(expected_sha) = &source.content_sha256 {
        if &raw_sha != expected_sha {
            return Err(VoynichError::IntegrityMismatch(format!(
                "raw bytes SHA-256 mismatch for source '{}': expected={}, actual={}",
                source.source_id, expected_sha, raw_sha
            )));
        }
    }
    if !profile.target_alphabets.contains(&witness.alphabet) {
        return Err(VoynichError::Normalization(format!(
            "profile '{}' (targets {:?}) is incompatible with witness '{}' alphabet {:?}",
            profile.profile_id, profile.target_alphabets, witness.witness_id, witness.alphabet
        )));
    }

    let parsed = parse_ivtff_20(raw_bytes)?;
    if let Some(expected_code) = &witness.ivtff_header_alphabet_code {
        if &parsed.header.alphabet_code != expected_code {
            return Err(VoynichError::Validation(format!(
                "witness '{}' expected IVTFF alphabet code '{}', got '{}'",
                witness.witness_id, expected_code, parsed.header.alphabet_code
            )));
        }
    }
    for declared in &witness.covered_folios {
        if !parsed.folios.contains_key(declared) {
            return Err(VoynichError::Validation(format!(
                "witness '{}' missing declared folio '{}'",
                witness.witness_id, declared
            )));
        }
    }
    for found in parsed.folios.keys() {
        if !witness.covered_folios.contains(found) {
            return Err(VoynichError::Validation(format!(
                "witness '{}' contains undeclared folio '{}'",
                witness.witness_id, found
            )));
        }
    }

    let mut folios: BTreeMap<FolioId, Vec<NormalizedLine>> = BTreeMap::new();
    let mut total_lines = 0usize;
    let mut total_uncertainty_markers = 0usize;

    for raw_line in &parsed.lines {
        let (normalized_text, tokens, uncertainty_spans, had_para_start, had_para_end) =
            normalize_line_text(
                &raw_line.raw_text,
                &raw_line.folio_id,
                &raw_line.locus_id,
                profile,
            )?;
        total_lines += 1;
        total_uncertainty_markers += uncertainty_spans.len();
        folios
            .entry(raw_line.folio_id.clone())
            .or_default()
            .push(NormalizedLine {
                folio_id: raw_line.folio_id.clone(),
                locus_id: raw_line.locus_id.clone(),
                line_number: raw_line.line_number,
                locus_type: raw_line.locus_type.clone(),
                original_raw_text: raw_line.raw_text.clone(),
                normalized_text,
                tokens,
                uncertainty_spans,
                had_paragraph_start: had_para_start,
                had_paragraph_end: had_para_end,
            });
    }

    let profile_digest = profile.compute_digest()?;
    let mut doc = NormalizedWitnessDocument {
        schema_version: NORMALIZED_DOC_SCHEMA_VERSION.into(),
        case_id,
        witness_id: witness.witness_id.clone(),
        source_id: source.source_id.clone(),
        source_raw_sha256: raw_sha,
        alphabet: witness.alphabet.clone(),
        file_format: witness.file_format.clone(),
        profile_id: profile.profile_id.clone(),
        profile_version: profile.profile_version.clone(),
        profile_digest,
        applied_transforms: profile.transforms.clone(),
        folios,
        total_lines,
        total_uncertainty_markers,
        output_digest: String::new(),
    };
    doc.output_digest = hash_json(&doc)?;
    Ok(doc)
}
