# M10B — Multi-Pass Mosaic, Illumination Flattening & V-Fold Rectification

**Date:** 2026-12-23  
**Status:** Complete (verified on synthetic calibration suite and all 23 real UTA ScanPro TIFFs)

---

## 1. Architecture Summary

M10B extends `crates/nullwake-vision` (API v1.1.0, zero new external crates) with deterministic photographic-document geometry and calibration modules:

- **Quality-gated HDR fusion & quadrant diagnostics** (`register.rs`, `hdr.rs`):
  - `estimate_quadrant_shifts`: local shift search across `TL`, `TR`, `BL`, `BR` to detect optical-stage radial scale, tilt, or non-rigid drift.
  - Optional `--min-ncc` / `--max-mad` quality gates on `nullwake vision fuse-series` that record explicit `exclusion_reason` values and drop degraded brackets before accumulation.
- **Illumination flattening** (`flatten.rs`):
  - Exact `O(1)`-per-pixel 3-pass separable box blur (`box_blur_3pass_f32`) with clamped borders.
  - Divisive `Ratio` flat-fielding neutralizes multiplicative exposure steps and fold shadows without distorting linear ink contrast.
- **Occlusion masking** (`mask.rs`):
  - Even-odd scanline polygon rasterizer + optional dark/bright artifact thresholds (`OcclusionMaskSpec`), producing SHA-256-sealed binary masks that warp cleanly through rectification.
- **Radon/shear-steered V-fold + residual wave rectification** (`rectify.rs`):
  - `estimate_fold_model` sweeps linear shear slopes `m ∈ [-0.28, +0.28]` across global vs. 12 candidate crease hinge locations `x_fold` maximizing high-pass vertical projection variance; joins wings with a $C^1$ quadratic hinge (`FoldModel`) when V-fold energy exceeds `1.15×` single-slope energy.
  - `estimate_text_wave` unwarps the gross V-fold, tracks gentle residual curvature via overlapping strip cross-correlation, and applies a single-pass bilinear resample (`eval_dy = fold_dy + residual_spline_dy`).
- **Multi-pass similarity alignment & narrow-seam mosaic** (`align.rs`):
  - `estimate_similarity_to_all`: widened scale range `[1.45, 2.15]`, blurred coarse pyramid, exact in-bounds 5-sum NCC, and matched-resolution coordinate-descent refinement (`all_m` and `pass_m` scaled equally and smoothed to suppress uncorrelated film grain).
  - `refine_right_to_left_overlap`: direct `L↔R` overlap refinement prior to rendering.
  - `build_lr_mosaic`: affine tone-matching across overlap + narrow **`±64 px` cosine feather** around the overlap midpoint to preserve maximum sharpness outside the blend band.
- **Line & fixed-pitch column extraction** (`layout.rs`):
  - Unmasked vertical darkness residual peak detection with NMS line spacing.
  - Column-wise **top-decile (`p90`) ink envelope** + bandpass filtering + 2nd-harmonic comb autocorrelation to isolate fixed-pitch teletype character advance while rejecting intra-glyph vertical stem pairs and blank margins.
- **CLI additions:** `nullwake vision {align-passes, rectify-memo}` and quality-gate flags on `fuse-series`.

---

## 2. Verification & Synthetic Calibration

- **`crates/nullwake-vision/tests/m10a_vision.rs`:** `5/5` passed.
- **`crates/nullwake-vision/tests/m10b_geometry.rs`:** `5/5` passed:
  - `flatten_ratio_reduces_stepped_illumination_variance` (`>= 80%` background std reduction)
  - `curved_wave_rectification_and_layout_extraction_with_occlusion` (recovers 5/5 lines, line pitch `~40 px`, char pitch `~12 px` with masked left finger polygon)
  - `vfold_radon_rectification_straightens_steep_crease` (recovers `mode = "v_fold"`, `slope_left ≈ -0.07`, `slope_right ≈ +0.18`, 5/5 lines, accurate line & char pitch)
  - `similarity_alignment_recovers_zoomed_crop_transform` (`scale = 1.60`, `+0.5°`, `refined_ncc > 0.95`)
  - `quality_gated_hdr_fusion_excludes_corrupted_frame` (drops corrupted bracket, populates 4-quadrant diagnostics)
- **`crates/nullwake/tests/vision_cli_m10a.rs`:** `4/4` passed.
- **`crates/nullwake/tests/vision_cli_m10b.rs`:** `1/1` passed.

---

## 3. Real UTA Ramey Memo Results (`CASE-003-ROSWELL-RAMEY`, `--release`)

### A. Root-cause diagnosis & clean `L` fusion (`fused_L_clean`)
4-quadrant diagnostics proved why `L-55B` and `L-60B` ghosted in M10A — both exhibit a **pure radial/scale magnification shift** relative to `L-65B..85B`, whereas `65B–85B` agree rigidly to `<= 1 px`:

| Frame | Included | Global `(dx, dy)` | NCC | MAD | Quadrants `(TL / TR / BL / BR)` |
|---|---|---|---:|---:|---|
| `L-55B` | **Excluded** | `(+1.77, -2.91)` | `0.8189` | `0.0419` | `(+6,-7) / (+6,+1) / (-2,-7) / (-2,+1)` |
| `L-60B` | **Excluded** | `(+2.69, -7.45)` | `0.8165` | `0.0419` | `(+7,-11) / (+7,-3) / (-1,-11) / (-1,-3)` |
| `L-65B` | Included | `(+0.09, -0.65)` | `0.9500` | `0.0216` | `(+0,-1) / (+0,+0) / (+0,-1) / (+0,-1)` |
| `L-70B` | Ref | `(0.00, 0.00)` | `1.0000` | `0.0000` | — |
| `L-75B` | Included | `(+0.96, +0.41)` | `0.9345` | `0.0248` | `(+1,+0) / (+1,+0) / (+1,+0) / (+1,+0)` |
| `L-80B` | Included | `(+7.38, +0.72)` | `0.9213` | `0.0267` | `(+7,+1) / (+8,+1) / (+7,+1) / (+8,+1)` |
| `L-85B` | Included | `(+7.23, +1.02)` | `0.9018` | `0.0304` | `(+7,+1) / (+7,+1) / (+7,+1) / (+7,+1)` |

- Clean `L` stack: **`5/7` frames**, coverage **`98.38%`**, pixel SHA-256 `27241f519e9a93011002898e6038fa27feb2bb646bd706707854a1d331d2f3d6`. Zero visible ghosting.

### B. Multi-pass similarity alignment & 160 MP `L`+`R` mosaic (`aligned_mosaic`)
- **`L → All`:** `scale = 1.933x`, `angle = +1.29°`, `(tx, ty) = (282.54, 388.85)`, `coarse_ncc = 0.96985` → **`refined_ncc = 0.98015`**.
- **`R → All`:** `scale = 1.926x`, `angle = +0.755°`, `(tx, ty) = (4756.30, 533.40)`, `coarse_ncc = 0.92207` → **`refined_ncc = 0.95887`**.
- **Direct `L↔R` overlap refinement:** `angle = +0.635°`, `(tx, ty) = (4737.80, 534.90)`, `LR_ncc: 0.60481 → 0.63629` (lower than `All` NCC due to independent resolved grain across the narrow overlap strip).
- **Mosaic:** `19,795 × 8,077` (~160 MP), `target_scale = 1.9295x`, `±64 px` cosine seam feather, pixel SHA-256 `b0bc4c3e4f46012746b751ea89907dc56bba14e541f69f4e5c0431c074f612d1`.

### C. Illumination flattening, occlusion masking & V-fold rectification
Mask specs checked into repo:
- `cases/CASE-003-ROSWELL-RAMEY/geometry/ramey_all_mask_v1.json`
- `cases/CASE-003-ROSWELL-RAMEY/geometry/ramey_lr_mosaic_mask_v1.json`

| Metric | `rectified_All` (`6900 × 3000`) | `rectified_LR` (`13314 × 5789`) | Scale ratio (`LR / All`) |
|---|---:|---:|---:|
| Background std reduction | **`94.24%`** (`0.04742 → 0.00273`) | **`94.09%`** (`0.06002 → 0.00355`) | — |
| Fold mode & energy gain | **`v_fold` (`2.05×`)** | **`v_fold` (`2.02×`)** | — |
| Hinge `x_fold` (ROI px) | `3032.0` | `5856.0` | **`1.931×`** |
| `slope_left` / `slope_right` | `-0.025` / `+0.075` | `-0.020` / `+0.070` | consistent |
| Residual wave range | `0.0 .. +2.0 px` | `-1.0 .. +1.0 px` | negligible |
| Valid mask coverage | `90.2%` | `90.4%` | consistent |
| Detected lines | `12` | `14` | — |
| Median line pitch | **`218.0 px`** | **`414.0 px`** | **`1.90×`** |
| Median char pitch | **`127.0 px`** (`ac = 0.125–0.184`) | **`217.0 px`** (`ac = 0.115–0.159`) | **`1.71×`** |
| Rectified pixel SHA-256 | `49a4d320d3b92d0167cf06b7042fcac7f7920246f38a7b707c12f7e98e2ba6d3` | `b76d745df68b436934832c09819d457db40b5b30a2ee3799ef65e9c60bfab2e1` | — |

Visual inspection confirms:
- The horizontal exposure seam across the upper lines is completely neutralized.
- All typed rows across the central V-fold are straightened horizontally across both `All` and `LR`, independently matching `x_fold` and wing slopes to within `0.005` radians.
- Middle/lower lines (`L02–L07` on `All`, `L04–L08` on `LR`) align cleanly to the detected horizontal markers with strong `line_snr` (`1.72–3.61`).

---

## 4. Readiness for M10C (Locked Competing-Hypothesis Scoring)

Both independent rectified masters (`rectified_All` at `1000 dpi` and `rectified_LR` at `~1.93×` mosaic scale) are now ready for **M10C**:
1. Estimate the empirical optical PSF and silver-halide grain power spectrum from sharp high-contrast regions (paper border / dust specks / lower legible lines).
2. Pre-register published competing readings per disputed upper line alongside matched synthetic decoy controls (`hypothesis_registry.json`, locked before scoring real pixels).
3. Evaluate forward-rendered fixed-pitch teletype glyph likelihoods on **both** `rectified_All` and `rectified_LR` independently, reporting per-word/per-line identifiability verdicts (`supported` vs. `underdetermined` relative to the synthetic SNR floor).
