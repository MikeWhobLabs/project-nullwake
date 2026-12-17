# Evidence catalog schema v1

Rust: `nullwake_sim::evidence::EvidenceCatalog`  
Schema version: `1.0.0`

JSON bundle with BTreeMap-ordered `sources`, `evidence`, `claims`, and a sorted `edges` vector for canonical digests.

## Validation

`validate_catalog` checks schema versions, key/id consistency, dangling references, parent sources, derivation cycles, and embedded digests.

Invalid records fail with explicit diagnostics (`CatalogIssue` codes).

## Manifest

`EvidenceCatalogManifest` holds `catalog_digest`, counts, integrity note, and optional `trust_root`. Verification recomputes the digest; mismatch rejects.

See `docs/architecture/evidence-integrity.md`.
