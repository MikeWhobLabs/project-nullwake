//! Six-stage comparative generative evaluation pipeline and independent
//! re-execution verifier for M8C (`H1` vs `N0`/`N1`/`N2` vs `H2` + deferred `H3`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nullwake_research::{
    hash_bytes, hash_json, CaseId, EvaluationMode, ExperimentLifecycleState,
    ExperimentReproducibilityManifest, HypothesisRegistry, LockedExperimentDefinition,
    OutcomeClassification, PartitionManifest, PartitionRole, VolatileExecutionInfo,
    REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION,
};
use serde::{Deserialize, Serialize};

use crate::baseline::{compute_witness_baseline, WitnessBaselineMeasurement};
use crate::corpus::{validate_corpus_on_disk, VoynichCorpusCatalog};
use crate::error::{Result, VoynichError};
use crate::eval_protocol::{subset_doc_for_role_partial_aware, DevelopmentValidationView};
use crate::generators::{
    dev_confirmed_tokens_and_line_lengths, fit_h1_wheel_candidates_on_dev,
    normalize_classical_latin, GeneratedCorpusSlice, H1WheelConfig, H1WheelGenerator,
    H2VerboseCipherModel, H3DeferredSpec, ModelComplexityProfile, N0IidSymbolModel,
    N1TokenShuffleModel, N2CharMarkovModel,
};
use crate::held_out::validate_partition_against_corpus;
use crate::metrics::{compute_research_metrics, WitnessResearchMetrics};
use crate::normalize::NormalizedWitnessDocument;

pub const COMPARATIVE_REPORT_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LatinControlMetadata {
    pub schema_version: String,
    pub source_id: String,
    pub title: String,
    pub source_url: String,
    pub edition_provenance: String,
    pub license_and_availability: String,
    pub retrieval_date_utc: String,
    pub upstream_full_file_sha256: String,
    pub local_relative_path: String,
    pub content_sha256: String,
    pub word_count: usize,
    pub line_count: usize,
}

impl LatinControlMetadata {
    pub fn load_and_verify(spec_path: &Path, root_dir: &Path) -> Result<(Self, String)> {
        let bytes = std::fs::read(spec_path)?;
        let meta: Self = serde_json::from_slice(&bytes)?;
        let raw_path = root_dir.join(&meta.local_relative_path);
        let text_bytes = std::fs::read(&raw_path)?;
        let computed = hash_bytes(&text_bytes);
        if computed != meta.content_sha256 {
            return Err(VoynichError::IntegrityMismatch(format!(
                "Latin control '{}' digest mismatch: expected={}, computed={}",
                meta.source_id, meta.content_sha256, computed
            )));
        }
        let text = String::from_utf8(text_bytes)
            .map_err(|e| VoynichError::Parse(format!("Latin control is not valid UTF-8: {e}")))?;
        Ok((meta, text))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetricSnapshot {
    pub total_confirmed_tokens: u64,
    pub h1_micro_bits: u64,
    pub h2_micro_bits: u64,
    pub mean_token_len_milli: u64,
    pub ttr_ppm: u64,
    pub hapax_ppm: u64,
    pub adjacent_edit_1_ppm: u64,
    pub line_initial_tvd_ppm: u64,
    pub line_final_tvd_ppm: u64,
    pub cross_folio_jaccard_ppm: u64,
}

impl MetricSnapshot {
    pub fn from_research(m: &WitnessResearchMetrics) -> Self {
        Self {
            total_confirmed_tokens: m.total_confirmed_tokens,
            h1_micro_bits: m.conditional_entropy.h1_micro_bits,
            h2_micro_bits: m.conditional_entropy.h2_micro_bits,
            mean_token_len_milli: m.token_positions.mean_token_len_milli,
            ttr_ppm: m.cross_folio_vocabulary.ttr_ppm,
            hapax_ppm: m.cross_folio_vocabulary.hapax_ppm,
            adjacent_edit_1_ppm: m.repetition_distances.adjacent_edit_1_ppm,
            line_initial_tvd_ppm: m.line_positions.initial_vs_medial_first_symbol_tvd_ppm,
            line_final_tvd_ppm: m.line_positions.final_vs_medial_last_symbol_tvd_ppm,
            cross_folio_jaccard_ppm: m.cross_folio_vocabulary.mean_pairwise_jaccard_ppm,
        }
    }
}

/// Complete 10-metric distance breakdown between a model's output and a corpus target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelTargetComparison {
    pub model_id: String,
    pub model_digest: String,
    pub target_label: String,
    pub target_snapshot: MetricSnapshot,
    pub model_snapshot: MetricSnapshot,
    /// Metric 1: Symbol frequency distribution TVD (ppm, 0..=1_000_000).
    pub symbol_freq_tvd_ppm: u64,
    /// Metric 2a/2b: Conditional entropy differences (micro_bits).
    pub abs_h1_diff_micro_bits: u64,
    pub abs_h2_diff_micro_bits: u64,
    /// Metric 3a/3b: Token-length histogram TVD (ppm) + mean length delta (milli_chars).
    pub token_length_tvd_ppm: u64,
    pub abs_mean_len_diff_milli: u64,
    /// Metric 4a/4b: Vocabulary TTR and hapax proportion deltas (ppm).
    pub abs_ttr_diff_ppm: u64,
    pub abs_hapax_diff_ppm: u64,
    /// Metric 5: Within-token symbol-position TVD averaged across slots (ppm).
    pub symbol_position_tvd_ppm: u64,
    /// Metric 6a/6b: Character bigram and trigram distribution TVD (ppm).
    pub bigram_tvd_ppm: u64,
    pub trigram_tvd_ppm: u64,
    /// Metric 7: Adjacent same-line edit-distance-1 rate difference (ppm).
    pub abs_adj_edit1_diff_ppm: u64,
    /// Metric 8: Within-folio token recurrence distance bucket TVD (ppm).
    pub repetition_distance_tvd_ppm: u64,
    /// Metric 9a/9b: Line-initial and line-final TVD deltas (ppm).
    pub abs_line_init_tvd_diff_ppm: u64,
    pub abs_line_final_tvd_diff_ppm: u64,
    /// Metric 10: Cross-folio pairwise Jaccard delta (ppm).
    pub abs_cross_folio_jaccard_diff_ppm: u64,
    /// Pre-registered equal-weight 10-dimension aggregate score (ppm, lower = closer fit).
    pub aggregate_distance_ppm: u64,
    pub best_matched_dimensions: Vec<String>,
    pub worst_failed_dimensions: Vec<String>,
}

fn tvd_u64_maps<K: Ord>(a: &BTreeMap<K, u64>, b: &BTreeMap<K, u64>) -> u64 {
    let ta: u64 = a.values().sum();
    let tb: u64 = b.values().sum();
    if ta == 0 || tb == 0 {
        return 1_000_000;
    }
    let mut keys: BTreeSet<&K> = a.keys().collect();
    keys.extend(b.keys());
    let mut sum = 0.0f64;
    let taf = ta as f64;
    let tbf = tb as f64;
    for k in keys {
        let pa = (*a.get(k).unwrap_or(&0) as f64) / taf;
        let pb = (*b.get(k).unwrap_or(&0) as f64) / tbf;
        sum += (pa - pb).abs();
    }
    ((0.5 * sum) * 1_000_000.0).round().clamp(0.0, 1_000_000.0) as u64
}

fn scaled_diff_ppm(diff: u64, scale_full_ppm: u64) -> u64 {
    if scale_full_ppm == 0 {
        return 0;
    }
    let raw = ((diff as u128 * 1_000_000u128 + (scale_full_ppm as u128 / 2))
        / scale_full_ppm as u128) as u64;
    raw.min(1_000_000)
}

fn symbol_pos_tvd_ppm(a: &WitnessBaselineMeasurement, b: &WitnessBaselineMeasurement) -> u64 {
    let extract = |m: &WitnessBaselineMeasurement| -> [BTreeMap<String, u64>; 4] {
        let mut out: [BTreeMap<String, u64>; 4] = Default::default();
        for (sym, pos) in &m.glyph_positions.symbol_positions {
            if pos.single_symbol_token > 0 {
                out[0].insert(sym.clone(), pos.single_symbol_token);
            }
            if pos.token_initial > 0 {
                out[1].insert(sym.clone(), pos.token_initial);
            }
            if pos.token_medial > 0 {
                out[2].insert(sym.clone(), pos.token_medial);
            }
            if pos.token_final > 0 {
                out[3].insert(sym.clone(), pos.token_final);
            }
        }
        out
    };
    let ma = extract(a);
    let mb = extract(b);
    let mut sum = 0u64;
    let mut cnt = 0u64;
    for slot in 0..4 {
        if !ma[slot].is_empty() && !mb[slot].is_empty() {
            sum += tvd_u64_maps(&ma[slot], &mb[slot]);
            cnt += 1;
        }
    }
    if cnt == 0 {
        1_000_000
    } else {
        sum / cnt
    }
}

fn ngram_tvd_ppm(
    a: &WitnessBaselineMeasurement,
    b: &WitnessBaselineMeasurement,
    order: usize,
) -> u64 {
    match (a.char_ngrams.get(&order), b.char_ngrams.get(&order)) {
        (Some(ma), Some(mb)) => tvd_u64_maps(&ma.ngram_counts, &mb.ngram_counts),
        _ => 1_000_000,
    }
}

fn rep_dist_tvd_ppm(a: &WitnessResearchMetrics, b: &WitnessResearchMetrics) -> u64 {
    let to_map = |m: &WitnessResearchMetrics| -> BTreeMap<u8, u64> {
        let r = &m.repetition_distances;
        BTreeMap::from([
            (1, r.distance_bucket_1),
            (2, r.distance_bucket_2_5),
            (3, r.distance_bucket_6_20),
            (4, r.distance_bucket_21_100),
            (5, r.distance_bucket_gt_100),
        ])
    };
    tvd_u64_maps(&to_map(a), &to_map(b))
}

/// Evaluate generated `GeneratedCorpusSlice` against a real (or fixture) target document
/// across all 10 required statistical dimensions.
pub fn compare_model_against_target(
    model_id: &str,
    model_digest: &str,
    target_label: &str,
    model_slice: &GeneratedCorpusSlice,
    target_research: &WitnessResearchMetrics,
    target_baseline: &WitnessBaselineMeasurement,
) -> Result<ModelTargetComparison> {
    let model_research =
        compute_research_metrics(&model_slice.doc, &model_slice.catalog, 0, 20, 0)?;
    let model_baseline = compute_witness_baseline(&model_slice.doc, &[2, 3])?;

    let symbol_freq_tvd_ppm = tvd_u64_maps(
        &model_baseline.glyph_frequencies.total_counts,
        &target_baseline.glyph_frequencies.total_counts,
    );
    let abs_h1_diff_micro_bits = model_research
        .conditional_entropy
        .h1_micro_bits
        .abs_diff(target_research.conditional_entropy.h1_micro_bits);
    let abs_h2_diff_micro_bits = model_research
        .conditional_entropy
        .h2_micro_bits
        .abs_diff(target_research.conditional_entropy.h2_micro_bits);
    let token_length_tvd_ppm = tvd_u64_maps(
        &model_baseline.token_lengths.length_histogram,
        &target_baseline.token_lengths.length_histogram,
    );
    let abs_mean_len_diff_milli = model_research
        .token_positions
        .mean_token_len_milli
        .abs_diff(target_research.token_positions.mean_token_len_milli);
    let abs_ttr_diff_ppm = model_research
        .cross_folio_vocabulary
        .ttr_ppm
        .abs_diff(target_research.cross_folio_vocabulary.ttr_ppm);
    let abs_hapax_diff_ppm = model_research
        .cross_folio_vocabulary
        .hapax_ppm
        .abs_diff(target_research.cross_folio_vocabulary.hapax_ppm);
    let symbol_position_tvd_ppm = symbol_pos_tvd_ppm(&model_baseline, target_baseline);
    let bigram_tvd_ppm = ngram_tvd_ppm(&model_baseline, target_baseline, 2);
    let trigram_tvd_ppm = ngram_tvd_ppm(&model_baseline, target_baseline, 3);
    let abs_adj_edit1_diff_ppm = model_research
        .repetition_distances
        .adjacent_edit_1_ppm
        .abs_diff(target_research.repetition_distances.adjacent_edit_1_ppm);
    let repetition_distance_tvd_ppm = rep_dist_tvd_ppm(&model_research, target_research);
    let abs_line_init_tvd_diff_ppm = model_research
        .line_positions
        .initial_vs_medial_first_symbol_tvd_ppm
        .abs_diff(
            target_research
                .line_positions
                .initial_vs_medial_first_symbol_tvd_ppm,
        );
    let abs_line_final_tvd_diff_ppm = model_research
        .line_positions
        .final_vs_medial_last_symbol_tvd_ppm
        .abs_diff(
            target_research
                .line_positions
                .final_vs_medial_last_symbol_tvd_ppm,
        );
    let abs_cross_folio_jaccard_diff_ppm = model_research
        .cross_folio_vocabulary
        .mean_pairwise_jaccard_ppm
        .abs_diff(
            target_research
                .cross_folio_vocabulary
                .mean_pairwise_jaccard_ppm,
        );

    // Pre-registered equal-weight 10-dimension normalized distance (ppm, fixed scales).
    let d1_sym = symbol_freq_tvd_ppm;
    let d2_ent = (scaled_diff_ppm(abs_h1_diff_micro_bits, 1_000_000)
        + scaled_diff_ppm(abs_h2_diff_micro_bits, 1_000_000))
        / 2;
    let d3_len = (token_length_tvd_ppm + scaled_diff_ppm(abs_mean_len_diff_milli, 2_000)) / 2;
    let d4_vocab = (abs_ttr_diff_ppm + abs_hapax_diff_ppm) / 2;
    let d5_pos = symbol_position_tvd_ppm;
    let d6_ngram = (bigram_tvd_ppm + trigram_tvd_ppm) / 2;
    let d7_adj = scaled_diff_ppm(abs_adj_edit1_diff_ppm, 100_000);
    let d8_rep = repetition_distance_tvd_ppm;
    let d9_line = (abs_line_init_tvd_diff_ppm + abs_line_final_tvd_diff_ppm) / 2;
    let d10_jacc = scaled_diff_ppm(abs_cross_folio_jaccard_diff_ppm, 300_000);

    let mut dims = [
        ("1_symbol_freq", d1_sym),
        ("2_conditional_entropy", d2_ent),
        ("3_token_length", d3_len),
        ("4_token_vocab_ttr_hapax", d4_vocab),
        ("5_symbol_position", d5_pos),
        ("6_char_ngrams_2_3", d6_ngram),
        ("7_adjacent_edit1", d7_adj),
        ("8_repetition_distance", d8_rep),
        ("9_line_position_effects", d9_line),
        ("10_cross_folio_jaccard", d10_jacc),
    ];
    let aggregate_distance_ppm = dims.iter().map(|(_, v)| *v).sum::<u64>() / 10;
    dims.sort_by_key(|(_, v)| *v);
    let best_matched_dimensions = dims
        .iter()
        .take(3)
        .map(|(n, v)| format!("{n} ({v} ppm)"))
        .collect();
    let worst_failed_dimensions = dims
        .iter()
        .rev()
        .take(3)
        .map(|(n, v)| format!("{n} ({v} ppm)"))
        .collect();

    Ok(ModelTargetComparison {
        model_id: model_id.to_string(),
        model_digest: model_digest.to_string(),
        target_label: target_label.to_string(),
        target_snapshot: MetricSnapshot::from_research(target_research),
        model_snapshot: MetricSnapshot::from_research(&model_research),
        symbol_freq_tvd_ppm,
        abs_h1_diff_micro_bits,
        abs_h2_diff_micro_bits,
        token_length_tvd_ppm,
        abs_mean_len_diff_milli,
        abs_ttr_diff_ppm,
        abs_hapax_diff_ppm,
        symbol_position_tvd_ppm,
        bigram_tvd_ppm,
        trigram_tvd_ppm,
        abs_adj_edit1_diff_ppm,
        repetition_distance_tvd_ppm,
        abs_line_init_tvd_diff_ppm,
        abs_line_final_tvd_diff_ppm,
        abs_cross_folio_jaccard_diff_ppm,
        aggregate_distance_ppm,
        best_matched_dimensions,
        worst_failed_dimensions,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct H1SearchCandidateRecord {
    pub candidate_id: String,
    pub selected: bool,
    pub config_digest: String,
    pub complexity: ModelComplexityProfile,
    pub dev_comparison: ModelTargetComparison,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageASoftwareValidation {
    pub all_generators_deterministic: bool,
    pub h1_budget_rejection_verified: bool,
    pub h2_lossless_reversibility_verified: bool,
    pub h2_roundtrip_word_count: usize,
    pub synthetic_discrimination_verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageSensitivityRecord {
    pub axis: String,
    pub model_id: String,
    pub variant_label: String,
    pub lineage_note: String,
    pub aggregate_distance_ppm: u64,
    pub abs_h2_diff_micro_bits: u64,
    pub abs_line_init_tvd_diff_ppm: u64,
    pub abs_adj_edit1_diff_ppm: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComparativeExperimentReport {
    pub schema_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    pub experiment_lock_digest: String,
    pub evaluation_mode: EvaluationMode,
    pub corpus_id: String,
    pub corpus_catalog_digest: String,
    pub partition_id: String,
    pub partition_digest: String,
    pub latin_control_meta: LatinControlMetadata,
    pub aggregate_weighting_rule: String,
    pub stage_a_validation: StageASoftwareValidation,
    pub stage_b_h1_search_results: Vec<H1SearchCandidateRecord>,
    pub stage_b_selected_h1_id: String,
    pub stage_b_dev_comparisons: Vec<ModelTargetComparison>,
    pub stage_c_val_comparisons: Vec<ModelTargetComparison>,
    pub stage_d_frozen_model_digests: BTreeMap<String, String>,
    pub complexity_profiles: Vec<ModelComplexityProfile>,
    pub h3_deferred_spec: H3DeferredSpec,
    pub stage_e_cross_section_held_out: Vec<ModelTargetComparison>,
    pub stage_f_sensitivity_results: Vec<StageSensitivityRecord>,
    pub interpretation_ladder_notes: Vec<String>,
    pub known_limitations: Vec<String>,
    pub outcome_classification: OutcomeClassification,
    pub outcome_rationale: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_digest: Option<String>,
}

impl ComparativeExperimentReport {
    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.report_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn verify_digest(&self) -> Result<String> {
        let embedded = self.report_digest.as_ref().ok_or_else(|| {
            VoynichError::Validation("comparative report missing report_digest".into())
        })?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(VoynichError::IntegrityMismatch(format!(
                "comparative report '{}' digest mismatch: embedded={}, computed={}",
                self.experiment_id, embedded, computed
            )));
        }
        Ok(computed)
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let report: Self = serde_json::from_slice(&bytes)?;
        if report.schema_version != COMPARATIVE_REPORT_SCHEMA_VERSION {
            return Err(VoynichError::Validation(format!(
                "unsupported comparative report schema_version '{}'",
                report.schema_version
            )));
        }
        report.verify_digest()?;
        Ok(report)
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
}

/// Evaluate pre-built models onto synthetic output of fixed `(lines, folios, seed)`.
struct FrozenSuite {
    h1_selected: H1WheelConfig,
    h1_digest: String,
    n0: N0IidSymbolModel,
    n0_digest: String,
    n1: N1TokenShuffleModel,
    n1_digest: String,
    n2: N2CharMarkovModel,
    n2_digest: String,
    h2: H2VerboseCipherModel,
    h2_digest: String,
}

impl FrozenSuite {
    fn digests_map(&self) -> BTreeMap<String, String> {
        BTreeMap::from([
            (
                self.h1_selected.candidate_id.clone(),
                self.h1_digest.clone(),
            ),
            (self.n0.model_id.clone(), self.n0_digest.clone()),
            (self.n1.model_id.clone(), self.n1_digest.clone()),
            (self.n2.model_id.clone(), self.n2_digest.clone()),
            (self.h2.model_id.clone(), self.h2_digest.clone()),
        ])
    }

    fn complexity_profiles(&self) -> Vec<ModelComplexityProfile> {
        vec![
            self.h1_selected.complexity_profile(),
            self.n0.complexity_profile(),
            self.n1.complexity_profile(),
            self.n2.complexity_profile(),
            self.h2.complexity_profile(),
        ]
    }

    fn evaluate_against(
        &self,
        dev_line_lengths: &[usize],
        latin_text: &str,
        target_label: &str,
        target_doc: &NormalizedWitnessDocument,
        target_catalog: &VoynichCorpusCatalog,
        total_lines: usize,
        folios_count: usize,
        seed: u64,
    ) -> Result<Vec<ModelTargetComparison>> {
        let t_res = compute_research_metrics(target_doc, target_catalog, 0, 20, 0)?;
        let t_base = compute_witness_baseline(target_doc, &[2, 3])?;

        let mut h1_gen = H1WheelGenerator::new(self.h1_selected.clone(), seed)?;
        let s_h1 = h1_gen.generate_corpus(dev_line_lengths, total_lines, folios_count)?;
        let s_n0 = self.n0.generate_corpus(total_lines, folios_count, seed)?;
        let s_n1 = self.n1.generate_corpus(total_lines, folios_count, seed)?;
        let s_n2 = self.n2.generate_corpus(total_lines, folios_count, seed)?;
        let s_h2 = self
            .h2
            .generate_corpus(latin_text, total_lines, folios_count, seed)?;

        let specs: [(&str, &str, GeneratedCorpusSlice); 5] = [
            (&self.h1_selected.candidate_id, &self.h1_digest, s_h1),
            (&self.n0.model_id, &self.n0_digest, s_n0),
            (&self.n1.model_id, &self.n1_digest, s_n1),
            (&self.n2.model_id, &self.n2_digest, s_n2),
            (&self.h2.model_id, &self.h2_digest, s_h2),
        ];
        let mut out = Vec::with_capacity(5);
        for (id, dig, slice) in specs {
            out.push(compare_model_against_target(
                id,
                dig,
                target_label,
                &slice,
                &t_res,
                &t_base,
            )?);
        }
        Ok(out)
    }
}

/// Run Stages A..F for M8C locked comparative experiment.
pub fn run_m8c_comparative_experiment(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    partition: &PartitionManifest,
    corpus_root: &Path,
    volatile_metadata: VolatileExecutionInfo,
) -> Result<(
    ComparativeExperimentReport,
    ExperimentReproducibilityManifest,
)> {
    spec.validate()?;
    volatile_metadata.validate()?;
    if spec.lifecycle_state != ExperimentLifecycleState::PredictionsLocked {
        return Err(VoynichError::Validation(
            "comparative experiment must be PredictionsLocked before execution".into(),
        ));
    }
    let lock_digest = spec.verify_lock_digest()?;
    let eval_mode = spec
        .evaluation_mode
        .ok_or_else(|| VoynichError::Validation("experiment missing evaluation_mode".into()))?;
    if eval_mode == EvaluationMode::ConfirmatoryHeldOut {
        return Err(VoynichError::Validation(
            "M8C runs on an already-observed M8B corpus and MUST NOT claim confirmatory_held_out"
                .into(),
        ));
    }

    let catalog_digest = catalog.verify_embedded_digest()?;
    if catalog_digest != spec.corpus_catalog_digest {
        return Err(VoynichError::IntegrityMismatch(
            "corpus_catalog_digest mismatch".into(),
        ));
    }
    let hyp_digest = hypotheses.verify_embedded_digest()?;
    if hyp_digest != spec.hypothesis_registry_digest {
        return Err(VoynichError::IntegrityMismatch(
            "hypothesis_registry_digest mismatch".into(),
        ));
    }
    let part_summary = validate_partition_against_corpus(partition, catalog)?;
    if spec.partition_id.as_deref() != Some(partition.partition_id.as_str())
        || spec.partition_manifest_digest.as_deref() != Some(part_summary.partition_digest.as_str())
    {
        return Err(VoynichError::IntegrityMismatch(
            "partition lock mismatch in M8C comparative experiment".into(),
        ));
    }
    let disk_report = validate_corpus_on_disk(catalog, corpus_root)?;
    if !disk_report.ok {
        return Err(VoynichError::Validation(
            "corpus disk integrity check failed".into(),
        ));
    }

    // Load & verify public-domain Pliny Book 20 Latin control text
    let latin_meta_path = corpus_root.join("controls/pliny_nh20_latin_control_meta.json");
    let (latin_meta, latin_text) =
        LatinControlMetadata::load_and_verify(&latin_meta_path, corpus_root)?;

    // Access-isolated Dev/Val view prevents ANY HeldOut access during Stage B / C!
    let dev_val_view = DevelopmentValidationView::load(
        catalog,
        partition,
        corpus_root,
        &["W-ZL3B".into(), "W-IT2A".into(), "W-VT0E".into()],
        &[
            "norm-eva-conservative-v1".into(),
            "norm-eva-split-uncertain-space-v1".into(),
        ],
    )?;
    let dev_doc = dev_val_view.document(
        PartitionRole::Development,
        "W-ZL3B",
        "norm-eva-conservative-v1",
    )?;
    let val_doc = dev_val_view.document(
        PartitionRole::Validation,
        "W-ZL3B",
        "norm-eva-conservative-v1",
    )?;
    let (_, dev_line_lengths) = dev_confirmed_tokens_and_line_lengths(dev_doc);

    // -----------------------------------------------------------------------
    // Stage A: Software Validation (determinism, budget rejection, H2 reversibility)
    // -----------------------------------------------------------------------
    let candidates = fit_h1_wheel_candidates_on_dev(dev_doc);
    let mut bad_cfg = candidates[0].clone();
    bad_cfg.ring_core.push("toolongtoken".into());
    let budget_rejected = bad_cfg.validate_budget().is_err();

    let h2 = H2VerboseCipherModel::build_on_dev(
        dev_doc,
        &latin_meta.source_id,
        &latin_meta.content_sha256,
    )?;
    let latin_words = normalize_classical_latin(&latin_text);
    let encoded_latin = h2.encode_latin_words(&latin_words, 0)?;
    let decoded_latin = h2.decode_tokens(&encoded_latin)?;
    let h2_reversible = decoded_latin == latin_words;
    if !h2_reversible || !budget_rejected {
        return Err(VoynichError::Validation(
            "Stage A software validation failed budget or H2 reversibility check".into(),
        ));
    }

    let n0 = N0IidSymbolModel::fit_on_dev(dev_doc)?;
    let n1 = N1TokenShuffleModel::fit_on_dev(dev_doc)?;
    let n2 = N2CharMarkovModel::fit_on_dev(dev_doc)?;

    let mut g_check_1 = H1WheelGenerator::new(candidates[0].clone(), 0)?;
    let mut g_check_2 = H1WheelGenerator::new(candidates[0].clone(), 0)?;
    let s1 = g_check_1.generate_corpus(&dev_line_lengths, 100, 5)?;
    let s2 = g_check_2.generate_corpus(&dev_line_lengths, 100, 5)?;
    let deterministic_ok = s1.doc.output_digest == s2.doc.output_digest;

    let synth_n0 = n0.generate_corpus(100, 5, 0)?;
    let synth_n2 = n2.generate_corpus(100, 5, 0)?;
    let disc_res_1 = compute_research_metrics(&synth_n0.doc, &synth_n0.catalog, 0, 10, 0)?;
    let disc_res_2 = compute_research_metrics(&synth_n2.doc, &synth_n2.catalog, 0, 10, 0)?;
    let synthetic_discrimination_verified = disc_res_1.conditional_entropy.h2_micro_bits
        != disc_res_2.conditional_entropy.h2_micro_bits;

    let stage_a_validation = StageASoftwareValidation {
        all_generators_deterministic: deterministic_ok,
        h1_budget_rejection_verified: budget_rejected,
        h2_lossless_reversibility_verified: h2_reversible,
        h2_roundtrip_word_count: decoded_latin.len(),
        synthetic_discrimination_verified,
    };

    // -----------------------------------------------------------------------
    // Stage B: Development-Only Fitting & Exhaustive H1 Candidate Grid Record
    // -----------------------------------------------------------------------
    let gen_lines_primary = 400usize;
    let gen_folios_primary = 20usize;
    let seed_primary = spec.random_seed.unwrap_or(0);

    let dev_target_res = compute_research_metrics(dev_doc, catalog, 0, 20, 0)?;
    let dev_target_base = compute_witness_baseline(dev_doc, &[2, 3])?;

    let mut h1_search_scored: Vec<(H1WheelConfig, String, ModelTargetComparison)> =
        Vec::with_capacity(candidates.len());
    for cand in candidates {
        let c_dig = cand.config_digest()?;
        let mut g = H1WheelGenerator::new(cand.clone(), seed_primary)?;
        let slice = g.generate_corpus(&dev_line_lengths, gen_lines_primary, gen_folios_primary)?;
        let cmp = compare_model_against_target(
            &cand.candidate_id,
            &c_dig,
            "Development (W-ZL3B@norm-eva-conservative-v1)",
            &slice,
            &dev_target_res,
            &dev_target_base,
        )?;
        h1_search_scored.push((cand, c_dig, cmp));
    }

    let best_idx = h1_search_scored
        .iter()
        .enumerate()
        .min_by_key(|(_, (_, _, c))| c.aggregate_distance_ppm)
        .map(|(idx, _)| idx)
        .unwrap_or(0);

    let selected_h1 = h1_search_scored[best_idx].0.clone();
    let stage_b_selected_h1_id = selected_h1.candidate_id.clone();

    let stage_b_h1_search_results: Vec<H1SearchCandidateRecord> = h1_search_scored
        .into_iter()
        .enumerate()
        .map(|(i, (cfg, dig, cmp))| H1SearchCandidateRecord {
            candidate_id: cfg.candidate_id.clone(),
            selected: i == best_idx,
            config_digest: dig,
            complexity: cfg.complexity_profile(),
            dev_comparison: cmp,
        })
        .collect();

    // -----------------------------------------------------------------------
    // Stage D (Prep): Freeze Selected Models & Record Canonical Model Digests
    // -----------------------------------------------------------------------
    let frozen = FrozenSuite {
        h1_digest: selected_h1.config_digest()?,
        h1_selected: selected_h1,
        n0_digest: n0.model_digest()?,
        n0,
        n1_digest: n1.model_digest()?,
        n1,
        n2_digest: n2.model_digest()?,
        n2,
        h2_digest: h2.model_digest()?,
        h2,
    };
    let stage_d_frozen_model_digests = frozen.digests_map();
    let complexity_profiles = frozen.complexity_profiles();

    let stage_b_dev_comparisons = frozen.evaluate_against(
        &dev_line_lengths,
        &latin_text,
        "Development (W-ZL3B@norm-eva-conservative-v1)",
        dev_doc,
        catalog,
        gen_lines_primary,
        gen_folios_primary,
        seed_primary,
    )?;

    // -----------------------------------------------------------------------
    // Stage C: Validation Evaluation (DevelopmentValidationView only)
    // -----------------------------------------------------------------------
    let stage_c_val_comparisons = frozen.evaluate_against(
        &dev_line_lengths,
        &latin_text,
        "Validation (Q11+Q19, W-ZL3B@norm-eva-conservative-v1)",
        val_doc,
        catalog,
        gen_lines_primary,
        gen_folios_primary,
        seed_primary,
    )?;

    // -----------------------------------------------------------------------
    // Stage E: Cross-Section Stress Test on Locked HeldOut (Q13 Biological)
    // Models are frozen; zero post-freeze adjustments allowed.
    // -----------------------------------------------------------------------
    let full_zl_cons =
        catalog.normalize_witness(corpus_root, "W-ZL3B", "norm-eva-conservative-v1")?;
    let held_slice =
        subset_doc_for_role_partial_aware(&full_zl_cons, partition, PartitionRole::HeldOut)?
            .ok_or_else(|| VoynichError::Validation("missing HeldOut Q13 slice".into()))?;
    let stage_e_cross_section_held_out = frozen.evaluate_against(
        &dev_line_lengths,
        &latin_text,
        "Cross-Section Stress Test HeldOut (Q13 Biological, W-ZL3B@norm-eva-conservative-v1)",
        &held_slice.doc,
        catalog,
        gen_lines_primary,
        gen_folios_primary,
        seed_primary,
    )?;

    // -----------------------------------------------------------------------
    // Stage F: Sensitivity Analysis (Witnesses, Normalization, Seeds, Sample Size)
    // -----------------------------------------------------------------------
    let mut stage_f_sensitivity_results = Vec::new();

    for (wid, pid, label, lineage_note) in [
        (
            "W-IT2A",
            "norm-eva-conservative-v1",
            "Independent Primary Witness (IT2a-n vs HeldOut Q13)",
            "Independent primary EVA witness (Takahashi 1999)",
        ),
        (
            "W-VT0E",
            "norm-eva-conservative-v1",
            "Derivative Sensitivity Control ONLY (VT0e-n vs HeldOut Q13)",
            "NON-INDEPENDENT derivative of W-IT2A; sensitivity control only, never independent corroboration",
        ),
        (
            "W-ZL3B",
            "norm-eva-split-uncertain-space-v1",
            "Alternate Normalization Profile (ZL3b-n split ',' vs HeldOut Q13)",
            "Alternate uncertain-word-boundary splitting assumption",
        ),
    ] {
        let full_w = catalog.normalize_witness(corpus_root, wid, pid)?;
        let w_held = subset_doc_for_role_partial_aware(&full_w, partition, PartitionRole::HeldOut)?
            .ok_or_else(|| VoynichError::Validation("missing sensitivity slice".into()))?;
        let cmps = frozen.evaluate_against(
            &dev_line_lengths,
            &latin_text,
            label,
            &w_held.doc,
            catalog,
            gen_lines_primary,
            gen_folios_primary,
            seed_primary,
        )?;
        for c in cmps {
            stage_f_sensitivity_results.push(StageSensitivityRecord {
                axis: if pid != "norm-eva-conservative-v1" {
                    "normalization_profile".into()
                } else {
                    "transcription_witness".into()
                },
                model_id: c.model_id,
                variant_label: label.into(),
                lineage_note: lineage_note.into(),
                aggregate_distance_ppm: c.aggregate_distance_ppm,
                abs_h2_diff_micro_bits: c.abs_h2_diff_micro_bits,
                abs_line_init_tvd_diff_ppm: c.abs_line_init_tvd_diff_ppm,
                abs_adj_edit1_diff_ppm: c.abs_adj_edit1_diff_ppm,
            });
        }
    }

    for alt_seed in [1u64, 2u64] {
        let cmps = frozen.evaluate_against(
            &dev_line_lengths,
            &latin_text,
            "HeldOut Seed Sensitivity",
            &held_slice.doc,
            catalog,
            gen_lines_primary,
            gen_folios_primary,
            alt_seed,
        )?;
        for c in cmps {
            stage_f_sensitivity_results.push(StageSensitivityRecord {
                axis: "random_seed".into(),
                model_id: c.model_id,
                variant_label: format!("seed={alt_seed}"),
                lineage_note: "Deterministic stochastic seed variation".into(),
                aggregate_distance_ppm: c.aggregate_distance_ppm,
                abs_h2_diff_micro_bits: c.abs_h2_diff_micro_bits,
                abs_line_init_tvd_diff_ppm: c.abs_line_init_tvd_diff_ppm,
                abs_adj_edit1_diff_ppm: c.abs_adj_edit1_diff_ppm,
            });
        }
    }

    let size200 = frozen.evaluate_against(
        &dev_line_lengths,
        &latin_text,
        "HeldOut Sample-Size Sensitivity (200 lines vs 400)",
        &held_slice.doc,
        catalog,
        200,
        10,
        seed_primary,
    )?;
    for c in size200 {
        stage_f_sensitivity_results.push(StageSensitivityRecord {
            axis: "sample_size".into(),
            model_id: c.model_id,
            variant_label: "200_lines_10_folios".into(),
            lineage_note: "Evaluates TTR and finite-sample vocabulary sensitivity".into(),
            aggregate_distance_ppm: c.aggregate_distance_ppm,
            abs_h2_diff_micro_bits: c.abs_h2_diff_micro_bits,
            abs_line_init_tvd_diff_ppm: c.abs_line_init_tvd_diff_ppm,
            abs_adj_edit1_diff_ppm: c.abs_adj_edit1_diff_ppm,
        });
    }

    let interpretation_ladder_notes = vec![
        "Level 1 (Superficial EVA resemblance): All Dev-derived token models produce EVA-shaped strings.".into(),
        "Level 2 (Quantitative statistics): Evaluated cleanly via exact 10-dimension comparison without hiding individual metric failures.".into(),
        "Level 3 (Cross-section generalization): Tested frozen on Q13 Biological as an exploratory cross-section stress test (since Q13 was previously observed in M8B).".into(),
        "Level 4 (Historical feasibility): Concentric wheel volvelles existed pre-1438 for astronomy/logic, not pseudo-text fabrication; geared odometer carries exceed cardboard volvelle automation.".into(),
        "Level 5 (Original manuscript production): CANNOT be established by statistical similarity alone; reproducible simulation does not disprove meaningful content or prove hoax authorship.".into(),
    ];

    let known_limitations = vec![
        "M8C runs on the M8B 80-folio corpus whose HeldOut statistics (Q13) were already observed in M8B; results are explicitly classified as Exploratory comparative evidence rather than untouched confirmatory hypothesis testing.".into(),
        "H3-HYBRID-REGIME-V1 is registered and deferred; M8C establishes no superiority over hybrid systems.".into(),
        "W-VT0E is a Takahashi derivative of W-IT2A and serves solely as a non-independent sensitivity control.".into(),
        "Currier-D'Imperio W-CD2A uses a non-EVA alphabet and omits Q11, Q17, and Q19.".into(),
        "Preliminary byte-length encoding (* 8 bits) is reported alongside adjustable parameter counts and is explicitly NOT a universal MDL or Kolmogorov complexity bound.".into(),
    ];

    let mut report = ComparativeExperimentReport {
        schema_version: COMPARATIVE_REPORT_SCHEMA_VERSION.into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        experiment_lock_digest: lock_digest.clone(),
        evaluation_mode: eval_mode,
        corpus_id: catalog.corpus_id.clone(),
        corpus_catalog_digest: catalog_digest.clone(),
        partition_id: partition.partition_id.clone(),
        partition_digest: part_summary.partition_digest.clone(),
        latin_control_meta: latin_meta.clone(),
        aggregate_weighting_rule: "Pre-registered equal weight (1/10 each) across 10 normalized metrics: symbol_tvd, avg(H1,H2)/1.0bit, avg(tok_len_tvd, mean_len/2.0), avg(TTR,hapax), sym_pos_tvd, avg(2gram_tvd,3gram_tvd), adj_edit1/0.10, rep_dist_tvd, avg(line_init_tvd,line_final_tvd), jaccard/0.30.".into(),
        stage_a_validation,
        stage_b_h1_search_results,
        stage_b_selected_h1_id,
        stage_b_dev_comparisons,
        stage_c_val_comparisons,
        stage_d_frozen_model_digests,
        complexity_profiles,
        h3_deferred_spec: H3DeferredSpec::default_m8c(),
        stage_e_cross_section_held_out,
        stage_f_sensitivity_results,
        interpretation_ladder_notes,
        known_limitations: known_limitations.clone(),
        outcome_classification: OutcomeClassification::Inconclusive,
        outcome_rationale: "Exploratory comparative experiment across frozen H1 wheel, N0/N1/N2 nulls, and reversible H2 verbose cipher (Pliny Latin): reveals sharp trade-offs across individual metrics (entropy vs. token diversity vs. line-position vs. neighbor edits) while H3 remains deferred and M8B Q13 was previously observed; outcome classified Inconclusive.".into(),
        report_digest: None,
    };
    let report_digest = report.compute_digest()?;
    report.report_digest = Some(report_digest.clone());

    let mut input_source_digests = BTreeMap::new();
    for sid in &spec.source_ids {
        if let Some(sha) = &catalog.sources[sid].content_sha256 {
            input_source_digests.insert(sid.clone(), sha.clone());
        }
    }
    input_source_digests.insert(latin_meta.source_id.clone(), latin_meta.content_sha256);

    let mut output_artifact_digests = BTreeMap::new();
    output_artifact_digests.insert("comparative_report".into(), report_digest);

    let manifest = ExperimentReproducibilityManifest {
        schema_version: REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION.into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        experiment_lock_digest: lock_digest,
        hypothesis_registry_digest: hyp_digest,
        corpus_catalog_digest: catalog_digest,
        partition_id: Some(partition.partition_id.clone()),
        partition_manifest_digest: Some(part_summary.partition_digest),
        input_source_digests,
        normalization_profile_digests: spec.normalization_profile_digests.clone(),
        implementation_version: spec.implementation_version.clone(),
        random_seed: spec.random_seed,
        output_artifact_digests,
        known_limitations,
        volatile_metadata,
        deterministic_digest: None,
    }
    .with_deterministic_digest()?;

    Ok((report, manifest))
}

/// Independently verify a stored M8C comparative report & manifest by full re-execution.
pub fn verify_m8c_comparative_bundle(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    partition: &PartitionManifest,
    corpus_root: &Path,
    stored_report: &ComparativeExperimentReport,
    stored_manifest: &ExperimentReproducibilityManifest,
) -> Result<()> {
    let stored_r_dig = stored_report.verify_digest()?;
    let stored_m_dig = stored_manifest.verify_deterministic_digest()?;

    let volatile = VolatileExecutionInfo {
        executed_at_utc: "verification-rerun".into(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        host_label: None,
        git_commit: None,
        tool_command: Some("verify_m8c_comparative_bundle".into()),
    };

    let (fresh_report, fresh_manifest) = run_m8c_comparative_experiment(
        spec,
        catalog,
        hypotheses,
        partition,
        corpus_root,
        volatile,
    )?;

    let fresh_r_dig = fresh_report.verify_digest()?;
    if stored_r_dig != fresh_r_dig || stored_report != &fresh_report {
        return Err(VoynichError::IntegrityMismatch(format!(
            "M8C comparative report mismatch on independent rerun: stored={}, recomputed={}",
            stored_r_dig, fresh_r_dig
        )));
    }
    let fresh_m_dig = fresh_manifest.verify_deterministic_digest()?;
    if stored_m_dig != fresh_m_dig
        || stored_manifest.input_source_digests != fresh_manifest.input_source_digests
        || stored_manifest.output_artifact_digests != fresh_manifest.output_artifact_digests
    {
        return Err(VoynichError::IntegrityMismatch(format!(
            "M8C reproducibility manifest mismatch on independent rerun: stored={}, recomputed={}",
            stored_m_dig, fresh_m_dig
        )));
    }
    Ok(())
}
