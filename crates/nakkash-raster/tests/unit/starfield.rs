//! Unit tests for `src/starfield.rs`.

use vello_cpu::kurbo::{Affine, Rect};

use super::*;

use ParamValue::Number;

/// A white layer filling a 96 by 64 frame, its box the frame.
fn white() -> Pixels {
    let mut pixels = Pixels::transparent(96, 64);
    pixels.data_mut().fill([1.0; 4]);
    pixels
}

/// Where the layer is: on the grid as it is, its box the frame, at `time`.
fn space(time: f64) -> Space {
    Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(0.0, 0.0, 96.0, 64.0)),
        time,
        ..Space::default()
    }
}

/// The values of `starfield`: scatter, speed, phase, spacing, size, blend.
fn values(values: [f32; 6]) -> Vec<ParamValue> {
    values.map(Number).to_vec()
}

/// The field drawn on [`white`] with `values` at `time`.
fn field(values: [f32; 6], time: f64) -> Pixels {
    let mut pixels = white();
    starfield(&mut pixels, &self::values(values), &space(time));
    pixels
}

/// The share of the frame's pixels a star covers at all.
fn covered(pixels: &Pixels) -> f32 {
    let lit = pixels.data().iter().filter(|p| p[3] > 0.0).count();
    lit as f32 / pixels.data().len() as f32
}

const DEFAULTS: [f32; 6] = [100.0, 1.0, 0.0, 4.0, 100.0, 0.0];

#[test]
fn the_stars_replace_the_layer_and_take_its_colour() {
    let mut pixels = Pixels::transparent(96, 64);
    pixels.data_mut().fill([0.2, 0.4, 0.1, 0.5]);
    starfield(&mut pixels, &values(DEFAULTS), &space(0.0));
    let share = covered(&pixels);
    assert!(share > 0.02 && share < 0.6, "{share}");
    // Each star's straight colour is the layer's; stars that overlap lay
    // over each other.
    for p in pixels.data().iter().filter(|p| p[3] > 0.0) {
        assert!(p[3] <= 1.0, "{p:?}");
        let straight = [p[0] / p[3], p[1] / p[3], p[2] / p[3]];
        for (c, want) in straight.iter().zip([0.4, 0.8, 0.2]) {
            assert!((c - want).abs() < 1e-4, "{p:?}");
        }
    }
}

#[test]
fn a_layer_drawing_nothing_has_no_stars() {
    let mut pixels = Pixels::transparent(96, 64);
    starfield(&mut pixels, &values(DEFAULTS), &space(0.0));
    assert!(pixels.data().iter().all(|p| p[3] == 0.0));
}

#[test]
fn a_frame_draws_alone_and_the_field_flies_on_with_time() {
    let early = field(DEFAULTS, 0.25);
    assert_eq!(early.data(), field(DEFAULTS, 0.25).data());
    assert_ne!(early.data(), field(DEFAULTS, 0.5).data());
    // Held still, it draws the same at every time.
    let still = [100.0, 0.0, 0.0, 4.0, 100.0, 0.0];
    assert_eq!(field(still, 0.0).data(), field(still, 3.0).data());
}

#[test]
fn a_whole_pass_comes_back_to_the_same_field() {
    // One pass a second: at one second, and at 360 degrees of phase, every
    // star is back where it was, within the float's rounding.
    let start = field(DEFAULTS, 0.0);
    for later in [
        field(DEFAULTS, 1.0),
        field([100.0, 1.0, 360.0, 4.0, 100.0, 0.0], 0.0),
    ] {
        let off = start
            .data()
            .iter()
            .zip(later.data())
            .filter(|(a, b)| (a[3] - b[3]).abs() > 1e-3)
            .count();
        assert!(off * 100 < start.data().len(), "{off}");
    }
}

#[test]
fn wider_spacing_draws_fewer_stars_and_larger_size_covers_more() {
    let base = covered(&field(DEFAULTS, 0.0));
    let sparse = covered(&field([100.0, 1.0, 0.0, 8.0, 100.0, 0.0], 0.0));
    let large = covered(&field([100.0, 1.0, 0.0, 4.0, 300.0, 0.0], 0.0));
    assert!(sparse < base * 0.5, "{sparse} {base}");
    assert!(large > base * 1.5, "{large} {base}");
}

#[test]
fn without_scatter_or_flight_the_stars_sit_on_the_grid() {
    // No scatter: each star lies on the line from the box's centre (48, 32)
    // through its grid point of 12 px cells, at least as far out. The one of
    // the centre's cell stays there whatever its depth; a pixel midway to
    // the next cells' is farther from every star than the largest is wide.
    let grid = field([0.0, 0.0, 0.0, 4.0, 100.0, 0.0], 0.0);
    let lit = |x: i64, y: i64| grid.get(x, y)[3] > 0.0;
    assert!(lit(48, 32), "a star at the centre stays at the centre");
    assert!(
        !lit(54, 38),
        "nothing sits midway between grid points at the centre"
    );
}

#[test]
fn blend_mixes_the_layer_back_in() {
    let whole = field([100.0, 1.0, 0.0, 4.0, 100.0, 1.0], 0.0);
    assert_eq!(whole.data(), white().data());
    let half = field([100.0, 1.0, 0.0, 4.0, 100.0, 0.5], 0.0);
    assert!(half.data().iter().all(|p| p[3] >= 0.5 - 1e-6));
}

#[test]
fn a_layer_without_a_box_fills_the_frame_it_shows() {
    let mut pixels = white();
    let space = Space {
        bounds: None,
        ..space(0.0)
    };
    starfield(&mut pixels, &values(DEFAULTS), &space);
    let share = covered(&pixels);
    assert!(share > 0.02, "{share}");
}
