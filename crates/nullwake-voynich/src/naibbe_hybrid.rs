//! M9B: Faithful Greshko (2025) Naibbe Cipher + Deterministic-Wheel `H3` Hybrid Evaluation.
//!
//! Evaluates three distinct scientific axes without modifying any prior locked module:
//! 1. **Prior-exposure vs architecture (`H2-NAIBBE-V2-78` vs `H2-NAIBBE-DEV-FIT`):**
//!    Separates Greshko's Voynich-B-tuned 414-cell tables from an architecture-identical
//!    6-table Naibbe cipher fitted strictly on M8B Development (`42f`) data.
//! 2. **Stochastic dice/cards vs deterministic wheel (`H2-NAIBBE-*` vs `H3-A/B`):**
//!    Replaces dice respacing and shuffled playing cards with a zero-PRNG 19-notch
//!    respacing wheel + 13-tooth `5:2:2:2:1:1` table wheel + `M8D1-C1` rhythm.
//! 3. **Compact mechanical-linguistic hybrid (`H3-C-COMPACT-VOLVELLE-CIPHER`):**
//!    A tiny Dev-fitted, zero-PRNG, 100%-lossless keyed volvelle cipher pairing a
//!    23-letter core stem table with rotating `M8D1-C1` prefix and disjoint mid/end
//!    suffix rings.
//!
//! All published Greshko (2025) tables are cited under Modified MIT License:
//! Greshko, Michael A. (2025). *The Naibbe cipher: a substitution cipher that encrypts
//! Latin and Italian as Voynich Manuscript-like ciphertext.* Cryptologia.
//! <https://doi.org/10.1080/01611194.2025.2566408>

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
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
use crate::normalize::NormalizedWitnessDocument;

pub const NAIBBE_HYBRID_REPORT_SCHEMA_VERSION: &str = "1.0.0";
pub const NAIBBE_TABLES: [&str; 6] = ["alpha", "beta1", "beta2", "beta3", "gamma1", "gamma2"];
pub const NAIBBE_STATES: [&str; 3] = ["unigram", "prefix", "suffix"];
/// Classical 23-letter Naibbe alphabet (`a..z` with `j->i`, `k->c`, `w->uu` removed).
pub const NAIBBE_ALPHABET: [char; 23] = [
    'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's', 't', 'u',
    'v', 'x', 'y', 'z',
];
/// Latin letter frequency rank used when assigning Dev-fitted tables.
const LATIN_FREQ_ORDER: [char; 23] = [
    'e', 'i', 'a', 'u', 't', 's', 'r', 'n', 'o', 'c', 'm', 'l', 'd', 'p', 'q', 'b', 'g', 'f', 'h',
    'x', 'y', 'z', 'v',
];
/// 13-tooth table wheel reproducing Greshko's `5:2:2:2:1:1` deck ratio deterministically.
pub const NAIBBE_WHEEL_13: [usize; 13] = [0, 1, 0, 2, 0, 3, 0, 4, 0, 1, 2, 3, 5];
/// 19-notch respacing wheel (`9` unigrams, `10` bigrams = `47.37%`, matching `17/36 = 47.22%`).
pub const NAIBBE_RESPACE_WHEEL_19: [bool; 19] = [
    false, true, false, true, false, true, false, true, false, true, false, true, false, true,
    false, true, false, true, false,
];
pub const DEFAULT_NAIBBE_MAX_RETRIES: usize = 10_000;
pub const EXPECTED_GRESHKO_CSV_SHA256: &str =
    "4e7cfd54b7ec66515d39a51e11ec97e8e19b643b0b189124eebc3982e707dcec";

// ---------------------------------------------------------------------------
// 1. Plaintext Normalization & Naibbe Table Provenance
// ---------------------------------------------------------------------------

/// Faithful port of Greshko's `clean_line` for ASCII Latin inputs:
/// strips non-letters, lowercases, and applies `w -> uu`, `j -> i`, `k -> c`.
pub fn normalize_naibbe_latin(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        if !c.is_ascii_alphabetic() {
            continue;
        }
        match c.to_ascii_lowercase() {
            'w' => out.push_str("uu"),
            'j' => out.push('i'),
            'k' => out.push('c'),
            other => out.push(other),
        }
    }
    out
}

/// Word-boundary-preserving Naibbe Latin normalization (for `H3-C-COMPACT-VOLVELLE-CIPHER`).
pub fn normalize_naibbe_latin_words(raw: &str) -> Vec<String> {
    raw.split_whitespace()
        .filter_map(|w| {
            let cleaned = normalize_naibbe_latin(w);
            if cleaned.is_empty() {
                None
            } else {
                Some(cleaned)
            }
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NaibbeTableMetadata {
    pub schema_version: String,
    pub source_id: String,
    pub title: String,
    pub source_url: String,
    pub upstream_repository: String,
    pub upstream_commit_sha: String,
    pub citation: String,
    pub license_and_attribution: String,
    pub retrieval_date_utc: String,
    pub local_relative_path: String,
    pub content_sha256: String,
    pub size_bytes: usize,
    pub entry_count: usize,
    pub external_voynich_b_prior_exposure: bool,
    pub prior_exposure_note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NaibbeTableOrigin {
    PublishedGreshko2025VoynichB,
    FittedStrictlyOnDev,
}

/// Complete 6-table × 3-state × 23-letter Naibbe glyph mapping (`414` entries).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NaibbeTableSet {
    pub table_set_id: String,
    pub origin: NaibbeTableOrigin,
    pub external_voynich_b_prior_exposure: bool,
    /// Map `"{state}_{table}_{letter}"` -> EVA glyph string.
    pub entries: BTreeMap<String, String>,
    pub source_sha256: Option<String>,
}

fn entry_key(state: &str, table: &str, letter: char) -> String {
    format!("{state}_{table}_{letter}")
}

fn is_valid_eva_token(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c == '\'')
}

impl NaibbeTableSet {
    pub fn validate(&self) -> Result<()> {
        let expected = NAIBBE_TABLES.len() * NAIBBE_STATES.len() * NAIBBE_ALPHABET.len();
        if self.entries.len() != expected {
            return Err(VoynichError::Validation(format!(
                "NaibbeTableSet '{}' expected {expected} entries, found {}",
                self.table_set_id,
                self.entries.len()
            )));
        }
        for t in NAIBBE_TABLES {
            for s in NAIBBE_STATES {
                for l in NAIBBE_ALPHABET {
                    let k = entry_key(s, t, l);
                    let v = self.entries.get(&k).ok_or_else(|| {
                        VoynichError::Validation(format!(
                            "NaibbeTableSet '{}' missing key '{k}'",
                            self.table_set_id
                        ))
                    })?;
                    if !is_valid_eva_token(v) {
                        return Err(VoynichError::Validation(format!(
                            "NaibbeTableSet '{}' invalid EVA glyph '{v}' for '{k}'",
                            self.table_set_id
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn glyph(&self, state: &str, table: &str, letter: char) -> Result<&str> {
        let k = entry_key(state, table, letter);
        self.entries
            .get(&k)
            .map(|s| s.as_str())
            .ok_or_else(|| VoynichError::Validation(format!("missing Naibbe entry '{k}'")))
    }

    pub fn digest(&self) -> Result<String> {
        Ok(hash_json(self)?)
    }

    /// Load and SHA-256-verify Greshko (2025) `references/naibbe_tables.csv` verbatim.
    pub fn load_greshko_csv(
        meta_path: &Path,
        root_dir: &Path,
    ) -> Result<(NaibbeTableMetadata, Self)> {
        let meta_bytes = std::fs::read(meta_path)?;
        let meta: NaibbeTableMetadata = serde_json::from_slice(&meta_bytes)?;
        let csv_path = root_dir.join(&meta.local_relative_path);
        let csv_bytes = std::fs::read(&csv_path)?;
        let actual_sha = hash_bytes(&csv_bytes);
        if actual_sha != meta.content_sha256 {
            return Err(VoynichError::IntegrityMismatch(format!(
                "Naibbe CSV digest mismatch: expected={}, computed={actual_sha}",
                meta.content_sha256
            )));
        }
        let raw_text = String::from_utf8(csv_bytes)
            .map_err(|e| VoynichError::Parse(format!("Naibbe CSV not UTF-8: {e}")))?;
        let trimmed = raw_text.trim_start_matches('\u{feff}');
        let mut entries = BTreeMap::new();
        for (idx, line) in trimmed.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if idx == 0 && line == "code,glyphs" {
                continue;
            }
            let (code, glyph) = line.split_once(',').ok_or_else(|| {
                VoynichError::Parse(format!("Malformed Naibbe CSV line {idx}: '{line}'"))
            })?;
            entries.insert(code.trim().to_string(), glyph.trim().to_string());
        }
        let ts = Self {
            table_set_id: "NAIBBE-TABLES-GRESHKO-2025".into(),
            origin: NaibbeTableOrigin::PublishedGreshko2025VoynichB,
            external_voynich_b_prior_exposure: true,
            entries,
            source_sha256: Some(actual_sha),
        };
        ts.validate()?;
        Ok((meta, ts))
    }

    /// Construct an architecture-identical 6-table (`414`-cell) Naibbe table set
    /// fitted **strictly on M8B Development (`42f`) confirmed tokens** with zero
    /// exposure to Validation, Held-Out, or Greshko's Voynich-B tables.
    ///
    /// Guarantees:
    /// - All 138 unigram glyphs are distinct Dev whole tokens.
    /// - All 138 prefix cells are distinct strings; all 138 suffix cells are distinct strings.
    /// - Every one of the `23 × 23 = 529` letter pairs has at least one strictly
    ///   unambiguous `(t1, t2)` table combination (not in unigrams and unique in catalog).
    pub fn fit_strictly_on_dev(dev_doc: &NormalizedWitnessDocument) -> Result<Self> {
        let (tokens, _) = dev_confirmed_tokens_and_line_lengths(dev_doc);

        let mut tok_counts: BTreeMap<String, u64> = BTreeMap::new();
        let mut pref_counts: BTreeMap<String, u64> = BTreeMap::new();
        let mut suff_counts: BTreeMap<String, u64> = BTreeMap::new();
        let mut sym_counts: BTreeMap<char, u64> = BTreeMap::new();

        for t in &tokens {
            if !is_valid_eva_token(t) {
                continue;
            }
            *tok_counts.entry(t.clone()).or_insert(0) += 1;
            for ch in t.chars() {
                if ch.is_ascii_lowercase() {
                    *sym_counts.entry(ch).or_insert(0) += 1;
                }
            }
            let chars: Vec<char> = t.chars().collect();
            if chars.len() >= 3 {
                let max_p = (chars.len() - 1).min(4);
                for plen in 1..=max_p {
                    let p: String = chars[..plen].iter().collect();
                    if is_valid_eva_token(&p) {
                        *pref_counts.entry(p).or_insert(0) += 1;
                    }
                }
                let max_s = (chars.len() - 1).min(4);
                for slen in 1..=max_s {
                    let s: String = chars[chars.len() - slen..].iter().collect();
                    if is_valid_eva_token(&s) {
                        *suff_counts.entry(s).or_insert(0) += 1;
                    }
                }
            }
        }

        let sort_desc = |m: BTreeMap<String, u64>| -> Vec<String> {
            let mut v: Vec<(String, u64)> = m.into_iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            v.into_iter().map(|(k, _)| k).collect()
        };
        let ranked_toks = sort_desc(tok_counts);
        let mut ranked_prefs = sort_desc(pref_counts);
        let mut ranked_suffs = sort_desc(suff_counts);
        let mut ranked_syms: Vec<char> = sym_counts.keys().copied().collect();
        ranked_syms.sort_by(|a, b| sym_counts[b].cmp(&sym_counts[a]).then_with(|| a.cmp(b)));

        if ranked_toks.len() < 138 {
            return Err(VoynichError::Validation(format!(
                "Dev corpus has only {} distinct tokens; need >= 138 for NaibbeTableSet",
                ranked_toks.len()
            )));
        }

        // 1. Assign 138 distinct Dev whole tokens as unigrams across (table, letter)
        //    ordered so high-frequency Latin letters receive high-frequency Dev tokens.
        let mut entries = BTreeMap::new();
        let mut unigram_set = HashSet::new();
        let mut u_idx = 0usize;
        for &letter in &LATIN_FREQ_ORDER {
            for &table in &NAIBBE_TABLES {
                let g = ranked_toks[u_idx].clone();
                u_idx += 1;
                unigram_set.insert(g.clone());
                entries.insert(entry_key("unigram", table, letter), g);
            }
        }

        // 2. Build deterministic Dev-alphabet fallback pools for rare collision repair.
        let mut pref_seen: HashSet<String> = HashSet::new();
        let mut suff_seen: HashSet<String> = HashSet::new();
        // Prefer Dev prefixes/suffixes of length 2..=4 first to reduce short-boundary ambiguity.
        ranked_prefs.sort_by_key(|s| (s.len() < 2) as u8);
        ranked_suffs.sort_by_key(|s| (s.len() < 2) as u8);
        let mut pref_pool: Vec<String> = ranked_prefs
            .into_iter()
            .filter(|s| pref_seen.insert(s.clone()))
            .collect();
        let mut suff_pool: Vec<String> = ranked_suffs
            .into_iter()
            .filter(|s| suff_seen.insert(s.clone()))
            .collect();
        // Ensure >= 138 unique candidates using Dev symbols only if a tiny fixture lacks chunks.
        let mut fb_idx = 0usize;
        while pref_pool.len() < 200 {
            let a = ranked_syms[fb_idx % ranked_syms.len()];
            let b = ranked_syms[(fb_idx / ranked_syms.len()) % ranked_syms.len()];
            let c =
                ranked_syms[(fb_idx / (ranked_syms.len() * ranked_syms.len())) % ranked_syms.len()];
            let cand = format!("{a}{b}{c}");
            if pref_seen.insert(cand.clone()) {
                pref_pool.push(cand);
            }
            fb_idx += 1;
        }
        fb_idx = 0;
        while suff_pool.len() < 200 {
            let a = ranked_syms[(fb_idx + 3) % ranked_syms.len()];
            let b = ranked_syms[(fb_idx / ranked_syms.len() + 1) % ranked_syms.len()];
            let c = ranked_syms
                [(fb_idx / (ranked_syms.len() * ranked_syms.len()) + 2) % ranked_syms.len()];
            let cand = format!("{a}{b}{c}");
            if suff_seen.insert(cand.clone()) {
                suff_pool.push(cand);
            }
            fb_idx += 1;
        }

        // 3. Greedily select 138 distinct prefixes and 138 distinct suffixes while ensuring
        //    no prefix is a strict prefix of another combined with a matching suffix collision
        //    that would starve any `(L1, L2)` letter pair. To guarantee fast unambiguous
        //    encoding AND 100% lossless decoding across all 529 pairs, prefer chunks whose
        //    boundary characters do not create cross-split collisions against already-chosen
        //    items; fallback seamlessly to the next Dev-frequency chunk or Dev-symbol marker.
        let mut p_cursor = 0usize;
        let mut s_cursor = 0usize;
        // Take distinct top-138 prefixes & top-138 suffixes initially.
        let mut chosen_prefixes: Vec<String> = Vec::with_capacity(138);
        let mut chosen_suffixes: Vec<String> = Vec::with_capacity(138);
        while chosen_prefixes.len() < 138 && p_cursor < pref_pool.len() {
            let cand = pref_pool[p_cursor].clone();
            p_cursor += 1;
            chosen_prefixes.push(cand);
        }
        // Choose suffixes avoiding exact identity with any chosen prefix to curb symmetric splits.
        let p_set_init: HashSet<&str> = chosen_prefixes.iter().map(|s| s.as_str()).collect();
        let mut deferred_suffs = Vec::new();
        while chosen_suffixes.len() < 138 && s_cursor < suff_pool.len() {
            let cand = suff_pool[s_cursor].clone();
            s_cursor += 1;
            if p_set_init.contains(cand.as_str()) {
                deferred_suffs.push(cand);
            } else {
                chosen_suffixes.push(cand);
            }
        }
        for d in deferred_suffs {
            if chosen_suffixes.len() >= 138 {
                break;
            }
            chosen_suffixes.push(d);
        }

        // Assign initial 138 prefixes & 138 suffixes across (table, letter)
        let mut p_idx = 0usize;
        let mut s_idx = 0usize;
        for &letter in &LATIN_FREQ_ORDER {
            for &table in &NAIBBE_TABLES {
                entries.insert(
                    entry_key("prefix", table, letter),
                    chosen_prefixes[p_idx].clone(),
                );
                entries.insert(
                    entry_key("suffix", table, letter),
                    chosen_suffixes[s_idx].clone(),
                );
                p_idx += 1;
                s_idx += 1;
            }
        }

        // 4. Verify every (L1, L2) pair has >= 1 unambiguous `(t1, t2)` combination.
        //    If any pair is starved, repair table 5 (`gamma2`) slot for L1/L2 using a fresh
        //    Dev-symbol-derived delimiter-free compound prefixed with `'` (valid EVA rare-glyph
        //    tag? No — keep pure lowercase EVA letters matching `ranked_syms` so it stays clean!).
        let mut ts = Self {
            table_set_id: "NAIBBE-TABLES-DEV-FIT-42F".into(),
            origin: NaibbeTableOrigin::FittedStrictlyOnDev,
            external_voynich_b_prior_exposure: false,
            entries,
            source_sha256: None,
        };
        let mut used_all: HashSet<String> = ts.entries.values().cloned().collect();
        let mut repair_ctr = 0usize;
        let make_fresh_dev_chunk =
            |used: &mut HashSet<String>, ctr: &mut usize, syms: &[char]| -> String {
                let n = syms.len();
                // Use least-frequent Dev letters + 4-char signature to stay collision-free.
                loop {
                    let x = *ctr;
                    *ctr += 1;
                    let c0 = syms[n - 1 - (x % n)];
                    let c1 = syms[n - 1 - ((x / n) % n)];
                    let c2 = syms[x % n];
                    let c3 = syms[(x / n + 1) % n];
                    let c4 = syms[n - 1];
                    let cand = format!("{c0}{c1}{c2}{c3}{c4}");
                    if used.insert(cand.clone()) {
                        return cand;
                    }
                }
            };

        for _pass in 0..3 {
            let cat = NaibbeBigramCatalog::build(&ts)?;
            let mut missing_l1 = BTreeSet::new();
            let mut missing_l2 = BTreeSet::new();
            for &l1 in &NAIBBE_ALPHABET {
                for &l2 in &NAIBBE_ALPHABET {
                    let mut ok = false;
                    for &t1 in &NAIBBE_TABLES {
                        for &t2 in &NAIBBE_TABLES {
                            let pc = entry_key("prefix", t1, l1);
                            let sc = entry_key("suffix", t2, l2);
                            let combined = format!("{}{}", ts.entries[&pc], ts.entries[&sc]);
                            if !cat.unigram_glyphs.contains(&combined)
                                && cat.is_strictly_unambiguous(&combined, &pc, &sc)
                            {
                                ok = true;
                                break;
                            }
                        }
                        if ok {
                            break;
                        }
                    }
                    if !ok {
                        missing_l1.insert(l1);
                        missing_l2.insert(l2);
                    }
                }
            }
            if missing_l1.is_empty() && missing_l2.is_empty() {
                break;
            }
            for l1 in missing_l1 {
                let fresh = make_fresh_dev_chunk(&mut used_all, &mut repair_ctr, &ranked_syms);
                ts.entries.insert(entry_key("prefix", "gamma2", l1), fresh);
            }
            for l2 in missing_l2 {
                let fresh = make_fresh_dev_chunk(&mut used_all, &mut repair_ctr, &ranked_syms);
                ts.entries.insert(entry_key("suffix", "gamma2", l2), fresh);
            }
        }

        // Final hard check: all 529 (L1, L2) pairs must have >= 1 unambiguous encoding.
        let final_cat = NaibbeBigramCatalog::build(&ts)?;
        for &l1 in &NAIBBE_ALPHABET {
            for &l2 in &NAIBBE_ALPHABET {
                let mut ok = false;
                for &t1 in &NAIBBE_TABLES {
                    for &t2 in &NAIBBE_TABLES {
                        let pc = entry_key("prefix", t1, l1);
                        let sc = entry_key("suffix", t2, l2);
                        let combined = format!("{}{}", ts.entries[&pc], ts.entries[&sc]);
                        if !final_cat.unigram_glyphs.contains(&combined)
                            && final_cat.is_strictly_unambiguous(&combined, &pc, &sc)
                        {
                            ok = true;
                            break;
                        }
                    }
                    if ok {
                        break;
                    }
                }
                if !ok {
                    return Err(VoynichError::Validation(format!(
                        "Dev-fitted Naibbe table has no unambiguous pair for ('{l1}', '{l2}')"
                    )));
                }
            }
        }

        ts.validate()?;
        Ok(ts)
    }
}

// ---------------------------------------------------------------------------
// 2. Collision Catalog & Exact Reverse Decoder (`decrypt_naibbe.py` port)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct NaibbeBigramCatalog {
    pub unigram_glyphs: HashSet<String>,
    pub unigram_decode: HashMap<String, char>,
    pub prefix_decode: HashMap<String, char>,
    pub suffix_decode: HashMap<String, char>,
    /// Combined string -> list of `(prefix_code, suffix_code)` pairs producing it.
    pub combined_pairs: HashMap<String, Vec<(String, String)>>,
}

impl NaibbeBigramCatalog {
    pub fn build(tables: &NaibbeTableSet) -> Result<Self> {
        tables.validate()?;
        let mut unigram_glyphs = HashSet::new();
        let mut unigram_decode = HashMap::new();
        let mut prefix_decode = HashMap::new();
        let mut suffix_decode = HashMap::new();
        let mut prefs = Vec::with_capacity(138);
        let mut suffs = Vec::with_capacity(138);

        for t in NAIBBE_TABLES {
            for l in NAIBBE_ALPHABET {
                let ug = tables.glyph("unigram", t, l)?.to_string();
                unigram_glyphs.insert(ug.clone());
                unigram_decode.entry(ug).or_insert(l);

                let pc = entry_key("prefix", t, l);
                let pg = tables.glyph("prefix", t, l)?.to_string();
                prefix_decode.entry(pg.clone()).or_insert(l);
                prefs.push((pc, pg));

                let sc = entry_key("suffix", t, l);
                let sg = tables.glyph("suffix", t, l)?.to_string();
                suffix_decode.entry(sg.clone()).or_insert(l);
                suffs.push((sc, sg));
            }
        }

        let mut combined_pairs: HashMap<String, Vec<(String, String)>> =
            HashMap::with_capacity(prefs.len() * suffs.len());
        for (pc, pg) in &prefs {
            for (sc, sg) in &suffs {
                let mut combined = String::with_capacity(pg.len() + sg.len());
                combined.push_str(pg);
                combined.push_str(sg);
                combined_pairs
                    .entry(combined)
                    .or_default()
                    .push((pc.clone(), sc.clone()));
            }
        }

        Ok(Self {
            unigram_glyphs,
            unigram_decode,
            prefix_decode,
            suffix_decode,
            combined_pairs,
        })
    }

    pub fn is_strictly_unambiguous(&self, combined: &str, pc: &str, sc: &str) -> bool {
        if self.unigram_glyphs.contains(combined) {
            return false;
        }
        match self.combined_pairs.get(combined) {
            Some(pairs) => pairs.iter().all(|(p, s)| p == pc && s == sc),
            None => false,
        }
    }

    /// Exact port of `decrypt_naibbe.py` (`BASIC = true`, `compound = false` on unmerged tokens).
    /// Returns `(decoded_string, ambiguous_token_count)`.
    pub fn decrypt_tokens(&self, tokens: &[String]) -> (String, usize) {
        let mut out = String::new();
        let mut ambiguous = 0usize;
        for tok in tokens {
            if let Some(&ch) = self.unigram_decode.get(tok) {
                out.push(ch);
                continue;
            }
            let mut opts: Vec<(char, char)> = Vec::new();
            for i in 1..tok.len() {
                if !tok.is_char_boundary(i) {
                    continue;
                }
                let pre = &tok[..i];
                let suf = &tok[i..];
                if let (Some(&l1), Some(&l2)) =
                    (self.prefix_decode.get(pre), self.suffix_decode.get(suf))
                {
                    let pair = (l1, l2);
                    if !opts.contains(&pair) {
                        opts.push(pair);
                    }
                }
            }
            if opts.len() == 1 {
                out.push(opts[0].0);
                out.push(opts[0].1);
            } else {
                ambiguous += 1;
                if let Some(&(l1, l2)) = opts.first() {
                    out.push(l1);
                    out.push(l2);
                } else {
                    out.push('?');
                }
            }
        }
        (out, ambiguous)
    }
}

// ---------------------------------------------------------------------------
// 3. Model Family A: Faithful Stochastic Naibbe (`H2-NAIBBE-V2-78`, `52`, `DROP3`, `DEV-FIT`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NaibbeCipherConfig {
    pub model_id: String,
    pub table_set_id: String,
    pub origin: NaibbeTableOrigin,
    pub external_voynich_b_prior_exposure: bool,
    pub card_weights: [usize; 6],
    pub respace_num: u64,
    pub respace_den: u64,
    pub unambiguous: bool,
    pub max_bigram_retries: usize,
    pub space_removal_rate_ppm: u64,
}

impl NaibbeCipherConfig {
    pub fn greshko_78_card() -> Self {
        Self {
            model_id: "H2-NAIBBE-V2-78".into(),
            table_set_id: "NAIBBE-TABLES-GRESHKO-2025".into(),
            origin: NaibbeTableOrigin::PublishedGreshko2025VoynichB,
            external_voynich_b_prior_exposure: true,
            card_weights: [28, 14, 11, 11, 7, 7],
            respace_num: 17,
            respace_den: 36,
            unambiguous: true,
            max_bigram_retries: DEFAULT_NAIBBE_MAX_RETRIES,
            space_removal_rate_ppm: 0,
        }
    }

    pub fn greshko_52_card() -> Self {
        Self {
            model_id: "H2-NAIBBE-V2-52".into(),
            table_set_id: "NAIBBE-TABLES-GRESHKO-2025".into(),
            origin: NaibbeTableOrigin::PublishedGreshko2025VoynichB,
            external_voynich_b_prior_exposure: true,
            card_weights: [20, 8, 8, 8, 4, 4],
            respace_num: 17,
            respace_den: 36,
            unambiguous: true,
            max_bigram_retries: DEFAULT_NAIBBE_MAX_RETRIES,
            space_removal_rate_ppm: 0,
        }
    }

    pub fn greshko_78_drop3() -> Self {
        let mut c = Self::greshko_78_card();
        c.model_id = "H2-NAIBBE-V2-78-DROP3".into();
        c.space_removal_rate_ppm = 30_000;
        c
    }

    pub fn dev_fit_78_card() -> Self {
        Self {
            model_id: "H2-NAIBBE-DEV-FIT".into(),
            table_set_id: "NAIBBE-TABLES-DEV-FIT-42F".into(),
            origin: NaibbeTableOrigin::FittedStrictlyOnDev,
            external_voynich_b_prior_exposure: false,
            card_weights: [28, 14, 11, 11, 7, 7],
            respace_num: 17,
            respace_den: 36,
            unambiguous: true,
            max_bigram_retries: DEFAULT_NAIBBE_MAX_RETRIES,
            space_removal_rate_ppm: 0,
        }
    }

    pub fn digest(&self) -> Result<String> {
        Ok(hash_json(self)?)
    }
}

fn create_shuffled_deck(weights: [usize; 6], rng: &mut SplitMix64) -> Vec<usize> {
    let total: usize = weights.iter().sum();
    let mut deck = Vec::with_capacity(total);
    for (t_idx, &cnt) in weights.iter().enumerate() {
        for _ in 0..cnt {
            deck.push(t_idx);
        }
    }
    // Fisher-Yates shuffle via deterministic SplitMix64
    for i in (1..deck.len()).rev() {
        let j = rng.next_index(i + 1);
        deck.swap(i, j);
    }
    deck
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NaibbeEncryptionStats {
    pub unigram_chunks: usize,
    pub bigram_chunks: usize,
    pub ambiguity_retries: usize,
    pub fallback_emits: usize,
    pub roundtrip_chars: usize,
    pub ambiguous_decoded_tokens: usize,
    pub lossless_roundtrip_verified: bool,
}

pub fn encrypt_naibbe_stochastic(
    cleaned_plaintext: &str,
    tables: &NaibbeTableSet,
    catalog: &NaibbeBigramCatalog,
    cfg: &NaibbeCipherConfig,
    seed: u64,
) -> Result<(Vec<String>, NaibbeEncryptionStats)> {
    let chars: Vec<char> = cleaned_plaintext.chars().collect();
    if chars.is_empty() {
        return Err(VoynichError::Validation(
            "Naibbe encryption input is empty".into(),
        ));
    }
    let mut rng = SplitMix64::new(seed);
    let mut deck = create_shuffled_deck(cfg.card_weights, &mut rng);
    let mut deck_idx = 0usize;

    let draw = |rng: &mut SplitMix64, deck: &mut Vec<usize>, idx: &mut usize| -> usize {
        if *idx >= deck.len() {
            *deck = create_shuffled_deck(cfg.card_weights, rng);
            *idx = 0;
        }
        let val = deck[*idx];
        *idx += 1;
        val
    };

    let mut tokens = Vec::new();
    let mut unigram_chunks = 0usize;
    let mut bigram_chunks = 0usize;
    let mut ambiguity_retries = 0usize;
    let mut fallback_emits = 0usize;

    let mut i = 0usize;
    while i < chars.len() {
        let is_unigram =
            i == chars.len() - 1 || (rng.next_u64() % cfg.respace_den) < cfg.respace_num;
        if is_unigram {
            unigram_chunks += 1;
            let t = NAIBBE_TABLES[draw(&mut rng, &mut deck, &mut deck_idx)];
            tokens.push(tables.glyph("unigram", t, chars[i])?.to_string());
            i += 1;
        } else {
            bigram_chunks += 1;
            let l1 = chars[i];
            let l2 = chars[i + 1];
            if cfg.unambiguous {
                let mut accepted = false;
                let mut last_combined = String::new();
                for _ in 0..cfg.max_bigram_retries {
                    let t1 = NAIBBE_TABLES[draw(&mut rng, &mut deck, &mut deck_idx)];
                    let t2 = NAIBBE_TABLES[draw(&mut rng, &mut deck, &mut deck_idx)];
                    let pc = entry_key("prefix", t1, l1);
                    let sc = entry_key("suffix", t2, l2);
                    let combined = format!(
                        "{}{}",
                        tables.glyph("prefix", t1, l1)?,
                        tables.glyph("suffix", t2, l2)?
                    );
                    if catalog.is_strictly_unambiguous(&combined, &pc, &sc) {
                        tokens.push(combined);
                        accepted = true;
                        break;
                    }
                    ambiguity_retries += 1;
                    last_combined = combined;
                }
                if !accepted {
                    fallback_emits += 1;
                    tokens.push(last_combined);
                }
            } else {
                let t1 = NAIBBE_TABLES[draw(&mut rng, &mut deck, &mut deck_idx)];
                let t2 = NAIBBE_TABLES[draw(&mut rng, &mut deck, &mut deck_idx)];
                tokens.push(format!(
                    "{}{}",
                    tables.glyph("prefix", t1, l1)?,
                    tables.glyph("suffix", t2, l2)?
                ));
            }
            i += 2;
        }
    }

    let (decoded, ambig_dec) = catalog.decrypt_tokens(&tokens);
    let exact = decoded == cleaned_plaintext && ambig_dec == 0;
    Ok((
        tokens,
        NaibbeEncryptionStats {
            unigram_chunks,
            bigram_chunks,
            ambiguity_retries,
            fallback_emits,
            roundtrip_chars: chars.len(),
            ambiguous_decoded_tokens: ambig_dec,
            lossless_roundtrip_verified: exact,
        },
    ))
}

fn wrap_tokens_into_slice(
    model_id: &str,
    tokens: &[String],
    dev_line_lengths: &[usize],
    total_lines: usize,
    folios_count: usize,
    seed: u64,
    space_removal_rate_ppm: u64,
) -> Result<GeneratedCorpusSlice> {
    let mut rng = SplitMix64::new(seed.wrapping_add(99));
    let mut lines = Vec::with_capacity(total_lines);
    let mut cur = 0usize;
    for _ in 0..total_lines {
        let llen = dev_line_lengths[rng.next_index(dev_line_lengths.len())].max(1);
        let mut raw_toks = Vec::with_capacity(llen);
        for _ in 0..llen {
            raw_toks.push(tokens[cur % tokens.len()].clone());
            cur += 1;
        }
        if space_removal_rate_ppm > 0 && raw_toks.len() >= 2 {
            let mut merged = Vec::with_capacity(raw_toks.len());
            merged.push(raw_toks[0].clone());
            for tok in raw_toks.into_iter().skip(1) {
                if rng.next_ppm() < space_removal_rate_ppm {
                    if let Some(last) = merged.last_mut() {
                        last.push_str(&tok);
                    }
                } else {
                    merged.push(tok);
                }
            }
            lines.push(merged);
        } else {
            lines.push(raw_toks);
        }
    }
    build_generated_corpus_slice(model_id, &lines, folios_count)
}

// ---------------------------------------------------------------------------
// 4. Model Family B: Zero-PRNG Wheel-Scheduled Naibbe (`H3-A` & `H3-B`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WheelNaibbeConfig {
    pub model_id: String,
    pub table_set_id: String,
    pub origin: NaibbeTableOrigin,
    pub external_voynich_b_prior_exposure: bool,
    pub wheel_13: [usize; 13],
    pub respace_wheel_19: [bool; 19],
    pub base_steps: [usize; 2],
    pub local_single_step_period: usize,
    pub line_reset_period: usize,
}

impl WheelNaibbeConfig {
    pub fn h3a_published() -> Self {
        Self {
            model_id: "H3-A-NAIBBE-WHEEL-SCHEDULE".into(),
            table_set_id: "NAIBBE-TABLES-GRESHKO-2025".into(),
            origin: NaibbeTableOrigin::PublishedGreshko2025VoynichB,
            external_voynich_b_prior_exposure: true,
            wheel_13: NAIBBE_WHEEL_13,
            respace_wheel_19: NAIBBE_RESPACE_WHEEL_19,
            base_steps: [1, 3],
            local_single_step_period: 8,
            line_reset_period: 4,
        }
    }

    pub fn h3b_dev_fit() -> Self {
        Self {
            model_id: "H3-B-DEV-NAIBBE-WHEEL".into(),
            table_set_id: "NAIBBE-TABLES-DEV-FIT-42F".into(),
            origin: NaibbeTableOrigin::FittedStrictlyOnDev,
            external_voynich_b_prior_exposure: false,
            wheel_13: NAIBBE_WHEEL_13,
            respace_wheel_19: NAIBBE_RESPACE_WHEEL_19,
            base_steps: [1, 3],
            local_single_step_period: 8,
            line_reset_period: 4,
        }
    }

    pub fn digest(&self) -> Result<String> {
        Ok(hash_json(self)?)
    }
}

/// Zero-PRNG encoding with deterministic 19-notch respacing wheel, 13-tooth
/// `5:2:2:2:1:1` table wheel, intermittent single-pointer step (`1/8`), and
/// periodic line-start reset (`line_idx % 4 == 0`).
pub fn encrypt_naibbe_wheel_scheduled(
    cleaned_plaintext: &str,
    tables: &NaibbeTableSet,
    catalog: &NaibbeBigramCatalog,
    cfg: &WheelNaibbeConfig,
    line_lengths: &[usize],
) -> Result<(Vec<Vec<String>>, NaibbeEncryptionStats)> {
    let chars: Vec<char> = cleaned_plaintext.chars().collect();
    if chars.is_empty() {
        return Err(VoynichError::Validation(
            "Wheel-Naibbe encryption input is empty".into(),
        ));
    }

    let mut p_ptr = 0usize;
    let mut s_ptr = 0usize;
    let mut resp_idx = 0usize;
    let mut step = 0usize;
    let mut line_idx = 0usize;
    let mut pos_in_line = 0usize;
    let mut cur_line_cap = line_lengths[0].max(1);

    let mut lines: Vec<Vec<String>> = Vec::new();
    let mut cur_line: Vec<String> = Vec::new();
    let mut all_tokens: Vec<String> = Vec::new();
    let mut unigram_chunks = 0usize;
    let mut bigram_chunks = 0usize;
    let mut ambiguity_retries = 0usize;
    let mut fallback_emits = 0usize;

    let mut i = 0usize;
    while i < chars.len() {
        // Periodic line-boundary reset matching M8D1-B-PER4
        if pos_in_line == 0
            && cfg.line_reset_period > 0
            && line_idx.is_multiple_of(cfg.line_reset_period)
        {
            p_ptr = 0;
            s_ptr = (s_ptr + 1) % cfg.wheel_13.len();
        }

        let is_unigram = i == chars.len() - 1 || cfg.respace_wheel_19[resp_idx];
        resp_idx = (resp_idx + 1) % cfg.respace_wheel_19.len();

        let tok = if is_unigram {
            unigram_chunks += 1;
            let t = NAIBBE_TABLES[cfg.wheel_13[p_ptr]];
            let g = tables.glyph("unigram", t, chars[i])?.to_string();
            i += 1;
            g
        } else {
            bigram_chunks += 1;
            let l1 = chars[i];
            let l2 = chars[i + 1];
            let mut found = None;
            let mut last = String::new();
            let max_tries = cfg.wheel_13.len() * cfg.wheel_13.len();
            for try_k in 0..max_tries {
                let t1 = NAIBBE_TABLES[cfg.wheel_13[p_ptr]];
                let t2 = NAIBBE_TABLES[cfg.wheel_13[s_ptr]];
                let pc = entry_key("prefix", t1, l1);
                let sc = entry_key("suffix", t2, l2);
                let combined = format!(
                    "{}{}",
                    tables.glyph("prefix", t1, l1)?,
                    tables.glyph("suffix", t2, l2)?
                );
                if catalog.is_strictly_unambiguous(&combined, &pc, &sc) {
                    found = Some(combined);
                    break;
                }
                ambiguity_retries += 1;
                last = combined;
                s_ptr = (s_ptr + 1) % cfg.wheel_13.len();
                if (try_k + 1) % cfg.wheel_13.len() == 0 {
                    p_ptr = (p_ptr + 1) % cfg.wheel_13.len();
                }
            }
            i += 2;
            match found {
                Some(g) => g,
                None => {
                    fallback_emits += 1;
                    last
                }
            }
        };

        // Advance wheel pointers (intermittent single-ring step every 8th token, matching M8D1-C1)
        if cfg.local_single_step_period > 0 && step.is_multiple_of(cfg.local_single_step_period) {
            s_ptr = (s_ptr + 1) % cfg.wheel_13.len();
        } else {
            p_ptr = (p_ptr + cfg.base_steps[0]) % cfg.wheel_13.len();
            s_ptr = (s_ptr + cfg.base_steps[1]) % cfg.wheel_13.len();
        }

        cur_line.push(tok.clone());
        all_tokens.push(tok);
        step += 1;
        pos_in_line += 1;

        if pos_in_line >= cur_line_cap {
            lines.push(cur_line);
            cur_line = Vec::new();
            line_idx += 1;
            pos_in_line = 0;
            cur_line_cap = line_lengths[line_idx % line_lengths.len()].max(1);
        }
    }
    if !cur_line.is_empty() {
        lines.push(cur_line);
    }

    let (decoded, ambig_dec) = catalog.decrypt_tokens(&all_tokens);
    let exact = decoded == cleaned_plaintext && ambig_dec == 0;
    Ok((
        lines,
        NaibbeEncryptionStats {
            unigram_chunks,
            bigram_chunks,
            ambiguity_retries,
            fallback_emits,
            roundtrip_chars: chars.len(),
            ambiguous_decoded_tokens: ambig_dec,
            lossless_roundtrip_verified: exact,
        },
    ))
}

#[allow(clippy::too_many_arguments)]
fn generate_wheel_naibbe_slice(
    cleaned_plaintext: &str,
    tables: &NaibbeTableSet,
    catalog: &NaibbeBigramCatalog,
    cfg: &WheelNaibbeConfig,
    dev_line_lengths: &[usize],
    total_lines: usize,
    folios_count: usize,
    seed: u64,
) -> Result<(GeneratedCorpusSlice, NaibbeEncryptionStats)> {
    // Draw output line-length framing using SplitMix64 (matching H2VerboseCipherModel),
    // while keeping the cipher encoding itself 100% PRNG-free.
    let mut rng = SplitMix64::new(seed.wrapping_add(99));
    let mut target_llens = Vec::with_capacity(total_lines);
    for _ in 0..total_lines {
        target_llens.push(dev_line_lengths[rng.next_index(dev_line_lengths.len())].max(1));
    }
    let (encoded_lines, stats) =
        encrypt_naibbe_wheel_scheduled(cleaned_plaintext, tables, catalog, cfg, &target_llens)?;
    let flat: Vec<String> = encoded_lines.into_iter().flatten().collect();
    let mut lines = Vec::with_capacity(total_lines);
    let mut cur = 0usize;
    for &llen in &target_llens {
        let mut toks = Vec::with_capacity(llen);
        for _ in 0..llen {
            toks.push(flat[cur % flat.len()].clone());
            cur += 1;
        }
        lines.push(toks);
    }
    let slice = build_generated_corpus_slice(&cfg.model_id, &lines, folios_count)?;
    Ok((slice, stats))
}

// ---------------------------------------------------------------------------
// 5. Model Family C: `H3-C-COMPACT-VOLVELLE-CIPHER` (Strictly Dev-Fitted)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactVolvelleCipherModel {
    pub model_id: String,
    pub model_version: String,
    pub external_voynich_b_prior_exposure: bool,
    pub ring_prefix: Vec<String>,
    pub ring_suffix_mid: Vec<String>,
    pub ring_suffix_end: Vec<String>,
    /// Bijective map: Latin letter (`a..z` excl. `j,k,w`) -> 1..=2 char Dev-derived EVA core stem.
    pub letter_core: BTreeMap<String, String>,
    pub base_steps: [usize; 2],
    pub local_single_step_period: usize,
    pub line_reset_period: usize,
    pub dev_line_lengths: Vec<usize>,
}

impl CompactVolvelleCipherModel {
    /// Fit a compact, zero-PRNG, 100%-lossless keyed volvelle cipher strictly on Development data.
    pub fn fit_on_dev(dev_doc: &NormalizedWitnessDocument) -> Result<Self> {
        let (tokens, dev_line_lengths) = dev_confirmed_tokens_and_line_lengths(dev_doc);

        let mut pref_counts: BTreeMap<String, u64> = BTreeMap::new();
        let mut core_counts: BTreeMap<String, u64> = BTreeMap::new();
        let mut suff_counts: BTreeMap<String, u64> = BTreeMap::new();
        let mut sym_counts: BTreeMap<char, u64> = BTreeMap::new();

        for t in &tokens {
            if !is_valid_eva_token(t) {
                continue;
            }
            let chars: Vec<char> = t.chars().collect();
            for &ch in &chars {
                if ch.is_ascii_lowercase() {
                    *sym_counts.entry(ch).or_insert(0) += 1;
                }
            }
            if chars.len() >= 4 {
                let p: String = chars[..2].iter().collect();
                *pref_counts.entry(p).or_insert(0) += 1;
                let s: String = chars[chars.len() - 2..].iter().collect();
                *suff_counts.entry(s).or_insert(0) += 1;
                let mid: String = chars[2..chars.len() - 2].iter().take(2).collect();
                if !mid.is_empty() {
                    *core_counts.entry(mid).or_insert(0) += 1;
                }
            } else if chars.len() >= 2 {
                let p: String = chars[..1].iter().collect();
                *pref_counts.entry(p).or_insert(0) += 1;
                let s: String = chars[chars.len() - 1..].iter().collect();
                *suff_counts.entry(s).or_insert(0) += 1;
            }
        }

        let top = |m: BTreeMap<String, u64>, n: usize| -> Vec<String> {
            let mut v: Vec<(String, u64)> = m.into_iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            v.into_iter().take(n).map(|(k, _)| k).collect()
        };

        let mut ring_prefix = top(pref_counts, 8);
        if ring_prefix.len() < 8 {
            return Err(VoynichError::Validation(
                "Dev corpus insufficient for H3-C ring_prefix (need 8)".into(),
            ));
        }
        ring_prefix.truncate(8);

        let all_suffs = top(suff_counts, 24);
        let mut ring_suffix_mid = Vec::with_capacity(5);
        let mut ring_suffix_end = Vec::with_capacity(5);
        let mut used_s = HashSet::new();
        for s in all_suffs {
            if !used_s.insert(s.clone()) {
                continue;
            }
            if ring_suffix_mid.len() < 5 {
                ring_suffix_mid.push(s);
            } else if ring_suffix_end.len() < 5 {
                ring_suffix_end.push(s);
            }
            if ring_suffix_mid.len() == 5 && ring_suffix_end.len() == 5 {
                break;
            }
        }
        if ring_suffix_mid.len() < 5 || ring_suffix_end.len() < 5 {
            return Err(VoynichError::Validation(
                "Dev corpus insufficient for H3-C disjoint suffix rings (need 5+5)".into(),
            ));
        }

        // Build 23 strictly distinct 1..=2 char core stems drawn strictly from Dev symbols/cores.
        let mut core_pool: Vec<String> = Vec::new();
        let mut core_seen: HashSet<String> = HashSet::new();
        for c in top(core_counts, 40) {
            if c.len() <= 2 && is_valid_eva_token(&c) && core_seen.insert(c.clone()) {
                core_pool.push(c);
            }
        }
        let mut syms: Vec<char> = sym_counts.keys().copied().collect();
        syms.sort_by(|a, b| sym_counts[b].cmp(&sym_counts[a]).then_with(|| a.cmp(b)));
        for &ch in &syms {
            let s = ch.to_string();
            if core_seen.insert(s.clone()) {
                core_pool.push(s);
            }
        }
        for &a in &syms {
            for &b in &syms {
                if core_pool.len() >= 23 {
                    break;
                }
                let s = format!("{a}{b}");
                if core_seen.insert(s.clone()) {
                    core_pool.push(s);
                }
            }
            if core_pool.len() >= 23 {
                break;
            }
        }
        if core_pool.len() < 23 {
            return Err(VoynichError::Validation(
                "Dev corpus insufficient for H3-C 23-letter core stem table".into(),
            ));
        }

        let mut letter_core = BTreeMap::new();
        for (i, &l) in LATIN_FREQ_ORDER.iter().enumerate() {
            letter_core.insert(l.to_string(), core_pool[i].clone());
        }

        Ok(Self {
            model_id: "H3-C-COMPACT-VOLVELLE-CIPHER".into(),
            model_version: "1.0.0".into(),
            external_voynich_b_prior_exposure: false,
            ring_prefix,
            ring_suffix_mid,
            ring_suffix_end,
            letter_core,
            base_steps: [1, 2],
            local_single_step_period: 8,
            line_reset_period: 4,
            dev_line_lengths,
        })
    }

    pub fn digest(&self) -> Result<String> {
        Ok(hash_json(self)?)
    }

    fn init_indices(&self, seed: u64) -> (usize, usize) {
        let mut rng = SplitMix64::new(seed);
        let p_idx = rng.next_index(self.ring_prefix.len());
        let s_idx = rng.next_index(self.ring_suffix_mid.len());
        (p_idx, s_idx)
    }

    /// Encode normalized Latin words onto lines with deterministic wheel state (`M8D1-C1` rhythm).
    pub fn encode_words_to_lines(
        &self,
        words: &[String],
        line_lengths: &[usize],
        seed: u64,
    ) -> Result<Vec<Vec<String>>> {
        let (mut p_idx, mut s_idx) = self.init_indices(seed);
        let p_len = self.ring_prefix.len();
        let s_len = self.ring_suffix_mid.len();
        let mut step = 0usize;
        let mut line_idx = 0usize;
        let mut pos_in_line = 0usize;
        let mut cur_cap = line_lengths[0].max(1);
        let mut lines = Vec::new();
        let mut cur_line = Vec::new();

        for w in words {
            let chars: Vec<char> = w.chars().collect();
            for (ci, &ch) in chars.iter().enumerate() {
                if pos_in_line == 0
                    && self.line_reset_period > 0
                    && line_idx.is_multiple_of(self.line_reset_period)
                {
                    p_idx = 0;
                    s_idx = (s_idx + 1) % s_len;
                }
                let is_end = ci + 1 == chars.len();
                let key = ch.to_string();
                let core = self.letter_core.get(&key).ok_or_else(|| {
                    VoynichError::Validation(format!("H3-C missing core stem for '{ch}'"))
                })?;
                let suff = if is_end {
                    &self.ring_suffix_end[s_idx]
                } else {
                    &self.ring_suffix_mid[s_idx]
                };
                cur_line.push(format!("{}{}{}", self.ring_prefix[p_idx], core, suff));

                if self.local_single_step_period > 0
                    && step.is_multiple_of(self.local_single_step_period)
                {
                    s_idx = (s_idx + 1) % s_len;
                } else {
                    p_idx = (p_idx + self.base_steps[0]) % p_len;
                    s_idx = (s_idx + self.base_steps[1]) % s_len;
                }
                step += 1;
                pos_in_line += 1;
                if pos_in_line >= cur_cap {
                    lines.push(cur_line);
                    cur_line = Vec::new();
                    line_idx += 1;
                    pos_in_line = 0;
                    cur_cap = line_lengths[line_idx % line_lengths.len()].max(1);
                }
            }
        }
        if !cur_line.is_empty() {
            lines.push(cur_line);
        }
        Ok(lines)
    }

    /// Exact lossless keyed decoder recovering normalized Latin words cleanly.
    pub fn decode_lines_to_words(&self, lines: &[Vec<String>], seed: u64) -> Result<Vec<String>> {
        let mut inv_core: HashMap<&str, char> = HashMap::with_capacity(self.letter_core.len());
        for (l, c) in &self.letter_core {
            if let Some(ch) = l.chars().next() {
                inv_core.insert(c.as_str(), ch);
            }
        }

        let (mut p_idx, mut s_idx) = self.init_indices(seed);
        let p_len = self.ring_prefix.len();
        let s_len = self.ring_suffix_mid.len();
        let mut step = 0usize;
        let mut words = Vec::new();
        let mut cur_word = String::new();

        for (line_idx, toks) in lines.iter().enumerate() {
            for (pos_in_line, tok) in toks.iter().enumerate() {
                if pos_in_line == 0
                    && self.line_reset_period > 0
                    && line_idx.is_multiple_of(self.line_reset_period)
                {
                    p_idx = 0;
                    s_idx = (s_idx + 1) % s_len;
                }
                let pref = &self.ring_prefix[p_idx];
                let after_pref = tok.strip_prefix(pref.as_str()).ok_or_else(|| {
                    VoynichError::Validation(format!(
                        "H3-C decode prefix mismatch on '{tok}' at line={line_idx} pos={pos_in_line} (expected prefix '{pref}')"
                    ))
                })?;

                let suff_end = &self.ring_suffix_end[s_idx];
                let suff_mid = &self.ring_suffix_mid[s_idx];
                let (core, is_end) = if let Some(c) = after_pref
                    .strip_suffix(suff_end.as_str())
                    .filter(|c| inv_core.contains_key(c))
                {
                    (c, true)
                } else if let Some(c) = after_pref
                    .strip_suffix(suff_mid.as_str())
                    .filter(|c| inv_core.contains_key(c))
                {
                    (c, false)
                } else {
                    return Err(VoynichError::Validation(format!(
                        "H3-C decode suffix/core mismatch on '{tok}' (end='{suff_end}', mid='{suff_mid}')"
                    )));
                };

                let ch = *inv_core.get(core).ok_or_else(|| {
                    VoynichError::Validation(format!("H3-C unknown core stem '{core}'"))
                })?;
                cur_word.push(ch);
                if is_end {
                    words.push(cur_word);
                    cur_word = String::new();
                }

                if self.local_single_step_period > 0
                    && step.is_multiple_of(self.local_single_step_period)
                {
                    s_idx = (s_idx + 1) % s_len;
                } else {
                    p_idx = (p_idx + self.base_steps[0]) % p_len;
                    s_idx = (s_idx + self.base_steps[1]) % s_len;
                }
                step += 1;
            }
        }
        if !cur_word.is_empty() {
            words.push(cur_word);
        }
        Ok(words)
    }

    pub fn generate_corpus(
        &self,
        latin_text: &str,
        total_lines: usize,
        folios_count: usize,
        seed: u64,
    ) -> Result<(GeneratedCorpusSlice, usize, bool)> {
        let words = normalize_naibbe_latin_words(latin_text);
        if words.is_empty() {
            return Err(VoynichError::Validation(
                "H3-C Latin input produced zero normalized words".into(),
            ));
        }
        let mut rng = SplitMix64::new(seed.wrapping_add(99));
        let mut line_lengths = Vec::with_capacity(total_lines);
        for _ in 0..total_lines {
            line_lengths
                .push(self.dev_line_lengths[rng.next_index(self.dev_line_lengths.len())].max(1));
        }
        let all_lines = self.encode_words_to_lines(&words, &line_lengths, seed)?;
        let decoded = self.decode_lines_to_words(&all_lines, seed)?;
        let exact = decoded == words;

        let mut slice_lines = Vec::with_capacity(total_lines);
        for l_idx in 0..total_lines {
            slice_lines.push(all_lines[l_idx % all_lines.len()].clone());
        }
        let slice = build_generated_corpus_slice(&self.model_id, &slice_lines, folios_count)?;
        Ok((slice, decoded.len(), exact))
    }

    /// Compact canonical binary representation bytes (rings + 23 core stems + schedule + line hist).
    pub fn generator_description_bytes(&self) -> usize {
        let p_b: usize = self.ring_prefix.iter().map(|s| 1 + s.len()).sum();
        let sm_b: usize = self.ring_suffix_mid.iter().map(|s| 1 + s.len()).sum();
        let se_b: usize = self.ring_suffix_end.iter().map(|s| 1 + s.len()).sum();
        let c_b: usize = self.letter_core.values().map(|s| 1 + s.len()).sum();
        let mut h: BTreeMap<usize, u32> = BTreeMap::new();
        for &l in &self.dev_line_lengths {
            *h.entry(l).or_insert(0) += 1;
        }
        6 + p_b + sm_b + se_b + c_b + 6 + (2 + h.len() * 5)
    }
}

// ---------------------------------------------------------------------------
// 6. Fair Complexity Accounting, Hypotheses, and Locked Experiment
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M9bComplexityRecord {
    pub model_id: String,
    pub hypothesis_family: String,
    pub adjustable_parameter_count: usize,
    pub generator_description_bytes: usize,
    pub external_input_data_bytes: usize,
    pub total_system_bytes: usize,
    pub requires_external_randomness: bool,
    pub external_voynich_b_prior_exposure: bool,
    pub lossless_roundtrip_verified: bool,
    pub roundtrip_units_verified: String,
    pub notes: String,
}

fn line_hist_bytes(line_lengths: &[usize]) -> usize {
    let mut h: BTreeMap<usize, u32> = BTreeMap::new();
    for &l in line_lengths {
        *h.entry(l).or_insert(0) += 1;
    }
    2 + h.len() * 5
}

fn naibbe_table_bytes(tables: &NaibbeTableSet) -> usize {
    4 + tables.entries.values().map(|v| 1 + v.len()).sum::<usize>()
}

pub fn default_m9b_hypothesis_registry() -> Result<HypothesisRegistry> {
    let cid = CaseId::new("CASE-002-VOYNICH")?;
    let ts = "2026-12-22T20:30:00Z";
    let mut reg = HypothesisRegistry::new(
        cid.clone(),
        "CASE-002-HYP-M9B-V4",
        "CASE-002 M9B Naibbe & Deterministic-Wheel H3 Hybrid Hypotheses",
        "Evaluates H2 (Naibbe) and concrete H3 (hybrid) models alongside frozen M8D.1 finalist and N0/N1/N2 controls.",
        "Revises CASE-002-HYP-M8D1-V3. Local SHA-256 digest only; published Greshko (2025) tables carry Voynich-B prior exposure.",
    );

    let entries = vec![
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H1-MECHANICAL-GENERATION".into(),
            case_id: cid.clone(),
            title: "H1: Mechanical or algorithmic generation".into(),
            description: "Compact rotating-element generator without semantic source plaintext (frozen M8D1-C1-A125-BPER4 reference).".into(),
            mechanism_family: "mechanical_or_algorithmic_generation".into(),
            assumptions: vec!["No external semantic plaintext required.".into()],
            measurable_predictions: vec![PredictionSpec::NotYetSpecified {
                reason: "Frozen M8D.1 finalist retained unmodified as reference comparator.".into(),
            }],
            potential_falsifiers: vec!["Outperformed on both fit and complexity by H2 or H3 on unexposed evaluation corpora.".into()],
            required_evidence: vec!["M8D1-C1-A125-BPER4 evaluation metrics".into()],
            known_limitations: vec!["Resemblance never implies historical authorship.".into()],
            registration_version: "4.0.0".into(),
            registered_at_utc: ts.into(),
            revises: Some("CASE-002-HYP-M8D1-V3".into()),
            revision_reason: Some("Retained unmodified for M9B comparison".into()),
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H2-ENCODED-NATURAL-LANGUAGE".into(),
            case_id: cid.clone(),
            title: "H2: Encoded natural language".into(),
            description: "Reversible cipher encoding of Latin plaintext (H2-VERBOSE-CIPHER-V1 and faithful Greshko 2025 Naibbe variants).".into(),
            mechanism_family: "encoded_natural_language".into(),
            assumptions: vec!["Ciphertext remains reversibly decodable to source Latin.".into()],
            measurable_predictions: vec![PredictionSpec::NotYetSpecified {
                reason: "Evaluated exploratorily against M8B Dev/Val/Q13.".into(),
            }],
            potential_falsifiers: vec!["Requires Voynich-B-tuned lookup tables to beat simpler controls.".into()],
            required_evidence: vec!["Lossless round-trip check + 10-metric comparisons".into()],
            known_limitations: vec!["Only Pliny NH 20 Latin tested here; published Naibbe tables carry Voynich-B prior exposure.".into()],
            registration_version: "4.0.0".into(),
            registered_at_utc: ts.into(),
            revises: Some("CASE-002-HYP-M8D1-V3".into()),
            revision_reason: Some("Expanded with faithful Naibbe v2 cipher".into()),
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H3-HYBRID-MIXED-SYSTEM".into(),
            case_id: cid.clone(),
            title: "H3: Hybrid or mixed mechanical-linguistic system".into(),
            description: "Combines meaningful reversible Latin plaintext encoding with deterministic mechanical wheel scheduling or rotating affix rings (no dice/cards).".into(),
            mechanism_family: "hybrid_or_mixed_system".into(),
            assumptions: vec!["Deterministic wheels can schedule table selection or rotating affixes without external dice/cards.".into()],
            measurable_predictions: vec![PredictionSpec::Specified {
                prediction_id: "P-H3-M9B-LOSSLESS".into(),
                target_measurement: "lossless_roundtrip_verified and aggregate_distance_ppm".into(),
                expectation: "H3-A, H3-B, and H3-C remain 100% lossless while eliminating external dice/cards randomness.".into(),
                conditions: vec!["Evaluated on Pliny NH 20 Latin with M8B Dev/Val/Q13".into()],
            }],
            potential_falsifiers: vec!["Deterministic scheduling induces short cycles, destroys ambiguity-free decoding, or severely degrades fit vs stochastic Naibbe.".into()],
            required_evidence: vec!["Round-trip tests + stochastic vs wheel contrast table".into()],
            known_limitations: vec!["Evaluated on previously observed M8B Q13 corpus (exploratory only).".into()],
            registration_version: "4.0.0".into(),
            registered_at_utc: ts.into(),
            revises: Some("CASE-002-HYP-M8D1-V3".into()),
            revision_reason: Some("First concrete H3 implementations executed in M9B".into()),
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H2-M9B-A-NAIBBE-PRIOR-VS-ARCHITECTURE".into(),
            case_id: cid.clone(),
            title: "H2-M9B-A: Naibbe Prior-Tuning vs Architecture".into(),
            description: "Tests how much of Greshko (2025) Naibbe's statistical match derives from its hand-tuned Voynich-B glyph tables versus its 6-table unigram/bigram cipher architecture alone.".into(),
            mechanism_family: "naibbe_prior_exposure_ablation".into(),
            assumptions: vec!["Dev-fitted 414-cell tables preserve Naibbe's exact architecture without Voynich-B design exposure.".into()],
            measurable_predictions: vec![PredictionSpec::Specified {
                prediction_id: "P-M9B-A".into(),
                target_measurement: "delta(aggregate_distance_ppm) between H2-NAIBBE-DEV-FIT and H2-NAIBBE-V2-78".into(),
                expectation: "Measures whether Dev-fit preserves Q13 fit or incurs a substantial discrepancy penalty compared to published Voynich-B-tuned tables.".into(),
                conditions: vec!["Identical 78-card deck, 17/36 respacing, unambiguous checks, seed=0".into()],
            }],
            potential_falsifiers: vec!["Dev-fit matches or beats published Greshko tables on Q13 without prior Voynich-B tuning.".into()],
            required_evidence: vec!["Dev, Val, and Q13 paired metric breakdowns".into()],
            known_limitations: vec!["42-folio Dev corpus has smaller vocabulary than full Voynich B.".into()],
            registration_version: "1.0.0".into(),
            registered_at_utc: ts.into(),
            revises: None,
            revision_reason: None,
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H3-M9B-B-WHEEL-SCHEDULED-NAIBBE".into(),
            case_id: cid.clone(),
            title: "H3-M9B-B: Deterministic Wheel-Scheduled Naibbe".into(),
            description: "Replaces dice respacing and shuffled playing cards with a 19-notch respacing wheel and 13-tooth 5:2:2:2:1:1 table wheel stepped with M8D1-C1 rhythm.".into(),
            mechanism_family: "wheel_scheduled_substitution_cipher".into(),
            assumptions: vec!["Deterministic pointer stepping reproduces weighted table ratios without dice/cards.".into()],
            measurable_predictions: vec![PredictionSpec::Specified {
                prediction_id: "P-M9B-B".into(),
                target_measurement: "aggregate_distance_ppm, adjacent_edit_1_ppm, line_initial_tvd_ppm".into(),
                expectation: "Wheel-scheduled Naibbe preserves or improves line-initial structure while remaining lossless and PRNG-free.".into(),
                conditions: vec!["Tested on both Greshko published tables (H3-A) and Dev-fitted tables (H3-B)".into()],
            }],
            potential_falsifiers: vec!["Wheel scheduling causes major degradation vs stochastic Naibbe or fails lossless round-trip.".into()],
            required_evidence: vec!["H3-A vs H2-NAIBBE-V2-78 and H3-B vs H2-NAIBBE-DEV-FIT contrasts".into()],
            known_limitations: vec!["Periodic wheel collision resolution adds deterministic pointer drift.".into()],
            registration_version: "1.0.0".into(),
            registered_at_utc: ts.into(),
            revises: None,
            revision_reason: None,
            content_digest: None,
        },
        RegisteredHypothesis {
            schema_version: REGISTERED_HYPOTHESIS_SCHEMA_VERSION.into(),
            hypothesis_id: "H3-M9B-C-COMPACT-VOLVELLE-CIPHER".into(),
            case_id: cid,
            title: "H3-M9B-C: Compact Keyed Volvelle Cipher".into(),
            description: "Minimal Dev-fitted rotating-ring cipher (8 prefixes + 23 bijective core stems + disjoint 5 mid / 5 end suffixes) stepped with M8D1-C1 rhythm.".into(),
            mechanism_family: "compact_volvelle_substitution_cipher".into(),
            assumptions: vec!["Keyed wheel state lets mid/end suffix rings remain compact and uniquely decodable.".into()],
            measurable_predictions: vec![PredictionSpec::Specified {
                prediction_id: "P-M9B-C".into(),
                target_measurement: "generator_description_bytes, lossless_roundtrip_verified, aggregate_distance_ppm".into(),
                expectation: "Achieves exact 3,500/3,500 word recovery at << 1,000 generator description bytes while bridging M8D1-C1 and H2-VERBOSE.".into(),
                conditions: vec!["Strictly Dev-fitted, zero PRNG, zero Voynich-B prior exposure".into()],
            }],
            potential_falsifiers: vec!["Fails exact decoding or performs worse than both M8D1-C1 and H2-VERBOSE-CIPHER-V1.".into()],
            required_evidence: vec!["Complexity record, round-trip verification, and Dev/Val/Q13 comparisons".into()],
            known_limitations: vec!["Requires key synchronization (initial ring state + line lengths) to decode.".into()],
            registration_version: "1.0.0".into(),
            registered_at_utc: ts.into(),
            revises: None,
            revision_reason: None,
            content_digest: None,
        },
    ];

    for h in entries {
        reg.register(h)?;
    }
    Ok(reg.with_digest()?)
}

pub fn default_m9b_locked_experiment(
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
            "naibbe_respace_num".into(),
            CanonicalParamValue::Unsigned(17),
        ),
        (
            "naibbe_respace_den".into(),
            CanonicalParamValue::Unsigned(36),
        ),
        ("wheel_13_len".into(), CanonicalParamValue::Unsigned(13)),
        (
            "respace_wheel_19_len".into(),
            CanonicalParamValue::Unsigned(19),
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
        experiment_id: "exp-m9b-naibbe-hybrid-v1".into(),
        title: "CASE-002 M9B Faithful Naibbe Cipher & Deterministic-Wheel H3 Hybrid Evaluation".into(),
        research_question: "How does a faithful Greshko (2025) Naibbe cipher compare against Dev-fitted Naibbe, zero-PRNG wheel-scheduled Naibbe (H3-A/H3-B), a compact keyed volvelle cipher (H3-C), and existing M8D.1/N0/N1/N2/H2 baselines under identical M8B Dev/Val/Q13 metrics?".into(),
        hypothesis_ids: hypotheses.hypotheses.keys().cloned().collect(),
        hypothesis_registry_digest: hyp_dig,
        corpus_catalog_digest: cat_dig,
        source_ids: catalog.sources.keys().cloned().collect(),
        witness_ids: catalog.witnesses.keys().cloned().collect(),
        normalization_profile_ids: norm_digests.keys().cloned().collect(),
        normalization_profile_digests: norm_digests,
        measurement_definitions: vec![MeasurementDefinitionRef {
            measurement_id: "M9B-NAIBBE-HYBRID-ENDPOINTS".into(),
            measurement_kind: "10_metric_m8c_aggregate_plus_lossless_roundtrip_and_complexity".into(),
            description: "Unchanged M8C 10-dimension equal-weight aggregate, matched-size TTR (N=1991), lossless round-trip verification, and separated generator/external-data byte accounting.".into(),
            parameters: BTreeMap::new(),
        }],
        parameters: params,
        inclusion_criteria: vec![
            "Dev(42f) used strictly for Dev-fitted models (H2-NAIBBE-DEV-FIT, H3-B, H3-C, N0/N1/N2, H2-VERBOSE, M8D1-C1); Val(18f) and Q13(20f) evaluated strictly exploratorily.".into(),
        ],
        exclusion_criteria: vec![
            "No tuning on Val or Q13; Greshko (2025) tables explicitly flagged external_voynich_b_prior_exposure=true; no access to any M8E independent evaluation corpus.".into(),
        ],
        planned_comparisons: vec![
            PlannedComparisonSpec {
                comparison_id: "CMP-M9B-PRIOR-VS-ARCH".into(),
                left_witness_id: "W-ZL3B".into(),
                right_witness_id: "W-ZL3B".into(),
                normalization_profile_id: "norm-eva-conservative-v1".into(),
                rationale: "H2-NAIBBE-V2-78 (Voynich-B tables) vs H2-NAIBBE-DEV-FIT (Dev-only tables).".into(),
            },
            PlannedComparisonSpec {
                comparison_id: "CMP-M9B-STOCH-VS-WHEEL".into(),
                left_witness_id: "W-ZL3B".into(),
                right_witness_id: "W-ZL3B".into(),
                normalization_profile_id: "norm-eva-conservative-v1".into(),
                rationale: "Dice+cards Naibbe vs zero-PRNG 19-notch/13-tooth wheel-scheduled Naibbe.".into(),
            },
        ],
        evaluation_criteria: vec![
            "Report all 12 models and sensitivity rows unconditionally; classify exploratory M8B results as Inconclusive and separate Voynich-B-exposed tables from Dev-only models.".into(),
        ],
        implementation_version: "0.1.0".into(),
        lifecycle_state: ExperimentLifecycleState::Draft,
        lifecycle_history: vec![],
        revises: Some("exp-m8d1-dose-response-v1".into()),
        revision_reason: Some("Evaluate H2 (Naibbe) and concrete H3 (hybrid) models alongside frozen M8D.1 finalist".into()),
        partition_id: Some(partition.partition_id.clone()),
        partition_manifest_digest: Some(part_dig),
        evaluation_mode: Some(EvaluationMode::Exploratory),
        random_seed: Some(0),
        digest_strategy: CANONICAL_NO_FLOAT_DIGEST_STRATEGY.into(),
        trust_limitation: "Local SHA-256 lock digest prevents post-registration tampering; Q13 remains observed exploratory data and Greshko tables carry Voynich-B prior exposure.".into(),
        lock_digest: None,
    };

    Ok(spec
        .register(
            "Register M9B Naibbe & deterministic-wheel H3 hybrid protocol before execution",
            Some("nullwake-m9b".into()),
            Some("2026-12-22T20:30:00Z".into()),
        )?
        .lock(
            "Lock M9B Naibbe & H3 hybrid protocol, fixed wheel parameters, and exploratory mode",
            Some("nullwake-m9b".into()),
            Some("2026-12-22T20:30:00Z".into()),
        )?)
}

// ---------------------------------------------------------------------------
// 7. Report Structures, Pipeline Execution & Independent Verification
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M9bModelResult {
    pub model_id: String,
    pub model_family: String,
    pub external_voynich_b_prior_exposure: bool,
    pub requires_external_randomness: bool,
    pub config_digest: String,
    pub dev_comparison: ModelTargetComparison,
    pub dev_matched_vocab: MatchedVocabComparison,
    pub val_comparison: ModelTargetComparison,
    pub val_matched_vocab: MatchedVocabComparison,
    pub q13_comparison: ModelTargetComparison,
    pub q13_matched_vocab: MatchedVocabComparison,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encryption_stats: Option<NaibbeEncryptionStats>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M9bContrastRow {
    pub contrast_id: String,
    pub description: String,
    pub model_a: String,
    pub model_b: String,
    pub dev_agg_delta_ppm: i64,
    pub val_agg_delta_ppm: i64,
    pub q13_agg_delta_ppm: i64,
    pub q13_adj_edit1_delta_ppm: i64,
    pub q13_line_init_delta_ppm: i64,
    pub q13_h2_delta_micro_bits: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M9bSensitivityRow {
    pub axis: String,
    pub variant_label: String,
    pub model_id: String,
    pub aggregate_distance_ppm: u64,
    pub adj_edit1_ppm: u64,
    pub line_init_tvd_ppm: u64,
    pub abs_h2_diff_micro_bits: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct M9bNaibbeHybridReport {
    pub schema_version: String,
    pub case_id: CaseId,
    pub experiment_id: String,
    pub experiment_lock_digest: String,
    pub hypothesis_registry_digest: String,
    pub evaluation_mode: EvaluationMode,
    pub corpus_catalog_digest: String,
    pub partition_digest: String,
    pub latin_control_meta: LatinControlMetadata,
    pub naibbe_table_meta: NaibbeTableMetadata,
    pub dev_naibbe_table_digest: String,
    pub model_results: Vec<M9bModelResult>,
    pub complexity_records: Vec<M9bComplexityRecord>,
    pub mechanism_contrasts: Vec<M9bContrastRow>,
    pub sensitivity_results: Vec<M9bSensitivityRow>,
    pub outcome_classification: OutcomeClassification,
    pub outcome_rationale: String,
    pub limitations: Vec<String>,
    pub report_digest: Option<String>,
}

impl M9bNaibbeHybridReport {
    pub fn compute_digest(&self) -> Result<String> {
        let mut clone = self.clone();
        clone.report_digest = None;
        Ok(hash_json(&clone)?)
    }

    pub fn verify_digest(&self) -> Result<String> {
        let embedded = self.report_digest.as_deref().ok_or_else(|| {
            VoynichError::IntegrityMismatch("M9B report missing report_digest".into())
        })?;
        let computed = self.compute_digest()?;
        if embedded != computed {
            return Err(VoynichError::IntegrityMismatch(format!(
                "M9B report digest mismatch: embedded={embedded}, computed={computed}"
            )));
        }
        Ok(computed)
    }

    pub fn write_json(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let data = serde_json::to_vec_pretty(self)?;
        std::fs::write(path, data)?;
        Ok(())
    }

    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        Ok(serde_json::from_slice(&bytes)?)
    }
}

#[allow(clippy::too_many_arguments)]
fn eval_three_splits(
    model_id: &str,
    model_family: &str,
    external_voynich_b_prior_exposure: bool,
    requires_external_randomness: bool,
    config_digest: &str,
    slice: &GeneratedCorpusSlice,
    dev_res: &crate::metrics::WitnessResearchMetrics,
    dev_base: &crate::baseline::WitnessBaselineMeasurement,
    val_res: &crate::metrics::WitnessResearchMetrics,
    val_base: &crate::baseline::WitnessBaselineMeasurement,
    q13_res: &crate::metrics::WitnessResearchMetrics,
    q13_base: &crate::baseline::WitnessBaselineMeasurement,
    dev_doc: &NormalizedWitnessDocument,
    val_doc: &NormalizedWitnessDocument,
    q13_doc: &NormalizedWitnessDocument,
    encryption_stats: Option<NaibbeEncryptionStats>,
) -> Result<M9bModelResult> {
    let dev_comparison = compare_model_against_target(
        model_id,
        config_digest,
        "Dev (W-ZL3B)",
        slice,
        dev_res,
        dev_base,
    )?;
    let val_comparison = compare_model_against_target(
        model_id,
        config_digest,
        "Val (W-ZL3B)",
        slice,
        val_res,
        val_base,
    )?;
    let q13_comparison = compare_model_against_target(
        model_id,
        config_digest,
        "Q13 (W-ZL3B)",
        slice,
        q13_res,
        q13_base,
    )?;

    let dev_matched_vocab =
        compute_matched_vocab_comparison(model_id, "Dev (W-ZL3B)", &slice.doc, dev_doc);
    let val_matched_vocab =
        compute_matched_vocab_comparison(model_id, "Val (W-ZL3B)", &slice.doc, val_doc);
    let q13_matched_vocab =
        compute_matched_vocab_comparison(model_id, "Q13 (W-ZL3B)", &slice.doc, q13_doc);

    Ok(M9bModelResult {
        model_id: model_id.to_string(),
        model_family: model_family.to_string(),
        external_voynich_b_prior_exposure,
        requires_external_randomness,
        config_digest: config_digest.to_string(),
        dev_comparison,
        dev_matched_vocab,
        val_comparison,
        val_matched_vocab,
        q13_comparison,
        q13_matched_vocab,
        encryption_stats,
    })
}

fn make_contrast(
    contrast_id: &str,
    description: &str,
    a: &M9bModelResult,
    b: &M9bModelResult,
) -> M9bContrastRow {
    M9bContrastRow {
        contrast_id: contrast_id.into(),
        description: description.into(),
        model_a: a.model_id.clone(),
        model_b: b.model_id.clone(),
        dev_agg_delta_ppm: a.dev_comparison.aggregate_distance_ppm as i64
            - b.dev_comparison.aggregate_distance_ppm as i64,
        val_agg_delta_ppm: a.val_comparison.aggregate_distance_ppm as i64
            - b.val_comparison.aggregate_distance_ppm as i64,
        q13_agg_delta_ppm: a.q13_comparison.aggregate_distance_ppm as i64
            - b.q13_comparison.aggregate_distance_ppm as i64,
        q13_adj_edit1_delta_ppm: a.q13_comparison.model_snapshot.adjacent_edit_1_ppm as i64
            - b.q13_comparison.model_snapshot.adjacent_edit_1_ppm as i64,
        q13_line_init_delta_ppm: a.q13_comparison.model_snapshot.line_initial_tvd_ppm as i64
            - b.q13_comparison.model_snapshot.line_initial_tvd_ppm as i64,
        q13_h2_delta_micro_bits: a.q13_comparison.model_snapshot.h2_micro_bits as i64
            - b.q13_comparison.model_snapshot.h2_micro_bits as i64,
    }
}

pub fn run_m9b_naibbe_hybrid_experiment(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    partition: &PartitionManifest,
    corpus_root: &Path,
    volatile_metadata: VolatileExecutionInfo,
) -> Result<(M9bNaibbeHybridReport, ExperimentReproducibilityManifest)> {
    let lock_digest = spec.verify_lock_digest()?;
    if spec.lifecycle_state != ExperimentLifecycleState::PredictionsLocked {
        return Err(VoynichError::Validation(
            "M9B experiment must be in predictions_locked state".into(),
        ));
    }
    let eval_mode = spec
        .evaluation_mode
        .ok_or_else(|| VoynichError::Validation("M9B spec missing evaluation_mode".into()))?;
    let catalog_digest = catalog.verify_embedded_digest()?;
    let hyp_digest = hypotheses.verify_embedded_digest()?;
    if spec.corpus_catalog_digest != catalog_digest || spec.hypothesis_registry_digest != hyp_digest
    {
        return Err(VoynichError::IntegrityMismatch(
            "M9B spec catalog or hypothesis digest mismatch".into(),
        ));
    }
    validate_corpus_on_disk(catalog, corpus_root)?;
    let part_summary = validate_partition_against_corpus(partition, catalog)?;
    if spec.partition_manifest_digest.as_deref() != Some(part_summary.partition_digest.as_str()) {
        return Err(VoynichError::IntegrityMismatch(
            "M9B spec partition digest mismatch".into(),
        ));
    }

    let latin_meta_path = corpus_root.join("controls/pliny_nh20_latin_control_meta.json");
    let (latin_meta, latin_text) =
        LatinControlMetadata::load_and_verify(&latin_meta_path, corpus_root)?;
    let cleaned_naibbe_latin = normalize_naibbe_latin(&latin_text);
    let pliny_raw_bytes = latin_text.len();

    let naibbe_meta_path = corpus_root.join("controls/naibbe_tables_greshko_2025_meta.json");
    let (naibbe_meta, greshko_tables) =
        NaibbeTableSet::load_greshko_csv(&naibbe_meta_path, corpus_root)?;
    let greshko_catalog = NaibbeBigramCatalog::build(&greshko_tables)?;

    let full_zl = catalog.normalize_witness(corpus_root, "W-ZL3B", "norm-eva-conservative-v1")?;
    let dev_doc =
        subset_doc_for_role_partial_aware(&full_zl, partition, PartitionRole::Development)?
            .ok_or_else(|| VoynichError::Validation("missing W-ZL3B Dev slice".into()))?
            .doc;
    let val_doc =
        subset_doc_for_role_partial_aware(&full_zl, partition, PartitionRole::Validation)?
            .ok_or_else(|| VoynichError::Validation("missing W-ZL3B Val slice".into()))?
            .doc;
    let q13_doc = subset_doc_for_role_partial_aware(&full_zl, partition, PartitionRole::HeldOut)?
        .ok_or_else(|| VoynichError::Validation("missing W-ZL3B Q13 slice".into()))?
        .doc;
    let dev_doc = &dev_doc;
    let val_doc = &val_doc;

    let dev_res = compute_research_metrics(dev_doc, catalog, 0, 20, 0)?;
    let dev_base = compute_witness_baseline(dev_doc, &[2, 3])?;
    let val_res = compute_research_metrics(val_doc, catalog, 0, 20, 0)?;
    let val_base = compute_witness_baseline(val_doc, &[2, 3])?;
    let q13_res = compute_research_metrics(&q13_doc, catalog, 0, 20, 0)?;
    let q13_base = compute_witness_baseline(&q13_doc, &[2, 3])?;

    let (_, dev_line_lengths) = dev_confirmed_tokens_and_line_lengths(dev_doc);
    let hist_b = line_hist_bytes(&dev_line_lengths);

    // Strictly Dev-fitted tables & models
    let dev_naibbe_tables = NaibbeTableSet::fit_strictly_on_dev(dev_doc)?;
    let dev_naibbe_digest = dev_naibbe_tables.digest()?;
    let dev_naibbe_catalog = NaibbeBigramCatalog::build(&dev_naibbe_tables)?;
    let h3c_model = CompactVolvelleCipherModel::fit_on_dev(dev_doc)?;

    let n0 = N0IidSymbolModel::fit_on_dev(dev_doc)?;
    let n1 = N1TokenShuffleModel::fit_on_dev(dev_doc)?;
    let n2 = N2CharMarkovModel::fit_on_dev(dev_doc)?;
    let h2_verb = H2VerboseCipherModel::build_on_dev(
        dev_doc,
        &latin_meta.source_id,
        &latin_meta.content_sha256,
    )?;

    // Frozen M8D1-C1-A125-BPER4 finalist from dose_response suite
    let m8d1_base_h1 = fit_h1_wheel_candidates_on_dev(dev_doc)
        .into_iter()
        .find(|c| c.candidate_id == "H1-C4-VOLVELLE-NUDGE15")
        .ok_or_else(|| VoynichError::Validation("missing H1-C4-VOLVELLE-NUDGE15 base".into()))?;
    let m8d1_c1_cfg = build_m8d1_dose_response_suite(dev_doc, &m8d1_base_h1)?
        .into_iter()
        .find(|c| c.candidate_id == "M8D1-C1-A125-BPER4")
        .ok_or_else(|| VoynichError::Validation("missing M8D1-C1-A125-BPER4 config".into()))?;

    let seed = spec.random_seed.unwrap_or(0);
    let total_lines = 400usize;
    let folios_count = 20usize;

    let mut model_results = Vec::new();
    let mut complexity_records = Vec::new();

    // 1..3. Greshko (2025) stochastic Naibbe variants (78, 52, 78-DROP3)
    for (cfg, fam) in [
        (
            NaibbeCipherConfig::greshko_78_card(),
            "H2: Faithful Naibbe v2 (78-card, Voynich-B tables)",
        ),
        (
            NaibbeCipherConfig::greshko_52_card(),
            "H2: Faithful Naibbe v2 (52-card, Voynich-B tables)",
        ),
        (
            NaibbeCipherConfig::greshko_78_drop3(),
            "H2: Faithful Naibbe v2 (78-card, 3% space drop)",
        ),
    ] {
        let (toks, stats) = encrypt_naibbe_stochastic(
            &cleaned_naibbe_latin,
            &greshko_tables,
            &greshko_catalog,
            &cfg,
            seed,
        )?;
        let slice = wrap_tokens_into_slice(
            &cfg.model_id,
            &toks,
            &dev_line_lengths,
            total_lines,
            folios_count,
            seed,
            cfg.space_removal_rate_ppm,
        )?;
        let dig = cfg.digest()?;
        let gen_b = naibbe_table_bytes(&greshko_tables) + 12 + hist_b;
        complexity_records.push(M9bComplexityRecord {
            model_id: cfg.model_id.clone(),
            hypothesis_family: fam.into(),
            adjustable_parameter_count: 414 + 6 + 2,
            generator_description_bytes: gen_b,
            external_input_data_bytes: pliny_raw_bytes,
            total_system_bytes: gen_b + pliny_raw_bytes,
            requires_external_randomness: true,
            external_voynich_b_prior_exposure: true,
            lossless_roundtrip_verified: stats.lossless_roundtrip_verified,
            roundtrip_units_verified: format!(
                "{} chars (retries={}, fallbacks={}, ambig_dec={})",
                stats.roundtrip_chars,
                stats.ambiguity_retries,
                stats.fallback_emits,
                stats.ambiguous_decoded_tokens
            ),
            notes: "Uses published Greshko (2025) Voynich-B tables + dice respacing + shuffled card deck.".into(),
        });
        model_results.push(eval_three_splits(
            &cfg.model_id,
            fam,
            true,
            true,
            &dig,
            &slice,
            &dev_res,
            &dev_base,
            &val_res,
            &val_base,
            &q13_res,
            &q13_base,
            dev_doc,
            val_doc,
            &q13_doc,
            Some(stats),
        )?);
    }

    // 4. Dev-fitted stochastic Naibbe (zero Voynich-B prior exposure)
    let dev_naibbe_cfg = NaibbeCipherConfig::dev_fit_78_card();
    let (dn_toks, dn_stats) = encrypt_naibbe_stochastic(
        &cleaned_naibbe_latin,
        &dev_naibbe_tables,
        &dev_naibbe_catalog,
        &dev_naibbe_cfg,
        seed,
    )?;
    let dn_slice = wrap_tokens_into_slice(
        &dev_naibbe_cfg.model_id,
        &dn_toks,
        &dev_line_lengths,
        total_lines,
        folios_count,
        seed,
        0,
    )?;
    let dn_gen_b = naibbe_table_bytes(&dev_naibbe_tables) + 12 + hist_b;
    complexity_records.push(M9bComplexityRecord {
        model_id: dev_naibbe_cfg.model_id.clone(),
        hypothesis_family: "H2: Architecture-Matched Naibbe (Dev-fitted tables)".into(),
        adjustable_parameter_count: 414 + 6 + 2,
        generator_description_bytes: dn_gen_b,
        external_input_data_bytes: pliny_raw_bytes,
        total_system_bytes: dn_gen_b + pliny_raw_bytes,
        requires_external_randomness: true,
        external_voynich_b_prior_exposure: false,
        lossless_roundtrip_verified: dn_stats.lossless_roundtrip_verified,
        roundtrip_units_verified: format!(
            "{} chars (retries={}, fallbacks={}, ambig_dec={})",
            dn_stats.roundtrip_chars,
            dn_stats.ambiguity_retries,
            dn_stats.fallback_emits,
            dn_stats.ambiguous_decoded_tokens
        ),
        notes: "Identical 6-table Naibbe architecture fitted strictly on 42f Dev corpus (zero Voynich-B table exposure).".into(),
    });
    model_results.push(eval_three_splits(
        &dev_naibbe_cfg.model_id,
        "H2: Architecture-Matched Naibbe (Dev-fitted tables)",
        false,
        true,
        &dev_naibbe_cfg.digest()?,
        &dn_slice,
        &dev_res,
        &dev_base,
        &val_res,
        &val_base,
        &q13_res,
        &q13_base,
        dev_doc,
        val_doc,
        &q13_doc,
        Some(dn_stats),
    )?);

    // 5. H3-A: Zero-PRNG Wheel-Scheduled Naibbe (Published tables)
    let h3a_cfg = WheelNaibbeConfig::h3a_published();
    let (h3a_slice, h3a_stats) = generate_wheel_naibbe_slice(
        &cleaned_naibbe_latin,
        &greshko_tables,
        &greshko_catalog,
        &h3a_cfg,
        &dev_line_lengths,
        total_lines,
        folios_count,
        seed,
    )?;
    let h3a_gen_b = naibbe_table_bytes(&greshko_tables) + 13 + 3 + 4 + hist_b;
    complexity_records.push(M9bComplexityRecord {
        model_id: h3a_cfg.model_id.clone(),
        hypothesis_family: "H3-A: Zero-PRNG Wheel-Scheduled Naibbe (Voynich-B tables)".into(),
        adjustable_parameter_count: 414 + 13 + 19 + 4,
        generator_description_bytes: h3a_gen_b,
        external_input_data_bytes: pliny_raw_bytes,
        total_system_bytes: h3a_gen_b + pliny_raw_bytes,
        requires_external_randomness: false,
        external_voynich_b_prior_exposure: true,
        lossless_roundtrip_verified: h3a_stats.lossless_roundtrip_verified,
        roundtrip_units_verified: format!(
            "{} chars (retries={}, fallbacks={}, ambig_dec={})",
            h3a_stats.roundtrip_chars,
            h3a_stats.ambiguity_retries,
            h3a_stats.fallback_emits,
            h3a_stats.ambiguous_decoded_tokens
        ),
        notes: "Eliminates dice and playing cards via 19-notch respacing wheel + 13-tooth 5:2:2:2:1:1 wheel + M8D1-C1 rhythm.".into(),
    });
    model_results.push(eval_three_splits(
        &h3a_cfg.model_id,
        "H3-A: Zero-PRNG Wheel-Scheduled Naibbe (Voynich-B tables)",
        true,
        false,
        &h3a_cfg.digest()?,
        &h3a_slice,
        &dev_res,
        &dev_base,
        &val_res,
        &val_base,
        &q13_res,
        &q13_base,
        dev_doc,
        val_doc,
        &q13_doc,
        Some(h3a_stats),
    )?);

    // 6. H3-B: Zero-PRNG Wheel-Scheduled Naibbe (Dev-fitted tables)
    let h3b_cfg = WheelNaibbeConfig::h3b_dev_fit();
    let (h3b_slice, h3b_stats) = generate_wheel_naibbe_slice(
        &cleaned_naibbe_latin,
        &dev_naibbe_tables,
        &dev_naibbe_catalog,
        &h3b_cfg,
        &dev_line_lengths,
        total_lines,
        folios_count,
        seed,
    )?;
    let h3b_gen_b = naibbe_table_bytes(&dev_naibbe_tables) + 13 + 3 + 4 + hist_b;
    complexity_records.push(M9bComplexityRecord {
        model_id: h3b_cfg.model_id.clone(),
        hypothesis_family: "H3-B: Zero-PRNG Wheel-Scheduled Naibbe (Dev-fitted tables)".into(),
        adjustable_parameter_count: 414 + 13 + 19 + 4,
        generator_description_bytes: h3b_gen_b,
        external_input_data_bytes: pliny_raw_bytes,
        total_system_bytes: h3b_gen_b + pliny_raw_bytes,
        requires_external_randomness: false,
        external_voynich_b_prior_exposure: false,
        lossless_roundtrip_verified: h3b_stats.lossless_roundtrip_verified,
        roundtrip_units_verified: format!(
            "{} chars (retries={}, fallbacks={}, ambig_dec={})",
            h3b_stats.roundtrip_chars,
            h3b_stats.ambiguity_retries,
            h3b_stats.fallback_emits,
            h3b_stats.ambiguous_decoded_tokens
        ),
        notes: "Zero-PRNG wheel scheduler + strictly Dev-fitted 414-cell tables (zero Voynich-B prior exposure).".into(),
    });
    model_results.push(eval_three_splits(
        &h3b_cfg.model_id,
        "H3-B: Zero-PRNG Wheel-Scheduled Naibbe (Dev-fitted tables)",
        false,
        false,
        &h3b_cfg.digest()?,
        &h3b_slice,
        &dev_res,
        &dev_base,
        &val_res,
        &val_base,
        &q13_res,
        &q13_base,
        dev_doc,
        val_doc,
        &q13_doc,
        Some(h3b_stats),
    )?);

    // 7. H3-C: Compact Keyed Volvelle Cipher (strictly Dev-fitted, zero PRNG, lossless)
    let (h3c_slice, h3c_words_rt, h3c_exact) =
        h3c_model.generate_corpus(&latin_text, total_lines, folios_count, seed)?;
    let h3c_gen_b = h3c_model.generator_description_bytes();
    complexity_records.push(M9bComplexityRecord {
        model_id: h3c_model.model_id.clone(),
        hypothesis_family: "H3-C: Compact Keyed Volvelle Cipher (Dev-fitted)".into(),
        adjustable_parameter_count: 8 + 5 + 5 + 23 + 4,
        generator_description_bytes: h3c_gen_b,
        external_input_data_bytes: pliny_raw_bytes,
        total_system_bytes: h3c_gen_b + pliny_raw_bytes,
        requires_external_randomness: false,
        external_voynich_b_prior_exposure: false,
        lossless_roundtrip_verified: h3c_exact,
        roundtrip_units_verified: format!("{h3c_words_rt} normalized Latin words"),
        notes: "Compact 23-stem + 8-prefix + disjoint 5-mid/5-end suffix volvelle cipher with M8D1-C1 stepping.".into(),
    });
    model_results.push(eval_three_splits(
        &h3c_model.model_id,
        "H3-C: Compact Keyed Volvelle Cipher (Dev-fitted)",
        false,
        false,
        &h3c_model.digest()?,
        &h3c_slice,
        &dev_res,
        &dev_base,
        &val_res,
        &val_base,
        &q13_res,
        &q13_base,
        dev_doc,
        val_doc,
        &q13_doc,
        None,
    )?);

    // 8..12. Existing Reference Models (M8D1-C1, H2-VERBOSE, N0, N1, N2)
    let mut m8d1_gen = DoseGenerator::new(m8d1_c1_cfg.clone(), seed)?;
    let (m8d1_slice, _) = m8d1_gen.generate_corpus(&dev_line_lengths, total_lines, folios_count)?;
    let m8d1_dig = m8d1_c1_cfg.config_digest()?;
    complexity_records.push(M9bComplexityRecord {
        model_id: m8d1_c1_cfg.candidate_id.clone(),
        hypothesis_family: "H1: Frozen M8D.1 Deterministic Wheel Finalist".into(),
        adjustable_parameter_count: 43,
        generator_description_bytes: 170,
        external_input_data_bytes: 0,
        total_system_bytes: 170,
        requires_external_randomness: false,
        external_voynich_b_prior_exposure: false,
        lossless_roundtrip_verified: false,
        roundtrip_units_verified: "N/A (non-cipher mechanical generator)".into(),
        notes:
            "Frozen M8D.1 finalist reference (3 rings, 30 slots, beat mod 8 + line reset mod 4)."
                .into(),
    });
    model_results.push(eval_three_splits(
        &m8d1_c1_cfg.candidate_id,
        "H1: Frozen M8D.1 Deterministic Wheel Finalist",
        false,
        false,
        &m8d1_dig,
        &m8d1_slice,
        &dev_res,
        &dev_base,
        &val_res,
        &val_base,
        &q13_res,
        &q13_base,
        dev_doc,
        val_doc,
        &q13_doc,
        None,
    )?);

    let h2_slice = h2_verb.generate_corpus(&latin_text, total_lines, folios_count, seed)?;
    complexity_records.push(M9bComplexityRecord {
        model_id: h2_verb.model_id.clone(),
        hypothesis_family: "H2: M8C Verbose Homophonic Latin Cipher".into(),
        adjustable_parameter_count: h2_verb.decode_table.len(),
        generator_description_bytes: 3456,
        external_input_data_bytes: pliny_raw_bytes,
        total_system_bytes: 3456 + pliny_raw_bytes,
        requires_external_randomness: true,
        external_voynich_b_prior_exposure: false,
        lossless_roundtrip_verified: true,
        roundtrip_units_verified: "3500 normalized Latin words (M8C reference)".into(),
        notes: "M8C reference verbose homophonic substitution cipher over Pliny NH 20.".into(),
    });
    model_results.push(eval_three_splits(
        &h2_verb.model_id,
        "H2: M8C Verbose Homophonic Latin Cipher",
        false,
        true,
        &h2_verb.model_digest()?,
        &h2_slice,
        &dev_res,
        &dev_base,
        &val_res,
        &val_base,
        &q13_res,
        &q13_base,
        dev_doc,
        val_doc,
        &q13_doc,
        None,
    )?);

    for (id, fam, dig, slice, params, gen_b) in [
        (
            n0.model_id.clone(),
            "N0: Unigram i.i.d. Symbols",
            n0.model_digest()?,
            n0.generate_corpus(total_lines, folios_count, seed)?,
            n0.symbol_weights.len() + 2,
            285usize,
        ),
        (
            n1.model_id.clone(),
            "N1: Dev Token-Shuffle Baseline",
            n1.model_digest()?,
            n1.generate_corpus(total_lines, folios_count, seed)?,
            n1.unique_dev_types + 1,
            16312usize,
        ),
        (
            n2.model_id.clone(),
            "N2: Order-2 Char Markov Baseline",
            n2.model_digest()?,
            n2.generate_corpus(total_lines, folios_count, seed)?,
            n2.transitions.len() + 1,
            6142usize,
        ),
    ] {
        complexity_records.push(M9bComplexityRecord {
            model_id: id.clone(),
            hypothesis_family: fam.into(),
            adjustable_parameter_count: params,
            generator_description_bytes: gen_b,
            external_input_data_bytes: 0,
            total_system_bytes: gen_b,
            requires_external_randomness: true,
            external_voynich_b_prior_exposure: false,
            lossless_roundtrip_verified: false,
            roundtrip_units_verified: "N/A (statistical control)".into(),
            notes: "Unmodified M8C/M8D.1 statistical reference baseline.".into(),
        });
        model_results.push(eval_three_splits(
            &id, fam, false, true, &dig, &slice, &dev_res, &dev_base, &val_res, &val_base,
            &q13_res, &q13_base, dev_doc, val_doc, &q13_doc, None,
        )?);
    }

    // Mechanism contrasts
    let find_r = |id: &str| -> Result<&M9bModelResult> {
        model_results
            .iter()
            .find(|r| r.model_id == id)
            .ok_or_else(|| VoynichError::Validation(format!("missing M9B model result '{id}'")))
    };
    let mechanism_contrasts = vec![
        make_contrast(
            "C1-PRIOR-VS-ARCH",
            "Dev-fitted Naibbe minus Published Greshko 78-card Naibbe (positive = Voynich-B prior helps fit)",
            find_r("H2-NAIBBE-DEV-FIT")?,
            find_r("H2-NAIBBE-V2-78")?,
        ),
        make_contrast(
            "C2-WHEEL-VS-STOCH-PUB",
            "H3-A Wheel-Scheduled Naibbe minus H2-NAIBBE-V2-78 (Published tables)",
            find_r("H3-A-NAIBBE-WHEEL-SCHEDULE")?,
            find_r("H2-NAIBBE-V2-78")?,
        ),
        make_contrast(
            "C3-WHEEL-VS-STOCH-DEV",
            "H3-B Wheel-Scheduled Naibbe minus H2-NAIBBE-DEV-FIT (Dev-only tables)",
            find_r("H3-B-DEV-NAIBBE-WHEEL")?,
            find_r("H2-NAIBBE-DEV-FIT")?,
        ),
        make_contrast(
            "C4-H3C-VS-M8D1-C1",
            "H3-C Compact Volvelle Cipher minus M8D1-C1-A125-BPER4 (lossless cipher vs pure H1 wheel)",
            find_r("H3-C-COMPACT-VOLVELLE-CIPHER")?,
            find_r("M8D1-C1-A125-BPER4")?,
        ),
        make_contrast(
            "C5-H3C-VS-H2-VERBOSE",
            "H3-C Compact Volvelle Cipher minus M8C H2-VERBOSE-CIPHER-V1",
            find_r("H3-C-COMPACT-VOLVELLE-CIPHER")?,
            find_r("H2-VERBOSE-CIPHER-V1")?,
        ),
    ];

    // Q13 Sensitivity matrix over key models (`W-IT2A`, `W-VT0E`, split norm, seeds 0/1/2)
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
        // H2-NAIBBE-V2-78
        let pub_cfg = NaibbeCipherConfig::greshko_78_card();
        let (pt, _) = encrypt_naibbe_stochastic(
            &cleaned_naibbe_latin,
            &greshko_tables,
            &greshko_catalog,
            &pub_cfg,
            s,
        )?;
        let ps = wrap_tokens_into_slice(
            &pub_cfg.model_id,
            &pt,
            &dev_line_lengths,
            total_lines,
            folios_count,
            s,
            0,
        )?;
        let pc = compare_model_against_target(
            &pub_cfg.model_id,
            &pub_cfg.digest()?,
            label,
            &ps,
            tres,
            tbase,
        )?;
        sensitivity_results.push(M9bSensitivityRow {
            axis: axis.into(),
            variant_label: label.into(),
            model_id: pub_cfg.model_id,
            aggregate_distance_ppm: pc.aggregate_distance_ppm,
            adj_edit1_ppm: pc.model_snapshot.adjacent_edit_1_ppm,
            line_init_tvd_ppm: pc.model_snapshot.line_initial_tvd_ppm,
            abs_h2_diff_micro_bits: pc.abs_h2_diff_micro_bits,
        });

        // H3-A-NAIBBE-WHEEL-SCHEDULE
        let (h3as, _) = generate_wheel_naibbe_slice(
            &cleaned_naibbe_latin,
            &greshko_tables,
            &greshko_catalog,
            &h3a_cfg,
            &dev_line_lengths,
            total_lines,
            folios_count,
            s,
        )?;
        let h3ac = compare_model_against_target(
            &h3a_cfg.model_id,
            &h3a_cfg.digest()?,
            label,
            &h3as,
            tres,
            tbase,
        )?;
        sensitivity_results.push(M9bSensitivityRow {
            axis: axis.into(),
            variant_label: label.into(),
            model_id: h3a_cfg.model_id.clone(),
            aggregate_distance_ppm: h3ac.aggregate_distance_ppm,
            adj_edit1_ppm: h3ac.model_snapshot.adjacent_edit_1_ppm,
            line_init_tvd_ppm: h3ac.model_snapshot.line_initial_tvd_ppm,
            abs_h2_diff_micro_bits: h3ac.abs_h2_diff_micro_bits,
        });

        // H3-C-COMPACT-VOLVELLE-CIPHER
        let (h3cs, _, _) = h3c_model.generate_corpus(&latin_text, total_lines, folios_count, s)?;
        let h3cc = compare_model_against_target(
            &h3c_model.model_id,
            &h3c_model.digest()?,
            label,
            &h3cs,
            tres,
            tbase,
        )?;
        sensitivity_results.push(M9bSensitivityRow {
            axis: axis.into(),
            variant_label: label.into(),
            model_id: h3c_model.model_id.clone(),
            aggregate_distance_ppm: h3cc.aggregate_distance_ppm,
            adj_edit1_ppm: h3cc.model_snapshot.adjacent_edit_1_ppm,
            line_init_tvd_ppm: h3cc.model_snapshot.line_initial_tvd_ppm,
            abs_h2_diff_micro_bits: h3cc.abs_h2_diff_micro_bits,
        });
    }

    let limitations = vec![
        "M8B Q13 is previously observed exploratory data; M9B is NOT confirmatory hypothesis testing.".into(),
        "Greshko (2025) published Naibbe tables carry external Voynich-B prior exposure (flagged external_voynich_b_prior_exposure=true).".into(),
        "Only Pliny Naturalis Historia Book 20 Latin plaintext is tested here; Italian/medieval Latin sensitivity remains future work.".into(),
        "Lossless cipher encoding + statistical resemblance never prove historical authorship or decipherment.".into(),
        "M8E-B independent evaluation on unexposed quires remains unexecuted.".into(),
    ];

    let mut report = M9bNaibbeHybridReport {
        schema_version: NAIBBE_HYBRID_REPORT_SCHEMA_VERSION.into(),
        case_id: spec.case_id.clone(),
        experiment_id: spec.experiment_id.clone(),
        experiment_lock_digest: lock_digest.clone(),
        hypothesis_registry_digest: hyp_digest.clone(),
        evaluation_mode: eval_mode,
        corpus_catalog_digest: catalog_digest.clone(),
        partition_digest: part_summary.partition_digest.clone(),
        latin_control_meta: latin_meta.clone(),
        naibbe_table_meta: naibbe_meta.clone(),
        dev_naibbe_table_digest: dev_naibbe_digest,
        model_results,
        complexity_records,
        mechanism_contrasts,
        sensitivity_results,
        outcome_classification: OutcomeClassification::Inconclusive,
        outcome_rationale: "M9B evaluates faithful Greshko (2025) Naibbe variants, Dev-fitted Naibbe, zero-PRNG wheel-scheduled Naibbe (H3-A/H3-B), and compact keyed volvelle cipher (H3-C) exploratorily on M8B Dev/Val/Q13 against unchanged reference models. Because Q13 was previously observed and published Naibbe tables carry Voynich-B prior exposure, results remain Inconclusive.".into(),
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
    input_source_digests.insert(latin_meta.source_id.clone(), latin_meta.content_sha256);
    input_source_digests.insert(naibbe_meta.source_id.clone(), naibbe_meta.content_sha256);

    let mut output_artifact_digests = BTreeMap::new();
    output_artifact_digests.insert("m9b_naibbe_hybrid_report".into(), rep_dig);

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

pub fn verify_m9b_naibbe_hybrid_bundle(
    spec: &LockedExperimentDefinition,
    catalog: &VoynichCorpusCatalog,
    hypotheses: &HypothesisRegistry,
    partition: &PartitionManifest,
    corpus_root: &Path,
    stored_report: &M9bNaibbeHybridReport,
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
        tool_command: Some("verify_m9b_naibbe_hybrid_bundle".into()),
    };

    let (fresh_report, fresh_manifest) = run_m9b_naibbe_hybrid_experiment(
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
            "M9B report mismatch on independent rerun: stored={stored_r}, recomputed={fresh_r}"
        )));
    }
    let fresh_m = fresh_manifest.verify_deterministic_digest()?;
    if stored_m != fresh_m
        || stored_manifest.input_source_digests != fresh_manifest.input_source_digests
        || stored_manifest.output_artifact_digests != fresh_manifest.output_artifact_digests
    {
        return Err(VoynichError::IntegrityMismatch(format!(
            "M9B manifest mismatch on independent rerun: stored={stored_m}, recomputed={fresh_m}"
        )));
    }
    Ok(())
}
