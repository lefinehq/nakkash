//! Unit tests for `src/roughen.rs`.

use vello_cpu::kurbo::{Affine, Rect};

use super::*;
use crate::effect::{Effect, ParamValue, Space};
use crate::pixels::{Pixel, Pixels};
use crate::style::Color;

fn space_identity(width: u16, height: u16) -> Space {
    Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(0.0, 0.0, f64::from(width), f64::from(height))),
        input: None,
        time: 0.0,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    }
}

/// A solid colored rectangle inside a transparent border of margin `pad` px.
fn padded_rect(width: u16, height: u16, pad: u16, straight: [f32; 4]) -> Pixels {
    let mut pixels = Pixels::transparent(width, height);
    let premultiplied: Pixel = [
        straight[0] * straight[3],
        straight[1] * straight[3],
        straight[2] * straight[3],
        straight[3],
    ];
    for y in pad..height.saturating_sub(pad) {
        for x in pad..width.saturating_sub(pad) {
            pixels.data_mut()[usize::from(y) * usize::from(width) + usize::from(x)] = premultiplied;
        }
    }
    pixels
}

fn bits_equal(a: &[Pixel], b: &[Pixel]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.map(f32::to_bits) == y.map(f32::to_bits))
}

#[test]
fn plan_maps_parameters_and_scales_transform() {
    let values = [
        ParamValue::Number(16.0),
        ParamValue::Color(Color::rgba(0.6, 0.2, 0.1, 1.0)),
        ParamValue::Number(3.5),
        ParamValue::Number(0.75),
        ParamValue::Number(200.0),
        ParamValue::Number(50.0),
        ParamValue::Point([12.0, -8.0]),
        ParamValue::Number(4.5),
        ParamValue::Number(180.0),
        ParamValue::Number(42.0),
        ParamValue::Choice(3),
    ];
    let space = Space {
        transform: Affine::scale_non_uniform(2.0, 0.5),
        ..space_identity(100, 100)
    };
    let plan = roughen_edges_plan(&values, &space);
    assert!((plan.border_x - 32.0).abs() < 1e-6);
    assert!((plan.border_y - 8.0).abs() < 1e-6);
    assert_eq!(plan.edge_color, [0.6, 0.2, 0.1]);
    assert!((plan.sharpness - 3.5).abs() < 1e-6);
    assert!((plan.influence - 0.75).abs() < 1e-6);
    // scale=200 => base_cell=50; stretch=50 => factor=2.0 => cell_x=100, cell_y=25.
    assert!((plan.cell_x - 100.0).abs() < 1e-5);
    assert!((plan.cell_y - 25.0).abs() < 1e-5);
    assert_eq!(plan.offset, [12.0, -8.0]);
    assert!((plan.complexity - 4.5).abs() < 1e-6);
    assert!((plan.evolution - 0.5).abs() < 1e-6);
    assert_eq!(plan.seed, 42);
    assert_eq!(plan.edge_type, RoughenEdgeType::Spiky);
}

#[test]
fn zero_border_leaves_pixels_untouched_across_modes() {
    let base = padded_rect(48, 48, 8, [0.2, 0.6, 0.9, 1.0]);
    let space = space_identity(48, 48);
    for choice in 0..=7u8 {
        let mut pixels = base.clone();
        Effect::new(
            "roughen-edges",
            &[
                ("border", ParamValue::Number(0.0)),
                ("edge-type", ParamValue::Choice(choice)),
                ("scale", ParamValue::Number(10.0)),
            ],
        )
        .unwrap()
        .apply(&mut pixels, &space);
        assert!(
            bits_equal(pixels.data(), base.data()),
            "edge-type choice {choice} modified pixels when border == 0"
        );
    }
}

#[test]
fn preserves_interior_outside_and_premultiplied_invariants() {
    let opaque = padded_rect(80, 80, 12, [0.2, 0.5, 0.9, 1.0]);
    let partial = padded_rect(80, 80, 12, [0.2, 0.5, 0.9, 0.8]);
    let space = space_identity(80, 80);

    for choice in 0..=7u8 {
        let mut pixels = opaque.clone();
        Effect::new(
            "roughen-edges",
            &[
                ("border", ParamValue::Number(8.0)),
                ("edge-type", ParamValue::Choice(choice)),
                (
                    "edge-color",
                    ParamValue::Color(Color::rgba(0.9, 0.1, 0.05, 1.0)),
                ),
                ("sharpness", ParamValue::Number(2.0)),
                ("scale", ParamValue::Number(20.0)),
                ("complexity", ParamValue::Number(3.0)),
                ("seed", ParamValue::Number(7.0)),
            ],
        )
        .unwrap()
        .apply(&mut pixels, &space);

        // Outside the original rect stays strictly zero (no spill / halo).
        for y in 0..12 {
            for x in 0..80 {
                assert_eq!(pixels.get(i64::from(x), i64::from(y)), [0.0; 4]);
            }
        }
        // Deep interior of an opaque layer well beyond the 8px border stays full opacity.
        let center = pixels.get(40, 40);
        assert!(
            (center[3] - 1.0).abs() < 1e-5,
            "choice {choice}: deep interior alpha changed to {}",
            center[3]
        );
        if choice != 7 {
            // Non-PhotocopyColor keeps original straight RGB at deep interior.
            let straight = [
                center[0] / center[3],
                center[1] / center[3],
                center[2] / center[3],
            ];
            assert!(
                (straight[0] - 0.2).abs() < 1e-4
                    && (straight[1] - 0.5).abs() < 1e-4
                    && (straight[2] - 0.9).abs() < 1e-4,
                "choice {choice}: deep interior straight RGB changed: {straight:?}"
            );
        }

        // Valid finite premultiplied channels everywhere (both opaque and partial-alpha inputs).
        let mut partial_out = partial.clone();
        Effect::new(
            "roughen-edges",
            &[
                ("border", ParamValue::Number(8.0)),
                ("edge-type", ParamValue::Choice(choice)),
                (
                    "edge-color",
                    ParamValue::Color(Color::rgba(0.9, 0.1, 0.05, 1.0)),
                ),
                ("sharpness", ParamValue::Number(2.0)),
                ("scale", ParamValue::Number(20.0)),
                ("complexity", ParamValue::Number(3.0)),
                ("seed", ParamValue::Number(7.0)),
            ],
        )
        .unwrap()
        .apply(&mut partial_out, &space);

        for (tag, grid) in [("opaque", &pixels), ("partial", &partial_out)] {
            for y in 0..12 {
                for x in 0..80 {
                    assert_eq!(grid.get(i64::from(x), i64::from(y)), [0.0; 4]);
                }
            }
            for (idx, p) in grid.data().iter().enumerate() {
                let a = p[3];
                assert!(
                    a.is_finite() && (0.0..=1.0).contains(&a),
                    "{tag} choice {choice} idx {idx}: {p:?}"
                );
                for &c in &p[..3] {
                    assert!(
                        c.is_finite() && c >= 0.0 && c <= a + 1e-6,
                        "{tag} choice {choice} idx {idx}: invalid premultiplied {p:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn all_eight_edge_types_produce_distinct_outputs_and_honor_edge_color() {
    let base = padded_rect(72, 72, 10, [0.1, 0.3, 0.9, 1.0]);
    let space = space_identity(72, 72);
    let edge_color = Color::rgba(0.95, 0.2, 0.05, 1.0);
    let mut renders = Vec::new();
    for choice in 0..=7u8 {
        let mut pixels = base.clone();
        Effect::new(
            "roughen-edges",
            &[
                ("border", ParamValue::Number(12.0)),
                ("edge-type", ParamValue::Choice(choice)),
                ("edge-color", ParamValue::Color(edge_color)),
                ("scale", ParamValue::Number(32.0)),
                ("complexity", ParamValue::Number(4.0)),
                ("seed", ParamValue::Number(11.0)),
            ],
        )
        .unwrap()
        .apply(&mut pixels, &space);
        renders.push(pixels);
    }

    // All 8 modes produce pairwise distinct outputs.
    for i in 0..8 {
        for j in (i + 1)..8 {
            assert!(
                !bits_equal(renders[i].data(), renders[j].data()),
                "edge-type choices {i} and {j} produced identical pixels"
            );
        }
    }

    // Non-color modes (0, 2, 3, 4, 6) keep original blue hue (`b > r`) on surviving pixels.
    for &choice in &[0usize, 2, 3, 4, 6] {
        let has_tinted = renders[choice]
            .data()
            .iter()
            .any(|p| p[3] > 0.05 && p[0] > p[2] + 0.01 * p[3]);
        assert!(
            !has_tinted,
            "non-color mode {choice} unexpectedly tinted RGB"
        );
    }

    // `roughen-color` (1) and `rusty-color` (5) tint border pixels red (`r > b`) while keeping center blue.
    for &choice in &[1usize, 5] {
        let has_edge_tint = renders[choice]
            .data()
            .iter()
            .any(|p| p[3] > 0.05 && p[0] > p[2] + 0.1 * p[3]);
        assert!(has_edge_tint, "color mode {choice} did not tint border");
        let center = renders[choice].get(36, 36);
        assert!(
            center[2] > center[0],
            "color mode {choice} over-tinted center: {center:?}"
        );
    }

    // `photocopy-color` (7) fills surviving pixels with `edge-color`.
    let center = renders[7].get(36, 36);
    assert!(
        (center[0] - 0.95).abs() < 1e-4 && (center[1] - 0.2).abs() < 1e-4,
        "photocopy-color did not fill interior with edge-color: {center:?}"
    );
}

#[test]
fn sharpness_influence_seed_evolution_offset_complexity_stretch_and_scale() {
    let base = padded_rect(80, 80, 10, [1.0, 1.0, 1.0, 1.0]);
    let space = space_identity(80, 80);
    let run = |extra: &[(&str, ParamValue)]| -> Pixels {
        let mut p = base.clone();
        let mut params: Vec<(&str, ParamValue)> = vec![
            ("border", ParamValue::Number(12.0)),
            ("scale", ParamValue::Number(40.0)),
            ("complexity", ParamValue::Number(3.0)),
            ("seed", ParamValue::Number(5.0)),
        ];
        params.extend_from_slice(extra);
        Effect::new("roughen-edges", &params)
            .unwrap()
            .apply(&mut p, &space);
        p
    };

    // Sharpness: higher sharpness has fewer semi-transparent border pixels than sharpness=0.
    let soft = run(&[("sharpness", ParamValue::Number(0.0))]);
    let crisp = run(&[("sharpness", ParamValue::Number(8.0))]);
    let mid_alpha_count = |px: &Pixels| {
        px.data()
            .iter()
            .filter(|p| p[3] > 0.05 && p[3] < 0.95)
            .count()
    };
    assert!(
        mid_alpha_count(&crisp) < mid_alpha_count(&soft),
        "crisp ({}) should have fewer partial-alpha pixels than soft ({})",
        mid_alpha_count(&crisp),
        mid_alpha_count(&soft)
    );

    // Influence=0 removes fractal irregularity and ignores seed changes.
    let smooth_s1 = run(&[
        ("influence", ParamValue::Number(0.0)),
        ("seed", ParamValue::Number(1.0)),
    ]);
    let smooth_s9 = run(&[
        ("influence", ParamValue::Number(0.0)),
        ("seed", ParamValue::Number(9.0)),
    ]);
    assert!(bits_equal(smooth_s1.data(), smooth_s9.data()));

    // Influence=1 depends on seed, evolution, offset, scale, complexity, and stretch.
    let baseline = run(&[]);
    assert!(bits_equal(baseline.data(), run(&[]).data())); // deterministic
    assert!(!bits_equal(
        baseline.data(),
        run(&[("seed", ParamValue::Number(99.0))]).data()
    ));
    assert!(!bits_equal(
        baseline.data(),
        run(&[("evolution", ParamValue::Number(90.0))]).data()
    ));
    assert!(!bits_equal(
        baseline.data(),
        run(&[("offset", ParamValue::Point([25.0, -15.0]))]).data()
    ));
    assert!(!bits_equal(
        baseline.data(),
        run(&[("scale", ParamValue::Number(240.0))]).data()
    ));
    assert!(!bits_equal(
        baseline.data(),
        run(&[("stretch", ParamValue::Number(80.0))]).data()
    ));
    assert!(!bits_equal(
        baseline.data(),
        run(&[("stretch", ParamValue::Number(-80.0))]).data()
    ));

    // Fractional complexity differs smoothly from bounding integer octaves.
    let c2 = run(&[
        ("complexity", ParamValue::Number(2.0)),
        ("scale", ParamValue::Number(20.0)),
    ]);
    let c25 = run(&[
        ("complexity", ParamValue::Number(2.5)),
        ("scale", ParamValue::Number(20.0)),
    ]);
    let c3 = run(&[
        ("complexity", ParamValue::Number(3.0)),
        ("scale", ParamValue::Number(20.0)),
    ]);
    assert!(!bits_equal(c2.data(), c25.data()));
    assert!(!bits_equal(c25.data(), c3.data()));

    // Positive stretch elongates noise along x (top border varies slower along x than along y near corner).
    let horiz = run(&[
        ("stretch", ParamValue::Number(90.0)),
        ("sharpness", ParamValue::Number(0.0)),
    ]);
    let vert = run(&[
        ("stretch", ParamValue::Number(-90.0)),
        ("sharpness", ParamValue::Number(0.0)),
    ]);
    let row_grad = |px: &Pixels| -> f32 {
        (14..66)
            .map(|x| (px.get(x + 1, 12)[3] - px.get(x, 12)[3]).abs())
            .sum()
    };
    assert!(
        row_grad(&horiz) < row_grad(&vert),
        "horizontal stretch row gradient {} should be lower than vertical stretch {}",
        row_grad(&horiz),
        row_grad(&vert)
    );
}

#[test]
fn scaled_space_scales_border_and_keeps_layer_fractal_aligned() {
    let base = padded_rect(80, 80, 12, [1.0, 0.5, 0.2, 1.0]);
    let unscaled = space_identity(80, 80);
    let doubled = Space {
        transform: Affine::scale(2.0),
        bounds: Some(Rect::new(0.0, 0.0, 40.0, 40.0)),
        ..unscaled.clone()
    };

    let mut out_1x = base.clone();
    Effect::new("roughen-edges", &[("border", ParamValue::Number(6.0))])
        .unwrap()
        .apply(&mut out_1x, &unscaled);

    let mut out_2x = base;
    Effect::new("roughen-edges", &[("border", ParamValue::Number(6.0))])
        .unwrap()
        .apply(&mut out_2x, &doubled);

    assert!(!bits_equal(out_1x.data(), out_2x.data()));
    // At 2x scale, 6 layer px = 12 grid px, reaching deeper than 6 grid px at 1x scale.
    let eroded_1x = out_1x
        .data()
        .iter()
        .filter(|p| p[3] > 0.0 && p[3] < 0.99)
        .count();
    let eroded_2x = out_2x
        .data()
        .iter()
        .filter(|p| p[3] > 0.0 && p[3] < 0.99)
        .count();
    assert!(
        eroded_2x > eroded_1x,
        "2x scale should widen border band in grid px ({eroded_2x} vs {eroded_1x})"
    );
}
