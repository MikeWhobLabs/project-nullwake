//! Local continuous coordinates over the terrain domain.
//!
//! Frame (see `coords::CoordinateReference`): +x = east, +y = north, +z = up
//! (right-handed). Legacy flat grids place the origin at the south-west corner.
//!
//! **Distance kinds**
//! - `Position2::distance_to` — horizontal planar distance in (x,y); authoritative
//!   for `legacy_planar` movement.
//! - 3D Euclidean distance — available via helpers; not used for movement timing.
//! - Terrain surface distance — `surface_path` module; authoritative for
//!   `terrain_surface` movement (M5C).

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::terrain::TerrainState;

const QUANTUM: f64 = 1_000_000.0; // micrometre quantization

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Position2 {
    pub x_m: f64,
    pub y_m: f64,
}

impl Position2 {
    pub fn new(x_m: f64, y_m: f64) -> Self {
        Self {
            x_m: quantize(x_m),
            y_m: quantize(y_m),
        }
    }

    pub fn distance_to(self, other: Self) -> f64 {
        let dx = other.x_m - self.x_m;
        let dy = other.y_m - self.y_m;
        quantize((dx * dx + dy * dy).sqrt())
    }

    /// Heading in degrees clockwise from north toward `target`.
    pub fn heading_toward(self, target: Self) -> f64 {
        let dx = target.x_m - self.x_m;
        let dy = target.y_m - self.y_m;
        if dx == 0.0 && dy == 0.0 {
            return 0.0;
        }
        // atan2(east, north) → degrees from north, clockwise positive.
        let deg = dx.atan2(dy).to_degrees();
        normalize_deg(deg)
    }

    /// Move toward `target` by at most `max_distance_m`.
    ///
    /// Returns `(next_position, reported_travel)`. When the destination is
    /// reached, `reported_travel` equals the pre-move distance. Otherwise it
    /// equals the quantized `max_distance_m` budget. Actual Euclidean change
    /// after quantization may differ by at most one micrometre quantum.
    pub fn move_toward(self, target: Self, max_distance_m: f64) -> (Self, f64) {
        let total = self.distance_to(target);
        let budget = quantize(max_distance_m);
        if total == 0.0 || budget <= 0.0 {
            return (self, 0.0);
        }
        if budget >= total {
            return (target, total);
        }
        let t = budget / total;
        let next = Position2::new(
            self.x_m + (target.x_m - self.x_m) * t,
            self.y_m + (target.y_m - self.y_m) * t,
        );
        (next, budget)
    }

    pub fn is_finite(self) -> bool {
        self.x_m.is_finite() && self.y_m.is_finite()
    }

    /// Horizontal planar distance — same as [`distance_to`].
    pub fn horizontal_planar_distance(self, other: Self) -> f64 {
        self.distance_to(other)
    }

    /// Three-dimensional Euclidean distance given elevations at each endpoint.
    pub fn euclidean_3d_distance(self, z_self_m: f64, other: Self, z_other_m: f64) -> f64 {
        let dx = other.x_m - self.x_m;
        let dy = other.y_m - self.y_m;
        let dz = z_other_m - z_self_m;
        quantize((dx * dx + dy * dy + dz * dz).sqrt())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DomainBounds {
    pub min_x_m: f64,
    pub min_y_m: f64,
    pub max_x_m: f64,
    pub max_y_m: f64,
}

impl DomainBounds {
    pub fn from_terrain(terrain: &TerrainState) -> Self {
        terrain.domain_bounds()
    }

    pub fn contains(&self, p: Position2) -> bool {
        p.x_m >= self.min_x_m
            && p.x_m <= self.max_x_m
            && p.y_m >= self.min_y_m
            && p.y_m <= self.max_y_m
    }

    pub fn ensure_contains(&self, p: Position2) -> Result<()> {
        if self.contains(p) {
            Ok(())
        } else {
            Err(NullwakeError::Validation(format!(
                "position ({}, {}) is outside domain [{}, {}] x [{}, {}]",
                p.x_m, p.y_m, self.min_x_m, self.max_x_m, self.min_y_m, self.max_y_m
            )))
        }
    }
}

pub fn quantize(v: f64) -> f64 {
    (v * QUANTUM).round() / QUANTUM
}

pub fn normalize_deg(deg: f64) -> f64 {
    let mut d = deg % 360.0;
    if d < 0.0 {
        d += 360.0;
    }
    quantize(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_east_is_90() {
        let a = Position2::new(0.0, 0.0);
        let b = Position2::new(10.0, 0.0);
        assert!((a.heading_toward(b) - 90.0).abs() < 1e-9);
    }

    #[test]
    fn move_toward_caps_distance() {
        let a = Position2::new(0.0, 0.0);
        let b = Position2::new(10.0, 0.0);
        let (p, d) = a.move_toward(b, 4.0);
        assert!((d - 4.0).abs() < 1e-9);
        assert!((p.x_m - 4.0).abs() < 1e-9);
        assert!((p.y_m - 0.0).abs() < 1e-9);
    }
}
