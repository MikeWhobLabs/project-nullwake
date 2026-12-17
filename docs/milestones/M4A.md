# M4A — Multi-Agent Isolation and Deterministic Scheduling

**Status:** Complete  
**Baseline:** `5dd7c1fad6d1ec8cd9c0408e44e27e4a61c41e88` (M3B)  
**ADR:** [ADR-0008](../adr/ADR-0008-multi-agent-scheduling.md) (includes simultaneous-decision snapshot amend)

## Scope

Multiple independent autonomous agents share one deterministic physical environment.

**In:** unique identities, independent state/policies/schedules, total event order, observation isolation, sequential inference, multi-agent replay, failure policy, experiments 001–006, gates A–M, 1/2/4/9 benchmarks.

**Out:** communication, cooperation, social influence, collision physics, historical personalities, Dyatlov scenarios, parallel inference, M4B.

## Acceptance

| Gate | Result |
|---|---|
| A Prior tests green | Pass |
| B Two agents reach goals | Pass (Exp001) |
| C Unrelated peer does not alter A | Pass (Exp002) |
| D No peer private info in observations | Pass |
| E Simultaneous decisions deterministic | Pass (Exp003) |
| F Latency does not alter outcomes | Pass (Exp004) |
| G Multi-agent replay identical physics | Pass |
| H Authenticated replay rejects cross-agent tamper | Pass (Exp005) |
| I Duplicate agent ids rejected | Pass |
| J Failure policy isolate vs abort | Pass (Exp006) |
| K Single-agent configs compatible | Pass |
| L Headless | Pass |
| M No implicit communication | Pass |

See `docs/validation/m4a-validation-report.md`.
