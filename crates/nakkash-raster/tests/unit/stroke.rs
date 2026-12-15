//! Unit tests for `src/stroke.rs`.

use std::sync::Arc;

use vello_cpu::kurbo::{Affine, BezPath, Circle, Line, Rect, Shape};

use super::*;
use crate::effect::Effect;
use crate::oracle::{assert_same_bits, on_threads};
use crate::par;

fn space(transform: Affine, bounds: Option<Rect>, outline: Option<BezPath>) -> Space {
    Space {
        transform,
        bounds,
        outline: outline.map(Arc::new),
        ..Space::default()
    }
}

fn multi_space(
    transform: Affine,
    bounds: Option<Rect>,
    outline: Option<BezPath>,
    outlines: Vec<BezPath>,
) -> Space {
    Space {
        transform,
        bounds,
        outline: outline.map(Arc::new),
        outlines: outlines.into_iter().map(Arc::new).collect(),
        ..Space::default()
    }
}

struct StrokeCase {
    color: [f32; 3],
    width: f32,
    hardness: f32,
    opacity: f32,
    start: f32,
    end: f32,
    spacing: f32,
    all_masks: bool,
    sequential: bool,
    style: usize,
}

impl Default for StrokeCase {
    fn default() -> StrokeCase {
        StrokeCase {
            color: [1.0, 1.0, 1.0],
            width: 4.0,
            hardness: 1.0,
            opacity: 1.0,
            start: 0.0,
            end: 1.0,
            spacing: 0.0,
            all_masks: false,
            sequential: true,
            style: 1,
        }
    }
}

fn params(case: StrokeCase) -> Vec<ParamValue> {
    vec![
        ParamValue::Color(crate::Color::rgba(
            case.color[0],
            case.color[1],
            case.color[2],
            1.0,
        )),
        ParamValue::Number(case.width),
        ParamValue::Number(case.hardness),
        ParamValue::Number(case.opacity),
        ParamValue::Number(case.start),
        ParamValue::Number(case.end),
        ParamValue::Number(case.spacing),
        ParamValue::Choice(u8::from(case.all_masks)),
        ParamValue::Choice(if case.sequential { 0 } else { 1 }),
        ParamValue::Choice(case.style as u8),
    ]
}

#[test]
fn stroke_draws_along_named_outline_with_width_opacity_and_styles() {
    let mut path = BezPath::new();
    path.move_to((4.0, 10.0));
    path.line_to((24.0, 10.0));
    let sp = space(
        Affine::IDENTITY,
        Some(Rect::new(0.0, 0.0, 32.0, 20.0)),
        Some(path),
    );

    // PaintStyle::OnOriginal composites stroke over background pixels without
    // losing untouched background pixels.
    let mut pixels = Pixels::transparent(32, 20);
    pixels.data_mut().fill([0.0, 0.0, 1.0, 1.0]);
    stroke(
        &mut pixels,
        &params(StrokeCase {
            color: [1.0, 0.0, 0.0],
            opacity: 0.5,
            style: 0,
            ..StrokeCase::default()
        }),
        &sp,
    );
    assert_eq!(pixels.get(14, 2), [0.0, 0.0, 1.0, 1.0]);
    let on_line = pixels.get(14, 10);
    assert!(
        (on_line[0] - 0.5).abs() < 1e-5
            && (on_line[2] - 0.5).abs() < 1e-5
            && (on_line[3] - 1.0).abs() < 1e-5,
        "{on_line:?}"
    );

    // PaintStyle::OnTransparent replaces background with transparent outside
    // the stroke.
    let mut transparent = Pixels::transparent(32, 20);
    transparent.data_mut().fill([0.0, 0.0, 1.0, 1.0]);
    stroke(
        &mut transparent,
        &params(StrokeCase {
            color: [1.0, 0.0, 0.0],
            style: 1,
            ..StrokeCase::default()
        }),
        &sp,
    );
    assert_eq!(transparent.get(14, 2), [0.0; 4]);
    assert_eq!(transparent.get(14, 10), [1.0, 0.0, 0.0, 1.0]);

    // PaintStyle::RevealOriginal keeps original layer pixels under the stroke
    // and clears elsewhere.
    let mut reveal = Pixels::transparent(32, 20);
    reveal.data_mut().fill([0.0, 1.0, 0.0, 1.0]);
    stroke(
        &mut reveal,
        &params(StrokeCase {
            color: [1.0, 0.0, 0.0],
            style: 2,
            ..StrokeCase::default()
        }),
        &sp,
    );
    assert_eq!(reveal.get(14, 2), [0.0; 4]);
    assert_eq!(reveal.get(14, 10), [0.0, 1.0, 0.0, 1.0]);
}

#[test]
fn stroke_respects_all_masks_sequential_start_end_and_spacing() {
    let m1 = Line::new((4.0, 6.0), (24.0, 6.0)).to_path(0.1);
    let m2 = Line::new((4.0, 18.0), (24.0, 18.0)).to_path(0.1);
    let sp = multi_space(
        Affine::IDENTITY,
        Some(Rect::new(0.0, 0.0, 32.0, 24.0)),
        Some(m1.clone()),
        vec![m1, m2],
    );

    // `all-masks` = true, `sequential` = true, `start = 0.0, end = 0.5`:
    // only the first mask (y=6) is stroked, second (y=18) stays clear.
    let mut seq = Pixels::transparent(32, 24);
    stroke(
        &mut seq,
        &params(StrokeCase {
            end: 0.5,
            all_masks: true,
            sequential: true,
            ..StrokeCase::default()
        }),
        &sp,
    );
    assert!(seq.get(14, 6)[3] > 0.99);
    assert_eq!(seq.get(14, 18)[3], 0.0);

    // `all-masks` = true, `sequential` = false, `start = 0.0, end = 0.5`:
    // BOTH masks are half stroked in parallel (left half lit, right half clear).
    let mut parallel = Pixels::transparent(32, 24);
    stroke(
        &mut parallel,
        &params(StrokeCase {
            end: 0.5,
            all_masks: true,
            sequential: false,
            ..StrokeCase::default()
        }),
        &sp,
    );
    assert!(parallel.get(8, 6)[3] > 0.99);
    assert!(parallel.get(8, 18)[3] > 0.99);
    assert_eq!(parallel.get(20, 6)[3], 0.0);
    assert_eq!(parallel.get(20, 18)[3], 0.0);

    // Large `spacing` (`1.0` = 100% of brush diameter = 6px) separates circular dabs cleanly.
    let line = Line::new((4.0, 12.0), (28.0, 12.0)).to_path(0.1);
    let sp_line = space(
        Affine::IDENTITY,
        Some(Rect::new(0.0, 0.0, 32.0, 24.0)),
        Some(line),
    );
    let mut spaced = Pixels::transparent(32, 24);
    stroke(
        &mut spaced,
        &params(StrokeCase {
            spacing: 1.0,
            ..StrokeCase::default()
        }),
        &sp_line,
    );
    // Dabs sit at x=4, 8, 12, ... radius ~2 (cover at +2 = 0.5, half-way between x=4 and x=8 at x=6 is 0.5, Wait: spacing=1.0 -> step=4.0, radius=2 -> distance 2 has cover 0.5).
    // Verify with width=4, spacing=1.0 vs width=4, spacing=0.0 at midpoint x=6:
    let mut solid = Pixels::transparent(32, 24);
    stroke(&mut solid, &params(StrokeCase::default()), &sp_line);
    assert!(solid.get(6, 12)[3] > spaced.get(6, 12)[3]);
    assert!(spaced.get(4, 12)[3] > 0.99);
}

#[test]
fn stroke_handles_empty_slices_bounds_and_multithread_determinism() {
    let circle = Circle::new((24.0, 24.0), 14.0).to_path(0.1);
    let rect = Rect::new(4.0, 4.0, 44.0, 44.0).to_path(0.1);
    let sp = multi_space(
        Affine::scale(1.0),
        Some(Rect::new(0.0, 0.0, 48.0, 48.0)),
        Some(circle.clone()),
        vec![circle, rect],
    );

    // Zero slice length (start == end) leaves `on-original` untouched,
    // while clearing `on-transparent` and `reveal-original` to transparent.
    let mut on_orig = Pixels::transparent(48, 48);
    on_orig.data_mut().fill([0.2, 0.4, 0.6, 1.0]);
    let orig_copy = on_orig.clone();
    let eff_zero_orig = Effect::new(
        "stroke",
        &[
            ("width", ParamValue::Number(6.0)),
            ("start", ParamValue::Number(0.5)),
            ("end", ParamValue::Number(0.5)),
            ("style", ParamValue::Choice(0)),
        ],
    )
    .unwrap();
    eff_zero_orig.apply(&mut on_orig, &sp);
    assert_eq!(on_orig, orig_copy);

    let mut clear_rev = Pixels::transparent(48, 48);
    clear_rev.data_mut().fill([0.2, 0.4, 0.6, 1.0]);
    let eff_zero_rev = Effect::new(
        "stroke",
        &[
            ("width", ParamValue::Number(6.0)),
            ("start", ParamValue::Number(0.0)),
            ("end", ParamValue::Number(0.0)),
            ("style", ParamValue::Choice(2)),
        ],
    )
    .unwrap();
    eff_zero_rev.apply(&mut clear_rev, &sp);
    assert_eq!(clear_rev, Pixels::transparent(48, 48));

    // Bit-exact across thread splits on curved multi-mask paths with softness.
    let eff = Effect::new(
        "stroke",
        &[
            ("width", ParamValue::Number(5.5)),
            ("hardness", ParamValue::Number(0.6)),
            ("all-masks", ParamValue::Choice(1)),
            ("start", ParamValue::Number(0.15)),
            ("end", ParamValue::Number(0.85)),
        ],
    )
    .unwrap();
    let base = Pixels::transparent(48, 48);
    let ref_px = on_threads(1, || {
        let mut p = base.clone();
        eff.apply(&mut p, &sp);
        p
    });
    assert!(ref_px.data().iter().any(|p| p[3] > 0.5));
    for split in [1, 7, 64] {
        par::split_in_tests(Some(split));
        let got = on_threads(3, || {
            let mut p = base.clone();
            eff.apply(&mut p, &sp);
            p
        });
        assert_same_bits(&format!("stroke split {split}"), ref_px.data(), got.data());
    }
    par::split_in_tests(None);
}
