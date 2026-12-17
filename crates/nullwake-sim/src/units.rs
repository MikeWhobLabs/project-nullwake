//! Physical quantities with explicit SI units.
//!
//! Configuration may accept Celsius for temperature; the engine stores kelvin.

use serde::{Deserialize, Serialize};

/// Absolute temperature in kelvin.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct Kelvin(pub f64);

impl Kelvin {
    pub const ABSOLUTE_ZERO_C: f64 = -273.15;

    pub fn from_celsius(celsius: f64) -> Self {
        // Quantize to microkelvin so JSON serde round-trips stay bit-stable.
        let k = celsius - Self::ABSOLUTE_ZERO_C;
        Self((k * 1_000_000.0).round() / 1_000_000.0)
    }

    pub fn to_celsius(self) -> f64 {
        let c = self.0 + Self::ABSOLUTE_ZERO_C;
        (c * 1_000_000.0).round() / 1_000_000.0
    }

    pub fn value(self) -> f64 {
        self.0
    }
}

/// Wind speed in metres per second.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct MetresPerSecond(pub f64);

impl MetresPerSecond {
    pub fn value(self) -> f64 {
        self.0
    }
}

/// Wind direction in degrees clockwise from true north (0 = north, 90 = east).
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct DegreesFromNorth(pub f64);

impl DegreesFromNorth {
    pub fn value(self) -> f64 {
        self.0
    }

    pub fn normalized(self) -> Self {
        let mut d = self.0 % 360.0;
        if d < 0.0 {
            d += 360.0;
        }
        Self(d)
    }
}

/// Length in metres.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct Metres(pub f64);

impl Metres {
    pub fn value(self) -> f64 {
        self.0
    }
}

/// Duration in seconds (simulation time, not wall clock).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Seconds(pub i64);

impl Seconds {
    pub fn value(self) -> i64 {
        self.0
    }

    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.0.checked_add(other.0).map(Self)
    }
}
