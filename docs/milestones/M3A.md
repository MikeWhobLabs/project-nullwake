# M3A — Autonomous agent foundation

## Status

**Hardened — ready to commit (Directive 005).**

## Capabilities

- `AgentPolicy` trait + `GoalSeekingPolicy` + `ReplayPolicy`
- Bounded observations with knowledge sources
- Decision schedule with sub-tick support
- Decision logging + execution replay (+ authenticated manifest path)
- Recognition timeline fields (physical / observation / GoalSatisfied)
- Optional `[agents.policy]` config (M1/M2 compatible)

## Experiments

| ID | Config | Expected |
|---|---|---|
| 001 | `m3a_exp001_autonomous_nav.toml` | Reach (60,20) |
| 002 | `m3a_exp002_already_at_goal.toml` | No movement |
| 003 | `m3a_exp003_unreachable.toml` | Fail once, stay put |
| 004 | `m3a_exp004_subtick_decision.toml` | Decide at t=5 |

## Not in M3A

LLM policies, multi-agent, historical personalities, Dyatlov scenarios, pathfinding.
