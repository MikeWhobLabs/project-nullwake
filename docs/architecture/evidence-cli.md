# Evidence CLI reference (M6A)

```bash
nullwake evidence validate --catalog <path>
nullwake evidence list-sources --catalog <path>
nullwake evidence list-evidence --catalog <path>
nullwake evidence inspect-claim --catalog <path> --claim <id>
nullwake evidence trace-provenance --catalog <path> --kind source|evidence|claim --id <id>
nullwake evidence find-claims --catalog <path> [--subject <s>] [--type <t>]
nullwake evidence conflicts --catalog <path>
nullwake evidence unknowns --catalog <path>
nullwake evidence verify --catalog <path> --manifest <path>
nullwake evidence digest --catalog <path> [--report]
nullwake evidence write-fixture --output <path>
```

Output order is deterministic (BTreeMap / sorted edges). Invalid catalogs fail with diagnostics.

Write the synthetic case:

```bash
cargo run -p nullwake -- evidence write-fixture --output evidence/fixtures/CASE-SYN-001/catalog.json
```
