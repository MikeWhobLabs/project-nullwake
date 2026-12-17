# Review event schema v1

Rust: `nullwake_sim::evidence::ingest::ReviewEvent`  
Schema version: `1.0.0`

## States

`acquired` → `awaiting_source_identification` / `awaiting_transcription` → `transcription_pending_review` → `translation_pending_review` / `claim_pending_review` → `reviewed_with_limitations` / `reviewed` / `rejected` / `superseded`

Default-deny: unsupported transitions fail validation.

## Human review gate

Entering `reviewed` or `reviewed_with_limitations` requires `human_reviewer=true` and a non-empty `actor_label`.

## Attestation levels

| Level | Meaning |
|---|---|
| `pending` | No review decision |
| `recorded_attested` | Actor label recorded; not cryptographic identity (`apply_review_transition` default) |
| `authenticated` | External trust root verified — not granted by default tooling |

Synthetic fixtures must use explicitly fictional labels.