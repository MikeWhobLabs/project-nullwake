//! Deterministic agent-to-agent messaging (M4B).
//!
//! Messages are scheduled simulation events. Same-T sends never appear in the
//! pre-decision snapshot that produced them (ADR-0008 / ADR-0009).

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

pub const MESSAGE_SCHEMA_VERSION: &str = "1.0.0";
pub const MAX_MESSAGE_PAYLOAD_BYTES: usize = 512;
pub const MAX_INBOX_RETENTION: usize = 16;
pub const MAX_PENDING_PER_AGENT: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageType {
    LocationReport,
    RequestLocation,
    Acknowledgment,
}

impl MessageType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LocationReport => "location_report",
            Self::RequestLocation => "request_location",
            Self::Acknowledgment => "acknowledgment",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "location_report" => Some(Self::LocationReport),
            "request_location" => Some(Self::RequestLocation),
            "acknowledgment" => Some(Self::Acknowledgment),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MessagePayload {
    LocationReport { x_m: f64, y_m: f64 },
    RequestLocation,
    Acknowledgment { of_message_id: String },
}

impl MessagePayload {
    pub fn message_type(&self) -> MessageType {
        match self {
            Self::LocationReport { .. } => MessageType::LocationReport,
            Self::RequestLocation => MessageType::RequestLocation,
            Self::Acknowledgment { .. } => MessageType::Acknowledgment,
        }
    }

    pub fn validate(&self) -> Result<()> {
        match self {
            Self::LocationReport { x_m, y_m } => {
                if !x_m.is_finite() || !y_m.is_finite() {
                    return Err(NullwakeError::Validation(
                        "location_report coordinates must be finite".into(),
                    ));
                }
            }
            Self::Acknowledgment { of_message_id } => {
                if of_message_id.trim().is_empty() {
                    return Err(NullwakeError::Validation(
                        "acknowledgment of_message_id must be non-empty".into(),
                    ));
                }
            }
            Self::RequestLocation => {}
        }
        let bytes = serde_json::to_vec(self)?;
        if bytes.len() > MAX_MESSAGE_PAYLOAD_BYTES {
            return Err(NullwakeError::Validation(format!(
                "message payload exceeds {MAX_MESSAGE_PAYLOAD_BYTES} bytes"
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentMessage {
    pub schema_version: String,
    pub message_id: String,
    pub sender_id: String,
    pub recipient_id: String,
    pub message_type: MessageType,
    pub payload: MessagePayload,
    pub send_unix_seconds: i64,
    pub delivery_unix_seconds: i64,
    pub payload_digest: String,
}

impl AgentMessage {
    pub fn new(
        message_id: impl Into<String>,
        sender_id: impl Into<String>,
        recipient_id: impl Into<String>,
        payload: MessagePayload,
        send_unix_seconds: i64,
        delivery_latency_seconds: i64,
    ) -> Result<Self> {
        payload.validate()?;
        let sender_id = sender_id.into();
        let recipient_id = recipient_id.into();
        if sender_id.trim().is_empty() || recipient_id.trim().is_empty() {
            return Err(NullwakeError::Validation(
                "message sender and recipient must be non-empty".into(),
            ));
        }
        if sender_id == recipient_id {
            return Err(NullwakeError::Validation(
                "message recipient must differ from sender".into(),
            ));
        }
        if delivery_latency_seconds < 0 {
            return Err(NullwakeError::Validation(
                "delivery_latency_seconds must be non-negative".into(),
            ));
        }
        let delivery_unix_seconds = send_unix_seconds
            .checked_add(delivery_latency_seconds)
            .ok_or_else(|| {
                NullwakeError::Validation(
                    "message delivery timestamp overflow (send + latency)".into(),
                )
            })?;
        let payload_digest = hash_json(&payload)?;
        Ok(Self {
            schema_version: MESSAGE_SCHEMA_VERSION.to_string(),
            message_id: message_id.into(),
            sender_id,
            recipient_id,
            message_type: payload.message_type(),
            payload,
            send_unix_seconds,
            delivery_unix_seconds,
            payload_digest,
        })
    }
}

/// Delivered copy visible in a recipient inbox (bounded observation field).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InboxMessage {
    pub message_id: String,
    pub sender_id: String,
    pub recipient_id: String,
    pub message_type: MessageType,
    pub payload: MessagePayload,
    pub send_unix_seconds: i64,
    pub delivered_unix_seconds: i64,
    pub payload_digest: String,
}

impl InboxMessage {
    pub fn from_delivered(msg: &AgentMessage, delivered_unix_seconds: i64) -> Self {
        Self {
            message_id: msg.message_id.clone(),
            sender_id: msg.sender_id.clone(),
            recipient_id: msg.recipient_id.clone(),
            message_type: msg.message_type,
            payload: msg.payload.clone(),
            send_unix_seconds: msg.send_unix_seconds,
            delivered_unix_seconds,
            payload_digest: msg.payload_digest.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageEventKind {
    Created,
    Scheduled,
    Delivered,
    Rejected,
    Expired,
    /// Pending at simulation end; never delivered (explicit, not silent drop).
    UndeliveredAtEnd,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessageEvent {
    pub sim_unix_seconds: i64,
    pub tick: u64,
    pub message_id: String,
    pub sender_id: String,
    pub recipient_id: String,
    pub event: MessageEventKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_digest: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MessageBusConfig {
    pub enabled: bool,
    pub default_latency_seconds: i64,
    pub max_inbox: usize,
    pub max_pending_per_agent: usize,
    /// Messages older than this many seconds after delivery are dropped from inbox.
    pub inbox_retention_seconds: i64,
}

impl Default for MessageBusConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            default_latency_seconds: 0,
            max_inbox: MAX_INBOX_RETENTION,
            max_pending_per_agent: MAX_PENDING_PER_AGENT,
            inbox_retention_seconds: 3600,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MessageBus {
    cfg: MessageBusConfig,
    /// Pending deliveries ordered by (delivery_unix, message_id).
    pending: BTreeMap<(i64, String), AgentMessage>,
    /// Per-agent inbox (oldest first).
    inboxes: BTreeMap<String, VecDeque<InboxMessage>>,
    /// Sends created during the current decision batch (flushed after apply).
    batch_outbox: Vec<AgentMessage>,
    events: Vec<MessageEvent>,
    seq: u64,
    known_agents: BTreeMap<String, bool>,
    /// All message_ids ever created (duplicate rejection).
    seen_ids: BTreeMap<String, bool>,
}

impl MessageBus {
    pub fn new(cfg: MessageBusConfig, agent_ids: impl IntoIterator<Item = String>) -> Self {
        let mut known_agents = BTreeMap::new();
        let mut inboxes = BTreeMap::new();
        for id in agent_ids {
            known_agents.insert(id.clone(), true);
            inboxes.insert(id, VecDeque::new());
        }
        Self {
            cfg,
            pending: BTreeMap::new(),
            inboxes,
            batch_outbox: Vec::new(),
            events: Vec::new(),
            seq: 0,
            known_agents,
            seen_ids: BTreeMap::new(),
        }
    }

    pub fn enabled(&self) -> bool {
        self.cfg.enabled
    }

    pub fn default_latency_seconds(&self) -> i64 {
        self.cfg.default_latency_seconds
    }

    pub fn events(&self) -> &[MessageEvent] {
        &self.events
    }

    pub fn inbox_for(&self, agent_id: &str) -> Vec<InboxMessage> {
        self.inboxes
            .get(agent_id)
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn next_delivery_time(&self, after: i64, until: i64) -> Option<i64> {
        self.pending
            .keys()
            .map(|(t, _)| *t)
            .find(|&t| t > after && t <= until)
    }

    /// Deliver all messages due at exactly `t` (before pre-decision snapshot).
    /// Returns agent ids that received at least one message (for decision scheduling).
    pub fn deliver_due_at(&mut self, t: i64, tick: u64) -> Vec<String> {
        let due: Vec<(i64, String)> = self
            .pending
            .keys()
            .filter(|(dt, _)| *dt == t)
            .cloned()
            .collect();
        let mut recipients = Vec::new();
        for key in due {
            let Some(msg) = self.pending.remove(&key) else {
                continue;
            };
            match self.deliver_one(msg, t, tick) {
                Ok(recipient) => {
                    if !recipients.contains(&recipient) {
                        recipients.push(recipient);
                    }
                }
                Err(detail) => {
                    // Already logged as Rejected inside deliver_one failures that still emit events.
                    let _ = detail;
                }
            }
        }
        recipients.sort();
        recipients
    }

    fn deliver_one(
        &mut self,
        msg: AgentMessage,
        t: i64,
        tick: u64,
    ) -> std::result::Result<String, String> {
        if !self.known_agents.contains_key(&msg.recipient_id) {
            self.events.push(MessageEvent {
                sim_unix_seconds: t,
                tick,
                message_id: msg.message_id.clone(),
                sender_id: msg.sender_id.clone(),
                recipient_id: msg.recipient_id.clone(),
                event: MessageEventKind::Rejected,
                detail: Some("unknown recipient at delivery".into()),
                payload_digest: Some(msg.payload_digest.clone()),
            });
            return Err("unknown recipient".into());
        }
        let inbox = self.inboxes.entry(msg.recipient_id.clone()).or_default();
        // Expire old messages.
        while let Some(front) = inbox.front() {
            if t - front.delivered_unix_seconds > self.cfg.inbox_retention_seconds {
                let expired = inbox.pop_front().unwrap();
                self.events.push(MessageEvent {
                    sim_unix_seconds: t,
                    tick,
                    message_id: expired.message_id,
                    sender_id: expired.sender_id,
                    recipient_id: expired.recipient_id,
                    event: MessageEventKind::Expired,
                    detail: Some("inbox retention exceeded".into()),
                    payload_digest: Some(expired.payload_digest),
                });
            } else {
                break;
            }
        }
        if inbox.len() >= self.cfg.max_inbox {
            self.events.push(MessageEvent {
                sim_unix_seconds: t,
                tick,
                message_id: msg.message_id.clone(),
                sender_id: msg.sender_id.clone(),
                recipient_id: msg.recipient_id.clone(),
                event: MessageEventKind::Rejected,
                detail: Some("inbox capacity exceeded".into()),
                payload_digest: Some(msg.payload_digest.clone()),
            });
            return Err("inbox full".into());
        }
        let recipient = msg.recipient_id.clone();
        inbox.push_back(InboxMessage::from_delivered(&msg, t));
        self.events.push(MessageEvent {
            sim_unix_seconds: t,
            tick,
            message_id: msg.message_id.clone(),
            sender_id: msg.sender_id.clone(),
            recipient_id: recipient.clone(),
            event: MessageEventKind::Delivered,
            detail: None,
            payload_digest: Some(msg.payload_digest.clone()),
        });
        Ok(recipient)
    }

    /// Queue a send into the current decision-batch outbox (not yet pending).
    pub fn enqueue_send(
        &mut self,
        sender_id: &str,
        recipient_id: &str,
        payload: MessagePayload,
        send_unix_seconds: i64,
        latency_seconds: Option<i64>,
        tick: u64,
    ) -> Result<AgentMessage> {
        if !self.cfg.enabled {
            return Err(NullwakeError::Validation(
                "communication is disabled for this experiment".into(),
            ));
        }
        if !self.known_agents.contains_key(sender_id) {
            return Err(NullwakeError::Validation(format!(
                "unknown message sender '{sender_id}'"
            )));
        }
        if !self.known_agents.contains_key(recipient_id) {
            self.seq += 1;
            let message_id = format!("msg-{sender_id}-{}", self.seq);
            self.events.push(MessageEvent {
                sim_unix_seconds: send_unix_seconds,
                tick,
                message_id: message_id.clone(),
                sender_id: sender_id.to_string(),
                recipient_id: recipient_id.to_string(),
                event: MessageEventKind::Rejected,
                detail: Some("unknown recipient".into()),
                payload_digest: None,
            });
            return Err(NullwakeError::Validation(format!(
                "unknown message recipient '{recipient_id}'"
            )));
        }
        let pending_for_sender = self
            .pending
            .values()
            .filter(|m| m.sender_id == sender_id)
            .count()
            + self
                .batch_outbox
                .iter()
                .filter(|m| m.sender_id == sender_id)
                .count();
        if pending_for_sender >= self.cfg.max_pending_per_agent {
            return Err(NullwakeError::Validation(format!(
                "sender '{sender_id}' pending message capacity exceeded"
            )));
        }
        let latency = latency_seconds.unwrap_or(self.cfg.default_latency_seconds);
        if latency < 0 {
            return Err(NullwakeError::Validation(
                "message latency_seconds must be non-negative".into(),
            ));
        }
        self.seq += 1;
        let message_id = format!("msg-{sender_id}-{}", self.seq);
        if self.seen_ids.contains_key(&message_id) {
            self.events.push(MessageEvent {
                sim_unix_seconds: send_unix_seconds,
                tick,
                message_id: message_id.clone(),
                sender_id: sender_id.to_string(),
                recipient_id: recipient_id.to_string(),
                event: MessageEventKind::Rejected,
                detail: Some("duplicate message_id".into()),
                payload_digest: None,
            });
            return Err(NullwakeError::Validation(format!(
                "duplicate message_id '{message_id}'"
            )));
        }
        let msg = AgentMessage::new(
            message_id,
            sender_id,
            recipient_id,
            payload,
            send_unix_seconds,
            latency,
        )?;
        self.seen_ids.insert(msg.message_id.clone(), true);
        self.events.push(MessageEvent {
            sim_unix_seconds: send_unix_seconds,
            tick,
            message_id: msg.message_id.clone(),
            sender_id: msg.sender_id.clone(),
            recipient_id: msg.recipient_id.clone(),
            event: MessageEventKind::Created,
            detail: None,
            payload_digest: Some(msg.payload_digest.clone()),
        });
        self.batch_outbox.push(msg.clone());
        Ok(msg)
    }

    /// After the decision batch: move outbox into the pending delivery queue.
    ///
    /// **Zero-latency contract:** configured latency `0` is *not* instantaneous.
    /// It is a minimum **one simulation-second** delay (`send + 1`) so the message
    /// clears the pre-decision snapshot barrier (ADR-0008/0009). Positive latency
    /// is honored exactly (`send + latency`). Sub-tick physics breakpoints do not
    /// create same-T message microsteps; delivery times are integer unix seconds.
    pub fn flush_batch_outbox(&mut self, tick: u64) {
        let outbox = std::mem::take(&mut self.batch_outbox);
        for mut msg in outbox {
            if msg.delivery_unix_seconds <= msg.send_unix_seconds {
                match msg.send_unix_seconds.checked_add(1) {
                    Some(t) => msg.delivery_unix_seconds = t,
                    None => {
                        self.events.push(MessageEvent {
                            sim_unix_seconds: msg.send_unix_seconds,
                            tick,
                            message_id: msg.message_id.clone(),
                            sender_id: msg.sender_id.clone(),
                            recipient_id: msg.recipient_id.clone(),
                            event: MessageEventKind::Rejected,
                            detail: Some("delivery timestamp overflow on zero-latency bump".into()),
                            payload_digest: Some(msg.payload_digest.clone()),
                        });
                        continue;
                    }
                }
            }
            if self.seen_ids.contains_key(&msg.message_id)
                && self.pending.keys().any(|(_, id)| id == &msg.message_id)
            {
                self.events.push(MessageEvent {
                    sim_unix_seconds: msg.send_unix_seconds,
                    tick,
                    message_id: msg.message_id.clone(),
                    sender_id: msg.sender_id.clone(),
                    recipient_id: msg.recipient_id.clone(),
                    event: MessageEventKind::Rejected,
                    detail: Some("duplicate message_id in pending queue".into()),
                    payload_digest: Some(msg.payload_digest.clone()),
                });
                continue;
            }
            self.events.push(MessageEvent {
                sim_unix_seconds: msg.send_unix_seconds,
                tick,
                message_id: msg.message_id.clone(),
                sender_id: msg.sender_id.clone(),
                recipient_id: msg.recipient_id.clone(),
                event: MessageEventKind::Scheduled,
                detail: Some(format!(
                    "delivery_unix_seconds={}",
                    msg.delivery_unix_seconds
                )),
                payload_digest: Some(msg.payload_digest.clone()),
            });
            let key = (msg.delivery_unix_seconds, msg.message_id.clone());
            self.pending.insert(key, msg);
        }
    }

    /// Explicitly close undelivered pending messages at simulation end.
    pub fn finalize_at_end(&mut self, end_unix: i64, tick: u64) {
        let leftover: Vec<_> = std::mem::take(&mut self.pending).into_values().collect();
        for msg in leftover {
            self.events.push(MessageEvent {
                sim_unix_seconds: end_unix,
                tick,
                message_id: msg.message_id,
                sender_id: msg.sender_id,
                recipient_id: msg.recipient_id,
                event: MessageEventKind::UndeliveredAtEnd,
                detail: Some(format!(
                    "scheduled_delivery={} beyond or unused before end={}",
                    msg.delivery_unix_seconds, end_unix
                )),
                payload_digest: Some(msg.payload_digest),
            });
        }
    }

    pub fn counts(&self) -> MessageCounts {
        let mut sent = 0usize;
        let mut delivered = 0usize;
        let mut rejected = 0usize;
        let mut expired = 0usize;
        let mut undelivered_at_end = 0usize;
        for e in &self.events {
            match e.event {
                MessageEventKind::Created => sent += 1,
                MessageEventKind::Delivered => delivered += 1,
                MessageEventKind::Rejected => rejected += 1,
                MessageEventKind::Expired => expired += 1,
                MessageEventKind::UndeliveredAtEnd => undelivered_at_end += 1,
                MessageEventKind::Scheduled => {}
            }
        }
        MessageCounts {
            sent,
            delivered,
            rejected,
            expired,
            undelivered_at_end,
            pending: self.pending.len(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MessageCounts {
    pub sent: usize,
    pub delivered: usize,
    pub rejected: usize,
    pub expired: usize,
    #[serde(default)]
    pub undelivered_at_end: usize,
    pub pending: usize,
}

/// Peer kinematics derived solely from `PreDecisionSnapshot` (M4B).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PeerObservation {
    pub agent_id: String,
    pub position: crate::space::Position2,
    pub movement_status: crate::agent::MovementStatus,
    pub observed_unix_seconds: i64,
    pub distance_m: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bus(latency: i64) -> MessageBus {
        MessageBus::new(
            MessageBusConfig {
                enabled: true,
                default_latency_seconds: latency,
                max_inbox: 2,
                max_pending_per_agent: 2,
                inbox_retention_seconds: 5,
            },
            ["a".into(), "b".into(), "c".into()],
        )
    }

    #[test]
    fn zero_latency_is_minimum_one_second_not_instant() {
        let mut bus = bus(0);
        let msg = bus
            .enqueue_send("a", "b", MessagePayload::RequestLocation, 100, None, 0)
            .unwrap();
        assert_eq!(msg.delivery_unix_seconds, 100); // created with configured 0
        bus.flush_batch_outbox(0);
        assert!(bus.pending.contains_key(&(101, msg.message_id.clone())));
        assert!(bus.deliver_due_at(100, 0).is_empty());
        assert_eq!(bus.deliver_due_at(101, 0), vec!["b".to_string()]);
    }

    #[test]
    fn positive_latency_honored_exactly() {
        let mut bus = bus(7);
        let msg = bus
            .enqueue_send("a", "b", MessagePayload::RequestLocation, 10, Some(7), 0)
            .unwrap();
        assert_eq!(msg.delivery_unix_seconds, 17);
        bus.flush_batch_outbox(0);
        assert!(bus.pending.contains_key(&(17, msg.message_id)));
    }

    #[test]
    fn self_message_rejected() {
        let mut bus = bus(0);
        let err = bus
            .enqueue_send("a", "a", MessagePayload::RequestLocation, 0, None, 0)
            .unwrap_err();
        assert!(err.to_string().contains("differ from sender"));
    }

    #[test]
    fn invalid_recipient_emits_rejected_event() {
        let mut bus = bus(0);
        let err = bus
            .enqueue_send("a", "ghost", MessagePayload::RequestLocation, 0, None, 0)
            .unwrap_err();
        assert!(err.to_string().contains("unknown message recipient"));
        assert!(bus
            .events
            .iter()
            .any(|e| e.event == MessageEventKind::Rejected
                && e.detail.as_deref() == Some("unknown recipient")));
    }

    #[test]
    fn pending_capacity_rejected_explicitly() {
        let mut bus = bus(5);
        bus.enqueue_send("a", "b", MessagePayload::RequestLocation, 0, None, 0)
            .unwrap();
        bus.enqueue_send("a", "c", MessagePayload::RequestLocation, 0, None, 0)
            .unwrap();
        let err = bus
            .enqueue_send("a", "b", MessagePayload::RequestLocation, 0, None, 0)
            .unwrap_err();
        assert!(err.to_string().contains("pending message capacity"));
    }

    #[test]
    fn inbox_capacity_rejects_with_event() {
        let mut bus = bus(0);
        let m1 =
            AgentMessage::new("msg-a-x1", "a", "b", MessagePayload::RequestLocation, 0, 1).unwrap();
        let m2 =
            AgentMessage::new("msg-a-x2", "a", "b", MessagePayload::RequestLocation, 0, 1).unwrap();
        let m3 =
            AgentMessage::new("msg-a-x3", "a", "b", MessagePayload::RequestLocation, 0, 1).unwrap();
        bus.pending.insert((1, m1.message_id.clone()), m1);
        bus.pending.insert((1, m2.message_id.clone()), m2);
        bus.pending.insert((1, m3.message_id.clone()), m3);
        bus.deliver_due_at(1, 0);
        assert_eq!(bus.inbox_for("b").len(), 2);
        assert!(bus.events.iter().any(|e| {
            e.event == MessageEventKind::Rejected
                && e.detail.as_deref() == Some("inbox capacity exceeded")
        }));
    }

    #[test]
    fn simultaneous_deliveries_ordered_by_message_id() {
        let mut bus = bus(0);
        let m_late =
            AgentMessage::new("msg-z", "a", "b", MessagePayload::RequestLocation, 0, 5).unwrap();
        let m_early = AgentMessage::new(
            "msg-a",
            "c",
            "b",
            MessagePayload::Acknowledgment {
                of_message_id: "prior".into(),
            },
            0,
            5,
        )
        .unwrap();
        bus.pending.insert((5, m_late.message_id.clone()), m_late);
        bus.pending.insert((5, m_early.message_id.clone()), m_early);
        bus.deliver_due_at(5, 1);
        let inbox = bus.inbox_for("b");
        assert_eq!(inbox.len(), 2);
        assert_eq!(inbox[0].message_id, "msg-a");
        assert_eq!(inbox[1].message_id, "msg-z");
    }

    #[test]
    fn inbox_retention_expires_with_event() {
        let mut bus = bus(0);
        let m =
            AgentMessage::new("msg-old", "a", "b", MessagePayload::RequestLocation, 0, 1).unwrap();
        bus.pending.insert((1, m.message_id.clone()), m);
        bus.deliver_due_at(1, 0);
        assert_eq!(bus.inbox_for("b").len(), 1);
        let m2 =
            AgentMessage::new("msg-new", "a", "b", MessagePayload::RequestLocation, 0, 10).unwrap();
        bus.pending.insert((10, m2.message_id.clone()), m2);
        bus.deliver_due_at(10, 1);
        // retention 5 → delivered@1 expires when t=10 (>1+5)
        assert!(bus
            .events
            .iter()
            .any(|e| e.event == MessageEventKind::Expired));
        assert_eq!(bus.inbox_for("b").len(), 1);
        assert_eq!(bus.inbox_for("b")[0].message_id, "msg-new");
    }

    #[test]
    fn undelivered_at_end_is_explicit() {
        let mut bus = bus(100);
        bus.enqueue_send("a", "b", MessagePayload::RequestLocation, 0, Some(100), 0)
            .unwrap();
        bus.flush_batch_outbox(0);
        assert_eq!(bus.pending.len(), 1);
        bus.finalize_at_end(30, 3);
        assert!(bus.pending.is_empty());
        assert_eq!(bus.counts().undelivered_at_end, 1);
        assert!(bus
            .events
            .iter()
            .any(|e| e.event == MessageEventKind::UndeliveredAtEnd));
    }

    #[test]
    fn delivery_timestamp_overflow_rejected() {
        let err = AgentMessage::new(
            "msg",
            "a",
            "b",
            MessagePayload::RequestLocation,
            i64::MAX,
            1,
        )
        .unwrap_err();
        assert!(err.to_string().contains("overflow"));
    }

    #[test]
    fn zero_latency_bump_overflow_rejected() {
        let mut bus = bus(0);
        bus.batch_outbox.push(AgentMessage {
            schema_version: MESSAGE_SCHEMA_VERSION.into(),
            message_id: "msg-edge".into(),
            sender_id: "a".into(),
            recipient_id: "b".into(),
            message_type: MessageType::RequestLocation,
            payload: MessagePayload::RequestLocation,
            send_unix_seconds: i64::MAX,
            delivery_unix_seconds: i64::MAX, // <= send → bump path
            payload_digest: "x".into(),
        });
        bus.flush_batch_outbox(0);
        assert!(bus.pending.is_empty());
        assert!(bus.events.iter().any(|e| {
            e.event == MessageEventKind::Rejected
                && e.detail.as_deref().is_some_and(|d| d.contains("overflow"))
        }));
    }

    #[test]
    fn inbox_preserves_full_provenance() {
        let mut bus = bus(0);
        let payload = MessagePayload::LocationReport { x_m: 1.0, y_m: 2.0 };
        let msg = bus
            .enqueue_send("a", "b", payload.clone(), 40, Some(3), 0)
            .unwrap();
        bus.flush_batch_outbox(0);
        bus.deliver_due_at(43, 1);
        let inbox = bus.inbox_for("b");
        assert_eq!(inbox.len(), 1);
        let m = &inbox[0];
        assert_eq!(m.message_id, msg.message_id);
        assert_eq!(m.sender_id, "a");
        assert_eq!(m.recipient_id, "b");
        assert_eq!(m.payload, payload);
        assert_eq!(m.send_unix_seconds, 40);
        assert_eq!(m.delivered_unix_seconds, 43);
        assert_eq!(m.payload_digest, msg.payload_digest);
    }

    #[test]
    fn recipient_still_receives_after_sender_would_be_isolated() {
        // Pending queue is independent of later sender isolation; delivery proceeds.
        let mut bus = bus(0);
        let msg = bus
            .enqueue_send("a", "b", MessagePayload::RequestLocation, 0, Some(5), 0)
            .unwrap();
        bus.flush_batch_outbox(0);
        // Sender "failure" does not remove known_agents or pending.
        assert_eq!(bus.deliver_due_at(5, 1), vec!["b".to_string()]);
        assert_eq!(bus.inbox_for("b")[0].message_id, msg.message_id);
    }

    #[test]
    fn delivery_to_recipient_proceeds_even_if_recipient_will_not_decide() {
        // Isolation stops decisions; MessageBus still delivers into the inbox.
        let mut bus = bus(0);
        let msg = bus
            .enqueue_send("a", "b", MessagePayload::RequestLocation, 0, Some(2), 0)
            .unwrap();
        bus.flush_batch_outbox(0);
        assert!(bus.known_agents.contains_key("b"));
        assert_eq!(bus.deliver_due_at(2, 0), vec!["b".to_string()]);
        let inbox = bus.inbox_for("b");
        assert_eq!(inbox.len(), 1);
        assert_eq!(inbox[0].recipient_id, "b");
        assert_eq!(inbox[0].message_id, msg.message_id);
    }
}
