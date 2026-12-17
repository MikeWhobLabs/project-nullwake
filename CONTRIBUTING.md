# Contributing to Project Nullwake

Thank you for contributing to Project Nullwake under MikeWhob Labs LLC.

## License

All contributions submitted for inclusion in Project Nullwake are governed by the **Apache License, Version 2.0** (see `LICENSE` and `NOTICE`). Do not submit third-party text, scans, or proprietary datasets without documented redistribution rights.

## Development Workflow

Requirements: Rust stable toolchain (`rustc >= 1.96.0`, `cargo >= 1.96.0`).

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
```

## Non-Negotiable Research Rules

1. **Do Not Mutate Locked Research Artifacts:** Never overwrite locked hypotheses, locked experiment definitions (`PredictionsLocked`), partition manifests, or frozen model packages in place. Always create a new versioned revision.
2. **Respect Exposure Boundaries (`M8E`):** Never add unexamined Voynich Manuscript folios, external Voynich corpora, or held-out M8E-B test material inside pull requests or test fixtures.
3. **Preservation Over Speculation:** Statistical fit, simulation similarity, or parameter reduction must never be labeled proof of historical causation or manuscript decipherment.
4. **Clean Portability:** Never hardcode local machine paths, usernames, hostnames, API tokens, or credentials.
