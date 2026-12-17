//! Temporal uncertainty for evidence — preserves approximation and relations.
//!
//! Do not assume the simulation clock corresponds to a historical wall clock.
//! Do not silently substitute recording time for event time.
//! Relational times stay unresolved rather than inventing concrete timestamps.
//! Exact calendar dates are day-precision identity only — never midnight instants.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};

/// Reference frame / timezone metadata for timestamps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeReferenceFrame {
    /// Unix seconds (UTC).
    UnixUtcSeconds,
    /// Named timezone (IANA or documentary label); value not converted.
    NamedZone { zone: String },
    /// Simulation-local integer seconds (not a historical wall clock).
    SimulationLocalSeconds,
    /// Documentary / relative frame without absolute conversion.
    ///
    /// Must not be treated as Unix UTC. Instant arithmetic against
    /// `UnixUtcSeconds` is non-comparable (`None`), never silently converted.
    DocumentaryUnspecified,
}

// PartialEq/Eq via derive — NamedZone compares zone string only.

/// A stated instant with explicit units and frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeInstant {
    /// Integer seconds in the declared reference frame.
    pub epoch_seconds: i64,
    pub reference_frame: TimeReferenceFrame,
}

impl TimeInstant {
    pub fn unix_utc(epoch_seconds: i64) -> Self {
        Self {
            epoch_seconds,
            reference_frame: TimeReferenceFrame::UnixUtcSeconds,
        }
    }

    /// Convert to Unix UTC seconds only when the frame is already Unix UTC.
    /// Never invents a timezone conversion from documentary or named frames.
    pub fn as_unix_utc_seconds(&self) -> Option<i64> {
        match self.reference_frame {
            TimeReferenceFrame::UnixUtcSeconds => Some(self.epoch_seconds),
            TimeReferenceFrame::NamedZone { .. }
            | TimeReferenceFrame::SimulationLocalSeconds
            | TimeReferenceFrame::DocumentaryUnspecified => None,
        }
    }
}

/// Gregorian calendar date with day precision only — no time of day, no timezone.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CalendarDate {
    pub year: i32,
    /// 1–12
    pub month: u8,
    /// 1–days_in_month(year, month)
    pub day: u8,
}

impl CalendarDate {
    pub fn new(year: i32, month: u8, day: u8) -> Result<Self> {
        let d = Self { year, month, day };
        d.validate()?;
        Ok(d)
    }

    pub fn validate(&self) -> Result<()> {
        if !(1..=12).contains(&self.month) {
            return Err(NullwakeError::Validation(format!(
                "invalid calendar month {} (expected 1–12)",
                self.month
            )));
        }
        let max = days_in_month(self.year, self.month);
        if self.day < 1 || self.day > max {
            return Err(NullwakeError::Validation(format!(
                "invalid calendar day {}-{:02}-{:02} (month has {max} days)",
                self.year, self.month, self.day
            )));
        }
        Ok(())
    }

    /// ISO-8601 calendar date (`YYYY-MM-DD`). Not a timestamp.
    pub fn to_iso8601(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Calendar dates have no instant identity. Always `None`.
    ///
    /// Do not invent midnight, UTC, or local-zone conversions.
    pub fn as_time_instant(&self) -> Option<TimeInstant> {
        let _ = self;
        None
    }
}

fn is_gregorian_leap(year: i32) -> bool {
    let y = year;
    (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_gregorian_leap(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Structured temporal uncertainty — never silently collapses to a precise clock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum TemporalQualifier {
    Exact {
        instant: TimeInstant,
    },
    /// Exact written/recorded calendar day — day precision only.
    ///
    /// Does not imply time of day, timezone, or a Unix instant. Must not
    /// participate in instant-precision arithmetic or bound comparisons.
    ExactCalendarDate {
        date: CalendarDate,
    },
    BoundedInterval {
        start: TimeInstant,
        end_inclusive: TimeInstant,
    },
    BeforeEvent {
        event_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
    AfterEvent {
        event_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
    Approximate {
        description: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        anchor: Option<TimeInstant>,
    },
    Unspecified {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
    Unknown {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
}

impl TemporalQualifier {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::BoundedInterval {
                start,
                end_inclusive,
            } => {
                if start.reference_frame != end_inclusive.reference_frame {
                    return Err(NullwakeError::Validation(
                        "temporal interval endpoints must share the same reference frame".into(),
                    ));
                }
                if end_inclusive.epoch_seconds < start.epoch_seconds {
                    return Err(NullwakeError::Validation(format!(
                        "temporal interval end {} precedes start {}",
                        end_inclusive.epoch_seconds, start.epoch_seconds
                    )));
                }
                Ok(())
            }
            Self::ExactCalendarDate { date } => date.validate(),
            Self::Exact { .. }
            | Self::BeforeEvent { .. }
            | Self::AfterEvent { .. }
            | Self::Approximate { .. }
            | Self::Unspecified { .. }
            | Self::Unknown { .. } => Ok(()),
        }
    }

    /// Instant-precision exact timestamp, if any. Calendar dates return `None`.
    pub fn as_exact_instant(&self) -> Option<&TimeInstant> {
        match self {
            Self::Exact { instant } => Some(instant),
            Self::ExactCalendarDate { .. }
            | Self::BoundedInterval { .. }
            | Self::BeforeEvent { .. }
            | Self::AfterEvent { .. }
            | Self::Approximate { .. }
            | Self::Unspecified { .. }
            | Self::Unknown { .. } => None,
        }
    }

    /// True only for instant / interval forms that carry epoch seconds.
    pub fn is_instant_precision(&self) -> bool {
        matches!(self, Self::Exact { .. } | Self::BoundedInterval { .. })
    }

    /// Conservative overlap check for two bounded/exact *instants* under compatible frames.
    /// Returns None if not comparable — including any calendar-date operand.
    pub fn comparable_overlap(&self, other: &Self) -> Option<bool> {
        let a = self.as_bounds()?;
        let b = other.as_bounds()?;
        if a.0.reference_frame != b.0.reference_frame {
            return None;
        }
        // Documentary / named / sim frames never silently compare as UTC.
        // Frame equality is required above; UnixUtc vs Documentary → None.
        let a_lo = a.0.epoch_seconds;
        let a_hi = a.1.epoch_seconds;
        let b_lo = b.0.epoch_seconds;
        let b_hi = b.1.epoch_seconds;
        Some(!(a_hi < b_lo || b_hi < a_lo))
    }

    /// Mutually exclusive bounded times (no overlap) under compatible frames.
    pub fn mutually_exclusive_bounds(&self, other: &Self) -> Option<bool> {
        self.comparable_overlap(other).map(|overlap| !overlap)
    }

    fn as_bounds(&self) -> Option<(TimeInstant, TimeInstant)> {
        match self {
            Self::Exact { instant } => Some((instant.clone(), instant.clone())),
            Self::BoundedInterval {
                start,
                end_inclusive,
            } => Some((start.clone(), end_inclusive.clone())),
            // Calendar dates are not instant bounds — no midnight invention.
            Self::ExactCalendarDate { .. }
            | Self::BeforeEvent { .. }
            | Self::AfterEvent { .. }
            | Self::Approximate { .. }
            | Self::Unspecified { .. }
            | Self::Unknown { .. } => None,
        }
    }
}
