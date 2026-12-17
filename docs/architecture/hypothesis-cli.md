# Hypothesis CLI (M6D)

```bash
cargo run -p nullwake -- hypothesis validate-fixtures
cargo run -p nullwake -- hypothesis inspect
cargo run -p nullwake -- hypothesis inspect-predictions --set PS-H1-v1
cargo run -p nullwake -- hypothesis compare-demo --output runs/m6d-demo
cargo run -p nullwake -- hypothesis discriminating
cargo run -p nullwake -- hypothesis assumptions
cargo run -p nullwake -- hypothesis verify
cargo run -p nullwake -- hypothesis write-fixture --output evidence/fixtures/CASE-SYN-H
```

Deterministic ordering. Explicit errors for unknown sets, invalid revisions, and unsupported observables.

*(CASE-001 historical ingestion/exercise commands are omitted from the public distribution; synthetic fixtures cover all hypothesis contract validation.)*
