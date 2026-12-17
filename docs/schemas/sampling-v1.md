# Sampling schema v1

`RNG_ALGORITHM_VERSION = chacha8-domain-v2` (Directive 031)

Domain separation inputs: algorithm version, master seed, ensemble id, sample index, stream id (binding id), draw index.

Unit interval (v2): IEEE f64 in `(1, 2)` from 52 entropy bits with LSB forced on, then subtract 1 → `(0, 1)`.

**v1 defect:** `(k + 0.5) / 2^53` yields exactly `1.0` for `k = 2^53 − 1`. Do not use v1 for new ensembles.

No clamping; no reject-resample loop. Not a cryptographic authentication claim.

Portability: `rand_chacha` ChaCha8 + SHA-256 seed derivation; IEEE-754 f64.
