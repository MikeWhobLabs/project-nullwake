# M1 baseline performance (Gate H)

**No performance target asserted** â€” measurement only.

## Hardware / runtime

| Item | Value |
|---|---|
| Host | Reference workstation (Windows 11 Pro 10.0.26200) |
| CPU | Intel Core i9-14900K |
| RAM | ~64 GiB |
| Toolchain | rustc 1.96.0 (`x86_64-pc-windows-msvc`) |
| Engine | nullwake-sim 0.1.0 |
| Date | 2026-11-19 |

## Methodology

```bash
cargo run -p nullwake --release -- benchmark \
  --config configs/examples/synthetic_flat_env.toml \
  --warmup 2 \
  --iterations 10
```

- Config: 3600 s duration, 60 s step â†’ 60 ticks; 20Ã—20 flat terrain
- Timed path: `SimulationEngine::run` only
- Warmup iterations discarded
- RSS / CPU counters not instrumented in M1

## Results

| Build | mean_ms | min_ms | max_ms |
|---|---:|---:|---:|
| debug | 0.516 | 0.507 | 0.534 |
| release | 0.020 | 0.020 | 0.021 |
