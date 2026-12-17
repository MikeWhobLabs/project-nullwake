# M6E — Historical Source Acquisition, Preservation, and Evidence Ingestion

**Infrastructure status:** Implemented, validated, locked  
**CASE-001 historical pilot:** Retained in the authoritative private archive (excluded from public distribution per `DATA_PROVENANCE.md`)  
**Overall historical authenticity claim:** `historical_acceptance_claimed=false`  
**Infrastructure baseline:** `efdae55615a5edae74114acd9e3b3c5eb342015d` (M6D)  
**Directive 036 baseline:** `9a4f5359f9a5470814da0156809d74415e1ed00d`  
**ADR:** [ADR-0021](../adr/ADR-0021-historical-source-acquisition-ingestion.md)

## Split acceptance

| Layer | Status |
|---|---|
| Ingestion infrastructure (artifacts, locators, tx/tr, review machine, offline rebuild, CLI, synthetic gates) | **Accepted** |
| CASE-001 archival pilot | Retained privately (see [`DATA_PROVENANCE.md`](../../DATA_PROVENANCE.md)) |
| Authenticity / custody acceptance | **Not claimed** |

## Delivered (infrastructure)

- Content-addressed immutable artifacts + acquisition metadata
- Source locators (page / text / image region)
- Transcription & translation lineage with corrections
- Review state machine with human-reviewer gate + attestation levels
- Candidate claim staging (no auto-promotion)
- Synthetic fixture `CASE-SYN-INGEST-001`
- CLI `nullwake ingest …`
- Gates covering artifact preservation, review attestation boundaries, and passage-coverage separation (`gates_m6e.rs`)

See [`DATA_PROVENANCE.md`](../../DATA_PROVENANCE.md) for the public vs. private CASE-001 archival boundary.

## Explicitly out of scope

Full Dyatlov reconstruction; auto parameter binding; Bayesian ranking; fabricated reviewers/archive pages; M7.