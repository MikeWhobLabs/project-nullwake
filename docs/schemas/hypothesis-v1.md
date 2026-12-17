# Hypothesis schema v1.0.0 (M6D)

| Field | Type | Notes |
|---|---|---|
| schema_version | string | `1.0.0` |
| hypothesis_id | string | Stable ID |
| description | string | Required |
| claimed_mechanism | string | Required |
| mechanism_executability | enum | `fully_executable` / `partially_executable` / `authored_only` / `unsupported` |
| status | enum | `proposed` / `prediction_locked` / `under_evaluation` / `revised` / `withdrawn` |
| assumptions | object | Assumption ledger (required ≥1) |
| required_initial_conditions | string[] | |
| uncertainty_model_refs | string[] | M6B refs |
| binding_refs | string[] | M6C refs |
| evidence_refs | string[] | M6A refs (non-mutating) |
| prediction_set_ids | string[] | |
| known_exclusions | string[] | |
| applicability_conditions | string[] | |
| revises / revision_reason | optional | |
| provenance_note | optional | |
| digest | hex SHA-256 | Content digest |

Lifecycle status ≠ truth or credibility. No universal numerical score.
