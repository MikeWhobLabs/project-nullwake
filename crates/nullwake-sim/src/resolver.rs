//! Action validation and physical resolution.
//!
//! Scripted actions are requests. This module owns authoritative agent physics.
//!
//! # Sub-tick timing
//!
//! Within a tick interval `(from, to]`, the resolver advances physics in
//! segments split at scheduled action times and natural wait completions.
//! Actions may fire at any integer simulation second, not only tick boundaries.

use crate::action::{ActionEvent, ActionEventKind, ActionKind, ActionRejectReason, ScriptedAction};
use crate::agent::{AgentState, MovementStatus, TrajectorySample};
use crate::environment::EnvironmentState;
use crate::observation::AgentObservation;
use crate::space::{DomainBounds, Position2};
use crate::surface_path::{
    advance_by_surface_distance, surface_path_length, validate_path_in_domain, MovementMode,
    SurfaceIntegrationParams, SurfacePathErrorKind,
};
use crate::terrain::TerrainState;
use crate::time::SimClock;

#[derive(Debug, Clone, Copy)]
struct EventTime {
    unix_seconds: i64,
    tick: u64,
}

#[derive(Debug, Clone, PartialEq)]
enum ActiveIntent {
    None,
    Waiting {
        action_id: String,
        until_unix_seconds: i64,
    },
    Walking {
        action_id: String,
        target: Position2,
        /// Total surface length at walk start (`terrain_surface` only).
        surface_length_m: Option<f64>,
        /// Surface metres consumed on this walk (`terrain_surface` only).
        surface_travelled_m: f64,
    },
}

#[derive(Debug, Clone)]
struct AgentRuntime {
    state: AgentState,
    intent: ActiveIntent,
    trajectory: Vec<TrajectorySample>,
    observations: Vec<AgentObservation>,
}

/// Deterministic action resolver.
pub struct ActionResolver {
    domain: DomainBounds,
    agents: Vec<AgentRuntime>,
    events: Vec<ActionEvent>,
    /// Remaining scripted actions sorted by (at, script_index, action_id).
    pending: Vec<ScriptedAction>,
    movement_mode: MovementMode,
    terrain: TerrainState,
    integration: SurfaceIntegrationParams,
}

impl ActionResolver {
    /// Legacy planar resolver (tests). Terrain is a flat analytical cover of `domain`.
    pub fn new(domain: DomainBounds, agents: Vec<AgentState>, script: Vec<ScriptedAction>) -> Self {
        let terrain = flat_cover_terrain(domain);
        Self::with_movement(
            domain,
            agents,
            script,
            MovementMode::LegacyPlanar,
            terrain,
            SurfaceIntegrationParams::default(),
        )
    }

    pub fn with_movement(
        domain: DomainBounds,
        agents: Vec<AgentState>,
        mut script: Vec<ScriptedAction>,
        movement_mode: MovementMode,
        terrain: TerrainState,
        integration: SurfaceIntegrationParams,
    ) -> Self {
        script.sort_by(|a, b| {
            a.at_unix_seconds
                .cmp(&b.at_unix_seconds)
                .then(a.script_index.cmp(&b.script_index))
                .then(a.action_id.cmp(&b.action_id))
        });
        let agents = agents
            .into_iter()
            .map(|mut state| {
                if movement_mode == MovementMode::TerrainSurface {
                    if let Ok(s) = terrain.sample(state.position.x_m, state.position.y_m) {
                        state.ground_elevation_m = Some(s.elevation_m);
                        state.cumulative_surface_distance_m = Some(0.0);
                    }
                }
                AgentRuntime {
                    state,
                    intent: ActiveIntent::None,
                    trajectory: Vec::new(),
                    observations: Vec::new(),
                }
            })
            .collect();
        Self {
            domain,
            agents,
            events: Vec::new(),
            pending: script,
            movement_mode,
            terrain,
            integration,
        }
    }

    pub fn movement_mode(&self) -> MovementMode {
        self.movement_mode
    }

    pub fn events(&self) -> &[ActionEvent] {
        &self.events
    }

    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    pub fn domain(&self) -> DomainBounds {
        self.domain
    }

    pub fn agent_states(&self) -> Vec<AgentState> {
        self.agents.iter().map(|a| a.state.clone()).collect()
    }

    pub fn agent_state(&self, agent_id: &str) -> Option<AgentState> {
        self.agents
            .iter()
            .find(|a| a.state.agent_id == agent_id)
            .map(|a| a.state.clone())
    }

    /// Insert an action into the pending queue (kept sorted).
    pub fn inject_action(&mut self, action: ScriptedAction) {
        let idx = self
            .pending
            .iter()
            .position(|a| {
                (
                    action.at_unix_seconds,
                    action.script_index,
                    &action.action_id,
                ) < (a.at_unix_seconds, a.script_index, &a.action_id)
            })
            .unwrap_or(self.pending.len());
        self.pending.insert(idx, action);
    }

    pub fn next_pending_action_time(&self, after: i64, until: i64) -> Option<i64> {
        self.next_action_time(after, until)
    }

    pub fn next_pending_wait_time(&self, after: i64, until: i64) -> Option<i64> {
        self.next_wait_completion(after, until)
    }

    /// Predicted terrain-surface walk completion (integer-second ceil of L/v).
    pub fn next_pending_walk_time(&self, after: i64, until: i64) -> Option<i64> {
        self.next_walk_completion(after, until)
    }

    /// Integrate physics for `dt_seconds` ending at `(at_unix, tick)`.
    pub fn advance_physics_segment(&mut self, at_unix: i64, tick: u64, dt_seconds: i64) {
        self.advance_physics_at(
            EventTime {
                unix_seconds: at_unix,
                tick,
            },
            dt_seconds,
        );
    }

    /// Apply pending actions scheduled exactly at `at_unix`.
    pub fn apply_actions_at_time(&mut self, at_unix: i64, tick: u64) {
        self.apply_actions_at(EventTime {
            unix_seconds: at_unix,
            tick,
        });
    }

    /// Latest terminal outcome (completed/rejected) for an agent, if any.
    pub fn latest_terminal_outcome(
        &self,
        agent_id: &str,
    ) -> Option<crate::observation::ActionOutcomeSummary> {
        self.events.iter().rev().find_map(|e| {
            if e.agent_id != agent_id {
                return None;
            }
            match e.event {
                ActionEventKind::Completed => Some(crate::observation::ActionOutcomeSummary {
                    action_id: e.action_id.clone(),
                    action_type: e.action_type.clone(),
                    completed: true,
                    rejected: false,
                    physical_event_unix_seconds: e.sim_unix_seconds,
                    reason: None,
                    detail: e.detail.clone(),
                }),
                ActionEventKind::Rejected => Some(crate::observation::ActionOutcomeSummary {
                    action_id: e.action_id.clone(),
                    action_type: e.action_type.clone(),
                    completed: false,
                    rejected: true,
                    physical_event_unix_seconds: e.sim_unix_seconds,
                    reason: e.reason.map(|r| match r {
                        ActionRejectReason::UnknownAgent => "unknown_agent".into(),
                        ActionRejectReason::OutOfBoundsDestination => {
                            "out_of_bounds_destination".into()
                        }
                        ActionRejectReason::NonFiniteCoordinate => "non_finite_coordinate".into(),
                        ActionRejectReason::NonPositiveWaitDuration => {
                            "non_positive_wait_duration".into()
                        }
                        ActionRejectReason::NonPositiveWalkSpeed => {
                            "non_positive_walk_speed".into()
                        }
                        ActionRejectReason::ActionTimeOutOfRange => {
                            "action_time_out_of_range".into()
                        }
                        ActionRejectReason::DuplicateActionId => "duplicate_action_id".into(),
                        ActionRejectReason::InvalidTerrainPath => "invalid_terrain_path".into(),
                        ActionRejectReason::SurfaceIntegrationFailed => {
                            "surface_integration_failed".into()
                        }
                    }),
                    detail: e.detail.clone(),
                }),
                _ => None,
            }
        })
    }

    pub fn trajectories(&self) -> Vec<(String, Vec<TrajectorySample>)> {
        self.agents
            .iter()
            .map(|a| (a.state.agent_id.clone(), a.trajectory.clone()))
            .collect()
    }

    pub fn observations(&self) -> Vec<(String, Vec<AgentObservation>)> {
        self.agents
            .iter()
            .map(|a| (a.state.agent_id.clone(), a.observations.clone()))
            .collect()
    }

    pub fn record_snapshot(&mut self, clock: &SimClock, env: &EnvironmentState) {
        let t = EventTime {
            unix_seconds: clock.now.unix_seconds,
            tick: clock.tick,
        };
        for agent in &mut self.agents {
            agent.trajectory.push(TrajectorySample {
                sim_unix_seconds: t.unix_seconds,
                tick: t.tick,
                position: agent.state.position,
                orientation_deg: agent.state.orientation_deg,
                movement_status: agent.state.movement_status,
                ground_elevation_m: agent.state.ground_elevation_m,
                cumulative_surface_distance_m: agent.state.cumulative_surface_distance_m,
            });
            let mut obs = AgentObservation::from_state(&agent.state, env);
            if self.movement_mode == MovementMode::TerrainSurface {
                obs.movement_mode = Some(self.movement_mode.as_str().into());
                if let Ok(s) = self
                    .terrain
                    .sample(agent.state.position.x_m, agent.state.position.y_m)
                {
                    obs.local_terrain_slope_deg = Some(s.slope_deg);
                    obs.ground_elevation_m = Some(s.elevation_m);
                }
                if let ActiveIntent::Walking {
                    target,
                    surface_length_m: Some(total),
                    surface_travelled_m,
                    ..
                } = &agent.intent
                {
                    let _ = target;
                    obs.remaining_surface_distance_m =
                        Some((*total - *surface_travelled_m).max(0.0));
                }
            }
            agent.observations.push(obs);
        }
    }

    /// Apply all actions scheduled exactly at the current clock instant.
    pub fn apply_actions_at_now(&mut self, clock: &SimClock) {
        let t = EventTime {
            unix_seconds: clock.now.unix_seconds,
            tick: clock.tick,
        };
        self.apply_actions_at(t);
    }

    /// Advance agent physics over `(from, to]` with sub-tick action resolution.
    ///
    /// `to_tick` is the discrete tick index associated with arriving at `to`
    /// (used for event metadata; does not affect physics).
    pub fn advance_interval(&mut self, from: i64, to: i64, to_tick: u64) {
        if to <= from {
            return;
        }
        let mut cursor = from;
        while cursor < to {
            let next_action = self.next_action_time(cursor, to);
            let next_wait = self.next_wait_completion(cursor, to);
            let next_walk = self.next_walk_completion(cursor, to);
            let breakpoint = [next_action, next_wait, next_walk]
                .into_iter()
                .flatten()
                .min();
            let target = breakpoint.unwrap_or(to);
            let dt = target - cursor;
            let t = EventTime {
                unix_seconds: target,
                tick: to_tick,
            };
            if dt > 0 {
                self.advance_physics_at(t, dt);
            }
            // Natural wait completions at `target` are handled in advance_physics_at.
            if next_action == Some(target) {
                self.apply_actions_at(t);
            }
            cursor = target;
        }
    }

    pub fn finalize_incomplete(&mut self, clock: &SimClock) {
        let t = EventTime {
            unix_seconds: clock.now.unix_seconds,
            tick: clock.tick,
        };
        for agent in &mut self.agents {
            match &agent.intent {
                ActiveIntent::Walking {
                    action_id,
                    target,
                    surface_length_m,
                    surface_travelled_m,
                } => {
                    let remaining = match surface_length_m {
                        Some(total) => (total - surface_travelled_m).max(0.0),
                        None => agent.state.position.distance_to(*target),
                    };
                    self.events.push(ActionEvent {
                        sim_unix_seconds: t.unix_seconds,
                        tick: t.tick,
                        action_id: action_id.clone(),
                        agent_id: agent.state.agent_id.clone(),
                        action_type: "walk_to".into(),
                        event: ActionEventKind::IncompleteAtEnd,
                        reason: None,
                        detail: Some(format!("simulation ended with remaining_m={remaining}")),
                        position: Some(agent.state.position),
                    });
                    agent.state.movement_status = MovementStatus::Walking;
                }
                ActiveIntent::Waiting { action_id, .. } => {
                    self.events.push(ActionEvent {
                        sim_unix_seconds: t.unix_seconds,
                        tick: t.tick,
                        action_id: action_id.clone(),
                        agent_id: agent.state.agent_id.clone(),
                        action_type: "wait".into(),
                        event: ActionEventKind::IncompleteAtEnd,
                        reason: None,
                        detail: Some("simulation ended during wait".into()),
                        position: Some(agent.state.position),
                    });
                    agent.state.movement_status = MovementStatus::Waiting;
                }
                ActiveIntent::None => {}
            }
        }
    }

    fn next_action_time(&self, after: i64, until: i64) -> Option<i64> {
        self.pending
            .iter()
            .map(|a| a.at_unix_seconds)
            .find(|&t| t > after && t <= until)
    }

    fn next_wait_completion(&self, after: i64, until: i64) -> Option<i64> {
        self.agents
            .iter()
            .filter_map(|a| match &a.intent {
                ActiveIntent::Waiting {
                    until_unix_seconds, ..
                } if *until_unix_seconds > after && *until_unix_seconds <= until => {
                    Some(*until_unix_seconds)
                }
                _ => None,
            })
            .min()
    }

    /// Predicted walk completion under discrete surface/planar budgets.
    ///
    /// Only scheduled in `terrain_surface` mode so legacy planar mid-tick
    /// completion timestamps (segment-end) stay unchanged. Completion time is
    /// `after + ceil(remaining / speed)` — integer-second ceil quantization
    /// of the continuous `L/v` ideal (documented in ADR-0014).
    fn next_walk_completion(&self, after: i64, until: i64) -> Option<i64> {
        if self.movement_mode != MovementMode::TerrainSurface {
            return None;
        }
        self.agents
            .iter()
            .filter_map(|a| match &a.intent {
                ActiveIntent::Walking {
                    target,
                    surface_length_m,
                    surface_travelled_m,
                    ..
                } => {
                    let speed = a.state.walk_speed_m_s;
                    if !(speed.is_finite() && speed > 0.0) {
                        return None;
                    }
                    let remaining = match surface_length_m {
                        Some(total) => (*total - *surface_travelled_m).max(0.0),
                        None => a.state.position.distance_to(*target),
                    };
                    if remaining <= 0.0 {
                        return None;
                    }
                    let secs = (remaining / speed).ceil() as i64;
                    if secs <= 0 {
                        return None;
                    }
                    let at = after.checked_add(secs)?;
                    if at > after && at <= until {
                        Some(at)
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .min()
    }

    fn apply_actions_at(&mut self, t: EventTime) {
        let mut due = Vec::new();
        while self
            .pending
            .first()
            .map(|a| a.at_unix_seconds == t.unix_seconds)
            .unwrap_or(false)
        {
            due.push(self.pending.remove(0));
        }
        for action in due {
            self.apply_one(&action, t);
        }
        self.refresh_wait_completions(t);
    }

    fn advance_physics_at(&mut self, t: EventTime, dt_seconds: i64) {
        if dt_seconds <= 0 {
            return;
        }
        let dt = dt_seconds as f64;
        for i in 0..self.agents.len() {
            let intent = self.agents[i].intent.clone();
            match intent {
                ActiveIntent::Walking {
                    action_id,
                    target,
                    surface_length_m,
                    surface_travelled_m,
                } => {
                    let speed = self.agents[i].state.walk_speed_m_s;
                    let max_dist = crate::space::quantize(speed * dt);
                    let mode = self.movement_mode;
                    let (next, travelled, remaining, new_surface_travelled) = if mode
                        == MovementMode::TerrainSurface
                    {
                        match advance_by_surface_distance(
                            &self.terrain,
                            self.agents[i].state.position,
                            target,
                            max_dist,
                            &self.integration,
                        ) {
                            Ok(adv) => {
                                let prior = surface_travelled_m;
                                let new_travelled = prior + adv.surface_travelled_m;
                                let rem = match surface_length_m {
                                    Some(total) => (total - new_travelled).max(0.0),
                                    None => adv.remaining_surface_m,
                                };
                                (
                                    adv.next,
                                    adv.surface_travelled_m,
                                    if adv.reached_destination { 0.0 } else { rem },
                                    Some(new_travelled),
                                )
                            }
                            Err(e) => {
                                let reason = match e.kind {
                                    SurfacePathErrorKind::OutOfDomain
                                    | SurfacePathErrorKind::NonFiniteCoordinate => {
                                        ActionRejectReason::InvalidTerrainPath
                                    }
                                    _ => ActionRejectReason::SurfaceIntegrationFailed,
                                };
                                self.reject_runtime(
                                    t,
                                    &action_id,
                                    &self.agents[i].state.agent_id.clone(),
                                    "walk_to",
                                    reason,
                                    Some(e.message),
                                );
                                self.agents[i].intent = ActiveIntent::None;
                                self.agents[i].state.movement_status = MovementStatus::Stationary;
                                continue;
                            }
                        }
                    } else {
                        let (next, travelled) =
                            self.agents[i].state.position.move_toward(target, max_dist);
                        let remaining = next.distance_to(target);
                        (next, travelled, remaining, None)
                    };
                    if !self.domain.contains(next) {
                        self.reject_runtime(
                            t,
                            &action_id,
                            &self.agents[i].state.agent_id.clone(),
                            "walk_to",
                            ActionRejectReason::OutOfBoundsDestination,
                            Some("intermediate position left domain; movement halted".into()),
                        );
                        self.agents[i].intent = ActiveIntent::None;
                        self.agents[i].state.movement_status = MovementStatus::Stationary;
                        continue;
                    }
                    if travelled > 0.0 {
                        self.agents[i].state.orientation_deg =
                            self.agents[i].state.position.heading_toward(target);
                    }
                    self.agents[i].state.position = next;
                    if mode == MovementMode::TerrainSurface {
                        if let Ok(s) = self.terrain.sample(next.x_m, next.y_m) {
                            self.agents[i].state.ground_elevation_m = Some(s.elevation_m);
                        }
                        if let Some(st) = new_surface_travelled {
                            debug_assert!(st >= surface_travelled_m - 1e-12);
                            let cum = self.agents[i]
                                .state
                                .cumulative_surface_distance_m
                                .unwrap_or(0.0)
                                + travelled;
                            self.agents[i].state.cumulative_surface_distance_m = Some(cum);
                            self.agents[i].intent = ActiveIntent::Walking {
                                action_id: action_id.clone(),
                                target,
                                surface_length_m,
                                surface_travelled_m: st,
                            };
                        }
                    }
                    self.agents[i].state.movement_status = MovementStatus::Walking;
                    if remaining == 0.0 {
                        self.agents[i].intent = ActiveIntent::None;
                        self.agents[i].state.movement_status = MovementStatus::Stationary;
                        self.events.push(ActionEvent {
                            sim_unix_seconds: t.unix_seconds,
                            tick: t.tick,
                            action_id,
                            agent_id: self.agents[i].state.agent_id.clone(),
                            action_type: "walk_to".into(),
                            event: ActionEventKind::Completed,
                            reason: None,
                            detail: Some("reached destination".into()),
                            position: Some(next),
                        });
                    } else {
                        if mode == MovementMode::TerrainSurface {
                            // Keep intent with updated surface progress (set above).
                        }
                        self.events.push(ActionEvent {
                            sim_unix_seconds: t.unix_seconds,
                            tick: t.tick,
                            action_id,
                            agent_id: self.agents[i].state.agent_id.clone(),
                            action_type: "walk_to".into(),
                            event: ActionEventKind::Progress,
                            reason: None,
                            detail: Some(format!(
                                "travelled_m={travelled}; remaining_m={remaining}"
                            )),
                            position: Some(next),
                        });
                    }
                }
                ActiveIntent::Waiting {
                    action_id,
                    until_unix_seconds,
                } => {
                    if t.unix_seconds >= until_unix_seconds {
                        self.agents[i].intent = ActiveIntent::None;
                        self.agents[i].state.movement_status = MovementStatus::Stationary;
                        self.events.push(ActionEvent {
                            sim_unix_seconds: t.unix_seconds,
                            tick: t.tick,
                            action_id,
                            agent_id: self.agents[i].state.agent_id.clone(),
                            action_type: "wait".into(),
                            event: ActionEventKind::Completed,
                            reason: None,
                            detail: Some("wait duration elapsed".into()),
                            position: Some(self.agents[i].state.position),
                        });
                    } else {
                        self.agents[i].state.movement_status = MovementStatus::Waiting;
                    }
                }
                ActiveIntent::None => {
                    self.agents[i].state.movement_status = MovementStatus::Stationary;
                }
            }
        }
        self.refresh_wait_completions(t);
    }

    fn refresh_wait_completions(&mut self, t: EventTime) {
        for i in 0..self.agents.len() {
            if let ActiveIntent::Waiting {
                action_id,
                until_unix_seconds,
            } = self.agents[i].intent.clone()
            {
                if t.unix_seconds >= until_unix_seconds {
                    self.agents[i].intent = ActiveIntent::None;
                    self.agents[i].state.movement_status = MovementStatus::Stationary;
                    self.events.push(ActionEvent {
                        sim_unix_seconds: t.unix_seconds,
                        tick: t.tick,
                        action_id,
                        agent_id: self.agents[i].state.agent_id.clone(),
                        action_type: "wait".into(),
                        event: ActionEventKind::Completed,
                        reason: None,
                        detail: Some("wait duration elapsed".into()),
                        position: Some(self.agents[i].state.position),
                    });
                }
            }
        }
    }

    fn apply_one(&mut self, action: &ScriptedAction, t: EventTime) {
        let Some(idx) = self
            .agents
            .iter()
            .position(|a| a.state.agent_id == action.agent_id)
        else {
            self.events.push(ActionEvent {
                sim_unix_seconds: t.unix_seconds,
                tick: t.tick,
                action_id: action.action_id.clone(),
                agent_id: action.agent_id.clone(),
                action_type: action.kind.name().into(),
                event: ActionEventKind::Rejected,
                reason: Some(ActionRejectReason::UnknownAgent),
                detail: Some("agent_id not present in experiment".into()),
                position: None,
            });
            return;
        };

        match &action.kind {
            ActionKind::Stop => {
                self.interrupt_current(idx, t, &action.action_id, "stop");
                self.agents[idx].intent = ActiveIntent::None;
                self.agents[idx].state.movement_status = MovementStatus::Stationary;
                self.events.push(ActionEvent {
                    sim_unix_seconds: t.unix_seconds,
                    tick: t.tick,
                    action_id: action.action_id.clone(),
                    agent_id: action.agent_id.clone(),
                    action_type: "stop".into(),
                    event: ActionEventKind::Completed,
                    reason: None,
                    detail: Some("agent stopped".into()),
                    position: Some(self.agents[idx].state.position),
                });
            }
            ActionKind::Wait { duration_seconds } => {
                if *duration_seconds <= 0 {
                    self.events.push(ActionEvent {
                        sim_unix_seconds: t.unix_seconds,
                        tick: t.tick,
                        action_id: action.action_id.clone(),
                        agent_id: action.agent_id.clone(),
                        action_type: "wait".into(),
                        event: ActionEventKind::Rejected,
                        reason: Some(ActionRejectReason::NonPositiveWaitDuration),
                        detail: None,
                        position: Some(self.agents[idx].state.position),
                    });
                    return;
                }
                self.interrupt_current(idx, t, &action.action_id, "wait");
                let until = t.unix_seconds + duration_seconds;
                self.agents[idx].intent = ActiveIntent::Waiting {
                    action_id: action.action_id.clone(),
                    until_unix_seconds: until,
                };
                self.agents[idx].state.movement_status = MovementStatus::Waiting;
                self.events.push(ActionEvent {
                    sim_unix_seconds: t.unix_seconds,
                    tick: t.tick,
                    action_id: action.action_id.clone(),
                    agent_id: action.agent_id.clone(),
                    action_type: "wait".into(),
                    event: ActionEventKind::Started,
                    reason: None,
                    detail: Some(format!("until_unix_seconds={until}")),
                    position: Some(self.agents[idx].state.position),
                });
            }
            ActionKind::WalkTo { x_m, y_m } => {
                if !x_m.is_finite() || !y_m.is_finite() {
                    self.events.push(ActionEvent {
                        sim_unix_seconds: t.unix_seconds,
                        tick: t.tick,
                        action_id: action.action_id.clone(),
                        agent_id: action.agent_id.clone(),
                        action_type: "walk_to".into(),
                        event: ActionEventKind::Rejected,
                        reason: Some(ActionRejectReason::NonFiniteCoordinate),
                        detail: None,
                        position: Some(self.agents[idx].state.position),
                    });
                    return;
                }
                if self.agents[idx].state.walk_speed_m_s <= 0.0 {
                    self.events.push(ActionEvent {
                        sim_unix_seconds: t.unix_seconds,
                        tick: t.tick,
                        action_id: action.action_id.clone(),
                        agent_id: action.agent_id.clone(),
                        action_type: "walk_to".into(),
                        event: ActionEventKind::Rejected,
                        reason: Some(ActionRejectReason::NonPositiveWalkSpeed),
                        detail: None,
                        position: Some(self.agents[idx].state.position),
                    });
                    return;
                }
                let target = Position2::new(*x_m, *y_m);
                if !self.domain.contains(target) {
                    self.events.push(ActionEvent {
                        sim_unix_seconds: t.unix_seconds,
                        tick: t.tick,
                        action_id: action.action_id.clone(),
                        agent_id: action.agent_id.clone(),
                        action_type: "walk_to".into(),
                        event: ActionEventKind::Rejected,
                        reason: Some(ActionRejectReason::OutOfBoundsDestination),
                        detail: Some(format!(
                            "destination ({}, {}) outside domain",
                            target.x_m, target.y_m
                        )),
                        position: Some(self.agents[idx].state.position),
                    });
                    return;
                }
                let surface_length_m = if self.movement_mode == MovementMode::TerrainSurface {
                    let here = self.agents[idx].state.position;
                    if let Err(e) = validate_path_in_domain(&self.terrain, here, target) {
                        self.events.push(ActionEvent {
                            sim_unix_seconds: t.unix_seconds,
                            tick: t.tick,
                            action_id: action.action_id.clone(),
                            agent_id: action.agent_id.clone(),
                            action_type: "walk_to".into(),
                            event: ActionEventKind::Rejected,
                            reason: Some(ActionRejectReason::InvalidTerrainPath),
                            detail: Some(e.message),
                            position: Some(here),
                        });
                        return;
                    }
                    match surface_path_length(&self.terrain, here, target, &self.integration) {
                        Ok((len, _)) if len.is_finite() && len >= 0.0 => Some(len),
                        Ok(_) => {
                            self.events.push(ActionEvent {
                                sim_unix_seconds: t.unix_seconds,
                                tick: t.tick,
                                action_id: action.action_id.clone(),
                                agent_id: action.agent_id.clone(),
                                action_type: "walk_to".into(),
                                event: ActionEventKind::Rejected,
                                reason: Some(ActionRejectReason::SurfaceIntegrationFailed),
                                detail: Some("surface path length non-finite".into()),
                                position: Some(here),
                            });
                            return;
                        }
                        Err(e) => {
                            let reason = match e.kind {
                                SurfacePathErrorKind::OutOfDomain
                                | SurfacePathErrorKind::NonFiniteCoordinate => {
                                    ActionRejectReason::InvalidTerrainPath
                                }
                                _ => ActionRejectReason::SurfaceIntegrationFailed,
                            };
                            self.events.push(ActionEvent {
                                sim_unix_seconds: t.unix_seconds,
                                tick: t.tick,
                                action_id: action.action_id.clone(),
                                agent_id: action.agent_id.clone(),
                                action_type: "walk_to".into(),
                                event: ActionEventKind::Rejected,
                                reason: Some(reason),
                                detail: Some(e.message),
                                position: Some(here),
                            });
                            return;
                        }
                    }
                } else {
                    None
                };
                self.interrupt_current(idx, t, &action.action_id, "walk_to");
                let here = self.agents[idx].state.position;
                if here.distance_to(target) == 0.0 {
                    self.agents[idx].intent = ActiveIntent::None;
                    self.agents[idx].state.movement_status = MovementStatus::Stationary;
                    self.events.push(ActionEvent {
                        sim_unix_seconds: t.unix_seconds,
                        tick: t.tick,
                        action_id: action.action_id.clone(),
                        agent_id: action.agent_id.clone(),
                        action_type: "walk_to".into(),
                        event: ActionEventKind::Completed,
                        reason: None,
                        detail: Some("zero-distance walk_to".into()),
                        position: Some(here),
                    });
                    return;
                }
                self.agents[idx].state.orientation_deg = here.heading_toward(target);
                self.agents[idx].intent = ActiveIntent::Walking {
                    action_id: action.action_id.clone(),
                    target,
                    surface_length_m,
                    surface_travelled_m: 0.0,
                };
                self.agents[idx].state.movement_status = MovementStatus::Walking;
                let detail = match surface_length_m {
                    Some(len) => format!(
                        "target=({}, {}); surface_length_m={len}; mode={}",
                        target.x_m,
                        target.y_m,
                        self.movement_mode.as_str()
                    ),
                    None => format!("target=({}, {})", target.x_m, target.y_m),
                };
                self.events.push(ActionEvent {
                    sim_unix_seconds: t.unix_seconds,
                    tick: t.tick,
                    action_id: action.action_id.clone(),
                    agent_id: action.agent_id.clone(),
                    action_type: "walk_to".into(),
                    event: ActionEventKind::Started,
                    reason: None,
                    detail: Some(detail),
                    position: Some(here),
                });
            }
        }
    }

    fn interrupt_current(&mut self, idx: usize, t: EventTime, by_action_id: &str, by_type: &str) {
        match self.agents[idx].intent.clone() {
            ActiveIntent::None => {}
            ActiveIntent::Waiting { action_id, .. } | ActiveIntent::Walking { action_id, .. } => {
                let action_type = match self.agents[idx].intent {
                    ActiveIntent::Waiting { .. } => "wait",
                    ActiveIntent::Walking { .. } => "walk_to",
                    ActiveIntent::None => unreachable!(),
                };
                self.events.push(ActionEvent {
                    sim_unix_seconds: t.unix_seconds,
                    tick: t.tick,
                    action_id,
                    agent_id: self.agents[idx].state.agent_id.clone(),
                    action_type: action_type.into(),
                    event: ActionEventKind::Interrupted,
                    reason: None,
                    detail: Some(format!(
                        "interrupted by action_id={by_action_id} type={by_type}"
                    )),
                    position: Some(self.agents[idx].state.position),
                });
                self.agents[idx].intent = ActiveIntent::None;
            }
        }
    }

    fn reject_runtime(
        &mut self,
        t: EventTime,
        action_id: &str,
        agent_id: &str,
        action_type: &str,
        reason: ActionRejectReason,
        detail: Option<String>,
    ) {
        self.events.push(ActionEvent {
            sim_unix_seconds: t.unix_seconds,
            tick: t.tick,
            action_id: action_id.into(),
            agent_id: agent_id.into(),
            action_type: action_type.into(),
            event: ActionEventKind::Rejected,
            reason: Some(reason),
            detail,
            position: None,
        });
    }
}

fn flat_cover_terrain(domain: DomainBounds) -> TerrainState {
    use crate::provenance::Provenance;
    use crate::terrain::{TerrainConfig, TerrainKind, TERRAIN_SCHEMA_VERSION};
    TerrainConfig {
        schema_version: TERRAIN_SCHEMA_VERSION.into(),
        kind: TerrainKind::AnalyticalFlat {
            elevation_m: 0.0,
            min_x_m: domain.min_x_m,
            min_y_m: domain.min_y_m,
            max_x_m: domain.max_x_m,
            max_y_m: domain.max_y_m,
        },
        provenance: Provenance::synthetic("resolver flat cover; not geography"),
        coordinate_reference: None,
    }
    .instantiate()
    .expect("flat cover terrain")
}
