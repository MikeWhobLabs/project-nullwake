# ADR-0001: Language split and configuration format

**Status:** Accepted  
**Date:** 2026-11-19

## Context

The planning document proposes Rust for the reproducible core and Python for later analysis. Configuration may be YAML or TOML.

## Decision

1. **Rust** implements the M0/M1 simulation core and CLI.
2. **TOML** is the experiment configuration format.
3. **JSON** is the structured run-output format.
4. **Python / Parquet / DuckDB** are deferred until analysis workloads exist.

## Consequences

- Idiomatic Rust tooling (`cargo test`, clap, serde).
- No Python toolchain required to validate M0/M1.
- Analysis stack can consume JSON now and Parquet later without changing the engine.
