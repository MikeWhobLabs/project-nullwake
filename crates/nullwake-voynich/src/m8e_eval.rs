//! M8E-A: Frozen Model Package, Evidence Exposure Audit, Eligibility Guard,
//! Group-Aware Paired Evaluation + 2,000-Replicate Cluster Bootstrap, and
//! Standalone Evaluator Package + Synthetic Fixture Generator.
//!
//! Prior milestone modules (`generators.rs`, `comparative.rs`, `ablation.rs`,
//! `dose_response.rs`) remain unmodified. M8E-A stops strictly before acquiring
//! or inspecting any real unexamined Voynich manuscript material.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nullwake_research::{
    hash_bytes, hash_json, CanonicalParamValue, CaseId, EvaluationMode, ExperimentLifecycleState,
    ExperimentReproducibilityManifest, GroupingConstraint, HypothesisRegistry,
    LockedExperimentDefinition, MeasurementDefinitionRef, OutcomeClassification,
    PartitionGroupingRule, PartitionItem, PartitionManifest, PartitionRole, PlannedComparisonSpec,
    VolatileExecutionInfo, CANONICAL_NO_FLOAT_DIGEST_STRATEGY, LOCKED_EXPERIMENT_SCHEMA_VERSION,
    PARTITION_MANIFEST_SCHEMA_VERSION, REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION,
};
use serde::{Deserialize, Serialize};

use crate::ablation::{
    compute_matched_vocab_comparison, m8d_canonical_complexity, M8dWheelConfig, M8dWheelGenerator,
    MatchedVocabComparison,
};
use crate::baseline::{compute_witness_baseline, WitnessBaselineMeasurement};
use crate::comparative::LatinControlMetadata;
use crate::corpus::{validate_corpus_on_disk, VoynichCorpusCatalog, CORPUS_CATALOG_SCHEMA_VERSION};
use crate::dose_response::{
    build_m8d1_dose_response_suite, compute_dose_complexity, DoseConfig, DoseGenerator,
};
use crate::error::{Result, VoynichError};
use crate::eval_protocol::subset_doc_for_role_partial_aware;
use crate::folio::{FolioId, FolioMetadata, ManuscriptSection};
use crate::generators::{
    build_generated_corpus_slice, dev_confirmed_tokens_and_line_lengths,
    fit_h1_wheel_candidates_on_dev, GeneratedCorpusSlice, H1WheelConfig, H1WheelGenerator,
    H2VerboseCipherModel, H3DeferredSpec, N0IidSymbolModel, N1TokenShuffleModel, N2CharMarkovModel,
    SplitMix64,
};
use crate::held_out::validate_partition_against_corpus;
use crate::metrics::{compute_research_metrics, WitnessResearchMetrics};
use crate::normalize::{
    currier_conservative_v1, eva_conservative_v1, eva_split_uncertain_space_v1,
    NormalizedWitnessDocument,
};
use crate::source::{LicenseStatus, SourceArtifact, SourceKind, SOURCE_ARTIFACT_SCHEMA_VERSION};
use crate::witness::{
    assess_witness_pair_independence, TranscriptionAlphabet, TranscriptionFileFormat,
    TranscriptionLineage, TranscriptionWitness, WitnessIndependenceAssessment,
    WitnessIndependenceKind, WITNESS_SCHEMA_VERSION,
};

pub const M8E_PACKAGE_SCHEMA_VERSION: &str = "1.0.0";
pub const M8E_EXPOSURE_SCHEMA_VERSION: &str = "1.0.0";
pub const M8E_REPORT_SCHEMA_VERSION: &str = "1.0.0";

pub const M8E_MIN_FOLIOS: usize = 60;
pub const M8E_MIN_QUIRES: usize = 3;
pub const M8E_DEFAULT_BOOTSTRAP_REPLICATES: usize = 2000;

pub const EXCLUDED_QUIRES: [&str; 6] = ["Q1", "Q6", "Q11", "Q13", "Q17", "Q19"];

// ---------------------------------------------------------------------------
// 1. Frozen Model Package (9 Self-Contained Models + Exact SHA-256 Digests)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrozenN1ModelStub {
    pub model_id: String,
    pub dev_token_multiset_digest: String,
    pub unique_dev_types: usize,
    pub line_lengths_count: usize,
}

impl FrozenN1ModelStub {
    pub fn model_digest(&self) -> Result<String> {
        Ok(hash_json(&(
            &self.model_id,
            &self.dev_token_multiset_digest,
            self.unique_dev_types,
            self.line_lengths_count,
        ))?)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrozenModelDigestEntry {
    pub model_id: String,
    pub model_role: String,
    pub hypothesis_family: String,
    pub model_version: String,
    pub is_stochastic: bool,
    pub expected_digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrozenModelPackage {
    pub schema_version: String,
    pub package_id: String,
    pub milestone_freeze_tag: String,
    pub derived_from_corpus_id: String,
    pub derived_from_partition_role: String,
    pub selection_rationale: String,
    pub dev_line_lengths: Vec<usize>,
    pub pliny_control_meta: LatinControlMetadata,
    pub pliny_control_text: String,
    // Primary deterministic mechanical finalist (M8D.1)
    pub m8d1_primary: DoseConfig,
    // Segregated stochastic comparator (M8D.1)
    pub m8d1_stochastic_comparator: DoseConfig,
    // Secondary historical mechanical comparators (M8C & M8D)
    pub m8c_original: H1WheelConfig,
    pub m8d_best_val: M8dWheelConfig,
    pub m8d_best_modified: M8dWheelConfig,
    // Statistical & encoded-language comparators
    pub n0_iid: N0IidSymbolModel,
    pub n1_dev_tokens: Vec<String>,
    pub n1_model_stub: FrozenN1ModelStub,
    pub n2_markov: N2CharMarkovModel,
    pub h2_pliny_cipher: H2VerboseCipherModel,
    pub h3_deferred_spec: H3DeferredSpec,
    pub frozen_manifest: Vec<FrozenModelDigestEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_digest: Option<String>,
}

impl FrozenModelPackage {
    /// Construct and verify the exact frozen 9-model snapshot strictly from
    /// committed M8B Development data and verified Pliny Book 20 Latin control.
    pub fn build_from_dev_corpus(m8b_research_dir: &Path) -> Result<Self> {
        let cat =
            VoynichCorpusCatalog::load_json(&m8b_research_dir.join("corpus_catalog_m8b_v1.json"))?;
        let part = PartitionManifest::load_json(
            &m8b_research_dir.join("partitions/part_m8b_80f_quire_section_v1.json"),
        )?;
        let full_zl =
            cat.normalize_witness(m8b_research_dir, "W-ZL3B", "norm-eva-conservative-v1")?;
        let dev_doc =
            subset_doc_for_role_partial_aware(&full_zl, &part, PartitionRole::Development)?
                .ok_or_else(|| VoynichError::Validation("missing M8B Development slice".into()))?
                .doc;

        let (_, dev_line_lengths) = dev_confirmed_tokens_and_line_lengths(&dev_doc);

        let latin_meta_path = m8b_research_dir.join("controls/pliny_nh20_latin_control_meta.json");
        let (pliny_control_meta, pliny_control_text) =
            LatinControlMetadata::load_and_verify(&latin_meta_path, m8b_research_dir)?;

        // M8C original (`H1-C4-VOLVELLE-NUDGE15`)
        let m8c_original = fit_h1_wheel_candidates_on_dev(&dev_doc)
            .into_iter()
            .find(|c| c.candidate_id == "H1-C4-VOLVELLE-NUDGE15")
            .ok_or_else(|| VoynichError::Validation("missing H1-C4".into()))?;

        // M8D best Val (`M8D-00-R4-CARRY`) & best modified (`M8D-01-R2-PREF-COREOFFSET`)
        let refit_m8d = crate::ablation::build_refit_grid_on_dev(&dev_doc, &m8c_original);
        let m8d_best_val = refit_m8d
            .iter()
            .find(|c| c.candidate_id == "M8D-00-R4-CARRY")
            .cloned()
            .ok_or_else(|| VoynichError::Validation("missing M8D-00-R4-CARRY".into()))?;
        let m8d_best_modified = refit_m8d
            .iter()
            .find(|c| c.candidate_id == "M8D-01-R2-PREF-COREOFFSET")
            .cloned()
            .ok_or_else(|| VoynichError::Validation("missing M8D-01-R2-PREF-COREOFFSET".into()))?;

        // M8D.1 deterministic finalist (`M8D1-C1-A125-BPER4`) & segregated stochastic (`M8D1-A-STOCH-125`)
        let m8d1_suite = build_m8d1_dose_response_suite(&dev_doc, &m8c_original)?;
        let m8d1_primary = m8d1_suite
            .iter()
            .find(|c| c.candidate_id == "M8D1-C1-A125-BPER4")
            .cloned()
            .ok_or_else(|| VoynichError::Validation("missing M8D1-C1-A125-BPER4".into()))?;
        let m8d1_stochastic_comparator = m8d1_suite
            .iter()
            .find(|c| c.candidate_id == "M8D1-A-STOCH-125")
            .cloned()
            .ok_or_else(|| VoynichError::Validation("missing M8D1-A-STOCH-125".into()))?;

        let n0_iid = N0IidSymbolModel::fit_on_dev(&dev_doc)?;
        let (n1_dev_tokens, _) = dev_confirmed_tokens_and_line_lengths(&dev_doc);
        let n1_raw = N1TokenShuffleModel::fit_on_dev(&dev_doc)?;
        let n1_model_stub = FrozenN1ModelStub {
            model_id: n1_raw.model_id.clone(),
            dev_token_multiset_digest: n1_raw.dev_token_multiset_digest.clone(),
            unique_dev_types: n1_raw.unique_dev_types,
            line_lengths_count: n1_raw.line_lengths.len(),
        };
        let n2_markov = N2CharMarkovModel::fit_on_dev(&dev_doc)?;
        let h2_pliny_cipher = H2VerboseCipherModel::build_on_dev(
            &dev_doc,
            &pliny_control_meta.source_id,
            &pliny_control_meta.content_sha256,
        )?;

        let frozen_manifest = vec![
            FrozenModelDigestEntry {
                model_id: m8d1_primary.candidate_id.clone(),
                model_role: "Primary Mechanical Candidate (Deterministic)".into(),
                hypothesis_family: "H1-M8D1-C".into(),
                model_version: m8d1_primary.model_version.clone(),
                is_stochastic: false,
                expected_digest: m8d1_primary.config_digest()?,
            },
            FrozenModelDigestEntry {
                model_id: m8c_original.candidate_id.clone(),
                model_role: "Secondary Mechanical Comparator (Original M8C)".into(),
                hypothesis_family: "H1-M8C".into(),
                model_version: m8c_original.model_version.clone(),
                is_stochastic: true,
                expected_digest: m8c_original.config_digest()?,
            },
            FrozenModelDigestEntry {
                model_id: m8d_best_val.candidate_id.clone(),
                model_role: "Secondary Mechanical Comparator (Best M8D Val)".into(),
                hypothesis_family: "H1-M8D-00".into(),
                model_version: m8d_best_val.model_version.clone(),
                is_stochastic: true,
                expected_digest: m8d_best_val.config_digest()?,
            },
            FrozenModelDigestEntry {
                model_id: m8d_best_modified.candidate_id.clone(),
                model_role: "Secondary Mechanical Comparator (Best M8D Modified / Q13)".into(),
                hypothesis_family: "H1-M8D-01".into(),
                model_version: m8d_best_modified.model_version.clone(),
                is_stochastic: true,
                expected_digest: m8d_best_modified.config_digest()?,
            },
            FrozenModelDigestEntry {
                model_id: m8d1_stochastic_comparator.candidate_id.clone(),
                model_role: "Segregated Stochastic Mechanical Comparator (M8D.1)".into(),
                hypothesis_family: "H1-M8D1-STOCHASTIC".into(),
                model_version: m8d1_stochastic_comparator.model_version.clone(),
                is_stochastic: true,
                expected_digest: m8d1_stochastic_comparator.config_digest()?,
            },
            FrozenModelDigestEntry {
                model_id: n0_iid.model_id.clone(),
                model_role: "Comparative Control (Null N0 Unigram)".into(),
                hypothesis_family: "N0".into(),
                model_version: "1.0.0".into(),
                is_stochastic: true,
                expected_digest: n0_iid.model_digest()?,
            },
            FrozenModelDigestEntry {
                model_id: n1_model_stub.model_id.clone(),
                model_role: "Comparative Control (Null N1 Token Multiset)".into(),
                hypothesis_family: "N1".into(),
                model_version: "1.0.0".into(),
                is_stochastic: true,
                expected_digest: n1_model_stub.model_digest()?,
            },
            FrozenModelDigestEntry {
                model_id: n2_markov.model_id.clone(),
                model_role: "Comparative Control (Statistical N2 Trigram Markov)".into(),
                hypothesis_family: "N2".into(),
                model_version: "1.0.0".into(),
                is_stochastic: true,
                expected_digest: n2_markov.model_digest()?,
            },
            FrozenModelDigestEntry {
                model_id: h2_pliny_cipher.model_id.clone(),
                model_role: "Comparative Control (H2 Reversible Pliny NH 20 Cipher)".into(),
                hypothesis_family: "H2".into(),
                model_version: "1.0.0".into(),
                is_stochastic: true,
                expected_digest: h2_pliny_cipher.model_digest()?,
            },
        ];

        let mut pkg = Self {
            schema_version: M8E_PACKAGE_SCHEMA_VERSION.into(),
            package_id: "m8e-frozen-models-v1".into(),
            milestone_freeze_tag: "M8E-A".into(),
            derived_from_corpus_id: "VOYNICH-M8B-RESEARCH-80F".into(),
            derived_from_partition_role: "Development (42 folios, W-ZL3B@norm-eva-conservative-v1)".into(),
            selection_rationale: "Selected deterministic M8D1-C1-A125-BPER4 (Val Agg=244,061 ppm, Q13 Agg=290,570 ppm, 990/990 mathematically reachable states, Val TTR@1991=414,867 ppm) over segregated stochastic M8D1-A-STOCH-125 (Val Agg=243,633 ppm) because M8D.1 preregistered strict deterministic transition scheduling without per-token RNG draws or unattested randomizer hardware, AND C1 outperforms STOCH-125 on Q13 (290,570 vs 293,753) while adding boundary line-initial structure (249,446 vs 79,889 ppm).".into(),
            dev_line_lengths,
            pliny_control_meta,
            pliny_control_text,
            m8d1_primary,
            m8d1_stochastic_comparator,
            m8c_original,
            m8d_best_val,
            m8d_best_modified,
            n0_iid,
            n1_dev_tokens,
            n1_model_stub,
            n2_markov,
            h2_pliny_cipher,
            h3_deferred_spec: H3DeferredSpec::default_m8c(),
            frozen_manifest,
            package_digest: None,
        };
        pkg.package_digest = Some(pkg.compute_digest()?);
        pkg.verify_all_digests()?;
        Ok(pkg)
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.package_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn verify_all_digests(&self) -> Result<String> {
        let embedded = self.package_digest.as_ref().ok_or_else(|| {
            VoynichError::Validation("FrozenModelPackage missing package_digest".into())
        })?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(VoynichError::IntegrityMismatch(format!(
                "FrozenModelPackage package_digest mismatch: embedded={embedded}, computed={computed}"
            )));
        }

        // Verify Pliny bytes SHA-256
        let pliny_sha = hash_bytes(self.pliny_control_text.as_bytes());
        if pliny_sha != self.pliny_control_meta.content_sha256 {
            return Err(VoynichError::IntegrityMismatch(format!(
                "FrozenModelPackage Pliny text digest mismatch: expected={}, computed={pliny_sha}",
                self.pliny_control_meta.content_sha256
            )));
        }
        // Verify N1 standalone token multiset matches frozen stub digest
        let n1_toks_dig = hash_json(&self.n1_dev_tokens)?;
        if n1_toks_dig != self.n1_model_stub.dev_token_multiset_digest {
            return Err(VoynichError::IntegrityMismatch(
                "FrozenModelPackage N1 token multiset digest mismatch".into(),
            ));
        }

        let actual: BTreeMap<&str, String> = BTreeMap::from([
            (
                self.m8d1_primary.candidate_id.as_str(),
                self.m8d1_primary.config_digest()?,
            ),
            (
                self.m8d1_stochastic_comparator.candidate_id.as_str(),
                self.m8d1_stochastic_comparator.config_digest()?,
            ),
            (
                self.m8c_original.candidate_id.as_str(),
                self.m8c_original.config_digest()?,
            ),
            (
                self.m8d_best_val.candidate_id.as_str(),
                self.m8d_best_val.config_digest()?,
            ),
            (
                self.m8d_best_modified.candidate_id.as_str(),
                self.m8d_best_modified.config_digest()?,
            ),
            (self.n0_iid.model_id.as_str(), self.n0_iid.model_digest()?),
            (
                self.n1_model_stub.model_id.as_str(),
                self.n1_model_stub.model_digest()?,
            ),
            (
                self.n2_markov.model_id.as_str(),
                self.n2_markov.model_digest()?,
            ),
            (
                self.h2_pliny_cipher.model_id.as_str(),
                self.h2_pliny_cipher.model_digest()?,
            ),
        ]);

        if self.frozen_manifest.len() != actual.len() {
            return Err(VoynichError::Validation(
                "FrozenModelPackage manifest length mismatch".into(),
            ));
        }
        for entry in &self.frozen_manifest {
            let act = actual.get(entry.model_id.as_str()).ok_or_else(|| {
                VoynichError::Validation(format!("missing model '{}' in package", entry.model_id))
            })?;
            if act != &entry.expected_digest {
                return Err(VoynichError::IntegrityMismatch(format!(
                    "Frozen model '{}' digest mismatch: expected={}, computed={act}",
                    entry.model_id, entry.expected_digest
                )));
            }
        }
        Ok(computed)
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let pkg: Self = serde_json::from_slice(&bytes)?;
        if pkg.schema_version != M8E_PACKAGE_SCHEMA_VERSION {
            return Err(VoynichError::Validation(format!(
                "unsupported FrozenModelPackage schema_version '{}'",
                pkg.schema_version
            )));
        }
        pkg.verify_all_digests()?;
        Ok(pkg)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        self.verify_all_digests()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }

    fn generate_model_slice(
        &self,
        model_id: &str,
        lines_count: usize,
        folios_count: usize,
        seed: u64,
    ) -> Result<GeneratedCorpusSlice> {
        if model_id == self.m8d1_primary.candidate_id {
            let mut g = DoseGenerator::new(self.m8d1_primary.clone(), seed)?;
            Ok(
                g.generate_corpus(&self.dev_line_lengths, lines_count, folios_count)?
                    .0,
            )
        } else if model_id == self.m8d1_stochastic_comparator.candidate_id {
            let mut g = DoseGenerator::new(self.m8d1_stochastic_comparator.clone(), seed)?;
            Ok(
                g.generate_corpus(&self.dev_line_lengths, lines_count, folios_count)?
                    .0,
            )
        } else if model_id == self.m8c_original.candidate_id {
            let mut g = H1WheelGenerator::new(self.m8c_original.clone(), seed)?;
            g.generate_corpus(&self.dev_line_lengths, lines_count, folios_count)
        } else if model_id == self.m8d_best_val.candidate_id {
            let mut g = M8dWheelGenerator::new(self.m8d_best_val.clone(), seed)?;
            g.generate_corpus(&self.dev_line_lengths, lines_count, folios_count)
        } else if model_id == self.m8d_best_modified.candidate_id {
            let mut g = M8dWheelGenerator::new(self.m8d_best_modified.clone(), seed)?;
            g.generate_corpus(&self.dev_line_lengths, lines_count, folios_count)
        } else if model_id == self.n0_iid.model_id {
            self.n0_iid.generate_corpus(lines_count, folios_count, seed)
        } else if model_id == self.n1_model_stub.model_id {
            let mut rng = SplitMix64::new(seed);
            let mut lines = Vec::with_capacity(lines_count);
            for _ in 0..lines_count {
                let llen = self.dev_line_lengths[rng.next_index(self.dev_line_lengths.len())];
                let mut toks = Vec::with_capacity(llen);
                for _ in 0..llen {
                    toks.push(self.n1_dev_tokens[rng.next_index(self.n1_dev_tokens.len())].clone());
                }
                lines.push(toks);
            }
            build_generated_corpus_slice(&self.n1_model_stub.model_id, &lines, folios_count)
        } else if model_id == self.n2_markov.model_id {
            self.n2_markov
                .generate_corpus(lines_count, folios_count, seed)
        } else if model_id == self.h2_pliny_cipher.model_id {
            self.h2_pliny_cipher.generate_corpus(
                &self.pliny_control_text,
                lines_count,
                folios_count,
                seed,
            )
        } else {
            Err(VoynichError::Validation(format!(
                "unknown frozen model_id '{model_id}'"
            )))
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Evidence Exposure Inventory & Independent Corpus Eligibility Checker
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceExposureInventory {
    pub schema_version: String,
    pub inventory_id: String,
    pub excluded_folios: Vec<String>,
    pub excluded_quires: Vec<String>,
    pub downloaded_source_ids: Vec<String>,
    pub downloaded_raw_files: Vec<String>,
    pub inspected_witnesses: Vec<String>,
    pub inspected_corpus_statistics: Vec<String>,
    pub examined_metadata_fields: Vec<String>,
    pub external_manuscript_priors_disclosed: Vec<String>,
    pub exposure_audit_statement: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inventory_digest: Option<String>,
}

impl EvidenceExposureInventory {
    pub fn build_from_case002(m8b_research_dir: &Path) -> Result<Self> {
        let cat =
            VoynichCorpusCatalog::load_json(&m8b_research_dir.join("corpus_catalog_m8b_v1.json"))?;
        let excluded_folios: Vec<String> =
            cat.folios.keys().map(|f| f.as_str().to_string()).collect();
        let excluded_quires: Vec<String> =
            EXCLUDED_QUIRES.iter().map(|s| (*s).to_string()).collect();
        let downloaded_source_ids: Vec<String> = cat.sources.keys().cloned().collect();
        let downloaded_raw_files = vec![
            "cases/CASE-002-VOYNICH/sources/raw/ZL3b-n_excerpt_m7b.ivtff.txt (subset of M8B f1r,f1v,f2r,f2v,f75r,f76r)".into(),
            "cases/CASE-002-VOYNICH/sources/raw/IT2a-n_excerpt_m7b.ivtff.txt".into(),
            "cases/CASE-002-VOYNICH/sources/raw/VT0e-n_excerpt_m7b.ivtff.txt".into(),
            "cases/CASE-002-VOYNICH/sources/raw/CD2a-n_excerpt_m7b.ivtff.txt".into(),
            "cases/CASE-002-VOYNICH/research_corpus/sources/raw/ZL3b-n_excerpt_m8b_80f.ivtff.txt (80 folios across Q1,Q6,Q11,Q13,Q17,Q19)".into(),
            "cases/CASE-002-VOYNICH/research_corpus/sources/raw/IT2a-n_excerpt_m8b_80f.ivtff.txt".into(),
            "cases/CASE-002-VOYNICH/research_corpus/sources/raw/VT0e-n_excerpt_m8b_80f.ivtff.txt".into(),
            "cases/CASE-002-VOYNICH/research_corpus/sources/raw/CD2a-n_excerpt_m8b_52f.ivtff.txt".into(),
            "cases/CASE-002-VOYNICH/research_corpus/controls/pliny_nh20_latin_excerpt.txt".into(),
        ];

        let mut inv = Self {
            schema_version: M8E_EXPOSURE_SCHEMA_VERSION.into(),
            inventory_id: "m8e-case002-exposure-v1".into(),
            excluded_folios,
            excluded_quires,
            downloaded_source_ids,
            downloaded_raw_files,
            inspected_witnesses: cat.witnesses.keys().cloned().collect(),
            inspected_corpus_statistics: vec![
                "M8B Development (42f: Q1, Q6, Q17) prefix/core/suffix counts, line-initial prefixes, line-length distribution, symbol freqs, trigram Markov & token multiset".into(),
                "M8B Validation (18f: Q11, Q19) aggregate & per-metric evaluation scores used to freeze M8D1-C1-A125-BPER4".into(),
                "M8B/M8C/M8D/M8D.1 HeldOut Q13 (20f biological: f75r..f84v) exploratory stress-test metrics (H2=1.707 bits, edit1=3.795%, TTR@1991=0.328) -> Q13 permanently disqualified from confirmatory M8E".into(),
            ],
            examined_metadata_fields: vec![
                "Folio ID, Quire, Bifolium ID, Illustration/Codicological Section, Currier Language (A/B/None), Davis Hand tags".into(),
            ],
            external_manuscript_priors_disclosed: vec![
                "Published Currier (1976), Stolfi/Zandbergen/Landini EVA conventions, Gaskell & Bowern (2022) Naibbe cipher, Timm & Schinner (2020) self-citation/edit-1, Funke rotating-wheel volvelle hypothesis".into(),
                "Note: Voynich transcriptions (Zandbergen/Landini IVTFF, Takahashi, etc.) are publicly documented literature rather than cryptographic sealed secrets; M8E achieves 'independently administered, previously unused manuscript evaluation' by strictly holding out unexamined quires outside Q1,Q6,Q11,Q13,Q17,Q19 under third-party selection prior to execution.".into(),
            ],
            exposure_audit_statement: "All 6 M7B/M7D folios (f1r,f1v,f2r,f2v,f75r,f76r) are a strict subset of the 80 M8B folios across Q1,Q6,Q11,Q13,Q17,Q19. Zero folios outside those 80 have ever been downloaded, normalized, or inspected inside Nullwake.".into(),
            inventory_digest: None,
        };
        inv.inventory_digest = Some(inv.compute_digest()?);
        Ok(inv)
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.inventory_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn verify_digest(&self) -> Result<String> {
        let emb = self.inventory_digest.as_ref().ok_or_else(|| {
            VoynichError::Validation("EvidenceExposureInventory missing inventory_digest".into())
        })?;
        let comp = self.compute_digest()?;
        if emb != &comp {
            return Err(VoynichError::IntegrityMismatch(format!(
                "EvidenceExposureInventory digest mismatch: embedded={emb}, computed={comp}"
            )));
        }
        Ok(comp)
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let inv: Self = serde_json::from_slice(&bytes)?;
        inv.verify_digest()?;
        Ok(inv)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        self.verify_digest()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusEligibilitySummary {
    pub catalog_digest: String,
    pub partition_digest: String,
    pub eligible_heldout_folios: usize,
    pub eligible_quires: Vec<String>,
    pub eligible_sections: Vec<String>,
    pub primary_witness_id: String,
    pub is_synthetic_validation: bool,
    pub status_message: String,
}

pub fn check_m8e_corpus_eligibility(
    catalog: &VoynichCorpusCatalog,
    partition: &PartitionManifest,
    corpus_root: &Path,
    exposure: &EvidenceExposureInventory,
    primary_witness_id: &str,
    allow_synthetic_fixture: bool,
) -> Result<CorpusEligibilitySummary> {
    let cat_dig = catalog.verify_embedded_digest()?;
    exposure.verify_digest()?;
    if !validate_corpus_on_disk(catalog, corpus_root)?.ok {
        return Err(VoynichError::Validation(
            "candidate corpus failed disk integrity verification".into(),
        ));
    }
    let part_sum = validate_partition_against_corpus(partition, catalog)?;
    let held_items = partition.units_for(PartitionRole::HeldOut);
    if held_items.is_empty() {
        return Err(VoynichError::Validation(
            "M8E HeldOut folio list cannot be empty".into(),
        ));
    }
    let held_folios: Vec<String> = held_items.iter().map(|i| i.unit_id.clone()).collect();

    let excl_f: BTreeSet<&str> = exposure
        .excluded_folios
        .iter()
        .map(|s| s.as_str())
        .collect();
    let excl_q: BTreeSet<&str> = exposure
        .excluded_quires
        .iter()
        .map(|s| s.as_str())
        .collect();

    let mut quires = BTreeSet::new();
    let mut sections = BTreeSet::new();
    for fid in &held_folios {
        if excl_f.contains(fid.as_str()) {
            return Err(VoynichError::Validation(format!(
                "M8E eligibility REJECTED: folio '{fid}' is in the 80-folio exposure exclusion list"
            )));
        }
        let meta = catalog.folios.get(&FolioId::new(fid)?).ok_or_else(|| {
            VoynichError::Validation(format!("folio '{fid}' missing from corpus catalog"))
        })?;
        let q = meta.quire.as_deref().ok_or_else(|| {
            VoynichError::Validation(format!("folio '{fid}' missing required quire identifier"))
        })?;
        if excl_q.contains(q) {
            return Err(VoynichError::Validation(format!(
                "M8E eligibility REJECTED: folio '{fid}' belongs to excluded quire '{q}'"
            )));
        }
        quires.insert(q.to_string());
        sections.insert(format!("{:?}", meta.section));
    }

    let pw = catalog.witnesses.get(primary_witness_id).ok_or_else(|| {
        VoynichError::Validation(format!(
            "primary witness '{primary_witness_id}' not in catalog"
        ))
    })?;
    if pw.lineage.independence_kind != WitnessIndependenceKind::IndependentPrimary {
        return Err(VoynichError::Validation(format!(
            "primary witness '{}' cannot be derivative/non-independent ({:?})",
            primary_witness_id, pw.lineage.independence_kind
        )));
    }

    let is_synth = quires.iter().all(|q| q.starts_with("SYNTH-"));
    if is_synth && !allow_synthetic_fixture {
        return Err(VoynichError::Validation(
            "synthetic fixture detected; pass --allow-synthetic-fixture to run infrastructure validation (or supply >=60 real folios / >=3 unexamined quires for M8E-B)".into(),
        ));
    }
    if !is_synth {
        if held_folios.len() < M8E_MIN_FOLIOS {
            return Err(VoynichError::Validation(format!(
                "M8E eligibility REJECTED: {} folios provided < required minimum {}",
                held_folios.len(),
                M8E_MIN_FOLIOS
            )));
        }
        if quires.len() < M8E_MIN_QUIRES {
            return Err(VoynichError::Validation(format!(
                "M8E eligibility REJECTED: {} quires provided < required minimum {}",
                quires.len(),
                M8E_MIN_QUIRES
            )));
        }
    }

    let num_quires = quires.len();
    let status_message = if is_synth {
        "ELIGIBLE_SYNTHETIC_INFRASTRUCTURE_CHECK_ONLY".into()
    } else {
        format!(
            "ELIGIBLE_M8E_CONFIRMATORY ({} folios across {num_quires} unexamined quires)",
            held_folios.len()
        )
    };

    Ok(CorpusEligibilitySummary {
        catalog_digest: cat_dig,
        partition_digest: part_sum.partition_digest,
        eligible_heldout_folios: held_folios.len(),
        eligible_quires: quires.into_iter().collect(),
        eligible_sections: sections.into_iter().collect(),
        primary_witness_id: primary_witness_id.into(),
        is_synthetic_validation: is_synth,
        status_message,
    })
}

// ---------------------------------------------------------------------------
// 3. Explicit 170-Byte Canonical Complexity Breakdown Audit (§8)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M8eComplexityBreakdown {
    pub model_id: String,
    pub model_role: String,
    pub is_stochastic: bool,
    pub model_specific_core_bytes: usize,
    pub model_specific_initial_state_bytes: usize,
    pub shared_line_length_histogram_bytes: usize,
    pub shared_seed_bytes: usize,
    pub external_input_data_bytes: usize,
    pub total_model_plus_shared_bytes: usize,
    pub total_including_external_bytes: usize,
    pub learned_parameters: usize,
    pub required_operator_instructions: String,
    pub additional_computational_state: String,
    pub audit_note: String,
}

pub fn build_m8e_complexity_breakdown(pkg: &FrozenModelPackage) -> Vec<M8eComplexityBreakdown> {
    let pliny_b = pkg.pliny_control_text.as_bytes().len();
    let hist_b = {
        let mut h: BTreeMap<usize, u32> = BTreeMap::new();
        for &l in &pkg.dev_line_lengths {
            *h.entry(l).or_insert(0) += 1;
        }
        2 + h.len() * 5
    };
    let mut rows = Vec::new();

    // 1. M8D1 Primary & Stochastic Comparator (using exact M8D.1 formulas)
    for (cfg, role) in [
        (&pkg.m8d1_primary, "Primary Mechanical Candidate"),
        (
            &pkg.m8d1_stochastic_comparator,
            "Segregated Stochastic Comparator",
        ),
    ] {
        let dc = compute_dose_complexity(cfg, &pkg.dev_line_lengths);
        let core_b = dc.generator_description_bytes.saturating_sub(hist_b);
        rows.push(M8eComplexityBreakdown {
            model_id: cfg.candidate_id.clone(),
            model_role: role.into(),
            is_stochastic: cfg.is_stochastic,
            model_specific_core_bytes: core_b,
            model_specific_initial_state_bytes: 3, // [i0, i1, i2] if given explicitly instead of seed
            shared_line_length_histogram_bytes: hist_b,
            shared_seed_bytes: 8,
            external_input_data_bytes: 0,
            total_model_plus_shared_bytes: core_b + 3 + hist_b + 8,
            total_including_external_bytes: core_b + 3 + hist_b + 8,
            learned_parameters: dc.adjustable_parameters,
            required_operator_instructions: dc.required_operator_information,
            additional_computational_state: dc.additional_state_description,
            audit_note: format!(
                "M8D.1 reported {} B (= {} B model core + {} B shared Dev line-len hist), omitting 3 B initial alignment & 8 B shared seed -> {} B total reconstructive (NOT formal MDL).",
                dc.generator_description_bytes, core_b, hist_b, core_b + 3 + hist_b + 8
            ),
        });
    }

    // 2. Original M8C + M8D Best Comparators
    for (cfg, role) in [
        (
            &M8dWheelConfig::from_m8c(
                &pkg.m8c_original,
                crate::ablation::FactorialCell::M8d00,
                &pkg.m8c_original.candidate_id,
            ),
            "Secondary Comparator (Original M8C)",
        ),
        (&pkg.m8d_best_val, "Secondary Comparator (Best M8D Val)"),
        (
            &pkg.m8d_best_modified,
            "Secondary Comparator (Best M8D Modified / Q13)",
        ),
    ] {
        let mc = m8d_canonical_complexity(cfg, &pkg.dev_line_lengths);
        let core_b = mc.canonical_core_mechanism_bytes;
        rows.push(M8eComplexityBreakdown {
            model_id: mc.model_id,
            model_role: role.into(),
            is_stochastic: cfg.operator_nudge_prob_ppm > 0,
            model_specific_core_bytes: core_b,
            model_specific_initial_state_bytes: 3,
            shared_line_length_histogram_bytes: hist_b,
            shared_seed_bytes: 8,
            external_input_data_bytes: 0,
            total_model_plus_shared_bytes: core_b + 3 + hist_b + 8,
            total_including_external_bytes: core_b + 3 + hist_b + 8,
            learned_parameters: mc.adjustable_parameters,
            required_operator_instructions: mc.operator_choices_per_token,
            additional_computational_state: format!("{} ring states", mc.state_space_size),
            audit_note:
                "Canonical core + 3 B initial ring indices + shared hist & seed (NOT formal MDL)."
                    .into(),
        });
    }

    // 3. Controls N0, N1, N2, H2
    let mut tok_len_hist: BTreeMap<usize, u32> = BTreeMap::new();
    for &tl in &pkg.n0_iid.token_lengths {
        *tok_len_hist.entry(tl).or_insert(0) += 1;
    }
    let n0_core = 2
        + pkg
            .n0_iid
            .symbol_weights
            .iter()
            .map(|(s, _)| 1 + s.len() + 4)
            .sum::<usize>()
        + 2
        + tok_len_hist.len() * 5;
    let mut vocab: BTreeMap<&str, u32> = BTreeMap::new();
    for t in &pkg.n1_dev_tokens {
        *vocab.entry(t.as_str()).or_insert(0) += 1;
    }
    let n1_core = 4 + vocab.iter().map(|(t, _)| 1 + t.len() + 4).sum::<usize>();
    let mut n2_core = 4usize;
    let mut n2_edges = 0usize;
    for (ctx, opts) in &pkg.n2_markov.transitions {
        n2_core += 1 + ctx.len() + 2;
        n2_edges += opts.len();
        n2_core += opts.iter().map(|(s, _)| 1 + s.len() + 4).sum::<usize>();
    }
    let h2_core: usize = 4 + pkg
        .h2_pliny_cipher
        .encode_table
        .iter()
        .map(|(k, v)| 1 + k.len() + 2 + v.iter().map(|t| 1 + t.len()).sum::<usize>())
        .sum::<usize>();

    for (id, role, core_b, ext_b, params, instr, state_d) in [
        (
            &pkg.n0_iid.model_id,
            "Control N0",
            n0_core,
            0usize,
            pkg.n0_iid.symbol_weights.len() + 2,
            "Weighted unigram draws",
            "Stateless (1)",
        ),
        (
            &pkg.n1_model_stub.model_id,
            "Control N1",
            n1_core,
            0usize,
            vocab.len(),
            "Multinomial draws over 1,498-type table",
            "Stateless (1)",
        ),
        (
            &pkg.n2_markov.model_id,
            "Control N2",
            n2_core,
            0usize,
            n2_edges,
            "Order-2 char conditional draws",
            "197 trigram contexts",
        ),
        (
            &pkg.h2_pliny_cipher.model_id,
            "Control H2",
            h2_core,
            pliny_b,
            pkg.h2_pliny_cipher.encode_table.len() * 2,
            "Homophonic cipher table + external Pliny plaintext",
            "Stateless greedy plaintext scanner",
        ),
    ] {
        rows.push(M8eComplexityBreakdown {
            model_id: id.clone(),
            model_role: role.into(),
            is_stochastic: true,
            model_specific_core_bytes: core_b,
            model_specific_initial_state_bytes: 0,
            shared_line_length_histogram_bytes: hist_b,
            shared_seed_bytes: 8,
            external_input_data_bytes: ext_b,
            total_model_plus_shared_bytes: core_b + hist_b + 8,
            total_including_external_bytes: core_b + hist_b + 8 + ext_b,
            learned_parameters: params,
            required_operator_instructions: instr.into(),
            additional_computational_state: state_d.into(),
            audit_note: if ext_b > 0 {
                "Separates cipher table from external Pliny Latin plaintext; NOT formal MDL.".into()
            } else {
                "Canonical lookup/parameter table + shared Dev line-len hist & seed; NOT formal MDL.".into()
            },
        });
    }
    rows
}

// ---------------------------------------------------------------------------
// 4. Independent Evaluation Pipeline, Paired Bootstrap, & Synthetic Builder
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrecomputedModelSummary {
    pub model_id: String,
    pub model_role: String,
    pub is_stochastic: bool,
    pub config_digest: String,
    pub research: WitnessResearchMetrics,
    pub baseline: WitnessBaselineMeasurement,
    pub tokens: Vec<String>,
}

fn compare_precomputed_against_target(
    model_id: &str,
    model_digest: &str,
    target_label: &str,
    m_res: &WitnessResearchMetrics,
    m_base: &WitnessBaselineMeasurement,
    t_res: &WitnessResearchMetrics,
    t_base: &WitnessBaselineMeasurement,
) -> crate::comparative::ModelTargetComparison {
    // Re-use identical metric logic without re-running metrics on the model slice!
    fn tvd_u64<K: Ord>(a: &BTreeMap<K, u64>, b: &BTreeMap<K, u64>) -> u64 {
        let ta: u64 = a.values().sum();
        let tb: u64 = b.values().sum();
        if ta == 0 || tb == 0 {
            return 1_000_000;
        }
        let mut keys: BTreeSet<&K> = a.keys().collect();
        keys.extend(b.keys());
        let mut sum = 0.0f64;
        for k in keys {
            sum += ((*a.get(k).unwrap_or(&0) as f64) / ta as f64
                - (*b.get(k).unwrap_or(&0) as f64) / tb as f64)
                .abs();
        }
        ((0.5 * sum) * 1_000_000.0).round().clamp(0.0, 1_000_000.0) as u64
    }
    fn scaled(diff: u64, full: u64) -> u64 {
        if full == 0 {
            0
        } else {
            (((diff as u128 * 1_000_000u128 + (full as u128 / 2)) / full as u128) as u64)
                .min(1_000_000)
        }
    }
    let sym = tvd_u64(
        &m_base.glyph_frequencies.total_counts,
        &t_base.glyph_frequencies.total_counts,
    );
    let dh1 = m_res
        .conditional_entropy
        .h1_micro_bits
        .abs_diff(t_res.conditional_entropy.h1_micro_bits);
    let dh2 = m_res
        .conditional_entropy
        .h2_micro_bits
        .abs_diff(t_res.conditional_entropy.h2_micro_bits);
    let lent = tvd_u64(
        &m_base.token_lengths.length_histogram,
        &t_base.token_lengths.length_histogram,
    );
    let dlen = m_res
        .token_positions
        .mean_token_len_milli
        .abs_diff(t_res.token_positions.mean_token_len_milli);
    let dttr = m_res
        .cross_folio_vocabulary
        .ttr_ppm
        .abs_diff(t_res.cross_folio_vocabulary.ttr_ppm);
    let dhap = m_res
        .cross_folio_vocabulary
        .hapax_ppm
        .abs_diff(t_res.cross_folio_vocabulary.hapax_ppm);

    let ext = |b: &WitnessBaselineMeasurement| -> [BTreeMap<String, u64>; 4] {
        let mut o: [BTreeMap<String, u64>; 4] = Default::default();
        for (s, p) in &b.glyph_positions.symbol_positions {
            if p.single_symbol_token > 0 {
                o[0].insert(s.clone(), p.single_symbol_token);
            }
            if p.token_initial > 0 {
                o[1].insert(s.clone(), p.token_initial);
            }
            if p.token_medial > 0 {
                o[2].insert(s.clone(), p.token_medial);
            }
            if p.token_final > 0 {
                o[3].insert(s.clone(), p.token_final);
            }
        }
        o
    };
    let ma = ext(m_base);
    let mb = ext(t_base);
    let mut ps = 0u64;
    let mut pc = 0u64;
    for k in 0..4 {
        if !ma[k].is_empty() && !mb[k].is_empty() {
            ps += tvd_u64(&ma[k], &mb[k]);
            pc += 1;
        }
    }
    let pos = if pc == 0 { 1_000_000 } else { ps / pc };
    let bg = match (m_base.char_ngrams.get(&2), t_base.char_ngrams.get(&2)) {
        (Some(a), Some(b)) => tvd_u64(&a.ngram_counts, &b.ngram_counts),
        _ => 1_000_000,
    };
    let tg = match (m_base.char_ngrams.get(&3), t_base.char_ngrams.get(&3)) {
        (Some(a), Some(b)) => tvd_u64(&a.ngram_counts, &b.ngram_counts),
        _ => 1_000_000,
    };
    let ded1 = m_res
        .repetition_distances
        .adjacent_edit_1_ppm
        .abs_diff(t_res.repetition_distances.adjacent_edit_1_ppm);
    let rep_map = |m: &WitnessResearchMetrics| {
        let r = &m.repetition_distances;
        BTreeMap::from([
            (1u8, r.distance_bucket_1),
            (2, r.distance_bucket_2_5),
            (3, r.distance_bucket_6_20),
            (4, r.distance_bucket_21_100),
            (5, r.distance_bucket_gt_100),
        ])
    };
    let rep = tvd_u64(&rep_map(m_res), &rep_map(t_res));
    let dli = m_res
        .line_positions
        .initial_vs_medial_first_symbol_tvd_ppm
        .abs_diff(t_res.line_positions.initial_vs_medial_first_symbol_tvd_ppm);
    let dlf = m_res
        .line_positions
        .final_vs_medial_last_symbol_tvd_ppm
        .abs_diff(t_res.line_positions.final_vs_medial_last_symbol_tvd_ppm);
    let djac = m_res
        .cross_folio_vocabulary
        .mean_pairwise_jaccard_ppm
        .abs_diff(t_res.cross_folio_vocabulary.mean_pairwise_jaccard_ppm);

    let d_dims = [
        sym,
        (scaled(dh1, 1_000_000) + scaled(dh2, 1_000_000)) / 2,
        (lent + scaled(dlen, 2_000)) / 2,
        (dttr + dhap) / 2,
        pos,
        (bg + tg) / 2,
        scaled(ded1, 100_000),
        rep,
        (dli + dlf) / 2,
        scaled(djac, 300_000),
    ];
    let agg = d_dims.iter().sum::<u64>() / 10;

    crate::comparative::ModelTargetComparison {
        model_id: model_id.into(),
        model_digest: model_digest.into(),
        target_label: target_label.into(),
        target_snapshot: crate::comparative::MetricSnapshot::from_research(t_res),
        model_snapshot: crate::comparative::MetricSnapshot::from_research(m_res),
        symbol_freq_tvd_ppm: sym,
        abs_h1_diff_micro_bits: dh1,
        abs_h2_diff_micro_bits: dh2,
        token_length_tvd_ppm: lent,
        abs_mean_len_diff_milli: dlen,
        abs_ttr_diff_ppm: dttr,
        abs_hapax_diff_ppm: dhap,
        symbol_position_tvd_ppm: pos,
        bigram_tvd_ppm: bg,
        trigram_tvd_ppm: tg,
        abs_adj_edit1_diff_ppm: ded1,
        repetition_distance_tvd_ppm: rep,
        abs_line_init_tvd_diff_ppm: dli,
        abs_line_final_tvd_diff_ppm: dlf,
        abs_cross_folio_jaccard_diff_ppm: djac,
        aggregate_distance_ppm: agg,
        best_matched_dimensions: vec![],
        worst_failed_dimensions: vec![],
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupScoreRow {
    pub group_kind: String,
    pub group_id: String,
    pub model_id: String,
    pub folio_count: usize,
    pub confirmed_tokens: u64,
    pub aggregate_distance_ppm: u64,
    pub abs_adj_edit1_diff_ppm: u64,
    pub abs_line_init_tvd_diff_ppm: u64,
    pub abs_h2_diff_micro_bits: u64,
    pub matched_ttr_diff_ppm: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedBootstrapComparison {
    pub question_id: String,
    pub left_model_id: String,
    pub right_model_id: String,
    pub cluster_unit: String,
    pub cluster_count: usize,
    pub replicates: usize,
    /// Mean signed difference (`left - right`): negative = `left` has smaller error.
    pub mean_agg_diff_ppm: i64,
    pub ci95_low_ppm: i64,
    pub ci95_high_ppm: i64,
    pub mean_edit1_diff_ppm: i64,
    pub mean_line_init_diff_ppm: i64,
    pub mean_h2_diff_micro_bits: i64,
    pub descriptive_only_warning: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M8eSensitivityRow {
    pub axis: String,
    pub variant_label: String,
    pub witness_lineage_warning: String,
    pub model_id: String,
    pub aggregate_distance_ppm: u64,
    pub abs_adj_edit1_diff_ppm: u64,
    pub abs_line_init_tvd_diff_ppm: u64,
    pub abs_h2_diff_micro_bits: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M8eEvaluationReport {
    pub schema_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    pub experiment_lock_digest: String,
    pub frozen_package_digest: String,
    pub exposure_inventory_digest: String,
    pub evaluation_mode: EvaluationMode,
    pub eligibility: CorpusEligibilitySummary,
    pub aggregate_comparisons: Vec<crate::comparative::ModelTargetComparison>,
    pub aggregate_matched_vocab: Vec<MatchedVocabComparison>,
    pub per_folio_results: Vec<GroupScoreRow>,
    pub per_quire_results: Vec<GroupScoreRow>,
    pub per_classification_results: Vec<GroupScoreRow>,
    pub paired_q1_q2_comparisons: Vec<PairedBootstrapComparison>,
    pub sensitivity_results: Vec<M8eSensitivityRow>,
    pub complexity_audit: Vec<M8eComplexityBreakdown>,
    pub h3_deferred_spec: H3DeferredSpec,
    pub limited_uncertainty_warnings: Vec<String>,
    pub outcome_classification: OutcomeClassification,
    pub outcome_rationale: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_digest: Option<String>,
}

impl M8eEvaluationReport {
    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.report_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn verify_digest(&self) -> Result<String> {
        let emb = self.report_digest.as_ref().ok_or_else(|| {
            VoynichError::Validation("M8eEvaluationReport missing report_digest".into())
        })?;
        let comp = self.compute_digest()?;
        if emb != &comp {
            return Err(VoynichError::IntegrityMismatch(format!(
                "M8eEvaluationReport digest mismatch: embedded={emb}, computed={comp}"
            )));
        }
        Ok(comp)
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let r: Self = serde_json::from_slice(&bytes)?;
        r.verify_digest()?;
        Ok(r)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        self.verify_digest()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
}

fn paired_cluster_bootstrap(
    question_id: &str,
    left_id: &str,
    right_id: &str,
    cluster_unit: &str,
    rows: &[GroupScoreRow],
    replicates: usize,
    seed: u64,
    warn_threshold: usize,
) -> PairedBootstrapComparison {
    let mut left_by_g: BTreeMap<&str, &GroupScoreRow> = BTreeMap::new();
    let mut right_by_g: BTreeMap<&str, &GroupScoreRow> = BTreeMap::new();
    for r in rows {
        if r.group_kind == cluster_unit {
            if r.model_id == left_id {
                left_by_g.insert(r.group_id.as_str(), r);
            } else if r.model_id == right_id {
                right_by_g.insert(r.group_id.as_str(), r);
            }
        }
    }
    let mut pairs: Vec<(i64, i64, i64, i64)> = Vec::new();
    for (g, l) in &left_by_g {
        if let Some(r) = right_by_g.get(g) {
            pairs.push((
                l.aggregate_distance_ppm as i64 - r.aggregate_distance_ppm as i64,
                l.abs_adj_edit1_diff_ppm as i64 - r.abs_adj_edit1_diff_ppm as i64,
                l.abs_line_init_tvd_diff_ppm as i64 - r.abs_line_init_tvd_diff_ppm as i64,
                l.abs_h2_diff_micro_bits as i64 - r.abs_h2_diff_micro_bits as i64,
            ));
        }
    }
    let k = pairs.len();
    let (mean_agg, mean_ed1, mean_li, mean_h2, ci_lo, ci_hi) = if k == 0 {
        (0, 0, 0, 0, 0, 0)
    } else {
        let ma = pairs.iter().map(|x| x.0).sum::<i64>() / k as i64;
        let me = pairs.iter().map(|x| x.1).sum::<i64>() / k as i64;
        let ml = pairs.iter().map(|x| x.2).sum::<i64>() / k as i64;
        let mh = pairs.iter().map(|x| x.3).sum::<i64>() / k as i64;

        let mut rng = SplitMix64::new(seed ^ 0x5555_AAAA_3333_7777);
        let mut boot_means = Vec::with_capacity(replicates.max(1));
        for _ in 0..replicates.max(1) {
            let mut sum = 0i128;
            for _ in 0..k {
                sum += pairs[rng.next_index(k)].0 as i128;
            }
            boot_means.push((sum / k as i128) as i64);
        }
        boot_means.sort_unstable();
        let lo_idx = ((replicates as f64) * 0.025).floor() as usize;
        let hi_idx = ((replicates as f64) * 0.975)
            .ceil()
            .min((boot_means.len().saturating_sub(1)) as f64) as usize;
        (ma, me, ml, mh, boot_means[lo_idx], boot_means[hi_idx])
    };

    let warn = if k < warn_threshold {
        Some(format!(
            "Cluster count k={k} < {warn_threshold}; cluster-bootstrap CI is descriptive only and must not be claimed as inferential significance."
        ))
    } else {
        None
    };

    PairedBootstrapComparison {
        question_id: question_id.into(),
        left_model_id: left_id.into(),
        right_model_id: right_id.into(),
        cluster_unit: cluster_unit.into(),
        cluster_count: k,
        replicates,
        mean_agg_diff_ppm: mean_agg,
        ci95_low_ppm: ci_lo,
        ci95_high_ppm: ci_hi,
        mean_edit1_diff_ppm: mean_ed1,
        mean_line_init_diff_ppm: mean_li,
        mean_h2_diff_micro_bits: mean_h2,
        descriptive_only_warning: warn,
    }
}

fn subset_by_folios(
    doc: &NormalizedWitnessDocument,
    folios: &[String],
) -> Result<NormalizedWitnessDocument> {
    let fset: BTreeSet<&str> = folios.iter().map(|s| s.as_str()).collect();
    let mut map = BTreeMap::new();
    let mut tot_l = 0usize;
    let mut tot_u = 0usize;
    for (fid, ls) in &doc.folios {
        if fset.contains(fid.as_str()) {
            tot_l += ls.len();
            tot_u += ls.iter().map(|l| l.uncertainty_spans.len()).sum::<usize>();
            map.insert(fid.clone(), ls.clone());
        }
    }
    let mut out = doc.clone();
    out.folios = map;
    out.total_lines = tot_l;
    out.total_uncertainty_markers = tot_u;
    out.output_digest = hash_json(&out)?;
    Ok(out)
}

pub fn run_m8e_independent_evaluation(
    pkg: &FrozenModelPackage,
    exposure: &EvidenceExposureInventory,
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    partition: &PartitionManifest,
    corpus_root: &Path,
    primary_witness_id: &str,
    allow_synthetic_fixture: bool,
    volatile_metadata: VolatileExecutionInfo,
) -> Result<(M8eEvaluationReport, ExperimentReproducibilityManifest)> {
    let pkg_dig = pkg.verify_all_digests()?;
    let exp_dig = exposure.verify_digest()?;
    spec.validate()?;
    volatile_metadata.validate()?;
    if spec.lifecycle_state != ExperimentLifecycleState::PredictionsLocked {
        return Err(VoynichError::Validation(
            "M8E experiment spec must be PredictionsLocked".into(),
        ));
    }
    let lock_dig = spec.verify_lock_digest()?;
    if !catalog
        .normalization_profiles
        .contains_key("norm-eva-conservative-v1")
    {
        return Err(VoynichError::Validation(
            "corpus missing norm-eva-conservative-v1 profile".into(),
        ));
    }

    let eligibility = check_m8e_corpus_eligibility(
        catalog,
        partition,
        corpus_root,
        exposure,
        primary_witness_id,
        allow_synthetic_fixture,
    )?;
    let eval_mode = if eligibility.is_synthetic_validation {
        if !matches!(
            spec.evaluation_mode,
            Some(EvaluationMode::InfrastructureValidationFixture)
                | Some(EvaluationMode::Exploratory)
        ) {
            return Err(VoynichError::Validation(
                "synthetic validation requires InfrastructureValidationFixture or Exploratory protocol spec"
                    .into(),
            ));
        }
        if spec.partition_id.is_some() {
            if spec.partition_id.as_deref() != Some(partition.partition_id.as_str())
                || spec.partition_manifest_digest.as_deref()
                    != Some(eligibility.partition_digest.as_str())
                || spec.corpus_catalog_digest != eligibility.catalog_digest
            {
                return Err(VoynichError::Validation(
                    "synthetic spec binding mismatch against corpus catalog or partition digest"
                        .into(),
                ));
            }
        }
        EvaluationMode::InfrastructureValidationFixture
    } else {
        if spec.evaluation_mode != Some(EvaluationMode::ConfirmatoryHeldOut) {
            return Err(VoynichError::Validation(
                "real M8E-B evaluation requires a bound ConfirmatoryHeldOut locked spec (bind the pre-corpus protocol via bind_m8e_confirmatory_spec)"
                    .into(),
            ));
        }
        if spec.corpus_catalog_digest != eligibility.catalog_digest
            || spec.partition_id.as_deref() != Some(partition.partition_id.as_str())
            || spec.partition_manifest_digest.as_deref()
                != Some(eligibility.partition_digest.as_str())
        {
            return Err(VoynichError::Validation(
                "bound M8E-B spec corpus_catalog_digest or partition_manifest_digest mismatch"
                    .into(),
            ));
        }
        EvaluationMode::ConfirmatoryHeldOut
    };

    let full_primary =
        catalog.normalize_witness(corpus_root, primary_witness_id, "norm-eva-conservative-v1")?;
    let held_slice =
        subset_doc_for_role_partial_aware(&full_primary, partition, PartitionRole::HeldOut)?
            .ok_or_else(|| VoynichError::Validation("missing HeldOut slice".into()))?
            .doc;

    let target_res = compute_research_metrics(&held_slice, catalog, 0, 20, 0)?;
    let target_base = compute_witness_baseline(&held_slice, &[2, 3])?;

    let target_lines = held_slice.total_lines.max(200);
    let target_folios = held_slice.folios.len().max(4);
    let seed0 = spec.random_seed.unwrap_or(0);
    let boot_reps = match spec.parameters.get("bootstrap_replicates") {
        Some(CanonicalParamValue::Unsigned(v)) => *v as usize,
        _ => M8E_DEFAULT_BOOTSTRAP_REPLICATES,
    };

    // Generate & precompute metrics ONCE per frozen model for speed & zero drift
    let mut precomputed = Vec::with_capacity(pkg.frozen_manifest.len());
    for entry in &pkg.frozen_manifest {
        let slice =
            pkg.generate_model_slice(&entry.model_id, target_lines, target_folios, seed0)?;
        let m_res = compute_research_metrics(&slice.doc, &slice.catalog, 0, 20, 0)?;
        let m_base = compute_witness_baseline(&slice.doc, &[2, 3])?;
        let agg_cmp = compare_precomputed_against_target(
            &entry.model_id,
            &entry.expected_digest,
            &format!("Aggregate HeldOut ({primary_witness_id}@norm-eva-conservative-v1)"),
            &m_res,
            &m_base,
            &target_res,
            &target_base,
        );
        let mv = compute_matched_vocab_comparison(
            &entry.model_id,
            primary_witness_id,
            &slice.doc,
            &held_slice,
        );
        precomputed.push((entry.clone(), slice.doc, m_res, m_base, agg_cmp, mv));
    }

    let aggregate_comparisons: Vec<_> = precomputed.iter().map(|x| x.4.clone()).collect();
    let aggregate_matched_vocab: Vec<_> = precomputed.iter().map(|x| x.5.clone()).collect();

    // Group-level subsets: per-folio, per-quire, per-section
    let held_fids: Vec<String> = partition
        .units_for(PartitionRole::HeldOut)
        .into_iter()
        .map(|i| i.unit_id.clone())
        .collect();
    let mut by_folio: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut by_quire: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut by_sec: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for fid in &held_fids {
        by_folio.insert(fid.clone(), vec![fid.clone()]);
        let meta = &catalog.folios[&FolioId::new(fid)?];
        by_quire
            .entry(meta.quire.clone().unwrap_or_else(|| "UNK".into()))
            .or_default()
            .push(fid.clone());
        by_sec
            .entry(format!("{:?}", meta.section))
            .or_default()
            .push(fid.clone());
    }

    let mut per_folio_results = Vec::new();
    let mut per_quire_results = Vec::new();
    let mut per_classification_results = Vec::new();

    for (gkind, gmap, target_vec) in [
        ("folio", by_folio, &mut per_folio_results),
        ("quire", by_quire, &mut per_quire_results),
        ("classification", by_sec, &mut per_classification_results),
    ] {
        for (gid, flist) in &gmap {
            let sub_doc = subset_by_folios(&held_slice, flist)?;
            let t_r = compute_research_metrics(&sub_doc, catalog, 0, 20, 0)?;
            let t_b = compute_witness_baseline(&sub_doc, &[2, 3])?;
            for (entry, mdoc, mr, mb, _, _) in &precomputed {
                let cmp = compare_precomputed_against_target(
                    &entry.model_id,
                    &entry.expected_digest,
                    gid,
                    mr,
                    mb,
                    &t_r,
                    &t_b,
                );
                let mv = compute_matched_vocab_comparison(&entry.model_id, gid, mdoc, &sub_doc);
                target_vec.push(GroupScoreRow {
                    group_kind: gkind.into(),
                    group_id: gid.clone(),
                    model_id: entry.model_id.clone(),
                    folio_count: flist.len(),
                    confirmed_tokens: t_r.total_confirmed_tokens,
                    aggregate_distance_ppm: cmp.aggregate_distance_ppm,
                    abs_adj_edit1_diff_ppm: cmp.abs_adj_edit1_diff_ppm,
                    abs_line_init_tvd_diff_ppm: cmp.abs_line_init_tvd_diff_ppm,
                    abs_h2_diff_micro_bits: cmp.abs_h2_diff_micro_bits,
                    matched_ttr_diff_ppm: mv.matched_ttr_diff_ppm,
                });
            }
        }
    }

    // Q1 & Q2 Paired Model Differences with 2,000-Replicate Folio & Quire Block Bootstraps
    let mut paired_q1_q2_comparisons = Vec::new();
    for (qid, right_id) in [
        ("Q1-VS-M8C-H1-C4", pkg.m8c_original.candidate_id.as_str()),
        ("Q1-VS-M8D-BEST-VAL", pkg.m8d_best_val.candidate_id.as_str()),
        ("Q1-VS-M8D-MOD", pkg.m8d_best_modified.candidate_id.as_str()),
        ("Q2-VS-N0-IID", pkg.n0_iid.model_id.as_str()),
        ("Q2-VS-N1-SHUFFLE", pkg.n1_model_stub.model_id.as_str()),
        ("Q2-VS-N2-MARKOV", pkg.n2_markov.model_id.as_str()),
        ("Q2-VS-H2-PLINY", pkg.h2_pliny_cipher.model_id.as_str()),
        (
            "Q2-VS-M8D1-STOCH-SEGREGATED",
            pkg.m8d1_stochastic_comparator.candidate_id.as_str(),
        ),
    ] {
        paired_q1_q2_comparisons.push(paired_cluster_bootstrap(
            qid,
            &pkg.m8d1_primary.candidate_id,
            right_id,
            "folio",
            &per_folio_results,
            boot_reps,
            seed0,
            20,
        ));
        paired_q1_q2_comparisons.push(paired_cluster_bootstrap(
            qid,
            &pkg.m8d1_primary.candidate_id,
            right_id,
            "quire",
            &per_quire_results,
            boot_reps,
            seed0 + 1,
            6,
        ));
    }

    // Sensitivity across available alternate witnesses, split norm, and seeds 1, 2
    let mut sensitivity_results = Vec::new();
    let sens_models = [
        pkg.m8d1_primary.candidate_id.as_str(),
        pkg.m8c_original.candidate_id.as_str(),
    ];
    for (wid, wmeta) in &catalog.witnesses {
        if wid == primary_witness_id {
            continue;
        }
        let note = match wmeta.lineage.independence_kind {
            WitnessIndependenceKind::IndependentPrimary => "Independent Primary Witness",
            _ => "NON-INDEPENDENT Derivative Sensitivity Control ONLY (never independent corroboration)",
        };
        if let Ok(full_w) = catalog.normalize_witness(corpus_root, wid, "norm-eva-conservative-v1")
        {
            if let Ok(Some(w_held)) =
                subset_doc_for_role_partial_aware(&full_w, partition, PartitionRole::HeldOut)
            {
                let wr = compute_research_metrics(&w_held.doc, catalog, 0, 20, 0)?;
                let wb = compute_witness_baseline(&w_held.doc, &[2, 3])?;
                for mid in sens_models {
                    let (_, _, mr, mb, _, _) = precomputed
                        .iter()
                        .find(|x| x.0.model_id == mid)
                        .expect("model");
                    let cmp = compare_precomputed_against_target(mid, "-", wid, mr, mb, &wr, &wb);
                    sensitivity_results.push(M8eSensitivityRow {
                        axis: "witness".into(),
                        variant_label: wid.clone(),
                        witness_lineage_warning: note.into(),
                        model_id: mid.into(),
                        aggregate_distance_ppm: cmp.aggregate_distance_ppm,
                        abs_adj_edit1_diff_ppm: cmp.abs_adj_edit1_diff_ppm,
                        abs_line_init_tvd_diff_ppm: cmp.abs_line_init_tvd_diff_ppm,
                        abs_h2_diff_micro_bits: cmp.abs_h2_diff_micro_bits,
                    });
                }
            }
        }
    }

    if catalog
        .normalization_profiles
        .contains_key("norm-eva-split-uncertain-space-v1")
    {
        let full_sp = catalog.normalize_witness(
            corpus_root,
            primary_witness_id,
            "norm-eva-split-uncertain-space-v1",
        )?;
        let sp_held =
            subset_doc_for_role_partial_aware(&full_sp, partition, PartitionRole::HeldOut)?
                .ok_or_else(|| VoynichError::Validation("missing split norm slice".into()))?
                .doc;
        let sr = compute_research_metrics(&sp_held, catalog, 0, 20, 0)?;
        let sb = compute_witness_baseline(&sp_held, &[2, 3])?;
        for mid in sens_models {
            let (_, _, mr, mb, _, _) = precomputed
                .iter()
                .find(|x| x.0.model_id == mid)
                .expect("model");
            let cmp = compare_precomputed_against_target(
                mid,
                "-",
                "norm-eva-split-uncertain-space-v1",
                mr,
                mb,
                &sr,
                &sb,
            );
            sensitivity_results.push(M8eSensitivityRow {
                axis: "normalization".into(),
                variant_label: "norm-eva-split-uncertain-space-v1".into(),
                witness_lineage_warning: "Alternate uncertain-space splitting normalization".into(),
                model_id: mid.into(),
                aggregate_distance_ppm: cmp.aggregate_distance_ppm,
                abs_adj_edit1_diff_ppm: cmp.abs_adj_edit1_diff_ppm,
                abs_line_init_tvd_diff_ppm: cmp.abs_line_init_tvd_diff_ppm,
                abs_h2_diff_micro_bits: cmp.abs_h2_diff_micro_bits,
            });
        }
    }

    for alt_seed in [1u64, 2u64] {
        for mid in sens_models {
            let sl = pkg.generate_model_slice(mid, target_lines, target_folios, alt_seed)?;
            let sr = compute_research_metrics(&sl.doc, &sl.catalog, 0, 20, 0)?;
            let sb = compute_witness_baseline(&sl.doc, &[2, 3])?;
            let cmp = compare_precomputed_against_target(
                mid,
                "-",
                &format!("seed={alt_seed}"),
                &sr,
                &sb,
                &target_res,
                &target_base,
            );
            sensitivity_results.push(M8eSensitivityRow {
                axis: "random_seed".into(),
                variant_label: format!("seed={alt_seed}"),
                witness_lineage_warning: "Deterministic seed variation sensitivity check".into(),
                model_id: mid.into(),
                aggregate_distance_ppm: cmp.aggregate_distance_ppm,
                abs_adj_edit1_diff_ppm: cmp.abs_adj_edit1_diff_ppm,
                abs_line_init_tvd_diff_ppm: cmp.abs_line_init_tvd_diff_ppm,
                abs_h2_diff_micro_bits: cmp.abs_h2_diff_micro_bits,
            });
        }
    }

    let mut limited_uncertainty_warnings = Vec::new();
    if eligibility.is_synthetic_validation {
        limited_uncertainty_warnings.push(
            "SYNTHETIC FIXTURE INFRASTRUCTURE VALIDATION ONLY — contains zero real Voynich manuscript text; classified InfrastructureValidationFixture.".into(),
        );
    }
    if eligibility.eligible_quires.len() < 6 {
        limited_uncertainty_warnings.push(format!(
            "Only {} complete quires evaluated; quire-cluster bootstrap intervals ({boot_reps} replicates) are descriptive only — do not equate extra bootstrap replicates with independent manuscript samples.",
            eligibility.eligible_quires.len()
        ));
    }

    let complexity_audit = build_m8e_complexity_breakdown(pkg);
    let outcome_cls = if eligibility.is_synthetic_validation {
        OutcomeClassification::InsufficientEvidence
    } else {
        OutcomeClassification::Inconclusive
    };

    let mut report = M8eEvaluationReport {
        schema_version: M8E_REPORT_SCHEMA_VERSION.into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        experiment_lock_digest: lock_dig.clone(),
        frozen_package_digest: pkg_dig.clone(),
        exposure_inventory_digest: exp_dig,
        evaluation_mode: eval_mode,
        eligibility,
        aggregate_comparisons,
        aggregate_matched_vocab,
        per_folio_results,
        per_quire_results,
        per_classification_results,
        paired_q1_q2_comparisons,
        sensitivity_results,
        complexity_audit,
        h3_deferred_spec: pkg.h3_deferred_spec.clone(),
        limited_uncertainty_warnings: limited_uncertainty_warnings.clone(),
        outcome_classification: outcome_cls,
        outcome_rationale: if eval_mode == EvaluationMode::InfrastructureValidationFixture {
            "Synthetic-fixture pipeline validation of M8E frozen evaluator package: verifies digest locking, exposure guards, group-aware reporting, and 2,000-replicate bootstrap mechanics without manuscript data.".into()
        } else {
            "Locked single-pass M8E evaluation across previously unexamined quires comparing frozen M8D1-C1-A125-BPER4 against M8C/M8D mechanical comparators and N0/N1/N2/H2 controls with H3 deferred.".into()
        },
        report_digest: None,
    };
    let rep_dig = report.compute_digest()?;
    report.report_digest = Some(rep_dig.clone());

    let mut input_source_digests = BTreeMap::new();
    for (sid, s) in &catalog.sources {
        if let Some(sha) = &s.content_sha256 {
            input_source_digests.insert(sid.clone(), sha.clone());
        }
    }
    input_source_digests.insert("m8e_frozen_model_package".into(), pkg_dig);

    let manifest = ExperimentReproducibilityManifest {
        schema_version: REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION.into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        experiment_lock_digest: lock_dig,
        hypothesis_registry_digest: spec.hypothesis_registry_digest.clone(),
        corpus_catalog_digest: report.eligibility.catalog_digest.clone(),
        partition_id: Some(partition.partition_id.clone()),
        partition_manifest_digest: Some(report.eligibility.partition_digest.clone()),
        input_source_digests,
        normalization_profile_digests: spec.normalization_profile_digests.clone(),
        implementation_version: spec.implementation_version.clone(),
        random_seed: spec.random_seed,
        output_artifact_digests: BTreeMap::from([("m8e_evaluation_report".into(), rep_dig)]),
        known_limitations: limited_uncertainty_warnings,
        volatile_metadata,
        deterministic_digest: None,
    }
    .with_deterministic_digest()?;

    Ok((report, manifest))
}

pub fn verify_m8e_evaluation_bundle(
    pkg: &FrozenModelPackage,
    exposure: &EvidenceExposureInventory,
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    partition: &PartitionManifest,
    corpus_root: &Path,
    primary_witness_id: &str,
    allow_synthetic_fixture: bool,
    stored_report: &M8eEvaluationReport,
    stored_manifest: &ExperimentReproducibilityManifest,
) -> Result<()> {
    let sr = stored_report.verify_digest()?;
    let sm = stored_manifest.verify_deterministic_digest()?;

    let vol = VolatileExecutionInfo {
        executed_at_utc: "verification-rerun".into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        host_label: None,
        git_commit: None,
        tool_command: Some("verify_m8e_evaluation_bundle".into()),
    };

    let (fr, fm) = run_m8e_independent_evaluation(
        pkg,
        exposure,
        spec,
        catalog,
        partition,
        corpus_root,
        primary_witness_id,
        allow_synthetic_fixture,
        vol,
    )?;
    let fr_d = fr.verify_digest()?;
    if sr != fr_d || stored_report != &fr {
        return Err(VoynichError::IntegrityMismatch(format!(
            "M8E report mismatch on independent re-execution: stored={sr}, recomputed={fr_d}"
        )));
    }
    let fm_d = fm.verify_deterministic_digest()?;
    if sm != fm_d
        || stored_manifest.input_source_digests != fm.input_source_digests
        || stored_manifest.output_artifact_digests != fm.output_artifact_digests
    {
        return Err(VoynichError::IntegrityMismatch(format!(
            "M8E manifest mismatch on independent re-execution: stored={sm}, recomputed={fm_d}"
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 5. Locked Protocol Spec & Synthetic Evaluator Package Materializer
// ---------------------------------------------------------------------------

pub fn default_m8e_locked_experiment(
    m8b_research_dir: &Path,
    hypotheses: &HypothesisRegistry,
) -> Result<LockedExperimentDefinition> {
    let m8b_cat =
        VoynichCorpusCatalog::load_json(&m8b_research_dir.join("corpus_catalog_m8b_v1.json"))?;
    let hyp_dig = hypotheses.verify_embedded_digest()?;
    let cat_dig = m8b_cat.verify_embedded_digest()?;

    let mut norm_digests = BTreeMap::new();
    for nid in [
        "norm-eva-conservative-v1",
        "norm-eva-split-uncertain-space-v1",
    ] {
        let p = m8b_cat
            .normalization_profiles
            .get(nid)
            .ok_or_else(|| VoynichError::Validation(format!("missing profile '{nid}'")))?;
        norm_digests.insert(nid.into(), p.compute_digest()?);
    }

    let params = BTreeMap::from([
        (
            "min_folios".into(),
            CanonicalParamValue::Unsigned(M8E_MIN_FOLIOS as u64),
        ),
        (
            "min_quires".into(),
            CanonicalParamValue::Unsigned(M8E_MIN_QUIRES as u64),
        ),
        (
            "bootstrap_replicates".into(),
            CanonicalParamValue::Unsigned(M8E_DEFAULT_BOOTSTRAP_REPLICATES as u64),
        ),
        (
            "primary_model_id".into(),
            CanonicalParamValue::Text("M8D1-C1-A125-BPER4".into()),
        ),
        (
            "sensitivity_seeds".into(),
            CanonicalParamValue::List(vec![
                CanonicalParamValue::Unsigned(0),
                CanonicalParamValue::Unsigned(1),
                CanonicalParamValue::Unsigned(2),
            ]),
        ),
    ]);

    let spec = LockedExperimentDefinition {
        schema_version: LOCKED_EXPERIMENT_SCHEMA_VERSION.into(),
        case_id: CaseId::new("CASE-002-VOYNICH")?,
        experiment_id: "exp-m8e-independent-eval-v1".into(),
        title: "CASE-002 M8E Frozen-Model Independent Evaluation Protocol".into(),
        research_question: "Q1: Does frozen M8D1-C1-A125-BPER4 generalize beyond Dev/Val to outperform original M8C/M8D wheels on previously unexamined quires? Q2: How does it rank against N0, N1, N2, H2, and segregated stochastic M8D1-A-STOCH-125?".into(),
        hypothesis_ids: hypotheses.hypotheses.keys().cloned().collect(),
        hypothesis_registry_digest: hyp_dig,
        corpus_catalog_digest: cat_dig,
        source_ids: vec!["M8E-EXTERNAL-CORPUS-PENDING".into()],
        witness_ids: vec!["EXTERNAL-PRIMARY-WITNESS".into()],
        normalization_profile_ids: norm_digests.keys().cloned().collect(),
        normalization_profile_digests: norm_digests,
        measurement_definitions: vec![
            MeasurementDefinitionRef {
                measurement_id: "M8E-PRIMARY-AND-BOOTSTRAP".into(),
                measurement_kind: "10_dim_aggregate_per_folio_quire_and_2000_cluster_bootstrap".into(),
                description: "Unaltered M8C 10-dimension distances + matched-size TTR/hapax + per-folio/per-quire/per-section paired differences + 2,000-replicate cluster bootstrap.".into(),
                parameters: BTreeMap::new(),
            },
        ],
        parameters: params,
        inclusion_criteria: vec![
            "Real M8E-B requires >= 60 previously unexamined folios across >= 3 complete unseen quires disjoint from Q1,Q6,Q11,Q13,Q17,Q19.".into(),
        ],
        exclusion_criteria: vec![
            "Exclude all 80 M8B folios, exclude all 6 exposed quires, never treat derivative witnesses as independent samples, never tune models after unblinding.".into(),
        ],
        planned_comparisons: vec![
            PlannedComparisonSpec {
                comparison_id: "Q1-M8D1-VS-M8C-M8D".into(),
                left_witness_id: "EXTERNAL-PRIMARY-WITNESS".into(),
                right_witness_id: "EXTERNAL-PRIMARY-WITNESS".into(),
                normalization_profile_id: "norm-eva-conservative-v1".into(),
                rationale: "Test whether M8D1-C1 improves generalization over M8C H1-C4 & M8D wheels on unseen quires.".into(),
            },
            PlannedComparisonSpec {
                comparison_id: "Q2-M8D1-VS-CONTROLS".into(),
                left_witness_id: "EXTERNAL-PRIMARY-WITNESS".into(),
                right_witness_id: "EXTERNAL-PRIMARY-WITNESS".into(),
                normalization_profile_id: "norm-eva-conservative-v1".into(),
                rationale: "Benchmark M8D1-C1 against N0, N1, N2, H2, and segregated stochastic M8D1-A-STOCH-125.".into(),
            },
        ],
        evaluation_criteria: vec![
            "Preserve all negative results, maintain strict segregation of M8D1-A-STOCH-125, and never claim support from Q1 improvement alone if controls still dominate or uncertainty intervals are limited.".into(),
        ],
        implementation_version: "0.1.0".into(),
        lifecycle_state: ExperimentLifecycleState::Draft,
        lifecycle_history: vec![],
        revises: Some("exp-m8d1-dose-response-v1".into()),
        revision_reason: Some("M8E-A frozen evaluator protocol prior to external corpus administration".into()),
        partition_id: None,
        partition_manifest_digest: None,
        evaluation_mode: Some(EvaluationMode::Exploratory),
        random_seed: Some(0),
        digest_strategy: CANONICAL_NO_FLOAT_DIGEST_STRATEGY.into(),
        trust_limitation: "Locked SHA-256 package/spec digests establish pre-commitment; real blind independence depends on third-party corpus selection before execution, then binding via bind_m8e_confirmatory_spec.".into(),
        lock_digest: None,
    };
    Ok(spec
        .register(
            "Register M8E frozen independent evaluation protocol prior to external corpus selection",
            Some("nullwake-m8e-a".into()),
            Some("2026-12-16T21:15:00Z".into()),
        )?
        .lock(
            "Lock M8E frozen models, metric weights, exposure exclusions, and 2,000-replicate bootstrap settings",
            Some("nullwake-m8e-a".into()),
            Some("2026-12-16T21:15:00Z".into()),
        )?)
}

/// Bind the frozen pre-corpus M8E-A protocol to an administered external corpus and partition
/// without modifying any frozen model definitions, metric weights, or bootstrap settings.
pub fn bind_m8e_confirmatory_spec(
    protocol: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    partition: &PartitionManifest,
    primary_witness_id: &str,
    experiment_id: &str,
    evaluation_mode: EvaluationMode,
    timestamp_utc: &str,
) -> Result<LockedExperimentDefinition> {
    protocol.verify_lock_digest()?;
    let cat_dig = catalog.compute_digest()?;
    let part_dig = partition
        .partition_digest
        .clone()
        .ok_or_else(|| VoynichError::Validation("partition missing partition_digest".into()))?;
    if !catalog.witnesses.contains_key(primary_witness_id) {
        return Err(VoynichError::Validation(format!(
            "primary witness `{primary_witness_id}` missing from corpus catalog"
        )));
    }
    let source_ids: Vec<String> = catalog.sources.keys().cloned().collect();
    let planned_comparisons = protocol
        .planned_comparisons
        .iter()
        .map(|pc| PlannedComparisonSpec {
            comparison_id: pc.comparison_id.clone(),
            left_witness_id: primary_witness_id.to_string(),
            right_witness_id: primary_witness_id.to_string(),
            normalization_profile_id: pc.normalization_profile_id.clone(),
            rationale: pc.rationale.clone(),
        })
        .collect();

    let bound = LockedExperimentDefinition {
        schema_version: protocol.schema_version.clone(),
        case_id: protocol.case_id.clone(),
        experiment_id: experiment_id.to_string(),
        title: format!("{} [Bound: {}]", protocol.title, partition.partition_id),
        research_question: protocol.research_question.clone(),
        hypothesis_ids: protocol.hypothesis_ids.clone(),
        hypothesis_registry_digest: protocol.hypothesis_registry_digest.clone(),
        corpus_catalog_digest: cat_dig,
        source_ids,
        witness_ids: vec![primary_witness_id.to_string()],
        normalization_profile_ids: protocol.normalization_profile_ids.clone(),
        normalization_profile_digests: protocol.normalization_profile_digests.clone(),
        measurement_definitions: protocol.measurement_definitions.clone(),
        parameters: protocol.parameters.clone(),
        inclusion_criteria: protocol.inclusion_criteria.clone(),
        exclusion_criteria: protocol.exclusion_criteria.clone(),
        planned_comparisons,
        evaluation_criteria: protocol.evaluation_criteria.clone(),
        implementation_version: protocol.implementation_version.clone(),
        lifecycle_state: ExperimentLifecycleState::Draft,
        lifecycle_history: vec![],
        revises: Some(protocol.experiment_id.clone()),
        revision_reason: Some(format!(
            "Bind frozen M8E-A protocol to catalog {} and partition {} without parameter changes",
            catalog.corpus_id, partition.partition_id
        )),
        partition_id: Some(partition.partition_id.clone()),
        partition_manifest_digest: Some(part_dig),
        evaluation_mode: Some(evaluation_mode),
        random_seed: protocol.random_seed,
        digest_strategy: protocol.digest_strategy.clone(),
        trust_limitation: protocol.trust_limitation.clone(),
        lock_digest: None,
    };

    Ok(bound
        .register(
            "Register bound M8E evaluation revision referencing frozen M8E-A protocol",
            Some("nullwake-m8e-bind".into()),
            Some(timestamp_utc.to_string()),
        )?
        .lock(
            "Lock bound catalog, partition, and witness identifiers prior to execution",
            Some("nullwake-m8e-bind".into()),
            Some(timestamp_utc.to_string()),
        )?)
}

/// Write a completely self-contained M8E evaluator package including synthetic
/// 6-folio / 3-quire IVTFF validation fixture (zero real manuscript text).
pub fn write_m8e_evaluator_package(
    pkg_dir: &Path,
    m8b_research_dir: &Path,
    hypotheses: &HypothesisRegistry,
) -> Result<(String, String, String)> {
    std::fs::create_dir_all(pkg_dir)?;
    let pkg = FrozenModelPackage::build_from_dev_corpus(m8b_research_dir)?;
    let exposure = EvidenceExposureInventory::build_from_case002(m8b_research_dir)?;
    let spec = default_m8e_locked_experiment(m8b_research_dir, hypotheses)?;

    pkg.write_json(&pkg_dir.join("frozen_model_package.json"))?;
    exposure.write_json(&pkg_dir.join("evidence_exposure_inventory.json"))?;
    spec.write_json(&pkg_dir.join("exp_m8e_independent_eval_v1.locked.json"))?;

    // Synthetic fixture directory (strictly synthetic folios f901r..f903v across SYNTH-Q1..Q3)
    let syn_dir = pkg_dir.join("synthetic_fixture");
    let raw_dir = syn_dir.join("raw");
    std::fs::create_dir_all(&raw_dir)?;

    let w1_text = "\
#=IVTFF Eva- 2.0\n\
# Synthetic M8E validation fixture witness W-SYNTH-P1 (zero historical Voynich data)\n\
<f900r> <! $Q=S0 $P=A $L=A $H=1>\n\
<f900r.1,@P0> daiin.chol.ol.dy.or.al\n\
<f901r> <! $Q=S1 $P=A $L=A $H=1>\n\
<f901r.1,@P0> daiin.chedy.qokedy.shol.chol.ol.dy.or\n\
<f901r.2,+P0> qokain.chedy.shedy.qokaiin.otey.okar.dy.dal\n\
<f901r.3,+P0> shol.ol.chedy.chedy.qokedy.otol.y?,[a:o].dar\n\
<f901v> <! $Q=S1 $P=B $L=A $H=1>\n\
<f901v.1,@P0> chol.qokedy.otedy.daiin.shol.ol.ar.al\n\
<f901v.2,+P0> qokain.chedy.qokeey.shedy.qokor.dy.dar.ol\n\
<f902r> <! $Q=S2 $P=C $L=A $H=1>\n\
<f902r.1,@P0> otedy.chedy.qokaiin.shol.daiin.chol.ol.ey\n\
<f902r.2,+P0> shol.qokedy.chedy.qokedy.otedy.al.or.dy\n\
<f902v> <! $Q=S2 $P=D $L=A $H=1>\n\
<f902v.1,@P0> daiin.ol.qokain.chedy.shedy.otey.dy.ar\n\
<f902v.2,+P0> qokedy.shol.chol.qokeey.okar.al.ol.or\n\
<f903r> <! $Q=S3 $P=E $L=B $H=2>\n\
<f903r.1,@P0> qokedy.qokedy.shedy.chedy.ol.ey.dy.ar\n\
<f903r.2,+P0> chedy.shedy.qokain.qokedy.otar.al.dy.or\n\
<f903v> <! $Q=S3 $P=F $L=B $H=2>\n\
<f903v.1,@P0> shedy.qokedy.chedy.ol.qokain.otol.dy.ey\n\
<f903v.2,+P0> qokedy.chedy.shedy.daiin.shol.ol.ar.dy\n";

    let w2_text = w1_text
        .replace("W-SYNTH-P1", "W-SYNTH-P2")
        .replace("y?,[a:o]", "y?,o")
        .replace("qokeey", "qokeoy");

    std::fs::write(raw_dir.join("SYNTH_W1.ivtff.txt"), w1_text.as_bytes())?;
    std::fs::write(raw_dir.join("SYNTH_W2.ivtff.txt"), w2_text.as_bytes())?;

    let sha1 = hash_bytes(w1_text.as_bytes());
    let sha2 = hash_bytes(w2_text.as_bytes());

    let fids: Vec<FolioId> = [
        "f900r", "f901r", "f901v", "f902r", "f902v", "f903r", "f903v",
    ]
    .into_iter()
    .map(FolioId::new)
    .collect::<Result<Vec<_>>>()?;

    let mut folios_map = BTreeMap::new();
    for (idx, fid) in fids.iter().enumerate() {
        let q = format!("SYNTH-Q{idx}", idx = (idx + 1) / 2);
        let bf = format!("SYNTH-BF{}", (idx + 1) / 2);
        let (sec, cur) = if idx < 5 {
            (ManuscriptSection::Herbal, "CurrierA")
        } else {
            (ManuscriptSection::Biological, "CurrierB")
        };
        folios_map.insert(
            fid.clone(),
            FolioMetadata {
                folio_id: fid.clone(),
                section: sec,
                illustration_type: Some(sec),
                codicological_section: Some(sec),
                quire: Some(q),
                bifolium_id: Some(bf),
                currier_language_tag: Some(cur.into()),
                davis_hand_tag: Some(if idx < 5 {
                    "Hand1".into()
                } else {
                    "Hand2".into()
                }),
                beinecke_reference_url: None,
                interpretive_metadata_note:
                    "Synthetic validation folio only (zero manuscript text).".into(),
                metadata_uncertainties: vec![],
                notes: None,
            },
        );
    }

    let s1 = SourceArtifact {
        schema_version: SOURCE_ARTIFACT_SCHEMA_VERSION.into(),
        source_id: "SRC-SYNTH-W1".into(),
        title: "Synthetic M8E Fixture Witness 1".into(),
        kind: SourceKind::TranscriptionExcerpt,
        source_url: "https://localhost/nullwake/m8e-synthetic-fixture".into(),
        publisher_or_maintainer: "Nullwake M8E-A Synthetic Fixture".into(),
        retrieval_date_utc: None,
        version_or_revision: Some("1.0.0".into()),
        license_status: LicenseStatus::Cc0PublicDomainDedication,
        license_or_usage_conditions: "Deterministic software test fixture".into(),
        local_relative_path: Some("raw/SYNTH_W1.ivtff.txt".into()),
        content_sha256: Some(sha1),
        upstream_full_file_sha256: None,
        excerpt_folio_scope: fids.clone(),
        transcription_conventions: Some("EVA synthetic".into()),
        known_uncertainties: vec![],
        provenance_limitations: vec!["Synthetic software validation fixture".into()],
        record_digest: None,
    }
    .with_digest()?;

    let s2 = SourceArtifact {
        schema_version: SOURCE_ARTIFACT_SCHEMA_VERSION.into(),
        source_id: "SRC-SYNTH-W2".into(),
        title: "Synthetic M8E Fixture Witness 2".into(),
        kind: SourceKind::TranscriptionExcerpt,
        source_url: "https://localhost/nullwake/m8e-synthetic-fixture".into(),
        publisher_or_maintainer: "Nullwake M8E-A Synthetic Fixture".into(),
        retrieval_date_utc: None,
        version_or_revision: Some("1.0.0".into()),
        license_status: LicenseStatus::Cc0PublicDomainDedication,
        license_or_usage_conditions: "Deterministic software test fixture".into(),
        local_relative_path: Some("raw/SYNTH_W2.ivtff.txt".into()),
        content_sha256: Some(sha2),
        upstream_full_file_sha256: None,
        excerpt_folio_scope: fids.clone(),
        transcription_conventions: Some("EVA synthetic".into()),
        known_uncertainties: vec![],
        provenance_limitations: vec!["Synthetic software validation fixture".into()],
        record_digest: None,
    }
    .with_digest()?;

    let w1 = TranscriptionWitness {
        schema_version: WITNESS_SCHEMA_VERSION.into(),
        witness_id: "W-SYNTH-P1".into(),
        display_name: "Synthetic Primary 1".into(),
        transcriber_attribution: "Synthetic Fixture Generator".into(),
        source_id: s1.source_id.clone(),
        alphabet: TranscriptionAlphabet::Eva,
        file_format: TranscriptionFileFormat::Ivtff20,
        lineage: TranscriptionLineage {
            independence_kind: WitnessIndependenceKind::IndependentPrimary,
            parent_witness_ids: vec![],
            lineage_basis: "Primary synthetic fixture witness".into(),
            derivation_operations: vec![],
        },
        ivtff_header_alphabet_code: Some("Eva-".into()),
        covered_folios: fids.clone(),
        known_uncertainties: vec![],
        record_digest: None,
    }
    .with_digest()?;

    let w2 = TranscriptionWitness {
        schema_version: WITNESS_SCHEMA_VERSION.into(),
        witness_id: "W-SYNTH-P2".into(),
        display_name: "Synthetic Primary 2".into(),
        transcriber_attribution: "Synthetic Fixture Generator".into(),
        source_id: s2.source_id.clone(),
        alphabet: TranscriptionAlphabet::Eva,
        file_format: TranscriptionFileFormat::Ivtff20,
        lineage: TranscriptionLineage {
            independence_kind: WitnessIndependenceKind::IndependentPrimary,
            parent_witness_ids: vec![],
            lineage_basis: "Independent synthetic fixture witness".into(),
            derivation_operations: vec![],
        },
        ivtff_header_alphabet_code: Some("Eva-".into()),
        covered_folios: fids.clone(),
        known_uncertainties: vec![],
        record_digest: None,
    }
    .with_digest()?;

    let p_cons = eva_conservative_v1()?;
    let p_split = eva_split_uncertain_space_v1()?;
    let p_cur = currier_conservative_v1()?;

    let mut syn_cat = VoynichCorpusCatalog {
        schema_version: CORPUS_CATALOG_SCHEMA_VERSION.into(),
        case_id: CaseId::new("CASE-002-VOYNICH")?,
        corpus_id: "VOYNICH-M8E-SYNTHETIC-FIXTURE".into(),
        title: "M8E Synthetic Validation Fixture (Zero Historical Manuscript Data)".into(),
        folios: folios_map,
        sources: BTreeMap::from([(s1.source_id.clone(), s1), (s2.source_id.clone(), s2)]),
        witnesses: BTreeMap::from([(w1.witness_id.clone(), w1), (w2.witness_id.clone(), w2)]),
        normalization_profiles: BTreeMap::from([
            (p_cons.profile_id.clone(), p_cons),
            (p_split.profile_id.clone(), p_split),
            (p_cur.profile_id.clone(), p_cur),
        ]),
        trust_limitation: "Synthetic infrastructure fixture only.".into(),
        catalog_digest: None,
    };
    let cat_dig_syn = syn_cat.compute_digest()?;
    syn_cat.catalog_digest = Some(cat_dig_syn.clone());
    syn_cat.write_json(&syn_dir.join("corpus_catalog_synth_v1.json"))?;

    let mk_item = |fid: &str, quire: &str| PartitionItem {
        unit_id: fid.into(),
        group_key: quire.into(),
        witness_ids: vec!["W-SYNTH-P1".into(), "W-SYNTH-P2".into()],
        declared_groups: BTreeMap::from([(GroupingConstraint::Quire, quire.into())]),
    };

    let syn_part = PartitionManifest {
        schema_version: PARTITION_MANIFEST_SCHEMA_VERSION.into(),
        case_id: CaseId::new("CASE-002-VOYNICH")?,
        partition_id: "part-m8e-synth-6f-3q-v1".into(),
        grouping_rule: PartitionGroupingRule::FolioLevel,
        corpus_catalog_digest: cat_dig_syn,
        partitions: BTreeMap::from([
            (
                PartitionRole::Development,
                vec![mk_item("f900r", "SYNTH-Q0")],
            ),
            (
                PartitionRole::HeldOut,
                vec![
                    mk_item("f901r", "SYNTH-Q1"),
                    mk_item("f901v", "SYNTH-Q1"),
                    mk_item("f902r", "SYNTH-Q2"),
                    mk_item("f902v", "SYNTH-Q2"),
                    mk_item("f903r", "SYNTH-Q3"),
                    mk_item("f903v", "SYNTH-Q3"),
                ],
            ),
        ]),
        notes: vec![
            "M8E synthetic validation fixture (zero historical Voynich manuscript folios).".into(),
        ],
        enforced_groupings: vec![GroupingConstraint::Folio, GroupingConstraint::Quire],
        unknown_group_policy: None,
        partition_digest: None,
    }
    .with_digest()?;
    syn_part.write_json(&syn_dir.join("part_synth_6f_3q_v1.json"))?;
    let syn_spec = bind_m8e_confirmatory_spec(
        &spec,
        &syn_cat,
        &syn_part,
        "W-SYNTH-P1",
        "exp-m8e-synth-val-v1",
        EvaluationMode::InfrastructureValidationFixture,
        "2026-12-16T21:15:00Z",
    )?;
    syn_spec.write_json(&syn_dir.join("exp_m8e_synth_val_v1.locked.json"))?;

    Ok((
        pkg.package_digest.unwrap(),
        exposure.inventory_digest.unwrap(),
        spec.lock_digest.unwrap(),
    ))
}

/// Inspect pairwise witness independence across two catalog witnesses.
pub fn summarize_witness_independence(
    catalog: &VoynichCorpusCatalog,
    left: &str,
    right: &str,
) -> Result<WitnessIndependenceAssessment> {
    assess_witness_pair_independence(left, right, &catalog.witnesses)
}
