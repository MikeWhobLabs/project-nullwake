//! M8D.1: Mechanical Dose-Response Experiment.
//!
//! Bounded preregistered investigation (`<= 18` candidates across Arm A local
//! advancement dose-response, Arm B graded boundary modulation, and Arm C
//! combined rules) testing whether intermittent mechanical scheduling resolves
//! M8D's binary-rule overshoots without vocabulary collapse or lookup bloat.
//!
//! All prior milestone modules (`generators.rs`, `comparative.rs`,
//! `ablation.rs`) remain unmodified.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nullwake_research::{
    hash_json, CanonicalParamValue, CaseId, EvaluationMode, ExperimentLifecycleState,
    ExperimentReproducibilityManifest, HypothesisRegistry, LockedExperimentDefinition,
    MeasurementDefinitionRef, OutcomeClassification, PartitionManifest, PartitionRole,
    PlannedComparisonSpec, PredictionSpec, RegisteredHypothesis, VolatileExecutionInfo,
    CANONICAL_NO_FLOAT_DIGEST_STRATEGY, LOCKED_EXPERIMENT_SCHEMA_VERSION,
    REGISTERED_HYPOTHESIS_SCHEMA_VERSION, REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION,
};
use serde::{Deserialize, Serialize};

use crate::ablation::{
    compute_matched_vocab_comparison, MatchedVocabComparison, MATCHED_FIXED_VOCAB_WINDOW,
};
use crate::baseline::{classify_token_uncertainty, compute_witness_baseline};
use crate::comparative::{
    compare_model_against_target, LatinControlMetadata, ModelTargetComparison,
};
use crate::corpus::{validate_corpus_on_disk, VoynichCorpusCatalog};
use crate::error::{Result, VoynichError};
use crate::eval_protocol::{subset_doc_for_role_partial_aware, DevelopmentValidationView};
use crate::generators::{
    build_generated_corpus_slice, dev_confirmed_tokens_and_line_lengths,
    fit_h1_wheel_candidates_on_dev, GeneratedCorpusSlice, H1WheelConfig, H2VerboseCipherModel,
    H3DeferredSpec, N0IidSymbolModel, N1TokenShuffleModel, N2CharMarkovModel, SplitMix64,
};
use crate::held_out::validate_partition_against_corpus;
use crate::metrics::compute_research_metrics;
use crate::normalize::NormalizedWitnessDocument;

pub const DOSE_RESPONSE_REPORT_SCHEMA_VERSION: &str = "1.0.0";
pub const MAX_M8D1_CANDIDATE_BUDGET: usize = 18;
pub const MIN_REACHABLE_STATES_GATE: usize = 500;
pub const MIN_VAL_MATCHED_TTR_GATE_PPM: u64 = 300_000;

// ---------------------------------------------------------------------------
// 1. Intermittent Local & Graded Boundary Scheduling Rules
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoseArm {
    /// Arm A: Varying single-ring advancement dose (0%..100%), no boundary reset.
    ArmALocal,
    /// Arm B: Varying line-boundary modulation strength/frequency, simultaneous advancement.
    ArmBBoundary,
    /// Arm C: Bounded combinations justified by Arms A and B.
    ArmCCombined,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum IntermittentLocalRule {
    /// 0% single-ring transitions; always step `[1, 2, 1, 0]` simultaneously.
    None,
    /// Deterministic counter schedule: every `period`-th token advances strictly
    /// 1 ring from `ring_order`, otherwise advances `[1, 2, 1, 0]`.
    PeriodicSingleRing {
        period: usize,
        ring_order: Vec<usize>,
    },
    /// Pure state-dependent trigger (no token counter): when `indices[trigger_ring]`
    /// is at slot `len - 1` (the wrap notch), advance strictly `target_ring` by +1;
    /// otherwise advance simultaneous `[1, 2, 1, 0]`.
    CarryTriggeredLocal {
        trigger_ring: usize,
        target_ring: usize,
    },
    /// Explicitly flagged stochastic single-ring advancement (`is_stochastic = true`),
    /// segregated from deterministic mechanical evaluation.
    StochasticSingleRing {
        prob_ppm: u64,
        ring_order: Vec<usize>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum GradedBoundaryRule {
    /// 0% line-boundary reset; wheel alignment carries continuously across lines.
    None,
    /// Every `line_period`-th line start (`line_idx % line_period == 0`), resets prefix
    /// ring to `prefix_slot` and applies `core_offset`.
    PeriodicPrefixReset {
        line_period: usize,
        prefix_slot: usize,
        core_offset: usize,
    },
    /// Cycles line-start prefix ring across top `arc_size` slots (`line_idx % arc_size`)
    /// with fixed `core_offset` per line, capping concentration at ~`1 / arc_size`.
    CyclicSubArcReset { arc_size: usize, core_offset: usize },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoseConfig {
    pub candidate_id: String,
    pub model_version: String,
    pub arm: DoseArm,
    pub nominal_local_rate_ppm: u64,
    pub nominal_boundary_rate_ppm: u64,
    pub is_stochastic: bool,
    pub ring_prefix: Vec<String>,
    pub ring_core: Vec<String>,
    pub ring_suffix: Vec<String>,
    pub base_steps: [usize; 3],
    pub local_rule: IntermittentLocalRule,
    pub boundary_rule: GradedBoundaryRule,
    pub fallback_tokens_per_line: usize,
    pub schedule_mechanism_note: String,
}

fn is_valid_eva_slot(slot: &str) -> bool {
    slot.len() <= 4 && slot.chars().all(|c| c.is_ascii_lowercase() || c == '\'')
}

impl DoseConfig {
    pub fn validate_budget(&self) -> Result<()> {
        if self.candidate_id.trim().is_empty() {
            return Err(VoynichError::Validation(
                "DoseConfig candidate_id cannot be empty".into(),
            ));
        }
        if self.ring_core.is_empty() || self.ring_core.len() > 12 {
            return Err(VoynichError::Validation(format!(
                "M8D.1 '{}' ring_core must have 1..=12 slots",
                self.candidate_id
            )));
        }
        if self.ring_prefix.len() > 12 || self.ring_suffix.len() > 12 {
            return Err(VoynichError::Validation(format!(
                "M8D.1 '{}' exceeds 12 slots/ring",
                self.candidate_id
            )));
        }
        let total_slots = self.ring_prefix.len() + self.ring_core.len() + self.ring_suffix.len();
        if total_slots > 44 {
            return Err(VoynichError::Validation(format!(
                "M8D.1 '{}' total_slots={total_slots} exceeds 44 cap",
                self.candidate_id
            )));
        }
        for s in self
            .ring_prefix
            .iter()
            .chain(self.ring_core.iter())
            .chain(self.ring_suffix.iter())
        {
            if s.is_empty() || !is_valid_eva_slot(s) {
                return Err(VoynichError::Validation(format!(
                    "M8D.1 '{}' invalid slot '{s}' (must be 1..=4 valid EVA chars)",
                    self.candidate_id
                )));
            }
        }
        if self.base_steps.iter().all(|&s| s == 0) {
            return Err(VoynichError::Validation(
                "DoseConfig base_steps cannot be all zero".into(),
            ));
        }

        let rule_is_stochastic = matches!(
            self.local_rule,
            IntermittentLocalRule::StochasticSingleRing { .. }
        );
        if rule_is_stochastic != self.is_stochastic {
            return Err(VoynichError::Validation(format!(
                "M8D.1 '{}' is_stochastic flag disagrees with IntermittentLocalRule",
                self.candidate_id
            )));
        }

        match &self.local_rule {
            IntermittentLocalRule::None => {}
            IntermittentLocalRule::PeriodicSingleRing { period, ring_order } => {
                if *period == 0 || ring_order.is_empty() || ring_order.len() > 4 {
                    return Err(VoynichError::Validation(
                        "PeriodicSingleRing requires period>=1 and ring_order 1..=4".into(),
                    ));
                }
                if ring_order.iter().any(|&r| r > 2) {
                    return Err(VoynichError::Validation(
                        "PeriodicSingleRing ring indices must be 0..=2".into(),
                    ));
                }
            }
            IntermittentLocalRule::CarryTriggeredLocal {
                trigger_ring,
                target_ring,
            } => {
                if *trigger_ring > 2 || *target_ring > 2 {
                    return Err(VoynichError::Validation(
                        "CarryTriggeredLocal ring indices must be 0..=2".into(),
                    ));
                }
            }
            IntermittentLocalRule::StochasticSingleRing {
                prob_ppm,
                ring_order,
            } => {
                if *prob_ppm > 1_000_000
                    || ring_order.is_empty()
                    || ring_order.iter().any(|&r| r > 2)
                {
                    return Err(VoynichError::Validation(
                        "Invalid StochasticSingleRing rule".into(),
                    ));
                }
            }
        }

        match &self.boundary_rule {
            GradedBoundaryRule::None => {}
            GradedBoundaryRule::PeriodicPrefixReset { line_period, .. } => {
                if *line_period == 0 {
                    return Err(VoynichError::Validation(
                        "PeriodicPrefixReset line_period must be >= 1".into(),
                    ));
                }
            }
            GradedBoundaryRule::CyclicSubArcReset { arc_size, .. } => {
                if *arc_size < 2 || *arc_size > self.ring_prefix.len() {
                    return Err(VoynichError::Validation(
                        "CyclicSubArcReset requires 2 <= arc_size <= ring_prefix.len()".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn config_digest(&self) -> Result<String> {
        Ok(hash_json(self)?)
    }

    pub fn token_counter_modulus(&self) -> usize {
        match &self.local_rule {
            IntermittentLocalRule::PeriodicSingleRing { period, ring_order } => {
                (*period).saturating_mul(ring_order.len()).max(1)
            }
            _ => 1,
        }
    }

    pub fn line_counter_modulus(&self) -> usize {
        match &self.boundary_rule {
            GradedBoundaryRule::None => 1,
            GradedBoundaryRule::PeriodicPrefixReset { line_period, .. } => (*line_period).max(1),
            GradedBoundaryRule::CyclicSubArcReset { arc_size, .. } => (*arc_size).max(1),
        }
    }

    pub fn theoretical_ring_state_space(&self) -> u64 {
        (self.ring_prefix.len().max(1) as u64)
            .saturating_mul(self.ring_core.len().max(1) as u64)
            .saturating_mul(self.ring_suffix.len().max(1) as u64)
    }

    pub fn distinct_producible_tokens_theoretical(&self) -> usize {
        let mut set = BTreeSet::new();
        for p in &self.ring_prefix {
            for c in &self.ring_core {
                for s in &self.ring_suffix {
                    set.insert(format!("{p}{c}{s}"));
                }
            }
        }
        set.len()
    }
}

#[derive(Debug, Clone)]
pub struct DoseGenerator {
    pub config: DoseConfig,
    indices: [usize; 3],
    rng: SplitMix64,
}

impl DoseGenerator {
    pub fn new(config: DoseConfig, seed: u64) -> Result<Self> {
        config.validate_budget()?;
        let mut rng = SplitMix64::new(seed);
        let lens = [
            config.ring_prefix.len().max(1),
            config.ring_core.len().max(1),
            config.ring_suffix.len().max(1),
        ];
        // Consume 4 draws matching M8C/M8D initial ring alignment alignment convention.
        let indices = [
            rng.next_index(lens[0]),
            rng.next_index(lens[1]),
            rng.next_index(lens[2]),
        ];
        let _ = rng.next_index(1);
        Ok(Self {
            config,
            indices,
            rng,
        })
    }

    pub fn current_indices(&self) -> [usize; 3] {
        self.indices
    }

    /// Emit one token and execute Factor A + Factor B state transitions cleanly.
    /// Returns `(token, took_local_step)`.
    pub fn next_token(
        &mut self,
        pos_in_line: usize,
        line_idx: usize,
        step_idx: usize,
    ) -> (String, bool) {
        let lens = [
            self.config.ring_prefix.len(),
            self.config.ring_core.len(),
            self.config.ring_suffix.len(),
        ];

        // 1. Line-boundary graded modulation at pos_in_line == 0
        if pos_in_line == 0 {
            match &self.config.boundary_rule {
                GradedBoundaryRule::None => {}
                GradedBoundaryRule::PeriodicPrefixReset {
                    line_period,
                    prefix_slot,
                    core_offset,
                } => {
                    if line_idx % *line_period == 0 {
                        self.indices[0] = prefix_slot % lens[0];
                        self.indices[1] = (self.indices[1] + core_offset) % lens[1];
                    }
                }
                GradedBoundaryRule::CyclicSubArcReset {
                    arc_size,
                    core_offset,
                } => {
                    self.indices[0] = (line_idx % *arc_size) % lens[0];
                    self.indices[1] = (self.indices[1] + core_offset) % lens[1];
                }
            }
        }

        // 2. Read aligned EVA token
        let tok = format!(
            "{}{}{}",
            self.config.ring_prefix[self.indices[0] % lens[0]],
            self.config.ring_core[self.indices[1] % lens[1]],
            self.config.ring_suffix[self.indices[2] % lens[2]],
        );

        // 3. Advance ring indices via IntermittentLocalRule
        let mut took_local = false;
        match &self.config.local_rule {
            IntermittentLocalRule::None => {
                for k in 0..3 {
                    self.indices[k] = (self.indices[k] + self.config.base_steps[k]) % lens[k];
                }
            }
            IntermittentLocalRule::PeriodicSingleRing { period, ring_order } => {
                if step_idx % *period == 0 {
                    let which = (step_idx / *period) % ring_order.len();
                    let active = ring_order[which];
                    self.indices[active] = (self.indices[active] + 1) % lens[active];
                    took_local = true;
                } else {
                    for k in 0..3 {
                        self.indices[k] = (self.indices[k] + self.config.base_steps[k]) % lens[k];
                    }
                }
            }
            IntermittentLocalRule::CarryTriggeredLocal {
                trigger_ring,
                target_ring,
            } => {
                // Trigger notch sits at last slot (`len - 1`) of `trigger_ring`.
                if self.indices[*trigger_ring] == lens[*trigger_ring] - 1 {
                    self.indices[*target_ring] =
                        (self.indices[*target_ring] + 1) % lens[*target_ring];
                    // If target != trigger, advance trigger only next beat? Wait: if target != trigger,
                    // trigger remains at len-1! Ensure trigger clears or target == trigger moves trigger cleanly:
                    if *target_ring != *trigger_ring {
                        self.indices[*trigger_ring] = 0;
                    }
                    took_local = true;
                } else {
                    for k in 0..3 {
                        self.indices[k] = (self.indices[k] + self.config.base_steps[k]) % lens[k];
                    }
                }
            }
            IntermittentLocalRule::StochasticSingleRing {
                prob_ppm,
                ring_order,
            } => {
                if self.rng.next_ppm() < *prob_ppm {
                    let active = ring_order[self.rng.next_index(ring_order.len())];
                    self.indices[active] = (self.indices[active] + 1) % lens[active];
                    took_local = true;
                } else {
                    for k in 0..3 {
                        self.indices[k] = (self.indices[k] + self.config.base_steps[k]) % lens[k];
                    }
                }
            }
        }

        (tok, took_local)
    }

    pub fn generate_corpus(
        &mut self,
        dev_line_lengths: &[usize],
        total_lines: usize,
        folios_count: usize,
    ) -> Result<(GeneratedCorpusSlice, u64)> {
        let mut lines = Vec::with_capacity(total_lines);
        let mut step_idx = 0usize;
        let mut local_count = 0u64;
        for line_idx in 0..total_lines {
            let llen = if dev_line_lengths.is_empty() {
                self.config.fallback_tokens_per_line.max(1)
            } else {
                dev_line_lengths[self.rng.next_index(dev_line_lengths.len())]
            };
            let mut toks = Vec::with_capacity(llen);
            for pos in 0..llen {
                let (t, took_local) = self.next_token(pos, line_idx, step_idx);
                if took_local {
                    local_count += 1;
                }
                toks.push(t);
                step_idx += 1;
            }
            lines.push(toks);
        }
        let slice = build_generated_corpus_slice(&self.config.candidate_id, &lines, folios_count)?;
        Ok((slice, local_count))
    }
}

// ---------------------------------------------------------------------------
// 2. Preregistered Bounded 18-Candidate Suite (Strictly Dev-Derived Rings)
// ---------------------------------------------------------------------------

fn dev_line_initial_prefixes(dev_doc: &NormalizedWitnessDocument) -> Vec<String> {
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    for lines in dev_doc.folios.values() {
        for l in lines {
            if let Some(first) = l
                .tokens
                .iter()
                .find(|t| !t.is_empty() && classify_token_uncertainty(t) == (false, false, false))
            {
                let chars: Vec<char> = first.chars().collect();
                let plen = if chars.len() >= 4 { 2 } else { 1 };
                *counts.entry(chars[..plen].iter().collect()).or_insert(0) += 1;
            }
        }
    }
    let mut ranked: Vec<(String, u64)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.into_iter().take(10).map(|(k, _)| k).collect()
}

/// Build the strictly bounded 18-candidate preregistered M8D.1 suite from Dev only.
pub fn build_m8d1_dose_response_suite(
    dev_doc: &NormalizedWitnessDocument,
    m8c_ref: &H1WheelConfig,
) -> Result<Vec<DoseConfig>> {
    let init_pref = dev_line_initial_prefixes(dev_doc);
    let def_pref = m8c_ref.ring_prefix.clone();
    let core = m8c_ref.ring_core.clone();
    let suff = m8c_ref.ring_suffix.clone();
    let ring_order = vec![2, 0, 1];
    let base_steps = [1, 2, 1];

    let arm_a = vec![
        DoseConfig {
            candidate_id: "M8D1-A-000".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmALocal,
            nominal_local_rate_ppm: 0,
            nominal_boundary_rate_ppm: 0,
            is_stochastic: false,
            ring_prefix: def_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::None,
            boundary_rule: GradedBoundaryRule::None,
            fallback_tokens_per_line: 8,
            schedule_mechanism_note:
                "0% local control (deterministic M8C/M8D simultaneous [1,2,1] endpoint).".into(),
        },
        DoseConfig {
            candidate_id: "M8D1-A-0625".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmALocal,
            nominal_local_rate_ppm: 62_500,
            nominal_boundary_rate_ppm: 0,
            is_stochastic: false,
            ring_prefix: def_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::PeriodicSingleRing {
                period: 16,
                ring_order: ring_order.clone(),
            },
            boundary_rule: GradedBoundaryRule::None,
            fallback_tokens_per_line: 8,
            schedule_mechanism_note:
                "6.25% local (1 single-ring step per 16 tokens cycling [2,0,1]).".into(),
        },
        DoseConfig {
            candidate_id: "M8D1-A-125".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmALocal,
            nominal_local_rate_ppm: 125_000,
            nominal_boundary_rate_ppm: 0,
            is_stochastic: false,
            ring_prefix: def_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::PeriodicSingleRing {
                period: 8,
                ring_order: ring_order.clone(),
            },
            boundary_rule: GradedBoundaryRule::None,
            fallback_tokens_per_line: 8,
            schedule_mechanism_note:
                "12.5% local (1 single-ring step per 8 tokens cycling [2,0,1]).".into(),
        },
        DoseConfig {
            candidate_id: "M8D1-A-250".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmALocal,
            nominal_local_rate_ppm: 250_000,
            nominal_boundary_rate_ppm: 0,
            is_stochastic: false,
            ring_prefix: def_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::PeriodicSingleRing {
                period: 4,
                ring_order: ring_order.clone(),
            },
            boundary_rule: GradedBoundaryRule::None,
            fallback_tokens_per_line: 8,
            schedule_mechanism_note: "25% local (1 single-ring step per 4 tokens cycling [2,0,1])."
                .into(),
        },
        DoseConfig {
            candidate_id: "M8D1-A-500".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmALocal,
            nominal_local_rate_ppm: 500_000,
            nominal_boundary_rate_ppm: 0,
            is_stochastic: false,
            ring_prefix: def_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::PeriodicSingleRing {
                period: 2,
                ring_order: ring_order.clone(),
            },
            boundary_rule: GradedBoundaryRule::None,
            fallback_tokens_per_line: 8,
            schedule_mechanism_note: "50% local (1 single-ring step per 2 tokens cycling [2,0,1])."
                .into(),
        },
        DoseConfig {
            candidate_id: "M8D1-A-1000".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmALocal,
            nominal_local_rate_ppm: 1_000_000,
            nominal_boundary_rate_ppm: 0,
            is_stochastic: false,
            ring_prefix: def_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::PeriodicSingleRing {
                period: 1,
                ring_order: ring_order.clone(),
            },
            boundary_rule: GradedBoundaryRule::None,
            fallback_tokens_per_line: 8,
            schedule_mechanism_note: "100% local endpoint (matches M8D-10-R1-ALT-DET).".into(),
        },
        DoseConfig {
            candidate_id: "M8D1-A-CARRY-TRIG".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmALocal,
            nominal_local_rate_ppm: 111_111,
            nominal_boundary_rate_ppm: 0,
            is_stochastic: false,
            ring_prefix: def_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::CarryTriggeredLocal {
                trigger_ring: 2,
                target_ring: 2,
            },
            boundary_rule: GradedBoundaryRule::None,
            fallback_tokens_per_line: 8,
            schedule_mechanism_note:
                "State-dependent suffix-wrap notch (~11.1%, zero external counter).".into(),
        },
        DoseConfig {
            candidate_id: "M8D1-A-STOCH-125".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmALocal,
            nominal_local_rate_ppm: 125_000,
            nominal_boundary_rate_ppm: 0,
            is_stochastic: true,
            ring_prefix: def_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::StochasticSingleRing {
                prob_ppm: 125_000,
                ring_order: ring_order.clone(),
            },
            boundary_rule: GradedBoundaryRule::None,
            fallback_tokens_per_line: 8,
            schedule_mechanism_note:
                "Segregated stochastic 12.5% comparator (requires non-deterministic randomization)."
                    .into(),
        },
    ];

    let arm_b = vec![
        DoseConfig {
            candidate_id: "M8D1-B-NONE".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmBBoundary,
            nominal_local_rate_ppm: 0,
            nominal_boundary_rate_ppm: 0,
            is_stochastic: false,
            ring_prefix: init_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::None,
            boundary_rule: GradedBoundaryRule::None,
            fallback_tokens_per_line: 8,
            schedule_mechanism_note: "0% boundary control on Dev line-initial prefix ring order.".into(),
        },
        DoseConfig {
            candidate_id: "M8D1-B-PER8".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmBBoundary,
            nominal_local_rate_ppm: 0,
            nominal_boundary_rate_ppm: 125_000,
            is_stochastic: false,
            ring_prefix: init_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::None,
            boundary_rule: GradedBoundaryRule::PeriodicPrefixReset {
                line_period: 8,
                prefix_slot: 0,
                core_offset: 1,
            },
            fallback_tokens_per_line: 8,
            schedule_mechanism_note: "12.5% boundary modulation (prefix reset +1 core every 8th line).".into(),
        },
        DoseConfig {
            candidate_id: "M8D1-B-PER4".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmBBoundary,
            nominal_local_rate_ppm: 0,
            nominal_boundary_rate_ppm: 250_000,
            is_stochastic: false,
            ring_prefix: init_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::None,
            boundary_rule: GradedBoundaryRule::PeriodicPrefixReset {
                line_period: 4,
                prefix_slot: 0,
                core_offset: 1,
            },
            fallback_tokens_per_line: 8,
            schedule_mechanism_note: "25% boundary modulation (prefix reset +1 core every 4th line).".into(),
        },
        DoseConfig {
            candidate_id: "M8D1-B-PER2".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmBBoundary,
            nominal_local_rate_ppm: 0,
            nominal_boundary_rate_ppm: 500_000,
            is_stochastic: false,
            ring_prefix: init_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::None,
            boundary_rule: GradedBoundaryRule::PeriodicPrefixReset {
                line_period: 2,
                prefix_slot: 0,
                core_offset: 1,
            },
            fallback_tokens_per_line: 8,
            schedule_mechanism_note: "50% boundary modulation (prefix reset +1 core every 2nd line).".into(),
        },
        DoseConfig {
            candidate_id: "M8D1-B-SUBARC3".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmBBoundary,
            nominal_local_rate_ppm: 0,
            nominal_boundary_rate_ppm: 333_333,
            is_stochastic: false,
            ring_prefix: init_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::None,
            boundary_rule: GradedBoundaryRule::CyclicSubArcReset {
                arc_size: 3,
                core_offset: 1,
            },
            fallback_tokens_per_line: 8,
            schedule_mechanism_note: "Every line rotates initial prefix cyclically across top 3 slots (~33% concentration).".into(),
        },
        DoseConfig {
            candidate_id: "M8D1-B-PIN100".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmBBoundary,
            nominal_local_rate_ppm: 0,
            nominal_boundary_rate_ppm: 1_000_000,
            is_stochastic: false,
            ring_prefix: init_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::None,
            boundary_rule: GradedBoundaryRule::PeriodicPrefixReset {
                line_period: 1,
                prefix_slot: 0,
                core_offset: 1,
            },
            fallback_tokens_per_line: 8,
            schedule_mechanism_note: "100% hard pin endpoint (matches M8D-01-R2 deterministic variant).".into(),
        },
    ];

    let arm_c = vec![
        DoseConfig {
            candidate_id: "M8D1-C1-A125-BPER4".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmCCombined,
            nominal_local_rate_ppm: 125_000,
            nominal_boundary_rate_ppm: 250_000,
            is_stochastic: false,
            ring_prefix: init_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::PeriodicSingleRing {
                period: 8,
                ring_order: ring_order.clone(),
            },
            boundary_rule: GradedBoundaryRule::PeriodicPrefixReset {
                line_period: 4,
                prefix_slot: 0,
                core_offset: 1,
            },
            fallback_tokens_per_line: 8,
            schedule_mechanism_note: "Combined: 12.5% periodic local + 25% boundary reset.".into(),
        },
        DoseConfig {
            candidate_id: "M8D1-C2-A125-BSUBARC3".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmCCombined,
            nominal_local_rate_ppm: 125_000,
            nominal_boundary_rate_ppm: 333_333,
            is_stochastic: false,
            ring_prefix: init_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::PeriodicSingleRing {
                period: 8,
                ring_order: ring_order.clone(),
            },
            boundary_rule: GradedBoundaryRule::CyclicSubArcReset {
                arc_size: 3,
                core_offset: 1,
            },
            fallback_tokens_per_line: 8,
            schedule_mechanism_note: "Combined: 12.5% periodic local + 3-slot cyclic sub-arc.".into(),
        },
        DoseConfig {
            candidate_id: "M8D1-C3-ACARRY-BSUBARC3".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmCCombined,
            nominal_local_rate_ppm: 111_111,
            nominal_boundary_rate_ppm: 333_333,
            is_stochastic: false,
            ring_prefix: init_pref.clone(),
            ring_core: core.clone(),
            ring_suffix: suff.clone(),
            base_steps,
            local_rule: IntermittentLocalRule::CarryTriggeredLocal {
                trigger_ring: 2,
                target_ring: 2,
            },
            boundary_rule: GradedBoundaryRule::CyclicSubArcReset {
                arc_size: 3,
                core_offset: 1,
            },
            fallback_tokens_per_line: 8,
            schedule_mechanism_note: "Combined: state-dependent wrap notch (~11.1%) + 3-slot sub-arc (zero token counter).".into(),
        },
        DoseConfig {
            candidate_id: "M8D1-C4-A0625-BPER2".into(),
            model_version: "1.0.0".into(),
            arm: DoseArm::ArmCCombined,
            nominal_local_rate_ppm: 62_500,
            nominal_boundary_rate_ppm: 500_000,
            is_stochastic: false,
            ring_prefix: init_pref,
            ring_core: core,
            ring_suffix: suff,
            base_steps,
            local_rule: IntermittentLocalRule::PeriodicSingleRing {
                period: 16,
                ring_order,
            },
            boundary_rule: GradedBoundaryRule::PeriodicPrefixReset {
                line_period: 2,
                prefix_slot: 0,
                core_offset: 1,
            },
            fallback_tokens_per_line: 8,
            schedule_mechanism_note: "Combined: 6.25% periodic local + 50% boundary reset.".into(),
        },
    ];

    let mut all = Vec::with_capacity(MAX_M8D1_CANDIDATE_BUDGET);
    all.extend(arm_a);
    all.extend(arm_b);
    all.extend(arm_c);
    for c in &all {
        c.validate_budget()?;
    }
    Ok(all)
}

// ---------------------------------------------------------------------------
// 3. State-Space Verification (Mathematical Reachability vs Finite Visits)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoseStateSpaceRecord {
    pub model_id: String,
    pub arm: DoseArm,
    pub is_stochastic: bool,
    pub theoretical_ring_state_space: u64,
    pub auxiliary_counter_states: usize,
    /// Exact cycle graph reachable ring coordinates (None when stochastic).
    pub mathematically_reachable_ring_states: Option<usize>,
    pub empirically_visited_ring_states_2500: usize,
    pub empirically_visited_ring_states_10000: usize,
    pub deterministic_transient_length: usize,
    pub deterministic_cycle_length: usize,
    pub short_cycle_detected: bool,
    pub distinct_producible_tokens_theoretical: usize,
    pub distinct_tokens_at_2500: usize,
    pub distinct_tokens_at_10000: usize,
    pub vocab_saturation_ppm_at_10000: u64,
    pub state_recurrence_rate_ppm: u64,
    pub initial_state_sensitivity_jaccard_ppm: u64,
    pub passes_state_space_gate: bool,
    pub gate_note: String,
}

pub fn analyze_dose_state_space(config: &DoseConfig, seed: u64) -> Result<DoseStateSpaceRecord> {
    config.validate_budget()?;
    let line_len = config.fallback_tokens_per_line.max(1);
    let tok_mod = config.token_counter_modulus();
    let line_mod = config.line_counter_modulus();
    let aux_states = tok_mod.saturating_mul(line_mod);

    // 1. Exact deterministic mathematical cycle graph trace (only when !is_stochastic)
    let (math_reach, transient_len, cycle_len) = if config.is_stochastic {
        (None, 0usize, 0usize)
    } else {
        let mut g = DoseGenerator::new(config.clone(), seed)?;
        let mut seen: BTreeMap<([usize; 3], usize, usize, usize), usize> = BTreeMap::new();
        let mut ring_coords: BTreeSet<[usize; 3]> = BTreeSet::new();
        let mut tr = 0usize;
        let mut cyc = 0usize;
        for step in 0..250_000usize {
            let line_idx = step / line_len;
            let pos = step % line_len;
            let key = (
                g.current_indices(),
                pos,
                line_idx % line_mod,
                step % tok_mod,
            );
            if let Some(&first) = seen.get(&key) {
                tr = first;
                cyc = step - first;
                break;
            }
            seen.insert(key, step);
            ring_coords.insert(g.current_indices());
            let _ = g.next_token(pos, line_idx, step);
        }
        (Some(ring_coords.len()), tr, cyc)
    };

    // 2. Finite empirical runs at 2,500 and 10,000 tokens
    let mut emp = DoseGenerator::new(config.clone(), seed)?;
    let mut emp_rings_2500: BTreeSet<[usize; 3]> = BTreeSet::new();
    let mut emp_rings_10000: BTreeSet<[usize; 3]> = BTreeSet::new();
    let mut toks_2500: BTreeSet<String> = BTreeSet::new();
    let mut toks_10000: BTreeSet<String> = BTreeSet::new();
    let mut recurrences_2500 = 0u64;

    for step in 0..10_000usize {
        let line_idx = step / line_len;
        let pos = step % line_len;
        let cur = emp.current_indices();
        let (tok, _) = emp.next_token(pos, line_idx, step);
        emp_rings_10000.insert(cur);
        toks_10000.insert(tok.clone());
        if step < 2500 {
            if !emp_rings_2500.insert(cur) {
                recurrences_2500 += 1;
            }
            toks_2500.insert(tok);
        }
    }

    // 3. Initial alignment sensitivity across seeds 0..5
    let mut seed_sets: Vec<BTreeSet<String>> = Vec::with_capacity(5);
    for s in 0..5u64 {
        let mut g = DoseGenerator::new(config.clone(), s)?;
        let mut s_set = BTreeSet::new();
        for step in 0..2500usize {
            let (t, _) = g.next_token(step % line_len, step / line_len, step);
            s_set.insert(t);
        }
        seed_sets.push(s_set);
    }
    let mut j_sum = 0u64;
    let mut j_cnt = 0u64;
    for i in 0..seed_sets.len() {
        for j in (i + 1)..seed_sets.len() {
            let inter = seed_sets[i].intersection(&seed_sets[j]).count() as u64;
            let uni = seed_sets[i].union(&seed_sets[j]).count() as u64;
            j_sum += if uni == 0 {
                1_000_000
            } else {
                (inter * 1_000_000 + uni / 2) / uni
            };
            j_cnt += 1;
        }
    }

    let theo_toks = config.distinct_producible_tokens_theoretical();
    let sat_ppm = if theo_toks == 0 {
        0
    } else {
        (toks_10000.len() as u64 * 1_000_000 + (theo_toks as u64 / 2)) / theo_toks as u64
    };
    let short_cycle = !config.is_stochastic && cycle_len > 0 && cycle_len < 200;
    let passes = match math_reach {
        Some(r) => r >= MIN_REACHABLE_STATES_GATE && !short_cycle,
        None => false, // Stochastic segregated comparator excluded from deterministic finalist gate
    };
    let gate_note = if config.is_stochastic {
        "Segregated stochastic comparator (random draws; mathematical deterministic cycle undefined).".into()
    } else if !passes {
        format!(
            "Failed gate: reachable={:?} (min {MIN_REACHABLE_STATES_GATE}), short_cycle={short_cycle}",
            math_reach
        )
    } else {
        format!(
            "Passed gate: reachable={:?}/990, cycle={cycle_len}",
            math_reach
        )
    };

    Ok(DoseStateSpaceRecord {
        model_id: config.candidate_id.clone(),
        arm: config.arm,
        is_stochastic: config.is_stochastic,
        theoretical_ring_state_space: config.theoretical_ring_state_space(),
        auxiliary_counter_states: aux_states,
        mathematically_reachable_ring_states: math_reach,
        empirically_visited_ring_states_2500: emp_rings_2500.len(),
        empirically_visited_ring_states_10000: emp_rings_10000.len(),
        deterministic_transient_length: transient_len,
        deterministic_cycle_length: cycle_len,
        short_cycle_detected: short_cycle,
        distinct_producible_tokens_theoretical: theo_toks,
        distinct_tokens_at_2500: toks_2500.len(),
        distinct_tokens_at_10000: toks_10000.len(),
        vocab_saturation_ppm_at_10000: sat_ppm,
        state_recurrence_rate_ppm: (recurrences_2500 * 1_000_000) / 2500,
        initial_state_sensitivity_jaccard_ppm: if j_cnt == 0 { 1_000_000 } else { j_sum / j_cnt },
        passes_state_space_gate: passes,
        gate_note,
    })
}

// ---------------------------------------------------------------------------
// 4. Canonical Complexity Accounting (Generator vs External Input Data)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoseComplexityRecord {
    pub model_id: String,
    pub family_or_arm: String,
    pub is_stochastic: bool,
    pub rings: usize,
    pub symbol_slots: usize,
    pub additional_mechanical_components: String,
    pub additional_state_description: String,
    pub schedule_representation_bytes: usize,
    pub adjustable_parameters: usize,
    pub generator_description_bytes: usize,
    pub external_input_data_bytes: usize,
    pub total_with_external_bytes: usize,
    pub required_operator_information: String,
    pub estimated_ops_per_token: u64,
    pub accounting_note: String,
}

fn line_hist_bytes(line_lengths: &[usize]) -> usize {
    let mut h: BTreeMap<usize, u32> = BTreeMap::new();
    for &l in line_lengths {
        *h.entry(l).or_insert(0) += 1;
    }
    2 + h.len() * 5
}

pub fn compute_dose_complexity(
    cfg: &DoseConfig,
    dev_line_lengths: &[usize],
) -> DoseComplexityRecord {
    let total_slots = cfg.ring_prefix.len() + cfg.ring_core.len() + cfg.ring_suffix.len();
    let slot_bytes: usize = cfg
        .ring_prefix
        .iter()
        .chain(cfg.ring_core.iter())
        .chain(cfg.ring_suffix.iter())
        .map(|s| 1 + s.len())
        .sum();
    let (loc_bytes, loc_comp, loc_state, loc_ops) = match &cfg.local_rule {
        IntermittentLocalRule::None => (
            1usize,
            "None (fixed base step gear)".into(),
            "0 extra counter bits".into(),
            3u64,
        ),
        IntermittentLocalRule::PeriodicSingleRing { period, ring_order } => (
            3 + ring_order.len(),
            format!(
                "Beat counter mod {period} + {} ring selector",
                ring_order.len()
            ),
            format!(
                "1 integer counter mod {} states",
                cfg.token_counter_modulus()
            ),
            3u64,
        ),
        IntermittentLocalRule::CarryTriggeredLocal { trigger_ring, .. } => (
            3usize,
            format!("Wrap-notch detent at last slot of ring {trigger_ring}"),
            "0 extra counter bits (pure ring notch state)".into(),
            2u64,
        ),
        IntermittentLocalRule::StochasticSingleRing { ring_order, .. } => (
            5 + ring_order.len(),
            "External Bernoulli randomizer / coin-flip".into(),
            "1 stochastic choice per token".into(),
            3u64,
        ),
    };
    let (bnd_bytes, bnd_comp, bnd_state, bnd_ops) = match &cfg.boundary_rule {
        GradedBoundaryRule::None => (1usize, "None".into(), "0 line counter states".into(), 0u64),
        GradedBoundaryRule::PeriodicPrefixReset { line_period, .. } => (
            4usize,
            format!("Line counter mod {line_period} + reset mark"),
            format!("Line counter mod {line_period} states"),
            1u64,
        ),
        GradedBoundaryRule::CyclicSubArcReset { arc_size, .. } => (
            3usize,
            format!("{arc_size}-slot initial sub-arc index stop"),
            format!("Sub-arc index mod {arc_size} states"),
            1u64,
        ),
    };
    let hist_b = line_hist_bytes(dev_line_lengths);
    let core_b = 6 + slot_bytes + loc_bytes + bnd_bytes;
    let gen_b = core_b + hist_b;
    let adj_params = total_slots + 3 + loc_bytes + bnd_bytes;

    DoseComplexityRecord {
        model_id: cfg.candidate_id.clone(),
        family_or_arm: format!("{:?}", cfg.arm),
        is_stochastic: cfg.is_stochastic,
        rings: 3,
        symbol_slots: total_slots,
        additional_mechanical_components: format!("Local: {loc_comp}; Boundary: {bnd_comp}"),
        additional_state_description: format!("{loc_state}; {bnd_state}"),
        schedule_representation_bytes: loc_bytes + bnd_bytes,
        adjustable_parameters: adj_params,
        generator_description_bytes: gen_b,
        external_input_data_bytes: 0,
        total_with_external_bytes: gen_b,
        required_operator_information: if cfg.is_stochastic {
            "Per-token random decision + ring selector".into()
        } else {
            "Pure deterministic ring marks / periodic count".into()
        },
        estimated_ops_per_token: loc_ops + bnd_ops,
        accounting_note: "Length-prefixed binary encoding (rings + schedule + shared Dev line-length histogram); NOT a formal MDL bound.".into(),
    }
}

pub fn baseline_dose_complexity(
    dev_doc: &NormalizedWitnessDocument,
    n0: &N0IidSymbolModel,
    n1: &N1TokenShuffleModel,
    n2: &N2CharMarkovModel,
    h2: &H2VerboseCipherModel,
    pliny_raw_bytes: usize,
) -> Vec<DoseComplexityRecord> {
    let (dev_tokens, line_lengths) = dev_confirmed_tokens_and_line_lengths(dev_doc);
    let hist_b = line_hist_bytes(&line_lengths);

    let mut tok_len_hist: BTreeMap<usize, u32> = BTreeMap::new();
    for &tl in &n0.token_lengths {
        *tok_len_hist.entry(tl).or_insert(0) += 1;
    }
    let n0_sym = 2 + n0
        .symbol_weights
        .iter()
        .map(|(s, _)| 1 + s.len() + 4)
        .sum::<usize>();
    let n0_gen = n0_sym + 2 + tok_len_hist.len() * 5 + hist_b;

    let mut vocab: BTreeMap<&str, u32> = BTreeMap::new();
    for t in &dev_tokens {
        *vocab.entry(t.as_str()).or_insert(0) += 1;
    }
    let n1_tab = 4 + vocab.iter().map(|(t, _)| 1 + t.len() + 4).sum::<usize>();

    let mut n2_tab = 4usize;
    let mut n2_edges = 0usize;
    for (ctx, opts) in &n2.transitions {
        n2_tab += 1 + ctx.len() + 2;
        n2_edges += opts.len();
        n2_tab += opts.iter().map(|(s, _)| 1 + s.len() + 4).sum::<usize>();
    }

    let h2_tab: usize = 4 + h2
        .encode_table
        .iter()
        .map(|(k, v)| 1 + k.len() + 2 + v.iter().map(|t| 1 + t.len()).sum::<usize>())
        .sum::<usize>();

    vec![
        DoseComplexityRecord {
            model_id: n0.model_id.clone(),
            family_or_arm: "Null N0".into(),
            is_stochastic: true,
            rings: 0,
            symbol_slots: 0,
            additional_mechanical_components: "Weighted unigram RNG".into(),
            additional_state_description: "1 stateless sampler".into(),
            schedule_representation_bytes: 0,
            adjustable_parameters: n0.symbol_weights.len() + 2,
            generator_description_bytes: n0_gen,
            external_input_data_bytes: 0,
            total_with_external_bytes: n0_gen,
            required_operator_information: "Stateless symbol/length sampling".into(),
            estimated_ops_per_token: 6,
            accounting_note: "Canonical length-prefixed encoding + shared Dev line-length hist.".into(),
        },
        DoseComplexityRecord {
            model_id: n1.model_id.clone(),
            family_or_arm: "Null N1".into(),
            is_stochastic: true,
            rings: 0,
            symbol_slots: 0,
            additional_mechanical_components: "Dev token dictionary sampler".into(),
            additional_state_description: "Stateless multinomial table".into(),
            schedule_representation_bytes: n1_tab,
            adjustable_parameters: vocab.len(),
            generator_description_bytes: n1_tab + hist_b,
            external_input_data_bytes: 0,
            total_with_external_bytes: n1_tab + hist_b,
            required_operator_information: "Full Dev vocabulary lookup table".into(),
            estimated_ops_per_token: 1,
            accounting_note: "Canonical token multiset table + shared Dev line-length hist.".into(),
        },
        DoseComplexityRecord {
            model_id: n2.model_id.clone(),
            family_or_arm: "Statistical N2".into(),
            is_stochastic: true,
            rings: 0,
            symbol_slots: 0,
            additional_mechanical_components: "Digital trigram Markov transition table".into(),
            additional_state_description: "2-char within-token context".into(),
            schedule_representation_bytes: n2_tab,
            adjustable_parameters: n2_edges,
            generator_description_bytes: n2_tab + hist_b,
            external_input_data_bytes: 0,
            total_with_external_bytes: n2_tab + hist_b,
            required_operator_information: "197-context Markov table".into(),
            estimated_ops_per_token: 6,
            accounting_note: "Canonical trigram transition table + shared Dev line-length hist.".into(),
        },
        DoseComplexityRecord {
            model_id: h2.model_id.clone(),
            family_or_arm: "H2 Encoded Language".into(),
            is_stochastic: true,
            rings: 0,
            symbol_slots: 0,
            additional_mechanical_components: "Homophonic verbose cipher table + plaintext scroll".into(),
            additional_state_description: "Stateless greedy plaintext scanner".into(),
            schedule_representation_bytes: h2_tab,
            adjustable_parameters: h2.encode_table.len() * 2,
            generator_description_bytes: h2_tab + hist_b,
            external_input_data_bytes: pliny_raw_bytes,
            total_with_external_bytes: h2_tab + hist_b + pliny_raw_bytes,
            required_operator_information: "Reversible cipher table PLUS external Latin plaintext source (Pliny NH 20)".into(),
            estimated_ops_per_token: 2,
            accounting_note: "Separates generator cipher table (3,456 B) from external Pliny Latin plaintext required to drive generation.".into(),
        },
    ]
}

// ---------------------------------------------------------------------------
// 5. Hypotheses Registry V3 & Locked Experiment Definition Helpers
// ---------------------------------------------------------------------------

pub fn default_m8d1_hypothesis_registry() -> Result<HypothesisRegistry> {
    let cid = CaseId::new("CASE-002-VOYNICH")?;
    let mut reg = HypothesisRegistry::new(
        cid.clone(),
        "CASE-002-HYP-M8D1-V3",
        "CASE-002 Voynich Competing Hypotheses & M8D.1 Dose-Response Extensions",
        "Tests intermittent local advancement and graded boundary modulation in bounded dose-response design prior to M8E independent evaluation.",
        "Local SHA-256 registry digests guarantee snapshot immutability after registration.",
    );
    let ts = "2026-12-16T20:45:00Z";
    let entries = vec![
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H1-MECHANICAL-GENERATION".into(),
            case_id: cid.clone(),
            title: "H1: Mechanical or algorithmic generation".into(),
            description: "Compact rotating-element generator without semantic source plaintext.".into(),
            mechanism_family: "mechanical_or_algorithmic_generation".into(),
            assumptions: vec!["Compact rotating rings can approximate statistical distributions.".into()],
            measurable_predictions: vec![PredictionSpec::Specified {
                prediction_id: "P-H1-M8D1".into(),
                target_measurement: "10-metric M8C/M8D evaluation suite".into(),
                expectation: "Bounded <=44-slot wheel rules exhibit nonlinear trade-offs across transition dose levels.".into(),
                conditions: vec!["Deterministic schedules prioritized; stochastic variants segregated".into()],
            }],
            potential_falsifiers: vec!["No tested dose improves Validation aggregate distance without failing diversity/entropy gates.".into()],
            required_evidence: vec!["Arm A, Arm B, and Arm C dose-response curves".into()],
            known_limitations: vec!["Resemblance never implies historical authorship.".into()],
            registration_version: "3.0.0".into(),
            registered_at_utc: ts.into(),
            revises: Some("CASE-002-HYP-M8D-V2".into()),
            revision_reason: Some("M8D.1 bounded dose-response refinement".into()),
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H1-M8D1-A-INTERMITTENT-LOCAL-ADVANCEMENT".into(),
            case_id: cid.clone(),
            title: "H1-M8D.1-A: Intermittent Local Advancement".into(),
            description: "Interspersing single-ring steps at 6.25%-50% among simultaneous multi-ring steps may reduce 100% edit-1 overshoot (~35.8%) toward observed Voynichese (~3.7%-4.1%) while preserving token diversity.".into(),
            mechanism_family: "intermittent_local_rotational_advancement".into(),
            assumptions: vec!["State-dependent nonlinearities may alter both adjacent edit-1 and n-gram statistics.".into()],
            measurable_predictions: vec![PredictionSpec::Specified {
                prediction_id: "P-M8D1-A".into(),
                target_measurement: "adjacent_edit_1_ppm and aggregate_distance_ppm".into(),
                expectation: "Intermediate local step rates (6.25%-25%) bring adjacent_edit_1_ppm closer to ~37,000-41,000 ppm than 0% (~0) or 100% (~358,000), while maintaining Val matched TTR >= 300,000 ppm.".into(),
                conditions: vec!["Arm A periodic 0..100% + carry-triggered deterministic schedules".into()],
            }],
            potential_falsifiers: vec![
                "Intermediate local rates still worsen overall Validation aggregate discrepancy relative to M8D-00 (0%) or degrade bigram/entropy structure.".into(),
            ],
            required_evidence: vec!["Arm A dose-response table across Dev and Val".into()],
            known_limitations: vec!["Counter-driven schedules require an additional beat counter unless carry-triggered.".into()],
            registration_version: "1.0.0".into(),
            registered_at_utc: ts.into(),
            revises: None,
            revision_reason: None,
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H1-M8D1-B-GRADED-BOUNDARY-MODULATION".into(),
            case_id: cid.clone(),
            title: "H1-M8D.1-B: Graded Line-Boundary Modulation".into(),
            description: "Periodic line resets (12.5%-50% of lines) or 3-slot cyclic initial sub-arcs may shift line_initial_tvd_ppm toward empirical Voynichese (~286,000-335,000 ppm) without forcing 100% concentration (~996,000 ppm).".into(),
            mechanism_family: "graded_boundary_state_modulation".into(),
            assumptions: vec!["Line-initial differentiation need not be all-or-nothing on every manuscript line.".into()],
            measurable_predictions: vec![PredictionSpec::Specified {
                prediction_id: "P-M8D1-B".into(),
                target_measurement: "line_initial_tvd_ppm and abs_line_init_tvd_diff_ppm".into(),
                expectation: "Graded boundary modulation lowers abs_line_init_tvd_diff_ppm relative to both 0% (no boundary signal) and 100% (extreme overshoot).".into(),
                conditions: vec!["Arm B periodic resets & 3-slot cyclic sub-arc".into()],
            }],
            potential_falsifiers: vec![
                "All graded boundary rules either stay noisy near 0 or trigger short cycles / worsen Validation aggregate fit.".into(),
            ],
            required_evidence: vec!["Arm B graded dose-response curve + cycle audit".into()],
            known_limitations: vec!["Periodic line resets assume line parity or beat counting.".into()],
            registration_version: "1.0.0".into(),
            registered_at_utc: ts.into(),
            revises: None,
            revision_reason: None,
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H1-M8D1-C-STATE-SPACE-PRESERVATION".into(),
            case_id: cid.clone(),
            title: "H1-M8D.1-C: State-Space & Vocabulary Preservation under Intermittent Interaction".into(),
            description: "Combining intermittent local steps (6.25%-12.5%) with graded/sub-arc boundary modulation preserves >= 500 mathematically reachable ring states and Val matched TTR >= 300,000 ppm, avoiding M8D-11 collapse.".into(),
            mechanism_family: "intermittent_interaction_state_preservation".into(),
            assumptions: vec!["Sparse local steps leave multi-ring mixing intact across lines.".into()],
            measurable_predictions: vec![PredictionSpec::Specified {
                prediction_id: "P-M8D1-C".into(),
                target_measurement: "mathematically_reachable_ring_states and matched_ttr_ppm".into(),
                expectation: "Arm C configurations retain >=500 reachable ring states and Val matched TTR >= 300,000 ppm while beating universal M8D-11 in Validation aggregate distance.".into(),
                conditions: vec!["4 bounded Arm C combinations only".into()],
            }],
            potential_falsifiers: vec![
                "Even sparse Arm C combinations collapse below 500 reachable states or fail to beat M8D-00/0% endpoint controls on Validation.".into(),
            ],
            required_evidence: vec!["Exact graph reachability & saturation counts alongside Dev/Val/Q13 comparison".into()],
            known_limitations: vec!["Q13 remains exploratory cross-section evidence; formal confirmatory testing deferred to M8E.".into()],
            registration_version: "1.0.0".into(),
            registered_at_utc: ts.into(),
            revises: None,
            revision_reason: None,
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H2-ENCODED-NATURAL-LANGUAGE".into(),
            case_id: cid.clone(),
            title: "H2: Encoded natural language".into(),
            description: "Reversible cipher encoding of natural-language source text (Pliny NH 20 comparator).".into(),
            mechanism_family: "encoded_natural_language".into(),
            assumptions: vec!["Encoding preserves recoverability of plaintext.".into()],
            measurable_predictions: vec![PredictionSpec::NotYetSpecified {
                reason: "External baseline retained unmodified from M8C.".into(),
            }],
            potential_falsifiers: vec!["Outperformed on unseen sections.".into()],
            required_evidence: vec!["Unmodified M8C control output".into()],
            known_limitations: vec!["Single verbose cipher control tested; external plaintext required.".into()],
            registration_version: "3.0.0".into(),
            registered_at_utc: ts.into(),
            revises: Some("CASE-002-HYP-M8D-V2".into()),
            revision_reason: Some("Preserved unmodified as comparator".into()),
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H3-HYBRID-MIXED-SYSTEM".into(),
            case_id: cid,
            title: "H3: Hybrid or mixed system (Deferred Comparator)".into(),
            description: "Combined linguistic/semantic stems with mechanical affixing (deferred beyond M8D.1).".into(),
            mechanism_family: "hybrid_or_mixed_system".into(),
            assumptions: vec!["Regime variation across Currier A/B.".into()],
            measurable_predictions: vec![PredictionSpec::NotYetSpecified {
                reason: "Deferred beyond M8D.1; no superiority over H3 claimed.".into(),
            }],
            potential_falsifiers: vec!["Outperformed on M8E+ held-out sections.".into()],
            required_evidence: vec!["Concrete hybrid specification in M8E+".into()],
            known_limitations: vec!["Untested in M8D.1.".into()],
            registration_version: "3.0.0".into(),
            registered_at_utc: ts.into(),
            revises: Some("CASE-002-HYP-M8D-V2".into()),
            revision_reason: Some("Preserved unmodified as deferred comparator".into()),
            content_digest: None,
        },
    ];

    for h in entries {
        reg.register(h)?;
    }
    Ok(reg.with_digest()?)
}

pub fn default_m8d1_locked_experiment(
    catalog: &VoynichCorpusCatalog,
    partition: &PartitionManifest,
    hypotheses: &HypothesisRegistry,
) -> Result<LockedExperimentDefinition> {
    let cat_dig = catalog.verify_embedded_digest()?;
    let part_dig = partition.verify_digest()?;
    let hyp_dig = hypotheses.verify_embedded_digest()?;

    let mut norm_digests = BTreeMap::new();
    for nid in [
        "norm-eva-conservative-v1",
        "norm-eva-split-uncertain-space-v1",
        "norm-currier-conservative-v1",
    ] {
        let prof = catalog.normalization_profiles.get(nid).ok_or_else(|| {
            VoynichError::Validation(format!("missing profile '{nid}' in catalog"))
        })?;
        norm_digests.insert(nid.to_string(), prof.compute_digest()?);
    }

    let params = BTreeMap::from([
        (
            "candidate_budget_max".into(),
            CanonicalParamValue::Unsigned(MAX_M8D1_CANDIDATE_BUDGET as u64),
        ),
        (
            "min_reachable_states_gate".into(),
            CanonicalParamValue::Unsigned(MIN_REACHABLE_STATES_GATE as u64),
        ),
        (
            "min_val_matched_ttr_gate_ppm".into(),
            CanonicalParamValue::Unsigned(MIN_VAL_MATCHED_TTR_GATE_PPM),
        ),
        (
            "generated_lines_primary".into(),
            CanonicalParamValue::Unsigned(400),
        ),
        (
            "generated_folios_primary".into(),
            CanonicalParamValue::Unsigned(20),
        ),
        (
            "matched_vocab_window_n".into(),
            CanonicalParamValue::Unsigned(MATCHED_FIXED_VOCAB_WINDOW as u64),
        ),
        (
            "local_dose_levels_ppm".into(),
            CanonicalParamValue::List(vec![
                CanonicalParamValue::Unsigned(0),
                CanonicalParamValue::Unsigned(62_500),
                CanonicalParamValue::Unsigned(125_000),
                CanonicalParamValue::Unsigned(250_000),
                CanonicalParamValue::Unsigned(500_000),
                CanonicalParamValue::Unsigned(1_000_000),
            ]),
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
        experiment_id: "exp-m8d1-dose-response-v1".into(),
        title: "CASE-002 M8D.1 Bounded Mechanical Dose-Response Refinement".into(),
        research_question: "Do intermittent local single-ring advancement (6.25%-50% or carry-triggered) and graded line-boundary modulation (12.5%-50% or cyclic 3-slot sub-arc) resolve M8D's binary overshoots on Dev & Val without collapsing reachable states or vocabulary before M8E?".into(),
        hypothesis_ids: hypotheses.hypotheses.keys().cloned().collect(),
        hypothesis_registry_digest: hyp_dig,
        corpus_catalog_digest: cat_dig,
        source_ids: catalog.sources.keys().cloned().collect(),
        witness_ids: catalog.witnesses.keys().cloned().collect(),
        normalization_profile_ids: norm_digests.keys().cloned().collect(),
        normalization_profile_digests: norm_digests,
        measurement_definitions: vec![
            MeasurementDefinitionRef {
                measurement_id: "M8D1-DOSE-RESPONSE-ENDPOINTS".into(),
                measurement_kind: "adj_edit1_line_init_h2_matched_ttr_aggregate".into(),
                description: "Primary: adj_edit1_ppm, line_initial_tvd_ppm, H2, matched_ttr_ppm (N=min & N=1991). Secondary: full 10-metric M8C breakdown with unchanged equal-weight aggregate.".into(),
                parameters: BTreeMap::new(),
            },
        ],
        parameters: params,
        inclusion_criteria: vec![
            "Dev(42f) & Val(18f) used exclusively for Arms A/B/C evaluation and deterministic finalist selection; Q13(20f) strictly exploratory cross-section check post-freeze.".into(),
        ],
        exclusion_criteria: vec![
            "No tuning on Q13; stochastic variant M8D1-A-STOCH-125 segregated from deterministic selection; no access to any M8E corpus.".into(),
        ],
        planned_comparisons: vec![
            PlannedComparisonSpec {
                comparison_id: "CMP-M8D1-ARM-A-CURVE".into(),
                left_witness_id: "W-ZL3B".into(),
                right_witness_id: "W-ZL3B".into(),
                normalization_profile_id: "norm-eva-conservative-v1".into(),
                rationale: "Arm A monotonic vs nonlinear dose-response curve (0%..100% + carry trigger).".into(),
            },
            PlannedComparisonSpec {
                comparison_id: "CMP-M8D1-ARM-B-CURVE".into(),
                left_witness_id: "W-ZL3B".into(),
                right_witness_id: "W-ZL3B".into(),
                normalization_profile_id: "norm-eva-conservative-v1".into(),
                rationale: "Arm B graded boundary modulation curve (0%..100% + 3-slot cyclic sub-arc).".into(),
            },
        ],
        evaluation_criteria: vec![
            "Apply strict candidate budget <= 18, segregate stochastic model, enforce vocabulary/state-space preservation gate prior to Q13, and report negative results explicitly if no variant materially beats controls.".into(),
        ],
        implementation_version: "0.1.0".into(),
        lifecycle_state: ExperimentLifecycleState::Draft,
        lifecycle_history: vec![],
        revises: Some("exp-m8d-ablation-v1".into()),
        revision_reason: Some("Final bounded dose-response refinement before M8E independent holdout".into()),
        partition_id: Some(partition.partition_id.clone()),
        partition_manifest_digest: Some(part_dig),
        evaluation_mode: Some(EvaluationMode::Exploratory),
        random_seed: Some(0),
        digest_strategy: CANONICAL_NO_FLOAT_DIGEST_STRATEGY.into(),
        trust_limitation: "Local SHA-256 lock digest prevents post-registration tampering; Q13 remains observed exploratory data.".into(),
        lock_digest: None,
    };

    Ok(spec
        .register(
            "Register bounded M8D.1 18-candidate dose-response protocol before execution",
            Some("nullwake-m8d1".into()),
            Some("2026-12-16T20:45:00Z".into()),
        )?
        .lock(
            "Lock M8D.1 dose levels, state-space gate, and budget <= 18 before Dev/Val/Q13 run",
            Some("nullwake-m8d1".into()),
            Some("2026-12-16T20:45:00Z".into()),
        )?)
}

// ---------------------------------------------------------------------------
// 6. Report Structures, Pipeline Execution & Independent Verification
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoseCandidateResult {
    pub candidate_id: String,
    pub arm: DoseArm,
    pub nominal_local_rate_ppm: u64,
    pub observed_local_rate_ppm: u64,
    pub nominal_boundary_rate_ppm: u64,
    pub is_stochastic: bool,
    pub config_digest: String,
    pub schedule_mechanism_note: String,
    pub dev_comparison: ModelTargetComparison,
    pub dev_matched_vocab: MatchedVocabComparison,
    pub val_comparison: ModelTargetComparison,
    pub val_matched_vocab: MatchedVocabComparison,
    pub passes_gates: bool,
    pub selected_final_candidate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrozenFinalistOutcome {
    pub model_id: String,
    pub role_label: String,
    pub config_digest: String,
    pub is_stochastic: bool,
    pub q13_comparison: ModelTargetComparison,
    pub q13_matched_vocab: MatchedVocabComparison,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M8d1SensitivityRow {
    pub axis: String,
    pub variant_label: String,
    pub model_id: String,
    pub aggregate_distance_ppm: u64,
    pub adj_edit1_ppm: u64,
    pub line_init_tvd_ppm: u64,
    pub abs_h2_diff_micro_bits: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M8d1DoseResponseReport {
    pub schema_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    pub experiment_lock_digest: String,
    pub hypothesis_registry_digest: String,
    pub evaluation_mode: EvaluationMode,
    pub corpus_catalog_digest: String,
    pub partition_digest: String,
    pub latin_control_meta: LatinControlMetadata,
    pub preregistered_candidate_count: usize,
    pub deterministic_results: Vec<DoseCandidateResult>,
    pub stochastic_results: Vec<DoseCandidateResult>,
    pub state_space_records: Vec<DoseStateSpaceRecord>,
    pub complexity_records: Vec<DoseComplexityRecord>,
    pub selected_final_model_id: String,
    pub selected_final_config: DoseConfig,
    pub frozen_model_digests: BTreeMap<String, String>,
    pub stage_val_control_comparisons: Vec<ModelTargetComparison>,
    pub stage_q13_frozen_outcomes: Vec<FrozenFinalistOutcome>,
    pub stage_q13_control_comparisons: Vec<ModelTargetComparison>,
    pub sensitivity_results: Vec<M8d1SensitivityRow>,
    pub termination_assessment: Vec<String>,
    pub h3_deferred_spec: H3DeferredSpec,
    pub outcome_classification: OutcomeClassification,
    pub outcome_rationale: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_digest: Option<String>,
}

impl M8d1DoseResponseReport {
    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.report_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn verify_digest(&self) -> Result<String> {
        let embedded = self
            .report_digest
            .as_ref()
            .ok_or_else(|| VoynichError::Validation("M8D.1 report missing report_digest".into()))?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(VoynichError::IntegrityMismatch(format!(
                "M8D.1 report '{}' digest mismatch: embedded={embedded}, computed={computed}",
                self.experiment_id
            )));
        }
        Ok(computed)
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let report: Self = serde_json::from_slice(&bytes)?;
        if report.schema_version != DOSE_RESPONSE_REPORT_SCHEMA_VERSION {
            return Err(VoynichError::Validation(format!(
                "unsupported M8D.1 schema_version '{}'",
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
        std::fs::write(path, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
}

pub fn run_m8d1_dose_response_experiment(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    partition: &PartitionManifest,
    corpus_root: &Path,
    volatile_metadata: VolatileExecutionInfo,
) -> Result<(M8d1DoseResponseReport, ExperimentReproducibilityManifest)> {
    spec.validate()?;
    volatile_metadata.validate()?;
    if spec.lifecycle_state != ExperimentLifecycleState::PredictionsLocked {
        return Err(VoynichError::Validation(
            "M8D.1 spec must be PredictionsLocked".into(),
        ));
    }
    let lock_digest = spec.verify_lock_digest()?;
    let eval_mode = spec
        .evaluation_mode
        .ok_or_else(|| VoynichError::Validation("M8D.1 spec missing evaluation_mode".into()))?;
    if eval_mode == EvaluationMode::ConfirmatoryHeldOut {
        return Err(VoynichError::Validation(
            "M8D.1 evaluates M8B observed partitions; MUST NOT claim confirmatory_held_out".into(),
        ));
    }

    let catalog_digest = catalog.verify_embedded_digest()?;
    if catalog_digest != spec.corpus_catalog_digest {
        return Err(VoynichError::IntegrityMismatch(
            "catalog digest mismatch".into(),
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
            "partition lock mismatch".into(),
        ));
    }
    if !validate_corpus_on_disk(catalog, corpus_root)?.ok {
        return Err(VoynichError::Validation("corpus disk check failed".into()));
    }

    let latin_meta_path = corpus_root.join("controls/pliny_nh20_latin_control_meta.json");
    let (latin_meta, latin_text) =
        LatinControlMetadata::load_and_verify(&latin_meta_path, corpus_root)?;
    let pliny_raw_bytes = std::fs::read(corpus_root.join(&latin_meta.local_relative_path))?.len();

    // Access-isolated Dev/Val view prevents ANY HeldOut Q13 access before selection & freeze!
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

    let dev_res = compute_research_metrics(dev_doc, catalog, 0, 20, 0)?;
    let dev_base = compute_witness_baseline(dev_doc, &[2, 3])?;
    let val_res = compute_research_metrics(val_doc, catalog, 0, 20, 0)?;
    let val_base = compute_witness_baseline(val_doc, &[2, 3])?;

    let m8c_c4 = fit_h1_wheel_candidates_on_dev(dev_doc)
        .into_iter()
        .find(|c| c.candidate_id == "H1-C4-VOLVELLE-NUDGE15")
        .ok_or_else(|| VoynichError::Validation("missing M8C H1-C4 reference".into()))?;

    let suite = build_m8d1_dose_response_suite(dev_doc, &m8c_c4)?;
    if suite.len() > MAX_M8D1_CANDIDATE_BUDGET {
        return Err(VoynichError::Validation(format!(
            "candidate count {} exceeds preregistered M8D.1 budget {MAX_M8D1_CANDIDATE_BUDGET}",
            suite.len()
        )));
    }

    let n0 = N0IidSymbolModel::fit_on_dev(dev_doc)?;
    let n1 = N1TokenShuffleModel::fit_on_dev(dev_doc)?;
    let n2 = N2CharMarkovModel::fit_on_dev(dev_doc)?;
    let h2 = H2VerboseCipherModel::build_on_dev(
        dev_doc,
        &latin_meta.source_id,
        &latin_meta.content_sha256,
    )?;

    let dev_lbl = "Development (W-ZL3B@norm-eva-conservative-v1)";
    let val_lbl = "Validation (Q11+Q19, W-ZL3B@norm-eva-conservative-v1)";
    let seed0 = spec.random_seed.unwrap_or(0);

    let mut state_space_records = Vec::with_capacity(suite.len());
    let mut complexity_records = Vec::with_capacity(suite.len() + 4);
    let mut all_scored: Vec<(DoseConfig, DoseCandidateResult)> = Vec::with_capacity(suite.len());

    for cfg in suite {
        let dig = cfg.config_digest()?;
        let ss = analyze_dose_state_space(&cfg, seed0)?;
        let cx = compute_dose_complexity(&cfg, &dev_line_lengths);

        let mut g = DoseGenerator::new(cfg.clone(), seed0)?;
        let (slice, local_cnt) = g.generate_corpus(&dev_line_lengths, 400, 20)?;
        let tot_toks = slice
            .doc
            .folios
            .values()
            .flat_map(|ls| ls.iter())
            .map(|l| l.tokens.len() as u64)
            .sum::<u64>()
            .max(1);
        let obs_local_ppm = (local_cnt * 1_000_000 + (tot_toks / 2)) / tot_toks;

        let d_cmp = compare_model_against_target(
            &cfg.candidate_id,
            &dig,
            dev_lbl,
            &slice,
            &dev_res,
            &dev_base,
        )?;
        let d_mv =
            compute_matched_vocab_comparison(&cfg.candidate_id, dev_lbl, &slice.doc, dev_doc);
        let v_cmp = compare_model_against_target(
            &cfg.candidate_id,
            &dig,
            val_lbl,
            &slice,
            &val_res,
            &val_base,
        )?;
        let v_mv =
            compute_matched_vocab_comparison(&cfg.candidate_id, val_lbl, &slice.doc, val_doc);

        let passes = ss.passes_state_space_gate
            && v_mv.matched_model_ttr_ppm >= MIN_VAL_MATCHED_TTR_GATE_PPM;

        state_space_records.push(ss);
        complexity_records.push(cx);
        all_scored.push((
            cfg.clone(),
            DoseCandidateResult {
                candidate_id: cfg.candidate_id,
                arm: cfg.arm,
                nominal_local_rate_ppm: cfg.nominal_local_rate_ppm,
                observed_local_rate_ppm: obs_local_ppm,
                nominal_boundary_rate_ppm: cfg.nominal_boundary_rate_ppm,
                is_stochastic: cfg.is_stochastic,
                config_digest: dig,
                schedule_mechanism_note: cfg.schedule_mechanism_note,
                dev_comparison: d_cmp,
                dev_matched_vocab: d_mv,
                val_comparison: v_cmp,
                val_matched_vocab: v_mv,
                passes_gates: passes,
                selected_final_candidate: false,
            },
        ));
    }

    complexity_records.extend(baseline_dose_complexity(
        dev_doc,
        &n0,
        &n1,
        &n2,
        &h2,
        pliny_raw_bytes,
    ));

    // Preregistered Selection: strictly deterministic & passing both state-space and Val TTR gates,
    // ranked by lowest Validation `aggregate_distance_ppm`.
    let winner_idx = all_scored
        .iter()
        .enumerate()
        .filter(|(_, (_, res))| !res.is_stochastic && res.passes_gates)
        .min_by_key(|(_, (_, res))| res.val_comparison.aggregate_distance_ppm)
        .map(|(i, _)| i)
        .ok_or_else(|| {
            VoynichError::Validation(
                "no deterministic M8D.1 candidate passed state-space + TTR gates".into(),
            )
        })?;
    all_scored[winner_idx].1.selected_final_candidate = true;
    let selected_final_config = all_scored[winner_idx].0.clone();
    let selected_final_model_id = selected_final_config.candidate_id.clone();

    // Validation control comparisons
    let mut stage_val_control_comparisons = Vec::with_capacity(4);
    for (id, dig, slice) in [
        (
            &n0.model_id,
            n0.model_digest()?,
            n0.generate_corpus(400, 20, seed0)?,
        ),
        (
            &n1.model_id,
            n1.model_digest()?,
            n1.generate_corpus(400, 20, seed0)?,
        ),
        (
            &n2.model_id,
            n2.model_digest()?,
            n2.generate_corpus(400, 20, seed0)?,
        ),
        (
            &h2.model_id,
            h2.model_digest()?,
            h2.generate_corpus(&latin_text, 400, 20, seed0)?,
        ),
    ] {
        stage_val_control_comparisons.push(compare_model_against_target(
            id, &dig, val_lbl, &slice, &val_res, &val_base,
        )?);
    }

    // Freeze finalist + best deterministic per arm (deduped) + endpoint + stochastic comparator
    let mut finalist_ids: Vec<(String, String)> = Vec::new();
    let mut push_unique = |id: &str, role: &str| {
        if !finalist_ids.iter().any(|(x, _)| x == id) {
            finalist_ids.push((id.to_string(), role.to_string()));
        }
    };
    push_unique(
        &selected_final_model_id,
        "Selected M8D.1 Deterministic Finalist",
    );
    for (arm, role) in [
        (
            DoseArm::ArmALocal,
            "Best Arm A Deterministic (passing gates)",
        ),
        (
            DoseArm::ArmBBoundary,
            "Best Arm B Deterministic (passing gates)",
        ),
        (
            DoseArm::ArmCCombined,
            "Best Arm C Deterministic (passing gates)",
        ),
    ] {
        if let Some((_, best_arm)) = all_scored
            .iter()
            .filter(|(_, r)| !r.is_stochastic && r.arm == arm && r.passes_gates)
            .min_by_key(|(_, r)| r.val_comparison.aggregate_distance_ppm)
        {
            push_unique(&best_arm.candidate_id, role);
        }
    }
    push_unique("M8D1-A-000", "Endpoint 0% Control");
    push_unique("M8D1-A-STOCH-125", "Segregated Stochastic 12.5% Comparator");

    let mut frozen_model_digests = BTreeMap::new();
    let mut finalists_frozen: Vec<(DoseConfig, String)> = Vec::new();
    for (fid, role) in &finalist_ids {
        let (cfg, res) = all_scored
            .iter()
            .find(|(c, _)| &c.candidate_id == fid)
            .expect("finalist exists");
        frozen_model_digests.insert(cfg.candidate_id.clone(), res.config_digest.clone());
        finalists_frozen.push((cfg.clone(), role.clone()));
    }
    frozen_model_digests.insert(n0.model_id.clone(), n0.model_digest()?);
    frozen_model_digests.insert(n1.model_id.clone(), n1.model_digest()?);
    frozen_model_digests.insert(n2.model_id.clone(), n2.model_digest()?);
    frozen_model_digests.insert(h2.model_id.clone(), h2.model_digest()?);

    let mut deterministic_results = Vec::new();
    let mut stochastic_results = Vec::new();
    for (_, res) in all_scored {
        if res.is_stochastic {
            stochastic_results.push(res);
        } else {
            deterministic_results.push(res);
        }
    }

    // -----------------------------------------------------------------------
    // Post-Freeze Exploratory Held-Out Q13 Execution (zero post-freeze tuning)
    // -----------------------------------------------------------------------
    let full_zl = catalog.normalize_witness(corpus_root, "W-ZL3B", "norm-eva-conservative-v1")?;
    let q13_doc = subset_doc_for_role_partial_aware(&full_zl, partition, PartitionRole::HeldOut)?
        .ok_or_else(|| VoynichError::Validation("missing Q13 slice".into()))?
        .doc;
    let q13_res = compute_research_metrics(&q13_doc, catalog, 0, 20, 0)?;
    let q13_base = compute_witness_baseline(&q13_doc, &[2, 3])?;
    let q13_lbl = "HeldOut Q13 Biological (W-ZL3B@norm-eva-conservative-v1, Exploratory)";

    let mut stage_q13_frozen_outcomes = Vec::with_capacity(finalists_frozen.len());
    for (cfg, role) in &finalists_frozen {
        let mut g = DoseGenerator::new(cfg.clone(), seed0)?;
        let (slice, _) = g.generate_corpus(&dev_line_lengths, 400, 20)?;
        let dig = cfg.config_digest()?;
        let cmp = compare_model_against_target(
            &cfg.candidate_id,
            &dig,
            q13_lbl,
            &slice,
            &q13_res,
            &q13_base,
        )?;
        let mv = compute_matched_vocab_comparison(&cfg.candidate_id, q13_lbl, &slice.doc, &q13_doc);
        stage_q13_frozen_outcomes.push(FrozenFinalistOutcome {
            model_id: cfg.candidate_id.clone(),
            role_label: role.clone(),
            config_digest: dig,
            is_stochastic: cfg.is_stochastic,
            q13_comparison: cmp,
            q13_matched_vocab: mv,
        });
    }

    let mut stage_q13_control_comparisons = Vec::with_capacity(4);
    for (id, dig, slice) in [
        (
            &n0.model_id,
            n0.model_digest()?,
            n0.generate_corpus(400, 20, seed0)?,
        ),
        (
            &n1.model_id,
            n1.model_digest()?,
            n1.generate_corpus(400, 20, seed0)?,
        ),
        (
            &n2.model_id,
            n2.model_digest()?,
            n2.generate_corpus(400, 20, seed0)?,
        ),
        (
            &h2.model_id,
            h2.model_digest()?,
            h2.generate_corpus(&latin_text, 400, 20, seed0)?,
        ),
    ] {
        stage_q13_control_comparisons.push(compare_model_against_target(
            id, &dig, q13_lbl, &slice, &q13_res, &q13_base,
        )?);
    }

    // Sensitivity over Selected Finalist + Endpoint Control across W-IT2A, W-VT0E, split norm, seeds 1/2
    let full_it = catalog.normalize_witness(corpus_root, "W-IT2A", "norm-eva-conservative-v1")?;
    let it_q13 = subset_doc_for_role_partial_aware(&full_it, partition, PartitionRole::HeldOut)?
        .ok_or_else(|| VoynichError::Validation("missing W-IT2A Q13".into()))?
        .doc;
    let it_res = compute_research_metrics(&it_q13, catalog, 0, 20, 0)?;
    let it_base = compute_witness_baseline(&it_q13, &[2, 3])?;

    let full_vt = catalog.normalize_witness(corpus_root, "W-VT0E", "norm-eva-conservative-v1")?;
    let vt_q13 = subset_doc_for_role_partial_aware(&full_vt, partition, PartitionRole::HeldOut)?
        .ok_or_else(|| VoynichError::Validation("missing W-VT0E Q13".into()))?
        .doc;
    let vt_res = compute_research_metrics(&vt_q13, catalog, 0, 20, 0)?;
    let vt_base = compute_witness_baseline(&vt_q13, &[2, 3])?;

    let full_sp =
        catalog.normalize_witness(corpus_root, "W-ZL3B", "norm-eva-split-uncertain-space-v1")?;
    let sp_q13 = subset_doc_for_role_partial_aware(&full_sp, partition, PartitionRole::HeldOut)?
        .ok_or_else(|| VoynichError::Validation("missing split Q13".into()))?
        .doc;
    let sp_res = compute_research_metrics(&sp_q13, catalog, 0, 20, 0)?;
    let sp_base = compute_witness_baseline(&sp_q13, &[2, 3])?;

    let sens_cfgs: Vec<&DoseConfig> = vec![
        &selected_final_config,
        finalists_frozen
            .iter()
            .find(|(c, _)| c.candidate_id == "M8D1-A-000")
            .map(|(c, _)| c)
            .unwrap_or(&selected_final_config),
    ];

    let mut sensitivity_results = Vec::new();
    for (axis, vlabel, tres, tbase, lines_n, folios_n, s) in [
        (
            "witness",
            "W-IT2A (Independent Primary)",
            &it_res,
            &it_base,
            400usize,
            20usize,
            0u64,
        ),
        (
            "witness",
            "W-VT0E (Derivative Sensitivity Control ONLY)",
            &vt_res,
            &vt_base,
            400,
            20,
            0,
        ),
        (
            "normalization",
            "norm-eva-split-uncertain-space-v1",
            &sp_res,
            &sp_base,
            400,
            20,
            0,
        ),
        ("random_seed", "seed=1", &q13_res, &q13_base, 400, 20, 1),
        ("random_seed", "seed=2", &q13_res, &q13_base, 400, 20, 2),
        (
            "sample_size",
            "200_lines_10_folios",
            &q13_res,
            &q13_base,
            200,
            10,
            0,
        ),
    ] {
        for cfg in &sens_cfgs {
            let mut gen = DoseGenerator::new((*cfg).clone(), s)?;
            let (slice, _) = gen.generate_corpus(&dev_line_lengths, lines_n, folios_n)?;
            let cmp = compare_model_against_target(
                &cfg.candidate_id,
                &cfg.config_digest()?,
                vlabel,
                &slice,
                tres,
                tbase,
            )?;
            sensitivity_results.push(M8d1SensitivityRow {
                axis: axis.into(),
                variant_label: vlabel.into(),
                model_id: cfg.candidate_id.clone(),
                aggregate_distance_ppm: cmp.aggregate_distance_ppm,
                adj_edit1_ppm: cmp.model_snapshot.adjacent_edit_1_ppm,
                line_init_tvd_ppm: cmp.model_snapshot.line_initial_tvd_ppm,
                abs_h2_diff_micro_bits: cmp.abs_h2_diff_micro_bits,
            });
        }
    }

    let termination_assessment = vec![
        format!("Selected deterministic finalist on Dev/Val gate: '{selected_final_model_id}'."),
        "Evaluated strictly <= 18 candidates (17 deterministic + 1 segregated stochastic) without Q13 leakage or M8E corpus access.".into(),
        "Compare Validation and Q13 outcomes explicitly against N1, N2, H2, M8C, and M8D without relaxing metric definitions.".into(),
        "H3-HYBRID-REGIME-V1 remains deferred comparator; this is the final planned mechanical refinement before M8E independent holdout.".into(),
    ];

    let mut report = M8d1DoseResponseReport {
        schema_version: DOSE_RESPONSE_REPORT_SCHEMA_VERSION.into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        experiment_lock_digest: lock_digest.clone(),
        hypothesis_registry_digest: hyp_digest.clone(),
        evaluation_mode: eval_mode,
        corpus_catalog_digest: catalog_digest.clone(),
        partition_digest: part_summary.partition_digest.clone(),
        latin_control_meta: latin_meta.clone(),
        preregistered_candidate_count: deterministic_results.len() + stochastic_results.len(),
        deterministic_results,
        stochastic_results,
        state_space_records,
        complexity_records,
        selected_final_model_id: selected_final_model_id.clone(),
        selected_final_config,
        frozen_model_digests,
        stage_val_control_comparisons,
        stage_q13_frozen_outcomes,
        stage_q13_control_comparisons,
        sensitivity_results,
        termination_assessment: termination_assessment.clone(),
        h3_deferred_spec: H3DeferredSpec::default_m8c(),
        outcome_classification: OutcomeClassification::Inconclusive,
        outcome_rationale: format!(
            "Bounded 18-candidate M8D.1 dose-response evaluates intermittent local steps (0%..100% + carry notch), graded boundary resets, and 4 combined candidates strictly under locked Dev/Val gates; deterministic finalist '{selected_final_model_id}' is frozen alongside controls for M8E independent holdout while overall statistical controls still lead and H3 remains deferred (Inconclusive)."
        ),
        report_digest: None,
    };
    let rep_dig = report.compute_digest()?;
    report.report_digest = Some(rep_dig.clone());

    let mut input_source_digests = BTreeMap::new();
    for sid in &spec.source_ids {
        if let Some(sha) = &catalog.sources[sid].content_sha256 {
            input_source_digests.insert(sid.clone(), sha.clone());
        }
    }
    input_source_digests.insert(latin_meta.source_id.clone(), latin_meta.content_sha256);

    let mut output_artifact_digests = BTreeMap::new();
    output_artifact_digests.insert("m8d1_dose_response_report".into(), rep_dig);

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
        known_limitations: termination_assessment,
        volatile_metadata,
        deterministic_digest: None,
    }
    .with_deterministic_digest()?;

    Ok((report, manifest))
}

pub fn verify_m8d1_dose_response_bundle(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    partition: &PartitionManifest,
    corpus_root: &Path,
    stored_report: &M8d1DoseResponseReport,
    stored_manifest: &ExperimentReproducibilityManifest,
) -> Result<()> {
    let stored_r = stored_report.verify_digest()?;
    let stored_m = stored_manifest.verify_deterministic_digest()?;

    let volatile = VolatileExecutionInfo {
        executed_at_utc: "verification-rerun".into(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        host_label: None,
        git_commit: None,
        tool_command: Some("verify_m8d1_dose_response_bundle".into()),
    };

    let (fresh_report, fresh_manifest) = run_m8d1_dose_response_experiment(
        spec,
        catalog,
        hypotheses,
        partition,
        corpus_root,
        volatile,
    )?;

    let fresh_r = fresh_report.verify_digest()?;
    if stored_r != fresh_r || stored_report != &fresh_report {
        return Err(VoynichError::IntegrityMismatch(format!(
            "M8D.1 report mismatch on independent rerun: stored={stored_r}, recomputed={fresh_r}"
        )));
    }
    let fresh_m = fresh_manifest.verify_deterministic_digest()?;
    if stored_m != fresh_m
        || stored_manifest.input_source_digests != fresh_manifest.input_source_digests
        || stored_manifest.output_artifact_digests != fresh_manifest.output_artifact_digests
    {
        return Err(VoynichError::IntegrityMismatch(format!(
            "M8D.1 manifest mismatch on independent rerun: stored={stored_m}, recomputed={fresh_m}"
        )));
    }
    Ok(())
}
