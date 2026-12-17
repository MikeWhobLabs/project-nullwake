//! Autonomous policy interface (M3A/M3B).
//!
//! Policies observe and decide. They never mutate authoritative simulation state.

use serde::{Deserialize, Serialize};

use crate::action::ActionKind;
use crate::error::Result;
use crate::inference::InferenceProvenance;
use crate::message::MessagePayload;
use crate::observation::{AgentObservation, AvailableActionSpec};
use crate::space::Position2;

pub const POLICY_API_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionContext {
    pub decision_index: u64,
    pub sim_unix_seconds: i64,
    pub tick: u64,
    /// Hard cap: at most this many policy invocations per agent per timestamp.
    pub max_decisions_per_instant: u32,
    pub decisions_already_this_instant: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PolicyActionRequest {
    None,
    Wait {
        duration_seconds: i64,
    },
    WalkTo {
        x_m: f64,
        y_m: f64,
    },
    Stop,
    /// One-to-one structured message (M4B). Not a physical resolver action.
    SendMessage {
        recipient_id: String,
        payload: MessagePayload,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        latency_seconds: Option<i64>,
    },
    /// Request allocation from a shared resource (M4C). World resolves; policy cannot mutate.
    AcquireResource {
        resource_id: String,
        quantity: u64,
    },
}

impl PolicyActionRequest {
    pub fn to_action_kind(&self) -> Option<ActionKind> {
        match self {
            Self::None | Self::SendMessage { .. } | Self::AcquireResource { .. } => None,
            Self::Wait { duration_seconds } => Some(ActionKind::Wait {
                duration_seconds: *duration_seconds,
            }),
            Self::WalkTo { x_m, y_m } => Some(ActionKind::WalkTo {
                x_m: *x_m,
                y_m: *y_m,
            }),
            Self::Stop => Some(ActionKind::Stop),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionOutcomeKind {
    ActionRequested,
    NoAction,
    GoalSatisfied,
    GoalUnreachable,
    Deferred,
    RejectedByGuard,
    /// External policy failed; only valid when an explicit fallback was configured.
    PolicyFailed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyDecision {
    pub outcome: DecisionOutcomeKind,
    pub action: PolicyActionRequest,
    pub rationale: String,
    /// If set, schedule another decision at this absolute sim time (> current).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_decision_unix_seconds: Option<i64>,
    /// External inference provenance (M3B); absent for deterministic policies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inference: Option<InferenceProvenance>,
}

/// Trait object boundary for interchangeable policies.
pub trait AgentPolicy: Send {
    fn policy_id(&self) -> &str;
    fn policy_version(&self) -> &str;

    fn decide(
        &mut self,
        observation: &AgentObservation,
        context: &DecisionContext,
    ) -> Result<PolicyDecision>;
}

/// Deterministic straight-line goal seeker.
#[derive(Debug, Clone)]
pub struct GoalSeekingPolicy {
    pub policy_id: String,
    pub policy_version: String,
    pub goal: Position2,
    pub goal_tolerance_m: f64,
    pub domain_max_x_m: f64,
    pub domain_max_y_m: f64,
    issued_walk: bool,
    terminal: bool,
}

impl GoalSeekingPolicy {
    pub fn new(
        goal: Position2,
        goal_tolerance_m: f64,
        domain_max_x_m: f64,
        domain_max_y_m: f64,
    ) -> Self {
        Self {
            policy_id: "goal_seek".into(),
            policy_version: "1.0.0".into(),
            goal,
            goal_tolerance_m: crate::space::quantize(goal_tolerance_m.max(0.0)),
            domain_max_x_m,
            domain_max_y_m,
            issued_walk: false,
            terminal: false,
        }
    }

    fn goal_reachable(&self) -> bool {
        self.goal.x_m >= 0.0
            && self.goal.y_m >= 0.0
            && self.goal.x_m <= self.domain_max_x_m
            && self.goal.y_m <= self.domain_max_y_m
            && self.goal.is_finite()
    }

    fn at_goal(&self, obs: &AgentObservation) -> bool {
        obs.self_position.distance_to(self.goal) <= self.goal_tolerance_m
    }
}

impl AgentPolicy for GoalSeekingPolicy {
    fn policy_id(&self) -> &str {
        &self.policy_id
    }

    fn policy_version(&self) -> &str {
        &self.policy_version
    }

    fn decide(
        &mut self,
        observation: &AgentObservation,
        context: &DecisionContext,
    ) -> Result<PolicyDecision> {
        if context.decisions_already_this_instant >= context.max_decisions_per_instant {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::RejectedByGuard,
                action: PolicyActionRequest::None,
                rationale: "zero-time loop guard: max decisions this instant reached".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        if self.terminal {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::NoAction,
                action: PolicyActionRequest::None,
                rationale: "policy already terminal".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        if self.at_goal(observation) {
            self.terminal = true;
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::GoalSatisfied,
                action: PolicyActionRequest::None,
                rationale: "goal already satisfied".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        if !self.goal_reachable() {
            self.terminal = true;
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::GoalUnreachable,
                action: PolicyActionRequest::None,
                rationale: "goal outside valid domain".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        if let Some(outcome) = &observation.last_action_outcome {
            if outcome.rejected {
                self.terminal = true;
                return Ok(PolicyDecision {
                    outcome: DecisionOutcomeKind::GoalUnreachable,
                    action: PolicyActionRequest::None,
                    rationale: format!(
                        "previous action rejected ({}); no retry",
                        outcome.reason.clone().unwrap_or_else(|| "unknown".into())
                    ),
                    next_decision_unix_seconds: None,
                    inference: None,
                });
            }
            if outcome.completed && self.issued_walk {
                if self.at_goal(observation) {
                    self.terminal = true;
                    return Ok(PolicyDecision {
                        outcome: DecisionOutcomeKind::GoalSatisfied,
                        action: PolicyActionRequest::None,
                        rationale: "walk completed; goal reached".into(),
                        next_decision_unix_seconds: None,
                        inference: None,
                    });
                }
            }
        }

        if observation.movement_status == crate::agent::MovementStatus::Walking && self.issued_walk
        {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::Deferred,
                action: PolicyActionRequest::None,
                rationale: "walk already in progress".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        // Ensure walk_to is in the available set (engine always offers it for M3A).
        let _ = AvailableActionSpec::WalkTo;
        self.issued_walk = true;
        Ok(PolicyDecision {
            outcome: DecisionOutcomeKind::ActionRequested,
            action: PolicyActionRequest::WalkTo {
                x_m: self.goal.x_m,
                y_m: self.goal.y_m,
            },
            rationale: format!(
                "request walk_to goal ({}, {})",
                self.goal.x_m, self.goal.y_m
            ),
            // Re-evaluate when the walk completes; engine schedules on action events.
            next_decision_unix_seconds: None,
            inference: None,
        })
    }
}

/// Informant: knows a location and sends a structured report to a peer (M4B).
#[derive(Debug, Clone)]
pub struct InformantPolicy {
    pub policy_id: String,
    pub policy_version: String,
    pub known_x_m: f64,
    pub known_y_m: f64,
    pub recipient_id: String,
    pub send_at_unix_seconds: i64,
    sent: bool,
    terminal: bool,
}

impl InformantPolicy {
    pub fn new(
        known_x_m: f64,
        known_y_m: f64,
        recipient_id: impl Into<String>,
        send_at_unix_seconds: i64,
    ) -> Self {
        Self {
            policy_id: "informant".into(),
            policy_version: "1.0.0".into(),
            known_x_m: crate::space::quantize(known_x_m),
            known_y_m: crate::space::quantize(known_y_m),
            recipient_id: recipient_id.into(),
            send_at_unix_seconds,
            sent: false,
            terminal: false,
        }
    }
}

impl AgentPolicy for InformantPolicy {
    fn policy_id(&self) -> &str {
        &self.policy_id
    }

    fn policy_version(&self) -> &str {
        &self.policy_version
    }

    fn decide(
        &mut self,
        observation: &AgentObservation,
        context: &DecisionContext,
    ) -> Result<PolicyDecision> {
        if context.decisions_already_this_instant >= context.max_decisions_per_instant {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::RejectedByGuard,
                action: PolicyActionRequest::None,
                rationale: "zero-time loop guard".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }
        if self.terminal {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::NoAction,
                action: PolicyActionRequest::None,
                rationale: "informant terminal".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }
        if !self.sent && context.sim_unix_seconds >= self.send_at_unix_seconds {
            if !observation
                .available_actions
                .iter()
                .any(|a| matches!(a, AvailableActionSpec::SendMessage))
            {
                self.terminal = true;
                return Ok(PolicyDecision {
                    outcome: DecisionOutcomeKind::RejectedByGuard,
                    action: PolicyActionRequest::None,
                    rationale: "send_message not available (communication disabled)".into(),
                    next_decision_unix_seconds: None,
                    inference: None,
                });
            }
            self.sent = true;
            self.terminal = true;
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::ActionRequested,
                action: PolicyActionRequest::SendMessage {
                    recipient_id: self.recipient_id.clone(),
                    payload: MessagePayload::LocationReport {
                        x_m: self.known_x_m,
                        y_m: self.known_y_m,
                    },
                    latency_seconds: None,
                },
                rationale: format!(
                    "send location_report ({}, {}) to {}",
                    self.known_x_m, self.known_y_m, self.recipient_id
                ),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }
        Ok(PolicyDecision {
            outcome: DecisionOutcomeKind::Deferred,
            action: PolicyActionRequest::None,
            rationale: "waiting to send".into(),
            next_decision_unix_seconds: Some(self.send_at_unix_seconds),
            inference: None,
        })
    }
}

/// Seeker with no configured destination; adopts coordinates from inbox (M4B).
#[derive(Debug, Clone)]
pub struct LocationInformedPolicy {
    pub policy_id: String,
    pub policy_version: String,
    pub goal_tolerance_m: f64,
    pub domain_max_x_m: f64,
    pub domain_max_y_m: f64,
    learned_goal: Option<Position2>,
    issued_walk: bool,
    terminal: bool,
}

impl LocationInformedPolicy {
    pub fn new(goal_tolerance_m: f64, domain_max_x_m: f64, domain_max_y_m: f64) -> Self {
        Self {
            policy_id: "location_informed".into(),
            policy_version: "1.0.0".into(),
            goal_tolerance_m: crate::space::quantize(goal_tolerance_m.max(0.0)),
            domain_max_x_m,
            domain_max_y_m,
            learned_goal: None,
            issued_walk: false,
            terminal: false,
        }
    }

    fn adopt_from_inbox(&mut self, observation: &AgentObservation) {
        if self.learned_goal.is_some() {
            return;
        }
        for msg in &observation.inbox {
            if let MessagePayload::LocationReport { x_m, y_m } = &msg.payload {
                self.learned_goal = Some(Position2::new(*x_m, *y_m));
                return;
            }
        }
    }
}

impl AgentPolicy for LocationInformedPolicy {
    fn policy_id(&self) -> &str {
        &self.policy_id
    }

    fn policy_version(&self) -> &str {
        &self.policy_version
    }

    fn decide(
        &mut self,
        observation: &AgentObservation,
        context: &DecisionContext,
    ) -> Result<PolicyDecision> {
        if context.decisions_already_this_instant >= context.max_decisions_per_instant {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::RejectedByGuard,
                action: PolicyActionRequest::None,
                rationale: "zero-time loop guard".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }
        if self.terminal {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::NoAction,
                action: PolicyActionRequest::None,
                rationale: "location_informed terminal".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        self.adopt_from_inbox(observation);

        let Some(goal) = self.learned_goal else {
            // Stay idle; engine schedules on message delivery.
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::Deferred,
                action: PolicyActionRequest::None,
                rationale: "awaiting location_report in inbox".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        };

        if observation.self_position.distance_to(goal) <= self.goal_tolerance_m {
            self.terminal = true;
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::GoalSatisfied,
                action: PolicyActionRequest::None,
                rationale: "arrived at communicated location".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        if goal.x_m < 0.0
            || goal.y_m < 0.0
            || goal.x_m > self.domain_max_x_m
            || goal.y_m > self.domain_max_y_m
        {
            self.terminal = true;
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::GoalUnreachable,
                action: PolicyActionRequest::None,
                rationale: "communicated location outside domain".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        if let Some(outcome) = &observation.last_action_outcome {
            if outcome.rejected {
                self.terminal = true;
                return Ok(PolicyDecision {
                    outcome: DecisionOutcomeKind::GoalUnreachable,
                    action: PolicyActionRequest::None,
                    rationale: "walk rejected".into(),
                    next_decision_unix_seconds: None,
                    inference: None,
                });
            }
            if outcome.completed && self.issued_walk {
                if observation.self_position.distance_to(goal) <= self.goal_tolerance_m {
                    self.terminal = true;
                    return Ok(PolicyDecision {
                        outcome: DecisionOutcomeKind::GoalSatisfied,
                        action: PolicyActionRequest::None,
                        rationale: "walk completed; communicated goal reached".into(),
                        next_decision_unix_seconds: None,
                        inference: None,
                    });
                }
            }
        }

        if observation.movement_status == crate::agent::MovementStatus::Walking && self.issued_walk
        {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::Deferred,
                action: PolicyActionRequest::None,
                rationale: "walk in progress toward communicated location".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        self.issued_walk = true;
        Ok(PolicyDecision {
            outcome: DecisionOutcomeKind::ActionRequested,
            action: PolicyActionRequest::WalkTo {
                x_m: goal.x_m,
                y_m: goal.y_m,
            },
            rationale: format!("walk_to communicated location ({}, {})", goal.x_m, goal.y_m),
            next_decision_unix_seconds: None,
            inference: None,
        })
    }
}

/// Finite-state phases for composed cache expedition (M4D). Synthetic — not human psychology.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpeditionPhase {
    SeekingInformation,
    Navigating,
    Acquiring,
    Completed,
    Blocked,
}

impl ExpeditionPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SeekingInformation => "seeking_information",
            Self::Navigating => "navigating",
            Self::Acquiring => "acquiring",
            Self::Completed => "completed",
            Self::Blocked => "blocked",
        }
    }
}

/// Composed deterministic expedition: learn/share location → navigate → acquire (M4D).
///
/// Priority when multiple actions are available:
/// 1. Recognize terminal acquire outcomes
/// 2. Share known location once (if configured recipient + SendMessage available)
/// 3. Acquire when at destination and action available
/// 4. Walk toward destination
/// 5. Seek information (inbox / visible resources) or wait
///
/// No hardcoded experiment coordinates — destinations come from config memory,
/// delivered messages, or locally observed resources only.
#[derive(Debug, Clone)]
pub struct CacheExpeditionPolicy {
    pub policy_id: String,
    pub policy_version: String,
    /// Configured knowledge (informed agents only). Never invents coords for uninformed.
    known: Option<Position2>,
    /// Peer to share known location with when communication is available.
    share_with: Option<String>,
    preferred_resource_id: String,
    quantity: u64,
    goal_tolerance_m: f64,
    domain_max_x_m: f64,
    domain_max_y_m: f64,
    max_acquire_attempts: u32,
    phase: ExpeditionPhase,
    destination: Option<Position2>,
    shared: bool,
    issued_walk: bool,
    acquire_attempts: u32,
    acquire_requested: bool,
}

impl CacheExpeditionPolicy {
    pub fn new(
        known: Option<Position2>,
        share_with: Option<String>,
        preferred_resource_id: impl Into<String>,
        quantity: u64,
        goal_tolerance_m: f64,
        domain_max_x_m: f64,
        domain_max_y_m: f64,
        max_acquire_attempts: u32,
    ) -> Self {
        let known = known.map(|p| Position2::new(p.x_m, p.y_m));
        let phase = if known.is_some() {
            ExpeditionPhase::Navigating
        } else {
            ExpeditionPhase::SeekingInformation
        };
        Self {
            policy_id: "cache_expedition".into(),
            policy_version: "1.0.0".into(),
            known,
            share_with,
            preferred_resource_id: preferred_resource_id.into(),
            quantity: quantity.max(1),
            goal_tolerance_m: crate::space::quantize(goal_tolerance_m.max(0.0)),
            domain_max_x_m,
            domain_max_y_m,
            max_acquire_attempts: max_acquire_attempts.max(1),
            phase,
            destination: known,
            shared: false,
            issued_walk: false,
            acquire_attempts: 0,
            acquire_requested: false,
        }
    }

    pub fn phase(&self) -> ExpeditionPhase {
        self.phase
    }

    fn adopt_information(&mut self, observation: &AgentObservation) {
        if self.destination.is_some() {
            return;
        }
        for m in &observation.inbox {
            if let MessagePayload::LocationReport { x_m, y_m } = &m.payload {
                self.destination = Some(Position2::new(*x_m, *y_m));
                self.phase = ExpeditionPhase::Navigating;
                return;
            }
        }
        let visible = if self.preferred_resource_id.is_empty() {
            observation.resources.first()
        } else {
            observation
                .resources
                .iter()
                .find(|r| r.resource_id == self.preferred_resource_id)
                .or_else(|| observation.resources.first())
        };
        if let Some(res) = visible {
            self.destination = Some(res.position);
            self.phase = ExpeditionPhase::Navigating;
        }
    }
}

impl AgentPolicy for CacheExpeditionPolicy {
    fn policy_id(&self) -> &str {
        &self.policy_id
    }

    fn policy_version(&self) -> &str {
        &self.policy_version
    }

    fn decide(
        &mut self,
        observation: &AgentObservation,
        context: &DecisionContext,
    ) -> Result<PolicyDecision> {
        let phase_tag = |p: ExpeditionPhase, msg: String| format!("phase={}: {msg}", p.as_str());

        if context.decisions_already_this_instant >= context.max_decisions_per_instant {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::RejectedByGuard,
                action: PolicyActionRequest::None,
                rationale: phase_tag(self.phase, "zero-time loop guard".into()),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        if matches!(
            self.phase,
            ExpeditionPhase::Completed | ExpeditionPhase::Blocked
        ) {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::NoAction,
                action: PolicyActionRequest::None,
                rationale: phase_tag(self.phase, "terminal".into()),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        // 1. Recognize acquisition outcomes.
        if let Some(out) = &observation.last_resource_outcome {
            match out.outcome {
                crate::resource::AllocationOutcome::Allocated => {
                    self.phase = ExpeditionPhase::Completed;
                    self.acquire_requested = false;
                    return Ok(PolicyDecision {
                        outcome: DecisionOutcomeKind::GoalSatisfied,
                        action: PolicyActionRequest::None,
                        rationale: phase_tag(
                            self.phase,
                            format!(
                                "acquired {} from {}",
                                out.allocated_quantity, out.resource_id
                            ),
                        ),
                        next_decision_unix_seconds: None,
                        inference: None,
                    });
                }
                crate::resource::AllocationOutcome::Rejected => {
                    self.acquire_requested = false;
                    if self.acquire_attempts >= self.max_acquire_attempts {
                        self.phase = ExpeditionPhase::Blocked;
                        return Ok(PolicyDecision {
                            outcome: DecisionOutcomeKind::GoalUnreachable,
                            action: PolicyActionRequest::None,
                            rationale: phase_tag(
                                self.phase,
                                format!("acquire rejected: {:?}", out.rejection_reason),
                            ),
                            next_decision_unix_seconds: None,
                            inference: None,
                        });
                    }
                    // Allow another attempt only if still at site with supply.
                    self.phase = ExpeditionPhase::Navigating;
                }
            }
        }

        if self.acquire_requested {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::Deferred,
                action: PolicyActionRequest::None,
                rationale: phase_tag(self.phase, "awaiting acquire outcome".into()),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        self.adopt_information(observation);

        // 2. Share known location once when communication permits.
        if !self.shared {
            if let (Some(known), Some(recipient)) = (self.known, self.share_with.as_ref()) {
                let can_send = observation
                    .available_actions
                    .iter()
                    .any(|a| matches!(a, AvailableActionSpec::SendMessage));
                if can_send {
                    self.shared = true;
                    // Stay in Navigating after share (or Seeking→Navigating if known).
                    if self.destination.is_none() {
                        self.destination = Some(known);
                    }
                    self.phase = ExpeditionPhase::Navigating;
                    return Ok(PolicyDecision {
                        outcome: DecisionOutcomeKind::ActionRequested,
                        action: PolicyActionRequest::SendMessage {
                            recipient_id: recipient.clone(),
                            payload: MessagePayload::LocationReport {
                                x_m: known.x_m,
                                y_m: known.y_m,
                            },
                            latency_seconds: None,
                        },
                        rationale: phase_tag(
                            ExpeditionPhase::SeekingInformation,
                            format!("share location_report with {recipient}"),
                        ),
                        next_decision_unix_seconds: Some(context.sim_unix_seconds + 1),
                        inference: None,
                    });
                }
            }
        }

        let Some(dest) = self.destination else {
            self.phase = ExpeditionPhase::SeekingInformation;
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::Deferred,
                action: PolicyActionRequest::None,
                rationale: phase_tag(
                    self.phase,
                    "awaiting location_report or visible resource".into(),
                ),
                next_decision_unix_seconds: None,
                inference: None,
            });
        };

        if dest.x_m < 0.0
            || dest.y_m < 0.0
            || dest.x_m > self.domain_max_x_m
            || dest.y_m > self.domain_max_y_m
        {
            self.phase = ExpeditionPhase::Blocked;
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::GoalUnreachable,
                action: PolicyActionRequest::None,
                rationale: phase_tag(self.phase, "destination outside domain".into()),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        let at_dest = observation.self_position.distance_to(dest) <= self.goal_tolerance_m;

        // 3. Acquire when at destination.
        if at_dest {
            let can_acquire = observation
                .available_actions
                .iter()
                .any(|a| matches!(a, AvailableActionSpec::AcquireResource));
            let resource_id = observation
                .resources
                .iter()
                .find(|r| {
                    self.preferred_resource_id.is_empty()
                        || r.resource_id == self.preferred_resource_id
                })
                .map(|r| r.resource_id.clone())
                .or_else(|| {
                    if !self.preferred_resource_id.is_empty() {
                        Some(self.preferred_resource_id.clone())
                    } else {
                        None
                    }
                });

            if can_acquire {
                if let Some(rid) = resource_id {
                    let supply_ok = observation
                        .resources
                        .iter()
                        .find(|r| r.resource_id == rid)
                        .map(|r| r.available_quantity >= self.quantity)
                        .unwrap_or(true);
                    if !supply_ok {
                        self.phase = ExpeditionPhase::Blocked;
                        return Ok(PolicyDecision {
                            outcome: DecisionOutcomeKind::GoalUnreachable,
                            action: PolicyActionRequest::None,
                            rationale: phase_tag(self.phase, "observed supply insufficient".into()),
                            next_decision_unix_seconds: None,
                            inference: None,
                        });
                    }
                    self.phase = ExpeditionPhase::Acquiring;
                    self.acquire_attempts += 1;
                    self.acquire_requested = true;
                    return Ok(PolicyDecision {
                        outcome: DecisionOutcomeKind::ActionRequested,
                        action: PolicyActionRequest::AcquireResource {
                            resource_id: rid,
                            quantity: self.quantity,
                        },
                        rationale: phase_tag(
                            self.phase,
                            format!("acquire {} unit(s)", self.quantity),
                        ),
                        next_decision_unix_seconds: Some(context.sim_unix_seconds + 1),
                        inference: None,
                    });
                }
            }
            // At dest but cannot acquire (no visible resource / action) → blocked.
            self.phase = ExpeditionPhase::Blocked;
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::GoalUnreachable,
                action: PolicyActionRequest::None,
                rationale: phase_tag(self.phase, "at destination but acquire unavailable".into()),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        // 4. Navigate.
        self.phase = ExpeditionPhase::Navigating;
        if let Some(outcome) = &observation.last_action_outcome {
            if outcome.rejected {
                self.phase = ExpeditionPhase::Blocked;
                return Ok(PolicyDecision {
                    outcome: DecisionOutcomeKind::GoalUnreachable,
                    action: PolicyActionRequest::None,
                    rationale: phase_tag(self.phase, "walk rejected".into()),
                    next_decision_unix_seconds: None,
                    inference: None,
                });
            }
        }
        if observation.movement_status == crate::agent::MovementStatus::Walking && self.issued_walk
        {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::Deferred,
                action: PolicyActionRequest::None,
                rationale: phase_tag(self.phase, "walk in progress".into()),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }
        self.issued_walk = true;
        Ok(PolicyDecision {
            outcome: DecisionOutcomeKind::ActionRequested,
            action: PolicyActionRequest::WalkTo {
                x_m: dest.x_m,
                y_m: dest.y_m,
            },
            rationale: phase_tag(self.phase, format!("walk_to ({}, {})", dest.x_m, dest.y_m)),
            next_decision_unix_seconds: None,
            inference: None,
        })
    }
}

/// Minimal resource-sensitive policy (M4C): observe → request → recognize → stop.
#[derive(Debug, Clone)]
pub struct ResourceSeekerPolicy {
    pub policy_id: String,
    pub policy_version: String,
    pub resource_id: String,
    pub quantity: u64,
    requested: bool,
    terminal: bool,
}

impl ResourceSeekerPolicy {
    pub fn new(resource_id: impl Into<String>, quantity: u64) -> Self {
        Self {
            policy_id: "resource_seeker".into(),
            policy_version: "1.0.0".into(),
            resource_id: resource_id.into(),
            quantity: quantity.max(1),
            requested: false,
            terminal: false,
        }
    }
}

impl AgentPolicy for ResourceSeekerPolicy {
    fn policy_id(&self) -> &str {
        &self.policy_id
    }

    fn policy_version(&self) -> &str {
        &self.policy_version
    }

    fn decide(
        &mut self,
        observation: &AgentObservation,
        context: &DecisionContext,
    ) -> Result<PolicyDecision> {
        if context.decisions_already_this_instant >= context.max_decisions_per_instant {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::RejectedByGuard,
                action: PolicyActionRequest::None,
                rationale: "zero-time loop guard".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }
        if self.terminal {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::NoAction,
                action: PolicyActionRequest::None,
                rationale: "resource_seeker terminal".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        if let Some(out) = &observation.last_resource_outcome {
            match out.outcome {
                crate::resource::AllocationOutcome::Allocated => {
                    self.terminal = true;
                    return Ok(PolicyDecision {
                        outcome: DecisionOutcomeKind::GoalSatisfied,
                        action: PolicyActionRequest::None,
                        rationale: format!(
                            "acquired {} from {}",
                            out.allocated_quantity, out.resource_id
                        ),
                        next_decision_unix_seconds: None,
                        inference: None,
                    });
                }
                crate::resource::AllocationOutcome::Rejected => {
                    // Explicit failure — no unbounded retries.
                    self.terminal = true;
                    return Ok(PolicyDecision {
                        outcome: DecisionOutcomeKind::GoalUnreachable,
                        action: PolicyActionRequest::None,
                        rationale: format!("acquisition rejected: {:?}", out.rejection_reason),
                        next_decision_unix_seconds: None,
                        inference: None,
                    });
                }
            }
        }

        if self.requested {
            // Waiting for outcome recognition on a later decision.
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::Deferred,
                action: PolicyActionRequest::None,
                rationale: "awaiting resource allocation outcome".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        let target = if self.resource_id.is_empty() {
            observation.resources.first()
        } else {
            observation
                .resources
                .iter()
                .find(|r| r.resource_id == self.resource_id)
        };

        let Some(res) = target else {
            self.terminal = true;
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::GoalUnreachable,
                action: PolicyActionRequest::None,
                rationale: "no visible resource matching seeker target".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        };

        if !observation
            .available_actions
            .iter()
            .any(|a| matches!(a, AvailableActionSpec::AcquireResource))
        {
            self.terminal = true;
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::RejectedByGuard,
                action: PolicyActionRequest::None,
                rationale: "acquire_resource not available".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        if res.available_quantity < self.quantity {
            self.terminal = true;
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::GoalUnreachable,
                action: PolicyActionRequest::None,
                rationale: "observed available quantity insufficient".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }

        self.requested = true;
        // Follow-up at T+1 to read last_resource_outcome (allocation settles after decide batch).
        Ok(PolicyDecision {
            outcome: DecisionOutcomeKind::ActionRequested,
            action: PolicyActionRequest::AcquireResource {
                resource_id: res.resource_id.clone(),
                quantity: self.quantity,
            },
            rationale: format!("acquire {} from {}", self.quantity, res.resource_id),
            next_decision_unix_seconds: Some(context.sim_unix_seconds + 1),
            inference: None,
        })
    }
}

/// Replay previously recorded action requests without invoking a live policy.
#[derive(Debug, Clone)]
pub struct ReplayPolicy {
    pub policy_id: String,
    pub policy_version: String,
    /// Remaining decisions keyed by (sim_unix_seconds, decision_index).
    queue: Vec<RecordedDecisionAction>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordedDecisionAction {
    pub sim_unix_seconds: i64,
    pub decision_index: u64,
    pub action: PolicyActionRequest,
    pub outcome: DecisionOutcomeKind,
    pub next_decision_unix_seconds: Option<i64>,
}

impl ReplayPolicy {
    pub fn new(queue: Vec<RecordedDecisionAction>) -> Self {
        Self::with_identity(queue, "replay".into(), "1.0.0".into())
    }

    pub fn with_identity(
        queue: Vec<RecordedDecisionAction>,
        policy_id: String,
        policy_version: String,
    ) -> Self {
        Self {
            policy_id,
            policy_version,
            queue,
        }
    }

    pub fn remaining(&self) -> usize {
        self.queue.len()
    }
}

impl AgentPolicy for ReplayPolicy {
    fn policy_id(&self) -> &str {
        &self.policy_id
    }

    fn policy_version(&self) -> &str {
        &self.policy_version
    }

    fn decide(
        &mut self,
        _observation: &AgentObservation,
        context: &DecisionContext,
    ) -> Result<PolicyDecision> {
        if self.queue.is_empty() {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::NoAction,
                action: PolicyActionRequest::None,
                rationale: "replay queue empty".into(),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }
        let next = &self.queue[0];
        if next.sim_unix_seconds != context.sim_unix_seconds
            || next.decision_index != context.decision_index
        {
            return Ok(PolicyDecision {
                outcome: DecisionOutcomeKind::RejectedByGuard,
                action: PolicyActionRequest::None,
                rationale: format!(
                    "replay mismatch: expected t={} idx={}, got t={} idx={}",
                    next.sim_unix_seconds,
                    next.decision_index,
                    context.sim_unix_seconds,
                    context.decision_index
                ),
                next_decision_unix_seconds: None,
                inference: None,
            });
        }
        let item = self.queue.remove(0);
        Ok(PolicyDecision {
            outcome: item.outcome,
            action: item.action,
            rationale: "replay recorded action".into(),
            next_decision_unix_seconds: item.next_decision_unix_seconds,
            inference: None,
        })
    }
}
