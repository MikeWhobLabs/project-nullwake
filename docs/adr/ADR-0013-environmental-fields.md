# ADR-0013: Spatial and temporal environmental fields (M5B)

**Status:** Accepted  
**Date:** 2026-11-19  
**Depends on:** ADR-0004, ADR-0012  
**Baseline:** `1063e52` (M5A)

## Context

Nullwake needs deterministic air-temperature and wind fields that vary in space and simulation time before coupling weather to physiology or movement. M1–M5A used constant ambient scalars only.

## Decision

### Architecture

Independent `EnvFieldState::sample(x_m, y_m, sim_unix_seconds) → EnvSample`.  
Querying does not mutate world state. Same `(x,y,t,config)` → same sample regardless of agents, inference, or call order.

Optional `[environment.weather]` in config. Absent → implicit constant field from legacy ambient parameters; `EnvironmentState.weather` omitted (legacy hash stability).

### Temporal precision

Authoritative simulation time is **integer Unix seconds** (`SimInstant.unix_seconds: i64`). Weather sampling takes that same `i64`. Fractional timestamps are **not** supported; there is **no silent rounding** of sample times. Sub-tick events within a second share that second’s weather sample.

### Temperature validity

Configuration rejects non-positive baseline temperatures where applicable. Independently, **every sample** rejects non-finite or ≤ 0 K results (`NonPositiveTemperature`), even when the field configuration itself is valid but spatial/temporal variation drives T out of range at a point.

### Units and wind

- Temperature: kelvin internally; Celsius at config/observation edges  
- Wind: `u` eastward, `v` northward (m/s), direction air moves **toward**  
- Meteorological direction: degrees clockwise from north **where wind comes from**  
- Calm: speed ≤ `1e-12` m/s → direction `None` (not an arbitrary heading)

### Models

| Kind | Method |
|---|---|
| `constant` | Exact T, u, v |
| `affine` | Exact linear space–time polynomials |
| `sinusoidal` | Exact smooth synthetic (validation only) |
| `grid` | Bilinear spatial, then linear temporal |

No GIS/NetCDF/GRIB import. No elevation-dependent weather.

### Observations

Agents receive only local ambient scalars at their position and decision timestamp. No grids, futures, or model parameters. Schema remains `1.3.0` field set.

### Hashing

- Legacy (no weather): `EnvironmentState` serialization unchanged → physical hashes preserved  
- Weather present: field stored on `EnvironmentState`; config digest always includes weather  
- Weather does not alter movement; trajectories can match across weather configs while digests differ

### Non-goals

Weather-dependent movement, heat transfer, wind chill, snow, turbulence, terrain shielding, historical reconstruction, M5C.

## Consequences

Weather is descriptive in M5B. M5C may consume local samples for exposure models without expanding observation surfaces.
