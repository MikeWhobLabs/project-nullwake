# Numerical precision (movement + M5A terrain)

## Movement guarantees (unchanged)

- Positions stored as `f64` after **micrometre quantization** (`round(v * 1e6) / 1e6`).
- Distance budgets per segment use the same quantum.
- Axis-aligned walks at integer metres and integer seconds reach exact destinations.
- Non-finite coordinates are rejected at validation / action apply.
- Domain containment is checked on destinations; flat domains are convex.
- Movement distance is **horizontal planar** only — not 3D Euclidean or surface path length.

## Terrain sampling (M5A)

- Representation: IEEE-754 `f64`; operation order fixed in source (no parallel reductions).
- Analytical surfaces use closed-form derivatives.
- Raster: bilinear elevation; gradients = analytical derivatives of that interpolant within the selected cell.
- Acceptance tolerance for analytical O(1)–O(100) m tests: abs error ≤ `1e-12` (or relative ≤ `1e-12`).
- Hashing: canonical serde JSON via existing `hash_json`; legacy Flat omits new optional fields for digest stability.
- **No claim of bitwise cross-platform reproducibility** without dedicated multi-platform testing.

## Limitations

- Diagonal segments can accumulate up to ~1 µm of Euclidean error per segment relative to the ideal continuous path because intermediate points are quantized.
- Reported `travelled_m` on progress events is the quantized budget (or exact remaining on completion), not a re-measured post-quantization Euclidean delta.
- No arbitrary-precision / fixed-point type yet; rely on quantization + deterministic serde JSON hashing.
- Extremely large coordinates (|x|,|y| ≫ 1e9) are outside the intended synthetic domain and are not validated beyond finiteness and domain bounds.
- Raster gradients are discontinuous across cell edges for non-planar surfaces.
- Terrain surface distance is not implemented.

## Test coverage

See `crates/nullwake-sim/tests/gates_hardening.rs` for movement cases and `gates_m5a.rs` for terrain numerical gates.
