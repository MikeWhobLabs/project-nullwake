# M3A validation report

**Status:** Hardened and committed (Directive 005)

## Baseline

- Pre-M3A HEAD: `d7b3bed`
- Hardening adds recognition timeline, replay authentication, observation/scheduling gates

## Suites

| Suite | Result |
|---|---|
| `cargo test --workspace` | **72 passed** (11 unit + 7 M1 + 14 M2 + 9 M2-hardening + 13 M3A + 18 M3A-hardening) |
| `cargo build --release` | OK |
| Exp001 compare (two release runs) | identical (`final_state_hash` `9d345564…fff4`) |

## Experiment outcomes

| Exp | Final position | Decisions | Notes |
|---|---|---|---|
| 001 nav | (60, 20) | walk@0, satisfied@60 | physical == observation == GoalSatisfied |
| 002 at goal | (25, 25) | satisfied@0 | no physical event |
| 003 unreachable | (10, 10) | unreachable@0 | no movement |
| 004 sub-tick | (50, 0); at t=10 pos=(5,0) | walk@5, satisfied@60 | sub-tick decide preserved |

## Hardening coverage

- Recognition: between / exact / before-next / already-at-start
- Replay negatives: missing, duplicate, OOO, altered action+manifest, invalid timestamp, incompatible config, policy id/version, corrupted digest
- Authenticated vs merely self-consistent logs
- Observation permitted-field lock
- Simultaneous scripted + completion + decision (ADR-0006)

## Scientific caveat

`GoalSeekingPolicy` is machinery for comparable experiments. It is **not** an empirically grounded model of human decision-making. Deterministic goal-seeking alone does not imply scientific behavioral validity.
