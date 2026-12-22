# M9B: Faithful Naibbe Cipher & Deterministic-Wheel `H3` Hybrid Evaluation (`CASE-002-VOYNICH`)

**Milestone Status:** Complete — awaiting review (uncommitted, unpushed)  
**Predecessor Commit:** `2f44f31c83945f07e2f1938010dc6217053f82b5` (`feat(nullwake): add M8E package reconstruction CLI and Pliny helper (v0.1.1)`)  
**Case ID:** `CASE-002-VOYNICH`  
**Experiment ID:** `exp-m9b-naibbe-hybrid-v1`  
**Evaluation Mode:** `exploratory` (M8B `Dev=42f`, `Val=18f`, previously observed `Q13=20f`)  
**Outcome Classification:** `Inconclusive`

> **Epistemic Principle:** *Nullwake evaluates explanations. It does not manufacture certainty.* Neither statistical resemblance nor lossless cipher encoding proves historical authorship, hoax construction, or manuscript decipherment.

---

## Executive Summary (Shareable with Andy Funke & the Vibe Coding Anti-Club)

Following the Skool thread critiques of Greshko's (2025) Naibbe cipher (*tables fitted to Voynich B* and *reliance on dice + shuffled playing cards*), **M9B** ran a locked, 100%-reproducible comparison of **12 models**: faithful Greshko (2025) Naibbe (`78`-card, `52`-card, `3%` space-drop), an architecture-matched **Dev-fitted Naibbe** (zero Voynich-B table exposure), **two zero-PRNG wheel-scheduled Naibbe hybrids (`H3-A`, `H3-B`)**, a tiny **`197 B` lossless keyed volvelle cipher (`H3-C`)**, plus our unchanged references (`M8D1-C1`, `H2-VERBOSE`, `N0`, `N1`, `N2`):

1. **Measured Tuning Penalty — Voynich-B Tables vs. Strictly Dev-Fitted Tables (`C1`):**
   - Published Greshko **52-card** (`185,175 ppm`) and **78-card** (`193,088 ppm`) Naibbe both **outperform `N1` (`197,285`) and `N2` (`215,124`) on exploratory `Q13`**, hitting **$H_2 = 1.982–1.990$ bits** (closest of all 12 models to `Q13`'s `1.707`), bigram TVD `219k–220k`, trigram TVD `320k–321k`, and symbol TVD `94k–95k`.
   - Swapping those Voynich-B-tuned 414-cell tables for strictly Dev-fitted tables (`H2-NAIBBE-DEV-FIT`) while keeping the *exact same* 78-card cipher algorithm yields measured deltas of **`-42,208 ppm` on Dev** (`159,969` vs `202,177`), **`+3,818 ppm` on Val** (`189,461` vs `185,643`), and **`+43,984 ppm` on `Q13`** (`237,072` vs `193,088`), with `Q13` `ΔH₂ = +432,797 μbits` (`2.422` vs `1.990`), bigram TVD `+127,863`, and trigram TVD `+226,981`.
   - **Qualified interpretation:** Because the 10 metrics interact nonlinearly across token distributions, entropy, and n-grams, **we do not partition these deltas into additive causal percentages** (e.g., we explicitly avoid claiming "half architecture / half prior"). What the measurement establishes is a substantial **`Q13` tuning penalty (`+43,984 ppm`)** when published Voynich-B-tuned tables are replaced by Dev-fitted tables, while the Dev-fitted 6-table architecture still yields lower `Q13` discrepancy than `H2-VERBOSE-CIPHER-V1` (`268,772`) and `M8D1-C1-A125-BPER4` (`290,570`).

2. **Stochastic Replacement Within Tested Configurations & Metrics (`C2`, `C3`):**
   - Replacing dice respacing + shuffled playing cards with the **tested deterministic wheel configuration** (`19`-notch respacing wheel + `13`-tooth `5:2:2:2:1:1` table wheel + `M8D1-C1` rhythm) on **Pliny *Naturalis Historia* Book 20**:
     - **`H3-A-NAIBBE-WHEEL-SCHEDULE`** (published tables, zero PRNG calls during encoding): scores **`200,585` on Dev** (`-1,592` vs `202,177`), **`192,678` on Val** (`+7,035` vs `185,643`), and **`193,853` on `Q13`** (`+765` vs `193,088`), raises `line_initial_tvd` (`57,456` → `94,573 ppm`), lowers `adj_edit1` (`10,471` → `3,808 ppm`), and remains **100% lossless (`20,204` chars, `0` fallbacks, `0` ambiguous tokens)**.
     - **`H3-B-DEV-NAIBBE-WHEEL`** (Dev-only tables, zero PRNG calls during encoding): scores **`173,757` on Dev** (`+13,788`), **`201,405` on Val** (`+11,944`), and **`229,197` on `Q13`** (`-7,875` vs `237,072`), also **100% lossless (`20,204` chars, `0` fallbacks)**.
   - **Qualified interpretation:** Strictly within the tested configurations (Pliny NH 20, `400L`/`20f`, seed `0`) and these 10 M8C summary statistics, replacing dice/cards with a fixed wheel achieves comparable aggregate scores (`+765` / `-7,875 ppm` on `Q13`). **This does not establish cryptographic equivalence, autocorrelation equivalence, or general dispensability of randomness across other plaintexts, metrics, or attack models.** (Note also the lower `adj_edit1` on `H3-A` and slightly higher `Val Agg` on both `H3-A` and `H3-B`.)

3. **A `197`-byte lossless keyed volvelle cipher (`H3-C`) bridges `H1` and `H2` (`C4`, `C5`):**
   - `H3-C-COMPACT-VOLVELLE-CIPHER` (`23` Dev core stems + `8` prefixes + disjoint `5` mid / `5` end suffixes + `M8D1-C1` stepping) uses just **`197` generator bytes** (`27 B` more than `M8D1-C1`, `10.6×` smaller than Naibbe, `17.5×` smaller than `H2-VERBOSE`), requires **zero PRNG**, has **zero Voynich-B prior exposure**, and recovers **`3,500/3,500` normalized Pliny Latin words losslessly**.
   - It beats `M8D1-C1` on **Val (`239,106` vs `244,061`)** and **`Q13` (`272,815` vs `290,570`, `Δ = -17,755 ppm`)**, beats `H2-VERBOSE` sharply on **Dev (`-78,854`)** and **Val (`-62,994`)**, halves `rep_dist_tvd` vs `M8D1-C1` (`276k` vs `532k`), and preserves strong `line_initial_tvd` (`234,337 ppm` vs Naibbe's flat `57,456`). Its clear failure mode is low `adj_edit1` (`2,856 ppm`) and high `token_length_tvd` (`404,073`) from fixed 1-token-per-letter affixation.

---

## 1. Locked Research Protocol & Attribution

| Field | Value |
|---|---|
| `experiment_id` | `exp-m9b-naibbe-hybrid-v1` |
| `experiment_lock_digest` | `e932621f8e6dff346b9b816e57508d46d70854a8ea995cf76910a5ac1b364886` |
| `hypothesis_registry_id` | `CASE-002-HYP-M9B-V4` (`16cc18d06843e35f4078b1fdf68f42248c2c9500e4d23529d6b6e26f325f6c1d`) |
| `corpus_catalog_digest` | `e102ecf46601981e46e4e92fe45fe61b795cdc59f828ac6a1ad5f7dedbaf0ed1` |
| `partition_digest` | `0c207222639893f8860a883027d839dd44e4bfb5162b1189094ad1ca872555c9` |
| `dev_naibbe_table_digest` | `5cb5805a11bcb509ca8cdd3415ae91afea72b6502eea44a9603d7e0883e0c31d` |
| `report_digest` | `fd1a2baee5950aabbd41d3ac2175c1f6525160b3d341baf5304cf9d79a6ad69b` |
| `manifest_deterministic_digest` | `197e997a2e623be15d9ca0a8b574e0a5ea65f33315f26f7be3916ea5e42a07c6` |

- **Locked Artifacts:**
  - [`cases/CASE-002-VOYNICH/hypotheses/hypothesis_registry_m9b_v4.json`](../../cases/CASE-002-VOYNICH/hypotheses/hypothesis_registry_m9b_v4.json)
  - [`cases/CASE-002-VOYNICH/research_corpus/experiments/exp_m9b_naibbe_hybrid_v1.locked.json`](../../cases/CASE-002-VOYNICH/research_corpus/experiments/exp_m9b_naibbe_hybrid_v1.locked.json)
- **External Naibbe Tables Provenance & License (Modified MIT):**
  - Pinned verbatim from `greshko/naibbe-cipher` commit `5145f526b52741a6dca14201147f687e62c7162e` (`references/naibbe_tables.csv`, `8,913 B`, `414` entries, SHA-256 `4e7cfd54b7ec66515d39a51e11ec97e8e19b643b0b189124eebc3982e707dcec`).
  - Stored locally at [`naibbe_tables_greshko_2025.csv`](../../cases/CASE-002-VOYNICH/research_corpus/controls/naibbe_tables_greshko_2025.csv) with metadata in [`naibbe_tables_greshko_2025_meta.json`](../../cases/CASE-002-VOYNICH/research_corpus/controls/naibbe_tables_greshko_2025_meta.json).
  - Required citation: *Greshko, Michael A. (2025). The Naibbe cipher: a substitution cipher that encrypts Latin and Italian as Voynich Manuscript-like ciphertext. Cryptologia. https://doi.org/10.1080/01611194.2025.2566408*.
  - **Prior-exposure flag:** `external_voynich_b_prior_exposure = true` on all models using Greshko's published CSV because those glyph mappings were hand-designed against Voynich B statistics.

---

## 2. Complexity & Lossless Round-Trip Accounting

| Model ID | Params | Gen. B | Ext. Pliny B | Total B | Ext. RNG? | Voynich-B Prior? | Lossless? | Round-Trip Verified |
|---|---:|---:|---:|---:|---|---|---|---|
| `H2-NAIBBE-V2-78` | 422 | 2,087 | 23,704 | 25,791 | Yes | **Yes** | Yes | `20,204` chars (`retries=633, fallbacks=0, ambig=0`) |
| `H2-NAIBBE-V2-52` | 422 | 2,087 | 23,704 | 25,791 | Yes | **Yes** | Yes | `20,204` chars (`retries=710, fallbacks=0, ambig=0`) |
| `H2-NAIBBE-V2-78-DROP3` | 422 | 2,087 | 23,704 | 25,791 | Yes | **Yes** | Yes | `20,204` chars pre-drop (`retries=633, fallbacks=0, ambig=0`) |
| `H2-NAIBBE-DEV-FIT` | 422 | 1,996 | 23,704 | 25,700 | Yes | No | Yes | `20,204` chars (`retries=2,344, fallbacks=0, ambig=0`) |
| `H3-A-NAIBBE-WHEEL-SCHEDULE` | 450 | 2,095 | 23,704 | 25,799 | **No** | **Yes** | Yes | `20,204` chars (`retries=867, fallbacks=0, ambig=0`) |
| `H3-B-DEV-NAIBBE-WHEEL` | 450 | 2,004 | 23,704 | 25,708 | **No** | No | Yes | `20,204` chars (`retries=2,868, fallbacks=0, ambig=0`) |
| **`H3-C-COMPACT-VOLVELLE-CIPHER`** | **45** | **197** | 23,704 | 23,901 | **No** | No | Yes | **`3,500` normalized Latin words** |
| `M8D1-C1-A125-BPER4` *(H1 Ref)* | 43 | 170 | 0 | 170 | **No** | No | N/A | Non-cipher mechanical generator |
| `H2-VERBOSE-CIPHER-V1` *(M8C Ref)* | 368 | 3,456 | 23,704 | 27,160 | Yes | No | Yes | `3,500` normalized Latin words |
| `N0-IID-SYMBOL-V1` | 26 | 285 | 0 | 285 | Yes | No | N/A | Statistical control |
| `N1-TOKEN-SHUFFLE-V1` | 1,500 | 16,312 | 0 | 16,312 | Yes | No | N/A | Statistical control |
| `N2-CHAR-MARKOV-V1` | 198 | 6,142 | 0 | 6,142 | Yes | No | N/A | Statistical control |

*(Note: `generator_description_bytes` measures compact binary description including the shared Dev line-length histogram; it is NOT claimed as a formal MDL bound.)*

### Zero-PRNG Operation vs. Zero External Information

**Zero-PRNG execution is NOT zero external information.** Even when runtime encoding uses zero pseudo-random draws, models still depend on stored external inputs:

| Model Class | Runtime PRNG in Encoding? | External Plaintext Required? | Source of Glyph / Ring Tables | Framing / Alignment Seed? |
|---|---|---|---|---|
| `H3-A-NAIBBE-WHEEL-SCHEDULE` | **No** | **Yes** (`23,704 B` Pliny NH 20) | Greshko (2025) Voynich-B-exposed CSV (`2,095 B`) | Line-length framing (`SplitMix64(seed+99)`) |
| `H3-B-DEV-NAIBBE-WHEEL` | **No** | **Yes** (`23,704 B` Pliny NH 20) | M8B `Dev` 42-folio corpus (`2,004 B`) | Line-length framing (`SplitMix64(seed+99)`) |
| `H3-C-COMPACT-VOLVELLE-CIPHER` | **No** | **Yes** (`23,704 B` Pliny NH 20) | M8B `Dev` 42-folio corpus (`197 B`) | Initial wheel index + line-length framing |
| `M8D1-C1-A125-BPER4` (`H1` Ref) | **No** | **No** (`0 B`) | M8B `Dev` 42-folio corpus (`170 B`) | Initial wheel index + line-length framing |

### Upstream Reference Fidelity Verification (`greshko/naibbe-cipher`)

Round-trip losslessness alone does not establish implementation fidelity. We verified `naibbe_hybrid.rs` directly against published reference artifacts at commit `5145f526b52741a6dca14201147f687e62c7162e` (exercised by default CI test suite `crates/nullwake-voynich/tests/m9_public_verification.rs`, zero Pliny file required):

1. **Table & Collision-Catalog Structure:** Exact SHA-256 (`4e7cfd54b7ec66515d39a51e11ec97e8e19b643b0b189124eebc3982e707dcec`), `414` entries (`6 tables × 3 states × 23 letters`), `137` distinct unigram glyphs (reproducing upstream's exact collision `unigram_beta2_e == unigram_beta3_e == "dar"`), and `19,044` (`138 × 138`) prefix×suffix cross-products.
2. **Published Vector #1 (`encrypted/examples/endofpaper.txt`):** Exact decryption of all 9 tokens (`"qokchy tched qokeody alar qokaiin shedy qolcheody shg ain"`) to `"gratiastibiago"` (`0` ambiguities), plus exact inverse table-lookup encoding parity for every token given its `(table, state)` coordinates.
3. **Published Vector #2 (`encrypted/examples/gallic_naibbe.txt`):** Exact token-by-token parity (`0` mismatches) against Greshko's published `decrypted/examples/gallic_decrypted.txt` (skipping paragraph marker `"p"`), including exact independent detection of all **3 ambiguous tokens** (`odo` → `(df|ti)`, `odaiin` → `(dr|ta)`, `dady` → `(mz|vi)`) alongside exact unambiguous decoding of all remaining tokens.
4. **Known PRNG Difference:** Greshko's reference Python scripts (`naibbe_v2.py`) use Python's `random` (MT19937), whereas Nullwake uses deterministic integer `SplitMix64` for cross-platform reproducibility. Consequently, exact ciphertext bytes match for identical `(table, state)` decisions and catalog rules, while randomized deck/respacing draws follow `SplitMix64` sequences rather than Python's MT19937 stream.

---

## 3. Full Dev / Val / Q13 Comparative Results (`W-ZL3B`, `norm-eva-conservative-v1`, `400L`/`20f`, Seed `0`)

Target snapshots:
- **`Dev (42f)`:** $H_2 = 2,141,360$ μbits, `edit1 = 40,589 ppm`, `line_init = 328,268 ppm`, `TTR@1991 = 482,170 ppm`
- **`Val (18f)`:** $H_2 = 2,160,485$ μbits, `edit1 = 36,684 ppm`, `line_init = 334,787 ppm`, `TTR@1991 = 516,826 ppm`
- **`Q13 (20f)`:** $H_2 = 1,707,344$ μbits, `edit1 = 37,951 ppm`, `line_init = 286,441 ppm`, `TTR@1991 = 328,478 ppm`, `jacc = 182,932 ppm`

| Model ID | Prior? | RNG? | Dev Agg | Val Agg | **Q13 Agg** | $H_2$ (`μbits`) | `adj_edit1` | `line_init` | Sym TVD | Bigram TVD | Trigram TVD | RepDist TVD | Len TVD | Jaccard | `TTR@1991` |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `H2-NAIBBE-V2-52` | Yes | Yes | 190,651 | 178,283 | **185,175** | **1,982,329** | 12,851 | 55,669 | **94,111** | 220,216 | 321,388 | **151,121** | **31,835** | 113,915 | 493,219 |
| `H2-NAIBBE-V2-78` | Yes | Yes | 202,177 | 185,643 | **193,088** | 1,989,516 | 10,471 | 57,456 | 95,484 | 219,073 | 319,973 | 173,324 | 34,206 | 120,810 | 493,219 |
| `H3-A-NAIBBE-WHEEL-SCHEDULE` | Yes | **No** | 200,585 | 192,678 | **193,853** | 1,987,775 | 3,808 | 94,573 | 95,857 | **214,224** | **313,310** | 178,176 | 50,545 | 118,370 | 484,179 |
| `N1-TOKEN-SHUFFLE-V1` | No | Yes | 105,718 | 176,823 | **197,285** | 2,125,249 | 17,831 | 72,138 | 160,043 | 312,927 | 458,336 | 163,929 | 125,893 | 117,371 | 394,776 |
| `H2-NAIBBE-V2-78-DROP3` | Yes | Yes | 207,045 | 184,288 | 202,843 | 2,005,231 | 10,747 | 62,880 | 95,425 | 219,699 | 321,791 | 184,431 | 42,318 | 116,314 | 507,283 |
| `N2-CHAR-MARKOV-V1` | No | Yes | **91,719** | **155,301** | 215,124 | 2,125,772 | 23,460 | 89,814 | 164,451 | 326,581 | 479,709 | 157,645 | 207,769 | 105,647 | 491,210 |
| `H3-B-DEV-NAIBBE-WHEEL` | No | **No** | 173,757 | 201,405 | 229,197 | 2,405,810 | 7,139 | 60,639 | 176,060 | 348,641 | 551,969 | 179,569 | 95,083 | 123,441 | 458,564 |
| `H2-NAIBBE-DEV-FIT` | No | Yes | 159,969 | 189,461 | 237,072 | 2,422,313 | 10,947 | 38,491 | 164,777 | 346,936 | 546,954 | 199,037 | 98,640 | 118,527 | 487,192 |
| `H2-VERBOSE-CIPHER-V1` | No | Yes | 323,075 | 302,100 | 268,772 | 2,277,894 | 23,798 | 33,508 | 258,696 | 465,458 | 671,820 | 212,773 | 267,046 | 256,746 | 149,171 |
| **`H3-C-COMPACT-VOLVELLE-CIPHER`** | No | **No** | 244,221 | 239,106 | 272,815 | 2,503,282 | 2,856 | **234,337** | 150,758 | 426,527 | 736,697 | 276,448 | 404,073 | 87,052 | 402,813 |
| `M8D1-C1-A125-BPER4` | No | **No** | 238,009 | 244,061 | 290,570 | 2,455,715 | **27,211** | **249,446** | 203,422 | 481,186 | 772,890 | 531,809 | 339,951 | 66,451 | 414,867 |
| `N0-IID-SYMBOL-V1` | No | Yes | 353,432 | 368,434 | 427,857 | 3,816,101 | 932 | 86,745 | 158,025 | 730,707 | 902,913 | 346,624 | 117,205 | 2,702 | 969,864 |

*(Note: `adj_edit1`, `line_init`, `H2`, and `TTR@1991` depend only on the generated slice for fixed seed `0`, so they are identical across Dev/Val/Q13 target columns.)*

---

## 4. Pairwise Mechanism Contrasts (`Model A - Model B`, negative = `A` closer)

| Contrast ID | Comparison | Dev `ΔAgg` | Val `ΔAgg` | **Q13 `ΔAgg`** | Q13 `Δedit1` | Q13 `ΔlineInit` | Q13 `ΔH₂` (`μbits`) |
|---|---|---:|---:|---:|---:|---:|---:|
| **`C1-PRIOR-VS-ARCH`** | `H2-NAIBBE-DEV-FIT` − `H2-NAIBBE-V2-78` | `-42,208` | `+3,818` | **`+43,984`** | `+476` | `-18,965` | **`+432,797`** |
| **`C2-WHEEL-VS-STOCH-PUB`** | `H3-A-NAIBBE-WHEEL-SCHEDULE` − `H2-NAIBBE-V2-78` | `-1,592` | `+7,035` | **`+765`** | `-6,663` | **`+37,117`** | `-1,741` |
| **`C3-WHEEL-VS-STOCH-DEV`** | `H3-B-DEV-NAIBBE-WHEEL` − `H2-NAIBBE-DEV-FIT` | `+13,788` | `+11,944` | **`-7,875`** | `-3,808` | **`+22,148`** | `-16,503` |
| **`C4-H3C-VS-M8D1-C1`** | `H3-C-COMPACT-VOLVELLE-CIPHER` − `M8D1-C1-A125-BPER4` | `+6,212` | `-4,955` | **`-17,755`** | `-24,355` | `-15,109` | `+47,567` |
| **`C5-H3C-VS-H2-VERBOSE`** | `H3-C-COMPACT-VOLVELLE-CIPHER` − `H2-VERBOSE-CIPHER-V1` | `-78,854` | `-62,994` | `+4,043` | `-20,942` | **`+200,829`** | `+225,388` |

---

## 5. `Q13` Sensitivity Matrix (`W-IT2A`, `W-VT0E`, Split-Space Norm, Seeds `0..2`)

| Axis | Variant | `H2-NAIBBE-V2-78` Agg | `H3-A` Wheel Agg | `H3-C` Volvelle Agg |
|---|---|---:|---:|---:|
| Witness | `W-IT2A` (**Independent Primary**) | `193,379` | `193,076` | `271,744` |
| Witness | `W-VT0E` (*Derivative Sensitivity Only*) | `193,245` | `192,943` | `271,622` |
| Normalization | `norm-eva-split-uncertain-space-v1` | `202,578` | `202,305` | `281,588` |
| Seed | `seed=0` | `193,088` | `193,853` | `272,815` |
| Seed | `seed=1` | `194,070` | `195,149` | `281,289` |
| Seed | `seed=2` | `194,807` | `198,401` | `283,092` |

All conclusions remain stable across independent witness `W-IT2A`, derivative `W-VT0E`, split-space normalization, and seeds `0–2`.

---

## 6. Explicit Limitations & Negative Findings

1. **Prior-exposure caveat:** Published Greshko (2025) tables were engineered against Voynich B, so `H2-NAIBBE-V2-52`, `H2-NAIBBE-V2-78`, `H2-NAIBBE-V2-78-DROP3`, and `H3-A` cannot be treated as blind out-of-sample tests on `Q13`.
2. **Observed corpus:** `Q13` was already inspected in M8B–M8D.1; all M9B findings are **exploratory** (`Inconclusive`).
3. **Plaintext scope:** Only Pliny *Naturalis Historia* Book 20 Latin (`23,704 B`) was tested; Italian and medieval Latin remain unmeasured.
4. **Key synchronization in `H3-C`:** `H3-C` is 100% lossless (`3,500/3,500` words) when initialized with the matching wheel state and line lengths, which represents a keyed cipher protocol rather than self-synchronizing substitution.
5. **No single model dominates every metric:** Naibbe variants flatten `line_initial_tvd` (`55k–95k` vs target `286k`) and under-produce `adj_edit1` (`3.8k–12.9k` vs `38k`); `M8D1-C1` and `H3-C` nail `line_initial_tvd` (`234k–249k`) but miss $H_2$ (`2.46–2.50` vs `1.71` bits) and character n-grams (`427k–481k` bigrams).
6. **Note on `M8E-B`:** Independent evaluation on unexposed quires remains **unexecuted**.

---

## 7. M9A Prerequisites & Next Step

With `v0.1.1` shipped (**#4**) and **M9B** complete (**#3**), the next step in the agreed roadmap is **#2 (`M9A`: Chord-Wheel Grammar & Formal Mechanical Enumeration)**—modeling Andy Funke's Hal Leonard Chord Wheel concept (concentric windowed disks with fixed slot apertures) and exhaustively comparing deterministic finite-state / windowed-wheel generators at comparable complexity budgets against `M8D1-C1`, `H3-A`, `H3-C`, and `Naibbe`.
