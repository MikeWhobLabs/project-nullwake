# M5A validation report

**Date:** 2026-11-19  
**Baseline:** `ec045653f1ed38950b164799bff4bea21e9da4f8` (M4D)  
**Directive:** 016 — Terrain Geometry and Coordinate Foundations  
**Commit status:** locked under baseline review

## Implemented modules

| Module | Role |
|---|---|
| `coords::CoordinateReference` | Versioned local Cartesian frame (+x east, +y north, +z up) |
| `terrain` (expanded) | Analytical flat / inclined / quadratic + raster bilinear |
| `TerrainState::sample` | Deterministic elevation, gradient, slope, normal |
| `space` distance helpers | Planar (movement) vs 3D Euclidean (helper) |
| `tests/gates_m5a.rs` | Gates A–R + experiments 001–010 |
| ADR-0012 | Coordinate + terrain contracts |

## Coordinate-system contract

- ID: `nullwake_local_cartesian_v1` · schema `1.0.0`
- Units: metre (horizontal and vertical)
- Right-handed; origin explicit in `LocalOrigin`
- Geographic metadata optional; conversion **not** implemented
- Movement distance remains **horizontal planar** (not replaced by 3D or surface distance)

## Terrain model types

| Model | Sampling | Derivatives |
|---|---|---|
| Legacy `flat` (schema 1.0.0) | Constant elevation | Exact zero |
| `analytical_flat` | Exact | Exact zero |
| `inclined_plane` | Exact `ax+by+c` | Exact `(a,b)` |
| `quadratic_bowl` | Exact `ax²+by²+c` | Exact `(2ax,2by)` |
| `raster_grid` | Bilinear, node-centered | Cell-local bilinear derivatives |

Legacy Flat `TerrainState` omits M5A-only fields → hashed env state stays compatible for M0–M4D configs.

## Sampling / interpolation rules

- No silent clamp; out-of-domain / non-finite → explicit `TerrainSampleError`
- Raster max-edge: last cell (one-sided)
- Gradient discontinuities across raster cell edges for non-planar data are expected
- Normals upward: ∝ `(-∂z/∂x, -∂z/∂y, 1)` then unit-length

## Numerical error measurements

Tolerance for analytical O(1)–O(100) domains: **abs ≤ 1e-12** (f64 scale), or relative ≤ 1e-12 when |expected| is meaningful.

| Experiment | Result |
|---|---|
| 001 Flat | elevation=100, gradient=0, slope=0, normal≈(0,0,1) — pass |
| 002 Inclined | matches analytical z, (a,b), atan(‖g‖), normal — pass |
| 003 Quadratic | multi-point derivative match — pass |
| 004 Raster plane | bilinear reproduces plane elev+grad within 1e-12 — pass |
| 005 Boundaries | nodes/edges/corners OK; exterior + NaN rejected — pass |

## Resolution sensitivity (exp 006)

Quadratic bowl, sample set of 4 interior points:

| Grid | Spacing | Max \|Δz\| | Max \|Δ∇\| |
|---|---|---|---|
| Coarse 5×5 | 25 m | 4.5×10⁻¹ | 5.0×10⁻² |
| Fine 21×21 | 5 m | 1.875×10⁻² | 1.0×10⁻² |

Fine errors are smaller (elevation ≈24×, gradient 5×). **Two resolutions demonstrate improvement, not a fitted convergence order.** Expected bilinear elevation error scales ~O(h²) for smooth C² surfaces; do not treat the ratio as a proof of asymptotic rate.

## Tests

| Suite | Result |
|---|---|
| `cargo test --workspace` | **205** passed (incl. 18 `gates_m5a`) |
| HTTP `gates_m3b_http` | **9** passed |
| Release build | OK |
| Gates A–R | Pass |
| Exp 001–010 | Pass |

## Legacy compatibility

- M0–M4D configs load; movement planar semantics unchanged
- `synthetic_agent_walk` final `(60,20)`; dual-run compare `identical`
- Observation schema still `1.3.0`; no terrain grid / elevation array in agent observations
- Legacy Flat schema `1.0.0` instantiate path preserved

## Replay hashes (terrain-enabled / legacy)

| Run | `final_state_hash` |
|---|---|
| m5a-exp001 analytical flat | `517a89d0dc1ff821a44f8cf5b80bd6135bc8f689fc52f24309dcd9b7e8ca765a` |
| m5a-exp002 inclined | `cf62b77755549c8600c1c7b881ec1b8da842fae87420161b616f4cb5061ce087` |
| m5a-exp003 quadratic | `9105b8727e19a1e2cf73c27f2986fb9fb90a9d4ea6c11bd32b8ed19b4c290f0b` |
| synthetic_agent_walk (legacy) | `913f1090ea6f686ad93b5d602d574d152130037eba6a4ea682d096dc70ca6440` |

Identical dual runs match for inclined (gate O) and legacy walk.

## Performance

### Full simulation (release, warmup 1, iterations 5)

| Config | mean_ms | min_ms | max_ms |
|---|---|---|---|
| Legacy flat env (3600 s) | 0.026 | 0.025 | 0.027 |
| Analytical flat (60 s) | 0.011 | 0.011 | 0.013 |
| Inclined (60 s) | 0.012 | 0.011 | 0.018 |
| Quadratic (60 s) | 0.012 | 0.011 | 0.013 |

### Sampling microbench (release, n=200 000 samples)

| Model | mean ns/sample |
|---|---|
| Analytical flat | 28.3 |
| Inclined | 32.6 |
| Quadratic | 31.6 |
| Raster fine (5 m) | 46.6 |
| Raster coarse (25 m) | 46.6 |

No performance thresholds asserted. Not a claim of cross-platform bitwise reproducibility.

## Scientific limitations

- Synthetic terrain only — not Dyatlov / DEM geography
- No GIS import, reprojection, or geographic conversion
- Raster derivatives discontinuous at cell edges for curved surfaces
- Terrain surface path length not implemented
- Slope does not affect movement, energy, or navigation (M5A)
- Agent height-above-ground / world-z not introduced into `Position2`
- f64 + micrometre quantization; no arbitrary-precision terrain math

## Recommended M5B prerequisites

1. Consume `TerrainSample` for optional slope-aware movement with explicit config flags
2. Distinguish ground elevation vs agent height-above-ground vs world-z without reinterpreting `Position2`
3. Define surface-distance / effort models with separate validation from geometry
4. Keep observation exposure bounded (local ground sample only if justified)
5. Do not import real DEM until provenance + coordinate conversion contracts exist

## Working tree

Locked from baseline `ec04565` after final validation. Do not begin M5B without an explicit directive.
