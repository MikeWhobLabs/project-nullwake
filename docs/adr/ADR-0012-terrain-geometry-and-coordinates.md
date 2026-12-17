# ADR-0012: Terrain geometry and coordinate foundations (M5A)

**Status:** Accepted  
**Date:** 2026-11-19  
**Depends on:** ADR-0004  
**Baseline:** `ec04565` (M4D)

## Context

Nullwake needs numerically validated elevation and slope before terrain-dependent movement, weather, or historical geography. M1 provided only a flat constant-elevation grid used for domain bounds.

## Decision

### Coordinate system

Local right-handed Cartesian frame (`nullwake_local_cartesian_v1`):

- +x east, +y north, +z up (metres)
- Explicit versioned `CoordinateReference` with optional geographic metadata
- Geographic metadata does **not** implement conversion; `conversion_implemented` must be false

Internal movement continues to use 2D positions. Distances:

| Kind | Status |
|---|---|
| Horizontal planar `(x,y)` | Authoritative for movement |
| Euclidean 3D | Helper only |
| Terrain surface path length | Implemented in M5C (`surface_path`; see ADR-0014) |

### Terrain models

Schema `1.1.0` (legacy Flat `1.0.0` still accepted):

- Analytical flat `z = c`
- Inclined plane `z = ax + by + c`
- Quadratic bowl `z = a x² + b y² + c`
- Raster grid: node-centered, bilinear interpolation, cell-local analytical derivatives of the interpolant

Legacy `Flat` instantiate omits M5A-only `TerrainState` fields so hashed environment state stays stable for M0–M4D configs.

### Sampling semantics

- Deterministic for identical `(x,y)` and config
- Out-of-domain and non-finite inputs return explicit errors (no silent clamp)
- Raster max-edge uses the last cell (one-sided); gradient discontinuities across cell edges are expected for non-planar surfaces
- Normals are upward unit vectors ∝ `(-∂z/∂x, -∂z/∂y, 1)`

### Provenance

Categories: `synthetic_analytical`, `synthetic_raster`, reserved `external_dataset`. Synthetic surfaces are never labeled measured geography. `data_digest` fingerprints geometry parameters/elevations.

### Non-goals (M5A)

Terrain-dependent movement, weather, snow, physiology, collisions, GIS import, reprojection, Dyatlov geography.

## Consequences

- Policies cannot mutate terrain; observations do not expose terrain grids.
- Slope is available via sampling API but does not alter walk speed.
- M5B may consume these samples for movement/effort models.
