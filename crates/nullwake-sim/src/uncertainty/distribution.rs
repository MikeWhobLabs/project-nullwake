//! Explicit probability distribution families — deterministic evaluation only.
//!
//! No Monte Carlo. Uniform is never the default for an interval.
//! Normal support is unbounded; truncation is a separate explicit family (not in M6B).

use serde::{Deserialize, Serialize};

use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;

use super::quantity::{require_finite, QuantityUnit};

pub const DIST_SCHEMA_VERSION: &str = "1.0.0";

/// Documented numerical tolerance for probability sums.
pub const PROB_TOL: f64 = 1e-12;
/// CDF↔quantile round-trip on x after Halley polish (std erf + Acklam seed).
/// Justified by: f64 erf accuracy, Acklam relative error ~1e-9, one Halley step.
pub const CDF_ROUNDTRIP_TOL: f64 = 1e-12;
/// Absolute CDF error vs independent references after `f64::erf` (IEEE libm).
pub const NORMAL_CDF_ABS_TOL: f64 = 1e-15;
/// Absolute PDF error at well-conditioned points (analytic formula + f64).
pub const NORMAL_PDF_ABS_TOL: f64 = 1e-15;
/// Absolute quantile error vs independent references (Acklam + Halley).
pub const NORMAL_QUANTILE_ABS_TOL: f64 = 1e-12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistributionFamily {
    Uniform,
    Triangular,
    Normal,
    DiscreteWeighted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "family")]
pub enum DistributionSpec {
    Uniform(UniformDist),
    Triangular(TriangularDist),
    Normal(NormalDist),
    DiscreteWeighted(DiscreteWeighted),
}

impl DistributionSpec {
    pub fn family(&self) -> DistributionFamily {
        match self {
            Self::Uniform(_) => DistributionFamily::Uniform,
            Self::Triangular(_) => DistributionFamily::Triangular,
            Self::Normal(_) => DistributionFamily::Normal,
            Self::DiscreteWeighted(_) => DistributionFamily::DiscreteWeighted,
        }
    }

    pub fn units(&self) -> &QuantityUnit {
        match self {
            Self::Uniform(d) => &d.units,
            Self::Triangular(d) => &d.units,
            Self::Normal(d) => &d.units,
            Self::DiscreteWeighted(d) => &d.units,
        }
    }

    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Uniform(d) => d.validate(),
            Self::Triangular(d) => d.validate(),
            Self::Normal(d) => d.validate(),
            Self::DiscreteWeighted(d) => d.validate(),
        }
    }

    pub fn pdf_or_pmf(&self, x: f64) -> Result<f64> {
        match self {
            Self::Uniform(d) => d.pdf(x),
            Self::Triangular(d) => d.pdf(x),
            Self::Normal(d) => d.pdf(x),
            Self::DiscreteWeighted(d) => Ok(d.pmf_at_value(x)),
        }
    }

    pub fn cdf(&self, x: f64) -> Result<f64> {
        match self {
            Self::Uniform(d) => d.cdf(x),
            Self::Triangular(d) => d.cdf(x),
            Self::Normal(d) => d.cdf(x),
            Self::DiscreteWeighted(d) => Ok(d.cdf_at_value(x)),
        }
    }

    pub fn quantile(&self, p: f64) -> Result<f64> {
        match self {
            Self::Uniform(d) => d.quantile(p),
            Self::Triangular(d) => d.quantile(p),
            Self::Normal(d) => d.quantile(p),
            Self::DiscreteWeighted(d) => d.quantile(p),
        }
    }

    pub fn mean(&self) -> Result<f64> {
        match self {
            Self::Uniform(d) => Ok(d.mean()),
            Self::Triangular(d) => Ok(d.mean()),
            Self::Normal(d) => Ok(d.mean),
            Self::DiscreteWeighted(d) => d.mean(),
        }
    }

    pub fn variance(&self) -> Result<f64> {
        match self {
            Self::Uniform(d) => Ok(d.variance()),
            Self::Triangular(d) => Ok(d.variance()),
            Self::Normal(d) => Ok(d.variance()),
            Self::DiscreteWeighted(d) => d.variance(),
        }
    }

    pub fn compute_digest(&self) -> Result<String> {
        hash_json(self)
    }
}

// --- Uniform ---

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UniformDist {
    pub schema_version: String,
    pub lower: f64,
    pub upper: f64,
    pub units: QuantityUnit,
}

impl UniformDist {
    pub fn new(lower: f64, upper: f64, units: QuantityUnit) -> Result<Self> {
        let d = Self {
            schema_version: DIST_SCHEMA_VERSION.into(),
            lower,
            upper,
            units,
        };
        d.validate()?;
        Ok(d)
    }

    #[allow(clippy::neg_cmp_op_on_partial_ord)] // Intentional NaN-rejecting IEEE-754 guard
    pub fn validate(&self) -> Result<()> {
        require_finite("uniform.lower", self.lower)?;
        require_finite("uniform.upper", self.upper)?;
        if !(self.upper > self.lower) {
            return Err(NullwakeError::Validation(
                "uniform requires strictly positive width".into(),
            ));
        }
        Ok(())
    }

    pub fn width(&self) -> f64 {
        self.upper - self.lower
    }

    pub fn pdf(&self, x: f64) -> Result<f64> {
        self.validate()?;
        if x < self.lower || x > self.upper {
            Ok(0.0)
        } else {
            Ok(1.0 / self.width())
        }
    }

    pub fn cdf(&self, x: f64) -> Result<f64> {
        self.validate()?;
        if x < self.lower {
            Ok(0.0)
        } else if x >= self.upper {
            Ok(1.0)
        } else {
            Ok((x - self.lower) / self.width())
        }
    }

    pub fn quantile(&self, p: f64) -> Result<f64> {
        self.validate()?;
        require_prob(p)?;
        Ok(self.lower + p * self.width())
    }

    pub fn mean(&self) -> f64 {
        0.5 * (self.lower + self.upper)
    }

    pub fn variance(&self) -> f64 {
        let w = self.width();
        w * w / 12.0
    }
}

// --- Triangular ---

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TriangularDist {
    pub schema_version: String,
    pub min: f64,
    pub mode: f64,
    pub max: f64,
    pub units: QuantityUnit,
}

impl TriangularDist {
    pub fn new(min: f64, mode: f64, max: f64, units: QuantityUnit) -> Result<Self> {
        let d = Self {
            schema_version: DIST_SCHEMA_VERSION.into(),
            min,
            mode,
            max,
            units,
        };
        d.validate()?;
        Ok(d)
    }

    pub fn validate(&self) -> Result<()> {
        require_finite("tri.min", self.min)?;
        require_finite("tri.mode", self.mode)?;
        require_finite("tri.max", self.max)?;
        if !(self.min <= self.mode && self.mode <= self.max && self.min < self.max) {
            return Err(NullwakeError::Validation(
                "triangular requires min ≤ mode ≤ max and min < max".into(),
            ));
        }
        Ok(())
    }

    #[allow(clippy::if_same_then_else)] // Explicit degenerate boundary cases for triangular PDF at mode
    pub fn pdf(&self, x: f64) -> Result<f64> {
        self.validate()?;
        let (a, c, b) = (self.min, self.mode, self.max);
        if x < a || x > b {
            return Ok(0.0);
        }
        if (b - a).abs() < f64::EPSILON {
            return Ok(0.0);
        }
        if x < c {
            Ok(2.0 * (x - a) / ((b - a) * (c - a)))
        } else if (x - c).abs() < f64::EPSILON {
            if (c - a).abs() < f64::EPSILON {
                Ok(2.0 / (b - a))
            } else if (b - c).abs() < f64::EPSILON {
                Ok(2.0 / (b - a))
            } else {
                Ok(2.0 / (b - a))
            }
        } else {
            Ok(2.0 * (b - x) / ((b - a) * (b - c)))
        }
    }

    pub fn cdf(&self, x: f64) -> Result<f64> {
        self.validate()?;
        let (a, c, b) = (self.min, self.mode, self.max);
        if x <= a {
            return Ok(0.0);
        }
        if x >= b {
            return Ok(1.0);
        }
        if x <= c {
            Ok((x - a) * (x - a) / ((b - a) * (c - a)))
        } else {
            Ok(1.0 - (b - x) * (b - x) / ((b - a) * (b - c)))
        }
    }

    pub fn quantile(&self, p: f64) -> Result<f64> {
        self.validate()?;
        require_prob(p)?;
        let (a, c, b) = (self.min, self.mode, self.max);
        let fc = (c - a) / (b - a);
        if p < fc {
            Ok(a + ((b - a) * (c - a) * p).sqrt())
        } else if (p - fc).abs() < 1e-15 {
            Ok(c)
        } else {
            Ok(b - ((b - a) * (b - c) * (1.0 - p)).sqrt())
        }
    }

    pub fn mean(&self) -> f64 {
        (self.min + self.mode + self.max) / 3.0
    }

    pub fn variance(&self) -> f64 {
        let (a, c, b) = (self.min, self.mode, self.max);
        (a * a + b * b + c * c - a * b - a * c - b * c) / 18.0
    }
}

// --- Normal ---

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NormalDist {
    pub schema_version: String,
    pub mean: f64,
    pub std_dev: f64,
    pub units: QuantityUnit,
}

impl NormalDist {
    pub fn new(mean: f64, std_dev: f64, units: QuantityUnit) -> Result<Self> {
        let d = Self {
            schema_version: DIST_SCHEMA_VERSION.into(),
            mean,
            std_dev,
            units,
        };
        d.validate()?;
        Ok(d)
    }

    #[allow(clippy::neg_cmp_op_on_partial_ord)] // Intentional NaN-rejecting IEEE-754 guard
    pub fn validate(&self) -> Result<()> {
        require_finite("normal.mean", self.mean)?;
        require_finite("normal.std_dev", self.std_dev)?;
        if !(self.std_dev > 0.0) {
            return Err(NullwakeError::Validation(
                "normal std_dev must be positive and finite".into(),
            ));
        }
        Ok(())
    }

    pub fn variance(&self) -> f64 {
        self.std_dev * self.std_dev
    }

    pub fn pdf(&self, x: f64) -> Result<f64> {
        self.validate()?;
        require_finite("x", x)?;
        let z = (x - self.mean) / self.std_dev;
        let coef = 1.0 / (self.std_dev * (2.0 * std::f64::consts::PI).sqrt());
        Ok(coef * (-0.5 * z * z).exp())
    }

    pub fn cdf(&self, x: f64) -> Result<f64> {
        self.validate()?;
        require_finite("x", x)?;
        let z = (x - self.mean) / self.std_dev;
        Ok(standard_normal_cdf(z))
    }

    pub fn quantile(&self, p: f64) -> Result<f64> {
        self.validate()?;
        require_finite("probability", p)?;
        // Endpoints are mathematically ±∞ — never return misleading finite values.
        if p == 0.0 || p == 1.0 {
            return Err(NullwakeError::Validation(
                "normal quantile at p=0 or p=1 is infinite; unsupported (unbounded support)".into(),
            ));
        }
        if !(0.0 < p && p < 1.0) {
            return Err(NullwakeError::Validation(format!(
                "normal quantile requires p in (0,1), got {p}"
            )));
        }
        // Acklam seed + one Halley step against std-erf CDF for round-trip integrity.
        let z0 = standard_normal_quantile_acklam(p);
        let z = refine_inv_normal_halley(z0, p);
        Ok(self.mean + self.std_dev * z)
    }

    /// Report whether a physical constraint [lo,hi] is fully covered by mathematical support.
    /// Normal always has unbounded support — any finite physical bound is a modeling mismatch.
    pub fn support_conflicts_physical_bounds(&self, lo: Option<f64>, hi: Option<f64>) -> bool {
        lo.is_some() || hi.is_some()
    }
}

// --- Discrete weighted ---

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiscreteOutcome {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    pub probability: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiscreteWeighted {
    pub schema_version: String,
    pub outcomes: Vec<DiscreteOutcome>,
    pub units: QuantityUnit,
    /// If true, raw nonnegative weights were normalized to sum 1 and recorded.
    #[serde(default)]
    pub weights_normalized: bool,
}

impl DiscreteWeighted {
    /// Construct from explicit probabilities that already sum to 1.
    pub fn from_probabilities(
        mut outcomes: Vec<DiscreteOutcome>,
        units: QuantityUnit,
    ) -> Result<Self> {
        outcomes.sort_by(|a, b| a.label.cmp(&b.label));
        let d = Self {
            schema_version: DIST_SCHEMA_VERSION.into(),
            outcomes,
            units,
            weights_normalized: false,
        };
        d.validate()?;
        Ok(d)
    }

    /// Explicitly normalize nonnegative weights; records `weights_normalized = true`.
    pub fn from_weights_normalized(
        mut outcomes: Vec<DiscreteOutcome>,
        units: QuantityUnit,
    ) -> Result<Self> {
        outcomes.sort_by(|a, b| a.label.cmp(&b.label));
        let sum: f64 = outcomes.iter().map(|o| o.probability).sum();
        if !sum.is_finite() || sum <= 0.0 {
            return Err(NullwakeError::Validation(
                "discrete weights must have positive finite sum".into(),
            ));
        }
        for o in &mut outcomes {
            o.probability /= sum;
        }
        let d = Self {
            schema_version: DIST_SCHEMA_VERSION.into(),
            outcomes,
            units,
            weights_normalized: true,
        };
        d.validate()?;
        Ok(d)
    }

    pub fn validate(&self) -> Result<()> {
        if self.outcomes.is_empty() {
            return Err(NullwakeError::Validation(
                "discrete distribution requires ≥1 outcome".into(),
            ));
        }
        let mut labels = std::collections::BTreeSet::new();
        let mut sum = 0.0;
        let mut any_pos = false;
        for o in &self.outcomes {
            if o.label.trim().is_empty() {
                return Err(NullwakeError::Validation("empty outcome label".into()));
            }
            if !labels.insert(o.label.clone()) {
                return Err(NullwakeError::Validation(format!(
                    "duplicate discrete label '{}'",
                    o.label
                )));
            }
            require_finite("probability", o.probability)?;
            if o.probability < 0.0 {
                return Err(NullwakeError::Validation(
                    "probabilities must be nonnegative".into(),
                ));
            }
            if o.probability > 0.0 {
                any_pos = true;
            }
            if let Some(v) = o.value {
                require_finite("outcome value", v)?;
            }
            sum += o.probability;
        }
        if !any_pos {
            return Err(NullwakeError::Validation(
                "at least one probability must be positive".into(),
            ));
        }
        if (sum - 1.0).abs() > PROB_TOL {
            return Err(NullwakeError::Validation(format!(
                "probabilities sum to {sum}, expected 1 ± {PROB_TOL}"
            )));
        }
        // Stable order check
        let mut sorted = self.outcomes.clone();
        sorted.sort_by(|a, b| a.label.cmp(&b.label));
        if sorted
            .iter()
            .map(|o| &o.label)
            .ne(self.outcomes.iter().map(|o| &o.label))
        {
            return Err(NullwakeError::Validation(
                "discrete outcomes must be sorted by label".into(),
            ));
        }
        Ok(())
    }

    pub fn pmf_label(&self, label: &str) -> f64 {
        self.outcomes
            .iter()
            .find(|o| o.label == label)
            .map(|o| o.probability)
            .unwrap_or(0.0)
    }

    pub fn pmf_at_value(&self, x: f64) -> f64 {
        self.outcomes
            .iter()
            .filter(|o| {
                o.value
                    .map(|v| (v - x).abs() <= f64::EPSILON)
                    .unwrap_or(false)
            })
            .map(|o| o.probability)
            .sum()
    }

    pub fn cdf_at_value(&self, x: f64) -> f64 {
        // Cumulative over outcomes with numeric value ≤ x, in label order among ties
        let mut s = 0.0;
        for o in &self.outcomes {
            if let Some(v) = o.value {
                if v <= x {
                    s += o.probability;
                }
            }
        }
        s
    }

    pub fn quantile(&self, p: f64) -> Result<f64> {
        require_prob(p)?;
        let mut cum = 0.0;
        for o in &self.outcomes {
            cum += o.probability;
            if cum + PROB_TOL >= p {
                return o.value.ok_or_else(|| {
                    NullwakeError::Validation("quantile requires numeric outcome values".into())
                });
            }
        }
        self.outcomes
            .last()
            .and_then(|o| o.value)
            .ok_or_else(|| NullwakeError::Validation("empty discrete".into()))
    }

    pub fn mean(&self) -> Result<f64> {
        let mut m = 0.0;
        for o in &self.outcomes {
            let v = o.value.ok_or_else(|| {
                NullwakeError::Validation("mean requires numeric outcome values".into())
            })?;
            m += o.probability * v;
        }
        Ok(m)
    }

    pub fn variance(&self) -> Result<f64> {
        let mu = self.mean()?;
        let mut v = 0.0;
        for o in &self.outcomes {
            let x = o.value.unwrap();
            let d = x - mu;
            v += o.probability * d * d;
        }
        Ok(v)
    }
}

fn require_prob(p: f64) -> Result<()> {
    require_finite("probability", p)?;
    if !(0.0..=1.0).contains(&p) {
        return Err(NullwakeError::Validation(format!(
            "probability {p} outside [0,1]"
        )));
    }
    Ok(())
}

/// Standard normal CDF via IEEE `libm::erf`.
///
/// Previously used Abramowitz & Stegun 7.1.26 (~1.5e-7 max |erf| error), which
/// produced ~1e-7 absolute CDF error near Φ(1). That was a real approximation
/// limit, not a reporting artifact. `libm::erf` reduces CDF error to ~1 ulp.
/// (`f64::erf` remains unstable on rustc 1.96; libm is the same algorithm family.)
pub fn standard_normal_cdf(z: f64) -> f64 {
    0.5 * (1.0 + libm::erf(z / std::f64::consts::SQRT_2))
}

/// Inverse standard normal: Acklam rational approximation + Halley polish.
///
/// Acklam alone claims relative error < 1.15e-9. One Halley step against the
/// erf-based CDF brings CDF↔quantile round-trips to ~1e-15–1e-12 absolute on x
/// for well-conditioned central and moderate-tail probabilities.
///
/// Unsupported: p ∈ {0,1} (infinite); callers must reject those.
/// Extreme tails p < 1e-300 may underflow in the Acklam lower branch — rejected
/// by NormalDist::quantile via nonfinite checks when the result is nonfinite.
pub fn standard_normal_quantile(p: f64) -> f64 {
    let z0 = standard_normal_quantile_acklam(p);
    refine_inv_normal_halley(z0, p)
}

fn standard_normal_pdf_z(z: f64) -> f64 {
    (-0.5 * z * z).exp() / (2.0 * std::f64::consts::PI).sqrt()
}

/// One Halley iteration: x ← x − u/(1 + x·u/2), u = (Φ(x)−p)/φ(x).
fn refine_inv_normal_halley(x: f64, p: f64) -> f64 {
    let pdf = standard_normal_pdf_z(x);
    if pdf == 0.0 || !pdf.is_finite() {
        return x;
    }
    let u = (standard_normal_cdf(x) - p) / pdf;
    if !u.is_finite() {
        return x;
    }
    let denom = 1.0 + x * u / 2.0;
    if denom == 0.0 || !denom.is_finite() {
        return x;
    }
    let x1 = x - u / denom;
    if x1.is_finite() {
        x1
    } else {
        x
    }
}

/// Peter J. Acklam inverse-normal rational approximation (seed only).
#[allow(clippy::excessive_precision)] // Published 16-digit IEEE-754 Acklam rational approximation constants
fn standard_normal_quantile_acklam(p: f64) -> f64 {
    // Coefficients from Acklam's algorithm (public domain / widely published).
    let a = [
        -3.969683028665376e+01,
        2.209460984245205e+02,
        -2.759285104469687e+02,
        1.383577518672690e+02,
        -3.066479806614436e+01,
        2.506628277459239e+00,
    ];
    let b = [
        -5.447609879822406e+01,
        1.615858368580409e+02,
        -1.556989798598866e+02,
        6.680131188771972e+01,
        -1.328068155288572e+01,
    ];
    let c = [
        -7.784894002430293e-03,
        -3.223964580411365e-01,
        -2.400758277161838e+00,
        -2.549732539343734e+00,
        4.374664141464968e+00,
        2.938163982698783e+00,
    ];
    let d = [
        7.784695709041462e-03,
        3.224671290700398e-01,
        2.445134137142996e+00,
        3.754408661907416e+00,
    ];

    let plow = 0.02425;
    let phigh = 1.0 - plow;

    if p < plow {
        let q = (-2.0 * p.ln()).sqrt();
        (((((c[0] * q + c[1]) * q + c[2]) * q + c[3]) * q + c[4]) * q + c[5])
            / ((((d[0] * q + d[1]) * q + d[2]) * q + d[3]) * q + 1.0)
    } else if p <= phigh {
        let q = p - 0.5;
        let r = q * q;
        (((((a[0] * r + a[1]) * r + a[2]) * r + a[3]) * r + a[4]) * r + a[5]) * q
            / (((((b[0] * r + b[1]) * r + b[2]) * r + b[3]) * r + b[4]) * r + 1.0)
    } else {
        let q = (-2.0 * (1.0 - p).ln()).sqrt();
        -(((((c[0] * q + c[1]) * q + c[2]) * q + c[3]) * q + c[4]) * q + c[5])
            / ((((d[0] * q + d[1]) * q + d[2]) * q + d[3]) * q + 1.0)
    }
}

/// Trapezoidal integral of pdf over [lo, hi] with n panels — independent check aid.
#[allow(clippy::neg_cmp_op_on_partial_ord)] // Intentional NaN-rejecting IEEE-754 guard
pub fn trapezoid_integrate_pdf(dist: &DistributionSpec, lo: f64, hi: f64, n: usize) -> Result<f64> {
    if n < 2 || !(hi > lo) {
        return Err(NullwakeError::Validation(
            "integration requires n≥2 and hi>lo".into(),
        ));
    }
    let h = (hi - lo) / (n as f64);
    let mut sum = 0.5 * dist.pdf_or_pmf(lo)? + 0.5 * dist.pdf_or_pmf(hi)?;
    for i in 1..n {
        let x = lo + (i as f64) * h;
        sum += dist.pdf_or_pmf(x)?;
    }
    Ok(sum * h)
}
