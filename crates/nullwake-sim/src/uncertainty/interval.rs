//! Bounded intervals — possibility ranges without implied probability.
//!
//! Ordinary f64 arithmetic is used; results are not claimed as formally verified
//! outward-rounded interval arithmetic.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

use super::quantity::{require_finite, QuantityUnit};

pub const INTERVAL_SCHEMA_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundEndpoint {
    Closed,
    Open,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoundedInterval {
    pub schema_version: String,
    pub lower: f64,
    pub upper: f64,
    pub lower_endpoint: BoundEndpoint,
    pub upper_endpoint: BoundEndpoint,
    pub units: QuantityUnit,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance_notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justification: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntervalOpResult {
    Interval(BoundedInterval),
    Empty { reason: String },
}

impl BoundedInterval {
    pub fn closed(lower: f64, upper: f64, units: QuantityUnit) -> Result<Self> {
        Self::new(
            lower,
            upper,
            BoundEndpoint::Closed,
            BoundEndpoint::Closed,
            units,
            None,
            None,
        )
    }

    pub fn new(
        lower: f64,
        upper: f64,
        lower_endpoint: BoundEndpoint,
        upper_endpoint: BoundEndpoint,
        units: QuantityUnit,
        provenance_notes: Option<String>,
        justification: Option<String>,
    ) -> Result<Self> {
        require_finite("lower", lower)?;
        require_finite("upper", upper)?;
        if upper < lower {
            return Err(NullwakeError::Validation(format!(
                "reversed interval bounds: lower={lower} upper={upper}"
            )));
        }
        if (upper - lower).abs() == 0.0
            && (lower_endpoint == BoundEndpoint::Open || upper_endpoint == BoundEndpoint::Open)
        {
            return Err(NullwakeError::Validation(
                "degenerate open interval is empty; use closed equal endpoints for a singleton"
                    .into(),
            ));
        }
        let mut i = Self {
            schema_version: INTERVAL_SCHEMA_VERSION.into(),
            lower,
            upper,
            lower_endpoint,
            upper_endpoint,
            units,
            provenance_notes,
            justification,
            digest: None,
        };
        i.digest = Some(i.compute_digest()?);
        Ok(i)
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != INTERVAL_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported interval schema '{}'",
                self.schema_version
            )));
        }
        require_finite("lower", self.lower)?;
        require_finite("upper", self.upper)?;
        if self.upper < self.lower {
            return Err(NullwakeError::Validation("reversed bounds".into()));
        }
        Ok(())
    }

    pub fn compute_digest(&self) -> Result<String> {
        let mut s = self.clone();
        s.digest = None;
        hash_json(&s)
    }

    pub fn width(&self) -> f64 {
        self.upper - self.lower
    }

    pub fn is_singleton(&self) -> bool {
        self.width() == 0.0
            && self.lower_endpoint == BoundEndpoint::Closed
            && self.upper_endpoint == BoundEndpoint::Closed
    }

    pub fn contains(&self, x: f64) -> bool {
        if !x.is_finite() {
            return false;
        }
        let above_lower = match self.lower_endpoint {
            BoundEndpoint::Closed => x >= self.lower,
            BoundEndpoint::Open => x > self.lower,
        };
        let below_upper = match self.upper_endpoint {
            BoundEndpoint::Closed => x <= self.upper,
            BoundEndpoint::Open => x < self.upper,
        };
        above_lower && below_upper
    }

    pub fn overlaps(&self, other: &Self) -> Result<bool> {
        self.units.require_compatible(&other.units)?;
        Ok(!matches!(
            self.intersection(other)?,
            IntervalOpResult::Empty { .. }
        ))
    }

    pub fn is_subset_of(&self, other: &Self) -> Result<bool> {
        self.units.require_compatible(&other.units)?;
        // Conservative: check endpoints membership under other's semantics
        let lo_in = match self.lower_endpoint {
            BoundEndpoint::Closed => other.contains(self.lower),
            BoundEndpoint::Open => {
                // open lower: any point approaching lower from above must be in other
                // approximate with a tiny step only if width > 0
                if self.width() == 0.0 {
                    false
                } else {
                    other.contains(self.lower + f64::EPSILON * (1.0 + self.lower.abs()))
                        || (other.lower < self.lower
                            || (other.lower == self.lower
                                && other.lower_endpoint == BoundEndpoint::Open))
                            && (other.upper > self.lower)
                }
            }
        };
        let hi_in = match self.upper_endpoint {
            BoundEndpoint::Closed => other.contains(self.upper),
            BoundEndpoint::Open => {
                if self.width() == 0.0 {
                    false
                } else {
                    other.contains(self.upper - f64::EPSILON * (1.0 + self.upper.abs()))
                }
            }
        };
        // Simpler exact rule for closed intervals (primary path in tests)
        if self.lower_endpoint == BoundEndpoint::Closed
            && self.upper_endpoint == BoundEndpoint::Closed
            && other.lower_endpoint == BoundEndpoint::Closed
            && other.upper_endpoint == BoundEndpoint::Closed
        {
            return Ok(self.lower >= other.lower && self.upper <= other.upper);
        }
        Ok(lo_in && hi_in && self.lower >= other.lower && self.upper <= other.upper)
    }

    pub fn is_disjoint(&self, other: &Self) -> Result<bool> {
        Ok(!self.overlaps(other)?)
    }

    pub fn intersection(&self, other: &Self) -> Result<IntervalOpResult> {
        self.units.require_compatible(&other.units)?;
        let other_in_self_units = if self.units.kind == other.units.kind {
            other.clone()
        } else {
            other.convert_units(&self.units)?
        };

        let (lo, lo_ep) = max_lower(self, &other_in_self_units);
        let (hi, hi_ep) = min_upper(self, &other_in_self_units);
        if hi < lo {
            return Ok(IntervalOpResult::Empty {
                reason: "empty intersection".into(),
            });
        }
        if (hi - lo).abs() == 0.0 && (lo_ep == BoundEndpoint::Open || hi_ep == BoundEndpoint::Open)
        {
            return Ok(IntervalOpResult::Empty {
                reason: "empty intersection at open degenerate point".into(),
            });
        }
        let notes = Some(format!(
            "intersection of intervals (ordinary f64; not outward-rounded enclosure)"
        ));
        Ok(IntervalOpResult::Interval(Self::new(
            lo,
            hi,
            lo_ep,
            hi_ep,
            self.units.clone(),
            notes,
            None,
        )?))
    }

    pub fn translate(&self, delta: f64) -> Result<Self> {
        require_finite("delta", delta)?;
        Self::new(
            self.lower + delta,
            self.upper + delta,
            self.lower_endpoint,
            self.upper_endpoint,
            self.units.clone(),
            Some(format!("translated by {delta}")),
            self.justification.clone(),
        )
    }

    /// Scale about zero. Negative scale reverses bounds and swaps endpoint openness.
    pub fn scale(&self, factor: f64) -> Result<Self> {
        require_finite("factor", factor)?;
        if factor == 0.0 {
            return Self::new(
                0.0,
                0.0,
                BoundEndpoint::Closed,
                BoundEndpoint::Closed,
                self.units.clone(),
                Some("scaled by 0 → singleton 0".into()),
                self.justification.clone(),
            );
        }
        let a = self.lower * factor;
        let b = self.upper * factor;
        let (lo, hi, lo_ep, hi_ep) = if factor > 0.0 {
            (a, b, self.lower_endpoint, self.upper_endpoint)
        } else {
            (b, a, self.upper_endpoint, self.lower_endpoint)
        };
        Self::new(
            lo,
            hi,
            lo_ep,
            hi_ep,
            self.units.clone(),
            Some(format!("scaled by {factor}")),
            self.justification.clone(),
        )
    }

    pub fn convert_units(&self, target: &QuantityUnit) -> Result<Self> {
        let lo = self.units.convert_value_to(self.lower, target)?;
        let hi = self.units.convert_value_to(self.upper, target)?;
        let (lower, upper, lo_ep, hi_ep) = if lo <= hi {
            (lo, hi, self.lower_endpoint, self.upper_endpoint)
        } else {
            // Absolute temp conversion is monotonic increasing; should not reverse.
            (hi, lo, self.upper_endpoint, self.lower_endpoint)
        };
        Self::new(
            lower,
            upper,
            lo_ep,
            hi_ep,
            target.clone(),
            Some(format!(
                "converted from {:?} to {:?}",
                self.units.kind, target.kind
            )),
            self.justification.clone(),
        )
    }
}

fn max_lower(a: &BoundedInterval, b: &BoundedInterval) -> (f64, BoundEndpoint) {
    if a.lower > b.lower {
        (a.lower, a.lower_endpoint)
    } else if b.lower > a.lower {
        (b.lower, b.lower_endpoint)
    } else {
        // equal: open wins (stricter)
        let ep =
            if a.lower_endpoint == BoundEndpoint::Open || b.lower_endpoint == BoundEndpoint::Open {
                BoundEndpoint::Open
            } else {
                BoundEndpoint::Closed
            };
        (a.lower, ep)
    }
}

fn min_upper(a: &BoundedInterval, b: &BoundedInterval) -> (f64, BoundEndpoint) {
    if a.upper < b.upper {
        (a.upper, a.upper_endpoint)
    } else if b.upper < a.upper {
        (b.upper, b.upper_endpoint)
    } else {
        let ep =
            if a.upper_endpoint == BoundEndpoint::Open || b.upper_endpoint == BoundEndpoint::Open {
                BoundEndpoint::Open
            } else {
                BoundEndpoint::Closed
            };
        (a.upper, ep)
    }
}
