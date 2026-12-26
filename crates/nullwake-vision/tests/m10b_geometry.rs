//! Synthetic-first calibration and unit tests for M10B geometry & rectification modules.

use nullwake_vision::{
    estimate_similarity_to_all, estimate_text_wave, extract_memo_layout, flatten_illumination,
    fuse_bracket_images, gaussian_blur, render_teletype_lines, FlattenConfig, FlattenMode,
    GrayImageU16, HdrFusionConfig, OcclusionMask, OcclusionMaskSpec, Point2D, Polygon, Rect,
    RectificationConfig, SimilaritySearchConfig, OCCLUSION_MASK_SCHEMA_VERSION,
};

#[test]
fn flatten_ratio_reduces_stepped_illumination_variance() {
    let w = 240u32;
    let h = 140u32;
    let clean = render_teletype_lines(w, h, &["FORT WORTH", "TEX. 1947", "BALLOONS"], 2);
    let blurred = gaussian_blur(&clean, w, h, 1.0);
    let pixels: Vec<u16> = (0..(w * h))
        .map(|i| {
            let x = (i % w) as f64 / (w as f64);
            let y = (i / w) as f64 / (h as f64);
            let step = if y < 0.45 { 0.55 } else { 1.0 };
            let ramp = 0.7 + 0.5 * x;
            (blurred[i as usize] * step * ramp)
                .clamp(0.0, 1.0)
                .mul_add(65535.0, 0.0)
                .round() as u16
        })
        .collect();
    let img = GrayImageU16::new(w, h, pixels).unwrap();
    let (_flat, stats) = flatten_illumination(
        &img,
        &FlattenConfig {
            radius_px: 24,
            mode: FlattenMode::Ratio,
            output_gain: 1.0,
        },
    )
    .unwrap();
    assert!(
        stats.background_std_reduction_pct >= 80.0,
        "expected >= 80% background std reduction, got {}",
        stats.background_std_reduction_pct
    );
}

#[test]
fn curved_wave_rectification_and_layout_extraction_with_occlusion() {
    let w = 420u32;
    let h = 240u32;
    // Scale=2 -> char_w = 12 px, line_h = 20 px -> add manual spacing of 30 px line pitch via blank rows.
    let base = render_teletype_lines(
        w,
        h,
        &[
            "RAMEY MEMO TEST LINE",
            "",
            "FORT WORTH TEXAS USA",
            "",
            "WEATHER BALLOON DEMO",
            "",
            "EIGHTH AIR FORCE MSG",
            "",
            "FINAL TELETYPE LINE.",
        ],
        2,
    );
    let blurred = gaussian_blur(&base, w, h, 0.9);
    let wave = |x: f64| -> f64 { 12.0 * (std::f64::consts::TAU * x / (w as f64)).sin() };

    // Apply known vertical fold wave to the synthetic memo.
    let mut warped_px = vec![0u16; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let sy = (y as f64) - wave(x as f64);
            let syi = sy.round().clamp(0.0, (h - 1) as f64) as usize;
            let v = blurred[syi * (w as usize) + (x as usize)];
            warped_px[(y * w + x) as usize] = (v * 65535.0).round() as u16;
        }
    }
    let img = GrayImageU16::new(w, h, warped_px).unwrap();
    let spec = OcclusionMaskSpec {
        schema_version: OCCLUSION_MASK_SCHEMA_VERSION.into(),
        description: Some("synthetic finger occlusion on left edge".into()),
        polygons: vec![Polygon {
            label: "left_finger".into(),
            vertices: vec![
                Point2D { x: 0.0, y: 0.0 },
                Point2D { x: 55.0, y: 0.0 },
                Point2D {
                    x: 55.0,
                    y: h as f64,
                },
                Point2D {
                    x: 0.0,
                    y: h as f64,
                },
            ],
        }],
        dark_border_threshold_u16: None,
        bright_scratch_threshold_u16: None,
    };
    let mask = OcclusionMask::from_spec(&img, &spec).unwrap();
    let (flat, _) = flatten_illumination(
        &img,
        &FlattenConfig {
            radius_px: 20,
            mode: FlattenMode::Ratio,
            output_gain: 1.0,
        },
    )
    .unwrap();

    let model = estimate_text_wave(
        &flat,
        Some(&mask),
        &RectificationConfig {
            roi: Rect {
                x: 0,
                y: 0,
                width: w,
                height: h,
            },
            num_strips: 12,
            max_strip_dy_px: 28,
            vertical_margin_px: 0,
        },
    )
    .unwrap();
    let rectified = model.rectify_image(&flat).unwrap();
    let rect_mask = model.rectify_mask(&mask).unwrap();
    let layout = extract_memo_layout(&rectified, Some(&rect_mask), 26, (8, 22)).unwrap();

    assert_eq!(
        layout.detected_lines.len(),
        5,
        "expected 5 text lines, got {:#?}",
        layout.detected_lines
    );
    let lp = layout.median_line_pitch_px.expect("line pitch");
    assert!(
        (lp - 40.0).abs() <= 2.5,
        "expected line pitch ~40 px (two 20px rows), got {lp}"
    );
    let cp = layout.median_char_pitch_px.expect("char pitch");
    assert!(
        (cp - 12.0).abs() <= 2.0,
        "expected char pitch ~12 px, got {cp}"
    );
}

#[test]
fn similarity_alignment_recovers_zoomed_crop_transform() {
    let aw = 400u32;
    let ah = 240u32;
    let base = render_teletype_lines(
        aw,
        ah,
        &[
            "HEADQUARTERS EIGHTH AIR FORCE",
            "FORT WORTH, TEXAS, JULY 1947",
            "VIEWING OF THE WEATHER BALLOON",
        ],
        2,
    );
    let blurred = gaussian_blur(&base, aw, ah, 1.0);
    let all_img = GrayImageU16::new(
        aw,
        ah,
        blurred
            .iter()
            .map(|&v| (v * 65535.0).round() as u16)
            .collect(),
    )
    .unwrap();

    // Synthesize a 1.60x zoomed, +0.5 deg rotated crop originating at (tx=90, ty=50).
    let true_scale = 1.60;
    let true_ang = 0.5f64;
    let true_tx = 90.0;
    let true_ty = 50.0;
    let (sa, ca) = true_ang.to_radians().sin_cos();
    let pw = 320u32;
    let ph = 200u32;
    let mut pass_px = Vec::with_capacity((pw * ph) as usize);
    for y in 0..ph {
        for x in 0..pw {
            let ax = true_tx + ((x as f64) * ca - (y as f64) * sa) / true_scale;
            let ay = true_ty + ((x as f64) * sa + (y as f64) * ca) / true_scale;
            let v = all_img.sample_bilinear(ax, ay);
            pass_px.push((v * 65535.0).round() as u16);
        }
    }
    let pass_img = GrayImageU16::new(pw, ph, pass_px).unwrap();

    let rep = estimate_similarity_to_all(
        &all_img,
        &pass_img,
        &SimilaritySearchConfig {
            scale_min: 1.45,
            scale_max: 1.75,
            scale_step: 0.05,
            angle_min_deg: -1.0,
            angle_max_deg: 1.0,
            angle_step_deg: 0.5,
            coarse_all_width: 200,
        },
    )
    .unwrap();

    assert!(
        rep.refined_ncc > 0.95,
        "expected refined_ncc > 0.95, got {}",
        rep.refined_ncc
    );
    assert!(
        (rep.transform.scale - true_scale).abs() <= 0.03,
        "scale err: got {} vs {true_scale}",
        rep.transform.scale
    );
    assert!(
        (rep.transform.tx - true_tx).abs() <= 3.0 && (rep.transform.ty - true_ty).abs() <= 3.0,
        "translation err: got ({}, {}) vs ({true_tx}, {true_ty})",
        rep.transform.tx,
        rep.transform.ty
    );
}

#[test]
fn quality_gated_hdr_fusion_excludes_corrupted_frame() {
    let w = 128u32;
    let h = 96u32;
    let text = render_teletype_lines(w, h, &["GOOD FRAME", "CLEAN TEXT"], 2);
    let ref_img = GrayImageU16::new(
        w,
        h,
        text.iter().map(|&v| (v * 65535.0).round() as u16).collect(),
    )
    .unwrap();
    let bad_text = render_teletype_lines(w, h, &["BAD NOISE!", "XXXX ZZZZ"], 2);
    let bad_img = GrayImageU16::new(
        w,
        h,
        bad_text
            .iter()
            .map(|&v| (v * 65535.0).round() as u16)
            .collect(),
    )
    .unwrap();
    let frames = vec![
        (55, "bad.tif".into(), "sha-bad".into(), bad_img),
        (70, "ref.tif".into(), "sha-ref".into(), ref_img.clone()),
        (80, "good.tif".into(), "sha-good".into(), ref_img),
    ];
    let cfg = HdrFusionConfig {
        reference_step: 70,
        min_ncc_after: Some(0.85),
        max_residual_mad: Some(0.05),
        diagnose_quadrants: true,
        ..HdrFusionConfig::default()
    };
    let (_fused, summary) = fuse_bracket_images("GATE-TEST", &frames, &cfg).unwrap();
    assert_eq!(summary.frame_count, 3);
    assert_eq!(summary.included_frame_count, 2);
    assert!(!summary.frames[0].included_in_fusion);
    assert!(summary.frames[0].exclusion_reason.is_some());
    assert!(summary.frames[1].included_in_fusion);
    assert!(summary.frames[2].included_in_fusion);
    assert_eq!(summary.frames[0].quadrant_shifts.len(), 4);
}

#[test]
fn vfold_radon_rectification_straightens_steep_crease() {
    let w = 480u32;
    let h = 280u32;
    let base = render_teletype_lines(
        w,
        h,
        &[
            "VIEWING OF THE DISC MSG",
            "",
            "AT FORT WORTH TEXAS USA",
            "",
            "EIGHTH AIR FORCE OFFICE",
            "",
            "WEATHER BALLOONS REPORT",
            "",
            "END OF TELEGRAM MESSAGE",
        ],
        2,
    );
    let blurred = gaussian_blur(&base, w, h, 0.9);
    let x_fold = 210.0;
    let ml = -0.07;
    let mr = 0.18;
    let fold_fn = |x: f64| -> f64 {
        if x < x_fold {
            ml * (x - x_fold)
        } else {
            mr * (x - x_fold)
        }
    };
    let mut warped = vec![0u16; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let sy = ((y as f64) - fold_fn(x as f64))
                .round()
                .clamp(0.0, (h - 1) as f64) as usize;
            warped[(y * w + x) as usize] =
                (blurred[sy * (w as usize) + (x as usize)] * 65535.0).round() as u16;
        }
    }
    let img = GrayImageU16::new(w, h, warped).unwrap();
    let (flat, _) = flatten_illumination(
        &img,
        &FlattenConfig {
            radius_px: 20,
            mode: FlattenMode::Ratio,
            output_gain: 1.0,
        },
    )
    .unwrap();
    let model = estimate_text_wave(
        &flat,
        None,
        &RectificationConfig {
            roi: Rect {
                x: 0,
                y: 0,
                width: w,
                height: h,
            },
            num_strips: 14,
            max_strip_dy_px: 60,
            vertical_margin_px: 0,
        },
    )
    .unwrap();
    let fm = model.fold_model.as_ref().expect("fold_model present");
    assert_eq!(fm.mode, "v_fold", "expected v_fold, got {fm:#?}");
    assert!(
        (fm.slope_left - ml).abs() <= 0.025,
        "slope_left got {} vs {ml}",
        fm.slope_left
    );
    assert!(
        (fm.slope_right - mr).abs() <= 0.025,
        "slope_right got {} vs {mr}",
        fm.slope_right
    );

    let rectified = model.rectify_image(&flat).unwrap();
    let layout = extract_memo_layout(&rectified, None, 26, (8, 22)).unwrap();
    assert_eq!(
        layout.detected_lines.len(),
        5,
        "expected 5 straightened lines, got {:#?}",
        layout.detected_lines
    );
    let lp = layout.median_line_pitch_px.expect("line pitch");
    assert!(
        (lp - 40.0).abs() <= 2.5,
        "expected line pitch ~40, got {lp}"
    );
    let cp = layout.median_char_pitch_px.expect("char pitch");
    assert!(
        (cp - 12.0).abs() <= 2.0,
        "expected char pitch ~12, got {cp}"
    );
}
