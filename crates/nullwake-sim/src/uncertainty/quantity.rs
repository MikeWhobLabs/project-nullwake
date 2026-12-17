//! Units and dimensions for uncertain quantities.
//!
//! Absolute temperature conversions use an offset (not pure multiply).
//! Temperature differences are a distinct kind from absolute temperatures.
//! Electric potential uses SI volt — never dimensionless `"V"`.
//! Variance and density units use `scale_power` (+2 / −1) so numeric transforms
//! cannot silently drop dimensional semantics.

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::units::Kelvin;

/// Physical dimension for compatibility checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dimension {
    Time,
    Length,
    AbsoluteTemperature,
    TemperatureDifference,
    Speed,
    Mass,
    /// Derived SI: electric potential (V = kg·m²·s⁻³·A⁻¹).
    ElectricPotential,
    Dimensionless,
}

/// Concrete unit kind within a dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitKind {
    Second,
    Metre,
    Kelvin,
    CelsiusAbsolute,
    /// Temperature *difference* in kelvin (identical scale to °C difference).
    KelvinDifference,
    /// Temperature difference in Celsius degrees (same magnitude as KelvinDifference).
    CelsiusDifference,
    MetrePerSecond,
    Kilogram,
    /// SI volt (electric potential).
    Volt,
    Dimensionless,
}

impl UnitKind {
    pub fn dimension(self) -> Dimension {
        match self {
            Self::Second => Dimension::Time,
            Self::Metre => Dimension::Length,
            Self::Kelvin | Self::CelsiusAbsolute => Dimension::AbsoluteTemperature,
            Self::KelvinDifference | Self::CelsiusDifference => Dimension::TemperatureDifference,
            Self::MetrePerSecond => Dimension::Speed,
            Self::Kilogram => Dimension::Mass,
            Self::Volt => Dimension::ElectricPotential,
            Self::Dimensionless => Dimension::Dimensionless,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Second => "s",
            Self::Metre => "m",
            Self::Kelvin => "K",
            Self::CelsiusAbsolute => "degC_abs",
            Self::KelvinDifference => "K_diff",
            Self::CelsiusDifference => "degC_diff",
            Self::MetrePerSecond => "m/s",
            Self::Kilogram => "kg",
            Self::Volt => "V",
            Self::Dimensionless => "1",
        }
    }
}

/// Quantity unit metadata attached to uncertain values.
///
/// `scale_power` encodes derived powers of the base unit:
/// - `0` — the quantity itself
/// - `2` — variance (squared units)
/// - `-1` — density (inverse units)
///
/// Compatibility requires matching dimension **and** scale_power, so a length
/// variance is not silently treated as a length.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuantityUnit {
    pub kind: UnitKind,
    /// Power of the base unit: 0 = quantity, 2 = variance, -1 = density.
    #[serde(default, skip_serializing_if = "is_scale_power_zero")]
    pub scale_power: i8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declaration: Option<String>,
}

impl QuantityUnit {
    pub fn new(kind: UnitKind) -> Self {
        Self {
            kind,
            scale_power: 0,
            declaration: None,
        }
    }

    pub fn dimensionless(declaration: impl Into<String>) -> Self {
        Self {
            kind: UnitKind::Dimensionless,
            scale_power: 0,
            declaration: Some(declaration.into()),
        }
    }

    /// Probability / probability mass — always dimensionless, scale_power 0.
    pub fn probability() -> Self {
        Self {
            kind: UnitKind::Dimensionless,
            scale_power: 0,
            declaration: Some("probability".into()),
        }
    }

    pub fn dimension(&self) -> Dimension {
        self.kind.dimension()
    }

    pub fn compatible_with(&self, other: &Self) -> bool {
        self.dimension() == other.dimension() && self.scale_power == other.scale_power
    }

    pub fn require_compatible(&self, other: &Self) -> Result<()> {
        if self.compatible_with(other) {
            Ok(())
        } else {
            Err(NullwakeError::Validation(format!(
                "incompatible units: {:?} (power {}) vs {:?} (power {})",
                self.kind, self.scale_power, other.kind, other.scale_power
            )))
        }
    }

    /// Convert a scalar value from this unit to `target`.
    /// Absolute Celsius↔Kelvin uses offset; temperature differences share scale.
    pub fn convert_value_to(&self, value: f64, target: &Self) -> Result<f64> {
        if !value.is_finite() {
            return Err(NullwakeError::Validation(
                "nonfinite value rejected for unit conversion".into(),
            ));
        }
        self.require_compatible(target)?;
        if self.kind == target.kind {
            return Ok(value);
        }
        // Powered units: only convert when power is 0 (base quantity).
        // Squared / inverse conversions of absolute temperature are undefined here.
        if self.scale_power != 0 {
            return Err(NullwakeError::Validation(format!(
                "no conversion for scale_power={} from {:?} to {:?}",
                self.scale_power, self.kind, target.kind
            )));
        }
        match (self.kind, target.kind) {
            (UnitKind::CelsiusAbsolute, UnitKind::Kelvin) => {
                Ok(Kelvin::from_celsius(value).value())
            }
            (UnitKind::Kelvin, UnitKind::CelsiusAbsolute) => Ok(Kelvin(value).to_celsius()),
            // Temperature *differences* share the same scale (°C and K intervals).
            (UnitKind::KelvinDifference, UnitKind::CelsiusDifference)
            | (UnitKind::CelsiusDifference, UnitKind::KelvinDifference)
            | (UnitKind::KelvinDifference, UnitKind::KelvinDifference)
            | (UnitKind::CelsiusDifference, UnitKind::CelsiusDifference) => Ok(value),
            _ => Err(NullwakeError::Validation(format!(
                "no conversion defined from {:?} to {:?}",
                self.kind, target.kind
            ))),
        }
    }

    /// Unit of the variance of a quantity in `self` (squared dimension).
    /// Probabilities remain dimensionless — do not square them via this helper.
    pub fn variance_unit(&self) -> Result<Self> {
        if self.kind == UnitKind::Dimensionless
            && self
                .declaration
                .as_deref()
                .is_some_and(|d| d.contains("probability"))
        {
            return Err(NullwakeError::Validation(
                "probability units must remain dimensionless; do not form a variance unit from them via this helper"
                    .into(),
            ));
        }
        if self.scale_power != 0 {
            return Err(NullwakeError::Validation(
                "variance_unit requires a base quantity (scale_power=0)".into(),
            ));
        }
        Ok(Self {
            kind: self.kind,
            scale_power: 2,
            declaration: Some(format!("{}^2", self.kind.label())),
        })
    }

    /// Density unit (inverse of the quantity unit).
    pub fn density_unit(&self) -> Result<Self> {
        if self.scale_power != 0 {
            return Err(NullwakeError::Validation(
                "density_unit requires a base quantity (scale_power=0)".into(),
            ));
        }
        Ok(Self {
            kind: self.kind,
            scale_power: -1,
            declaration: Some(format!("1/{}", self.kind.label())),
        })
    }

    /// Standard deviation carries the same units as the underlying quantity.
    pub fn std_dev_unit(&self) -> Self {
        self.clone()
    }
}

fn is_scale_power_zero(p: &i8) -> bool {
    *p == 0
}

pub fn require_finite(name: &str, v: f64) -> Result<()> {
    if v.is_finite() {
        Ok(())
    } else {
        Err(NullwakeError::Validation(format!(
            "{name} must be finite, got {v}"
        )))
    }
}
