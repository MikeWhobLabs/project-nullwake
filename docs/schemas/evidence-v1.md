# Evidence record schema v1

Rust: `nullwake_sim::evidence::EvidenceRecord`  
Schema version: `1.0.0`

## Fields

| Field | Required | Notes |
|---|---|---|
| `schema_version` | yes | `1.0.0` |
| `evidence_id` | yes | Stable ID |
| `source` | yes | `{ "kind": "source", "id": "…" }` via `SourceRef::Source`, or `source_unknown` |
| `record_type` | yes | observation, report, measurement, interpretation, derived_calculation, hypothesis, negative_finding, documentary_gap, correction, photograph, other |
| `epistemic_class` | yes | See epistemic section in ADR-0017 |
| `content` | yes | text / structured / measurement / empty |
| `original_wording` | no | Verbatim when available |
| `event_time` / `observation_time` / `recording_time` | yes (as FieldPresence) | Must not conflate recording with event |
| `location` | FieldPresence | Spatial uncertainty preserved |
| `collection_method` | no | Required context for negative findings |
| `uncertainty_notes` | no | |
| `unknown_fields` | no | Explicit list |
| `corrects` / `correction_reason` / `revision_id` / `actor` / `revision_time` | no | Append-only revision |
| `digest` | no | SHA-256 of record with digest cleared |

## Rules

- Do not manufacture precision absent from the source.
- Negative findings require observational context.
- Corrections retain the original record.
