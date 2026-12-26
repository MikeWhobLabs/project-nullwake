# CASE-003-ROSWELL-RAMEY

**Status:** `archived` — **Blocked / Undetermined (Single-Negative SNR Ceiling)**  
**Closed:** 2026-12-25 (`M10A`–`M11B` complete; `null_gate=PASS`)

Forensic optical investigation of the telegram ("Ramey Memo") photographed by *Fort Worth Star-Telegram* photographer J. Bond Johnson on July 8, 1947, at Fort Worth Army Air Field.

## Provenance & Copyright

- **Source Page:** https://sites.libraries.uta.edu/roswell/ramey-memo
- **Attribution:** *Courtesy, Fort Worth Star-Telegram Photograph Collection, Special Collections, The University of Texas at Arlington Library, Arlington, Texas.*
- **Copyright Note:** © 2026 The University of Texas at Arlington Libraries (Special Collections, https://libraries.uta.edu/collections/special-collections). Raw uncompressed `.tif` scans and inspection previews are **gitignored** under `acquired/raw/` and `acquired/audit_previews/` and are not redistributed in git or public exports.
- **Catalog:** `vision_catalog.json` records immutable SHA-256 digests, dimensions, resolution, scanner metadata (`E-ImageData ScanPro SD` / `PowerScan`), and source URLs for all 23 bracketed TIFFs:
  - `All` (`55B`–`95B`, 9 files, `10500×4574`, 1000 DPI)
  - `L` (`55B`–`85B`, 7 files, `10819×8088`, 800 DPI 2×)
  - `R` (`55B`–`85B`, 7 files, `10995×7337`, 800 DPI 2×)

## Case Closure Summary

`CASE-003-ROSWELL-RAMEY` is **archived as blocked/undetermined** because a definitive blind read is not physically achievable from this single 1947 negative under calibrated, null-gated forensic optics:

- **Mandatory Null Controls (`M11B`):** **`PASS`** — `0` letters `>99%` and `0` agreed `<2.0`-bit letters on `NULL-BLANK-MARGIN`, `NULL-PHASE-SCRAMBLED-L3`, and `NULL-PHASE-SCRAMBLED-L2L`.
- **Blind Mode A Identifiability Ceiling:** Zero letters across the entire memo—including the undisputed anchors—clear `>99%` blind dual-scan posterior certainty (`ANCHOR-BLIND-L3-FW`: **23.5%** exact match, `H_let = 2.07b` `All` / `2.68b` `LR`; `ANCHOR-BLIND-L4R-8AF`: **13.3%** exact match, `H_let = 3.06b` `All` / `2.39b` `LR`).
- **What *Is* Solidly Supported (Preserved as Auditable Results):**
  - **Word-space boundaries:** lock at `0.00 bits` entropy on both `All` and `LR` independently (e.g., `[3] [3] [7] [2]` layout on Line 2L).
  - **Line 2 left (`AND THE [...] OF`):** `FINDING` ranked **#1** in M10C, M10D 104-word sweep (`+3.92σ` `All` / `+3.79σ` `LR`, `VICTIMS` #41/104), M11A, and M11B untouched 3-way split (**`+4.90σ` whitened / `0.5002` raw NCC** on `All`, `+4.13σ` raw / `+2.73σ` whitened on `LR`). Unprompted 1,489-word Mode B beam search also surfaced `finding` (gated lowercase).
  - **Line 2 right (`THE [...] WAS FORWARDED TO THE`):** `THE MAJOR WAS FORWARDED TO THE` promoted to **`CROSS_SCAN_SUPPORTED`** in M10D V2 (`+3.61σ` `All` / `+3.73σ` `LR`).
  - **Line 4 right (`EIGHTH AIRFORCE`):** single-token `COME/SENT/SHIP FROM THE EIGHTH AIRFORCE` strongly supported (`+4.62σ` `All` / `+4.57σ` `LR`; `A1-8TH ARMY` collapsed to `+0.22σ`).
  - **Line 7 right (`OF [...] BALLOONS WHICH WERE`):** `UNDERDETERMINED` overall (`WEATHER` led untouched M11B `LR` at `+2.89σ`; unprompted Mode B surfaced `baLLoons` with `LL` optically agreed `<2b` on both scans).
  - **Remaining contested slots (Lines 4L, 5, 6R, 7L, 9):** `UNDERDETERMINED`.

## Reopening Criterion

Reopen this case **only** if a **second independent 1947 J. Bond Johnson negative** (e.g., another frame from UTA AR406) or a demonstrably higher-SNR primary archival scan becomes available, enabling multi-negative fusion of independent silver-halide grain realizations (or if a full multi-cell 2nd-order+ ISI solver is explicitly benchmarked against blind anchor recovery).

## Completed Milestones

- **M10A** ([docs/milestones/M10A_VISION_FOUNDATION.md](../../docs/milestones/M10A_VISION_FOUNDATION.md)) — Pure-Rust `nullwake-vision` foundation, `WhiteIsZero`→`BlackIsZero` TIFF polarity normalization, sub-pixel NCC registration, streaming HDR bracket fusion, synthetic calibration.
- **M10B** ([docs/milestones/M10B_GEOMETRY_AND_RECTIFICATION.md](../../docs/milestones/M10B_GEOMETRY_AND_RECTIFICATION.md)) — Quality-gated fusion (`L` 5/7 clean), `160 MP` `L+R` mosaic (`1.9295×`), divisive illumination flattening (`94.2%` std reduction), Radon V-fold rectification, line/pitch layout extraction.
- **M10C** ([docs/milestones/M10C_HYPOTHESIS_EVALUATION.md](../../docs/milestones/M10C_HYPOTHESIS_EVALUATION.md)) — Locked dual-scan forward-optics competing-hypothesis scoring with space-mask-matched empirical nulls (`N=100`).
- **M10D** ([docs/milestones/M10D_WORD_SWEEP_AND_V2_EVALUATION.md](../../docs/milestones/M10D_WORD_SWEEP_AND_V2_EVALUATION.md)) — Per-wing calibration, multiscale pitch tolerance, fixed-position single-word dictionary sweeps (45–104 words/slot), `PatchCorrelationIndex` + deterministic parallelism.
- **M11A** ([docs/milestones/M11A_WHITENED_OPTICS_AND_TYPEFACE_ID.md](../../docs/milestones/M11A_WHITENED_OPTICS_AND_TYPEFACE_ID.md)) — Pure-Rust 2D radix-2 FFT, empirical margin Super-XX grain PSD whitening, physical/Wiener PSF inversion, 5-family 1947 typeface library, isolated-letter Shannon channel capacity.
- **M11B** ([docs/milestones/M11B_ISI_WHITENED_MLSE_DECODER.md](../../docs/milestones/M11B_ISI_WHITENED_MLSE_DECODER.md)) — Per-typeface geometry fit, widened PSF (`radius=12`), strict 3-way Train/Val/Untouched split, ISI-aware 2D whitened MLSE decoder (Mode A certificates, hard-gated Mode B beam search, mandatory blank/phase-scrambled null controls, blind anchor recovery).

## CLI Reproduction

```powershell
# Validate archived manifest & 23-file raw catalog
.\target\release\nullwake.exe case validate --manifest cases\CASE-003-ROSWELL-RAMEY\case_manifest.json
.\target\release\nullwake.exe vision validate-catalog --catalog cases\CASE-003-ROSWELL-RAMEY\vision_catalog.json --verify-bytes

# Reproduce M10D / M11A / M11B evaluations against local rectified masters
.\target\release\nullwake.exe vision score-hypotheses --spec cases\CASE-003-ROSWELL-RAMEY\hypotheses\m10d_ramey_hypotheses_v2.locked.json --all runs\CASE-003-ROSWELL-RAMEY\m10b_geometry\rectified_All\rectified_flat_u16.tif --lr runs\CASE-003-ROSWELL-RAMEY\m10b_geometry\rectified_LR\rectified_flat_u16.tif --lr-scale 1.9295 --output runs\CASE-003-ROSWELL-RAMEY\m10d_hypotheses_v2
.\target\release\nullwake.exe vision word-sweep --spec cases\CASE-003-ROSWELL-RAMEY\hypotheses\m10d_ramey_word_sweeps_v1.locked.json --all runs\CASE-003-ROSWELL-RAMEY\m10b_geometry\rectified_All\rectified_flat_u16.tif --lr runs\CASE-003-ROSWELL-RAMEY\m10b_geometry\rectified_LR\rectified_flat_u16.tif --lr-scale 1.9295 --output runs\CASE-003-ROSWELL-RAMEY\m10d_word_sweeps
.\target\release\nullwake.exe vision calibrate-optics --spec cases\CASE-003-ROSWELL-RAMEY\optics\m11a_optics_benchmark_v1.locked.json --all runs\CASE-003-ROSWELL-RAMEY\m10b_geometry\rectified_All\rectified_flat_u16.tif --lr runs\CASE-003-ROSWELL-RAMEY\m10b_geometry\rectified_LR\rectified_flat_u16.tif --lr-scale 1.9295 --output runs\CASE-003-ROSWELL-RAMEY\m11a_optics
.\target\release\nullwake.exe vision decode-mlse --spec cases\CASE-003-ROSWELL-RAMEY\optics\m11b_ramey_mlse_v1.locked.json --all runs\CASE-003-ROSWELL-RAMEY\m10b_geometry\rectified_All\rectified_flat_u16.tif --lr runs\CASE-003-ROSWELL-RAMEY\m10b_geometry\rectified_LR\rectified_flat_u16.tif --lr-scale 1.9295 --case-dir cases\CASE-003-ROSWELL-RAMEY --output runs\CASE-003-ROSWELL-RAMEY\m11b_mlse
```
