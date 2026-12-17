//! M8D: Controlled 2×2 mechanical mechanism ablation, periodicity & state-space
//! analysis, matched-size vocabulary evaluation, canonical reconstructive
//! complexity accounting, and independent bundle verification.
//!
//! Additive over M8C (`generators.rs` and `comparative.rs` remain untouched so
//! locked M8C behavior stays bit-for-bit invariant).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nullwake_research::{
    hash_bytes, hash_json, CanonicalParamValue, CaseId, EvaluationMode, ExperimentLifecycleState,
    ExperimentReproducibilityManifest, HypothesisRegistry, LockedExperimentDefinition,
    MeasurementDefinitionRef, OutcomeClassification, PartitionManifest, PartitionRole,
    PlannedComparisonSpec, PredictionSpec, RegisteredHypothesis, VolatileExecutionInfo,
    CANONICAL_NO_FLOAT_DIGEST_STRATEGY, LOCKED_EXPERIMENT_SCHEMA_VERSION,
    REGISTERED_HYPOTHESIS_SCHEMA_VERSION, REPRODUCIBILITY_MANIFEST_SCHEMA_VERSION,
};
use serde::{Deserialize, Serialize};

use crate::baseline::{classify_token_uncertainty, compute_witness_baseline};
use crate::comparative::{
    compare_model_against_target, LatinControlMetadata, ModelTargetComparison,
};
use crate::corpus::{validate_corpus_on_disk, VoynichCorpusCatalog};
use crate::error::{Result, VoynichError};
use crate::eval_protocol::{subset_doc_for_role_partial_aware, DevelopmentValidationView};
use crate::generators::{
    build_generated_corpus_slice, dev_confirmed_tokens_and_line_lengths,
    fit_h1_wheel_candidates_on_dev, GeneratedCorpusSlice, H1WheelConfig, H1WheelGenerator,
    H2VerboseCipherModel, H3DeferredSpec, LineResetMode, MechanicalAssessment, N0IidSymbolModel,
    N1TokenShuffleModel, N2CharMarkovModel, SplitMix64,
};
use crate::held_out::validate_partition_against_corpus;
use crate::metrics::compute_research_metrics;
use crate::normalize::NormalizedWitnessDocument;

pub const ABLATION_REPORT_SCHEMA_VERSION: &str = "1.0.0";
pub const MATCHED_FIXED_VOCAB_WINDOW: usize = 1991;

// ---------------------------------------------------------------------------
// 1. Factorial Design, Advancement Rules, & Boundary Reset Rules
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactorialCell {
    /// Disabled single-ring advancement, Disabled line-boundary reset (M8C reference).
    M8d00,
    /// Enabled single-ring advancement, Disabled line-boundary reset.
    M8d10,
    /// Disabled single-ring advancement, Enabled line-boundary reset.
    M8d01,
    /// Enabled single-ring advancement, Enabled line-boundary reset.
    M8d11,
}

impl FactorialCell {
    pub fn code(self) -> &'static str {
        match self {
            Self::M8d00 => "M8D-00",
            Self::M8d10 => "M8D-10",
            Self::M8d01 => "M8D-01",
            Self::M8d11 => "M8D-11",
        }
    }

    pub fn single_ring_enabled(self) -> bool {
        matches!(self, Self::M8d10 | Self::M8d11)
    }

    pub fn boundary_reset_enabled(self) -> bool {
        matches!(self, Self::M8d01 | Self::M8d11)
    }
}

/// Registered rotational advancement rules (Factor A).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum AdvancementRule {
    /// Factor A disabled: all active rings step simultaneously (reproduces M8C).
    SimultaneousFixed {
        steps: [usize; 4],
        coupled_carry: bool,
    },
    /// Factor A variant 1: cycles strictly one ring per token across `ring_order`.
    SingleRingAlternating { ring_order: Vec<usize>, step: usize },
    /// Factor A variant 2: fixed bounded periodic ring schedule (`schedule.len() <= 8`).
    SingleRingFixedSchedule { schedule: Vec<usize>, step: usize },
    /// Factor A variant 3: single-ring primary step on suffix (ring 2) with wrap carry.
    SingleRingCarryOdometer,
    /// Factor A variant 4: alternates prefix/suffix affixes and shifts core every `core_period`.
    SingleRingPeriodicCore {
        affix_order: [usize; 2],
        core_period: usize,
    },
}

/// Registered line-boundary mechanical state transitions (Factor B).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum BoundaryResetRule {
    /// Factor B disabled: ring positions carry across line boundaries unchanged.
    None,
    /// Reset ring 0 (prefix) to slot 0 at line start.
    ResetPrefixToZero,
    /// Reset ring 0 (prefix) to fixed slot and shift core (ring 1) by `core_offset`.
    ResetPrefixWithCoreOffset {
        prefix_slot: usize,
        core_offset: usize,
    },
    /// Reset prefix and suffix rings to fixed slots at line start; core carries across lines.
    ResetPrefixAndSuffixToFixed {
        prefix_slot: usize,
        suffix_slot: usize,
    },
    /// Reset all 3 primary rings to fixed line-start slots (diagnoses deterministic periodicity).
    ResetAllToFixed { slots: [usize; 3] },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M8dWheelConfig {
    pub candidate_id: String,
    pub model_version: String,
    pub cell: FactorialCell,
    pub ring_prefix: Vec<String>,
    pub ring_core: Vec<String>,
    pub ring_suffix: Vec<String>,
    pub ring_mod: Vec<String>,
    pub advancement_rule: AdvancementRule,
    pub boundary_reset_rule: BoundaryResetRule,
    pub operator_nudge_prob_ppm: u64,
    pub mod_period: usize,
    pub fallback_tokens_per_line: usize,
}

fn is_valid_eva_slot(slot: &str) -> bool {
    slot.len() <= 4 && slot.chars().all(|c| c.is_ascii_lowercase() || c == '\'')
}

impl M8dWheelConfig {
    /// Construct an M8D configuration directly from an M8C `H1WheelConfig`,
    /// preserving identical rings and seed alignment.
    pub fn from_m8c(cfg: &H1WheelConfig, cell: FactorialCell, id: impl Into<String>) -> Self {
        let adv = AdvancementRule::SimultaneousFixed {
            steps: cfg.steps,
            coupled_carry: cfg.coupled_carry,
        };
        let bnd = match cfg.line_reset_mode {
            LineResetMode::None => BoundaryResetRule::None,
            LineResetMode::ResetPrefixRing => BoundaryResetRule::ResetPrefixToZero,
            LineResetMode::ShiftCoreOnLineStart => BoundaryResetRule::ResetPrefixWithCoreOffset {
                prefix_slot: 0,
                core_offset: 1,
            },
        };
        Self {
            candidate_id: id.into(),
            model_version: "1.0.0".into(),
            cell,
            ring_prefix: cfg.ring_prefix.clone(),
            ring_core: cfg.ring_core.clone(),
            ring_suffix: cfg.ring_suffix.clone(),
            ring_mod: cfg.ring_mod.clone(),
            advancement_rule: adv,
            boundary_reset_rule: bnd,
            operator_nudge_prob_ppm: cfg.operator_nudge_prob_ppm,
            mod_period: cfg.mod_period,
            fallback_tokens_per_line: cfg.fallback_tokens_per_line,
        }
    }

    /// Strict pre-registered complexity budget + factorial factor consistency enforcement.
    pub fn validate_budget(&self) -> Result<()> {
        if self.candidate_id.trim().is_empty() {
            return Err(VoynichError::Validation(
                "M8dWheelConfig candidate_id cannot be empty".into(),
            ));
        }
        if self.ring_core.is_empty() || self.ring_core.len() > 12 {
            return Err(VoynichError::Validation(format!(
                "M8D '{}' ring_core must have 1..=12 slots",
                self.candidate_id
            )));
        }
        if self.ring_prefix.len() > 12 || self.ring_suffix.len() > 12 || self.ring_mod.len() > 8 {
            return Err(VoynichError::Validation(format!(
                "M8D '{}' exceeds ring slot limit (prefix<=12, suffix<=12, mod<=8)",
                self.candidate_id
            )));
        }
        let non_empty_rings = [
            !self.ring_prefix.is_empty(),
            true,
            !self.ring_suffix.is_empty(),
        ]
        .into_iter()
        .filter(|x| *x)
        .count();
        if non_empty_rings < 2 {
            return Err(VoynichError::Validation(format!(
                "M8D '{}' requires at least 2 active rings",
                self.candidate_id
            )));
        }
        let total_slots = self.ring_prefix.len()
            + self.ring_core.len()
            + self.ring_suffix.len()
            + self.ring_mod.len();
        if total_slots > 44 {
            return Err(VoynichError::Validation(format!(
                "M8D '{}' total_slots={total_slots} exceeds budget max 44",
                self.candidate_id
            )));
        }
        for s in &self.ring_core {
            if s.is_empty() || !is_valid_eva_slot(s) {
                return Err(VoynichError::Validation(format!(
                    "M8D '{}' ring_core slot '{s}' must be 1..=4 valid EVA chars",
                    self.candidate_id
                )));
            }
        }
        for s in self
            .ring_prefix
            .iter()
            .chain(self.ring_suffix.iter())
            .chain(self.ring_mod.iter())
        {
            if !is_valid_eva_slot(s) {
                return Err(VoynichError::Validation(format!(
                    "M8D '{}' slot '{s}' violates <=4 valid EVA limit",
                    self.candidate_id
                )));
            }
        }
        if self.operator_nudge_prob_ppm > 500_000 {
            return Err(VoynichError::Validation(format!(
                "M8D '{}' operator_nudge_prob_ppm exceeds 500_000 cap",
                self.candidate_id
            )));
        }

        // Factor isolation validation: Factor A vs Factor B must match cell assignment
        let is_single = !matches!(
            self.advancement_rule,
            AdvancementRule::SimultaneousFixed { .. }
        );
        if is_single != self.cell.single_ring_enabled() {
            return Err(VoynichError::Validation(format!(
                "M8D '{}' violates Factor A isolation for cell {}",
                self.candidate_id,
                self.cell.code()
            )));
        }
        let has_reset = !matches!(self.boundary_reset_rule, BoundaryResetRule::None);
        if has_reset != self.cell.boundary_reset_enabled() {
            return Err(VoynichError::Validation(format!(
                "M8D '{}' violates Factor B isolation for cell {}",
                self.candidate_id,
                self.cell.code()
            )));
        }

        match &self.advancement_rule {
            AdvancementRule::SimultaneousFixed { steps, .. } => {
                if steps.iter().all(|&s| s == 0) {
                    return Err(VoynichError::Validation(
                        "SimultaneousFixed requires at least one non-zero step".into(),
                    ));
                }
            }
            AdvancementRule::SingleRingAlternating { ring_order, step } => {
                if ring_order.is_empty()
                    || ring_order.len() > 4
                    || *step == 0
                    || ring_order.iter().any(|&r| r > 2)
                {
                    return Err(VoynichError::Validation(
                        "Invalid SingleRingAlternating schedule".into(),
                    ));
                }
            }
            AdvancementRule::SingleRingFixedSchedule { schedule, step } => {
                if schedule.is_empty()
                    || schedule.len() > 8
                    || *step == 0
                    || schedule.iter().any(|&r| r > 2)
                {
                    return Err(VoynichError::Validation(
                        "SingleRingFixedSchedule must have 1..=8 valid ring indices (0..=2)".into(),
                    ));
                }
            }
            AdvancementRule::SingleRingCarryOdometer => {}
            AdvancementRule::SingleRingPeriodicCore {
                affix_order,
                core_period,
            } => {
                if *core_period < 2 || affix_order.iter().any(|&r| r > 2) {
                    return Err(VoynichError::Validation(
                        "SingleRingPeriodicCore requires core_period >= 2 and ring indices 0..=2"
                            .into(),
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn config_digest(&self) -> Result<String> {
        Ok(hash_json(self)?)
    }

    pub fn phase_period(&self) -> usize {
        match &self.advancement_rule {
            AdvancementRule::SimultaneousFixed { .. }
            | AdvancementRule::SingleRingCarryOdometer => 1,
            AdvancementRule::SingleRingAlternating { ring_order, .. } => ring_order.len().max(1),
            AdvancementRule::SingleRingFixedSchedule { schedule, .. } => schedule.len().max(1),
            AdvancementRule::SingleRingPeriodicCore { core_period, .. } => {
                2 * (*core_period).max(2)
            }
        }
    }

    pub fn theoretical_state_space(&self) -> u64 {
        (self.ring_prefix.len().max(1) as u64)
            .saturating_mul(self.ring_core.len().max(1) as u64)
            .saturating_mul(self.ring_suffix.len().max(1) as u64)
            .saturating_mul(self.ring_mod.len().max(1) as u64)
    }

    pub fn distinct_producible_tokens_theoretical(&self) -> usize {
        let mut set = BTreeSet::new();
        let l0 = self.ring_prefix.len().max(1);
        let l1 = self.ring_core.len().max(1);
        let l2 = self.ring_suffix.len().max(1);
        let l3 = if self.mod_period > 0 && !self.ring_mod.is_empty() {
            self.ring_mod.len() + 1
        } else {
            1
        };
        for i0 in 0..l0 {
            for i1 in 0..l1 {
                for i2 in 0..l2 {
                    for m in 0..l3 {
                        let mut tok = String::with_capacity(12);
                        if !self.ring_prefix.is_empty() {
                            tok.push_str(&self.ring_prefix[i0]);
                        }
                        tok.push_str(&self.ring_core[i1]);
                        if !self.ring_suffix.is_empty() {
                            tok.push_str(&self.ring_suffix[i2]);
                        }
                        if m > 0 {
                            tok.push_str(&self.ring_mod[m - 1]);
                        }
                        if !tok.is_empty() {
                            set.insert(tok);
                        }
                    }
                }
            }
        }
        set.len()
    }
}

#[derive(Debug, Clone)]
pub struct M8dWheelGenerator {
    pub config: M8dWheelConfig,
    indices: [usize; 4],
    rng: SplitMix64,
}

impl M8dWheelGenerator {
    pub fn new(config: M8dWheelConfig, seed: u64) -> Result<Self> {
        config.validate_budget()?;
        let mut rng = SplitMix64::new(seed);
        let lens = [
            config.ring_prefix.len().max(1),
            config.ring_core.len().max(1),
            config.ring_suffix.len().max(1),
            config.ring_mod.len().max(1),
        ];
        // Identical initial alignment draw order as M8C `H1WheelGenerator`.
        let indices = [
            rng.next_index(lens[0]),
            rng.next_index(lens[1]),
            rng.next_index(lens[2]),
            rng.next_index(lens[3]),
        ];
        Ok(Self {
            config,
            indices,
            rng,
        })
    }

    pub fn current_indices(&self) -> [usize; 4] {
        self.indices
    }

    pub fn set_indices_for_analysis(&mut self, indices: [usize; 4]) {
        self.indices = indices;
    }

    /// Emit one token and execute Factor A + Factor B state transitions cleanly.
    pub fn next_token(&mut self, pos_in_line: usize, step_counter: usize) -> String {
        let lens = [
            self.config.ring_prefix.len(),
            self.config.ring_core.len(),
            self.config.ring_suffix.len(),
            self.config.ring_mod.len(),
        ];

        // Factor B: boundary-dependent mechanical state modification at line start.
        if pos_in_line == 0 {
            match &self.config.boundary_reset_rule {
                BoundaryResetRule::None => {}
                BoundaryResetRule::ResetPrefixToZero => {
                    if lens[0] > 0 {
                        self.indices[0] = 0;
                    }
                }
                BoundaryResetRule::ResetPrefixWithCoreOffset {
                    prefix_slot,
                    core_offset,
                } => {
                    if lens[0] > 0 {
                        self.indices[0] = prefix_slot % lens[0];
                    }
                    self.indices[1] = (self.indices[1] + core_offset) % lens[1].max(1);
                }
                BoundaryResetRule::ResetPrefixAndSuffixToFixed {
                    prefix_slot,
                    suffix_slot,
                } => {
                    if lens[0] > 0 {
                        self.indices[0] = prefix_slot % lens[0];
                    }
                    if lens[2] > 0 {
                        self.indices[2] = suffix_slot % lens[2];
                    }
                }
                BoundaryResetRule::ResetAllToFixed { slots } => {
                    if lens[0] > 0 {
                        self.indices[0] = slots[0] % lens[0];
                    }
                    self.indices[1] = slots[1] % lens[1].max(1);
                    if lens[2] > 0 {
                        self.indices[2] = slots[2] % lens[2];
                    }
                }
            }
        }

        // Token assembly across aligned ring apertures.
        let mut tok = String::with_capacity(12);
        if lens[0] > 0 {
            tok.push_str(&self.config.ring_prefix[self.indices[0] % lens[0]]);
        }
        tok.push_str(&self.config.ring_core[self.indices[1] % lens[1].max(1)]);
        if lens[2] > 0 {
            tok.push_str(&self.config.ring_suffix[self.indices[2] % lens[2]]);
        }
        if self.config.mod_period > 0 && lens[3] > 0 && step_counter % self.config.mod_period == 0 {
            tok.push_str(&self.config.ring_mod[self.indices[3] % lens[3]]);
        }
        if tok.is_empty() {
            tok.push_str(&self.config.ring_core[0]);
        }

        // Explicit operator/stochastic nudge (preserving M8C PRNG consumption semantics).
        let nudge = if self.config.operator_nudge_prob_ppm > 0
            && self.rng.next_ppm() < self.config.operator_nudge_prob_ppm
        {
            1usize
        } else {
            0usize
        };

        // Factor A: rotational advancement rule.
        match &self.config.advancement_rule {
            AdvancementRule::SimultaneousFixed {
                steps,
                coupled_carry,
            } => {
                let mut carry = 0usize;
                for k in 0..4 {
                    if lens[k] == 0 {
                        continue;
                    }
                    let extra = if k == 1 { nudge } else { 0 };
                    let raw = self.indices[k] + steps[k] + carry + extra;
                    carry = if *coupled_carry { raw / lens[k] } else { 0 };
                    self.indices[k] = raw % lens[k];
                }
            }
            AdvancementRule::SingleRingAlternating { ring_order, step } => {
                let active = ring_order[step_counter % ring_order.len()];
                if lens[active] > 0 {
                    self.indices[active] = (self.indices[active] + step) % lens[active];
                }
                if nudge > 0 {
                    self.indices[1] = (self.indices[1] + nudge) % lens[1].max(1);
                }
            }
            AdvancementRule::SingleRingFixedSchedule { schedule, step } => {
                let active = schedule[step_counter % schedule.len()];
                if lens[active] > 0 {
                    self.indices[active] = (self.indices[active] + step) % lens[active];
                }
                if nudge > 0 {
                    self.indices[1] = (self.indices[1] + nudge) % lens[1].max(1);
                }
            }
            AdvancementRule::SingleRingCarryOdometer => {
                // Step suffix ring (index 2); wrap carries onto prefix (0), wrap onto core (1).
                if lens[2] > 0 {
                    let raw2 = self.indices[2] + 1;
                    self.indices[2] = raw2 % lens[2];
                    if raw2 >= lens[2] && lens[0] > 0 {
                        let raw0 = self.indices[0] + 1;
                        self.indices[0] = raw0 % lens[0];
                        if raw0 >= lens[0] {
                            self.indices[1] = (self.indices[1] + 1) % lens[1].max(1);
                        }
                    }
                } else if lens[0] > 0 {
                    let raw0 = self.indices[0] + 1;
                    self.indices[0] = raw0 % lens[0];
                    if raw0 >= lens[0] {
                        self.indices[1] = (self.indices[1] + 1) % lens[1].max(1);
                    }
                } else {
                    self.indices[1] = (self.indices[1] + 1) % lens[1].max(1);
                }
                if nudge > 0 {
                    self.indices[1] = (self.indices[1] + nudge) % lens[1].max(1);
                }
            }
            AdvancementRule::SingleRingPeriodicCore {
                affix_order,
                core_period,
            } => {
                let active = if step_counter % *core_period == *core_period - 1 {
                    1usize
                } else {
                    affix_order[step_counter % 2]
                };
                if lens[active] > 0 {
                    self.indices[active] = (self.indices[active] + 1) % lens[active];
                }
                if nudge > 0 {
                    self.indices[1] = (self.indices[1] + nudge) % lens[1].max(1);
                }
            }
        }

        tok
    }

    pub fn generate_token_lines(
        &mut self,
        dev_line_lengths: &[usize],
        total_lines: usize,
    ) -> Vec<Vec<String>> {
        let mut lines = Vec::with_capacity(total_lines);
        let mut step_counter = 0usize;
        for _ in 0..total_lines {
            let llen = if dev_line_lengths.is_empty() {
                self.config.fallback_tokens_per_line.max(1)
            } else {
                dev_line_lengths[self.rng.next_index(dev_line_lengths.len())]
            };
            let mut toks = Vec::with_capacity(llen);
            for pos in 0..llen {
                toks.push(self.next_token(pos, step_counter));
                step_counter += 1;
            }
            lines.push(toks);
        }
        lines
    }

    pub fn generate_corpus(
        &mut self,
        dev_line_lengths: &[usize],
        total_lines: usize,
        folios_count: usize,
    ) -> Result<GeneratedCorpusSlice> {
        let lines = self.generate_token_lines(dev_line_lengths, total_lines);
        build_generated_corpus_slice(&self.config.candidate_id, &lines, folios_count)
    }
}

// ---------------------------------------------------------------------------
// 2. State-Space & Periodicity Analysis (Corpus-Independent Dynamics)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateSpacePeriodicityRecord {
    pub model_id: String,
    pub cell: FactorialCell,
    pub theoretical_state_space: u64,
    pub deterministic_reachable_states: usize,
    pub deterministic_transient_length: usize,
    pub deterministic_cycle_length: usize,
    pub short_cycle_detected: bool,
    pub distinct_producible_tokens_theoretical: usize,
    pub distinct_tokens_at_2500: usize,
    pub distinct_tokens_at_10000: usize,
    pub state_recurrence_rate_ppm: u64,
    pub token_recurrence_rate_ppm: u64,
    pub mean_transition_out_degree_milli: u64,
    pub initial_state_sensitivity_jaccard_ppm: u64,
    pub transition_dynamics_note: String,
}

/// Inspect deterministic cycle structure and long-run stochastic behavior cleanly
/// without fitting on or inspecting any manuscript partition.
pub fn analyze_state_space_and_periodicity(
    config: &M8dWheelConfig,
    seed: u64,
) -> Result<StateSpacePeriodicityRecord> {
    config.validate_budget()?;

    // 1. Pure deterministic transition graph trace (nudge = 0, fixed line length)
    let mut det_cfg = config.clone();
    det_cfg.operator_nudge_prob_ppm = 0;
    let mut det_gen = M8dWheelGenerator::new(det_cfg.clone(), seed)?;
    let line_len = det_cfg.fallback_tokens_per_line.max(1);
    let phase_mod = det_cfg.phase_period().max(1);

    let mut seen_states: BTreeMap<([usize; 4], usize, usize), usize> = BTreeMap::new();
    let mut reachable_ring_coords: BTreeSet<[usize; 4]> = BTreeSet::new();
    let mut transient_len = 0usize;
    let mut cycle_len = 0usize;

    for step in 0..100_000usize {
        let pos = step % line_len;
        let phase = step % phase_mod;
        let key = (det_gen.current_indices(), pos, phase);
        if let Some(&first_step) = seen_states.get(&key) {
            transient_len = first_step;
            cycle_len = step - first_step;
            break;
        }
        seen_states.insert(key, step);
        reachable_ring_coords.insert(det_gen.current_indices());
        let _ = det_gen.next_token(pos, step);
    }

    // 2. Configured empirical walk over 2,500 and 10,000 tokens
    let mut run_gen = M8dWheelGenerator::new(config.clone(), seed)?;
    let mut visited_rings_2500: BTreeSet<[usize; 4]> = BTreeSet::new();
    let mut seen_toks_2500: BTreeSet<String> = BTreeSet::new();
    let mut state_recurrences_2500 = 0u64;
    let mut token_recurrences_2500 = 0u64;

    let mut seen_toks_10000: BTreeSet<String> = BTreeSet::new();
    for step in 0..10_000usize {
        let pos = step % line_len;
        let cur_idx = run_gen.current_indices();
        let tok = run_gen.next_token(pos, step);
        seen_toks_10000.insert(tok.clone());
        if step < 2500 {
            if !visited_rings_2500.insert(cur_idx) {
                state_recurrences_2500 += 1;
            }
            if !seen_toks_2500.insert(tok) {
                token_recurrences_2500 += 1;
            }
        }
    }

    // 3. Sensitivity to initial ring alignment across seeds 0..5 (2,500 tokens each)
    let mut sets: Vec<BTreeSet<String>> = Vec::with_capacity(5);
    for s in 0..5u64 {
        let mut g = M8dWheelGenerator::new(config.clone(), s)?;
        let mut s_set = BTreeSet::new();
        for step in 0..2500usize {
            s_set.insert(g.next_token(step % line_len, step));
        }
        sets.push(s_set);
    }
    let mut j_sum = 0u64;
    let mut j_cnt = 0u64;
    for i in 0..sets.len() {
        for j in (i + 1)..sets.len() {
            let inter = sets[i].intersection(&sets[j]).count() as u64;
            let union = sets[i].union(&sets[j]).count() as u64;
            let jac = if union == 0 {
                1_000_000
            } else {
                (inter * 1_000_000 + union / 2) / union
            };
            j_sum += jac;
            j_cnt += 1;
        }
    }

    let out_deg = if config.operator_nudge_prob_ppm > 0 {
        2_000
    } else {
        1_000
    };
    let dynamics_note = if config.operator_nudge_prob_ppm == 0 {
        "Purely deterministic ring state machine; stochastic perturbations disabled (only initial seed sets starting state)."
    } else {
        "Deterministic mechanical transitions augmented with PRNG/human core-nudge perturbation (non-zero stochastic out-degree)."
    };

    Ok(StateSpacePeriodicityRecord {
        model_id: config.candidate_id.clone(),
        cell: config.cell,
        theoretical_state_space: config.theoretical_state_space(),
        deterministic_reachable_states: reachable_ring_coords.len(),
        deterministic_transient_length: transient_len,
        deterministic_cycle_length: cycle_len,
        short_cycle_detected: cycle_len > 0 && cycle_len < 200,
        distinct_producible_tokens_theoretical: config.distinct_producible_tokens_theoretical(),
        distinct_tokens_at_2500: seen_toks_2500.len(),
        distinct_tokens_at_10000: seen_toks_10000.len(),
        state_recurrence_rate_ppm: (state_recurrences_2500 * 1_000_000) / 2500,
        token_recurrence_rate_ppm: (token_recurrences_2500 * 1_000_000) / 2500,
        mean_transition_out_degree_milli: out_deg,
        initial_state_sensitivity_jaccard_ppm: if j_cnt == 0 { 1_000_000 } else { j_sum / j_cnt },
        transition_dynamics_note: dynamics_note.into(),
    })
}

// ---------------------------------------------------------------------------
// 3. Matched-Size Vocabulary & Fair Canonical Complexity Accounting
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchedVocabComparison {
    pub model_id: String,
    pub target_label: String,
    pub raw_model_tokens: usize,
    pub raw_target_tokens: usize,
    pub raw_model_ttr_ppm: u64,
    pub raw_target_ttr_ppm: u64,
    pub matched_window_n: usize,
    pub matched_model_ttr_ppm: u64,
    pub matched_target_ttr_ppm: u64,
    pub matched_ttr_diff_ppm: u64,
    pub matched_model_hapax_ppm: u64,
    pub matched_target_hapax_ppm: u64,
    pub matched_hapax_diff_ppm: u64,
    pub fixed_1991_model_ttr_ppm: Option<u64>,
    pub fixed_1991_target_ttr_ppm: Option<u64>,
}

fn confirmed_token_stream(doc: &NormalizedWitnessDocument) -> Vec<String> {
    let mut out = Vec::new();
    for lines in doc.folios.values() {
        for l in lines {
            for t in &l.tokens {
                if !t.is_empty() && classify_token_uncertainty(t) == (false, false, false) {
                    out.push(t.clone());
                }
            }
        }
    }
    out
}

fn prefix_ttr_hapax(tokens: &[String], n: usize) -> (u64, u64) {
    if n == 0 || tokens.len() < n {
        return (0, 0);
    }
    let mut freq: BTreeMap<&str, u64> = BTreeMap::new();
    for t in &tokens[..n] {
        *freq.entry(t.as_str()).or_insert(0) += 1;
    }
    let unique = freq.len() as u64;
    let hapax = freq.values().filter(|&&c| c == 1).count() as u64;
    let ttr = (unique * 1_000_000 + (n as u64 / 2)) / n as u64;
    let hap_rate = (hapax * 1_000_000 + (n as u64 / 2)) / n as u64;
    (ttr, hap_rate)
}

pub fn compute_matched_vocab_comparison(
    model_id: &str,
    target_label: &str,
    model_doc: &NormalizedWitnessDocument,
    target_doc: &NormalizedWitnessDocument,
) -> MatchedVocabComparison {
    let mt = confirmed_token_stream(model_doc);
    let tt = confirmed_token_stream(target_doc);
    let (raw_m_ttr, _) = prefix_ttr_hapax(&mt, mt.len());
    let (raw_t_ttr, _) = prefix_ttr_hapax(&tt, tt.len());
    let n = mt.len().min(tt.len());
    let (m_ttr, m_hap) = prefix_ttr_hapax(&mt, n);
    let (t_ttr, t_hap) = prefix_ttr_hapax(&tt, n);
    let fixed_1991_model = if mt.len() >= MATCHED_FIXED_VOCAB_WINDOW {
        Some(prefix_ttr_hapax(&mt, MATCHED_FIXED_VOCAB_WINDOW).0)
    } else {
        None
    };
    let fixed_1991_target = if tt.len() >= MATCHED_FIXED_VOCAB_WINDOW {
        Some(prefix_ttr_hapax(&tt, MATCHED_FIXED_VOCAB_WINDOW).0)
    } else {
        None
    };

    MatchedVocabComparison {
        model_id: model_id.into(),
        target_label: target_label.into(),
        raw_model_tokens: mt.len(),
        raw_target_tokens: tt.len(),
        raw_model_ttr_ppm: raw_m_ttr,
        raw_target_ttr_ppm: raw_t_ttr,
        matched_window_n: n,
        matched_model_ttr_ppm: m_ttr,
        matched_target_ttr_ppm: t_ttr,
        matched_ttr_diff_ppm: m_ttr.abs_diff(t_ttr),
        matched_model_hapax_ppm: m_hap,
        matched_target_hapax_ppm: t_hap,
        matched_hapax_diff_ppm: m_hap.abs_diff(t_hap),
        fixed_1991_model_ttr_ppm: fixed_1991_model,
        fixed_1991_target_ttr_ppm: fixed_1991_target,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalComplexityRecord {
    pub model_id: String,
    pub hypothesis_family: String,
    pub rings: usize,
    pub symbol_slots: usize,
    pub adjustable_parameters: usize,
    pub state_space_size: u64,
    pub legacy_m8c_serialized_bytes: usize,
    pub canonical_core_mechanism_bytes: usize,
    pub canonical_line_length_histogram_bytes: usize,
    pub lookup_table_bytes: usize,
    pub total_reconstructive_bytes: usize,
    pub total_reconstructive_bits: u64,
    pub operator_choices_per_token: String,
    pub estimated_ops_per_token: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mechanical_assessment: Option<MechanicalAssessment>,
    pub complexity_accounting_note: String,
}

fn canonical_line_length_hist_bytes(line_lengths: &[usize]) -> usize {
    let mut hist: BTreeMap<usize, u32> = BTreeMap::new();
    for &l in line_lengths {
        *hist.entry(l).or_insert(0) += 1;
    }
    // 2-byte bin count + (1-byte length + 4-byte weight) per distinct line length
    2 + hist.len() * 5
}

pub fn m8d_canonical_complexity(
    cfg: &M8dWheelConfig,
    dev_line_lengths: &[usize],
) -> CanonicalComplexityRecord {
    let total_slots =
        cfg.ring_prefix.len() + cfg.ring_core.len() + cfg.ring_suffix.len() + cfg.ring_mod.len();
    let rings = [
        !cfg.ring_prefix.is_empty(),
        !cfg.ring_core.is_empty(),
        !cfg.ring_suffix.is_empty(),
        !cfg.ring_mod.is_empty(),
    ]
    .into_iter()
    .filter(|x| *x)
    .count();

    let slot_bytes: usize = cfg
        .ring_prefix
        .iter()
        .chain(cfg.ring_core.iter())
        .chain(cfg.ring_suffix.iter())
        .chain(cfg.ring_mod.iter())
        .map(|s| 1 + s.len())
        .sum();
    let rule_bytes = match &cfg.advancement_rule {
        AdvancementRule::SimultaneousFixed { .. } => 6,
        AdvancementRule::SingleRingAlternating { ring_order, .. } => 2 + ring_order.len(),
        AdvancementRule::SingleRingFixedSchedule { schedule, .. } => 2 + schedule.len(),
        AdvancementRule::SingleRingCarryOdometer => 2,
        AdvancementRule::SingleRingPeriodicCore { .. } => 4,
    };
    let bnd_bytes = match &cfg.boundary_reset_rule {
        BoundaryResetRule::None => 1,
        BoundaryResetRule::ResetPrefixToZero => 1,
        BoundaryResetRule::ResetPrefixWithCoreOffset { .. } => 3,
        BoundaryResetRule::ResetPrefixAndSuffixToFixed { .. } => 3,
        BoundaryResetRule::ResetAllToFixed { .. } => 4,
    };
    let core_bytes = 4 + slot_bytes + rule_bytes + bnd_bytes + 8; // headers + slots + rules + nudge/mod
    let hist_bytes = canonical_line_length_hist_bytes(dev_line_lengths);
    let total_bytes = core_bytes + hist_bytes;
    let legacy_json_bytes = serde_json::to_vec(cfg).map(|v| v.len()).unwrap_or(0);

    let adj_params =
        total_slots + 3 + rule_bytes + bnd_bytes + usize::from(cfg.operator_nudge_prob_ppm > 0);
    let ops_per_token = match (&cfg.advancement_rule, &cfg.boundary_reset_rule) {
        (
            AdvancementRule::SimultaneousFixed {
                coupled_carry: true,
                ..
            },
            _,
        ) => 5,
        (
            AdvancementRule::SimultaneousFixed {
                coupled_carry: false,
                ..
            },
            BoundaryResetRule::None,
        ) => 3,
        (AdvancementRule::SimultaneousFixed { .. }, _) => 4,
        (_, BoundaryResetRule::None) => 2,
        _ => 3,
    };

    CanonicalComplexityRecord {
        model_id: cfg.candidate_id.clone(),
        hypothesis_family: format!("H1 Mechanical ({})", cfg.cell.code()),
        rings,
        symbol_slots: total_slots,
        adjustable_parameters: adj_params,
        state_space_size: cfg.theoretical_state_space(),
        legacy_m8c_serialized_bytes: legacy_json_bytes,
        canonical_core_mechanism_bytes: core_bytes,
        canonical_line_length_histogram_bytes: hist_bytes,
        lookup_table_bytes: 0,
        total_reconstructive_bytes: total_bytes,
        total_reconstructive_bits: (total_bytes as u64) * 8,
        operator_choices_per_token: if cfg.operator_nudge_prob_ppm == 0 {
            "0 stochastic choices/token (purely deterministic state steps)".into()
        } else {
            format!(
                "1 stochastic/operator core-nudge coin flip/token (p={} ppm)",
                cfg.operator_nudge_prob_ppm
            )
        },
        estimated_ops_per_token: ops_per_token,
        mechanical_assessment: Some(MechanicalAssessment {
            rotating_elements: rings,
            symbol_positions_total: total_slots,
            advancement_mechanism: format!("{:?} | boundary={:?}", cfg.advancement_rule, cfg.boundary_reset_rule),
            construction_assumptions: vec![
                format!("{rings} concentric parchment/brass disks <=12 sectors each on central pin."),
            ],
            required_operator_memory: if cfg.cell.boundary_reset_enabled() {
                "Desk index mark + line-start return notch on reset ring(s).".into()
            } else {
                "Zero multi-folio memory; current wheel alignment only.".into()
            },
            operational_practicality: if matches!(cfg.advancement_rule, AdvancementRule::SimultaneousFixed { coupled_carry: true, .. }) {
                "Requires mechanical carry cam/odometer or manual carry tracking.".into()
            } else {
                "Direct sequential single-disk/thumb-notch rotation (~1.5–3s/token).".into()
            },
            unsupported_historical_assumptions: vec![
                "Medieval volvelles existed pre-1438 for astronomy and Llullian combinatorics, not pseudo-text codex generation.".into(),
                "PRNG nudges model non-deterministic scribe skips only statistically, not historically documented hardware.".into(),
            ],
        }),
        complexity_accounting_note: "Length-prefixed binary core parameters + shared Dev line-length histogram; NOT a formal MDL score (residual data cost omitted).".into(),
    }
}

pub fn baseline_canonical_complexity(
    dev_doc: &NormalizedWitnessDocument,
    n0: &N0IidSymbolModel,
    n1: &N1TokenShuffleModel,
    n2: &N2CharMarkovModel,
    h2: &H2VerboseCipherModel,
) -> Vec<CanonicalComplexityRecord> {
    let (dev_tokens, line_lengths) = dev_confirmed_tokens_and_line_lengths(dev_doc);
    let hist_bytes = canonical_line_length_hist_bytes(&line_lengths);

    // N0: symbol weights + compact token-length histogram
    let mut tok_len_hist: BTreeMap<usize, u32> = BTreeMap::new();
    for &tl in &n0.token_lengths {
        *tok_len_hist.entry(tl).or_insert(0) += 1;
    }
    let n0_sym_bytes: usize = 2 + n0
        .symbol_weights
        .iter()
        .map(|(s, _)| 1 + s.len() + 4)
        .sum::<usize>();
    let n0_toklen_bytes = 2 + tok_len_hist.len() * 5;
    let n0_core = n0_sym_bytes + n0_toklen_bytes;
    let n0_prof = n0.complexity_profile();

    // N1: weighted unique Dev token vocabulary (type + count)
    let mut dev_vocab: BTreeMap<&str, u32> = BTreeMap::new();
    for t in &dev_tokens {
        *dev_vocab.entry(t.as_str()).or_insert(0) += 1;
    }
    let n1_lookup: usize = 4 + dev_vocab
        .iter()
        .map(|(t, _)| 1 + t.len() + 4)
        .sum::<usize>();
    let n1_prof = n1.complexity_profile();

    // N2: order-2 Markov transitions
    let mut n2_lookup = 4usize;
    let mut n2_edges = 0usize;
    for (ctx, opts) in &n2.transitions {
        n2_lookup += 1 + ctx.len() + 2;
        n2_edges += opts.len();
        n2_lookup += opts.iter().map(|(s, _)| 1 + s.len() + 4).sum::<usize>();
    }
    let n2_prof = n2.complexity_profile();

    // H2: Latin encode_table (decode_table is purely derived bijection!) + source pointer
    let h2_lookup: usize = 4 + h2
        .encode_table
        .iter()
        .map(|(k, v)| 1 + k.len() + 2 + v.iter().map(|t| 1 + t.len()).sum::<usize>())
        .sum::<usize>();
    let h2_prof = h2.complexity_profile();

    vec![
        CanonicalComplexityRecord {
            model_id: n0.model_id.clone(),
            hypothesis_family: n0_prof.hypothesis_family,
            rings: 0,
            symbol_slots: 0,
            adjustable_parameters: n0_prof.adjustable_parameter_count,
            state_space_size: 1,
            legacy_m8c_serialized_bytes: n0_prof.model_representation_bytes,
            canonical_core_mechanism_bytes: n0_core,
            canonical_line_length_histogram_bytes: hist_bytes,
            lookup_table_bytes: n0_sym_bytes,
            total_reconstructive_bytes: n0_core + hist_bytes,
            total_reconstructive_bits: ((n0_core + hist_bytes) as u64) * 8,
            operator_choices_per_token: "Weighted i.i.d. symbol draws (no ring mechanism)".into(),
            estimated_ops_per_token: n0_prof.estimated_ops_per_token,
            mechanical_assessment: None,
            complexity_accounting_note: "Legacy JSON serialized raw 3,541-element length arrays (8,630 B); canonical encoding compresses to exact symbol+length histograms.".into(),
        },
        CanonicalComplexityRecord {
            model_id: n1.model_id.clone(),
            hypothesis_family: n1_prof.hypothesis_family,
            rings: 0,
            symbol_slots: 0,
            adjustable_parameters: n1_prof.adjustable_parameter_count,
            state_space_size: 1,
            legacy_m8c_serialized_bytes: n1_prof.model_representation_bytes,
            canonical_core_mechanism_bytes: n1_lookup,
            canonical_line_length_histogram_bytes: hist_bytes,
            lookup_table_bytes: n1_lookup,
            total_reconstructive_bytes: n1_lookup + hist_bytes,
            total_reconstructive_bits: ((n1_lookup + hist_bytes) as u64) * 8,
            operator_choices_per_token: format!("1 random draw over {} Dev token types", dev_vocab.len()),
            estimated_ops_per_token: 1,
            mechanical_assessment: None,
            complexity_accounting_note: "Canonical weighted vocabulary table `(token, count)` + shared line-length histogram.".into(),
        },
        CanonicalComplexityRecord {
            model_id: n2.model_id.clone(),
            hypothesis_family: n2_prof.hypothesis_family,
            rings: 0,
            symbol_slots: 0,
            adjustable_parameters: n2_edges,
            state_space_size: n2.transitions.len() as u64,
            legacy_m8c_serialized_bytes: n2_prof.model_representation_bytes,
            canonical_core_mechanism_bytes: n2_lookup,
            canonical_line_length_histogram_bytes: hist_bytes,
            lookup_table_bytes: n2_lookup,
            total_reconstructive_bytes: n2_lookup + hist_bytes,
            total_reconstructive_bits: ((n2_lookup + hist_bytes) as u64) * 8,
            operator_choices_per_token: "Sequential probabilistic character draws per context".into(),
            estimated_ops_per_token: 6,
            mechanical_assessment: None,
            complexity_accounting_note: "Compact canonical trigram transition table `(ctx, next, count)` + line-length histogram.".into(),
        },
        CanonicalComplexityRecord {
            model_id: h2.model_id.clone(),
            hypothesis_family: h2_prof.hypothesis_family,
            rings: 0,
            symbol_slots: 0,
            adjustable_parameters: h2_prof.adjustable_parameter_count,
            state_space_size: 1,
            legacy_m8c_serialized_bytes: h2_prof.model_representation_bytes,
            canonical_core_mechanism_bytes: h2_lookup,
            canonical_line_length_histogram_bytes: hist_bytes,
            lookup_table_bytes: h2_lookup,
            total_reconstructive_bytes: h2_lookup + hist_bytes,
            total_reconstructive_bits: ((h2_lookup + hist_bytes) as u64) * 8,
            operator_choices_per_token: "Deterministic greedy Latin segmentation + 1 uniform homophone draw; requires external Pliny plaintext".into(),
            estimated_ops_per_token: 2,
            mechanical_assessment: None,
            complexity_accounting_note: "Deduplicated canonical `encode_table` (`decode_table` is uniquely implied) + line-length histogram; omits Pliny plaintext source cost.".into(),
        },
    ]
}

// ---------------------------------------------------------------------------
// 4. Registered M8D Hypotheses & Locked Factorial Experiment Helpers
// ---------------------------------------------------------------------------

pub fn default_m8d_hypothesis_registry() -> Result<HypothesisRegistry> {
    let cid = CaseId::new("CASE-002-VOYNICH")?;
    let mut reg = HypothesisRegistry::new(
        cid.clone(),
        "CASE-002-HYP-M8D-V2",
        "CASE-002 Voynich Competing Hypotheses & M8D Ablation Extensions",
        "Extends M7C baseline hypothesis families with testable M8D mechanical state-transition hypotheses without assigning prior probabilities.",
        "Local SHA-256 registry digests guarantee snapshot immutability after registration.",
    );

    let ts = "2026-12-16T20:15:00Z";
    let entries = vec![
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H1-MECHANICAL-GENERATION".into(),
            case_id: cid.clone(),
            title: "H1: Mechanical or algorithmic generation".into(),
            description: "Systematic mechanical or rule-based text generation without meaningful underlying natural-language content.".into(),
            mechanism_family: "mechanical_or_algorithmic_generation".into(),
            assumptions: vec![
                "Structured pseudo-linguistic regularities can emerge from compact rotating-element machines.".into(),
            ],
            measurable_predictions: vec![PredictionSpec::Specified {
                prediction_id: "P-H1-M8D-GENERAL".into(),
                target_measurement: "10-metric M8C/M8D evaluation suite".into(),
                expectation: "Bounded mechanical wheel configurations trade off complexity against entropy and token-level mimicry without dictionaries.".into(),
                conditions: vec!["<=44 slots, <=4 rings, Development-only fit".into()],
            }],
            potential_falsifiers: vec![
                "Failure of all bounded mechanical variants to match held-out local edit and line-position signatures jointly.".into(),
            ],
            required_evidence: vec!["Disjoint Dev/Val/HeldOut corpus evaluations".into()],
            known_limitations: vec!["Statistical similarity never establishes historical causation.".into()],
            registration_version: "2.0.0".into(),
            registered_at_utc: ts.into(),
            revises: Some("CASE-002-HYP-M7C-V1".into()),
            revision_reason: Some("Included baseline family alongside M8D mechanism hypotheses".into()),
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H1-M8D-A-LOCAL-ROTATIONAL-ADVANCEMENT".into(),
            case_id: cid.clone(),
            title: "H1-M8D-A: Local Rotational Advancement".into(),
            description: "Advancing a single rotating element per token step keeps prefix/core/suffix contexts locally sticky and shifts adjacent near-duplicate tokens, repetition distances, and conditional entropy.".into(),
            mechanism_family: "mechanical_local_rotational_advancement".into(),
            assumptions: vec![
                "Single-ring advancement alters one surface slot at a time, preserving shared affixes across adjacent tokens.".into(),
                "Actual edit-distance-1 rate depends empirically on slot lengths and must be measured rather than assumed.".into(),
            ],
            measurable_predictions: vec![
                PredictionSpec::Specified {
                    prediction_id: "P-M8D-A1-ADJ-EDIT1".into(),
                    target_measurement: "adjacent_edit_1_ppm".into(),
                    expectation: "Single-ring stepping alters adjacent edit-1 near-duplicate rate relative to simultaneous multi-ring stepping (M8D-10 vs M8D-00), contingent on single-character slot substitutions vs multi-character morpheme swaps.".into(),
                    conditions: vec!["Fixed M8C ring slots (Stage C) and Dev-refitted single-ring variants (Stage D)".into()],
                },
                PredictionSpec::Specified {
                    prediction_id: "P-M8D-A2-ENTROPY-REPETITION".into(),
                    target_measurement: "h2_micro_bits and repetition_distance_tvd_ppm".into(),
                    expectation: "Single-ring stepping alters token repetition spacing and conditional character entropy relative to M8D-00.".into(),
                    conditions: vec!["Matched 400-line / 20-folio sample across Dev, Val, and Q13".into()],
                },
            ],
            potential_falsifiers: vec![
                "Observed zero or negative improvement on adjacent_edit_1_ppm and repetition_distance_tvd_ppm under fixed-parameter and budget-matched refitted M8D-10 compared to M8D-00.".into(),
                "Severe secondary degradation on symbol frequencies or n-gram distributions that outweighs primary gains.".into(),
            ],
            required_evidence: vec![
                "Fixed-parameter main effect A across Dev and Val plus periodicity audit.".into(),
            ],
            known_limitations: vec![
                "Multi-character slots (2-3 chars) swapped atomically produce Levenshtein distance 2-3 rather than edit distance 1 even when advancing a single ring.".into(),
            ],
            registration_version: "1.0.0".into(),
            registered_at_utc: ts.into(),
            revises: None,
            revision_reason: None,
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H1-M8D-B-BOUNDARY-DEPENDENT-STATE".into(),
            case_id: cid.clone(),
            title: "H1-M8D-B: Boundary-Dependent Mechanical State".into(),
            description: "Resetting or repositioning one or more rotating elements at line start introduces line-initial symbol and position differentiation without storing line-specific word tables.".into(),
            mechanism_family: "mechanical_line_boundary_reset".into(),
            assumptions: vec![
                "Scribe returns an index ring (e.g. prefix ring) or core alignment when moving to a fresh manuscript line.".into(),
            ],
            measurable_predictions: vec![
                PredictionSpec::Specified {
                    prediction_id: "P-M8D-B1-LINE-INIT".into(),
                    target_measurement: "initial_vs_medial_first_symbol_tvd_ppm and abs_line_init_tvd_diff_ppm".into(),
                    expectation: "Line-boundary resets raise generator line_initial_tvd_ppm above M8D-00 (~31,245 ppm) toward empirical Voynichese levels (~286,000-335,000 ppm).".into(),
                    conditions: vec!["BoundaryResetRule != None at pos_in_line == 0".into()],
                },
            ],
            potential_falsifiers: vec![
                "Line-boundary resets fail to increase line_initial_tvd_ppm over M8D-00 or introduce short deterministic state-cycle collapse without improving validation fit.".into(),
            ],
            required_evidence: vec![
                "Fixed-parameter main effect B + deterministic cycle length audit for all reset rules.".into(),
            ],
            known_limitations: vec![
                "Full all-ring resets collapse deterministic machines into periodic line-length loops unless coupled with stochastic nudges or partial resets.".into(),
            ],
            registration_version: "1.0.0".into(),
            registered_at_utc: ts.into(),
            revises: None,
            revision_reason: None,
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H1-M8D-AB-INTERACTION".into(),
            case_id: cid.clone(),
            title: "H1-M8D-AB: Interaction of Single-Ring Advancement and Line-Boundary Reset".into(),
            description: "Combining single-ring advancement with partial line-boundary resets creates non-additive changes in local line-level repetition and vocabulary ceilings distinct from either factor alone.".into(),
            mechanism_family: "mechanical_factorial_interaction".into(),
            assumptions: vec![
                "Partial boundary resets re-anchor the slow/fast cycle of single-ring stepping cleanly on each line.".into(),
            ],
            measurable_predictions: vec![
                PredictionSpec::Specified {
                    prediction_id: "P-M8D-AB1-INTERACTION".into(),
                    target_measurement: "2x2 interaction contrast (M8D-11 - M8D-10) - (M8D-01 - M8D-00)".into(),
                    expectation: "Non-zero interaction contrast on line-initial TVD, conditional entropy H2, or repetition distance accompanied by altered TTR/distinct token counts.".into(),
                    conditions: vec!["Symmetric 2x2 Stage C fixed-parameter factorial design".into()],
                },
            ],
            potential_falsifiers: vec![
                "Strictly additive behavior across all primary metrics with destructive vocabulary collapse in M8D-11.".into(),
            ],
            required_evidence: vec!["Complete 2x2 factorial main effects and interaction contrasts".into()],
            known_limitations: vec![
                "Unrestricted interaction optimization is prohibited; M8D allows <=4 candidates per cell in Stage D.".into(),
            ],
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
            description: "Meaningful linguistic content transformed through a reversible cipher or encoding (represented in M8C/M8D by Pliny NH 20 lossless verbose cipher).".into(),
            mechanism_family: "encoded_natural_language".into(),
            assumptions: vec!["Encoding preserves recoverability of natural-language source words.".into()],
            measurable_predictions: vec![PredictionSpec::NotYetSpecified {
                reason: "Retained unmodified from M8C comparative baseline as external comparator.".into(),
            }],
            potential_falsifiers: vec!["Failure of reversible encodings to generalize across section shifts.".into()],
            required_evidence: vec!["M8C lossless cipher baseline metrics across Dev/Val/Q13".into()],
            known_limitations: vec!["Single verbose cipher tested; does not exhaust historical homophonic/Naibbe designs.".into()],
            registration_version: "2.0.0".into(),
            registered_at_utc: ts.into(),
            revises: Some("CASE-002-HYP-M7C-V1".into()),
            revision_reason: Some("Preserved unmodified as M8D reference comparator".into()),
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H3-HYBRID-MIXED-SYSTEM".into(),
            case_id: cid,
            title: "H3: Hybrid or mixed system (Deferred Comparator)".into(),
            description: "Mixed semantic stems with mechanical affixes or regime shifts across scribal hands.".into(),
            mechanism_family: "hybrid_or_mixed_system".into(),
            assumptions: vec!["Different Currier languages/sections may invoke mixed production rules.".into()],
            measurable_predictions: vec![PredictionSpec::NotYetSpecified {
                reason: "Deferred beyond M8D factorial ablation; M8D establishes no superiority over H3.".into(),
            }],
            potential_falsifiers: vec!["Outperformed cleanly by simpler homogeneous mechanism on untouched holdout quires.".into()],
            required_evidence: vec!["Stratified multi-section evaluation in M8E+".into()],
            known_limitations: vec!["Deferred comparator — untested in M8D.".into()],
            registration_version: "2.0.0".into(),
            registered_at_utc: ts.into(),
            revises: Some("CASE-002-HYP-M7C-V1".into()),
            revision_reason: Some("Retained as untested competing explanation in M8D".into()),
            content_digest: None,
        },
    ];

    for h in entries {
        reg.register(h)?;
    }
    Ok(reg.with_digest()?)
}

pub fn default_m8d_locked_experiment(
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
            "factorial_cells".into(),
            CanonicalParamValue::List(vec![
                CanonicalParamValue::Text("M8D-00".into()),
                CanonicalParamValue::Text("M8D-10".into()),
                CanonicalParamValue::Text("M8D-01".into()),
                CanonicalParamValue::Text("M8D-11".into()),
            ]),
        ),
        (
            "refit_candidates_per_cell".into(),
            CanonicalParamValue::Unsigned(4),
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
        ("h1_max_rings".into(), CanonicalParamValue::Unsigned(4)),
        (
            "h1_max_slots_per_ring".into(),
            CanonicalParamValue::Unsigned(12),
        ),
        (
            "h1_max_total_slots".into(),
            CanonicalParamValue::Unsigned(44),
        ),
        ("h1_max_slot_chars".into(), CanonicalParamValue::Unsigned(4)),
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
        experiment_id: "exp-m8d-ablation-v1".into(),
        title: "CASE-002 M8D Controlled 2x2 Mechanical Mechanism Ablation & Refinement".into(),
        research_question: "Does advancing one ring per step (Factor A: H1-M8D-A), resetting rings at line start (Factor B: H1-M8D-B), or their combination explain adjacent edit-1, conditional entropy H2, repetition distance, and line-initial deficiencies of M8C H1-C4 without adding lookup complexity?".into(),
        hypothesis_ids: hypotheses.hypotheses.keys().cloned().collect(),
        hypothesis_registry_digest: hyp_dig,
        corpus_catalog_digest: cat_dig,
        source_ids: catalog.sources.keys().cloned().collect(),
        witness_ids: catalog.witnesses.keys().cloned().collect(),
        normalization_profile_ids: norm_digests.keys().cloned().collect(),
        normalization_profile_digests: norm_digests,
        measurement_definitions: vec![
            MeasurementDefinitionRef {
                measurement_id: "M8D-PRIMARY-METRICS".into(),
                measurement_kind: "adj_edit1_line_init_h2_rep_dist".into(),
                description: "Primary M8D endpoints: adjacent edit-distance-1 rate, line-initial symbol TVD, conditional entropy H2, repetition-distance TVD.".into(),
                parameters: BTreeMap::new(),
            },
            MeasurementDefinitionRef {
                measurement_id: "M8D-SECONDARY-AND-MATCHED-TTR".into(),
                measurement_kind: "10_dim_aggregate_and_matched_ttr".into(),
                description: "Full 10-dimension M8C secondary metrics plus matched-size prefix TTR/hapax (n=min and fixed N=1991).".into(),
                parameters: BTreeMap::new(),
            },
        ],
        parameters: params,
        inclusion_criteria: vec![
            "Use VOYNICH-M8B-RESEARCH-80F with Dev(42f) / Val(18f) strict fitting boundary; Q13 HeldOut(20f) strictly exploratory stress test.".into(),
        ],
        exclusion_criteria: vec![
            "Exclude uncertain tokens (?, [...], {...}, @nnn;, ,) from confirmed statistics; retain W-VT0E strictly as Takahashi derivative sensitivity control.".into(),
        ],
        planned_comparisons: vec![
            PlannedComparisonSpec {
                comparison_id: "CMP-M8D-FACTORIAL-MAIN-A".into(),
                left_witness_id: "W-ZL3B".into(),
                right_witness_id: "W-ZL3B".into(),
                normalization_profile_id: "norm-eva-conservative-v1".into(),
                rationale: "Fixed-parameter and refitted effect of single-ring advancement (M8D-10 & M8D-11 vs M8D-00 & M8D-01).".into(),
            },
            PlannedComparisonSpec {
                comparison_id: "CMP-M8D-FACTORIAL-MAIN-B".into(),
                left_witness_id: "W-ZL3B".into(),
                right_witness_id: "W-ZL3B".into(),
                normalization_profile_id: "norm-eva-conservative-v1".into(),
                rationale: "Fixed-parameter and refitted effect of line-boundary resets (M8D-01 & M8D-11 vs M8D-00 & M8D-10).".into(),
            },
        ],
        evaluation_criteria: vec![
            "Report all primary and secondary metrics individually, separate fixed-parameter ablation from budget-matched Dev refitting, preserve negative findings cleanly, and classify Q13 HeldOut strictly Exploratory.".into(),
        ],
        implementation_version: "0.1.0".into(),
        lifecycle_state: ExperimentLifecycleState::Draft,
        lifecycle_history: vec![],
        revises: Some("exp-m8c-comparative-v1".into()),
        revision_reason: Some("Controlled 2x2 mechanical ablation & M8C audit refinements".into()),
        partition_id: Some(partition.partition_id.clone()),
        partition_manifest_digest: Some(part_dig),
        evaluation_mode: Some(EvaluationMode::Exploratory),
        random_seed: Some(0),
        digest_strategy: CANONICAL_NO_FLOAT_DIGEST_STRATEGY.into(),
        trust_limitation: "Local SHA-256 lock digest protects locked predictions against post-hoc mutation; Q13 remains exploratory because Q13 stats were observed in M8B/M8C.".into(),
        lock_digest: None,
    };

    let spec = spec
        .register(
            "Register M8D 2x2 factorial ablation hypotheses and complexity bounds prior to Stages C-G",
            Some("nullwake-m8d".into()),
            Some("2026-12-16T20:15:00Z".into()),
        )?
        .lock(
            "Lock M8D factorial protocol, seeds, matched vocab window, and search grid before execution",
            Some("nullwake-m8d".into()),
            Some("2026-12-16T20:15:00Z".into()),
        )?;

    Ok(spec)
}

// ---------------------------------------------------------------------------
// 5. Stage C Fixed-Parameter Ablation & Stage D Refit Grids
// ---------------------------------------------------------------------------

/// Build the 2x2 fixed-parameter cells preserving M8C `H1-C4-VOLVELLE-NUDGE15` rings exactly.
pub fn build_fixed_parameter_2x2_configs(
    m8c_ref: &H1WheelConfig,
    nudge_ppm: u64,
) -> Vec<M8dWheelConfig> {
    let mut c00 = M8dWheelConfig::from_m8c(m8c_ref, FactorialCell::M8d00, "M8D-00-FIXED");
    c00.operator_nudge_prob_ppm = nudge_ppm;

    let c10 = M8dWheelConfig {
        candidate_id: "M8D-10-FIXED".into(),
        model_version: "1.0.0".into(),
        cell: FactorialCell::M8d10,
        ring_prefix: m8c_ref.ring_prefix.clone(),
        ring_core: m8c_ref.ring_core.clone(),
        ring_suffix: m8c_ref.ring_suffix.clone(),
        ring_mod: m8c_ref.ring_mod.clone(),
        advancement_rule: AdvancementRule::SingleRingAlternating {
            ring_order: vec![2, 0, 1],
            step: 1,
        },
        boundary_reset_rule: BoundaryResetRule::None,
        operator_nudge_prob_ppm: nudge_ppm,
        mod_period: m8c_ref.mod_period,
        fallback_tokens_per_line: m8c_ref.fallback_tokens_per_line,
    };

    let c01 = M8dWheelConfig {
        candidate_id: "M8D-01-FIXED".into(),
        model_version: "1.0.0".into(),
        cell: FactorialCell::M8d01,
        ring_prefix: m8c_ref.ring_prefix.clone(),
        ring_core: m8c_ref.ring_core.clone(),
        ring_suffix: m8c_ref.ring_suffix.clone(),
        ring_mod: m8c_ref.ring_mod.clone(),
        advancement_rule: AdvancementRule::SimultaneousFixed {
            steps: m8c_ref.steps,
            coupled_carry: m8c_ref.coupled_carry,
        },
        boundary_reset_rule: BoundaryResetRule::ResetPrefixToZero,
        operator_nudge_prob_ppm: nudge_ppm,
        mod_period: m8c_ref.mod_period,
        fallback_tokens_per_line: m8c_ref.fallback_tokens_per_line,
    };

    let c11 = M8dWheelConfig {
        candidate_id: "M8D-11-FIXED".into(),
        model_version: "1.0.0".into(),
        cell: FactorialCell::M8d11,
        ring_prefix: m8c_ref.ring_prefix.clone(),
        ring_core: m8c_ref.ring_core.clone(),
        ring_suffix: m8c_ref.ring_suffix.clone(),
        ring_mod: m8c_ref.ring_mod.clone(),
        advancement_rule: AdvancementRule::SingleRingAlternating {
            ring_order: vec![2, 0, 1],
            step: 1,
        },
        boundary_reset_rule: BoundaryResetRule::ResetPrefixToZero,
        operator_nudge_prob_ppm: nudge_ppm,
        mod_period: m8c_ref.mod_period,
        fallback_tokens_per_line: m8c_ref.fallback_tokens_per_line,
    };

    vec![c00, c10, c01, c11]
}

fn dev_line_boundary_affixes(dev_doc: &NormalizedWitnessDocument) -> (Vec<String>, Vec<String>) {
    let mut init_pref: BTreeMap<String, u64> = BTreeMap::new();
    let mut fin_suff: BTreeMap<String, u64> = BTreeMap::new();
    for lines in dev_doc.folios.values() {
        for l in lines {
            let confirmed: Vec<&String> = l
                .tokens
                .iter()
                .filter(|t| !t.is_empty() && classify_token_uncertainty(t) == (false, false, false))
                .collect();
            if confirmed.is_empty() {
                continue;
            }
            if let Some(first) = confirmed.first() {
                let chars: Vec<char> = first.chars().collect();
                let plen = if chars.len() >= 4 { 2 } else { 1 };
                *init_pref.entry(chars[..plen].iter().collect()).or_insert(0) += 1;
            }
            if let Some(last) = confirmed.last() {
                let chars: Vec<char> = last.chars().collect();
                let slen = if chars.len() >= 4 { 2 } else { 1 };
                *fin_suff
                    .entry(chars[chars.len() - slen..].iter().collect())
                    .or_insert(0) += 1;
            }
        }
    }
    let top = |m: BTreeMap<String, u64>, n: usize| -> Vec<String> {
        let mut v: Vec<(String, u64)> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.into_iter().take(n).map(|(k, _)| k).collect()
    };
    (top(init_pref, 10), top(fin_suff, 9))
}

/// Stage D budget-matched refitting grid: strictly 4 candidates per cell (16 total),
/// derived exclusively from `Development`.
pub fn build_refit_grid_on_dev(
    dev_doc: &NormalizedWitnessDocument,
    m8c_ref: &H1WheelConfig,
) -> Vec<M8dWheelConfig> {
    let (init_p10, fin_s9) = dev_line_boundary_affixes(dev_doc);

    // Compact morpheme ring variant prioritizing single-char slots on prefix/suffix
    // to test H1-M8D-A edit-1 granularity constraint.
    let single_char_pref: Vec<String> = vec!["q", "o", "d", "y", "s", "l", "k", "t", "c", "p"]
        .into_iter()
        .map(String::from)
        .collect();
    let single_char_suff: Vec<String> = vec!["y", "n", "l", "r", "m", "d", "s", "k", "t"]
        .into_iter()
        .map(String::from)
        .collect();

    vec![
        // ---- Cell M8D-00 (4 candidates: Simultaneous, No Reset) ----
        M8dWheelConfig::from_m8c(m8c_ref, FactorialCell::M8d00, "M8D-00-R1-M8C-NUDGE15"),
        M8dWheelConfig {
            candidate_id: "M8D-00-R2-M8C-DET".into(),
            operator_nudge_prob_ppm: 0,
            ..M8dWheelConfig::from_m8c(m8c_ref, FactorialCell::M8d00, "M8D-00-R2-M8C-DET")
        },
        M8dWheelConfig {
            candidate_id: "M8D-00-R3-COPRIME123".into(),
            advancement_rule: AdvancementRule::SimultaneousFixed {
                steps: [1, 2, 3, 0],
                coupled_carry: false,
            },
            operator_nudge_prob_ppm: 0,
            ..M8dWheelConfig::from_m8c(m8c_ref, FactorialCell::M8d00, "M8D-00-R3-COPRIME123")
        },
        M8dWheelConfig {
            candidate_id: "M8D-00-R4-CARRY".into(),
            advancement_rule: AdvancementRule::SimultaneousFixed {
                steps: [1, 1, 1, 0],
                coupled_carry: true,
            },
            operator_nudge_prob_ppm: 150_000,
            ..M8dWheelConfig::from_m8c(m8c_ref, FactorialCell::M8d00, "M8D-00-R4-CARRY")
        },
        // ---- Cell M8D-10 (4 candidates: Single-Ring, No Reset) ----
        M8dWheelConfig {
            candidate_id: "M8D-10-R1-ALT-DET".into(),
            advancement_rule: AdvancementRule::SingleRingAlternating {
                ring_order: vec![2, 0, 1],
                step: 1,
            },
            operator_nudge_prob_ppm: 0,
            ..M8dWheelConfig::from_m8c(m8c_ref, FactorialCell::M8d10, "M8D-10-R1-ALT-DET")
        },
        M8dWheelConfig {
            candidate_id: "M8D-10-R2-SCHED-AFFIX-NUDGE15".into(),
            advancement_rule: AdvancementRule::SingleRingFixedSchedule {
                schedule: vec![2, 0, 2, 1, 2, 0],
                step: 1,
            },
            operator_nudge_prob_ppm: 150_000,
            ..M8dWheelConfig::from_m8c(
                m8c_ref,
                FactorialCell::M8d10,
                "M8D-10-R2-SCHED-AFFIX-NUDGE15",
            )
        },
        M8dWheelConfig {
            candidate_id: "M8D-10-R3-ODOMETER-CARRY".into(),
            advancement_rule: AdvancementRule::SingleRingCarryOdometer,
            operator_nudge_prob_ppm: 0,
            ..M8dWheelConfig::from_m8c(m8c_ref, FactorialCell::M8d10, "M8D-10-R3-ODOMETER-CARRY")
        },
        M8dWheelConfig {
            candidate_id: "M8D-10-R4-1CHAR-AFFIX-PERIODIC".into(),
            ring_prefix: single_char_pref.clone(),
            ring_suffix: single_char_suff.clone(),
            advancement_rule: AdvancementRule::SingleRingPeriodicCore {
                affix_order: [2, 0],
                core_period: 4,
            },
            operator_nudge_prob_ppm: 0,
            ..M8dWheelConfig::from_m8c(
                m8c_ref,
                FactorialCell::M8d10,
                "M8D-10-R4-1CHAR-AFFIX-PERIODIC",
            )
        },
        // ---- Cell M8D-01 (4 candidates: Simultaneous, Boundary Reset) ----
        M8dWheelConfig {
            candidate_id: "M8D-01-R1-INITPREF-ZERO".into(),
            ring_prefix: init_p10.clone(),
            boundary_reset_rule: BoundaryResetRule::ResetPrefixToZero,
            operator_nudge_prob_ppm: 150_000,
            ..M8dWheelConfig::from_m8c(m8c_ref, FactorialCell::M8d01, "M8D-01-R1-INITPREF-ZERO")
        },
        M8dWheelConfig {
            candidate_id: "M8D-01-R2-PREF-COREOFFSET".into(),
            ring_prefix: init_p10.clone(),
            boundary_reset_rule: BoundaryResetRule::ResetPrefixWithCoreOffset {
                prefix_slot: 0,
                core_offset: 1,
            },
            operator_nudge_prob_ppm: 150_000,
            ..M8dWheelConfig::from_m8c(m8c_ref, FactorialCell::M8d01, "M8D-01-R2-PREF-COREOFFSET")
        },
        M8dWheelConfig {
            candidate_id: "M8D-01-R3-PREFSUFF-BOUNDARY".into(),
            ring_prefix: init_p10.clone(),
            ring_suffix: fin_s9.clone(),
            boundary_reset_rule: BoundaryResetRule::ResetPrefixAndSuffixToFixed {
                prefix_slot: 0,
                suffix_slot: 0,
            },
            operator_nudge_prob_ppm: 0,
            ..M8dWheelConfig::from_m8c(m8c_ref, FactorialCell::M8d01, "M8D-01-R3-PREFSUFF-BOUNDARY")
        },
        M8dWheelConfig {
            candidate_id: "M8D-01-R4-RESETALL-DET".into(),
            ring_prefix: init_p10.clone(),
            boundary_reset_rule: BoundaryResetRule::ResetAllToFixed { slots: [0, 0, 0] },
            operator_nudge_prob_ppm: 0,
            ..M8dWheelConfig::from_m8c(m8c_ref, FactorialCell::M8d01, "M8D-01-R4-RESETALL-DET")
        },
        // ---- Cell M8D-11 (4 candidates: Single-Ring AND Boundary Reset) ----
        M8dWheelConfig {
            candidate_id: "M8D-11-R1-ALT-INITPREF-DET".into(),
            ring_prefix: init_p10.clone(),
            advancement_rule: AdvancementRule::SingleRingAlternating {
                ring_order: vec![2, 0, 1],
                step: 1,
            },
            boundary_reset_rule: BoundaryResetRule::ResetPrefixToZero,
            operator_nudge_prob_ppm: 0,
            ..M8dWheelConfig::from_m8c(m8c_ref, FactorialCell::M8d11, "M8D-11-R1-ALT-INITPREF-DET")
        },
        M8dWheelConfig {
            candidate_id: "M8D-11-R2-SCHED-COREOFFSET-NUDGE15".into(),
            ring_prefix: init_p10.clone(),
            advancement_rule: AdvancementRule::SingleRingFixedSchedule {
                schedule: vec![2, 0, 2, 1, 2, 0],
                step: 1,
            },
            boundary_reset_rule: BoundaryResetRule::ResetPrefixWithCoreOffset {
                prefix_slot: 0,
                core_offset: 1,
            },
            operator_nudge_prob_ppm: 150_000,
            ..M8dWheelConfig::from_m8c(
                m8c_ref,
                FactorialCell::M8d11,
                "M8D-11-R2-SCHED-COREOFFSET-NUDGE15",
            )
        },
        M8dWheelConfig {
            candidate_id: "M8D-11-R3-ODOMETER-PREFSUFF".into(),
            ring_prefix: init_p10,
            ring_suffix: fin_s9,
            advancement_rule: AdvancementRule::SingleRingCarryOdometer,
            boundary_reset_rule: BoundaryResetRule::ResetPrefixAndSuffixToFixed {
                prefix_slot: 0,
                suffix_slot: 0,
            },
            operator_nudge_prob_ppm: 0,
            ..M8dWheelConfig::from_m8c(m8c_ref, FactorialCell::M8d11, "M8D-11-R3-ODOMETER-PREFSUFF")
        },
        M8dWheelConfig {
            candidate_id: "M8D-11-R4-1CHAR-PERIODIC-RESETALL".into(),
            ring_prefix: single_char_pref,
            ring_suffix: single_char_suff,
            advancement_rule: AdvancementRule::SingleRingPeriodicCore {
                affix_order: [2, 0],
                core_period: 4,
            },
            boundary_reset_rule: BoundaryResetRule::ResetAllToFixed { slots: [0, 0, 0] },
            operator_nudge_prob_ppm: 0,
            ..M8dWheelConfig::from_m8c(
                m8c_ref,
                FactorialCell::M8d11,
                "M8D-11-R4-1CHAR-PERIODIC-RESETALL",
            )
        },
    ]
}

// ---------------------------------------------------------------------------
// 6. Report Data Structures & Factorial Effects
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactorialCellMetricOutcome {
    pub cell: FactorialCell,
    pub model_id: String,
    pub nudge_ppm: u64,
    pub comparison: ModelTargetComparison,
    pub matched_vocab: MatchedVocabComparison,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactorialEffectContrasts {
    pub dataset_label: String,
    pub nudge_regime: String,
    pub metric_name: String,
    pub val_00: i64,
    pub val_10: i64,
    pub val_01: i64,
    pub val_11: i64,
    pub main_effect_a_single_ring: i64,
    pub main_effect_b_boundary_reset: i64,
    pub interaction_ab: i64,
}

impl FactorialEffectContrasts {
    pub fn from_cells(
        dataset_label: impl Into<String>,
        nudge_regime: impl Into<String>,
        metric_name: impl Into<String>,
        val_00: i64,
        val_10: i64,
        val_01: i64,
        val_11: i64,
    ) -> Self {
        let main_effect_a = ((val_10 - val_00) + (val_11 - val_01)) / 2;
        let main_effect_b = ((val_01 - val_00) + (val_11 - val_10)) / 2;
        let interaction = (val_11 - val_10) - (val_01 - val_00);
        Self {
            dataset_label: dataset_label.into(),
            nudge_regime: nudge_regime.into(),
            metric_name: metric_name.into(),
            val_00,
            val_10,
            val_01,
            val_11,
            main_effect_a_single_ring: main_effect_a,
            main_effect_b_boundary_reset: main_effect_b,
            interaction_ab: interaction,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageBMechanismTests {
    pub single_ring_only_mutates_one_ring_verified: bool,
    pub boundary_reset_applies_only_at_line_start_verified: bool,
    pub reset_all_short_cycle_detected_verified: bool,
    pub budget_and_factor_isolation_rejection_verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageAReproductionRecord {
    pub m8c_h1_c4_digest: String,
    pub m8d_00_digest: String,
    pub exact_bit_for_bit_match: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageDRefitCandidateRecord {
    pub cell: FactorialCell,
    pub candidate_id: String,
    pub selected: bool,
    pub config_digest: String,
    pub dev_comparison: ModelTargetComparison,
    pub matched_vocab: MatchedVocabComparison,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageHSensitivityRow {
    pub axis: String,
    pub variant_label: String,
    pub model_id: String,
    pub aggregate_distance_ppm: u64,
    pub adj_edit1_ppm: u64,
    pub line_init_tvd_ppm: u64,
    pub abs_h2_diff_micro_bits: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M8dAblationReport {
    pub schema_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    pub experiment_lock_digest: String,
    pub hypothesis_registry_digest: String,
    pub evaluation_mode: EvaluationMode,
    pub corpus_catalog_digest: String,
    pub partition_digest: String,
    pub latin_control_meta: LatinControlMetadata,
    pub stage_a_m8c_reproduction: StageAReproductionRecord,
    pub stage_b_synthetic_tests: StageBMechanismTests,
    pub stage_c_fixed_ablation_nudge15: Vec<FactorialCellMetricOutcome>,
    pub stage_c_fixed_ablation_det0: Vec<FactorialCellMetricOutcome>,
    pub stage_c_factorial_effects: Vec<FactorialEffectContrasts>,
    pub stage_d_refit_search_log: Vec<StageDRefitCandidateRecord>,
    pub stage_d_selected_configs: BTreeMap<String, M8dWheelConfig>,
    pub stage_e_validation_comparisons: Vec<FactorialCellMetricOutcome>,
    pub stage_e_control_comparisons: Vec<ModelTargetComparison>,
    pub stage_e_control_matched_vocab: Vec<MatchedVocabComparison>,
    pub stage_f_frozen_model_digests: BTreeMap<String, String>,
    pub stage_g_heldout_q13_comparisons: Vec<FactorialCellMetricOutcome>,
    pub stage_g_control_comparisons: Vec<ModelTargetComparison>,
    pub stage_g_control_matched_vocab: Vec<MatchedVocabComparison>,
    pub stage_h_state_space_periodicity: Vec<StateSpacePeriodicityRecord>,
    pub stage_h_canonical_complexity: Vec<CanonicalComplexityRecord>,
    pub stage_h_sensitivity_results: Vec<StageHSensitivityRow>,
    pub h3_deferred_spec: H3DeferredSpec,
    pub m8c_measurement_erratum_notes: Vec<String>,
    pub interpretation_notes: Vec<String>,
    pub outcome_classification: OutcomeClassification,
    pub outcome_rationale: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_digest: Option<String>,
}

impl M8dAblationReport {
    pub fn compute_digest(&self) -> Result<String> {
        let mut copy = self.clone();
        copy.report_digest = None;
        Ok(hash_json(&copy)?)
    }

    pub fn verify_digest(&self) -> Result<String> {
        let embedded = self.report_digest.as_ref().ok_or_else(|| {
            VoynichError::Validation("M8D ablation report missing report_digest".into())
        })?;
        let computed = self.compute_digest()?;
        if embedded != &computed {
            return Err(VoynichError::IntegrityMismatch(format!(
                "M8D report '{}' digest mismatch: embedded={embedded}, computed={computed}",
                self.experiment_id
            )));
        }
        Ok(computed)
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        let report: Self = serde_json::from_slice(&bytes)?;
        if report.schema_version != ABLATION_REPORT_SCHEMA_VERSION {
            return Err(VoynichError::Validation(format!(
                "unsupported M8D ablation report schema_version '{}'",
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

fn evaluate_m8d_config_against(
    cfg: &M8dWheelConfig,
    dev_line_lengths: &[usize],
    target_label: &str,
    target_doc: &NormalizedWitnessDocument,
    target_res: &crate::metrics::WitnessResearchMetrics,
    target_base: &crate::baseline::WitnessBaselineMeasurement,
    seed: u64,
) -> Result<(ModelTargetComparison, MatchedVocabComparison)> {
    let mut gen = M8dWheelGenerator::new(cfg.clone(), seed)?;
    let slice = gen.generate_corpus(dev_line_lengths, 400, 20)?;
    let dig = cfg.config_digest()?;
    let cmp = compare_model_against_target(
        &cfg.candidate_id,
        &dig,
        target_label,
        &slice,
        target_res,
        target_base,
    )?;
    let matched =
        compute_matched_vocab_comparison(&cfg.candidate_id, target_label, &slice.doc, target_doc);
    Ok((cmp, matched))
}

fn extract_contrasts(
    dataset_label: &str,
    nudge_regime: &str,
    cells: &[FactorialCellMetricOutcome],
) -> Vec<FactorialEffectContrasts> {
    let find = |c: FactorialCell| {
        cells
            .iter()
            .find(|x| x.cell == c && x.comparison.target_label == dataset_label)
            .expect("factorial cell present")
    };
    let r00 = find(FactorialCell::M8d00);
    let r10 = find(FactorialCell::M8d10);
    let r01 = find(FactorialCell::M8d01);
    let r11 = find(FactorialCell::M8d11);

    vec![
        FactorialEffectContrasts::from_cells(
            dataset_label,
            nudge_regime,
            "adjacent_edit_1_ppm",
            r00.comparison.model_snapshot.adjacent_edit_1_ppm as i64,
            r10.comparison.model_snapshot.adjacent_edit_1_ppm as i64,
            r01.comparison.model_snapshot.adjacent_edit_1_ppm as i64,
            r11.comparison.model_snapshot.adjacent_edit_1_ppm as i64,
        ),
        FactorialEffectContrasts::from_cells(
            dataset_label,
            nudge_regime,
            "line_initial_tvd_ppm",
            r00.comparison.model_snapshot.line_initial_tvd_ppm as i64,
            r10.comparison.model_snapshot.line_initial_tvd_ppm as i64,
            r01.comparison.model_snapshot.line_initial_tvd_ppm as i64,
            r11.comparison.model_snapshot.line_initial_tvd_ppm as i64,
        ),
        FactorialEffectContrasts::from_cells(
            dataset_label,
            nudge_regime,
            "h2_micro_bits",
            r00.comparison.model_snapshot.h2_micro_bits as i64,
            r10.comparison.model_snapshot.h2_micro_bits as i64,
            r01.comparison.model_snapshot.h2_micro_bits as i64,
            r11.comparison.model_snapshot.h2_micro_bits as i64,
        ),
        FactorialEffectContrasts::from_cells(
            dataset_label,
            nudge_regime,
            "repetition_distance_tvd_ppm",
            r00.comparison.repetition_distance_tvd_ppm as i64,
            r10.comparison.repetition_distance_tvd_ppm as i64,
            r01.comparison.repetition_distance_tvd_ppm as i64,
            r11.comparison.repetition_distance_tvd_ppm as i64,
        ),
        FactorialEffectContrasts::from_cells(
            dataset_label,
            nudge_regime,
            "aggregate_distance_ppm",
            r00.comparison.aggregate_distance_ppm as i64,
            r10.comparison.aggregate_distance_ppm as i64,
            r01.comparison.aggregate_distance_ppm as i64,
            r11.comparison.aggregate_distance_ppm as i64,
        ),
        FactorialEffectContrasts::from_cells(
            dataset_label,
            nudge_regime,
            "matched_ttr_ppm",
            r00.matched_vocab.matched_model_ttr_ppm as i64,
            r10.matched_vocab.matched_model_ttr_ppm as i64,
            r01.matched_vocab.matched_model_ttr_ppm as i64,
            r11.matched_vocab.matched_model_ttr_ppm as i64,
        ),
    ]
}

// ---------------------------------------------------------------------------
// 7. Complete Stages A..H Pipeline & Independent Re-Execution Verifier
// ---------------------------------------------------------------------------

pub fn run_m8d_ablation_experiment(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    partition: &PartitionManifest,
    corpus_root: &Path,
    volatile_metadata: VolatileExecutionInfo,
) -> Result<(M8dAblationReport, ExperimentReproducibilityManifest)> {
    spec.validate()?;
    volatile_metadata.validate()?;
    if spec.lifecycle_state != ExperimentLifecycleState::PredictionsLocked {
        return Err(VoynichError::Validation(
            "M8D experiment must be PredictionsLocked before execution".into(),
        ));
    }
    let lock_digest = spec.verify_lock_digest()?;
    let eval_mode = spec
        .evaluation_mode
        .ok_or_else(|| VoynichError::Validation("M8D experiment missing evaluation_mode".into()))?;
    if eval_mode == EvaluationMode::ConfirmatoryHeldOut {
        return Err(VoynichError::Validation(
            "M8D runs on observed M8B corpus; MUST NOT claim confirmatory_held_out".into(),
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
    let disk_report = validate_corpus_on_disk(catalog, corpus_root)?;
    if !disk_report.ok {
        return Err(VoynichError::Validation("corpus disk check failed".into()));
    }

    let latin_meta_path = corpus_root.join("controls/pliny_nh20_latin_control_meta.json");
    let (latin_meta, latin_text) =
        LatinControlMetadata::load_and_verify(&latin_meta_path, corpus_root)?;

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

    // Extract original M8C winning config (`H1-C4-VOLVELLE-NUDGE15`) strictly from Dev.
    let m8c_candidates = fit_h1_wheel_candidates_on_dev(dev_doc);
    let m8c_c4 = m8c_candidates
        .into_iter()
        .find(|c| c.candidate_id == "H1-C4-VOLVELLE-NUDGE15")
        .ok_or_else(|| VoynichError::Validation("missing H1-C4 reference".into()))?;

    // -----------------------------------------------------------------------
    // Stage A: Reproduce M8C H1-C4 bit-for-bit + build M8C N0/N1/N2/H2 controls
    // -----------------------------------------------------------------------
    let mut g_m8c = H1WheelGenerator::new(m8c_c4.clone(), 0)?;
    let s_m8c = g_m8c.generate_corpus(&dev_line_lengths, 400, 20)?;

    let m8d_00_exact_alias =
        M8dWheelConfig::from_m8c(&m8c_c4, FactorialCell::M8d00, "H1-C4-VOLVELLE-NUDGE15");
    let mut g_m8d00 = M8dWheelGenerator::new(m8d_00_exact_alias, 0)?;
    let s_m8d00 = g_m8d00.generate_corpus(&dev_line_lengths, 400, 20)?;
    let exact_match = s_m8c.doc.output_digest == s_m8d00.doc.output_digest;
    if !exact_match {
        return Err(VoynichError::IntegrityMismatch(
            "Stage A failure: M8D-00 failed to reproduce M8C H1-C4 bit-for-bit".into(),
        ));
    }
    let stage_a_m8c_reproduction = StageAReproductionRecord {
        m8c_h1_c4_digest: s_m8c.doc.output_digest.clone(),
        m8d_00_digest: s_m8d00.doc.output_digest,
        exact_bit_for_bit_match: true,
    };

    let n0 = N0IidSymbolModel::fit_on_dev(dev_doc)?;
    let n1 = N1TokenShuffleModel::fit_on_dev(dev_doc)?;
    let n2 = N2CharMarkovModel::fit_on_dev(dev_doc)?;
    let h2 = H2VerboseCipherModel::build_on_dev(
        dev_doc,
        &latin_meta.source_id,
        &latin_meta.content_sha256,
    )?;

    // -----------------------------------------------------------------------
    // Stage B: Synthetic Mechanism Validation
    // -----------------------------------------------------------------------
    let synth_10 = M8dWheelConfig {
        candidate_id: "SYNTH-10".into(),
        model_version: "1.0.0".into(),
        cell: FactorialCell::M8d10,
        ring_prefix: vec!["q".into(), "o".into(), "d".into()],
        ring_core: vec!["k".into(), "t".into(), "ch".into()],
        ring_suffix: vec!["y".into(), "n".into(), "l".into()],
        ring_mod: vec![],
        advancement_rule: AdvancementRule::SingleRingAlternating {
            ring_order: vec![2, 0, 1],
            step: 1,
        },
        boundary_reset_rule: BoundaryResetRule::None,
        operator_nudge_prob_ppm: 0,
        mod_period: 0,
        fallback_tokens_per_line: 8,
    };
    let mut gs10 = M8dWheelGenerator::new(synth_10.clone(), 0)?;
    let b0 = gs10.current_indices();
    let _ = gs10.next_token(0, 0);
    let b1 = gs10.current_indices();
    let diffs: usize = (0..3).filter(|&i| b0[i] != b1[i]).count();
    let single_ring_ok = diffs == 1;

    let synth_reset_all = M8dWheelConfig {
        candidate_id: "SYNTH-RESET-ALL".into(),
        cell: FactorialCell::M8d01,
        advancement_rule: AdvancementRule::SimultaneousFixed {
            steps: [1, 1, 1, 0],
            coupled_carry: false,
        },
        boundary_reset_rule: BoundaryResetRule::ResetAllToFixed { slots: [0, 0, 0] },
        ..synth_10.clone()
    };
    let per_reset = analyze_state_space_and_periodicity(&synth_reset_all, 0)?;
    let short_cycle_ok =
        per_reset.short_cycle_detected && per_reset.deterministic_cycle_length == 8;

    let synth_01 = M8dWheelConfig {
        candidate_id: "SYNTH-01".into(),
        cell: FactorialCell::M8d01,
        advancement_rule: AdvancementRule::SimultaneousFixed {
            steps: [1, 1, 1, 0],
            coupled_carry: false,
        },
        boundary_reset_rule: BoundaryResetRule::ResetPrefixToZero,
        ..synth_10.clone()
    };
    let mut gs01 = M8dWheelGenerator::new(synth_01.clone(), 1)?;
    gs01.set_indices_for_analysis([2, 1, 1, 0]);
    let tok_line_start = gs01.next_token(0, 0);
    let boundary_ok = tok_line_start.starts_with('q');

    let mut bad_factor = synth_10;
    bad_factor.cell = FactorialCell::M8d00;
    let factor_guard_ok = bad_factor.validate_budget().is_err();

    let stage_b_synthetic_tests = StageBMechanismTests {
        single_ring_only_mutates_one_ring_verified: single_ring_ok,
        boundary_reset_applies_only_at_line_start_verified: boundary_ok,
        reset_all_short_cycle_detected_verified: short_cycle_ok,
        budget_and_factor_isolation_rejection_verified: factor_guard_ok,
    };

    // -----------------------------------------------------------------------
    // Stage C: Fixed-Parameter 2x2 Factorial Ablation (nudge=150k and det=0)
    // -----------------------------------------------------------------------
    let mut fixed_nudge15 = Vec::new();
    let mut fixed_det0 = Vec::new();
    let dev_lbl = "Development (W-ZL3B@norm-eva-conservative-v1)";
    let val_lbl = "Validation (Q11+Q19, W-ZL3B@norm-eva-conservative-v1)";

    for (nudge, out_vec) in [(150_000u64, &mut fixed_nudge15), (0u64, &mut fixed_det0)] {
        for cfg in build_fixed_parameter_2x2_configs(&m8c_c4, nudge) {
            let (dc, dm) = evaluate_m8d_config_against(
                &cfg,
                &dev_line_lengths,
                dev_lbl,
                dev_doc,
                &dev_res,
                &dev_base,
                0,
            )?;
            out_vec.push(FactorialCellMetricOutcome {
                cell: cfg.cell,
                model_id: cfg.candidate_id.clone(),
                nudge_ppm: nudge,
                comparison: dc,
                matched_vocab: dm,
            });
            let (vc, vm) = evaluate_m8d_config_against(
                &cfg,
                &dev_line_lengths,
                val_lbl,
                val_doc,
                &val_res,
                &val_base,
                0,
            )?;
            out_vec.push(FactorialCellMetricOutcome {
                cell: cfg.cell,
                model_id: cfg.candidate_id.clone(),
                nudge_ppm: nudge,
                comparison: vc,
                matched_vocab: vm,
            });
        }
    }

    let mut stage_c_factorial_effects = extract_contrasts(dev_lbl, "nudge_150k", &fixed_nudge15);
    stage_c_factorial_effects.extend(extract_contrasts(dev_lbl, "deterministic_0", &fixed_det0));
    stage_c_factorial_effects.extend(extract_contrasts(val_lbl, "nudge_150k", &fixed_nudge15));
    stage_c_factorial_effects.extend(extract_contrasts(val_lbl, "deterministic_0", &fixed_det0));

    // -----------------------------------------------------------------------
    // Stage D: Budget-Matched Refitting strictly on Development (4 per cell)
    // -----------------------------------------------------------------------
    let refit_grid = build_refit_grid_on_dev(dev_doc, &m8c_c4);
    let mut refit_scored: Vec<(
        M8dWheelConfig,
        String,
        ModelTargetComparison,
        MatchedVocabComparison,
    )> = Vec::with_capacity(refit_grid.len());
    for cfg in refit_grid {
        let dig = cfg.config_digest()?;
        let (cmp, mvocab) = evaluate_m8d_config_against(
            &cfg,
            &dev_line_lengths,
            dev_lbl,
            dev_doc,
            &dev_res,
            &dev_base,
            0,
        )?;
        refit_scored.push((cfg, dig, cmp, mvocab));
    }

    let mut selected_by_cell: BTreeMap<FactorialCell, M8dWheelConfig> = BTreeMap::new();
    for cell in [
        FactorialCell::M8d00,
        FactorialCell::M8d10,
        FactorialCell::M8d01,
        FactorialCell::M8d11,
    ] {
        let winner = refit_scored
            .iter()
            .filter(|(c, _, _, _)| c.cell == cell)
            .min_by_key(|(_, _, cmp, _)| cmp.aggregate_distance_ppm)
            .expect("4 candidates per cell")
            .0
            .clone();
        selected_by_cell.insert(cell, winner);
    }

    let selected_ids: BTreeSet<String> = selected_by_cell
        .values()
        .map(|c| c.candidate_id.clone())
        .collect();
    let stage_d_refit_search_log: Vec<StageDRefitCandidateRecord> = refit_scored
        .into_iter()
        .map(|(cfg, dig, cmp, mvocab)| StageDRefitCandidateRecord {
            cell: cfg.cell,
            selected: selected_ids.contains(&cfg.candidate_id),
            candidate_id: cfg.candidate_id,
            config_digest: dig,
            dev_comparison: cmp,
            matched_vocab: mvocab,
        })
        .collect();

    let stage_d_selected_configs: BTreeMap<String, M8dWheelConfig> = selected_by_cell
        .iter()
        .map(|(k, v)| (k.code().to_string(), v.clone()))
        .collect();

    // -----------------------------------------------------------------------
    // Stage F (Freeze digests cleanly prior to Stage E/G evaluation)
    // -----------------------------------------------------------------------
    let mut stage_f_frozen_model_digests = BTreeMap::new();
    for cfg in selected_by_cell.values() {
        stage_f_frozen_model_digests.insert(cfg.candidate_id.clone(), cfg.config_digest()?);
    }
    stage_f_frozen_model_digests.insert(n0.model_id.clone(), n0.model_digest()?);
    stage_f_frozen_model_digests.insert(n1.model_id.clone(), n1.model_digest()?);
    stage_f_frozen_model_digests.insert(n2.model_id.clone(), n2.model_digest()?);
    stage_f_frozen_model_digests.insert(h2.model_id.clone(), h2.model_digest()?);

    // Helper for evaluating M8C baselines cleanly with matched vocab
    let eval_controls = |label: &str,
                         doc: &NormalizedWitnessDocument,
                         res: &crate::metrics::WitnessResearchMetrics,
                         base: &crate::baseline::WitnessBaselineMeasurement,
                         lines_n: usize,
                         folios_n: usize,
                         seed: u64|
     -> Result<(Vec<ModelTargetComparison>, Vec<MatchedVocabComparison>)> {
        let sn0 = n0.generate_corpus(lines_n, folios_n, seed)?;
        let sn1 = n1.generate_corpus(lines_n, folios_n, seed)?;
        let sn2 = n2.generate_corpus(lines_n, folios_n, seed)?;
        let sh2 = h2.generate_corpus(&latin_text, lines_n, folios_n, seed)?;

        let list = [
            (&n0.model_id, n0.model_digest()?, sn0),
            (&n1.model_id, n1.model_digest()?, sn1),
            (&n2.model_id, n2.model_digest()?, sn2),
            (&h2.model_id, h2.model_digest()?, sh2),
        ];
        let mut cmps = Vec::with_capacity(4);
        let mut mv = Vec::with_capacity(4);
        for (id, dig, slice) in list {
            cmps.push(compare_model_against_target(
                id, &dig, label, &slice, res, base,
            )?);
            mv.push(compute_matched_vocab_comparison(id, label, &slice.doc, doc));
        }
        Ok((cmps, mv))
    };

    // -----------------------------------------------------------------------
    // Stage E: Validation on Refitted Winners + Controls
    // -----------------------------------------------------------------------
    let mut stage_e_validation_comparisons = Vec::with_capacity(4);
    for cfg in selected_by_cell.values() {
        let (cmp, mvocab) = evaluate_m8d_config_against(
            cfg,
            &dev_line_lengths,
            val_lbl,
            val_doc,
            &val_res,
            &val_base,
            0,
        )?;
        stage_e_validation_comparisons.push(FactorialCellMetricOutcome {
            cell: cfg.cell,
            model_id: cfg.candidate_id.clone(),
            nudge_ppm: cfg.operator_nudge_prob_ppm,
            comparison: cmp,
            matched_vocab: mvocab,
        });
    }
    let (stage_e_control_comparisons, stage_e_control_matched_vocab) =
        eval_controls(val_lbl, val_doc, &val_res, &val_base, 400, 20, 0)?;

    // -----------------------------------------------------------------------
    // Stage G: Exploratory Cross-Section Stress Test on HeldOut Q13
    // -----------------------------------------------------------------------
    let full_zl = catalog.normalize_witness(corpus_root, "W-ZL3B", "norm-eva-conservative-v1")?;
    let q13_doc = subset_doc_for_role_partial_aware(&full_zl, partition, PartitionRole::HeldOut)?
        .ok_or_else(|| VoynichError::Validation("missing HeldOut Q13 slice".into()))?
        .doc;
    let q13_res = compute_research_metrics(&q13_doc, catalog, 0, 20, 0)?;
    let q13_base = compute_witness_baseline(&q13_doc, &[2, 3])?;
    let q13_lbl = "HeldOut Q13 Biological (W-ZL3B@norm-eva-conservative-v1, Exploratory)";

    let mut stage_g_heldout_q13_comparisons = Vec::with_capacity(4);
    for cfg in selected_by_cell.values() {
        let (cmp, mvocab) = evaluate_m8d_config_against(
            cfg,
            &dev_line_lengths,
            q13_lbl,
            &q13_doc,
            &q13_res,
            &q13_base,
            0,
        )?;
        stage_g_heldout_q13_comparisons.push(FactorialCellMetricOutcome {
            cell: cfg.cell,
            model_id: cfg.candidate_id.clone(),
            nudge_ppm: cfg.operator_nudge_prob_ppm,
            comparison: cmp,
            matched_vocab: mvocab,
        });
    }
    let (stage_g_control_comparisons, stage_g_control_matched_vocab) =
        eval_controls(q13_lbl, &q13_doc, &q13_res, &q13_base, 400, 20, 0)?;

    // -----------------------------------------------------------------------
    // Stage H: Periodicity, Canonical Complexity, & Multi-Axis Sensitivity
    // -----------------------------------------------------------------------
    let mut stage_h_state_space_periodicity = Vec::new();
    for cfg in build_fixed_parameter_2x2_configs(&m8c_c4, 150_000) {
        stage_h_state_space_periodicity.push(analyze_state_space_and_periodicity(&cfg, 0)?);
    }
    for cfg in selected_by_cell.values() {
        stage_h_state_space_periodicity.push(analyze_state_space_and_periodicity(cfg, 0)?);
    }

    let mut stage_h_canonical_complexity = Vec::new();
    for cfg in selected_by_cell.values() {
        stage_h_canonical_complexity.push(m8d_canonical_complexity(cfg, &dev_line_lengths));
    }
    stage_h_canonical_complexity.extend(baseline_canonical_complexity(dev_doc, &n0, &n1, &n2, &h2));

    let full_it = catalog.normalize_witness(corpus_root, "W-IT2A", "norm-eva-conservative-v1")?;
    let it_q13 = subset_doc_for_role_partial_aware(&full_it, partition, PartitionRole::HeldOut)?
        .ok_or_else(|| VoynichError::Validation("missing W-IT2A HeldOut Q13 slice".into()))?
        .doc;
    let it_res = compute_research_metrics(&it_q13, catalog, 0, 20, 0)?;
    let it_base = compute_witness_baseline(&it_q13, &[2, 3])?;

    let full_vt = catalog.normalize_witness(corpus_root, "W-VT0E", "norm-eva-conservative-v1")?;
    let vt_q13 = subset_doc_for_role_partial_aware(&full_vt, partition, PartitionRole::HeldOut)?
        .ok_or_else(|| VoynichError::Validation("missing W-VT0E HeldOut Q13 slice".into()))?
        .doc;
    let vt_res = compute_research_metrics(&vt_q13, catalog, 0, 20, 0)?;
    let vt_base = compute_witness_baseline(&vt_q13, &[2, 3])?;

    let full_split =
        catalog.normalize_witness(corpus_root, "W-ZL3B", "norm-eva-split-uncertain-space-v1")?;
    let split_q13 =
        subset_doc_for_role_partial_aware(&full_split, partition, PartitionRole::HeldOut)?
            .ok_or_else(|| {
                VoynichError::Validation("missing W-ZL3B split HeldOut Q13 slice".into())
            })?
            .doc;
    let split_res = compute_research_metrics(&split_q13, catalog, 0, 20, 0)?;
    let split_base = compute_witness_baseline(&split_q13, &[2, 3])?;

    let sens_variants: [(
        &str,
        &str,
        &crate::metrics::WitnessResearchMetrics,
        &crate::baseline::WitnessBaselineMeasurement,
        usize,
        usize,
        u64,
    ); 6] = [
        (
            "witness",
            "W-IT2A (Independent Primary)",
            &it_res,
            &it_base,
            400,
            20,
            0,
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
            &split_res,
            &split_base,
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
    ];

    let mut stage_h_sensitivity_results = Vec::new();
    for (axis, vlabel, tres, tbase, lines_n, folios_n, s) in sens_variants {
        for cfg in selected_by_cell.values() {
            let mut gen = M8dWheelGenerator::new(cfg.clone(), s)?;
            let slice = gen.generate_corpus(&dev_line_lengths, lines_n, folios_n)?;
            let cmp = compare_model_against_target(
                &cfg.candidate_id,
                &cfg.config_digest()?,
                vlabel,
                &slice,
                tres,
                tbase,
            )?;
            stage_h_sensitivity_results.push(StageHSensitivityRow {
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

    let m8c_measurement_erratum_notes = vec![
        "TTR Sample-Size Bias Audit: M8C compared raw model TTR (~2,446-2,546 tokens) against unequal partition sizes Dev(3,541), Val(1,991), HeldOut Q13(5,936). Because TTR decreases strictly with N, M8C made H1 look close to Dev(0.423 vs 0.357) and biased comparisons against Q13(5,936). M8D reports fixed N=min and N=1991 prefix windows.".into(),
        "Serialized Size vs Formal MDL Erratum: M8C reported 407 JSON bytes (~24x < N2 9,664 B, ~52x < N1 21,268 B, ~53x < H2 21,742 B). Legacy JSON inflated N0 (3,541-element arrays), N2 (JSON syntax), and H2 (redundant decode_table), while H1 omitted dev_line_lengths cost. M8D provides fair length-prefixed binary canonical reconstructive byte counts including dev_line_lengths histogram.".into(),
        "M8C Narrative Parameter Erratum: M8C prose referred to H1-C4 steps as [1,2,3,0]; actual executed H1-C4-VOLVELLE-NUDGE15 config in generators.rs:678 is steps=[1,2,1,0], coupled_carry=false (correctly reflected in config digest d88c577f7b551ef223f1ecee805c7e6bbe1ed2addf169a6b7d1e9055e2bb1ee0).".into(),
        "Uncertainty & Bootstrap Note: M8C metric comparisons ran point estimates (bootstrap_replicates=0) and Pliny NH 20 Teubner 1906 XML carries Perseus metadata 'Unpublished electronic edition'; retained identically as external comparator.".into(),
    ];

    let interpretation_notes = vec![
        "Stage C isolates pure mechanism transitions (both nudge=150k and deterministic nudge=0); Stage D adds bounded Dev refitting.".into(),
        "Do NOT confuse stochastic PRNG nudges with historically attested mechanical hardware.".into(),
        "HeldOut Q13 remains an exploratory cross-section stress test; H3 hybrid hypothesis remains deferred.".into(),
    ];

    let mut report = M8dAblationReport {
        schema_version: ABLATION_REPORT_SCHEMA_VERSION.into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        experiment_lock_digest: lock_digest.clone(),
        hypothesis_registry_digest: hyp_digest.clone(),
        evaluation_mode: eval_mode,
        corpus_catalog_digest: catalog_digest.clone(),
        partition_digest: part_summary.partition_digest.clone(),
        latin_control_meta: latin_meta.clone(),
        stage_a_m8c_reproduction,
        stage_b_synthetic_tests,
        stage_c_fixed_ablation_nudge15: fixed_nudge15,
        stage_c_fixed_ablation_det0: fixed_det0,
        stage_c_factorial_effects,
        stage_d_refit_search_log,
        stage_d_selected_configs,
        stage_e_validation_comparisons,
        stage_e_control_comparisons,
        stage_e_control_matched_vocab,
        stage_f_frozen_model_digests,
        stage_g_heldout_q13_comparisons,
        stage_g_control_comparisons,
        stage_g_control_matched_vocab,
        stage_h_state_space_periodicity,
        stage_h_canonical_complexity,
        stage_h_sensitivity_results,
        h3_deferred_spec: H3DeferredSpec::default_m8c(),
        m8c_measurement_erratum_notes,
        interpretation_notes: interpretation_notes.clone(),
        outcome_classification: OutcomeClassification::Inconclusive,
        outcome_rationale: "Controlled 2x2 factorial ablation isolates main & interaction effects of single-ring stepping and line-boundary resets relative to M8C, preserving M8C nulls/H2 controls and deferred H3 on exploratory partitions; outcome classified Inconclusive.".into(),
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
    output_artifact_digests.insert("m8d_ablation_report".into(), rep_dig);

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
        known_limitations: interpretation_notes,
        volatile_metadata,
        deterministic_digest: None,
    }
    .with_deterministic_digest()?;

    Ok((report, manifest))
}

/// Independently re-execute and verify a stored M8D ablation report & manifest.
pub fn verify_m8d_ablation_bundle(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    partition: &PartitionManifest,
    corpus_root: &Path,
    stored_report: &M8dAblationReport,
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
        tool_command: Some("verify_m8d_ablation_bundle".into()),
    };

    let (fresh_report, fresh_manifest) =
        run_m8d_ablation_experiment(spec, catalog, hypotheses, partition, corpus_root, volatile)?;

    let fresh_r = fresh_report.verify_digest()?;
    if stored_r != fresh_r || stored_report != &fresh_report {
        return Err(VoynichError::IntegrityMismatch(format!(
            "M8D report mismatch on independent rerun: stored={stored_r}, recomputed={fresh_r}"
        )));
    }
    let fresh_m = fresh_manifest.verify_deterministic_digest()?;
    if stored_m != fresh_m
        || stored_manifest.input_source_digests != fresh_manifest.input_source_digests
        || stored_manifest.output_artifact_digests != fresh_manifest.output_artifact_digests
    {
        return Err(VoynichError::IntegrityMismatch(format!(
            "M8D manifest mismatch on independent rerun: stored={stored_m}, recomputed={fresh_m}"
        )));
    }
    Ok(())
}

/// Helper for computing canonical raw hash bytes when inspecting binary overhead.
pub fn hash_canonical_tag(tag: &[u8]) -> String {
    hash_bytes(tag)
}
