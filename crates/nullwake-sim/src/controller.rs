//! Decision-time orchestration over the action resolver (M3A–M4A).

use std::collections::BTreeMap;

use crate::action::ScriptedAction;
use crate::agent::AgentState;
use crate::config::{AgentPolicyConfig, LlmProviderConfig, SensingConfig};
use crate::decision::{DecisionRecord, DecisionSchedule};
use crate::environment::EnvironmentState;
use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;
use crate::inference::{MockBehavior, MockInferenceAdapter};
use crate::llm_policy::{LlmAgentPolicy, OnInferenceFailure};
use crate::message::{MessageBus, PeerObservation};
use crate::observation::{ActionOutcomeSummary, AgentObservation, KnowledgeSource, KnownGoal};
use crate::policy::{
    AgentPolicy, CacheExpeditionPolicy, DecisionContext, DecisionOutcomeKind, GoalSeekingPolicy,
    InformantPolicy, LocationInformedPolicy, PolicyActionRequest, PolicyDecision,
    RecordedDecisionAction, ReplayPolicy, ResourceSeekerPolicy,
};
use crate::resolver::ActionResolver;
use crate::resource::{AcquireRequest, ResourceWorld};
use crate::space::{DomainBounds, Position2};

/// Immutable world view captured after physics/completions at T and before any
/// same-timestamp policy proposals are applied (ADR-0008).
///
/// Policies never receive this type — only derived `AgentObservation` values.
#[derive(Debug, Clone)]
pub struct PreDecisionSnapshot {
    pub sim_unix_seconds: i64,
    pub ambient_temperature_c: f64,
    pub wind_speed_m_s: f64,
    pub wind_direction_deg: f64,
    /// Cloned weather field for local per-agent sampling (M5B). None = global constants.
    weather: Option<crate::env_fields::EnvFieldState>,
    agents: BTreeMap<String, AgentState>,
    last_outcomes: BTreeMap<String, Option<ActionOutcomeSummary>>,
}

impl PreDecisionSnapshot {
    pub fn capture(resolver: &ActionResolver, env: &EnvironmentState, t: i64) -> Self {
        let mut agents = BTreeMap::new();
        let mut last_outcomes = BTreeMap::new();
        for state in resolver.agent_states() {
            let id = state.agent_id.clone();
            last_outcomes.insert(id.clone(), resolver.latest_terminal_outcome(&id));
            agents.insert(id, state);
        }
        Self {
            sim_unix_seconds: t,
            ambient_temperature_c: env.ambient_temperature_c,
            wind_speed_m_s: env.wind_speed_m_s.value(),
            wind_direction_deg: env.wind_direction_deg.value(),
            weather: env.weather.clone(),
            agents,
            last_outcomes,
        }
    }

    pub fn agent_state(&self, agent_id: &str) -> Option<&AgentState> {
        self.agents.get(agent_id)
    }

    pub fn observation_for(
        &self,
        agent_id: &str,
        goals: Vec<KnownGoal>,
        sensing: &SensingConfig,
        bus: &MessageBus,
        communication_enabled: bool,
        resources: &ResourceWorld,
    ) -> Option<AgentObservation> {
        let agent = self.agents.get(agent_id)?;
        let last = self.last_outcomes.get(agent_id).cloned().flatten();
        let (t_c, w_spd, w_dir) = if let Some(field) = &self.weather {
            match field.sample(
                agent.position.x_m,
                agent.position.y_m,
                self.sim_unix_seconds,
            ) {
                Ok(s) => (
                    s.temperature_c(),
                    s.wind_speed_m_s,
                    s.wind_direction_deg.unwrap_or(0.0),
                ),
                Err(_) => (
                    self.ambient_temperature_c,
                    self.wind_speed_m_s,
                    self.wind_direction_deg,
                ),
            }
        } else {
            (
                self.ambient_temperature_c,
                self.wind_speed_m_s,
                self.wind_direction_deg,
            )
        };
        let mut obs = AgentObservation::for_decision(
            agent,
            self.sim_unix_seconds,
            t_c,
            w_spd,
            w_dir,
            goals,
            last,
        );
        if sensing.enabled {
            let mut peers = Vec::new();
            for (peer_id, peer) in &self.agents {
                if peer_id == agent_id {
                    continue;
                }
                let distance_m = agent.position.distance_to(peer.position);
                if distance_m <= sensing.radius_m {
                    peers.push(PeerObservation {
                        agent_id: peer_id.clone(),
                        position: peer.position,
                        movement_status: peer.movement_status,
                        observed_unix_seconds: self.sim_unix_seconds,
                        distance_m,
                    });
                }
            }
            peers.sort_by(|a, b| a.agent_id.cmp(&b.agent_id));
            obs = obs.with_peers(peers);
        }
        if communication_enabled {
            obs = obs
                .with_inbox(bus.inbox_for(agent_id))
                .with_send_message_action();
        }
        if !resources.is_empty() {
            let visible = resources.observe_for(agent_id, agent.position, self.sim_unix_seconds);
            obs = obs
                .with_resources(visible)
                .with_last_resource_outcome(resources.last_outcome(agent_id).cloned());
        }
        Some(obs)
    }

    /// Content digest of ambient + per-agent kinematics (for tests / audit).
    /// Not a policy API and not written into decision records.
    pub fn kinematics_digest(&self) -> Result<String> {
        #[derive(serde::Serialize)]
        struct Row<'a> {
            agent_id: &'a str,
            x_m: f64,
            y_m: f64,
            orientation_deg: f64,
            movement_status: crate::agent::MovementStatus,
        }
        let rows: Vec<Row<'_>> = self
            .agents
            .values()
            .map(|a| Row {
                agent_id: &a.agent_id,
                x_m: a.position.x_m,
                y_m: a.position.y_m,
                orientation_deg: a.orientation_deg,
                movement_status: a.movement_status,
            })
            .collect();
        hash_json(&(
            self.sim_unix_seconds,
            self.ambient_temperature_c,
            self.wind_speed_m_s,
            self.wind_direction_deg,
            rows,
        ))
    }
}

pub const MAX_DECISIONS_PER_INSTANT: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentPolicyFailureMode {
    AbortExperiment,
    IsolateAgent,
}

impl AgentPolicyFailureMode {
    pub fn parse(s: &str) -> Self {
        match s {
            "isolate_agent" => Self::IsolateAgent,
            _ => Self::AbortExperiment,
        }
    }
}

pub struct AgentController {
    pub agent_id: String,
    policy: Box<dyn AgentPolicy>,
    schedule: DecisionSchedule,
    goals: Vec<KnownGoal>,
    decision_index: u64,
    pub decision_log: Vec<DecisionRecord>,
    action_seq: u32,
    /// When true, completing a policy-* action schedules a decision at that instant.
    schedule_decision_on_completion: bool,
    /// Replay mode: schedule only from recorded times; never auto-schedule on completion.
    replay_mode: bool,
    /// Remaining replay queue depth (None when not replaying).
    replay_remaining: Option<usize>,
    /// Set when isolate_agent absorbs a policy failure.
    pub failed: bool,
    pub sensing: SensingConfig,
}

impl AgentController {
    pub fn from_config(
        agent_id: String,
        policy_cfg: &AgentPolicyConfig,
        domain: &DomainBounds,
        sensing: SensingConfig,
    ) -> Result<Self> {
        match policy_cfg {
            AgentPolicyConfig::GoalSeek {
                policy_id,
                policy_version,
                goal_x_m,
                goal_y_m,
                goal_tolerance_m,
                first_decision_unix_seconds,
                schedule_decision_on_completion,
                extra_decision_unix_seconds,
            } => {
                let goal = Position2::new(*goal_x_m, *goal_y_m);
                let mut policy =
                    GoalSeekingPolicy::new(goal, *goal_tolerance_m, domain.max_x_m, domain.max_y_m);
                policy.policy_id = policy_id.clone();
                policy.policy_version = policy_version.clone();
                let mut times = vec![*first_decision_unix_seconds];
                times.extend(extra_decision_unix_seconds.iter().copied());
                Ok(Self {
                    agent_id,
                    policy: Box::new(policy),
                    schedule: DecisionSchedule::new(times),
                    goals: vec![KnownGoal {
                        goal_id: "primary".into(),
                        x_m: goal.x_m,
                        y_m: goal.y_m,
                        tolerance_m: crate::space::quantize((*goal_tolerance_m).max(0.0)),
                        source: KnowledgeSource::Configured,
                    }],
                    decision_index: 0,
                    decision_log: Vec::new(),
                    action_seq: 0,
                    schedule_decision_on_completion: *schedule_decision_on_completion,
                    replay_mode: false,
                    replay_remaining: None,
                    failed: false,
                    sensing,
                })
            }
            AgentPolicyConfig::ExternalLlm {
                policy_id,
                policy_version,
                goal_x_m,
                goal_y_m,
                goal_tolerance_m,
                first_decision_unix_seconds,
                schedule_decision_on_completion,
                extra_decision_unix_seconds,
                provider,
                on_failure,
                max_retries,
            } => {
                let goal = Position2::new(*goal_x_m, *goal_y_m);
                let adapter = build_adapter(provider)?;
                let failure = match on_failure.as_str() {
                    "fallback_no_action" => OnInferenceFailure::FallbackNoAction,
                    _ => OnInferenceFailure::Abort,
                };
                let policy = LlmAgentPolicy::new(adapter, *domain, failure, *max_retries)
                    .with_identity(policy_id.clone(), policy_version.clone());
                let mut times = vec![*first_decision_unix_seconds];
                times.extend(extra_decision_unix_seconds.iter().copied());
                Ok(Self {
                    agent_id,
                    policy: Box::new(policy),
                    schedule: DecisionSchedule::new(times),
                    goals: vec![KnownGoal {
                        goal_id: "primary".into(),
                        x_m: goal.x_m,
                        y_m: goal.y_m,
                        tolerance_m: crate::space::quantize((*goal_tolerance_m).max(0.0)),
                        source: KnowledgeSource::Configured,
                    }],
                    decision_index: 0,
                    decision_log: Vec::new(),
                    action_seq: 0,
                    schedule_decision_on_completion: *schedule_decision_on_completion,
                    replay_mode: false,
                    replay_remaining: None,
                    failed: false,
                    sensing,
                })
            }
            AgentPolicyConfig::Informant {
                policy_id,
                policy_version,
                known_x_m,
                known_y_m,
                recipient_id,
                first_decision_unix_seconds,
                schedule_decision_on_completion,
                extra_decision_unix_seconds,
            } => {
                let mut policy = InformantPolicy::new(
                    *known_x_m,
                    *known_y_m,
                    recipient_id.clone(),
                    *first_decision_unix_seconds,
                );
                policy.policy_id = policy_id.clone();
                policy.policy_version = policy_version.clone();
                let mut times = vec![*first_decision_unix_seconds];
                times.extend(extra_decision_unix_seconds.iter().copied());
                Ok(Self {
                    agent_id,
                    policy: Box::new(policy),
                    schedule: DecisionSchedule::new(times),
                    goals: vec![],
                    decision_index: 0,
                    decision_log: Vec::new(),
                    action_seq: 0,
                    schedule_decision_on_completion: *schedule_decision_on_completion,
                    replay_mode: false,
                    replay_remaining: None,
                    failed: false,
                    sensing,
                })
            }
            AgentPolicyConfig::LocationInformed {
                policy_id,
                policy_version,
                goal_tolerance_m,
                first_decision_unix_seconds,
                schedule_decision_on_completion,
                extra_decision_unix_seconds,
            } => {
                let mut policy =
                    LocationInformedPolicy::new(*goal_tolerance_m, domain.max_x_m, domain.max_y_m);
                policy.policy_id = policy_id.clone();
                policy.policy_version = policy_version.clone();
                let mut times = vec![*first_decision_unix_seconds];
                times.extend(extra_decision_unix_seconds.iter().copied());
                Ok(Self {
                    agent_id,
                    policy: Box::new(policy),
                    schedule: DecisionSchedule::new(times),
                    goals: vec![],
                    decision_index: 0,
                    decision_log: Vec::new(),
                    action_seq: 0,
                    schedule_decision_on_completion: *schedule_decision_on_completion,
                    replay_mode: false,
                    replay_remaining: None,
                    failed: false,
                    sensing,
                })
            }
            AgentPolicyConfig::ResourceSeeker {
                policy_id,
                policy_version,
                resource_id,
                quantity,
                first_decision_unix_seconds,
                schedule_decision_on_completion,
                extra_decision_unix_seconds,
            } => {
                let mut policy = ResourceSeekerPolicy::new(resource_id.clone(), *quantity);
                policy.policy_id = policy_id.clone();
                policy.policy_version = policy_version.clone();
                let mut times = vec![*first_decision_unix_seconds];
                times.extend(extra_decision_unix_seconds.iter().copied());
                Ok(Self {
                    agent_id,
                    policy: Box::new(policy),
                    schedule: DecisionSchedule::new(times),
                    goals: vec![],
                    decision_index: 0,
                    decision_log: Vec::new(),
                    action_seq: 0,
                    schedule_decision_on_completion: *schedule_decision_on_completion,
                    replay_mode: false,
                    replay_remaining: None,
                    failed: false,
                    sensing,
                })
            }
            AgentPolicyConfig::CacheExpedition {
                policy_id,
                policy_version,
                known_x_m,
                known_y_m,
                share_with,
                resource_id,
                quantity,
                goal_tolerance_m,
                max_acquire_attempts,
                first_decision_unix_seconds,
                schedule_decision_on_completion,
                extra_decision_unix_seconds,
            } => {
                let known = match (known_x_m, known_y_m) {
                    (Some(x), Some(y)) => Some(Position2::new(*x, *y)),
                    _ => None,
                };
                let mut policy = CacheExpeditionPolicy::new(
                    known,
                    share_with.clone(),
                    resource_id.clone(),
                    *quantity,
                    *goal_tolerance_m,
                    domain.max_x_m,
                    domain.max_y_m,
                    *max_acquire_attempts,
                );
                policy.policy_id = policy_id.clone();
                policy.policy_version = policy_version.clone();
                let mut times = vec![*first_decision_unix_seconds];
                times.extend(extra_decision_unix_seconds.iter().copied());
                Ok(Self {
                    agent_id,
                    policy: Box::new(policy),
                    schedule: DecisionSchedule::new(times),
                    goals: vec![],
                    decision_index: 0,
                    decision_log: Vec::new(),
                    action_seq: 0,
                    schedule_decision_on_completion: *schedule_decision_on_completion,
                    replay_mode: false,
                    replay_remaining: None,
                    failed: false,
                    sensing,
                })
            }
        }
    }

    pub fn from_replay(
        agent_id: String,
        records: &[DecisionRecord],
        goals: Vec<KnownGoal>,
        sensing: SensingConfig,
    ) -> Self {
        let queue: Vec<RecordedDecisionAction> = records
            .iter()
            .filter(|r| r.agent_id == agent_id)
            .map(|r| RecordedDecisionAction {
                sim_unix_seconds: r.sim_unix_seconds,
                decision_index: r.decision_index,
                action: r.selected_action.clone(),
                outcome: r.outcome.clone(),
                next_decision_unix_seconds: None,
            })
            .collect();
        let times: Vec<i64> = queue.iter().map(|d| d.sim_unix_seconds).collect();
        let remaining = queue.len();
        let (policy_id, policy_version) = records
            .iter()
            .find(|r| r.agent_id == agent_id)
            .map(|r| (r.policy_id.clone(), r.policy_version.clone()))
            .unwrap_or_else(|| ("replay".into(), "1.0.0".into()));
        Self {
            agent_id,
            policy: Box::new(ReplayPolicy::with_identity(
                queue,
                policy_id,
                policy_version,
            )),
            schedule: DecisionSchedule::new(times),
            goals,
            decision_index: 0,
            decision_log: Vec::new(),
            action_seq: 0,
            schedule_decision_on_completion: false,
            replay_mode: true,
            replay_remaining: Some(remaining),
            failed: false,
            sensing,
        }
    }

    pub fn goals(&self) -> &[KnownGoal] {
        &self.goals
    }

    pub fn next_decision_time(&self, after: i64, until: i64) -> Option<i64> {
        if self.failed {
            return None;
        }
        self.schedule.next_after(after, until)
    }

    pub fn has_decision_at(&self, t: i64) -> bool {
        !self.failed && self.schedule.contains(t)
    }

    pub fn replay_queue_remaining(&self) -> Option<usize> {
        self.replay_remaining
    }

    /// Commit one decision using a pre-built observation from `PreDecisionSnapshot`.
    ///
    /// Injects physical actions into the resolver (not applied yet) and queues
    /// messages / resource acquires into batch outboxes (applied after the decide batch).
    pub fn commit_decision(
        &mut self,
        t: i64,
        tick: u64,
        observation: AgentObservation,
        resolver: &mut ActionResolver,
        bus: &mut MessageBus,
        resources: &mut ResourceWorld,
        global_order: &mut u64,
        failure_mode: AgentPolicyFailureMode,
    ) -> Result<bool> {
        if self.failed {
            return Ok(false);
        }
        self.schedule.remove(t);

        let ctx = DecisionContext {
            decision_index: self.decision_index,
            sim_unix_seconds: t,
            tick,
            max_decisions_per_instant: MAX_DECISIONS_PER_INSTANT,
            decisions_already_this_instant: 0,
        };

        let decision = match self.policy.decide(&observation, &ctx) {
            Ok(d) => d,
            Err(e) => {
                if matches!(failure_mode, AgentPolicyFailureMode::IsolateAgent)
                    && matches!(e, NullwakeError::PolicyFailure(_))
                {
                    self.failed = true;
                    let isolated = PolicyDecision {
                        outcome: DecisionOutcomeKind::PolicyFailed,
                        action: PolicyActionRequest::None,
                        rationale: format!("isolated agent after policy failure: {e}"),
                        next_decision_unix_seconds: None,
                        inference: None,
                    };
                    let order_key = *global_order;
                    *global_order += 1;
                    let record = DecisionRecord::new_with_inference(
                        t,
                        tick,
                        self.agent_id.clone(),
                        self.policy.policy_id().to_string(),
                        self.policy.policy_version().to_string(),
                        self.decision_index,
                        order_key,
                        observation,
                        isolated.action.clone(),
                        isolated.outcome.clone(),
                        isolated.rationale.clone(),
                        None,
                    )?;
                    self.decision_log.push(record);
                    self.decision_index += 1;
                    self.schedule = DecisionSchedule::new([]);
                    return Ok(true);
                }
                return Err(e);
            }
        };

        if decision.outcome == DecisionOutcomeKind::RejectedByGuard
            && decision.rationale.starts_with("replay mismatch")
        {
            return Err(NullwakeError::DecisionReplay(decision.rationale.clone()));
        }

        let order_key = *global_order;
        *global_order += 1;
        let agent_position = observation.self_position;
        let acquire_eligible = !self.failed
            && observation
                .available_actions
                .iter()
                .any(|a| matches!(a, crate::observation::AvailableActionSpec::AcquireResource));
        let record = DecisionRecord::new_with_inference(
            t,
            tick,
            self.agent_id.clone(),
            self.policy.policy_id().to_string(),
            self.policy.policy_version().to_string(),
            self.decision_index,
            order_key,
            observation,
            decision.action.clone(),
            decision.outcome.clone(),
            decision.rationale.clone(),
            decision.inference.clone(),
        )?;
        self.decision_log.push(record);
        self.decision_index += 1;
        if let Some(rem) = self.replay_remaining.as_mut() {
            *rem = rem.saturating_sub(1);
        }

        if !matches!(
            decision.outcome,
            DecisionOutcomeKind::PolicyFailed | DecisionOutcomeKind::RejectedByGuard
        ) {
            match &decision.action {
                PolicyActionRequest::SendMessage {
                    recipient_id,
                    payload,
                    latency_seconds,
                } => {
                    bus.enqueue_send(
                        &self.agent_id,
                        recipient_id,
                        payload.clone(),
                        t,
                        *latency_seconds,
                        tick,
                    )?;
                }
                PolicyActionRequest::AcquireResource {
                    resource_id,
                    quantity,
                } => {
                    resources.enqueue_acquire(AcquireRequest {
                        agent_id: self.agent_id.clone(),
                        resource_id: resource_id.clone(),
                        quantity: *quantity,
                        agent_position,
                        eligible: acquire_eligible,
                    })?;
                }
                other => {
                    if let Some(kind) = other.to_action_kind() {
                        self.action_seq += 1;
                        let action = ScriptedAction {
                            action_id: format!("policy-{}-{}", self.agent_id, self.action_seq),
                            agent_id: self.agent_id.clone(),
                            at_unix_seconds: t,
                            kind,
                            script_index: 1_000_000 + self.action_seq,
                        };
                        resolver.inject_action(action);
                    }
                }
            }
        }

        if let Some(next) = decision.next_decision_unix_seconds {
            if next > t {
                self.schedule.push(next);
            }
        }

        Ok(true)
    }

    /// Schedule a decision when a message is delivered (no zero-time re-entry).
    pub fn on_message_delivery(&mut self, t: i64) {
        if self.failed || self.replay_mode {
            return;
        }
        // Delivery at T schedules the next decision at T (if not already deciding)
        // only when the agent is not already mid-batch; callers invoke this before
        // the decision batch so T is valid and MAX_DECISIONS_PER_INSTANT still holds.
        self.schedule.push(t);
    }

    pub fn on_resolver_events(&mut self, resolver: &ActionResolver, since: usize, t: i64) {
        if self.failed || self.replay_mode || !self.schedule_decision_on_completion {
            return;
        }
        for e in &resolver.events()[since..] {
            if e.agent_id != self.agent_id {
                continue;
            }
            if !e.action_id.starts_with("policy-") {
                continue;
            }
            match e.event {
                crate::action::ActionEventKind::Completed
                | crate::action::ActionEventKind::Rejected => {
                    self.schedule.push(t);
                }
                _ => {}
            }
        }
    }
}

fn build_adapter(
    provider: &LlmProviderConfig,
) -> Result<Box<dyn crate::inference::InferenceAdapter>> {
    match provider {
        LlmProviderConfig::Mock {
            behavior,
            timeout_ms,
            latency_ms,
            fixed_x_m,
            fixed_y_m,
        } => {
            let behavior = match behavior.as_str() {
                "malformed" => MockBehavior::MalformedOutput,
                "timeout" => MockBehavior::Timeout {
                    sleep_ms: (*timeout_ms).min(20),
                },
                "unavailable" => MockBehavior::Unavailable,
                "navigate_away" => MockBehavior::NavigateAway {
                    x_m: fixed_x_m.unwrap_or(0.0),
                    y_m: fixed_y_m.unwrap_or(0.0),
                },
                "acquire_resource" => MockBehavior::AcquireResource,
                _ => MockBehavior::NavigateToGoal,
            };
            Ok(Box::new(
                MockInferenceAdapter::new(behavior).with_latency(*latency_ms),
            ))
        }
        LlmProviderConfig::OpenAiCompatible {
            endpoint,
            model,
            timeout_ms,
            api_key_env,
        } => {
            #[cfg(feature = "live-inference")]
            {
                let key = api_key_env
                    .as_ref()
                    .and_then(|name| std::env::var(name).ok());
                Ok(Box::new(crate::inference::OpenAiCompatibleAdapter::new(
                    endpoint.clone(),
                    model.clone(),
                    *timeout_ms,
                    key,
                )))
            }
            #[cfg(not(feature = "live-inference"))]
            {
                let _ = (endpoint, model, timeout_ms, api_key_env);
                Err(NullwakeError::Validation(
                    "openai_compatible provider requires the `live-inference` feature".into(),
                ))
            }
        }
    }
}

fn next_decision_across(controllers: &[AgentController], after: i64, until: i64) -> Option<i64> {
    controllers
        .iter()
        .filter_map(|c| c.next_decision_time(after, until))
        .min()
}

/// Run all decisions scheduled at `t` under the simultaneous-decision contract.
fn run_scheduled_decisions_at(
    resolver: &mut ActionResolver,
    controllers: &mut [AgentController],
    bus: &mut MessageBus,
    resources: &mut ResourceWorld,
    env: &EnvironmentState,
    t: i64,
    tick: u64,
    global_order: &mut u64,
    failure_mode: AgentPolicyFailureMode,
) -> Result<()> {
    let scheduled: Vec<usize> = controllers
        .iter()
        .enumerate()
        .filter(|(_, c)| c.has_decision_at(t))
        .map(|(i, _)| i)
        .collect();
    if scheduled.is_empty() {
        return Ok(());
    }

    let snap = PreDecisionSnapshot::capture(resolver, env, t);
    let comms = bus.enabled();
    let mut prepared: Vec<(usize, AgentObservation)> = Vec::with_capacity(scheduled.len());
    for &idx in &scheduled {
        let obs = snap
            .observation_for(
                &controllers[idx].agent_id,
                controllers[idx].goals().to_vec(),
                &controllers[idx].sensing,
                bus,
                comms,
                resources,
            )
            .ok_or_else(|| {
                NullwakeError::Validation(format!(
                    "pre-decision snapshot missing agent '{}'",
                    controllers[idx].agent_id
                ))
            })?;
        prepared.push((idx, obs));
    }

    let mut any_physical = false;
    for (idx, obs) in prepared {
        if controllers[idx].commit_decision(
            t,
            tick,
            obs,
            resolver,
            bus,
            resources,
            global_order,
            failure_mode,
        )? {
            any_physical = true;
        }
    }
    if any_physical {
        resolver.apply_actions_at_time(t, tick);
    }
    // Snapshot barrier: flush sends after observations/decisions; zero-latency bumps to T+1.
    bus.flush_batch_outbox(tick);
    // Resource arbitration after all same-T decisions (ADR-0010).
    resources.resolve_batch(t, tick)?;
    Ok(())
}

fn deliver_messages_at(
    bus: &mut MessageBus,
    controllers: &mut [AgentController],
    t: i64,
    tick: u64,
) {
    let recipients = bus.deliver_due_at(t, tick);
    for rid in recipients {
        if let Some(ctrl) = controllers.iter_mut().find(|c| c.agent_id == rid) {
            ctrl.on_message_delivery(t);
        }
    }
}

/// Advance `(from, to]` for multiple agents (ADR-0008 / ADR-0009 / ADR-0010).
///
/// Instant order at breakpoint T:
/// 1. physics segment ending at T
/// 2. apply pending physical actions at T
/// 3. deliver messages due at T; schedule recipient decisions
/// 4. completion-triggered schedule updates
/// 5. pre-decision snapshot + observations (peers + inbox + resources)
/// 6. decisions in ascending `agent_id` order (inject physical + queue messages/acquires)
/// 7. apply physical injections; flush message outbox; resolve resource batch
pub fn advance_interval_with_controllers(
    resolver: &mut ActionResolver,
    controllers: &mut [AgentController],
    bus: &mut MessageBus,
    resources: &mut ResourceWorld,
    env: &EnvironmentState,
    from: i64,
    to: i64,
    to_tick: u64,
    global_order: &mut u64,
    failure_mode: AgentPolicyFailureMode,
) -> Result<()> {
    if to <= from {
        return Ok(());
    }
    let mut cursor = from;
    while cursor < to {
        let next_action = resolver.next_pending_action_time(cursor, to);
        let next_wait = resolver.next_pending_wait_time(cursor, to);
        let next_walk = resolver.next_pending_walk_time(cursor, to);
        let next_decision = next_decision_across(controllers, cursor, to);
        let next_delivery = bus.next_delivery_time(cursor, to);
        let target = [
            next_action,
            next_wait,
            next_walk,
            next_decision,
            next_delivery,
        ]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(to);
        let dt = target - cursor;
        let before_events = resolver.event_count();
        if dt > 0 {
            resolver.advance_physics_segment(target, to_tick, dt);
        }
        resolver.apply_actions_at_time(target, to_tick);
        deliver_messages_at(bus, controllers, target, to_tick);

        for ctrl in controllers.iter_mut() {
            ctrl.on_resolver_events(resolver, before_events, target);
        }
        run_scheduled_decisions_at(
            resolver,
            controllers,
            bus,
            resources,
            env,
            target,
            to_tick,
            global_order,
            failure_mode,
        )?;
        cursor = target;
    }
    Ok(())
}

pub fn process_instant_with_controllers(
    resolver: &mut ActionResolver,
    controllers: &mut [AgentController],
    bus: &mut MessageBus,
    resources: &mut ResourceWorld,
    env: &EnvironmentState,
    t: i64,
    tick: u64,
    global_order: &mut u64,
    failure_mode: AgentPolicyFailureMode,
) -> Result<()> {
    let before = resolver.event_count();
    resolver.apply_actions_at_time(t, tick);
    deliver_messages_at(bus, controllers, t, tick);
    for ctrl in controllers.iter_mut() {
        ctrl.on_resolver_events(resolver, before, t);
    }
    run_scheduled_decisions_at(
        resolver,
        controllers,
        bus,
        resources,
        env,
        t,
        tick,
        global_order,
        failure_mode,
    )
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;
    use crate::action::{ActionKind, ScriptedAction};
    use crate::agent::MovementStatus;
    use crate::environment::EnvironmentState;
    use crate::space::Position2;
    use crate::time::SimClock;

    #[test]
    fn snapshot_observations_ignore_later_same_t_applies() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("configs/examples/m4a_exp001_independent_nav.toml");
        let cfg = crate::config::ExperimentConfig::load_toml(&path).unwrap();
        let clock = SimClock::new(
            cfg.start_instant(),
            cfg.time_step().unwrap(),
            cfg.duration().unwrap(),
        )
        .unwrap();
        let env = EnvironmentState::from_config(&cfg, &clock).unwrap();
        let domain = DomainBounds::from_terrain(&env.terrain);
        let agents = vec![
            crate::agent::AgentState::new("agent-a", Position2::new(10.0, 10.0), 0.0, 1.0),
            crate::agent::AgentState::new("agent-b", Position2::new(80.0, 80.0), 0.0, 1.0),
        ];
        let mut resolver = ActionResolver::new(domain, agents, vec![]);

        let snap = PreDecisionSnapshot::capture(&resolver, &env, 0);
        let bus = MessageBus::new(
            crate::message::MessageBusConfig::default(),
            ["agent-a".into(), "agent-b".into()],
        );
        let sense_off = SensingConfig::default();
        let resources = ResourceWorld::new(&[], ["agent-a".into(), "agent-b".into()]).unwrap();
        let obs_a = snap
            .observation_for("agent-a", vec![], &sense_off, &bus, false, &resources)
            .unwrap();
        let obs_b = snap
            .observation_for("agent-b", vec![], &sense_off, &bus, false, &resources)
            .unwrap();
        assert_eq!(obs_a.movement_status, MovementStatus::Stationary);
        assert_eq!(obs_b.movement_status, MovementStatus::Stationary);
        let digest = snap.kinematics_digest().unwrap();

        resolver.inject_action(ScriptedAction {
            action_id: "policy-agent-a-1".into(),
            agent_id: "agent-a".into(),
            at_unix_seconds: 0,
            kind: ActionKind::WalkTo {
                x_m: 60.0,
                y_m: 20.0,
            },
            script_index: 1_000_001,
        });
        resolver.apply_actions_at_time(0, 0);
        assert_eq!(
            resolver.agent_state("agent-a").unwrap().movement_status,
            MovementStatus::Walking
        );

        assert_eq!(obs_a.movement_status, MovementStatus::Stationary);
        assert_eq!(
            snap.agent_state("agent-a").unwrap().movement_status,
            MovementStatus::Stationary
        );
        assert_eq!(digest, snap.kinematics_digest().unwrap());

        let live_b = PreDecisionSnapshot::capture(&resolver, &env, 0)
            .observation_for("agent-b", vec![], &sense_off, &bus, false, &resources)
            .unwrap();
        assert_eq!(live_b.movement_status, obs_b.movement_status);
        assert_eq!(live_b.self_position, obs_b.self_position);

        let live_a = PreDecisionSnapshot::capture(&resolver, &env, 0)
            .observation_for("agent-a", vec![], &sense_off, &bus, false, &resources)
            .unwrap();
        assert_ne!(live_a.movement_status, obs_a.movement_status);
    }
}
