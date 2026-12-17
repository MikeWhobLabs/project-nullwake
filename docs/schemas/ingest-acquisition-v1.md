# Acquisition record schema v1

Rust: `nullwake_sim::evidence::ingest::AcquisitionRecord`  
Schema version: `1.0.0`

## Purpose

Record retrieval context for a source artifact. The retrieval timestamp is **not** the document creation timestamp. A hosting website is not necessarily the original publisher.

## Fields

| Field | Notes |
|---|---|
| `acquisition_id` | Stable ID for this retrieval event |
| `artifact_id` | Content-addressed artifact produced/shared |
| `requested_url` / `resolved_url` / `redirect_chain` | Optional HTTP context |
| `http_status`, `content_type`, `content_length` | Response metadata |
| `retrieval_timestamp_utc` | ISO-8601 UTC acquisition time |
| `retrieval_method` | e.g. `local_import` |
| `host_or_custodian`, `archive_collection_id` | Custodial context |
| `claimed_original_creator`, `claimed_creation_date` | Claimed origin (unverified by digest) |
| `rights_or_license`, `access_status` | Access honesty |
| `artifact_kind_hint` | `scan` \| `transcript` \| `translation` \| `derivative` \| `photograph` \| `unknown_reproduction` \| `synthetic_fixture` |
| `parent_source_refs` | Related acquisition IDs |
| `digest` | Canonical JSON digest of this record |

## Failures

`AcquisitionFailure` records unavailable sources without inventing content.