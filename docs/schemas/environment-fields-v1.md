# Environmental fields schema v1.0.0 (M5B)

Rust: `nullwake_sim::env_fields::{WeatherFieldConfig, EnvFieldState, EnvSample}`

Optional under `[environment.weather]`. Absent → legacy constant ambient.

## Kinds

| `type` | Notes |
|---|---|
| `constant` | `temperature_c`, `wind_u_m_s`, `wind_v_m_s` |
| `affine` | Linear space–time T/u/v with explicit coefficient units |
| `sinusoidal` | Smooth synthetic validation field |
| `grid` | Node-centered; time-major then row-major arrays |

## Sampling

`sample(x_m, y_m, sim_unix_seconds)` — no silent clamp; calm direction is `null`/absent.

Interpolation (grid): bilinear in space, then linear in time (`bilinear_spatial_linear_temporal`).

## Provenance categories

`synthetic_constant` · `synthetic_analytical` · `synthetic_gridded` · reserved `external_dataset`
