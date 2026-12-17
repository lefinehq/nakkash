use vello_cpu::kurbo::Affine;

use super::*;
use crate::style::Color;

fn square_canvas(size: u16, margin: u16, rgb: [f32; 3]) -> Pixels {
    let w = usize::from(size);
    let m = usize::from(margin);
    let limit = w - m;
    Pixels::made(size, size, |i| {
        let (x, y) = (i % w, i / w);
        if (m..limit).contains(&x) && (m..limit).contains(&y) {
            [rgb[0], rgb[1], rgb[2], 1.0]
        } else {
            [0.0; 4]
        }
    })
}

struct Args {
    border: f32,
    color: [f32; 3],
    sharpness: f32,
    influence: f32,
    scale: f32,
    stretch: f32,
    offset: [f32; 2],
    complexity: f32,
    evolution: f32,
    seed: f32,
    edge: u8,
}

impl Default for Args {
    fn default() -> Self {
        Self {
            border: 24.0,
            color: [0.6, 0.2, 0.0],
            sharpness: 1.0,
            influence: 1.0,
            scale: 0.2,
            stretch: 0.0,
            offset: [0.0, 0.0],
            complexity: 2.0,
            evolution: 0.0,
            seed: 0.0,
            edge: 0,
        }
    }
}

fn params(a: Args) -> [ParamValue; 11] {
    [
        ParamValue::Number(a.border),
        ParamValue::Color(Color::rgba(a.color[0], a.color[1], a.color[2], 1.0)),
        ParamValue::Number(a.sharpness),
        ParamValue::Number(a.influence),
        ParamValue::Number(a.scale),
        ParamValue::Number(a.stretch),
        ParamValue::Point(a.offset),
        ParamValue::Number(a.complexity),
        ParamValue::Number(a.evolution),
        ParamValue::Number(a.seed),
        ParamValue::Choice(a.edge),
    ]
}

fn assert_premultiplied_valid(pixels: &Pixels) {
    for (i, p) in pixels.data().iter().enumerate() {
        assert!(
            p.iter().all(|c| c.is_finite()),
            "pixel {i} has non-finite channel: {p:?}"
        );
        let a = p[3];
        assert!(
            (0.0..=1.0).contains(&a),
            "pixel {i} alpha out of range: {a}"
        );
        for c in 0..3 {
            assert!(
                p[c] >= 0.0 && p[c] <= a + 1e-6,
                "pixel {i} channel {c} violates premultiplied invariant: {p:?}"
            );
        }
    }
}

fn total_diff(a: &Pixels, b: &Pixels) -> f32 {
    a.data()
        .iter()
        .zip(b.data())
        .map(|(p, q)| (0..4).map(|c| (p[c] - q[c]).abs()).sum::<f32>())
        .sum()
}

#[test]
fn zero_border_is_an_exact_no_op() {
    let base = square_canvas(48, 12, [0.9, 0.25, 0.4]);
    let mut out = base.clone();
    roughen_edges(
        &mut out,
        &params(Args {
            border: 0.0,
            color: [0.1, 0.8, 0.2],
            sharpness: 2.0,
            scale: 0.5,
            stretch: 0.3,
            offset: [4.0, -3.0],
            complexity: 4.0,
            evolution: 90.0,
            seed: 5.0,
            edge: 3,
            ..Args::default()
        }),
        &Space::default(),
    );
    assert_eq!(out.data(), base.data());
}

#[test]
fn zero_influence_smoothly_rounds_corners_and_preserves_interior_and_background() {
    let base = square_canvas(96, 24, [0.8, 0.3, 0.2]);
    let mut out = base.clone();
    roughen_edges(
        &mut out,
        &params(Args {
            border: 32.0,
            sharpness: 6.0,
            influence: 0.0,
            scale: 1.0,
            ..Args::default()
        }),
        &Space::default(),
    );
    assert_premultiplied_valid(&out);

    // Far outside the blur reach stays transparent.
    assert_eq!(out.get(2, 2), [0.0; 4]);
    assert_eq!(out.get(93, 93), [0.0; 4]);
    // Deep interior stays completely opaque with untouched colour.
    assert_eq!(out.get(48, 48), [0.8, 0.3, 0.2, 1.0]);
    // 90-degree corners round inward smoothly without noise.
    assert!(out.get(24, 24)[3] < 0.1, "corner should be rounded inward");
    // Symmetric across all four corners when influence == 0.
    assert!((out.get(24, 24)[3] - out.get(71, 24)[3]).abs() < 1e-5);
    assert!((out.get(24, 24)[3] - out.get(24, 71)[3]).abs() < 1e-5);
    assert!((out.get(24, 24)[3] - out.get(71, 71)[3]).abs() < 1e-5);
    // Mid-side edge remains near 0.5 without shrinking away.
    assert!(out.get(48, 25)[3] > 0.8);
}

#[test]
fn all_eight_edge_modes_produce_distinct_valid_outputs_and_colour_modes_tint_border() {
    let base = square_canvas(128, 36, [0.2, 0.6, 0.9]);
    let tint = [0.95, 0.15, 0.05];
    let mut outputs = Vec::new();
    for edge in 0..8u8 {
        let mut out = base.clone();
        roughen_edges(
            &mut out,
            &params(Args {
                border: 28.0,
                color: tint,
                sharpness: 2.0,
                scale: 0.25,
                offset: [1.5, 2.5],
                complexity: 4.0,
                evolution: 35.0,
                seed: 11.0,
                edge,
                ..Args::default()
            }),
            &Space::default(),
        );
        assert_premultiplied_valid(&out);
        // Far exterior stays empty; deep interior (> 4 * sigma) keeps original colour.
        assert_eq!(
            out.get(1, 1),
            [0.0; 4],
            "edge mode {edge} leaked to background"
        );
        assert_eq!(
            out.get(64, 64),
            [0.2, 0.6, 0.9, 1.0],
            "edge mode {edge} altered deep interior"
        );
        // Edge boundary actually changed from base.
        assert!(
            total_diff(&out, &base) > 10.0,
            "edge mode {edge} changed too little"
        );
        outputs.push(out);
    }

    // All 8 edge modes produce distinct pixel patterns.
    for i in 0..outputs.len() {
        for j in (i + 1)..outputs.len() {
            assert!(
                total_diff(&outputs[i], &outputs[j]) > 1.0,
                "edge modes {i} and {j} produced identical output"
            );
        }
    }

    // Colour modes (1: roughen-color, 5: rusty-color, 7: photocopy-color) inject
    // red tint along the border while non-colour modes preserve straight RGB.
    for &colour_mode in &[1usize, 5, 7] {
        let tinted_border = outputs[colour_mode].data().iter().any(|p| {
            let a = p[3];
            a > 0.05 && (p[0] / a) > 0.55 && (p[2] / a) < 0.6
        });
        assert!(
            tinted_border,
            "colour edge mode {colour_mode} did not tint boundary pixels toward edge color"
        );
    }
    for &alpha_only_mode in &[0usize, 2, 3, 4, 6] {
        let has_wrong_tint = outputs[alpha_only_mode].data().iter().any(|p| {
            let a = p[3];
            a > 0.05 && ((p[0] / a) - 0.2).abs() > 0.03
        });
        assert!(
            !has_wrong_tint,
            "non-colour edge mode {alpha_only_mode} unexpectedly shifted straight RGB"
        );
    }
}

#[test]
fn stretch_distorts_noise_horizontally_or_vertically() {
    let base = square_canvas(96, 20, [0.5, 0.5, 0.5]);
    let run = |stretch: f32| {
        let mut out = base.clone();
        roughen_edges(
            &mut out,
            &params(Args {
                sharpness: 2.0,
                scale: 0.15,
                stretch,
                complexity: 3.0,
                seed: 2.0,
                ..Args::default()
            }),
            &Space::default(),
        );
        out
    };
    let horiz = run(0.8);
    let vert = run(-0.8);
    let neutral = run(0.0);
    assert!(total_diff(&horiz, &neutral) > 5.0);
    assert!(total_diff(&vert, &neutral) > 5.0);
    assert!(total_diff(&horiz, &vert) > 5.0);

    // Measure horizontal vs vertical edge variation along top/left edges.
    let top_row_diff = |img: &Pixels| -> f32 {
        (24..72)
            .map(|x| (img.get(x as i64, 20)[3] - img.get(x as i64 - 1, 20)[3]).abs())
            .sum()
    };
    let left_col_diff = |img: &Pixels| -> f32 {
        (24..72)
            .map(|y| (img.get(20, y as i64)[3] - img.get(20, y as i64 - 1)[3]).abs())
            .sum()
    };
    // Positive stretch elongates cells horizontally -> smoother across rows than columns.
    assert!(top_row_diff(&horiz) < top_row_diff(&vert));
    assert!(left_col_diff(&vert) < left_col_diff(&horiz));
}

#[test]
fn sharpness_scale_offset_complexity_evolution_seed_and_transform_all_affect_result() {
    let base = square_canvas(96, 22, [0.4, 0.7, 0.3]);
    let eval_with = |mut p: [ParamValue; 11], transform: Affine| {
        let mut out = base.clone();
        let space = Space {
            transform,
            ..Space::default()
        };
        roughen_edges(&mut out, &p, &space);
        // Also ensure deterministic repeatability.
        let mut out2 = base.clone();
        let _ = &mut p;
        roughen_edges(&mut out2, &p, &space);
        assert_eq!(out.data(), out2.data());
        out
    };

    let d_params = params(Args::default());
    let ref_out = eval_with(d_params, Affine::IDENTITY);

    let mut sharp = d_params;
    sharp[2] = ParamValue::Number(8.0);
    assert!(total_diff(&ref_out, &eval_with(sharp, Affine::IDENTITY)) > 5.0);

    let mut scaled = d_params;
    scaled[4] = ParamValue::Number(0.8);
    assert!(total_diff(&ref_out, &eval_with(scaled, Affine::IDENTITY)) > 5.0);

    let mut shifted = d_params;
    shifted[6] = ParamValue::Point([25.0, -15.0]);
    assert!(total_diff(&ref_out, &eval_with(shifted, Affine::IDENTITY)) > 5.0);

    let mut complex = d_params;
    complex[7] = ParamValue::Number(6.5);
    assert!(total_diff(&ref_out, &eval_with(complex, Affine::IDENTITY)) > 1.0);

    let mut evolved = d_params;
    evolved[8] = ParamValue::Number(180.0);
    assert!(total_diff(&ref_out, &eval_with(evolved, Affine::IDENTITY)) > 5.0);

    let mut reseeded = d_params;
    reseeded[9] = ParamValue::Number(42.0);
    assert!(total_diff(&ref_out, &eval_with(reseeded, Affine::IDENTITY)) > 5.0);

    let xform =
        Affine::translate((12.0, 8.0)) * Affine::rotate(0.4) * Affine::scale_non_uniform(1.5, 0.7);
    let xformed = eval_with(d_params, xform);
    assert_premultiplied_valid(&xformed);
    assert!(total_diff(&ref_out, &xformed) > 5.0);
}
