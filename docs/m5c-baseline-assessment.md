# M5C baseline assessment (Directive 020)

**Baseline:** `d79278329013d71db96ba2c7f6a2ee1b92078f91` (M5B)  
**Tree:** clean  
**Suites:** workspace **225** · HTTP **9** · release OK

## Current movement

| Topic | State |
|---|---|
| Distance | Horizontal planar via `Position2::move_toward` |
| Speed | Horizontal m/s |
| Clock | Integer Unix seconds; physics advances in sub-tick segments |
| Completion | When remaining horizontal distance hits 0 at segment end |
| Elevation | Unused by movement (terrain sample API exists) |

## Compatibility risks

1. Changing walk physics changes legacy hashes — must gate on `legacy_planar` default.
2. Integer-second clock: continuous `L/v` is not exact; document discrete surface-budget stepping (same policy as planar).
3. Observation/agent elevation fields must be optional (skip when absent) for digest stability.
4. Resource radius stays planar.
5. Weather must not affect movement.

## Approach

- Explicit `movement_mode`: `legacy_planar` (default) | `terrain_surface`
- Surface length ∫√(1+(dz/ds)²) ds with adaptive integration + raster cell splits
- Per-second surface budget = speed × dt; map to horizontal progress by binary search
- Ground elevation on agent/trajectory only in terrain_surface mode
