# M8D.1: Mechanical Dose-Response Experiment & Proposed M8E Protocol (`CASE-002-VOYNICH`)

**Milestone Status:** Complete â€” awaiting review (uncommitted, unpushed)  
**Predecessor Commit (M8D):** `aaeccbc651785ef33baf34c15c21dedb161da88d` (`feat(nullwake): evaluate mechanical state-transition interactions (M8D)`)  
**Case ID:** `CASE-002-VOYNICH`  
**Experiment ID:** `exp-m8d1-dose-response-v1`  
**Evaluation Mode:** `exploratory` (Validation `Q11+Q19`; post-freeze exploratory stress test on `Q13`)  
**Outcome Classification:** `Inconclusive`

---

## Executive Summary for the Vibe Coding Anti-Club

Following M8D's finding that universal (`100%`) single-ring stepping and hard (`100%`) line-start pin resets overshoot Voynichese and cause destructive vocabulary collapse when combined (`M8D-11`), M8D.1 ran a bounded, preregistered **18-candidate dose-response experiment** across three arms (`Arm A`: local advancement `0%..100%` + carry-notch trigger + segregated stochastic `12.5%`; `Arm B`: graded boundary modulation `0%..100%` + 3-slot cyclic sub-arc; `Arm C`: 4 non-Cartesian combinations):

1. **Intermittent local stepping (`Arm A`) & graded boundary modulation (`Arm B`) both exhibit genuine nonlinear behaviorâ€”not simple smooth interpolation:**
   - **Arm A (`0%..100%`):** `0%` yields `0%` adjacent edit-1 (`Val Agg = 288,343`). Adding intermittent single-ring steps brings `adjacent_edit_1` directly through empirical Voynichese levels (`6.25%` â†’ `1.65%`, `12.5%` â†’ `3.40%`, `25%` â†’ `5.54%`, vs Voynich `3.67%â€“4.06%`), lowering Validation aggregate error to **`264,612`** at `25%` (`M8D1-A-250`) before overshooting (`14.4%`, `35.8%`) and worsening at `50%`/`100%` (`341,465`/`344,145`). Yet **`12.5%` (`period=8`) suffered a beat resonance with ~8-token lines**, dropping `TTR` (`N=1,991`) to `247,112 ppm`, and **`M8D1-A-CARRY-TRIG` (~11.1% suffix wrap notch)** collapsed into a `495/990`-state sub-orbit with `ed1 = 0` (`Val Agg = 380,475`).
   - **Arm B (`0%..100%`):** `M8D1-B-PER4` (`25%` boundary reset every 4th line) hits `line_initial_tvd = 236,452 ppm` (near Voynich `286kâ€“335k`) and **`Val Agg = 276,001`** cleanly preserving all `990/990` states. Meanwhile **`50%` (`M8D1-B-PER2`, every 2nd line)** suffered an unexpected **short-cycle collapse (`cycle = 144`, `145/990` reachable states, failing the state-space gate!)**, directly demonstrating nonlinear mechanical phase locking.
2. **Combined finalist `M8D1-C1-A125-BPER4` (`12.5%` local + `25%` boundary reset) eliminates the resonance & generalizes cleanly:**
   - Pairing `A-125` with `B-PER4` breaks the line-length beat resonance, restoring **990/990 mathematically reachable states** (`cycle = 9,504`, `100%` token saturation), preserving matched `TTR = 414,867 ppm`, landing at **`adj_edit1 = 27,211 ppm` (`2.72%`)** and **`line_initial_tvd = 249,446 ppm` (`0.249`)**, and reducing aggregate error to **`238,009` (Dev)**, **`244,061` (Val)**, and **`290,570` (Q13)**â€”our lowest deterministic mechanical score yet (`170 B` generator size, outperforming M8C `H1-C4` `341,498` and all M8D models `320,698â€“402,301` on Q13!).
3. **Clear Negative Findings & Honest Overall Standing:**
   - **Conditional entropy ($H_2 = 2.456$ bits), bigrams (`432,963â€“481,186`), and repetition distance (`517,241â€“531,809`) barely improve**, because discrete 3-morpheme wheel concatenation still misses Voynichese's tight character transition syntax (`Q13` $H_2 = 1.707$ bits).
   - **Controls still beat `M8D1-C1` overall on exploratory Q13:** `N1-TOKEN-SHUFFLE-V1` (`197,285`), `N2-CHAR-MARKOV-V1` (`215,124`), and `H2-VERBOSE-CIPHER-V1` (`268,772` on `3,456 B` cipher + `23,704 B` Pliny plaintext) all score lower than `M8D1-C1` (`290,570`), and `H3` remains deferred.
   - M8D.1 concludes mechanical refinements here (`termination reached`) and specifies a blind, third-party-administered **M8E** holdout protocol freezing `M8D1-C1-A125-BPER4`, `M8D1-A-250`, `M8D1-B-PER4`, `M8D1-A-000`, `M8D1-A-STOCH-125`, and `N0/N1/N2/H2`.

---

## 1. Locked Research Protocol & Registered Hypotheses (Â§3, Â§4, Â§9)

- **Hypotheses (`CASE-002-HYP-M8D1-V3`):** [`cases/CASE-002-VOYNICH/hypotheses/hypothesis_registry_m8d1_v3.json`](../../cases/CASE-002-VOYNICH/hypotheses/hypothesis_registry_m8d1_v3.json) (`registry_digest = 9084932ba884d72bc70e337bea9b077f9f731ac5896fd7676ea7406fb54e3760`), adding `H1-M8D1-A-INTERMITTENT-LOCAL-ADVANCEMENT`, `H1-M8D1-B-GRADED-BOUNDARY-MODULATION`, and `H1-M8D1-C-STATE-SPACE-PRESERVATION` alongside `H1`/`H2`/`H3`.
- **Locked Spec (`exp-m8d1-dose-response-v1`):** [`cases/CASE-002-VOYNICH/research_corpus/experiments/exp_m8d1_dose_response_v1.locked.json`](../../cases/CASE-002-VOYNICH/research_corpus/experiments/exp_m8d1_dose_response_v1.locked.json) (`lock_digest = 550ba8b5fa948d1fd6241354fde9114af6a866c45744bbcb1e54e5990e0a90d5`, `evaluation_mode = "exploratory"`).
- **Hard Gates Enforced Before Q13 Access:**
  - Maximum preregistered candidate budget: `MAX_M8D1_CANDIDATE_BUDGET = 18` (`17` deterministic + `1` segregated stochastic comparator).
  - Determinism requirement: `is_stochastic = false` required for finalist selection.
  - State-space & vocabulary gate: `mathematically_reachable_ring_states >= 500`, `!short_cycle_detected` (`cycle_length >= 200`), and `Validation matched_ttr_ppm >= 300,000`.
  - Unchanged M8C 10-dimension equal-weight aggregate metric definitions.

---

## 2. Candidate Mechanisms & Mechanical Scheduling (Â§5)

Implemented in [`crates/nullwake-voynich/src/dose_response.rs`](../../crates/nullwake-voynich/src/dose_response.rs):

```mermaid
flowchart LR
    Line["Line Start pos==0?"] -->|Yes| Bnd{"GradedBoundaryRule"}
    Bnd -->|None 0%| Token
    Bnd -->|PeriodicPrefixReset line % P == 0| Pin["ring[0]=0, ring[1]+=1"] --> Token
    Bnd -->|CyclicSubArcReset arc=3| Arc["ring[0]=line%3, ring[1]+=1"] --> Token
    Line -->|No| Token["Read prefix[i0] + core[i1] + suffix[i2]"]
    Token --> Loc{"IntermittentLocalRule"}
    Loc -->|PeriodicSingleRing step%T==0| One["Step 1 ring from [2,0,1]"]
    Loc -->|CarryTriggered ring2==8| Notch["Step ring2 += 1 only"]
    Loc -->|Otherwise / None| Sim["Simultaneous steps [1,2,1]"]
    Loc -.->|"Stochastic (Segregated p=0.125)"| Rand["RNG single ring vs [1,2,1]"]
```

---

## 3. Complexity & Fair External-Data Accounting (Â§8)

Compact canonical binary description (`generator_description_bytes` includes rings + schedule counters + shared 72-byte Dev line-length histogram) separated explicitly from `external_input_data_bytes` (`23,704` raw bytes for `pliny_nh20_latin_excerpt.txt`; **not** a formal MDL score):

| Model / Family | Slots | Params | Sched B | **Generator B** | External Input B | Total B | Ops/Tok | Additional Components / State |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| `M8D1-A-000` (Arm A 0%) | 30 | 35 | 2 | **160 B** | 0 B | 160 B | 3 | None (fixed base gear; 0 counter bits) |
| `M8D1-A-CARRY-TRIG` (Arm A ~11.1%) | 30 | 37 | 4 | **162 B** | 0 B | 162 B | 2 | Wrap-notch detent on ring 2 (`0` counter bits) |
| `M8D1-A-0625..A-1000` (Arm A Periodic) | 30 | 40 | 7 | **165 B** | 0 B | 165 B | 3 | Beat counter mod `16/8/4/2/1` + 3-ring selector |
| `M8D1-A-STOCH-125` (*Stochastic*) | 30 | 42 | 9 | **167 B** | 0 B | 167 B | 3 | Bernoulli coin-flip randomizer/token |
| `M8D1-B-SUBARC3` (Arm B 3-slot Arc) | 30 | 37 | 4 | **164 B** | 0 B | 164 B | 4 | 3-slot initial sub-arc index stop |
| `M8D1-B-PER8/4/2/PIN100` (Arm B Periodic) | 30 | 38 | 5 | **165 B** | 0 B | 165 B | 4 | Line counter mod `8/4/2/1` + reset mark |
| `M8D1-C3-ACARRY-BSUBARC3` | 30 | 39 | 6 | **166 B** | 0 B | 166 B | 3 | Ring-2 notch detent + 3-slot sub-arc |
| `M8D1-C2-A125-BSUBARC3` | 30 | 42 | 9 | **169 B** | 0 B | 169 B | 4 | Beat counter mod 8 + 3-slot sub-arc |
| **`M8D1-C1-A125-BPER4`** (*Finalist*) | 30 | 43 | 10 | **170 B** | 0 B | 170 B | 4 | Beat counter mod 8 + line counter mod 4 |
| `N0-IID-SYMBOL-V1` (CTRL) | 0 | 26 | 0 | **285 B** | 0 B | 285 B | 6 | Weighted unigram RNG |
| `H2-VERBOSE-CIPHER-V1` (CTRL) | 0 | 328 | 3,384 | **3,456 B** | **23,704 B** | 27,160 B | 2 | Reversible cipher table + **Pliny NH 20 plaintext** |
| `N2-CHAR-MARKOV-V1` (CTRL) | 0 | 814 | 6,070 | **6,142 B** | 0 B | 6,142 B | 6 | 197-context trigram table |
| `N1-TOKEN-SHUFFLE-V1` (CTRL) | 0 | 1,499 | 16,240 | **16,312 B** | 0 B | 16,312 B | 1 | Full Dev vocabulary lookup table |

---

## 4. Dose-Response Curves Across Arms A, B, and C (Dev & Val, Seed `0`)

Target baselines: `Dev (42f)`: `edit1 = 40,589`, `line_init = 328,268`, $H_2 = 2,141,360$, `matched_TTR = 450,647`. `Val (18f)`: `edit1 = 36,684`, `line_init = 334,787`, $H_2 = 2,160,485$, `TTR@1991 = 516,826`.

| Candidate | Arm | Nom/Obs Local % | Nom Bnd % | Gate | Dev Agg | `adj_edit1` | `line_init` | $H_2$ (`Î¼bits`) | Val Agg | Val Bigram | Val RepDist | Val `TTR@1991` |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `M8D1-A-000` | A | 0.0 / 0.0% | 0% | Pass | 277,874 | 0 | 45,988 | 2,568,930 | 288,343 | 408,057 | 534,483 | 479,658 |
| `M8D1-A-0625` | A | 6.25 / 6.27% | 0% | Pass | 254,389 | 16,521 | 70,778 | 2,570,133 | 270,623 | 408,485 | 534,483 | 459,568 |
| `M8D1-A-125` | A | 12.5 / 12.53% | 0% | **Fail** | 263,381 | **34,014** | 37,680 | 2,569,735 | 273,846 | 407,006 | 534,483 | **247,112** *(res.)* |
| **`M8D1-A-250`** | A | 25.0 / 25.02% | 0% | **Pass** | **247,830** | 55,394 | 34,566 | 2,575,659 | **264,612** | 409,053 | 517,241 | 479,658 |
| `M8D1-A-500` | A | 50.0 / 50.0% | 0% | Pass | 321,445 | 144,315 | 54,266 | 2,568,700 | 341,465 | 407,266 | 423,372 | 479,658 |
| `M8D1-A-1000` | A | 100 / 100% | 0% | Pass | 323,677 | 357,629 | 41,871 | 2,568,889 | 344,145 | 408,747 | 451,149 | 479,658 |
| `M8D1-A-CARRY-TRIG` | A | ~11.1 / 11.11% | 0% | **Fail** | 363,341 | **0** | 24,356 | 2,560,998 | 380,475 | 408,319 | 1,000,000 | **246,610** |
| `M8D1-A-STOCH-125` *(Seg.)* | A* | 12.5 / 11.89% | 0% | *N/A* | *229,257* | *39,077* | *79,889* | *2,566,131* | *243,633* | *409,822* | *512,744* | *428,930* |
| `M8D1-B-NONE` | B | 0 / 0% | 0% | Pass | 322,694 | 0 | 73,069 | 2,467,394 | 335,213 | 435,061 | 1,000,000 | 486,188 |
| `M8D1-B-PER8` | B | 0 / 0% | 12.5% | Pass | 274,910 | 0 | 136,871 | 2,459,216 | 279,968 | 436,046 | 517,954 | 394,776 |
| **`M8D1-B-PER4`** | B | 0 / 0% | 25% | **Pass** | **268,332** | 0 | **236,452** | 2,455,466 | **276,001** | 442,110 | 517,241 | 397,288 |
| `M8D1-B-PER2` | B | 0 / 0% | 50% | **Fail** | 270,958 | 0 | 468,817 | 2,449,009 | 273,989 | 440,405 | 484,983 | **Short cyc** |
| `M8D1-B-SUBARC3` | B | 0 / 0% | 33.3% | Pass | 283,216 | 0 | 686,228 | 2,419,665 | 286,378 | 437,593 | 510,831 | 399,799 |
| `M8D1-B-PIN100` | B | 0 / 0% | 100% | Pass | 308,018 | 0 | 996,407 | 2,390,601 | 308,518 | 445,133 | 517,241 | 376,193 |
| **`M8D1-C1-A125-BPER4`** *(SEL)* | C | 12.5 / 12.53% | 25% | **Pass** | **238,009** | **27,211** | **249,446** | 2,455,715 | **244,061** | 432,963 | 517,241 | **414,867** |
| `M8D1-C2-A125-BSUBARC3` | C | 12.5 / 12.53% | 33.3% | Pass | 244,953 | 30,612 | 677,844 | 2,413,443 | 247,339 | 439,927 | 413,468 | 401,808 |
| `M8D1-C3-ACARRY-BSUBARC3` | C | ~11.1 / 11.11% | 33.3% | Pass | 285,233 | 0 | 668,263 | 2,400,305 | 287,936 | 439,651 | 510,952 | 393,772 |
| `M8D1-C4-A0625-BPER2` | C | 6.25 / 6.27% | 50% | Pass | 253,643 | 18,950 | 471,916 | 2,434,998 | 256,645 | 437,277 | 517,241 | 410,849 |

---

## 5. State-Space Verification (Â§6)

Exact cycle graph walk (`Mathematically Reachable`) separated cleanly from finite `2,500`- and `10,000`-step execution visits:

| Model ID | Aux States | Math Reachable (/990) | Emp @2,500 | Emp @10,000 | Cycle Len | Short Cycle | `@2500` Toks | `@10k` / Theo Toks (Sat ppm) | State Recurrence | Gate |
|---|---:|---:|---:|---:|---:|---:|---:|---|---:|---|
| `M8D1-A-000` | 1 | 990 | 990 | 990 | 3,960 | No | 955 | 955 / 955 (1,000,000) | 604,000 | Pass |
| `M8D1-A-0625` | 48 | 990 | 990 | 990 | 23,760 | No | 955 | 955 / 955 (1,000,000) | 604,000 | Pass |
| `M8D1-A-125` | 24 | 990 | **585** | 990 | 11,880 | No | **574** | 955 / 955 (1,000,000) | 766,000 | Fail (TTR) |
| `M8D1-A-250` | 12 | 990 | 990 | 990 | 2,376 | No | 955 | 955 / 955 (1,000,000) | 604,000 | Pass |
| `M8D1-A-500` | 6 | 990 | 990 | 990 | 11,880 | No | 955 | 955 / 955 (1,000,000) | 604,000 | Pass |
| `M8D1-A-1000` | 3 | 990 | 990 | 990 | 11,880 | No | 955 | 955 / 955 (1,000,000) | 604,000 | Pass |
| `M8D1-A-CARRY-TRIG` | 1 | **495** | 495 | 495 | 3,960 | No | 491 | 491 / 955 (514,136) | 802,000 | Fail (<500) |
| `M8D1-A-STOCH-125` | 1 | *None (Stoch)* | 935 | 990 | *N/A* | No | 908 | 955 / 955 (1,000,000) | 626,000 | Segregated |
| `M8D1-B-NONE` | 1 | 990 | 990 | 990 | 3,960 | No | 968 | 968 / 968 (1,000,000) | 604,000 | Pass |
| `M8D1-B-PER8` | 8 | 990 | 990 | 990 | 6,336 | No | 968 | 968 / 968 (1,000,000) | 604,000 | Pass |
| `M8D1-B-PER4` | 4 | 990 | 825 | 990 | 3,168 | No | 811 | 968 / 968 (1,000,000) | 670,000 | Pass |
| **`M8D1-B-PER2`** | 2 | **145** | 145 | 145 | **144** | **Yes** | 144 | 144 / 968 (**148,760**) | 942,000 | **Fail (Short Cycle)** |
| `M8D1-B-SUBARC3` | 3 | 792 | 792 | 792 | 792 | No | 776 | 776 / 968 (801,653) | 683,200 | Pass |
| `M8D1-B-PIN100` | 1 | 792 | 792 | 792 | 792 | No | 772 | 772 / 968 (797,521) | 683,200 | Pass |
| **`M8D1-C1-A125-BPER4`** | 96 | **990** | 882 | 990 | **9,504** | No | 873 | **968 / 968 (1,000,000)** | 647,200 | **Pass (Winner)** |
| `M8D1-C2-A125-BSUBARC3` | 72 | 990 | 990 | 990 | 2,376 | No | 870 | 870 / 968 (898,760) | 604,000 | Pass |
| `M8D1-C3-ACARRY-BSUBARC3` | 3 | 727 | 727 | 727 | 792 | No | 713 | 713 / 968 (736,570) | 709,200 | Pass |
| `M8D1-C4-A0625-BPER2` | 96 | 990 | 869 | 990 | 4,752 | No | 840 | 968 / 968 (1,000,000) | 652,400 | Pass |

---

## 6. Post-Freeze Exploratory Cross-Section (`Q13`), M8C/M8D Comparison & Sensitivity (Â§7, Â§9, Â§10)

### 6.1 Exploratory Held-Out `Q13 Biological` (`H2 = 1,707,344 Î¼bits`, `edit1 = 37,951`, `line_init = 286,441`, `TTR@1991 = 328,478`)

| Frozen Model / Control | Q13 Agg | `adj_edit1` | `line_init` | $H_2$ (`Î¼bits`) | Bigram TVD | Trigram TVD | RepDist TVD | Sym TVD | `TTR@1991` | Config Digest (SHA-256 prefix) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `N1-TOKEN-SHUFFLE-V1` (CTRL) | **197,285** | 17,831 | 72,138 | 2,125,249 | â€” | â€” | 163,929 | â€” | 394,776 | `f414cdd87a96fc5e...` |
| `N2-CHAR-MARKOV-V1` (CTRL) | **215,124** | 23,460 | 89,814 | 2,125,772 | â€” | â€” | **157,645** | â€” | 491,210 | `b2a16675d9cd8ab3...` |
| `H2-VERBOSE-CIPHER-V1` (CTRL) | **268,772** | 23,798 | 33,508 | 2,277,894 | â€” | â€” | 212,773 | â€” | 149,171 | `0d69472969b659f1...` |
| **`M8D1-C1-A125-BPER4`** *(Finalist)* | **290,570** | **27,211** | **249,446** | **2,455,715** | 481,186 | 772,890 | 531,809 | 203,422 | 414,867 | `4ba1b83b58e659fc...` |
| `M8D1-A-STOCH-125` *(Segregated)* | 293,753 | 39,077 | 79,889 | 2,566,131 | 468,665 | 758,505 | 547,107 | 214,539 | 428,930 | `549bc1b453655bf7...` |
| `M8D1-A-250` (Best Arm A) | 318,211 | 55,394 | 34,566 | 2,575,659 | 466,775 | 752,589 | 506,346 | 211,319 | 479,658 | `cbfd384ce706cb87...` |
| `M8D1-B-PER4` (Best Arm B) | 321,070 | 0 | 236,452 | 2,455,466 | 481,599 | 770,008 | 548,386 | 201,380 | 397,288 | `ec95a4c352678ac0...` |
| `M8D1-A-000` (0% Control) | 341,001 | 0 | 45,988 | 2,568,930 | 470,409 | 761,125 | 568,846 | 215,393 | 479,658 | `4f3533bc7118b11f...` |
| `N0-IID-SYMBOL-V1` (CTRL) | 427,857 | 932 | 86,745 | 3,816,101 | â€” | â€” | 346,624 | â€” | 969,864 | `278d68285170b380...` |

*(For reference, M8C `H1-C4-VOLVELLE-NUDGE15` scored `341,498` and M8D's best refitted cell `M8D-01-R2` scored `320,698` on `Q13`. Thus `M8D1-C1-A125-BPER4` improves over every M8C and M8D mechanical variant on Dev `238,009`, Val `244,061`, and Q13 `290,570`, yet still trails `N1`, `N2`, and `H2`.)*

### 6.2 Sensitivity Matrix (`Q13`, `M8D1-C1-A125-BPER4` vs `M8D1-A-000`)

| Sensitivity Variant | `M8D1-C1` Agg | `C1 adj_edit1` | `C1 line_init` | `C1 |Î”H2|` | `M8D1-A-000` Agg |
|---|---:|---:|---:|---:|---:|
| Baseline (`W-ZL3B`, `norm-eva-conservative-v1`, `seed=0`, `400L`) | 290,570 | 27,211 | 249,446 | 748,371 | 341,001 |
| `W-IT2A` (**Independent Primary Witness**) | **289,372** | 27,211 | 249,446 | 703,142 | 331,267 |
| `W-VT0E` (**Derivative Sensitivity Control ONLY**) | 289,246 | 27,211 | 249,446 | 702,604 | 331,150 |
| `norm-eva-split-uncertain-space-v1` | 299,234 | 27,211 | 249,446 | 742,981 | 341,311 |
| `seed = 1` | 283,569 | 39,829 | 233,050 | 745,272 | 345,246 |
| `seed = 2` | 281,984 | 36,355 | 211,136 | 741,058 | 345,166 |
| `200_lines_10_folios` | 285,958 | 37,255 | 256,506 | 741,459 | 383,518 |

---

## 7. Termination Assessment (Â§10) & Negative Results

- **Targeted metrics improved cleanly without collapse?** **Yes for `adjacent_edit_1` (`2.72%â€“3.98%`) and `line_initial_tvd` (`0.211â€“0.249`)**, and aggregate validation improved (`288,343` â†’ `244,061`) while retaining `990/990` reachable states (`cycle = 9,504`, `170 B`).
- **Negative results explicitly preserved:**
  1. `M8D1-A-125` alone suffered line-length resonance (`ttr1991 = 247,112 ppm`, failed gate);
  2. `M8D1-B-PER2` collapsed into a short `144`-step deterministic cycle (`145/990` states, failed gate);
  3. `M8D1-A-CARRY-TRIG` trapped on a `495`-state sub-orbit (`ed1 = 0`, failed gate);
  4. Conditional entropy ($H_2 = 2.456$ bits), bigrams, and repetition distance did **not** approach Voynichese or `N1`/`N2`/`H2`.
- **Termination:** No further M8D.* mechanical micro-tuning milestone will be run; M8D.1 freezes its mechanical finalist cleanly for M8E.

---

## 8. Reproducibility Evidence (Â§12)

- **Workspace Tests (Run Twice Consecutively):**
  - `Run 1` & `Run 2` (`cargo test --workspace`): Exit `0`, **`604 passed, 0 failed, 0 ignored`** on both runs (including `m8d1_dose_response.rs` 2 tests & `voynich_cli_m8d1.rs` E2E + tamper tests).
- **Independent CLI Verification (`run-m8d1-dose-response` & `verify-m8d1-dose-response`):**
  - `report_digest`: `1a9fbbc0edb2e9e8f1380f876fdc8b859bb68a92e5705c62fb66ad13efd42b31`
  - `manifest_deterministic_digest`: `340506ff030246bb9d16df7e549429801391bbf85a7172c1146dc6390d1d80fb`
  - `verified = true`
- **Crate Dependency Isolation (`cargo tree`):** Zero dependency on `nullwake-sim` in `nullwake-research` or `nullwake-voynich`.
- **Protected CASE-001 Preservation:** Private archival CASE-001 preservation invariants were verified unchanged in the authoritative development repository; internal artifact paths and digests are omitted from this public distribution.

---

## 9. Proposed `M8E` Independent Blind Evaluation Protocol (Unexecuted Spec, Â§11)

### 9.1 Honest Accounting of Prior Corpus Exposure
- All **6 M7B/M7D folios** (`f1r, f1v, f2r, f2v, f75r, f76r`) are a strict subset of the **80 folios** in `VOYNICH-M8B-RESEARCH-80F`, spanning complete quires **`Q1, Q6, Q11, Q13, Q17, Q19`** across Herbal-A (`Q1, Q6`), Pharmaceutical/Herbal-B (`Q11`), Biological (`Q13`), Astronomical/Cosmological (`Q17`), and Stars/Recipes (`Q19`).
- Every statistical property of those 80 folios (`Dev`, `Val`, and `Q13`) has been observed prior to M8E and is **permanently disqualified from confirmatory M8E testing**.

### 9.2 Frozen Model Inventory & Exact Digests Prior to Any M8E Data Inspection

| Model ID | Role in M8E | Version | Exact Frozen SHA-256 Digest |
|---|---|---|---|
| `M8D1-C1-A125-BPER4` | **Primary Deterministic H1 Candidate** | `1.0.0` | `4ba1b83b58e659fc369cc578bf7f2a9034cc63fea9fc1b8970b60a84985a2591` |
| `M8D1-A-250` | Secondary Arm A Local-Only Comparator | `1.0.0` | `cbfd384ce706cb870b1dc7c503fd56c628e698054f96d1c54d3cf5f7c8639da7` |
| `M8D1-B-PER4` | Secondary Arm B Boundary-Only Comparator | `1.0.0` | `ec95a4c352678ac089eccc2e4645e7d8f33ae9035c86a155f6ef58afcdbcf3c3` |
| `M8D1-A-000` | H1 Zero-Schedule Reference Endpoint | `1.0.0` | `4f3533bc7118b11f919c72ce6a0057b6feaf1c889dc0da0622c9d8dcf9c9dc7a` |
| `M8D1-A-STOCH-125` | Segregated Stochastic H1 Comparator | `1.0.0` | `549bc1b453655bf70f339af1c832ec20969f4ec09a89499952332ed4023d51c7` |
| `N0-IID-SYMBOL-V1` | Unigram i.i.d. Null Control | `1.0.0` | `278d68285170b3806531fb2391658f7a67a1926cc0291f69d172be76a6237461` |
| `N1-TOKEN-SHUFFLE-V1` | Dev Token Multiset Null Control | `1.0.0` | `f414cdd87a96fc5e6ebd4c4e5ec2f0fa200617e2a2f3f6908c53e5001bbb8793` |
| `N2-CHAR-MARKOV-V1` | Order-2 Char Markov Sequence Reference | `1.0.0` | `b2a16675d9cd8ab352a9aae0c4ef1ad772239ee7cca8aacbd6d934fed24a9262` |
| `H2-VERBOSE-CIPHER-V1` | Reversible Pliny NH 20 Latin Encoded Control | `1.0.0` | `0d69472969b659f16bb686beeeeb78e34bac688bce8bd5bd322d7767d7b20c38` |
| `H3-HYBRID-REGIME-V1` | Registered Hybrid Baseline (concrete spec recommended for M8E) | `TBD` | To be frozen alongside any M8E concrete `H3` model before corpus opening |

### 9.3 Corpus Requirements, Group-Aware Isolation & Third-Party Blind Procedure
1. **Minimum Corpus Requirements:** >= **60 previously unexamined folios** (>= 3 complete uninspected quires from `{Q2â€“Q5, Q7â€“Q10, Q12, Q14â€“Q16, Q18, Q20}`) with zero folio overlap with the 80 observed folios (`VOYNICH-M8B-RESEARCH-80F`), represented across at least two independent witnesses (`W-ZL3B` & `W-IT2A`) plus `W-VT0E` retained strictly as derivative sensitivity control.
2. **Enforced Groupings:** Complete bifolium, quire, codicological section, scribal hand, and Currier-language boundaries verified via `validate_partition_against_corpus` (unknown tags preserved explicitly without imputation).
3. **Blind Third-Party Administration Procedure:**
   - **Step E1 (Pre-Commitment Lock):** Sign/record all M8E `LockedExperimentDefinition` (`evaluation_mode = "confirmatory_held_out"`) and frozen model digests listed above into an immutable release commit *before* downloading or hashing the unseen quires.
   - **Step E2 (Independent Selection & Ingestion):** A third-party reviewer (or blind selection script configured solely on codicological index tablesâ€”never statistical summaries) selects >= 3 unseen quires, verifies raw IVTFF digests, and writes the sealed `PartitionManifest` (`HeldOut` role only).
   - **Step E3 (Single-Pass Frozen Execution & Anti-Tuning Rule):** Execute `nullwake` exactly once in `ConfirmatoryHeldOut` mode. Any bug fix or parameter change after `HeldOut` execution automatically **invalidates confirmatory status**, forces a mandatory `revises` revision lock, and requires a fresh unseen corpus sample.
   - **Step E4 (Primary Evaluation Criteria):** Report 10-dimension individual distances + equal-weight aggregate + matched-size `TTR` (`N = min` and fixed `N = 1,991`) + folio/quire **block-bootstrap 95% confidence intervals** (`replicates >= 200`), testing whether `M8D1-C1-A125-BPER4` preserves its Validation improvement over `M8D1-A-000` cleanly against `N1`, `N2`, `H2`, and any frozen `H3`.
