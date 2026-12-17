# M6C validation report

**Directive:** 030 (implement) / 031 (sampling integrity audit + lock)  
**Baseline HEAD:** `121a9c1f098935fe84f5ff815aafcbf15cf7f7af` (M6B)  
**Status:** Audited; committed when gate suite green

## RNG endpoint audit (Directive 031)

### Defect (v1)

Mapping `(k + 0.5) / 2^53` with `k = 2^53 − 1` evaluates to **exactly `1.0`** in IEEE f64
(confirmed by direct measurement: `p==1.0`).

That endpoint is rejected by normal quantiles (infinite) and is an invalid open-interval draw.

### Correction (v2)

| Field | Value |
|---|---|
| Previous | `chacha8-domain-v1` |
| Current | **`chacha8-domain-v2`** |
| Method | IEEE mantissa in `(1,2)` with LSB forced on, then `− 1` → `(0,1)` |
| Clamp / retry | None |

**Digest impact:** assignment digests under v1 are not comparable to v2 (algorithm version is in the seed domain).

### Endpoint probes (v2)

| Input | Result |
|---|---|
| k=0,1, mid, max−1, max via `open_unit_from_k53` | all `0 < p < 1`, finite |
| bits = 0, MAX, 1<<63, … | all open |
| v1(k_max) | **exactly 1.0** (regression witness retained) |

### Golden vectors (`chacha8-domain-v2`)

Independently reproduced:

| seed | ensemble | sample | stream | draw | p |
|---|---|---|---|---|---|
| 42 | gold-ens | 0 | BIND-SPEED-UNIFORM | 0 | 0.25523960170580895 |
| 42 | gold-ens | 0 | BIND-SPEED-UNIFORM | 1 | 0.750455602546727 |
| 42 | gold-ens | 1 | BIND-SPEED-UNIFORM | 0 | 0.3714382653855097 |
| 42 | gold-ens | 0 | BIND-SUPPLY | 0 | 0.22764124019750498 |
| 7 | gold-ens | 3 | stream-x | 2 | 0.04088183548989277 |

ChaCha8 here is for **reproducibility**, not cryptographic authentication.

## Distribution sampling

Inverse-CDF via M6B quantiles for uniform / triangular / normal / weighted discrete.
Open-interval p values stay in declared supports; discrete cumulative boundary at p=0.3 deterministic.
No silent clip/truncate/reject-resample.

## Binding atomicity

- Unreviewed → reject  
- Model digest mismatch → reject  
- Transform mutation without digest refresh → reject  
- `GROUP-CACHE-ATOM` missing member → no partial apply; base config unchanged  
- Cache move updates authoritative resource + agent-a known coords; agent-b stays uninformed  

## Clock-sensitive allocation traces (authoritative engine)

Race fixture: cache (50,50), A at (10,50), B at (90,50), both informed, supply=1, `time_step=1`, comms off.  
Arbitration: ascending `agent_id` at same T (ADR-0010).

### Scenario A — quantized simultaneous arrival

| Agent | Speed | Ideal (s) | Scheduled | Acquire attempts | Alloc | Outcome |
|---|---|---|---|---|---|---|
| agent-a | 1.00 | **40.0** | **40** | 1 | **1** | Allocated (arb_order=0) |
| agent-b | 1.01 | **39.604** | **40** | 1 | **0** | Rejected InsufficientQuantity (arb_order=1) |

**Finding:** B is physically earlier in continuous time, but both land on scheduled second 40. Winner is **identity arbitration**, not physical ideal order. Categorical: `AgentAWins`.

### Scenario B — clock-bin transition

| Agent | Speed | Ideal (s) | Scheduled | Attempts | Alloc |
|---|---|---|---|---|---|
| agent-a | 0.99 | 40.404 | none | 0 | 0 |
| agent-b | 1.01 | 39.604 | 40 | 1 | **1** |

**Finding:** Slowing A across the ~40 s bin flips allocation from A to B. Categorical: `AgentBWins`.  
Zero allocation for A is **not** inferred as an attempt (attempts=0 recorded).

### Scenario C — quantization-insensitive control

| Agent | Speed | Ideal | Scheduled | Alloc |
|---|---|---|---|---|
| agent-a | 2.0 | 20.0 | 20 | **1** |
| agent-b | 0.5 | 80.0 | — | 0 |

**Finding:** Separation large enough that integer clock cannot reverse order; A wins on event timing.

## Sensitivity mathematics

OFAT / forward differences / 2×2 factorial (−1/+1 coding) / categorical transitions / observed robustness regions exercised in gates. Continuous derivatives are not claimed for discontinuous allocation outcomes.

Example factorial coding check: `factorial_2x2(0,1,1,3)` → main_a=1.5, interaction=0.5.

## Probability-weighted ensemble

exp021: discrete supply weights {one:0.6, two:0.4}, seed 11, n=6, Mode D, conditional frequency + MC SE. Report states not historical. Grids refuse probability interpretation (exp022).

## Provenance

Manifest covers digests; tamper of report content fails verify. Review trust root unset — integrity ≠ authenticity. Replay recomputes physics (exp023).

## Suites

| Suite | Result |
|---|---|
| `gates_m6c` | **36** passed (28 exps + gate_a + bench + 6 audit) |
| Workspace | **393** passed (357 prior + 36 M6C), 0 failed |
| HTTP | **9** |
| Release | OK |

## Performance (release, sequential, m4d-factor-b speed sweep)

| n | succeeded | total_ms |
|---|---|---|
| 1 | 1 | ~0.9 |
| 10 | 10 | ~3.3 |
| 100 | 100 | ~15.6 |

## Limitations / M6D prereqs

No Bayesian/copulas/truncated normals/historical ingest. Authenticated review roots deferred. Broader allowlist deferred. **Do not begin M6D.**
