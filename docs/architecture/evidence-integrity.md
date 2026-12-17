# Evidence integrity vs authenticity (M6A)

## Integrity

SHA-256 digests over deterministic JSON (digest fields cleared before hash) detect accidental or intentional content changes relative to a trusted digest/manifest.

`nullwake evidence verify --catalog … --manifest …` rejects mismatches.

## Authenticity

A matching digest does **not** prove:

- the asserted author created the content
- the source is trustworthy
- the claim is true

M6A synthetic catalogs leave `trust_root` unset. The manifest `integrity_note` states this limitation explicitly.

Reuse of decision/thermal trusted-manifest *patterns* does not imply an authenticated evidence trust root exists.
