//! Deterministic simulation engine (environment, agents, policies).

use crate::agent::AgentState;
use crate::config::{ExperimentConfig, ENGINE_NAME};
use crate::controller::{
    advance_interval_with_controllers, process_instant_with_controllers, AgentController,
    AgentPolicyFailureMode,
};
use crate::decision::{validate_decision_log_against_config, DecisionLogManifest, DecisionRecord};
use crate::environment::EnvironmentState;
use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;
use crate::message::{MessageBus, MessageBusConfig};
use crate::observation::{KnowledgeSource, KnownGoal};
use crate::output::{
    AgentRunResult, Checkpoint, CheckpointAgentPos, RunBundle, RunMetadata, SemanticWorldHash,
    SimulationResult, ENGINE_VERSION, OUTPUT_SCHEMA_VERSION,
};
use crate::resolver::ActionResolver;
use crate::resource::ResourceWorld;
use crate::rng::{SeedInfo, SimRng};
use crate::space::{DomainBounds, Position2};
use crate::thermal::ThermalWorld;
use crate::time::SimClock;

/// How often to record intermediate checkpoints (every N ticks). Tick 0 and final always recorded.
pub const DEFAULT_CHECKPOINT_INTERVAL: u64 = 60;

pub struct SimulationEngine;

impl SimulationEngine {
    pub fn run(config: &ExperimentConfig) -> Result<SimulationResult> {
        Self::run_inner(config, None)
    }

    pub fn run_with_decision_replay(
        config: &ExperimentConfig,
        decisions: &[DecisionRecord],
    ) -> Result<SimulationResult> {
        validate_decision_log_against_config(decisions, config)?;
        Self::run_inner(config, Some(decisions))
    }

    pub fn run_with_decision_replay_authenticated(
        config: &ExperimentConfig,
        decisions: &[DecisionRecord],
        trusted: &DecisionLogManifest,
    ) -> Result<SimulationResult> {
        validate_decision_log_against_config(decisions, config)?;
        crate::decision::verify_decision_log_manifest(decisions, trusted)?;
        if let Some(expected) = &trusted.config_digest {
            let actual = hash_json(config)?;
            if &actual != expected {
                return Err(NullwakeError::DecisionReplay(format!(
                    "incompatible configuration: config digest {actual} != trusted {expected}"
                )));
            }
        }
        Self::run_inner(config, Some(decisions))
    }

    fn run_inner(
        config: &ExperimentConfig,
        replay: Option<&[DecisionRecord]>,
    ) -> Result<SimulationResult> {
        config.validate()?;
        let failure_mode = AgentPolicyFailureMode::parse(&config.on_agent_policy_failure);

        let mut clock = SimClock::new(
            config.start_instant(),
            config.time_step()?,
            config.duration()?,
        )?;
        let mut env = EnvironmentState::from_config(config, &clock)?;
        let domain = DomainBounds::from_terrain(&env.terrain);
        let mut _rng = SimRng::from_seed(config.simulation.seed);

        let initial_agents: Vec<AgentState> = config
            .agents
            .iter()
            .map(|a| {
                AgentState::new(
                    a.agent_id.clone(),
                    Position2::new(a.initial_x_m, a.initial_y_m),
                    a.initial_orientation_deg,
                    a.walk_speed_m_s,
                )
            })
            .collect();
        let initial_snapshot = initial_agents.clone();
        let script = config.scripted_actions();
        let mut resolver = ActionResolver::with_movement(
            domain,
            initial_agents,
            script.clone(),
            config.simulation.movement_mode,
            env.terrain.clone(),
            config.simulation.surface_integration_params(),
        );

        let mut controllers = build_controllers(config, &domain, replay)?;
        let mut bus = MessageBus::new(
            MessageBusConfig {
                enabled: config.communication.enabled,
                default_latency_seconds: config.communication.default_latency_seconds,
                max_inbox: config.communication.max_inbox,
                max_pending_per_agent: config.communication.max_pending_per_agent,
                inbox_retention_seconds: config.communication.inbox_retention_seconds,
            },
            config.agents.iter().map(|a| a.agent_id.clone()),
        );
        let mut resources = ResourceWorld::new(
            &config.resources,
            config.agents.iter().map(|a| a.agent_id.clone()),
        )?;
        let mut thermal = ThermalWorld::from_configs(&config.thermal_objects)?;
        let mut global_order = 0u64;

        process_instant_with_controllers(
            &mut resolver,
            &mut controllers,
            &mut bus,
            &mut resources,
            &env,
            clock.now.unix_seconds,
            clock.tick,
            &mut global_order,
            failure_mode,
        )?;
        resolver.record_snapshot(&clock, &env);

        let mut checkpoints = Vec::new();
        checkpoints.push(make_checkpoint(&env, &resolver, &resources, &thermal)?);

        while clock.step_forward()? {
            let from = clock.now.unix_seconds - clock.step.as_seconds();
            let to = clock.now.unix_seconds;
            // 1. Environment clock; 2. Thermal integrate (independent of agent breakpoints).
            env.advance_to_clock(&clock);
            thermal.advance_interval(&env, from, to)?;
            // 3. Agent / resource events.
            advance_interval_with_controllers(
                &mut resolver,
                &mut controllers,
                &mut bus,
                &mut resources,
                &env,
                from,
                to,
                clock.tick,
                &mut global_order,
                failure_mode,
            )?;
            // 4–5. Snapshots / checkpoints.
            resolver.record_snapshot(&clock, &env);
            if clock.tick % DEFAULT_CHECKPOINT_INTERVAL == 0 {
                checkpoints.push(make_checkpoint(&env, &resolver, &resources, &thermal)?);
            }
        }

        resolver.finalize_incomplete(&clock);
        bus.finalize_at_end(clock.end.unix_seconds, clock.tick);
        resources.assert_conservation()?;

        if checkpoints
            .last()
            .map(|c| c.tick != env.tick)
            .unwrap_or(true)
        {
            checkpoints.push(make_checkpoint(&env, &resolver, &resources, &thermal)?);
        }

        let start = config.simulation.start_unix_seconds;
        let end = start + config.simulation.duration_seconds;
        for ctrl in &controllers {
            if let Some(rem) = ctrl.replay_queue_remaining() {
                if rem > 0 {
                    return Err(NullwakeError::DecisionReplay(format!(
                        "missing decisions for '{}': {rem} recorded decision(s) unused",
                        ctrl.agent_id
                    )));
                }
            }
            if ctrl.next_decision_time(start - 1, end).is_some() {
                return Err(NullwakeError::DecisionReplay(format!(
                    "decision schedule for '{}' still has unconsumed times after run",
                    ctrl.agent_id
                )));
            }
        }

        let mut decision_log: Vec<DecisionRecord> = controllers
            .iter()
            .flat_map(|c| c.decision_log.iter().cloned())
            .collect();
        decision_log.sort_by_key(|d| d.order_key);

        let final_agents = resolver.agent_states();
        let resource_state = resources.state_snapshot();
        let thermal_objects = thermal.object_states();
        let thermal_ledgers = thermal.all_ledgers.clone();
        let thermal_state = if thermal.is_empty() {
            None
        } else {
            Some(thermal.snapshot()?)
        };
        let world = SemanticWorldHash {
            environment: &env,
            agents: &final_agents,
            resources: &resource_state,
            thermal_objects: &thermal_objects,
        };
        let final_state_hash = hash_json(&world)?;
        let config_digest = hash_json(config)?;

        let trajectories = resolver.trajectories();
        let observations = resolver.observations();
        let mut agents_out = Vec::new();
        for (i, final_state) in final_agents.iter().enumerate() {
            let traj = trajectories
                .iter()
                .find(|(id, _)| id == &final_state.agent_id)
                .map(|(_, t)| t.clone())
                .unwrap_or_default();
            let obs = observations
                .iter()
                .find(|(id, _)| id == &final_state.agent_id)
                .map(|(_, o)| o.clone())
                .unwrap_or_default();
            agents_out.push(AgentRunResult {
                agent_id: final_state.agent_id.clone(),
                initial_state: initial_snapshot[i].clone(),
                final_state: final_state.clone(),
                trajectory: traj,
                observations: obs,
                agent_state_hash: hash_json(final_state)?,
            });
        }

        Ok(SimulationResult {
            schema_version: OUTPUT_SCHEMA_VERSION.to_string(),
            experiment_id: config.experiment_id.clone(),
            config_digest,
            seed: SeedInfo {
                seed: config.simulation.seed,
                stochastic_models_active: false,
            },
            start_unix_seconds: clock.start.unix_seconds,
            end_unix_seconds: clock.end.unix_seconds,
            duration_seconds: clock.target_duration_seconds(),
            time_step_seconds: clock.step.as_seconds(),
            ticks_completed: clock.tick,
            remainder_seconds: clock.remainder_seconds(),
            final_state_hash,
            checkpoints,
            final_environment: env,
            agents: agents_out,
            scripted_actions: script,
            action_events: resolver.events().to_vec(),
            decision_log,
            message_events: bus.events().to_vec(),
            message_counts: bus.counts(),
            resource_events: resources.events().to_vec(),
            resource_state,
            thermal_objects,
            thermal_ledgers,
            thermal_state,
            assumptions: config.assumptions.clone(),
        })
    }

    pub fn run_bundle(
        config: &ExperimentConfig,
        wall_clock_started_at: String,
        output_dir: Option<String>,
        host: Option<String>,
    ) -> Result<RunBundle> {
        let result = Self::run(config)?;
        Ok(RunBundle {
            schema_version: OUTPUT_SCHEMA_VERSION.to_string(),
            metadata: RunMetadata {
                engine_name: ENGINE_NAME.to_string(),
                engine_version: ENGINE_VERSION.to_string(),
                wall_clock_started_at,
                output_dir,
                host,
            },
            config: config.clone(),
            result,
        })
    }
}

fn goals_for_agent(agent: &crate::config::AgentConfig) -> Vec<KnownGoal> {
    match &agent.policy {
        Some(
            crate::config::AgentPolicyConfig::GoalSeek {
                goal_x_m,
                goal_y_m,
                goal_tolerance_m,
                ..
            }
            | crate::config::AgentPolicyConfig::ExternalLlm {
                goal_x_m,
                goal_y_m,
                goal_tolerance_m,
                ..
            },
        ) => {
            let g = Position2::new(*goal_x_m, *goal_y_m);
            vec![KnownGoal {
                goal_id: "primary".into(),
                x_m: g.x_m,
                y_m: g.y_m,
                tolerance_m: crate::space::quantize((*goal_tolerance_m).max(0.0)),
                source: KnowledgeSource::Configured,
            }]
        }
        Some(
            crate::config::AgentPolicyConfig::Informant { .. }
            | crate::config::AgentPolicyConfig::LocationInformed { .. }
            | crate::config::AgentPolicyConfig::ResourceSeeker { .. }
            | crate::config::AgentPolicyConfig::CacheExpedition { .. },
        )
        | None => vec![],
    }
}

fn build_controllers(
    config: &ExperimentConfig,
    domain: &DomainBounds,
    replay: Option<&[DecisionRecord]>,
) -> Result<Vec<AgentController>> {
    let mut agents: Vec<_> = config.agents.iter().collect();
    agents.sort_by(|a, b| a.agent_id.cmp(&b.agent_id));

    let mut out = Vec::new();
    for agent in agents {
        if let Some(records) = replay {
            if agent.policy.is_none() && !records.iter().any(|r| r.agent_id == agent.agent_id) {
                continue;
            }
            if agent.policy.is_some() || records.iter().any(|r| r.agent_id == agent.agent_id) {
                out.push(AgentController::from_replay(
                    agent.agent_id.clone(),
                    records,
                    goals_for_agent(agent),
                    agent.sensing.clone(),
                ));
            }
            continue;
        }
        if let Some(p) = &agent.policy {
            out.push(AgentController::from_config(
                agent.agent_id.clone(),
                p,
                domain,
                agent.sensing.clone(),
            )?);
        }
    }
    // Already sorted by agent_id via agents sort.
    Ok(out)
}

fn make_checkpoint(
    env: &EnvironmentState,
    resolver: &ActionResolver,
    resources: &ResourceWorld,
    thermal: &ThermalWorld,
) -> Result<Checkpoint> {
    let agents = resolver.agent_states();
    let resource_state = resources.state_snapshot();
    let thermal_objects = thermal.object_states();
    let world = SemanticWorldHash {
        environment: env,
        agents: &agents,
        resources: &resource_state,
        thermal_objects: &thermal_objects,
    };
    Ok(Checkpoint {
        tick: env.tick,
        sim_unix_seconds: env.sim_unix_seconds,
        state_hash: hash_json(&world)?,
        ambient_temperature_c: env.ambient_temperature_c,
        wind_speed_m_s: env.wind_speed_m_s.value(),
        wind_direction_deg: env.wind_direction_deg.value(),
        agent_positions: agents
            .iter()
            .map(|a| CheckpointAgentPos {
                agent_id: a.agent_id.clone(),
                x_m: a.position.x_m,
                y_m: a.position.y_m,
                orientation_deg: a.orientation_deg,
                movement_status: a.movement_status,
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{
        EngineRef, EnvironmentParams, ExperimentConfig, ExperimentMetadata, SimulationParams,
        CONFIG_SCHEMA_VERSION,
    };
    use crate::provenance::Provenance;
    use crate::terrain::{TerrainConfig, TerrainKind, TERRAIN_SCHEMA_VERSION};

    fn cfg(duration: i64, step: i64, temp_c: f64, wind: f64) -> ExperimentConfig {
        ExperimentConfig {
            schema_version: CONFIG_SCHEMA_VERSION.to_string(),
            experiment_id: "engine-test".into(),
            assumptions: vec![],
            on_agent_policy_failure: "abort_experiment".into(),
            communication: crate::config::CommunicationConfig::default(),
            engine: EngineRef {
                name: ENGINE_NAME.into(),
                api_version: CONFIG_SCHEMA_VERSION.into(),
            },
            simulation: SimulationParams::new(0, duration, step, 7),
            environment: EnvironmentParams {
                ambient_temperature_c: temp_c,
                wind_speed_m_s: wind,
                wind_direction_deg: 90.0,
                provenance: Provenance::synthetic("test"),
                weather: None,
            },
            terrain: TerrainConfig {
                schema_version: TERRAIN_SCHEMA_VERSION.to_string(),
                kind: TerrainKind::Flat {
                    width_cells: 4,
                    height_cells: 4,
                    cell_size_m: 5.0,
                    elevation_m: 100.0,
                },
                provenance: Provenance::synthetic("test"),
                coordinate_reference: None,
            },
            agents: vec![],
            resources: vec![],
            thermal_objects: vec![],
            metadata: ExperimentMetadata::default(),
        }
    }

    #[test]
    fn identical_runs_match() {
        let c = cfg(120, 10, -15.0, 3.0);
        let a = SimulationEngine::run(&c).unwrap();
        let b = SimulationEngine::run(&c).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn temperature_change_affects_state() {
        let cold = SimulationEngine::run(&cfg(60, 10, -30.0, 3.0)).unwrap();
        let warm = SimulationEngine::run(&cfg(60, 10, -10.0, 3.0)).unwrap();
        assert!(
            warm.final_environment.ambient_temperature_c
                > cold.final_environment.ambient_temperature_c
        );
        assert_ne!(cold.final_state_hash, warm.final_state_hash);
    }

    #[test]
    fn seed_does_not_change_m1_outputs() {
        let mut a = cfg(60, 10, -20.0, 2.0);
        let mut b = a.clone();
        a.simulation.seed = 1;
        b.simulation.seed = 999;
        let ra = SimulationEngine::run(&a).unwrap();
        let rb = SimulationEngine::run(&b).unwrap();
        assert_eq!(ra.final_state_hash, rb.final_state_hash);
        assert!(!ra.seed.stochastic_models_active);
    }
}
