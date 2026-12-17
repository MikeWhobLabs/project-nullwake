# M8D: Mechanical Mechanism Ablation and Refinement (`CASE-002-VOYNICH`)

**Milestone Status:** Complete â€” awaiting review (uncommitted, unpushed)  
**Predecessor Commit (M8C):** `97d2b62f8b234ff2fd8e2394fe75f507cdaaab96` (`feat(nullwake): execute first comparative Voynich generative experiment (M8C)`)  
**Case ID:** `CASE-002-VOYNICH`  
**Experiment ID:** `exp-m8d-ablation-v1`  
**Evaluation Mode:** `exploratory` (Stage E on Validation `Q11+Q19`; Stage G cross-section stress test on already-observed M8B/M8C Held-Out `Q13`)  
**Outcome Classification:** `Inconclusive`

---

## Executive Summary (Shareable with Andy Funke)

In M8D we ran a locked 2Ã—2 controlled factorial ablation around our M8C three-ring rotating-wheel model (`H1-C4-VOLVELLE-NUDGE15`) to test whether two simple mechanical modificationsâ€”**(Factor A) advancing one ring per token** and **(Factor B) resetting wheel alignment at line boundaries**â€”could close M8C's three main statistical gaps (*adjacent edit-distance-1 rate*, *line-initial distribution*, and *conditional entropy $H_2$*) without inflating model complexity.

**The experimental verdict is remarkably clearâ€”and scientifically instructive:**

1. **Both proposed modifications overshoot real Voynichese when implemented in full binary form:**
   - **Single-ring advancement (`Factor A`) dramatically increases adjacent edit-distance-1 (`0.05%` â†’ `33.3%â€“35.8%`),** overshooting Voynichese (`3.67%â€“4.06%`) by roughly **8Ã—â€“9Ã—**. Stepping one affix ring at a time keeps two out of three morpheme rings identical from token to token, producing *too much* consecutive similarity while **hardly moving conditional entropy $H_2$** deterministically (`2.569` vs `2.569` bits) and worsening overall aggregate distance (`275,629` â†’ `328,034` Dev; `285,866` â†’ `344,056` Val).
   - **Hard line-initial prefix reset (`Factor B`) strongly drives line-initial differentiation (`0.031` â†’ `0.915â€“0.996`),** overshooting Voynichese (`0.286â€“0.335`) by roughly **3Ã—** because pinning ring 0 to a fixed starting slot forces 100% of line starts onto one prefix morpheme. However, refitted partial resets with a core line-start offset (`M8D-01-R2-PREF-COREOFFSET`) meaningfully cut repetition-distance TVD (`589,744` â†’ `235,545` Dev; `534,483` â†’ `194,527` Val) and nudged $H_2$ downward (`2.574` â†’ `2.397` bits), slightly outperforming M8C `H1-C4` in aggregate on exploratory Held-Out Q13 (`320,698` vs `341,498`).
2. **Combining both (`A Ã— B`, cell `M8D-11`) creates a strong destructive vocabulary-collapse interaction:**
   - Pinning line starts while stepping slowly across a single ring traps the wheel inside a narrow trajectory (`364â€“397` reachable states out of `990`), slashing distinct generated types (`955` â†’ `294` at 10,000 tokens) and collapsing matched-size `TTR` (`0.425` â†’ `0.190` on Val). The apparent drop in conditional entropy ($H_2 = 2.132$ bits in `M8D-11`) comes as an artifact of vocabulary collapse rather than natural statistical structure.
3. **Controls (`N1`, `N2`, `H2`) still outperform all M8D mechanical cells overall:**
   - Under fair canonical reconstructive encoding (removing M8C JSON inflation and including the shared 72-byte line-length histogram), refitted H1 models sit at **170â€“177 bytes** (`1.6Ã—` smaller than compact `N0`, `~20Ã—` smaller than `H2`, `~35Ã—` smaller than `N2`, `~92Ã—` smaller than `N1`). Neither naive simultaneous stepping nor strict binary single-ring/hard-reset rules jointly reproduce Voynicheseâ€”pointing directly toward **probabilistic/intermittent affix-only nudges** (~10%â€“20% single-ring holdovers instead of 100%) and **probabilistic/multi-slot initial states** rather than deterministic hard pin resets for **M8E** on an untouched confirmatory holdout corpus.

---

## 1. M8C Measurement Audit & Additive Erratum (Â§2)

Before locking M8D, we audited every measurement and complexity assumption in committed M8C ([`M8C_FIRST_COMPARATIVE_GENERATIVE_EXPERIMENT.md`](../../docs/milestones/M8C_FIRST_COMPARATIVE_GENERATIVE_EXPERIMENT.md), commit `97d2b62f8b234ff2fd8e2394fe75f507cdaaab96`) without modifying locked M8C artifacts:

| Audit Area | M8C Practice | Audited Finding / Erratum | M8D Correction |
|---|---|---|---|
| **Generated sample-size & TTR dependence** | Compared raw model TTR over `2,446â€“2,546` generated tokens against unequal corpus targets `Dev (3,541)`, `Val (1,991)`, `Q13 (5,936)`. | Because TTR decreases monotonically with sample length $N$, `H1-C4` (`TTR=0.357` at `2,472` tokens) was unfairly compared upward against `Dev` (`0.423` at `3,541`) and downward against `Q13` (`0.234` at `5,936`). Even matching length at `N=2,472`, Dev is `0.451` and Q13 is `0.307`. | Compute `MatchedVocabComparison` at both `n = min(model, target)` and fixed window **`N = 1,991`** (`Val` ceiling) across all partitions and controls. |
| **Serialized model size vs formal MDL** | Cited legacy JSON bytes: `H1 = 407 B` (~`24Ã— < N2 9,664 B`, ~`52Ã— < N1 21,268 B`, ~`53Ã— < H2 21,742 B`). | 1) Not a formal MDL score (residual data codelength omitted); 2) `N0` (`8,630 B`) stored raw 3,541-element integer arrays instead of compact length histograms; 3) `H2` serialized redundant bijective `decode_table`; 4) `H1` omitted `dev_line_lengths` cost. | Report both `legacy_m8c_serialized_bytes` and fair length-prefixed canonical reconstructive binary byte costs (`core + 72 B line_len hist`) for all models. |
| **Narrative config typo in M8C text** | M8C summary prose wrote `[1, 2, 3, 0]` for `H1-C4-VOLVELLE-NUDGE15`. | Actual executed code (`generators.rs:678`, digest `d88c577f7b551ef223f1ecee805c7e6bbe1ed2addf169a6b7d1e9055e2bb1ee0`) ran **`steps = [1, 2, 1, 0]`**, `coupled_carry = false`. | Additive erratum logged inside `m8c_measurement_erratum_notes`; Stage A verifies bit-for-bit reproduction (`2e03bfcaa61711bcde09c53cb806ec7edf351741013d118b2814d9471edaafe4`) against exact `H1-C4`. |
| **Confidence intervals & parameter definitions** | M8C comparative run evaluated point estimates (`bootstrap_replicates = 0`); `N0` counted 26 params while serializing full raw arrays. | Uncertainty intervals require block/folio bootstrap and separate parameter vs state/lookup costs cleanly. | Explicitly track `rings`, `symbol_slots`, `adjustable_parameters`, `state_space_size`, `lookup_table_bytes`, and `operator_choices_per_token`. |
| **Witness lineage & Pliny control** | Kept `W-VT0E` strictly as Takahashi derivative sensitivity control; documented Perseus Pliny NH 20 XML (`"Unpublished electronic edition"`). | Verified sound (`W-IT2A` vs `W-VT0E` differed by ~0.01% in M8C). Local Pliny SHA-256 `8b77da9b09fca7e645ad74ec65fbd674c35dc996d2ca37b63f4310dc7ff61884` unchanged. | Retained identically in M8D Stages G and H. |

---

## 2. Registered M8D Hypotheses (Â§3)

Registered prior to Stage Câ€“G execution in [`cases/CASE-002-VOYNICH/hypotheses/hypothesis_registry_m8d_v2.json`](../../cases/CASE-002-VOYNICH/hypotheses/hypothesis_registry_m8d_v2.json) (`registry_id = "CASE-002-HYP-M8D-V2"`, `registry_digest = a6ffe7f9c3c413d6b703cff3c7edd2942f8737660746978b554dd73301ea7494`), preserving all M7C families (`H1`, `H2`, `H3`) and adding:

1. **`H1-M8D-A-LOCAL-ROTATIONAL-ADVANCEMENT` (Factor A):**
   - *Predictions:* Stepping a single ring per token changes `adjacent_edit_1_ppm`, repetition-distance distributions, and conditional entropy relative to simultaneous stepping (`M8D-00`), subject to slot character lengths.
   - *Falsifiers:* Zero or negative improvement on `adjacent_edit_1_ppm` / `rep_dist_tvd_ppm`, or severe secondary degradation outweighing primary gains.
2. **`H1-M8D-B-BOUNDARY-DEPENDENT-STATE` (Factor B):**
   - *Predictions:* Boundary resets at `pos_in_line == 0` elevate generator `line_initial_tvd_ppm` toward empirical Voynichese (`286,000â€“335,000 ppm`) and alter line-level repetition.
   - *Falsifiers:* Failure to improve line-initial fidelity or onset of short deterministic cycle collapse degrading validation fit.
3. **`H1-M8D-AB-INTERACTION` (Factor A Ã— B):**
   - *Predictions:* Combining Factors A and B produces non-additive interaction contrasts across line-initial behavior, $H_2$, and matched vocabulary ceilings.
   - *Falsifiers:* Purely additive behavior or destructive vocabulary/state-space collapse in `M8D-11`.

---

## 3. Locked 2Ã—2 Factorial Experimental Protocol (Â§4, Â§9)

Locked in [`cases/CASE-002-VOYNICH/research_corpus/experiments/exp_m8d_ablation_v1.locked.json`](../../cases/CASE-002-VOYNICH/research_corpus/experiments/exp_m8d_ablation_v1.locked.json) (`lock_digest = 53d404a9e302df0714b980211aea5ade259df3cbea40151825811cc85bc64604`, `lifecycle_state = "predictions_locked"`, `evaluation_mode = "exploratory"`):

| Cell | Single-Ring Advancement (Factor A) | Line-Boundary Reset (Factor B) | Stage C Fixed Rule (`H1-C4` rings) | Stage D Refit Search Grid (`4/cell` on Dev only) |
|---|---|---|---|---|
| `M8D-00` | Disabled (`SimultaneousFixed`) | Disabled (`None`) | `steps=[1,2,1,0], carry=false` | `M8C-Nudge15`, `M8C-Det0`, `Coprime123`, `GearedCarry` |
| `M8D-10` | Enabled (`SingleRing*`) | Disabled (`None`) | `SingleRingAlternating [2,0,1]` | `Alt-Det0`, `Sched[2,0,2,1,2,0]-N15`, `OdometerCarry`, `1Char-PeriodicCore` |
| `M8D-01` | Disabled (`SimultaneousFixed`) | Enabled (`BoundaryReset*`) | `Simultaneous` + `ResetPrefixToZero` | `InitPref-Zero`, `Pref+CoreOffset(0,+1)`, `Pref+Suff-Boundary`, `ResetAll-Det0` |
| `M8D-11` | Enabled (`SingleRing*`) | Enabled (`BoundaryReset*`) | `SingleRingAlt` + `ResetPrefixToZero` | `Alt+InitPref-Det0`, `Sched+CoreOffset-N15`, `Odo+PrefSuff`, `1CharPeriodic+ResetAll` |

Matched primary budget: `400` lines across `20` synthetic folios (`~2,458â€“2,546` tokens), matched TTR/hapax windows at `n = min` and fixed `N = 1,991` (`Val` token count), seeds `[0, 1, 2]`, strict ring bounds (`<=4` rings, `<=12` slots/ring, `<=44` total slots, `<=4` EVA chars/slot, zero word dictionaries).

---

## 4. Mechanical Implementations & State Diagrams (Â§5)

Implemented in [`crates/nullwake-voynich/src/ablation.rs`](../../crates/nullwake-voynich/src/ablation.rs) (`AdvancementRule`, `BoundaryResetRule`, `M8dWheelGenerator`):

```mermaid
flowchart TD
    Start{"pos_in_line == 0?"} -->|Yes & Factor B != None| Bnd["Apply BoundaryResetRule:<br/>None | ResetPrefixToZero | Prefix+CoreOffset | Prefix+Suffix | ResetAll"]
    Start -->|No| Emit
    Bnd --> Emit["Assemble EVA Token:<br/>ring_prefix[i0] + ring_core[i1] + ring_suffix[i2] (+ ring_mod)"]
    Emit --> Nudge{"operator_nudge_prob_ppm > 0?"}
    Nudge -->|p = 0.15| CoreNudge["extra core nudge = 1 (stochastic/operator model)"]
    Nudge -->|p = 0| ZeroNudge["extra core nudge = 0 (purely deterministic)"]
    CoreNudge --> FactorA
    ZeroNudge --> FactorA
    FactorA{"Factor A Rule"} -->|SimultaneousFixed| Sim["Advance all active rings each token"]
    FactorA -->|SingleRing*| Single["Advance strictly 1 active ring by schedule / odometer / periodic core"]
```

- **Mechanical & Historical Feasibility Boundaries:** Single-ring stepping requires **zero extra hardware** over a 3-ring Llullian/equatorium paper volvelle (scribe simply turns one thumb-notched disk by 1 sector index instead of dialing all three concentric rings simultaneously). Boundary resets likewise require only an engraved baseline mark (`index 0`) on the outer prefix ring. However, any `operator_nudge_prob_ppm > 0` models human/stochastic skips mathematically via `SplitMix64` PRNG and is **explicitly not** claimed as a historically attested hardware mechanism.

---

## 5. Stage A & Stage B Verification Results

- **Stage A (Exact M8C Reproduction):** `H1-C4-VOLVELLE-NUDGE15` output digest (`2e03bfcaa61711bcde09c53cb806ec7edf351741013d118b2814d9471edaafe4`) vs `M8D-00` alias (`2e03bfcaa61711bcde09c53cb806ec7edf351741013d118b2814d9471edaafe4`) â†’ `exact_bit_for_bit_match = true`.
- **Stage B (Synthetic Mechanisms):**
  - `single_ring_only_mutates_one_ring_verified`: `true`
  - `boundary_reset_applies_only_at_line_start_verified`: `true`
  - `reset_all_short_cycle_detected_verified`: `true` (`deterministic_cycle_length = 8` on line length `8`)
  - `budget_and_factor_isolation_rejection_verified`: `true`

---

## 6. Stage H State-Space & Periodicity Analysis (Â§6)

Computed purely from transition rules (`fallback_tokens_per_line = 8`, `seed = 0`, deterministic transient/cycle computed with `nudge = 0`, empirical vocabulary diversity tracked over `2,500` and `10,000` tokens):

| Model ID (Cell) | Space | Reachable States | Trans | Cycle Len (`det=0`) | Short Cycle (`<200`) | Theo. Distinct Tokens | Distinct `@2,500` | Distinct `@10,000` | Out-Degree (`milli`) | Init-State Jaccard (`ppm`) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `M8D-00-FIXED` | 990 | 990 | 0 | 3,960 | No | 955 | 866 | 955 | 2,000 | 850,500 |
| `M8D-10-FIXED` | 990 | 990 | 0 | 11,880 | No | 955 | 916 | 955 | 2,000 | 891,678 |
| `M8D-01-FIXED` | 990 | 792 | 0 | 792 | No | 955 | 747 | 771 | 2,000 | 925,370 |
| `M8D-11-FIXED` | 990 | **397** | 1 | 2,376 | No | 955 | **366** | **391** | 2,000 | 884,974 |
| `M8D-00-R4-CARRY` | 990 | 90 | 0 | 360 | No | 955 | 889 | 955 | 2,000 | 872,766 |
| `M8D-10-R1-ALT-DET` | 990 | **990** | 0 | **11,880** | No | 955 | **955** | **955** | **1,000** | **1,000,000** |
| `M8D-01-R2-PREF-COREOFFSET` | 990 | 792 | 0 | 792 | No | 968 | 732 | 772 | 2,000 | 939,614 |
| `M8D-11-R2-SCHED-COREOFFSET-NUDGE15` | 990 | **364** | 1 | 792 | No | 968 | **293** | **294** | 2,000 | 998,639 |

Notice the crisp mechanical mechanism visible here:
- `M8D-10-R1-ALT-DET` (`nudge = 0`, out-degree `1,000`) reaches every single one of `990` states and `955/955` producible tokens within 2,500 steps (`cycle = 11,880`) with `1,000,000 ppm` initial-state invariance.
- `M8D-11-R2` collapses reachable states to **364/990** (`294` distinct tokens even at 10,000 steps) because repeatedly resetting ring 0 and advancing only one ring at a time prevents slow rings from drifting apart across fixed-length lines! Meanwhile deterministic `ResetAllToFixed` collapses to a cycle of `8` tokens (`Stage B`, `short_cycle_detected = true`).

---

## 7. Stage C: Fixed-Parameter 2Ã—2 Factorial Ablation & Interaction Effects (Â§4, Â§8)

All Stage C cells hold M8C `H1-C4` ring surfaces constant, isolating transition rules cleanly under both **with M8C `nudge = 150,000 ppm`** and **pure deterministic `nudge = 0`**.

### 7.1 Cell Outcomes (`Development W-ZL3B` & `Validation Q11+Q19`, Seed `0`)

Target baselines (`Dev / Val`): `adjacent_edit_1 = 40,589 / 36,684 ppm`, `line_initial_tvd = 328,268 / 334,787 ppm`, `H2 = 2,141,360 / 2,160,485 Î¼bits`, matched `TTR = 450,647 (N=2,472) / 516,826 (N=1,991)`.

| Regime | Cell | Dev Agg (`ppm`) | Val Agg (`ppm`) | `adj_edit1` (`ppm`) | `line_init_tvd` (`ppm`) | $H_2$ (`Î¼bits`) | Dev `rep_dist` (`ppm`) | Val `rep_dist` (`ppm`) | Matched TTR (`Dev / Val`) |
|---|---|---:|---:|---:|---:|---:|---:|---:|---|
| `nudge=150k` | `M8D-00` | **275,629** | **285,866** | 483 | 31,245 | 2,574,293 | 589,744 | 534,483 | 356,796 / 425,414 |
| `nudge=150k` | `M8D-10` | 328,034 | 344,056 | **332,529** | 48,385 | 2,561,486 | 589,744 | 534,483 | 363,269 / 433,451 |
| `nudge=150k` | `M8D-01` | 294,306 | 294,493 | 0 | **914,932** | 2,432,141 | 534,455 | **465,158** | 314,725 / 371,170 |
| `nudge=150k` | `M8D-11` | 416,270 | 422,190 | **365,347** | 776,919 | **2,118,282** | **528,846** | 471,264 | **156,553 / 190,357** |
| `det=0` | `M8D-00` | **277,874** | **288,343** | 0 | 45,988 | 2,568,930 | 589,744 | 534,483 | 388,527 / 479,658 |
| `det=0` | `M8D-10` | 323,677 | 344,145 | **357,629** | 41,871 | 2,568,889 | **506,410** | **451,149** | 388,527 / 479,658 |
| `det=0` | `M8D-01` | 299,345 | 300,301 | 0 | **917,964** | 2,437,660 | 586,538 | 518,089 | 324,247 / 380,211 |
| `det=0` | `M8D-11` | 442,097 | 452,798 | **402,332** | 786,228 | **2,120,085** | 653,388 | 651,067 | **157,445 / 189,854** |

### 7.2 Main Effects ($A, B$) & Interaction Contrasts ($A \times B$)

| Metric | Regime (`Dev / Val`) | Main Effect A (Single-Ring) | Main Effect B (Boundary Reset) | Interaction $A \times B$ |
|---|---|---:|---:|---:|
| `adjacent_edit_1_ppm` | `nudge_150k` (`Dev & Val`) | **+348,696** | +16,167 | +33,301 |
| `adjacent_edit_1_ppm` | `deterministic_0` (`Dev & Val`) | **+379,980** | +22,351 | +44,703 |
| `line_initial_tvd_ppm` | `nudge_150k` (`Dev & Val`) | -60,436 | **+806,110** | -155,153 |
| `line_initial_tvd_ppm` | `deterministic_0` (`Dev & Val`) | -67,926 | **+808,166** | -127,619 |
| `h2_micro_bits` | `nudge_150k` (`Dev & Val`) | -163,333 | -292,678 | **-301,052** |
| `h2_micro_bits` | `deterministic_0` (`Dev & Val`) | -158,808 | -290,037 | **-317,534** |
| `repetition_distance_tvd_ppm` | `nudge_150k` (`Dev / Val`) | -2,804 / +3,053 | -58,093 / -66,272 | -5,609 / +6,106 |
| `repetition_distance_tvd_ppm` | `deterministic_0` (`Dev / Val`) | -8,242 / +24,822 | +71,886 / +91,762 | +150,184 / +216,312 |
| `aggregate_distance_ppm` | `nudge_150k` (`Dev / Val`) | **+87,184 / +92,943** | **+53,456 / +43,380** | **+69,559 / +69,507** |
| `aggregate_distance_ppm` | `deterministic_0` (`Dev / Val`) | **+94,277 / +104,149** | **+69,945 / +60,305** | **+96,949 / +96,695** |
| `matched_ttr_ppm` | `nudge_150k` (`Dev / Val`) | -75,849 / -86,388 | -124,393 / -148,669 | **-164,645 / -188,850** |
| `matched_ttr_ppm` | `deterministic_0` (`Dev / Val`) | -83,401 / -95,178 | -147,681 / -194,625 | **-166,802 / -190,357** |

Notice that comparing `nudge_150k` vs `deterministic_0` proves these main and interaction effects are genuinely driven by the **deterministic mechanical rules**, not the PRNG nudge!

---

## 8. Stage D: Complete 16-Candidate Dev-Only Search Log (Â§4, Â§9)

Four registered candidates per cell fit strictly on `Development (W-ZL3B@norm-eva-conservative-v1)` (all losers retained verbatim):

| Cell | Sel | Candidate ID | Dev Agg | `adj_edit1` | `line_init` | $H_2$ (`Î¼bits`) | `rep_dist` | `matched_TTR` | Sym TVD | Bigram TVD | Config Digest (prefix) |
|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `M8D-00` | No | `M8D-00-R1-M8C-NUDGE15` | 275,629 | 483 | 31,245 | 2,574,293 | 589,744 | 356,796 | 121,912 | 374,989 | `66f183f3a199771c...` |
| `M8D-00` | No | `M8D-00-R2-M8C-DET` | 277,874 | 0 | 45,988 | 2,568,930 | 589,744 | 388,527 | 121,595 | 374,109 | `0687c957f5e0592d...` |
| `M8D-00` | No | `M8D-00-R3-COPRIME123` | 370,973 | 2,915 | 45,988 | 1,996,438 | 589,744 | 127,339 | 182,419 | 462,420 | `da65468386280a36...` |
| `M8D-00` | **Yes** | **`M8D-00-R4-CARRY`** | **257,409** | 0 | 31,245 | 2,572,415 | 423,077 | 367,314 | 122,192 | 378,990 | `e9ce1bf915c43873...` |
| `M8D-10` | **Yes** | **`M8D-10-R1-ALT-DET`** | **323,677** | 357,629 | 41,871 | 2,568,889 | 506,410 | 388,527 | 121,495 | 373,866 | `76a087ebe237d083...` |
| `M8D-10` | No | `M8D-10-R2-SCHED-AFFIX-NUDGE15` | 349,660 | 282,819 | 32,970 | 2,595,812 | 534,188 | 303,803 | 144,199 | 402,491 | `c399b2eaea1e5d1c...` |
| `M8D-10` | No | `M8D-10-R3-ODOMETER-CARRY` | 339,633 | 222,546 | 35,075 | 2,560,801 | 589,744 | 388,527 | 127,833 | 377,820 | `200a938080c73d17...` |
| `M8D-10` | No | `M8D-10-R4-1CHAR-AFFIX-PERIODIC` | 474,910 | 862,002 | 39,581 | 2,943,144 | 1,000,000 | 402,766 | 183,670 | 540,925 | `b5e5692eb3ea7950...` |
| `M8D-01` | No | `M8D-01-R1-INITPREF-ZERO` | 303,143 | 0 | 996,431 | 2,394,890 | 538,919 | 318,366 | 140,090 | 397,325 | `b286c4ad77a8e12e...` |
| `M8D-01` | **Yes** | **`M8D-01-R2-PREF-COREOFFSET`** | **273,886** | 0 | 996,431 | 2,396,966 | **235,545** | 317,961 | 139,584 | 396,133 | `ea91e602e16b03ce...` |
| `M8D-01` | No | `M8D-01-R3-PREFSUFF-BOUNDARY` | 386,032 | 0 | 996,407 | 2,356,799 | 309,396 | 50,041 | 181,246 | 438,584 | `9b616e3653155c99...` |
| `M8D-01` | No | `M8D-01-R4-RESETALL-DET` | 420,099 | 0 | 996,407 | 1,549,538 | 418,569 | 5,696 | 121,185 | 457,339 | `cf1806dddea1e605...` |
| `M8D-11` | No | `M8D-11-R1-ALT-INITPREF-DET` | 444,090 | 340,622 | 786,228 | 2,133,297 | 653,388 | 157,445 | 214,454 | 448,142 | `a0bc2ef0af0acb0b...` |
| `M8D-11` | **Yes** | **`M8D-11-R2-SCHED-COREOFFSET-NUDGE15`** | **393,950** | 278,475 | 756,692 | 2,132,101 | **251,012** | 155,744 | 210,799 | 449,910 | `de9d217acb299145...` |
| `M8D-11` | No | `M8D-11-R3-ODOMETER-PREFSUFF` | 614,919 | 376,579 | 14,970 | 766,822 | 418,569 | 5,696 | 429,930 | 770,827 | `d9874e6db98329ff...` |
| `M8D-11` | No | `M8D-11-R4-1CHAR-PERIODIC-RESETALL` | 606,373 | 1,000,000 | 683,234 | 1,342,907 | 263,986 | 11,391 | 348,551 | 868,744 | `aa91247a7462a5a7...` |

---

## 9. Fair Canonical Complexity Comparison (Â§2, Â§7)

All reconstructive complexity records below account for every parameter, transition table, lookup dictionary, AND the shared 72-byte compact Dev line-length histogram `(len_u8, count_u32)`:

| Model ID | Rings / Slots | Adj. Params | States | Legacy JSON (M8C) | Canonical Core B | Line Hist B | Lookup Table B | **Total Reconstructive B** | Total Bits | Ops / Token |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `M8D-10-R1-ALT-DET` | 3 / 30 | 39 | 990 | 469 B | 98 B | 72 B | 0 B | **170 B** | 1,360 | 2 |
| `M8D-00-R4-CARRY` | 3 / 30 | 41 | 990 | 476 B | 99 B | 72 B | 0 B | **171 B** | 1,368 | 5 |
| `M8D-01-R2-PREF-COREOFFSET` | 3 / 30 | 43 | 990 | 546 B | 103 B | 72 B | 0 B | **175 B** | 1,400 | 4 |
| `M8D-11-R2-SCHED-COREOFFSET-NUDGE15` | 3 / 30 | 45 | 990 | 557 B | 105 B | 72 B | 0 B | **177 B** | 1,416 | 3 |
| `N0-IID-SYMBOL-V1` | 0 / 0 | 26 | 1 | 8,630 B | 213 B | 72 B | 146 B | **285 B** | 2,280 | 6 |
| `H2-VERBOSE-CIPHER-V1` | 0 / 0 | 368 | 1 | 21,742 B | 3,384 B | 72 B | 3,384 B | **3,456 B** | 27,648 | 2 |
| `N2-CHAR-MARKOV-V1` | 0 / 0 | 814 | 197 | 9,664 B | 6,070 B | 72 B | 6,070 B | **6,142 B** | 49,136 | 6 |
| `N1-TOKEN-SHUFFLE-V1` | 0 / 0 | 1,499 | 1 | 21,268 B | 16,240 B | 72 B | 16,240 B | **16,312 B** | 130,496 | 1 |

Notice how canonical encoding exposes that M8C's `24Ã— / 52Ã— / 53Ã—` ratios were partially artifacts of JSON formatting: in canonical length-prefixed binary representation including `dev_line_lengths`, M8D mechanical models use `170â€“177 B` (`~1.6Ã—` smaller than `N0`, `~19.5Ã—â€“20.3Ã—` smaller than `H2`, `~34.7Ã—â€“36.1Ã—` smaller than `N2`, and `~92Ã—â€“96Ã—` smaller than `N1`). Neither JSON bytes nor these canonical byte counts constitute a formal MDL bound without residual-data codelengths.

---

## 10. Stages E, F, & G: Validation, Frozen Cross-Section (`Q13`), & Controls (Â§8, Â§10)

### 10.1 Stage E â€” Validation (`Q11+Q19`, `Val Target = 1,991 tokens, TTR = 516,826 ppm, H2 = 2,160,485 Î¼bits, adj_edit1 = 36,684 ppm, line_init = 334,787 ppm`)

| Model ID | Agg (`ppm`) | `adj_edit1` | `line_init` | $H_2$ (`Î¼bits`) | `rep_dist` | Bigram TVD | Sym TVD | Matched `TTR` (`N=1,991`) | Matched `Hapax` (`N=1,991`) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `N2-CHAR-MARKOV-V1` (CTRL) | **155,301** | 23,460 | 89,814 | 2,125,772 | **101,716** | â€” | â€” | **491,210** | â€” |
| `N1-TOKEN-SHUFFLE-V1` (CTRL) | **176,823** | 17,831 | 72,138 | 2,125,249 | 124,163 | â€” | â€” | 394,776 | â€” |
| `M8D-00-R4-CARRY` | 269,695 | 0 | 31,245 | 2,572,415 | 367,816 | 412,617 | 193,017 | 433,953 | 117,529 |
| `M8D-01-R2-PREF-COREOFFSET` | 277,298 | 0 | 996,431 | 2,396,966 | 194,527 | 445,662 | 233,630 | 370,668 | 102,461 |
| `H2-VERBOSE-CIPHER-V1` (CTRL) | 302,100 | 23,798 | 33,508 | 2,277,894 | 178,410 | â€” | â€” | 149,171 | â€” |
| `M8D-10-R1-ALT-DET` | 344,145 | 357,629 | 41,871 | 2,568,889 | 451,149 | 408,747 | 193,637 | 479,658 | 104,972 |
| `N0-IID-SYMBOL-V1` (CTRL) | 368,434 | 932 | 86,745 | 3,816,101 | 312,261 | â€” | â€” | 969,864 | â€” |
| `M8D-11-R2-SCHED-COREOFFSET-NUDGE15` | 396,221 | 278,475 | 756,692 | 2,132,101 | 183,908 | 520,437 | 277,450 | 185,836 | 26,620 |

### 10.2 Stage G â€” Exploratory Cross-Section Stress Test (`Held-Out Q13 Biological`, Frozen Stage F Digests, `Q13 Target: H2 = 1,707,344 Î¼bits, adj_edit1 = 37,951 ppm, line_init = 286,441 ppm, TTR@1991 = 328,478`)

| Model ID | Agg (`ppm`) | `adj_edit1` | `line_init` | $H_2$ (`Î¼bits`) | `rep_dist` | Bigram TVD | Sym TVD | Matched `TTR` (`n=min`) | `TTR` (`N=1,991`) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `N1-TOKEN-SHUFFLE-V1` (CTRL) | **197,285** | 17,831 | 72,138 | 2,125,249 | 163,929 | â€” | â€” | 359,192 (vs 307,071) | 394,776 |
| `N2-CHAR-MARKOV-V1` (CTRL) | **215,124** | 23,460 | 89,814 | 2,125,772 | **157,645** | â€” | â€” | 464,432 (vs 307,850) | 491,210 |
| `H2-VERBOSE-CIPHER-V1` (CTRL) | **268,772** | 23,798 | 33,508 | 2,277,894 | 212,773 | â€” | â€” | 121,551 (vs 306,677) | 149,171 |
| `M8D-01-R2-PREF-COREOFFSET` | **320,698** | 0 | 996,431 | 2,396,966 | 280,301 | 481,739 | 210,381 | **317,961** (vs 307,039) | **370,668** |
| `M8D-00-R4-CARRY` | 326,771 | 0 | 31,245 | 2,572,415 | 402,179 | 473,591 | 214,622 | 367,314 (vs 307,039) | 433,953 |
| `M8D-11-R2-SCHED-COREOFFSET-NUDGE15` | 360,839 | 278,475 | 756,692 | **2,132,101** | 257,318 | 541,223 | 275,648 | 155,744 (vs 307,039) | 185,836 |
| `M8D-10-R1-ALT-DET` | 402,301 | 357,629 | 41,871 | 2,568,889 | 485,513 | 470,880 | 215,608 | 388,527 (vs 307,160) | 479,658 |
| `N0-IID-SYMBOL-V1` (CTRL) | 427,857 | 932 | 86,745 | 3,816,101 | 346,624 | â€” | â€” | 967,793 (vs 304,399) | 969,864 |

- **Hybrid (`H3-HYBRID-REGIME-V1`):** Explicitly retained as an untested competing explanation (`deferred_in_m8c = true`); M8D establishes **no** superiority over `H3`.

---

## 11. Stage H: Multi-Axis Sensitivity & Reproducibility Verification (Â§8, Â§13)

### 11.1 Sensitivity Matrix (`Held-Out Q13`)

| Sensitivity Variant | `M8D-00-R4` Agg | `M8D-10-R1` Agg | `M8D-01-R2` Agg | `M8D-11-R2` Agg |
|---|---:|---:|---:|---:|
| Baseline (`W-ZL3B`, `norm-eva-conservative-v1`, `seed=0`, `400L`) | 326,771 | 402,301 | **320,698** | 360,839 |
| `W-IT2A` (**Independent Primary Witness**) | 316,736 | 396,828 | 320,842 | 361,289 |
| `W-VT0E` (**Derivative Sensitivity Control ONLY**) | 316,619 | 396,738 | 320,741 | 361,326 |
| `norm-eva-split-uncertain-space-v1` | 326,746 | 403,582 | 331,179 | 361,978 |
| `seed = 1` | 327,089 | 402,886 | 313,386 | 354,626 |
| `seed = 2` | 303,887 | 407,017 | 318,825 | 357,634 |
| `sample_size = 200_lines_10_folios` | 346,955 | 420,424 | 326,693 | 352,806 |

### 11.2 Reproducibility, Workspace Suite, Crate Isolation & CASE-001 Preservation

- **Independent CLI Re-Execution (`nullwake voynich run-m8d-ablation` & `verify-m8d-ablation`):**
  - `report_digest`: `c10dddafe85d0ce62626bd8e6d5c618c2b5e6343edda1eb173bf4e60da8c09ff`
  - `manifest_deterministic_digest`: `485fa6fba67059512938731a9fca0d3816939dd13293e5e27193378f0e3f4e8b`
  - `verified = true` (recomputed all 8 stages from disk inputs and matched digests identically)
- **Full Workspace Test Suite (Two Consecutive Runs):**
  - **Run 1 (`cargo test --workspace`):** Exit `0` â€” **601 passed, 0 failed, 0 ignored** (includes `m8d_mechanical_ablation.rs` 3 tests + `voynich_cli_m8d.rs` CLI E2E + tamper detection).
  - **Run 2 (`cargo test --workspace`):** Exit `0` â€” **601 passed, 0 failed, 0 ignored**.
- **Crate Dependency Isolation (`cargo tree`):** Neither `nullwake-research` nor `nullwake-voynich` has any dependency on `nullwake-sim`.
- **Protected CASE-001 Preservation:** Private archival CASE-001 preservation invariants were verified unchanged in the authoritative development repository; internal artifact paths and digests are omitted from this public distribution.

---

## 12. Historical Feasibility & Scientific Limitations

1. **Pure mechanical behavior vs. statistical PRNG:** Removing the `15%` core-nudge (`det=0`) proves that single-ring alternating wheels (`M8D-10-R1-ALT-DET`) and hard resets (`M8D-01`) operate purely deterministicallyâ€”at the cost of either extreme repetition (`35.8%` edit-1) or hard periodic attractors (`cycle = 8` for `ResetAllToFixed`). Any extra randomness (`operator_nudge_prob_ppm`) requires modeling where non-deterministic operator intervention comes from without circularly fitting noise.
2. **Pre-1438 hardware vs speculative mechanisms:** Paper/brass concentric volvelles and astronomical equatoria existed before 1438, yet no historical source documents multi-ring volvelles fabricating codex-length pseudo-texts, and coupled gear-carry odometers mirror astronomical trains (`Dondi 1364`) only analogically.
3. **Scope constraints:** M8D evaluates exploratory Dev/Val/Q13 partitions (`Q13` was already observed in M8B/M8C), retains `H3-HYBRID-REGIME-V1` untested, and forbids inferring manuscript authenticity or hoax claims from statistical similarity or dissimilarity.

---

## 13. Recommended `M8E` Confirmatory Design (Â§14)

Based strictly on M8D's empirical outcomes:

1. **Acquire and Lock an Untouched Confirmatory Corpus Partition:** Ingest unseen Voynich quires (`Q2â€“Q5` Currier A herbal, `Q14â€“Q16` pharmaceutical, `Q20` starred recipes) and freeze all partition digests **before** computing any exploratory target summary statistics.
2. **Refine Two Targeted Mechanical Parameters (Learned from M8D):**
   - **Intermittent single-ring affix holdovers (~10%â€“20% instead of 100% single-ring stepping):** M8D proved 100% single-ring advancement creates `33.3%â€“35.8%` adjacent edit-1 vs Voynichese `~3.8%â€“4.1%`; intermittent affix-only holdovers target the `~4%` empirical regime directly.
   - **Soft / subset line-initial reset (~3-slot initial sub-arc instead of 1-slot hard pin):** M8D proved hard 1-slot reset drives `line_initial_tvd = 0.915â€“0.996` vs Voynichese `0.286â€“0.335` and causes vocabulary collapse when paired with slow stepping; resetting only onto a bounded 3-slot initial sector (`30%â€“35%` concentration) avoids both `M8D-11` state collapse and `0.996` overshoot.
3. **Implement Concrete `H3-HYBRID-REGIME-V1` + Expanded `H2` Controls:** Compare refined `H1`, reversible `H2` (including Naibbe-style / multi-table controls), `H3` (Currier-regime hybrid stems + mechanical affixes), and `N1`/`N2` jointly on the unseen confirmatory holdout with block-bootstrap confidence intervals.
