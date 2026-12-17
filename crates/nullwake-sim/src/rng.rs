//! Explicit seeded RNG streams. No global random state.

use rand::RngCore;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

/// Seeded deterministic generator used by the simulation core.
///
/// M1 environment model has no stochastic processes. Different seeds must not
/// change environmental outputs. The RNG is present so later milestones can
/// attach per-subsystem streams without changing the engine contract.
#[derive(Debug, Clone)]
pub struct SimRng {
    seed: u64,
    inner: ChaCha8Rng,
}

impl SimRng {
    pub fn from_seed(seed: u64) -> Self {
        Self {
            seed,
            inner: ChaCha8Rng::seed_from_u64(seed),
        }
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Draw a u64. Reserved for future stochastic models.
    pub fn next_u64(&mut self) -> u64 {
        self.inner.next_u64()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeedInfo {
    pub seed: u64,
    /// True when the active models consume the RNG for state evolution.
    pub stochastic_models_active: bool,
}
