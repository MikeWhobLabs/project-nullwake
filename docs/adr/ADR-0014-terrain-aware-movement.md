# ADR-0014: Terrain-aware movement and surface traversal (M5C)

**Status:** Accepted  
**Date:** 2026-11-19  
**Depends on:** ADR-0004, ADR-0012, ADR-0013  
**Baseline:** `d792783` (M5B)

## Context

Nullwake needs deterministic movement along terrain surfaces with numerically validated path lengths and travel times. Prior milestones used horizontal planar distance only. Geometry must not be confused with human walking physiology.

## Decision

### Movement modes

Config field `simulation.movement_mode` (default `legacy_planar`):

| Mode | Speed meaning | Path length |
|---|---|---|
| `legacy_planar` | Horizontal m/s | Horizontal planar distance |
| `terrain_surface` | Surface m/s | `L = ∫ √(1+(dz/ds)²) ds` along the straight horizontal path |

Legacy configs omit the field and retain planar semantics and hashes.

### Ground elevation

Authoritative horizontal position remains `(x,y)`. In `terrain_surface` mode the ground-contact elevation is `z_ground = terrain.sample(x,y).elevation_m`, stored optionally on agent/trajectory state. No jump/fly/climb; no agent-relative vertical offset.

### Surface geometry

For a straight horizontal segment of length `D` with unit direction `(dx̂, dŷ)`:

- Inclined plane `z = ax + by + c`: `L = D √(1 + (a·dx̂ + b·dŷ)²)` (directional slope, not max slope).
- Contour paths (direction ⊥ gradient) incur no extra length from surrounding steepness.
- Flat / analytical flat: `L = D`.
- Quadratic `z = a x²` along +x: closed form  
  `F(x) = ½ x √(1+4 a² x²) + asinh(2 a x)/(4 a)` (`a ≠ 0`); `L = |F(x₁)-F(x₀)|`. Flat limit `a → 0` is `|x₁-x₀|`.

### Numerical integration

- Method: adaptive Simpson with Richardson extrapolation per segment.
- Defaults: `abs_tol = rel_tol = 1e-9`, `max_evals = 100_000`, `max_depth = 48`.
- Raster: split the domain at cell-boundary crossings; do not assume smooth gradients across bilinear edges.
- Node- and corner-aligned paths are deterministic; forward/reverse lengths match.
- Failure: explicit `SurfaceIntegrationFailed` / `InvalidTerrainPath` rejection — no silent clamp, no partial authoritative mutation on failed walk start.
- Floating-point: micrometre position quantization preserved; surface length enforced `L ≥ D` within tolerance.

### Intermediate progress

Horizontal progress is the unique point on the straight corridor whose surface length from the start equals the consumed surface budget (binary search). Intermediate `(x,y)`, ground elevation, and accumulated surface distance are validated against independent integrals; stop/cancel leaves the agent at that intermediate pose without teleporting to the target.

### Completion-time quantization

Authoritative clock is integer Unix seconds. Continuous ideal `t = L/v` is not represented exactly. **No fractional-time scheduling in M5C.**

**Policy (terrain_surface):** schedule a physics breakpoint at  
`t_complete = t_now + ceil(remaining_surface / speed)`.  
Completion events use that integer second. Position does not overshoot the destination. Surface distance consumed equals path length (within tolerance), not the inflated integer-second budget.

**Bound:** for positive-duration movement with 1-second resolution,  
`0 ≤ ceil(L/v) − L/v < 1`.  
Example: L ≈ 44.721359549 → scheduled T=45 → error ≈ 0.279 s < 1 s.

**Policy (legacy_planar):** unchanged — completion stamped at the end of the physics segment that exhausts remaining horizontal distance (no new walk breakpoints), preserving M0–M5B hashes.

**Repeated movements:** each walk independently ceil-quantizes. Worst-case schedule lag vs continuous ideal accumulates by almost 1 s per walk (not per tick). Physical surface distance does **not** accumulate rounding slack — only completion timestamps shift later.

**Arrival ordering / contention:** agents whose continuous arrivals fall in `(n−1, n]` share completion second `n`. Resource arbitration and event ordering at that second remain agent-id / existing total-order rules. Quantization can collapse near-simultaneous continuous arrivals onto the same integer second; it cannot invent earlier arrivals.

### Observation boundaries

Optional fields (omitted when absent; observation schema version remains `1.3.0` for digest stability):

- `ground_elevation_m`
- `movement_mode`
- `local_terrain_slope_deg`
- `remaining_surface_distance_m`

No remote terrain queries, grids, or future weather. Intermediate observations must not report the destination or stationary completion before the scheduled completion second.

### Interaction with other systems

- Resolver remains authoritative for movement.
- Resource interaction distance stays **horizontal planar**.
- Weather fields remain descriptive and do not alter speed or path length.
- Replay and authenticated decision provenance unchanged in contract.

### Scientific limitations

- Straight-line horizontal corridors only (no pathfinding around nonconvex obstacles).
- No physiological uphill/downhill cost, fatigue, slipping, or wind resistance.
- Surface length is geometry, not metabolic energy.
- Raster accuracy limited by grid resolution and bilinear model.
- Integer-second ceil quantization of completion times.

## Consequences

- M5D may add effort/cost models on top of surface distance without redefining geometry.
- Do not claim human locomotion realism from M5C alone.
