# M5A baseline assessment (Directive 016)

**Baseline:** `ec045653f1ed38950b164799bff4bea21e9da4f8` (M4D)  
**Tree:** clean at assessment  
**Suites:** workspace **187** pass · HTTP **9** pass · release OK

## Existing coordinate / terrain assumptions

| Topic | Current state |
|---|---|
| Frame | Local metres; +x east, +y north; origin SW corner of flat grid (`space.rs`) |
| Vertical | Flat `elevation_m` stored per cell; unused by movement |
| Quantization | Micrometre (`1e-6` m) on positions/distances |
| Movement distance | 2D planar Euclidean only |
| Terrain | `TerrainKind::Flat` only; schema `1.0.0` |
| Hash coupling | `TerrainState` inside `EnvironmentState` → `final_state_hash` |

## Compatibility risks

1. Expanding `TerrainState` serialization changes `final_state_hash` for legacy flats unless new fields are omitted for Flat 1.0.0.
2. Changing `DomainBounds::from_terrain` for non-flat models must leave Flat domain math identical (`width*cell_size`).
3. Movement must stay 2D planar — no slope speed coupling.
4. Observation schema must not gain hidden full-terrain access.
5. Config digest already includes `[terrain]` — new kinds/params intentionally change digests.

## Approach

- Keep Flat schema `1.0.0` instantiate path byte-compatible in hashed `TerrainState`.
- Add versioned coordinate reference + analytical/raster models under terrain schema `1.1.0`.
- Sampling API on authoritative terrain; no policy mutation; no observation terrain grid.
- Document planar vs 3D vs surface distance; do not replace planar movement semantics.
