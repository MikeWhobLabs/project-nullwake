//! Versioned evaluation protocol with experiment-runner access isolation
//! separating Development/Validation access from locked Held-Out evaluation (M8B).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nullwake_research::{
    hash_json, CaseId, EvaluationMode, ExperimentLifecycleState, ExperimentReproducibilityManifest,
    HypothesisRegistry, LockedExperimentDefinition, OutcomeClassification, PartitionManifest,
    PartitionRole, VolatileExecutionInfo, REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION,
};
use serde::{Deserialize, Serialize};

use crate::baseline::{
    compute_witness_baseline, extract_ngram_orders, verify_locked_spec_against_catalog,
    WitnessBaselineMeasurement,
};
use crate::corpus::VoynichCorpusCatalog;
use crate::error::{Result, VoynichError};
use crate::folio::FolioId;
use crate::held_out::{validate_partition_against_corpus, PartitionValidationSummary};
use crate::metrics::{
    compare_research_metrics, compute_research_metrics, PairwiseMetricSensitivity,
    WitnessResearchMetrics,
};
use crate::normalize::NormalizedWitnessDocument;

pub const EVALUATION_PROTOCOL_VERSION: &str = "1.0.0";
pub const RESEARCH_EVALUATION_REPORT_SCHEMA_VERSION: &str = "1.0.0";

/// Versioned model-independent evaluation configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationConfig {
    pub protocol_version: String,
    pub bootstrap_seed: u64,
    pub bootstrap_replicates: usize,
    pub smoothing_alpha_milli: u64,
    pub ngram_orders: Vec<usize>,
}

impl EvaluationConfig {
    pub fn default_m8b() -> Self {
        Self {
            protocol_version: EVALUATION_PROTOCOL_VERSION.into(),
            bootstrap_seed: 0,
            bootstrap_replicates: 200,
            smoothing_alpha_milli: 0,
            ngram_orders: vec![2, 3],
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.protocol_version != EVALUATION_PROTOCOL_VERSION {
            return Err(VoynichError::Validation(format!(
                "unsupported evaluation protocol_version '{}'",
                self.protocol_version
            )));
        }
        if self.bootstrap_replicates == 0 {
            return Err(VoynichError::Validation(
                "bootstrap_replicates must be > 0".into(),
            ));
        }
        if self.ngram_orders.is_empty() {
            return Err(VoynichError::Validation(
                "ngram_orders cannot be empty".into(),
            ));
        }
        Ok(())
    }
}

/// Subset of normalized witness data for a single partition role, tracking any
/// folios omitted because a partial-coverage witness (e.g. `W-CD2A`) lacks them.
pub struct RoleNormalizedSlice {
    pub doc: NormalizedWitnessDocument,
    pub missing_folios: Vec<FolioId>,
}

pub fn subset_doc_for_role_partial_aware(
    full_doc: &NormalizedWitnessDocument,
    partition: &PartitionManifest,
    role: PartitionRole,
) -> Result<Option<RoleNormalizedSlice>> {
    let assigned: Vec<FolioId> = partition
        .units_for(role)
        .into_iter()
        .map(|item| FolioId::new(&item.unit_id))
        .collect::<Result<Vec<_>>>()?;

    let mut folios = BTreeMap::new();
    let mut missing_folios = Vec::new();
    let mut total_lines = 0usize;
    let mut total_uncertainty_markers = 0usize;

    for fid in &assigned {
        if let Some(lines) = full_doc.folios.get(fid) {
            total_lines += lines.len();
            total_uncertainty_markers += lines
                .iter()
                .map(|l| l.uncertainty_spans.len())
                .sum::<usize>();
            folios.insert(fid.clone(), lines.clone());
        } else {
            missing_folios.push(fid.clone());
        }
    }

    if folios.is_empty() {
        return Ok(None);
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
    Ok(Some(RoleNormalizedSlice {
        doc: subset,
        missing_folios,
    }))
}

/// Access-isolated view exposing ONLY `Development` and `Validation` folios to
/// model-development / exploratory workflows; structurally omits `HeldOut` folios.
#[derive(Debug, Clone)]
pub struct DevelopmentValidationView {
    pub catalog_digest: String,
    pub partition_summary: PartitionValidationSummary,
    allowed_folios_by_role: BTreeMap<PartitionRole, BTreeSet<FolioId>>,
    held_out_excluded_folios: BTreeSet<FolioId>,
    docs: BTreeMap<(PartitionRole, String, String), NormalizedWitnessDocument>,
    missing_coverage_notes: Vec<String>,
}

impl DevelopmentValidationView {
    pub fn load(
        catalog: &VoynichCorpusCatalog,
        partition: &PartitionManifest,
        case_root: &Path,
        witness_ids: &[String],
        profile_ids: &[String],
    ) -> Result<Self> {
        let catalog_digest = catalog.verify_embedded_digest()?;
        let partition_summary = validate_partition_against_corpus(partition, catalog)?;

        let mut allowed_folios_by_role: BTreeMap<PartitionRole, BTreeSet<FolioId>> =
            BTreeMap::new();
        for role in [PartitionRole::Development, PartitionRole::Validation] {
            let set = partition
                .units_for(role)
                .into_iter()
                .map(|i| FolioId::new(&i.unit_id))
                .collect::<Result<BTreeSet<_>>>()?;
            if !set.is_empty() {
                allowed_folios_by_role.insert(role, set);
            }
        }
        let held_out_excluded_folios = partition
            .units_for(PartitionRole::HeldOut)
            .into_iter()
            .map(|i| FolioId::new(&i.unit_id))
            .collect::<Result<BTreeSet<_>>>()?;

        let mut docs = BTreeMap::new();
        let mut missing_coverage_notes = Vec::new();

        for wid in witness_ids {
            let witness = catalog.witnesses.get(wid).ok_or_else(|| {
                VoynichError::Validation(format!("unknown witness '{wid}' in Dev/Val view"))
            })?;
            for pid in profile_ids {
                let profile = catalog.normalization_profiles.get(pid).ok_or_else(|| {
                    VoynichError::Normalization(format!("unknown profile '{pid}' in Dev/Val view"))
                })?;
                if !profile.target_alphabets.contains(&witness.alphabet) {
                    continue;
                }
                let full_doc = catalog.normalize_witness(case_root, wid, pid)?;
                for role in [PartitionRole::Development, PartitionRole::Validation] {
                    if !allowed_folios_by_role.contains_key(&role) {
                        continue;
                    }
                    match subset_doc_for_role_partial_aware(&full_doc, partition, role)? {
                        Some(slice) => {
                            if !slice.missing_folios.is_empty() {
                                missing_coverage_notes.push(format!(
                                    "{wid}@{pid} in '{}': missing {} assigned folio(s) ({:?})",
                                    role.as_str(),
                                    slice.missing_folios.len(),
                                    slice
                                        .missing_folios
                                        .iter()
                                        .map(|f| f.as_str())
                                        .collect::<Vec<_>>()
                                ));
                            }
                            docs.insert((role, wid.clone(), pid.clone()), slice.doc);
                        }
                        None => {
                            missing_coverage_notes.push(format!(
                                "{wid}@{pid} has zero folio coverage in partition '{}'; omitted cleanly without imputation.",
                                role.as_str()
                            ));
                        }
                    }
                }
            }
        }

        Ok(Self {
            catalog_digest,
            partition_summary,
            allowed_folios_by_role,
            held_out_excluded_folios,
            docs,
            missing_coverage_notes,
        })
    }

    /// Inspect normalized lines strictly within `Development` or `Validation`.
    /// Passing `PartitionRole::HeldOut` fails unconditionally at the API boundary.
    pub fn document(
        &self,
        role: PartitionRole,
        witness_id: &str,
        profile_id: &str,
    ) -> Result<&NormalizedWitnessDocument> {
        if role == PartitionRole::HeldOut {
            return Err(VoynichError::Validation(
                "access control violation: DevelopmentValidationView structurally excludes PartitionRole::HeldOut"
                    .into(),
            ));
        }
        self.docs
            .get(&(role, witness_id.to_string(), profile_id.to_string()))
            .ok_or_else(|| {
                VoynichError::Validation(format!(
                    "no normalized slice for {}@{} in '{}'",
                    witness_id,
                    profile_id,
                    role.as_str()
                ))
            })
    }

    pub fn accessible_folios(&self, role: PartitionRole) -> Result<&BTreeSet<FolioId>> {
        if role == PartitionRole::HeldOut {
            return Err(VoynichError::Validation(
                "access control violation: held-out folios cannot be queried through DevelopmentValidationView"
                    .into(),
            ));
        }
        self.allowed_folios_by_role.get(&role).ok_or_else(|| {
            VoynichError::Validation(format!("no folios in role '{}'", role.as_str()))
        })
    }

    pub fn held_out_count(&self) -> usize {
        self.held_out_excluded_folios.len()
    }

    /// Evaluate Dev/Val metrics exclusively without loading or scoring Held-Out folios.
    pub fn evaluate_dev_val(
        &self,
        catalog: &VoynichCorpusCatalog,
        config: &EvaluationConfig,
    ) -> Result<DevValEvaluationResult> {
        config.validate()?;
        let mut per_role_metrics: BTreeMap<
            PartitionRole,
            BTreeMap<String, WitnessResearchMetrics>,
        > = BTreeMap::new();
        for ((role, wid, pid), doc) in &self.docs {
            let m = compute_research_metrics(
                doc,
                catalog,
                config.bootstrap_seed,
                config.bootstrap_replicates,
                config.smoothing_alpha_milli,
            )?;
            per_role_metrics
                .entry(*role)
                .or_default()
                .insert(format!("{wid}@{pid}"), m);
        }
        Ok(DevValEvaluationResult {
            protocol_version: config.protocol_version.clone(),
            partition_id: self.partition_summary.partition_id.clone(),
            partition_digest: self.partition_summary.partition_digest.clone(),
            held_out_excluded_count: self.held_out_excluded_folios.len(),
            missing_coverage_notes: self.missing_coverage_notes.clone(),
            per_role_metrics,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevValEvaluationResult {
    pub protocol_version: String,
    pub partition_id: String,
    pub partition_digest: String,
    pub held_out_excluded_count: usize,
    pub missing_coverage_notes: Vec<String>,
    pub per_role_metrics: BTreeMap<PartitionRole, BTreeMap<String, WitnessResearchMetrics>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResearchEvaluationReport {
    pub schema_version: String,
    pub protocol_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    pub experiment_lock_digest: String,
    pub evaluation_mode: EvaluationMode,
    pub corpus_id: String,
    pub corpus_catalog_digest: String,
    pub hypothesis_registry_digest: String,
    pub partition_summary: PartitionValidationSummary,
    pub evaluation_config: EvaluationConfig,
    pub access_isolation_note: String,
    pub missing_partition_coverage: Vec<String>,
    pub per_partition_metrics: BTreeMap<PartitionRole, BTreeMap<String, WitnessResearchMetrics>>,
    pub per_partition_sensitivities: BTreeMap<PartitionRole, Vec<PairwiseMetricSensitivity>>,
    pub outcome_classification: OutcomeClassification,
    pub outcome_rationale: String,
    pub known_limitations: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_digest: Option<String>,
}

impl ResearchEvaluationReport {
    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.report_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn verify_digest(&self) -> Result<String> {
        let embedded = self.report_digest.as_ref().ok_or_else(|| {
            VoynichError::Validation(format!(
                "research evaluation report '{}' missing report_digest",
                self.experiment_id
            ))
        })?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(VoynichError::IntegrityMismatch(format!(
                "research evaluation report '{}' digest mismatch: embedded={}, computed={}",
                self.experiment_id, embedded, computed
            )));
        }
        Ok(computed)
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let report: Self = serde_json::from_slice(&bytes)?;
        if report.schema_version != RESEARCH_EVALUATION_REPORT_SCHEMA_VERSION {
            return Err(VoynichError::Validation(format!(
                "unsupported research evaluation report schema_version '{}'",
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

/// Locked full-corpus evaluation runner enforcing Verified Partition + Locked Spec
/// before evaluating Development, Validation, and Held-Out metrics cleanly.
pub struct LockedHeldOutEvaluationRunner;

impl LockedHeldOutEvaluationRunner {
    pub fn execute(
        spec: &LockedExperimentDefinition,
        catalog: &VoynichCorpusCatalog,
        hypotheses: &HypothesisRegistry,
        partition: &PartitionManifest,
        case_root: &Path,
        config: &EvaluationConfig,
        volatile_metadata: VolatileExecutionInfo,
    ) -> Result<(ResearchEvaluationReport, ExperimentReproducibilityManifest)> {
        config.validate()?;
        volatile_metadata.validate()?;

        let ctx = verify_locked_spec_against_catalog(spec, catalog, hypotheses, case_root)?;
        let part_summary = validate_partition_against_corpus(partition, catalog)?;
        if spec.lifecycle_state != ExperimentLifecycleState::PredictionsLocked {
            return Err(VoynichError::Validation(
                "LockedHeldOutEvaluationRunner requires PredictionsLocked experiment".into(),
            ));
        }

        let locked_pid = spec.partition_id.as_deref().ok_or_else(|| {
            VoynichError::Validation("experiment does not bind partition_id".into())
        })?;
        let locked_pdig = spec.partition_manifest_digest.as_deref().ok_or_else(|| {
            VoynichError::Validation("experiment does not bind partition_manifest_digest".into())
        })?;
        if locked_pid != partition.partition_id || locked_pdig != part_summary.partition_digest {
            return Err(VoynichError::IntegrityMismatch(format!(
                "partition mismatch: locked ({}, {}) vs provided ({}, {})",
                locked_pid, locked_pdig, partition.partition_id, part_summary.partition_digest
            )));
        }

        let evaluation_mode = spec.evaluation_mode.ok_or_else(|| {
            VoynichError::Validation("experiment must declare evaluation_mode".into())
        })?;

        let ngram_orders = extract_ngram_orders(spec)?;
        let mut effective_cfg = config.clone();
        effective_cfg.ngram_orders = ngram_orders.clone();

        let mut input_source_digests: BTreeMap<String, String> = BTreeMap::new();
        for sid in &spec.source_ids {
            if let Some(sha) = &catalog.sources[sid].content_sha256 {
                input_source_digests.insert(sid.clone(), sha.clone());
            }
        }

        let mut full_docs: BTreeMap<(String, String), NormalizedWitnessDocument> = BTreeMap::new();
        for wid in &spec.witness_ids {
            let witness = &catalog.witnesses[wid];
            for pid in &spec.normalization_profile_ids {
                let profile = &catalog.normalization_profiles[pid];
                if !profile.target_alphabets.contains(&witness.alphabet) {
                    continue;
                }
                let doc = catalog.normalize_witness(case_root, wid, pid)?;
                input_source_digests.insert(wid.clone(), doc.source_raw_sha256.clone());
                full_docs.insert((wid.clone(), pid.clone()), doc);
            }
        }

        let mut missing_partition_coverage: Vec<String> = Vec::new();
        let mut per_partition_metrics: BTreeMap<
            PartitionRole,
            BTreeMap<String, WitnessResearchMetrics>,
        > = BTreeMap::new();
        let mut per_partition_sensitivities: BTreeMap<
            PartitionRole,
            Vec<PairwiseMetricSensitivity>,
        > = BTreeMap::new();

        for role in [
            PartitionRole::Development,
            PartitionRole::Validation,
            PartitionRole::HeldOut,
        ] {
            let units = partition.units_for(role);
            if units.is_empty() {
                continue;
            }
            let mut role_metrics: BTreeMap<String, WitnessResearchMetrics> = BTreeMap::new();
            let mut role_baselines: BTreeMap<String, WitnessBaselineMeasurement> = BTreeMap::new();

            for ((wid, pid), full_doc) in &full_docs {
                match subset_doc_for_role_partial_aware(full_doc, partition, role)? {
                    Some(slice) => {
                        if !slice.missing_folios.is_empty() {
                            missing_partition_coverage.push(format!(
                                "{wid}@{pid} in '{}': {} folio(s) unrecorded ({:?})",
                                role.as_str(),
                                slice.missing_folios.len(),
                                slice
                                    .missing_folios
                                    .iter()
                                    .map(|f| f.as_str())
                                    .collect::<Vec<_>>()
                            ));
                        }
                        let key = format!("{wid}@{pid}");
                        let m = compute_research_metrics(
                            &slice.doc,
                            catalog,
                            effective_cfg.bootstrap_seed,
                            effective_cfg.bootstrap_replicates,
                            effective_cfg.smoothing_alpha_milli,
                        )?;
                        let b = compute_witness_baseline(&slice.doc, &ngram_orders)?;
                        role_metrics.insert(key.clone(), m);
                        role_baselines.insert(key, b);
                    }
                    None => {
                        missing_partition_coverage.push(format!(
                            "{wid}@{pid} has zero folio coverage in partition '{}'; omitted without imputation.",
                            role.as_str()
                        ));
                    }
                }
            }

            let mut sensitivities = Vec::new();
            for cmp in &spec.planned_comparisons {
                let lk = format!("{}@{}", cmp.left_witness_id, cmp.normalization_profile_id);
                let rk = format!("{}@{}", cmp.right_witness_id, cmp.normalization_profile_id);
                if let (Some(lm), Some(lb), Some(rm), Some(rb)) = (
                    role_metrics.get(&lk),
                    role_baselines.get(&lk),
                    role_metrics.get(&rk),
                    role_baselines.get(&rk),
                ) {
                    sensitivities.push(compare_research_metrics(lm, lb, rm, rb, catalog)?);
                } else {
                    missing_partition_coverage.push(format!(
                        "planned comparison '{}' skipped in '{}' due to incomplete witness coverage",
                        cmp.comparison_id,
                        role.as_str()
                    ));
                }
            }

            // Also compare normalization sensitivity (conservative vs split_uncertain_space)
            for wid in &spec.witness_ids {
                let ck = format!("{wid}@norm-eva-conservative-v1");
                let sk = format!("{wid}@norm-eva-split-uncertain-space-v1");
                if let (Some(cm), Some(cb), Some(sm), Some(sb)) = (
                    role_metrics.get(&ck),
                    role_baselines.get(&ck),
                    role_metrics.get(&sk),
                    role_baselines.get(&sk),
                ) {
                    sensitivities.push(compare_research_metrics(cm, cb, sm, sb, catalog)?);
                }
            }

            per_partition_metrics.insert(role, role_metrics);
            per_partition_sensitivities.insert(role, sensitivities);
        }

        let known_limitations = vec![
            "M8B establishes corpus infrastructure, multi-axis partition isolation, research metrics, and correlated block bootstrap ONLY; no candidate H1/H2/H3 generative models are executed yet.".into(),
            "W-IT2A and W-VT0E both derive from Takeshi Takahashi (1999) and are non-independent; W-VT0E is retained strictly as a derivative sensitivity control.".into(),
            "W-CD2A (Currier-D'Imperio) covers 52/80 folios (Q1, Q6, Q13) and omits Q11, Q17, and Q19 without imputation.".into(),
            "Currier language ($L=?) on astrological foldout Q11 (8 folios) is preserved explicitly as 'unknown' rather than guessed from neighboring quires.".into(),
            "Block bootstrap assumes quires/folios are exchangeable blocks; small quire counts (<3 quires inside a single role) cannot support meaningful quire-level confidence intervals.".into(),
        ];

        let mut report = ResearchEvaluationReport {
            schema_version: RESEARCH_EVALUATION_REPORT_SCHEMA_VERSION.into(),
            protocol_version: effective_cfg.protocol_version.clone(),
            case_id: spec.case_id.clone(),
            experiment_id: spec.experiment_id.clone(),
            experiment_lock_digest: ctx.lock_digest.clone(),
            evaluation_mode,
            corpus_id: catalog.corpus_id.clone(),
            corpus_catalog_digest: ctx.catalog_digest.clone(),
            hypothesis_registry_digest: ctx.hypothesis_registry_digest.clone(),
            partition_summary: part_summary,
            evaluation_config: effective_cfg,
            access_isolation_note: "Development/Validation model fitting interfaces use DevelopmentValidationView (structurally excluding HeldOut folios); final held-out evaluation runs exclusively through LockedHeldOutEvaluationRunner under verified PredictionLocks.".into(),
            missing_partition_coverage,
            per_partition_metrics,
            per_partition_sensitivities,
            outcome_classification: OutcomeClassification::InsufficientEvidence,
            outcome_rationale: "M8B model-independent evaluation infrastructure run across verified multi-quire corpus partitions; candidate generators remain deferred to M8C, so OutcomeClassification remains InsufficientEvidence.".into(),
            known_limitations: known_limitations.clone(),
            report_digest: None,
        };
        let report_digest = report.compute_digest()?;
        report.report_digest = Some(report_digest.clone());

        let mut output_artifact_digests = BTreeMap::new();
        output_artifact_digests.insert("research_evaluation_report".into(), report_digest);

        let manifest = ExperimentReproducibilityManifest {
            schema_version: REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION.into(),
            case_id: spec.case_id.clone(),
            experiment_id: spec.experiment_id.clone(),
            experiment_lock_digest: ctx.lock_digest,
            hypothesis_registry_digest: ctx.hypothesis_registry_digest,
            corpus_catalog_digest: ctx.catalog_digest,
            partition_id: Some(partition.partition_id.clone()),
            partition_manifest_digest: Some(report.partition_summary.partition_digest.clone()),
            input_source_digests,
            normalization_profile_digests: spec.normalization_profile_digests.clone(),
            implementation_version: spec.implementation_version.clone(),
            random_seed: Some(config.bootstrap_seed),
            output_artifact_digests,
            known_limitations,
            volatile_metadata,
            deterministic_digest: None,
        }
        .with_deterministic_digest()?;

        Ok((report, manifest))
    }
}

/// Independently verify a M8B research evaluation bundle by re-executing from raw
/// bytes on disk and comparing full canonical outputs while ignoring volatile metadata.
pub fn verify_research_evaluation_bundle(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    partition: &PartitionManifest,
    case_root: &Path,
    stored_report: &ResearchEvaluationReport,
    stored_manifest: &ExperimentReproducibilityManifest,
) -> Result<()> {
    let stored_report_digest = stored_report.verify_digest()?;
    let stored_manifest_digest = stored_manifest.verify_deterministic_digest()?;

    let verification_volatile = VolatileExecutionInfo {
        executed_at_utc: "verification-rerun".into(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        host_label: None,
        git_commit: None,
        tool_command: Some("verify_research_evaluation_bundle".into()),
    };

    let (fresh_report, fresh_manifest) = LockedHeldOutEvaluationRunner::execute(
        spec,
        catalog,
        hypotheses,
        partition,
        case_root,
        &stored_report.evaluation_config,
        verification_volatile,
    )?;

    let fresh_report_digest = fresh_report.verify_digest()?;
    if stored_report_digest != fresh_report_digest || stored_report != &fresh_report {
        return Err(VoynichError::IntegrityMismatch(format!(
            "research evaluation report mismatch on independent rerun: stored={}, recomputed={}",
            stored_report_digest, fresh_report_digest
        )));
    }
    let fresh_manifest_digest = fresh_manifest.verify_deterministic_digest()?;
    if stored_manifest_digest != fresh_manifest_digest
        || stored_manifest.input_source_digests != fresh_manifest.input_source_digests
        || stored_manifest.output_artifact_digests != fresh_manifest.output_artifact_digests
    {
        return Err(VoynichError::IntegrityMismatch(format!(
            "research reproducibility manifest mismatch on independent rerun: stored={}, recomputed={}",
            stored_manifest_digest, fresh_manifest_digest
        )));
    }
    Ok(())
}
