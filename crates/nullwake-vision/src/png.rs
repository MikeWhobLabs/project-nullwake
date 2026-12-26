//! Pure-Rust deterministic 8-bit grayscale PNG writer (stored DEFLATE blocks, zero external crates).

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use crate::error::{Result, VisionError};

const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + (byte as u32)) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

fn write_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let crc = crc32(&out[crc_start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// Encode an 8-bit grayscale PNG buffer into memory.
pub fn encode_png_u8(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| VisionError::InvalidParameter("PNG dimensions overflow".into()))?;
    if width == 0 || height == 0 {
        return Err(VisionError::InvalidParameter(
            "PNG width and height must be > 0".into(),
        ));
    }
    if pixels.len() != expected {
        return Err(VisionError::DimensionMismatch(format!(
            "PNG expected {expected} pixels for {width}x{height}, got {}",
            pixels.len()
        )));
    }

    // Build raw scanlines with filter byte 0 (None) per row.
    let w = width as usize;
    let h = height as usize;
    let mut raw = Vec::with_capacity((w + 1) * h);
    for y in 0..h {
        raw.push(0u8);
        raw.extend_from_slice(&pixels[y * w..(y + 1) * w]);
    }

    // Wrap raw scanlines in valid zlib stream with stored DEFLATE blocks (BTYPE=00).
    let mut zdata = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    zdata.push(0x78); // CMF: DEFLATE, 32K window
    zdata.push(0x01); // FLG: no dict, fastest, FCHECK passes (0x7801 % 31 == 0)
    const MAX_BLOCK: usize = 65535;
    let total = raw.len();
    let mut offset = 0usize;
    while offset < total {
        let len = (total - offset).min(MAX_BLOCK);
        let is_final = offset + len == total;
        zdata.push(if is_final { 0x01 } else { 0x00 });
        let l16 = len as u16;
        zdata.extend_from_slice(&l16.to_le_bytes());
        zdata.extend_from_slice(&(!l16).to_le_bytes());
        zdata.extend_from_slice(&raw[offset..offset + len]);
        offset += len;
    }
    zdata.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(PNG_SIG.len() + 25 + 12 + zdata.len() + 12);
    png.extend_from_slice(PNG_SIG);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(0); // color type: grayscale
    ihdr.push(0); // compression: deflate
    ihdr.push(0); // filter: adaptive
    ihdr.push(0); // interlace: none
    write_chunk(&mut png, b"IHDR", &ihdr);
    write_chunk(&mut png, b"IDAT", &zdata);
    write_chunk(&mut png, b"IEND", &[]);
    Ok(png)
}

/// Write an 8-bit grayscale PNG file to disk.
pub fn write_png_u8(path: &Path, width: u32, height: u32, pixels: &[u8]) -> Result<()> {
    let encoded = encode_png_u8(width, height, pixels)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = File::create(path)?;
    file.write_all(&encoded)?;
    file.flush()?;
    Ok(())
}
