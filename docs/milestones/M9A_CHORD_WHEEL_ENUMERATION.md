# M9A: Chord-Wheel Grammar & Formal 36-Device Mechanical Enumeration (`CASE-002-VOYNICH`)

**Milestone Status:** Complete — awaiting review (uncommitted, unpushed)  
**Predecessor Commit (M9B):** `9d05480860d28a399b17661762fdd84a1419f182` (`feat(nullwake): evaluate faithful Naibbe cipher and deterministic-wheel H3 hybrids (M9B)`)  
**Case ID:** `CASE-002-VOYNICH`  
**Experiment ID:** `exp-m9a-chord-wheel-enum-v1`  
**Evaluation Mode:** `exploratory` (M8B `Dev=42f`, `Val=18f`, previously observed `Q13=20f`)  
**Outcome Classification:** `Inconclusive`

> **Epistemic Principle:** *Nullwake evaluates explanations. It does not manufacture certainty.* Statistical resemblance never proves historical authorship, hoax fabrication, or manuscript decipherment.

---

## Executive Summary (Shareable with Andy Funke & the Vibe Coding Anti-Club)

Andy Funke pointed to the **Hal Leonard Chord Wheel** (a fixed base disk read through a rotating cutout overlay mask) as *"exactly the shape of what I had in mind"* and proposed formally enumerating that mechanical grammar rather than tweaking ad-hoc rules. **M9A** formalized that grammar across **36 bounded, zero-PRNG, Dev-fitted devices** spanning three degrees-of-freedom (DOF) tiers:

1. **Scoped DOF Vocabulary-Ceiling Result (Measured Across All 36 Devices):**
   - *Scope:* Holds strictly for the declared M9A `ChordWheelSpec` grammar (`M <= 16`, `S <= 11`, fixed mask cutouts `K <= 4`), stateless single-token concatenation output (`prefix + core + suffix`), and no interchangeable mask cards or history-dependent rules (full derivation & exclusions in Section 1.1 below).
   - **Tier 1 — Exact 1-DOF Hal Leonard Chord Wheels (`12` devices, `M ∈ {12, 16}`, `K ∈ {2, 3, 4}` cutouts):** Under the declared grammar, bounded by `|V_T1| <= M × K <= 64` types; our Dev-fitted disks yield **`21–37` distinct token types** (`TTR@1991 = 10,547–18,584 ppm` vs Voynichese **`328,478–516,826 ppm`**, `cycle = 24–128` steps, `Val Agg = 441k–569k`). Even the best Tier-1 wheel hits **`cross_folio_jaccard = 1.000`** (every synthetic folio repeats the exact same 37 tokens!). **Verdict:** Within this stateless single-mask grammar, a 1-DOF chord wheel cannot reproduce Voynichese's vocabulary diversity.
   - **Tier 2 — 2-DOF Coupled-Disk Chord Wheels (`12` devices, `M ∈ {12, 16}` coupled `(prefix, core)` base disk + `11`-slot independent suffix disk):** Under the declared grammar, bounded by `|V_T2| <= M × 11 <= 176` types (empirically **`128–170` types**, `TTR@1991 = 41,185–85,384 ppm`), so **all 12 still fail the `>= 500` vocab / `>= 250,000 ppm` `TTR@1991` gate**.
     - *However*, **coupling `(prefix, core)` sectors genuinely improves character phonotactics:** `M9A-T2-M16-W1-PAIR-CONT` hits **`H2 = 2.063` bits** (vs `M8D1-C1`'s `2.456`), **`bigram TVD = 413,295`** (vs `481,186`), and **`trigram TVD = 636,700`** (vs `772,890`)!
   - **Tier 3 — 3-DOF Windowed Chord-Volvelles (`12` devices, `8×10×9 = 720` or `10×11×9 = 990` Circle-of-Fifths concentric disks through the same `W1/W2/W3` masks):** Breaks the vocabulary ceiling cleanly (**`699–955` distinct types**, `8/12` pass all gates, `TTR@1991 = 296,836–382,220 ppm`, cycles `576–31,680`).

2. **Why Aperture Scanning Loses to `M8D1-C1` Overall:**
   - The winning gated Tier-3 device (`M9A-T3-G720-W3-QUAD-ANCH4`, `163 B` generator) scores **`337,844` (Dev)**, **`350,021` (Val)**, and **`366,442` (`Q13`)** — trailing `M8D1-C1-A125-BPER4` (`290,570`, `170 B`), `H3-C` (`272,815`, `197 B`), and `Naibbe` (`185k–237k`) overall.
   - **Exact failure mode:** Consecutively scanning `2–4` cutouts anchored on the same `core_idx` produces adjacent tokens differing by only 1 affix **22.4%–44.5% of the time** (`Q13` finalist: **`431,973 ppm` / `43.2%`** — **`11.4×` above Voynichese's `3.8%`!**). Meanwhile, it improves `rep_dist_tvd` sharply vs `M8D1-C1` (`369,101` vs `531,809`).

3. **Full Research Program Synthesis (`M8C → M8D → M8D.1 → M9B → M9A`):**
   - **1-DOF/2-DOF Chord Wheels** prove strong phonotactic structure in coupled `(prefix, core)` sectors, yet fail Voynichese's vocabulary diversity by mathematical necessity.
   - **Pure `H1` Mechanical Benchmark (`M8D1-C1-A125-BPER4`, `170 B`, `0` PRNG)** remains our strongest unexposed pure mechanical generator (`Q13 = 290,570`).
   - **Tiny Zero-Prior Lossless Hybrid (`H3-C-COMPACT-VOLVELLE-CIPHER`, `197 B`, `0` PRNG)** remains our best compact cipher-hybrid (`Q13 = 272,815`, `3,500/3,500` Latin words recovered).
   - **Naibbe (`H2/H3-A`, `~2.1 KB` + `23.7 KB` Pliny)** leads `Q13` (`185k–194k` with Voynich-B-tuned tables, `229k–237k` Dev-only) — and M9B proved dice/cards are completely dispensable.

---

## 1. Formal Chord-Wheel Grammar & Locked Protocol

```mermaid
flowchart TD
    Dev["Dev Confirmed Tokens (42f, W-ZL3B)"] --> T12["Circle-of-Fifths Coupled Disk Builder (M in 12,16)"]
    Dev --> T3["Circle-of-Fifths 3-Ring Builder (8x10x9, 10x11x9)"]
    T12 --> Tier1["Tier 1 (1-DOF): 1 Base Disk + 1 Mask (12 devices, <=64 types)"]
    T12 --> Tier2["Tier 2 (2-DOF): Base Disk + 11-Slot Suffix Disk + Mask (12 devices, <=176 types)"]
    T3 --> Tier3["Tier 3 (3-DOF): 3 Concentric Disks + Mask (12 devices, 699-955 types)"]
    Tier1 --> Masks["Masks: W1-PAIR (2), W2-TRIAD (3), W3-QUAD (4) x {CONT, ANCH4}"]
    Tier2 --> Masks
    Tier3 --> Masks
    Masks --> Gate{"Gate: theo >= 500, cycle >= 100, Val TTR@1991 >= 250k"}
    Gate --> Q13["Exploratory Q13 Comparison vs M8D1-C1, H3-C, Naibbe, N0/N1/N2"]
```

| Field | Value |
|---|---|
| `experiment_id` | `exp-m9a-chord-wheel-enum-v1` |
| `experiment_lock_digest` | `55c9ced4a3e27354d172959048e245d2963879627f074a42191f4b7e7b53f03c` |
| `hypothesis_registry_id` | `CASE-002-HYP-M9A-V5` (`89714878fa161661f99c7458eac0c0025bac546cf46cbfe7d5b16327707e3d30`) |
| `selected_tier3_finalist` | `M9A-T3-G720-W3-QUAD-ANCH4` |
| `best_tier2_dual_disk` | `M9A-T2-M16-W1-PAIR-CONT` *(ungated descriptive comparator)* |
| `best_tier1_single_mask` | `M9A-T1-M16-W3-QUAD-CONT` *(ungated descriptive comparator)* |
| `report_digest` | `16a14ff4f9e9815e3fe31af1c1049ff03547826ac1715064304a44e3647fc25d` |
| `manifest_deterministic_digest` | `cf78a20128dbe47cfabe622ad31a9dcb9b56866f7a9d37ae0dbf93bb08cc8d3a` |

- **Locked Artifacts:**
  - [`cases/CASE-002-VOYNICH/hypotheses/hypothesis_registry_m9a_v5.json`](../../cases/CASE-002-VOYNICH/hypotheses/hypothesis_registry_m9a_v5.json)
  - [`cases/CASE-002-VOYNICH/research_corpus/experiments/exp_m9a_chord_wheel_enum_v1.locked.json`](../../cases/CASE-002-VOYNICH/research_corpus/experiments/exp_m9a_chord_wheel_enum_v1.locked.json)

### 1.1 Mathematical Derivation, Assumptions & Scope Limitations of the Vocabulary Ceiling

Within the declared M9A grammar (`ChordWheelSpec`), the set of producible tokens $V$ is a deterministic image of the reachable discrete alignment state and cutout index:

- **Tier 1 (`Tier1SingleMask`):** Single base alignment $\theta \in \{0, \dots, M-1\}$ coupled 1-to-1 with suffix track $\theta$ and fixed cutout offset $k \in \{0, \dots, K-1\}$. Every emitted token is `prefix[(θ + Δb_k) mod M] + core[(θ + Δb_k) mod M] + suffix[(θ + Δs_k) mod M]`. Therefore $|V_{\text{T1}}| \le M \cdot K$. For $M \le 16, K \le 4$, $|V_{\text{T1}}| \le 64$, implying $\text{TTR}(N) \le |V_{\text{T1}}| / N \le 64 / 1991 \approx 0.0321$ (`32,145 ppm`).
- **Tier 2 (`Tier2DualDisk`):** Base alignment $\theta \in \{0, \dots, M-1\}$ and independent suffix alignment $\phi \in \{0, \dots, S-1\}$. Every emitted token is a concatenation from $M$ coupled `(prefix, core)` pairs and $S$ suffixes. Therefore $|V_{\text{T2}}| \le M \cdot S$. For $M \le 16, S \le 11$, $|V_{\text{T2}}| \le 176$, implying $\text{TTR}(N) \le 176 / 1991 \approx 0.0884$ (`88,398 ppm`).
- **Tier 3 (`Tier3TripleDiskWindowed`):** Three independent concentric rings ($P, C, S$), giving $|V_{\text{T3}}| \le P \cdot C \cdot S \in \{720, 990\}$, which clears both $|V| \ge 500$ and the `250,000 ppm` `TTR@1991` gate.

**Mechanisms explicitly excluded from these bounds (where the ceiling does NOT apply):**
1. **History-dependent output rules** (e.g., modifying glyphs based on previous emitted tokens or running counters).
2. **Interchangeable or swappable physical overlay masks / multi-card decks** (adding an extra discrete DOF per card or deck index).
3. **Variable-length multi-cutout compositions** (concatenating 2+ cutout readings into a single token before inserting a space).
4. **Operator-chosen branching or external input text** (e.g., using a plaintext source as in `H3-C`).

**Zero-PRNG vs. Zero External Information:** All 36 M9A devices execute **zero PRNG calls during token selection**; however, they are **not** zero external information—their sector glyphs and line-length histograms are derived from the M8B `Dev` (`42f`) corpus (`158–205` generator description bytes), and `seed` is used solely for initial disk alignment and line-length framing.

---

## 2. Complete 36-Device Enumeration Table (Dev & Val, Seed `0`, Zero Cherry-Picking)

| Candidate ID | Tier | Slots | Params | Gen B | Theo Toks | Emp@2.5k | Cycle | Gate | Dev Agg | **Val Agg** | `TTR@1991` | `adj_edit1` | `line_init` | $H_2$ (`μbits`) | Flag |
|---|---|---:|---:|---:|---:|---:|---:|---|---:|---:|---:|---:|---:|---:|---|
| `M9A-T1-M12-W1-PAIR-CONT` | T1 | 36 | 43 | 173 | 21 | 21 | 24 | Fail | 476,955 | 520,838 | 10,547 | 295,809 | 32,342 | 1,373,452 | |
| `M9A-T1-M12-W1-PAIR-ANCH4` | T1 | 36 | 44 | 174 | 21 | 21 | 64 | Fail | 457,458 | 503,049 | 10,547 | 314,815 | 84,422 | 1,381,146 | |
| `M9A-T1-M12-W2-TRIAD-CONT` | T1 | 36 | 45 | 175 | 28 | 28 | 72 | Fail | 458,198 | 504,159 | 14,063 | 136,940 | 34,407 | 1,505,410 | |
| `M9A-T1-M12-W2-TRIAD-ANCH4` | T1 | 36 | 46 | 176 | 28 | 28 | 96 | Fail | 465,471 | 512,126 | 14,063 | 192,495 | 141,374 | 1,526,987 | |
| `M9A-T1-M12-W3-QUAD-CONT` | T1 | 36 | 47 | 177 | 28 | 28 | 48 | Fail | 426,362 | 473,900 | 14,063 | 102,827 | 29,857 | 1,451,293 | |
| `M9A-T1-M12-W3-QUAD-ANCH4` | T1 | 36 | 48 | 178 | 28 | 21 | 128 | Fail | 508,413 | 560,131 | 12,054 | 164,230 | 133,544 | 1,360,917 | |
| `M9A-T1-M16-W1-PAIR-CONT` | T1 | 48 | 55 | 200 | 28 | 28 | 32 | Fail | 465,836 | 504,328 | 14,063 | 253,899 | 33,881 | 1,476,187 | |
| `M9A-T1-M16-W1-PAIR-ANCH4` | T1 | 48 | 56 | 201 | 28 | 28 | 64 | Fail | 456,916 | 501,882 | 14,063 | 269,006 | 136,209 | 1,501,269 | |
| `M9A-T1-M16-W2-TRIAD-CONT` | T1 | 48 | 57 | 202 | 37 | 37 | 48 | Fail | 416,222 | 455,725 | 18,584 | 103,314 | 28,746 | 1,580,552 | |
| `M9A-T1-M16-W2-TRIAD-ANCH4` | T1 | 48 | 58 | 203 | 37 | 26 | 96 | Fail | 488,536 | 534,496 | 15,570 | 162,768 | 147,380 | 1,445,001 | |
| **`M9A-T1-M16-W3-QUAD-CONT`** | T1 | 48 | 59 | 204 | 37 | 37 | 64 | Fail | 394,138 | **441,083** | 18,584 | 79,435 | 19,580 | 1,537,644 | **T1\*** |
| `M9A-T1-M16-W3-QUAD-ANCH4` | T1 | 48 | 60 | 205 | 37 | 21 | 128 | Fail | 522,167 | 569,248 | 11,552 | 130,604 | 133,544 | 1,288,647 | |
| `M9A-T2-M12-W1-PAIR-CONT` | T2 | 35 | 42 | 168 | 128 | 128 | 352 | Fail | 398,212 | 435,899 | 64,289 | 95,678 | 28,110 | 1,956,641 | |
| `M9A-T2-M12-W1-PAIR-ANCH4` | T2 | 35 | 43 | 169 | 128 | 128 | 352 | Fail | 390,612 | 428,631 | 62,783 | 91,792 | 141,468 | 2,040,218 | |
| `M9A-T2-M12-W2-TRIAD-CONT` | T2 | 35 | 44 | 170 | 128 | 128 | 528 | Fail | 425,898 | 464,688 | 64,289 | 132,589 | 25,398 | 1,992,882 | |
| `M9A-T2-M12-W2-TRIAD-ANCH4` | T2 | 35 | 45 | 171 | 128 | 96 | 704 | Fail | 450,066 | 492,050 | 51,231 | 135,988 | 123,942 | 2,044,967 | |
| `M9A-T2-M12-W3-QUAD-CONT` | T2 | 35 | 46 | 172 | 128 | 128 | 704 | Fail | 431,610 | 465,519 | 64,289 | 190,384 | 24,937 | 2,005,988 | |
| `M9A-T2-M12-W3-QUAD-ANCH4` | T2 | 35 | 47 | 173 | 128 | 74 | 352 | Fail | 461,878 | 496,333 | 41,185 | 200,583 | 70,393 | 1,942,856 | |
| **`M9A-T2-M16-W1-PAIR-CONT`** | T2 | 43 | 50 | 187 | 170 | 170 | 1,408 | Fail | 385,379 | **415,681** | 85,384 | 95,678 | 24,613 | 2,062,831 | **T2\*** |
| `M9A-T2-M16-W1-PAIR-ANCH4` | T2 | 43 | 51 | 188 | 170 | 129 | 352 | Fail | 403,029 | 441,354 | 69,312 | 91,792 | 151,641 | 2,083,766 | |
| `M9A-T2-M16-W2-TRIAD-CONT` | T2 | 43 | 52 | 189 | 170 | 170 | 2,112 | Fail | 414,914 | 447,733 | 85,384 | 133,074 | 41,882 | 2,065,779 | |
| `M9A-T2-M16-W2-TRIAD-ANCH4` | T2 | 43 | 53 | 190 | 170 | 96 | 704 | Fail | 465,201 | 501,499 | 51,231 | 132,589 | 123,942 | 1,944,075 | |
| `M9A-T2-M16-W3-QUAD-CONT` | T2 | 43 | 54 | 191 | 170 | 170 | 2,816 | Fail | 422,808 | 454,054 | 85,384 | 172,899 | 35,522 | 2,064,250 | |
| `M9A-T2-M16-W3-QUAD-ANCH4` | T2 | 43 | 55 | 192 | 170 | 74 | 352 | Fail | 479,122 | 511,510 | 41,185 | 194,269 | 70,393 | 1,830,766 | |
| `M9A-T3-G720-W1-PAIR-CONT` | T3 | 27 | 34 | 158 | 699 | 358 | 5,760 | Fail | 372,979 | 393,200 | 179,809 | 343,052 | 50,015 | 2,402,365 | |
| `M9A-T3-G720-W1-PAIR-ANCH4` | T3 | 27 | 35 | 159 | 699 | 699 | 2,880 | **Pass** | 350,042 | 370,805 | 321,949 | 344,995 | 102,141 | 2,444,917 | |
| `M9A-T3-G720-W2-TRIAD-CONT` | T3 | 27 | 36 | 160 | 699 | 358 | 8,640 | Fail | 374,195 | 393,548 | 179,809 | 225,948 | 34,476 | 2,401,638 | |
| `M9A-T3-G720-W2-TRIAD-ANCH4` | T3 | 27 | 37 | 161 | 699 | 699 | 5,760 | **Pass** | 343,110 | 366,186 | 325,967 | 234,694 | 94,132 | 2,468,986 | |
| `M9A-T3-G720-W3-QUAD-CONT` | T3 | 27 | 38 | 162 | 699 | 358 | 11,520 | Fail | 361,247 | 381,158 | 179,809 | 444,606 | 30,883 | 2,403,073 | |
| **`M9A-T3-G720-W3-QUAD-ANCH4`** | T3 | 27 | 39 | **163** | 699 | 252 | 576 | **Pass** | **337,844** | **350,021** | 296,836 | 431,973 | 134,731 | 2,501,282 | **T3\*** |
| `M9A-T3-G990-W1-PAIR-CONT` | T3 | 30 | 37 | 165 | 955 | 507 | 15,840 | Fail | 413,578 | 431,948 | 224,510 | 355,685 | 33,278 | 2,568,560 | |
| `M9A-T3-G990-W1-PAIR-ANCH4` | T3 | 30 | 38 | 166 | 955 | 955 | 3,168 | **Pass** | 348,806 | 372,055 | 356,605 | 357,143 | 92,590 | 2,541,856 | |
| `M9A-T3-G990-W2-TRIAD-CONT` | T3 | 30 | 39 | 167 | 955 | 703 | 23,760 | **Pass** | 379,825 | 401,328 | 310,397 | 224,490 | 23,278 | 2,567,482 | |
| `M9A-T3-G990-W2-TRIAD-ANCH4` | T3 | 30 | 40 | 168 | 955 | 951 | 12,672 | **Pass** | 342,068 | 357,318 | 382,220 | 233,722 | 139,281 | 2,578,808 | |
| `M9A-T3-G990-W3-QUAD-CONT` | T3 | 30 | 41 | 169 | 955 | 707 | 31,680 | **Pass** | 376,143 | 398,454 | 325,967 | 442,177 | 29,087 | 2,567,987 | |
| `M9A-T3-G990-W3-QUAD-ANCH4` | T3 | 30 | 42 | 170 | 955 | 771 | 3,168 | **Pass** | 345,848 | 352,179 | 323,958 | 416,424 | 138,922 | 2,550,302 | |

---

## 3. Exploratory `Q13` Head-to-Head Comparison (All 12 Key Models, `W-ZL3B`)

| Model ID | Prior? | Gen B | Ext B | **Q13 Agg** | $H_2$ (`μbits`) | `adj_edit1` | `line_init` | Sym TVD | Bigram TVD | Trigram TVD | RepDist TVD | Len TVD | Jaccard | `TTR@1991` |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `H2-NAIBBE-V2-78` | **Yes** | 2,087 | 23,704 | **193,088** | 1,989,516 | 10,471 | 57,456 | 95,484 | 219,073 | 319,973 | 173,324 | 34,206 | 120,810 | 493,219 |
| `H3-A-NAIBBE-WHEEL-SCHEDULE` | **Yes** | 2,095 | 23,704 | **193,853** | 1,987,775 | 3,808 | 94,573 | 95,857 | 214,224 | 313,310 | 178,176 | 50,545 | 118,370 | 484,179 |
| `N1-TOKEN-SHUFFLE-V1` | No | 16,312 | 0 | 197,285 | 2,125,249 | 17,831 | 72,138 | 160,043 | 312,927 | 458,336 | 163,929 | 125,893 | 117,371 | 394,776 |
| `N2-CHAR-MARKOV-V1` | No | 6,142 | 0 | 215,124 | 2,125,772 | 23,460 | 89,814 | 164,451 | 326,581 | 479,709 | 157,645 | 207,769 | 105,647 | 491,210 |
| `H2-NAIBBE-DEV-FIT` | No | 1,996 | 23,704 | 237,072 | 2,422,313 | 10,947 | 38,491 | 164,777 | 346,936 | 546,954 | 199,037 | 98,640 | 118,527 | 487,192 |
| `H2-VERBOSE-CIPHER-V1` | No | 3,456 | 23,704 | 268,772 | 2,277,894 | 23,798 | 33,508 | 258,696 | 465,458 | 671,820 | 212,773 | 267,046 | 256,746 | 149,171 |
| `H3-C-COMPACT-VOLVELLE-CIPHER` | No | 197 | 23,704 | 272,815 | 2,503,282 | 2,856 | 234,337 | 150,758 | 426,527 | 736,697 | 276,448 | 404,073 | 87,052 | 402,813 |
| **`M8D1-C1-A125-BPER4`** *(Best H1)* | No | 170 | 0 | **290,570** | 2,455,715 | **27,211** | **249,446** | 203,422 | 481,186 | 772,890 | 531,809 | 339,951 | 66,451 | 414,867 |
| **`M9A-T3-G720-W3-QUAD-ANCH4`** *(T3\*)* | No | **163** | 0 | **366,442** | 2,501,282 | 431,973 | 134,731 | 242,110 | 497,350 | 773,569 | 369,101 | 329,668 | 107,335 | 296,836 |
| `M9A-T2-M16-W1-PAIR-CONT` *(T2\*)* | No | 187 | 0 | 375,845 | **2,062,831** | 95,678 | 24,613 | 207,930 | **413,295** | **636,700** | 509,521 | 349,684 | 359,685 | 85,384 |
| `M9A-T1-M16-W3-QUAD-CONT` *(T1\*)* | No | 204 | 0 | 382,543 | **1,537,644** | 79,435 | 19,580 | 164,402 | **377,645** | **598,145** | 505,588 | 326,322 | **1,000,000** | 18,584 |
| `N0-IID-SYMBOL-V1` | No | 285 | 0 | 427,857 | 3,816,101 | 932 | 86,745 | 158,025 | 730,707 | 902,913 | 346,624 | 117,205 | 2,702 | 969,864 |

*(Target `Q13`: $H_2 = 1,707,344$ μbits, `edit1 = 37,951`, `line_init = 286,441`, `jacc = 182,932`, `TTR@1991 = 328,478`.)*

---

## 4. `Q13` Sensitivity Matrix (`W-IT2A`, `W-VT0E`, Split-Space Norm, Seeds `0..2`)

| Axis | Variant | `T3*` (`G720-W3-ANCH4`) Agg | `T2*` (`M16-W1-CONT`) Agg | `T1*` (`M16-W3-CONT`) Agg |
|---|---|---:|---:|---:|
| Witness | `W-IT2A` (**Independent Primary**) | `366,061` | `367,881` | `380,514` |
| Witness | `W-VT0E` (*Derivative Sensitivity Only*) | `365,985` | `367,920` | `380,575` |
| Normalization | `norm-eva-split-uncertain-space-v1` | `372,426` | `363,605` | `374,957` |
| Seed | `seed=0` | `366,442` | `375,845` | `382,543` |
| Seed | `seed=1` | `361,097` | `385,521` | `382,986` |
| Seed | `seed=2` | `359,339` | `383,910` | `385,214` |

---

## 5. Limitations, Negative Findings & Next Step

1. **Scoped vocabulary ceiling for declared 1-DOF/2-DOF grammar:** Within the declared stateless `ChordWheelSpec` grammar (no swappable cards, no history-dependent outputs, no multi-cutout word concatenation), single-mask chord wheels (`21–37` types) and dual-disk coupled chord wheels (`128–170` types) mathematically cannot reach Voynichese `TTR@1991` (`328k–517k ppm`).
2. **Consecutive aperture scanning overshoots `adj_edit1`:** Keeping `core_idx` fixed across 2–4 consecutive cutouts pushes `adj_edit1` to `22%–44%` (vs `3.8%` target). Future chord-wheel work would need *non-consecutive / sparser* cutout jumps rather than sequential aperture sweeps.
3. **Exploratory status:** `M8B Q13` was already observed; all M9A results are classified `Inconclusive`. `M8E-B` independent evaluation on unexposed quires remains **unexecuted**.
4. **Historical feasibility:** Pre-1438 text-generation chord wheels are unattested historically; these experiments evaluate mathematical & statistical capability only.
5. **Next step (`#1` in roadmap):** With **#4 (`v0.1.1`)**, **#3 (`M9B`)**, and **#2 (`M9A`)** all complete, you now have a crisp, honest, fully reproducible triad of results ready to share in the Vibe Coding Anti-Club / Andy Funke's upcoming "research products" space!
