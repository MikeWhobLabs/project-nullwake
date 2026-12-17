# Source artifact schema v1

Rust: `nullwake_sim::evidence::ingest::SourceArtifact`  
Schema version: `1.0.0`  
Max size: 64 MiB (`MAX_ARTIFACT_BYTES`)

## Identity

`artifact_id = sha256:<hex digest of original bytes>`

Identical bytes share one artifact. Different scans of the same historical document remain distinguishable when bytes differ.

## Storage

Content-addressed path `objects/<aa>/<sha256>` under an artifact store root. Bytes are never rewritten in place. Path traversal / absolute filenames are rejected.