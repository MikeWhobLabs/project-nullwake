# M8E-A: Independent Evaluation Protocol and Model Freeze

**Milestone:** M8E-A (Preparation and Model Freeze — **STOP** before external corpus administration and M8E-B)  
**Case:** `CASE-002-VOYNICH`  
**Prior Milestone Finalization:** M8D.1 committed locally at `8b093a134eedb498cb6e4c40d53f54a2473f5a65` (`feat(nullwake): evaluate intermittent mechanical transition schedules (M8D.1)`), locked experiment digest `550ba8b5fa948d1fd6241354fde9114af6a866c45744bbcb1e54e5990e0a90d5`, unpushed.  
**M8E-A Package Status:** Self-contained evaluator package written under [`cases/CASE-002-VOYNICH/m8e_evaluator_package/`](../../cases/CASE-002-VOYNICH/m8e_evaluator_package/); verified on synthetic infrastructure fixture only. Zero unexamined historical Voynich folios acquired, inspected, or evaluated.

---

## 1. Frozen Evaluator Package & Artifact Digests (§2, §9)

All artifacts below were generated cleanly from committed M8B Development (`42f`: `Q1, Q6, Q17`) and Pliny *Naturalis Historia* Book 20 metadata with zero test-fixture shortcuts or held-out leakage:

| Artifact | Path | Role | SHA-256 Digest |
|---|---|---|---|
| Frozen 9-model self-contained bundle | `frozen_model_package.json` *(excluded from `v0.1.0` pending clearance; see `DATA_PROVENANCE.md`)* | Exact parameters, ring inventories, `N1` token multiset, `N2` trigram tables, `H2` cipher table, Pliny raw excerpt (`23,704` B), shared Dev line lengths | `17f535f7af9bc8f4fa1b4965621882d00aa58355bd51ee4d124a6e76c7b412f8` |
| Evidence exposure audit | [`evidence_exposure_inventory.json`](../../cases/CASE-002-VOYNICH/m8e_evaluator_package/evidence_exposure_inventory.json) | Machine-enforced exclusion list (`80` folios, `6` quires) & source/statistic provenance disclosure | `b01633b6b341a9a04064a6d9851b98e5f9525e613e94e8c2078436c10b2959bb` |
| Pre-corpus locked evaluation protocol | [`exp_m8e_independent_eval_v1.locked.json`](../../cases/CASE-002-VOYNICH/m8e_evaluator_package/exp_m8e_independent_eval_v1.locked.json) | Preregistered Q1/Q2 criteria, unaltered M8C metric definitions/weights, seeds `{0,1,2}`, `2,000`-replicate bootstrap config (`Exploratory` template until bound via `bind-m8e-spec`) | `38f585ed67184b6617ee88d0f8036047923f0b7e3962b46d4714311504cd45fb` |
| Synthetic infrastructure spec | [`exp_m8e_synth_val_v1.locked.json`](../../cases/CASE-002-VOYNICH/m8e_evaluator_package/synthetic_fixture/exp_m8e_synth_val_v1.locked.json) | Bound `InfrastructureValidationFixture` spec over non-historical synthetic folios `f900r`, `f901r..f903v` | `21a276f77a48bf90e7eaa1012fe837aae61a01a83a4bbd936af0c13e558ec4e9` |

---

## 2. Frozen Model Suite & Selection Rationale (§2)

All nine frozen models match their exact M8C / M8D / M8D.1 SHA-256 digests (`0` parameter tuning or complexity expansion permitted after M8D.1):

| Model ID | Role | Hypothesis Family | Stochastic? | Frozen SHA-256 Digest |
|---|---|---|---|---|
| **`M8D1-C1-A125-BPER4`** | **Primary Mechanical Candidate** | `H1-M8D1-C` (Deterministic) | **No** (`false`) | `4ba1b83b58e659fc369cc578bf7f2a9034cc63fea9fc1b8970b60a84985a2591` |
| `H1-C4-VOLVELLE-NUDGE15` | Secondary Mechanical Comparator (Original M8C) | `H1-M8C` | Yes (`true`) | `d88c577f7b551ef223f1ecee805c7e6bbe1ed2addf169a6b7d1e9055e2bb1ee0` |
| `M8D-00-R4-CARRY` | Secondary Mechanical Comparator (Best M8D Val) | `H1-M8D-00` | Yes (`true`) | `e9ce1bf915c438730314291e12719cec157680efb11841a260cd813844d8e8c8` |
| `M8D-01-R2-PREF-COREOFFSET` | Secondary Mechanical Comparator (Best M8D Modified / Q13) | `H1-M8D-01` | Yes (`true`) | `ea91e602e16b03cea579bffa3597f501beb922525e30dbc14b1d9c96a233e8e3` |
| **`M8D1-A-STOCH-125`** | **Segregated Stochastic Mechanical Comparator** | `H1-M8D1-STOCHASTIC` | **Yes** (`true`) | `549bc1b453655bf70f339af1c832ec20969f4ec09a89499952332ed4023d51c7` |
| `N0-IID-SYMBOL-V1` | Comparative Control (Null N0 Unigram + Length) | `N0` | Yes (`true`) | `278d68285170b3806531fb2391658f7a67a1926cc0291f69d172be76a6237461` |
| `N1-TOKEN-SHUFFLE-V1` | Comparative Control (Null N1 Dev Token Multiset) | `N1` | Yes (`true`) | `f414cdd87a96fc5e6ebd4c4e5ec2f0fa200617e2a2f3f6908c53e5001bbb8793` |
| `N2-CHAR-MARKOV-V1` | Comparative Control (Statistical N2 Order-2 Markov) | `N2` | Yes (`true`) | `b2a16675d9cd8ab352a9aae0c4ef1ad772239ee7cca8aacbd6d934fed24a9262` |
| `H2-VERBOSE-CIPHER-V1` | Comparative Control (H2 Reversible Pliny NH 20 Cipher) | `H2` | Yes (`true`) | `0d69472969b659f16bb686beeeeb78e34bac688bce8bd5bd322d7767d7b20c38` |
| `H3-HYBRID-DEFERRED-V1` | Deferred Hybrid Specification (disclosed scope gap) | `H3` | — | Deferred (`H3DeferredSpec::default_m8c`) |

### Rationale for Freezing Deterministic `M8D1-C1-A125-BPER4` Over Stochastic `M8D1-A-STOCH-125`

During M8D.1 Validation (`Q11, Q19`), `M8D1-A-STOCH-125` obtained a slightly lower aggregate distance (`243,633 ppm`) than deterministic `M8D1-C1-A125-BPER4` (`244,061 ppm`, a `428 ppm` difference). `M8D1-C1-A125-BPER4` is nevertheless frozen as the sole primary deterministic mechanical finalist for four reasons documented prior to M8E:
1. **Preregistered deterministic separation:** M8D.1 preregistered strict deterministic state-transition schedules without per-token PRNG calls; treating software PRNG coin-flips (`12.5%` Bernoulli draws) as historical mechanics requires unattested external randomizing hardware (e.g., dice or lots per token).
2. **State-space accountability:** `M8D1-C1-A125-BPER4` achieves `990/990` mathematically reachable ring states (`cycle = 9,504`, `968/968` tokens generated over `10,000` steps), whereas stochastic transitions have no finite deterministic state graph and can only report finite sample coverage.
3. **Line-initial boundary structure:** `M8D1-C1-A125-BPER4` preserves boundary modulation (`line_initial_tvd = 249,446 ppm` on Val/Q13) whereas `M8D1-A-STOCH-125` drops to `79,889 ppm` (failing to address one of M8C's three targeted shortcomings).
4. **Exploratory cross-section rank:** On M8D.1 `Q13`, deterministic `M8D1-C1-A125-BPER4` outperformed `M8D1-A-STOCH-125` (`290,570` vs `293,753 ppm`). `M8D1-A-STOCH-125` remains inside the frozen package under explicit `is_stochastic = true` segregation.

---

## 3. Research Questions & Locked Evaluation Protocol (§3, §4, §7)

All M8C–M8D.1 10-dimension metrics and weights are frozen unaltered (`normalization_profile = "norm-eva-conservative-v1"`, primary seed `0`, sensitivity seeds `{1, 2}`, matched output line budget `target_lines = heldout_lines.max(200)` with shared Development line-length distribution, `bootstrap_replicates = 2,000`, `warn_threshold = 6` quires).

### Research Questions

- **Q1 (Mechanism Generalization):** On previously unexamined complete quires evaluated cleanly via a single primary independent witness, does `M8D1-C1-A125-BPER4` reduce aggregate statistical discrepancy and improve targeted adjacent edit-distance-1 / line-initial TVD compared against M8C (`H1-C4-VOLVELLE-NUDGE15`) and M8D (`M8D-00-R4-CARRY`, `M8D-01-R2-PREF-COREOFFSET`)?
  - *Failure / limitation rule:* An improvement on Q1 establishes intra-family generalization only; it **never** establishes historical authenticity or outperforms higher-complexity controls by itself.
- **Q2 (Comparative Explanatory Performance):** How does `M8D1-C1-A125-BPER4` compare under identical evaluation conditions against `N0-IID-SYMBOL-V1`, `N1-TOKEN-SHUFFLE-V1`, `N2-CHAR-MARKOV-V1`, `H2-VERBOSE-CIPHER-V1`, and segregated `M8D1-A-STOCH-125`?
  - *Conservatism rule:* Outcome remains strictly guarded (`OutcomeClassification::Inconclusive` or `InsufficientEvidence` unless genuine independent-quire criteria are met; statistical similarity never establishes historical causation; H3 remains deferred).

### Locked 10-Dimension Discrepancy Metric Weights (`m8e_eval.rs`)

Aggregate discrepancy is the unweighted mean (`sum / 10`, in `ppm`) of 10 normalized discrepancy components identical to M8C–M8D.1:
1. Symbol frequency TVD (`ppm`)
2. $|H_1(\text{model}) - H_1(\text{target})|$ scaled by `4,500,000 μbits`
3. $|H_2(\text{model}) - H_2(\text{target})|$ scaled by `4,500,000 μbits`
4. Token-length histogram TVD (`ppm`)
5. Mean token-length absolute difference scaled by `3,000 milli-chars`
6. Adjacent token edit-distance-1 rate difference scaled by `250,000 ppm`
7. Line-initial symbol TVD (`ppm`)
8. Mean within-token glyph-position TVD (`ppm`)
9. Character bigram TVD (`ppm`)
10. Character trigram TVD (`ppm`)

Matched-size vocabulary metrics (`matched_ttr_ppm`, `matched_hapax_ppm`, common token sample count `n_min = min(model_tokens, target_tokens)`) are computed and reported alongside repetition-distance TVD and cross-folio Jaccard behavior.

---

## 4. Complete Evidence Exposure Audit (§5)

Nullwake treats no publicly published Voynich manuscript transcription as strictly "blind" in a cryptographic sense. Instead, M8E establishes **independently administered, previously unused evaluation material** backed by a machine-checked exclusion manifest ([`evidence_exposure_inventory.json`](../../cases/CASE-002-VOYNICH/m8e_evaluator_package/evidence_exposure_inventory.json)):

- **Excluded Quires (6):** `Q1`, `Q6`, `Q11`, `Q13`, `Q17`, `Q19`
- **Excluded Folios (80 total; strict superset of the 6 M7B/M7D fixture folios `f1r, f1v, f2r, f2v, f75r, f76r`):**
  - `Q1` (16f): `f1r..f8v`
  - `Q6` (16f): `f41r..f48v`
  - `Q11` (8f): `f71r, f71v, f72r1, f72r2, f72r3, f72v1, f72v2, f72v3`
  - `Q13` (20f): `f75r..f84v` *(previously examined exploratory stress-test — permanently disqualified from confirmatory M8E evaluation)*
  - `Q17` (10f): `f93r, f93v, f94r, f94v, f95r1, f95r2, f95v1, f95v2, f96r, f96v`
  - `Q19` (10f): `f99r, f99v, f100r, f100v, f101r, f101v, f102r1, f102r2, f102v1, f102v2`
- **Downloaded Sources & Raw Files:** `SRC-BEINECKE-MS408`, `SRC-VOYNICHNU-ZL3B-M8B`, `SRC-VOYNICHNU-IT2A-M8B`, `SRC-VOYNICHNU-VT0E-M8B`, `SRC-VOYNICHNU-CD2A-M8B`, plus M7B/M8B IVTFF excerpts and `pliny_nh20_latin_excerpt.txt` *(excluded from `v0.1.0` pending clearance; see `DATA_PROVENANCE.md`, `23,704` B, `SHA-256 = 8b77da9b09fca7e645ad74ec65fbd674c35dc996d2ca37b63f4310dc7ff61884`)*.
- **Inspected Witnesses & Statistics:** Witnesses `W-ZL3B` (primary ZL3b), `W-IT2A` (Takahashi primary), `W-VT0E` (derivative sensitivity control), `W-CD2A` (currier/derivative overlap); Development (`42f`) glyph/prefix/core/suffix/line-length/Markov statistics; Validation (`18f`) model selection metrics; and Q13 (`20f`) exploratory metrics (`H2 = 1,707,344 μbits`, `edit1 = 3.795%`, `TTR@1991 = 0.328`).
- **Disclosed Published Priors:** Currier (1976) A/B classification, EVA alphabet conventions, Gaskell & Bowern (2022) Naibbe cipher, Timm & Schinner (2020) self-citation / edit-1 patterns, Funke rotating-wheel proposal.

---

## 5. External Corpus Selection & Statistical Analysis Plan (§6, §7)

1. **Eligibility Thresholds (enforced by `check_m8e_corpus_eligibility`):**
   - At least **`60` previously unexamined folios** (`M8E_MIN_FOLIOS = 60`) in the `HeldOut` partition.
   - At least **`3` complete previously unexamined quires** (`M8E_MIN_QUIRES = 3`), each strictly disjoint from `{Q1, Q6, Q11, Q13, Q17, Q19}` and the 80 excluded folios.
   - Group-aware enforcement of **Folio** and **Quire** integrity (complete quires rather than cherry-picked folios; no folio split across roles or witnesses).
   - Valid `norm-eva-conservative-v1` normalization compatibility and valid `Primary` independent witness attribution (derivative witnesses may ONLY run in auxiliary sensitivity rows and are never counted toward sample size or paired statistics).
2. **Paired Evaluation & Resampling:**
   - Computes per-folio, per-quire, and per-classification (`section|currier|hand`) discrepancies alongside aggregate `HeldOut` comparisons.
   - Executes **2,000-replicate cluster bootstrap** (`M8E_DEFAULT_BOOTSTRAP_REPLICATES = 2000`) over both folios and quires for every Q1 and Q2 paired comparison (`left_model - right_model` on aggregate discrepancy and primary sub-metrics).
   - **Small-Cluster Warning:** Whenever quire cluster count `k < 6` (`warn_threshold = 6`), the report emits an explicit `descriptive_only_warning` clarifying that quire-level bootstrap intervals are **descriptive summaries only** and must not be reported as inferential significance (extra bootstrap draws do not manufacture independent manuscript samples).
3. **Sensitivity Suite:** Automatically evaluates sensitivity across alternate witness (if present in catalog, tagged with its lineage classification), normalization (`norm-eva-split-uncertain-space-v1`), and deterministic random seeds `{1, 2}`.

---

## 6. Canonical Generator-Representation Complexity Audit (§8)

Confirming M8D.1's `170 B` claim transparently across all 9 frozen models (**descriptive representation audit only — explicitly NOT formal MDL** because residual data coding costs and shared conditional line-length generation inputs are not jointly minimized):

| Model ID | Stochastic? | Core Mechanism (B) | Explicit Init State (B) | Shared Dev Hist (B) | Shared Seed (B) | Total Model + Shared (B) | External Pliny Data (B) | Total incl. External (B) | Learned Params |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **`M8D1-C1-A125-BPER4`** | No | `98` | `3` | `72` | `8` | **`181`** (`170` in M8D.1*) | `0` | `181` | `43` |
| `M8D1-A-STOCH-125` | Yes | `95` | `3` | `72` | `8` | `178` (`167` in M8D.1*) | `0` | `178` | `42` |
| `H1-C4-VOLVELLE-NUDGE15` | Yes | `99` | `3` | `72` | `8` | `182` | `0` | `182` | `41` |
| `M8D-00-R4-CARRY` | Yes | `99` | `3` | `72` | `8` | `182` | `0` | `182` | `41` |
| `M8D-01-R2-PREF-COREOFFSET` | Yes | `103` | `3` | `72` | `8` | `186` | `0` | `186` | `43` |
| `N0-IID-SYMBOL-V1` | Yes | `213` | `0` | `72` | `8` | `293` | `0` | `293` | `26` |
| `N1-TOKEN-SHUFFLE-V1` | Yes | `16,240` | `0` | `72` | `8` | `16,320` | `0` | `16,320` | `1,499` |
| `N2-CHAR-MARKOV-V1` | Yes | `6,070` | `0` | `72` | `8` | `6,150` | `0` | `6,150` | `814` |
| `H2-VERBOSE-CIPHER-V1` | Yes | `3,384` | `0` | `72` | `8` | `3,464` | **`23,704`** | **`27,168`** | `328` |

*\*Note:* M8D.1 reported `170 B` for `M8D1-C1-A125-BPER4` equals `98 B` (model-specific wheel/schedule core) + `72 B` (shared Development line-length histogram), omitting the `3 B` initial ring alignment `[i0, i1, i2]` and `8 B` shared PRNG seed used identically across all models (`181 B` total reconstructive). `H2-VERBOSE-CIPHER-V1` separates its `3,384 B` homophonic table cleanly from the external `23,704 B` Pliny Book 20 Latin input text (`27,168 B` combined).

---

## 7. Synthetic Fixture Validation & Reproducibility Verification (§9, §10)

The complete evaluator workflow (`check-m8e-corpus` → `run-m8e-eval` → `verify-m8e-eval`) was validated on a purely non-historical synthetic fixture (`f900r`, `f901r..f903v` across `SYNTH-Q1..Q3`, witness `W-SYNTH-P1` vs `W-SYNTH-P2`) opted in explicitly with `--allow-synthetic-fixture`:

- **CLI Execution (`nullwake voynich run-m8e-eval --allow-synthetic-fixture` & `verify-m8e-eval`):**
  - `mode = InfrastructureValidationFixture`, `outcome = InsufficientEvidence`, `folios = 6`, `quires = 3`
  - `report_digest`: `3b11e9f259976be3fdc49b5e3686e4dbf9996c5358d14ec538b7ce9ad89e8e82`
  - `manifest_deterministic_digest`: `1ee27f579e2d609e8830a88d6afc275cac8322ee6ad4facd25a00b813800f8f4`
  - `verify-m8e-eval`: `OK verified=true` (re-executed cleanly from scratch and matched bit-for-bit across distinct timestamps)
- **Synthetic Bootstrap & Tamper Checks (`crates/nullwake-voynich/tests/m8e_package_and_synthetic.rs` & `crates/nullwake/tests/voynich_cli_m8e.rs`):**
  - Rejection of exposed M8B 80-folio corpus verified.
  - Rejection of synthetic `< 60`-folio corpus without `--allow-synthetic-fixture` verified.
  - Rejection of modified frozen model parameters, unbound non-synthetic `Exploratory` specs, and forged `M8eEvaluationReport` JSON outputs verified.
- **Full Workspace Dual Test Execution (`cargo test --workspace` run twice consecutively):**
  - `Run 1`: `50` suites, **`609 passed, 0 failed, 0 ignored`**, exit `0`.
  - `Run 2`: `50` suites, **`609 passed, 0 failed, 0 ignored`**, exit `0`.
- **CASE-001 Preservation:** Private archival CASE-001 preservation invariants were verified unchanged in the authoritative development repository; internal artifact paths and digests are omitted from this public distribution.
- **Crate Isolation (`cargo tree`):** `0` dependencies on `nullwake-sim` in either `nullwake-research` or `nullwake-voynich`.

---

## 8. Disclosed Scientific Limitations & M8E-B Prerequisites (§10)

1. **Public Manuscript Material Is Not Cryptographically Blind:** Third-party administration ensures the Nullwake codebase and M8D.1 model freeze never inspected the M8E-B folios, even though Voynich transcriptions exist in public literature.
2. **Low-Quire Sample Power:** Unless an external corpus supplies enough unseen complete quires (`k >= 6` ideal, minimum `k >= 3`), quire-cluster bootstrap intervals are descriptive only (`descriptive_only_warning` emitted automatically).
3. **Deferred H3 & Shared Dev Line-Length Conditioning:** `H3` mixed models remain deferred and unbenchmarked; M8E generation conditions on the frozen Development line-length distribution rather than predicting manuscript layout.
4. **Halt Point:** Execution stops cleanly at **M8E-A**. Real M8E-B requires external corpus selection, `bind-m8e-spec`, and explicit authorization.
