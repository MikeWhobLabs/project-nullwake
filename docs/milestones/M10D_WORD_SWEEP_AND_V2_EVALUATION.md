# M10D — Per-Wing Calibration, Fixed-Position Word Sweeps & V2 Evaluation

**Case:** `CASE-003-ROSWELL-RAMEY`  
**Experiments:**
- `exp-m10d-ramey-word-sweeps-v1` ([m10d_ramey_word_sweeps_v1.locked.json](../../cases/CASE-003-ROSWELL-RAMEY/hypotheses/m10d_ramey_word_sweeps_v1.locked.json), digest `fef8790a97b546c231afca9036444d954e0ee856895424c79c5e65486c2f5cb0`)
- `exp-m10d-ramey-dual-scan-v2` ([m10d_ramey_hypotheses_v2.locked.json](../../cases/CASE-003-ROSWELL-RAMEY/hypotheses/m10d_ramey_hypotheses_v2.locked.json), digest `4edc04abfd9d0802b11e843f104cc3e5436902aae5c7dca8d22e9b7b884e19a3`)

**Status:** Complete & Verified (43/43 unit, synthetic, and CLI integration tests passing; dual-scan real-data runs finished in **60.6 s** and **78.3 s** in `--release` with zero new external crates).

---

## 1. Engineering Changes

1. **Per-wing optical calibration & multiscale pitch tolerance (`crates/nullwake-vision/src/score.rs`):**
   - Added backward-compatible optional fields `right_anchor` on `VisionHypothesisSpec`, `wing` and `pitch_scales` on `SlotHypothesisSpec`, and `right_calibrated_optics` on `SingleScanEvaluation`. Existing M10C locked JSON digests remain bit-identical.
   - `pitch_scales` (`[0.96, 0.98, 1.0, 1.02, 1.04]`) are applied identically to both candidate phrases and empirical null strings so look-elsewhere inflation from pitch scaling is absorbed by the null distribution.
2. **Fixed-position single-word dictionary sweeps (`crates/nullwake-vision/src/sweep.rs`):**
   - Locks known phrase frames (`prefix` + `[WORD]` + `suffix`) inside a tight jitter box with **gap-matched empirical null controls** (`N=100` random strings per word-length pattern, holding `prefix` and `suffix` fixed).
   - Evaluates 45–104 words per slot independently across `rectified_All` (`1000 dpi`) and `rectified_LR` (`1.9295×` mosaic).
   - Wired CLI command `nullwake vision word-sweep`.
3. **Deterministic correlation speedup (`PatchCorrelationIndex` + `parallel_map`):**
   - Replaced scalar per-window variance loops with 2D integral images (`O(1)` patch variance) + SIMD-friendly `f32` row dot products.
   - Added order-preserving `std::thread::scope` parallelism across pre-generated `ChaCha8Rng` null batches and candidates, cutting `word-sweep` runtime from `>8 min` down to **60.6 s** and full dual-scan V2 scoring to **78.3 s**.
4. **API version:** bumped `VISION_API_VERSION` to `1.3.0`.

---

## 2. Per-Wing Anchor Calibration (Independent on Both Scans)

| Scan | Wing | Anchor | NCC | Pitch (px) | Height (px) | PSF (σx, σy) | Downsample |
|---|---|---|---:|---:|---:|---|---:|
| `All` | Left | `FORT WORTH, TEX.` | 0.4948 | 113.48 | 84.40 | (14.20, 16.20) | 4× |
| `All` | Right | `EIGHTH AIRFORCE` | 0.4086 | 115.00 | 76.25 | (15.75, 14.00) | 5× |
| `LR` | Left | `FORT WORTH, TEX.` | 0.4362 | 218.85 | 185.23 | (32.40, 29.60) | 8× |
| `LR` | Right | `EIGHTH AIRFORCE` | 0.3782 | 221.89 | 152.43 | (31.60, 25.60) | 8× |

**Key geometric finding:** The right wing pitch is slightly **wider** (`+1.3%`: `115.00` vs `113.48 px` on `All`), while glyph height is slightly **shorter** (`76.25` vs `84.40 px` on `All`; `152.43` vs `185.23 px` on `LR`). The `LR / All` pitch ratios (`1.9285×` left, `1.9295×` right) match M10B's independent mosaic scale (`1.9295×`) to within **0.05%**.

---

## 3. Fixed-Position Single-Word Dictionary Sweeps (`exp-m10d-ramey-word-sweeps-v1`)

| Sweep | Frame | Words | Verdict | All Top (z_gap / NCC) | LR Top (z_gap / NCC) |
|---|---|---:|---|---|---|
| `SWEEP-L2L-WORD` | `AND THE [_______] OF` | 104 | **CROSS_SCAN_SUPPORTED** | `FINDING` (+3.92 / 0.4729) | `FINDING` (+3.79 / 0.4177) |
| `SWEEP-L2R-WORD` | `THE [_____] WAS FORWARDED TO THE` | 76 | **UNDERDETERMINED** | `MAJOR` (+2.51 / 0.3703) | `MAJOR` (+2.58 / 0.3439) |
| `SWEEP-L4L-WORD` | `[_______] ON THE "DISC" MUST` | 65 | **UNDERDETERMINED** | `VICTIMS` (+2.02 / 0.3157) | `VICTIMS` (+2.35 / 0.2697) |
| `SWEEP-L5-WORD` | `PUBLIC [_________] OFFICER AT ROSWELL,` | 45 | **SCAN_DISAGREEMENT** | `BRIEFING` (+2.15 / 0.2470) | `AFFAIRS` (+3.03 / 0.2280) |
| `SWEEP-L7R-WORD` | `OF [_______] BALLOONS WHICH WERE` | 60 | **UNDERDETERMINED** | `RAWIN` (+3.00 / 0.2598) | `RAWIN` (+2.76 / 0.2432) |
| `SWEEP-L9-SIGNATURE` | `[signature / end marker]` | 50 | **UNDERDETERMINED** | `WRIGHT` (+2.18 / 0.3605) | `STOP` (+2.10 / 0.3197) |

### Notable Sweep Observations
- **`SWEEP-L2L-WORD` (Line 2 left):** Out of **104 words**, `FINDING` ranked **#1 independently on both scans** (`All +3.92σ`, `LR +3.79σ`), clearing the #2 word (`FINDINGS` mean `+2.80σ`; `LANDING` `+2.72σ`) by **`> +1.05σ`**. Nearly the entire Top 15 consists of `-ING` words (`FINDING`, `LANDING`, `LEAVING`, `PASSING`, `MISSING`, `SENDING`, `MARKING`, `MEANING`, `STORING`, `BURNING`, `READING`, `VIEWING`, `CLOSING`), indicating strong optical locking on the `-ING` stroke pattern before `OF`. By contrast, **`VICTIMS` ranked #41/104 (`+0.78σ`, `NCC=0.4234`)**.
- **`SWEEP-L7R-WORD` (Line 7 right):** `RAWIN` ranked **#1 on both scans** (`All +3.00σ`, `LR +2.76σ`), beating `HEAVY`, `NAVY`, `NEW`, and `WEATHER` (`#7` on `All`, `+1.65σ`). **Important methodological caveat:** 5-letter `RAWIN` shifts `BALLOONS` 2 character cells left relative to 7-letter `WEATHER` under `phrase_start` anchoring, yielding lower raw NCC (`0.2598` vs `WEATHER` `0.3371`) while clearing its own length-matched null (`0.2444 ± 0.0051`) more cleanly. Because neither scan reached `z_gap >= 3.5`, this slot remains honestly classified as **`UNDERDETERMINED`**.
- **`SWEEP-L5-WORD` (Line 5):** On `LR`, `AFFAIRS` hit `+3.03σ (#1)` ahead of `DEFENSE (+2.87σ)` and `FEDERAL (+2.25σ)`; on `All`, `BRIEFING (+2.15σ)`, `MATTERS (+2.14σ)`, `OFFICIAL (+2.14σ)`, `DEFENSE (+1.98σ)`, and `AFFAIRS (+1.85σ)` clustered near noise (`SCAN_DISAGREEMENT`).
- **`SWEEP-L2R-WORD` (Line 2 right):** `MAJOR` ranked #1 on both scans (`+2.51σ` / `+2.58σ`), ahead of `PAPER` (`+2.26σ` mean) and `RADAR` (`+2.09σ` mean); `RANCH` ranked #28 (`+0.66σ`) and `WRECK` ranked #59 (`-0.34σ`) on `All`.

---

## 4. V2 Dual-Scan Competing-Hypothesis Scoring (`exp-m10d-ramey-dual-scan-v2`)

| Slot | M10C Verdict | M10D V2 Verdict | All Winner | All z (NCC) | LR Winner | LR z (NCC) | Δx (px) |
|---|---|---|---|---|---|---|---|
| `SLOT-03-ANCHOR-FW` | `CROSS_SCAN_SUPPORTED` | **CROSS_SCAN_SUPPORTED** | `H-FW-EXACT` | +4.70 (0.4659) | `H-FW-EXACT` | +4.27 (0.4152) | 6.3 |
| `SLOT-02L-VICTIMS-VS-FINDING` | `CONTESTED_ABOVE_NOISE` | **CONTESTED_ABOVE_NOISE** | `H-L2L-FINDING` | +4.44 (0.4863) | `H-L2L-FINDING` | +4.48 (0.4181) | 5.2 |
| `SLOT-02R-WRECK-VS-RANCH` | `UNDERDETERMINED` | **CROSS_SCAN_SUPPORTED** | `H-L2R-MAJOR-WAS` | +3.61 (0.3789) | `H-L2R-MAJOR-WAS` | +3.73 (0.3528) | 23.3 |
| `SLOT-04L-DISC-PHRASE` | `UNDERDETERMINED` | **UNDERDETERMINED** | `H-L4L-NEWS` | +1.78 (0.3620) | `H-L4L-STORY` | +1.68 (0.2953) | 121.5 |
| `SLOT-04R-EIGHTH-AF` | `CROSS_SCAN_SUPPORTED` | **CONTESTED_ABOVE_NOISE** | `H-L4R-COME-8AF1` | +4.62 (0.4023) | `H-L4R-COME-8AF1` | +4.57 (0.3636) | 20.7 |
| `SLOT-05-PRO-ROSWELL` | `UNDERDETERMINED` | **UNDERDETERMINED** | `H-L5-RELATIONS` | +1.74 (0.2671) | `H-L5-AFFAIRS` | +2.01 (0.2282) | 210.5 |
| `SLOT-06R-STORY-MEANING` | `UNDERDETERMINED` | **UNDERDETERMINED** | `H-L6R-MEANING-BEING` | +1.76 (0.2708) | `H-L6R-MEANING-BEING` | +1.28 (0.2412) | 18.2 |
| `SLOT-07L-TURN-OUT` | `UNDERDETERMINED` | **UNDERDETERMINED** | `H-L7L-WERE-SENT` | -0.46 (0.2305) | `H-L7L-WERE-SENT` | -0.55 (0.1971) | 526.3 |
| `SLOT-07R-BALLOONS` | `UNDERDETERMINED` | **UNDERDETERMINED** | `H-L7R-WEATHER-WHICH` | +2.26 (0.3393) | `H-L7R-WEATHER-WHICH` | +2.22 (0.3140) | 46.2 |
| `SLOT-09-SIGNATURE` | `UNDERDETERMINED` | **UNDERDETERMINED** | `H-SIG-RAMEY` | +1.16 (0.3449) | `H-SIG-RAMEY` | +1.29 (0.3086) | 9.7 |

### Key M10C → M10D V2 Shifts
- **`SLOT-02R-WRECK-VS-RANCH` promoted to `CROSS_SCAN_SUPPORTED`:** Per-wing right calibration + pitch-scale tolerance lifted `THE MAJOR WAS FORWARDED TO THE` from `+2.59σ / +2.51σ` (M10C) to **`+3.61σ / +3.73σ`** (`Δx=23.3 px`), beating `RANCH` (`+2.56σ`), `WRECK` (`+2.06σ`), and `DEBRIS` (`+1.96σ`) by `> +1.05σ`.
- **`SLOT-04R-EIGHTH-AF` strengthened across the `EIGHTH AIRFORCE` family:** `COME FROM THE EIGHTH AIRFORCE` jumped to **`+4.62σ / +4.57σ`** (`All NCC=0.4023`). Newly added `SENT FROM THE EIGHTH AIRFORCE` (`+4.33σ`) and `SHIP FROM THE EIGHTH AIRFORCE` (`+3.99σ`) also cleared noise — making the origin command (`EIGHTH AIRFORCE`) strongly confirmed while the opening verb (`COME`/`SENT`/`SHIP`) is contested (hence `CONTESTED_ABOVE_NOISE` vs M10C's `SUPPORTED`). `WILL SHIP FOR A1-8TH ARMY` dropped to `+0.22σ`.
- **`SLOT-04L-DISC-PHRASE` clipping fixed:** Widening `box.width` to `3700 px` allowed 27-char `AVIATORS IN THE "DISC" THEY` to evaluate cleanly (`NCC=0.2097` vs null `0.2258 ± 0.0139`, `z=-1.16σ`, #6/7).
- **`SLOT-07L-TURN-OUT` clipping fixed:** Widening upward to `y=1560` eliminated the top-edge clamp; all 4 tested phrases scored **below** the random null mean (`-0.46σ` to `-1.57σ`), confirming none of those candidates explain the local ink under the current forward model.
- **`SLOT-02L-VICTIMS-VS-FINDING`:** `AND THE FINDING OF` climbed to **`+4.44σ (0.4863)` / `+4.48σ (0.4181)`** (`Δx=5.2 px`), ahead of newly added `LANDING (+3.37σ)`, `FINDINGS (+3.10σ)`, `REMAINS (+3.02σ)`, `VIEWING (+2.98σ)`, `TESTING (+2.21σ)`, and `VICTIMS (+1.50σ)`.

---

## 5. Verification

- `cargo test -p nullwake-vision -p nullwake-research` — passed (`nullwake-research` 17/17, `nullwake-vision` 16/16 including `m10d_word_sweep` 3/3)
- `cargo test -p nullwake --test case_cli_m7a --test vision_cli_m10a --test vision_cli_m10b --test vision_cli_m10c --test vision_cli_m10d` — passed (10/10)
- `nullwake case validate --manifest cases\CASE-003-ROSWELL-RAMEY\case_manifest.json` — passed with updated `manifest_digest` (`d98490e728a69e7dba4a13b360b9c39d8d5d8ecae4bcaaf9532c8eb3135490e7`)
- Zero raw copyrighted UTA TIFFs or `/runs/` outputs tracked in git.

## 6. Next-Step Ideas (If Continuing)
- Run a **suffix-locked** sweep on Line 7 right (`OF [_______] BALLOONS WHICH WERE` with `anchor_mode="suffix_start"`) so 5-, 6-, and 7-letter adjectives (`RAWIN`, `RADAR`, `MOGUL`, `TARGET`, `WEATHER`, `CERTAIN`) keep `BALLOONS` locked identically in column position, resolving the raw-NCC vs z-score discrepancy directly.
- Expand Line 2 left `-ING` candidates (and test `THE [MAJOR/...] WAS` vs `SWEEP-L2R` with `suffix_start`) to test whether any rarer 1947 military word (e.g., `BRIEFING`, `BOMBING`, `ROUTING`, `FORWARDING`, `HANDLING`) outscores `FINDING`.
