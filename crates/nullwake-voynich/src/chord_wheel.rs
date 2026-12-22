//! M9A: Chord-Wheel Grammar & Formal Mechanical Enumeration.
//!
//! Models Andy Funke's Hal Leonard Chord Wheel concept—concentric disks with a
//! fixed geometric aperture overlay mask exposing neighboring sectors—and
//! formally enumerates a bounded 36-device design space:
//! - **Tier 1 (`Tier1SingleMask`, 12 devices):** Exact 1-DOF chord wheel with a
//!   fixed base disk of `M ∈ {12, 16}` radially coupled `(prefix, core, suffix)`
//!   sectors ordered around a Circle-of-Fifths phonotactic similarity ring,
//!   read through a rotating aperture overlay mask (`W1Pair`, `W2Triad`, `W3Quad`).
//! - **Tier 2 (`Tier2DualDisk`, 12 devices):** 2-DOF windowed chord-volvelle
//!   pairing the coupled `(prefix, core)` base disk (`M ∈ {12, 16}`) with an
//!   independent rotating suffix disk (`S = 11` Dev suffixes) and the same
//!   aperture overlay masks + continuous or `LineAnchorMod4` twist rules.
//!
//! - **Tier 3 (`Tier3TripleDiskWindowed`, 12 devices):** 3-DOF windowed
//!   chord-volvelle pairing 3 independent Circle-of-Fifths-ordered concentric
//!   disks (`P ∈ {8, 10}`, `C ∈ {10, 11}`, `S = 9`, `720–990` combinations)
//!   read through the same fixed geometric aperture overlay masks, breaking
//!   the 1-DOF (`<= 64`) and 2-DOF (`<= 176`) vocabulary ceilings.
//!
//! Zero external crates, zero PRNG for token selection, zero Voynich-B prior
//! exposure, and zero edits to prior milestone modules.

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
use crate::baseline::compute_witness_baseline;
use crate::comparative::{
    compare_model_against_target, LatinControlMetadata, ModelTargetComparison,
};
use crate::corpus::{validate_corpus_on_disk, VoynichCorpusCatalog};
use crate::dose_response::{build_m8d1_dose_response_suite, DoseGenerator};
use crate::error::{Result, VoynichError};
use crate::eval_protocol::subset_doc_for_role_partial_aware;
use crate::generators::{
    build_generated_corpus_slice, dev_confirmed_tokens_and_line_lengths,
    fit_h1_wheel_candidates_on_dev, GeneratedCorpusSlice, H2VerboseCipherModel, N0IidSymbolModel,
    N1TokenShuffleModel, N2CharMarkovModel, SplitMix64,
};
use crate::held_out::validate_partition_against_corpus;
use crate::metrics::compute_research_metrics;
use crate::naibbe_hybrid::{
    encrypt_naibbe_stochastic, encrypt_naibbe_wheel_scheduled, normalize_naibbe_latin,
    CompactVolvelleCipherModel, NaibbeBigramCatalog, NaibbeCipherConfig, NaibbeTableSet,
    WheelNaibbeConfig,
};
use crate::normalize::NormalizedWitnessDocument;

pub const CHORD_WHEEL_REPORT_SCHEMA_VERSION: &str = "1.0.0";
pub const MAX_M9A_CANDIDATE_BUDGET: usize = 36;
pub const MIN_M9A_THEO_VOCAB_GATE: usize = 500;
pub const MIN_M9A_VAL_MATCHED_TTR_GATE_PPM: u64 = 250_000;
pub const MIN_M9A_CYCLE_LEN_GATE: usize = 100;
pub const M9A_TIER2_SUFFIX_DISK_LEN: usize = 11;

// ---------------------------------------------------------------------------
// 1. Formal Chord-Wheel Mechanical Grammar
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChordWheelTier {
    /// Exact 1-DOF Hal Leonard Chord Wheel: single base disk + 1 rotating aperture mask.
    Tier1SingleMask,
    /// 2-DOF windowed chord-volvelle: coupled `(prefix, core)` base disk + independent suffix disk.
    Tier2DualDisk,
    /// 3-DOF windowed chord-volvelle: 3 independent Circle-of-Fifths concentric disks + aperture mask.
    Tier3TripleDiskWindowed,
}

impl ChordWheelTier {
    pub fn short_label(self) -> &'static str {
        match self {
            Self::Tier1SingleMask => "T1-1DOF",
            Self::Tier2DualDisk => "T2-2DOF",
            Self::Tier3TripleDiskWindowed => "T3-3DOF",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApertureCutout {
    pub delta_base: usize,
    pub delta_suffix: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApertureWindowKind {
    /// 2 cutouts: `[(0, 0), (0, 1)]`
    W1Pair,
    /// 3 cutouts: `[(0, 0), (0, 1), (1, 0)]`
    W2Triad,
    /// 4 cutouts: `[(0, 0), (0, 1), (1, 0), (1, 1)]`
    W3Quad,
}

impl ApertureWindowKind {
    pub fn code(self) -> &'static str {
        match self {
            Self::W1Pair => "W1-PAIR",
            Self::W2Triad => "W2-TRIAD",
            Self::W3Quad => "W3-QUAD",
        }
    }

    pub fn cutouts(self) -> Vec<ApertureCutout> {
        match self {
            Self::W1Pair => vec![
                ApertureCutout {
                    delta_base: 0,
                    delta_suffix: 0,
                },
                ApertureCutout {
                    delta_base: 0,
                    delta_suffix: 1,
                },
            ],
            Self::W2Triad => vec![
                ApertureCutout {
                    delta_base: 0,
                    delta_suffix: 0,
                },
                ApertureCutout {
                    delta_base: 0,
                    delta_suffix: 1,
                },
                ApertureCutout {
                    delta_base: 1,
                    delta_suffix: 0,
                },
            ],
            Self::W3Quad => vec![
                ApertureCutout {
                    delta_base: 0,
                    delta_suffix: 0,
                },
                ApertureCutout {
                    delta_base: 0,
                    delta_suffix: 1,
                },
                ApertureCutout {
                    delta_base: 1,
                    delta_suffix: 0,
                },
                ApertureCutout {
                    delta_base: 1,
                    delta_suffix: 1,
                },
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum MaskAdvanceRule {
    /// Twist disks continuously after each full aperture window scan.
    ContinuousTwist {
        base_step: usize,
        suffix_step: usize,
        single_disk_period: usize,
    },
    /// Same continuous twist plus line-anchor reset every 4th line start (`line_idx % 4 == 0`).
    LineAnchorMod4 {
        base_step: usize,
        suffix_step: usize,
        single_disk_period: usize,
    },
}

impl MaskAdvanceRule {
    pub fn short_code(self) -> &'static str {
        match self {
            Self::ContinuousTwist { .. } => "CONT",
            Self::LineAnchorMod4 { .. } => "ANCH4",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChordWheelSpec {
    pub candidate_id: String,
    pub model_version: String,
    pub tier: ChordWheelTier,
    pub base_prefix: Vec<String>,
    pub base_core: Vec<String>,
    /// In `Tier1SingleMask`, coupled 1-to-1 with `base_prefix`/`base_core` (`len == M`).
    /// In `Tier2DualDisk`, independent rotating suffix disk (`len == S = 11`).
    pub suffix_track: Vec<String>,
    pub window_kind: ApertureWindowKind,
    pub cutouts: Vec<ApertureCutout>,
    pub advance_rule: MaskAdvanceRule,
    pub fallback_tokens_per_line: usize,
    pub grammar_note: String,
}

fn is_valid_eva_slot_allow_empty(slot: &str) -> bool {
    slot.len() <= 4 && slot.chars().all(|c| c.is_ascii_lowercase() || c == '\'')
}

impl ChordWheelSpec {
    pub fn validate_budget(&self) -> Result<()> {
        if self.candidate_id.trim().is_empty() {
            return Err(VoynichError::Validation(
                "ChordWheelSpec candidate_id cannot be empty".into(),
            ));
        }
        let m = self.base_core.len();
        if m == 0
            || (self.tier != ChordWheelTier::Tier3TripleDiskWindowed && self.base_prefix.len() != m)
        {
            return Err(VoynichError::Validation(format!(
                "ChordWheel '{}' requires non-empty equal base_prefix/base_core lengths for T1/T2",
                self.candidate_id
            )));
        }
        if self.tier == ChordWheelTier::Tier3TripleDiskWindowed && self.base_prefix.is_empty() {
            return Err(VoynichError::Validation(format!(
                "Tier3TripleDiskWindowed '{}' base_prefix cannot be empty",
                self.candidate_id
            )));
        }
        if self.suffix_track.is_empty() {
            return Err(VoynichError::Validation(format!(
                "ChordWheel '{}' suffix_track cannot be empty",
                self.candidate_id
            )));
        }
        if self.cutouts.is_empty() || self.cutouts.len() > 4 {
            return Err(VoynichError::Validation(format!(
                "ChordWheel '{}' cutouts must have length 1..=4",
                self.candidate_id
            )));
        }
        let total_slots = self.base_prefix.len() + self.base_core.len() + self.suffix_track.len();
        match self.tier {
            ChordWheelTier::Tier1SingleMask => {
                if self.suffix_track.len() != m {
                    return Err(VoynichError::Validation(format!(
                        "Tier1SingleMask '{}' requires suffix_track.len() == base_core.len()",
                        self.candidate_id
                    )));
                }
                if total_slots > 48 {
                    return Err(VoynichError::Validation(format!(
                        "Tier1SingleMask '{}' total_slots={total_slots} exceeds cap 48",
                        self.candidate_id
                    )));
                }
            }
            ChordWheelTier::Tier2DualDisk => {
                if total_slots > 44 {
                    return Err(VoynichError::Validation(format!(
                        "Tier2DualDisk '{}' total_slots={total_slots} exceeds cap 44",
                        self.candidate_id
                    )));
                }
            }
            ChordWheelTier::Tier3TripleDiskWindowed => {
                if total_slots > 44 {
                    return Err(VoynichError::Validation(format!(
                        "Tier3TripleDiskWindowed '{}' total_slots={total_slots} exceeds cap 44",
                        self.candidate_id
                    )));
                }
            }
        }
        for s in self
            .base_prefix
            .iter()
            .chain(self.base_core.iter())
            .chain(self.suffix_track.iter())
        {
            if !is_valid_eva_slot_allow_empty(s) {
                return Err(VoynichError::Validation(format!(
                    "ChordWheel '{}' invalid EVA slot '{s}'",
                    self.candidate_id
                )));
            }
        }
        if self.tier != ChordWheelTier::Tier3TripleDiskWindowed {
            for (i, c) in self.base_core.iter().enumerate() {
                if c.is_empty() && self.base_prefix[i].is_empty() {
                    return Err(VoynichError::Validation(format!(
                        "ChordWheel '{}' sector {i} has empty prefix and core",
                        self.candidate_id
                    )));
                }
            }
        } else if self.base_core.iter().any(|c| c.is_empty()) {
            return Err(VoynichError::Validation(format!(
                "Tier3TripleDiskWindowed '{}' base_core slots must be non-empty",
                self.candidate_id
            )));
        }
        Ok(())
    }

    pub fn config_digest(&self) -> Result<String> {
        Ok(hash_json(self)?)
    }

    pub fn distinct_producible_tokens_theoretical(&self) -> usize {
        let m = self.base_core.len();
        let s_len = self.suffix_track.len();
        let mut set = BTreeSet::new();
        match self.tier {
            ChordWheelTier::Tier1SingleMask => {
                for b in 0..m {
                    for cut in &self.cutouts {
                        let bi = (b + cut.delta_base) % m;
                        let si = (b + cut.delta_suffix) % s_len;
                        let tok = format!(
                            "{}{}{}",
                            self.base_prefix[bi], self.base_core[bi], self.suffix_track[si]
                        );
                        if !tok.is_empty() {
                            set.insert(tok);
                        }
                    }
                }
            }
            ChordWheelTier::Tier2DualDisk => {
                for b in 0..m {
                    for s in 0..s_len {
                        let tok = format!(
                            "{}{}{}",
                            self.base_prefix[b], self.base_core[b], self.suffix_track[s]
                        );
                        if !tok.is_empty() {
                            set.insert(tok);
                        }
                    }
                }
            }
            ChordWheelTier::Tier3TripleDiskWindowed => {
                for p in &self.base_prefix {
                    for c in &self.base_core {
                        for s in &self.suffix_track {
                            let tok = format!("{p}{c}{s}");
                            if !tok.is_empty() {
                                set.insert(tok);
                            }
                        }
                    }
                }
            }
        }
        set.len()
    }

    /// Compact canonical binary representation bytes (coupled sectors + suffix track + mask + rule + line hist).
    pub fn generator_description_bytes(&self, dev_line_lengths: &[usize]) -> usize {
        let p_b: usize = self.base_prefix.iter().map(|s| 1 + s.len()).sum();
        let c_b: usize = self.base_core.iter().map(|s| 1 + s.len()).sum();
        let s_b: usize = self.suffix_track.iter().map(|s| 1 + s.len()).sum();
        let cut_b = 1 + self.cutouts.len() * 2;
        let rule_b = match self.advance_rule {
            MaskAdvanceRule::ContinuousTwist { .. } => 4,
            MaskAdvanceRule::LineAnchorMod4 { .. } => 5,
        };
        let mut h: BTreeMap<usize, u32> = BTreeMap::new();
        for &l in dev_line_lengths {
            *h.entry(l).or_insert(0) += 1;
        }
        let hist_b = 2 + h.len() * 5;
        4 + p_b + c_b + s_b + cut_b + rule_b + hist_b
    }

    pub fn adjustable_parameter_count(&self) -> usize {
        let slots = self.base_prefix.len() + self.base_core.len() + self.suffix_track.len();
        let cutouts_p = self.cutouts.len() * 2;
        let rule_p = match self.advance_rule {
            MaskAdvanceRule::ContinuousTwist { .. } => 3,
            MaskAdvanceRule::LineAnchorMod4 { .. } => 4,
        };
        slots + cutouts_p + rule_p
    }
}

// ---------------------------------------------------------------------------
// 2. Strictly Dev-Fitted Coupled Base Disk Builder (Circle-of-Fifths Order)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoupledDisks {
    pub base_prefix: Vec<String>,
    pub base_core: Vec<String>,
    pub coupled_suffix: Vec<String>,
    pub independent_suffix_disk: Vec<String>,
}

fn decompose_dev_token(tok: &str) -> (String, String, String) {
    let chars: Vec<char> = tok.chars().collect();
    let n = chars.len();
    if n <= 2 {
        ("".into(), tok.to_string(), "".into())
    } else if n == 3 {
        (
            chars[..1].iter().collect(),
            chars[1..2].iter().collect(),
            chars[2..3].iter().collect(),
        )
    } else if n <= 5 {
        (
            chars[..1].iter().collect(),
            chars[1..n - 2].iter().collect(),
            chars[n - 2..].iter().collect(),
        )
    } else {
        (
            chars[..2].iter().collect(),
            chars[2..n - 2].iter().take(2).collect(),
            chars[n - 2..].iter().collect(),
        )
    }
}

fn sector_similarity(a: &(String, String), b: &(String, String)) -> usize {
    let sa = format!("{}{}", a.0, a.1);
    let sb = format!("{}{}", b.0, b.1);
    let bigrams = |s: &str| -> BTreeSet<(char, char)> {
        let cs: Vec<char> = s.chars().collect();
        let mut set = BTreeSet::new();
        for w in cs.windows(2) {
            set.insert((w[0], w[1]));
        }
        set
    };
    let mut score = bigrams(&sa).intersection(&bigrams(&sb)).count() * 2;
    if !a.0.is_empty() && a.0 == b.0 {
        score += 3;
    }
    if a.1 == b.1 {
        score += 3;
    }
    score
}

/// Build `M` Circle-of-Fifths-ordered coupled `(prefix, core)` sectors (each paired with
/// its top co-occurring suffix for Tier 1) plus an independent `S = 11` suffix disk for Tier 2,
/// strictly from Development confirmed tokens.
pub fn fit_coupled_chord_disks_on_dev(
    dev_doc: &NormalizedWitnessDocument,
    sector_count: usize,
) -> Result<CoupledDisks> {
    let (tokens, _) = dev_confirmed_tokens_and_line_lengths(dev_doc);
    let mut pc_counts: BTreeMap<(String, String), u64> = BTreeMap::new();
    let mut pc_suff_counts: BTreeMap<(String, String), BTreeMap<String, u64>> = BTreeMap::new();
    let mut global_suff_counts: BTreeMap<String, u64> = BTreeMap::new();

    for t in &tokens {
        let (p, c, s) = decompose_dev_token(t);
        if !is_valid_eva_slot_allow_empty(&p)
            || !is_valid_eva_slot_allow_empty(&c)
            || !is_valid_eva_slot_allow_empty(&s)
            || (p.is_empty() && c.is_empty())
        {
            continue;
        }
        let key = (p, c);
        *pc_counts.entry(key.clone()).or_insert(0) += 1;
        *pc_suff_counts
            .entry(key)
            .or_default()
            .entry(s.clone())
            .or_insert(0) += 1;
        *global_suff_counts.entry(s).or_insert(0) += 1;
    }

    let mut ranked_pc: Vec<((String, String), u64)> = pc_counts.into_iter().collect();
    ranked_pc.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if ranked_pc.len() < sector_count {
        return Err(VoynichError::Validation(format!(
            "Dev corpus has only {} coupled (prefix, core) sectors; need {sector_count}",
            ranked_pc.len()
        )));
    }
    let selected_raw: Vec<(String, String)> = ranked_pc
        .into_iter()
        .take(sector_count)
        .map(|(k, _)| k)
        .collect();

    // Circle-of-Fifths greedy ordering starting at #1 most frequent Dev sector.
    let mut ordered: Vec<(String, String)> = Vec::with_capacity(sector_count);
    let mut remaining = selected_raw;
    ordered.push(remaining.remove(0));
    while !remaining.is_empty() {
        let prev = ordered.last().unwrap();
        let mut best_idx = 0usize;
        let mut best_key = (0usize, &remaining[0]);
        for (idx, cand) in remaining.iter().enumerate() {
            let sim = sector_similarity(prev, cand);
            if idx == 0 || sim > best_key.0 || (sim == best_key.0 && cand < best_key.1) {
                best_idx = idx;
                best_key = (sim, cand);
            }
        }
        ordered.push(remaining.remove(best_idx));
    }

    let mut base_prefix = Vec::with_capacity(sector_count);
    let mut base_core = Vec::with_capacity(sector_count);
    let mut coupled_suffix = Vec::with_capacity(sector_count);
    for pair in &ordered {
        let smap = &pc_suff_counts[pair];
        let mut sv: Vec<(&String, &u64)> = smap.iter().collect();
        sv.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        base_prefix.push(pair.0.clone());
        base_core.push(pair.1.clone());
        coupled_suffix.push(sv[0].0.clone());
    }

    let mut ranked_suffs: Vec<(String, u64)> = global_suff_counts.into_iter().collect();
    ranked_suffs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if ranked_suffs.len() < M9A_TIER2_SUFFIX_DISK_LEN {
        return Err(VoynichError::Validation(format!(
            "Dev corpus has only {} suffixes; need {M9A_TIER2_SUFFIX_DISK_LEN}",
            ranked_suffs.len()
        )));
    }
    let independent_suffix_disk: Vec<String> = ranked_suffs
        .into_iter()
        .take(M9A_TIER2_SUFFIX_DISK_LEN)
        .map(|(s, _)| s)
        .collect();

    Ok(CoupledDisks {
        base_prefix,
        base_core,
        coupled_suffix,
        independent_suffix_disk,
    })
}

fn order_strings_circle_of_fifths(mut items: Vec<String>) -> Vec<String> {
    if items.len() <= 2 {
        return items;
    }
    let bigrams = |s: &str| -> BTreeSet<(char, char)> {
        let cs: Vec<char> = s.chars().collect();
        cs.windows(2).map(|w| (w[0], w[1])).collect()
    };
    let sim = |a: &str, b: &str| -> usize {
        let mut sc = bigrams(a).intersection(&bigrams(b)).count() * 2;
        if a.chars().next() == b.chars().next() && !a.is_empty() {
            sc += 2;
        }
        if a.chars().last() == b.chars().last() && !a.is_empty() {
            sc += 2;
        }
        sc
    };
    let mut ordered = Vec::with_capacity(items.len());
    ordered.push(items.remove(0));
    while !items.is_empty() {
        let prev = ordered.last().unwrap();
        let mut best_idx = 0usize;
        let mut best_sc = 0usize;
        for (idx, cand) in items.iter().enumerate() {
            let sc = sim(prev, cand);
            if idx == 0 || sc > best_sc || (sc == best_sc && cand < &items[best_idx]) {
                best_idx = idx;
                best_sc = sc;
            }
        }
        ordered.push(items.remove(best_idx));
    }
    ordered
}

/// Build 3 independent Circle-of-Fifths-ordered concentric disks `(prefix, core, suffix)`
/// strictly from Development confirmed tokens (using the same decomposition as M8C/M8D.1).
pub fn fit_tier3_circle_rings_on_dev(
    dev_doc: &NormalizedWitnessDocument,
    p_len: usize,
    c_len: usize,
    s_len: usize,
) -> Result<(Vec<String>, Vec<String>, Vec<String>)> {
    let (tokens, _) = dev_confirmed_tokens_and_line_lengths(dev_doc);
    let mut pref_counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut core_counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut suff_counts: BTreeMap<String, u64> = BTreeMap::new();

    for t in &tokens {
        let chars: Vec<char> = t.chars().collect();
        if chars.is_empty() {
            continue;
        }
        let plen = if chars.len() >= 4 { 2 } else { 1 };
        let slen = if chars.len() >= 4 { 2 } else { 1 };
        let pref: String = chars[..plen].iter().collect();
        *pref_counts.entry(pref).or_insert(0) += 1;
        let core: String = if chars.len() > plen + slen {
            chars[plen..chars.len() - slen].iter().take(2).collect()
        } else {
            chars.iter().take(2).collect()
        };
        if !core.is_empty() {
            *core_counts.entry(core).or_insert(0) += 1;
        }
        let suff: String = chars[chars.len() - slen..].iter().collect();
        *suff_counts.entry(suff).or_insert(0) += 1;
    }

    let top_n = |m: BTreeMap<String, u64>, n: usize| -> Vec<String> {
        let mut v: Vec<(String, u64)> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.into_iter().take(n).map(|(k, _)| k).collect()
    };

    let prefs = order_strings_circle_of_fifths(top_n(pref_counts, p_len));
    let cores = order_strings_circle_of_fifths(top_n(core_counts, c_len));
    let suffs = order_strings_circle_of_fifths(top_n(suff_counts, s_len));
    if prefs.len() < p_len || cores.len() < c_len || suffs.len() < s_len {
        return Err(VoynichError::Validation(
            "Dev corpus insufficient for Tier-3 concentric disks".into(),
        ));
    }
    Ok((prefs, cores, suffs))
}

// ---------------------------------------------------------------------------
// 3. Bounded Preregistered 36-Device Enumeration (T1 + T2 + T3)
// ---------------------------------------------------------------------------

pub fn enumerate_m9a_chord_wheel_suite(
    dev_doc: &NormalizedWitnessDocument,
) -> Result<Vec<ChordWheelSpec>> {
    let mut suite = Vec::with_capacity(MAX_M9A_CANDIDATE_BUDGET);
    let d12 = fit_coupled_chord_disks_on_dev(dev_doc, 12)?;
    let d16 = fit_coupled_chord_disks_on_dev(dev_doc, 16)?;

    let windows = [
        ApertureWindowKind::W1Pair,
        ApertureWindowKind::W2Triad,
        ApertureWindowKind::W3Quad,
    ];

    // 12 Tier-1 single-mask Chord Wheels
    for (m, disks) in [(12usize, &d12), (16usize, &d16)] {
        for wk in windows {
            for rule in [
                MaskAdvanceRule::ContinuousTwist {
                    base_step: 1,
                    suffix_step: 0,
                    single_disk_period: 0,
                },
                MaskAdvanceRule::LineAnchorMod4 {
                    base_step: 1,
                    suffix_step: 0,
                    single_disk_period: 0,
                },
            ] {
                let spec = ChordWheelSpec {
                    candidate_id: format!("M9A-T1-M{m}-{}-{}", wk.code(), rule.short_code()),
                    model_version: "1.0.0".into(),
                    tier: ChordWheelTier::Tier1SingleMask,
                    base_prefix: disks.base_prefix.clone(),
                    base_core: disks.base_core.clone(),
                    suffix_track: disks.coupled_suffix.clone(),
                    window_kind: wk,
                    cutouts: wk.cutouts(),
                    advance_rule: rule,
                    fallback_tokens_per_line: 8,
                    grammar_note: format!(
                        "1-DOF Chord Wheel: {m} Circle-of-Fifths coupled sectors through {} overlay mask ({}).",
                        wk.code(),
                        rule.short_code()
                    ),
                };
                spec.validate_budget()?;
                suite.push(spec);
            }
        }
    }

    // 12 Tier-2 dual-disk windowed Chord Wheels
    for (m, disks) in [(12usize, &d12), (16usize, &d16)] {
        for wk in windows {
            for rule in [
                MaskAdvanceRule::ContinuousTwist {
                    base_step: 1,
                    suffix_step: 3,
                    single_disk_period: 4,
                },
                MaskAdvanceRule::LineAnchorMod4 {
                    base_step: 1,
                    suffix_step: 3,
                    single_disk_period: 4,
                },
            ] {
                let spec = ChordWheelSpec {
                    candidate_id: format!("M9A-T2-M{m}-{}-{}", wk.code(), rule.short_code()),
                    model_version: "1.0.0".into(),
                    tier: ChordWheelTier::Tier2DualDisk,
                    base_prefix: disks.base_prefix.clone(),
                    base_core: disks.base_core.clone(),
                    suffix_track: disks.independent_suffix_disk.clone(),
                    window_kind: wk,
                    cutouts: wk.cutouts(),
                    advance_rule: rule,
                    fallback_tokens_per_line: 8,
                    grammar_note: format!(
                        "2-DOF Windowed Chord-Volvelle: {m} coupled (prefix, core) sectors + 11-slot suffix disk through {} mask ({}).",
                        wk.code(),
                        rule.short_code()
                    ),
                };
                spec.validate_budget()?;
                suite.push(spec);
            }
        }
    }

    // 12 Tier-3 triple-disk windowed Chord-Volvelles (breaks T1/T2 vocab ceilings)
    let (p8, c10, s9_a) = fit_tier3_circle_rings_on_dev(dev_doc, 8, 10, 9)?;
    let (p10, c11, s9_b) = fit_tier3_circle_rings_on_dev(dev_doc, 10, 11, 9)?;
    for (label, ps, cs, ss) in [("G720", &p8, &c10, &s9_a), ("G990", &p10, &c11, &s9_b)] {
        for wk in windows {
            for rule in [
                MaskAdvanceRule::ContinuousTwist {
                    base_step: 1,
                    suffix_step: 1,
                    single_disk_period: 8,
                },
                MaskAdvanceRule::LineAnchorMod4 {
                    base_step: 1,
                    suffix_step: 1,
                    single_disk_period: 8,
                },
            ] {
                let spec = ChordWheelSpec {
                    candidate_id: format!("M9A-T3-{label}-{}-{}", wk.code(), rule.short_code()),
                    model_version: "1.0.0".into(),
                    tier: ChordWheelTier::Tier3TripleDiskWindowed,
                    base_prefix: ps.clone(),
                    base_core: cs.clone(),
                    suffix_track: ss.clone(),
                    window_kind: wk,
                    cutouts: wk.cutouts(),
                    advance_rule: rule,
                    fallback_tokens_per_line: 8,
                    grammar_note: format!(
                        "3-DOF Windowed Chord-Volvelle ({}x{}x{} = {label}): 3 Circle-of-Fifths concentric disks through {} mask ({}).",
                        ps.len(),
                        cs.len(),
                        ss.len(),
                        wk.code(),
                        rule.short_code()
                    ),
                };
                spec.validate_budget()?;
                suite.push(spec);
            }
        }
    }

    if suite.len() != MAX_M9A_CANDIDATE_BUDGET {
        return Err(VoynichError::Validation(format!(
            "M9A enumeration produced {} configs; expected {MAX_M9A_CANDIDATE_BUDGET}",
            suite.len()
        )));
    }
    Ok(suite)
}

// ---------------------------------------------------------------------------
// 4. Deterministic Generator & Exact State-Space / Vocabulary-Ceiling Audit
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ChordWheelGenerator {
    pub spec: ChordWheelSpec,
    base_idx: usize,
    core_idx: usize,
    suff_idx: usize,
    cutout_idx: usize,
    window_count: usize,
    rng: SplitMix64,
}

impl ChordWheelGenerator {
    pub fn new(spec: ChordWheelSpec, seed: u64) -> Result<Self> {
        spec.validate_budget()?;
        let mut rng = SplitMix64::new(seed);
        let p_len = spec.base_prefix.len();
        let c_len = spec.base_core.len();
        let s_len = spec.suffix_track.len();
        let (base_idx, core_idx, suff_idx) = match spec.tier {
            ChordWheelTier::Tier1SingleMask => {
                let b = rng.next_index(c_len);
                (b, b, b)
            }
            ChordWheelTier::Tier2DualDisk => {
                let b = rng.next_index(c_len);
                let s = rng.next_index(s_len);
                (b, b, s)
            }
            ChordWheelTier::Tier3TripleDiskWindowed => (
                rng.next_index(p_len),
                rng.next_index(c_len),
                rng.next_index(s_len),
            ),
        };
        Ok(Self {
            spec,
            base_idx,
            core_idx,
            suff_idx,
            cutout_idx: 0,
            window_count: 0,
            rng,
        })
    }

    fn apply_twist(&mut self) {
        let p_len = self.spec.base_prefix.len();
        let c_len = self.spec.base_core.len();
        let s_len = self.spec.suffix_track.len();
        let (b_step, s_step, single_p) = match self.spec.advance_rule {
            MaskAdvanceRule::ContinuousTwist {
                base_step,
                suffix_step,
                single_disk_period,
            }
            | MaskAdvanceRule::LineAnchorMod4 {
                base_step,
                suffix_step,
                single_disk_period,
            } => (base_step, suffix_step, single_disk_period),
        };
        match self.spec.tier {
            ChordWheelTier::Tier1SingleMask => {
                self.base_idx = (self.base_idx + b_step) % c_len;
                self.core_idx = self.base_idx;
                self.suff_idx = self.base_idx;
            }
            ChordWheelTier::Tier2DualDisk => {
                if single_p > 0 && self.window_count.is_multiple_of(single_p) {
                    self.suff_idx = (self.suff_idx + 1) % s_len;
                } else {
                    self.base_idx = (self.base_idx + b_step) % c_len;
                    self.core_idx = self.base_idx;
                    self.suff_idx = (self.suff_idx + s_step) % s_len;
                }
            }
            ChordWheelTier::Tier3TripleDiskWindowed => {
                if single_p > 0 && self.window_count.is_multiple_of(single_p) {
                    self.suff_idx = (self.suff_idx + 1) % s_len;
                } else {
                    self.base_idx = (self.base_idx + b_step) % p_len;
                    self.core_idx = (self.core_idx + 2) % c_len;
                    self.suff_idx = (self.suff_idx + s_step) % s_len;
                }
            }
        }
        self.window_count += 1;
    }

    pub fn next_token(&mut self, pos_in_line: usize, line_idx: usize) -> String {
        let p_len = self.spec.base_prefix.len();
        let c_len = self.spec.base_core.len();
        let s_len = self.spec.suffix_track.len();
        if pos_in_line == 0
            && matches!(
                self.spec.advance_rule,
                MaskAdvanceRule::LineAnchorMod4 { .. }
            )
            && line_idx.is_multiple_of(4)
        {
            self.base_idx = 0;
            match self.spec.tier {
                ChordWheelTier::Tier1SingleMask => {
                    self.core_idx = 0;
                    self.suff_idx = 0;
                    self.cutout_idx = (line_idx / 4) % self.spec.cutouts.len();
                }
                ChordWheelTier::Tier2DualDisk => {
                    self.core_idx = 0;
                    self.suff_idx = (self.suff_idx + 1) % s_len;
                    self.cutout_idx = 0;
                }
                ChordWheelTier::Tier3TripleDiskWindowed => {
                    self.core_idx = (self.core_idx + 1) % c_len;
                    self.cutout_idx = 0;
                }
            }
        }

        let cut = self.spec.cutouts[self.cutout_idx];
        let mut tok = match self.spec.tier {
            ChordWheelTier::Tier1SingleMask => {
                let bi = (self.base_idx + cut.delta_base) % c_len;
                let si = (self.base_idx + cut.delta_suffix) % s_len;
                format!(
                    "{}{}{}",
                    self.spec.base_prefix[bi], self.spec.base_core[bi], self.spec.suffix_track[si]
                )
            }
            ChordWheelTier::Tier2DualDisk => {
                let bi = (self.base_idx + cut.delta_base) % c_len;
                let si = (self.suff_idx + cut.delta_suffix) % s_len;
                format!(
                    "{}{}{}",
                    self.spec.base_prefix[bi], self.spec.base_core[bi], self.spec.suffix_track[si]
                )
            }
            ChordWheelTier::Tier3TripleDiskWindowed => {
                let pi = (self.base_idx + cut.delta_base) % p_len;
                let ci = self.core_idx;
                let si = (self.suff_idx + cut.delta_suffix) % s_len;
                format!(
                    "{}{}{}",
                    self.spec.base_prefix[pi], self.spec.base_core[ci], self.spec.suffix_track[si]
                )
            }
        };
        if tok.is_empty() {
            tok.push('o');
        }

        self.cutout_idx += 1;
        if self.cutout_idx >= self.spec.cutouts.len() {
            self.cutout_idx = 0;
            self.apply_twist();
        }
        tok
    }

    pub fn state_tuple(&self) -> (usize, usize, usize, usize, usize) {
        let single_mod = match self.spec.advance_rule {
            MaskAdvanceRule::ContinuousTwist {
                single_disk_period, ..
            }
            | MaskAdvanceRule::LineAnchorMod4 {
                single_disk_period, ..
            } => {
                if single_disk_period > 0 {
                    self.window_count % single_disk_period
                } else {
                    0
                }
            }
        };
        (
            self.base_idx,
            self.core_idx,
            self.suff_idx,
            self.cutout_idx,
            single_mod,
        )
    }

    pub fn generate_corpus(
        &mut self,
        dev_line_lengths: &[usize],
        total_lines: usize,
        folios_count: usize,
    ) -> Result<GeneratedCorpusSlice> {
        let mut lines = Vec::with_capacity(total_lines);
        for line_idx in 0..total_lines {
            let llen = if dev_line_lengths.is_empty() {
                self.spec.fallback_tokens_per_line.max(1)
            } else {
                dev_line_lengths[self.rng.next_index(dev_line_lengths.len())].max(1)
            };
            let mut toks = Vec::with_capacity(llen);
            for pos in 0..llen {
                toks.push(self.next_token(pos, line_idx));
            }
            lines.push(toks);
        }
        build_generated_corpus_slice(&self.spec.candidate_id, &lines, folios_count)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChordWheelStateSpaceRecord {
    pub candidate_id: String,
    pub tier: ChordWheelTier,
    pub window_kind: ApertureWindowKind,
    pub base_sectors: usize,
    pub suffix_slots: usize,
    pub total_slots: usize,
    pub distinct_producible_tokens_theoretical: usize,
    pub empirically_visited_states_2500: usize,
    pub distinct_tokens_at_2500: usize,
    pub exact_cycle_length: usize,
    pub short_cycle_detected: bool,
    pub passes_state_space_gate: bool,
    pub gate_note: String,
}

pub fn analyze_chord_wheel_state_space(
    spec: &ChordWheelSpec,
    seed: u64,
) -> Result<ChordWheelStateSpaceRecord> {
    let theo_toks = spec.distinct_producible_tokens_theoretical();
    let total_slots = spec.base_prefix.len() + spec.base_core.len() + spec.suffix_track.len();
    let line_len = 8usize;
    let line_mod = match spec.advance_rule {
        MaskAdvanceRule::ContinuousTwist { .. } => 1usize,
        MaskAdvanceRule::LineAnchorMod4 { .. } => 4usize,
    };

    // Exact cycle detection over fixed 8-token lines.
    type CycleKey = ((usize, usize, usize, usize, usize), usize, usize);
    let mut g_cyc = ChordWheelGenerator::new(spec.clone(), seed)?;
    let mut seen: BTreeMap<CycleKey, usize> = BTreeMap::new();
    let mut exact_cycle_length = 0usize;
    for step in 0..60_000usize {
        let line_idx = step / line_len;
        let pos = step % line_len;
        let key = (g_cyc.state_tuple(), pos, line_idx % line_mod);
        if let Some(&first) = seen.get(&key) {
            exact_cycle_length = step - first;
            break;
        }
        seen.insert(key, step);
        let _ = g_cyc.next_token(pos, line_idx);
    }

    // Empirical 2,500-token run
    let mut g_emp = ChordWheelGenerator::new(spec.clone(), seed)?;
    let mut visited_states = BTreeSet::new();
    let mut visited_toks = BTreeSet::new();
    for step in 0..2500usize {
        visited_states.insert((
            g_emp.base_idx,
            g_emp.core_idx,
            g_emp.suff_idx,
            g_emp.cutout_idx,
        ));
        visited_toks.insert(g_emp.next_token(step % line_len, step / line_len));
    }

    let short_cycle = exact_cycle_length > 0 && exact_cycle_length < MIN_M9A_CYCLE_LEN_GATE;
    let passes = theo_toks >= MIN_M9A_THEO_VOCAB_GATE && !short_cycle;
    let gate_note = if passes {
        format!(
            "Pass: theo_toks={theo_toks} >= {MIN_M9A_THEO_VOCAB_GATE}, cycle={exact_cycle_length}"
        )
    } else {
        format!("Fail: theo_toks={theo_toks} (min {MIN_M9A_THEO_VOCAB_GATE}), cycle={exact_cycle_length}, short_cycle={short_cycle}")
    };

    Ok(ChordWheelStateSpaceRecord {
        candidate_id: spec.candidate_id.clone(),
        tier: spec.tier,
        window_kind: spec.window_kind,
        base_sectors: spec.base_core.len(),
        suffix_slots: spec.suffix_track.len(),
        total_slots,
        distinct_producible_tokens_theoretical: theo_toks,
        empirically_visited_states_2500: visited_states.len(),
        distinct_tokens_at_2500: visited_toks.len(),
        exact_cycle_length,
        short_cycle_detected: short_cycle,
        passes_state_space_gate: passes,
        gate_note,
    })
}

// ---------------------------------------------------------------------------
// 5. Locked Protocol Helpers (CASE-002-HYP-M9A-V5, exp-m9a-chord-wheel-enum-v1)
// ---------------------------------------------------------------------------

pub fn default_m9a_hypothesis_registry() -> Result<HypothesisRegistry> {
    let cid = CaseId::new("CASE-002-VOYNICH")?;
    let ts = "2026-12-22T20:50:00Z";
    let mut reg = HypothesisRegistry::new(
        cid.clone(),
        "CASE-002-HYP-M9A-V5",
        "CASE-002 M9A Chord-Wheel Grammar & Formal Mechanical Enumeration",
        "Tests Andy Funke's Hal Leonard 1-DOF Chord Wheel concept alongside 2-DOF windowed chord-volvelles against M8D.1, H3-C, Naibbe, and N0/N1/N2 references.",
        "Revises CASE-002-HYP-M9B-V4. Local SHA-256 digest only; M8B Q13 remains previously observed exploratory data.",
    );

    let entries = vec![
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H1-MECHANICAL-GENERATION".into(),
            case_id: cid.clone(),
            title: "H1: Mechanical or algorithmic generation".into(),
            description: "Compact deterministic disks/volvelles generating Voynich-like text without semantic plaintext.".into(),
            mechanism_family: "mechanical_or_algorithmic_generation".into(),
            assumptions: vec!["Zero PRNG, zero external plaintext, zero word dictionaries.".into()],
            measurable_predictions: vec![PredictionSpec::NotYetSpecified {
                reason: "Evaluated via bounded 36-device 3-tier Chord-Wheel enumeration.".into(),
            }],
            potential_falsifiers: vec!["No enumerated device reaches competitive Q13 fit without collapsing vocabulary.".into()],
            required_evidence: vec!["36-device Dev/Val enumeration + Q13 reference comparisons".into()],
            known_limitations: vec!["Statistical resemblance never establishes historical authorship.".into()],
            registration_version: "5.0.0".into(),
            registered_at_utc: ts.into(),
            revises: Some("CASE-002-HYP-M9B-V4".into()),
            revision_reason: Some("Expanded with formal Chord-Wheel grammar".into()),
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H1-M9A-A-DOF-VOCAB-CEILING".into(),
            case_id: cid.clone(),
            title: "H1-M9A-A: DOF Vocabulary-Ceiling Theorem (1-DOF & 2-DOF)".into(),
            description: "Both 1-DOF single-mask Chord Wheels (<= M*K <= 64 distinct types) and 2-DOF coupled-disk Chord Wheels (<= M*S <= 176 distinct types) are mathematically capped below Voynichese TTR@1991 (~328k-517k ppm, requiring >= 498 distinct types at 250k gate).".into(),
            mechanism_family: "dof_vocabulary_ceiling".into(),
            assumptions: vec!["Coupling (prefix, core) onto one disk reduces multiplicative combinations from P*C*S to M*S.".into()],
            measurable_predictions: vec![PredictionSpec::Specified {
                prediction_id: "P-M9A-A".into(),
                target_measurement: "distinct_producible_tokens_theoretical and val_matched_ttr_ppm".into(),
                expectation: "All 12 Tier-1 (<= 64 types) and all 12 Tier-2 (<= 176 types) devices fail the >= 500 vocab / >= 250,000 ppm Val TTR@1991 gate.".into(),
                conditions: vec!["Exact state-space audit over all 36 enumerated devices".into()],
            }],
            potential_falsifiers: vec!["Any 1-DOF or 2-DOF device exceeds 176 distinct types or passes TTR@1991 >= 250,000 ppm.".into()],
            required_evidence: vec!["Exact theoretical token counts & empirical 2,500-token audit".into()],
            known_limitations: vec!["Swapping multiple physical overlay cards would add a third DOF.".into()],
            registration_version: "1.0.0".into(),
            registered_at_utc: ts.into(),
            revises: None,
            revision_reason: None,
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H1-M9A-B-COUPLED-TRACK-PHONOTACTICS".into(),
            case_id: cid.clone(),
            title: "H1-M9A-B: Coupled Base Track Phonotactics".into(),
            description: "Coupling (prefix, core) sectors radially on the base disk and ordering adjacent sectors by Circle-of-Fifths similarity may preserve tighter bigram/trigram syntax and lower H2 than uncoupled M8D.1 3-ring volvelles.".into(),
            mechanism_family: "coupled_sector_phonotactics".into(),
            assumptions: vec!["Frequent (prefix, core) pairs reflect Voynichese stem integrity.".into()],
            measurable_predictions: vec![PredictionSpec::Specified {
                prediction_id: "P-M9A-B".into(),
                target_measurement: "bigram_tvd_ppm, trigram_tvd_ppm, and abs_h2_diff_micro_bits vs M8D1-C1".into(),
                expectation: "Tier-2 coupled-sector chord-volvelles reduce bigram/trigram TVD relative to M8D1-C1's uncoupled 3-ring slots.".into(),
                conditions: vec!["Strictly Dev-fitted coupled base sectors + 11-slot suffix disk".into()],
            }],
            potential_falsifiers: vec!["Coupled (prefix, core) sectors fail to improve bigram/trigram TVD or H2 over M8D1-C1.".into()],
            required_evidence: vec!["Head-to-head Q13 breakdown vs M8D1-C1-A125-BPER4".into()],
            known_limitations: vec!["Evaluated exploratorily on previously observed M8B Q13.".into()],
            registration_version: "1.0.0".into(),
            registered_at_utc: ts.into(),
            revises: None,
            revision_reason: None,
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H1-M9A-C-TRIPLE-DISK-WINDOWED-PARETO".into(),
            case_id: cid.clone(),
            title: "H1-M9A-C: 3-DOF Windowed Chord-Volvelle Pareto Check".into(),
            description: "Three Circle-of-Fifths-ordered independent concentric disks (720-990 combinations) read through a multi-window aperture mask clear the >= 500 vocab ceiling and test whether aperture scanning improves over M8D1-C1.".into(),
            mechanism_family: "triple_disk_windowed_chord_volvelle".into(),
            assumptions: vec!["3 concentric disks + fixed cutout mask remain physically constructible at <= 30 total slots.".into()],
            measurable_predictions: vec![PredictionSpec::Specified {
                prediction_id: "P-M9A-C".into(),
                target_measurement: "aggregate_distance_ppm and distinct_producible_tokens_theoretical".into(),
                expectation: "At least one Tier-3 device passes all gates and is evaluated exploratorily on Q13 vs M8D1-C1, H3-C, Naibbe, N1, and N2.".into(),
                conditions: vec!["Selected solely on Dev/Val gate before Q13 comparison".into()],
            }],
            potential_falsifiers: vec!["All Tier-3 devices fail the gate or underperform M8D1-C1 on Validation and Q13.".into()],
            required_evidence: vec!["Full 36-device table + Q13 reference comparison".into()],
            known_limitations: vec!["Bounded 36-device enumeration covers only a finite slice of possible masks.".into()],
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
            description: "Reversible cipher comparators (H2-VERBOSE, H2-NAIBBE-V2-78, H2-NAIBBE-DEV-FIT) retained unmodified from M8C/M9B.".into(),
            mechanism_family: "encoded_natural_language".into(),
            assumptions: vec!["Unmodified reference baselines.".into()],
            measurable_predictions: vec![PredictionSpec::NotYetSpecified {
                reason: "Reference comparator retained from M8C/M9B.".into(),
            }],
            potential_falsifiers: vec!["Outperformed on unexposed corpora.".into()],
            required_evidence: vec!["M9B reference runs".into()],
            known_limitations: vec!["Published Naibbe CSV carries Voynich-B prior exposure.".into()],
            registration_version: "5.0.0".into(),
            registered_at_utc: ts.into(),
            revises: Some("CASE-002-HYP-M9B-V4".into()),
            revision_reason: Some("Retained as reference".into()),
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H3-HYBRID-MIXED-SYSTEM".into(),
            case_id: cid,
            title: "H3: Hybrid or mixed system".into(),
            description: "Zero-PRNG H3-A-NAIBBE-WHEEL-SCHEDULE and H3-C-COMPACT-VOLVELLE-CIPHER retained unmodified from M9B.".into(),
            mechanism_family: "hybrid_or_mixed_system".into(),
            assumptions: vec!["Unmodified reference baselines.".into()],
            measurable_predictions: vec![PredictionSpec::NotYetSpecified {
                reason: "Reference comparator retained from M9B.".into(),
            }],
            potential_falsifiers: vec!["Outperformed on unexposed corpora.".into()],
            required_evidence: vec!["M9B reference runs".into()],
            known_limitations: vec!["Exploratory M8B data only.".into()],
            registration_version: "5.0.0".into(),
            registered_at_utc: ts.into(),
            revises: Some("CASE-002-HYP-M9B-V4".into()),
            revision_reason: Some("Retained as reference".into()),
            content_digest: None,
        },
    ];

    for h in entries {
        reg.register(h)?;
    }
    Ok(reg.with_digest()?)
}

pub fn default_m9a_locked_experiment(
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
            CanonicalParamValue::Unsigned(MAX_M9A_CANDIDATE_BUDGET as u64),
        ),
        (
            "min_theo_vocab_gate".into(),
            CanonicalParamValue::Unsigned(MIN_M9A_THEO_VOCAB_GATE as u64),
        ),
        (
            "min_val_matched_ttr_gate_ppm".into(),
            CanonicalParamValue::Unsigned(MIN_M9A_VAL_MATCHED_TTR_GATE_PPM),
        ),
        (
            "min_cycle_len_gate".into(),
            CanonicalParamValue::Unsigned(MIN_M9A_CYCLE_LEN_GATE as u64),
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
        experiment_id: "exp-m9a-chord-wheel-enum-v1".into(),
        title: "CASE-002 M9A Chord-Wheel Grammar & Formal Mechanical Enumeration".into(),
        research_question: "Can a 1-DOF Hal Leonard-style single-mask Chord Wheel or a 2-DOF windowed chord-volvelle with Circle-of-Fifths coupled sectors outperform uncoupled M8D.1 volvelles, H3-C, or Naibbe controls without vocabulary collapse?".into(),
        hypothesis_ids: hypotheses.hypotheses.keys().cloned().collect(),
        hypothesis_registry_digest: hyp_dig,
        corpus_catalog_digest: cat_dig,
        source_ids: catalog.sources.keys().cloned().collect(),
        witness_ids: catalog.witnesses.keys().cloned().collect(),
        normalization_profile_ids: norm_digests.keys().cloned().collect(),
        normalization_profile_digests: norm_digests,
        measurement_definitions: vec![MeasurementDefinitionRef {
            measurement_id: "M9A-CHORD-WHEEL-ENUM-ENDPOINTS".into(),
            measurement_kind: "10_metric_m8c_aggregate_plus_vocab_ceiling_and_cycle_audit".into(),
            description: "Unchanged M8C 10-dimension equal-weight aggregate, matched-size TTR (N=1991), theoretical vocabulary ceiling, exact cycle length, and compact generator bytes.".into(),
            parameters: BTreeMap::new(),
        }],
        parameters: params,
        inclusion_criteria: vec![
            "Dev(42f) used strictly for Circle-of-Fifths coupled disk fitting; Dev/Val used strictly for selection among 24 enumerated devices; Q13 strictly exploratory post-selection.".into(),
        ],
        exclusion_criteria: vec![
            "No Q13 leakage during fitting/selection; zero PRNG token selection; no access to any M8E independent evaluation corpus.".into(),
        ],
        planned_comparisons: vec![
            PlannedComparisonSpec {
                comparison_id: "CMP-M9A-T1-VS-T2".into(),
                left_witness_id: "W-ZL3B".into(),
                right_witness_id: "W-ZL3B".into(),
                normalization_profile_id: "norm-eva-conservative-v1".into(),
                rationale: "1-DOF single-mask Chord Wheels vs 2-DOF dual-disk windowed chord-volvelles.".into(),
            },
            PlannedComparisonSpec {
                comparison_id: "CMP-M9A-T2-VS-M8D1-M9B".into(),
                left_witness_id: "W-ZL3B".into(),
                right_witness_id: "W-ZL3B".into(),
                normalization_profile_id: "norm-eva-conservative-v1".into(),
                rationale: "Selected Tier-2 finalist vs M8D1-C1, H3-C, H3-A, Naibbe, H2-VERBOSE, N0/N1/N2.".into(),
            },
        ],
        evaluation_criteria: vec![
            "Report all 24 enumerated devices unconditionally; enforce state-space, vocabulary ceiling, and Val TTR@1991 >= 250,000 gate; classify exploratory M8B outcomes as Inconclusive.".into(),
        ],
        implementation_version: "0.1.0".into(),
        lifecycle_state: ExperimentLifecycleState::Draft,
        lifecycle_history: vec![],
        revises: Some("exp-m9b-naibbe-hybrid-v1".into()),
        revision_reason: Some("Formalize and enumerate Chord-Wheel grammar suggested in Skool thread".into()),
        partition_id: Some(partition.partition_id.clone()),
        partition_manifest_digest: Some(part_dig),
        evaluation_mode: Some(EvaluationMode::Exploratory),
        random_seed: Some(0),
        digest_strategy: CANONICAL_NO_FLOAT_DIGEST_STRATEGY.into(),
        trust_limitation: "Local SHA-256 lock digest prevents post-registration tampering; Q13 remains previously observed exploratory data.".into(),
        lock_digest: None,
    };

    Ok(spec
        .register(
            "Register M9A bounded 36-device 3-tier Chord-Wheel enumeration before execution",
            Some("nullwake-m9a".into()),
            Some("2026-12-22T20:50:00Z".into()),
        )?
        .lock(
            "Lock M9A 36-device 3-tier enumeration grammar, gates, and exploratory mode",
            Some("nullwake-m9a".into()),
            Some("2026-12-22T20:50:00Z".into()),
        )?)
}

// ---------------------------------------------------------------------------
// 6. Report Structures, Pipeline Execution & Independent Verification
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M9aCandidateResult {
    pub candidate_id: String,
    pub tier: ChordWheelTier,
    pub window_kind: ApertureWindowKind,
    pub base_sectors: usize,
    pub suffix_slots: usize,
    pub total_slots: usize,
    pub advance_code: String,
    pub config_digest: String,
    pub adjustable_parameters: usize,
    pub generator_description_bytes: usize,
    pub state_space: ChordWheelStateSpaceRecord,
    pub dev_comparison: ModelTargetComparison,
    pub dev_matched_vocab: MatchedVocabComparison,
    pub val_comparison: ModelTargetComparison,
    pub val_matched_vocab: MatchedVocabComparison,
    pub passes_all_gates: bool,
    pub selected_tier3_finalist: bool,
    pub best_tier2_dual_disk: bool,
    pub best_tier1_single_mask: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M9aQ13ReferenceRow {
    pub model_id: String,
    pub family_label: String,
    pub generator_description_bytes: usize,
    pub external_input_data_bytes: usize,
    pub external_voynich_b_prior_exposure: bool,
    pub q13_comparison: ModelTargetComparison,
    pub q13_matched_vocab: MatchedVocabComparison,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M9aSensitivityRow {
    pub axis: String,
    pub variant_label: String,
    pub model_id: String,
    pub aggregate_distance_ppm: u64,
    pub adj_edit1_ppm: u64,
    pub line_init_tvd_ppm: u64,
    pub abs_h2_diff_micro_bits: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M9aChordWheelReport {
    pub schema_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    pub experiment_lock_digest: String,
    pub hypothesis_registry_digest: String,
    pub evaluation_mode: EvaluationMode,
    pub corpus_catalog_digest: String,
    pub partition_digest: String,
    pub enumerated_count: usize,
    pub candidates: Vec<M9aCandidateResult>,
    pub selected_tier3_finalist_id: String,
    pub selected_tier3_spec: ChordWheelSpec,
    pub best_tier2_id: String,
    pub best_tier2_spec: ChordWheelSpec,
    pub best_tier1_id: String,
    pub best_tier1_spec: ChordWheelSpec,
    pub q13_comparison_table: Vec<M9aQ13ReferenceRow>,
    pub sensitivity_results: Vec<M9aSensitivityRow>,
    pub outcome_classification: OutcomeClassification,
    pub outcome_rationale: String,
    pub limitations: Vec<String>,
    pub report_digest: Option<String>,
}

impl M9aChordWheelReport {
    pub fn compute_digest(&self) -> Result<String> {
        let mut clone = self.clone();
        clone.report_digest = None;
        Ok(hash_json(&clone)?)
    }

    pub fn verify_digest(&self) -> Result<String> {
        let embedded = self.report_digest.as_deref().ok_or_else(|| {
            VoynichError::IntegrityMismatch("M9A report missing report_digest".into())
        })?;
        let computed = self.compute_digest()?;
        if embedded != computed {
            return Err(VoynichError::IntegrityMismatch(format!(
                "M9A report digest mismatch: embedded={embedded}, computed={computed}"
            )));
        }
        Ok(computed)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }
}

fn wrap_flat_into_slice(
    model_id: &str,
    tokens: &[String],
    dev_line_lengths: &[usize],
    total_lines: usize,
    folios_count: usize,
    seed: u64,
) -> Result<GeneratedCorpusSlice> {
    let mut rng = SplitMix64::new(seed.wrapping_add(99));
    let mut lines = Vec::with_capacity(total_lines);
    let mut cur = 0usize;
    for _ in 0..total_lines {
        let llen = dev_line_lengths[rng.next_index(dev_line_lengths.len())].max(1);
        let mut toks = Vec::with_capacity(llen);
        for _ in 0..llen {
            toks.push(tokens[cur % tokens.len()].clone());
            cur += 1;
        }
        lines.push(toks);
    }
    build_generated_corpus_slice(model_id, &lines, folios_count)
}

pub fn run_m9a_chord_wheel_experiment(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    partition: &PartitionManifest,
    corpus_root: &Path,
    volatile_metadata: VolatileExecutionInfo,
) -> Result<(M9aChordWheelReport, ExperimentReproducibilityManifest)> {
    let lock_digest = spec.verify_lock_digest()?;
    if spec.lifecycle_state != ExperimentLifecycleState::PredictionsLocked {
        return Err(VoynichError::Validation(
            "M9A experiment must be in predictions_locked state".into(),
        ));
    }
    let eval_mode = spec
        .evaluation_mode
        .ok_or_else(|| VoynichError::Validation("M9A spec missing evaluation_mode".into()))?;
    let catalog_digest = catalog.verify_embedded_digest()?;
    let hyp_digest = hypotheses.verify_embedded_digest()?;
    if spec.corpus_catalog_digest != catalog_digest || spec.hypothesis_registry_digest != hyp_digest
    {
        return Err(VoynichError::IntegrityMismatch(
            "M9A spec catalog or hypothesis digest mismatch".into(),
        ));
    }
    validate_corpus_on_disk(catalog, corpus_root)?;
    let part_summary = validate_partition_against_corpus(partition, catalog)?;
    if spec.partition_manifest_digest.as_deref() != Some(part_summary.partition_digest.as_str()) {
        return Err(VoynichError::IntegrityMismatch(
            "M9A spec partition digest mismatch".into(),
        ));
    }

    let full_zl = catalog.normalize_witness(corpus_root, "W-ZL3B", "norm-eva-conservative-v1")?;
    let dev_doc =
        subset_doc_for_role_partial_aware(&full_zl, partition, PartitionRole::Development)?
            .ok_or_else(|| VoynichError::Validation("missing W-ZL3B Dev slice".into()))?
            .doc;
    let val_doc =
        subset_doc_for_role_partial_aware(&full_zl, partition, PartitionRole::Validation)?
            .ok_or_else(|| VoynichError::Validation("missing W-ZL3B Val slice".into()))?
            .doc;
    let dev_res = compute_research_metrics(&dev_doc, catalog, 0, 20, 0)?;
    let dev_base = compute_witness_baseline(&dev_doc, &[2, 3])?;
    let val_res = compute_research_metrics(&val_doc, catalog, 0, 20, 0)?;
    let val_base = compute_witness_baseline(&val_doc, &[2, 3])?;
    let (_, dev_line_lengths) = dev_confirmed_tokens_and_line_lengths(&dev_doc);

    let seed = spec.random_seed.unwrap_or(0);
    let total_lines = 400usize;
    let folios_count = 20usize;

    // 1. Enumerate & evaluate all 24 devices strictly on Dev & Val (zero Q13 access!)
    let suite = enumerate_m9a_chord_wheel_suite(&dev_doc)?;
    let mut candidates = Vec::with_capacity(suite.len());
    for cw in &suite {
        let state_space = analyze_chord_wheel_state_space(cw, seed)?;
        let mut gen = ChordWheelGenerator::new(cw.clone(), seed)?;
        let slice = gen.generate_corpus(&dev_line_lengths, total_lines, folios_count)?;
        let dig = cw.config_digest()?;
        let dev_comparison = compare_model_against_target(
            &cw.candidate_id,
            &dig,
            "Dev (W-ZL3B)",
            &slice,
            &dev_res,
            &dev_base,
        )?;
        let val_comparison = compare_model_against_target(
            &cw.candidate_id,
            &dig,
            "Val (W-ZL3B)",
            &slice,
            &val_res,
            &val_base,
        )?;
        let dev_matched_vocab = compute_matched_vocab_comparison(
            &cw.candidate_id,
            "Dev (W-ZL3B)",
            &slice.doc,
            &dev_doc,
        );
        let val_matched_vocab = compute_matched_vocab_comparison(
            &cw.candidate_id,
            "Val (W-ZL3B)",
            &slice.doc,
            &val_doc,
        );
        let val_ttr_ok = val_matched_vocab
            .fixed_1991_model_ttr_ppm
            .map(|v| v >= MIN_M9A_VAL_MATCHED_TTR_GATE_PPM)
            .unwrap_or(false);
        let passes_all_gates = state_space.passes_state_space_gate && val_ttr_ok;
        candidates.push(M9aCandidateResult {
            candidate_id: cw.candidate_id.clone(),
            tier: cw.tier,
            window_kind: cw.window_kind,
            base_sectors: cw.base_core.len(),
            suffix_slots: cw.suffix_track.len(),
            total_slots: cw.base_prefix.len() + cw.base_core.len() + cw.suffix_track.len(),
            advance_code: cw.advance_rule.short_code().into(),
            config_digest: dig,
            adjustable_parameters: cw.adjustable_parameter_count(),
            generator_description_bytes: cw.generator_description_bytes(&dev_line_lengths),
            state_space,
            dev_comparison,
            dev_matched_vocab,
            val_comparison,
            val_matched_vocab,
            passes_all_gates,
            selected_tier3_finalist: false,
            best_tier2_dual_disk: false,
            best_tier1_single_mask: false,
        });
    }

    let best_t3_idx = candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| c.tier == ChordWheelTier::Tier3TripleDiskWindowed && c.passes_all_gates)
        .min_by_key(|(_, c)| (c.val_comparison.aggregate_distance_ppm, &c.candidate_id))
        .map(|(i, _)| i)
        .ok_or_else(|| {
            VoynichError::Validation(
                "No M9A Tier-3 triple-disk Chord-Volvelle passed >=500 vocab + cycle + Val TTR@1991 >=250k gate".into(),
            )
        })?;
    let best_t2_idx = candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| c.tier == ChordWheelTier::Tier2DualDisk)
        .min_by_key(|(_, c)| (c.val_comparison.aggregate_distance_ppm, &c.candidate_id))
        .map(|(i, _)| i)
        .ok_or_else(|| VoynichError::Validation("Missing M9A Tier-2 devices".into()))?;
    let best_t1_idx = candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| c.tier == ChordWheelTier::Tier1SingleMask)
        .min_by_key(|(_, c)| (c.val_comparison.aggregate_distance_ppm, &c.candidate_id))
        .map(|(i, _)| i)
        .ok_or_else(|| VoynichError::Validation("Missing M9A Tier-1 devices".into()))?;

    candidates[best_t3_idx].selected_tier3_finalist = true;
    candidates[best_t2_idx].best_tier2_dual_disk = true;
    candidates[best_t1_idx].best_tier1_single_mask = true;
    let selected_tier3_id = candidates[best_t3_idx].candidate_id.clone();
    let best_tier2_id = candidates[best_t2_idx].candidate_id.clone();
    let best_tier1_id = candidates[best_t1_idx].candidate_id.clone();
    let selected_tier3_spec = suite[best_t3_idx].clone();
    let best_tier2_spec = suite[best_t2_idx].clone();
    let best_tier1_spec = suite[best_t1_idx].clone();

    // 2. Post-selection exploratory Q13 evaluation vs all reference models
    let q13_doc = subset_doc_for_role_partial_aware(&full_zl, partition, PartitionRole::HeldOut)?
        .ok_or_else(|| VoynichError::Validation("missing W-ZL3B Q13 slice".into()))?
        .doc;
    let q13_res = compute_research_metrics(&q13_doc, catalog, 0, 20, 0)?;
    let q13_base = compute_witness_baseline(&q13_doc, &[2, 3])?;

    let mut q13_comparison_table = Vec::new();
    let push_q13 = |table: &mut Vec<M9aQ13ReferenceRow>,
                    id: &str,
                    family: &str,
                    dig: &str,
                    gen_b: usize,
                    ext_b: usize,
                    prior: bool,
                    slice: &GeneratedCorpusSlice|
     -> Result<()> {
        let cmp =
            compare_model_against_target(id, dig, "Q13 (W-ZL3B)", slice, &q13_res, &q13_base)?;
        let mv = compute_matched_vocab_comparison(id, "Q13 (W-ZL3B)", &slice.doc, &q13_doc);
        table.push(M9aQ13ReferenceRow {
            model_id: id.into(),
            family_label: family.into(),
            generator_description_bytes: gen_b,
            external_input_data_bytes: ext_b,
            external_voynich_b_prior_exposure: prior,
            q13_comparison: cmp,
            q13_matched_vocab: mv,
        });
        Ok(())
    };

    // Tier-3 winner, best Tier-2 dual-disk, & best Tier-1 single-mask
    let mut t3_gen = ChordWheelGenerator::new(selected_tier3_spec.clone(), seed)?;
    let t3_slice = t3_gen.generate_corpus(&dev_line_lengths, total_lines, folios_count)?;
    push_q13(
        &mut q13_comparison_table,
        &selected_tier3_id,
        "H1-M9A: 3-DOF Windowed Chord-Volvelle (Finalist)",
        &selected_tier3_spec.config_digest()?,
        selected_tier3_spec.generator_description_bytes(&dev_line_lengths),
        0,
        false,
        &t3_slice,
    )?;

    let mut t2_gen = ChordWheelGenerator::new(best_tier2_spec.clone(), seed)?;
    let t2_slice = t2_gen.generate_corpus(&dev_line_lengths, total_lines, folios_count)?;
    push_q13(
        &mut q13_comparison_table,
        &best_tier2_id,
        "H1-M9A: 2-DOF Dual-Disk Chord Wheel (Best T2, Ungated)",
        &best_tier2_spec.config_digest()?,
        best_tier2_spec.generator_description_bytes(&dev_line_lengths),
        0,
        false,
        &t2_slice,
    )?;

    let mut t1_gen = ChordWheelGenerator::new(best_tier1_spec.clone(), seed)?;
    let t1_slice = t1_gen.generate_corpus(&dev_line_lengths, total_lines, folios_count)?;
    push_q13(
        &mut q13_comparison_table,
        &best_tier1_id,
        "H1-M9A: 1-DOF Single-Mask Chord Wheel (Best T1)",
        &best_tier1_spec.config_digest()?,
        best_tier1_spec.generator_description_bytes(&dev_line_lengths),
        0,
        false,
        &t1_slice,
    )?;

    // Existing references: M8D1-C1, H3-C, H3-A, H2-NAIBBE-V2-78, H2-NAIBBE-DEV-FIT, H2-VERBOSE, N0, N1, N2
    let m8d1_base_h1 = fit_h1_wheel_candidates_on_dev(&dev_doc)
        .into_iter()
        .find(|c| c.candidate_id == "H1-C4-VOLVELLE-NUDGE15")
        .ok_or_else(|| VoynichError::Validation("missing H1-C4 base".into()))?;
    let m8d1_c1_cfg = build_m8d1_dose_response_suite(&dev_doc, &m8d1_base_h1)?
        .into_iter()
        .find(|c| c.candidate_id == "M8D1-C1-A125-BPER4")
        .ok_or_else(|| VoynichError::Validation("missing M8D1-C1 config".into()))?;
    let mut m8d1_gen = DoseGenerator::new(m8d1_c1_cfg.clone(), seed)?;
    let (m8d1_slice, _) = m8d1_gen.generate_corpus(&dev_line_lengths, total_lines, folios_count)?;
    push_q13(
        &mut q13_comparison_table,
        &m8d1_c1_cfg.candidate_id,
        "H1-M8D.1: Frozen 3-Ring Volvelle Finalist",
        &m8d1_c1_cfg.config_digest()?,
        170,
        0,
        false,
        &m8d1_slice,
    )?;

    let latin_meta_path = corpus_root.join("controls/pliny_nh20_latin_control_meta.json");
    let (latin_meta, latin_text) =
        LatinControlMetadata::load_and_verify(&latin_meta_path, corpus_root)?;
    let pliny_b = latin_text.len();
    let cleaned_latin = normalize_naibbe_latin(&latin_text);
    let naibbe_meta_path = corpus_root.join("controls/naibbe_tables_greshko_2025_meta.json");
    let (naibbe_meta, g_tables) = NaibbeTableSet::load_greshko_csv(&naibbe_meta_path, corpus_root)?;
    let g_cat = NaibbeBigramCatalog::build(&g_tables)?;
    let d_tables = NaibbeTableSet::fit_strictly_on_dev(&dev_doc)?;
    let d_cat = NaibbeBigramCatalog::build(&d_tables)?;

    let h3c = CompactVolvelleCipherModel::fit_on_dev(&dev_doc)?;
    let (h3c_slice, _, _) = h3c.generate_corpus(&latin_text, total_lines, folios_count, seed)?;
    push_q13(
        &mut q13_comparison_table,
        &h3c.model_id,
        "H3-C: Compact Keyed Volvelle Cipher (Dev-only)",
        &h3c.digest()?,
        h3c.generator_description_bytes(),
        pliny_b,
        false,
        &h3c_slice,
    )?;

    let h3a_cfg = WheelNaibbeConfig::h3a_published();
    let mut ll_rng = SplitMix64::new(seed.wrapping_add(99));
    let mut ll_target = Vec::with_capacity(total_lines);
    for _ in 0..total_lines {
        ll_target.push(dev_line_lengths[ll_rng.next_index(dev_line_lengths.len())].max(1));
    }
    let (h3a_lines, _) =
        encrypt_naibbe_wheel_scheduled(&cleaned_latin, &g_tables, &g_cat, &h3a_cfg, &ll_target)?;
    let h3a_flat: Vec<String> = h3a_lines.into_iter().flatten().collect();
    let h3a_slice = wrap_flat_into_slice(
        &h3a_cfg.model_id,
        &h3a_flat,
        &dev_line_lengths,
        total_lines,
        folios_count,
        seed,
    )?;
    push_q13(
        &mut q13_comparison_table,
        &h3a_cfg.model_id,
        "H3-A: Wheel-Scheduled Naibbe (Voynich-B tables)",
        &h3a_cfg.digest()?,
        2095,
        pliny_b,
        true,
        &h3a_slice,
    )?;

    let nb_pub_cfg = NaibbeCipherConfig::greshko_78_card();
    let (nb_pub_toks, _) =
        encrypt_naibbe_stochastic(&cleaned_latin, &g_tables, &g_cat, &nb_pub_cfg, seed)?;
    let nb_pub_slice = wrap_flat_into_slice(
        &nb_pub_cfg.model_id,
        &nb_pub_toks,
        &dev_line_lengths,
        total_lines,
        folios_count,
        seed,
    )?;
    push_q13(
        &mut q13_comparison_table,
        &nb_pub_cfg.model_id,
        "H2: Faithful Naibbe v2 78-Card (Voynich-B tables)",
        &nb_pub_cfg.digest()?,
        2087,
        pliny_b,
        true,
        &nb_pub_slice,
    )?;

    let nb_dev_cfg = NaibbeCipherConfig::dev_fit_78_card();
    let (nb_dev_toks, _) =
        encrypt_naibbe_stochastic(&cleaned_latin, &d_tables, &d_cat, &nb_dev_cfg, seed)?;
    let nb_dev_slice = wrap_flat_into_slice(
        &nb_dev_cfg.model_id,
        &nb_dev_toks,
        &dev_line_lengths,
        total_lines,
        folios_count,
        seed,
    )?;
    push_q13(
        &mut q13_comparison_table,
        &nb_dev_cfg.model_id,
        "H2: Architecture-Matched Naibbe (Dev-only tables)",
        &nb_dev_cfg.digest()?,
        1996,
        pliny_b,
        false,
        &nb_dev_slice,
    )?;

    let h2_verb = H2VerboseCipherModel::build_on_dev(
        &dev_doc,
        &latin_meta.source_id,
        &latin_meta.content_sha256,
    )?;
    let h2_slice = h2_verb.generate_corpus(&latin_text, total_lines, folios_count, seed)?;
    push_q13(
        &mut q13_comparison_table,
        &h2_verb.model_id,
        "H2: M8C Verbose Homophonic Latin Cipher",
        &h2_verb.model_digest()?,
        3456,
        pliny_b,
        false,
        &h2_slice,
    )?;

    let n0 = N0IidSymbolModel::fit_on_dev(&dev_doc)?;
    let n1 = N1TokenShuffleModel::fit_on_dev(&dev_doc)?;
    let n2 = N2CharMarkovModel::fit_on_dev(&dev_doc)?;
    push_q13(
        &mut q13_comparison_table,
        &n0.model_id,
        "N0: Unigram i.i.d. Symbols",
        &n0.model_digest()?,
        285,
        0,
        false,
        &n0.generate_corpus(total_lines, folios_count, seed)?,
    )?;
    push_q13(
        &mut q13_comparison_table,
        &n1.model_id,
        "N1: Dev Token-Shuffle Baseline",
        &n1.model_digest()?,
        16312,
        0,
        false,
        &n1.generate_corpus(total_lines, folios_count, seed)?,
    )?;
    push_q13(
        &mut q13_comparison_table,
        &n2.model_id,
        "N2: Order-2 Char Markov Baseline",
        &n2.model_digest()?,
        6142,
        0,
        false,
        &n2.generate_corpus(total_lines, folios_count, seed)?,
    )?;

    // 3. Q13 Sensitivity matrix over Tier-2 finalist + best Tier-1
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

    let mut sensitivity_results = Vec::new();
    for (axis, label, tres, tbase, s) in [
        (
            "witness",
            "W-IT2A (Independent Primary)",
            &it_res,
            &it_base,
            0u64,
        ),
        (
            "witness",
            "W-VT0E (Derivative Sensitivity Control ONLY)",
            &vt_res,
            &vt_base,
            0u64,
        ),
        (
            "normalization",
            "norm-eva-split-uncertain-space-v1",
            &sp_res,
            &sp_base,
            0u64,
        ),
        ("random_seed", "seed=0", &q13_res, &q13_base, 0u64),
        ("random_seed", "seed=1", &q13_res, &q13_base, 1u64),
        ("random_seed", "seed=2", &q13_res, &q13_base, 2u64),
    ] {
        for cw in [&selected_tier3_spec, &best_tier2_spec, &best_tier1_spec] {
            let mut g = ChordWheelGenerator::new(cw.clone(), s)?;
            let sl = g.generate_corpus(&dev_line_lengths, total_lines, folios_count)?;
            let cmp = compare_model_against_target(
                &cw.candidate_id,
                &cw.config_digest()?,
                label,
                &sl,
                tres,
                tbase,
            )?;
            sensitivity_results.push(M9aSensitivityRow {
                axis: axis.into(),
                variant_label: label.into(),
                model_id: cw.candidate_id.clone(),
                aggregate_distance_ppm: cmp.aggregate_distance_ppm,
                adj_edit1_ppm: cmp.model_snapshot.adjacent_edit_1_ppm,
                line_init_tvd_ppm: cmp.model_snapshot.line_initial_tvd_ppm,
                abs_h2_diff_micro_bits: cmp.abs_h2_diff_micro_bits,
            });
        }
    }

    let limitations = vec![
        "M8B Q13 is previously observed exploratory data; M9A is NOT confirmatory hypothesis testing.".into(),
        "Formal enumeration covers a bounded 36-device grammar (Tier-1 M=12/16, Tier-2 M=12/16 x S=11, Tier-3 8x10x9 and 10x11x9, 3 cutout masks, 2 twist rules).".into(),
        "Multi-card interchangeable overlay masks (swapping physical mask cards mid-folio) are outside Tier 1.".into(),
        "Historical existence of pre-1438 text-generation chord wheels is unattested; statistical fit never establishes authorship.".into(),
        "M8E-B independent evaluation on unexposed quires remains unexecuted.".into(),
    ];

    let mut report = M9aChordWheelReport {
        schema_version: CHORD_WHEEL_REPORT_SCHEMA_VERSION.into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        experiment_lock_digest: lock_digest.clone(),
        hypothesis_registry_digest: hyp_digest.clone(),
        evaluation_mode: eval_mode,
        corpus_catalog_digest: catalog_digest.clone(),
        partition_digest: part_summary.partition_digest.clone(),
        enumerated_count: candidates.len(),
        candidates,
        selected_tier3_finalist_id: selected_tier3_id.clone(),
        selected_tier3_spec,
        best_tier2_id,
        best_tier2_spec,
        best_tier1_id,
        best_tier1_spec,
        q13_comparison_table,
        sensitivity_results,
        outcome_classification: OutcomeClassification::Inconclusive,
        outcome_rationale: format!(
            "Bounded 36-device Chord-Wheel enumeration evaluates 12 Tier-1 (1-DOF, <=64 types), 12 Tier-2 (2-DOF, <=176 types), and 12 Tier-3 (3-DOF, 720-990 types) devices strictly under Dev/Val selection. Selected Tier-3 finalist '{selected_tier3_id}' is compared exploratorily on Q13 against best Tier-2, best Tier-1, M8D1-C1, H3-C, Naibbe, H2-VERBOSE, and N0/N1/N2 (Inconclusive)."
        ),
        limitations: limitations.clone(),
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
    input_source_digests.insert(latin_meta.source_id, latin_meta.content_sha256);
    input_source_digests.insert(naibbe_meta.source_id, naibbe_meta.content_sha256);

    let mut output_artifact_digests = BTreeMap::new();
    output_artifact_digests.insert("m9a_chord_wheel_report".into(), rep_dig);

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
        known_limitations: limitations,
        volatile_metadata,
        deterministic_digest: None,
    }
    .with_deterministic_digest()?;

    Ok((report, manifest))
}

pub fn verify_m9a_chord_wheel_bundle(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    partition: &PartitionManifest,
    corpus_root: &Path,
    stored_report: &M9aChordWheelReport,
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
        tool_command: Some("verify_m9a_chord_wheel_bundle".into()),
    };

    let (fresh_report, fresh_manifest) = run_m9a_chord_wheel_experiment(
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
            "M9A report mismatch on independent rerun: stored={stored_r}, recomputed={fresh_r}"
        )));
    }
    let fresh_m = fresh_manifest.verify_deterministic_digest()?;
    if stored_m != fresh_m
        || stored_manifest.input_source_digests != fresh_manifest.input_source_digests
        || stored_manifest.output_artifact_digests != fresh_manifest.output_artifact_digests
    {
        return Err(VoynichError::IntegrityMismatch(format!(
            "M9A manifest mismatch on independent rerun: stored={stored_m}, recomputed={fresh_m}"
        )));
    }
    Ok(())
}
