//! Spatial uncertainty for evidence.
//!
//! Do not silently transform historical geographical coordinates into
//! Nullwake's local Cartesian system.
//! Do not treat an approximate witness-reported location as a precise measurement.

use serde::{Deserialize, Serialize};

/// Coordinate reference system metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoordinateRef {
    /// WGS84 geographic degrees (documentary; not auto-projected).
    Wgs84Degrees,
    /// Nullwake local Cartesian metres (simulation frame).
    NullwakeLocalMetres,
    /// Named CRS or documentary label without conversion.
    Named { name: String },
    /// Unspecified / unknown CRS.
    Unspecified,
}

/// Structured spatial uncertainty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum LocationQualifier {
    Exact {
        x: f64,
        y: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        z: Option<f64>,
        crs: CoordinateRef,
        units: String,
    },
    BoundedRegion {
        min_x: f64,
        max_x: f64,
        min_y: f64,
        max_y: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_z: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_z: Option<f64>,
        crs: CoordinateRef,
        units: String,
    },
    Approximate {
        description: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nominal: Option<Box<LocationQualifier>>,
    },
    NamedUnresolved {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
    Unknown {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
    },
}

impl LocationQualifier {
    pub fn validate(&self) -> crate::error::Result<()> {
        match self {
            Self::Exact { units, .. } => {
                if units.trim().is_empty() {
                    return Err(crate::error::NullwakeError::Validation(
                        "location units must be non-empty when coordinates are stated".into(),
                    ));
                }
                Ok(())
            }
            Self::BoundedRegion {
                min_x,
                max_x,
                min_y,
                max_y,
                min_z,
                max_z,
                units,
                ..
            } => {
                if units.trim().is_empty() {
                    return Err(crate::error::NullwakeError::Validation(
                        "location units must be non-empty when coordinates are stated".into(),
                    ));
                }
                if max_x < min_x || max_y < min_y {
                    return Err(crate::error::NullwakeError::Validation(
                        "location bounded region max precedes min".into(),
                    ));
                }
                if let (Some(lo), Some(hi)) = (min_z, max_z) {
                    if hi < lo {
                        return Err(crate::error::NullwakeError::Validation(
                            "location z max precedes min".into(),
                        ));
                    }
                }
                Ok(())
            }
            Self::Approximate { nominal, .. } => {
                if let Some(n) = nominal {
                    n.validate()?;
                }
                Ok(())
            }
            Self::NamedUnresolved { .. } | Self::Unknown { .. } => Ok(()),
        }
    }
}
