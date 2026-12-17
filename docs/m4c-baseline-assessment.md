# M4C baseline assessment (Directive 012)

**Baseline:** `ef31075e6a1c4d1419200ed0b73081e5f52893eb`  
**Tree:** clean at assessment  
**Suites:** workspace 147 pass · HTTP 9 pass · release OK

## Architectural conflicts / decisions before code

| Conflict | Resolution for M4C |
|---|---|
| ADR-0008: same-T observations from one immutable snapshot | Resource views in observations come only from pre-decision resource snapshot; acquisitions apply **after** the decide batch |
| ADR-0009: no same-T message microsteps | Acquisitions settle at T after decisions (world mutation), visible at next observe — not via message microsteps. Agents do **not** see peer same-T acquires in their T observation |
| `final_state_hash` currently env+agents only | Extend `SemanticWorldHash` to include resource available quantities + allocation ledger (physical conservation state) |
| Observation schema 1.2.0 / output 1.3.0 | Bump observation → **1.3.0** (`resources` field); output → **1.4.0** (`resource_events`, resource state) |
| Decision commit currently applies WalkTo immediately via resolver inject | `AcquireResource` is **not** an `ActionResolver` movement action — queued and resolved by `ResourceWorld` after all same-T commits (like MessageBus flush) |
| Arbitration vs decision `order_key` | Decision order remains ascending `agent_id`. Resource arbitration uses the same **artificial** ascending `agent_id` tie-break — documented, not physical priority |
| Replay must recompute allocations | Recorded resource events are compared after recompute from requests; do not trust recorded allocated quantities as authoritative inputs |
| Partial vs all-or-nothing | M4C uses **all-or-nothing** per request (requested quantity or reject) |
| No crafting/regen/consume | Acquired units live only in allocation ledger; conservation: `initial = available + Σ allocations` |

## Out of scope (confirmed)

Full inventory UI, collisions, physiology, trust/leadership, historical reconstruction, resource regeneration, consumption/destruction, crafting.
