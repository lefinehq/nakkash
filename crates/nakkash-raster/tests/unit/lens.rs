//! Unit tests for `src/lens.rs`.

use rstest::rstest;
use vello_cpu::kurbo::{Affine, Rect};

use super::*;
use crate::effect::Input;

const ONE: Space = Space {
    transform: Affine::IDENTITY,
    bounds: None,
    frame: None,
    input: None,
    time: 0.0,
    sound: None,
    outline: None,
    totals: Vec::new(),
    original: None,
};

/// A `width` by `height` grid, transparent but for one opaque white pixel.
fn impulse(width: u16, height: u16, x: usize, y: usize) -> Pixels {
    let mut pixels = Pixels::transparent(width, height);
    pixels.data_mut()[y * usize::from(width) + x] = [1.0; 4];
    pixels
}

/// The values of `lens-blur`, in the order of its parameters.
fn values(radius: f32, sides: u8, roundness: f32, aspect: f32, edges: u8) -> [ParamValue; 10] {
    [
        ParamValue::Number(radius),
        ParamValue::Number(roundness),
        ParamValue::Number(aspect),
        ParamValue::Number(0.0),
        ParamValue::Number(0.0),
        ParamValue::Choice(match sides {
            6 => 0,
            n if n < 6 => n - 2,
            n => n - 3,
        }),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
        ParamValue::Choice(edges),
    ]
}

/// Whether the point lies inside the regular polygon of `sides` sides
/// with its corners on the circle of `radius`, one straight up.
fn in_polygon(x: f64, y: f64, sides: usize, radius: f64) -> bool {
    let wedge = TAU / sides as f64;
    let a = x.atan2(-y);
    let from_corner = (a + wedge / 2.0).rem_euclid(wedge) - wedge / 2.0;
    let edge = radius * (PI / sides as f64).cos() / from_corner.cos();
    x.hypot(y) <= edge
}

/// A single lit pixel spreads into the iris: lit inside it, dark outside,
/// and as much light as before.
#[rstest]
#[case::triangle(3)]
#[case::square(4)]
#[case::hexagon(6)]
#[case::decagon(10)]
fn a_point_spreads_into_the_iris(#[case] sides: u8) {
    let mut pixels = impulse(61, 61, 30, 30);
    lens_blur(&mut pixels, &values(20.0, sides, 0.0, 1.0, 0), &ONE);
    let total: f32 = pixels.data().iter().map(|p| p[3]).sum();
    assert!((total - 1.0).abs() < 1e-3, "{total}");
    for y in 0..61 {
        for x in 0..61 {
            let (dx, dy) = (x as f64 - 30.0, y as f64 - 30.0);
            let lit = pixels.get(x, y)[3] > 1e-6;
            // A px either side of the outline may go either way.
            if in_polygon(dx, dy, usize::from(sides), 19.0) {
                assert!(lit, "{sides} sides: ({x}, {y}) unlit");
            }
            if !in_polygon(dx, dy, usize::from(sides), 21.0) {
                assert!(!lit, "{sides} sides: ({x}, {y}) lit");
            }
        }
    }
}

#[test]
fn a_round_iris_is_a_disc() {
    let mut pixels = impulse(61, 61, 30, 30);
    lens_blur(&mut pixels, &values(20.0, 6, 1.0, 1.0, 0), &ONE);
    // On the diagonal, 19 px out, a hexagon of corner radius 20 has
    // already ended at its flat side for some angles; a disc has not.
    for (x, y) in [(43, 43), (17, 43), (30, 11), (11, 30)] {
        assert!(pixels.get(x, y)[3] > 1e-6, "({x}, {y})");
    }
    assert!(pixels.get(45, 45)[3] < 1e-6);
}

#[test]
fn a_wide_iris_reaches_further_across() {
    let mut pixels = impulse(81, 61, 40, 30);
    lens_blur(&mut pixels, &values(10.0, 10, 1.0, 2.0, 0), &ONE);
    assert!(pixels.get(57, 30)[3] > 1e-6 && pixels.get(40, 17)[3] < 1e-6);
}

#[test]
fn a_flat_layer_stays_flat_with_repeated_edges_and_fades_without() {
    let mut flat = Pixels::transparent(40, 30);
    for p in flat.data_mut() {
        *p = [0.2, 0.4, 0.6, 1.0];
    }
    let mut repeated = flat.clone();
    lens_blur(&mut repeated, &values(8.0, 6, 0.0, 1.0, 1), &ONE);
    for p in repeated.data() {
        for c in 0..4 {
            assert!((p[c] - flat.data()[0][c]).abs() < 1e-4, "{p:?}");
        }
    }
    let mut faded = flat;
    lens_blur(&mut faded, &values(8.0, 6, 0.0, 1.0, 0), &ONE);
    assert!(faded.get(0, 0)[3] < 0.5 && (faded.get(20, 15)[3] - 1.0).abs() < 1e-4);
}

/// The iris grows smoothly with its radius: a lit pixel's light at a
/// point moves a little for a little more radius, never in a jump.
#[test]
fn the_iris_grows_smoothly() {
    let lit = |radius: f32| {
        let mut pixels = impulse(41, 41, 20, 20);
        lens_blur(&mut pixels, &values(radius, 6, 0.0, 1.0, 0), &ONE);
        pixels.get(20, 31)[3]
    };
    let steps: Vec<f32> = (0..40).map(|k| lit(10.0 + k as f32 * 0.05)).collect();
    for w in steps.windows(2) {
        assert!((w[1] - w[0]).abs() < 0.002, "{steps:?}");
    }
}

/// With a map, a pixel's radius is `radius` times how far its level is
/// from the level in focus: the left half, at level 0, stays sharp with
/// focus at 0, and the right half, at level 1, spreads.
#[test]
fn a_blur_map_sets_the_radius_pixel_by_pixel() {
    let mut map = Pixels::transparent(60, 20);
    for (i, p) in map.data_mut().iter_mut().enumerate() {
        let level = if i % 60 < 30 { 0.0 } else { 1.0 };
        *p = [level, level, level, 1.0];
    }
    let mut pixels = Pixels::transparent(60, 20);
    pixels.data_mut()[10 * 60 + 10] = [1.0; 4];
    pixels.data_mut()[10 * 60 + 45] = [1.0; 4];
    let space = Space {
        input: Some(Input::new(map, Some(Rect::new(0.0, 0.0, 60.0, 20.0)))),
        bounds: Some(Rect::new(0.0, 0.0, 60.0, 20.0)),
        ..ONE
    };
    lens_blur(&mut pixels, &values(5.0, 6, 1.0, 1.0, 0), &space);
    assert!((pixels.get(10, 10)[3] - 1.0).abs() < 1e-4);
    assert!(pixels.get(11, 10)[3] < 1e-6);
    assert!(pixels.get(45, 10)[3] < 0.1 && pixels.get(48, 10)[3] > 1e-3);
}

/// D320: a boxless layer laid 30 px right reads a frame-sized map drawn on
/// a canvas starting 30 px right (`origin`): the map's px `x` lies under
/// the grid's px `x`. Its left half, at level 0, stays sharp and its right
/// half spreads, as when the layer is not moved; read without `origin`,
/// the left half read the map's right half and spread, and the right half
/// read past the map and stayed sharp.
#[test]
fn a_blur_map_drawn_on_a_shifted_canvas_is_read_where_it_lies() {
    let mut map = Pixels::transparent(60, 20);
    for (i, p) in map.data_mut().iter_mut().enumerate() {
        let level = if i % 60 < 30 { 0.0 } else { 1.0 };
        *p = [level, level, level, 1.0];
    }
    let mut pixels = Pixels::transparent(60, 20);
    pixels.data_mut()[10 * 60 + 10] = [1.0; 4];
    pixels.data_mut()[10 * 60 + 45] = [1.0; 4];
    let space = Space {
        transform: Affine::translate((30.0, 0.0)),
        input: Some(Input {
            origin: [30.0, 0.0],
            ..Input::new(map, Some(Rect::new(0.0, 0.0, 60.0, 20.0)))
        }),
        bounds: None,
        ..ONE
    };
    lens_blur(&mut pixels, &values(5.0, 6, 1.0, 1.0, 0), &space);
    assert!((pixels.get(10, 10)[3] - 1.0).abs() < 1e-4);
    assert!(pixels.get(11, 10)[3] < 1e-6);
    assert!(pixels.get(45, 10)[3] < 0.1 && pixels.get(48, 10)[3] > 1e-3);
}

/// The values of `compound-blur`, in the order of its parameters.
fn compound(blurriness: f32, placement: u8, inverted: u8) -> [ParamValue; 3] {
    [
        ParamValue::Number(blurriness),
        ParamValue::Choice(placement),
        ParamValue::Choice(inverted),
    ]
}

/// Without a map a compound blur spreads one lit pixel evenly over the
/// upright square reaching `blurriness` px each way from its middle, its
/// sides falling halfway across the pixels there: as much light as
/// before, alike inside, half on the sides, a quarter at the corners, and
/// none past them.
#[test]
fn a_compound_blur_spreads_over_an_upright_square() {
    let mut pixels = impulse(41, 41, 20, 20);
    compound_blur(&mut pixels, &compound(6.0, 0, 0), &ONE);
    let inside = pixels.get(20, 20)[3];
    assert!((inside - 1.0 / 144.0).abs() < 1e-4, "{inside}");
    for (x, y) in [(15, 20), (25, 20), (20, 15), (20, 25), (15, 15), (25, 25)] {
        assert!((pixels.get(x, y)[3] - inside).abs() < 1e-4, "({x}, {y})");
    }
    for (x, y) in [(14, 20), (26, 20), (20, 14), (20, 26)] {
        assert!(
            (pixels.get(x, y)[3] - inside / 2.0).abs() < 1e-4,
            "({x}, {y})"
        );
    }
    assert!((pixels.get(14, 14)[3] - inside / 4.0).abs() < 1e-4);
    for (x, y) in [(13, 20), (27, 20), (20, 13), (13, 13), (27, 27)] {
        assert!(pixels.get(x, y)[3] < 1e-5, "({x}, {y})");
    }
    let total: f32 = pixels.data().iter().map(|p| p[3]).sum();
    assert!((total - 1.0).abs() < 1e-3, "{total}");
}

/// With a map, a pixel spreads by `blurriness` times the map's luminance
/// there: dark stays sharp, bright spreads; `inverted` swaps them.
#[rstest]
#[case(0, false)]
#[case(1, true)]
fn a_compound_blur_spreads_by_the_luminance_of_its_map(
    #[case] inverted: u8,
    #[case] left_spreads: bool,
) {
    let mut map = Pixels::transparent(60, 20);
    for (i, p) in map.data_mut().iter_mut().enumerate() {
        let level = if i % 60 < 30 { 0.0 } else { 1.0 };
        *p = [level, level, level, 1.0];
    }
    let mut pixels = Pixels::transparent(60, 20);
    pixels.data_mut()[10 * 60 + 10] = [1.0; 4];
    pixels.data_mut()[10 * 60 + 45] = [1.0; 4];
    let space = Space {
        input: Some(Input::new(map, Some(Rect::new(0.0, 0.0, 60.0, 20.0)))),
        bounds: Some(Rect::new(0.0, 0.0, 60.0, 20.0)),
        ..ONE
    };
    compound_blur(&mut pixels, &compound(4.0, 0, inverted), &space);
    let (spread, sharp) = if left_spreads { (10, 45) } else { (45, 10) };
    assert!((pixels.get(sharp, 10)[3] - 1.0).abs() < 1e-4);
    assert!(pixels.get(sharp + 1, 10)[3] < 1e-6);
    assert!(pixels.get(spread, 10)[3] < 0.1);
    assert!(pixels.get(spread + 3, 10)[3] > 1e-3);
}

/// Its plan is the lens blur's spread: an upright square whose corners
/// lie `blurriness` times the square root of 2 out, read through the map's
/// luminance with nothing in focus, nothing beyond the edges.
#[test]
fn a_compound_blur_plans_as_a_square_lens_spread() {
    let plan = compound_blur_plan(&compound(10.0, 1, 1), &ONE);
    assert!((plan.radius - 10.0 * std::f64::consts::SQRT_2).abs() < 1e-9);
    assert!(!plan.repeat && plan.map.is_none());
    let mut rows = Vec::new();
    plan.iris.rows(plan.radius, &mut rows);
    let first = rows.first().expect("rows");
    let middle = rows.iter().find(|r| r.dy == 0).expect("the middle row");
    assert_eq!(first.dy, -10);
    assert!((first.share - 0.5).abs() < 1e-6);
    assert!((middle.left + 10.0).abs() < 0.05 && (middle.right - 10.0).abs() < 0.05);
    assert!((first.left - middle.left).abs() < 0.05 && (first.right - middle.right).abs() < 0.05);
}

#[test]
fn lens_blur_with_a_singular_transform_or_non_finite_radius_stays_finite() {
    let iris = Iris::new(6, 0.0, 1.0, 0.0);
    let mut rows = vec![Row {
        dy: 0,
        share: 1.0,
        left: -1.0,
        right: 1.0,
    }];
    for radius in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -2.0] {
        iris.rows(radius, &mut rows);
        assert!(rows.is_empty(), "radius {radius}");
    }

    let mut map = Pixels::transparent(16, 16);
    map.data_mut().fill([1.0; 4]);
    let cases = [
        ("collapsed", Affine::scale_non_uniform(0.0, 1.0), false),
        (
            "non_finite_translation",
            Affine::new([1.0, 0.0, 0.0, 1.0, f64::INFINITY, 0.0]),
            true,
        ),
    ];
    for (name, transform, blurs_inverted) in cases {
        for radius in [0.0, 8.0] {
            for inverted in [0, 1] {
                let mut pixels = impulse(16, 16, 8, 8);
                let mut params = values(radius, 6, 0.0, 1.0, 0);
                params[6] = ParamValue::Choice(4); // alpha
                params[8] = ParamValue::Choice(inverted);
                let space = Space {
                    transform,
                    input: Some(Input::new(map.clone(), None)),
                    ..ONE
                };
                lens_blur(&mut pixels, &params, &space);
                assert!(
                    pixels.data().iter().flatten().all(|c| c.is_finite()),
                    "{name} radius {radius}, inverted {inverted}"
                );
                if blurs_inverted && radius > 0.0 && inverted == 1 {
                    assert!(pixels.get(8, 8)[3] < 0.5 && pixels.get(9, 8)[3] > 0.0);
                } else {
                    assert_eq!(pixels.get(8, 8), [1.0; 4]);
                }
            }
        }
    }
}
