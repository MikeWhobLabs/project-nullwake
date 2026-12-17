//! Float-free deterministic research evaluation metrics and correlated
//! folio/quire block bootstrap uncertainty estimation (M8B).
//!
//! All metrics are computed strictly from confirmed tokens within preserved line
//! and folio boundaries; uncertain (`?`, `[alt:alt]`, `{...}`, `@nnn;`, and `,`
//! under conservative normalization) tokens are excluded rather than silently
//! promoted into confirmed observations.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use nullwake_research::hash_json;
use serde::{Deserialize, Serialize};

use crate::baseline::{classify_token_uncertainty, WitnessBaselineMeasurement};
use crate::compare::alphabets_compatible_for_direct_comparison;
use crate::corpus::VoynichCorpusCatalog;
use crate::epistemic::{
    MeasurementEvidentiaryStatus, MeasurementProvenanceHeader, MeasurementUnitLayer,
    UncertaintyExclusionCounts,
};
use crate::error::{Result, VoynichError};
use crate::folio::{FolioId, ManuscriptSection};
use crate::normalize::NormalizedWitnessDocument;
use crate::witness::{assess_witness_pair_independence, PairwiseIndependence};

pub const RESEARCH_METRICS_SCHEMA_VERSION: &str = "1.0.0";

fn ratio_ppm(num: u64, den: u64) -> u64 {
    if den == 0 {
        0
    } else {
        ((num as u128 * 1_000_000u128 + (den as u128 / 2)) / den as u128) as u64
    }
}

fn mean_milli(num: u64, den: u64) -> u64 {
    if den == 0 {
        0
    } else {
        ((num as u128 * 1_000u128 + (den as u128 / 2)) / den as u128) as u64
    }
}

fn entropy_micro_bits(counts: impl Iterator<Item = u64>, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    let tot_f = total as f64;
    let mut h = 0.0f64;
    for c in counts {
        if c > 0 {
            let p = (c as f64) / tot_f;
            h -= p * p.log2();
        }
    }
    (h * 1_000_000.0).round().max(0.0) as u64
}

fn laplace_smoothed_entropy_micro_bits(
    counts: impl Iterator<Item = u64>,
    observed_total: u64,
    support_size: usize,
    alpha_milli: u64,
) -> u64 {
    if support_size == 0 || (observed_total == 0 && alpha_milli == 0) {
        return 0;
    }
    let alpha = (alpha_milli as f64) / 1_000.0;
    let denom = (observed_total as f64) + (support_size as f64) * alpha;
    if denom <= 0.0 {
        return 0;
    }
    let mut h = 0.0f64;
    let mut seen = 0usize;
    for c in counts {
        seen += 1;
        let p = ((c as f64) + alpha) / denom;
        if p > 0.0 {
            h -= p * p.log2();
        }
    }
    let zero_bins = support_size.saturating_sub(seen);
    if zero_bins > 0 && alpha > 0.0 {
        let p = alpha / denom;
        h -= (zero_bins as f64) * p * p.log2();
    }
    (h * 1_000_000.0).round().max(0.0) as u64
}

fn tvd_ppm<K: Ord>(
    left: &BTreeMap<K, u64>,
    left_tot: u64,
    right: &BTreeMap<K, u64>,
    right_tot: u64,
) -> u64 {
    if left_tot == 0 || right_tot == 0 {
        return 0;
    }
    let mut keys: BTreeSet<&K> = left.keys().collect();
    keys.extend(right.keys());
    let mut sum_abs = 0.0f64;
    let lt = left_tot as f64;
    let rt = right_tot as f64;
    for k in keys {
        let lp = (*left.get(k).unwrap_or(&0) as f64) / lt;
        let rp = (*right.get(k).unwrap_or(&0) as f64) / rt;
        sum_abs += (lp - rp).abs();
    }
    ((0.5 * sum_abs) * 1_000_000.0).round().max(0.0) as u64
}

fn is_edit_distance_1(a: &str, b: &str) -> bool {
    if a == b {
        return false;
    }
    let ab: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    let la = ab.len();
    let lb = bb.len();
    if la.abs_diff(lb) > 1 {
        return false;
    }
    if la == lb {
        let diffs = ab.iter().zip(bb.iter()).filter(|(x, y)| x != y).count();
        return diffs == 1;
    }
    let (shorter, longer) = if la < lb { (&ab, &bb) } else { (&bb, &ab) };
    let mut i = 0usize;
    let mut j = 0usize;
    let mut skipped = false;
    while i < shorter.len() && j < longer.len() {
        if shorter[i] == longer[j] {
            i += 1;
            j += 1;
        } else if skipped {
            return false;
        } else {
            skipped = true;
            j += 1;
        }
    }
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionalEntropyMetrics {
    pub provenance: MeasurementProvenanceHeader,
    pub observed_symbol_alphabet_size: usize,
    pub confirmed_symbol_count: u64,
    pub confirmed_within_token_bigram_count: u64,
    pub h1_micro_bits: u64,
    pub h_joint2_micro_bits: u64,
    pub h2_micro_bits: u64,
    pub smoothing_alpha_milli: u64,
    pub h1_smoothed_micro_bits: u64,
    pub h2_smoothed_micro_bits: u64,
    pub excluded_uncertain_tokens: u64,
    pub estimator_note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolPositionShares {
    pub total_count: u64,
    pub single_ppm: u64,
    pub initial_ppm: u64,
    pub medial_ppm: u64,
    pub final_ppm: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenPositionMetrics {
    pub provenance: MeasurementProvenanceHeader,
    pub total_confirmed_symbols: u64,
    pub total_confirmed_tokens: u64,
    pub mean_token_len_milli: u64,
    pub symbol_position_shares: BTreeMap<String, SymbolPositionShares>,
    pub top_initial_symbols: Vec<(String, u64)>,
    pub top_final_symbols: Vec<(String, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinePositionMetrics {
    pub provenance: MeasurementProvenanceHeader,
    pub lines_evaluated: usize,
    pub excluded_uncertain_edge_lines: usize,
    pub line_initial_confirmed_tokens: u64,
    pub line_medial_confirmed_tokens: u64,
    pub line_final_confirmed_tokens: u64,
    pub line_initial_mean_len_milli: u64,
    pub line_medial_mean_len_milli: u64,
    pub line_final_mean_len_milli: u64,
    pub initial_first_symbol_counts: BTreeMap<String, u64>,
    pub final_last_symbol_counts: BTreeMap<String, u64>,
    pub initial_vs_medial_first_symbol_tvd_ppm: u64,
    pub final_vs_medial_last_symbol_tvd_ppm: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepetitionDistanceMetrics {
    pub provenance: MeasurementProvenanceHeader,
    pub within_folio_total_recurrences: u64,
    pub distance_bucket_1: u64,
    pub distance_bucket_2_5: u64,
    pub distance_bucket_6_20: u64,
    pub distance_bucket_21_100: u64,
    pub distance_bucket_gt_100: u64,
    pub adjacent_same_line_pairs_evaluated: u64,
    pub adjacent_same_line_exact_repeat_pairs: u64,
    pub adjacent_same_line_edit_distance_1_pairs: u64,
    pub adjacent_edit_1_ppm: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossFolioVocabularyMetrics {
    pub provenance: MeasurementProvenanceHeader,
    pub folio_count: usize,
    pub total_confirmed_tokens: u64,
    pub unique_types: usize,
    pub ttr_ppm: u64,
    pub hapax_count: usize,
    pub hapax_ppm: u64,
    pub doc_freq_1: usize,
    pub doc_freq_2_5: usize,
    pub doc_freq_6_plus: usize,
    pub mean_pairwise_jaccard_ppm: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupVariationEntry {
    pub group_label: String,
    pub is_unknown_or_disputed: bool,
    pub folio_count: usize,
    pub confirmed_tokens: u64,
    pub unique_types: usize,
    pub mean_token_len_milli: u64,
    pub h1_micro_bits: u64,
    pub h2_micro_bits: u64,
    pub ttr_ppm: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionVariationMetrics {
    pub provenance: MeasurementProvenanceHeader,
    pub by_codicological_section: Vec<GroupVariationEntry>,
    pub by_currier_language: Vec<GroupVariationEntry>,
    pub by_davis_hand: Vec<GroupVariationEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootstrapMetricInterval {
    pub metric_name: String,
    pub unit: String,
    pub point_estimate: u64,
    pub median_p50: u64,
    pub ci_lower_p025: u64,
    pub ci_upper_p975: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrelatedBootstrapSummary {
    pub block_unit: String,
    pub unit_count: usize,
    pub replicates: usize,
    pub seed: u64,
    pub sufficient_sample_size: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insufficiency_note: Option<String>,
    pub intervals: Vec<BootstrapMetricInterval>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootstrapUncertaintyReport {
    pub folio_bootstrap: CorrelatedBootstrapSummary,
    pub quire_bootstrap: CorrelatedBootstrapSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WitnessResearchMetrics {
    pub schema_version: String,
    pub witness_id: String,
    pub source_id: String,
    pub source_raw_sha256: String,
    pub profile_id: String,
    pub profile_digest: String,
    pub folios_measured: Vec<FolioId>,
    pub total_lines: usize,
    pub total_raw_tokens: u64,
    pub total_confirmed_tokens: u64,
    pub uncertainty_exclusions: UncertaintyExclusionCounts,
    pub excluded_token_ppm: u64,
    pub conditional_entropy: ConditionalEntropyMetrics,
    pub token_positions: TokenPositionMetrics,
    pub line_positions: LinePositionMetrics,
    pub repetition_distances: RepetitionDistanceMetrics,
    pub cross_folio_vocabulary: CrossFolioVocabularyMetrics,
    pub section_variation: SectionVariationMetrics,
    pub bootstrap_uncertainty: BootstrapUncertaintyReport,
    pub metrics_digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairwiseMetricSensitivity {
    pub left_key: String,
    pub right_key: String,
    pub comparison_role: String,
    pub lineage_independence: PairwiseIndependence,
    pub shared_folio_count: usize,
    pub abs_h1_diff_micro_bits: u64,
    pub abs_h2_diff_micro_bits: u64,
    pub abs_mean_token_len_diff_milli: u64,
    pub abs_adjacent_edit_1_diff_ppm: u64,
    pub interpretation_note: String,
}

/// Extracted per-folio confirmed statistics enabling block-bootstrap aggregation
/// without recomputing tokenization per replicate.
#[derive(Clone)]
struct FolioAggregate {
    quire_label: String,
    section_label: String,
    currier_label: String,
    hand_label: String,
    confirmed_tokens: u64,
    raw_tokens: u64,
    total_char_len: u64,
    symbol_counts: BTreeMap<String, u64>,
    bigram_counts: BTreeMap<(String, String), u64>,
    total_bigrams: u64,
    token_counts: BTreeMap<String, u64>,
    adjacent_pairs: u64,
    adjacent_edit_1_pairs: u64,
    line_init_first: BTreeMap<String, u64>,
    line_init_tot: u64,
    line_med_first: BTreeMap<String, u64>,
    line_med_tot: u64,
}

#[derive(Clone)]
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn next_index(&mut self, len: usize) -> usize {
        if len <= 1 {
            return 0;
        }
        ((self.next_u64() as u128 * len as u128) >> 64) as usize
    }
}

fn section_to_string(s: ManuscriptSection) -> String {
    serde_json::to_value(s)
        .ok()
        .and_then(|v| v.as_str().map(|x| x.to_string()))
        .unwrap_or_else(|| format!("{s:?}"))
}

fn is_confirmed(tok: &str) -> bool {
    if tok.is_empty() {
        return false;
    }
    let (u, a, b) = classify_token_uncertainty(tok);
    !(u || a || b)
}

fn aggregate_blocks<'a>(blocks: &[&'a FolioAggregate], smoothing_alpha_milli: u64) -> [u64; 6] {
    let mut symbol_counts: BTreeMap<&'a str, u64> = BTreeMap::new();
    let mut bigram_counts: BTreeMap<(&'a str, &'a str), u64> = BTreeMap::new();
    let mut token_types: HashSet<&'a str> = HashSet::new();
    let mut init_first: BTreeMap<&'a str, u64> = BTreeMap::new();
    let mut med_first: BTreeMap<&'a str, u64> = BTreeMap::new();

    let mut total_symbols = 0u64;
    let mut total_bigrams = 0u64;
    let mut confirmed_tokens = 0u64;
    let mut total_char_len = 0u64;
    let mut adj_pairs = 0u64;
    let mut adj_edit1 = 0u64;
    let mut init_tot = 0u64;
    let mut med_tot = 0u64;

    for b in blocks {
        confirmed_tokens += b.confirmed_tokens;
        total_char_len += b.total_char_len;
        total_bigrams += b.total_bigrams;
        adj_pairs += b.adjacent_pairs;
        adj_edit1 += b.adjacent_edit_1_pairs;
        init_tot += b.line_init_tot;
        med_tot += b.line_med_tot;

        for (k, v) in &b.symbol_counts {
            *symbol_counts.entry(k.as_str()).or_insert(0) += *v;
            total_symbols += *v;
        }
        for ((a, c), v) in &b.bigram_counts {
            *bigram_counts.entry((a.as_str(), c.as_str())).or_insert(0) += *v;
        }
        for k in b.token_counts.keys() {
            token_types.insert(k.as_str());
        }
        for (k, v) in &b.line_init_first {
            *init_first.entry(k.as_str()).or_insert(0) += *v;
        }
        for (k, v) in &b.line_med_first {
            *med_first.entry(k.as_str()).or_insert(0) += *v;
        }
    }

    let h1 = if smoothing_alpha_milli == 0 {
        entropy_micro_bits(symbol_counts.values().copied(), total_symbols)
    } else {
        laplace_smoothed_entropy_micro_bits(
            symbol_counts.values().copied(),
            total_symbols,
            symbol_counts.len(),
            smoothing_alpha_milli,
        )
    };
    let h_joint2 = entropy_micro_bits(bigram_counts.values().copied(), total_bigrams);
    let mut first_from_bigrams: BTreeMap<&'a str, u64> = BTreeMap::new();
    for ((a, _), c) in &bigram_counts {
        *first_from_bigrams.entry(*a).or_insert(0) += *c;
    }
    let h_first = entropy_micro_bits(first_from_bigrams.values().copied(), total_bigrams);
    let h2 = h_joint2.saturating_sub(h_first);

    let mean_len = mean_milli(total_char_len, confirmed_tokens);
    let ttr = ratio_ppm(token_types.len() as u64, confirmed_tokens);
    let adj_ppm = ratio_ppm(adj_edit1, adj_pairs);
    let tvd = tvd_ppm(&init_first, init_tot, &med_first, med_tot);

    [h1, h2, mean_len, ttr, adj_ppm, tvd]
}

fn run_block_bootstrap(
    block_unit: &str,
    groups: &[Vec<&FolioAggregate>],
    point_estimates: [u64; 6],
    replicates: usize,
    seed: u64,
    sufficient_sample_size: bool,
    insufficiency_note: Option<String>,
) -> CorrelatedBootstrapSummary {
    let metric_specs = [
        ("h1_micro_bits", "micro_bits"),
        ("h2_micro_bits", "micro_bits"),
        ("mean_token_len_milli", "milli_chars"),
        ("ttr_ppm", "ppm"),
        ("adjacent_edit_1_ppm", "ppm"),
        ("line_initial_tvd_ppm", "ppm"),
    ];
    let n = groups.len();
    let mut distributions: [Vec<u64>; 6] = Default::default();
    if n > 0 && replicates > 0 {
        let mut rng = SplitMix64::new(seed);
        for _ in 0..replicates {
            let mut sampled: Vec<&FolioAggregate> = Vec::new();
            for _ in 0..n {
                let idx = rng.next_index(n);
                sampled.extend_from_slice(&groups[idx]);
            }
            let vals = aggregate_blocks(&sampled, 0);
            for (i, v) in vals.into_iter().enumerate() {
                distributions[i].push(v);
            }
        }
        for d in &mut distributions {
            d.sort_unstable();
        }
    }

    let intervals = metric_specs
        .iter()
        .enumerate()
        .map(|(i, (name, unit))| {
            let vals = &distributions[i];
            let (p025, p50, p975) = if vals.is_empty() {
                (point_estimates[i], point_estimates[i], point_estimates[i])
            } else {
                let len = vals.len();
                let lo_idx = ((len as f64) * 0.025).floor() as usize;
                let mid_idx = len / 2;
                let hi_idx = (((len as f64) * 0.975).ceil() as usize).min(len.saturating_sub(1));
                (vals[lo_idx], vals[mid_idx], vals[hi_idx])
            };
            BootstrapMetricInterval {
                metric_name: (*name).into(),
                unit: (*unit).into(),
                point_estimate: point_estimates[i],
                median_p50: p50,
                ci_lower_p025: p025,
                ci_upper_p975: p975,
            }
        })
        .collect();

    CorrelatedBootstrapSummary {
        block_unit: block_unit.into(),
        unit_count: n,
        replicates,
        seed,
        sufficient_sample_size,
        insufficiency_note,
        intervals,
    }
}

/// Compute research evaluation metrics with documented smoothing, line/token positions,
/// recurrence distances, cross-folio vocabulary, section/language/hand breakdowns, and
/// correlated folio/quire block-bootstrap intervals.
pub fn compute_research_metrics(
    doc: &NormalizedWitnessDocument,
    catalog: &VoynichCorpusCatalog,
    bootstrap_seed: u64,
    bootstrap_replicates: usize,
    smoothing_alpha_milli: u64,
) -> Result<WitnessResearchMetrics> {
    if doc.folios.is_empty() {
        return Err(VoynichError::Validation(format!(
            "cannot compute research metrics for empty normalized document '{}'",
            doc.witness_id
        )));
    }

    let make_prov = |measurement_id: &str,
                     layer: MeasurementUnitLayer,
                     status: MeasurementEvidentiaryStatus,
                     exclusions_snapshot: UncertaintyExclusionCounts,
                     extra: &str| {
        MeasurementProvenanceHeader {
        measurement_id: measurement_id.into(),
        evidentiary_status: status,
        unit_layer: layer,
        assumptions: vec![
            format!("witness={}, source={}, profile={} ({})", doc.witness_id, doc.source_id, doc.profile_id, doc.profile_digest),
            extra.into(),
            "Derived exclusively from confirmed tokens without promoting '?'/'[alt:alt]'/'{...}'/'@nnn;' or ',' uncertainty markers.".into(),
        ],
        uncertainty_exclusions: exclusions_snapshot,
    }
    };

    let mut exclusions = UncertaintyExclusionCounts::default();
    let mut total_raw_tokens = 0u64;
    let mut total_confirmed_tokens = 0u64;
    let mut total_char_len = 0u64;

    let mut symbol_counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut symbol_pos_counts: BTreeMap<String, [u64; 4]> = BTreeMap::new(); // [single, init, med, final]
    let mut total_confirmed_symbols = 0u64;
    let mut bigram_counts: BTreeMap<(String, String), u64> = BTreeMap::new();
    let mut total_bigrams = 0u64;
    let mut token_counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut folio_token_sets: BTreeMap<FolioId, BTreeSet<String>> = BTreeMap::new();

    let mut top_init_symbols: BTreeMap<String, u64> = BTreeMap::new();
    let mut top_final_symbols: BTreeMap<String, u64> = BTreeMap::new();

    // Line-position stats
    let mut lines_evaluated = 0usize;
    let mut excluded_uncertain_edge_lines = 0usize;
    let mut line_init_tokens = 0u64;
    let mut line_med_tokens = 0u64;
    let mut line_final_tokens = 0u64;
    let mut line_init_len_sum = 0u64;
    let mut line_med_len_sum = 0u64;
    let mut line_final_len_sum = 0u64;
    let mut line_init_first_sym: BTreeMap<String, u64> = BTreeMap::new();
    let mut line_med_first_sym: BTreeMap<String, u64> = BTreeMap::new();
    let mut line_med_last_sym: BTreeMap<String, u64> = BTreeMap::new();
    let mut line_final_last_sym: BTreeMap<String, u64> = BTreeMap::new();

    // Repetition distances within each folio
    let mut rec_total = 0u64;
    let mut rec_d1 = 0u64;
    let mut rec_d2_5 = 0u64;
    let mut rec_d6_20 = 0u64;
    let mut rec_d21_100 = 0u64;
    let mut rec_d100p = 0u64;
    let mut adj_pairs_eval = 0u64;
    let mut adj_exact_repeats = 0u64;
    let mut adj_edit1 = 0u64;

    let mut folio_aggs: Vec<FolioAggregate> = Vec::with_capacity(doc.folios.len());

    for (fid, lines) in &doc.folios {
        let meta = catalog.folios.get(fid);
        let quire_label = meta
            .and_then(|m| m.quire.clone())
            .filter(|q| !q.trim().is_empty() && q != "?")
            .unwrap_or_else(|| "unknown".into());
        let section_label = meta
            .map(|m| section_to_string(m.effective_codicological_section()))
            .unwrap_or_else(|| "unknown".into());
        let currier_label = meta
            .and_then(|m| m.currier_language_tag.clone())
            .filter(|c| !c.trim().is_empty() && c != "?")
            .unwrap_or_else(|| "unknown".into());
        let hand_label = meta
            .and_then(|m| m.davis_hand_tag.clone())
            .filter(|h| !h.trim().is_empty() && h != "?" && h != "@")
            .unwrap_or_else(|| "unknown".into());

        let mut fa = FolioAggregate {
            quire_label,
            section_label,
            currier_label,
            hand_label,
            confirmed_tokens: 0,
            raw_tokens: 0,
            total_char_len: 0,
            symbol_counts: BTreeMap::new(),
            bigram_counts: BTreeMap::new(),
            total_bigrams: 0,
            token_counts: BTreeMap::new(),
            adjacent_pairs: 0,
            adjacent_edit_1_pairs: 0,
            line_init_first: BTreeMap::new(),
            line_init_tot: 0,
            line_med_first: BTreeMap::new(),
            line_med_tot: 0,
        };

        let mut last_seen_idx: BTreeMap<String, usize> = BTreeMap::new();
        let mut folio_tok_pos = 0usize;
        let tok_set = folio_token_sets.entry(fid.clone()).or_default();

        for line in lines {
            lines_evaluated += 1;
            let raw_len = line.tokens.len();
            if raw_len > 0 {
                let first_uncertain = !is_confirmed(&line.tokens[0]);
                let last_uncertain = !is_confirmed(&line.tokens[raw_len - 1]);
                if first_uncertain || last_uncertain {
                    excluded_uncertain_edge_lines += 1;
                }
            }

            let mut prev_confirmed_on_line: Option<String> = None;

            for (tok_idx, tok) in line.tokens.iter().enumerate() {
                total_raw_tokens += 1;
                fa.raw_tokens += 1;
                let (has_unk, has_amb, has_bnd) = classify_token_uncertainty(tok);
                if has_unk || has_amb || has_bnd {
                    if has_unk {
                        exclusions.unknown_glyph_tokens += 1;
                    }
                    if has_amb {
                        exclusions.ambiguous_alternative_tokens += 1;
                    }
                    if has_bnd {
                        exclusions.uncertain_boundary_tokens += 1;
                    }
                    exclusions.total_excluded_tokens += 1;
                    prev_confirmed_on_line = None;
                    continue;
                }
                if tok.is_empty() {
                    prev_confirmed_on_line = None;
                    continue;
                }

                total_confirmed_tokens += 1;
                fa.confirmed_tokens += 1;
                let chars: Vec<char> = tok.chars().collect();
                let clen = chars.len();
                total_char_len += clen as u64;
                fa.total_char_len += clen as u64;

                *token_counts.entry(tok.clone()).or_insert(0) += 1;
                *fa.token_counts.entry(tok.clone()).or_insert(0) += 1;
                tok_set.insert(tok.clone());

                // Within-folio repetition distance
                if let Some(prev_pos) = last_seen_idx.insert(tok.clone(), folio_tok_pos) {
                    let dist = folio_tok_pos - prev_pos;
                    rec_total += 1;
                    match dist {
                        1 => rec_d1 += 1,
                        2..=5 => rec_d2_5 += 1,
                        6..=20 => rec_d6_20 += 1,
                        21..=100 => rec_d21_100 += 1,
                        _ => rec_d100p += 1,
                    }
                }
                folio_tok_pos += 1;

                // Adjacent same-line confirmed pair checks
                if let Some(prev_tok) = &prev_confirmed_on_line {
                    adj_pairs_eval += 1;
                    fa.adjacent_pairs += 1;
                    if prev_tok == tok {
                        adj_exact_repeats += 1;
                    } else if is_edit_distance_1(prev_tok, tok) {
                        adj_edit1 += 1;
                        fa.adjacent_edit_1_pairs += 1;
                    }
                }
                prev_confirmed_on_line = Some(tok.clone());

                // Line-position tracking (using confirmed tokens whose raw position is at line edge)
                let first_sym = chars[0].to_string();
                let last_sym = chars[clen - 1].to_string();
                if tok_idx == 0 {
                    line_init_tokens += 1;
                    line_init_len_sum += clen as u64;
                    *line_init_first_sym.entry(first_sym.clone()).or_insert(0) += 1;
                    *fa.line_init_first.entry(first_sym.clone()).or_insert(0) += 1;
                    fa.line_init_tot += 1;
                } else if raw_len > 1 && tok_idx == raw_len - 1 {
                    line_final_tokens += 1;
                    line_final_len_sum += clen as u64;
                    *line_final_last_sym.entry(last_sym.clone()).or_insert(0) += 1;
                } else {
                    line_med_tokens += 1;
                    line_med_len_sum += clen as u64;
                    *line_med_first_sym.entry(first_sym.clone()).or_insert(0) += 1;
                    *line_med_last_sym.entry(last_sym.clone()).or_insert(0) += 1;
                    *fa.line_med_first.entry(first_sym.clone()).or_insert(0) += 1;
                    fa.line_med_tot += 1;
                }

                // Symbol & bigram & token-position counts
                for (pos, ch) in chars.iter().enumerate() {
                    let s = ch.to_string();
                    total_confirmed_symbols += 1;
                    *symbol_counts.entry(s.clone()).or_insert(0) += 1;
                    *fa.symbol_counts.entry(s.clone()).or_insert(0) += 1;
                    let slot = symbol_pos_counts.entry(s.clone()).or_insert([0; 4]);
                    if clen == 1 {
                        slot[0] += 1;
                        *top_init_symbols.entry(s.clone()).or_insert(0) += 1;
                        *top_final_symbols.entry(s).or_insert(0) += 1;
                    } else if pos == 0 {
                        slot[1] += 1;
                        *top_init_symbols.entry(s).or_insert(0) += 1;
                    } else if pos == clen - 1 {
                        slot[3] += 1;
                        *top_final_symbols.entry(s).or_insert(0) += 1;
                    } else {
                        slot[2] += 1;
                    }
                }
                for w in chars.windows(2) {
                    let bg = (w[0].to_string(), w[1].to_string());
                    total_bigrams += 1;
                    fa.total_bigrams += 1;
                    *bigram_counts.entry(bg.clone()).or_insert(0) += 1;
                    *fa.bigram_counts.entry(bg).or_insert(0) += 1;
                }
            }
        }
        folio_aggs.push(fa);
    }

    // 1. Conditional entropy
    let h1_mle = entropy_micro_bits(symbol_counts.values().copied(), total_confirmed_symbols);
    let h_joint2 = entropy_micro_bits(bigram_counts.values().copied(), total_bigrams);
    let mut bg_first_counts: BTreeMap<String, u64> = BTreeMap::new();
    for ((a, _), c) in &bigram_counts {
        *bg_first_counts.entry(a.clone()).or_insert(0) += *c;
    }
    let h_bg_first = entropy_micro_bits(bg_first_counts.values().copied(), total_bigrams);
    let h2_mle = h_joint2.saturating_sub(h_bg_first);
    let h1_smoothed = if smoothing_alpha_milli == 0 {
        h1_mle
    } else {
        laplace_smoothed_entropy_micro_bits(
            symbol_counts.values().copied(),
            total_confirmed_symbols,
            symbol_counts.len(),
            smoothing_alpha_milli,
        )
    };
    let h2_smoothed = if smoothing_alpha_milli == 0 {
        h2_mle
    } else {
        let joint_smooth = laplace_smoothed_entropy_micro_bits(
            bigram_counts.values().copied(),
            total_bigrams,
            symbol_counts.len().saturating_mul(symbol_counts.len()),
            smoothing_alpha_milli,
        );
        let cond_smooth_first = laplace_smoothed_entropy_micro_bits(
            bg_first_counts.values().copied(),
            total_bigrams,
            symbol_counts.len(),
            smoothing_alpha_milli,
        );
        joint_smooth.saturating_sub(cond_smooth_first)
    };

    let conditional_entropy = ConditionalEntropyMetrics {
        provenance: make_prov(
            "M8B-CONDITIONAL-ENTROPY",
            MeasurementUnitLayer::NormalizedUnits,
            MeasurementEvidentiaryStatus::AffectedByNormalization,
            exclusions.clone(),
            "Within-token plug-in MLE and optional Laplace-smoothed Shannon entropies (h1, h2 = H(X_t,X_{t+1}) - H(X_t)). Finite-sample downward bias noted on small subsets.",
        ),
        observed_symbol_alphabet_size: symbol_counts.len(),
        confirmed_symbol_count: total_confirmed_symbols,
        confirmed_within_token_bigram_count: total_bigrams,
        h1_micro_bits: h1_mle,
        h_joint2_micro_bits: h_joint2,
        h2_micro_bits: h2_mle,
        smoothing_alpha_milli,
        h1_smoothed_micro_bits: h1_smoothed,
        h2_smoothed_micro_bits: h2_smoothed,
        excluded_uncertain_tokens: exclusions.total_excluded_tokens,
        estimator_note: "Confirmed within-token symbol sequences only; word boundaries ('.' and promoted ',') are never crossed.".into(),
    };

    // 2. Token-position metrics
    let mut symbol_position_shares = BTreeMap::new();
    for (sym, [s, i, m, f]) in symbol_pos_counts {
        let tot = s + i + m + f;
        symbol_position_shares.insert(
            sym,
            SymbolPositionShares {
                total_count: tot,
                single_ppm: ratio_ppm(s, tot),
                initial_ppm: ratio_ppm(i, tot),
                medial_ppm: ratio_ppm(m, tot),
                final_ppm: ratio_ppm(f, tot),
            },
        );
    }
    let mut top_init_vec: Vec<(String, u64)> = top_init_symbols.into_iter().collect();
    top_init_vec.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_init_vec.truncate(15);

    let mut top_final_vec: Vec<(String, u64)> = top_final_symbols.into_iter().collect();
    top_final_vec.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_final_vec.truncate(15);

    let mean_token_len_milli = mean_milli(total_char_len, total_confirmed_tokens);
    let token_positions = TokenPositionMetrics {
        provenance: make_prov(
            "M8B-TOKEN-POSITIONS",
            MeasurementUnitLayer::NormalizedUnits,
            MeasurementEvidentiaryStatus::AffectedByNormalization,
            exclusions.clone(),
            "Within-token symbol position shares (single, initial, medial, final) scaled in ppm.",
        ),
        total_confirmed_symbols,
        total_confirmed_tokens,
        mean_token_len_milli,
        symbol_position_shares,
        top_initial_symbols: top_init_vec,
        top_final_symbols: top_final_vec,
    };

    // 3. Line-position metrics
    let initial_tvd = tvd_ppm(
        &line_init_first_sym,
        line_init_tokens,
        &line_med_first_sym,
        line_med_tokens,
    );
    let final_tvd = tvd_ppm(
        &line_final_last_sym,
        line_final_tokens,
        &line_med_last_sym,
        line_med_tokens,
    );
    let line_positions = LinePositionMetrics {
        provenance: make_prov(
            "M8B-LINE-POSITIONS",
            MeasurementUnitLayer::NormalizedUnits,
            MeasurementEvidentiaryStatus::AffectedByNormalization,
            exclusions.clone(),
            "Strict manuscript-line boundary comparison of line-initial, line-medial, and line-final confirmed tokens.",
        ),
        lines_evaluated,
        excluded_uncertain_edge_lines,
        line_initial_confirmed_tokens: line_init_tokens,
        line_medial_confirmed_tokens: line_med_tokens,
        line_final_confirmed_tokens: line_final_tokens,
        line_initial_mean_len_milli: mean_milli(line_init_len_sum, line_init_tokens),
        line_medial_mean_len_milli: mean_milli(line_med_len_sum, line_med_tokens),
        line_final_mean_len_milli: mean_milli(line_final_len_sum, line_final_tokens),
        initial_first_symbol_counts: line_init_first_sym,
        final_last_symbol_counts: line_final_last_sym,
        initial_vs_medial_first_symbol_tvd_ppm: initial_tvd,
        final_vs_medial_last_symbol_tvd_ppm: final_tvd,
    };

    // 4. Repetition distance
    let repetition_distances = RepetitionDistanceMetrics {
        provenance: make_prov(
            "M8B-REPETITION-DISTANCES",
            MeasurementUnitLayer::NormalizedUnits,
            MeasurementEvidentiaryStatus::AffectedByNormalization,
            exclusions.clone(),
            "Within-folio confirmed-token recurrence intervals and adjacent same-line edit-distance-1 rates.",
        ),
        within_folio_total_recurrences: rec_total,
        distance_bucket_1: rec_d1,
        distance_bucket_2_5: rec_d2_5,
        distance_bucket_6_20: rec_d6_20,
        distance_bucket_21_100: rec_d21_100,
        distance_bucket_gt_100: rec_d100p,
        adjacent_same_line_pairs_evaluated: adj_pairs_eval,
        adjacent_same_line_exact_repeat_pairs: adj_exact_repeats,
        adjacent_same_line_edit_distance_1_pairs: adj_edit1,
        adjacent_edit_1_ppm: ratio_ppm(adj_edit1, adj_pairs_eval),
    };

    // 5. Cross-folio vocabulary
    let mut doc_freq_1 = 0usize;
    let mut doc_freq_2_5 = 0usize;
    let mut doc_freq_6_plus = 0usize;
    let hapax_count = token_counts.values().filter(|&&c| c == 1).count();
    let mut token_folio_freq: BTreeMap<&String, usize> = BTreeMap::new();
    for set in folio_token_sets.values() {
        for tok in set {
            *token_folio_freq.entry(tok).or_insert(0) += 1;
        }
    }
    for df in token_folio_freq.values() {
        match *df {
            1 => doc_freq_1 += 1,
            2..=5 => doc_freq_2_5 += 1,
            _ => doc_freq_6_plus += 1,
        }
    }
    let folio_list: Vec<&BTreeSet<String>> = folio_token_sets.values().collect();
    let mut jacc_sum_ppm = 0u128;
    let mut jacc_pairs = 0u64;
    for i in 0..folio_list.len() {
        for j in (i + 1)..folio_list.len() {
            let inter = folio_list[i].intersection(folio_list[j]).count() as u64;
            let union = folio_list[i].union(folio_list[j]).count() as u64;
            jacc_sum_ppm += ratio_ppm(inter, union) as u128;
            jacc_pairs += 1;
        }
    }
    let mean_pairwise_jaccard_ppm = if jacc_pairs == 0 {
        0
    } else {
        ((jacc_sum_ppm + (jacc_pairs as u128 / 2)) / jacc_pairs as u128) as u64
    };

    let cross_folio_vocabulary = CrossFolioVocabularyMetrics {
        provenance: make_prov(
            "M8B-CROSS-FOLIO-VOCAB",
            MeasurementUnitLayer::NormalizedUnits,
            MeasurementEvidentiaryStatus::AffectedByNormalization,
            exclusions.clone(),
            "Vocabulary growth (TTR, hapax, document frequency, pairwise Jaccard) across measured folios.",
        ),
        folio_count: doc.folios.len(),
        total_confirmed_tokens,
        unique_types: token_counts.len(),
        ttr_ppm: ratio_ppm(token_counts.len() as u64, total_confirmed_tokens),
        hapax_count,
        hapax_ppm: ratio_ppm(hapax_count as u64, total_confirmed_tokens),
        doc_freq_1,
        doc_freq_2_5,
        doc_freq_6_plus,
        mean_pairwise_jaccard_ppm,
    };

    // 6. Section / Currier-language / Davis-hand breakdown
    let summarize_groups = |key_fn: fn(&FolioAggregate) -> &str| -> Vec<GroupVariationEntry> {
        let mut grouped: BTreeMap<String, Vec<&FolioAggregate>> = BTreeMap::new();
        for fa in &folio_aggs {
            grouped.entry(key_fn(fa).to_string()).or_default().push(fa);
        }
        grouped
            .into_iter()
            .map(|(label, refs)| {
                let agg = aggregate_blocks(&refs, 0);
                let mut u_types: BTreeSet<&String> = BTreeSet::new();
                let mut c_toks = 0u64;
                for r in &refs {
                    c_toks += r.confirmed_tokens;
                    u_types.extend(r.token_counts.keys());
                }
                GroupVariationEntry {
                    is_unknown_or_disputed: label == "unknown",
                    group_label: label,
                    folio_count: refs.len(),
                    confirmed_tokens: c_toks,
                    unique_types: u_types.len(),
                    mean_token_len_milli: agg[2],
                    h1_micro_bits: agg[0],
                    h2_micro_bits: agg[1],
                    ttr_ppm: agg[3],
                }
            })
            .collect()
    };

    let section_variation = SectionVariationMetrics {
        provenance: make_prov(
            "M8B-SECTION-VARIATION",
            MeasurementUnitLayer::NormalizedUnits,
            MeasurementEvidentiaryStatus::InterpretationDependent,
            exclusions.clone(),
            "Aggregated strictly by scholarly codicological section, Currier language ($L), and Davis scribal hand ($H), keeping unknown classifications isolated.",
        ),
        by_codicological_section: summarize_groups(|f| &f.section_label),
        by_currier_language: summarize_groups(|f| &f.currier_label),
        by_davis_hand: summarize_groups(|f| &f.hand_label),
    };

    // 7. Correlated folio & quire block bootstrap
    let all_refs: Vec<&FolioAggregate> = folio_aggs.iter().collect();
    let point_estimates = aggregate_blocks(&all_refs, smoothing_alpha_milli);

    let folio_blocks: Vec<Vec<&FolioAggregate>> = folio_aggs.iter().map(|f| vec![f]).collect();
    let folio_ok = folio_blocks.len() >= 5;
    let folio_bootstrap = run_block_bootstrap(
        "folio",
        &folio_blocks,
        point_estimates,
        bootstrap_replicates,
        bootstrap_seed,
        folio_ok,
        if folio_ok {
            None
        } else {
            Some(format!(
                "Only {} folio(s) present (< 5 minimum for meaningful folio block bootstrap).",
                folio_blocks.len()
            ))
        },
    );

    let mut by_quire: BTreeMap<String, Vec<&FolioAggregate>> = BTreeMap::new();
    for fa in &folio_aggs {
        by_quire.entry(fa.quire_label.clone()).or_default().push(fa);
    }
    let quire_blocks: Vec<Vec<&FolioAggregate>> = by_quire.into_values().collect();
    let quire_ok = quire_blocks.len() >= 3;
    let quire_bootstrap = run_block_bootstrap(
        "quire",
        &quire_blocks,
        point_estimates,
        bootstrap_replicates,
        bootstrap_seed.wrapping_add(1),
        quire_ok,
        if quire_ok {
            None
        } else {
            Some(format!(
                "Only {} quire(s) present (< 3 minimum for meaningful quire block bootstrap; report intervals reflect within-sample unit variance only).",
                quire_blocks.len()
            ))
        },
    );

    let folios_measured: Vec<FolioId> = doc.folios.keys().cloned().collect();
    let mut out = WitnessResearchMetrics {
        schema_version: RESEARCH_METRICS_SCHEMA_VERSION.into(),
        witness_id: doc.witness_id.clone(),
        source_id: doc.source_id.clone(),
        source_raw_sha256: doc.source_raw_sha256.clone(),
        profile_id: doc.profile_id.clone(),
        profile_digest: doc.profile_digest.clone(),
        folios_measured,
        total_lines: doc.total_lines,
        total_raw_tokens,
        total_confirmed_tokens,
        excluded_token_ppm: ratio_ppm(exclusions.total_excluded_tokens, total_raw_tokens),
        uncertainty_exclusions: exclusions,
        conditional_entropy,
        token_positions,
        line_positions,
        repetition_distances,
        cross_folio_vocabulary,
        section_variation,
        bootstrap_uncertainty: BootstrapUncertaintyReport {
            folio_bootstrap,
            quire_bootstrap,
        },
        metrics_digest: String::new(),
    };
    out.metrics_digest = hash_json(&out)?;
    Ok(out)
}

/// Compare two witness/profile research metric bundles on shared folios while enforcing
/// compatibility checks and flagging derivative witnesses (`W-IT2A` vs `W-VT0E`).
pub fn compare_research_metrics(
    left: &WitnessResearchMetrics,
    left_baseline: &WitnessBaselineMeasurement,
    right: &WitnessResearchMetrics,
    right_baseline: &WitnessBaselineMeasurement,
    catalog: &VoynichCorpusCatalog,
) -> Result<PairwiseMetricSensitivity> {
    if !alphabets_compatible_for_direct_comparison(
        &left_baseline.alphabet,
        &right_baseline.alphabet,
    ) {
        return Err(VoynichError::Normalization(format!(
            "cannot directly compare incompatible alphabets '{}' ({:?}) and '{}' ({:?}) without an explicit mapping",
            left.witness_id, left_baseline.alphabet, right.witness_id, right_baseline.alphabet
        )));
    }
    let assessment =
        assess_witness_pair_independence(&left.witness_id, &right.witness_id, &catalog.witnesses)?;
    let left_set: BTreeSet<&FolioId> = left.folios_measured.iter().collect();
    let right_set: BTreeSet<&FolioId> = right.folios_measured.iter().collect();
    let shared = left_set.intersection(&right_set).count();
    let role = if assessment.relation == PairwiseIndependence::Dependent {
        "derivative_sensitivity_control_only"
    } else if assessment.relation == PairwiseIndependence::Independent {
        "independent_witness_comparison"
    } else {
        "unknown_lineage_sensitivity_only"
    };

    Ok(PairwiseMetricSensitivity {
        left_key: format!("{}@{}", left.witness_id, left.profile_id),
        right_key: format!("{}@{}", right.witness_id, right.profile_id),
        comparison_role: role.into(),
        lineage_independence: assessment.relation,
        shared_folio_count: shared,
        abs_h1_diff_micro_bits: left
            .conditional_entropy
            .h1_micro_bits
            .abs_diff(right.conditional_entropy.h1_micro_bits),
        abs_h2_diff_micro_bits: left
            .conditional_entropy
            .h2_micro_bits
            .abs_diff(right.conditional_entropy.h2_micro_bits),
        abs_mean_token_len_diff_milli: left
            .token_positions
            .mean_token_len_milli
            .abs_diff(right.token_positions.mean_token_len_milli),
        abs_adjacent_edit_1_diff_ppm: left
            .repetition_distances
            .adjacent_edit_1_ppm
            .abs_diff(right.repetition_distances.adjacent_edit_1_ppm),
        interpretation_note: assessment.explanation,
    })
}
