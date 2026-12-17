//! Strict, non-repairing IVTFF 2.0 parser.
//!
//! Preserves raw transcription bytes without modifying or silently repairing
//! malformed headers, duplicate loci, or mismatched folio prefixes.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::{Result, VoynichError};
use crate::folio::FolioId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IvtffHeader {
    pub alphabet_code: String,
    pub format_version: String,
    pub raw_header_line: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedFolioHeader {
    pub folio_id: FolioId,
    pub variables: BTreeMap<String, String>,
    pub source_line_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawWitnessLine {
    pub folio_id: FolioId,
    pub locus_id: String,
    pub line_number: u32,
    pub locus_type: String,
    pub raw_text: String,
    pub source_line_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedIvtffDocument {
    pub header: IvtffHeader,
    pub folios: BTreeMap<FolioId, ParsedFolioHeader>,
    pub lines: Vec<RawWitnessLine>,
}

fn parse_ivtff_header_line(line: &str) -> Result<IvtffHeader> {
    let trimmed = line.trim_end();
    let rest = trimmed.strip_prefix("#=IVTFF ").ok_or_else(|| {
        VoynichError::Parse(format!(
            "first non-empty line must be '#=IVTFF <alphabet> 2.0 ...', got '{trimmed}'"
        ))
    })?;
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() < 2 {
        return Err(VoynichError::Parse(format!(
            "malformed #=IVTFF header '{trimmed}': missing alphabet or version"
        )));
    }
    let alphabet_code = parts[0].to_string();
    let format_version = parts[1].to_string();
    if !format_version.starts_with("2.0") {
        return Err(VoynichError::Parse(format!(
            "unsupported IVTFF format version '{format_version}' (expected 2.0)"
        )));
    }
    Ok(IvtffHeader {
        alphabet_code,
        format_version,
        raw_header_line: trimmed.to_string(),
    })
}

fn parse_folio_variables(rest: &str, line_idx: usize) -> Result<BTreeMap<String, String>> {
    let mut vars = BTreeMap::new();
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return Ok(vars);
    }
    let inner = trimmed
        .strip_prefix("<!")
        .and_then(|s| s.strip_suffix('>'))
        .ok_or_else(|| {
            VoynichError::Parse(format!(
                "line {line_idx}: malformed folio metadata block '{trimmed}'"
            ))
        })?;
    for token in inner.split_whitespace() {
        let Some((k, v)) = token.split_once('=') else {
            return Err(VoynichError::Parse(format!(
                "line {line_idx}: malformed folio metadata token '{token}'"
            )));
        };
        if !k.starts_with('$') || k.len() < 2 || v.is_empty() {
            return Err(VoynichError::Parse(format!(
                "line {line_idx}: invalid folio variable '{token}'"
            )));
        }
        vars.insert(k.to_string(), v.to_string());
    }
    Ok(vars)
}

/// Strictly parse raw IVTFF 2.0 bytes without altering or repairing source text.
pub fn parse_ivtff_20(raw_bytes: &[u8]) -> Result<ParsedIvtffDocument> {
    let text = std::str::from_utf8(raw_bytes)
        .map_err(|e| VoynichError::Parse(format!("raw witness bytes are not valid UTF-8: {e}")))?;

    let mut header: Option<IvtffHeader> = None;
    let mut active_folio: Option<FolioId> = None;
    let mut folios: BTreeMap<FolioId, ParsedFolioHeader> = BTreeMap::new();
    let mut lines: Vec<RawWitnessLine> = Vec::new();
    let mut seen_loci: BTreeSet<String> = BTreeSet::new();

    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if header.is_none() {
            header = Some(parse_ivtff_header_line(line)?);
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if !line.starts_with('<') {
            return Err(VoynichError::Parse(format!(
                "line {line_no}: expected IVTFF tag '<...>' or comment '#', got '{trimmed}'"
            )));
        }
        let close = line.find('>').ok_or_else(|| {
            VoynichError::Parse(format!("line {line_no}: unclosed IVTFF tag '{trimmed}'"))
        })?;
        let tag = &line[1..close];
        let payload = &line[close + 1..];

        if let Some((lhs, locus_type)) = tag.split_once(',') {
            let Some(current_folio) = &active_folio else {
                return Err(VoynichError::Parse(format!(
                    "line {line_no}: locus '<{tag}>' appears before any folio header"
                )));
            };
            let Some((folio_part, line_part)) = lhs.split_once('.') else {
                return Err(VoynichError::Parse(format!(
                    "line {line_no}: malformed locus tag '<{tag}>' (missing '.')"
                )));
            };
            let locus_folio = FolioId::new(folio_part)?;
            if &locus_folio != current_folio {
                return Err(VoynichError::Parse(format!(
                    "line {line_no}: locus folio '{locus_folio}' does not match active folio '{current_folio}'"
                )));
            }
            if locus_type.trim().is_empty() {
                return Err(VoynichError::Parse(format!(
                    "line {line_no}: empty locus_type in '<{tag}>'"
                )));
            }
            let line_number: u32 = line_part.parse().map_err(|_| {
                VoynichError::Parse(format!(
                    "line {line_no}: invalid numeric line index '{line_part}' in '<{tag}>'"
                ))
            })?;
            let locus_id = tag.to_string();
            if !seen_loci.insert(locus_id.clone()) {
                return Err(VoynichError::Parse(format!(
                    "line {line_no}: duplicate locus identifier '<{locus_id}>'"
                )));
            }
            let raw_text = payload.trim_start().trim_end().to_string();
            if raw_text.is_empty() {
                return Err(VoynichError::Parse(format!(
                    "line {line_no}: empty transcription payload for locus '<{locus_id}>'"
                )));
            }
            lines.push(RawWitnessLine {
                folio_id: locus_folio,
                locus_id,
                line_number,
                locus_type: locus_type.to_string(),
                raw_text,
                source_line_index: line_no,
            });
        } else {
            let folio_id = FolioId::new(tag)?;
            if folios.contains_key(&folio_id) {
                return Err(VoynichError::Parse(format!(
                    "line {line_no}: duplicate folio header '<{folio_id}>'"
                )));
            }
            let variables = parse_folio_variables(payload, line_no)?;
            active_folio = Some(folio_id.clone());
            folios.insert(
                folio_id.clone(),
                ParsedFolioHeader {
                    folio_id,
                    variables,
                    source_line_index: line_no,
                },
            );
        }
    }

    let header = header
        .ok_or_else(|| VoynichError::Parse("empty IVTFF input; missing '#=IVTFF' header".into()))?;
    if folios.is_empty() || lines.is_empty() {
        return Err(VoynichError::Parse(
            "IVTFF document contains no folio headers or transcription lines".into(),
        ));
    }

    Ok(ParsedIvtffDocument {
        header,
        folios,
        lines,
    })
}
