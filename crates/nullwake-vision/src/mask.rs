//! Deterministic occlusion masking (polygon regions + optional dark/bright artifact thresholds).

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Result, VisionError};
use crate::raster::{GrayImageU16, Rect};

pub const OCCLUSION_MASK_SCHEMA_VERSION: &str = "1.0.0";

/// 2D point in source image pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point2D {
    pub x: f64,
    pub y: f64,
}

/// Named closed polygon marking an occluded region (e.g., fingers, borders, tears).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Polygon {
    pub label: String,
    pub vertices: Vec<Point2D>,
}

/// Serializable specification for building a deterministic occlusion mask.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OcclusionMaskSpec {
    pub schema_version: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub polygons: Vec<Polygon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dark_border_threshold_u16: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bright_scratch_threshold_u16: Option<u16>,
}

impl OcclusionMaskSpec {
    pub fn load_json(path: &Path) -> Result<Self> {
        let bytes = fs::read(path)?;
        let spec: Self = serde_json::from_slice(&bytes)?;
        if spec.schema_version != OCCLUSION_MASK_SCHEMA_VERSION {
            return Err(VisionError::InvalidParameter(format!(
                "unsupported occlusion mask schema_version '{}'; expected '{}'",
                spec.schema_version, OCCLUSION_MASK_SCHEMA_VERSION
            )));
        }
        Ok(spec)
    }
}

/// Binary validity mask (`1` = valid analytical pixel, `0` = occluded/excluded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcclusionMask {
    pub width: u32,
    pub height: u32,
    pub valid: Vec<u8>,
}

fn point_in_polygon(px: f64, py: f64, verts: &[Point2D]) -> bool {
    if verts.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = verts.len() - 1;
    for i in 0..verts.len() {
        let xi = verts[i].x;
        let yi = verts[i].y;
        let xj = verts[j].x;
        let yj = verts[j].y;
        let intersects = ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi) + xi);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

impl OcclusionMask {
    pub fn all_valid(width: u32, height: u32) -> Result<Self> {
        let n = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| VisionError::InvalidParameter("mask dimensions overflow".into()))?;
        Ok(Self {
            width,
            height,
            valid: vec![1u8; n],
        })
    }

    pub fn from_spec(img: &GrayImageU16, spec: &OcclusionMaskSpec) -> Result<Self> {
        let w = img.width;
        let h = img.height;
        let mut valid = vec![1u8; (w as usize) * (h as usize)];

        // Apply optional intensity thresholds first.
        if let Some(dark_t) = spec.dark_border_threshold_u16 {
            for (i, &p) in img.pixels.iter().enumerate() {
                if p <= dark_t {
                    valid[i] = 0;
                }
            }
        }
        if let Some(bright_t) = spec.bright_scratch_threshold_u16 {
            for (i, &p) in img.pixels.iter().enumerate() {
                if p >= bright_t {
                    valid[i] = 0;
                }
            }
        }

        // Rasterize each occlusion polygon using bounding-box-clipped even-odd ray casting.
        for poly in &spec.polygons {
            if poly.vertices.len() < 3 {
                continue;
            }
            let min_x = poly
                .vertices
                .iter()
                .map(|v| v.x)
                .fold(f64::INFINITY, f64::min)
                .floor()
                .max(0.0) as u32;
            let max_x = poly
                .vertices
                .iter()
                .map(|v| v.x)
                .fold(f64::NEG_INFINITY, f64::max)
                .ceil()
                .min((w - 1) as f64) as u32;
            let min_y = poly
                .vertices
                .iter()
                .map(|v| v.y)
                .fold(f64::INFINITY, f64::min)
                .floor()
                .max(0.0) as u32;
            let max_y = poly
                .vertices
                .iter()
                .map(|v| v.y)
                .fold(f64::NEG_INFINITY, f64::max)
                .ceil()
                .min((h - 1) as f64) as u32;
            if min_x > max_x || min_y > max_y {
                continue;
            }
            for y in min_y..=max_y {
                let row = (y as usize) * (w as usize);
                let py = (y as f64) + 0.5;
                for x in min_x..=max_x {
                    if valid[row + (x as usize)] == 0 {
                        continue;
                    }
                    if point_in_polygon((x as f64) + 0.5, py, &poly.vertices) {
                        valid[row + (x as usize)] = 0;
                    }
                }
            }
        }

        Ok(Self {
            width: w,
            height: h,
            valid,
        })
    }

    pub fn crop(&self, rect: Rect) -> Result<Self> {
        rect.validate_within(self.width, self.height)?;
        let mut out = Vec::with_capacity((rect.width as usize) * (rect.height as usize));
        let sw = self.width as usize;
        for dy in 0..rect.height {
            let start = ((rect.y + dy) as usize) * sw + (rect.x as usize);
            out.extend_from_slice(&self.valid[start..start + (rect.width as usize)]);
        }
        Ok(Self {
            width: rect.width,
            height: rect.height,
            valid: out,
        })
    }

    #[inline]
    pub fn is_valid(&self, x: u32, y: u32) -> bool {
        self.valid[(y as usize) * (self.width as usize) + (x as usize)] != 0
    }

    pub fn valid_fraction(&self) -> f64 {
        if self.valid.is_empty() {
            return 0.0;
        }
        let cnt = self.valid.iter().filter(|&&v| v != 0).count();
        ((cnt as f64) * 100000.0 / (self.valid.len() as f64)).round() / 100000.0
    }

    pub fn canonical_mask_sha256(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(b"nullwake-vision:occlusion-mask:v1:");
        hasher.update(self.width.to_le_bytes());
        hasher.update(self.height.to_le_bytes());
        hasher.update(&self.valid);
        hex::encode(hasher.finalize())
    }
}
