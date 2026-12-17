//! Held-out dataset evaluation, auditable 7-section reports, and independent
//! re-execution verification for CASE-002 Voynich experiments (M7D).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nullwake_research::{
    hash_json, CaseId, EvaluationMode, ExperimentReproducibilityManifest, GroupingConstraint,
    HypothesisRegistry, LockedExperimentDefinition, OutcomeClassification, PartitionGroupingRule,
    PartitionManifest, PartitionRole, PredictionSpec, UnknownGroupPolicy, VolatileExecutionInfo,
    REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION,
};
use serde::{Deserialize, Serialize};

use crate::baseline::{
    build_corpus_scope_limitations, compute_witness_baseline, verify_locked_spec_against_catalog,
    CorpusScopeLimitations, WitnessBaselineMeasurement,
};
use crate::compare::{compare_witness_baselines, WitnessComparisonResult};
use crate::corpus::VoynichCorpusCatalog;
use crate::epistemic::{MeasurementEvidentiaryStatus, UncertaintyExclusionCounts};
use crate::error::{Result, VoynichError};
use crate::folio::{FolioId, GroupResolution};
use crate::normalize::NormalizedWitnessDocument;

pub const HELD_OUT_REPORT_SCHEMA_VERSION: &str = "1.0.0";

/// Summary returned when validating a partition manifest against a Voynich corpus catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartitionValidationSummary {
    pub partition_id: String,
    pub partition_digest: String,
    pub grouping_rule: PartitionGroupingRule,
    #[serde(default)]
    pub enforced_groupings: Vec<GroupingConstraint>,
    pub total_folios: usize,
    pub role_counts: BTreeMap<PartitionRole, usize>,
    pub section_roles: BTreeMap<String, PartitionRole>,
    #[serde(default)]
    pub verified_group_maps: BTreeMap<GroupingConstraint, BTreeMap<String, PartitionRole>>,
    #[serde(default)]
    pub unknown_metadata_folios: BTreeMap<GroupingConstraint, Vec<String>>,
    pub ok: bool,
}

/// Disjointness proof embedded in every held-out evaluation report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartitionOverlapSummary {
    pub dev_val_overlap_count: usize,
    pub dev_held_out_overlap_count: usize,
    pub val_held_out_overlap_count: usize,
    pub cross_role_shared_sections: usize,
    pub cross_witness_folio_leakage_detected: bool,
}

/// Direct transcription observations per (partition_role, witness@profile) with zero interpretation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectPartitionObservation {
    pub witness_id: String,
    pub profile_id: String,
    pub evidentiary_status: MeasurementEvidentiaryStatus,
    pub folios: Vec<FolioId>,
    pub per_folio_line_counts: BTreeMap<FolioId, usize>,
    pub total_lines: usize,
    pub total_raw_tokens: u64,
    pub total_confirmed_tokens: u64,
    pub total_confirmed_symbols: u64,
    pub uncertainty_exclusions: UncertaintyExclusionCounts,
    pub normalized_output_digest: String,
}

/// Locked baseline statistics computed strictly within one partition role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizationDependentMeasurement {
    pub evidentiary_note: String,
    pub baseline: WitnessBaselineMeasurement,
}

/// Pre-registered hypothesis prediction snapshot copied from locked HypothesisRegistry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedHypothesisPredictionEntry {
    pub hypothesis_id: String,
    pub mechanism_family: String,
    pub predictions: Vec<PredictionSpec>,
    pub potential_falsifiers: Vec<String>,
}

/// Per-partition aggregate counts summarizing confirmed vs excluded observations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartitionTotals {
    pub folio_count: usize,
    pub witness_profile_runs: usize,
    pub total_lines_across_runs: usize,
    pub total_confirmed_tokens_across_runs: u64,
    pub total_excluded_tokens_across_runs: u64,
}

/// Explicit evaluation outcome section; stays conservative on the 6-folio fixture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldOutEvaluationOutcome {
    pub outcome_classification: OutcomeClassification,
    pub outcome_rationale: String,
    pub is_validation_fixture_only: bool,
    pub partition_totals: BTreeMap<PartitionRole, PartitionTotals>,
}

/// Auditable 7-section report separating direct observations, normalization-dependent
/// metrics, cross-witness comparisons, locked predictions, outcomes, scope limits,
/// and explicitly unsupported conclusions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldOutEvaluationReport {
    pub schema_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    pub experiment_lock_digest: String,
    pub evaluation_mode: EvaluationMode,
    pub corpus_id: String,
    pub corpus_catalog_digest: String,
    pub hypothesis_registry_digest: String,
    pub partition_id: String,
    pub partition_digest: String,
    pub implementation_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub random_seed: Option<u64>,
    pub partition_overlap_check: PartitionOverlapSummary,
    /// Section 1: Direct observations strictly isolated per partition.
    pub direct_observations: BTreeMap<PartitionRole, BTreeMap<String, DirectPartitionObservation>>,
    /// Section 2: Normalization-dependent statistical measurements per partition.
    pub normalization_dependent_measurements:
        BTreeMap<PartitionRole, BTreeMap<String, NormalizationDependentMeasurement>>,
    /// Normalization sensitivity notes within each partition.
    pub normalization_sensitivity_notes: BTreeMap<PartitionRole, Vec<String>>,
    /// Section 3: Interpretation-dependent cross-witness comparisons with lineage classification.
    pub interpretation_dependent_measurements:
        BTreeMap<PartitionRole, Vec<WitnessComparisonResult>>,
    /// Section 4: Locked pre-registered hypothesis predictions.
    pub hypothesis_predictions: Vec<LockedHypothesisPredictionEntry>,
    /// Section 5: Conservative evaluation outcome.
    pub evaluation_results: HeldOutEvaluationOutcome,
    /// Section 6: Corpus scope, excluded folios, and methodological limitations.
    pub corpus_scope_and_limitations: CorpusScopeLimitations,
    pub known_limitations: Vec<String>,
    /// Section 7: Conclusions explicitly unsupported by these measurements.
    pub unsupported_conclusions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_digest: Option<String>,
}

impl HeldOutEvaluationReport {
    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.report_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn verify_digest(&self) -> Result<String> {
        let embedded = self.report_digest.as_ref().ok_or_else(|| {
            VoynichError::Validation(format!(
                "held-out report for '{}' is missing report_digest",
                self.experiment_id
            ))
        })?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(VoynichError::IntegrityMismatch(format!(
                "held-out report '{}' digest mismatch: embedded={}, computed={}",
                self.experiment_id, embedded, computed
            )));
        }
        Ok(computed)
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let report: Self = serde_json::from_slice(&bytes)?;
        if report.schema_version != HELD_OUT_REPORT_SCHEMA_VERSION {
            return Err(VoynichError::Validation(format!(
                "unsupported held-out report schema_version '{}'",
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

/// Complete verification outcome returned by independent re-execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndependentVerificationReport {
    pub verified: bool,
    pub experiment_id: String,
    pub recomputed_lock_digest: String,
    pub recomputed_partition_digest: String,
    pub recomputed_report_digest: String,
    pub recomputed_manifest_deterministic_digest: String,
    pub volatile_metadata_ignored: bool,
    pub verified_input_sources: usize,
    pub verified_partitions: usize,
}

fn section_label(meta: &crate::folio::FolioMetadata) -> String {
    serde_json::to_value(meta.section)
        .ok()
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| format!("{:?}", meta.section))
}

/// Validate that a `PartitionManifest` strictly aligns with `VoynichCorpusCatalog`,
/// has verified digests, zero folio overlap across roles/witnesses, and valid section grouping.
pub fn validate_partition_against_corpus(
    partition: &PartitionManifest,
    catalog: &VoynichCorpusCatalog,
) -> Result<PartitionValidationSummary> {
    partition.validate()?;
    let partition_digest = partition.verify_digest()?;
    let catalog_digest = catalog.verify_embedded_digest()?;

    if partition.case_id != catalog.case_id {
        return Err(VoynichError::Validation(format!(
            "partition case_id '{}' does not match corpus catalog case_id '{}'",
            partition.case_id, catalog.case_id
        )));
    }
    if partition.corpus_catalog_digest != catalog_digest {
        return Err(VoynichError::IntegrityMismatch(format!(
            "partition '{}' corpus_catalog_digest mismatch: partition expects {}, catalog has {}",
            partition.partition_id, partition.corpus_catalog_digest, catalog_digest
        )));
    }

    let enforced_groupings = partition.effective_groupings();
    let unknown_policy = partition.effective_unknown_policy();

    let mut role_counts = BTreeMap::new();
    let mut section_roles: BTreeMap<String, PartitionRole> = BTreeMap::new();
    let mut verified_group_maps: BTreeMap<GroupingConstraint, BTreeMap<String, PartitionRole>> =
        BTreeMap::new();
    let mut unknown_metadata_folios: BTreeMap<GroupingConstraint, Vec<String>> = BTreeMap::new();
    let mut total_folios = 0usize;

    for (role, items) in &partition.partitions {
        role_counts.insert(*role, items.len());
        for item in items {
            let fid = FolioId::new(&item.unit_id)?;
            let meta = catalog.folios.get(&fid).ok_or_else(|| {
                VoynichError::Validation(format!(
                    "partition '{}' references unknown folio '{}'",
                    partition.partition_id, item.unit_id
                ))
            })?;
            let actual_section = section_label(meta);
            if partition.grouping_rule == PartitionGroupingRule::SectionLevel
                && item.group_key != actual_section
            {
                return Err(VoynichError::Validation(format!(
                    "partition '{}' folio '{}' declares group_key '{}' but catalog section is '{}'",
                    partition.partition_id, item.unit_id, item.group_key, actual_section
                )));
            }
            if partition.grouping_rule == PartitionGroupingRule::SectionLevel
                || enforced_groupings.contains(&GroupingConstraint::Section)
            {
                if let GroupResolution::Known(sec_name) =
                    meta.resolved_group_value(GroupingConstraint::Section)
                {
                    section_roles.insert(sec_name, *role);
                }
            }

            // Never trust self-declared labels blindly: verify every enforced grouping constraint
            // against independently recorded catalog metadata.
            for constraint in &enforced_groupings {
                let resolved = meta.resolved_group_value(*constraint);
                if let Some(declared_val) = item.declared_groups.get(constraint) {
                    match &resolved {
                        GroupResolution::Known(actual) if declared_val != actual => {
                            return Err(VoynichError::Validation(format!(
                                "partition '{}' folio '{}' declares {}='{}', disagreeing with catalog value '{}'",
                                partition.partition_id,
                                item.unit_id,
                                constraint.as_str(),
                                declared_val,
                                actual
                            )));
                        }
                        GroupResolution::UnknownOrDisputed(_)
                            if !matches!(
                                declared_val.trim().to_ascii_lowercase().as_str(),
                                "unknown" | "?" | "disputed"
                            ) =>
                        {
                            return Err(VoynichError::Validation(format!(
                                "partition '{}' folio '{}' declares {}='{}', but catalog metadata is unknown/disputed",
                                partition.partition_id,
                                item.unit_id,
                                constraint.as_str(),
                                declared_val
                            )));
                        }
                        _ => {}
                    }
                }

                match resolved {
                    GroupResolution::Known(val) => {
                        let axis_map = verified_group_maps.entry(*constraint).or_default();
                        if let Some(prev_role) = axis_map.get(&val) {
                            if prev_role != role {
                                return Err(VoynichError::Validation(format!(
                                    "partition '{}' violates '{}' grouping: group '{}' (folio '{}') spans '{}' and '{}'",
                                    partition.partition_id,
                                    constraint.as_str(),
                                    val,
                                    item.unit_id,
                                    prev_role.as_str(),
                                    role.as_str()
                                )));
                            }
                        } else {
                            axis_map.insert(val, *role);
                        }
                    }
                    GroupResolution::UnknownOrDisputed(reason) => {
                        if unknown_policy == UnknownGroupPolicy::RejectUnknown {
                            return Err(VoynichError::Validation(format!(
                                "partition '{}' enforces '{}' under reject_unknown policy, but {}",
                                partition.partition_id,
                                constraint.as_str(),
                                reason
                            )));
                        }
                        unknown_metadata_folios
                            .entry(*constraint)
                            .or_default()
                            .push(format!("{}:{}", item.unit_id, role.as_str()));
                    }
                }
            }

            for wid in &item.witness_ids {
                let witness = catalog.witnesses.get(wid).ok_or_else(|| {
                    VoynichError::Validation(format!(
                        "partition '{}' unit '{}' references unknown witness '{}'",
                        partition.partition_id, item.unit_id, wid
                    ))
                })?;
                if !witness.covered_folios.contains(&fid) {
                    return Err(VoynichError::Validation(format!(
                        "partition '{}' claims witness '{}' covers folio '{}', but catalog witness does not",
                        partition.partition_id, wid, fid
                    )));
                }
            }
            total_folios += 1;
        }
    }

    Ok(PartitionValidationSummary {
        partition_id: partition.partition_id.clone(),
        partition_digest,
        grouping_rule: partition.grouping_rule,
        enforced_groupings,
        total_folios,
        role_counts,
        section_roles,
        verified_group_maps,
        unknown_metadata_folios,
        ok: true,
    })
}

fn filter_normalized_doc_to_role(
    full_doc: &NormalizedWitnessDocument,
    partition: &PartitionManifest,
    role: PartitionRole,
) -> Result<NormalizedWitnessDocument> {
    let allowed: BTreeSet<FolioId> = partition
        .units_for(role)
        .into_iter()
        .map(|item| FolioId::new(&item.unit_id))
        .collect::<Result<BTreeSet<_>>>()?;

    let mut folios = BTreeMap::new();
    let mut total_lines = 0usize;
    let mut total_uncertainty_markers = 0usize;

    for (fid, lines) in &full_doc.folios {
        if allowed.contains(fid) {
            total_lines += lines.len();
            total_uncertainty_markers += lines
                .iter()
                .map(|l| l.uncertainty_spans.len())
                .sum::<usize>();
            folios.insert(fid.clone(), lines.clone());
        }
    }

    if folios.len() != allowed.len() {
        let missing: Vec<String> = allowed
            .iter()
            .filter(|fid| !folios.contains_key(*fid))
            .map(|fid| fid.as_str().to_string())
            .collect();
        return Err(VoynichError::Validation(format!(
            "witness '{}' is missing folios assigned to partition role '{}': {:?}",
            full_doc.witness_id,
            role.as_str(),
            missing
        )));
    }

    let mut subset = NormalizedWitnessDocument {
        schema_version: full_doc.schema_version.clone(),
        case_id: full_doc.case_id.clone(),
        witness_id: full_doc.witness_id.clone(),
        source_id: full_doc.source_id.clone(),
        source_raw_sha256: full_doc.source_raw_sha256.clone(),
        alphabet: full_doc.alphabet.clone(),
        file_format: full_doc.file_format.clone(),
        profile_id: full_doc.profile_id.clone(),
        profile_version: full_doc.profile_version.clone(),
        profile_digest: full_doc.profile_digest.clone(),
        applied_transforms: full_doc.applied_transforms.clone(),
        folios,
        total_lines,
        total_uncertainty_markers,
        output_digest: String::new(),
    };
    subset.output_digest = hash_json(&subset)?;
    Ok(subset)
}

fn verify_partition_overlap(
    partition: &PartitionManifest,
    catalog: &VoynichCorpusCatalog,
) -> Result<PartitionOverlapSummary> {
    let sets: BTreeMap<PartitionRole, BTreeSet<String>> = partition
        .partitions
        .iter()
        .map(|(role, items)| {
            (
                *role,
                items
                    .iter()
                    .map(|i| i.unit_id.clone())
                    .collect::<BTreeSet<_>>(),
            )
        })
        .collect();

    let empty = BTreeSet::new();
    let dev = sets.get(&PartitionRole::Development).unwrap_or(&empty);
    let val = sets.get(&PartitionRole::Validation).unwrap_or(&empty);
    let held = sets.get(&PartitionRole::HeldOut).unwrap_or(&empty);

    let dev_val = dev.intersection(val).count();
    let dev_held = dev.intersection(held).count();
    let val_held = val.intersection(held).count();

    let mut section_sets: BTreeMap<PartitionRole, BTreeSet<String>> = BTreeMap::new();
    for (role, units) in &sets {
        let mut secs = BTreeSet::new();
        for u in units {
            let fid = FolioId::new(u)?;
            if let Some(meta) = catalog.folios.get(&fid) {
                secs.insert(section_label(meta));
            }
        }
        section_sets.insert(*role, secs);
    }
    let mut shared_sections = 0usize;
    if partition.grouping_rule == PartitionGroupingRule::SectionLevel {
        let s_dev = section_sets
            .get(&PartitionRole::Development)
            .unwrap_or(&empty);
        let s_val = section_sets
            .get(&PartitionRole::Validation)
            .unwrap_or(&empty);
        let s_held = section_sets.get(&PartitionRole::HeldOut).unwrap_or(&empty);
        shared_sections = s_dev.intersection(s_val).count()
            + s_dev.intersection(s_held).count()
            + s_val.intersection(s_held).count();
    }

    Ok(PartitionOverlapSummary {
        dev_val_overlap_count: dev_val,
        dev_held_out_overlap_count: dev_held,
        val_held_out_overlap_count: val_held,
        cross_role_shared_sections: shared_sections,
        cross_witness_folio_leakage_detected: dev_val > 0 || dev_held > 0 || val_held > 0,
    })
}

/// Deterministically execute a locked held-out experiment and emit an auditable
/// 7-section report alongside a standalone reproducibility manifest.
pub fn run_held_out_experiment(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    partition: &PartitionManifest,
    case_root: &Path,
    volatile_metadata: VolatileExecutionInfo,
) -> Result<(HeldOutEvaluationReport, ExperimentReproducibilityManifest)> {
    volatile_metadata.validate()?;
    let ctx = verify_locked_spec_against_catalog(spec, catalog, hypotheses, case_root)?;
    let part_summary = validate_partition_against_corpus(partition, catalog)?;

    let locked_part_id = spec.partition_id.as_deref().ok_or_else(|| {
        VoynichError::Validation(format!(
            "experiment '{}' does not bind a partition_id for held-out execution",
            spec.experiment_id
        ))
    })?;
    let locked_part_digest = spec.partition_manifest_digest.as_deref().ok_or_else(|| {
        VoynichError::Validation(format!(
            "experiment '{}' does not bind a partition_manifest_digest",
            spec.experiment_id
        ))
    })?;
    if locked_part_id != partition.partition_id {
        return Err(VoynichError::Validation(format!(
            "partition_id mismatch: locked experiment expects '{}', got '{}'",
            locked_part_id, partition.partition_id
        )));
    }
    if locked_part_digest != part_summary.partition_digest {
        return Err(VoynichError::IntegrityMismatch(format!(
            "partition_manifest_digest mismatch: locked experiment expects {}, partition has {}",
            locked_part_digest, part_summary.partition_digest
        )));
    }

    let evaluation_mode = spec.evaluation_mode.ok_or_else(|| {
        VoynichError::Validation(format!(
            "held-out experiment '{}' must declare an explicit evaluation_mode",
            spec.experiment_id
        ))
    })?;

    let overlap_summary = verify_verify_overlap_wrapper(partition, catalog)?;

    // Track full-corpus line counts per witness and normalized full docs before subsetting.
    let mut witness_line_coverage: BTreeMap<String, usize> = BTreeMap::new();
    let mut full_docs: BTreeMap<(String, String), NormalizedWitnessDocument> = BTreeMap::new();
    let mut input_source_digests: BTreeMap<String, String> = BTreeMap::new();

    for sid in &spec.source_ids {
        let source = &catalog.sources[sid];
        if let Some(sha) = &source.content_sha256 {
            input_source_digests.insert(sid.clone(), sha.clone());
        }
    }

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
            input_source_digests.insert(wid.clone(), norm_doc.source_raw_sha256.clone());
            witness_line_coverage
                .entry(wid.clone())
                .or_insert(norm_doc.total_lines);
            full_docs.insert((wid.clone(), pid.clone()), norm_doc);
        }
    }

    let mut direct_observations: BTreeMap<
        PartitionRole,
        BTreeMap<String, DirectPartitionObservation>,
    > = BTreeMap::new();
    let mut normalization_dependent_measurements: BTreeMap<
        PartitionRole,
        BTreeMap<String, NormalizationDependentMeasurement>,
    > = BTreeMap::new();
    let mut normalization_sensitivity_notes: BTreeMap<PartitionRole, Vec<String>> = BTreeMap::new();
    let mut interpretation_dependent_measurements: BTreeMap<
        PartitionRole,
        Vec<WitnessComparisonResult>,
    > = BTreeMap::new();
    let mut partition_totals: BTreeMap<PartitionRole, PartitionTotals> = BTreeMap::new();

    for role in [
        PartitionRole::Development,
        PartitionRole::Validation,
        PartitionRole::HeldOut,
    ] {
        let role_items = partition.units_for(role);
        if role_items.is_empty() {
            continue;
        }
        let mut role_direct = BTreeMap::new();
        let mut role_norm = BTreeMap::new();
        let mut role_lines = 0usize;
        let mut role_confirmed_tokens = 0u64;
        let mut role_excluded_tokens = 0u64;

        for ((wid, pid), full_doc) in &full_docs {
            let subset_doc = filter_normalized_doc_to_role(full_doc, partition, role)?;
            let baseline = compute_witness_baseline(&subset_doc, &ctx.ngram_orders)?;
            let key = format!("{wid}@{pid}");

            role_lines += baseline.total_lines;
            role_confirmed_tokens += baseline.total_confirmed_tokens;
            role_excluded_tokens += baseline.uncertainty_exclusions.total_excluded_tokens;

            role_direct.insert(
                key.clone(),
                DirectPartitionObservation {
                    witness_id: wid.clone(),
                    profile_id: pid.clone(),
                    evidentiary_status: MeasurementEvidentiaryStatus::DirectCountFromTranscription,
                    folios: baseline.folios_measured.clone(),
                    per_folio_line_counts: baseline.per_folio_line_counts.clone(),
                    total_lines: baseline.total_lines,
                    total_raw_tokens: baseline.total_raw_tokens,
                    total_confirmed_tokens: baseline.total_confirmed_tokens,
                    total_confirmed_symbols: baseline.glyph_frequencies.total_confirmed_symbols,
                    uncertainty_exclusions: baseline.uncertainty_exclusions.clone(),
                    normalized_output_digest: baseline.normalized_output_digest.clone(),
                },
            );
            role_norm.insert(
                key,
                NormalizationDependentMeasurement {
                    evidentiary_note: format!(
                        "Measurements computed strictly within partition '{}' under normalization profile '{}'.",
                        role.as_str(),
                        pid
                    ),
                    baseline,
                },
            );
        }

        let mut role_notes = Vec::new();
        for wid in &spec.witness_ids {
            let cons_key = format!("{wid}@norm-eva-conservative-v1");
            let split_key = format!("{wid}@norm-eva-split-uncertain-space-v1");
            if let (Some(c), Some(s)) = (role_norm.get(&cons_key), role_norm.get(&split_key)) {
                role_notes.push(format!(
                    "{wid}: conservative confirmed_tokens={} (excluded_uncertain={}) vs split_uncertain_space confirmed_tokens={} (excluded_uncertain={})",
                    c.baseline.total_confirmed_tokens,
                    c.baseline.uncertainty_exclusions.total_excluded_tokens,
                    s.baseline.total_confirmed_tokens,
                    s.baseline.uncertainty_exclusions.total_excluded_tokens
                ));
            }
        }

        let mut role_cmps = Vec::with_capacity(spec.planned_comparisons.len());
        for cmp in &spec.planned_comparisons {
            let left_key = format!("{}@{}", cmp.left_witness_id, cmp.normalization_profile_id);
            let right_key = format!("{}@{}", cmp.right_witness_id, cmp.normalization_profile_id);
            let left = &role_norm
                .get(&left_key)
                .ok_or_else(|| {
                    VoynichError::Normalization(format!(
                        "planned comparison '{}' missing baseline for '{}' in partition '{}'",
                        cmp.comparison_id,
                        left_key,
                        role.as_str()
                    ))
                })?
                .baseline;
            let right = &role_norm
                .get(&right_key)
                .ok_or_else(|| {
                    VoynichError::Normalization(format!(
                        "planned comparison '{}' missing baseline for '{}' in partition '{}'",
                        cmp.comparison_id,
                        right_key,
                        role.as_str()
                    ))
                })?
                .baseline;
            role_cmps.push(compare_witness_baselines(
                &format!("{}::{}", cmp.comparison_id, role.as_str()),
                left,
                right,
                catalog,
            )?);
        }

        partition_totals.insert(
            role,
            PartitionTotals {
                folio_count: role_items.len(),
                witness_profile_runs: role_norm.len(),
                total_lines_across_runs: role_lines,
                total_confirmed_tokens_across_runs: role_confirmed_tokens,
                total_excluded_tokens_across_runs: role_excluded_tokens,
            },
        );
        direct_observations.insert(role, role_direct);
        normalization_dependent_measurements.insert(role, role_norm);
        normalization_sensitivity_notes.insert(role, role_notes);
        interpretation_dependent_measurements.insert(role, role_cmps);
    }

    let mut hypothesis_predictions = Vec::with_capacity(spec.hypothesis_ids.len());
    for hid in &spec.hypothesis_ids {
        let hyp = hypotheses
            .get(hid)
            .ok_or_else(|| VoynichError::Validation(format!("missing hypothesis '{}'", hid)))?;
        hypothesis_predictions.push(LockedHypothesisPredictionEntry {
            hypothesis_id: hyp.hypothesis_id.clone(),
            mechanism_family: hyp.mechanism_family.clone(),
            predictions: hyp.measurable_predictions.clone(),
            potential_falsifiers: hyp.potential_falsifiers.clone(),
        });
    }

    let corpus_scope_and_limitations =
        build_corpus_scope_limitations(catalog, witness_line_coverage);

    let known_limitations = vec![
        "This 6-folio corpus is a software-validation fixture and is NOT representative of the entire Voynich Manuscript.".into(),
        "Zero held-out conclusions may be generalized to the ~230+ excluded folios or unrepresented manuscript sections.".into(),
        "All registered hypotheses H1/H2/H3 currently carry prediction status 'not_yet_specified'; statistical baselines do not discriminate among them in M7D.".into(),
        "W-IT2A and W-VT0E derive from Takeshi Takahashi (1999) and are non-independent; W-CD2A-N and W-ZL3B-N pairwise independence is unknown where undocumented.".into(),
    ];

    let unsupported_conclusions = vec![
        "Statistical similarity between baseline distributions or future generators and held-out folios is NOT proof of historical authorship or physical mechanism causation.".into(),
        "Agreement between derived witnesses (e.g. W-IT2A vs W-VT0E) must NOT be interpreted as independent manuscript corroboration.".into(),
        "Passing deterministic held-out verification demonstrates software and provenance reproducibility ONLY, NOT scientific validity of H1, H2, or H3.".into(),
        "Section-level separation on a single biological folio (f75r) cannot establish cross-manuscript generalization.".into(),
    ];

    let evaluation_results = HeldOutEvaluationOutcome {
        outcome_classification: OutcomeClassification::InsufficientEvidence,
        outcome_rationale: "Executed strictly locked section-level held-out evaluation on the 6-folio validation fixture. Registered hypotheses carry 'not_yet_specified' quantitative predictions in M7D and the fixture covers only 6 folios; per research protocol, outcome classification remains InsufficientEvidence.".into(),
        is_validation_fixture_only: true,
        partition_totals,
    };

    let mut report = HeldOutEvaluationReport {
        schema_version: HELD_OUT_REPORT_SCHEMA_VERSION.into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        experiment_lock_digest: ctx.lock_digest.clone(),
        evaluation_mode,
        corpus_id: catalog.corpus_id.clone(),
        corpus_catalog_digest: ctx.catalog_digest.clone(),
        hypothesis_registry_digest: ctx.hypothesis_registry_digest.clone(),
        partition_id: partition.partition_id.clone(),
        partition_digest: part_summary.partition_digest.clone(),
        implementation_version: spec.implementation_version.clone(),
        random_seed: spec.random_seed,
        partition_overlap_check: overlap_summary,
        direct_observations,
        normalization_dependent_measurements,
        normalization_sensitivity_notes,
        interpretation_dependent_measurements,
        hypothesis_predictions,
        evaluation_results,
        corpus_scope_and_limitations,
        known_limitations: known_limitations.clone(),
        unsupported_conclusions,
        report_digest: None,
    };
    let report_digest = report.compute_digest()?;
    report.report_digest = Some(report_digest.clone());

    let mut output_artifact_digests = BTreeMap::new();
    output_artifact_digests.insert("held_out_report".into(), report_digest);

    let manifest = ExperimentReproducibilityManifest {
        schema_version: REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION.into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        experiment_lock_digest: ctx.lock_digest,
        hypothesis_registry_digest: ctx.hypothesis_registry_digest,
        corpus_catalog_digest: ctx.catalog_digest,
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

fn verify_verify_overlap_wrapper(
    partition: &PartitionManifest,
    catalog: &VoynichCorpusCatalog,
) -> Result<PartitionOverlapSummary> {
    let summary = verify_partition_overlap(partition, catalog)?;
    if summary.cross_witness_folio_leakage_detected {
        return Err(VoynichError::Validation(format!(
            "partition '{}' exhibits folio overlap across roles",
            partition.partition_id
        )));
    }
    if summary.cross_role_shared_sections > 0 {
        return Err(VoynichError::Validation(format!(
            "partition '{}' shares {} section(s) across partition roles",
            partition.partition_id, summary.cross_role_shared_sections
        )));
    }
    Ok(summary)
}

/// Independently verify a stored held-out report and reproducibility manifest by
/// validating all locks/inputs and RE-EXECUTING the experiment from scratch.
/// Refuses to trust self-reported embedded hashes without full recomputation.
pub fn verify_held_out_bundle(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    partition: &PartitionManifest,
    case_root: &Path,
    stored_report: &HeldOutEvaluationReport,
    stored_manifest: &ExperimentReproducibilityManifest,
) -> Result<IndependentVerificationReport> {
    let stored_report_digest = stored_report.verify_digest()?;
    let stored_manifest_digest = stored_manifest.verify_deterministic_digest()?;

    let verification_volatile = VolatileExecutionInfo {
        executed_at_utc: "verification-rerun".into(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        host_label: None,
        git_commit: None,
        tool_command: Some("verify_held_out_bundle".into()),
    };

    let (fresh_report, fresh_manifest) = run_held_out_experiment(
        spec,
        catalog,
        hypotheses,
        partition,
        case_root,
        verification_volatile,
    )?;

    if stored_report.experiment_id != fresh_report.experiment_id
        || stored_manifest.experiment_id != fresh_manifest.experiment_id
    {
        return Err(VoynichError::IntegrityMismatch(format!(
            "experiment_id mismatch during verification: expected '{}', report has '{}', manifest has '{}'",
            fresh_report.experiment_id, stored_report.experiment_id, stored_manifest.experiment_id
        )));
    }
    if stored_report.experiment_lock_digest != fresh_report.experiment_lock_digest
        || stored_manifest.experiment_lock_digest != fresh_manifest.experiment_lock_digest
    {
        return Err(VoynichError::IntegrityMismatch(format!(
            "experiment_lock_digest mismatch during verification: recomputed={}, report={}, manifest={}",
            fresh_report.experiment_lock_digest,
            stored_report.experiment_lock_digest,
            stored_manifest.experiment_lock_digest
        )));
    }
    if stored_report.partition_digest != fresh_report.partition_digest
        || stored_manifest.partition_manifest_digest != fresh_manifest.partition_manifest_digest
    {
        return Err(VoynichError::IntegrityMismatch(format!(
            "partition digest mismatch during verification: recomputed={}, report={}",
            fresh_report.partition_digest, stored_report.partition_digest
        )));
    }

    let fresh_report_digest = fresh_report.verify_digest()?;
    if stored_report_digest != fresh_report_digest || stored_report != &fresh_report {
        return Err(VoynichError::IntegrityMismatch(format!(
            "independent re-execution report mismatch: stored={}, recomputed={}",
            stored_report_digest, fresh_report_digest
        )));
    }

    let fresh_manifest_digest = fresh_manifest.verify_deterministic_digest()?;
    if stored_manifest_digest != fresh_manifest_digest
        || stored_manifest.input_source_digests != fresh_manifest.input_source_digests
        || stored_manifest.normalization_profile_digests
            != fresh_manifest.normalization_profile_digests
        || stored_manifest.output_artifact_digests != fresh_manifest.output_artifact_digests
    {
        return Err(VoynichError::IntegrityMismatch(format!(
            "independent re-execution manifest mismatch: stored={}, recomputed={}",
            stored_manifest_digest, fresh_manifest_digest
        )));
    }

    Ok(IndependentVerificationReport {
        verified: true,
        experiment_id: fresh_report.experiment_id,
        recomputed_lock_digest: fresh_report.experiment_lock_digest,
        recomputed_partition_digest: fresh_report.partition_digest,
        recomputed_report_digest: fresh_report_digest,
        recomputed_manifest_deterministic_digest: fresh_manifest_digest,
        volatile_metadata_ignored: true,
        verified_input_sources: fresh_manifest.input_source_digests.len(),
        verified_partitions: fresh_report.evaluation_results.partition_totals.len(),
    })
}
