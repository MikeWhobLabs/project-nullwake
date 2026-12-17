# Evidence provenance graph schema v1

Rust: `nullwake_sim::evidence::ProvenanceEdge`  
Schema version: `1.0.0`

Distinct from simulation-parameter `docs/schemas/provenance-v1.md`.

## Endpoints

`source` | `evidence` | `claim` with stable IDs.

## Relations

| Relation | Derivation DAG? | Semantics |
|---|---|---|
| `derived_from` | yes | Computed/derived from input |
| `quotes` | yes | Quotation |
| `transcribes` | yes | Transcription |
| `summarizes` | yes | Secondary summary |
| `corrects` | yes | Revision; original retained |
| `supersedes` | yes | Forward replacement; original retained |
| `depends_on` | yes | Soft dependency |
| `supports` | no | Evidentiary support for a claim |
| `disputes` | no | Evidentiary dispute |
| `digitized_from` | yes | Digital scan/reproduction of a claimed physical original (M6E) |
| `reproduces` | yes | Archive/web reproduction of another digital artifact (M6E) |
| `translates` | yes | Translation of an original-language span (M6E) |
| `references` | no | Soft citation without asserting content derivation (M6E) |

Invariants: no dangling refs, no self-loops, no derivation cycles, deterministic traversal/serialization.

See also: `docs/schemas/ingest-catalog-v1.md` for ingest-domain entity refs.
