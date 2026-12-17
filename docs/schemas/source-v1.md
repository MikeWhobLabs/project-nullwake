# Source schema v1

Rust: `nullwake_sim::evidence::SourceRecord`  
Schema version: `1.0.0`

## Categories (origin/nature — not credibility)

`physical_observation_record`, `contemporaneous_document`, `witness_account`, `later_recollection`, `measurement_record`, `photograph`, `derived_analysis`, `secondary_summary`, `synthetic_fixture`.

## Key fields

Stable `source_id`, title, originator, creation/acquisition as `FieldPresence`, original reference, document locator, language, optional content digest, `parent_sources`, provenance notes, accessibility status, record digest.

Parent links preserve derivation: a later summary repeating an earlier report is not independent confirmation.
