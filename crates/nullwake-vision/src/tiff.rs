//! Pure-Rust deterministic baseline uncompressed TIFF reader and writer.
//!
//! Supports little-endian (`II*\0`) and big-endian (`MM\0*`) baseline TIFFs:
//! - `Compression = 1` (uncompressed)
//! - `SamplesPerPixel = 1` (grayscale)
//! - `BitsPerSample = 8` or `16`
//! - `PhotometricInterpretation = 0` (`WhiteIsZero`, automatically inverted to canonical `BlackIsZero`)
//!   or `1` (`BlackIsZero`)
//! - Single-strip and multi-strip layouts (`StripOffsets` / `StripByteCounts` as SHORT or LONG)

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Result, VisionError};
use crate::raster::GrayImageU16;

const TAG_IMAGE_WIDTH: u16 = 256;
const TAG_IMAGE_LENGTH: u16 = 257;
const TAG_BITS_PER_SAMPLE: u16 = 258;
const TAG_COMPRESSION: u16 = 259;
const TAG_PHOTOMETRIC: u16 = 262;
const TAG_IMAGE_DESCRIPTION: u16 = 270;
const TAG_MAKE: u16 = 271;
const TAG_MODEL: u16 = 272;
const TAG_STRIP_OFFSETS: u16 = 273;
const TAG_SAMPLES_PER_PIXEL: u16 = 277;
const TAG_ROWS_PER_STRIP: u16 = 278;
const TAG_STRIP_BYTE_COUNTS: u16 = 279;
const TAG_X_RESOLUTION: u16 = 282;
const TAG_Y_RESOLUTION: u16 = 283;
const TAG_PLANAR_CONFIG: u16 = 284;
const TAG_RESOLUTION_UNIT: u16 = 296;
const TAG_SOFTWARE: u16 = 305;
const TAG_DATE_TIME: u16 = 306;
const TAG_XMP: u16 = 700;
const TAG_PHOTOSHOP: u16 = 34377;
const TAG_ICC_PROFILE: u16 = 34675;
const TAG_PHOTOSHOP_SRC_DATA: u16 = 37724;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Endian {
    Little,
    Big,
}

impl Endian {
    #[inline]
    fn u16(self, b: &[u8]) -> u16 {
        match self {
            Endian::Little => u16::from_le_bytes([b[0], b[1]]),
            Endian::Big => u16::from_be_bytes([b[0], b[1]]),
        }
    }

    #[inline]
    fn u32(self, b: &[u8]) -> u32 {
        match self {
            Endian::Little => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            Endian::Big => u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
        }
    }
}

#[derive(Debug, Clone)]
struct IfdEntry {
    field_type: u16,
    count: u32,
    raw_value_offset: [u8; 4],
}

/// Extracted TIFF header & provenance metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TiffMetadata {
    pub width: u32,
    pub height: u32,
    pub bits_per_sample: u16,
    pub compression: u16,
    pub photometric_interpretation: u16,
    pub photometric_inverted: bool,
    pub x_resolution: Option<f64>,
    pub y_resolution: Option<f64>,
    pub resolution_unit: Option<u16>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub software: Option<String>,
    pub date_time: Option<String>,
    pub image_description: Option<String>,
    pub has_photoshop_tag: bool,
    pub has_xmp_tag: bool,
    pub has_icc_tag: bool,
    pub byte_len: u64,
    pub raw_file_sha256: String,
}

/// Decoded TIFF artifact carrying both header metadata and canonical `BlackIsZero` raster.
#[derive(Debug, Clone)]
pub struct TiffArtifact {
    pub metadata: TiffMetadata,
    pub image: GrayImageU16,
}

fn hash_file_sha256(path: &Path) -> Result<(u64, String)> {
    let mut f = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0u64;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    Ok((total, hex::encode(hasher.finalize())))
}

fn type_size(field_type: u16) -> Option<usize> {
    match field_type {
        1 | 2 | 6 | 7 => Some(1), // BYTE, ASCII, SBYTE, UNDEFINED
        3 | 8 => Some(2),         // SHORT, SSHORT
        4 | 9 | 11 => Some(4),    // LONG, SLONG, FLOAT
        5 | 10 | 12 => Some(8),   // RATIONAL, SRATIONAL, DOUBLE
        _ => None,
    }
}

fn read_entry_bytes(
    file: &mut File,
    byte_len: u64,
    e: &IfdEntry,
    endian: Endian,
) -> Result<Vec<u8>> {
    let sz = type_size(e.field_type).ok_or_else(|| {
        VisionError::TiffFormat(format!("unknown TIFF field type {}", e.field_type))
    })?;
    let total = (e.count as usize)
        .checked_mul(sz)
        .ok_or_else(|| VisionError::TiffFormat("IFD entry byte count overflow".into()))?;
    if total <= 4 {
        return Ok(e.raw_value_offset[..total].to_vec());
    }
    let offset = endian.u32(&e.raw_value_offset) as u64;
    if offset.saturating_add(total as u64) > byte_len {
        return Err(VisionError::TiffFormat(format!(
            "IFD entry offset {offset} + len {total} exceeds file size {byte_len}"
        )));
    }
    file.seek(SeekFrom::Start(offset))?;
    let mut out = vec![0u8; total];
    file.read_exact(&mut out)?;
    Ok(out)
}

fn read_u32_vec(file: &mut File, byte_len: u64, e: &IfdEntry, endian: Endian) -> Result<Vec<u32>> {
    let bytes = read_entry_bytes(file, byte_len, e, endian)?;
    match e.field_type {
        1 => Ok(bytes.into_iter().map(|v| v as u32).collect()),
        3 => {
            if bytes.len() < (e.count as usize) * 2 {
                return Err(VisionError::TiffFormat("truncated SHORT array".into()));
            }
            Ok((0..(e.count as usize))
                .map(|i| endian.u16(&bytes[i * 2..i * 2 + 2]) as u32)
                .collect())
        }
        4 => {
            if bytes.len() < (e.count as usize) * 4 {
                return Err(VisionError::TiffFormat("truncated LONG array".into()));
            }
            Ok((0..(e.count as usize))
                .map(|i| endian.u32(&bytes[i * 4..i * 4 + 4]))
                .collect())
        }
        other => Err(VisionError::TiffFormat(format!(
            "expected integer TIFF field type, got {other}"
        ))),
    }
}

fn read_u32_scalar(
    file: &mut File,
    byte_len: u64,
    entries: &BTreeMap<u16, IfdEntry>,
    tag: u16,
    endian: Endian,
) -> Result<Option<u32>> {
    let Some(e) = entries.get(&tag) else {
        return Ok(None);
    };
    let vals = read_u32_vec(file, byte_len, e, endian)?;
    Ok(vals.first().copied())
}

fn read_ascii(
    file: &mut File,
    byte_len: u64,
    entries: &BTreeMap<u16, IfdEntry>,
    tag: u16,
    endian: Endian,
) -> Result<Option<String>> {
    let Some(e) = entries.get(&tag) else {
        return Ok(None);
    };
    if e.field_type != 2 {
        return Ok(None);
    }
    let bytes = read_entry_bytes(file, byte_len, e, endian)?;
    let trimmed = match bytes.iter().position(|&b| b == 0) {
        Some(pos) => &bytes[..pos],
        None => &bytes[..],
    };
    Ok(Some(String::from_utf8_lossy(trimmed).trim().to_string()))
}

fn read_rational(
    file: &mut File,
    byte_len: u64,
    entries: &BTreeMap<u16, IfdEntry>,
    tag: u16,
    endian: Endian,
) -> Result<Option<f64>> {
    let Some(e) = entries.get(&tag) else {
        return Ok(None);
    };
    if e.field_type != 5 || e.count < 1 {
        return Ok(None);
    }
    let bytes = read_entry_bytes(file, byte_len, e, endian)?;
    if bytes.len() < 8 {
        return Ok(None);
    }
    let num = endian.u32(&bytes[0..4]);
    let den = endian.u32(&bytes[4..8]);
    if den == 0 {
        return Ok(None);
    }
    Ok(Some((num as f64) / (den as f64)))
}

struct ParsedIfd {
    endian: Endian,
    byte_len: u64,
    entries: BTreeMap<u16, IfdEntry>,
    metadata: TiffMetadata,
}

fn parse_first_ifd(path: &Path, compute_sha256: bool) -> Result<ParsedIfd> {
    let file_len = fs::metadata(path)?.len();
    if file_len < 8 {
        return Err(VisionError::TiffFormat(
            "file shorter than 8-byte TIFF header".into(),
        ));
    }
    let sha = if compute_sha256 {
        let (_, s) = hash_file_sha256(path)?;
        s
    } else {
        String::new()
    };

    let mut file = File::open(path)?;
    let mut header = [0u8; 8];
    file.read_exact(&mut header)?;
    let endian = match &header[0..2] {
        b"II" => Endian::Little,
        b"MM" => Endian::Big,
        other => {
            return Err(VisionError::TiffFormat(format!(
                "invalid TIFF byte-order mark: {other:?}"
            )))
        }
    };
    let magic = endian.u16(&header[2..4]);
    if magic != 42 {
        return Err(VisionError::UnsupportedTiff(format!(
            "unsupported TIFF magic {magic} (expected baseline 42)"
        )));
    }
    let ifd_offset = endian.u32(&header[4..8]) as u64;
    if ifd_offset.saturating_add(2) > file_len {
        return Err(VisionError::TiffFormat("IFD offset out of bounds".into()));
    }
    file.seek(SeekFrom::Start(ifd_offset))?;
    let mut cnt_buf = [0u8; 2];
    file.read_exact(&mut cnt_buf)?;
    let count = endian.u16(&cnt_buf) as usize;
    let ifd_end = ifd_offset + 2 + (count as u64) * 12;
    if ifd_end > file_len {
        return Err(VisionError::TiffFormat("IFD table truncated".into()));
    }
    let mut entries_buf = vec![0u8; count * 12];
    file.read_exact(&mut entries_buf)?;
    let mut entries = BTreeMap::new();
    for i in 0..count {
        let base = i * 12;
        let tag = endian.u16(&entries_buf[base..base + 2]);
        let field_type = endian.u16(&entries_buf[base + 2..base + 4]);
        let fcount = endian.u32(&entries_buf[base + 4..base + 8]);
        let mut raw_value_offset = [0u8; 4];
        raw_value_offset.copy_from_slice(&entries_buf[base + 8..base + 12]);
        entries.insert(
            tag,
            IfdEntry {
                field_type,
                count: fcount,
                raw_value_offset,
            },
        );
    }

    let width = read_u32_scalar(&mut file, file_len, &entries, TAG_IMAGE_WIDTH, endian)?
        .ok_or_else(|| VisionError::TiffFormat("missing ImageWidth (256)".into()))?;
    let height = read_u32_scalar(&mut file, file_len, &entries, TAG_IMAGE_LENGTH, endian)?
        .ok_or_else(|| VisionError::TiffFormat("missing ImageLength (257)".into()))?;
    let bits_per_sample =
        read_u32_scalar(&mut file, file_len, &entries, TAG_BITS_PER_SAMPLE, endian)?.unwrap_or(1)
            as u16;
    let compression = read_u32_scalar(&mut file, file_len, &entries, TAG_COMPRESSION, endian)?
        .unwrap_or(1) as u16;
    let photometric = read_u32_scalar(&mut file, file_len, &entries, TAG_PHOTOMETRIC, endian)?
        .ok_or_else(|| VisionError::TiffFormat("missing PhotometricInterpretation (262)".into()))?
        as u16;
    let samples_per_pixel =
        read_u32_scalar(&mut file, file_len, &entries, TAG_SAMPLES_PER_PIXEL, endian)?.unwrap_or(1);

    if samples_per_pixel != 1 {
        return Err(VisionError::UnsupportedTiff(format!(
            "SamplesPerPixel={samples_per_pixel} unsupported (expected 1 grayscale)"
        )));
    }
    if compression != 1 {
        return Err(VisionError::UnsupportedTiff(format!(
            "Compression={compression} unsupported (expected 1 uncompressed)"
        )));
    }
    if bits_per_sample != 8 && bits_per_sample != 16 {
        return Err(VisionError::UnsupportedTiff(format!(
            "BitsPerSample={bits_per_sample} unsupported (expected 8 or 16)"
        )));
    }
    let photometric_inverted = match photometric {
        0 => true,  // WhiteIsZero -> invert to canonical BlackIsZero
        1 => false, // BlackIsZero
        other => {
            return Err(VisionError::UnsupportedTiff(format!(
                "PhotometricInterpretation={other} unsupported (expected 0 or 1)"
            )))
        }
    };

    let x_resolution = read_rational(&mut file, file_len, &entries, TAG_X_RESOLUTION, endian)?;
    let y_resolution = read_rational(&mut file, file_len, &entries, TAG_Y_RESOLUTION, endian)?;
    let resolution_unit =
        read_u32_scalar(&mut file, file_len, &entries, TAG_RESOLUTION_UNIT, endian)?
            .map(|v| v as u16);
    let make = read_ascii(&mut file, file_len, &entries, TAG_MAKE, endian)?;
    let model = read_ascii(&mut file, file_len, &entries, TAG_MODEL, endian)?;
    let software = read_ascii(&mut file, file_len, &entries, TAG_SOFTWARE, endian)?;
    let date_time = read_ascii(&mut file, file_len, &entries, TAG_DATE_TIME, endian)?;
    let image_description =
        read_ascii(&mut file, file_len, &entries, TAG_IMAGE_DESCRIPTION, endian)?;

    let has_photoshop_tag =
        entries.contains_key(&TAG_PHOTOSHOP) || entries.contains_key(&TAG_PHOTOSHOP_SRC_DATA);
    let has_xmp_tag = entries.contains_key(&TAG_XMP);
    let has_icc_tag = entries.contains_key(&TAG_ICC_PROFILE);

    Ok(ParsedIfd {
        endian,
        byte_len: file_len,
        entries,
        metadata: TiffMetadata {
            width,
            height,
            bits_per_sample,
            compression,
            photometric_interpretation: photometric,
            photometric_inverted,
            x_resolution,
            y_resolution,
            resolution_unit,
            make,
            model,
            software,
            date_time,
            image_description,
            has_photoshop_tag,
            has_xmp_tag,
            has_icc_tag,
            byte_len: file_len,
            raw_file_sha256: sha,
        },
    })
}

/// Inspect TIFF header and provenance metadata (including raw file SHA-256) without decoding pixels.
pub fn inspect_tiff_header(path: &Path) -> Result<TiffMetadata> {
    Ok(parse_first_ifd(path, true)?.metadata)
}

/// Read an uncompressed grayscale TIFF into canonical `BlackIsZero` `GrayImageU16`.
pub fn read_tiff(path: &Path) -> Result<TiffArtifact> {
    let parsed = parse_first_ifd(path, true)?;
    let m = &parsed.metadata;
    let total_pixels = (m.width as usize)
        .checked_mul(m.height as usize)
        .ok_or_else(|| VisionError::TiffFormat("image dimensions overflow".into()))?;
    let bytes_per_sample = (m.bits_per_sample / 8) as usize;
    let expected_bytes = total_pixels
        .checked_mul(bytes_per_sample)
        .ok_or_else(|| VisionError::TiffFormat("pixel byte count overflow".into()))?;

    let mut file = File::open(path)?;
    let offsets_entry = parsed
        .entries
        .get(&TAG_STRIP_OFFSETS)
        .ok_or_else(|| VisionError::TiffFormat("missing StripOffsets (273)".into()))?;
    let counts_entry = parsed
        .entries
        .get(&TAG_STRIP_BYTE_COUNTS)
        .ok_or_else(|| VisionError::TiffFormat("missing StripByteCounts (279)".into()))?;

    let offsets = read_u32_vec(&mut file, parsed.byte_len, offsets_entry, parsed.endian)?;
    let counts = read_u32_vec(&mut file, parsed.byte_len, counts_entry, parsed.endian)?;
    if offsets.len() != counts.len() || offsets.is_empty() {
        return Err(VisionError::TiffFormat(format!(
            "StripOffsets ({}) and StripByteCounts ({}) mismatch or empty",
            offsets.len(),
            counts.len()
        )));
    }

    let mut pixels = Vec::with_capacity(total_pixels);
    let mut strip_buf = Vec::new();
    let mut read_bytes = 0usize;
    let inv = m.photometric_inverted;

    for (&off, &cnt) in offsets.iter().zip(counts.iter()) {
        let off64 = off as u64;
        let cnt64 = cnt as u64;
        if off64.saturating_add(cnt64) > parsed.byte_len {
            return Err(VisionError::TiffFormat(format!(
                "strip offset {off} + count {cnt} exceeds file size {}",
                parsed.byte_len
            )));
        }
        let remaining = expected_bytes.saturating_sub(read_bytes);
        if remaining == 0 {
            break;
        }
        let to_read = (cnt as usize).min(remaining);
        strip_buf.resize(to_read, 0u8);
        file.seek(SeekFrom::Start(off64))?;
        file.read_exact(&mut strip_buf)?;
        read_bytes += to_read;

        if m.bits_per_sample == 8 {
            for &b in &strip_buf {
                let canon = if inv { 255u8 - b } else { b };
                pixels.push((canon as u16) * 257);
            }
        } else {
            if strip_buf.len() % 2 != 0 {
                return Err(VisionError::TiffFormat(
                    "odd byte count in 16-bit TIFF strip".into(),
                ));
            }
            for pair in strip_buf.chunks_exact(2) {
                let raw = parsed.endian.u16(pair);
                let canon = if inv { u16::MAX - raw } else { raw };
                pixels.push(canon);
            }
        }
    }

    if pixels.len() != total_pixels {
        return Err(VisionError::TiffFormat(format!(
            "decoded {} pixels, expected {total_pixels}",
            pixels.len()
        )));
    }

    let image = GrayImageU16::new(m.width, m.height, pixels)?;
    Ok(TiffArtifact {
        metadata: parsed.metadata,
        image,
    })
}

fn write_tiff_internal(
    path: &Path,
    width: u32,
    height: u32,
    bits: u16,
    raw_data: &[u8],
) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let software = b"nullwake-vision\0";
    // Layout:
    //   0..8: Header ("II", 42, ifd_offset=8)
    //   8..10: Entry count (12 entries)
    //   10..154: 12 * 12-byte IFD entries
    //   154..158: Next IFD offset (0)
    //   158..: Software ASCII string (padded to even)
    //   data_offset..: contiguous pixel strip
    let entry_count: u16 = 12;
    let ifd_offset: u32 = 8;
    let software_offset: u32 = ifd_offset + 2 + (entry_count as u32) * 12 + 4;
    let padded_sw_len = software.len() + (software.len() % 2);
    let data_offset: u32 = software_offset + (padded_sw_len as u32);
    let data_len: u32 = u32::try_from(raw_data.len()).map_err(|_| {
        VisionError::InvalidParameter("TIFF payload exceeds 4 GiB baseline limit".into())
    })?;

    let mut hdr = Vec::with_capacity(data_offset as usize);
    hdr.extend_from_slice(b"II");
    hdr.extend_from_slice(&42u16.to_le_bytes());
    hdr.extend_from_slice(&ifd_offset.to_le_bytes());
    hdr.extend_from_slice(&entry_count.to_le_bytes());

    let push_entry = |buf: &mut Vec<u8>, tag: u16, ftype: u16, count: u32, val_or_off: u32| {
        buf.extend_from_slice(&tag.to_le_bytes());
        buf.extend_from_slice(&ftype.to_le_bytes());
        buf.extend_from_slice(&count.to_le_bytes());
        buf.extend_from_slice(&val_or_off.to_le_bytes());
    };

    // Entries strictly in ascending tag order per TIFF 6.0 spec:
    push_entry(&mut hdr, TAG_IMAGE_WIDTH, 4, 1, width);
    push_entry(&mut hdr, TAG_IMAGE_LENGTH, 4, 1, height);
    push_entry(&mut hdr, TAG_BITS_PER_SAMPLE, 3, 1, bits as u32);
    push_entry(&mut hdr, TAG_COMPRESSION, 3, 1, 1); // Uncompressed
    push_entry(&mut hdr, TAG_PHOTOMETRIC, 3, 1, 1); // Canonical BlackIsZero
    push_entry(&mut hdr, TAG_STRIP_OFFSETS, 4, 1, data_offset);
    push_entry(&mut hdr, TAG_SAMPLES_PER_PIXEL, 3, 1, 1);
    push_entry(&mut hdr, TAG_ROWS_PER_STRIP, 4, 1, height);
    push_entry(&mut hdr, TAG_STRIP_BYTE_COUNTS, 4, 1, data_len);
    push_entry(&mut hdr, TAG_PLANAR_CONFIG, 3, 1, 1);
    push_entry(&mut hdr, TAG_RESOLUTION_UNIT, 3, 1, 1); // No absolute unit
    push_entry(
        &mut hdr,
        TAG_SOFTWARE,
        2,
        software.len() as u32,
        software_offset,
    );

    hdr.extend_from_slice(&0u32.to_le_bytes()); // Next IFD = 0
    hdr.extend_from_slice(software);
    if software.len() % 2 == 1 {
        hdr.push(0);
    }
    debug_assert_eq!(hdr.len(), data_offset as usize);

    let mut file = File::create(path)?;
    file.write_all(&hdr)?;
    file.write_all(raw_data)?;
    file.flush()?;
    Ok(())
}

/// Write a canonical `BlackIsZero` 8-bit uncompressed TIFF_LE file.
pub fn write_tiff_u8(path: &Path, image: &GrayImageU16) -> Result<()> {
    let raw = image.to_u8_linear();
    write_tiff_internal(path, image.width, image.height, 8, &raw)
}

/// Write a canonical `BlackIsZero` 16-bit uncompressed TIFF_LE file.
pub fn write_tiff_u16(path: &Path, image: &GrayImageU16) -> Result<()> {
    let mut raw = Vec::with_capacity(image.pixels.len() * 2);
    for &p in &image.pixels {
        raw.extend_from_slice(&p.to_le_bytes());
    }
    write_tiff_internal(path, image.width, image.height, 16, &raw)
}
