# M4A matched performance baseline

**No regression threshold asserted.**

## Hardware / runtime

| Item | Value |
|---|---|
| Host | Reference workstation (Windows 11 Pro 10.0.26200) |
| Toolchain | rustc (workspace) / `x86_64-pc-windows-msvc` |
| Engine | nullwake-sim 0.1.0 |
| Date | 2026-11-19 |
| Build | release |

## Matched methodology

- `duration_seconds = 120`, `time_step_seconds = 10` â†’ **12 ticks**
- warmup 2, iterations 10
- Timed path: `SimulationEngine::run`

Configs under `configs/examples/bench_m4a_*.toml`.

## Results

| Config | mean_ms | min_ms | max_ms |
|---|---:|---:|---:|
| env only | 0.026 | 0.026 | 0.027 |
| 1 autonomous agent | 0.051 | 0.043 | 0.075 |
| 2 autonomous agents | 0.087 | 0.074 | 0.121 |
| 4 autonomous agents | 0.127 | 0.106 | 0.172 |
| 9 autonomous agents | 0.277 | 0.225 | 0.313 |

Cost scales roughly with agent count at this tick budget; still sub-millisecond on this host.
