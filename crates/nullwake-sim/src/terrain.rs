//! Deterministic terrain geometry and sampling (M5A).
//!
//! Synthetic analytical and raster surfaces only. Not measured geography.
//! Policies must not mutate terrain. Movement may follow surfaces via
//! `surface_path` when `movement_mode = terrain_surface` (M5C).

use serde::{Deserialize, Serialize};

use crate::coords::CoordinateReference;
use crate::error::{NullwakeError, Result};
use crate::hashutil::hash_json;
use crate::provenance::Provenance;
use crate::space::{quantize, DomainBounds};
use crate::units::Metres;

pub const TERRAIN_SCHEMA_VERSION: &str = "1.1.0";
pub const TERRAIN_SCHEMA_VERSION_LEGACY: &str = "1.0.0";

/// Provenance category for terrain geometry (distinct from ambient EvidenceClass).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainProvenanceCategory {
    SyntheticAnalytical,
    SyntheticRaster,
    /// Reserved — external DEM import is out of scope for M5A.
    ExternalDataset,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainConfig {
    pub schema_version: String,
    pub kind: TerrainKind,
    pub provenance: Provenance,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinate_reference: Option<CoordinateReference>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TerrainKind {
    /// Legacy uniform elevation grid. Coordinates are local metres, not georeferenced.
    Flat {
        width_cells: u32,
        height_cells: u32,
        cell_size_m: f64,
        elevation_m: f64,
    },
    /// Analytical flat: `z(x,y) = elevation_m`.
    AnalyticalFlat {
        elevation_m: f64,
        min_x_m: f64,
        min_y_m: f64,
        max_x_m: f64,
        max_y_m: f64,
    },
    /// Inclined plane: `z(x,y) = a*x + b*y + c` (metres; a,b dimensionless slopes).
    InclinedPlane {
        a: f64,
        b: f64,
        c: f64,
        min_x_m: f64,
        min_y_m: f64,
        max_x_m: f64,
        max_y_m: f64,
    },
    /// Smooth bowl: `z(x,y) = a*x² + b*y² + c`.
    QuadraticBowl {
        a: f64,
        b: f64,
        #[serde(default)]
        c: f64,
        min_x_m: f64,
        min_y_m: f64,
        max_x_m: f64,
        max_y_m: f64,
    },
    /// Regular node-centered elevation grid with bilinear interpolation.
    RasterGrid {
        origin_x_m: f64,
        origin_y_m: f64,
        spacing_x_m: f64,
        spacing_y_m: f64,
        width_nodes: u32,
        height_nodes: u32,
        /// Row-major, south→north rows, west→east within row. Length = width*height.
        elevations_m: Vec<f64>,
    },
}

/// Extended geometry for non-legacy models. Absent on Flat 1.0.0 state (hash-stable).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TerrainGeometry {
    AnalyticalFlat {
        elevation_m: f64,
        bounds: RectBounds,
    },
    InclinedPlane {
        a: f64,
        b: f64,
        c: f64,
        bounds: RectBounds,
    },
    QuadraticBowl {
        a: f64,
        b: f64,
        c: f64,
        bounds: RectBounds,
    },
    RasterGrid {
        origin_x_m: f64,
        origin_y_m: f64,
        spacing_x_m: f64,
        spacing_y_m: f64,
        width_nodes: u32,
        height_nodes: u32,
        elevations_m: Vec<f64>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RectBounds {
    pub min_x_m: f64,
    pub min_y_m: f64,
    pub max_x_m: f64,
    pub max_y_m: f64,
}

impl RectBounds {
    pub fn validate(&self) -> Result<()> {
        for v in [self.min_x_m, self.min_y_m, self.max_x_m, self.max_y_m] {
            if !v.is_finite() {
                return Err(NullwakeError::Validation(
                    "terrain bounds must be finite".into(),
                ));
            }
        }
        if self.max_x_m <= self.min_x_m || self.max_y_m <= self.min_y_m {
            return Err(NullwakeError::Validation(
                "terrain bounds require max > min on each axis".into(),
            ));
        }
        Ok(())
    }

    pub fn contains(&self, x_m: f64, y_m: f64) -> bool {
        x_m >= self.min_x_m && x_m <= self.max_x_m && y_m >= self.min_y_m && y_m <= self.max_y_m
    }

    pub fn to_domain(&self) -> DomainBounds {
        DomainBounds {
            min_x_m: quantize(self.min_x_m),
            min_y_m: quantize(self.min_y_m),
            max_x_m: quantize(self.max_x_m),
            max_y_m: quantize(self.max_y_m),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainState {
    pub schema_version: String,
    pub width_cells: u32,
    pub height_cells: u32,
    pub cell_size_m: Metres,
    /// Row-major elevations in metres. Length = width * height for legacy Flat.
    pub elevations_m: Vec<f64>,
    pub provenance: Provenance,
    /// Present for M5A models; omitted on legacy Flat to preserve hash stability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry: Option<TerrainGeometry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinate_reference: Option<CoordinateReference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampling_method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance_category: Option<TerrainProvenanceCategory>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerrainSampleErrorKind {
    NonFiniteCoordinate,
    OutOfDomain,
    NonFiniteResult,
    DegenerateGeometry,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainSampleError {
    pub kind: TerrainSampleErrorKind,
    pub message: String,
    pub x_m: f64,
    pub y_m: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainSample {
    pub x_m: f64,
    pub y_m: f64,
    pub elevation_m: f64,
    pub dz_dx: f64,
    pub dz_dy: f64,
    pub gradient_magnitude: f64,
    pub slope_rad: f64,
    pub slope_deg: f64,
    /// Upward unit normal (nx, ny, nz).
    pub normal: [f64; 3],
    pub sampling_method: String,
}

impl TerrainConfig {
    pub fn validate(&self) -> Result<()> {
        let legacy_ok = self.schema_version == TERRAIN_SCHEMA_VERSION_LEGACY
            && matches!(self.kind, TerrainKind::Flat { .. });
        let current_ok = self.schema_version == TERRAIN_SCHEMA_VERSION;
        if !legacy_ok && !current_ok {
            return Err(NullwakeError::Validation(format!(
                "unsupported terrain schema_version '{}' for kind {:?}",
                self.schema_version,
                std::mem::discriminant(&self.kind)
            )));
        }
        if let Some(cref) = &self.coordinate_reference {
            cref.validate()?;
        }
        match &self.kind {
            TerrainKind::Flat {
                width_cells,
                height_cells,
                cell_size_m,
                elevation_m,
            } => {
                if *width_cells == 0 || *height_cells == 0 {
                    return Err(NullwakeError::Validation(
                        "terrain dimensions must be positive".into(),
                    ));
                }
                if !cell_size_m.is_finite() || *cell_size_m <= 0.0 {
                    return Err(NullwakeError::Validation(
                        "cell_size_m must be finite and positive".into(),
                    ));
                }
                if !elevation_m.is_finite() {
                    return Err(NullwakeError::Validation(
                        "elevation_m must be finite".into(),
                    ));
                }
            }
            TerrainKind::AnalyticalFlat {
                elevation_m,
                min_x_m,
                min_y_m,
                max_x_m,
                max_y_m,
            } => {
                if !elevation_m.is_finite() {
                    return Err(NullwakeError::Validation(
                        "elevation_m must be finite".into(),
                    ));
                }
                RectBounds {
                    min_x_m: *min_x_m,
                    min_y_m: *min_y_m,
                    max_x_m: *max_x_m,
                    max_y_m: *max_y_m,
                }
                .validate()?;
            }
            TerrainKind::InclinedPlane {
                a,
                b,
                c,
                min_x_m,
                min_y_m,
                max_x_m,
                max_y_m,
            } => {
                for (name, v) in [("a", a), ("b", b), ("c", c)] {
                    if !v.is_finite() {
                        return Err(NullwakeError::Validation(format!(
                            "inclined plane coefficient {name} must be finite"
                        )));
                    }
                }
                RectBounds {
                    min_x_m: *min_x_m,
                    min_y_m: *min_y_m,
                    max_x_m: *max_x_m,
                    max_y_m: *max_y_m,
                }
                .validate()?;
            }
            TerrainKind::QuadraticBowl {
                a,
                b,
                c,
                min_x_m,
                min_y_m,
                max_x_m,
                max_y_m,
            } => {
                for (name, v) in [("a", a), ("b", b), ("c", c)] {
                    if !v.is_finite() {
                        return Err(NullwakeError::Validation(format!(
                            "quadratic bowl coefficient {name} must be finite"
                        )));
                    }
                }
                RectBounds {
                    min_x_m: *min_x_m,
                    min_y_m: *min_y_m,
                    max_x_m: *max_x_m,
                    max_y_m: *max_y_m,
                }
                .validate()?;
            }
            TerrainKind::RasterGrid {
                origin_x_m,
                origin_y_m,
                spacing_x_m,
                spacing_y_m,
                width_nodes,
                height_nodes,
                elevations_m,
            } => {
                if *width_nodes < 2 || *height_nodes < 2 {
                    return Err(NullwakeError::Validation(
                        "raster grid requires width_nodes >= 2 and height_nodes >= 2".into(),
                    ));
                }
                if !spacing_x_m.is_finite()
                    || !spacing_y_m.is_finite()
                    || *spacing_x_m <= 0.0
                    || *spacing_y_m <= 0.0
                {
                    return Err(NullwakeError::Validation(
                        "raster spacing must be finite and positive".into(),
                    ));
                }
                if !origin_x_m.is_finite() || !origin_y_m.is_finite() {
                    return Err(NullwakeError::Validation(
                        "raster origin must be finite".into(),
                    ));
                }
                let expected = (*width_nodes as usize)
                    .checked_mul(*height_nodes as usize)
                    .ok_or_else(|| NullwakeError::Validation("raster size overflow".into()))?;
                if elevations_m.len() != expected {
                    return Err(NullwakeError::Validation(format!(
                        "raster elevations length {} != width*height ({expected})",
                        elevations_m.len()
                    )));
                }
                if elevations_m.iter().any(|z| !z.is_finite()) {
                    return Err(NullwakeError::Validation(
                        "raster elevations must be finite".into(),
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn instantiate(&self) -> Result<TerrainState> {
        self.validate()?;
        let cref = self
            .coordinate_reference
            .clone()
            .unwrap_or_else(CoordinateReference::local_cartesian_default);

        match &self.kind {
            TerrainKind::Flat {
                width_cells,
                height_cells,
                cell_size_m,
                elevation_m,
            } => {
                let n = (*width_cells as usize)
                    .checked_mul(*height_cells as usize)
                    .ok_or_else(|| NullwakeError::Validation("terrain size overflow".into()))?;
                // Legacy Flat: omit M5A-only fields so hashed TerrainState stays stable.
                Ok(TerrainState {
                    schema_version: TERRAIN_SCHEMA_VERSION_LEGACY.to_string(),
                    width_cells: *width_cells,
                    height_cells: *height_cells,
                    cell_size_m: Metres(*cell_size_m),
                    elevations_m: vec![*elevation_m; n],
                    provenance: self.provenance.clone(),
                    geometry: None,
                    coordinate_reference: None,
                    data_digest: None,
                    sampling_method: None,
                    provenance_category: None,
                })
            }
            TerrainKind::AnalyticalFlat {
                elevation_m,
                min_x_m,
                min_y_m,
                max_x_m,
                max_y_m,
            } => {
                let bounds = RectBounds {
                    min_x_m: *min_x_m,
                    min_y_m: *min_y_m,
                    max_x_m: *max_x_m,
                    max_y_m: *max_y_m,
                };
                let geometry = TerrainGeometry::AnalyticalFlat {
                    elevation_m: *elevation_m,
                    bounds,
                };
                Ok(build_extended_state(
                    self.provenance.clone(),
                    cref,
                    geometry,
                    "analytical_exact",
                    TerrainProvenanceCategory::SyntheticAnalytical,
                )?)
            }
            TerrainKind::InclinedPlane {
                a,
                b,
                c,
                min_x_m,
                min_y_m,
                max_x_m,
                max_y_m,
            } => {
                let bounds = RectBounds {
                    min_x_m: *min_x_m,
                    min_y_m: *min_y_m,
                    max_x_m: *max_x_m,
                    max_y_m: *max_y_m,
                };
                let geometry = TerrainGeometry::InclinedPlane {
                    a: *a,
                    b: *b,
                    c: *c,
                    bounds,
                };
                Ok(build_extended_state(
                    self.provenance.clone(),
                    cref,
                    geometry,
                    "analytical_exact",
                    TerrainProvenanceCategory::SyntheticAnalytical,
                )?)
            }
            TerrainKind::QuadraticBowl {
                a,
                b,
                c,
                min_x_m,
                min_y_m,
                max_x_m,
                max_y_m,
            } => {
                let bounds = RectBounds {
                    min_x_m: *min_x_m,
                    min_y_m: *min_y_m,
                    max_x_m: *max_x_m,
                    max_y_m: *max_y_m,
                };
                let geometry = TerrainGeometry::QuadraticBowl {
                    a: *a,
                    b: *b,
                    c: *c,
                    bounds,
                };
                Ok(build_extended_state(
                    self.provenance.clone(),
                    cref,
                    geometry,
                    "analytical_exact",
                    TerrainProvenanceCategory::SyntheticAnalytical,
                )?)
            }
            TerrainKind::RasterGrid {
                origin_x_m,
                origin_y_m,
                spacing_x_m,
                spacing_y_m,
                width_nodes,
                height_nodes,
                elevations_m,
            } => {
                let geometry = TerrainGeometry::RasterGrid {
                    origin_x_m: *origin_x_m,
                    origin_y_m: *origin_y_m,
                    spacing_x_m: *spacing_x_m,
                    spacing_y_m: *spacing_y_m,
                    width_nodes: *width_nodes,
                    height_nodes: *height_nodes,
                    elevations_m: elevations_m.clone(),
                };
                Ok(build_extended_state(
                    self.provenance.clone(),
                    cref,
                    geometry,
                    "bilinear_cell_local",
                    TerrainProvenanceCategory::SyntheticRaster,
                )?)
            }
        }
    }
}

fn build_extended_state(
    provenance: Provenance,
    coordinate_reference: CoordinateReference,
    geometry: TerrainGeometry,
    sampling_method: &str,
    category: TerrainProvenanceCategory,
) -> Result<TerrainState> {
    let data_digest = hash_json(&geometry)?;
    // Placeholder legacy grid fields (domain driven by geometry).
    Ok(TerrainState {
        schema_version: TERRAIN_SCHEMA_VERSION.to_string(),
        width_cells: 1,
        height_cells: 1,
        cell_size_m: Metres(1.0),
        elevations_m: vec![0.0],
        provenance,
        geometry: Some(geometry),
        coordinate_reference: Some(coordinate_reference),
        data_digest: Some(data_digest),
        sampling_method: Some(sampling_method.into()),
        provenance_category: Some(category),
    })
}

impl TerrainState {
    pub fn elevation_at(&self, x: u32, y: u32) -> Result<f64> {
        if x >= self.width_cells || y >= self.height_cells {
            return Err(NullwakeError::Validation(
                "terrain coordinates out of bounds".into(),
            ));
        }
        let idx = (y as usize) * (self.width_cells as usize) + (x as usize);
        Ok(self.elevations_m[idx])
    }

    pub fn domain_bounds(&self) -> DomainBounds {
        if let Some(g) = &self.geometry {
            return g.domain_bounds();
        }
        DomainBounds {
            min_x_m: 0.0,
            min_y_m: 0.0,
            max_x_m: quantize(self.width_cells as f64 * self.cell_size_m.value()),
            max_y_m: quantize(self.height_cells as f64 * self.cell_size_m.value()),
        }
    }

    /// Deterministic terrain sample at continuous local coordinates.
    pub fn sample(
        &self,
        x_m: f64,
        y_m: f64,
    ) -> std::result::Result<TerrainSample, TerrainSampleError> {
        if !x_m.is_finite() || !y_m.is_finite() {
            return Err(TerrainSampleError {
                kind: TerrainSampleErrorKind::NonFiniteCoordinate,
                message: "sample coordinates must be finite".into(),
                x_m,
                y_m,
            });
        }
        match &self.geometry {
            None => {
                // Legacy flat grid: constant elevation, domain [0,W]x[0,H].
                let bounds = self.domain_bounds();
                if x_m < bounds.min_x_m
                    || x_m > bounds.max_x_m
                    || y_m < bounds.min_y_m
                    || y_m > bounds.max_y_m
                {
                    return Err(out_of_domain(x_m, y_m));
                }
                let z = self.elevations_m.first().copied().unwrap_or(0.0);
                finish_sample(x_m, y_m, z, 0.0, 0.0, "legacy_flat_constant")
            }
            Some(TerrainGeometry::AnalyticalFlat {
                elevation_m,
                bounds,
            }) => {
                if !bounds.contains(x_m, y_m) {
                    return Err(out_of_domain(x_m, y_m));
                }
                finish_sample(x_m, y_m, *elevation_m, 0.0, 0.0, "analytical_exact")
            }
            Some(TerrainGeometry::InclinedPlane { a, b, c, bounds }) => {
                if !bounds.contains(x_m, y_m) {
                    return Err(out_of_domain(x_m, y_m));
                }
                let z = a * x_m + b * y_m + c;
                finish_sample(x_m, y_m, z, *a, *b, "analytical_exact")
            }
            Some(TerrainGeometry::QuadraticBowl { a, b, c, bounds }) => {
                if !bounds.contains(x_m, y_m) {
                    return Err(out_of_domain(x_m, y_m));
                }
                let z = a * x_m * x_m + b * y_m * y_m + c;
                let dz_dx = 2.0 * a * x_m;
                let dz_dy = 2.0 * b * y_m;
                finish_sample(x_m, y_m, z, dz_dx, dz_dy, "analytical_exact")
            }
            Some(TerrainGeometry::RasterGrid {
                origin_x_m,
                origin_y_m,
                spacing_x_m,
                spacing_y_m,
                width_nodes,
                height_nodes,
                elevations_m,
            }) => sample_raster_bilinear(
                x_m,
                y_m,
                *origin_x_m,
                *origin_y_m,
                *spacing_x_m,
                *spacing_y_m,
                *width_nodes,
                *height_nodes,
                elevations_m,
            ),
        }
    }
}

impl TerrainGeometry {
    fn domain_bounds(&self) -> DomainBounds {
        match self {
            TerrainGeometry::AnalyticalFlat { bounds, .. }
            | TerrainGeometry::InclinedPlane { bounds, .. }
            | TerrainGeometry::QuadraticBowl { bounds, .. } => bounds.to_domain(),
            TerrainGeometry::RasterGrid {
                origin_x_m,
                origin_y_m,
                spacing_x_m,
                spacing_y_m,
                width_nodes,
                height_nodes,
                ..
            } => DomainBounds {
                min_x_m: quantize(*origin_x_m),
                min_y_m: quantize(*origin_y_m),
                max_x_m: quantize(origin_x_m + spacing_x_m * (*width_nodes as f64 - 1.0)),
                max_y_m: quantize(origin_y_m + spacing_y_m * (*height_nodes as f64 - 1.0)),
            },
        }
    }
}

fn out_of_domain(x_m: f64, y_m: f64) -> TerrainSampleError {
    TerrainSampleError {
        kind: TerrainSampleErrorKind::OutOfDomain,
        message: "sample coordinates outside terrain domain".into(),
        x_m,
        y_m,
    }
}

fn finish_sample(
    x_m: f64,
    y_m: f64,
    z: f64,
    dz_dx: f64,
    dz_dy: f64,
    method: &str,
) -> std::result::Result<TerrainSample, TerrainSampleError> {
    let gmag = (dz_dx * dz_dx + dz_dy * dz_dy).sqrt();
    let slope_rad = gmag.atan();
    let slope_deg = slope_rad.to_degrees();
    // Upward normal ∝ (-dz/dx, -dz/dy, 1)
    let nx = -dz_dx;
    let ny = -dz_dy;
    let nz = 1.0;
    let nlen = (nx * nx + ny * ny + nz * nz).sqrt();
    if !z.is_finite()
        || !dz_dx.is_finite()
        || !dz_dy.is_finite()
        || !gmag.is_finite()
        || !slope_rad.is_finite()
        || !nlen.is_finite()
        || nlen == 0.0
    {
        return Err(TerrainSampleError {
            kind: TerrainSampleErrorKind::NonFiniteResult,
            message: "terrain sample produced non-finite or degenerate values".into(),
            x_m,
            y_m,
        });
    }
    Ok(TerrainSample {
        x_m,
        y_m,
        elevation_m: z,
        dz_dx,
        dz_dy,
        gradient_magnitude: gmag,
        slope_rad,
        slope_deg,
        normal: [nx / nlen, ny / nlen, nz / nlen],
        sampling_method: method.into(),
    })
}

/// Bilinear interpolation on a node-centered regular grid.
///
/// Cell indexing uses half-open intervals in the parametric sense: for an
/// interior point, the cell is the one whose SW node is `floor((x-origin)/spacing)`.
/// On the max-edge nodes (`x == xmax` or `y == ymax`), the last cell is used
/// (one-sided). Gradients are the analytical derivatives of the bilinear
/// interpolant **within that cell** (cell-local). Derivatives are discontinuous
/// across cell edges for non-planar surfaces.
fn sample_raster_bilinear(
    x_m: f64,
    y_m: f64,
    origin_x_m: f64,
    origin_y_m: f64,
    spacing_x_m: f64,
    spacing_y_m: f64,
    width_nodes: u32,
    height_nodes: u32,
    elevations_m: &[f64],
) -> std::result::Result<TerrainSample, TerrainSampleError> {
    let max_x = origin_x_m + spacing_x_m * (width_nodes as f64 - 1.0);
    let max_y = origin_y_m + spacing_y_m * (height_nodes as f64 - 1.0);
    if x_m < origin_x_m || x_m > max_x || y_m < origin_y_m || y_m > max_y {
        return Err(out_of_domain(x_m, y_m));
    }

    let fx = (x_m - origin_x_m) / spacing_x_m;
    let fy = (y_m - origin_y_m) / spacing_y_m;
    let mut i = fx.floor() as i64;
    let mut j = fy.floor() as i64;
    let i_max = (width_nodes as i64) - 2;
    let j_max = (height_nodes as i64) - 2;
    if i > i_max {
        i = i_max;
    }
    if j > j_max {
        j = j_max;
    }
    if i < 0 || j < 0 {
        return Err(TerrainSampleError {
            kind: TerrainSampleErrorKind::DegenerateGeometry,
            message: "raster cell index underflow".into(),
            x_m,
            y_m,
        });
    }
    let i = i as usize;
    let j = j as usize;
    let tx = (fx - i as f64).clamp(0.0, 1.0);
    let ty = (fy - j as f64).clamp(0.0, 1.0);

    let w = width_nodes as usize;
    let z00 = elevations_m[j * w + i];
    let z10 = elevations_m[j * w + i + 1];
    let z01 = elevations_m[(j + 1) * w + i];
    let z11 = elevations_m[(j + 1) * w + i + 1];

    let z = z00 * (1.0 - tx) * (1.0 - ty)
        + z10 * tx * (1.0 - ty)
        + z01 * (1.0 - tx) * ty
        + z11 * tx * ty;
    let dz_dx = ((z10 - z00) * (1.0 - ty) + (z11 - z01) * ty) / spacing_x_m;
    let dz_dy = ((z01 - z00) * (1.0 - tx) + (z11 - z10) * tx) / spacing_y_m;
    finish_sample(x_m, y_m, z, dz_dx, dz_dy, "bilinear_cell_local")
}

/// Build a raster of an inclined plane for tests.
pub fn raster_from_plane(
    a: f64,
    b: f64,
    c: f64,
    origin_x_m: f64,
    origin_y_m: f64,
    spacing_m: f64,
    width_nodes: u32,
    height_nodes: u32,
) -> Vec<f64> {
    let mut out = Vec::with_capacity((width_nodes * height_nodes) as usize);
    for j in 0..height_nodes {
        for i in 0..width_nodes {
            let x = origin_x_m + spacing_m * i as f64;
            let y = origin_y_m + spacing_m * j as f64;
            out.push(a * x + b * y + c);
        }
    }
    out
}

/// Build a raster of a quadratic bowl for resolution-sensitivity tests.
pub fn raster_from_quadratic(
    a: f64,
    b: f64,
    c: f64,
    origin_x_m: f64,
    origin_y_m: f64,
    spacing_m: f64,
    width_nodes: u32,
    height_nodes: u32,
) -> Vec<f64> {
    let mut out = Vec::with_capacity((width_nodes * height_nodes) as usize);
    for j in 0..height_nodes {
        for i in 0..width_nodes {
            let x = origin_x_m + spacing_m * i as f64;
            let y = origin_y_m + spacing_m * j as f64;
            out.push(a * x * x + b * y * y + c);
        }
    }
    out
}
