//! Deterministic spatial–temporal environmental fields (M5B).
//!
//! Temperature and wind are independently sampleable at `(x,y,t)`. Sampling does
//! not mutate authoritative world state. Synthetic fields only — not historical
//! weather. No weather→movement coupling in M5B.
//!
//! # Temporal precision
//!
//! Authoritative simulation time is integer Unix seconds (`i64` via `SimInstant`).
//! Weather sampling uses that same `i64` — **no fractional timestamps** and
//! **no silent rounding**. Sub-tick physical events that share a second share
//! the weather sample for that second.

use serde::{Deserialize, Serialize};

use crate::coords::CoordinateReference;
use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;
use crate::provenance::Provenance;
use crate::units::Kelvin;

pub const ENV_FIELD_SCHEMA_VERSION: &str = "1.0.0";

/// Speeds at or below this (m/s) are treated as calm; meteorological direction is undefined.
pub const CALM_SPEED_EPS: f64 = 1e-12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvFieldProvenanceCategory {
    SyntheticConstant,
    SyntheticAnalytical,
    SyntheticGridded,
    /// Reserved — external weather import is out of scope for M5B.
    ExternalDataset,
}

/// Wind velocity components in local Cartesian frame.
///
/// `u`: eastward (air moves toward +x), m/s.  
/// `v`: northward (air moves toward +y), m/s.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindVector {
    pub u_m_s: f64,
    pub v_m_s: f64,
}

impl WindVector {
    pub fn new(u_m_s: f64, v_m_s: f64) -> Self {
        Self { u_m_s, v_m_s }
    }

    pub fn speed(self) -> f64 {
        (self.u_m_s * self.u_m_s + self.v_m_s * self.v_m_s).sqrt()
    }

    pub fn is_calm(self) -> bool {
        self.speed() <= CALM_SPEED_EPS
    }

    /// Meteorological direction: degrees clockwise from north **where wind comes from**.
    /// `None` when calm.
    pub fn meteorological_direction_deg(self) -> Option<f64> {
        if self.is_calm() {
            return None;
        }
        // atan2(-u, -v): eastward → 270°, southward → 0°.
        let deg = (-self.u_m_s).atan2(-self.v_m_s).to_degrees();
        Some(normalize_deg(deg))
    }

    /// Build vector from speed and meteorological from-direction.
    pub fn from_speed_and_from_direction(speed_m_s: f64, from_direction_deg: f64) -> Result<Self> {
        if !speed_m_s.is_finite() || speed_m_s < 0.0 {
            return Err(NullwakeError::Validation(
                "wind speed must be finite and non-negative".into(),
            ));
        }
        if !from_direction_deg.is_finite() {
            return Err(NullwakeError::Validation(
                "wind direction must be finite".into(),
            ));
        }
        if speed_m_s <= CALM_SPEED_EPS {
            return Ok(Self::new(0.0, 0.0));
        }
        let rad = from_direction_deg.to_radians();
        // From-direction unit (east, north) = (sin θ, cos θ); wind blows opposite.
        Ok(Self::new(-speed_m_s * rad.sin(), -speed_m_s * rad.cos()))
    }
}

fn normalize_deg(deg: f64) -> f64 {
    let mut d = deg % 360.0;
    if d < 0.0 {
        d += 360.0;
    }
    d
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvSample {
    pub x_m: f64,
    pub y_m: f64,
    pub sim_unix_seconds: i64,
    pub temperature_k: f64,
    pub wind_u_m_s: f64,
    pub wind_v_m_s: f64,
    pub wind_speed_m_s: f64,
    /// Meteorological from-direction; `None` when calm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind_direction_deg: Option<f64>,
    pub model_id: String,
    pub sampling_method: String,
    pub provenance_category: EnvFieldProvenanceCategory,
}

impl EnvSample {
    pub fn temperature_c(&self) -> f64 {
        Kelvin(self.temperature_k).to_celsius()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvSampleErrorKind {
    NonFiniteCoordinate,
    OutOfDomain,
    OutOfTemporalRange,
    InvalidTimestamp,
    /// Sampled absolute temperature was non-finite or ≤ 0 K.
    NonPositiveTemperature,
    NonFiniteResult,
    DegenerateGeometry,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvSampleError {
    pub kind: EnvSampleErrorKind,
    pub message: String,
    pub x_m: f64,
    pub y_m: f64,
    pub sim_unix_seconds: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeatherFieldConfig {
    pub schema_version: String,
    pub kind: WeatherFieldKind,
    pub provenance: Provenance,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinate_reference: Option<CoordinateReference>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WeatherFieldKind {
    /// Constant T, u, v (preserves M1 ambient semantics when matched to config).
    Constant {
        temperature_c: f64,
        wind_u_m_s: f64,
        wind_v_m_s: f64,
    },
    /// `T = T0 + a x + b y + c t` (T0 kelvin, a/b K/m, c K/s).  
    /// `u = u0 + d x + e y + f t`, `v = v0 + g x + h y + i t` (m/s, /m, /s).
    Affine {
        t0_k: f64,
        a_k_per_m: f64,
        b_k_per_m: f64,
        c_k_per_s: f64,
        u0_m_s: f64,
        d_per_s: f64,
        e_per_s: f64,
        f_m_per_s2: f64,
        v0_m_s: f64,
        g_per_s: f64,
        h_per_s: f64,
        i_m_per_s2: f64,
        min_x_m: f64,
        min_y_m: f64,
        max_x_m: f64,
        max_y_m: f64,
        t_min_unix: i64,
        t_max_unix: i64,
    },
    /// Smooth synthetic:  
    /// `T = T0 + A_t * sin(2π x/λx) * sin(2π y/λy) * sin(2π t/P + φ)`  
    /// similarly for u,v with independent amplitudes (documented; not meteorology).
    Sinusoidal {
        t0_k: f64,
        amp_t_k: f64,
        u0_m_s: f64,
        amp_u_m_s: f64,
        v0_m_s: f64,
        amp_v_m_s: f64,
        wavelength_x_m: f64,
        wavelength_y_m: f64,
        period_s: f64,
        phase_rad: f64,
        min_x_m: f64,
        min_y_m: f64,
        max_x_m: f64,
        max_y_m: f64,
        t_min_unix: i64,
        t_max_unix: i64,
    },
    /// Regular grid: bilinear in space, linear in time. Order: spatial then temporal
    /// (equivalent for linear separable interp within f64 noise).
    Grid {
        origin_x_m: f64,
        origin_y_m: f64,
        spacing_x_m: f64,
        spacing_y_m: f64,
        width_nodes: u32,
        height_nodes: u32,
        /// Strictly increasing unix seconds; length >= 2.
        times_unix: Vec<i64>,
        /// Layout: time-major, then row-major south→north, west→east.  
        /// Length = times * height * width.
        temperature_k: Vec<f64>,
        wind_u_m_s: Vec<f64>,
        wind_v_m_s: Vec<f64>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EnvFieldModel {
    Constant {
        temperature_k: f64,
        wind_u_m_s: f64,
        wind_v_m_s: f64,
    },
    Affine {
        t0_k: f64,
        a_k_per_m: f64,
        b_k_per_m: f64,
        c_k_per_s: f64,
        u0_m_s: f64,
        d_per_s: f64,
        e_per_s: f64,
        f_m_per_s2: f64,
        v0_m_s: f64,
        g_per_s: f64,
        h_per_s: f64,
        i_m_per_s2: f64,
        min_x_m: f64,
        min_y_m: f64,
        max_x_m: f64,
        max_y_m: f64,
        t_min_unix: i64,
        t_max_unix: i64,
    },
    Sinusoidal {
        t0_k: f64,
        amp_t_k: f64,
        u0_m_s: f64,
        amp_u_m_s: f64,
        v0_m_s: f64,
        amp_v_m_s: f64,
        wavelength_x_m: f64,
        wavelength_y_m: f64,
        period_s: f64,
        phase_rad: f64,
        min_x_m: f64,
        min_y_m: f64,
        max_x_m: f64,
        max_y_m: f64,
        t_min_unix: i64,
        t_max_unix: i64,
    },
    Grid {
        origin_x_m: f64,
        origin_y_m: f64,
        spacing_x_m: f64,
        spacing_y_m: f64,
        width_nodes: u32,
        height_nodes: u32,
        times_unix: Vec<i64>,
        temperature_k: Vec<f64>,
        wind_u_m_s: Vec<f64>,
        wind_v_m_s: Vec<f64>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnvFieldState {
    pub schema_version: String,
    pub model: EnvFieldModel,
    pub provenance: Provenance,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinate_reference: Option<CoordinateReference>,
    pub data_digest: String,
    pub sampling_method: String,
    pub provenance_category: EnvFieldProvenanceCategory,
    pub model_id: String,
}

impl WeatherFieldConfig {
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != ENV_FIELD_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported weather field schema_version '{}'; expected '{}'",
                self.schema_version, ENV_FIELD_SCHEMA_VERSION
            )));
        }
        if let Some(cr) = &self.coordinate_reference {
            cr.validate()?;
        }
        match &self.kind {
            WeatherFieldKind::Constant {
                temperature_c,
                wind_u_m_s,
                wind_v_m_s,
            } => {
                validate_temperature_c(*temperature_c)?;
                for (n, v) in [("u", wind_u_m_s), ("v", wind_v_m_s)] {
                    if !v.is_finite() {
                        return Err(NullwakeError::Validation(format!(
                            "constant wind {n} must be finite"
                        )));
                    }
                }
            }
            WeatherFieldKind::Affine {
                t0_k,
                a_k_per_m,
                b_k_per_m,
                c_k_per_s,
                u0_m_s,
                d_per_s,
                e_per_s,
                f_m_per_s2,
                v0_m_s,
                g_per_s,
                h_per_s,
                i_m_per_s2,
                min_x_m,
                min_y_m,
                max_x_m,
                max_y_m,
                t_min_unix,
                t_max_unix,
            } => {
                for (n, v) in [
                    ("t0_k", t0_k),
                    ("a", a_k_per_m),
                    ("b", b_k_per_m),
                    ("c", c_k_per_s),
                    ("u0", u0_m_s),
                    ("d", d_per_s),
                    ("e", e_per_s),
                    ("f", f_m_per_s2),
                    ("v0", v0_m_s),
                    ("g", g_per_s),
                    ("h", h_per_s),
                    ("i", i_m_per_s2),
                ] {
                    if !v.is_finite() {
                        return Err(NullwakeError::Validation(format!(
                            "affine coefficient {n} must be finite"
                        )));
                    }
                }
                if *t0_k <= 0.0 {
                    return Err(NullwakeError::Validation(
                        "affine t0_k must be positive absolute temperature".into(),
                    ));
                }
                validate_bounds(*min_x_m, *min_y_m, *max_x_m, *max_y_m)?;
                if t_max_unix < t_min_unix {
                    return Err(NullwakeError::Validation(
                        "affine t_max_unix must be >= t_min_unix".into(),
                    ));
                }
            }
            WeatherFieldKind::Sinusoidal {
                t0_k,
                amp_t_k,
                u0_m_s,
                amp_u_m_s,
                v0_m_s,
                amp_v_m_s,
                wavelength_x_m,
                wavelength_y_m,
                period_s,
                phase_rad,
                min_x_m,
                min_y_m,
                max_x_m,
                max_y_m,
                t_min_unix,
                t_max_unix,
            } => {
                for (n, v) in [
                    ("t0_k", t0_k),
                    ("amp_t", amp_t_k),
                    ("u0", u0_m_s),
                    ("amp_u", amp_u_m_s),
                    ("v0", v0_m_s),
                    ("amp_v", amp_v_m_s),
                    ("phase", phase_rad),
                ] {
                    if !v.is_finite() {
                        return Err(NullwakeError::Validation(format!(
                            "sinusoidal coefficient {n} must be finite"
                        )));
                    }
                }
                if *t0_k <= 0.0 {
                    return Err(NullwakeError::Validation(
                        "sinusoidal t0_k must be positive".into(),
                    ));
                }
                if *t0_k - amp_t_k.abs() <= 0.0 {
                    return Err(NullwakeError::Validation(
                        "sinusoidal temperature must remain positive for all phases".into(),
                    ));
                }
                if !wavelength_x_m.is_finite()
                    || !wavelength_y_m.is_finite()
                    || *wavelength_x_m <= 0.0
                    || *wavelength_y_m <= 0.0
                {
                    return Err(NullwakeError::Validation(
                        "sinusoidal wavelengths must be finite and positive".into(),
                    ));
                }
                if !period_s.is_finite() || *period_s <= 0.0 {
                    return Err(NullwakeError::Validation(
                        "sinusoidal period_s must be finite and positive".into(),
                    ));
                }
                validate_bounds(*min_x_m, *min_y_m, *max_x_m, *max_y_m)?;
                if t_max_unix < t_min_unix {
                    return Err(NullwakeError::Validation(
                        "sinusoidal t_max_unix must be >= t_min_unix".into(),
                    ));
                }
            }
            WeatherFieldKind::Grid {
                origin_x_m,
                origin_y_m,
                spacing_x_m,
                spacing_y_m,
                width_nodes,
                height_nodes,
                times_unix,
                temperature_k,
                wind_u_m_s,
                wind_v_m_s,
            } => {
                if *width_nodes < 2 || *height_nodes < 2 {
                    return Err(NullwakeError::Validation(
                        "weather grid requires width_nodes >= 2 and height_nodes >= 2".into(),
                    ));
                }
                if times_unix.len() < 2 {
                    return Err(NullwakeError::Validation(
                        "weather grid requires at least 2 time samples".into(),
                    ));
                }
                if !spacing_x_m.is_finite()
                    || !spacing_y_m.is_finite()
                    || *spacing_x_m <= 0.0
                    || *spacing_y_m <= 0.0
                {
                    return Err(NullwakeError::Validation(
                        "weather grid spacing must be finite and positive".into(),
                    ));
                }
                if !origin_x_m.is_finite() || !origin_y_m.is_finite() {
                    return Err(NullwakeError::Validation(
                        "weather grid origin must be finite".into(),
                    ));
                }
                for w in times_unix.windows(2) {
                    if w[1] <= w[0] {
                        return Err(NullwakeError::Validation(
                            "weather grid times_unix must be strictly increasing".into(),
                        ));
                    }
                }
                let nxy = (*width_nodes as usize)
                    .checked_mul(*height_nodes as usize)
                    .ok_or_else(|| NullwakeError::Validation("grid size overflow".into()))?;
                let expected = nxy
                    .checked_mul(times_unix.len())
                    .ok_or_else(|| NullwakeError::Validation("grid size overflow".into()))?;
                if temperature_k.len() != expected
                    || wind_u_m_s.len() != expected
                    || wind_v_m_s.len() != expected
                {
                    return Err(NullwakeError::Validation(format!(
                        "weather grid array length mismatch: expected {expected}"
                    )));
                }
                if temperature_k.iter().any(|t| !t.is_finite() || *t <= 0.0) {
                    return Err(NullwakeError::Validation(
                        "weather grid temperatures must be finite and positive kelvin".into(),
                    ));
                }
                if wind_u_m_s.iter().any(|v| !v.is_finite())
                    || wind_v_m_s.iter().any(|v| !v.is_finite())
                {
                    return Err(NullwakeError::Validation(
                        "weather grid wind components must be finite".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn instantiate(&self) -> Result<EnvFieldState> {
        self.validate()?;
        let (model, method, category, model_id) = match &self.kind {
            WeatherFieldKind::Constant {
                temperature_c,
                wind_u_m_s,
                wind_v_m_s,
            } => (
                EnvFieldModel::Constant {
                    temperature_k: Kelvin::from_celsius(*temperature_c).value(),
                    wind_u_m_s: *wind_u_m_s,
                    wind_v_m_s: *wind_v_m_s,
                },
                "constant_exact",
                EnvFieldProvenanceCategory::SyntheticConstant,
                "constant",
            ),
            WeatherFieldKind::Affine {
                t0_k,
                a_k_per_m,
                b_k_per_m,
                c_k_per_s,
                u0_m_s,
                d_per_s,
                e_per_s,
                f_m_per_s2,
                v0_m_s,
                g_per_s,
                h_per_s,
                i_m_per_s2,
                min_x_m,
                min_y_m,
                max_x_m,
                max_y_m,
                t_min_unix,
                t_max_unix,
            } => (
                EnvFieldModel::Affine {
                    t0_k: *t0_k,
                    a_k_per_m: *a_k_per_m,
                    b_k_per_m: *b_k_per_m,
                    c_k_per_s: *c_k_per_s,
                    u0_m_s: *u0_m_s,
                    d_per_s: *d_per_s,
                    e_per_s: *e_per_s,
                    f_m_per_s2: *f_m_per_s2,
                    v0_m_s: *v0_m_s,
                    g_per_s: *g_per_s,
                    h_per_s: *h_per_s,
                    i_m_per_s2: *i_m_per_s2,
                    min_x_m: *min_x_m,
                    min_y_m: *min_y_m,
                    max_x_m: *max_x_m,
                    max_y_m: *max_y_m,
                    t_min_unix: *t_min_unix,
                    t_max_unix: *t_max_unix,
                },
                "analytical_exact",
                EnvFieldProvenanceCategory::SyntheticAnalytical,
                "affine",
            ),
            WeatherFieldKind::Sinusoidal {
                t0_k,
                amp_t_k,
                u0_m_s,
                amp_u_m_s,
                v0_m_s,
                amp_v_m_s,
                wavelength_x_m,
                wavelength_y_m,
                period_s,
                phase_rad,
                min_x_m,
                min_y_m,
                max_x_m,
                max_y_m,
                t_min_unix,
                t_max_unix,
            } => (
                EnvFieldModel::Sinusoidal {
                    t0_k: *t0_k,
                    amp_t_k: *amp_t_k,
                    u0_m_s: *u0_m_s,
                    amp_u_m_s: *amp_u_m_s,
                    v0_m_s: *v0_m_s,
                    amp_v_m_s: *amp_v_m_s,
                    wavelength_x_m: *wavelength_x_m,
                    wavelength_y_m: *wavelength_y_m,
                    period_s: *period_s,
                    phase_rad: *phase_rad,
                    min_x_m: *min_x_m,
                    min_y_m: *min_y_m,
                    max_x_m: *max_x_m,
                    max_y_m: *max_y_m,
                    t_min_unix: *t_min_unix,
                    t_max_unix: *t_max_unix,
                },
                "analytical_exact",
                EnvFieldProvenanceCategory::SyntheticAnalytical,
                "sinusoidal",
            ),
            WeatherFieldKind::Grid {
                origin_x_m,
                origin_y_m,
                spacing_x_m,
                spacing_y_m,
                width_nodes,
                height_nodes,
                times_unix,
                temperature_k,
                wind_u_m_s,
                wind_v_m_s,
            } => (
                EnvFieldModel::Grid {
                    origin_x_m: *origin_x_m,
                    origin_y_m: *origin_y_m,
                    spacing_x_m: *spacing_x_m,
                    spacing_y_m: *spacing_y_m,
                    width_nodes: *width_nodes,
                    height_nodes: *height_nodes,
                    times_unix: times_unix.clone(),
                    temperature_k: temperature_k.clone(),
                    wind_u_m_s: wind_u_m_s.clone(),
                    wind_v_m_s: wind_v_m_s.clone(),
                },
                "bilinear_spatial_linear_temporal",
                EnvFieldProvenanceCategory::SyntheticGridded,
                "grid",
            ),
        };
        let data_digest = hash_json(&model)?;
        Ok(EnvFieldState {
            schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
            model,
            provenance: self.provenance.clone(),
            coordinate_reference: self
                .coordinate_reference
                .clone()
                .or_else(|| Some(CoordinateReference::local_cartesian_default())),
            data_digest,
            sampling_method: method.into(),
            provenance_category: category,
            model_id: model_id.into(),
        })
    }

    /// Constant field matching legacy EnvironmentParams ambient scalars.
    pub fn from_legacy_ambient(
        temperature_c: f64,
        wind_speed_m_s: f64,
        wind_direction_deg: f64,
        provenance: Provenance,
    ) -> Result<Self> {
        let wind = WindVector::from_speed_and_from_direction(wind_speed_m_s, wind_direction_deg)?;
        Ok(Self {
            schema_version: ENV_FIELD_SCHEMA_VERSION.into(),
            kind: WeatherFieldKind::Constant {
                temperature_c,
                wind_u_m_s: wind.u_m_s,
                wind_v_m_s: wind.v_m_s,
            },
            provenance,
            coordinate_reference: None,
        })
    }
}

impl EnvFieldState {
    /// Deterministic sample. Does not mutate self.
    pub fn sample(
        &self,
        x_m: f64,
        y_m: f64,
        sim_unix_seconds: i64,
    ) -> std::result::Result<EnvSample, EnvSampleError> {
        if !x_m.is_finite() || !y_m.is_finite() {
            return Err(EnvSampleError {
                kind: EnvSampleErrorKind::NonFiniteCoordinate,
                message: "sample coordinates must be finite".into(),
                x_m,
                y_m,
                sim_unix_seconds,
            });
        }
        let (tk, u, v) = match &self.model {
            EnvFieldModel::Constant {
                temperature_k,
                wind_u_m_s,
                wind_v_m_s,
            } => (*temperature_k, *wind_u_m_s, *wind_v_m_s),
            EnvFieldModel::Affine {
                t0_k,
                a_k_per_m,
                b_k_per_m,
                c_k_per_s,
                u0_m_s,
                d_per_s,
                e_per_s,
                f_m_per_s2,
                v0_m_s,
                g_per_s,
                h_per_s,
                i_m_per_s2,
                min_x_m,
                min_y_m,
                max_x_m,
                max_y_m,
                t_min_unix,
                t_max_unix,
            } => {
                check_xy_bounds(
                    x_m,
                    y_m,
                    *min_x_m,
                    *min_y_m,
                    *max_x_m,
                    *max_y_m,
                    sim_unix_seconds,
                )?;
                check_t_bounds(sim_unix_seconds, *t_min_unix, *t_max_unix, x_m, y_m)?;
                let t = sim_unix_seconds as f64;
                (
                    t0_k + a_k_per_m * x_m + b_k_per_m * y_m + c_k_per_s * t,
                    u0_m_s + d_per_s * x_m + e_per_s * y_m + f_m_per_s2 * t,
                    v0_m_s + g_per_s * x_m + h_per_s * y_m + i_m_per_s2 * t,
                )
            }
            EnvFieldModel::Sinusoidal {
                t0_k,
                amp_t_k,
                u0_m_s,
                amp_u_m_s,
                v0_m_s,
                amp_v_m_s,
                wavelength_x_m,
                wavelength_y_m,
                period_s,
                phase_rad,
                min_x_m,
                min_y_m,
                max_x_m,
                max_y_m,
                t_min_unix,
                t_max_unix,
            } => {
                check_xy_bounds(
                    x_m,
                    y_m,
                    *min_x_m,
                    *min_y_m,
                    *max_x_m,
                    *max_y_m,
                    sim_unix_seconds,
                )?;
                check_t_bounds(sim_unix_seconds, *t_min_unix, *t_max_unix, x_m, y_m)?;
                let sx = (std::f64::consts::TAU * x_m / wavelength_x_m).sin();
                let sy = (std::f64::consts::TAU * y_m / wavelength_y_m).sin();
                let st = (std::f64::consts::TAU * (sim_unix_seconds as f64) / period_s + phase_rad)
                    .sin();
                let wave = sx * sy * st;
                (
                    t0_k + amp_t_k * wave,
                    u0_m_s + amp_u_m_s * wave,
                    v0_m_s + amp_v_m_s * wave,
                )
            }
            EnvFieldModel::Grid {
                origin_x_m,
                origin_y_m,
                spacing_x_m,
                spacing_y_m,
                width_nodes,
                height_nodes,
                times_unix,
                temperature_k,
                wind_u_m_s,
                wind_v_m_s,
            } => sample_grid(
                x_m,
                y_m,
                sim_unix_seconds,
                *origin_x_m,
                *origin_y_m,
                *spacing_x_m,
                *spacing_y_m,
                *width_nodes,
                *height_nodes,
                times_unix,
                temperature_k,
                wind_u_m_s,
                wind_v_m_s,
            )?,
        };
        finish_sample(
            x_m,
            y_m,
            sim_unix_seconds,
            tk,
            u,
            v,
            &self.model_id,
            &self.sampling_method,
            self.provenance_category,
        )
    }
}

fn validate_temperature_c(t_c: f64) -> Result<()> {
    if !t_c.is_finite() {
        return Err(NullwakeError::Validation(
            "temperature_c must be finite".into(),
        ));
    }
    let k = Kelvin::from_celsius(t_c).value();
    if k <= 0.0 {
        return Err(NullwakeError::Validation(
            "absolute temperature must be positive".into(),
        ));
    }
    Ok(())
}

fn validate_bounds(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Result<()> {
    for v in [min_x, min_y, max_x, max_y] {
        if !v.is_finite() {
            return Err(NullwakeError::Validation(
                "field bounds must be finite".into(),
            ));
        }
    }
    if max_x <= min_x || max_y <= min_y {
        return Err(NullwakeError::Validation(
            "field bounds require max > min on each axis".into(),
        ));
    }
    Ok(())
}

fn check_xy_bounds(
    x: f64,
    y: f64,
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
    t: i64,
) -> std::result::Result<(), EnvSampleError> {
    if x < min_x || x > max_x || y < min_y || y > max_y {
        return Err(EnvSampleError {
            kind: EnvSampleErrorKind::OutOfDomain,
            message: "sample outside spatial domain".into(),
            x_m: x,
            y_m: y,
            sim_unix_seconds: t,
        });
    }
    Ok(())
}

fn check_t_bounds(
    t: i64,
    t_min: i64,
    t_max: i64,
    x: f64,
    y: f64,
) -> std::result::Result<(), EnvSampleError> {
    if t < t_min || t > t_max {
        return Err(EnvSampleError {
            kind: EnvSampleErrorKind::OutOfTemporalRange,
            message: "sample outside temporal domain".into(),
            x_m: x,
            y_m: y,
            sim_unix_seconds: t,
        });
    }
    Ok(())
}

fn finish_sample(
    x_m: f64,
    y_m: f64,
    sim_unix_seconds: i64,
    temperature_k: f64,
    u: f64,
    v: f64,
    model_id: &str,
    method: &str,
    category: EnvFieldProvenanceCategory,
) -> std::result::Result<EnvSample, EnvSampleError> {
    // Reject at sample time even when the configuration itself was valid.
    if !temperature_k.is_finite() || temperature_k <= 0.0 {
        return Err(EnvSampleError {
            kind: EnvSampleErrorKind::NonPositiveTemperature,
            message: format!("sampled temperature_k={temperature_k} must be finite and > 0"),
            x_m,
            y_m,
            sim_unix_seconds,
        });
    }
    if !u.is_finite() || !v.is_finite() {
        return Err(EnvSampleError {
            kind: EnvSampleErrorKind::NonFiniteResult,
            message: "wind components must be finite".into(),
            x_m,
            y_m,
            sim_unix_seconds,
        });
    }
    let wind = WindVector::new(u, v);
    let speed = wind.speed();
    if !speed.is_finite() {
        return Err(EnvSampleError {
            kind: EnvSampleErrorKind::NonFiniteResult,
            message: "wind speed non-finite".into(),
            x_m,
            y_m,
            sim_unix_seconds,
        });
    }
    Ok(EnvSample {
        x_m,
        y_m,
        sim_unix_seconds,
        temperature_k,
        wind_u_m_s: u,
        wind_v_m_s: v,
        wind_speed_m_s: speed,
        wind_direction_deg: wind.meteorological_direction_deg(),
        model_id: model_id.into(),
        sampling_method: method.into(),
        provenance_category: category,
    })
}

/// Spatial bilinear then temporal linear (space-then-time).
fn sample_grid(
    x_m: f64,
    y_m: f64,
    t: i64,
    origin_x_m: f64,
    origin_y_m: f64,
    spacing_x_m: f64,
    spacing_y_m: f64,
    width_nodes: u32,
    height_nodes: u32,
    times_unix: &[i64],
    temperature_k: &[f64],
    wind_u_m_s: &[f64],
    wind_v_m_s: &[f64],
) -> std::result::Result<(f64, f64, f64), EnvSampleError> {
    let max_x = origin_x_m + spacing_x_m * (width_nodes as f64 - 1.0);
    let max_y = origin_y_m + spacing_y_m * (height_nodes as f64 - 1.0);
    if x_m < origin_x_m || x_m > max_x || y_m < origin_y_m || y_m > max_y {
        return Err(EnvSampleError {
            kind: EnvSampleErrorKind::OutOfDomain,
            message: "grid sample outside spatial domain".into(),
            x_m,
            y_m,
            sim_unix_seconds: t,
        });
    }
    let t0 = *times_unix.first().unwrap();
    let t1 = *times_unix.last().unwrap();
    if t < t0 || t > t1 {
        return Err(EnvSampleError {
            kind: EnvSampleErrorKind::OutOfTemporalRange,
            message: "grid sample outside temporal domain".into(),
            x_m,
            y_m,
            sim_unix_seconds: t,
        });
    }

    let fx = (x_m - origin_x_m) / spacing_x_m;
    let fy = (y_m - origin_y_m) / spacing_y_m;
    let mut i = fx.floor() as i64;
    let mut j = fy.floor() as i64;
    let i_max = width_nodes as i64 - 2;
    let j_max = height_nodes as i64 - 2;
    if i > i_max {
        i = i_max;
    }
    if j > j_max {
        j = j_max;
    }
    if i < 0 || j < 0 {
        return Err(EnvSampleError {
            kind: EnvSampleErrorKind::DegenerateGeometry,
            message: "grid cell index underflow".into(),
            x_m,
            y_m,
            sim_unix_seconds: t,
        });
    }
    let i = i as usize;
    let j = j as usize;
    let tx = (fx - i as f64).clamp(0.0, 1.0);
    let ty = (fy - j as f64).clamp(0.0, 1.0);

    // Find temporal bracket.
    let mut k = 0usize;
    while k + 1 < times_unix.len() && times_unix[k + 1] <= t {
        k += 1;
    }
    if k + 1 >= times_unix.len() {
        k = times_unix.len() - 2;
    }
    let ta = times_unix[k];
    let tb = times_unix[k + 1];
    let alpha = if tb == ta {
        0.0
    } else {
        (t - ta) as f64 / (tb - ta) as f64
    };

    let w = width_nodes as usize;
    let h = height_nodes as usize;
    let nxy = w * h;

    let bilinear = |slice: &[f64]| {
        let z00 = slice[j * w + i];
        let z10 = slice[j * w + i + 1];
        let z01 = slice[(j + 1) * w + i];
        let z11 = slice[(j + 1) * w + i + 1];
        z00 * (1.0 - tx) * (1.0 - ty)
            + z10 * tx * (1.0 - ty)
            + z01 * (1.0 - tx) * ty
            + z11 * tx * ty
    };

    let interp = |field: &[f64]| {
        let a = bilinear(&field[k * nxy..(k + 1) * nxy]);
        let b = bilinear(&field[(k + 1) * nxy..(k + 2) * nxy]);
        a * (1.0 - alpha) + b * alpha
    };

    let _ = h; // dimensions validated at config time
    Ok((
        interp(temperature_k),
        interp(wind_u_m_s),
        interp(wind_v_m_s),
    ))
}

/// Fill a weather grid from an affine analytical field (for tests).
pub fn grid_from_affine(
    t0_k: f64,
    a: f64,
    b: f64,
    c: f64,
    u0: f64,
    d: f64,
    e: f64,
    f: f64,
    v0: f64,
    g: f64,
    h: f64,
    i_coeff: f64,
    origin_x: f64,
    origin_y: f64,
    spacing: f64,
    width: u32,
    height: u32,
    times: &[i64],
) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let nxy = (width * height) as usize;
    let mut tk = Vec::with_capacity(nxy * times.len());
    let mut uu = Vec::with_capacity(nxy * times.len());
    let mut vv = Vec::with_capacity(nxy * times.len());
    for &t in times {
        let tf = t as f64;
        for j in 0..height {
            for ii in 0..width {
                let x = origin_x + spacing * ii as f64;
                let y = origin_y + spacing * j as f64;
                tk.push(t0_k + a * x + b * y + c * tf);
                uu.push(u0 + d * x + e * y + f * tf);
                vv.push(v0 + g * x + h * y + i_coeff * tf);
            }
        }
    }
    (tk, uu, vv)
}

/// Fill a weather grid from a sinusoidal field (resolution tests).
pub fn grid_from_sinusoidal(
    t0_k: f64,
    amp_t: f64,
    u0: f64,
    amp_u: f64,
    v0: f64,
    amp_v: f64,
    wl_x: f64,
    wl_y: f64,
    period: f64,
    phase: f64,
    origin_x: f64,
    origin_y: f64,
    spacing: f64,
    width: u32,
    height: u32,
    times: &[i64],
) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let nxy = (width * height) as usize;
    let mut tk = Vec::with_capacity(nxy * times.len());
    let mut uu = Vec::with_capacity(nxy * times.len());
    let mut vv = Vec::with_capacity(nxy * times.len());
    for &t in times {
        let st = (std::f64::consts::TAU * (t as f64) / period + phase).sin();
        for j in 0..height {
            for ii in 0..width {
                let x = origin_x + spacing * ii as f64;
                let y = origin_y + spacing * j as f64;
                let sx = (std::f64::consts::TAU * x / wl_x).sin();
                let sy = (std::f64::consts::TAU * y / wl_y).sin();
                let wave = sx * sy * st;
                tk.push(t0_k + amp_t * wave);
                uu.push(u0 + amp_u * wave);
                vv.push(v0 + amp_v * wave);
            }
        }
    }
    (tk, uu, vv)
}
