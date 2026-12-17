# M8C: First Comparative Generative Experiment (`CASE-002-VOYNICH`)

**Milestone Status:** Complete â€” awaiting review (uncommitted, unpushed)  
**Predecessor Commit:** `c2f60bbb3b719a72cd2c6ebf53c0e85d93abfbfa` (`feat(nullwake): establish Voynich research corpus and evaluation infrastructure (M8B)`)  
**Case ID:** `CASE-002-VOYNICH`  
**Experiment ID:** `exp-m8c-comparative-v1`  
**Evaluation Mode:** `exploratory` (cross-section stress test on previously observed M8B Held-Out Q13)  
**Outcome Classification:** `Inconclusive`

---

## Executive Research Summary (Shareable with Andy Funke & the Vibe Coding Anti-Club)

**Bottom line first:** Can a tiny, historically styled rotating-wheel mechanism (`H1-MECH-WHEEL-V1`, just 3 concentric parchment/brass rings, 30 total glyph slots, 38 adjustable parameters, 990 accessible ring states, zero dictionaries, and ~3 operations/token) produce text that matches several broad statistics of Voynichese?

**Partially yes â€” and critically, it also fails in clean, revealing ways that clarify what mechanical generation would still need to explain.**

In Nullwake's locked M8C comparative experiment (`exp-m8c-comparative-v1`, evaluated against our 80-folio quire-isolated Voynich corpus `VOYNICH-M8B-RESEARCH-80F` using Yale/Zandbergen `W-ZL3B` under conservative EVA normalization and cross-checked against independent witness `W-IT2A`):

1. **Where the 3-ring volvelle (`H1-C4-VOLVELLE-NUDGE15`) succeeds:**
   - **Word length & vocabulary diversity (`TTR`):** On the 42-folio Development set, H1 produces a mean word length of **5.023** chars (target **5.006**), a Type-Token Ratio of **0.357** (target **0.423**), and cross-folio Jaccard overlap of **0.070** (target **0.060**). On the held-out Q13 cross-section biological folios, H1 remains right near the middle of the pack on TTR (**0.357** vs Q13 **0.234**, `ttrD = 122,969 ppm`), dramatically outperforming an i.i.d. symbol baseline (`N0`: TTR **0.968**, essentially all hapaxes) while using **~40xâ€“50x fewer bytes** than token-shuffle (`N1`: 21,268 bytes) or order-2 Markov (`N2`: 9,664 bytes).
   - **Beats memoryless unigrams overall:** Selected H1 achieves aggregate metric distance `275,629 ppm` (Dev), `285,866 ppm` (Val), and `341,498 ppm` (Q13 Held-Out), cleanly beating `N0-IID-SYMBOL-V1` (`353,432` Dev / `368,434` Val / `427,857` Q13) and staying competitive with a reversible homophonic Latin verbose cipher encoding Pliny's *Naturalis Historia* Book XX (`H2-VERBOSE-CIPHER-V1`: `323,075` Dev / `302,100` Val / `268,772` Q13).

2. **Where the simple 3-ring volvelle clearly fails (and why that result is scientifically valuable):**
   - **Repetition distance & adjacent near-duplicate words:** Real Voynichese exhibits strong local token affinity â€” adjacent tokens lie at edit distance 1 about **4.06%** of the time on Dev (`40,589 ppm`) and **3.80%** on Q13 (`37,951 ppm`). `H1-C4-VOLVELLE-NUDGE15` drops to **0.048%** (`483 ppm`) because its fixed prime-offset advances `[1, 2, 3, 0]` cycle multiple slots forward on every step rather than mutating only one affix ring per step!
   - **Conditional character entropy ($H_2$) & character n-grams:** Because H1 jumps between pre-assembled slot chunks with small period and misses Voynichese's rigid internal phonotactic transitions (`qok-`, `-edy`, `-aiin`), its $H_2$ on Q13 stays at **2.574 bits** vs Q13's unusually repetitive **1.707 bits** (`h2d = 866,949 micro-bits`), and its 2-gram/3-gram error is `616,229 ppm`.
   - **Line-position structure:** Real Voynichese varies strongly at line start vs interior (`line_initial_tvd` **0.328** Dev / **0.286** Q13); without explicit line-boundary reset on the primary rings (`LineResetMode::None` won the unweighted aggregate over `H1-C3-GEARED-LINERESET`), H1 flattens to **0.031**.

3. **Important reality check:**
   - Even statistical baselines (`N2-CHAR-MARKOV-V1`, aggregate `91,719` Dev / `215,124` Q13) and token-shuffling (`N1`, `105,718` Dev / `197,285` Q13) still miss parts of Voynichese (`N1` has zero line-position correlation and lowers `adj_edit1` by >50%), and our reversible Latin verbose cipher (`H2`) shifts in the opposite cross-section direction (scoring *better* on Q13 `268,772` than Dev `323,075`).
   - Meanwhile, **`H3-HYBRID-REGIME-V1` (mixed content + mechanical affixing) was registered and deferred** in M8C, and Q13 was already observed during M8B infrastructure validation.
   - **Conclusion:** Statistical resemblance neither proves mechanical fabrication nor excludes meaningful linguistic content. What M8C establishes cleanly is a reproducible, transparent benchmark showing exactly which mechanical properties (*single-ring-per-token stepping*, *line-initial ring resets*, and *regime-switching across Currier A/B*) a serious volvelle hypothesis must test next in **M8D** on a genuinely untouched holdout corpus.

---

## 1. Experimental Question

> **Primary Question:** Can a compact, mechanically realizable state-transition mechanism (`H1-MECH-WHEEL-V1`) reproduce multiple statistical characteristics of Voynicheseâ€”evaluated on a quire- and section-isolated corpus under conservative normalizationâ€”without requiring meaningful underlying natural-language content, relative to memoryless symbol (`N0`), token-shuffle (`N1`), character Markov (`N2`), and reversible classical-Latin encoded-language (`H2`) baselines?

Consistent with Nullwake's foundational rule (**Nullwake evaluates explanations; it does not manufacture certainty**), M8C evaluates statistical behavior strictly inside an **exploratory** comparative framework because M8B's held-out quire (`Q13` Biological) was inspected when building M8B.

---

## 2. Locked Research Protocol

Prior to fitting H1 candidates or executing Stage E, the M8C experimental specification was authored, validated, and transitioned to `predictions_locked` at [`cases/CASE-002-VOYNICH/research_corpus/experiments/exp_m8c_comparative_v1.locked.json`](../../cases/CASE-002-VOYNICH/research_corpus/experiments/exp_m8c_comparative_v1.locked.json):

| Protocol Field | Locked Value |
|---|---|
| `experiment_id` | `exp-m8c-comparative-v1` |
| `experiment_lock_digest` | `f06856f99eb6ae2783ae57d5a900b2d30f56c7c5040b41437980ee0a8c20a449` |
| `digest_strategy` | `canonical_btreemap_json_no_floats_sha256` |
| `lifecycle_state` | `predictions_locked` (`draft -> registered -> predictions_locked`) |
| `evaluation_mode` | `exploratory` |
| `corpus_id` | `VOYNICH-M8B-RESEARCH-80F` (`catalog_digest = e102ecf46601981e46e4e92fe45fe61b795cdc59f828ac6a1ad5f7dedbaf0ed1`) |
| `partition_id` | `part-m8b-80f-quire-section-v1` (`partition_digest = 0c207222639893f8860a883027d839dd44e4bfb5162b1189094ad1ca872555c9`) |
| `hypothesis_registry_digest` | `a92308caf69952fa7e662261fc5e88cb627a713cd3b0c73e67fc0abab19bcc42` |
| `primary_witness` | `W-ZL3B` (`SRC-VOYNICHNU-ZL3B-M8B`, `norm-eva-conservative-v1` digest `10b379638fbf555adba14a1555a5dbbb368a31b6061441a5c47a7776db909d51`) |
| `sensitivity_witnesses` | `W-IT2A` (Independent Primary), `W-VT0E` (Derivative Sensitivity Control of `W-IT2A` â€” never independent corroboration), `W-CD2A` (52-folio Currier subset) |
| `normalization_profiles` | `norm-eva-conservative-v1`, `norm-eva-split-uncertain-space-v1` (`5b64e1714dd679c15934c29d95ca0e9dbbd14ac2b5c99984f5b874bb0e3ed550`), `norm-currier-conservative-v1` |
| `generated_sample_budget` | Primary: `20` folios / `400` lines; Sensitivity sample-size check: `10` folios / `200` lines |
| `random_seeds` | Primary: `0`; Sensitivity: `[0, 1, 2]` (integer `SplitMix64`) |
| `h1_complexity_budget` | `h1_candidate_grid_size=6`, `h1_max_rings=4`, `h1_max_slots_per_ring=12`, `h1_max_total_slots=44`, `h1_max_slot_chars=4` |
| `inclusion_criteria` | All 80 folios across Q1, Q6, Q11, Q13, Q17, Q19 with strict quire/bifolium/section isolation (`Dev=42f`, `Val=18f`, `HeldOut=20f`). |
| `exclusion_criteria` | Tokens with `?`, `[...]`, `{...}`, `@nnn;`, or `,` (under conservative profiles) excluded from confirmed counts and tracked separately. No cross-alphabet EVA/Currier pooling. |

### Pre-Registered Aggregate Weighting & Normalization Rule

All 10 metric dimensions are compared individually without masking behind an aggregate. The pre-registered aggregate score is an equal-weight (`1/10` each, integer ppm scaled) mean of 10 normalized discrepancy dimensions:

1. `1_symbol_freq`: Unigram symbol distribution TVD (`ppm`).
2. `2_conditional_entropy`: Mean of `|Î”Hâ‚|` and `|Î”Hâ‚‚|` divided by `1.0 bit` (`ppm`).
3. `3_token_length`: Mean of token-length histogram TVD and `|Î”mean_len| / 2.0` (`ppm`).
4. `4_token_vocab_ttr_hapax`: Mean of `|Î”TTR|` and `|Î”hapax_rate|` (`ppm`).
5. `5_symbol_position`: Joint `(symbol, position)` distribution TVD across single/initial/medial/final (`ppm`).
6. `6_char_ngrams_2_3`: Mean of character bigram TVD and trigram TVD (`ppm`).
7. `7_adjacent_edit1`: `|Î”adjacent_edit1_rate| / 0.10` (`ppm`).
8. `8_repetition_distance`: Within-folio token repetition-distance bucket TVD (`ppm`).
9. `9_line_position_effects`: Mean of line-initial TVD and line-final TVD (`ppm`).
10. `10_cross_folio_jaccard`: `|Î”cross_folio_jaccard| / 0.30` (`ppm`).

---

## 3. Mechanical Generator Specification (`H1-MECH-WHEEL-V1`)

Implemented in [`crates/nullwake-voynich/src/generators.rs`](../../crates/nullwake-voynich/src/generators.rs) via `H1WheelConfig`, `H1WheelGenerator`, and `LineResetMode`:

```mermaid
flowchart LR
    LineStart{"pos_in_line == 0?"} -->|Yes & LineResetMode| Reset["None | ResetPrefixRing | ShiftCoreOnLineStart"]
    LineStart -->|No| Assemble
    Reset --> Assemble["Concatenate R0[i0] + R1[i1] + R2[i2] (+ R3[i3] if step % mod_period == 0)"]
    Assemble --> Emit["Emit EVA Token"]
    Emit --> Advance["For k in 0..4: raw = i_k + step_k + carry_k + nudge(if k==1)"]
    Advance --> Carry{"coupled_carry?"}
    Carry -->|true| WrapCarry["carry_{k+1} = raw / len_k"]
    Carry -->|false| NoCarry["carry_{k+1} = 0"]
    WrapCarry --> NextIdx["i_k = raw % len_k"]
    NoCarry --> NextIdx
```

### Architecture & Guardrails

- **State Representation:** Up to 4 integer ring indices `indices: [usize; 4]` pointing into 2â€“4 concentric sector lists:
  - `ring_prefix` (0..=12 slots, `<=4` EVA chars; `""` allowed so tokens can start directly on the core stem),
  - `ring_core` (1..=12 slots, `1..=4` EVA chars, non-empty),
  - `ring_suffix` (0..=12 slots, `<=4` EVA chars),
  - optional `ring_mod` (0..=8 slots, `1..=4` EVA chars, injected modulo `mod_period`).
- **Hard Budget Rejection (`validate_budget`):** Enforces `ring_core` 1..=12, `ring_prefix` <= 12, `ring_suffix` <= 12, `ring_mod` <= 8, total slots <= 44, valid lowercase EVA chars only, `operator_nudge_prob_ppm <= 500_000`, non-zero step on at least one ring, and zero word dictionaries or manuscript passages.
- **Line-Length Extraction Constraint:** Development confirmed line lengths are sampled solely from `Development` (`dev_confirmed_tokens_and_line_lengths`); Validation and Held-Out line structures, symbol frequencies, and vocabularies are **never** exposed to any generator.
- **Historical & Mechanical Interpretation (`H1-C4-VOLVELLE-NUDGE15`):**
  - *Physical analog:* 3 concentric parchment or brass volvelle rings on a central pin (10 sectors prefix, 11 sectors core stem, 9 sectors suffix â€” minimum 32.7Â° per sector, larger than sectors in Ramon Llull's *Ars* paper volvelles c. 1305 or Chaucer's *Treatise on the Astrolabe* / planetary equatoria c. 1392).
  - *Required physical components:* 3 stacked disks + sighting index + manual advancement (for coupled/nudge steps). Zero multi-folio memory required.
  - *Unsupported historical assumptions explicitly recorded:*
    1. Pre-1438 volvelles and equatoria are attested for astronomical, calendrical, and combinatorial logic applications, **not** for fabricating multi-hundred-page pseudo-linguistic codices.
    2. Coupled odometer carries (as in Giovanni Dondi's 1364 *Astrarium* gear train) do not happen automatically on un-geared paper volvelles and require either geared cams or attentive scribe execution.

---

## 4. Competing Models & Controls (`generators.rs`)

| Model ID | Family | Implementation Summary | Fitting Data / Inputs Used | Reversible? |
|---|---|---|---|---|
| `H1-C4-VOLVELLE-NUDGE15` | `H1` Mechanical | 3-ring concentric volvelle (`10/11/9` = 30 slots), steps `[1, 2, 3, 0]`, `coupled_carry=true`, `operator_nudge_prob_ppm=150_000`, `LineResetMode::None` | Top Dev confirmed prefix/core/suffix chunks strictly from `Dev (W-ZL3B)` | No (lossy state sequence) |
| `N0-IID-SYMBOL-V1` | `N0` Null | Independent unigram character draws per token character + Dev token-length and line-length marginals | Unigram symbol counts + lengths from `Dev (W-ZL3B)` | No |
| `N1-TOKEN-SHUFFLE-V1` | `N1` Null | IID unigram draws over the empirical `Dev` confirmed token distribution (with replacement) + Dev line lengths | Empirical token frequency table + line lengths from `Dev (W-ZL3B)` | No |
| `N2-CHAR-MARKOV-V1` | `N2` Null | Order-2 character Markov chain (`(c_{t-2}, c_{t-1}) -> c_t` with `^` / `$` boundaries) + Dev line lengths | Order-2 char transition counts strictly from `Dev (W-ZL3B)` | No |
| `H2-VERBOSE-CIPHER-V1` | `H2` Encoded Language | Position-marked homophonic verbose ciphertext mapping Latin unigrams (2â€“4 homophones by letter frequency) & 32 frequent classical bigrams into disjoint non-final (`M`) and word-final (`E`) EVA-shaped cipher tokens | **Pliny the Elder, *Naturalis Historia* Book XX** Latin excerpt (`pliny_nh20_latin_excerpt.txt` *(excluded from `v0.1.0` pending clearance; see `DATA_PROVENANCE.md`)*, `3,500` words, `292` lines; local SHA-256 `8b77da9b09fca7e645ad74ec65fbd674c35dc996d2ca37b63f4310dc7ff61884`, Perseus Digital Library Teubner 1906 XML `113b3df1fa7efe9fbb337fac01aec07cee474ca533386c1b6f3332fd34251c37`) + Dev line lengths | **Yes â€” 100% lossless** (`3,500/3,500` words round-tripped) |
| `H3-HYBRID-REGIME-V1` | `H3` Hybrid | Registered specification for Currier-regime-conditioned semantic stems + mechanical wheel affixes / null padding | **Deferred in M8C** (planned spec only; M8C establishes **no** superiority over H3) | N/A |

---

## 5. Complexity Comparison

| Model ID | Adjustable Params | Canonical JSON Bytes | Prelim. Description Bits (`bytes * 8`) | State Space Size | Est. Ops / Token | Stored Information Summary | Model Digest (SHA-256 prefix) |
|---|---:|---:|---:|---:|---:|---|---|
| **`H1-C4-VOLVELLE-NUDGE15`** | **38** | **407** | **3,256** | 990 | 3 | 30 short (`<=4` char) morpheme slots across 3 rings; 0 word dictionaries | `d88c577f7b551ef2...` |
| `N2-CHAR-MARKOV-V1` | 814 | 9,664 | 77,312 | 197 | 6 | 197 order-2 char contexts + 812 transition weights | `b2a16675d9cd8ab3...` |
| `N0-IID-SYMBOL-V1` | 26 | 8,630 | 69,040 | 1 | 6 | 24 symbol weights + full empirical Dev token/line length vectors | `278d68285170b380...` |
| `N1-TOKEN-SHUFFLE-V1` | 1,499 | 21,268 | 170,144 | 1 | 1 | 1,498 Dev token types & counts + empirical Dev line lengths | `f414cdd87a96fc5e...` |
| `H2-VERBOSE-CIPHER-V1` | 368 | 21,742 | 173,936 | 1 | 2 | 184 encode entries + 368 reversible EVA-shaped ciphertext homophones | `0d69472969b659f1...` |

> **Methodological note:** Canonical JSON byte size times 8 is an explicit, reproducible preliminary encoding reported alongside adjustable parameter counts. It is **not** a formal Kolmogorov complexity or universal MDL bound. Note also why `N0-IID-SYMBOL-V1` has `8,630` bytes despite only `26` structural parameters: it stores the full empirical `Dev` `token_lengths` and `line_lengths` integer arrays in serialized form rather than parametric length histograms.

---

## 6. Stage A: Software Validation Results

Verified deterministically inside [`comparative.rs`](../../crates/nullwake-voynich/src/comparative.rs) and [`m8c_comparative_experiment.rs`](../../crates/nullwake-voynich/tests/m8c_comparative_experiment.rs):

- `all_generators_deterministic`: `true` (identical configs & seeds produce identical catalog and document digests).
- `h1_budget_rejection_verified`: `true` (>44 total slots, >12 slots/ring, or non-EVA characters are explicitly rejected).
- `h2_lossless_reversibility_verified`: `true` (`h2_roundtrip_word_count = 3500` out of `3500` normalized Pliny NH 20 Latin words).
- `synthetic_discrimination_verified`: `true` (matching synthetic generator vs skewed degenerate repetition fixture cleanly separates aggregate metric distances).

---

## 7. Stage B: Development H1 Search Grid (`W-ZL3B@norm-eva-conservative-v1`, 42 Dev Folios / 3,541 Confirmed Tokens)

All 6 pre-registered wheel configurations fit strictly on Development data (output slice: 20 synthetic folios / 400 lines / ~2,450â€“2,550 generated tokens). All attempted candidates are reported below (no cherry-picking):

| Candidate ID | Selected | Rings / Slots | Params | Bits | States | Agg. Dist (ppm) | `\|Î”Hâ‚‚\|` (Î¼bits) | Len TVD | SymPos TVD | Bigram TVD | `\|Î”Edit1\|` | LineInit TVD Diff | Config Digest (prefix) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `H1-C1-PURE-COPRIME` | No | 3 / 24 | 31 | 2,960 | 504 | 300,495 | **95,528** | 374,864 | **168,786** | 393,934 | 40,589 | 304,466 | `0663da63f09da159...` |
| `H1-C2-GEARED-CARRY` | No | 3 / 27 | 34 | 3,048 | 720 | 416,215 | 203,780 | 291,629 | 404,245 | 446,047 | 40,589 | 288,328 | `188f410884ca7397...` |
| `H1-C3-GEARED-LINERESET` | No | 3 / 27 | 34 | 3,184 | 720 | 286,092 | 138,658 | **244,030** | 393,109 | 402,463 | 36,702 | **196,058** | `9245f703688aeae0...` |
| **`H1-C4-VOLVELLE-NUDGE15`** | **Yes** | **3 / 30** | **38** | **3,256** | **990** | **275,629** | 432,933 | 323,376 | 204,928 | 374,989 | 40,106 | 297,023 | `d88c577f7b551ef2...` |
| `H1-C5-VOLVELLE-NUDGE15-LINERESET` | No | 4 / 35 | 43 | 3,680 | 4,950 | 284,318 | 333,814 | 265,037 | 183,514 | **373,288** | 40,589 | 296,503 | `51734a187e809675...` |
| `H1-C6-COMPACT-2RING` | No | 2 / 13 | 20 | 2,648 | 42 | 452,050 | 899,534 | 551,822 | 387,768 | 470,253 | **17,277** | 289,290 | `e6d1c22848f03c0a...` |

**Search diagnostic insight:** Unweighted selection picked `H1-C4-VOLVELLE-NUDGE15` (`275,629 ppm`), closely followed by `H1-C5-VOLVELLE-NUDGE15-LINERESET` (`284,318 ppm`) and `H1-C3-GEARED-LINERESET` (`286,092 ppm`). Notably, `H1-C3` achieved much better $H_2$ agreement (`138,658` vs `432,933` Î¼bits) and line-initial fidelity (`196,058` vs `297,023`), whereas `H1-C1` achieved the closest $H_2$ overall (`95,528` Î¼bits) and best within-token symbol position TVD (`168,786`), showing sharp metric trade-offs already within the 6-point grid.

---

## 8. Comparative Metric Tables: Development (Stage B), Validation (Stage C), & Exploratory Held-Out Q13 (Stage E)

### 8.1 Corpus Target Reference Snapshots (`W-ZL3B@norm-eva-conservative-v1`)

| Partition | Confirmed Tokens | $H_1$ (bits) | $H_2$ (bits) | Mean Tok Len | TTR | Adj. Edit-1 Rate | Line-Init TVD | Line-Final TVD | Cross-Folio Jaccard |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **Dev (42 folios)** | 3,541 | 3.848 | 2.141 | 5.006 | 0.423 | 4.059% | 0.328 | 0.248 | 0.060 |
| **Val (18 folios)** | â€” | 3.733 | 2.160 | 5.346 | 0.517 | 3.668% | 0.335 | â€” | 0.069 |
| **Held-Out Q13 Biological (20 folios)** | â€” | 3.799 | **1.707** | 5.186 | **0.234** | 3.795% | 0.286 | â€” | **0.183** |

*(Notice how biologically focused Q13 differs strongly from Dev/Val in lower $H_2 = 1.707$ bits, lower TTR $= 0.234$, and nearly 3x higher cross-folio Jaccard $= 0.183$ â€” making it a genuine cross-section stress test.)*

### 8.2 Model Snapshot Values (Fixed Frozen Models Across 20 Folios / 400 Lines, Seed `0`)

| Model ID | Generated Tokens | $H_1$ (bits) | $H_2$ (bits) | Mean Tok Len | TTR | Adj. Edit-1 Rate | Line-Init TVD | Cross-Folio Jaccard |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `H1-C4-VOLVELLE-NUDGE15` | 2,472 | 3.672 | 2.574 | 5.023 | 0.357 | 0.048% | 0.031 | 0.070 |
| `N0-IID-SYMBOL-V1` | 2,546 | 3.838 | 3.816 | 5.024 | 0.968 | 0.093% | 0.087 | 0.003 |
| `N1-TOKEN-SHUFFLE-V1` | 2,475 | 3.852 | 2.125 | 4.991 | 0.359 | 1.783% | 0.072 | 0.117 |
| `N2-CHAR-MARKOV-V1` | 2,446 | 3.851 | 2.126 | 5.007 | 0.464 | 2.346% | 0.090 | 0.106 |
| `H2-VERBOSE-CIPHER-V1` | 2,501 | 3.579 | 2.278 | 4.642 | 0.122 | 2.380% | 0.034 | 0.257 |

### 8.3 Full Per-Metric Discrepancies Across Stages B, C, and E (All Values in `ppm` or `Î¼bits`)

#### Stage B â€” Development (`Dev W-ZL3B`)

| Model | Agg | Sym TVD | `\|Î”Hâ‚‚\|` | Len TVD | TTR Diff | Hapax Diff | SymPos TVD | 2g TVD | 3g TVD | `\|Î”Ed1\|` | RepDist | LineInit | LineFin | JacDiff |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `N2-CHAR-MARKOV-V1` | **91,719** | 8,218 | 15,588 | 99,480 | 41,105 | 44,231 | 49,362 | 29,937 | 70,640 | 17,129 | 171,013 | 238,454 | 186,198 | 45,847 |
| `N1-TOKEN-SHUFFLE-V1` | **105,718** | 13,937 | 16,111 | 18,976 | 64,135 | 117,406 | 40,477 | 36,153 | 75,682 | 22,758 | 190,961 | 256,130 | 189,329 | 57,571 |
| `H1-C4-VOLVELLE-NUDGE15` | **275,629** | 121,912 | 432,933 | 323,376 | 66,531 | 240,564 | 204,928 | 374,989 | 648,003 | 40,106 | 589,744 | 297,023 | 242,701 | 9,998 |
| `H2-VERBOSE-CIPHER-V1` | **323,075** | 299,311 | 136,534 | 169,785 | 301,776 | 289,662 | 348,660 | 504,823 | 688,618 | 16,791 | 247,104 | 294,760 | 185,087 | 196,946 |
| `N0-IID-SYMBOL-V1` | **353,432** | 13,172 | 1,674,741 | 24,633 | 544,466 | 647,268 | 495,687 | 654,638 | 868,203 | 39,657 | 367,521 | 241,523 | 141,790 | 57,098 |

#### Stage C â€” Validation (`Val W-ZL3B`)

| Model | Agg | Sym TVD | `\|Î”Hâ‚‚\|` | Len TVD | TTR Diff | Hapax Diff | SymPos TVD | 2g TVD | 3g TVD | `\|Î”Ed1\|` | RepDist | LineInit | LineFin | JacDiff | Best / Worst Normalized Metrics |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `N2-CHAR-MARKOV-V1` | **155,301** | 166,681 | 34,713 | 183,880 | 52,394 | 44,070 | 214,942 | 270,718 | 377,329 | 13,224 | 101,716 | 244,973 | 134,818 | 36,666 | Best: vocab(48,232), H(76,376) / Worst: ngram(324,023) |
| `N1-TOKEN-SHUFFLE-V1` | **176,823** | 158,269 | 35,236 | 110,388 | 157,634 | 205,707 | 214,970 | 261,245 | 375,258 | 18,853 | 124,163 | 262,649 | 137,949 | 48,390 | Best: H(76,834), rep(124,163) / Worst: ngram(318,251) |
| `H1-C4-VOLVELLE-NUDGE15` | **285,866** | 192,060 | 413,808 | 318,940 | 160,030 | 328,865 | 238,620 | 408,918 | 709,785 | 36,201 | 534,483 | 303,542 | 191,321 | 817 | Best: jac(2,723), sym(192,060) / Worst: ngram(559,351), rep(534,483) |
| `H2-VERBOSE-CIPHER-V1` | **302,100** | 192,003 | 117,409 | 272,174 | 395,275 | 377,963 | 291,935 | 451,601 | 652,085 | 12,886 | 178,410 | 301,279 | 133,707 | 187,765 | Best: ed1(128,860), H(135,868) / Worst: jac(625,883), ngram(551,843) |
| `N0-IID-SYMBOL-V1` | **368,434** | 160,015 | 1,655,616 | 99,359 | 450,967 | 558,967 | 508,298 | 669,900 | 867,393 | 35,752 | 312,261 | 248,042 | 90,410 | 66,279 | Best: len(130,179) / Worst: ngram(768,646), H(552,307) |

#### Stage E â€” Exploratory Cross-Section Stress Test (`Held-Out Q13 Biological W-ZL3B`)

> **Interpretation classification:** Exploratory cross-section stress test ONLY (M8B Q13 statistics were previously observed). Models were frozen in Stage D prior to Stage E execution and never tuned on Q13.

| Model | Agg | Sym TVD | `\|Î”Hâ‚‚\|` | Len TVD | TTR Diff | Hapax Diff | SymPos TVD | 2g TVD | 3g TVD | `\|Î”Ed1\|` | RepDist | LineInit | LineFin | JacDiff | Best / Worst Normalized Metrics |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `N1-TOKEN-SHUFFLE-V1` | **197,285** | 160,043 | 417,905 | 125,893 | 125,365 | 30,570 | 284,268 | 312,927 | 458,336 | 20,120 | 163,929 | 214,303 | 54,857 | 65,561 | Best: vocab(77,967), len(111,696) / Worst: ngram(385,631), symPos(284,268) |
| `N2-CHAR-MARKOV-V1` | **215,124** | 164,451 | 418,428 | 207,769 | 230,605 | 192,207 | 304,189 | 326,581 | 479,709 | 14,491 | 157,645 | 196,627 | 51,726 | 77,285 | Best: linePos(124,176), ed1(144,910) / Worst: ngram(403,145), symPos(304,189) |
| `H2-VERBOSE-CIPHER-V1` | **268,772** | 258,696 | 570,550 | 267,046 | 112,276 | 141,686 | 316,155 | 465,458 | 671,820 | 14,153 | 212,773 | 252,933 | 50,615 | 73,814 | Best: vocab(126,981), ed1(141,530) / Worst: ngram(568,639), H(395,602) |
| **`H1-C4-VOLVELLE-NUDGE15`** | **341,498** | 215,315 | 866,949 | 319,257 | 122,969 | 92,588 | 275,883 | 468,938 | 763,521 | 37,468 | 568,846 | 255,196 | 108,229 | 113,134 | Best: vocab(107,778), linePos(181,712), len(200,378) / Worst: ngram(616,229), rep(568,846), H(497,054) |
| `N0-IID-SYMBOL-V1` | **427,857** | 158,025 | 2,108,757 | 117,205 | 733,966 | 795,244 | 499,798 | 730,707 | 902,913 | 37,019 | 346,624 | 199,696 | 7,318 | 180,230 | Best: len(99,102), linePos(103,507) / Worst: ngram(816,810), vocab(764,605) |

---

## 9. Stage F: Sensitivity Analysis (Held-Out Q13)

All five models preserve exact relative ordering across independent witness `W-IT2A`, Takahashi derivative `W-VT0E` (explicitly marked `Derivative Sensitivity Control ONLY`), alternate normalization `norm-eva-split-uncertain-space-v1`, PRNG seeds `1` and `2`, and reduced `200`-line / `10`-folio sample size:

| Sensitivity Axis | Variant | `H1-C4-VOLVELLE` Agg | `N0-IID` Agg | `N1-SHUFFLE` Agg | `N2-MARKOV` Agg | `H2-PLINY` Agg |
|---|---|---:|---:|---:|---:|---:|
| Baseline (`W-ZL3B`, `norm-eva-conservative-v1`, `seed=0`, `400L`) | Primary | 341,498 | 427,857 | 197,285 | 215,124 | 268,772 |
| `transcription_witness` | `W-IT2A` (**Independent Primary Witness**) | 331,686 | 420,356 | 186,524 | 204,487 | 252,838 |
| `transcription_witness` | `W-VT0E` (**Derivative Sensitivity Control ONLY**) | 331,567 | 420,246 | 186,386 | 204,344 | 252,829 |
| `normalization_profile` | `norm-eva-split-uncertain-space-v1` (`,` split) | 341,779 | 428,259 | 196,540 | 215,542 | 253,518 |
| `random_seed` | `seed=1` | 338,246 | 433,960 | 205,559 | 212,673 | 268,681 |
| `random_seed` | `seed=2` | 338,889 | 454,177 | 198,303 | 214,225 | 272,566 |
| `sample_size` | `200_lines_10_folios` | 353,033 | 422,960 | 207,649 | 218,525 | 249,831 |

Notice how `W-IT2A` and derivative `W-VT0E` differ by only ~110â€“140 ppm across models (~0.01%), confirming visually and quantitatively why treating a file derived from Takahashi (`W-VT0E`) as an independent witness would falsely double-count identical evidence.

---

## 10. Reproducibility & Verification Evidence

### 10.1 CLI Execution & Independent Bundle Re-Execution

Executed via `nullwake voynich run-comparative` and independently re-executed (recomputing all stages, hashes, and outputs from disk rather than trusting stored hashes) via `nullwake voynich verify-comparative`:

- `report_digest`: `be339d210230690ddc3ba958b30066dd8cb0102d20f9584783c327df27892fe7`
- `manifest_deterministic_digest`: `65158116e98b3afa32093e599a47ab23fc3aa031c3ad8c4e9f63f43655f160a2`
- `verified`: `true` (exact byte-for-byte deterministic digest match on independent re-execution)

### 10.2 Full Workspace Test Suite (Run Twice)

- **Run 1 (`cargo test --workspace`):** Exit `0` â€” **597 passed, 0 failed, 0 ignored** (including 3 tests in `m8c_comparative_experiment.rs` covering Stage A/budget/determinism/leakage/H2 reversibility and tamper-detection failure tests, plus CLI E2E test `voynich_cli_m8c.rs`).
- **Run 2 (`cargo test --workspace`):** Exit `0` â€” **597 passed, 0 failed, 0 ignored**.

### 10.3 Protected Artifact & Dependency Isolation Verification

Private archival CASE-001 preservation invariants were verified unchanged in the authoritative development repository; internal artifact paths and digests are omitted from this public distribution.

Crate dependency checks (`cargo tree -p nullwake-research --depth 1` and `cargo tree -p nullwake-voynich --depth 1`) confirmed zero dependency on `nullwake-sim`.

---

## 11. Scientific Limitations & 5-Rung Interpretation Ladder

1. **Level 1 (Superficial EVA resemblance):** All Dev-derived token models produce EVA-shaped strings; superficial similarity proves nothing about origin.
2. **Level 2 (Quantitative statistics):** Reported cleanly across all 10 normalized metrics without hiding single-metric failures (such as H1's collapse on `adj_edit1`, `rep_dist_tvd`, and $H_2$ on Q13).
3. **Level 3 (Cross-section generalization):** Tested frozen on `Q13` Biological solely as an exploratory cross-section stress test because Q13 had already been observed in M8B.
4. **Level 4 (Historical feasibility):** Concentric parchment/brass volvelles existed before 1438 (Llullian *Ars*, Campanus/Chaucer equatoria), whereas automated multi-ring geared carries rely on clockwork-clockmaker analogies (Dondi's *Astrarium*) and have no 15th-century textual attestation for manuscript-scale text fabrication.
5. **Level 5 (Original manuscript production):** **Cannot** be established by statistical resemblance alone. Statistical fit neither confirms a hoax nor disproves meaningful content.
6. **Deferred `H3-HYBRID-REGIME-V1`:** M8C explicitly makes **no** claim regarding superiority over hybrid semantic-plus-mechanical systems.
7. **Preliminary complexity metric:** Canonical JSON bytes * 8 is reported for transparent comparison only and is not a formal MDL code.

---

## 12. Recommended Next Experiment (`M8D` Candidate)

If M8D is authorized after review of M8C:

1. **Acquire an Untouched Held-Out Corpus Partition:** Ingest an unseen Voynich quire/section bundle (`Q2â€“Q5` or `Q20` starred recipes / pharmaceutical `Q14â€“Q16`) locked **prior** to inspecting its summary statistics so genuine confirmatory generalization can be measured.
2. **Test Two Specific H1 Architectural Lessons Learned in M8C:**
   - **Single-ring incremental stepping / "dial-nudge" rule** (to test whether mutating one affix wheel per token rather than simultaneously advancing 3 rings reproduces Voynichese's ~3.8â€“4.1% `adjacent_edit_1` and tight repetition distances).
   - **Weighted vs unweighted line-reset variants** (`H1-C3`-style prefix resets at `pos_in_line == 0` paired with a core stem transition wheel).
3. **Implement `H3-HYBRID-REGIME-V1`:** Implement and evaluate at least one concrete hybrid model (e.g., encoded/abbreviated botanical-medical prose stems combined with deterministic mechanical affix wheels) alongside `H1`, `H2` (extending Naibbe-style non-verbose / multi-table cipher controls), `N1`, and `N2`.
