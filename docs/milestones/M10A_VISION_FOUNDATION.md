# M10A — Forensic Vision Foundation (`nullwake-vision` + `CASE-003-ROSWELL-RAMEY`)

**Date:** 2026-12-23  
**Status:** Complete (verified on synthetic calibration suite and all 23 real UTA ScanPro TIFFs)

---

## 1. Architecture Summary

M10A adds a third domain pillar alongside `nullwake-sim` (physical/causal reconstruction, `CASE-001-DYATLOV`) and `nullwake-voynich` (symbolic corpus evaluation, `CASE-002-VOYNICH`):

- **New crate:** `crates/nullwake-vision` (zero new external dependencies — pure Rust + existing workspace deps `nullwake-research`, `serde`, `serde_json`, `thiserror`, `sha2`, `hex`, `rand`, `rand_chacha`, `libm`).
  - `raster.rs`: canonical `GrayImageU16` (`BlackIsZero`, `0 = dark/ink`, `65535 = bright/paper`), ROI cropping, box downsampling, bilinear resampling, percentile preview stretch, summary stats, canonical pixel SHA-256.
  - `tiff.rs`: baseline uncompressed TIFF reader (`II*\0` LE and `MM\0*` BE, 8/16-bit grayscale, single/multi-strip) with explicit `PhotometricInterpretation=0` (`WhiteIsZero` → canonical `BlackIsZero`) normalization, plus canonical `TIFF_LE` writers.
  - `png.rs`: deterministic stored-DEFLATE 8-bit grayscale PNG writer (for human inspection previews only).
  - `provenance.rs`: `RasterTransformStep` and `RasterLineage` digest records bound to source SHA-256 hashes.
  - `register.rs`: coarse-to-fine normalized cross-correlation (NCC) translation estimator with 1D parabolic sub-pixel refinement (`aligned(x, y) = moving(x + dx, y + dy)`).
  - `hdr.rs`: streaming `f32` HDR exposure-bracket fusion (one moving frame resident at a time for 80–100+ MP archival scans) with variance-matching affine tone alignment and midtone hat weighting.
  - `synthetic.rs`: deterministic synthetic 5×7 teletype forward-optics calibration suite (PSF blur, correlated grain, uneven illumination ramp, sub-pixel drift, nonlinear exposure brackets, high-pass flat-fielded likelihood separation, and extreme low-SNR anti-hallucination floor).
  - `catalog.rs`: versioned `VisionCatalog` with embedded digest and optional `--verify-bytes` SHA-256 disk check.
- **Research foundation extension:** added `CaseDomain::ForensicOpticalInvestigation` (`forensic_optical_investigation`) to `crates/nullwake-research/src/case_id.rs`.
- **CLI subcommands:** `nullwake vision {inspect-tiff, validate-catalog, calibrate-synthetic, fuse-series}`.
- **Case registration:** `cases/CASE-003-ROSWELL-RAMEY/{case_manifest.json, vision_catalog.json, README.md}` (`raw/` and `audit_previews/` remain gitignored per UTA copyright notice).

---

## 2. Verification & Synthetic Calibration Results

### Workspace tests
- `cargo test --workspace`: **passed** (0 failures), including:
  - `crates/nullwake-vision/tests/m10a_vision.rs` (5/5: LE/BE + `WhiteIsZero` polarity roundtrip, PNG chunk/signature validation, sub-pixel registration recovery, HDR clipping fusion, deterministic synthetic calibration).
  - `crates/nullwake/tests/vision_cli_m10a.rs` (4/4: `CASE-003` registry discovery & validation, catalog validation without raw bytes, bit-identical `calibrate-synthetic` replay, `inspect-tiff`).
  - Existing `case_cli_m7a` and all `CASE-001` / `CASE-002` tests preserved.

### Synthetic calibration (`--seed 42`)
| Metric | Value | Gate |
|---|---:|---|
| Registration MAE | `0.0321 px` (max `0.0535 px`) | `<= 0.25 px` PASS |
| Best single bracket PSNR | `33.501 dB` | — |
| Fused HDR PSNR | `37.544 dB` (`+4.043 dB` gain) | `> best single` PASS |
| High-SNR true vs. decoy NCC (flat-fielded) | `0.95226` vs `0.41020` (margin **`+0.54206`**) | `>= 0.15` PASS |
| Low-SNR floor true vs. decoy NCC | `-0.01161` vs `0.00187` (margin `-0.01348`) | verdict **`underdetermined`** PASS |
| `report_digest` | `ce61c695ebe6bf6912aceeac567392edccf6e784427677b6a16b281245f4fba5` | deterministic |

> Note: During M10A verification, raw-intensity NCC against flat templates was pulled upward by the synthetic illumination gradient (margin `+0.12599`). Adding wide Gaussian background subtraction (`sigma = 8.0`) prior to scoring cleanly isolated the character strokes (`+0.54206`) while keeping the extreme low-SNR floor at `underdetermined` (`-0.01348`).

---

## 3. Real UTA Ramey Memo TIFF Results (`--release`)

- **`validate-catalog --verify-bytes`:** `23/23` files matched exact byte lengths and SHA-256 digests (`1,609,470,708` bytes).
- **Streaming HDR fusion performance & coverage:**

| Series | Frames | Dimensions | Runtime | Coverage | Fused pixel SHA-256 |
|---|---:|---|---:|---:|---|
| **`All`** (ref `75B`) | 9 | `10500 × 4574` | `18.1 s` | `97.05%` | `7462f60fe218d442cca270378b5653495e0e774a2c7bc604c478986ade8e1411` |
| **`L`** (ref `70B`) | 7 | `10819 × 8088` | `22.9 s` | `98.46%` | `196ce80de8c73c5eb6362593e35190662fa21b4fa9c95f02137a16b18721d62e` |
| **`R`** (ref `70B`) | 7 | `10995 × 7337` | `25.6 s` | `98.25%` | `9d523238f00cfa65994bd3dcbd38a693bc677ee8ec0eab4e91c86e3fd3094e4d` |

### Key real-data diagnostics & M10B handoff finding
- **`All` (9 brackets):** Smooth vertical stage drift (`dy`: `+2.56 → +1.16 → +0.82 → +0.42 → 0.00 → -1.79 → -2.50 → -2.96 → -3.66 px`); all frames `mad <= 0.033`, `ncc_after` `0.77–0.93`. Crisp preview with no visible ghosting.
- **`R` (7 brackets):** Smooth drift (`dy`: `-0.15 → -0.31 → -0.11 → 0.00 → +0.53 → +0.79 → +1.22 px`); all frames `mad <= 0.029`, `ncc_after` `0.87–0.95`. Crisp preview with no visible ghosting.
- **`L` (7 brackets) — real anomaly caught by diagnostics:**
  - `L-80B` and `L-85B` had a real **`+7.3 px` horizontal jump** (`ncc` jumped `0.727 → 0.921` and `0.716 → 0.902`, `mad <= 0.030`), demonstrating why pyramid registration was essential.
  - **`L-55B` and `L-60B`** converged to noticeably worse residuals (`ncc = 0.819 / 0.817`, **`mad = 0.0419`** vs. `0.0216–0.0304` on `65B–85B`), causing subtle softness/ghosting in `fused_L_preview.png`.
  - **Action for M10B:** Investigate `L-55B`/`L-60B` for larger translation, slight rotation/scale, or optical-stage focus/exposure shift before fusing them into the final `L` master stack (or exclude outliers via a pre-registered residual-MAD gate), then proceed to curved-paper baseline rectification, occlusion masking, local illumination flattening, and joint `L`+`R`+`All` alignment.
