# M10C — Locked Dual-Scan Hypothesis Evaluation (`CASE-003-ROSWELL-RAMEY`)

**Date:** 2026-12-23  
**Experiment:** `exp-m10c-ramey-dual-scan-v1`  
**Locked spec:** `cases/CASE-003-ROSWELL-RAMEY/hypotheses/m10c_ramey_hypotheses_v1.locked.json` (`spec_digest`: `952da0a0431d05ebd632d9d51d6f28c38f379650df0820b5fd4bd5887ada8b21`)  
**Runtime (`--release`):** `224.3 s` across both `rectified_All` (`6900×3000`) and `rectified_LR` (`13314×5789`, `1.9295×`) with `N = 100` empirical null controls per unique length/space pattern per slot.

---

## 1. Method Summary

M10C introduces two new pure-Rust modules in `crates/nullwake-vision` (API v1.2.0, zero new external crates):

- **`font.rs`:** `11×15` fixed-pitch uppercase Teletype Model 15 / Western Union bitmap font rendered through anisotropic separable Gaussian PSF blur and zero-mean unit-L2 normalized for sliding NCC.
- **`score.rs`:**
  1. **Anchor optical calibration** on known legible phrase `"FORT WORTH, TEX."` (Line 3) independently on `All` and `LR`.
  2. **Empirical null calibration** (`N = 100` seeded random uppercase strings matching exact character length and word-space mask per candidate, slid over the identical search box) to measure pareidolia baseline (`μ_null`, `σ_null`, `p95_null`) and compute `z = (NCC - μ_null) / max(σ_null, 0.01)`.
  3. **Dual-scan cross-validation** requiring both `All` and `LR` to reach `z >= 3.0`, agree on the winner, align within `1.5 × char_pitch`, and clear `Δz >= 1.0` over the runner-up for `CROSS_SCAN_SUPPORTED`.
  4. **Zero-prior blind character lattice decoder** (`decode_blind_line_lattice`) verifying the single-character SNR floor without dictionary bias.

---

## 2. Independent Optical Anchor Calibration (`FORT WORTH, TEX.`)

| Scan | Anchor NCC | `char_pitch_px` | `char_height_px` | PSF `(σ_x, σ_y)` | Work downsample |
|---|---:|---:|---:|---|---:|
| **`rectified_All`** (`1000 dpi`) | **`0.4948`** | `113.48 px` | `84.40 px` | `(14.20, 16.20) px` | `4×` |
| **`rectified_LR`** (`1.9295×` mosaic) | **`0.4362`** | `218.85 px` | `185.23 px` | `(32.40, 29.60) px` | `8×` |
| **Scale ratio (`LR / All`)** | — | **`1.9285×`** *(0.05% error vs. `1.9295×`)* | `2.19×` | — | — |

---

## 3. Dual-Scan Consensus Table (10 Locked Slots)

| Slot | Line | Dual Verdict | `All` Winner | `All` z (NCC) | `LR` Winner | `LR` z (NCC) | `Δx` (px) |
|---|---|---|---|---|---|---|---|
| `SLOT-03-ANCHOR-FW` | Line 3 left (anchor check) | **`CROSS_SCAN_SUPPORTED`** | `AT FORT WORTH, TEX.` | **+4.70** (0.4659) | `AT FORT WORTH, TEX.` | **+4.27** (0.4152) | `6.3` |
| `SLOT-02L-VICTIMS-VS-FINDING` | Line 2 left (contested core) | **`CONTESTED_ABOVE_NOISE`** | `AND THE FINDING OF` | **+4.29** (0.4726) | `AND THE FINDING OF` | **+4.44** (0.4176) | `6.2` |
| `SLOT-04R-EIGHTH-AF` | Line 4 right (origin cmd) | **`CROSS_SCAN_SUPPORTED`** | `COME FROM THE EIGHTH AIRFORCE` | **+4.21** (0.3796) | `COME FROM THE EIGHTH AIRFORCE` | **+3.81** (0.3454) | `24.0` |
| `SLOT-07R-BALLOONS` | Line 7 right | `UNDERDETERMINED` | `OF WEATHER BALLOONS WHICH WERE` | +2.74 (0.3578) | `OF WEATHER BALLOONS WHICH WERE` | +2.45 (0.3255) | `21.6` |
| `SLOT-02R-WRECK-VS-RANCH` | Line 2 right | `UNDERDETERMINED` | `THE MAJOR WAS FORWARDED TO THE` | +2.59 (0.3519) | `THE MAJOR WAS FORWARDED TO THE` | +2.51 (0.3192) | `30.5` |
| `SLOT-05-PRO-ROSWELL` | Line 5 full | `UNDERDETERMINED` | `PUBLIC AFFAIRS OFFICER AT ROSWELL,` | +2.28 (0.2681) | `PUBLIC AFFAIRS OFFICER AT ROSWELL,` | +2.17 (0.2390) | `23.0` |
| `SLOT-04L-DISC-PHRASE` | Line 4 left | `UNDERDETERMINED` | `DATA ON THE "DISC" MUST` | +1.77 (0.3588) | `DATA ON THE "DISC" MUST` | +1.22 (0.3056) | `14.1` |
| `SLOT-09-SIGNATURE` | Line 9 | `UNDERDETERMINED` | `RAMEY` | +1.57 (0.3653) | `RAMEY` | +1.52 (0.3159) | `13.4` |
| `SLOT-06R-STORY-MEANING` | Line 6 right | `UNDERDETERMINED` | `MEANING OF STORY ARE BEING` | +1.53 (0.2766) | `MEANING OF STORY ARE BEING` | +1.68 (0.2613) | `21.4` |
| `SLOT-07L-TURN-OUT` | Line 7 left | `UNDERDETERMINED` | `THEY WERE SENT OUT TO` | +0.07 (0.2021) | `THEY WERE SENT OUT TO` | -0.15 (0.1638) | `23.0` |

### Key Detailed Findings

1. **`SLOT-02L-VICTIMS-VS-FINDING` (`AND THE ___ OF`, null `0.3987 ± 0.0172`, `p95 = 0.4245`):**
   - `AND THE FINDING OF`: **`+4.29σ`** (`All`), **`+4.44σ`** (`LR`), `NCC = 0.4726`
   - `AND THE FINDINGS OF`: `+3.00σ` (`All`), `NCC = 0.3982` *(drives `CONTESTED_ABOVE_NOISE` because `Δz = 1.28 < 1.5`)*
   - `AND THE REMAINS OF`: `+2.84σ`, `NCC = 0.4477`
   - `AND THE VIEWING OF`: `+2.70σ`, `NCC = 0.4452`
   - `AND THE TESTING OF` *(decoy)*: `+2.16σ`, `NCC = 0.4359`
   - **`AND THE VICTIMS OF` *(Rudiak reading)*:** **`+1.38σ`**, `NCC = 0.4224` (**below the 95th-percentile random-string null `0.4245`!**)
   - `AND THE WEATHER OF` *(decoy)*: `-0.40σ`, `NCC = 0.3917`

2. **`SLOT-04R-EIGHTH-AF` (`CROSS_SCAN_SUPPORTED`, null `0.3220 ± 0.0137`):**
   - `COME FROM THE EIGHTH AIRFORCE` *(single token)*: **`+4.21σ`** (`All`), **`+3.81σ`** (`LR`), `NCC = 0.3796`
   - `WILL SHIP FOR A1-8TH ARMY` *(Rudiak reading)*: `+0.76σ`, `NCC = 0.3302` (`Δz = -3.45σ` behind winner)
   - `COME FROM THE EIGHTH AIR FORCE` *(spaced)*: `+0.70σ`, `NCC = 0.2668`

3. **Anti-hallucination floor works as designed (`7/10` slots `UNDERDETERMINED`):**
   - Single-word/phrase rankings still lean toward historically conventional phrasing (`OF WEATHER BALLOONS WHICH WERE` `+2.74σ`, `THE MAJOR WAS...` `+2.59σ`, `RAMEY` `+1.57σ`), **but** Nullwake refuses to promote any slot below `z = 3.0` into a positive claim.
   - Zero-prior **blind character lattice** (`blind_lattice_readout.json`) yields `mean_top1_ncc = 0.27–0.38` with mostly `?` and punctuation noise, empirically confirming that context-free OCR cannot decode this document at its silver-halide grain SNR.

4. **Known M10C limitation / v2 follow-up note:**
   - In `SLOT-04L-DISC-PHRASE`, the 27-character candidate `H-L4L-AVIATORS` (`"AVIATORS IN THE \"DISC\" THEY"`) slightly exceeded the locked `search_box_all.width = 3100 px` once PSF padding was added (`NCC = -1.0000`). A future locked `v2` spec should widen `SLOT-04L` horizontally (e.g. `width = 3600 px`) and add exact-length word-boundary alternatives (`VIEWINGS`, `FINDINGS` with aligned prefix/suffix words) plus a broader library of published transcripts for lines 2, 4, 5, 6, and 7.
   - Local SHA-256 digests establish snapshot integrity only; no external timestamp authority is configured.
