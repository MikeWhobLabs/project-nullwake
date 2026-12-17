//! Simulation clock independent of wall-clock time.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::units::Seconds;

/// Absolute simulation instant as Unix epoch seconds (UTC).
///
/// This is a simulation-time coordinate, never derived from `SystemTime` during
/// advancement. Wall-clock timestamps appear only in non-semantic run metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SimInstant {
    pub unix_seconds: i64,
}

impl SimInstant {
    pub fn new(unix_seconds: i64) -> Self {
        Self { unix_seconds }
    }

    pub fn checked_add(self, duration: SimDuration) -> Option<Self> {
        self.unix_seconds
            .checked_add(duration.seconds.value())
            .map(Self::new)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SimDuration {
    pub seconds: Seconds,
}

impl SimDuration {
    pub fn from_seconds(seconds: i64) -> Result<Self> {
        if seconds < 0 {
            return Err(NullwakeError::Validation(
                "duration must be non-negative".into(),
            ));
        }
        Ok(Self {
            seconds: Seconds(seconds),
        })
    }

    pub fn as_seconds(self) -> i64 {
        self.seconds.value()
    }
}

/// Fixed-step simulation clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimClock {
    pub start: SimInstant,
    pub now: SimInstant,
    pub step: SimDuration,
    pub end: SimInstant,
    pub tick: u64,
}

impl SimClock {
    pub fn new(start: SimInstant, step: SimDuration, duration: SimDuration) -> Result<Self> {
        if step.as_seconds() <= 0 {
            return Err(NullwakeError::Validation(
                "time_step_seconds must be positive".into(),
            ));
        }
        let end = start
            .checked_add(duration)
            .ok_or_else(|| NullwakeError::Validation("simulation end time overflow".into()))?;
        Ok(Self {
            start,
            now: start,
            step,
            end,
            tick: 0,
        })
    }

    /// Returns true if another full step can be taken (`now + step <= end`).
    pub fn can_step(&self) -> bool {
        match self.now.checked_add(self.step) {
            Some(next) => next <= self.end,
            None => false,
        }
    }

    /// Advance one full step. Returns false if a full step would pass `end`.
    pub fn step_forward(&mut self) -> Result<bool> {
        if !self.can_step() {
            return Ok(false);
        }
        self.now = self.now.checked_add(self.step).ok_or_else(|| {
            NullwakeError::Validation("simulation time overflow during step".into())
        })?;
        self.tick = self
            .tick
            .checked_add(1)
            .ok_or_else(|| NullwakeError::Validation("simulation tick counter overflow".into()))?;
        Ok(true)
    }

    /// Remaining time until end after the last full step, if any.
    pub fn remainder_seconds(&self) -> i64 {
        self.end.unix_seconds - self.now.unix_seconds
    }

    pub fn elapsed_seconds(&self) -> i64 {
        self.now.unix_seconds - self.start.unix_seconds
    }

    pub fn target_duration_seconds(&self) -> i64 {
        self.end.unix_seconds - self.start.unix_seconds
    }

    pub fn expected_full_steps(&self) -> u64 {
        let duration = self.target_duration_seconds();
        let step = self.step.as_seconds();
        if step <= 0 {
            return 0;
        }
        (duration / step) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uneven_duration_leaves_remainder() {
        let start = SimInstant::new(0);
        let step = SimDuration::from_seconds(10).unwrap();
        let duration = SimDuration::from_seconds(25).unwrap();
        let mut clock = SimClock::new(start, step, duration).unwrap();
        assert_eq!(clock.expected_full_steps(), 2);
        assert!(clock.step_forward().unwrap());
        assert!(clock.step_forward().unwrap());
        assert!(!clock.step_forward().unwrap());
        assert_eq!(clock.tick, 2);
        assert_eq!(clock.remainder_seconds(), 5);
        assert_eq!(clock.elapsed_seconds(), 20);
    }
}
