# Action scheduling semantics

## Clock

- Fixed tick step `time_step_seconds`.
- Environment and trajectory snapshots update on tick boundaries.
- Simulation time is integer unix seconds.

## Interval processing

For each tick advancing from `from` to `to = from + step`:

1. Collect breakpoints in `(from, to]`: pending actions, wait completions, **and policy decision times** (any agent).
2. For each breakpoint T in ascending order:
   - Integrate movement over the preceding segment ending at T.
   - Apply previously queued actions at T (`script_index`, `action_id`).
   - Apply completion-triggered schedule updates (controllers in ascending `agent_id`).
   - Capture immutable `PreDecisionSnapshot`; build observations for all agents deciding at T.
   - Commit decisions in ascending `agent_id` order (sequential inference; inject only).
   - Apply all newly injected actions at T once.
3. Record tick-aligned trajectory/observation snapshot.

See ADR-0006 / ADR-0008. Zero-time loop guard: one decision per agent per timestamp (`MAX_DECISIONS_PER_INSTANT = 1`).

## Same-timestamp order

Physical actions: `(script_index, action_id)` ascending. Later actions may interrupt earlier ones.

Autonomous decisions at equal T: observations from one pre-decision snapshot; commit order ascending `agent_id`; proposals applied only after every same-T observation is built. Global `order_key` records commit order; per-agent `decision_index` stays contiguous per agent.

When a scripted action, a policy-action completion, message delivery, and scheduled decisions share T:
physics → apply prior actions → **deliver due messages** → completion schedules → snapshot/observe all (peers + inbox) → decide (inject physical + queue messages) → apply physical → **flush message outbox** (barrier-safe delivery times) → continue.

See ADR-0009: latency 0 is a documented minimum one-second delay (`send+1`), not instantaneous delivery; positive latency is exact; no same-T message microsteps in M4B.

M4C resource acquisitions queue during the decide batch and resolve **after** all same-T observations/decisions (ADR-0010). Agents never observe peer same-T allocations in their T observation.

M4D integrated runs reuse these rules unchanged: message delivery may schedule a recipient decision at delivery time; acquire follow-up at T+1; walk completion scheduling when configured. No new zero-time loops; `MAX_DECISIONS_PER_INSTANT = 1` still holds (ADR-0011).

## Examples

| Script | Step | Result |
|---|---|---|
| walk@0, stop@15, speed 1 m/s | 10 s | Stop at 15 m |
| walk@0, stop@30, speed 1 m/s | 10 s | Stop at 30 m |
| walk@0 then stop@0 | any | Stationary at start |
