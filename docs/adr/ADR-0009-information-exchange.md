# ADR-0009: Peer perception and deterministic communication (M4B)

**Status:** Accepted (baseline locked — Directive 011)  
**Date:** 2026-11-19  
**Depends on:** ADR-0008 (pre-decision snapshot)

## Context

M4A established multi-agent isolation with a pre-decision snapshot barrier. M4B must allow agents to acquire information about peers and from peers **only** through modeled channels — never via simulator back doors.

## Decision

### Peer sensing

- Per-agent `sensing.enabled` + `sensing.radius_m` (exact Euclidean distance).
- Peer observations expose: `agent_id`, position, `movement_status`, observation timestamp, distance.
- Peers are derived **only** from `PreDecisionSnapshot` agent kinematics.
- Disabled sensing → empty `peers` list.
- **Assumption:** radius is an idealized synthetic perception rule, not a validated human visibility model. No occlusion, darkness, or weather attenuation in M4B.

### Communication

- One-to-one structured messages only (no broadcast/group).
- Vocabulary: `location_report`, `request_location`, `acknowledgment`.
- Message fields: ids, type, payload, send time, delivery time, payload digest.
- Experiment `[communication]` master switch + latency / inbox / pending limits / retention.

### Delivery semantics (timing contract)

1. At timestamp T, **before** the pre-decision snapshot: deliver messages with `delivery_unix_seconds == T` into recipient inboxes; schedule a decision for recipients (still at T, before the decision batch).
2. Decision batch builds observations (including inbox + peers) from the snapshot.
3. Sends during the batch enter a batch outbox.
4. After the batch: flush outbox into the pending queue.
5. **Minimum one-second delay (zero-latency contract):** configured latency `0` is **not** instantaneous delivery. On flush, if `delivery <= send`, bump to `send + 1` simulation second. Documented as a **minimum one-second delay**, compatible with integer unix-second delivery times and sub-tick physics breakpoints (which do **not** introduce same-T message microsteps).
6. **Positive configured latency** is honored exactly: `delivery = send + latency` (no extra bump when `latency >= 1`).
7. **End of simulation window:** any still-pending messages emit `UndeliveredAtEnd` and are counted in `message_counts.undelivered_at_end`. Nothing is silently dropped at the boundary.
8. **Overflow:** `send + latency` and the zero-latency `+1` bump use checked arithmetic; overflow → `Rejected` with detail (no wraparound).
9. **No zero-time loops:** because delivery is always at least `send + 1`, a message created in a decision batch cannot appear in that same batch's inbox observations.

#### Tradeoff (reconsider later)

Same-timestamp message microsteps were **not** introduced in M4B. Integer-second delivery keeps scheduling simple and preserves ADR-0008's single pre-decision snapshot per T. Cost: even "instant" radio models pay ≥1 s. Revisit in M4C+ if physical interaction or higher-rate signalling requires same-T ordered microsteps without violating observation isolation.

### Message provenance

A delivered `InboxMessage` preserves: `message_id`, `sender_id`, `recipient_id`, original `payload`, `send_unix_seconds`, `delivered_unix_seconds`, `payload_digest`.

Decision logs embed the observation (including inbox) at decide-time, so auditors can see which messages were **available** when a policy decided. **Receipt does not establish belief, trust, or historical accuracy** — only that the channel delivered bytes under the experiment rules.

### Experiment identity vs physical state

`CompareReport` distinguishes:

| Digest / field | Meaning |
|---|---|
| `final_state_hash` | Physical final world (env + agents) |
| `config_digest` | Experiment configuration |
| `decision_log_digest` | Full decision log |
| `message_events_digest` | Message event stream |
| Trusted `DecisionLogManifest` | Authenticated replay integrity over decision payloads |

Two runs may share `physical_state_identical = true` while config/sensing/comms differ; compare reports that note explicitly. Factorial A/B (and C/D) are the canonical cases.

### Edge-case outcomes (explicit, not silent)

| Case | Outcome |
|---|---|
| Invalid recipient | `Rejected` + validation error |
| Self-message | Validation error (`recipient must differ from sender`) |
| Duplicate `message_id` | `Rejected` |
| Pending / inbox capacity | Validation error / `Rejected` with detail |
| Inbox retention exceeded | `Expired` then drop from inbox |
| Multiple due at same T | Deliver in ascending `message_id` order |
| Sender isolated after create | Already-pending message still delivers |
| Recipient isolated before delivery | Message still delivers into inbox; isolated agent does not decide |
| Pending at sim end | `UndeliveredAtEnd` |
| Authenticated replay after payload tamper | Manifest verification fails |

### Policies

- `informant`: knows coordinates; emits `SendMessage(location_report)`.
- `location_informed`: no configured goal; adopts destination from inbox `location_report` only.

### Schema bumps (explicit)

| Artifact | Version | Change |
|---|---|---|
| Observation | `1.2.0` | Optional `peers`, `inbox`; `send_message` action; `communicated` knowledge source |
| Output / run bundle | `1.3.0` | `message_events`, `message_counts` (incl. `undelivered_at_end`) |
| Message | `1.0.0` | New |

Decision log schema remains `1.2.0`; send actions are recorded as `PolicyActionRequest::SendMessage`. Digests for M3/M4A decision observations change because `schema_version` is now `1.2.0` even when peers/inbox are empty (documented, not silent).

### Replay

- Decision replay reconstructs sends; the live `MessageBus` reschedules deliveries identically under the same config.
- Authenticated manifest digest covers decision payloads including message actions; payload/recipient tampering fails verification.
- Content digests are integrity hashes, not digital signatures.

### Out of scope (M4C+ / deferred)

Collisions, trust, persuasion, leadership, group psychology, historical personalities, broadcast channels, natural-language free text as the baseline channel, same-T message microsteps.

Shared resources are addressed in **ADR-0010** (M4C).

## Consequences

- Information transfer is experimentally demonstrable (Exp004) and absent when communication is disabled (Exp005).
- Sensing alone does not transfer destinations under the current policies (factorial A≈B physically); communication does (C/D). Compare tooling reports config/message digest divergence when physics match.
- M4A simultaneous-decision guarantees are preserved.
- M4B baseline is locked; physical agent interaction is deferred to M4C.
