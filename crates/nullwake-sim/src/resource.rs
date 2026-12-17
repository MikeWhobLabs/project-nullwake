//! Deterministic shared resources and acquisition arbitration (M4C).
//!
//! Policies request. The world allocates. The ledger accounts.
//! Same-T acquisitions apply only after the pre-decision observe/decide batch
//! (ADR-0008 / ADR-0010).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::config::ResourceConfig;
use crate::error::{NullwakeError, Result};
use crate::space::Position2;

pub const RESOURCE_SCHEMA_VERSION: &str = "1.0.0";
pub const RESOURCE_EVENT_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceType {
    /// Stationary supply cache of discrete indivisible units.
    SupplyCache,
}

impl ResourceType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SupplyCache => "supply_cache",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "supply_cache" => Some(Self::SupplyCache),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceEntity {
    pub schema_version: String,
    pub resource_id: String,
    pub resource_type: ResourceType,
    pub position: Position2,
    pub initial_quantity: u64,
    pub available_quantity: u64,
    pub quantity_unit: String,
    pub interaction_radius_m: f64,
    pub observation_radius_m: f64,
}

impl ResourceEntity {
    pub fn from_config(cfg: &ResourceConfig) -> Result<Self> {
        cfg.validate()?;
        let resource_type = ResourceType::parse(&cfg.resource_type).ok_or_else(|| {
            NullwakeError::Validation(format!(
                "unsupported resource_type '{}' (M4C supports supply_cache)",
                cfg.resource_type
            ))
        })?;
        // Missing/zero observation_radius defaults to interaction radius.
        let observation_radius_m = if cfg.observation_radius_m > 0.0 {
            cfg.observation_radius_m
        } else {
            cfg.interaction_radius_m
        };
        Ok(Self {
            schema_version: RESOURCE_SCHEMA_VERSION.to_string(),
            resource_id: cfg.resource_id.clone(),
            resource_type,
            position: Position2::new(cfg.x_m, cfg.y_m),
            initial_quantity: cfg.initial_quantity,
            available_quantity: cfg.initial_quantity,
            quantity_unit: cfg.quantity_unit.clone(),
            interaction_radius_m: cfg.interaction_radius_m,
            observation_radius_m,
        })
    }
}

/// Bounded resource view in an agent observation (snapshot-derived).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceObservation {
    pub resource_id: String,
    pub position: Position2,
    pub resource_type: ResourceType,
    pub available_quantity: u64,
    pub quantity_unit: String,
    pub observed_unix_seconds: i64,
    pub distance_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllocationOutcome {
    Allocated,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectionReason {
    UnknownResource,
    UnknownAgent,
    OutOfRange,
    InsufficientQuantity,
    InvalidQuantity,
    DuplicateRequest,
    AgentIneligible,
    ActionUnavailable,
}

impl RejectionReason {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::UnknownResource => "unknown_resource",
            Self::UnknownAgent => "unknown_agent",
            Self::OutOfRange => "out_of_range",
            Self::InsufficientQuantity => "insufficient_quantity",
            Self::InvalidQuantity => "invalid_quantity",
            Self::DuplicateRequest => "duplicate_request",
            Self::AgentIneligible => "agent_ineligible",
            Self::ActionUnavailable => "action_unavailable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceEvent {
    pub schema_version: String,
    pub sim_unix_seconds: i64,
    pub tick: u64,
    pub resource_id: String,
    pub agent_id: String,
    pub requested_quantity: u64,
    pub allocated_quantity: u64,
    pub outcome: AllocationOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejection_reason: Option<RejectionReason>,
    /// 0-based position in the arbitration sequence at this timestamp.
    pub arbitration_order: u32,
    pub available_before: u64,
    pub available_after: u64,
    pub agent_allocation_before: u64,
    pub agent_allocation_after: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceOutcomeSummary {
    pub resource_id: String,
    pub outcome: AllocationOutcome,
    pub allocated_quantity: u64,
    pub sim_unix_seconds: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejection_reason: Option<RejectionReason>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentAllocation {
    pub agent_id: String,
    pub resource_id: String,
    pub quantity: u64,
}

/// Serializable conservation snapshot for hashing / output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ResourceWorldState {
    #[serde(default)]
    pub resources: Vec<ResourceEntity>,
    #[serde(default)]
    pub allocations: Vec<AgentAllocation>,
}

#[derive(Debug, Clone)]
pub struct AcquireRequest {
    pub agent_id: String,
    pub resource_id: String,
    pub quantity: u64,
    pub agent_position: Position2,
    pub eligible: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ResourceWorld {
    resources: BTreeMap<String, ResourceEntity>,
    /// (agent_id, resource_id) → allocated quantity.
    allocations: BTreeMap<(String, String), u64>,
    batch: Vec<AcquireRequest>,
    events: Vec<ResourceEvent>,
    last_outcomes: BTreeMap<String, ResourceOutcomeSummary>,
    known_agents: BTreeMap<String, bool>,
}

impl ResourceWorld {
    pub fn new(
        configs: &[ResourceConfig],
        agent_ids: impl IntoIterator<Item = String>,
    ) -> Result<Self> {
        let mut resources = BTreeMap::new();
        for cfg in configs {
            if resources.contains_key(&cfg.resource_id) {
                return Err(NullwakeError::Validation(format!(
                    "duplicate resource_id '{}'",
                    cfg.resource_id
                )));
            }
            let entity = ResourceEntity::from_config(cfg)?;
            resources.insert(entity.resource_id.clone(), entity);
        }
        let mut known_agents = BTreeMap::new();
        for id in agent_ids {
            known_agents.insert(id, true);
        }
        Ok(Self {
            resources,
            allocations: BTreeMap::new(),
            batch: Vec::new(),
            events: Vec::new(),
            last_outcomes: BTreeMap::new(),
            known_agents,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.resources.is_empty()
    }

    pub fn events(&self) -> &[ResourceEvent] {
        &self.events
    }

    pub fn last_outcome(&self, agent_id: &str) -> Option<&ResourceOutcomeSummary> {
        self.last_outcomes.get(agent_id)
    }

    pub fn allocation(&self, agent_id: &str, resource_id: &str) -> u64 {
        self.allocations
            .get(&(agent_id.to_string(), resource_id.to_string()))
            .copied()
            .unwrap_or(0)
    }

    pub fn available(&self, resource_id: &str) -> Option<u64> {
        self.resources
            .get(resource_id)
            .map(|r| r.available_quantity)
    }

    pub fn state_snapshot(&self) -> ResourceWorldState {
        let mut resources: Vec<_> = self.resources.values().cloned().collect();
        resources.sort_by(|a, b| a.resource_id.cmp(&b.resource_id));
        let mut allocations: Vec<_> = self
            .allocations
            .iter()
            .map(|((agent_id, resource_id), qty)| AgentAllocation {
                agent_id: agent_id.clone(),
                resource_id: resource_id.clone(),
                quantity: *qty,
            })
            .collect();
        allocations
            .sort_by(|a, b| (&a.agent_id, &a.resource_id).cmp(&(&b.agent_id, &b.resource_id)));
        ResourceWorldState {
            resources,
            allocations,
        }
    }

    /// Visible resources for an agent at snapshot time (immutable view).
    pub fn observe_for(
        &self,
        agent_id: &str,
        agent_position: Position2,
        sim_unix_seconds: i64,
    ) -> Vec<ResourceObservation> {
        let mut out = Vec::new();
        for r in self.resources.values() {
            let distance_m = agent_position.distance_to(r.position);
            if distance_m <= r.observation_radius_m {
                out.push(ResourceObservation {
                    resource_id: r.resource_id.clone(),
                    position: r.position,
                    resource_type: r.resource_type,
                    available_quantity: r.available_quantity,
                    quantity_unit: r.quantity_unit.clone(),
                    observed_unix_seconds: sim_unix_seconds,
                    distance_m,
                });
            }
        }
        out.sort_by(|a, b| a.resource_id.cmp(&b.resource_id));
        let _ = agent_id;
        out
    }

    /// Queue an acquisition request for the current decision batch (not applied yet).
    pub fn enqueue_acquire(&mut self, req: AcquireRequest) -> Result<()> {
        if req.quantity == 0 {
            return Err(NullwakeError::Validation(
                "acquire_resource quantity must be a positive integer".into(),
            ));
        }
        self.batch.push(req);
        Ok(())
    }

    /// Resolve all same-T requests with ascending agent_id arbitration (artificial tie-break).
    ///
    /// All-or-nothing per request. Insertion order of `batch` is ignored.
    pub fn resolve_batch(&mut self, t: i64, tick: u64) -> Result<()> {
        let mut batch = std::mem::take(&mut self.batch);
        // Artificial arbitration: stable ascending agent_id, then resource_id.
        // Not a model of physical priority or fairness (ADR-0010).
        batch.sort_by(|a, b| (&a.agent_id, &a.resource_id).cmp(&(&b.agent_id, &b.resource_id)));

        // Duplicate (agent, resource) in same batch → first wins arbitration seat; rest rejected.
        let mut seen_pair = BTreeMap::new();
        for (order, req) in batch.into_iter().enumerate() {
            let arbitration_order = order as u32;
            let key = (req.agent_id.clone(), req.resource_id.clone());
            if seen_pair.contains_key(&key) {
                self.record_reject(
                    t,
                    tick,
                    &req,
                    arbitration_order,
                    0,
                    RejectionReason::DuplicateRequest,
                );
                continue;
            }
            seen_pair.insert(key, true);
            self.resolve_one(t, tick, req, arbitration_order)?;
        }
        self.assert_conservation()?;
        Ok(())
    }

    fn resolve_one(
        &mut self,
        t: i64,
        tick: u64,
        req: AcquireRequest,
        arbitration_order: u32,
    ) -> Result<()> {
        if !req.eligible {
            self.record_reject(
                t,
                tick,
                &req,
                arbitration_order,
                0,
                RejectionReason::AgentIneligible,
            );
            return Ok(());
        }
        if !self.known_agents.contains_key(&req.agent_id) {
            self.record_reject(
                t,
                tick,
                &req,
                arbitration_order,
                0,
                RejectionReason::UnknownAgent,
            );
            return Ok(());
        }
        if req.quantity == 0 {
            self.record_reject(
                t,
                tick,
                &req,
                arbitration_order,
                0,
                RejectionReason::InvalidQuantity,
            );
            return Ok(());
        }
        let Some(resource) = self.resources.get(&req.resource_id).cloned() else {
            self.record_reject(
                t,
                tick,
                &req,
                arbitration_order,
                0,
                RejectionReason::UnknownResource,
            );
            return Ok(());
        };
        let distance = req.agent_position.distance_to(resource.position);
        if distance > resource.interaction_radius_m {
            self.record_reject(
                t,
                tick,
                &req,
                arbitration_order,
                resource.available_quantity,
                RejectionReason::OutOfRange,
            );
            return Ok(());
        }
        let available_before = resource.available_quantity;
        if available_before < req.quantity {
            self.record_reject(
                t,
                tick,
                &req,
                arbitration_order,
                available_before,
                RejectionReason::InsufficientQuantity,
            );
            return Ok(());
        }

        let alloc_key = (req.agent_id.clone(), req.resource_id.clone());
        let agent_before = self.allocations.get(&alloc_key).copied().unwrap_or(0);
        let available_after = available_before - req.quantity;
        let agent_after = agent_before + req.quantity;

        {
            let r = self.resources.get_mut(&req.resource_id).unwrap();
            r.available_quantity = available_after;
        }
        self.allocations.insert(alloc_key, agent_after);

        let event = ResourceEvent {
            schema_version: RESOURCE_EVENT_SCHEMA_VERSION.to_string(),
            sim_unix_seconds: t,
            tick,
            resource_id: req.resource_id.clone(),
            agent_id: req.agent_id.clone(),
            requested_quantity: req.quantity,
            allocated_quantity: req.quantity,
            outcome: AllocationOutcome::Allocated,
            rejection_reason: None,
            arbitration_order,
            available_before,
            available_after,
            agent_allocation_before: agent_before,
            agent_allocation_after: agent_after,
        };
        self.last_outcomes.insert(
            req.agent_id.clone(),
            ResourceOutcomeSummary {
                resource_id: req.resource_id.clone(),
                outcome: AllocationOutcome::Allocated,
                allocated_quantity: req.quantity,
                sim_unix_seconds: t,
                rejection_reason: None,
            },
        );
        self.events.push(event);
        Ok(())
    }

    fn record_reject(
        &mut self,
        t: i64,
        tick: u64,
        req: &AcquireRequest,
        arbitration_order: u32,
        available: u64,
        reason: RejectionReason,
    ) {
        let alloc_key = (req.agent_id.clone(), req.resource_id.clone());
        let agent_qty = self.allocations.get(&alloc_key).copied().unwrap_or(0);
        let available_before = self
            .resources
            .get(&req.resource_id)
            .map(|r| r.available_quantity)
            .unwrap_or(available);
        self.last_outcomes.insert(
            req.agent_id.clone(),
            ResourceOutcomeSummary {
                resource_id: req.resource_id.clone(),
                outcome: AllocationOutcome::Rejected,
                allocated_quantity: 0,
                sim_unix_seconds: t,
                rejection_reason: Some(reason.clone()),
            },
        );
        self.events.push(ResourceEvent {
            schema_version: RESOURCE_EVENT_SCHEMA_VERSION.to_string(),
            sim_unix_seconds: t,
            tick,
            resource_id: req.resource_id.clone(),
            agent_id: req.agent_id.clone(),
            requested_quantity: req.quantity,
            allocated_quantity: 0,
            outcome: AllocationOutcome::Rejected,
            rejection_reason: Some(reason),
            arbitration_order,
            available_before,
            available_after: available_before,
            agent_allocation_before: agent_qty,
            agent_allocation_after: agent_qty,
        });
    }

    pub fn assert_conservation(&self) -> Result<()> {
        for r in self.resources.values() {
            let allocated: u64 = self
                .allocations
                .iter()
                .filter(|((_, rid), _)| rid == &r.resource_id)
                .map(|(_, q)| *q)
                .sum();
            let sum = r.available_quantity.checked_add(allocated).ok_or_else(|| {
                NullwakeError::Validation(format!(
                    "resource '{}' allocation sum overflow",
                    r.resource_id
                ))
            })?;
            if sum != r.initial_quantity {
                return Err(NullwakeError::Validation(format!(
                    "resource '{}' conservation violated: initial={} available={} allocated={} (sum={sum})",
                    r.resource_id, r.initial_quantity, r.available_quantity, allocated
                )));
            }
            if r.available_quantity > r.initial_quantity {
                return Err(NullwakeError::Validation(format!(
                    "resource '{}' available exceeds initial",
                    r.resource_id
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ResourceConfig;

    fn cache(id: &str, qty: u64, radius: f64) -> ResourceConfig {
        ResourceConfig {
            resource_id: id.into(),
            resource_type: "supply_cache".into(),
            x_m: 50.0,
            y_m: 50.0,
            initial_quantity: qty,
            quantity_unit: "unit".into(),
            interaction_radius_m: radius,
            observation_radius_m: radius,
        }
    }

    #[test]
    fn contention_one_winner_by_agent_id() {
        let mut world =
            ResourceWorld::new(&[cache("cache-1", 1, 100.0)], ["b".into(), "a".into()]).unwrap();
        // Insert b before a — arbitration must still prefer a.
        world
            .enqueue_acquire(AcquireRequest {
                agent_id: "b".into(),
                resource_id: "cache-1".into(),
                quantity: 1,
                agent_position: Position2::new(50.0, 50.0),
                eligible: true,
            })
            .unwrap();
        world
            .enqueue_acquire(AcquireRequest {
                agent_id: "a".into(),
                resource_id: "cache-1".into(),
                quantity: 1,
                agent_position: Position2::new(50.0, 50.0),
                eligible: true,
            })
            .unwrap();
        world.resolve_batch(0, 0).unwrap();
        assert_eq!(world.allocation("a", "cache-1"), 1);
        assert_eq!(world.allocation("b", "cache-1"), 0);
        assert_eq!(world.available("cache-1"), Some(0));
        assert_eq!(
            world.events[0].agent_id, "a",
            "ascending agent_id wins regardless of insertion order"
        );
        assert_eq!(world.events[1].outcome, AllocationOutcome::Rejected);
    }

    #[test]
    fn out_of_range_no_mutation() {
        let mut world = ResourceWorld::new(&[cache("cache-1", 5, 1.0)], ["a".into()]).unwrap();
        world
            .enqueue_acquire(AcquireRequest {
                agent_id: "a".into(),
                resource_id: "cache-1".into(),
                quantity: 1,
                agent_position: Position2::new(0.0, 0.0),
                eligible: true,
            })
            .unwrap();
        world.resolve_batch(0, 0).unwrap();
        assert_eq!(world.available("cache-1"), Some(5));
        assert_eq!(
            world.events[0].rejection_reason,
            Some(RejectionReason::OutOfRange)
        );
    }

    #[test]
    fn conservation_holds_after_success() {
        let mut world =
            ResourceWorld::new(&[cache("cache-1", 2, 100.0)], ["a".into(), "b".into()]).unwrap();
        for id in ["a", "b"] {
            world
                .enqueue_acquire(AcquireRequest {
                    agent_id: id.into(),
                    resource_id: "cache-1".into(),
                    quantity: 1,
                    agent_position: Position2::new(50.0, 50.0),
                    eligible: true,
                })
                .unwrap();
        }
        world.resolve_batch(0, 0).unwrap();
        world.assert_conservation().unwrap();
        assert_eq!(world.available("cache-1"), Some(0));
    }
}
