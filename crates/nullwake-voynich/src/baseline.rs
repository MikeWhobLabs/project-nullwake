//! Deterministic, float-free statistical baselines for CASE-002 (M7C).
//!
//! Computes five exact-count measurements on normalized witness documents while
//! preserving line boundaries, separating uncertain/ambiguous/unknown tokens,
//! and tagging every measurement with its evidentiary status and unit layer.

use std::collections::BTreeMap;
use std::path::Path;

use nullwake_research::{
    hash_json, CanonicalParamValue, CaseId, ExperimentLifecycleState, HypothesisRegistry,
    LockedExperimentDefinition, OutcomeClassification,
};
use serde::{Deserialize, Serialize};

use crate::compare::{compare_witness_baselines, WitnessComparisonResult};
use crate::corpus::{validate_corpus_on_disk, VoynichCorpusCatalog};
use crate::epistemic::{
    MeasurementEvidentiaryStatus, MeasurementProvenanceHeader, MeasurementUnitLayer,
    UncertaintyExclusionCounts,
};
use crate::error::{Result, VoynichError};
use crate::folio::FolioId;
use crate::normalize::NormalizedWitnessDocument;
use crate::witness::{TranscriptionAlphabet, TranscriptionFileFormat};

pub const BASELINE_REPORT_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PositionCounts {
    pub single_symbol_token: u64,
    pub token_initial: u64,
    pub token_medial: u64,
    pub token_final: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlyphFrequencyResult {
    pub provenance: MeasurementProvenanceHeader,
    pub per_folio_counts: BTreeMap<FolioId, BTreeMap<String, u64>>,
    pub total_counts: BTreeMap<String, u64>,
    pub total_confirmed_symbols: u64,
    pub distinct_confirmed_symbols: usize,
    pub uncertainty_marker_counts: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenLengthResult {
    pub provenance: MeasurementProvenanceHeader,
    pub length_histogram: BTreeMap<usize, u64>,
    pub total_confirmed_tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenFrequencyResult {
    pub provenance: MeasurementProvenanceHeader,
    pub token_counts: BTreeMap<String, u64>,
    pub total_confirmed_tokens: u64,
    pub unique_token_types: usize,
    pub hapax_legomena_count: usize,
    pub repeated_type_count: usize,
    pub top_tokens: Vec<(String, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlyphPositionResult {
    pub provenance: MeasurementProvenanceHeader,
    pub symbol_positions: BTreeMap<String, PositionCounts>,
    pub total_confirmed_symbols: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharNgramResult {
    pub provenance: MeasurementProvenanceHeader,
    pub n: usize,
    pub ngram_counts: BTreeMap<String, u64>,
    pub total_ngrams: u64,
    pub unique_ngrams: usize,
    pub top_ngrams: Vec<(String, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WitnessBaselineMeasurement {
    pub witness_id: String,
    pub source_id: String,
    pub source_raw_sha256: String,
    pub alphabet: TranscriptionAlphabet,
    pub file_format: TranscriptionFileFormat,
    pub profile_id: String,
    pub profile_version: String,
    pub profile_digest: String,
    pub normalized_output_digest: String,
    pub folios_measured: Vec<FolioId>,
    pub per_folio_line_counts: BTreeMap<FolioId, usize>,
    pub total_lines: usize,
    pub total_raw_tokens: u64,
    pub total_confirmed_tokens: u64,
    pub uncertainty_exclusions: UncertaintyExclusionCounts,
    pub glyph_frequencies: GlyphFrequencyResult,
    pub token_lengths: TokenLengthResult,
    pub token_frequencies: TokenFrequencyResult,
    pub glyph_positions: GlyphPositionResult,
    pub char_ngrams: BTreeMap<usize, CharNgramResult>,
    pub measurement_digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusScopeLimitations {
    pub is_validation_fixture_only: bool,
    pub included_folios: Vec<FolioId>,
    pub excluded_material: Vec<String>,
    pub witness_line_coverage: BTreeMap<String, usize>,
    pub section_coverage: BTreeMap<String, Vec<FolioId>>,
    pub missing_observations: Vec<String>,
    pub known_transcription_limitations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoynichBaselineReport {
    pub schema_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    pub experiment_lock_digest: String,
    pub corpus_id: String,
    pub corpus_catalog_digest: String,
    pub hypothesis_ids: Vec<String>,
    pub hypothesis_registry_digest: String,
    pub implementation_version: String,
    pub corpus_limitations: CorpusScopeLimitations,
    pub witness_baselines: BTreeMap<String, WitnessBaselineMeasurement>,
    pub witness_comparisons: Vec<WitnessComparisonResult>,
    pub normalization_sensitivity_notes: Vec<String>,
    pub epistemic_disclaimer: String,
    pub outcome_classification: OutcomeClassification,
    pub report_digest: String,
}

impl VoynichBaselineReport {
    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.report_digest = String::new();
        Ok(hash_json(&copy)?)
    }

    pub fn verify_digest(&self) -> Result<String> {
        let computed = self.compute_digest()?;
        if self.report_digest != computed {
            return Err(VoynichError::IntegrityMismatch(format!(
                "baseline report '{}' digest mismatch: embedded={}, computed={}",
                self.experiment_id, self.report_digest, computed
            )));
        }
        Ok(computed)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        self.verify_digest()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(self)?;
        std::fs::write(path, bytes)?;
        Ok(())
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let report: Self = serde_json::from_slice(&bytes)?;
        report.verify_digest()?;
        Ok(report)
    }
}

pub(crate) fn classify_token_uncertainty(token: &str) -> (bool, bool, bool) {
    let has_unknown = token.contains('?');
    let has_ambiguous = token.contains('[')
        || token.contains(']')
        || token.contains('{')
        || token.contains('}')
        || token.contains('@')
        || token.contains(';');
    let has_uncertain_boundary = token.contains(',');
    (has_unknown, has_ambiguous, has_uncertain_boundary)
}

fn sorted_top_entries(counts: &BTreeMap<String, u64>, limit: usize) -> Vec<(String, u64)> {
    let mut pairs: Vec<(String, u64)> = counts.iter().map(|(k, v)| (k.clone(), *v)).collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    pairs.truncate(limit);
    pairs
}

/// Compute all five deterministic statistical baseline measurements on a normalized witness document.
pub fn compute_witness_baseline(
    doc: &NormalizedWitnessDocument,
    ngram_orders: &[usize],
) -> Result<WitnessBaselineMeasurement> {
    if ngram_orders.is_empty() || ngram_orders.iter().any(|&n| n < 2) {
        return Err(VoynichError::Validation(
            "ngram_orders must be non-empty and all orders must be >= 2".into(),
        ));
    }

    let mut per_folio_counts: BTreeMap<FolioId, BTreeMap<String, u64>> = BTreeMap::new();
    let mut total_symbol_counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut total_confirmed_symbols = 0u64;
    let mut per_folio_line_counts: BTreeMap<FolioId, usize> = BTreeMap::new();

    let mut length_histogram: BTreeMap<usize, u64> = BTreeMap::new();
    let mut token_counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut symbol_positions: BTreeMap<String, PositionCounts> = BTreeMap::new();
    let mut ngram_maps: BTreeMap<usize, BTreeMap<String, u64>> =
        ngram_orders.iter().map(|&n| (n, BTreeMap::new())).collect();
    let mut ngram_totals: BTreeMap<usize, u64> = ngram_orders.iter().map(|&n| (n, 0)).collect();

    let mut total_raw_tokens = 0u64;
    let mut total_confirmed_tokens = 0u64;
    let mut exclusions = UncertaintyExclusionCounts::default();
    let mut uncertainty_marker_counts: BTreeMap<String, u64> = BTreeMap::new();

    for (folio_id, lines) in &doc.folios {
        per_folio_line_counts.insert(folio_id.clone(), lines.len());
        let folio_sym_map = per_folio_counts.entry(folio_id.clone()).or_default();

        for line in lines {
            for span in &line.uncertainty_spans {
                let label = serde_json::to_value(span.kind)
                    .ok()
                    .and_then(|v| v.as_str().map(|s| s.to_string()))
                    .unwrap_or_else(|| format!("{:?}", span.kind));
                *uncertainty_marker_counts.entry(label).or_insert(0) += 1;
            }

            for token in &line.tokens {
                total_raw_tokens += 1;
                let (has_unknown, has_ambig, has_boundary) = classify_token_uncertainty(token);
                if has_unknown || has_ambig || has_boundary {
                    if has_unknown {
                        exclusions.unknown_glyph_tokens += 1;
                    }
                    if has_ambig {
                        exclusions.ambiguous_alternative_tokens += 1;
                    }
                    if has_boundary {
                        exclusions.uncertain_boundary_tokens += 1;
                    }
                    exclusions.total_excluded_tokens += 1;
                    continue;
                }

                total_confirmed_tokens += 1;
                *token_counts.entry(token.clone()).or_insert(0) += 1;

                let chars: Vec<char> = token.chars().collect();
                let len = chars.len();
                *length_histogram.entry(len).or_insert(0) += 1;

                for (idx, ch) in chars.iter().enumerate() {
                    let sym = ch.to_string();
                    *folio_sym_map.entry(sym.clone()).or_insert(0) += 1;
                    *total_symbol_counts.entry(sym.clone()).or_insert(0) += 1;
                    total_confirmed_symbols += 1;

                    let pos = symbol_positions.entry(sym).or_default();
                    if len == 1 {
                        pos.single_symbol_token += 1;
                    } else if idx == 0 {
                        pos.token_initial += 1;
                    } else if idx + 1 == len {
                        pos.token_final += 1;
                    } else {
                        pos.token_medial += 1;
                    }
                }

                for &n in ngram_orders {
                    if len >= n {
                        let map = ngram_maps.get_mut(&n).expect("ngram order initialized");
                        let tot = ngram_totals.get_mut(&n).expect("ngram total initialized");
                        for win in chars.windows(n) {
                            let gram: String = win.iter().collect();
                            *map.entry(gram).or_insert(0) += 1;
                            *tot += 1;
                        }
                    }
                }
            }
        }
    }

    let min_length = length_histogram.keys().next().copied();
    let max_length = length_histogram.keys().next_back().copied();
    let unique_token_types = token_counts.len();
    let hapax_legomena_count = token_counts.values().filter(|&&c| c == 1).count();
    let repeated_type_count = token_counts.values().filter(|&&c| c > 1).count();
    let top_tokens = sorted_top_entries(&token_counts, 20);

    let norm_status = if exclusions.total_excluded_tokens > 0 {
        MeasurementEvidentiaryStatus::AffectedByUncertainTranscription
    } else {
        MeasurementEvidentiaryStatus::AffectedByNormalization
    };

    let glyph_frequencies = GlyphFrequencyResult {
        provenance: MeasurementProvenanceHeader {
            measurement_id: "M1-GLYPH-FREQ".into(),
            evidentiary_status: if exclusions.total_excluded_tokens > 0 {
                MeasurementEvidentiaryStatus::AffectedByUncertainTranscription
            } else {
                MeasurementEvidentiaryStatus::DirectCountFromTranscription
            },
            unit_layer: MeasurementUnitLayer::TranscriptionSymbols,
            assumptions: vec![
                "Counts transcription alphabet characters within confirmed tokens only.".into(),
                "Transcription symbols (e.g., EVA characters) are NOT assumed to map 1:1 to original manuscript glyphs.".into(),
            ],
            uncertainty_exclusions: exclusions.clone(),
        },
        per_folio_counts,
        distinct_confirmed_symbols: total_symbol_counts.len(),
        total_counts: total_symbol_counts,
        total_confirmed_symbols,
        uncertainty_marker_counts,
    };

    let token_lengths = TokenLengthResult {
        provenance: MeasurementProvenanceHeader {
            measurement_id: "M2-TOKEN-LEN".into(),
            evidentiary_status: norm_status,
            unit_layer: MeasurementUnitLayer::NormalizedUnits,
            assumptions: vec![
                "Token boundaries follow '.' separators produced under the active NormalizationProfile.".into(),
                "Tokens carrying '?', '[...]', '{...}', '@nnn;', or ',' (under conservative profile) are excluded and reported separately.".into(),
            ],
            uncertainty_exclusions: exclusions.clone(),
        },
        length_histogram,
        total_confirmed_tokens,
        min_length,
        max_length,
    };

    let token_frequencies = TokenFrequencyResult {
        provenance: MeasurementProvenanceHeader {
            measurement_id: "M3-TOKEN-FREQ".into(),
            evidentiary_status: norm_status,
            unit_layer: MeasurementUnitLayer::NormalizedUnits,
            assumptions: vec![
                "Token identity is exact string match on confirmed normalized transcription units."
                    .into(),
                "Does not assume normalized space-separated tokens correspond to linguistic words."
                    .into(),
            ],
            uncertainty_exclusions: exclusions.clone(),
        },
        token_counts,
        total_confirmed_tokens,
        unique_token_types,
        hapax_legomena_count,
        repeated_type_count,
        top_tokens,
    };

    let glyph_positions = GlyphPositionResult {
        provenance: MeasurementProvenanceHeader {
            measurement_id: "M4-GLYPH-POS".into(),
            evidentiary_status: norm_status,
            unit_layer: MeasurementUnitLayer::TranscriptionSymbols,
            assumptions: vec![
                "Symbol position (single, initial, medial, final) depends on normalized token segmentation.".into(),
                "Multi-character EVA ligatures/digraphs (e.g., 'ch', 'sh') are counted as constituent transcription symbols, not manuscript glyph units.".into(),
            ],
            uncertainty_exclusions: exclusions.clone(),
        },
        symbol_positions,
        total_confirmed_symbols,
    };

    let mut char_ngrams = BTreeMap::new();
    for (n, map) in ngram_maps {
        let total_ngrams = ngram_totals[&n];
        let unique_ngrams = map.len();
        let top_ngrams = sorted_top_entries(&map, 20);
        char_ngrams.insert(
            n,
            CharNgramResult {
                provenance: MeasurementProvenanceHeader {
                    measurement_id: format!("M5-CHAR-NGRAM-{n}"),
                    evidentiary_status: norm_status,
                    unit_layer: MeasurementUnitLayer::TranscriptionSymbols,
                    assumptions: vec![
                        format!("Character {n}-grams computed strictly within confirmed tokens (never crossing '.' token or line boundaries)."),
                        "Depends directly on transcription alphabet and word-boundary normalization.".into(),
                    ],
                    uncertainty_exclusions: exclusions.clone(),
                },
                n,
                ngram_counts: map,
                total_ngrams,
                unique_ngrams,
                top_ngrams,
            },
        );
    }

    let folios_measured: Vec<FolioId> = doc.folios.keys().cloned().collect();
    let mut measurement = WitnessBaselineMeasurement {
        witness_id: doc.witness_id.clone(),
        source_id: doc.source_id.clone(),
        source_raw_sha256: doc.source_raw_sha256.clone(),
        alphabet: doc.alphabet.clone(),
        file_format: doc.file_format.clone(),
        profile_id: doc.profile_id.clone(),
        profile_version: doc.profile_version.clone(),
        profile_digest: doc.profile_digest.clone(),
        normalized_output_digest: doc.output_digest.clone(),
        folios_measured,
        per_folio_line_counts,
        total_lines: doc.total_lines,
        total_raw_tokens,
        total_confirmed_tokens,
        uncertainty_exclusions: exclusions,
        glyph_frequencies,
        token_lengths,
        token_frequencies,
        glyph_positions,
        char_ngrams,
        measurement_digest: String::new(),
    };
    measurement.measurement_digest = hash_json(&measurement)?;
    Ok(measurement)
}

pub(crate) fn extract_ngram_orders(spec: &LockedExperimentDefinition) -> Result<Vec<usize>> {
    let Some(param) = spec.parameters.get("ngram_orders") else {
        return Ok(vec![2, 3]);
    };
    let CanonicalParamValue::List(items) = param else {
        return Err(VoynichError::Validation(
            "experiment parameter 'ngram_orders' must be a CanonicalParamValue::List".into(),
        ));
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let CanonicalParamValue::Unsigned(v) = item else {
            return Err(VoynichError::Validation(
                "experiment parameter 'ngram_orders' elements must be Unsigned integers".into(),
            ));
        };
        out.push(*v as usize);
    }
    Ok(out)
}

pub(crate) struct VerifiedExperimentContext {
    pub lock_digest: String,
    pub catalog_digest: String,
    pub hypothesis_registry_digest: String,
    pub ngram_orders: Vec<usize>,
}

pub(crate) fn verify_locked_spec_against_catalog(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    case_root: &Path,
) -> Result<VerifiedExperimentContext> {
    spec.validate()?;
    if spec.lifecycle_state != ExperimentLifecycleState::PredictionsLocked {
        return Err(VoynichError::Validation(format!(
            "experiment '{}' must be in PredictionsLocked state (found {:?})",
            spec.experiment_id, spec.lifecycle_state
        )));
    }
    let lock_digest = spec.verify_lock_digest()?;

    if spec.case_id != catalog.case_id || spec.case_id != hypotheses.case_id {
        return Err(VoynichError::Validation(
            "case_id mismatch across experiment, corpus catalog, and hypothesis registry".into(),
        ));
    }

    let catalog_digest = catalog.verify_embedded_digest()?;
    if catalog_digest != spec.corpus_catalog_digest {
        return Err(VoynichError::IntegrityMismatch(format!(
            "corpus_catalog_digest mismatch: experiment expects {}, catalog has {}",
            spec.corpus_catalog_digest, catalog_digest
        )));
    }

    let hypothesis_registry_digest = hypotheses.verify_embedded_digest()?;
    if hypothesis_registry_digest != spec.hypothesis_registry_digest {
        return Err(VoynichError::IntegrityMismatch(format!(
            "hypothesis_registry_digest mismatch: experiment expects {}, registry has {}",
            spec.hypothesis_registry_digest, hypothesis_registry_digest
        )));
    }

    for hid in &spec.hypothesis_ids {
        if hypotheses.get(hid).is_none() {
            return Err(VoynichError::Validation(format!(
                "experiment '{}' references unknown hypothesis '{}'",
                spec.experiment_id, hid
            )));
        }
    }

    let corpus_report = validate_corpus_on_disk(catalog, case_root)?;
    if !corpus_report.ok {
        return Err(VoynichError::Validation(
            "corpus integrity check failed prior to experiment execution".into(),
        ));
    }

    for sid in &spec.source_ids {
        if !catalog.sources.contains_key(sid) {
            return Err(VoynichError::Validation(format!(
                "experiment '{}' references unknown source '{}'",
                spec.experiment_id, sid
            )));
        }
    }

    for pid in &spec.normalization_profile_ids {
        let profile = catalog.normalization_profiles.get(pid).ok_or_else(|| {
            VoynichError::Normalization(format!(
                "experiment '{}' references unknown profile '{}'",
                spec.experiment_id, pid
            ))
        })?;
        let computed = profile.compute_digest()?;
        let expected = &spec.normalization_profile_digests[pid];
        if &computed != expected {
            return Err(VoynichError::IntegrityMismatch(format!(
                "profile '{}' digest mismatch: spec expects {}, catalog has {}",
                pid, expected, computed
            )));
        }
    }

    let ngram_orders = extract_ngram_orders(spec)?;
    Ok(VerifiedExperimentContext {
        lock_digest,
        catalog_digest,
        hypothesis_registry_digest,
        ngram_orders,
    })
}

pub(crate) fn build_corpus_scope_limitations(
    catalog: &VoynichCorpusCatalog,
    witness_line_coverage: BTreeMap<String, usize>,
) -> CorpusScopeLimitations {
    let mut section_coverage: BTreeMap<String, Vec<FolioId>> = BTreeMap::new();
    for (fid, meta) in &catalog.folios {
        let sec = serde_json::to_value(meta.section)
            .ok()
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .unwrap_or_else(|| format!("{:?}", meta.section));
        section_coverage.entry(sec).or_default().push(fid.clone());
    }
    let included_folios: Vec<FolioId> = catalog.folios.keys().cloned().collect();
    CorpusScopeLimitations {
        is_validation_fixture_only: true,
        included_folios,
        excluded_material: vec![
            "All remaining ~230+ Voynich Manuscript folios outside the 6-folio M7B validation fixture.".into(),
            "Astronomical, cosmological, astrological, pharmaceutical, and stars/recipes sections are unrepresented in this fixture.".into(),
            "Local Beinecke MS 408 scan image verification is absent (external catalog reference only).".into(),
        ],
        witness_line_coverage,
        section_coverage,
        missing_observations: vec![
            "CD2a-n has fewer transcribed lines on f2v (7 vs 8) and f75r (46 vs 53), and ZL3b-n has 15 lines on f2r vs 13 in IT2a/VT0e/CD2a.".into(),
            "Tokens containing '?', '[alt:alt]', '{...}', '@nnn;', or ',' (under conservative profile) are excluded from confirmed statistical counts and accounted separately.".into(),
        ],
        known_transcription_limitations: vec![
            "This 6-folio corpus is a software-validation fixture and is NOT representative of the entire Voynich Manuscript.".into(),
            "W-IT2A and W-VT0E both derive from Takeshi Takahashi's 1999 transcription and are non-independent.".into(),
            "EVA symbols are transcription conventions, not established 1:1 medieval manuscript glyphs.".into(),
        ],
    }
}

/// Execute a locked M7C baseline experiment against verified CASE-002 corpus and hypothesis artifacts.
pub fn run_locked_baseline_experiment(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    case_root: &Path,
) -> Result<VoynichBaselineReport> {
    let ctx = verify_locked_spec_against_catalog(spec, catalog, hypotheses, case_root)?;
    let lock_digest = ctx.lock_digest;
    let catalog_digest = ctx.catalog_digest;
    let hyp_digest = ctx.hypothesis_registry_digest;
    let ngram_orders = ctx.ngram_orders;
    let mut witness_baselines: BTreeMap<String, WitnessBaselineMeasurement> = BTreeMap::new();
    let mut witness_line_coverage: BTreeMap<String, usize> = BTreeMap::new();

    for wid in &spec.witness_ids {
        let witness = catalog.witnesses.get(wid).ok_or_else(|| {
            VoynichError::Validation(format!(
                "experiment '{}' references unknown witness '{}'",
                spec.experiment_id, wid
            ))
        })?;
        for pid in &spec.normalization_profile_ids {
            let profile = &catalog.normalization_profiles[pid];
            if !profile.target_alphabets.contains(&witness.alphabet) {
                continue;
            }
            let norm_doc = catalog.normalize_witness(case_root, wid, pid)?;
            witness_line_coverage
                .entry(wid.clone())
                .or_insert(norm_doc.total_lines);
            let measurement = compute_witness_baseline(&norm_doc, &ngram_orders)?;
            witness_baselines.insert(format!("{wid}@{pid}"), measurement);
        }
    }

    let mut witness_comparisons = Vec::with_capacity(spec.planned_comparisons.len());
    for cmp in &spec.planned_comparisons {
        let left_key = format!("{}@{}", cmp.left_witness_id, cmp.normalization_profile_id);
        let right_key = format!("{}@{}", cmp.right_witness_id, cmp.normalization_profile_id);
        let left = witness_baselines.get(&left_key).ok_or_else(|| {
            VoynichError::Normalization(format!(
                "planned comparison '{}' missing baseline for '{}'",
                cmp.comparison_id, left_key
            ))
        })?;
        let right = witness_baselines.get(&right_key).ok_or_else(|| {
            VoynichError::Normalization(format!(
                "planned comparison '{}' missing baseline for '{}'",
                cmp.comparison_id, right_key
            ))
        })?;
        witness_comparisons.push(compare_witness_baselines(
            &cmp.comparison_id,
            left,
            right,
            catalog,
        )?);
    }

    let mut normalization_sensitivity_notes = Vec::new();
    for wid in &spec.witness_ids {
        let cons_key = format!("{wid}@norm-eva-conservative-v1");
        let split_key = format!("{wid}@norm-eva-split-uncertain-space-v1");
        if let (Some(c), Some(s)) = (
            witness_baselines.get(&cons_key),
            witness_baselines.get(&split_key),
        ) {
            normalization_sensitivity_notes.push(format!(
                "{wid}: conservative confirmed_tokens={} (excluded_uncertain={}) vs split_uncertain_space confirmed_tokens={} (excluded_uncertain={})",
                c.total_confirmed_tokens,
                c.uncertainty_exclusions.total_excluded_tokens,
                s.total_confirmed_tokens,
                s.uncertainty_exclusions.total_excluded_tokens
            ));
        }
    }

    let corpus_limitations = build_corpus_scope_limitations(catalog, witness_line_coverage);

    let mut report = VoynichBaselineReport {
        schema_version: BASELINE_REPORT_SCHEMA_VERSION.into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        experiment_lock_digest: lock_digest,
        corpus_id: catalog.corpus_id.clone(),
        corpus_catalog_digest: catalog_digest,
        hypothesis_ids: spec.hypothesis_ids.clone(),
        hypothesis_registry_digest: hyp_digest,
        implementation_version: env!("CARGO_PKG_VERSION").to_string(),
        corpus_limitations,
        witness_baselines,
        witness_comparisons,
        normalization_sensitivity_notes,
        epistemic_disclaimer: "M7C baseline measurements describe transcription-level and normalization-level counts on a 6-folio software-validation fixture only. They do not evaluate hypothesis likelihoods, claim decipherment, or extrapolate to the full Voynich Manuscript.".into(),
        outcome_classification: OutcomeClassification::InsufficientEvidence,
        report_digest: String::new(),
    };
    report.report_digest = report.compute_digest()?;
    Ok(report)
}
