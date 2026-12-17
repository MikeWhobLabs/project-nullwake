# Prediction schema v1.0.0 (M6D)

| Field | Type | Notes |
|---|---|---|
| schema_version | string | `1.0.0` |
| prediction_id | string | |
| hypothesis_id | string | |
| observable | enum | Typed observable kind |
| predicate | tagged | equals_numeric / in_interval / equals_category / event_occurs / event_does_not_occur / event_order / unresolved |
| units | optional QuantityUnit | |
| temporal_scope / spatial_scope | optional string | |
| resource_id | optional string | Observation must concern this resource |
| subject_id | optional string | Observation must concern this subject/agent |
| observational_conditions | string[] | Required for negative predictions |
| uncertainty_assumptions | string[] | |
| generation_method | string | `simulator_derived` / `authored` / `conditional` |
| status | enum | draft / locked / revised / withdrawn |
| lock_kind | enum | prospective_locked / retrospective / revised_post_hoc |
| binding_id | optional | Allowlisted sim binding |
| revises / revision_reason | optional | |
| digest | hex | |

## Prediction sets

Versioned, lockable collections. Locked sets immutable in place. Revisions allocate new set IDs and preserve originals. Local digests ≠ authenticated preregistration.
