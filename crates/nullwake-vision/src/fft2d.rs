//! Pure-Rust radix-2 2D FFT, Parseval-normalized Welch windows, and spatial 2D convolution (M11A).
//!
//! Convention:
//! - Forward FFT: unnormalized `X[k] = sum_n x[n] * exp(-i * 2*pi*k*n / N)`.
//! - Inverse FFT: `1/N`-normalized `x[n] = (1/N) * sum_k X[k] * exp(+i * 2*pi*k*n / N)`.
//! - Parseval: `sum |x[n]|^2 == (1/N) * sum |X[k]|^2`.
//! - White noise of variance `sigma^2` has `E[|X[k]|^2 / N] == sigma^2`.

use std::f64::consts::PI;
use std::ops::{Add, Mul, Sub};

use rand::Rng;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;

use crate::error::{Result, VisionError};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Complex64 {
    pub re: f64,
    pub im: f64,
}

impl Complex64 {
    #[inline]
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    #[inline]
    pub fn conj(self) -> Self {
        Self {
            re: self.re,
            im: -self.im,
        }
    }

    #[inline]
    pub fn norm_sq(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    #[inline]
    pub fn scale(self, s: f64) -> Self {
        Self {
            re: self.re * s,
            im: self.im * s,
        }
    }
}

impl Add for Complex64 {
    type Output = Self;

    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self {
            re: self.re + rhs.re,
            im: self.im + rhs.im,
        }
    }
}

impl Sub for Complex64 {
    type Output = Self;

    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self {
            re: self.re - rhs.re,
            im: self.im - rhs.im,
        }
    }
}

impl Mul for Complex64 {
    type Output = Self;

    #[inline]
    fn mul(self, rhs: Self) -> Self {
        Self {
            re: self.re * rhs.re - self.im * rhs.im,
            im: self.re * rhs.im + self.im * rhs.re,
        }
    }
}

/// Smallest power of two >= `n` (minimum 1).
#[inline]
pub fn next_pow2(n: usize) -> usize {
    if n <= 1 {
        1
    } else {
        n.next_power_of_two()
    }
}

/// In-place iterative Cooley-Tukey radix-2 FFT. Length must be a power of two.
pub fn fft1d_inplace(buf: &mut [Complex64], inverse: bool) -> Result<()> {
    let n = buf.len();
    if n == 0 || !n.is_power_of_two() {
        return Err(VisionError::InvalidParameter(format!(
            "fft1d length must be a non-zero power of two, got {n}"
        )));
    }
    if n == 1 {
        return Ok(());
    }

    // Bit-reversal permutation.
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            buf.swap(i, j);
        }
    }

    let sign = if inverse { 1.0 } else { -1.0 };
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let angle = sign * (2.0 * PI) / (len as f64);
        let wlen = Complex64::new(angle.cos(), angle.sin());
        let mut start = 0usize;
        while start < n {
            let mut w = Complex64::new(1.0, 0.0);
            for k in 0..half {
                let u = buf[start + k];
                let v = buf[start + k + half] * w;
                buf[start + k] = u + v;
                buf[start + k + half] = u - v;
                w = w * wlen;
            }
            start += len;
        }
        len <<= 1;
    }

    if inverse {
        let inv_n = 1.0 / (n as f64);
        for c in buf.iter_mut() {
            *c = c.scale(inv_n);
        }
    }
    Ok(())
}

/// In-place 2D radix-2 FFT over row-major buffer of dimensions `(w, h)`.
pub fn fft2d_inplace(buf: &mut [Complex64], w: usize, h: usize, inverse: bool) -> Result<()> {
    if w == 0 || h == 0 || !w.is_power_of_two() || !h.is_power_of_two() {
        return Err(VisionError::InvalidParameter(format!(
            "fft2d dimensions must be non-zero powers of two, got {w}x{h}"
        )));
    }
    if buf.len() != w * h {
        return Err(VisionError::InvalidParameter(format!(
            "fft2d buffer length {} does not match {}x{}",
            buf.len(),
            w,
            h
        )));
    }

    for y in 0..h {
        let row = &mut buf[y * w..(y + 1) * w];
        fft1d_inplace(row, inverse)?;
    }

    let mut col = vec![Complex64::default(); h];
    for x in 0..w {
        for y in 0..h {
            col[y] = buf[y * w + x];
        }
        fft1d_inplace(&mut col, inverse)?;
        for y in 0..h {
            buf[y * w + x] = col[y];
        }
    }
    Ok(())
}

/// Copy a real image `(src_w, src_h)` into the top-left corner of a zero-padded `(fft_w, fft_h)` complex buffer.
pub fn real_to_complex_padded(
    data: &[f64],
    src_w: usize,
    src_h: usize,
    fft_w: usize,
    fft_h: usize,
) -> Vec<Complex64> {
    let mut out = vec![Complex64::default(); fft_w * fft_h];
    let cw = src_w.min(fft_w);
    let ch = src_h.min(fft_h);
    for y in 0..ch {
        let srow = y * src_w;
        let drow = y * fft_w;
        for x in 0..cw {
            out[drow + x] = Complex64::new(data[srow + x], 0.0);
        }
    }
    out
}

/// 2D separable Hann window normalized so `mean(win^2) == 1.0` (unit power gain).
pub fn hann_2d_window(w: usize, h: usize) -> Vec<f64> {
    let wx: Vec<f64> = (0..w)
        .map(|x| {
            if w <= 1 {
                1.0
            } else {
                0.5 * (1.0 - (2.0 * PI * (x as f64) / ((w - 1) as f64)).cos())
            }
        })
        .collect();
    let wy: Vec<f64> = (0..h)
        .map(|y| {
            if h <= 1 {
                1.0
            } else {
                0.5 * (1.0 - (2.0 * PI * (y as f64) / ((h - 1) as f64)).cos())
            }
        })
        .collect();

    let mut win = vec![0.0f64; w * h];
    let mut sum_sq = 0.0f64;
    for y in 0..h {
        let row = y * w;
        let vy = wy[y];
        for x in 0..w {
            let v = wx[x] * vy;
            win[row + x] = v;
            sum_sq += v * v;
        }
    }
    let scale = if sum_sq > 1e-12 {
        ((w * h) as f64 / sum_sq).sqrt()
    } else {
        1.0
    };
    for v in &mut win {
        *v *= scale;
    }
    win
}

/// Direct spatial 2D convolution (`same` size) with clamp-to-edge boundary handling.
pub fn convolve2d_same(
    img: &[f64],
    w: usize,
    h: usize,
    kernel: &[f64],
    kw: usize,
    kh: usize,
) -> Vec<f64> {
    if w == 0 || h == 0 || kw == 0 || kh == 0 {
        return img.to_vec();
    }
    let rx = (kw / 2) as isize;
    let ry = (kh / 2) as isize;
    let w_max = (w - 1) as isize;
    let h_max = (h - 1) as isize;
    let mut out = vec![0.0f64; w * h];

    for y in 0..h {
        let yi = y as isize;
        let out_row = y * w;
        for x in 0..w {
            let xi = x as isize;
            let mut acc = 0.0f64;
            for ky in 0..kh {
                let sy = (yi + ky as isize - ry).clamp(0, h_max) as usize;
                let srow = sy * w;
                let krow = ky * kw;
                for kx in 0..kw {
                    let sx = (xi + kx as isize - rx).clamp(0, w_max) as usize;
                    acc += img[srow + sx] * kernel[krow + kx];
                }
            }
            out[out_row + x] = acc;
        }
    }
    out
}

/// Generate a Hermitian-symmetric 2D phase-scrambled surrogate preserving the exact
/// amplitude spectrum and standard deviation while destroying coherent spatial structure.
pub fn phase_scramble_2d(data: &[f64], w: usize, h: usize, seed: u64) -> Result<Vec<f64>> {
    if w == 0 || h == 0 || data.len() != w * h {
        return Err(VisionError::InvalidParameter(format!(
            "phase_scramble_2d buffer length {} does not match {}x{}",
            data.len(),
            w,
            h
        )));
    }
    let n = (w * h) as f64;
    let mean = data.iter().sum::<f64>() / n;
    let zm: Vec<f64> = data.iter().map(|&v| v - mean).collect();
    let orig_std = (zm.iter().map(|&v| v * v).sum::<f64>() / n).sqrt();
    if orig_std < 1e-12 {
        return Ok(vec![0.0; w * h]);
    }

    let fw = next_pow2(w);
    let fh = next_pow2(h);
    let mut buf = real_to_complex_padded(&zm, w, h, fw, fh);
    fft2d_inplace(&mut buf, fw, fh, false)?;

    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut visited = vec![false; fw * fh];
    for ky in 0..fh {
        let ny = (fh - ky) % fh;
        for kx in 0..fw {
            let nx = (fw - kx) % fw;
            let idx = ky * fw + kx;
            let cidx = ny * fw + nx;
            if visited[idx] {
                continue;
            }
            visited[idx] = true;
            visited[cidx] = true;
            if idx == cidx {
                // Self-conjugate bins (DC & Nyquist) keep zero phase to remain strictly real.
                let mag = buf[idx].norm_sq().sqrt();
                buf[idx] = Complex64::new(mag, 0.0);
            } else {
                let th = rng.gen::<f64>() * 2.0 * PI;
                let rot = Complex64::new(th.cos(), th.sin());
                let mag = buf[idx].norm_sq().sqrt();
                let v = rot.scale(mag);
                buf[idx] = v;
                buf[cidx] = v.conj();
            }
        }
    }

    fft2d_inplace(&mut buf, fw, fh, true)?;
    let mut out = Vec::with_capacity(w * h);
    let mut sum = 0.0;
    for y in 0..h {
        let row = y * fw;
        for x in 0..w {
            let v = buf[row + x].re;
            out.push(v);
            sum += v;
        }
    }
    let out_mean = sum / n;
    let out_std = (out.iter().map(|&v| (v - out_mean).powi(2)).sum::<f64>() / n).sqrt();
    let scale = if out_std > 1e-12 {
        orig_std / out_std
    } else {
        1.0
    };
    for v in &mut out {
        *v = (*v - out_mean) * scale;
    }
    Ok(out)
}
