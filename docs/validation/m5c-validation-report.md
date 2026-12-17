# M5C validation report

**Directive:** 020 (+ final audit)  
**Baseline HEAD:** `d79278329013d71db96ba2c7f6a2ee1b92078f91` (M5B)  
**Status:** Complete (M5C locked on `master`)

## Suites

| Suite | Result |
|---|---|
| Workspace tests | **255** passed |
| Feature-gated HTTP | **9** passed |
| Release build | OK |
| `gates_m5c` | **24** (20 gates A–T + 4 audit) |
| `surface_path` unit | **6** |

## 1. Clock-quantization findings

| Check | Result |
|---|---|
| Ideal L≈44.721 → schedule T=45 | Pass |
| `0 ≤ ceil(L/v)−L/v < 1` | Pass (err≈0.279 s) |
| Surface budget not exceeded | Pass (`cum ≤ L + tol`) |
| No post-arrival surface accumulation | Pass |
| Completion event / stationary / position consistent | Pass at T=45 |
| No premature destination before T | Pass |
| Fractional-time scheduling | **Not introduced** |

**Repeated walks:** schedule lag vs continuous ideal can accumulate by almost 1 s per walk; physical distance does not.

**Contention:** continuous arrivals in `(n−1, n]` share second `n`; existing arbitration applies.

## 2. Intermediate-position validation

| Check | Curved | Raster |
|---|---|---|
| Partial surface budget → horizontal progress | Pass | Pass |
| Accumulated surface vs independent integral | Pass | Pass |
| Ground elevation at intermediate | Pass | — |
| Stop mid-path (no teleport) | Pass | — |
| No overshoot / premature arrival | Pass | Pass |

## 3. Closed-form quadratic errors

`z = a x²`, `a=0.001`, path x∈[10,50]:

| Reference | abs error vs adaptive |
|---|---|
| Closed form `F(x₁)−F(x₀)` | ≤ `abs_tol` (1e-9 default; 1e-12 in gate) |
| Reverse direction | same |
| `a=0` flat limit | exact `D=40` |
| Trapezoid n=1e5 (secondary) | < 1e-6 |

## 4. Raster edge cases

| Case | Result |
|---|---|
| Cell-crossing segment count ≥ 2 | Pass |
| Node-aligned path deterministic | Pass |
| Corner diagonal deterministic; forward=reverse | Pass |
| `max_evals` exhaustion → `ToleranceNotMet` | Pass |
| Failed walk start → no position/intent mutation | Pass |

## 5. Performance interpretation

Matched fixtures `bench_m5c_planar` vs `bench_m5c_surface_flat` (same duration/step/seed/path; mode only differs). Flat surface produces identical trajectories/event counts; overhead is algorithmic (surface length / advance), not longer scenarios.

Release bench (warmup=1, iterations=5), previously measured:

| Scenario | mean_ms | notes |
|---|---|---|
| Legacy planar | 0.280 | matched baseline |
| Surface flat | 0.480 | ~1.7× planar (same events) |
| Inclined | 0.679 | longer path / same harness |
| Curved | 1.618 | adaptive integration |
| Raster | 4.446 | cell splits + bilinear samples |
| Multi×3 inclined | 2.161 | 3 agents |

No performance thresholds asserted.

## Compatibility hashes

| Config | `final_state_hash` |
|---|---|
| `synthetic_agent_walk.toml` | `913f1090ea6f686ad93b5d602d574d152130037eba6a4ea682d096dc70ca6440` |
| `m5c_exp002_uphill.toml` | `b15ff071eb9117e2882530bee04a22e057f6c8f03e241c2c6ff0cc0877bb9f37` |

## Remaining numerical limitations

- Straight corridors only; convex AABB domain assumption for path validity
- Integer-second ceil completion (bound < 1 s per walk)
- Raster fidelity limited by spacing / bilinear model
- Binary-search mapping budget→horizontal progress to integration + position quantum tolerance
- No physiology / weather→speed / M5D

## M5D prerequisites

Effort/cost models may consume surface distance; must not redefine geometry or planar resource radii.
