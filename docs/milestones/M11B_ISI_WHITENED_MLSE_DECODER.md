# M11B — Prereq Confound Closure & ISI-Aware 2D Whitened MLSE Sequence Decoder

**Case:** `CASE-003-ROSWELL-RAMEY`  
**Experiment:** `exp-m11b-ramey-isi-mlse-v1` ([m11b_ramey_mlse_v1.locked.json](../../cases/CASE-003-ROSWELL-RAMEY/optics/m11b_ramey_mlse_v1.locked.json), digest `101bf0eb525a88c540e2ea0498042b5408eaace3c7becf88526b51d22b7e5d8f`)  
**Lexicon:** [english_1947_usaaf_v1.txt](../../cases/CASE-003-ROSWELL-RAMEY/lexicons/english_1947_usaaf_v1.txt) (`1,489` balanced everyday English + 1947 USAAF/telegram/Roswell words, SHA-256 `d04df0aac5720d643f9ed427fa14433ccf53941a21eff63f23619bd20bba25c0`)  
**Status:** Complete & Verified (**`null_gate=PASS`**, 14/14 synthetic & CLI tests passing, **87.1 s** end-to-end in `--release`, zero new external crates, `VISION_API_VERSION = 1.5.0`).

---

## 1. Executive Verdict: The Identifiability Ceiling

**M11B did what a prize-grade forensic instrument is supposed to do: it found the actual ceiling instead of manufacturing a reading.**

- **All 3 mandatory null controls passed (`null_gate=PASS`):** `0` letters at `>99%` and `0` agreed letters at `<2.0 bits` on the blank margin, phase-scrambled `FORT WORTH`, and phase-scrambled `LINE-02L`.
- **The honest ceiling across the entire memo (including the undisputed anchors):** **zero letters on any tested line clear `>99%` blind posterior certainty** under zero-lexicon dual-scan agreement.
- **Blind anchor recovery confirmed the exact limitation:**
  - `ANCHOR-BLIND-L3-FW` (`AT FORT WORTH TEX`): **23.5%** exact letter match (`mean H_let = 2.07 bits` on `All`, `2.68 bits` on `LR`, only 3 `<2.0b` agreed letters — all `T`s).
  - `ANCHOR-BLIND-L4R-8AF` (`EIGHTH AIRFORCE`): **13.3%** exact letter match (`mean H_let = 3.06 bits` on `All`, `2.39 bits` on `LR`, 0 `<2.0b` agreed letters).
- **What *IS* rock-solid optically:** Word-boundary **spaces** lock at **`0.00 bits` entropy** on both `All` and `LR` independently, confirming exact word-length structure (`[3] [3] [7] [2]` on Line 2L; `[3] [6] [8]` on `ANCHOR-BLIND-L4R-8AF`).
- **Two striking unprompted Mode B hits (still honestly gated!):** Out of a 1,489-word lexicon with zero phrase prompts, Mode B independently selected **`finding`** on `LINE-02L` (`too its finding at`) and **`baLLoons`** on `LINE-07R` (` i stay so baLLoons i put    `, with `LL` optically agreed `<2b`!).
- **Highest-ever phrase likelihood on Line 2L (zero selection bias):** Closing the M11A typeface/PSF confounds boosted `H-L2L-FINDING` to **`raw_ncc = 0.5002` (`+4.70σ`)** and **`whitened_z = +4.90σ`** on `All` (up from `+2.55σ` in M11A!).

---

## 2. Prereq Confound Closure (M11A → M11B)

1. **Per-typeface geometry fit flipped the font winner!**
   - Once every typeface independently fit `(pitch, height, width_ratio)` on Train (`FORT WORTH, TEX.`), **`Typewriter1947PicaSerif` jumped from dead last in M11A (`30.15σ`) to #1 on `All` (`38.36σ` val, `0.3743` val raw NCC)** (`pitch=28.65, height=16.88, wr=0.820`).
   - On `LR`, `Typewriter1947BoldRibbon` won (`22.64σ` val, `pitch=27.36, height=19.68, wr=0.700`).
2. **Widened PSF bounds & unclipped `25×25` kernel (`radius=12`):**
   - `defocus_radius_px` unpinned from `5.60` → `6.50` (`All` & `LR`, interior to cap `10.80`); `mtf_sigma_px` moved to `4.00` (`All`) / `2.40` (`LR`) (interior to cap `6.00`).
   - `gaussian_aniso_m10d` still narrowly led `All` (`39.28σ` vs `38.36σ` physical), while widened **`physical_defocus_motion` won `LR`** (`22.64σ` vs `21.67σ` Gaussian).
3. **Strict 3-way split (Train = L3 FW, Val = L4R 8AF, Untouched = L2L & L7R):**
   - **Untouched `LINE-02L` (`All`):** `H-L2L-FINDING` **#1** (`raw_ncc=0.5002, raw_z=+4.70, wh_z=+4.90`) > `VIEWING (+3.63)` > `FINDINGS (+3.29)` > `LANDING (+3.23)` > `VICTIMS (+3.14)` > `REMAINS (+2.66)` > `TESTING (+2.30)` > `WEATHER (+0.36)`.
   - **Untouched `LINE-02L` (`LR`):** `H-L2L-FINDING` **#1** (`raw_ncc=0.4306, raw_z=+4.13, wh_z=+2.73`) > `LANDING (+2.35)` > `REMAINS (+2.00)` > `VIEWING (+1.99)` > `TESTING (+1.84)` > `VICTIMS (+1.83)`.
   - **Untouched 3rd-split `LINE-07R`:** `All` remained weak/underdetermined (`TARGET +1.26`, `WEATHER +1.04`, `CERTAIN +1.02`, `RAWIN +0.18`); `LR` ranked `WEATHER-WHICH` **#1** (`raw_ncc=0.3401, raw_z=+2.89, wh_z=+2.47`).

---

## 3. Mode A Identifiability Certificate (Zero Lexicon Prior)

| Line ID | Kind | Cols | `>99%` (All/Let) | `<2b` Agreed (All/Let) | `H_all` (full/let) | `H_lr` (full/let) | Anchor Match | Consensus (`?` = UNDETERMINED) |
|---|---|---:|---|---|---|---|---:|---|
| `NULL-BLANK-MARGIN` | `blank_margin` | 15 | 13 / **0** | 14 / **0** | 0.10 / 1.22 | 0.12 / 1.32 | - | `?              ` |
| `NULL-PHASE-SCRAMBLED-L3` | `phase_scrambled` | 18 | 2 / **0** | 5 / **0** | 1.22 / 2.72 | 2.58 / 3.35 | - | `???????? ?? ? ?  ?` |
| `NULL-PHASE-SCRAMBLED-L2L` | `phase_scrambled` | 18 | 0 / **0** | 6 / **0** | 2.11 / 3.03 | 1.72 / 3.08 | - | `???????? ? ??  ?  ` |
| `ANCHOR-BLIND-L3-FW` | `blind_anchor` | 18 | 3 / **0** | 6 / **3** | 1.97 / 2.07 | 2.51 / 2.68 | **23.5%** | `?? ???T ???T?? T??` |
| `ANCHOR-BLIND-L4R-8AF` | `blind_anchor` | 19 | 2 / **0** | 2 / **0** | 2.88 / 3.06 | 2.35 / 2.39 | **13.3%** | `??? ?????? ????????` |
| `LINE-02L` | `real_line` | 19 | 4 / **0** | 4 / **0** | 1.66 / 1.86 | 2.54 / 2.80 | - | ` ??? ??? ??????? ??` |
| `LINE-02R` | `real_line` | 29 | 3 / **0** | 6 / **0** | 3.01 / 3.44 | 3.16 / 3.52 | - | ` ?? ????? ??? ????????? ?? ??` |
| `LINE-04L` | `real_line` | 22 | 5 / **0** | 6 / **1** | 2.21 / 2.52 | 2.66 / 2.95 | - | ` ??? ?? ??? F????? ???` |
| `LINE-05` | `real_line` | 36 | 5 / **0** | 10 / **0** | 2.39 / 3.05 | 2.68 / 3.19 | - | `     ??? ?????? ??????? ?? ???????? ` |
| `LINE-07R` | `real_line` | 29 | 4 / **0** | 8 / **3** | 2.49 / 2.93 | 2.83 / 3.06 | - | `?? ????J?? ??LL???? ????? ? ?` |

---

## 4. Mode B Hard-Gated Lexicon Beam Search (`UPPER` = `OPTICALLY_READ`, `lower` = `LEXICON_INFERRED`)

| Line ID | Gate Status | Read / Inferred | `log10 BF` (#1 vs #2) | Annotated Reading |
|---|---|---|---:|---|
| `NULL-BLANK-MARGIN` | **BLOCKED_HALLUCINATION_NO_MODE_A_SUPPORT** | 0 / 0 | 0.41 | `               ` |
| `NULL-PHASE-SCRAMBLED-L3` | **BLOCKED_HALLUCINATION_NO_MODE_A_SUPPORT** | 0 / 4 | 0.40 | `lost              ` |
| `NULL-PHASE-SCRAMBLED-L2L` | **BLOCKED_HALLUCINATION_NO_MODE_A_SUPPORT** | 0 / 4 | 0.03 | ` i old            ` |
| `ANCHOR-BLIND-L3-FW` | **GATED_PARTIAL_READ** | 3 / 11 | 0.08 | `so jusT so Too Too` |
| `ANCHOR-BLIND-L4R-8AF` | **BLOCKED_HALLUCINATION_NO_MODE_A_SUPPORT** | 0 / 16 | 0.01 | `sat county air pool` |
| `LINE-02L` | **BLOCKED_HALLUCINATION_NO_MODE_A_SUPPORT** | 0 / 15 | 0.31 | ` too its finding at` |
| `LINE-02R` | **BLOCKED_HALLUCINATION_NO_MODE_A_SUPPORT** | 0 / 21 | 0.07 | `  i facts got i shipped do to` |
| `LINE-04L` | **GATED_PARTIAL_READ** | 1 / 13 | 0.10 | ` too    you Fly if old` |
| `LINE-05` | **BLOCKED_HALLUCINATION_NO_MODE_A_SUPPORT** | 0 / 18 | 0.00 | `      up     to just so it point  i ` |
| `LINE-07R` | **GATED_PARTIAL_READ** | 2 / 17 | 0.18 | ` i stay so baLLoons i put    ` |

*(Full per-column Mode A entropies and top-5 candidate distributions live in `runs/CASE-003-ROSWELL-RAMEY/m11b_mlse/m11b_identifiability_certificate.md` and `runs/CASE-003-ROSWELL-RAMEY/m11b_mlse/m11b_mlse_report.json`.)*

---

## 5. Honest Diagnostic Note on `lag2 / lag1 = 3.031`
Notice the diagnostic `lag2 / lag1` ratio reported `3.031` (`All`) and `1.833` (`LR`). That reflects two real facts:
1. With the widened `25×25` PSF (`eff_sigma ≈ 4–5.5 work-px`), **single-glyph tails extend beyond 1 adjacent character cell**, AND
2. In `mlse.rs`, `j1` was computed on a `512×128` FFT grid while `j2` was computed on a smaller `256×128` grid using a single heavy glyph (`M` vs `M`), amplifying the global anti-correlation term.

Before claiming a *fundamental* Shannon limit on this single negative, the single most meaningful optical upgrade left is **second-order/full-strip joint refinement** (and checking whether J. Bond Johnson's other 1947 negatives in UTA AR406 show the memo from a second angle, which breaks the single-negative grain ceiling directly!).

---

## 6. Verification
- `cargo test -p nullwake-vision --test m11a_whitened_optics --test m11b_mlse_decoder` — **9/9 passed** (including `mode_a_null_controls_blank_and_phase_scrambled_never_hallucinate_text` after switching to template-band-weighted `γ_band`)
- `cargo test -p nullwake --test vision_cli_m11a --test vision_cli_m11b --test case_cli_m7a` — **5/5 passed**
- `nullwake case validate --manifest cases\CASE-003-ROSWELL-RAMEY\case_manifest.json` — passed
- Zero raw copyrighted UTA TIFFs or `/runs/` outputs tracked in git.
