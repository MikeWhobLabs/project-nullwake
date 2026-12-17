# Terrain schema (M5A)

**Config schema versions:** `1.0.0` (legacy Flat only) · `1.1.0` (analytical + raster)  
**Coordinate reference schema:** `1.0.0` (`nullwake_local_cartesian_v1`)

Rust: `nullwake_sim::terrain::{TerrainConfig, TerrainState}` · `nullwake_sim::coords::CoordinateReference`

## Models

| `kind.type` | Equation / method | Provenance category |
|---|---|---|
| `flat` | Constant elevation grid (legacy domain) | synthetic (legacy) |
| `analytical_flat` | `z = elevation_m` | `synthetic_analytical` |
| `inclined_plane` | `z = a x + b y + c` | `synthetic_analytical` |
| `quadratic_bowl` | `z = a x² + b y² + c` | `synthetic_analytical` |
| `raster_grid` | Node-centered bilinear | `synthetic_raster` |

## Sampling

`TerrainState::sample(x_m, y_m) -> TerrainSample | TerrainSampleError`

Returns elevation, `dz/dx`, `dz/dy`, gradient magnitude, slope (rad/deg), upward unit normal.  
Errors: non-finite coordinates, out of domain, non-finite results. **No silent clamping.**

Raster gradients are analytical derivatives of the bilinear interpolant within the selected cell (`bilinear_cell_local`). Max-edge uses the last cell (one-sided).

## Distance kinds

See ADR-0012. Movement still uses horizontal planar distance only.

## Provenance

`data_digest` fingerprints geometry. Synthetic surfaces must not be labeled measured geography. `external_dataset` is reserved and unused in M5A.
