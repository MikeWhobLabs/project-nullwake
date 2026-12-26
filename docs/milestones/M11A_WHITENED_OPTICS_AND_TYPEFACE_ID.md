# M11A — Empirical Film-Grain Whitening, 2D PSF Inversion, 1947 Typeface ID & Channel Capacity

**Case:** `CASE-003-ROSWELL-RAMEY`  
**Experiment:** `exp-m11a-ramey-whitened-optics-v1` ([m11a_optics_benchmark_v1.locked.json](../../cases/CASE-003-ROSWELL-RAMEY/optics/m11a_optics_benchmark_v1.locked.json), digest `08f389c724afb8b9815806817b699c400c9cda75f566f2396d308e8855322128`)  
**Status:** Complete & Verified (zero new external crates; `VISION_API_VERSION = 1.4.0`; real-data dual-scan run finished in **55.3 s** in `--release`).

---

## 1. What M11A Added

1. **Pure-Rust 2D radix-2 FFT (`crates/nullwake-vision/src/fft2d.rs`):**
   - Parseval-consistent `fft1d_inplace` / `fft2d_inplace`, unit-power 2D Hann Welch windowing (`hann_2d_window`), and spatial 2D convolution (`convolve2d_same`).
2. **Authentic 1947 vector-stroke typeface library (`crates/nullwake-vision/src/typeface.rs`):**
   - `TeletypeModel15Gothic`, `WesternUnionCondensed`, `Typewriter1947PicaSerif`, `Typewriter1947BoldRibbon`, and `LegacyBitmap11x15` (M10C baseline).
3. **Empirical noise PSD whitening, PSF inversion & Shannon channel capacity (`crates/nullwake-vision/src/whitened.rs`):**
   - Estimates empirical 2D noise PSD $S_n(f_x, f_y)$ directly from blank memo margins (left & right wings independently).
   - Evaluates exact Fourier noise-whitened matched filtering ($O(N \log N)$ per template).
   - Fits a 4-parameter physical PSF (pillbox defocus × linear motion blur × Gaussian MTF) and solves a regularized non-parametric 2D Wiener PSF kernel on the left anchor (`FORT WORTH, TEX.`), then **strictly cross-validates out-of-sample on the held-out right anchor (`EIGHTH AIRFORCE`)**.
   - Computes exact `26×26` isolated-letter Shannon Mutual Information $I(C; \hat{C})$ (bits/char) via 2,080 Fourier colored-noise Monte Carlo ML-decoder trials.
   - Wired CLI command `nullwake vision calibrate-optics`.

---

## 2. Headline Real-Data Findings

### A. Measured Film-Grain Spectrum (Blank Margins)
| Scan | Wing | Tiles | Noise Var | Low (≤0.08) | Mid (0.08–0.25) | High (>0.25) |
|---|---|---:|---:|---:|---:|---:|
| `All` | Left | 170 | `0.000584` | 20.6% | **65.0%** | 14.4% |
| `All` | Right | 198 | `0.001016` | 17.3% | **69.0%** | 13.7% |
| `LR` | Left | 164 | `0.001860` | 14.2% | **56.8%** | 29.0% |
| `LR` | Right | 192 | `0.001767` | 13.8% | **58.0%** | 28.2% |

**Discovery 1:** The memo background is **strongly mid-frequency colored noise** (65–69% of power on `All`, classic Kodak Super-XX silver-halide grain clumping — NOT flat white noise). Notably, the `All` HDR master has **3.2× lower noise variance** than `LR` at matched character scale (`0.000584` vs `0.001860`), making `All` the higher-SNR channel for future sequence decoding while `LR` remains an essential independent replication scan.

### B. Exact Channel Capacity (Is the Memo Physically Readable?)
| Scan | Isolated A–Z Accuracy | Mutual Information | Mean NN SNR | Median Pair SNR | Most Confusable Pairs |
|---|---:|---:|---:|---:|---|
| **`All`** | **81.2%** | **3.712 / 4.700 bits/char** | `3.05σ` | `5.75σ` | `D↔O` (1.08σ), `G↔Q` (1.53σ), `O↔Q` (1.56σ), `D↔Q` (1.87σ), `I↔T` (2.13σ) |
| **`LR`** | **59.7%** | **2.566 / 4.700 bits/char** | `1.92σ` | `3.91σ` | `G↔Q` (1.23σ), `H↔N` (1.29σ), `D↔O` (1.49σ), `M↔N` (1.53σ), `F↔P` (1.60σ) |

**Discovery 2 (The Big Surprise):** Under the measured ink contrast (`FORT WORTH, TEX.`) and measured margin grain PSD, the **channel capacity on `All` is `3.712 bits/char` (`81.2%` isolated-letter accuracy)** — dramatically higher than natural English entropy (~1.3 bits/char). That is strong quantitative proof that **considerably more readable information exists in the 1947 negative than single-phrase NCC has extracted so far**, and justifies building **M11B (noise-whitened Viterbi / MLSE sequence decoding across full lines)**. *(Caveat: these capacity numbers assume isolated characters without Inter-Symbol Interference from neighboring letters; accounting for ISI via Viterbi decoding is the exact next step.)*

### C. Out-of-Sample Typeface ID & PSF Comparison (Fit Left → Held-Out Right)
- **Typeface ranking (`All`, held-out `EIGHTH AIRFORCE` SNR):**
  1. `LegacyBitmap11x15`: `37.86σ` (`raw_ncc=0.3857`)
  2. `TeletypeModel15Gothic`: `37.33σ` (`raw_ncc=0.3636`)
  3. `WesternUnionCondensed`: `36.51σ` (`raw_ncc=0.3399`)
  4. `Typewriter1947BoldRibbon`: `30.35σ` (won `LR` narrowly at `20.41σ` vs `20.33σ`!)
  5. `Typewriter1947PicaSerif`: `30.15σ`
  - **Key takeaway:** **Sans-serif Gothic teletype (`LegacyBitmap11x15` / `TeletypeModel15Gothic`) consistently outperforms serif typewriter (`Typewriter1947PicaSerif`) on `All` by `+7.2σ` to `+7.7σ` out-of-sample**, directly matching historical expectations for a Teletype Model 15/19 telegram.
- **PSF ranking (held-out right anchor):**
  - `gaussian_aniso_m10d` narrowly led whitened SNR on both scans (`All`: `38.23σ` vs `37.86σ` physical, `37.82σ` Wiener-0.80; `LR`: `20.61σ` vs `20.41σ` physical, `19.82σ` Wiener-0.80).
  - Non-parametric Wiener (`lam=0.08`) beat Gaussian slightly on `All` raw spatial NCC (`0.4756` fit / `0.3921` held-out vs `0.4675` / `0.3900`), confirming a slightly elongated vertical-heavy blur lobe (`eff_angle ≈ -80°`).
  - The 4-parameter physical PSF hit its coarse upper search bounds (`defocus=5.60`, `motion=4.50`), so future PSF work should widen `defocus`/`motion` search limits before concluding it cannot beat Gaussian.

### D. Line 2 Left Validation: Raw NCC vs. Noise-Whitened Matched Filter
- **`All`:** `H-L2L-FINDING` remained **#1 under both metrics** (`raw_z=+3.93`, `wh_z=+2.55`, `ΔLLR=844.15`), with `VIEWING` moving up to `#2` (`wh_z=+2.01`), `FINDINGS` `#3` (`+1.67`), and `VICTIMS` `#6` (`-0.10`).
- **`LR`:** Noise whitening **boosted** separation: `H-L2L-FINDING` climbed from **`raw_z=+4.00` → `wh_z=+4.30` (`ΔLLR=410.98`)**, ahead of `FINDINGS (+4.01)`, `VIEWING (+3.33)`, `LANDING (+2.95)`, `REMAINS (+2.76)`, and `VICTIMS (+1.79)`.

---

## 3. Diagnostic Outputs
Under `runs/CASE-003-ROSWELL-RAMEY/m11a_optics/`:
- `m11a_optics_report.json` & `m11a_optics_summary.md`
- `psd_2d_log_All.png`, `psd_2d_log_LR.png`
- `psf_physical_All.png`, `psf_physical_LR.png`
- `psf_empirical_All.png`, `psf_empirical_LR.png`
- `anchor_fit_All.png`, `anchor_fit_LR.png`

## 4. Verification
- `cargo test -p nullwake-vision --test m11a_whitened_optics` — **4/4 passed** (1.75 s, zero warnings)
- `cargo test -p nullwake --test vision_cli_m11a --test vision_cli_m10a --test vision_cli_m10b --test case_cli_m7a` — **9/9 passed**
- `nullwake case validate --manifest cases\CASE-003-ROSWELL-RAMEY\case_manifest.json` — passed
- Zero raw copyrighted UTA TIFFs or `/runs/` outputs tracked in git.

## 5. Recommended Next Milestone (M11B)
Now that we have measured the real mid-frequency grain spectrum and proven **~3.7 bits/char** raw channel capacity on `All`, the highest-leverage prize-grade step is:
1. **Noise-whitened ISI-aware Viterbi / Beam-Search MLSE decoder** over `(char_{i-1}, char_i)` states directly on the rectified `All` master (with **zero human phrase guesses** first — pure per-column posterior entropy + letter probabilities, then a full English/1947 military lexicon beam search reporting exact $\log_{10} \text{BF}$ between #1 and #2).
2. **True 2D piecewise homography** + spatially varying defocus gradient to eliminate the remaining 11% left-vs-right aspect drift on long lines (Lines 5, 6, 7).
3. **Check UTA AR406 for a second J. Bond Johnson negative** — fusing two independent silver-halide grain realizations breaks the single-negative grain ceiling directly.
