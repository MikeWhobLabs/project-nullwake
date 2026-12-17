# M6E experiment runbook

**Directive:** 034  
**Baseline:** `efdae55615a5edae74114acd9e3b3c5eb342015d`

## Synthetic fixture

```bash
cargo run -p nullwake -- ingest validate-fixtures --store ./tmp/syn-store --output ./tmp/syn-out
cargo run -p nullwake -- ingest export-report --catalog ./tmp/syn-out/ingest_catalog.json
cargo run -p nullwake -- ingest verify-manifest --catalog ./tmp/syn-out/ingest_catalog.json --manifest ./tmp/syn-out/ingest_manifest.json
```

## CASE-001 archival pilot

CASE-001 historical acquisition/staging commands and frozen snapshots are retained in the private archival workspace (`DATA_PROVENANCE.md`). All synthetic M6E gates run cleanly offline without archival data:

```bash
cargo test -p nullwake-sim --test gates_m6e
```

Passage coverage is assessed separately from locator geometry. Machine-assisted assessments never set human attestation.

## Review decisions

Human review requires `--human` and a real actor label. Do not use `FICTIONAL-*` labels for production historical claims.

```bash
cargo run -p nullwake -- ingest record-review \
  --catalog ./path/ingest_catalog.json \
  --subject-kind candidate_claim --subject-id CC-... \
  --from claim_pending_review --to reviewed_with_limitations \
  --reason "visible-source comparison completed" \
  --actor "actual-reviewer-name" --human \
  --event-id REV-...
```