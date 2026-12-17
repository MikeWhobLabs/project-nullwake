# M2 matched performance baseline

**No regression threshold asserted.**

## Hardware / runtime

| Item | Value |
|---|---|
| Host | Reference workstation (Windows 11 Pro 10.0.26200) |
| CPU | Intel Core i9-14900K |
| RAM | ~64 GiB |
| Toolchain | rustc 1.96.0 (`x86_64-pc-windows-msvc`) |
| Engine | nullwake-sim 0.1.0 |
| Date | 2026-11-19 |

## Matched methodology

Identical duration/step for all three:

- `duration_seconds = 120`
- `time_step_seconds = 10` â†’ **12 ticks**
- warmup 2, iterations 10
- Timed path: `SimulationEngine::run` (full state evolution)

Configs:

1. `configs/examples/bench_matched_env.toml` â€” environment only
2. `configs/examples/bench_matched_stationary.toml` â€” one waiting agent
3. `configs/examples/bench_matched_moving.toml` â€” one walking agent

## Results

| Config | Build | mean_ms | min_ms | max_ms |
|---|---|---:|---:|---:|
| env only | release | 0.039 | 0.026 | 0.056 |
| stationary agent | release | 0.036 | 0.032 | 0.045 |
| moving agent | release | 0.042 | 0.036 | 0.069 |
| env only | debug | 0.719 | 0.701 | 0.741 |
| stationary agent | debug | 0.782 | 0.761 | 0.838 |
| moving agent | debug | 0.797 | 0.758 | 0.901 |

Agent overhead is small at this scale; moving â‰ˆ stationary within noise in release.
