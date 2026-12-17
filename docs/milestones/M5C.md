# M5C — Terrain-Aware Movement and Surface Traversal

**Status:** Complete (final audit passed)  
**Directive:** 020  
**Baseline:** `d792783` (M5B)

## In scope

- Explicit `legacy_planar` / `terrain_surface` movement modes
- Surface path length `L = ∫ √(1+(dz/ds)²) ds`
- Adaptive Simpson integration with raster cell splits
- Ground-contact elevation on agent/trajectory (terrain_surface)
- Integer-second ceil completion breakpoints for terrain_surface
- Experiments 001–014 and gates A–T
- ADR-0014

## Out of scope

Physiology, fatigue, weather→speed, slipping, falling, collisions, pathfinding, M5D.

## Validation

See `docs/validation/m5c-validation-report.md` and `crates/nullwake-sim/tests/gates_m5c.rs`.
