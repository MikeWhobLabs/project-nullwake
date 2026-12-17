# ADR-0002: RNG and determinism contract

**Status:** Accepted  
**Date:** 2026-11-19

## Context

Reproducibility requires explicit seeding and stable ordering. Cross-platform bitwise equality is fragile.

## Decision

1. Use `rand_chacha::ChaCha8Rng` seeded per run (`u64`).
2. M1 prescribed environment fields **do not** draw from the RNG.
3. Same-platform, same-build reproducibility is exact (SHA-256 over canonical serde JSON of semantic state).
4. Cross-platform comparisons, when needed later, will use documented tolerances — not promised in M1.
5. Wall-clock timestamps and filesystem paths are non-semantic metadata and are excluded from compare.

## Consequences

- Gate D expects identical outputs across seeds until stochastic models exist.
- Future subsystems should take dedicated child streams rather than a global RNG.
