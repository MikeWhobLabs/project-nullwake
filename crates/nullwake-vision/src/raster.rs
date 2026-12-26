//! Canonical deterministic 16-bit grayscale raster representation (`BlackIsZero`).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Result, VisionError};

/// Axis-aligned integer pixel rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn validate_within(&self, img_w: u32, img_h: u32) -> Result<()> {
        if self.width == 0 || self.height == 0 {
            return Err(VisionError::InvalidParameter(
                "rect width and height must be > 0".into(),
            ));
        }
        let x1 = self
            .x
            .checked_add(self.width)
            .ok_or_else(|| VisionError::InvalidParameter("rect x+width overflow".into()))?;
        let y1 = self
            .y
            .checked_add(self.height)
            .ok_or_else(|| VisionError::InvalidParameter("rect y+height overflow".into()))?;
        if x1 > img_w || y1 > img_h {
            return Err(VisionError::InvalidParameter(format!(
                "rect ({},{},{}x{}) exceeds image bounds {}x{}",
                self.x, self.y, self.width, self.height, img_w, img_h
            )));
        }
        Ok(())
    }
}

/// Summary statistics for a canonical `GrayImageU16` raster.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RasterStats {
    pub width: u32,
    pub height: u32,
    pub min: u16,
    pub max: u16,
    pub mean: f64,
    pub std: f64,
    pub pct_exact_zero: f64,
    pub pct_exact_max: f64,
    pub p01: u16,
    pub p05: u16,
    pub p50: u16,
    pub p95: u16,
    pub p99: u16,
}

/// Canonical grayscale raster stored in `BlackIsZero` polarity (`0` = dark/ink, `65535` = bright/paper).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrayImageU16 {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u16>,
}

impl GrayImageU16 {
    pub fn new(width: u32, height: u32, pixels: Vec<u16>) -> Result<Self> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| VisionError::InvalidParameter("image dimensions overflow".into()))?;
        if width == 0 || height == 0 {
            return Err(VisionError::InvalidParameter(
                "image width and height must be > 0".into(),
            ));
        }
        if pixels.len() != expected {
            return Err(VisionError::DimensionMismatch(format!(
                "expected {expected} pixels for {width}x{height}, got {}",
                pixels.len()
            )));
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn from_u8(width: u32, height: u32, bytes: &[u8]) -> Result<Self> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| VisionError::InvalidParameter("image dimensions overflow".into()))?;
        if bytes.len() != expected {
            return Err(VisionError::DimensionMismatch(format!(
                "expected {expected} u8 bytes for {width}x{height}, got {}",
                bytes.len()
            )));
        }
        let pixels: Vec<u16> = bytes.iter().map(|&v| (v as u16) * 257).collect();
        Self::new(width, height, pixels)
    }

    pub fn to_u8_linear(&self) -> Vec<u8> {
        self.pixels.iter().map(|&v| (v >> 8) as u8).collect()
    }

    /// Linear percentile stretch strictly for human inspection previews (never used as analytical input).
    pub fn to_u8_percentile_stretch(&self, low_pct: f64, high_pct: f64) -> Vec<u8> {
        let n = self.pixels.len();
        if n == 0 {
            return Vec::new();
        }
        let mut hist = [0u64; 65536];
        for &v in &self.pixels {
            hist[v as usize] += 1;
        }
        let lo_target = (low_pct.clamp(0.0, 100.0) / 100.0) * (n as f64);
        let hi_target = (high_pct.clamp(0.0, 100.0) / 100.0) * (n as f64);
        let mut lo_val = 0u16;
        let mut hi_val = 65535u16;
        let mut cum = 0u64;
        let mut lo_found = false;
        for (i, &c) in hist.iter().enumerate() {
            cum += c;
            if !lo_found && (cum as f64) >= lo_target {
                lo_val = i as u16;
                lo_found = true;
            }
            if (cum as f64) >= hi_target {
                hi_val = i as u16;
                break;
            }
        }
        if hi_val <= lo_val {
            return self.to_u8_linear();
        }
        let lo = lo_val as f64;
        let inv_span = 255.0 / ((hi_val as f64) - lo);
        self.pixels
            .iter()
            .map(|&v| (((v as f64) - lo) * inv_span).round().clamp(0.0, 255.0) as u8)
            .collect()
    }

    #[inline]
    pub fn get(&self, x: u32, y: u32) -> u16 {
        self.pixels[(y as usize) * (self.width as usize) + (x as usize)]
    }

    #[inline]
    pub fn set(&mut self, x: u32, y: u32, value: u16) {
        self.pixels[(y as usize) * (self.width as usize) + (x as usize)] = value;
    }

    pub fn crop(&self, rect: Rect) -> Result<Self> {
        rect.validate_within(self.width, self.height)?;
        let mut out = Vec::with_capacity((rect.width as usize) * (rect.height as usize));
        let sw = self.width as usize;
        for dy in 0..rect.height {
            let sy = (rect.y + dy) as usize;
            let row_start = sy * sw + (rect.x as usize);
            out.extend_from_slice(&self.pixels[row_start..row_start + (rect.width as usize)]);
        }
        Self::new(rect.width, rect.height, out)
    }

    /// Deterministic integer box-filter downsampling (truncates partial edge tiles).
    pub fn downsample_box(&self, factor: u32) -> Result<Self> {
        if factor == 0 {
            return Err(VisionError::InvalidParameter(
                "downsample factor must be >= 1".into(),
            ));
        }
        if factor == 1 {
            return Ok(self.clone());
        }
        let nw = self.width / factor;
        let nh = self.height / factor;
        if nw == 0 || nh == 0 {
            return Err(VisionError::InvalidParameter(format!(
                "downsample factor {factor} too large for {}x{}",
                self.width, self.height
            )));
        }
        let f = factor as usize;
        let area = (f * f) as u64;
        let sw = self.width as usize;
        let mut out = Vec::with_capacity((nw as usize) * (nh as usize));
        for oy in 0..(nh as usize) {
            for ox in 0..(nw as usize) {
                let mut sum = 0u64;
                for ky in 0..f {
                    let row = (oy * f + ky) * sw + ox * f;
                    for kx in 0..f {
                        sum += self.pixels[row + kx] as u64;
                    }
                }
                out.push(((sum + area / 2) / area) as u16);
            }
        }
        Self::new(nw, nh, out)
    }

    /// Downsample to fit within `max_width` using bilinear resampling (for inspection previews).
    pub fn resize_max_width_bilinear(&self, max_width: u32) -> Result<Self> {
        if max_width == 0 {
            return Err(VisionError::InvalidParameter(
                "max_width must be > 0".into(),
            ));
        }
        if self.width <= max_width {
            return Ok(self.clone());
        }
        let nw = max_width;
        let nh = ((self.height as f64) * (nw as f64) / (self.width as f64))
            .round()
            .max(1.0) as u32;
        let scale_x = (self.width as f64) / (nw as f64);
        let scale_y = (self.height as f64) / (nh as f64);
        let mut out = Vec::with_capacity((nw as usize) * (nh as usize));
        for oy in 0..nh {
            let sy = ((oy as f64 + 0.5) * scale_y - 0.5).clamp(0.0, (self.height - 1) as f64);
            for ox in 0..nw {
                let sx = ((ox as f64 + 0.5) * scale_x - 0.5).clamp(0.0, (self.width - 1) as f64);
                let v = self.sample_bilinear(sx, sy);
                out.push((v * 65535.0).round().clamp(0.0, 65535.0) as u16);
            }
        }
        Self::new(nw, nh, out)
    }

    /// Bilinear sample in normalized `[0.0, 1.0]` range with edge clamping.
    #[inline]
    pub fn sample_bilinear(&self, x: f64, y: f64) -> f64 {
        let max_x = (self.width - 1) as f64;
        let max_y = (self.height - 1) as f64;
        let xc = x.clamp(0.0, max_x);
        let yc = y.clamp(0.0, max_y);
        let x0 = xc.floor() as u32;
        let y0 = yc.floor() as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let fx = xc - (x0 as f64);
        let fy = yc - (y0 as f64);
        let p00 = self.get(x0, y0) as f64;
        let p10 = self.get(x1, y0) as f64;
        let p01 = self.get(x0, y1) as f64;
        let p11 = self.get(x1, y1) as f64;
        let top = p00 + (p10 - p00) * fx;
        let bot = p01 + (p11 - p01) * fx;
        (top + (bot - top) * fy) / 65535.0
    }

    /// Canonical SHA-256 over version tag, dimensions, and little-endian pixel bytes.
    pub fn canonical_pixel_sha256(&self) -> String {
        let mut hasher = Sha256::new();
        hasher.update(b"nullwake-vision:gray-u16:v1:");
        hasher.update(self.width.to_le_bytes());
        hasher.update(self.height.to_le_bytes());
        let mut buf = Vec::with_capacity(self.pixels.len().min(65536) * 2);
        for chunk in self.pixels.chunks(65536) {
            buf.clear();
            for &p in chunk {
                buf.extend_from_slice(&p.to_le_bytes());
            }
            hasher.update(&buf);
        }
        hex::encode(hasher.finalize())
    }

    pub fn stats(&self) -> RasterStats {
        let n = self.pixels.len();
        let n_f = n as f64;
        let mut hist = [0u64; 65536];
        let mut min_v = u16::MAX;
        let mut max_v = u16::MIN;
        let mut sum = 0.0f64;
        for &v in &self.pixels {
            hist[v as usize] += 1;
            if v < min_v {
                min_v = v;
            }
            if v > max_v {
                max_v = v;
            }
            sum += v as f64;
        }
        let mean = sum / n_f;
        let mut var_sum = 0.0f64;
        for &v in &self.pixels {
            let d = (v as f64) - mean;
            var_sum += d * d;
        }
        let std = (var_sum / n_f).sqrt();

        let pct_at = |target_pct: f64| -> u16 {
            let target = (target_pct / 100.0) * n_f;
            let mut cum = 0u64;
            for (i, &c) in hist.iter().enumerate() {
                cum += c;
                if (cum as f64) >= target {
                    return i as u16;
                }
            }
            65535
        };

        RasterStats {
            width: self.width,
            height: self.height,
            min: min_v,
            max: max_v,
            mean: (mean * 100.0).round() / 100.0,
            std: (std * 100.0).round() / 100.0,
            pct_exact_zero: ((hist[0] as f64) * 1000000.0 / n_f).round() / 10000.0,
            pct_exact_max: ((hist[65535] as f64) * 1000000.0 / n_f).round() / 10000.0,
            p01: pct_at(1.0),
            p05: pct_at(5.0),
            p50: pct_at(50.0),
            p95: pct_at(95.0),
            p99: pct_at(99.0),
        }
    }
}
