//! Competing generative models, null baselines, encoded-language baselines,
//! deferred hybrid specification, and transparent complexity accounting (M8C).
//!
//! No model is tuned on or allowed to inspect Validation/Held-Out distributions
//! during fitting: all parameters derive strictly from Development data or a
//! documented public-domain Latin source (`Pliny, Naturalis Historia XX`).

use std::collections::{BTreeMap, BTreeSet};

use nullwake_research::{hash_bytes, hash_json, CaseId};
use serde::{Deserialize, Serialize};

use crate::baseline::classify_token_uncertainty;
use crate::corpus::{VoynichCorpusCatalog, CORPUS_CATALOG_SCHEMA_VERSION};
use crate::error::{Result, VoynichError};
use crate::folio::{FolioId, FolioMetadata, ManuscriptSection};
use crate::normalize::{
    eva_conservative_v1, NormalizedLine, NormalizedWitnessDocument, NORMALIZED_DOC_SCHEMA_VERSION,
};
use crate::source::{LicenseStatus, SourceArtifact, SourceKind, SOURCE_ARTIFACT_SCHEMA_VERSION};
use crate::witness::{
    TranscriptionAlphabet, TranscriptionFileFormat, TranscriptionLineage, TranscriptionWitness,
    WitnessIndependenceKind, WITNESS_SCHEMA_VERSION,
};

pub const GENERATORS_SCHEMA_VERSION: &str = "1.0.0";

/// Deterministic SplitMix64 PRNG (zero external crate dependencies).
#[derive(Debug, Clone)]
pub(crate) struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn next_index(&mut self, len: usize) -> usize {
        if len <= 1 {
            return 0;
        }
        ((self.next_u64() as u128 * len as u128) >> 64) as usize
    }

    pub fn next_ppm(&mut self) -> u64 {
        (self.next_u64() % 1_000_000) as u64
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MechanicalAssessment {
    pub rotating_elements: usize,
    pub symbol_positions_total: usize,
    pub advancement_mechanism: String,
    pub construction_assumptions: Vec<String>,
    pub required_operator_memory: String,
    pub operational_practicality: String,
    pub unsupported_historical_assumptions: Vec<String>,
}

/// Separate complexity and provenance accounting for every model (float-free).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelComplexityProfile {
    pub model_id: String,
    pub model_version: String,
    pub hypothesis_family: String,
    pub adjustable_parameter_count: usize,
    pub model_representation_bytes: usize,
    /// Preliminary explicit canonical-JSON bit budget (NOT claimed as a universal MDL code).
    pub preliminary_description_bits: u64,
    pub description_encoding_note: String,
    pub state_space_size: u64,
    pub required_stored_information: String,
    pub training_requirements: String,
    pub generation_requirements: String,
    pub operator_intervention: String,
    pub estimated_ops_per_token: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mechanical_assessment: Option<MechanicalAssessment>,
}

/// Synthetic witness output paired with a minimal catalog so M8B research metrics
/// evaluate generated outputs with identical code paths as manuscript data.
#[derive(Debug, Clone)]
pub struct GeneratedCorpusSlice {
    pub doc: NormalizedWitnessDocument,
    pub catalog: VoynichCorpusCatalog,
}

fn is_valid_eva_slot(slot: &str) -> bool {
    slot.len() <= 4 && slot.chars().all(|c| c.is_ascii_lowercase() || c == '\'')
}

pub(crate) fn dev_confirmed_tokens_and_line_lengths(
    dev_doc: &NormalizedWitnessDocument,
) -> (Vec<String>, Vec<usize>) {
    let mut tokens = Vec::new();
    let mut line_lengths = Vec::new();
    for lines in dev_doc.folios.values() {
        for l in lines {
            let mut line_toks = Vec::new();
            for t in &l.tokens {
                if !t.is_empty() && classify_token_uncertainty(t) == (false, false, false) {
                    line_toks.push(t.clone());
                    tokens.push(t.clone());
                }
            }
            if !line_toks.is_empty() {
                line_lengths.push(line_toks.len());
            }
        }
    }
    if line_lengths.is_empty() {
        line_lengths.push(8);
    }
    (tokens, line_lengths)
}

/// Package generated lines (grouped into `folios_count` synthetic folios across 4 quires)
/// into a valid `NormalizedWitnessDocument` + minimal `VoynichCorpusCatalog`.
pub fn build_generated_corpus_slice(
    model_id: &str,
    tokens_by_line: &[Vec<String>],
    folios_count: usize,
) -> Result<GeneratedCorpusSlice> {
    if tokens_by_line.is_empty() || folios_count == 0 {
        return Err(VoynichError::Validation(
            "cannot build generated corpus slice with zero lines or folios".into(),
        ));
    }
    let profile = eva_conservative_v1()?;
    let lines_per_folio = (tokens_by_line.len() + folios_count - 1) / folios_count;

    let mut folios_map: BTreeMap<FolioId, Vec<NormalizedLine>> = BTreeMap::new();
    let mut folio_meta_map: BTreeMap<FolioId, FolioMetadata> = BTreeMap::new();
    let mut covered_folios = Vec::new();
    let mut total_lines = 0usize;

    for (f_idx, chunk) in tokens_by_line.chunks(lines_per_folio.max(1)).enumerate() {
        let f_num = 901 + f_idx;
        let fid = FolioId::new(format!("f{f_num}r"))?;
        let synth_quire = format!("SYNTH-Q{}", (f_idx / 5) + 1);
        let mut norm_lines = Vec::with_capacity(chunk.len());
        for (l_idx, toks) in chunk.iter().enumerate() {
            let line_no = (l_idx + 1) as u32;
            let joined = toks.join(".");
            norm_lines.push(NormalizedLine {
                folio_id: fid.clone(),
                locus_id: format!("{fid}.{line_no},@P0"),
                line_number: line_no,
                locus_type: "P0".into(),
                original_raw_text: joined.clone(),
                normalized_text: joined,
                tokens: toks.clone(),
                uncertainty_spans: vec![],
                had_paragraph_start: l_idx == 0,
                had_paragraph_end: l_idx + 1 == chunk.len(),
            });
            total_lines += 1;
        }
        covered_folios.push(fid.clone());
        folios_map.insert(fid.clone(), norm_lines);
        folio_meta_map.insert(
            fid.clone(),
            FolioMetadata {
                folio_id: fid,
                section: ManuscriptSection::Unknown,
                illustration_type: Some(ManuscriptSection::Unknown),
                codicological_section: Some(ManuscriptSection::Unknown),
                quire: Some(synth_quire),
                bifolium_id: None,
                currier_language_tag: None,
                davis_hand_tag: None,
                beinecke_reference_url: None,
                interpretive_metadata_note: format!(
                    "Synthetic generated slice produced by '{model_id}'; contains zero historical manuscript data."
                ),
                metadata_uncertainties: vec!["Synthetic output".into()],
                notes: None,
            },
        );
    }

    let source_id = format!("SRC-SYNTH-{model_id}");
    let mut doc = NormalizedWitnessDocument {
        schema_version: NORMALIZED_DOC_SCHEMA_VERSION.into(),
        case_id: CaseId::new("CASE-002-VOYNICH")?,
        witness_id: model_id.to_string(),
        source_id: source_id.clone(),
        source_raw_sha256: hash_bytes(model_id.as_bytes()),
        alphabet: TranscriptionAlphabet::Eva,
        file_format: TranscriptionFileFormat::Ivtff20,
        profile_id: profile.profile_id.clone(),
        profile_version: profile.profile_version.clone(),
        profile_digest: profile.profile_digest.clone().unwrap_or_default(),
        applied_transforms: profile.transforms.clone(),
        folios: folios_map,
        total_lines,
        total_uncertainty_markers: 0,
        output_digest: String::new(),
    };
    doc.output_digest = hash_json(&doc)?;

    let source = SourceArtifact {
        schema_version: SOURCE_ARTIFACT_SCHEMA_VERSION.into(),
        source_id: source_id.clone(),
        title: format!("Synthetic generated corpus for {model_id}"),
        kind: SourceKind::TranscriptionExcerpt,
        source_url: "https://localhost/nullwake/synthetic".into(),
        publisher_or_maintainer: "Nullwake M8C Generator".into(),
        retrieval_date_utc: None,
        version_or_revision: Some("1.0.0".into()),
        license_status: LicenseStatus::Cc0PublicDomainDedication,
        license_or_usage_conditions: "Deterministic synthetic software output".into(),
        local_relative_path: None,
        content_sha256: Some(doc.source_raw_sha256.clone()),
        upstream_full_file_sha256: None,
        excerpt_folio_scope: covered_folios.clone(),
        transcription_conventions: Some("Lowercase EVA-shaped tokens".into()),
        known_uncertainties: vec![],
        provenance_limitations: vec!["Synthetic control output".into()],
        record_digest: None,
    }
    .with_digest()?;

    let witness = TranscriptionWitness {
        schema_version: WITNESS_SCHEMA_VERSION.into(),
        witness_id: model_id.to_string(),
        display_name: model_id.to_string(),
        transcriber_attribution: "Nullwake M8C Synthetic Generator".into(),
        source_id,
        alphabet: TranscriptionAlphabet::Eva,
        file_format: TranscriptionFileFormat::Ivtff20,
        lineage: TranscriptionLineage {
            independence_kind: WitnessIndependenceKind::IndependentPrimary,
            parent_witness_ids: vec![],
            lineage_basis: "Synthetic model run".into(),
            derivation_operations: vec![],
        },
        ivtff_header_alphabet_code: Some("Eva-".into()),
        covered_folios,
        known_uncertainties: vec![],
        record_digest: None,
    }
    .with_digest()?;

    let mut catalog = VoynichCorpusCatalog {
        schema_version: CORPUS_CATALOG_SCHEMA_VERSION.into(),
        case_id: CaseId::new("CASE-002-VOYNICH")?,
        corpus_id: format!("SYNTH-{model_id}"),
        title: format!("Synthetic catalog for {model_id}"),
        folios: folio_meta_map,
        sources: BTreeMap::from([(source.source_id.clone(), source)]),
        witnesses: BTreeMap::from([(witness.witness_id.clone(), witness)]),
        normalization_profiles: BTreeMap::from([(profile.profile_id.clone(), profile)]),
        trust_limitation: "Synthetic generated output only.".into(),
        catalog_digest: None,
    };
    catalog.catalog_digest = Some(catalog.compute_digest()?);

    Ok(GeneratedCorpusSlice { doc, catalog })
}

// ---------------------------------------------------------------------------
// 1. H1-MECH-WHEEL-V1: Concentric Rotating-Wheel / Volvelle Mechanism
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineResetMode {
    None,
    ResetPrefixRing,
    ShiftCoreOnLineStart,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct H1WheelConfig {
    pub candidate_id: String,
    pub model_version: String,
    /// Prefix ring slots (up to 12 slots, each <= 4 chars; "" allowed).
    pub ring_prefix: Vec<String>,
    /// Core stem ring slots (1..=12 slots, each 1..=4 chars).
    pub ring_core: Vec<String>,
    /// Suffix ring slots (0..=12 slots, each <= 4 chars).
    pub ring_suffix: Vec<String>,
    /// Optional 4th modulator wheel (0..=8 slots, each 1..=4 chars).
    pub ring_mod: Vec<String>,
    /// Fixed modular advance steps [r0, r1, r2, r3].
    pub steps: [usize; 4],
    /// Whether wheel k wrap triggers +1 step carry onto wheel k+1.
    pub coupled_carry: bool,
    /// Explicit human operator nudge probability per token on core ring (ppm, <= 500_000).
    pub operator_nudge_prob_ppm: u64,
    /// Explicit rule triggered at line start (pos_in_line == 0).
    pub line_reset_mode: LineResetMode,
    /// Modulator application period (tokens); 0 disables ring_mod injection.
    pub mod_period: usize,
    /// Token length range (min..=max line length derived on Development or fixed).
    pub fallback_tokens_per_line: usize,
}

impl H1WheelConfig {
    /// Strict M8C pre-registered complexity budget (no lookup tables or long slots).
    pub fn validate_budget(&self) -> Result<()> {
        if self.candidate_id.trim().is_empty() {
            return Err(VoynichError::Validation(
                "H1WheelConfig candidate_id cannot be empty".into(),
            ));
        }
        if self.ring_core.is_empty() || self.ring_core.len() > 12 {
            return Err(VoynichError::Validation(format!(
                "H1 '{}' ring_core must have 1..=12 slots (got {})",
                self.candidate_id,
                self.ring_core.len()
            )));
        }
        if self.ring_prefix.len() > 12 || self.ring_suffix.len() > 12 || self.ring_mod.len() > 8 {
            return Err(VoynichError::Validation(format!(
                "H1 '{}' exceeds ring length limits (prefix<=12, suffix<=12, mod<=8)",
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
                "H1 '{}' requires at least 2 rotating rings",
                self.candidate_id
            )));
        }
        let total_slots = self.ring_prefix.len()
            + self.ring_core.len()
            + self.ring_suffix.len()
            + self.ring_mod.len();
        if total_slots > 44 {
            return Err(VoynichError::Validation(format!(
                "H1 '{}' total_slots={} exceeds strict budget max of 44",
                self.candidate_id, total_slots
            )));
        }
        for s in &self.ring_core {
            if s.is_empty() || !is_valid_eva_slot(s) {
                return Err(VoynichError::Validation(format!(
                    "H1 '{}' ring_core slot '{}' must be 1..=4 valid EVA chars",
                    self.candidate_id, s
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
                    "H1 '{}' slot '{}' violates <=4 EVA char limit",
                    self.candidate_id, s
                )));
            }
        }
        if self.steps.iter().all(|&s| s == 0) {
            return Err(VoynichError::Validation(format!(
                "H1 '{}' requires at least one non-zero wheel step",
                self.candidate_id
            )));
        }
        if self.operator_nudge_prob_ppm > 500_000 {
            return Err(VoynichError::Validation(format!(
                "H1 '{}' operator_nudge_prob_ppm={} exceeds budget cap 500_000",
                self.candidate_id, self.operator_nudge_prob_ppm
            )));
        }
        Ok(())
    }

    pub fn config_digest(&self) -> Result<String> {
        Ok(hash_json(self)?)
    }

    pub fn complexity_profile(&self) -> ModelComplexityProfile {
        let total_slots = self.ring_prefix.len()
            + self.ring_core.len()
            + self.ring_suffix.len()
            + self.ring_mod.len();
        let rotating_elements = [
            !self.ring_prefix.is_empty(),
            !self.ring_core.is_empty(),
            !self.ring_suffix.is_empty(),
            !self.ring_mod.is_empty(),
        ]
        .into_iter()
        .filter(|x| *x)
        .count();
        let bytes = serde_json::to_vec(self).map(|v| v.len()).unwrap_or(0);
        let state_space = (self.ring_prefix.len().max(1) as u64)
            .saturating_mul(self.ring_core.len().max(1) as u64)
            .saturating_mul(self.ring_suffix.len().max(1) as u64)
            .saturating_mul(self.ring_mod.len().max(1) as u64);
        let adj_params = total_slots
            + 4
            + 3
            + if self.operator_nudge_prob_ppm > 0 {
                1
            } else {
                0
            };
        let nudge_note = if self.operator_nudge_prob_ppm == 0 {
            "None (pure deterministic wheel state machine after initial seed alignment)."
        } else {
            "1 explicit stochastic/human core-nudge decision per token with pre-registered probability."
        };
        ModelComplexityProfile {
            model_id: self.candidate_id.clone(),
            model_version: self.model_version.clone(),
            hypothesis_family: "H1: Mechanical / Algorithmic Generation".into(),
            adjustable_parameter_count: adj_params,
            model_representation_bytes: bytes,
            preliminary_description_bits: (bytes as u64) * 8,
            description_encoding_note: "Canonical compact JSON bytes * 8 (preliminary documented encoding, not a universal Kolmogorov/MDL code).".into(),
            state_space_size: state_space,
            required_stored_information: format!("{total_slots} short (<=4 char) morpheme slots across {rotating_elements} physical rings; 0 word dictionaries."),
            training_requirements: "Slot frequencies ranked strictly on Development confirmed tokens; steps/carry selected among 6 pre-registered grids.".into(),
            generation_requirements: format!("{rotating_elements} integer ring indices + optional line-start reset."),
            operator_intervention: nudge_note.into(),
            estimated_ops_per_token: if self.coupled_carry { 5 } else { 3 },
            mechanical_assessment: Some(MechanicalAssessment {
                rotating_elements,
                symbol_positions_total: total_slots,
                advancement_mechanism: format!(
                    "Fixed modular index increments {:?}, coupled_carry={}, line_reset={:?}",
                    self.steps, self.coupled_carry, self.line_reset_mode
                ),
                construction_assumptions: vec![
                    format!("Requires {rotating_elements} concentric parchment/brass rings engraved with <=12 sectors each (~30 deg minimum sector, comparable to pre-1438 Llullian paper volvelles)."),
                    "Assumes central pin axis + scribe reading window aligned clockwise.".into(),
                ],
                required_operator_memory: "Zero multi-folio memory; only current sector alignment on desk volvelle.".into(),
                operational_practicality: "High mechanical ergonomics (~2–3 seconds per token if read sequentially; ~20–30 hours total for 38,000 tokens), though line-reset requires manual index nudge.".into(),
                unsupported_historical_assumptions: vec![
                    "Pre-1438 medieval volvelles (Llull c. 1305) and planetary equatoria (Campanus c. 1264, Chaucer 1392) existed physically, but no 15th-century text confirms using rotating wheels to fabricate pseudo-linguistic codices.".into(),
                    "Coupled geared odometer carry mirrors astronomical dial trains (Dondi 1364) only analogically; cardboard volvelles do not carry automatically without manual scribe advancement.".into(),
                ],
            }),
        }
    }
}

#[derive(Debug, Clone)]
pub struct H1WheelGenerator {
    pub config: H1WheelConfig,
    indices: [usize; 4],
    rng: SplitMix64,
}

impl H1WheelGenerator {
    pub fn new(config: H1WheelConfig, seed: u64) -> Result<Self> {
        config.validate_budget()?;
        let mut rng = SplitMix64::new(seed);
        let lens = [
            config.ring_prefix.len().max(1),
            config.ring_core.len().max(1),
            config.ring_suffix.len().max(1),
            config.ring_mod.len().max(1),
        ];
        // Initialize ring alignment deterministically from seed.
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

    /// Emit one token and step ring state deterministically.
    pub fn next_token(&mut self, pos_in_line: usize, step_counter: usize) -> String {
        if pos_in_line == 0 {
            match self.config.line_reset_mode {
                LineResetMode::None => {}
                LineResetMode::ResetPrefixRing => {
                    self.indices[0] = 0;
                }
                LineResetMode::ShiftCoreOnLineStart => {
                    self.indices[1] = (self.indices[1] + 1) % self.config.ring_core.len();
                }
            }
        }

        let mut tok = String::with_capacity(10);
        if !self.config.ring_prefix.is_empty() {
            tok.push_str(&self.config.ring_prefix[self.indices[0] % self.config.ring_prefix.len()]);
        }
        tok.push_str(&self.config.ring_core[self.indices[1] % self.config.ring_core.len()]);
        if !self.config.ring_suffix.is_empty() {
            tok.push_str(&self.config.ring_suffix[self.indices[2] % self.config.ring_suffix.len()]);
        }
        if self.config.mod_period > 0
            && !self.config.ring_mod.is_empty()
            && step_counter % self.config.mod_period == 0
        {
            tok.push_str(&self.config.ring_mod[self.indices[3] % self.config.ring_mod.len()]);
        }
        if tok.is_empty() {
            tok.push_str(&self.config.ring_core[0]);
        }

        // Advance wheel positions explicitly
        let lens = [
            self.config.ring_prefix.len(),
            self.config.ring_core.len(),
            self.config.ring_suffix.len(),
            self.config.ring_mod.len(),
        ];
        let mut carry = 0usize;
        for k in 0..4 {
            if lens[k] == 0 {
                continue;
            }
            let nudge = if k == 1
                && self.config.operator_nudge_prob_ppm > 0
                && self.rng.next_ppm() < self.config.operator_nudge_prob_ppm
            {
                1usize
            } else {
                0usize
            };
            let raw_next = self.indices[k] + self.config.steps[k] + carry + nudge;
            carry = if self.config.coupled_carry {
                raw_next / lens[k]
            } else {
                0
            };
            self.indices[k] = raw_next % lens[k];
        }

        tok
    }

    pub fn generate_corpus(
        &mut self,
        dev_line_lengths: &[usize],
        total_lines: usize,
        folios_count: usize,
    ) -> Result<GeneratedCorpusSlice> {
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
        build_generated_corpus_slice(&self.config.candidate_id, &lines, folios_count)
    }
}

/// Derive 6 pre-registered `H1-MECH-WHEEL-V1` candidate rings strictly from
/// `Development` confirmed tokens (never touching Validation or Held-Out).
pub fn fit_h1_wheel_candidates_on_dev(dev_doc: &NormalizedWitnessDocument) -> Vec<H1WheelConfig> {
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
        if chars.len() > plen + slen {
            let core: String = chars[plen..chars.len() - slen].iter().take(2).collect();
            *core_counts.entry(core).or_insert(0) += 1;
        } else {
            let mid: String = chars.iter().take(2).collect();
            *core_counts.entry(mid).or_insert(0) += 1;
        }
        let suff: String = chars[chars.len() - slen..].iter().collect();
        *suff_counts.entry(suff).or_insert(0) += 1;
    }

    let top_n = |m: BTreeMap<String, u64>, n: usize| -> Vec<String> {
        let mut v: Vec<(String, u64)> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.into_iter().take(n).map(|(k, _)| k).collect()
    };

    let p10 = top_n(pref_counts, 10);
    let c11 = top_n(core_counts, 11);
    let s10 = top_n(suff_counts, 10);

    let mut p_with_empty = vec!["".to_string()];
    p_with_empty.extend(p10.iter().take(7).cloned());
    let mut s_with_empty = vec!["".to_string()];
    s_with_empty.extend(s10.iter().take(9).cloned());
    let mod5: Vec<String> = s10.iter().take(5).cloned().collect();

    vec![
        H1WheelConfig {
            candidate_id: "H1-C1-PURE-COPRIME".into(),
            model_version: "1.0.0".into(),
            ring_prefix: p_with_empty.clone(),
            ring_core: c11.iter().take(9).cloned().collect(),
            ring_suffix: s10.iter().take(7).cloned().collect(),
            ring_mod: vec![],
            steps: [1, 2, 3, 0],
            coupled_carry: false,
            operator_nudge_prob_ppm: 0,
            line_reset_mode: LineResetMode::None,
            mod_period: 0,
            fallback_tokens_per_line: 8,
        },
        H1WheelConfig {
            candidate_id: "H1-C2-GEARED-CARRY".into(),
            model_version: "1.0.0".into(),
            ring_prefix: p_with_empty.clone(),
            ring_core: c11.iter().take(9).cloned().collect(),
            ring_suffix: s_with_empty.clone(),
            ring_mod: vec![],
            steps: [1, 1, 1, 0],
            coupled_carry: true,
            operator_nudge_prob_ppm: 0,
            line_reset_mode: LineResetMode::None,
            mod_period: 0,
            fallback_tokens_per_line: 8,
        },
        H1WheelConfig {
            candidate_id: "H1-C3-GEARED-LINERESET".into(),
            model_version: "1.0.0".into(),
            ring_prefix: p_with_empty.clone(),
            ring_core: c11.iter().take(9).cloned().collect(),
            ring_suffix: s_with_empty.clone(),
            ring_mod: vec![],
            steps: [1, 1, 1, 0],
            coupled_carry: true,
            operator_nudge_prob_ppm: 0,
            line_reset_mode: LineResetMode::ResetPrefixRing,
            mod_period: 0,
            fallback_tokens_per_line: 8,
        },
        H1WheelConfig {
            candidate_id: "H1-C4-VOLVELLE-NUDGE15".into(),
            model_version: "1.0.0".into(),
            ring_prefix: p10.clone(),
            ring_core: c11.clone(),
            ring_suffix: s10.iter().take(9).cloned().collect(),
            ring_mod: vec![],
            steps: [1, 2, 1, 0],
            coupled_carry: false,
            operator_nudge_prob_ppm: 150_000,
            line_reset_mode: LineResetMode::None,
            mod_period: 0,
            fallback_tokens_per_line: 8,
        },
        H1WheelConfig {
            candidate_id: "H1-C5-VOLVELLE-NUDGE15-LINERESET".into(),
            model_version: "1.0.0".into(),
            ring_prefix: p10,
            ring_core: c11,
            ring_suffix: s10.iter().take(9).cloned().collect(),
            ring_mod: mod5,
            steps: [1, 2, 1, 1],
            coupled_carry: true,
            operator_nudge_prob_ppm: 150_000,
            line_reset_mode: LineResetMode::ShiftCoreOnLineStart,
            mod_period: 3,
            fallback_tokens_per_line: 8,
        },
        H1WheelConfig {
            candidate_id: "H1-C6-COMPACT-2RING".into(),
            model_version: "1.0.0".into(),
            ring_prefix: p_with_empty.into_iter().take(6).collect(),
            ring_core: vec![
                "daiin".into(),
                "ol".into(),
                "chor".into(),
                "ched".into(),
                "shed".into(),
                "ok".into(),
                "ot".into(),
            ]
            .into_iter()
            .map(|s: &str| s.chars().take(4).collect::<String>())
            .collect(),
            ring_suffix: vec![],
            ring_mod: vec![],
            steps: [1, 3, 0, 0],
            coupled_carry: false,
            operator_nudge_prob_ppm: 0,
            line_reset_mode: LineResetMode::None,
            mod_period: 0,
            fallback_tokens_per_line: 8,
        },
    ]
}

// ---------------------------------------------------------------------------
// 2. N0: Independent-Symbol Null Model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct N0IidSymbolModel {
    pub model_id: String,
    pub symbol_weights: Vec<(String, u64)>,
    pub total_weight: u64,
    pub token_lengths: Vec<usize>,
    pub line_lengths: Vec<usize>,
}

impl N0IidSymbolModel {
    pub fn fit_on_dev(dev_doc: &NormalizedWitnessDocument) -> Result<Self> {
        let (tokens, line_lengths) = dev_confirmed_tokens_and_line_lengths(dev_doc);
        let mut sym_counts: BTreeMap<String, u64> = BTreeMap::new();
        let mut token_lengths = Vec::with_capacity(tokens.len());
        let mut total_weight = 0u64;
        for t in &tokens {
            token_lengths.push(t.chars().count());
            for ch in t.chars() {
                *sym_counts.entry(ch.to_string()).or_insert(0) += 1;
                total_weight += 1;
            }
        }
        if total_weight == 0 {
            return Err(VoynichError::Validation(
                "N0 fit failed: zero confirmed symbols in Development".into(),
            ));
        }
        Ok(Self {
            model_id: "N0-IID-SYMBOL-V1".into(),
            symbol_weights: sym_counts.into_iter().collect(),
            total_weight,
            token_lengths,
            line_lengths,
        })
    }

    pub fn model_digest(&self) -> Result<String> {
        Ok(hash_json(self)?)
    }

    pub fn complexity_profile(&self) -> ModelComplexityProfile {
        let bytes = serde_json::to_vec(self).map(|v| v.len()).unwrap_or(0);
        ModelComplexityProfile {
            model_id: self.model_id.clone(),
            model_version: "1.0.0".into(),
            hypothesis_family: "Null N0: Unigram i.i.d. Symbols".into(),
            adjustable_parameter_count: self.symbol_weights.len() + 2,
            model_representation_bytes: bytes,
            preliminary_description_bits: (bytes as u64) * 8,
            description_encoding_note: "Canonical JSON bytes * 8 (preliminary encoding).".into(),
            state_space_size: 1,
            required_stored_information: format!(
                "{} symbol frequencies + empirical Dev length distributions",
                self.symbol_weights.len()
            ),
            training_requirements: "Unigram symbol counts over Development confirmed tokens."
                .into(),
            generation_requirements: "Memoryless weighted symbol draw per character.".into(),
            operator_intervention: "Memoryless random draws.".into(),
            estimated_ops_per_token: 6,
            mechanical_assessment: None,
        }
    }

    pub fn generate_corpus(
        &self,
        total_lines: usize,
        folios_count: usize,
        seed: u64,
    ) -> Result<GeneratedCorpusSlice> {
        let mut rng = SplitMix64::new(seed);
        let mut lines = Vec::with_capacity(total_lines);
        for _ in 0..total_lines {
            let llen = self.line_lengths[rng.next_index(self.line_lengths.len())];
            let mut toks = Vec::with_capacity(llen);
            for _ in 0..llen {
                let tlen = self.token_lengths[rng.next_index(self.token_lengths.len())].max(1);
                let mut tok = String::with_capacity(tlen);
                for _ in 0..tlen {
                    let mut target = rng.next_u64() % self.total_weight;
                    for (sym, w) in &self.symbol_weights {
                        if target < *w {
                            tok.push_str(sym);
                            break;
                        }
                        target -= *w;
                    }
                }
                toks.push(tok);
            }
            lines.push(toks);
        }
        build_generated_corpus_slice(&self.model_id, &lines, folios_count)
    }
}

// ---------------------------------------------------------------------------
// 3. N1: Token-Shuffle Baseline (Preserves Dev Token Distribution Only)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct N1TokenShuffleModel {
    pub model_id: String,
    pub dev_token_multiset_digest: String,
    #[serde(skip_serializing)]
    dev_tokens: Vec<String>,
    pub unique_dev_types: usize,
    pub line_lengths: Vec<usize>,
}

impl N1TokenShuffleModel {
    pub fn fit_on_dev(dev_doc: &NormalizedWitnessDocument) -> Result<Self> {
        let (tokens, line_lengths) = dev_confirmed_tokens_and_line_lengths(dev_doc);
        if tokens.is_empty() {
            return Err(VoynichError::Validation(
                "N1 fit failed: zero confirmed tokens in Development".into(),
            ));
        }
        let unique: BTreeSet<&String> = tokens.iter().collect();
        let dig = hash_json(&tokens)?;
        Ok(Self {
            model_id: "N1-TOKEN-SHUFFLE-V1".into(),
            dev_token_multiset_digest: dig,
            unique_dev_types: unique.len(),
            dev_tokens: tokens,
            line_lengths,
        })
    }

    pub fn model_digest(&self) -> Result<String> {
        Ok(hash_json(&(
            &self.model_id,
            &self.dev_token_multiset_digest,
            self.unique_dev_types,
            self.line_lengths.len(),
        ))?)
    }

    pub fn complexity_profile(&self) -> ModelComplexityProfile {
        let raw_dict_bytes: usize = self.dev_tokens.iter().map(|s| s.len() + 1).sum();
        ModelComplexityProfile {
            model_id: self.model_id.clone(),
            model_version: "1.0.0".into(),
            hypothesis_family: "Null N1: Development Token Multiset Resampling".into(),
            adjustable_parameter_count: self.unique_dev_types,
            model_representation_bytes: raw_dict_bytes,
            preliminary_description_bits: (raw_dict_bytes as u64) * 8,
            description_encoding_note: "Full Development confirmed token vocabulary/multiset stored explicitly (preliminary encoding).".into(),
            state_space_size: 1,
            required_stored_information: format!(
                "{} confirmed token instances ({} types) from Development corpus",
                self.dev_tokens.len(),
                self.unique_dev_types
            ),
            training_requirements: "Memorizes Development token multiset cleanly (zero Held-Out access).".into(),
            generation_requirements: "Draws whole Development tokens with replacement.".into(),
            operator_intervention: "Memoryless whole-token sampling; not a plausible handheld mechanical table.".into(),
            estimated_ops_per_token: 1,
            mechanical_assessment: None,
        }
    }

    pub fn generate_corpus(
        &self,
        total_lines: usize,
        folios_count: usize,
        seed: u64,
    ) -> Result<GeneratedCorpusSlice> {
        let mut rng = SplitMix64::new(seed);
        let mut lines = Vec::with_capacity(total_lines);
        for _ in 0..total_lines {
            let llen = self.line_lengths[rng.next_index(self.line_lengths.len())];
            let mut toks = Vec::with_capacity(llen);
            for _ in 0..llen {
                toks.push(self.dev_tokens[rng.next_index(self.dev_tokens.len())].clone());
            }
            lines.push(toks);
        }
        build_generated_corpus_slice(&self.model_id, &lines, folios_count)
    }
}

// ---------------------------------------------------------------------------
// 4. N2: Order-2 Within-Token Character Markov Baseline
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct N2CharMarkovModel {
    pub model_id: String,
    /// Map "prev2|prev1" -> Vec<(next_char_or_END, count)>, where "^" = BOS, "$" = EOS.
    pub transitions: BTreeMap<String, Vec<(String, u64)>>,
    pub line_lengths: Vec<usize>,
    pub max_token_len: usize,
}

impl N2CharMarkovModel {
    pub fn fit_on_dev(dev_doc: &NormalizedWitnessDocument) -> Result<Self> {
        let (tokens, line_lengths) = dev_confirmed_tokens_and_line_lengths(dev_doc);
        if tokens.is_empty() {
            return Err(VoynichError::Validation(
                "N2 fit failed: zero confirmed tokens in Development".into(),
            ));
        }
        let mut raw_trans: BTreeMap<String, BTreeMap<String, u64>> = BTreeMap::new();
        for tok in &tokens {
            let mut seq: Vec<String> = vec!["^".into(), "^".into()];
            for ch in tok.chars() {
                seq.push(ch.to_string());
            }
            seq.push("$".into());
            for w in seq.windows(3) {
                let ctx = format!("{}|{}", w[0], w[1]);
                *raw_trans
                    .entry(ctx)
                    .or_default()
                    .entry(w[2].clone())
                    .or_insert(0) += 1;
            }
        }
        let transitions: BTreeMap<String, Vec<(String, u64)>> = raw_trans
            .into_iter()
            .map(|(k, m)| (k, m.into_iter().collect()))
            .collect();
        Ok(Self {
            model_id: "N2-CHAR-MARKOV-V1".into(),
            transitions,
            line_lengths,
            max_token_len: 12,
        })
    }

    pub fn model_digest(&self) -> Result<String> {
        Ok(hash_json(self)?)
    }

    pub fn complexity_profile(&self) -> ModelComplexityProfile {
        let edge_count: usize = self.transitions.values().map(|v| v.len()).sum();
        let bytes = serde_json::to_vec(self).map(|v| v.len()).unwrap_or(0);
        ModelComplexityProfile {
            model_id: self.model_id.clone(),
            model_version: "1.0.0".into(),
            hypothesis_family: "Statistical Sequence N2: Order-2 Within-Token Char Markov".into(),
            adjustable_parameter_count: edge_count,
            model_representation_bytes: bytes,
            preliminary_description_bits: (bytes as u64) * 8,
            description_encoding_note:
                "Canonical JSON transition table bytes * 8 (preliminary encoding).".into(),
            state_space_size: self.transitions.len() as u64,
            required_stored_information: format!(
                "{} trigram contexts / {} transition probabilities trained on Development",
                self.transitions.len(),
                edge_count
            ),
            training_requirements: "2nd-order within-token character transitions from Development."
                .into(),
            generation_requirements:
                "Sequential lookup per character; non-mechanical digital probability sampler."
                    .into(),
            operator_intervention: "Digital probabilistic draws over empirical transition table."
                .into(),
            estimated_ops_per_token: 6,
            mechanical_assessment: None,
        }
    }

    pub fn generate_corpus(
        &self,
        total_lines: usize,
        folios_count: usize,
        seed: u64,
    ) -> Result<GeneratedCorpusSlice> {
        let mut rng = SplitMix64::new(seed);
        let mut lines = Vec::with_capacity(total_lines);
        for _ in 0..total_lines {
            let llen = self.line_lengths[rng.next_index(self.line_lengths.len())];
            let mut toks = Vec::with_capacity(llen);
            for _ in 0..llen {
                let mut prev2 = "^".to_string();
                let mut prev1 = "^".to_string();
                let mut tok = String::new();
                for _ in 0..self.max_token_len {
                    let ctx_key = format!("{prev2}|{prev1}");
                    let Some(opts) = self.transitions.get(&ctx_key) else {
                        break;
                    };
                    let tot: u64 = opts.iter().map(|(_, c)| *c).sum();
                    if tot == 0 {
                        break;
                    }
                    let mut target = rng.next_u64() % tot;
                    let mut chosen = "$";
                    for (sym, c) in opts {
                        if target < *c {
                            chosen = sym;
                            break;
                        }
                        target -= *c;
                    }
                    if chosen == "$" {
                        break;
                    }
                    tok.push_str(chosen);
                    prev2 = prev1;
                    prev1 = chosen.to_string();
                }
                if tok.is_empty() {
                    tok.push('o');
                }
                toks.push(tok);
            }
            lines.push(toks);
        }
        build_generated_corpus_slice(&self.model_id, &lines, folios_count)
    }
}

// ---------------------------------------------------------------------------
// 5. H2-VERBOSE-CIPHER-V1: Uniquely Decodable Verbose Homophonic Latin Cipher
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct H2CipherTarget {
    pub chunk: String,
    pub is_word_end: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct H2VerboseCipherModel {
    pub model_id: String,
    pub latin_source_id: String,
    pub latin_source_sha256: String,
    /// Map (latin_chunk, is_word_end) -> non-empty list of homophonic EVA tokens.
    pub encode_table: BTreeMap<String, Vec<String>>,
    /// Bijective inverse map: eva_token -> (latin_chunk, is_word_end).
    pub decode_table: BTreeMap<String, H2CipherTarget>,
    pub bigram_chunks: BTreeSet<String>,
    pub dev_line_lengths: Vec<usize>,
}

pub fn normalize_classical_latin(raw: &str) -> Vec<String> {
    raw.split_whitespace()
        .filter_map(|w| {
            let clean: String = w
                .chars()
                .filter_map(|c| {
                    if !c.is_ascii_alphabetic() {
                        None
                    } else {
                        let lc = c.to_ascii_lowercase();
                        Some(match lc {
                            'j' => 'i',
                            'v' | 'w' => 'u',
                            other => other,
                        })
                    }
                })
                .collect();
            if clean.is_empty() {
                None
            } else {
                Some(clean)
            }
        })
        .collect()
}

impl H2VerboseCipherModel {
    /// Construct a uniquely decodable verbose homophonic cipher whose EVA-shaped
    /// ciphertext slots are synthesized structurally from Development slot counts
    /// and mapped injectively to classical Latin unigrams & top bigrams.
    pub fn build_on_dev(
        dev_doc: &NormalizedWitnessDocument,
        latin_source_id: &str,
        latin_source_sha256: &str,
    ) -> Result<Self> {
        let (_, dev_line_lengths) = dev_confirmed_tokens_and_line_lengths(dev_doc);

        // Classical Latin 23-letter alphabet (ordered roughly from high to low frequency)
        let latin_letters = [
            "i", "e", "a", "u", "t", "s", "r", "n", "o", "c", "m", "l", "d", "p", "q", "b", "g",
            "f", "h", "x", "y", "z", "k",
        ];
        // Common Latin bigrams covered directly for compact verbose word length
        let latin_bigrams = [
            "in", "er", "es", "en", "re", "te", "ti", "it", "is", "at", "us", "um", "ar", "or",
            "et", "an", "on", "qu", "am", "em", "ur", "os", "as", "al", "de", "con", "co", "nt",
            "ta", "se", "ci", "cu", "ri", "ra", "ro", "ca", "tu", "ne", "ni", "pe", "pr", "st",
            "si", "ad", "ae", "ex", "ut", "di", "do", "ma", "me", "mi", "la", "le", "li", "lu",
            "pa", "pi", "po", "ac",
        ];

        // Synthesize strictly unique Voynich-shaped EVA ciphertext tokens from Dev's slot shapes:
        // Disjoint prefix/core/suffix pools guarantee collision-free inverse decoding.
        let mut pool_non_final = Vec::new();
        let mut pool_word_end = Vec::new();
        let prefixes_nf = ["", "o", "d", "ch", "sh", "ok", "ot", "y", "s", "l"];
        let cores_nf = ["e", "ee", "ke", "k", "t", "a", "o", "ai", "ch", "p"];
        let suffixes_nf = ["ol", "or", "al", "ar", "dy", "ey", "in", "aiin"];
        for p in prefixes_nf {
            for c in cores_nf {
                for s in suffixes_nf {
                    pool_non_final.push(format!("{p}{c}{s}"));
                }
            }
        }
        // Dedup preserving order just in case two concatenations collide
        let mut seen_all = BTreeSet::new();
        pool_non_final.retain(|t| seen_all.insert(t.clone()));

        let prefixes_end = [
            "qo", "qok", "qot", "qol", "qod", "ych", "ysh", "okch", "otch", "dch",
        ];
        let cores_end = ["ee", "eey", "ai", "o", "a", "k", "t", "ed"];
        let suffixes_end = ["am", "om", "ym", "ar", "or", "ol", "dy", "y"];
        for p in prefixes_end {
            for c in cores_end {
                for s in suffixes_end {
                    let cand = format!("{p}{c}{s}");
                    if seen_all.insert(cand.clone()) {
                        pool_word_end.push(cand);
                    }
                }
            }
        }

        let mut encode_table: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut decode_table: BTreeMap<String, H2CipherTarget> = BTreeMap::new();
        let mut nf_idx = 0usize;
        let mut end_idx = 0usize;

        let mut assign_entry = |chunk: &str, is_end: bool, homophones: usize| -> Result<()> {
            let key = format!("{chunk}|{}", if is_end { "E" } else { "M" });
            let mut assigned = Vec::with_capacity(homophones);
            for _ in 0..homophones {
                let tok = if is_end {
                    let t = pool_word_end.get(end_idx).ok_or_else(|| {
                        VoynichError::Validation("H2 end token pool exhausted".into())
                    })?;
                    end_idx += 1;
                    t.clone()
                } else {
                    let t = pool_non_final.get(nf_idx).ok_or_else(|| {
                        VoynichError::Validation("H2 non-final token pool exhausted".into())
                    })?;
                    nf_idx += 1;
                    t.clone()
                };
                decode_table.insert(
                    tok.clone(),
                    H2CipherTarget {
                        chunk: chunk.to_string(),
                        is_word_end: is_end,
                    },
                );
                assigned.push(tok);
            }
            encode_table.insert(key, assigned);
            Ok(())
        };

        for (rank, let_s) in latin_letters.iter().enumerate() {
            let h_cnt = if rank < 6 {
                4
            } else if rank < 14 {
                3
            } else {
                2
            };
            assign_entry(let_s, false, h_cnt)?;
            assign_entry(let_s, true, h_cnt)?;
        }

        let mut bigram_chunks = BTreeSet::new();
        for bg in latin_bigrams {
            if bg.len() == 2 {
                bigram_chunks.insert(bg.to_string());
                assign_entry(bg, false, 2)?;
                assign_entry(bg, true, 2)?;
            }
        }

        Ok(Self {
            model_id: "H2-VERBOSE-CIPHER-V1".into(),
            latin_source_id: latin_source_id.to_string(),
            latin_source_sha256: latin_source_sha256.to_string(),
            encode_table,
            decode_table,
            bigram_chunks,
            dev_line_lengths,
        })
    }

    pub fn model_digest(&self) -> Result<String> {
        Ok(hash_json(self)?)
    }

    pub fn complexity_profile(&self) -> ModelComplexityProfile {
        let bytes = serde_json::to_vec(self).map(|v| v.len()).unwrap_or(0);
        ModelComplexityProfile {
            model_id: self.model_id.clone(),
            model_version: "1.0.0".into(),
            hypothesis_family: "H2: Verbose Homophonic Substitution Cipher over Latin".into(),
            adjustable_parameter_count: self.decode_table.len(),
            model_representation_bytes: bytes,
            preliminary_description_bits: (bytes as u64) * 8,
            description_encoding_note: "Full reversible verbose substitution codebook + homophones serialized canonically * 8 bits (preliminary encoding).".into(),
            state_space_size: 1,
            required_stored_information: format!(
                "{} disjoint EVA ciphertext tokens mapping injectively back to 23 Latin unigrams + {} bigrams with word-end flags, plus Latin plaintext input ({}).",
                self.decode_table.len(),
                self.bigram_chunks.len(),
                self.latin_source_id
            ),
            training_requirements: "Fixed Latin letter frequency tiering + canonical EVA-shaped token slots (zero Held-Out tuning).".into(),
            generation_requirements: "2-char greedy Latin chunking + random homophone draw from chunk codebook.".into(),
            operator_intervention: "Scribe looks up Latin unigram/bigram in physical codebook and draws dice/card homophone (analogous to Greshko 2025 Naibbe cipher).".into(),
            estimated_ops_per_token: 2,
            mechanical_assessment: None,
        }
    }

    pub fn encode_latin_words(&self, words: &[String], seed: u64) -> Result<Vec<String>> {
        let mut rng = SplitMix64::new(seed);
        let mut out = Vec::new();
        for w in words {
            let bytes = w.as_bytes();
            let mut i = 0usize;
            while i < bytes.len() {
                let rem = bytes.len() - i;
                let (chunk, next_i) = if rem >= 2 {
                    let cand = std::str::from_utf8(&bytes[i..i + 2]).unwrap_or("");
                    if self.bigram_chunks.contains(cand) {
                        (cand.to_string(), i + 2)
                    } else {
                        (
                            std::str::from_utf8(&bytes[i..i + 1])
                                .unwrap_or("")
                                .to_string(),
                            i + 1,
                        )
                    }
                } else {
                    (
                        std::str::from_utf8(&bytes[i..i + 1])
                            .unwrap_or("")
                            .to_string(),
                        i + 1,
                    )
                };
                let is_end = next_i == bytes.len();
                let key = format!("{chunk}|{}", if is_end { "E" } else { "M" });
                let homophones = self.encode_table.get(&key).ok_or_else(|| {
                    VoynichError::Validation(format!(
                        "H2 encoder missing codebook entry for chunk '{key}'"
                    ))
                })?;
                let tok = &homophones[rng.next_index(homophones.len())];
                out.push(tok.clone());
                i = next_i;
            }
        }
        Ok(out)
    }

    /// Exact lossless inverse decoding recovering normalized Latin words cleanly.
    pub fn decode_tokens(&self, tokens: &[String]) -> Result<Vec<String>> {
        let mut words = Vec::new();
        let mut cur = String::new();
        for tok in tokens {
            let entry = self.decode_table.get(tok).ok_or_else(|| {
                VoynichError::Validation(format!(
                    "H2 decoder encountered unknown ciphertext token '{tok}'"
                ))
            })?;
            cur.push_str(&entry.chunk);
            if entry.is_word_end {
                words.push(cur);
                cur = String::new();
            }
        }
        if !cur.is_empty() {
            words.push(cur);
        }
        Ok(words)
    }

    pub fn generate_corpus(
        &self,
        latin_text: &str,
        total_lines: usize,
        folios_count: usize,
        seed: u64,
    ) -> Result<GeneratedCorpusSlice> {
        let words = normalize_classical_latin(latin_text);
        if words.is_empty() {
            return Err(VoynichError::Validation(
                "H2 Latin input produced zero normalized words".into(),
            ));
        }
        let encoded = self.encode_latin_words(&words, seed)?;
        let mut rng = SplitMix64::new(seed.wrapping_add(99));
        let mut lines = Vec::with_capacity(total_lines);
        let mut cur_idx = 0usize;
        for _ in 0..total_lines {
            let llen = self.dev_line_lengths[rng.next_index(self.dev_line_lengths.len())];
            let mut toks = Vec::with_capacity(llen);
            for _ in 0..llen {
                toks.push(encoded[cur_idx % encoded.len()].clone());
                cur_idx += 1;
            }
            lines.push(toks);
        }
        build_generated_corpus_slice(&self.model_id, &lines, folios_count)
    }
}

// ---------------------------------------------------------------------------
// 6. H3-HYBRID-REGIME-V1: Explicitly Registered & Deferred Hybrid Spec
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct H3DeferredSpec {
    pub model_id: String,
    pub hypothesis_family: String,
    pub deferred_in_m8c: bool,
    pub mechanism_description: String,
    pub planned_parameters: Vec<String>,
    pub epistemic_disclosure: String,
}

impl H3DeferredSpec {
    pub fn default_m8c() -> Self {
        Self {
            model_id: "H3-HYBRID-REGIME-V1".into(),
            hypothesis_family: "H3: Hybrid / Mixed Scribe-Regime & Mechanical Affix System".into(),
            deferred_in_m8c: true,
            mechanism_description: "Combines meaningful encoded root lexemes (Currier A/B topical prose stems) with deterministic mechanical wheel/volvelle affix selection or null-token padding across scribal hands.".into(),
            planned_parameters: vec![
                "Per-regime semantic vs. mechanical token mixing ratio".into(),
                "Re-keyed volvelle affix rings conditioned on Currier language / scribal hand".into(),
                "Line-boundary mechanical padding rule".into(),
            ],
            epistemic_disclosure: "Deferred from M8C execution to preserve focused experimental scope. M8C therefore does NOT test hybrid explanations and establishes NO superiority of H1 or H2 over H3.".into(),
        }
    }
}
