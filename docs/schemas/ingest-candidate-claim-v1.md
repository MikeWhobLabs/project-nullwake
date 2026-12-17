# Candidate claim schema v1

Rust: `nullwake_sim::evidence::ingest::CandidateClaim`  
Schema version: `1.0.0`

## Purpose

Staged proposed claims extracted from source passages. A document stating that a witness reported X establishes that the document records the report — not that X is historical fact.

## Required

`claim_id`, `artifact_id`, `locator_id`, `subject`, `predicate`, `object_or_value`, epistemic class, extraction method, review status.

## Staging rule

`stage_candidate_claim` forces `claim_pending_review` for automated/assisted/manual staging. Promotion requires `IngestCatalog::apply_candidate_claim_review` (CLI: `ingest record-review --human`), which appends a `ReviewEvent` and updates the stored `review_status` together. Assisted extraction method is preserved. Catalog validation rejects Reviewed*/Rejected without a matching human event, and rejects Authenticated attestation without a catalog `trust_root`.

## Revisions

Optional `stable_claim_id`, `revises`, and `revision_reason` preserve earlier candidate versions when semantics or locators are corrected (`correct_candidate_claim`). The original claim identity remains in the catalog.