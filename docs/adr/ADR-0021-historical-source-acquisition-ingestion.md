# ADR-0021: Historical source acquisition, preservation, and evidence ingestion (M6E)

**Status:** Infrastructure accepted (Directive 034); internal CASE-001 historical pilot artifacts retained privately per `DATA_PROVENANCE.md`  
**Date:** 2026-11-20  
**Depends on:** ADR-0017 (M6A), ADR-0018–ADR-0020 (M6B–M6D)  
**Baseline:** M6D infrastructure lock

## Context

M6A–M6D provide evidence provenance, uncertainty, ensembles, and hypothesis comparison. Reconstruction work needs an auditable path from identifiable historical source material to staged evidence without treating availability as authenticity, transcription as original, translation as observation, or automated tests as human review.

## Decision

### Architecture

```
Source Discovery → Acquisition → Immutable Artifact → Source Identification
  → Transcription → Translation → Proposed Claim → Review → Evidence Catalog
```

M6E extends the M6A evidence domain via `evidence::ingest`. It does not replace M6A records, mutate physics, or rewrite M6D prediction sets.

### Original artifact preservation

Acquired bytes are content-addressed (`sha256:<hex>`). Identical bytes share one artifact identity while retaining distinct acquisition records. Changed external content yields a new artifact; frozen catalogs are never silently overwritten by a later fetch.

### Content addressing vs acquisition identity

| Concept | Guarantees |
|---|---|
| Artifact SHA-256 | Byte integrity of retained copy |
| Acquisition record | Retrieval context (URL, redirects, timestamp, host, rights) |
| Catalog digest | Canonical JSON consistency of frozen catalog |

Identical digital content ≠ independent historical corroboration.

### Archival-source authentication limits

No external trust root is assumed. Digests do not prove that a scan faithfully represents an original paper file, that a claimed archive inventory number is correct, or that a reviewer identity is cryptographically authenticated.

### Source-reproduction lineage

Provenance relations reused/extended from M6A: `digitized_from`, `reproduces`, `transcribes`, `translates`, `quotes`, `summarizes`, `derived_from`, `corrects`, `references`. Secondary website copies that share origin remain dependent; default independence when lineage is insufficient is `unknown`.

### Precise location pointers

Every candidate claim references a versioned `SourceLocator` (artifact ID + page semantics and/or text span and/or image region). Internal page index, displayed page number, and printed page label are distinct. Vague citations such as "investigation files" are rejected.

Locator **geometry validity** (bounds, artifact identity) is distinct from **passage coverage** (whether the supporting text is fully visible in the crop) and from **human source verification**. A geometrically valid crop is not verified claim support. Directive 038 encodes this separation in `passage_coverage` assessments; machine-assisted judgments cannot set attested/authenticated human review.

### Transcription and translation

Transcriptions and translations are independently versioned. Corrections retain prior identities. Illegible/uncertain spans are preserved. Machine translation remains labeled. Competing translations coexist with no automatic winner.

### Claim staging and review

Automated/assisted extraction stages **proposed** claims with `claim_pending_review` and cannot set `reviewed` / `reviewed_with_limitations`. Entering those states requires `apply_review_transition` with `human_reviewer=true` and a non-empty actor label.

Attestation levels (do not conflate):

| Level | Meaning |
|---|---|
| Pending | No attributable review event |
| Recorded/attested | `human_reviewer=true` + actor label via dedicated review action |
| Authenticated | External trust root verified — **not** granted by default tooling |

`apply_review_transition` emits **recorded/attested** only. Catalog validation rejects Reviewed* without a matching human review event, and rejects Authenticated events when no `trust_root` is configured. Synthetic fixtures use explicitly `FICTIONAL-*` actor labels.

### Temporal and spatial uncertainty

Approximate historical times and named locations are retained via M6A `FieldPresence`. Precision laundering (e.g. "around midnight" → `00:00:00`) is prohibited.

### Missing vs negative evidence

Acquisition failures are first-class records. `SourceUnavailable` ≠ `NegativeObservation`.

### Offline reproducibility

Live acquisition may depend on the network. Offline rebuild from frozen artifacts + catalog JSON recomputes digests without network access. Rerunning a URL years later is not claimed to reproduce bytes.

### Integrity versus authenticity

Retained-manifest verification detects tampering with covered catalog fields and artifact digests. It does not establish historical authenticity or credibility.

### Historical pilot policy (CASE-001 architectural boundary)

Prefer honest incomplete acquisition over fabricated archival pages. Pilot stubs are labeled `SyntheticFixture`; their SHA-256 digests are digests of generated placeholder content, **not** original archival document digests. Legacy unresolved-identifier failures are preserved as pipeline history and must not be overwritten. Hosting metadata ≠ archival authentication; a second host of the same source page does not establish independent historical origin. Private CASE-001 archival scans and pilot snapshots are retained outside the public distribution (`DATA_PROVENANCE.md`).

Historical acceptance is reported as an explicit split:

- Infrastructure: implemented and validated
- AD (acquisition): may pass when inspectable reproduction bytes + real retrieval metadata exist
- AE (source location): may pass when staged claims resolve to those scans
- Human review: separate; automation must not satisfy it
- CASE-001: `pilot_complete=false` until human review finishes; `historical_acceptance_claimed=false` until the full defined pilot is done

### Copyright and access

Only explicitly selected, publicly accessible materials for the pilot. Rights/licensing recorded. Large copyrighted archive text is not pasted into reports — use locators and brief excerpts.

### Isolation

Ingestion does not alter authoritative simulation state hashes or M6D prediction-set digests.

### Scientific limitations

- No automatic evidence→simulation parameter binding
- No historical hypothesis ranking or Bayesian posteriors
- No autonomous LLM acceptance of historical claims
- No weather/terrain/physiology reconstruction in M6E

## Consequences

Researchers can inspect any staged claim's artifact, locator, original-language span, transcription, translation, review status, and unresolved uncertainty. CASE-001 historical completeness may remain incomplete without blocking synthetic ingestion validation.