# Message schema v1.0.0

Rust: `nullwake_sim::message::{AgentMessage`, `InboxMessage`, `MessageEvent`

## Message

| Field | Role |
|---|---|
| `message_id` | Stable id (`msg-{sender}-{seq}`) |
| `sender_id` / `recipient_id` | One-to-one only |
| `message_type` | `location_report` \| `request_location` \| `acknowledgment` |
| `payload` | Structured tagged union |
| `send_unix_seconds` / `delivery_unix_seconds` | Simulation times |
| `payload_digest` | Content hash (not a signature) |

## Limits

- Payload ≤ 512 bytes JSON
- Inbox retention capacity (default 16)
- Pending per sender (default 32)
- Inbox retention window (default 3600 s)

## Delivery

See ADR-0009.

- Configured latency `0` → **minimum one-second delay** (`send + 1`), not instantaneous.
- Positive latency → exact `send + latency`.
- Pending at simulation end → `UndeliveredAtEnd` (never silent drop).
- Inbox copy preserves sender, recipient, payload, send/delivery times, message id, payload digest.
- Receipt does not imply belief, trust, or historical accuracy.
