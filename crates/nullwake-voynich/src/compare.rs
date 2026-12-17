//! Cross-witness statistical comparisons preserving lineage, independence,
//! and normalization compatibility (M7C).

use std::collections::{BTreeMap, BTreeSet};

use nullwake_research::hash_json;
use serde::{Deserialize, Serialize};

use crate::baseline::WitnessBaselineMeasurement;
use crate::corpus::VoynichCorpusCatalog;
use crate::epistemic::MeasurementEvidentiaryStatus;
use crate::error::{Result, VoynichError};
use crate::folio::FolioId;
use crate::witness::{
    assess_witness_pair_independence, PairwiseIndependence, TranscriptionAlphabet,
    WitnessIndependenceAssessment,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolioLineCountComparison {
    pub folio_id: FolioId,
    pub left_lines: usize,
    pub right_lines: usize,
    pub line_count_differs: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WitnessComparisonResult {
    pub comparison_id: String,
    pub left_witness_id: String,
    pub right_witness_id: String,
    pub left_alphabet: TranscriptionAlphabet,
    pub right_alphabet: TranscriptionAlphabet,
    pub normalization_profile_id: String,
    pub normalization_profile_digest: String,
    pub independence: WitnessIndependenceAssessment,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corroboration_warning: Option<String>,
    pub folio_line_comparisons: Vec<FolioLineCountComparison>,
    pub confirmed_token_count_delta: i64,
    pub excluded_uncertain_token_count_delta: i64,
    pub shared_token_types: usize,
    pub left_only_token_types: usize,
    pub right_only_token_types: usize,
    pub shared_symbols: Vec<String>,
    pub left_only_symbols: Vec<String>,
    pub right_only_symbols: Vec<String>,
    pub token_length_count_deltas: BTreeMap<usize, i64>,
    pub evidentiary_status: MeasurementEvidentiaryStatus,
    pub comparison_digest: String,
}

pub(crate) fn alphabets_compatible_for_direct_comparison(
    left: &TranscriptionAlphabet,
    right: &TranscriptionAlphabet,
) -> bool {
    let is_eva_family = |a: &TranscriptionAlphabet| {
        matches!(
            a,
            TranscriptionAlphabet::Eva | TranscriptionAlphabet::EvaBasic
        )
    };
    left == right || (is_eva_family(left) && is_eva_family(right))
}

/// Compare two witness baseline measurements strictly under compatible alphabets,
/// identical normalization profile/digest, and preserved witness-lineage metadata.
pub fn compare_witness_baselines(
    comparison_id: impl Into<String>,
    left: &WitnessBaselineMeasurement,
    right: &WitnessBaselineMeasurement,
    catalog: &VoynichCorpusCatalog,
) -> Result<WitnessComparisonResult> {
    let comparison_id = comparison_id.into();
    if comparison_id.trim().is_empty() {
        return Err(VoynichError::Validation(
            "comparison_id cannot be empty".into(),
        ));
    }
    if left.profile_id != right.profile_id || left.profile_digest != right.profile_digest {
        return Err(VoynichError::Normalization(format!(
            "incompatible normalization profiles for comparison '{}': {}:{} vs {}:{}",
            comparison_id, left.witness_id, left.profile_id, right.witness_id, right.profile_id
        )));
    }
    if !alphabets_compatible_for_direct_comparison(&left.alphabet, &right.alphabet) {
        return Err(VoynichError::Normalization(format!(
            "incompatible transcription alphabets for comparison '{}': {} ({:?}) vs {} ({:?}) — explicit alphabet mapping required",
            comparison_id, left.witness_id, left.alphabet, right.witness_id, right.alphabet
        )));
    }
    let left_orders: BTreeSet<usize> = left.char_ngrams.keys().copied().collect();
    let right_orders: BTreeSet<usize> = right.char_ngrams.keys().copied().collect();
    if left_orders != right_orders {
        return Err(VoynichError::Validation(format!(
            "incompatible n-gram orders for comparison '{}': {:?} vs {:?}",
            comparison_id, left_orders, right_orders
        )));
    }

    let independence =
        assess_witness_pair_independence(&left.witness_id, &right.witness_id, &catalog.witnesses)?;

    let corroboration_warning = match independence.relation {
        PairwiseIndependence::Independent => None,
        PairwiseIndependence::Dependent => Some(
            "NON_INDEPENDENT_WITNESSES: agreement between derivative or shared-root witnesses does not constitute independent corroboration."
                .into(),
        ),
        PairwiseIndependence::Unknown => Some(
            "UNKNOWN_INDEPENDENCE: witness independence cannot be confirmed from recorded lineage; do not interpret agreement as independent corroboration."
                .into(),
        ),
    };

    let all_folios: BTreeSet<FolioId> = left
        .per_folio_line_counts
        .keys()
        .chain(right.per_folio_line_counts.keys())
        .cloned()
        .collect();
    let folio_line_comparisons = all_folios
        .into_iter()
        .map(|folio_id| {
            let ll = left
                .per_folio_line_counts
                .get(&folio_id)
                .copied()
                .unwrap_or(0);
            let rl = right
                .per_folio_line_counts
                .get(&folio_id)
                .copied()
                .unwrap_or(0);
            FolioLineCountComparison {
                folio_id,
                left_lines: ll,
                right_lines: rl,
                line_count_differs: ll != rl,
            }
        })
        .collect();

    let left_tokens: BTreeSet<&String> = left.token_frequencies.token_counts.keys().collect();
    let right_tokens: BTreeSet<&String> = right.token_frequencies.token_counts.keys().collect();
    let shared_token_types = left_tokens.intersection(&right_tokens).count();
    let left_only_token_types = left_tokens.difference(&right_tokens).count();
    let right_only_token_types = right_tokens.difference(&left_tokens).count();

    let left_syms: BTreeSet<String> = left
        .glyph_frequencies
        .total_counts
        .keys()
        .cloned()
        .collect();
    let right_syms: BTreeSet<String> = right
        .glyph_frequencies
        .total_counts
        .keys()
        .cloned()
        .collect();
    let shared_symbols: Vec<String> = left_syms.intersection(&right_syms).cloned().collect();
    let left_only_symbols: Vec<String> = left_syms.difference(&right_syms).cloned().collect();
    let right_only_symbols: Vec<String> = right_syms.difference(&left_syms).cloned().collect();

    let all_lengths: BTreeSet<usize> = left
        .token_lengths
        .length_histogram
        .keys()
        .chain(right.token_lengths.length_histogram.keys())
        .copied()
        .collect();
    let mut token_length_count_deltas = BTreeMap::new();
    for len in all_lengths {
        let lc = left
            .token_lengths
            .length_histogram
            .get(&len)
            .copied()
            .unwrap_or(0) as i64;
        let rc = right
            .token_lengths
            .length_histogram
            .get(&len)
            .copied()
            .unwrap_or(0) as i64;
        token_length_count_deltas.insert(len, lc - rc);
    }

    let mut result = WitnessComparisonResult {
        comparison_id,
        left_witness_id: left.witness_id.clone(),
        right_witness_id: right.witness_id.clone(),
        left_alphabet: left.alphabet.clone(),
        right_alphabet: right.alphabet.clone(),
        normalization_profile_id: left.profile_id.clone(),
        normalization_profile_digest: left.profile_digest.clone(),
        independence,
        corroboration_warning,
        folio_line_comparisons,
        confirmed_token_count_delta: (left.total_confirmed_tokens as i64)
            - (right.total_confirmed_tokens as i64),
        excluded_uncertain_token_count_delta: (left.uncertainty_exclusions.total_excluded_tokens
            as i64)
            - (right.uncertainty_exclusions.total_excluded_tokens as i64),
        shared_token_types,
        left_only_token_types,
        right_only_token_types,
        shared_symbols,
        left_only_symbols,
        right_only_symbols,
        token_length_count_deltas,
        evidentiary_status: MeasurementEvidentiaryStatus::AffectedByNormalization,
        comparison_digest: String::new(),
    };
    result.comparison_digest = hash_json(&result)?;
    Ok(result)
}
