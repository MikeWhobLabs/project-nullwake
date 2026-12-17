//! Local Cartesian coordinate reference for Nullwake (M5A).
//!
//! Internal movement and terrain sampling use this frame — not geographic
//! lat/lon. Optional geographic metadata is descriptive only; conversion is
//! not implemented.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};

pub const COORD_REF_SCHEMA_VERSION: &str = "1.0.0";
pub const LOCAL_CARTESIAN_ID: &str = "nullwake_local_cartesian_v1";

/// Versioned coordinate-system definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoordinateReference {
    pub schema_version: String,
    pub coordinate_system_id: String,
    /// +x direction (metres).
    pub x_axis: AxisDefinition,
    /// +y direction (metres).
    pub y_axis: AxisDefinition,
    /// +z direction (metres).
    pub z_axis: AxisDefinition,
    pub handedness: Handedness,
    pub linear_unit: String,
    pub vertical_unit: String,
    pub local_origin: LocalOrigin,
    /// Descriptive only — does **not** enable geographic conversion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geographic_reference: Option<GeographicReferenceMeta>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxisDefinition {
    pub name: String,
    pub direction: String,
    pub unit: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Handedness {
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalOrigin {
    pub x_m: f64,
    pub y_m: f64,
    pub z_m: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// External geographic metadata. Presence does not imply projection support.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeographicReferenceMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epsg_code: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Always false in M5A — conversion is not implemented.
    pub conversion_implemented: bool,
}

impl CoordinateReference {
    /// Default local frame: +x east, +y north, +z up, origin at (0,0,0).
    pub fn local_cartesian_default() -> Self {
        Self {
            schema_version: COORD_REF_SCHEMA_VERSION.into(),
            coordinate_system_id: LOCAL_CARTESIAN_ID.into(),
            x_axis: AxisDefinition {
                name: "x".into(),
                direction: "east".into(),
                unit: "metre".into(),
            },
            y_axis: AxisDefinition {
                name: "y".into(),
                direction: "north".into(),
                unit: "metre".into(),
            },
            z_axis: AxisDefinition {
                name: "z".into(),
                direction: "up".into(),
                unit: "metre".into(),
            },
            handedness: Handedness::Right,
            linear_unit: "metre".into(),
            vertical_unit: "metre".into(),
            local_origin: LocalOrigin {
                x_m: 0.0,
                y_m: 0.0,
                z_m: 0.0,
                notes: Some("Local simulation origin; not a geodetic point.".into()),
            },
            geographic_reference: None,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema_version != COORD_REF_SCHEMA_VERSION {
            return Err(NullwakeError::Validation(format!(
                "unsupported coordinate_reference schema_version '{}'; expected '{}'",
                self.schema_version, COORD_REF_SCHEMA_VERSION
            )));
        }
        if self.coordinate_system_id != LOCAL_CARTESIAN_ID {
            return Err(NullwakeError::Validation(format!(
                "unsupported coordinate_system_id '{}'; expected '{}'",
                self.coordinate_system_id, LOCAL_CARTESIAN_ID
            )));
        }
        if self.linear_unit != "metre" || self.vertical_unit != "metre" {
            return Err(NullwakeError::Validation(
                "coordinate reference units must be metre".into(),
            ));
        }
        for v in [
            self.local_origin.x_m,
            self.local_origin.y_m,
            self.local_origin.z_m,
        ] {
            if !v.is_finite() {
                return Err(NullwakeError::Validation(
                    "coordinate reference local_origin must be finite".into(),
                ));
            }
        }
        if let Some(g) = &self.geographic_reference {
            if g.conversion_implemented {
                return Err(NullwakeError::Validation(
                    "geographic conversion is not implemented in M5A; conversion_implemented must be false"
                        .into(),
                ));
            }
        }
        Ok(())
    }
}

/// Distance semantics (M5A documentation helpers — movement still uses planar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistanceKind {
    /// Horizontal planar distance in (x,y). Authoritative for current movement.
    HorizontalPlanar,
    /// Three-dimensional Euclidean distance in (x,y,z).
    Euclidean3d,
    /// Path length along the terrain surface. Not implemented in M5A.
    TerrainSurface,
}
