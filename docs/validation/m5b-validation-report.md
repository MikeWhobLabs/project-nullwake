# M5B validation report

**Date:** 2026-11-19  
**Baseline:** `1063e5266ae212d0838876a842e3a25236696443` (M5A)  
**Directive:** 018 — Spatial and Temporal Environmental Fields  
**Commit status:** locked under baseline review

## Implemented modules

| Module | Role |
|---|---|
| `env_fields` | Wind conventions, `EnvSample`, constant/affine/sinusoidal/grid models |
| `WeatherFieldConfig` on `EnvironmentParams` | Optional versioned weather block |
| `EnvironmentState::sample_weather` / `local_ambient` | Independent `(x,y,t)` sampling |
| Observation / PreDecisionSnapshot | Local ambient only; no grid leak |
| `tests/gates_m5b.rs` | Gates A–T + experiments 001–012 |
| ADR-0013 | Field architecture and hashing semantics |

## Sampling architecture

`EnvFieldState::sample(x, y, t)` is pure w.r.t. world mutation. Same inputs → same sample regardless of agents/inference. Legacy configs omit `[environment.weather]`; ambient constants remain authoritative and `EnvironmentState.weather` is absent (hash-stable).

## Temperature and wind conventions

| Quantity | Convention |
|---|---|
| Temperature | Kelvin internal; °C at config/observation |
| Sample-time T | Non-finite or ≤ 0 K → `NonPositiveTemperature` (even if config validated) |
| `u`, `v` | Eastward / northward velocity (toward) |
| Direction | Meteorological from-direction, ° CW from north |
| Calm | speed ≤ `1e-12` m/s → direction `None` |

## Temporal precision

Authoritative time is integer Unix seconds (`i64`). Weather `sample(..., sim_unix_seconds: i64)` uses that representation directly — **no fractional timestamps**, **no silent rounding**. Intermediate integer times (e.g. t=50 between grid slices 0 and 100) interpolate temporally; the echoed sample timestamp equals the requested integer.

## Analytical validation

Tolerances: temperature abs ≤ `1e-9` K; wind abs ≤ `1e-12` m/s.

| Exp | Result |
|---|---|
| 001 Constant | Matches −20 °C / u=5 / v=0; legacy ambient OK |
| 002 Affine | Exact T/u/v at test points |
| 003 Sinusoidal | Exact wave evaluation |
| 004 Grid←affine | Bilinear+linear reproduces affine within tol |
| 005/006 Boundaries | Nodes OK; exterior spatial/temporal rejected |
| 007 Wind | Cardinal + round-trip + calm undefined |
| 012 Invalid | spacing/times/T0/period rejected |

## Resolution sensitivity (exp 008)

Sinusoidal reference vs gridded approx:

| Grid | Max \|ΔT\| (K) | Max \|Δu\| (m/s) |
|---|---|---|
| Coarse (25 m, Δt=300 s) | 4.619 | 1.848 |
| Fine (5 m, Δt=100 s) | 0.619 | 0.248 |

Fine improves both. Two resolutions show improvement; not a fitted convergence order.

## Tests

| Suite | Result |
|---|---|
| Workspace | **225** passed (incl. 20 `gates_m5b`) |
| HTTP | **9** passed |
| Release | OK |
| Gates A–T | Pass |
| Sample-time T ≤ 0 K | Rejected (`NonPositiveTemperature`) |
| Temporal precision | Integer Unix seconds; no silent rounding |

## Replay and provenance

- Dual affine runs: identical `final_state_hash` / `config_digest`
- Parameter / grid value changes alter digests
- Authenticated decision tamper rejected when decision log present
- Hashing: legacy omits `weather`; weather-enabled stores field on `EnvironmentState`; config digest always distinguishes configs

## Legacy compatibility

- Walk final `(60,20)`; hash `913f1090…6440` unchanged
- Weather-on walk: same trajectory, different `config_digest` (no movement coupling)

## Performance

### Simulation (release, warmup 1, n=5)

| Config | mean_ms |
|---|---|
| Legacy flat env | 0.025 |
| M5B constant weather | 0.031 |
| M5B affine weather | 0.033 |

### Sampling (release, n=200 000, `black_box`)

| Model | mean ns/sample |
|---|---|
| Constant | 50.6 |
| Affine | 57.8 |
| Sinusoidal | 84.6 |

No thresholds asserted.

## Scientific limitations

- Synthetic fields only — not historical weather  
- No weather→movement / physiology / snow / turbulence / terrain shielding  
- No GIS/NetCDF/GRIB import  
- No elevation-dependent lapse rates  
- Observation schema still scalars only (no calm `Option` on observation; calm → speed 0, direction 0 placeholder; `EnvSample` carries `Option`)

## Recommended M5C prerequisites

1. Consume local `EnvSample` for exposure / heat-loss with explicit coupling flags  
2. Keep observation surface bounded  
3. Separate physical-effect validation from field geometry tests  
4. Do not import real weather datasets until provenance + CRS contracts exist  

## Working tree

Locked from baseline `1063e52` after final validation. Do not begin M5C without an explicit directive.
