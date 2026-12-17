# Historical ingestion catalog schema v1

Rust: `nullwake_sim::evidence::ingest::IngestCatalog`  
Schema version: `1.0.0`

## Contents

Artifacts, acquisitions, acquisition failures, locators, transcriptions, translations, candidate claims, review events, provenance edges, optional artifact-store root, catalog digest.

## Manifest

`IngestCatalogManifest` retains `catalog_digest`, counts, and an integrity note distinguishing digests from authenticity.

## Offline rebuild

`offline_rebuild_digest()` recomputes the canonical digest without network access.