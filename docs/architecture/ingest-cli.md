# Ingest CLI (M6E)

```
nullwake ingest <subcommand>
```

| Subcommand | Purpose |
|---|---|
| `validate-fixtures` | Build `CASE-SYN-INGEST-001`, validate, optional write |
| `import-artifact` | Local-import bytes into store + catalog |
| `verify-artifact` | Check on-disk digest |
| `inspect-acquisition` | Print acquisition JSON |
| `trace-lineage` | Print matching provenance edges |
| `inspect-locator` | Print locator JSON |
| `review-queue` | List pending transcriptions/translations/claims |
| `record-review` | Record authorized human review: append event **and** update candidate claim status (`--human` required for Reviewed*/Rejected) |
| `validate` | Validate catalog |
| `rebuild` | Offline digest recompute |
| `verify-manifest` | Compare to retained manifest |
| `export-report` | Human-readable summary |
| `review-queue --historical-active` | List only active historical pending claims (excludes superseded + synthetic) |

See `docs/architecture/m6e-experiment-runbook.md`. *(CASE-001 archival staging/revision commands remain in the private workspace.)*

`record-review` requires `--human` for Reviewed*/Rejected transitions on candidate claims. It updates stored `review_status` and appends a `ReviewEvent` (RecordedAttested only unless a trust root exists). Inspect `--help` before documenting flags; do not invent CLI options.