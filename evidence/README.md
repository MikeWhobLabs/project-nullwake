# Evidence registry

Provenance templates, schema references, and **synthetic** fixtures only.

**Do not invent historical evidence records** (including Dyatlov Pass materials).

## Layout

| Path | Purpose |
|---|---|
| `templates/` | Legacy simulation-parameter provenance template |
| `fixtures/CASE-SYN-001/` | Fictional M6A case (`catalog.json` + manifest) |
| `fixtures/CASE-SYN-001-U/` | M6B uncertainty companion (does not modify CASE-SYN-001) |

Regenerate the synthetic case:

```bash
cargo run -p nullwake -- evidence write-fixture --output evidence/fixtures/CASE-SYN-001/catalog.json
```

See ADR-0017 and `docs/schemas/evidence-*.md`.
