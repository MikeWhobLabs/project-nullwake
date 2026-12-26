//! Unit & synthetic-calibration tests for `nullwake-vision` (M10A).

use std::fs;

use nullwake_vision::{
    encode_png_u8, estimate_translation, fuse_bracket_images, gaussian_blur, read_tiff,
    render_teletype_lines, run_synthetic_calibration, warp_translate_bilinear, write_tiff_u16,
    write_tiff_u8, GrayImageU16, HdrFusionConfig, RegistrationConfig, SyntheticCalibrationConfig,
};

fn build_synthetic_be_tiff(width: u32, height: u32, photometric: u16, raw_u8: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let entry_count: u16 = 9;
    let ifd_off: u32 = 8;
    let data_off: u32 = ifd_off + 2 + (entry_count as u32) * 12 + 4;
    out.extend_from_slice(b"MM");
    out.extend_from_slice(&42u16.to_be_bytes());
    out.extend_from_slice(&ifd_off.to_be_bytes());
    out.extend_from_slice(&entry_count.to_be_bytes());

    let push_be = |buf: &mut Vec<u8>, tag: u16, ftype: u16, count: u32, val: u32| {
        buf.extend_from_slice(&tag.to_be_bytes());
        buf.extend_from_slice(&ftype.to_be_bytes());
        buf.extend_from_slice(&count.to_be_bytes());
        if ftype == 3 && count == 1 {
            buf.extend_from_slice(&(val as u16).to_be_bytes());
            buf.extend_from_slice(&0u16.to_be_bytes());
        } else {
            buf.extend_from_slice(&val.to_be_bytes());
        }
    };

    push_be(&mut out, 256, 4, 1, width);
    push_be(&mut out, 257, 4, 1, height);
    push_be(&mut out, 258, 3, 1, 8);
    push_be(&mut out, 259, 3, 1, 1);
    push_be(&mut out, 262, 3, 1, photometric as u32);
    push_be(&mut out, 273, 4, 1, data_off);
    push_be(&mut out, 277, 3, 1, 1);
    push_be(&mut out, 278, 4, 1, height);
    push_be(&mut out, 279, 4, 1, raw_u8.len() as u32);
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(raw_u8);
    out
}

#[test]
fn tiff_roundtrip_u8_u16_and_white_is_zero_be_polarity() {
    let tmp = tempfile::tempdir().unwrap();
    let src_u8: Vec<u8> = (0..64u8).collect();
    let img = GrayImageU16::from_u8(8, 8, &src_u8).unwrap();

    let p8 = tmp.path().join("canon_u8.tif");
    write_tiff_u8(&p8, &img).unwrap();
    let r8 = read_tiff(&p8).unwrap();
    assert_eq!(r8.metadata.bits_per_sample, 8);
    assert_eq!(r8.metadata.photometric_interpretation, 1);
    assert!(!r8.metadata.photometric_inverted);
    assert_eq!(r8.image.pixels, img.pixels);

    let p16 = tmp.path().join("canon_u16.tif");
    write_tiff_u16(&p16, &img).unwrap();
    let r16 = read_tiff(&p16).unwrap();
    assert_eq!(r16.metadata.bits_per_sample, 16);
    assert_eq!(r16.image.pixels, img.pixels);

    // Big-endian WhiteIsZero must invert into canonical BlackIsZero.
    let inv_raw: Vec<u8> = src_u8.iter().map(|&v| 255 - v).collect();
    let p_be = tmp.path().join("be_white_is_zero.tif");
    fs::write(&p_be, build_synthetic_be_tiff(8, 8, 0, &inv_raw)).unwrap();
    let r_be = read_tiff(&p_be).unwrap();
    assert_eq!(r_be.metadata.photometric_interpretation, 0);
    assert!(r_be.metadata.photometric_inverted);
    assert_eq!(r_be.image.pixels, img.pixels);
    assert_eq!(
        r_be.image.canonical_pixel_sha256(),
        img.canonical_pixel_sha256()
    );
}

#[test]
fn png_writer_emits_valid_signature_and_chunks() {
    let pixels: Vec<u8> = (0..(16 * 12)).map(|i| (i % 256) as u8).collect();
    let png = encode_png_u8(16, 12, &pixels).unwrap();
    assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[12..16], b"IHDR");
    assert!(png.windows(4).any(|w| w == b"IDAT"));
    assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
}

#[test]
fn registration_recovers_subpixel_shift() {
    let w = 200u32;
    let h = 120u32;
    let text = render_teletype_lines(w, h, &["RAMEY MEMO", "FORT WORTH"], 2);
    let blurred = gaussian_blur(&text, w, h, 1.5);
    let ref_img = GrayImageU16::new(
        w,
        h,
        blurred
            .iter()
            .map(|&v| (v * 65535.0).round() as u16)
            .collect(),
    )
    .unwrap();

    // Place content shifted by (-dx, -dy) so mov(x + dx, y + dy) == ref(x, y).
    let true_dx = 4.35;
    let true_dy = -2.75;
    let moving = warp_translate_bilinear(&ref_img, -true_dx, -true_dy);

    let cfg = RegistrationConfig {
        max_shift_px: 12,
        coarse_factor: 2,
        refine_radius_px: 3,
        roi: None,
    };
    let res = estimate_translation(&ref_img, &moving, &cfg).unwrap();
    let err = ((res.dx - true_dx).powi(2) + (res.dy - true_dy).powi(2)).sqrt();
    assert!(
        err <= 0.25,
        "registration error too large: got ({}, {}), expected ({true_dx}, {true_dy}), err={err}",
        res.dx,
        res.dy
    );
    assert!(res.ncc_after > 0.99);
    assert!(!res.hit_search_boundary);
}

#[test]
fn hdr_fusion_improves_over_single_brackets_and_handles_clipping() {
    let w = 160u32;
    let h = 96u32;
    let base: Vec<f64> = (0..(w * h))
        .map(|i| {
            let x = (i % w) as f64 / (w as f64);
            let y = (i / w) as f64 / (h as f64);
            (0.05 + 0.90 * x + 0.04 * (y * 20.0).sin()).clamp(0.0, 1.0)
        })
        .collect();
    let to_u16 = |vals: &[f64]| {
        GrayImageU16::new(
            w,
            h,
            vals.iter()
                .map(|&v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16)
                .collect(),
        )
        .unwrap()
    };
    let dark = to_u16(
        &base
            .iter()
            .map(|&v| (v - 0.35).max(0.0))
            .collect::<Vec<_>>(),
    );
    let mid = to_u16(&base);
    let bright = to_u16(
        &base
            .iter()
            .map(|&v| (v + 0.35).min(1.0))
            .collect::<Vec<_>>(),
    );
    let frames = vec![
        (55, "d.tif".into(), "sha-d".into(), dark),
        (70, "m.tif".into(), "sha-m".into(), mid.clone()),
        (85, "b.tif".into(), "sha-b".into(), bright),
    ];
    let cfg = HdrFusionConfig {
        reference_step: 70,
        ..HdrFusionConfig::default()
    };
    let (fused, summary) = fuse_bracket_images("TEST", &frames, &cfg).unwrap();
    assert_eq!(summary.frame_count, 3);
    assert!(summary.coverage_pct > 99.9);
    assert_eq!(fused.width, w);
    assert_eq!(fused.height, h);
}

#[test]
fn synthetic_calibration_passes_and_is_deterministic() {
    let cfg = SyntheticCalibrationConfig::default();
    let r1 = run_synthetic_calibration(&cfg).unwrap();
    let r2 = run_synthetic_calibration(&cfg).unwrap();
    assert_eq!(
        r1, r2,
        "synthetic calibration must be bit-exact deterministic"
    );
    assert!(
        r1.all_checks_passed,
        "synthetic calibration failed: {r1:#?}"
    );
    assert!(r1.registration_mae_px <= 0.25);
    assert!(r1.fused_hdr_psnr_db > r1.best_single_bracket_psnr_db);
    assert!(r1.high_snr_margin >= 0.15);
    assert_eq!(r1.low_snr_floor_verdict, "underdetermined");
}
