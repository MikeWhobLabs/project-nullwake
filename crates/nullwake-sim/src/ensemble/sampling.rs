//! Versioned domain-separated deterministic sampling (M6C).
//!
//! RNG algorithm: ChaCha8 seeded from SHA-256 domain separation of
//! (master_seed, ensemble_id, sample_index, stream_id, draw_index, RNG_ALGORITHM_VERSION).
//!
//! Unit-interval mapping (`chacha8-domain-v2`):
//! Construct an f64 in `(1, 2)` from 52 entropy bits with the low mantissa bit forced
//! on, then subtract 1 → result in `(0, 1)`. This avoids the v1 defect where
//! `(k + 0.5) / 2^53` rounds to exactly `1.0` for `k = 2^53 − 1`.
//!
//! Not a cryptographic RNG claim — reproducibility only.

use rand::RngCore;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{NullwakeError, Result};
use crate::uncertainty::distribution::{
    DiscreteWeighted, DistributionSpec, NormalDist, TriangularDist, UniformDist,
};
use crate::uncertainty::model::UncertaintyRepresentation;
use crate::uncertainty::UncertaintyModel;

/// Current sampling contract. Bumped from `chacha8-domain-v1` after the open-interval
/// float fix; assignment digests under v1 are not comparable to v2.
pub const RNG_ALGORITHM_VERSION: &str = "chacha8-domain-v2";

/// Previous defective mapping version (audit / migration notes only).
pub const RNG_ALGORITHM_VERSION_V1: &str = "chacha8-domain-v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SamplingError {
    InsufficientJointDistribution { reason: String },
    UnsupportedDistribution { reason: String },
    UnknownModel { reason: String },
    ConstraintConflict { reason: String },
}

impl From<SamplingError> for NullwakeError {
    fn from(e: SamplingError) -> Self {
        NullwakeError::Validation(format!("{e:?}"))
    }
}

/// Derive a portable u64 seed for a named stream.
pub fn sample_seed(
    master_seed: u64,
    ensemble_id: &str,
    sample_index: u64,
    stream_id: &str,
    draw_index: u64,
) -> u64 {
    let mut h = Sha256::new();
    h.update(RNG_ALGORITHM_VERSION.as_bytes());
    h.update(b"|");
    h.update(master_seed.to_le_bytes());
    h.update(b"|");
    h.update(ensemble_id.as_bytes());
    h.update(b"|");
    h.update(sample_index.to_le_bytes());
    h.update(b"|");
    h.update(stream_id.as_bytes());
    h.update(b"|");
    h.update(draw_index.to_le_bytes());
    let dig = h.finalize();
    u64::from_le_bytes(dig[0..8].try_into().unwrap())
}

/// Defective v1 mapping — retained for the audit test that proves `k_max` → `1.0`.
pub fn bits_to_open_unit_v1(bits: u64) -> f64 {
    let mantissa = (bits >> 11) as f64;
    (mantissa + 0.5) * (1.0 / ((1u64 << 53) as f64))
}

/// Open unit interval `(0, 1)` from 64 random bits (v2).
///
/// Uses 52 entropy bits in the IEEE mantissa of a number in `(1, 2)`, forcing the
/// least-significant mantissa bit on so the value is never exactly `1.0` before
/// subtracting 1. No clamping, no retry loop.
pub fn bits_to_open_unit(bits: u64) -> f64 {
    // 52 bits of entropy; OR 1 forces a nonzero mantissa → never exactly 1.0 before −1.
    let mantissa = (bits >> 12) | 1;
    let one_to_two = f64::from_bits(0x3FF0_0000_0000_0000 | mantissa);
    let p = one_to_two - 1.0;
    debug_assert!(p > 0.0 && p < 1.0 && p.is_finite());
    p
}

/// Map an explicit 53-bit integer `k ∈ [0, 2^53)` through the v2 path by placing
/// `k`'s high bits into the u64 argument (test helper).
pub fn open_unit_from_k53(k: u64) -> f64 {
    assert!(k < (1u64 << 53), "k must be a 53-bit value");
    // Reconstruct a bit pattern whose >>12 yields the top 52 bits of k, then |1.
    // For exhaustive endpoint tests we call bits_to_open_unit on crafted patterns.
    bits_to_open_unit(k << 12)
}

pub fn draw_unit_interval(
    master_seed: u64,
    ensemble_id: &str,
    sample_index: u64,
    stream_id: &str,
    draw_index: u64,
) -> f64 {
    let seed = sample_seed(
        master_seed,
        ensemble_id,
        sample_index,
        stream_id,
        draw_index,
    );
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    bits_to_open_unit(rng.next_u64())
}

pub struct DomainSampler<'a> {
    pub master_seed: u64,
    pub ensemble_id: &'a str,
    pub sample_index: u64,
}

impl<'a> DomainSampler<'a> {
    pub fn unit(&self, stream_id: &str, draw_index: u64) -> f64 {
        draw_unit_interval(
            self.master_seed,
            self.ensemble_id,
            self.sample_index,
            stream_id,
            draw_index,
        )
    }

    pub fn sample_spec(&self, stream_id: &str, dist: &DistributionSpec) -> Result<f64> {
        let p = self.unit(stream_id, 0);
        match dist {
            DistributionSpec::Uniform(d) => d.quantile(p),
            DistributionSpec::Triangular(d) => d.quantile(p),
            DistributionSpec::Normal(d) => d.quantile(p),
            DistributionSpec::DiscreteWeighted(d) => d.quantile(p),
        }
    }
}

/// Sample from an uncertainty model representation when probability-weighted mode applies.
pub fn sample_distribution(
    sampler: &DomainSampler<'_>,
    stream_id: &str,
    model: &UncertaintyModel,
) -> Result<f64> {
    match &model.representation {
        UncertaintyRepresentation::ProbabilityDistribution { distribution }
        | UncertaintyRepresentation::WeightedAlternatives { distribution } => {
            sampler.sample_spec(stream_id, distribution)
        }
        UncertaintyRepresentation::Unknown { reason, .. } => Err(SamplingError::UnknownModel {
            reason: format!("cannot sample Unknown model: {reason}"),
        }
        .into()),
        UncertaintyRepresentation::BoundedInterval { .. } => {
            Err(SamplingError::UnsupportedDistribution {
                reason:
                    "bounded interval is not a probability distribution; use deterministic sweep"
                        .into(),
            }
            .into())
        }
        UncertaintyRepresentation::UnweightedAlternatives { .. } => {
            Err(SamplingError::UnsupportedDistribution {
                reason: "unweighted alternatives must not be sampled probabilistically".into(),
            }
            .into())
        }
        UncertaintyRepresentation::ModelAlternatives { .. } => {
            Err(SamplingError::UnsupportedDistribution {
                reason: "model alternatives are not a sampling distribution".into(),
            }
            .into())
        }
    }
}

pub fn sample_uniform(u: &UniformDist, p: f64) -> Result<f64> {
    u.quantile(p)
}
pub fn sample_triangular(t: &TriangularDist, p: f64) -> Result<f64> {
    t.quantile(p)
}
pub fn sample_normal(n: &NormalDist, p: f64) -> Result<f64> {
    n.quantile(p)
}
pub fn sample_discrete(d: &DiscreteWeighted, p: f64) -> Result<f64> {
    d.quantile(p)
}
