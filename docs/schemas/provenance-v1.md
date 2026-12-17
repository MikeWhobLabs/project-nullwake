# Provenance and uncertainty model v1

Rust type: `nullwake_sim::provenance::Provenance`

## Evidence class

| Value | Meaning |
|---|---|
| `documented_observation` | Primary documented observation |
| `derived_measurement` | Derived by a stated method |
| `scientific_estimate` | Estimate with method + uncertainty |
| `experimental_assumption` | Controlled experimental assumption |
| `speculative_hypothesis` | Parameter under hypothesis test |
| `synthetic_fixture` | Engine/validation fixture — not historical |

## Uncertainty

Optional `absolute` and/or `relative` half-widths plus notes.

## Rule

Simulated outcomes are never labeled as historical facts. Synthetic fixtures must use `synthetic_fixture`.
