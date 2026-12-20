//! Unit tests for `src/stroke.rs`.

use vello_cpu::kurbo::{Affine, BezPath, Rect};

use super::*;

struct Brush {
    size: f32,
    color: [f32; 4],
    hardness: f32,
    opacity: f32,
    start: f32,
    end: f32,
    spacing: f32,
    sequential: u8,
    paint: u8,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            size: 2.0,
            color: [1.0; 4],
            hardness: 0.75,
            opacity: 1.0,
            start: 0.0,
            end: 1.0,
            spacing: 0.15,
            sequential: 0,
            paint: 1,
        }
    }
}

fn apply(
    pixels: &mut Pixels,
    outline: Option<BezPath>,
    transform: Affine,
    bounds: Option<Rect>,
    b: Brush,
) {
    let values = [
        ParamValue::Number(b.size),
        ParamValue::Color(crate::style::Color::rgba(
            b.color[0], b.color[1], b.color[2], b.color[3],
        )),
        ParamValue::Number(b.hardness),
        ParamValue::Number(b.opacity),
        ParamValue::Number(b.start),
        ParamValue::Number(b.end),
        ParamValue::Number(b.spacing),
        ParamValue::Choice(0),
        ParamValue::Choice(b.sequential),
        ParamValue::Choice(b.paint),
    ];
    let space = Space {
        transform,
        bounds,
        outline: outline.map(std::sync::Arc::new),
        ..Space::default()
    };
    path_stroke(pixels, &values, &space);
}

#[test]
fn paint_styles_on_original_on_transparent_and_reveal() {
    let mut line = BezPath::new();
    line.move_to((4.0, 10.0));
    line.line_to((26.0, 10.0));

    let base = Pixels::made(30, 20, |_| [0.2, 0.4, 0.8, 1.0]);
    let red = [1.0, 0.0, 0.0, 1.0];

    // `on-original`: strokes over existing pixels and preserves background away from the line.
    let mut on_orig = base.clone();
    apply(
        &mut on_orig,
        Some(line.clone()),
        Affine::IDENTITY,
        None,
        Brush {
            size: 3.0,
            color: red,
            paint: 0,
            ..Brush::default()
        },
    );
    assert!(on_orig.get(15, 10)[0] > 0.99 && on_orig.get(15, 10)[2] < 0.02);
    assert_eq!(on_orig.get(15, 2), [0.2, 0.4, 0.8, 1.0]);

    // `on-transparent`: clears non-stroked pixels to transparent.
    let mut on_trans = base.clone();
    apply(
        &mut on_trans,
        Some(line.clone()),
        Affine::IDENTITY,
        None,
        Brush {
            size: 3.0,
            color: red,
            paint: 1,
            ..Brush::default()
        },
    );
    assert!(on_trans.get(15, 10)[0] > 0.99 && on_trans.get(15, 10)[3] > 0.99);
    assert_eq!(on_trans.get(15, 2), [0.0; 4]);

    // `reveal`: keeps original image colour only along the stroke and clears elsewhere.
    let mut revealed = base.clone();
    apply(
        &mut revealed,
        Some(line),
        Affine::IDENTITY,
        None,
        Brush {
            size: 3.0,
            color: red,
            paint: 2,
            ..Brush::default()
        },
    );
    let p = revealed.get(15, 10);
    assert!((p[0] - 0.2).abs() < 0.02 && (p[2] - 0.8).abs() < 0.02 && p[3] > 0.99);
    assert_eq!(revealed.get(15, 2), [0.0; 4]);
}

#[test]
fn start_end_trim_and_empty_span_behave_consistently() {
    let mut line = BezPath::new();
    line.move_to((4.0, 10.0));
    line.line_to((36.0, 10.0));

    // Partial span [0.25, 0.75] paints x = 12..=28 and leaves x = 5 and x = 34 blank.
    let mut partial = Pixels::transparent(40, 20);
    apply(
        &mut partial,
        Some(line.clone()),
        Affine::IDENTITY,
        None,
        Brush {
            hardness: 0.9,
            start: 0.25,
            end: 0.75,
            ..Brush::default()
        },
    );
    assert!(partial.get(20, 10)[3] > 0.99);
    assert_eq!(partial.get(5, 10)[3], 0.0);
    assert_eq!(partial.get(34, 10)[3], 0.0);

    // Reversed start > end draws the same span [min, max].
    let mut reversed = Pixels::transparent(40, 20);
    apply(
        &mut reversed,
        Some(line.clone()),
        Affine::IDENTITY,
        None,
        Brush {
            hardness: 0.9,
            start: 0.75,
            end: 0.25,
            ..Brush::default()
        },
    );
    assert_eq!(partial.data(), reversed.data());

    // Empty span (start == end): `on-original` preserves pixels, `on-transparent` and `reveal` clear.
    let base = Pixels::made(20, 20, |_| [0.3, 0.6, 0.9, 1.0]);
    let mut empty_orig = base.clone();
    apply(
        &mut empty_orig,
        Some(line.clone()),
        Affine::IDENTITY,
        None,
        Brush {
            size: 3.0,
            start: 0.5,
            end: 0.5,
            paint: 0,
            ..Brush::default()
        },
    );
    assert_eq!(empty_orig.data(), base.data());

    let mut empty_reveal = base.clone();
    apply(
        &mut empty_reveal,
        Some(line),
        Affine::IDENTITY,
        None,
        Brush {
            size: 3.0,
            start: 0.5,
            end: 0.5,
            paint: 2,
            ..Brush::default()
        },
    );
    assert!(empty_reveal.data().iter().all(|p| *p == [0.0; 4]));
}

#[test]
fn spacing_hardness_and_uniform_opacity_control_brush_profile() {
    let mut line = BezPath::new();
    line.move_to((5.5, 15.5));
    line.line_to((45.5, 15.5));

    // Continuous (`spacing = 0`) fills smoothly along the whole segment.
    let mut cont = Pixels::transparent(50, 30);
    apply(
        &mut cont,
        Some(line.clone()),
        Affine::IDENTITY,
        None,
        Brush {
            size: 3.0,
            hardness: 0.9,
            spacing: 0.0,
            ..Brush::default()
        },
    );
    assert!(cont.get(25, 15)[3] > 0.99);

    // Wide spacing (`1.0` = `2 * size = 4 px` apart) leaves gaps between separated dots.
    let mut dotted = Pixels::transparent(50, 30);
    apply(
        &mut dotted,
        Some(line.clone()),
        Affine::IDENTITY,
        None,
        Brush {
            hardness: 0.95,
            spacing: 1.0,
            ..Brush::default()
        },
    );
    // Dab centers sit at x = 5.5, 9.5, 13.5... Midpoint pixel 7 (7.5) has distance 2.0 >= r_eff=2.0 -> 0 alpha.
    assert!(dotted.get(5, 15)[3] > 0.5);
    assert_eq!(dotted.get(7, 15)[3], 0.0);

    // Hardness monotonically increases off-center coverage (u = 2 / 4 = 0.5).
    let off_center = |hardness: f32| {
        let mut p = Pixels::transparent(30, 30);
        apply(
            &mut p,
            Some(line.clone()),
            Affine::IDENTITY,
            None,
            Brush {
                size: 4.0,
                hardness,
                spacing: 0.0,
                ..Brush::default()
            },
        );
        p.get(15, 17)[3]
    };
    assert!(off_center(0.0) < off_center(0.75) && off_center(0.75) < off_center(0.95));

    // Overlapping dabs with `opacity = 0.5` stay uniformly capped at 0.5 (never saturate toward 1).
    let mut half = Pixels::transparent(50, 30);
    apply(
        &mut half,
        Some(line),
        Affine::IDENTITY,
        None,
        Brush {
            size: 4.0,
            opacity: 0.5,
            ..Brush::default()
        },
    );
    assert!((half.get(25, 15)[3] - 0.5).abs() < 1e-4);
}

#[test]
fn sequential_vs_parallel_masks_mirrored_transform_and_bounds() {
    let mut two = BezPath::new();
    two.move_to((5.0, 8.0));
    two.line_to((25.0, 8.0));
    two.move_to((5.0, 22.0));
    two.line_to((25.0, 22.0));

    // Sequential `on` at `end = 0.5` covers only the first subpath.
    let mut seq = Pixels::transparent(30, 30);
    apply(
        &mut seq,
        Some(two.clone()),
        Affine::IDENTITY,
        None,
        Brush {
            hardness: 0.9,
            end: 0.5,
            sequential: 0,
            ..Brush::default()
        },
    );
    assert!(seq.get(15, 8)[3] > 0.9);
    assert_eq!(seq.get(15, 22)[3], 0.0);

    // Sequential `off` at `end = 0.5` draws half of both subpaths simultaneously.
    let mut par = Pixels::transparent(30, 30);
    apply(
        &mut par,
        Some(two.clone()),
        Affine::IDENTITY,
        None,
        Brush {
            hardness: 0.9,
            end: 0.5,
            sequential: 1,
            ..Brush::default()
        },
    );
    assert!(par.get(10, 8)[3] > 0.9);
    assert!(par.get(10, 22)[3] > 0.9);
    assert_eq!(par.get(20, 8)[3], 0.0);
    assert_eq!(par.get(20, 22)[3], 0.0);

    // Mirrored transform (`scale = [-1, 1]`) keeps positive radius and clips to `space.bounds`.
    let mirror = Affine::translate((30.0, 0.0)) * Affine::scale_non_uniform(-1.0, 1.0);
    let mut clipped = Pixels::transparent(30, 30);
    apply(
        &mut clipped,
        Some(two),
        mirror,
        Some(Rect::new(0.0, 0.0, 15.0, 30.0)),
        Brush {
            hardness: 0.9,
            ..Brush::default()
        },
    );
    // Point (10, 8) in layer space lands at x = 20 in grid space (inside bounds x in 0..15).
    assert!(clipped.get(20, 8)[3] > 0.9);
    // Point (20, 8) in layer space lands at x = 10 in grid space (outside bounds -> clipped).
    assert_eq!(clipped.get(10, 8)[3], 0.0);
}
