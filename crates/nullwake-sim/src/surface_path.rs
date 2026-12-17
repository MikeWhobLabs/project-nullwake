//! Terrain-surface path length and progress (M5C).
//!
//! Surface length along a horizontal path parameterized by distance `s`:
//! `L = ∫ sqrt(1 + (dz/ds)^2) ds` where `dz/ds` is the directional slope.
//!
//! Speed in `terrain_surface` mode is metres along this surface per second.
//! No physiological uphill/downhill penalties are applied.

use serde::{Deserialize, Serialize};

use crate::space::{quantize, Position2};
use crate::terrain::{TerrainGeometry, TerrainSampleErrorKind, TerrainState};

/// Explicit movement distance semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MovementMode {
    /// Horizontal planar distance; speed is horizontal m/s. Default for legacy configs.
    #[default]
    LegacyPlanar,
    /// Distance along the terrain surface; speed is surface m/s.
    TerrainSurface,
}

impl MovementMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LegacyPlanar => "legacy_planar",
            Self::TerrainSurface => "terrain_surface",
        }
    }
}

/// Deterministic adaptive integration controls.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SurfaceIntegrationParams {
    /// Absolute tolerance on path-length estimates (metres).
    pub abs_tol: f64,
    /// Relative tolerance on path-length estimates.
    pub rel_tol: f64,
    /// Maximum integrand evaluations before failure.
    pub max_evals: u32,
    /// Maximum adaptive subdivision depth per cell segment.
    pub max_depth: u32,
}

impl Default for SurfaceIntegrationParams {
    fn default() -> Self {
        Self {
            abs_tol: 1e-9,
            rel_tol: 1e-9,
            max_evals: 100_000,
            max_depth: 48,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfacePathErrorKind {
    NonFiniteCoordinate,
    OutOfDomain,
    NonFiniteResult,
    ToleranceNotMet,
    DegeneratePath,
    NonPositiveBudget,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SurfacePathError {
    pub kind: SurfacePathErrorKind,
    pub message: String,
}

impl SurfacePathError {
    fn new(kind: SurfacePathErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SurfacePathStats {
    pub evaluations: u32,
    pub segments: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceAdvance {
    pub next: Position2,
    pub surface_travelled_m: f64,
    pub remaining_surface_m: f64,
    pub reached_destination: bool,
    pub stats: SurfacePathStats,
}

/// Analytical surface length on an inclined plane `z = a x + b y + c`.
///
/// `L = D * sqrt(1 + (a·dx̂ + b·dŷ)²)` where `D` is horizontal distance.
pub fn inclined_plane_surface_length(
    d_horizontal: f64,
    a: f64,
    b: f64,
    dx_hat: f64,
    dy_hat: f64,
) -> f64 {
    let directional = a * dx_hat + b * dy_hat;
    d_horizontal * (1.0 + directional * directional).sqrt()
}

/// Antiderivative of `√(1 + (2 a x)²)` for the quadratic profile `z = a x²`.
///
/// `F(x) = ½ x √(1+4 a² x²) + asinh(2 a x) / (4 a)` for `a ≠ 0`.
/// For `a = 0`, the integrand is 1 and the flat limit uses `F(x) = x`.
pub fn quadratic_x_surface_antiderivative(a: f64, x: f64) -> f64 {
    if a == 0.0 {
        return x;
    }
    let u = 2.0 * a * x;
    0.5 * x * (1.0 + u * u).sqrt() + u.asinh() / (4.0 * a)
}

/// Closed-form surface length along +x for `z = a x²` between `x_start` and `x_end`.
///
/// Direction-independent: `|F(x_end) - F(x_start)|`.
pub fn quadratic_x_surface_length_closed(a: f64, x_start: f64, x_end: f64) -> f64 {
    (quadratic_x_surface_antiderivative(a, x_end) - quadratic_x_surface_antiderivative(a, x_start))
        .abs()
}

/// Integer-second ceil completion delay relative to continuous `L/v`.
///
/// For positive-duration movement on a 1-second clock:
/// `0 ≤ ceil(L/v) - L/v < 1`.
pub fn completion_quantization_error_seconds(surface_length_m: f64, speed_m_s: f64) -> Option<f64> {
    if !(surface_length_m.is_finite() && speed_m_s.is_finite()) || speed_m_s <= 0.0 {
        return None;
    }
    if surface_length_m <= 0.0 {
        return Some(0.0);
    }
    let continuous = surface_length_m / speed_m_s;
    let scheduled = continuous.ceil();
    Some(scheduled - continuous)
}

/// Horizontal unit direction from `from` toward `to`. Returns `None` if coincident.
pub fn horizontal_unit(from: Position2, to: Position2) -> Option<(f64, f64, f64)> {
    let dx = to.x_m - from.x_m;
    let dy = to.y_m - from.y_m;
    let d = (dx * dx + dy * dy).sqrt();
    if d == 0.0 || !d.is_finite() {
        return None;
    }
    Some((dx / d, dy / d, d))
}

fn directional_slope(dz_dx: f64, dz_dy: f64, dx_hat: f64, dy_hat: f64) -> f64 {
    dz_dx * dx_hat + dz_dy * dy_hat
}

fn integrand(dz_ds: f64) -> f64 {
    (1.0 + dz_ds * dz_ds).sqrt()
}

struct Integrator<'a> {
    terrain: &'a TerrainState,
    x0: f64,
    y0: f64,
    dx_hat: f64,
    dy_hat: f64,
    params: SurfaceIntegrationParams,
    evals: u32,
}

impl<'a> Integrator<'a> {
    fn sample_slope(&mut self, s: f64) -> Result<f64, SurfacePathError> {
        if self.evals >= self.params.max_evals {
            return Err(SurfacePathError::new(
                SurfacePathErrorKind::ToleranceNotMet,
                format!(
                    "surface integration exceeded max_evals={}",
                    self.params.max_evals
                ),
            ));
        }
        self.evals += 1;
        let x = self.x0 + s * self.dx_hat;
        let y = self.y0 + s * self.dy_hat;
        let sample = self.terrain.sample(x, y).map_err(|e| {
            let kind = match e.kind {
                TerrainSampleErrorKind::NonFiniteCoordinate => {
                    SurfacePathErrorKind::NonFiniteCoordinate
                }
                TerrainSampleErrorKind::OutOfDomain => SurfacePathErrorKind::OutOfDomain,
                TerrainSampleErrorKind::NonFiniteResult
                | TerrainSampleErrorKind::DegenerateGeometry => {
                    SurfacePathErrorKind::NonFiniteResult
                }
            };
            SurfacePathError::new(kind, e.message)
        })?;
        Ok(directional_slope(
            sample.dz_dx,
            sample.dz_dy,
            self.dx_hat,
            self.dy_hat,
        ))
    }

    fn simpson_estimate(
        &mut self,
        s0: f64,
        s1: f64,
    ) -> Result<(f64, f64, f64, f64), SurfacePathError> {
        let sm = 0.5 * (s0 + s1);
        let f0 = integrand(self.sample_slope(s0)?);
        let fm = integrand(self.sample_slope(sm)?);
        let f1 = integrand(self.sample_slope(s1)?);
        let h = s1 - s0;
        let whole = (h / 6.0) * (f0 + 4.0 * fm + f1);
        Ok((whole, f0, fm, f1))
    }

    fn adaptive(
        &mut self,
        s0: f64,
        s1: f64,
        whole: f64,
        depth: u32,
    ) -> Result<f64, SurfacePathError> {
        let sm = 0.5 * (s0 + s1);
        let (left, _, _, _) = self.simpson_estimate(s0, sm)?;
        let (right, _, _, _) = self.simpson_estimate(sm, s1)?;
        let delta = (left + right - whole).abs();
        let tol = self.params.abs_tol + self.params.rel_tol * whole.abs().max(1.0);
        if delta <= 15.0 * tol || depth >= self.params.max_depth {
            if delta > 15.0 * tol && depth >= self.params.max_depth {
                return Err(SurfacePathError::new(
                    SurfacePathErrorKind::ToleranceNotMet,
                    format!(
                        "surface integration tolerance not met at depth {} (delta={delta}, tol={tol})",
                        self.params.max_depth
                    ),
                ));
            }
            // Richardson extrapolation
            return Ok(left + right + (left + right - whole) / 15.0);
        }
        let a = self.adaptive(s0, sm, left, depth + 1)?;
        let b = self.adaptive(sm, s1, right, depth + 1)?;
        Ok(a + b)
    }

    fn integrate_segment(&mut self, s0: f64, s1: f64) -> Result<f64, SurfacePathError> {
        if (s1 - s0).abs() <= f64::EPSILON {
            return Ok(0.0);
        }
        let (whole, _, _, _) = self.simpson_estimate(s0, s1)?;
        self.adaptive(s0, s1, whole, 0)
    }
}

/// Split points along a straight horizontal path for raster cell boundaries.
fn raster_split_params(
    x0: f64,
    y0: f64,
    dx_hat: f64,
    dy_hat: f64,
    d: f64,
    origin_x: f64,
    origin_y: f64,
    spacing_x: f64,
    spacing_y: f64,
    width_nodes: u32,
    height_nodes: u32,
) -> Vec<f64> {
    let mut splits = vec![0.0, d];
    let eps = 1e-12 * (1.0 + d);

    if dx_hat.abs() > 1e-15 {
        let i_min = 0i64;
        let i_max = (width_nodes as i64) - 1;
        for i in i_min..=i_max {
            let x_line = origin_x + (i as f64) * spacing_x;
            let s = (x_line - x0) / dx_hat;
            if s > eps && s < d - eps {
                splits.push(s);
            }
        }
    }
    if dy_hat.abs() > 1e-15 {
        let j_min = 0i64;
        let j_max = (height_nodes as i64) - 1;
        for j in j_min..=j_max {
            let y_line = origin_y + (j as f64) * spacing_y;
            let s = (y_line - y0) / dy_hat;
            if s > eps && s < d - eps {
                splits.push(s);
            }
        }
    }

    splits.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    splits.dedup_by(|a, b| (*a - *b).abs() <= eps);
    splits
}

fn analytical_exact_length(
    terrain: &TerrainState,
    _from: Position2,
    _to: Position2,
    d: f64,
    dx_hat: f64,
    dy_hat: f64,
) -> Option<f64> {
    match &terrain.geometry {
        None => Some(d), // legacy flat
        Some(TerrainGeometry::AnalyticalFlat { .. }) => Some(d),
        Some(TerrainGeometry::InclinedPlane { a, b, .. }) => {
            Some(inclined_plane_surface_length(d, *a, *b, dx_hat, dy_hat))
        }
        Some(TerrainGeometry::QuadraticBowl { .. }) | Some(TerrainGeometry::RasterGrid { .. }) => {
            None
        }
    }
}

fn split_parameters(
    terrain: &TerrainState,
    from: Position2,
    d: f64,
    dx_hat: f64,
    dy_hat: f64,
) -> Vec<f64> {
    match &terrain.geometry {
        Some(TerrainGeometry::RasterGrid {
            origin_x_m,
            origin_y_m,
            spacing_x_m,
            spacing_y_m,
            width_nodes,
            height_nodes,
            ..
        }) => raster_split_params(
            from.x_m,
            from.y_m,
            dx_hat,
            dy_hat,
            d,
            *origin_x_m,
            *origin_y_m,
            *spacing_x_m,
            *spacing_y_m,
            *width_nodes,
            *height_nodes,
        ),
        _ => vec![0.0, d],
    }
}

/// Validate that endpoints (and therefore the straight segment in a convex AABB domain)
/// lie in the terrain sampling domain.
pub fn validate_path_in_domain(
    terrain: &TerrainState,
    from: Position2,
    to: Position2,
) -> Result<(), SurfacePathError> {
    for (label, p) in [("start", from), ("destination", to)] {
        if !p.is_finite() {
            return Err(SurfacePathError::new(
                SurfacePathErrorKind::NonFiniteCoordinate,
                format!("{label} position is non-finite"),
            ));
        }
        terrain.sample(p.x_m, p.y_m).map_err(|e| {
            SurfacePathError::new(
                SurfacePathErrorKind::OutOfDomain,
                format!("{label}: {}", e.message),
            )
        })?;
    }
    Ok(())
}

/// Compute terrain-following surface path length for the straight horizontal segment.
pub fn surface_path_length(
    terrain: &TerrainState,
    from: Position2,
    to: Position2,
    params: &SurfaceIntegrationParams,
) -> Result<(f64, SurfacePathStats), SurfacePathError> {
    validate_path_in_domain(terrain, from, to)?;
    let Some((dx_hat, dy_hat, d)) = horizontal_unit(from, to) else {
        return Ok((0.0, SurfacePathStats::default()));
    };
    if !d.is_finite() || d < 0.0 {
        return Err(SurfacePathError::new(
            SurfacePathErrorKind::DegeneratePath,
            "horizontal path length is invalid",
        ));
    }

    if let Some(exact) = analytical_exact_length(terrain, from, to, d, dx_hat, dy_hat) {
        if !exact.is_finite() || exact < 0.0 {
            return Err(SurfacePathError::new(
                SurfacePathErrorKind::NonFiniteResult,
                "analytical surface length is non-finite or negative",
            ));
        }
        // Surface length must be >= horizontal distance (within numerical noise).
        let length = exact.max(d);
        return Ok((
            length,
            SurfacePathStats {
                evaluations: 0,
                segments: 1,
            },
        ));
    }

    let splits = split_parameters(terrain, from, d, dx_hat, dy_hat);
    let mut integ = Integrator {
        terrain,
        x0: from.x_m,
        y0: from.y_m,
        dx_hat,
        dy_hat,
        params: *params,
        evals: 0,
    };
    let mut total = 0.0;
    let segments = (splits.len().saturating_sub(1)) as u32;
    for w in splits.windows(2) {
        let piece = integ.integrate_segment(w[0], w[1])?;
        total += piece;
    }
    if !total.is_finite() || total < 0.0 {
        return Err(SurfacePathError::new(
            SurfacePathErrorKind::NonFiniteResult,
            "integrated surface length is non-finite or negative",
        ));
    }
    // Enforce L >= D within abs_tol.
    if total + params.abs_tol < d {
        return Err(SurfacePathError::new(
            SurfacePathErrorKind::NonFiniteResult,
            format!("surface length {total} < horizontal {d} beyond tolerance"),
        ));
    }
    let length = total.max(d);
    Ok((
        length,
        SurfacePathStats {
            evaluations: integ.evals,
            segments,
        },
    ))
}

/// Advance along the straight terrain-following path by at most `surface_budget_m`.
pub fn advance_by_surface_distance(
    terrain: &TerrainState,
    from: Position2,
    to: Position2,
    surface_budget_m: f64,
    params: &SurfaceIntegrationParams,
) -> Result<SurfaceAdvance, SurfacePathError> {
    if !surface_budget_m.is_finite() {
        return Err(SurfacePathError::new(
            SurfacePathErrorKind::NonFiniteResult,
            "surface budget must be finite",
        ));
    }
    if surface_budget_m < 0.0 {
        return Err(SurfacePathError::new(
            SurfacePathErrorKind::NonPositiveBudget,
            "surface budget must be non-negative",
        ));
    }

    let (total_surface, mut stats) = surface_path_length(terrain, from, to, params)?;
    if total_surface == 0.0 || from.distance_to(to) == 0.0 {
        return Ok(SurfaceAdvance {
            next: to,
            surface_travelled_m: 0.0,
            remaining_surface_m: 0.0,
            reached_destination: true,
            stats,
        });
    }

    let budget = quantize(surface_budget_m);
    if budget <= 0.0 {
        return Ok(SurfaceAdvance {
            next: from,
            surface_travelled_m: 0.0,
            remaining_surface_m: total_surface,
            reached_destination: false,
            stats,
        });
    }

    if budget + params.abs_tol >= total_surface {
        return Ok(SurfaceAdvance {
            next: to,
            surface_travelled_m: total_surface,
            remaining_surface_m: 0.0,
            reached_destination: true,
            stats,
        });
    }

    // Binary search horizontal progress so surface length ≈ budget.
    let Some((dx_hat, dy_hat, d)) = horizontal_unit(from, to) else {
        return Ok(SurfaceAdvance {
            next: to,
            surface_travelled_m: 0.0,
            remaining_surface_m: 0.0,
            reached_destination: true,
            stats,
        });
    };

    let mut lo = 0.0;
    let mut hi = d;
    let mut best_s = 0.0;
    let mut best_len = 0.0;
    for _ in 0..64 {
        let mid = 0.5 * (lo + hi);
        let mid_pos = Position2::new(from.x_m + mid * dx_hat, from.y_m + mid * dy_hat);
        let (len, st) = surface_path_length(terrain, from, mid_pos, params)?;
        stats.evaluations = stats.evaluations.saturating_add(st.evaluations);
        stats.segments = stats.segments.saturating_add(st.segments);
        best_s = mid;
        best_len = len;
        if (len - budget).abs() <= params.abs_tol {
            break;
        }
        if len < budget {
            lo = mid;
        } else {
            hi = mid;
        }
    }

    let next = Position2::new(from.x_m + best_s * dx_hat, from.y_m + best_s * dy_hat);
    let remaining = (total_surface - best_len).max(0.0);
    Ok(SurfaceAdvance {
        next,
        surface_travelled_m: best_len.min(budget),
        remaining_surface_m: remaining,
        reached_destination: next.distance_to(to) == 0.0,
        stats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provenance::Provenance;
    use crate::terrain::{TerrainConfig, TerrainKind, TERRAIN_SCHEMA_VERSION};

    fn inclined(a: f64, b: f64) -> TerrainState {
        TerrainConfig {
            schema_version: TERRAIN_SCHEMA_VERSION.into(),
            kind: TerrainKind::InclinedPlane {
                a,
                b,
                c: 0.0,
                min_x_m: 0.0,
                min_y_m: 0.0,
                max_x_m: 100.0,
                max_y_m: 100.0,
            },
            provenance: Provenance::synthetic("unit test inclined"),
            coordinate_reference: None,
        }
        .instantiate()
        .unwrap()
    }

    #[test]
    fn inclined_uphill_matches_analytical() {
        let terrain = inclined(0.5, 0.0);
        let from = Position2::new(0.0, 10.0);
        let to = Position2::new(40.0, 10.0);
        let (l, _) =
            surface_path_length(&terrain, from, to, &SurfaceIntegrationParams::default()).unwrap();
        let expected = inclined_plane_surface_length(40.0, 0.5, 0.0, 1.0, 0.0);
        assert!((l - expected).abs() < 1e-12, "l={l} expected={expected}");
    }

    #[test]
    fn contour_equals_horizontal() {
        let terrain = inclined(0.5, 0.0);
        let from = Position2::new(10.0, 0.0);
        let to = Position2::new(10.0, 40.0);
        let (l, _) =
            surface_path_length(&terrain, from, to, &SurfaceIntegrationParams::default()).unwrap();
        assert!((l - 40.0).abs() < 1e-12, "contour L={l}");
    }

    #[test]
    fn uphill_equals_downhill_geometry() {
        let terrain = inclined(0.3, 0.1);
        let a = Position2::new(5.0, 5.0);
        let b = Position2::new(45.0, 25.0);
        let params = SurfaceIntegrationParams::default();
        let (up, _) = surface_path_length(&terrain, a, b, &params).unwrap();
        let (down, _) = surface_path_length(&terrain, b, a, &params).unwrap();
        assert!((up - down).abs() < 1e-12);
    }

    #[test]
    fn quadratic_closed_form_and_flat_limit() {
        let a = 0.001_f64;
        let x0 = 10.0;
        let x1 = 50.0;
        let closed = quadratic_x_surface_length_closed(a, x0, x1);
        let closed_rev = quadratic_x_surface_length_closed(a, x1, x0);
        assert!((closed - closed_rev).abs() < 1e-15);
        assert!((quadratic_x_surface_length_closed(0.0, x0, x1) - (x1 - x0)).abs() < 1e-15);

        let terrain = TerrainConfig {
            schema_version: TERRAIN_SCHEMA_VERSION.into(),
            kind: TerrainKind::QuadraticBowl {
                a,
                b: 0.0,
                c: 0.0,
                min_x_m: 0.0,
                min_y_m: 0.0,
                max_x_m: 100.0,
                max_y_m: 100.0,
            },
            provenance: Provenance::synthetic("quadratic closed-form"),
            coordinate_reference: None,
        }
        .instantiate()
        .unwrap();
        let from = Position2::new(x0, 50.0);
        let to = Position2::new(x1, 50.0);
        let params = SurfaceIntegrationParams::default();
        let (l, _) = surface_path_length(&terrain, from, to, &params).unwrap();
        assert!(
            (l - closed).abs() <= params.abs_tol + 1e-12,
            "adaptive={l} closed={closed} err={}",
            (l - closed).abs()
        );
        let (l_rev, _) = surface_path_length(&terrain, to, from, &params).unwrap();
        assert!((l_rev - closed).abs() <= params.abs_tol + 1e-12);
    }

    #[test]
    fn quantization_error_bounded_under_one_second() {
        let l = 40.0 * (1.25_f64).sqrt();
        let err = completion_quantization_error_seconds(l, 1.0).unwrap();
        assert!(err >= 0.0 && err < 1.0, "err={err}");
        assert!((err - (45.0 - l)).abs() < 1e-12);
        assert_eq!(completion_quantization_error_seconds(40.0, 1.0), Some(0.0));
    }

    #[test]
    fn advance_never_exceeds_budget_or_overshoots() {
        let terrain = inclined(0.5, 0.0);
        let from = Position2::new(10.0, 20.0);
        let to = Position2::new(50.0, 20.0);
        let params = SurfaceIntegrationParams::default();
        let (total, _) = surface_path_length(&terrain, from, to, &params).unwrap();
        let adv = advance_by_surface_distance(&terrain, from, to, 20.0, &params).unwrap();
        assert!(adv.surface_travelled_m <= 20.0 + params.abs_tol);
        assert!(adv.next.x_m <= to.x_m + 1e-9);
        assert!(!adv.reached_destination);
        let done = advance_by_surface_distance(&terrain, from, to, total + 10.0, &params).unwrap();
        assert!(done.reached_destination);
        assert_eq!(done.next, to);
        assert!((done.surface_travelled_m - total).abs() <= params.abs_tol);
    }
}
