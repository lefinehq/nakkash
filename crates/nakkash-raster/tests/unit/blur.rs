//! Unit tests for `src/blur.rs`.

use vello_cpu::kurbo::Affine;

use super::*;
use crate::style::Color;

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

/// The sum of alpha along row `y`, its mean x and its variance.
fn row_moments(pixels: &Pixels, y: usize) -> (f64, f64, f64) {
    let width = usize::from(pixels.width());
    let row = &pixels.data()[y * width..(y + 1) * width];
    let total: f64 = row.iter().map(|p| f64::from(p[3])).sum();
    let mean = row
        .iter()
        .enumerate()
        .map(|(x, p)| x as f64 * f64::from(p[3]))
        .sum::<f64>()
        / total;
    let variance = row
        .iter()
        .enumerate()
        .map(|(x, p)| (x as f64 - mean).powi(2) * f64::from(p[3]))
        .sum::<f64>()
        / total;
    (total, mean, variance)
}

#[test]
fn three_box_passes_have_the_gaussians_variance() {
    for sigma in [0.6f32, 1.0, 2.5, 7.3, 20.0] {
        let mut pixels = impulse(301, 1, 150, 0);
        gaussian(&mut pixels, [sigma, 0.0], Edges::Transparent);
        let (total, mean, variance) = row_moments(&pixels, 0);
        assert!((total - 1.0).abs() < 1e-4, "σ {sigma}: total {total}");
        assert!((mean - 150.0).abs() < 1e-3, "σ {sigma}: mean {mean}");
        let want = f64::from(sigma * sigma);
        assert!(
            (variance - want).abs() < want * 0.01 + 1e-3,
            "σ {sigma}: variance {variance}, want {want}"
        );
    }
}

#[test]
fn a_blur_along_rows_leaves_columns_alone() {
    let mut pixels = impulse(21, 21, 10, 10);
    let values = [
        ParamValue::Number(10.0),
        ParamValue::Choice(1),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
    ];
    gaussian_blur(&mut pixels, &values, &ONE);
    assert!(pixels.get(10, 9)[3] == 0.0 && pixels.get(10, 11)[3] == 0.0);
    assert!(pixels.get(12, 10)[3] > 0.0);
}

#[test]
fn a_blur_scales_with_the_layer() {
    let values = [
        ParamValue::Number(10.0),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
    ];
    let mut once = impulse(201, 1, 100, 0);
    gaussian_blur(&mut once, &values, &ONE);
    let mut twice = impulse(201, 1, 100, 0);
    let doubled = Space {
        transform: Affine::scale(2.0),
        bounds: None,
        frame: None,
        input: None,
        time: 0.0,
        sound: None,
        outline: None,
        totals: Vec::new(),
        original: None,
    };
    gaussian_blur(&mut twice, &values, &doubled);
    let (_, _, v1) = row_moments(&once, 0);
    let (_, _, v2) = row_moments(&twice, 0);
    assert!((v2 / v1 - 4.0).abs() < 0.05, "{v1} then {v2}");
}

#[test]
fn repeated_edges_keep_a_solid_solid() {
    let mut pixels = Pixels::transparent(8, 8);
    pixels.data_mut().fill([0.2, 0.4, 0.6, 1.0]);
    let mut faded = pixels.clone();
    gaussian(&mut pixels, [3.0, 3.0], Edges::Repeat);
    assert!(
        pixels
            .data()
            .iter()
            .all(|p| (p[3] - 1.0).abs() < 1e-5 && (p[1] - 0.4).abs() < 1e-5)
    );
    gaussian(&mut faded, [3.0, 3.0], Edges::Transparent);
    assert!(faded.get(0, 0)[3] < 0.6);
}

/// A picture of 8 px a side with a white column on its left, 3 px and 2 px
/// from the corner of a grid with room all round.
fn in_a_grid() -> (Pixels, Space) {
    let mut pixels = Pixels::transparent(14, 12);
    for y in 2..10 {
        for x in 3..11 {
            let level = if x == 3 { 1.0 } else { 0.25 };
            pixels.data_mut()[y * 14 + x] = [level, level, level, 1.0];
        }
    }
    let space = Space {
        transform: Affine::translate((3.0, 2.0)),
        bounds: Some(Rect::new(0.0, 0.0, 8.0, 8.0)),
        ..Space::default()
    };
    (pixels, space)
}

#[test]
fn repeated_edges_are_those_of_the_layer_s_box() {
    let values = [
        ParamValue::Number(10.0),
        ParamValue::Choice(0),
        ParamValue::Choice(1),
        ParamValue::Choice(0),
    ];
    let (mut pixels, space) = in_a_grid();
    gaussian_blur(&mut pixels, &values, &space);
    // The same picture on a grid of its own.
    let (whole, _) = in_a_grid();
    let own: Vec<Pixel> = (2..10)
        .flat_map(|y| (3..11).map(move |x| (x, y)))
        .map(|(x, y)| whole.get(x, y))
        .collect();
    let mut own = Pixels::from_data(8, 8, own);
    gaussian(&mut own, [3.0, 3.0], Edges::Repeat);
    for y in 0..12 {
        for x in 0..14 {
            let (at, expected) = (pixels.get(x, y), own.get(x - 3, y - 2));
            let inside = (3..11).contains(&x) && (2..10).contains(&y);
            let expected = if inside { expected } else { [0.0; 4] };
            let off = at.iter().zip(expected).map(|(a, b)| (a - b).abs());
            assert!(
                off.fold(0.0, f32::max) < 1e-4,
                "{x},{y}: {at:?} {expected:?}"
            );
        }
    }
}

#[test]
fn mirrored_edges_are_the_picture_turned_over_on_them() {
    // Three of the picture side by side, those beside it turned over.
    let level = |x: usize| [x as f32 / 8.0, (x * x) as f32 / 64.0, 0.5, 1.0];
    let own: Vec<Pixel> = (0..8).map(level).collect();
    let turned = || own.iter().rev();
    let wide: Vec<Pixel> = turned().chain(&own).chain(turned()).copied().collect();
    let mut wide = Pixels::from_data(24, 1, wide);
    let mut pixels = Pixels::from_data(8, 1, own.clone());
    gaussian(&mut pixels, [1.5, 0.0], Edges::Mirror);
    gaussian(&mut wide, [1.5, 0.0], Edges::Mirror);
    for x in 0..8 {
        let (at, expected) = (pixels.get(x, 0), wide.get(x + 8, 0));
        let off = at.iter().zip(expected).map(|(a, b)| (a - b).abs());
        assert!(off.fold(0.0, f32::max) < 1e-5, "{x}: {at:?} {expected:?}");
    }
}

#[test]
fn what_is_drawn_past_the_box_is_not_cut_to_it() {
    let values = [
        ParamValue::Number(10.0),
        ParamValue::Choice(0),
        ParamValue::Choice(1),
        ParamValue::Choice(0),
    ];
    let (mut pixels, space) = in_a_grid();
    pixels.data_mut()[0] = [1.0; 4];
    let mut grid = pixels.clone();
    gaussian_blur(&mut pixels, &values, &space);
    gaussian(&mut grid, [3.0, 3.0], Edges::Repeat);
    assert_eq!(pixels.data(), grid.data());
}

#[test]
fn box_blur_runs_its_iterations() {
    let values = |iterations: f32| {
        [
            ParamValue::Number(2.0),
            ParamValue::Number(iterations),
            ParamValue::Choice(1),
            ParamValue::Choice(0),
        ]
    };
    let mut one = impulse(41, 1, 20, 0);
    box_blur(&mut one, &values(1.0), &ONE);
    // A box of radius 2 spreads one pixel over five.
    assert!((one.get(18, 0)[3] - 0.2).abs() < 1e-6 && one.get(17, 0)[3] == 0.0);
    let mut three = impulse(41, 1, 20, 0);
    box_blur(&mut three, &values(3.0), &ONE);
    let (_, _, variance) = row_moments(&three, 0);
    // Each box of radius 2 adds a variance of 2.
    assert!((variance - 6.0).abs() < 1e-3, "{variance}");
}

fn close(got: Pixel, want: Pixel) {
    assert!(
        got.iter().zip(&want).all(|(g, w)| (g - w).abs() < 1e-5),
        "{got:?} is not {want:?}"
    );
}

#[test]
fn a_drop_shadow_falls_where_its_direction_points() {
    let shadow = |direction: f32, layer: u8| {
        let values = [
            ParamValue::Color(Color::rgba(1.0, 0.0, 0.0, 1.0)),
            ParamValue::Number(0.5),
            ParamValue::Number(direction),
            ParamValue::Number(3.0),
            ParamValue::Number(0.0),
            ParamValue::Choice(layer),
            ParamValue::Choice(0),
        ];
        let mut pixels = impulse(11, 11, 5, 5);
        drop_shadow(&mut pixels, &values, &ONE);
        pixels
    };
    // 90° is to the right; the layer stays over its shadow.
    let right = shadow(90.0, 0);
    close(right.get(8, 5), [0.5, 0.0, 0.0, 0.5]);
    assert_eq!(right.get(5, 5), [1.0; 4]);
    // 180° is down; alone, the layer is gone.
    let down = shadow(180.0, 1);
    close(down.get(5, 8), [0.5, 0.0, 0.0, 0.5]);
    assert_eq!(down.get(5, 5), [0.0; 4]);
}

#[test]
fn a_snapped_sharp_shadow_moves_by_whole_px() {
    let values = |direction: f32, distance: f32, softness: f32| {
        [
            ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0)),
            ParamValue::Number(1.0),
            ParamValue::Number(direction),
            ParamValue::Number(distance),
            ParamValue::Number(softness),
            ParamValue::Choice(0),
            ParamValue::Choice(1),
        ]
    };
    let close_vec = |got: Vec2, want: (f64, f64)| {
        assert!(
            (got.x - want.0).abs() < 1e-6 && (got.y - want.1).abs() < 1e-6,
            "{got:?} is not {want:?}"
        );
    };
    close_vec(
        drop_shadow_plan(&values(135.0, 5.0, 0.0), &ONE).offset,
        (3.0, 3.0),
    );
    let scaled = Space {
        transform: Affine::scale(1.57),
        ..ONE
    };
    close_vec(
        drop_shadow_plan(&values(135.0, 5.0, 0.0), &scaled).offset,
        (3.0 * 1.57, 3.0 * 1.57),
    );
    close_vec(
        drop_shadow_plan(&values(126.0, 10.0, 0.0), &ONE).offset,
        (8.0, 5.0),
    );
    for (direction, want) in [
        (45.0, (3.0, -3.0)),
        (135.0, (3.0, 3.0)),
        (225.0, (-3.0, 3.0)),
        (315.0, (-3.0, -3.0)),
        (0.0, (0.0, -5.0)),
        (90.0, (5.0, 0.0)),
        (180.0, (0.0, 5.0)),
        (270.0, (-5.0, 0.0)),
    ] {
        close_vec(
            drop_shadow_plan(&values(direction, 5.0, 0.0), &ONE).offset,
            want,
        );
    }
}

#[test]
fn any_other_shadow_moves_as_far_as_it_says() {
    let rad = 135.0f32.to_radians();
    let want = (f64::from(rad.sin() * 5.0), f64::from(-rad.cos() * 5.0));
    let close_vec = |got: Vec2, want: (f64, f64)| {
        assert!(
            (got.x - want.0).abs() < 1e-6 && (got.y - want.1).abs() < 1e-6,
            "{got:?} is not {want:?}"
        );
    };
    let drop = |softness: f32, snap: u8| {
        let values = [
            ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0)),
            ParamValue::Number(1.0),
            ParamValue::Number(135.0),
            ParamValue::Number(5.0),
            ParamValue::Number(softness),
            ParamValue::Choice(0),
            ParamValue::Choice(snap),
        ];
        drop_shadow_plan(&values, &ONE).offset
    };
    close_vec(drop(0.0, 0), want);
    close_vec(drop(4.0, 0), want);
    close_vec(drop(4.0, 1), want);
    let sharp_inner = inner_values([0.0, 0.0, 0.0], 1.0, 135.0, 5.0, 0.0, "normal");
    close_vec(inner_shadow_plan(&sharp_inner, &ONE).offset, want);
}

/// A `size` by `size` grid with the square from `from` to `to` (exclusive)
/// in straight `level` grey at `alpha`, premultiplied, clear elsewhere.
fn seen_through(size: u16, from: usize, to: usize, level: f32, alpha: f32) -> Pixels {
    let mut pixels = square(size, from, to, [level * alpha; 3]);
    for p in pixels.data_mut() {
        p[3] *= alpha;
    }
    pixels
}

/// `inner-shadow`'s values: `color` at `opacity`, moved `distance` px
/// towards `direction`, blurred by `softness`, laid by mode `mode` of
/// [`INNER_SHADOW_MODES`].
fn inner_values(
    color: [f32; 3],
    opacity: f32,
    direction: f32,
    distance: f32,
    softness: f32,
    mode: &str,
) -> Vec<ParamValue> {
    let mode = INNER_SHADOW_MODES
        .iter()
        .position(|m| *m == mode)
        .expect("a mode of the inner shadow");
    vec![
        ParamValue::Color(Color::rgba(color[0], color[1], color[2], 1.0)),
        ParamValue::Number(opacity),
        ParamValue::Number(direction),
        ParamValue::Number(distance),
        ParamValue::Number(softness),
        ParamValue::Choice(u8::try_from(mode).expect("few modes")),
    ]
}

#[test]
fn every_inner_shadow_mode_is_an_operation_and_multiply_comes_first() {
    assert_eq!(INNER_SHADOW_MODES[0], "multiply");
    for mode in INNER_SHADOW_MODES {
        assert!(Operation::named(mode).is_ok(), "`{mode}` is no operation");
    }
}

#[test]
fn an_inner_shadow_that_does_not_move_or_blur_changes_nothing() {
    let before = seen_through(12, 2, 10, 0.6, 1.0);
    let mut pixels = before.clone();
    let values = inner_values([1.0, 0.0, 0.0], 1.0, 90.0, 0.0, 0.0, "normal");
    inner_shadow(&mut pixels, &values, &ONE);
    for (got, want) in pixels.data().iter().zip(before.data()) {
        close(*got, *want);
    }
}

#[test]
fn an_inner_shadow_lies_along_the_edges_its_moved_outline_uncovers() {
    // Moved 3 px right (90°), the outline uncovers the square's 3 left
    // columns: there the shadow lays red at full opacity; nowhere else.
    let mut pixels = seen_through(14, 2, 12, 0.6, 1.0);
    let values = inner_values([1.0, 0.0, 0.0], 1.0, 90.0, 3.0, 0.0, "normal");
    inner_shadow(&mut pixels, &values, &ONE);
    for y in 2..12 {
        for x in 2..5 {
            close(pixels.get(x, y), [1.0, 0.0, 0.0, 1.0]);
        }
        for x in 5..12 {
            close(pixels.get(x, y), [0.6, 0.6, 0.6, 1.0]);
        }
    }
    // The clear pixels around the layer stay clear: the shadow lies inside.
    assert_eq!(pixels.get(0, 0), [0.0; 4]);
    assert_eq!(pixels.get(1, 6), [0.0; 4]);
    assert_eq!(pixels.get(12, 6), [0.0; 4]);
}

#[test]
fn what_lies_beyond_the_grid_counts_as_outside_the_outline() {
    // A layer that fills its whole grid, moved 2 px down (180°): its top
    // two rows are uncovered by what moved in from beyond the grid.
    let mut pixels = seen_through(8, 0, 8, 1.0, 1.0);
    let values = inner_values([0.0, 0.0, 0.0], 1.0, 180.0, 2.0, 0.0, "normal");
    inner_shadow(&mut pixels, &values, &ONE);
    close(pixels.get(4, 0), [0.0, 0.0, 0.0, 1.0]);
    close(pixels.get(4, 1), [0.0, 0.0, 0.0, 1.0]);
    close(pixels.get(4, 2), [1.0, 1.0, 1.0, 1.0]);
}

#[test]
fn an_inner_shadow_multiplies_by_default_at_its_opacity() {
    // Grey 0.5 under a 0.5 grey shadow at opacity 0.5, multiplied:
    // halfway from 0.5 to 0.5 · 0.5.
    let mut pixels = seen_through(14, 2, 12, 0.5, 1.0);
    let values = inner_values([0.5, 0.5, 0.5], 0.5, 270.0, 3.0, 0.0, "multiply");
    inner_shadow(&mut pixels, &values, &ONE);
    // Moved left (270°), the right columns are uncovered.
    close(pixels.get(10, 6), [0.375, 0.375, 0.375, 1.0]);
    close(pixels.get(4, 6), [0.5, 0.5, 0.5, 1.0]);
}

#[test]
fn an_inner_shadow_keeps_a_see_through_layers_alpha() {
    // A layer at alpha 0.5: where the moved outline lies over it, half of
    // each pixel is still uncovered, so half the shadow shows there, and
    // all of it in the band nothing moved over. Alpha stays 0.5.
    let mut pixels = seen_through(14, 2, 12, 1.0, 0.5);
    let values = inner_values([0.0, 0.0, 0.0], 1.0, 90.0, 3.0, 0.0, "normal");
    inner_shadow(&mut pixels, &values, &ONE);
    close(pixels.get(3, 6), [0.0, 0.0, 0.0, 0.5]);
    close(pixels.get(8, 6), [0.25, 0.25, 0.25, 0.5]);
    assert_eq!(pixels.get(1, 6), [0.0; 4]);
}

#[test]
fn a_soft_inner_shadow_is_the_drop_shadows_blur_turned_inside_out() {
    // A white layer under a black inner shadow laid normally comes out as
    // the moved, blurred alpha a lone white drop shadow of the same move
    // and softness draws, wherever the layer is.
    let layer = seen_through(40, 6, 34, 1.0, 1.0);
    let common = |values: &mut Vec<ParamValue>| values.truncate(5);
    let mut inner = layer.clone();
    inner_shadow(
        &mut inner,
        &inner_values([0.0, 0.0, 0.0], 1.0, 135.0, 4.0, 9.0, "normal"),
        &ONE,
    );
    let mut drop = inner_values([1.0, 1.0, 1.0], 1.0, 135.0, 4.0, 9.0, "normal");
    common(&mut drop);
    drop.extend([ParamValue::Choice(1), ParamValue::Choice(0)]);
    let mut alone = layer.clone();
    drop_shadow(&mut alone, &drop, &ONE);
    for y in 6..34 {
        for x in 6..34 {
            let (got, want) = (inner.get(x, y)[0], alone.get(x, y)[3]);
            assert!((got - want).abs() < 1e-5, "at {x},{y}: {got} is not {want}");
        }
    }
    // The shadow is soft: it fades into the layer from the lit edges.
    assert!(inner.get(7, 20)[0] < inner.get(12, 20)[0]);
    assert!(inner.get(12, 20)[0] < inner.get(20, 20)[0]);
}

#[test]
fn only_colours_past_the_threshold_glow() {
    let glow_of = |level: f32| {
        let mut pixels = Pixels::transparent(21, 1);
        pixels.data_mut()[10] = [level, level, level, 1.0];
        glow(&mut pixels, &glow_values(0.6), &ONE);
        pixels
    };
    assert_eq!(glow_of(0.5).get(12, 0), [0.0; 4]);
    let bright = glow_of(0.9);
    assert!(bright.get(12, 0)[3] > 0.0);
    // The original stays, its light added to.
    assert_eq!(bright.get(10, 0)[3], 1.0);
}

/// A glow's radius spreads its light as a Gaussian of 0.4 px per unit,
/// 4/3 of a blur's blurriness ([D193]): radius 10 plans the passes of a
/// Gaussian of 4 px, and those of a blurriness of 40/3.
///
/// [D193]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D193-a-glow-spreads-four-thirds-as-far-as-a-blur.md
#[test]
fn a_glow_radius_spreads_four_thirds_as_far_as_a_blurriness() {
    let plan = glow_plan(&glow_values(0.6), &ONE);
    assert_eq!(plan.blur, Blur::gaussian([4.0, 4.0], Edges::Transparent));
    let sigma = 10.0 * 4.0 / 3.0 * SIGMA_PER_BLURRINESS;
    assert_eq!(
        plan.blur,
        Blur::gaussian([sigma, sigma], Edges::Transparent)
    );
    assert_ne!(
        plan.blur,
        Blur::gaussian([3.0, 3.0], Edges::Transparent),
        "a radius of 10 no longer spreads as a blurriness of 10"
    );
}

/// `glow`'s values: `threshold`, radius 10, intensity 1, both ways, laid
/// over by add, in the original's colours.
fn glow_values(threshold: f32) -> Vec<ParamValue> {
    with_colours(
        &[
            ParamValue::Number(threshold),
            ParamValue::Number(10.0),
            ParamValue::Number(1.0),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        0,
        [1.0; 3],
        [0.0; 3],
    )
}

/// `glow`'s first six values followed by `colors` `colors`, colours `a`
/// and `b`, and the ramp's defaults: one triangle loop from A, phase 0,
/// midpoint a half; based on colour channels.
fn with_colours(first: &[ParamValue], colors: u8, a: [f32; 3], b: [f32; 3]) -> Vec<ParamValue> {
    let colour = |[r, g, b]: [f32; 3]| ParamValue::Color(Color::rgba(r, g, b, 1.0));
    // In the effect's order: the numbers, the ramp's, then the choices.
    let mut values = first[..3].to_vec();
    values.extend([
        colour(a),
        colour(b),
        ParamValue::Number(1.0),
        ParamValue::Number(0.0),
        ParamValue::Number(0.5),
    ]);
    values.extend_from_slice(&first[3..]);
    values.extend([
        ParamValue::Choice(colors),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
    ]);
    values
}

/// `values` with `based-on`, their last, set to `alpha`.
fn on_alpha(mut values: Vec<ParamValue>) -> Vec<ParamValue> {
    *values.last_mut().expect("glow values") = ParamValue::Choice(1);
    values
}

/// A ramp from `a` to `b` shaped by `looping`, one loop from phase 0 with
/// its midpoint a half.
fn ramp(looping: GlowLooping, a: [f32; 3], b: [f32; 3]) -> GlowRamp {
    GlowRamp {
        a,
        b,
        looping,
        loops: 1.0,
        phase: 0.0,
        midpoint: 0.5,
    }
}

fn near(x: [f32; 3], y: [f32; 3]) -> bool {
    x.iter().zip(y).all(|(p, q)| (p - q).abs() < 1e-5)
}

#[test]
fn a_ramp_runs_from_a_to_b_by_its_looping() {
    let (w, k) = ([1.0; 3], [0.0; 3]);
    // A triangle from A runs one way in a loop: from A to B (D140).
    let from_a = ramp(GlowLooping::TriangleFromA, w, k);
    assert!(near(from_a.at(0.0), w) && near(from_a.at(1.0), k));
    assert!(near(from_a.at(0.5), [0.5; 3]));
    assert!(near(from_a.at(0.25), [0.75; 3]));
    // From B it is the other way round.
    let from_b = ramp(GlowLooping::TriangleFromB, w, k);
    assert!(near(from_b.at(0.0), k) && near(from_b.at(0.5), [0.5; 3]) && near(from_b.at(1.0), w));
    // A sawtooth runs once from one to the other: the end of the loop is
    // its end, not the next loop's start.
    let a_to_b = ramp(GlowLooping::SawtoothAToB, w, k);
    assert!(near(a_to_b.at(0.0), w) && near(a_to_b.at(1.0), k) && near(a_to_b.at(0.5), [0.5; 3]));
    let b_to_a = ramp(GlowLooping::SawtoothBToA, w, k);
    assert!(near(b_to_a.at(0.0), k) && near(b_to_a.at(1.0), w));
}

#[test]
fn loops_phase_and_midpoint_move_the_ramp() {
    let (w, k) = ([1.0; 3], [0.0; 3]);
    // Two loops of a triangle reach B halfway and turn back to A, with no
    // jump where they turn.
    let two = GlowRamp {
        loops: 2.0,
        ..ramp(GlowLooping::TriangleFromA, w, k)
    };
    assert!(near(two.at(0.5), k) && near(two.at(1.0), w) && near(two.at(0.25), [0.5; 3]));
    assert!(near(two.at(0.499), two.at(0.501)));
    // Four loops are A, B, A, B, A at each quarter.
    let four = GlowRamp {
        loops: 4.0,
        ..ramp(GlowLooping::TriangleFromA, w, k)
    };
    for (level, colour) in [(0.25, k), (0.5, w), (0.75, k), (1.0, w)] {
        assert!(
            near(four.at(level), colour),
            "{level}: {:?}",
            four.at(level)
        );
    }
    // A phase of half a loop starts at B.
    let half = GlowRamp {
        phase: 0.5,
        ..ramp(GlowLooping::SawtoothAToB, w, k)
    };
    assert!(near(half.at(0.0), [0.5; 3]) && near(half.at(0.5), k));
    // The midpoint is where the two mix half and half; lower uses less A.
    let low = GlowRamp {
        midpoint: 0.25,
        ..ramp(GlowLooping::SawtoothAToB, w, k)
    };
    assert!(near(low.at(0.25), [0.5; 3]));
    assert!(low.at(0.5)[0] < 0.5);
}

#[test]
fn a_ramp_light_takes_the_ramps_colour_at_its_luma() {
    // Equal A and B: the light is that colour as bright as the light's
    // luma, its alpha kept, whatever its own colours (m613's 28 white
    // glows).
    let channels = GlowBase::ColorChannels;
    let white = ramp(GlowLooping::TriangleFromA, [1.0; 3], [1.0; 3]);
    let [r, g, b, a] = glow_ramp_light([0.4, 0.4, 0.4, 0.5], &white, channels);
    assert!(near([r, g, b], [0.4; 3]) && a == 0.5);
    let red = ramp(GlowLooping::TriangleFromA, [1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    let [r, g, b, _] = glow_ramp_light([0.0, 0.5, 0.0, 0.5], &red, channels);
    assert!(near([r, g, b], [0.7152 * 0.5, 0.0, 0.0]));
    // The ramp is read at the luma: white A, black B, a triangle from A
    // is a mid grey at a level of a half, times that level.
    let from_a = ramp(GlowLooping::TriangleFromA, [1.0; 3], [0.0; 3]);
    let [r, _, _, a] = glow_ramp_light([0.5, 0.5, 0.5, 1.0], &from_a, channels);
    assert!((r - 0.25).abs() < 1e-6 && a == 1.0);
    // No light, no colour.
    assert_eq!(glow_ramp_light([0.0; 4], &white, channels), [0.0; 4]);
}

#[test]
fn a_ramp_light_based_on_alpha_takes_the_ramps_colour_at_its_alpha() {
    let from_a = ramp(GlowLooping::TriangleFromA, [1.0; 3], [0.0; 3]);
    // Whole alpha reads B, black, whatever the light's colours.
    let [r, g, b, a] = glow_ramp_light([0.9, 0.2, 0.1, 1.0], &from_a, GlowBase::Alpha);
    assert!(near([r, g, b], [0.0; 3]) && a == 1.0);
    // Where the spread alpha falls short, the light turns towards A,
    // times its alpha.
    let [r, g, b, a] = glow_ramp_light([0.0, 0.0, 0.0, 0.5], &from_a, GlowBase::Alpha);
    assert!(near([r, g, b], [0.25; 3]) && a == 0.5);
}

#[test]
fn a_glow_based_on_alpha_lights_the_opaque_pixels_whatever_their_colour() {
    // Dark but opaque: lit whole. Bright but too clear: no light.
    assert_eq!(
        glow_alpha_light([0.1, 0.0, 0.05, 1.0], 0.6),
        [0.1, 0.0, 0.05, 1.0]
    );
    assert_eq!(glow_alpha_light([0.5, 0.5, 0.5, 0.5], 0.6), [0.0; 4]);
    assert_eq!(
        glow_alpha_light([0.3, 0.3, 0.3, 0.6], 0.6),
        [0.3, 0.3, 0.3, 0.6]
    );
    assert_eq!(glow_alpha_light([0.0; 4], 0.0), [0.0; 4]);
    // A dark grey dot glows by its alpha, and not by its channels.
    let glow_of = |values: &[ParamValue]| {
        let mut pixels = Pixels::transparent(21, 1);
        pixels.data_mut()[10] = [0.2, 0.2, 0.2, 1.0];
        glow(&mut pixels, values, &ONE);
        pixels.get(13, 0)
    };
    assert_eq!(glow_of(&glow_values(0.6)), [0.0; 4]);
    let [r, _, _, a] = glow_of(&on_alpha(glow_values(0.6)));
    assert!(r > 0.0 && a > 0.0);
}

#[test]
fn an_opaque_layer_glowing_by_alpha_in_white_and_black_lights_its_edges_only() {
    // m826's glow: based on alpha, white A, black B, one triangle loop,
    // over an opaque layer. Inside, the spread alpha is whole, which reads
    // B and adds nothing; towards the edges it falls, and they light. One
    // row, spread along it.
    let mut pixels = Pixels::made(61, 1, |_| [0.3, 0.3, 0.3, 1.0]);
    let values = on_alpha(with_colours(
        &[
            ParamValue::Number(0.6),
            ParamValue::Number(10.0),
            ParamValue::Number(1.0),
            ParamValue::Choice(1),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        1,
        [1.0; 3],
        [0.0; 3],
    ));
    glow(&mut pixels, &values, &ONE);
    assert!(
        (pixels.get(30, 0)[0] - 0.3).abs() < 1e-4,
        "{:?}",
        pixels.get(30, 0)
    );
    assert!(pixels.get(0, 0)[0] > 0.4, "{:?}", pixels.get(0, 0));
    assert!(pixels.get(0, 0)[0] > pixels.get(3, 0)[0]);
}

#[test]
fn a_glow_in_a_and_b_lights_in_the_ramps_colour() {
    let first = [
        ParamValue::Number(0.6),
        ParamValue::Number(10.0),
        ParamValue::Number(1.0),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
    ];
    // A yellow-green pixel with white A and B glows white, not its own
    // colour; in the original's colours it glows without blue.
    let lit = |colors: u8| {
        let mut pixels = Pixels::transparent(21, 1);
        pixels.data_mut()[10] = [0.7, 1.0, 0.05, 1.0];
        glow(
            &mut pixels,
            &with_colours(&first, colors, [1.0; 3], [1.0; 3]),
            &ONE,
        );
        pixels.get(13, 0)
    };
    let [r, g, b, a] = lit(1);
    assert!(a > 0.0 && r > 0.0 && r == g && g == b, "{:?}", lit(1));
    let [_, _, b, _] = lit(0);
    assert_eq!(b, 0.0);
}

#[test]
fn each_colour_channel_is_held_against_the_threshold() {
    // Pure red (luma 0.21) is past 0.6 in its red channel: it glows red,
    // and only red (m632's red text).
    let mut pixels = Pixels::transparent(21, 1);
    pixels.data_mut()[10] = [1.0, 0.0, 0.0, 1.0];
    glow(&mut pixels, &glow_values(0.6), &ONE);
    let [r, g, b, a] = pixels.get(12, 0);
    assert!(r > 0.0 && a > 0.0);
    assert_eq!([g, b], [0.0, 0.0]);
    // A blue past 0.6 in blue alone lights blue alone; its red and green,
    // below it, give nothing (m786's blue half).
    let mut pixels = Pixels::transparent(21, 1);
    pixels.data_mut()[10] = [0.3, 0.3, 1.0, 1.0];
    glow(&mut pixels, &glow_values(0.6), &ONE);
    let [r, g, b, _] = pixels.get(12, 0);
    assert_eq!([r, g], [0.0, 0.0]);
    assert!(b > 0.0);
    // A grey with no channel past it gives no light.
    let mut pixels = Pixels::transparent(21, 1);
    pixels.data_mut()[10] = [0.5, 0.55, 0.59, 1.0];
    glow(&mut pixels, &glow_values(0.6), &ONE);
    assert_eq!(pixels.get(12, 0), [0.0; 4]);
}

#[test]
fn a_glow_light_keeps_the_channels_past_the_threshold() {
    // Straight colours are held, so half-covered red is as bright as red.
    assert_eq!(glow_light([0.5, 0.1, 0.4, 0.5], 0.6), [0.5, 0.0, 0.4, 0.5]);
    // At the threshold a channel gives light; just below it none.
    assert_eq!(glow_light([0.6, 0.59, 0.0, 1.0], 0.6), [0.6, 0.0, 0.0, 1.0]);
    assert_eq!(glow_light([0.59, 0.59, 0.59, 1.0], 0.6), [0.0; 4]);
    // A clear pixel gives none, even at threshold 0.
    assert_eq!(glow_light([0.0; 4], 0.0), [0.0; 4]);
    // At threshold 0 every covered pixel gives all of itself.
    assert_eq!(glow_light([0.0, 0.2, 0.0, 0.5], 0.0), [0.0, 0.2, 0.0, 0.5]);
}

#[test]
fn a_glow_brighter_than_1_keeps_its_blurred_coverage() {
    // A faint blurred edge, a tenth covered, at intensity 4: its colour
    // brightens four times, but it stays a tenth covered rather than
    // turning 0.4 opaque.
    let edge = [0.05, 0.02, 0.0, 0.1];
    let bright = glow_bright(edge, 4.0);
    assert_eq!(bright[3], 0.1);
    assert!(
        (bright[0] - 0.1).abs() < 1e-6,
        "red held to its coverage: {bright:?}"
    );
    assert!(
        (bright[1] - 0.08).abs() < 1e-6,
        "green four times: {bright:?}"
    );
    // Under 1, colour and coverage fade alike, as before.
    let faded = glow_bright([0.4, 0.2, 0.0, 0.8], 0.5);
    for (got, want) in faded.iter().zip([0.2, 0.1, 0.0, 0.4]) {
        assert!((got - want).abs() < 1e-6, "{faded:?}");
    }
    // At 1 the light is as the blur left it.
    assert_eq!(glow_bright([0.3, 0.6, 0.1, 0.7], 1.0), [0.3, 0.6, 0.1, 0.7]);
}

/// A grey bar with a white pixel in its middle, glowing by `composite`
/// and the operation called `operation`.
fn glow_by(composite: u8, operation: &str) -> Pixels {
    let mut pixels = Pixels::transparent(21, 1);
    pixels.data_mut().fill(GREY);
    pixels.data_mut()[10] = [1.0; 4];
    let at = GLOW_OPERATIONS
        .iter()
        .position(|o| *o == operation)
        .unwrap();
    let values = with_colours(
        &[
            ParamValue::Number(0.6),
            ParamValue::Number(10.0),
            ParamValue::Number(1.0),
            ParamValue::Choice(0),
            ParamValue::Choice(composite),
            ParamValue::Choice(u8::try_from(at).unwrap()),
        ],
        0,
        [1.0; 3],
        [0.0; 3],
    );
    glow(&mut pixels, &values, &ONE);
    pixels
}

const GREY: Pixel = [0.4, 0.4, 0.4, 1.0];

#[test]
fn every_glow_operation_is_an_operation() {
    assert_eq!(GLOW_OPERATIONS[0], "add");
    for name in GLOW_OPERATIONS {
        assert!(Operation::named(name).is_ok(), "{name}");
    }
}

#[test]
fn a_glow_combines_with_its_layer_by_its_operation() {
    // Beside the white pixel its light is white at some alpha `a`.
    let alone = glow_by(1, "add").get(12, 0);
    let a = alone[3];
    assert!(a > 0.0 && a < 1.0 && alone[0] == a, "{alone:?}");
    let grey = GREY[0];
    // Laid over the grey: added, screened, or covering it by `a`.
    let near = |op: &str, composite: u8| glow_by(composite, op).get(12, 0)[0];
    assert!((near("add", 0) - (grey + a)).abs() < 1e-6);
    assert!((near("screen", 0) - (grey + a - grey * a)).abs() < 1e-6);
    assert!((near("normal", 0) - (grey + (1.0 - grey) * a)).abs() < 1e-6);
    // Behind the opaque grey, normal light is hidden; screen is the same
    // either way round.
    assert_eq!(glow_by(2, "normal").get(12, 0), GREY);
    assert!((near("screen", 2) - near("screen", 0)).abs() < 1e-6);
    // Alone, the light is all there is, whatever the operation.
    assert_eq!(glow_by(1, "screen").get(12, 0), alone);
}

#[test]
fn sharpen_pushes_a_pixel_away_from_its_neighbours() {
    let mut pixels = Pixels::transparent(3, 3);
    pixels.data_mut().fill([0.5, 0.5, 0.5, 1.0]);
    pixels.data_mut()[4] = [0.6, 0.6, 0.6, 1.0];
    sharpen(&mut pixels, &[ParamValue::Number(100.0)], &ONE);
    assert!((pixels.get(1, 1)[0] - 0.7).abs() < 1e-6);
    // Its neighbour moves the other way; a corner beside only flat colour
    // stays as it is.
    assert!((pixels.get(1, 0)[0] - 0.475).abs() < 1e-6);
    assert!((pixels.get(0, 0)[0] - 0.5).abs() < 1e-6);
}

/// An opaque 6 by 3 grid, black in its left half and white in its right.
fn step() -> Pixels {
    let mut pixels = Pixels::transparent(6, 3);
    for (i, p) in pixels.data_mut().iter_mut().enumerate() {
        let v = if i % 6 < 3 { 0.0 } else { 1.0 };
        *p = [v, v, v, 1.0];
    }
    pixels
}

#[test]
fn edges_are_lines_where_the_colour_changes() {
    use ParamValue::{Choice, Number};
    // Light on dark: the two columns either side of the step light up
    // fully, the others stay black.
    let mut pixels = step();
    find_edges(&mut pixels, &[Number(0.0), Choice(1)], &ONE);
    let row: Vec<f32> = (0..6).map(|x| pixels.get(x, 1)[0]).collect();
    assert_eq!(row, [0.0, 0.0, 1.0, 1.0, 0.0, 0.0]);
    assert_eq!(pixels.get(2, 1)[3], 1.0);
    // Dark on light is the inverse, and the blend lets the layer through.
    let mut pixels = step();
    find_edges(&mut pixels, &[Number(0.5), Choice(0)], &ONE);
    let row: Vec<f32> = (0..6).map(|x| pixels.get(x, 1)[0]).collect();
    assert_eq!(row, [0.5, 0.5, 0.0, 0.5, 1.0, 1.0]);
}

#[test]
fn edges_keep_the_layers_alpha() {
    use ParamValue::{Choice, Number};
    // A clear pixel stays clear; the edge of an opaque one against it is
    // a change of colour.
    let mut pixels = impulse(3, 3, 1, 1);
    find_edges(&mut pixels, &[Number(0.0), Choice(1)], &ONE);
    assert_eq!(pixels.get(0, 0), [0.0; 4]);
    assert_eq!(pixels.get(1, 1), [0.0, 0.0, 0.0, 1.0]);
    let mut pixels = impulse(3, 3, 1, 1);
    find_edges(&mut pixels, &[Number(0.0), Choice(0)], &ONE);
    assert_eq!(pixels.get(1, 1), [1.0; 4]);
}

#[test]
fn a_blur_skips_only_lines_a_pass_leaves_as_they_are() {
    use crate::oracle::assert_same_bits;
    // Lines of +0.0 beside ones of -0.0 and ones crossing a speck.
    let (width, height) = (37usize, 23usize);
    let mut pixels = Pixels::transparent(width as u16, height as u16);
    for (i, p) in pixels.data_mut().iter_mut().enumerate() {
        let (x, y) = (i % width, i / width);
        if y == 5 || x == 9 {
            *p = [-0.0; 4];
        }
        if (x, y) == (20, 15) {
            *p = [0.5, 0.25, 0.0, 1.0];
        }
    }
    for edges in [Edges::Transparent, Edges::Repeat] {
        for radius in [0.4f32, 1.0, 3.7] {
            let (whole, part) = (radius.floor() as usize, radius.fract());
            // The reference: every row, then every column, passed alone.
            let mut want = pixels.data().to_vec();
            let mut padded = Vec::new();
            for row in want.chunks_exact_mut(width) {
                for _ in 0..3 {
                    box_pass_reference(row, whole, part, edges, &mut padded);
                }
            }
            for x in 0..width {
                let mut column: Vec<Pixel> = want.iter().skip(x).step_by(width).copied().collect();
                for _ in 0..3 {
                    box_pass_reference(&mut column, whole, part, edges, &mut padded);
                }
                for (item, v) in want.iter_mut().skip(x).step_by(width).zip(column) {
                    *item = v;
                }
            }
            let mut got = pixels.clone();
            along(&mut got, 0, radius, 3, edges);
            along(&mut got, 1, radius, 3, edges);
            assert_same_bits(&format!("radius {radius}, {edges:?}"), &want, got.data());
        }
    }
}

/// A line of runs: stretches of one pixel, each a zero of either sign, an
/// edge value or a noise pixel, from one pixel long to past any window,
/// between stretches of noise.
fn runs_line(noise: &mut crate::oracle::Noise, len: usize) -> Vec<Pixel> {
    let mut line = Vec::with_capacity(len);
    while line.len() < len {
        let value = match noise.bits() % 6 {
            0 => [0.0; 4],
            1 => [-0.0; 4],
            2 => [0.0, -0.0, 0.0, 0.0],
            3 => [noise.float(); 4],
            _ => noise.pixel(),
        };
        let long = match noise.bits() % 4 {
            0 => 1 + noise.bits() as usize % 4,
            1 => 1 + noise.bits() as usize % 40,
            _ => 1 + noise.bits() as usize % 400,
        };
        line.extend(std::iter::repeat_n(value, long.min(len - line.len())));
        // Noise between runs, so runs end inside windows.
        let between = noise.bits() as usize % 6;
        for _ in 0..between.min(len - line.len()) {
            line.push(noise.pixel());
        }
    }
    line
}

#[test]
fn a_box_pass_over_runs_has_the_bits_of_its_reference() {
    use crate::oracle::{Noise, WIDTHS, assert_same_bits};
    let mut noise = Noise::new(93);
    let lengths = WIDTHS.iter().copied().chain([64, 100, 257, 1000, 2049]);
    let mut padded = Vec::new();
    for len in lengths {
        for case in 0..24 {
            let whole = match case % 4 {
                0 => case % 3,
                1 => noise.bits() as usize % 8,
                2 => noise.bits() as usize % 64,
                _ => noise.bits() as usize % 600,
            };
            let part = [0.0, 0.25, 0.5, noise.unit()][case % 4];
            if whole == 0 && part <= 0.0 {
                continue;
            }
            for edges in [Edges::Transparent, Edges::Repeat] {
                let line = runs_line(&mut noise, len);
                // Three passes in a row, as a Gaussian runs them: the
                // later ones read what the first made of the runs.
                let (mut want, mut got) = (line.clone(), line);
                for pass in 0..3 {
                    box_pass_reference(&mut want, whole, part, edges, &mut padded);
                    box_pass(&mut got, whole, part, edges, &mut padded);
                    let what =
                        format!("length {len}, radius {whole} + {part}, {edges:?}, pass {pass}");
                    assert_same_bits(&what, &want, &got);
                }
            }
        }
    }
}

#[test]
fn a_box_pass_steps_over_runs_of_any_value_but_not_past_them() {
    use crate::oracle::{assert_same_bits, edge_floats};
    // Every edge value as a run that fills the line, ends inside it, or
    // sits between two others, at radii shorter and longer than the run.
    let mut padded = Vec::new();
    for value in edge_floats() {
        for (len, at, long) in [(40, 0, 40), (40, 5, 30), (40, 10, 3), (300, 100, 120)] {
            for whole in [0, 1, 4, 13, 50] {
                for edges in [Edges::Transparent, Edges::Repeat] {
                    let mut line: Vec<Pixel> =
                        (0..len).map(|i| [i as f32 / 7.0, 0.5, -0.0, 1.0]).collect();
                    line[at..at + long].fill([value, value, 0.25, value]);
                    let (mut want, mut got) = (line.clone(), line);
                    box_pass_reference(&mut want, whole, 0.375, edges, &mut padded);
                    box_pass(&mut got, whole, 0.375, edges, &mut padded);
                    let what = format!(
                        "{value:?} from {at} for {long} of {len}, radius {whole}, {edges:?}"
                    );
                    assert_same_bits(&what, &want, &got);
                }
            }
        }
    }
}

#[test]
fn a_blur_over_runs_and_empty_columns_has_the_bits_of_its_reference() {
    use crate::oracle::{Noise, assert_same_bits, on_threads};
    // A grid mostly of nothing, with a patch of runs and noise, a column of
    // -0.0 and a row of one colour: rows and columns of +0.0, runs inside
    // windows, and sums an f64 holds only rounded.
    // Past a mebibyte of floats, so the grids and bands come from the
    // block store, dirty or poisoned.
    let (width, height) = (211usize, 311usize);
    let mut noise = Noise::new(7);
    let mut pixels = Pixels::transparent(width as u16, height as u16);
    for y in 30..70 {
        let line = runs_line(&mut noise, 90);
        pixels.data_mut()[y * width + 60..y * width + 150].copy_from_slice(&line);
    }
    for y in 0..height {
        pixels.data_mut()[y * width + 5] = [-0.0; 4];
    }
    pixels.data_mut()[80 * width..81 * width].fill([0.25, 0.5, 0.0, 0.75]);
    for edges in [Edges::Transparent, Edges::Repeat] {
        for radius in [0.6f32, 2.0, 9.25, 40.5] {
            let (whole, part) = (radius.floor() as usize, radius.fract());
            let mut want = pixels.data().to_vec();
            let mut padded = Vec::new();
            for row in want.chunks_exact_mut(width) {
                for _ in 0..3 {
                    box_pass_reference(row, whole, part, edges, &mut padded);
                }
            }
            for x in 0..width {
                let mut column: Vec<Pixel> = want.iter().skip(x).step_by(width).copied().collect();
                for _ in 0..3 {
                    box_pass_reference(&mut column, whole, part, edges, &mut padded);
                }
                for (item, v) in want.iter_mut().skip(x).step_by(width).zip(column) {
                    *item = v;
                }
            }
            for (threads, poison) in [(1, 0xFF), (4, 0x7F)] {
                for split in [Some(1), Some(7), Some(333), None] {
                    crate::allocator::wired();
                    crate::memory::set_poison(Some(poison));
                    crate::par::split_in_tests(split);
                    let mut got = pixels.clone();
                    on_threads(threads, || {
                        along(&mut got, 0, radius, 3, edges);
                        along(&mut got, 1, radius, 3, edges);
                    });
                    crate::par::split_in_tests(None);
                    crate::memory::set_poison(None);
                    let what =
                        format!("radius {radius}, {edges:?}, {threads} threads, split {split:?}");
                    assert_same_bits(&what, &want, got.data());
                }
            }
        }
    }
}

/// A `size` square grid, clear but for an opaque square of `colour` from
/// `from` to `to` (exclusive) each way.
fn square(size: u16, from: usize, to: usize, colour: [f32; 3]) -> Pixels {
    let mut pixels = Pixels::transparent(size, size);
    let width = usize::from(size);
    for (i, p) in pixels.data_mut().iter_mut().enumerate() {
        let (x, y) = (i % width, i / width);
        if (from..to).contains(&x) && (from..to).contains(&y) {
            *p = [colour[0], colour[1], colour[2], 1.0];
        }
    }
    pixels
}

/// The alphas of row `y`.
fn alphas(pixels: &Pixels, y: usize) -> Vec<f32> {
    (0..usize::from(pixels.width()))
        .map(|x| pixels.get(x as i64, y as i64)[3])
        .collect()
}

#[test]
fn a_choke_moves_a_thick_fills_edge_in_and_keeps_its_colour() {
    let mut pixels = square(31, 5, 26, [0.2, 0.4, 0.6]);
    simple_choker(&mut pixels, &[ParamValue::Number(4.0)], &ONE);
    // Blurred by 1.6 px, the matte crosses the middle of its top third
    // 1.5 px inside the edge at x 5, between the centres of px 6 and 7.
    let row = alphas(&pixels, 15);
    assert_eq!(row[..5], [0.0; 5]);
    assert!(row[5] < 0.1 && row[6] < 0.5 && row[7] > 0.6, "{row:?}");
    assert!(row[15] > 0.999, "{row:?}");
    let [r, g, b, a] = pixels.get(15, 15);
    for (got, straight) in [(r, 0.2), (g, 0.4), (b, 0.6)] {
        assert!((got / a - straight).abs() < 1e-5, "{got} of {a}");
    }
}

#[test]
fn a_choke_clears_a_flat_matte_up_to_two_thirds_and_stretches_the_rest() {
    for (level, kept) in [
        (0.5, 0.0),
        (2.0 / 3.0, 0.0),
        (0.75, 0.25),
        (0.9, 0.7),
        (1.0, 1.0),
    ] {
        let mut pixels = Pixels::made(9, 9, |_| [level * 0.5, 0.0, 0.0, level]);
        simple_choker(&mut pixels, &[ParamValue::Number(1.75)], &ONE);
        // To the frame's edge too, which chokes nothing.
        for (x, y) in [(4, 4), (0, 0)] {
            let [r, _, _, a] = pixels.get(x, y);
            assert!((a - kept).abs() < 1e-5, "{level}: {a}");
            assert!((r - kept * 0.5).abs() < 1e-5, "{level}: {r}");
        }
    }
}

#[test]
fn a_choke_adds_nothing_where_the_matte_was_thin() {
    // A faint px in an opaque fill is lifted by the blur, not by the choke.
    let mut pixels = Pixels::made(21, 21, |_| [1.0; 4]);
    pixels.data_mut()[10 * 21 + 10] = [0.25; 4];
    simple_choker(&mut pixels, &[ParamValue::Number(6.0)], &ONE);
    assert!(pixels.get(10, 10)[3] <= 0.25);
}

#[test]
fn a_negative_choke_spreads_by_a_disc_with_its_colour() {
    let mut pixels = Pixels::transparent(9, 9);
    pixels.data_mut()[4 * 9 + 4] = [0.5, 0.0, 0.0, 0.5];
    simple_choker(&mut pixels, &[ParamValue::Number(-2.0)], &ONE);
    // A disc 2 px across has a radius of 1, a plus: the pixel and its four
    // neighbours.
    for (x, y) in [(4, 4), (3, 4), (5, 4), (4, 3), (4, 5)] {
        assert_eq!(pixels.get(x, y), [0.5, 0.0, 0.0, 0.5], "{x} {y}");
    }
    assert_eq!(pixels.get(3, 3), [0.0; 4]);
}

#[test]
fn a_choke_is_measured_in_the_layer_px_its_scale_draws() {
    let doubled = Space {
        transform: Affine::scale(2.0),
        ..ONE
    };
    // 3 layer px across, half of it each side, at twice the size.
    assert_eq!(
        simple_choker_plan(&[ParamValue::Number(-3.0)], &doubled),
        SimpleChoker::Spread { radius: 3.0 }
    );
    assert_eq!(
        simple_choker_plan(&[ParamValue::Number(5.0)], &doubled),
        SimpleChoker::Choke { sigma: 4.0 }
    );
    let mut pixels = square(9, 2, 7, [1.0; 3]);
    let before = pixels.clone();
    simple_choker(&mut pixels, &[ParamValue::Number(0.0)], &ONE);
    assert_eq!(pixels, before);
}

#[test]
fn a_disc_morph_is_the_least_or_largest_within_the_disc() {
    let (width, height) = (23usize, 17usize);
    // A fixed scramble of values.
    let plane: Vec<f32> = (0..width * height)
        .map(|i| ((i * 7919 + 13) % 101) as f32 / 100.0)
        .collect();
    for radius in [1usize, 2, 3, 5] {
        for dilate in [false, true] {
            let fast = disc_morph(&plane, width, height, radius, dilate);
            let r = radius as i64;
            for y in 0..height as i64 {
                for x in 0..width as i64 {
                    let mut best = plane[(y as usize) * width + x as usize];
                    for dy in -r..=r {
                        for dx in -r..=r {
                            if dx * dx + dy * dy > r * r {
                                continue;
                            }
                            let sx = (x + dx).clamp(0, width as i64 - 1) as usize;
                            let sy = (y + dy).clamp(0, height as i64 - 1) as usize;
                            let v = plane[sy * width + sx];
                            best = if dilate { best.max(v) } else { best.min(v) };
                        }
                    }
                    assert_eq!(
                        fast[(y as usize) * width + x as usize],
                        best,
                        "{radius} {dilate} {x} {y}"
                    );
                }
            }
        }
    }
}

/// Naive O(N * R) 1D morphological extremum matching [`morph_line`] for
/// verification across fractional radii, huge radii, and both edge modes.
fn naive_morph_line(line: &[f32], radius: f32, op: fn(f32, f32) -> f32, edges: Edges) -> Vec<f32> {
    let n = line.len();
    if n == 0 || !radius.is_finite() || radius <= 0.0 {
        return line.to_vec();
    }
    let whole = radius.floor() as isize;
    let share = radius - radius.floor();
    let sample = |idx: isize| -> f32 {
        if idx < 0 {
            match edges {
                Edges::Transparent => 0.0,
                Edges::Repeat | Edges::Mirror => line[0],
            }
        } else if idx >= n as isize {
            match edges {
                Edges::Transparent => 0.0,
                Edges::Repeat | Edges::Mirror => line[n - 1],
            }
        } else {
            line[idx as usize]
        }
    };
    let window = |i: usize, r: isize| -> f32 {
        let mut acc = line[i];
        for d in -r..=r {
            acc = op(acc, sample(i as isize + d));
        }
        acc
    };
    (0..n)
        .map(|i| {
            let lo = window(i, whole);
            if share <= 0.0 {
                lo
            } else {
                let hi = window(i, whole + 1);
                lo + (hi - lo) * share
            }
        })
        .collect()
}

#[test]
fn minimax_1d_and_2d_match_naive_separable_box_reference() {
    type BinOp = fn(f32, f32) -> f32;
    let ops: &[(usize, &[BinOp])] = &[
        (0, &[f32::max]),
        (1, &[f32::min]),
        (2, &[f32::min, f32::max]),
        (3, &[f32::max, f32::min]),
    ];
    for &(w, h) in &[(1usize, 1usize), (2, 3), (17, 13)] {
        let mut pixels = Pixels::transparent(w as u16, h as u16);
        for (i, p) in pixels.data_mut().iter_mut().enumerate() {
            let a = if (i * 37 + 5) % 11 == 0 {
                0.0
            } else {
                ((i * 19 + 3) % 10 + 1) as f32 / 10.0
            };
            let r = ((i * 7 + 1) % 13) as f32 / 12.0;
            let g = ((i * 11 + 4) % 13) as f32 / 12.0;
            let b = ((i * 13 + 7) % 13) as f32 / 12.0;
            *p = [r * a, g * a, b * a, a];
        }
        for &radius in &[0.0f32, 0.25, 0.5, 1.0, 1.75, 2.0, 5.0, 30.0] {
            for &(op_choice, op_list) in ops {
                for dim in [0u8, 1, 2] {
                    for edge_choice in [0u8, 1] {
                        let edges = Edges::from_choice(usize::from(edge_choice));
                        let mut got = pixels.clone();
                        minimax(
                            &mut got,
                            &[
                                ParamValue::Number(radius),
                                ParamValue::Choice(op_choice as u8),
                                ParamValue::Choice(1), // alpha-and-color
                                ParamValue::Choice(dim),
                                ParamValue::Choice(edge_choice),
                            ],
                            &ONE,
                        );
                        // Expected straight planes.
                        let mut planes: [Vec<f32>; 4] = std::array::from_fn(|c| {
                            pixels
                                .data()
                                .iter()
                                .map(|p| {
                                    if c == 3 {
                                        p[3].clamp(0.0, 1.0)
                                    } else if p[3] > 0.0 {
                                        (p[c] / p[3]).clamp(0.0, 1.0)
                                    } else {
                                        0.0
                                    }
                                })
                                .collect()
                        });
                        for &op in op_list {
                            // A pixel keeps its own straight value; the window
                            // reads its neighbours' as far as they are known.
                            let extremum = if op(0.0, 1.0) == 1.0 {
                                Extremum::Max
                            } else {
                                Extremum::Min
                            };
                            let alpha_before = planes[3].clone();
                            for (c, plane) in planes.iter_mut().enumerate() {
                                let mut known: Vec<f32> = if c == 3 {
                                    plane.clone()
                                } else {
                                    plane
                                        .iter()
                                        .zip(&alpha_before)
                                        .map(|(&v, &a)| extremum.known(v, a))
                                        .collect()
                                };
                                if dim == 0 || dim == 1 {
                                    for y in 0..h {
                                        let row = &known[y * w..(y + 1) * w];
                                        let next = naive_morph_line(row, radius, op, edges);
                                        known[y * w..(y + 1) * w].copy_from_slice(&next);
                                    }
                                }
                                if dim == 0 || dim == 2 {
                                    for x in 0..w {
                                        let col: Vec<f32> =
                                            (0..h).map(|y| known[y * w + x]).collect();
                                        let next = naive_morph_line(&col, radius, op, edges);
                                        for y in 0..h {
                                            known[y * w + x] = next[y];
                                        }
                                    }
                                }
                                if c == 3 {
                                    *plane = known;
                                } else {
                                    for (v, &k) in plane.iter_mut().zip(&known) {
                                        *v = op(*v, k);
                                    }
                                }
                            }
                        }
                        for (i, got_px) in got.data().iter().enumerate() {
                            let a = planes[3][i].clamp(0.0, 1.0);
                            let want = [planes[0][i] * a, planes[1][i] * a, planes[2][i] * a, a];
                            for (c, (&g, &w_c)) in got_px.iter().zip(&want).enumerate() {
                                assert!(
                                    (g - w_c).abs() < 1e-5,
                                    "{w}x{h} r={radius} op={op_choice} dim={dim} edge={edge_choice} idx={i} c={c}: got={g} want={w_c}",
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

/// An opaque row beside a row its layer's edge barely covers, as a
/// composition's edge lands when the layer is moved by a fraction of a px.
fn edge_rows(edge: [u8; 4]) -> Pixels {
    let mut pixels = Pixels::transparent(1, 4);
    let opaque = [199.0 / 255.0, 44.0 / 255.0, 111.0 / 255.0, 1.0];
    let edge = edge.map(|v| f32::from(v) / 255.0);
    pixels
        .data_mut()
        .copy_from_slice(&[[0.0; 4], edge, opaque, opaque]);
    pixels
}

#[test]
fn minimax_does_not_spread_the_rounding_of_a_barely_covered_edge() {
    // 8/255 of the colour 199, 44, 111 rounds to 6, 1, 3 or 7, 2, 4 by
    // how the 8 bits round; divided by 8/255 that reads 191 or 223 for
    // 199. Neither reading may reach the opaque row, by a maximum or a
    // minimum, while the edge's own straight colour stays as it was.
    for edge in [[6, 1, 3, 8], [7, 2, 4, 8]] {
        for op in [0u8, 1] {
            let mut got = edge_rows(edge);
            minimax(
                &mut got,
                &[
                    ParamValue::Number(1.0),
                    ParamValue::Choice(op),
                    ParamValue::Choice(0), // color
                    ParamValue::Choice(0), // both
                    ParamValue::Choice(1), // repeat, so only the edge borders it
                ],
                &ONE,
            );
            let want = edge_rows(edge);
            assert_eq!(got.data()[2], want.data()[2], "edge {edge:?} op {op}");
            assert_eq!(got.data()[1][3], want.data()[1][3]);
        }
    }
}

#[test]
fn minimax_spreads_an_opaque_neighbour_as_it_is() {
    // Full alpha is known exactly, so its straight colour spreads whole.
    let mut pixels = Pixels::transparent(3, 1);
    pixels.data_mut().copy_from_slice(&[
        [0.2, 0.2, 0.2, 1.0],
        [0.9, 0.1, 0.4, 1.0],
        [0.25, 0.25, 0.25, 0.5],
    ]);
    minimax(
        &mut pixels,
        &[
            ParamValue::Number(1.0),
            ParamValue::Choice(0), // maximum
            ParamValue::Choice(0), // color
            ParamValue::Choice(1), // horizontal
            ParamValue::Choice(1), // repeat
        ],
        &ONE,
    );
    let [r, g, b, a] = pixels.data()[0];
    assert_eq!([r, g, b, a], [0.9, 0.2, 0.4, 1.0]);
    // The half-covered pixel takes the opaque one's red whole, at its alpha.
    assert!((pixels.data()[2][0] - 0.45).abs() < 1e-6);
}

#[test]
fn minimax_respects_all_six_channel_modes_and_premultiplied_invariants() {
    let mut base = Pixels::transparent(7, 7);
    // Semi-transparent antialiased border around an opaque center pixel.
    for y in 1..6 {
        for x in 1..6 {
            let a = if (2..5).contains(&x) && (2..5).contains(&y) {
                1.0
            } else {
                0.25
            };
            let straight = if x == 3 && y == 3 {
                [1.0, 0.2, 0.4]
            } else {
                [0.2, 0.8, 0.3]
            };
            base.data_mut()[y * 7 + x] = [straight[0] * a, straight[1] * a, straight[2] * a, a];
        }
    }

    // Channel 0 (`color`): straight RGB expands, alpha unchanged, invariant holds.
    let mut color_only = base.clone();
    minimax(
        &mut color_only,
        &[
            ParamValue::Number(1.0),
            ParamValue::Choice(0), // maximum
            ParamValue::Choice(0), // color
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        &ONE,
    );
    // Pixel (2, 2) gets straight red=1.0, green=0.8, blue=0.4 at its original alpha 1.0.
    assert_eq!(color_only.get(2, 2), [1.0, 0.8, 0.4, 1.0]);
    // Transparent pixel (0, 0) keeps alpha 0 and zero premultiplied RGB.
    assert_eq!(color_only.get(0, 0), [0.0, 0.0, 0.0, 0.0]);

    // Channel 2..=4 (`red`, `green`, `blue`): only that straight channel changes.
    for (choice_idx, ch) in [(2u8, 0usize), (3u8, 1usize), (4u8, 2usize)] {
        let mut single = base.clone();
        minimax(
            &mut single,
            &[
                ParamValue::Number(1.0),
                ParamValue::Choice(0),
                ParamValue::Choice(choice_idx),
                ParamValue::Choice(0),
                ParamValue::Choice(0),
            ],
            &ONE,
        );
        for (got, orig) in single.data().iter().zip(base.data().iter()) {
            assert_eq!(got[3], orig[3]);
            for c in 0..3 {
                assert!(got[c] <= got[3] + 1e-6);
                if c != ch {
                    assert_eq!(got[c], orig[c]);
                }
            }
        }
        assert!(single.get(2, 2)[ch] >= base.get(2, 2)[ch]);
    }

    // Channel 5 (`alpha`): alpha dilates onto transparent (0, 1) as black, keeps interior color.
    let mut alpha_only = base.clone();
    minimax(
        &mut alpha_only,
        &[
            ParamValue::Number(1.0),
            ParamValue::Choice(0),
            ParamValue::Choice(5),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        &ONE,
    );
    assert_eq!(alpha_only.get(0, 1), [0.0, 0.0, 0.0, 0.25]);
    assert_eq!(alpha_only.get(1, 1), [0.2, 0.8, 0.3, 1.0]);
    for p in alpha_only.data() {
        for c in 0..3 {
            assert!(p[c] <= p[3] + 1e-6);
        }
    }
}

#[test]
fn minimax_edge_mode_controls_border_shrink_and_scales_per_axis() {
    let mut full = Pixels::transparent(5, 5);
    full.data_mut().fill([0.4, 0.6, 0.8, 1.0]);

    let mut shrunk = full.clone();
    minimax(
        &mut shrunk,
        &[
            ParamValue::Number(1.0),
            ParamValue::Choice(1), // minimum
            ParamValue::Choice(1), // alpha-and-color
            ParamValue::Choice(0), // both
            ParamValue::Choice(0), // transparent
        ],
        &ONE,
    );
    assert_eq!(shrunk.get(0, 0), [0.0, 0.0, 0.0, 0.0]);
    assert_eq!(shrunk.get(2, 2), [0.4, 0.6, 0.8, 1.0]);

    let mut kept = full.clone();
    minimax(
        &mut kept,
        &[
            ParamValue::Number(1.0),
            ParamValue::Choice(1), // minimum
            ParamValue::Choice(1), // alpha-and-color
            ParamValue::Choice(0), // both
            ParamValue::Choice(1), // repeat
        ],
        &ONE,
    );
    assert_eq!(kept, full);

    let non_uniform = Space {
        transform: Affine::scale_non_uniform(0.5, 2.0),
        ..ONE
    };
    let plan = minimax_plan(
        &[
            ParamValue::Number(10.0),
            ParamValue::Choice(3), // maximum-then-minimum
            ParamValue::Choice(0),
            ParamValue::Choice(0),
            ParamValue::Choice(1),
        ],
        &non_uniform,
    );
    assert_eq!(
        plan,
        Minimax {
            radius_x: 5.0,
            radius_y: 20.0,
            operation: MinimaxOperation::MaximumThenMinimum,
            channel: MinimaxChannel::Color,
            edges: Edges::Repeat,
            round: false,
        }
    );

    // Radius 0 is an exact no-op.
    let mut untouched = square(7, 2, 5, [0.3, 0.5, 0.7]);
    let before = untouched.clone();
    minimax(
        &mut untouched,
        &[
            ParamValue::Number(0.0),
            ParamValue::Choice(1),
            ParamValue::Choice(1),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        &ONE,
    );
    assert_eq!(untouched, before);
}

#[test]
fn median_removes_isolated_spike_and_respects_alpha_toggle() {
    let mut img = Pixels::made(9, 9, |i| {
        if i == 4 * 9 + 4 {
            [1.0, 1.0, 1.0, 1.0]
        } else {
            [0.2, 0.4, 0.6, 1.0]
        }
    });
    let mut noop = img.clone();
    median(
        &mut noop,
        &[ParamValue::Number(0.0), ParamValue::Choice(0)],
        &ONE,
    );
    assert_eq!(noop, img);

    median(
        &mut img,
        &[ParamValue::Number(1.0), ParamValue::Choice(0)],
        &ONE,
    );
    let c = img.data()[4 * 9 + 4];
    assert!((c[0] - 0.2).abs() < 0.01 && (c[1] - 0.4).abs() < 0.01 && (c[2] - 0.6).abs() < 0.01);

    // Isolated transparent hole stays transparent with alpha=off, gets filled with alpha=on.
    let hole = Pixels::made(9, 9, |i| {
        if i == 4 * 9 + 4 {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            [0.5, 0.5, 0.5, 1.0]
        }
    });
    let mut keep_a = hole.clone();
    median(
        &mut keep_a,
        &[ParamValue::Number(1.0), ParamValue::Choice(0)],
        &ONE,
    );
    assert_eq!(keep_a.data()[4 * 9 + 4][3], 0.0);

    let mut filt_a = hole.clone();
    median(
        &mut filt_a,
        &[ParamValue::Number(1.0), ParamValue::Choice(1)],
        &ONE,
    );
    assert!((filt_a.data()[4 * 9 + 4][3] - 1.0).abs() < 0.01);
}

#[test]
fn channel_blur_blurs_channels_independently() {
    let img = Pixels::made(11, 11, |i| {
        if i == 5 * 11 + 5 {
            [1.0, 0.8, 0.6, 1.0]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        }
    });
    let mut red_only = img.clone();
    channel_blur(
        &mut red_only,
        &[
            ParamValue::Number(10.0),
            ParamValue::Number(0.0),
            ParamValue::Number(0.0),
            ParamValue::Number(0.0),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        &ONE,
    );
    let center = red_only.data()[5 * 11 + 5];
    let neighbor = red_only.data()[5 * 11 + 6];
    assert!(center[0] < 0.9 && neighbor[0] > 0.01, "red should blur");
    assert_eq!(center[1], 0.8);
    assert_eq!(neighbor[1], 0.0);
    assert_eq!(center[2], 0.6);
    assert_eq!(center[3], 1.0);
}

#[test]
fn matte_choker_expands_on_negative_choke_and_shrinks_on_positive() {
    let img = Pixels::made(15, 15, |i| {
        let (x, y) = (i % 15, i / 15);
        if (5..=9).contains(&x) && (5..=9).contains(&y) {
            [1.0, 0.2, 0.2, 1.0]
        } else {
            [0.0, 0.0, 0.0, 0.0]
        }
    });
    let mut expanded = img.clone();
    matte_choker(
        &mut expanded,
        &[
            ParamValue::Number(4.0),
            ParamValue::Number(-100.0),
            ParamValue::Number(0.2),
            ParamValue::Number(0.0),
            ParamValue::Number(0.0),
            ParamValue::Number(1.0),
            ParamValue::Number(1.0),
        ],
        &ONE,
    );
    let mut shrunk = img.clone();
    matte_choker(
        &mut shrunk,
        &[
            ParamValue::Number(4.0),
            ParamValue::Number(100.0),
            ParamValue::Number(0.2),
            ParamValue::Number(0.0),
            ParamValue::Number(0.0),
            ParamValue::Number(1.0),
            ParamValue::Number(1.0),
        ],
        &ONE,
    );
    let sum_a = |p: &Pixels| p.data().iter().map(|px| px[3]).sum::<f32>();
    assert!(sum_a(&expanded) > sum_a(&img));
    assert!(sum_a(&shrunk) < sum_a(&img));
}

#[test]
fn cross_blur_spreads_along_horizontal_and_vertical_axes() {
    let mut img = Pixels::transparent(17, 17);
    img.data_mut()[8 * 17 + 8] = [1.0, 1.0, 1.0, 1.0];
    cross_blur(
        &mut img,
        &[
            ParamValue::Number(10.0),
            ParamValue::Number(10.0),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        &ONE,
    );
    assert!(img.get(8, 6)[3] > 0.01);
    assert!(img.get(6, 8)[3] > 0.01);
    // Diagonal remains zero since horizontal and vertical passes are independent.
    assert_eq!(img.get(6, 6)[3], 0.0);
}

fn glass_values(height: f32, softness: f32, displacement: f32, property: u8) -> Vec<ParamValue> {
    vec![
        ParamValue::Number(height),
        ParamValue::Number(softness),
        ParamValue::Number(displacement),
        ParamValue::Number(1.0),
        ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        ParamValue::Number(45.0),
        ParamValue::Number(-45.0),
        ParamValue::Number(0.2),
        ParamValue::Number(0.8),
        ParamValue::Number(0.4),
        ParamValue::Number(0.05),
        ParamValue::Number(0.5),
        ParamValue::Choice(property),
    ]
}

#[test]
fn glass_shades_refracted_pixels_in_premultiplied_alpha_without_amplifying_faint_edges() {
    let base_rgb = [199.0_f32 / 255.0, 193.0 / 255.0, 117.0 / 255.0];
    let make = |quantize: bool| {
        Pixels::made(32, 32, |i| {
            let (x, y) = (i % 32, i / 32);
            if (10..=21).contains(&x) && (10..=21).contains(&y) {
                [base_rgb[0], base_rgb[1], base_rgb[2], 1.0]
            } else if (9..=22).contains(&x) && (9..=22).contains(&y) {
                let a = 1.0 / 255.0;
                // Mimic 8-bit straight-rounding drift on a faint alpha-1 edge pixel.
                if quantize {
                    [a, a, a, a]
                } else {
                    [base_rgb[0] * a, base_rgb[1] * a, base_rgb[2] * a, a]
                }
            } else {
                [0.0; 4]
            }
        })
    };
    let mut exact = make(false);
    let mut rounded = make(true);
    let params = glass_values(1.0, 20.0, 100.0, 0);
    glass(&mut exact, &params, &ONE);
    glass(&mut rounded, &params, &ONE);

    let mut worst = 0.0_f32;
    for (a, b) in exact.data().iter().zip(rounded.data()) {
        for p in [a, b] {
            assert!(p[3] >= 0.0 && p[3] <= 1.0, "alpha out of bounds: {p:?}");
            for c in 0..3 {
                assert!(
                    p[c] >= 0.0 && p[c] <= p[3] + 1e-6,
                    "not premultiplied: {p:?}"
                );
            }
        }
        for c in 0..4 {
            worst = worst.max((a[c] - b[c]).abs());
        }
    }
    assert!(
        worst <= 2.0 / 255.0,
        "faint edge rounding amplified past 2 levels: {worst}"
    );
}

#[test]
fn glass_refracting_past_the_layer_edge_stays_transparent_without_black_halo() {
    let mut img = Pixels::made(40, 40, |i| {
        let (x, y) = (i % 40, i / 40);
        if (12..=27).contains(&x) && (12..=27).contains(&y) {
            [0.78, 0.76, 0.46, 1.0]
        } else {
            [0.0; 4]
        }
    });
    let params = glass_values(20.0, 6.0, 100.0, 0);
    glass(&mut img, &params, &ONE);

    let mut saw_transparent_inside_square = false;
    let mut saw_lit_interior = false;
    for y in 12..=27 {
        for x in 12..=27 {
            let p = img.get(x, y);
            assert!(
                !(p[3] > 0.5 && p[0] < 0.05 && p[1] < 0.05 && p[2] < 0.05),
                "unexpected opaque black halo at ({x}, {y}): {p:?}"
            );
            if p[3] == 0.0 {
                saw_transparent_inside_square = true;
            }
            if p[3] == 1.0 && p[0] > 0.2 {
                saw_lit_interior = true;
            }
        }
    }
    assert!(
        saw_transparent_inside_square,
        "expected edge refraction outside shape"
    );
    assert!(saw_lit_interior, "expected lit opaque interior");
}

#[test]
fn glass_preserves_translucent_alpha_and_handles_over_black_heights_and_nan() {
    // Translucent flat layer with zero height preserves alpha and premultiplied shading.
    let mut flat = Pixels::made(8, 8, |_| [0.4, 0.2, 0.1, 0.5]);
    let mut flat_params = glass_values(0.0, 0.0, 0.0, 0);
    flat_params[7] = ParamValue::Number(0.4); // ambient
    flat_params[8] = ParamValue::Number(0.0); // diffuse
    flat_params[9] = ParamValue::Number(0.0); // specular
    glass(&mut flat, &flat_params, &ONE);
    let px = flat.get(4, 4);
    assert!((px[3] - 0.5).abs() < 1e-6, "alpha changed: {px:?}");
    assert!((px[0] - 0.16).abs() < 1e-6, "red mismatch: {px:?}");
    assert!((px[1] - 0.08).abs() < 1e-6, "green mismatch: {px:?}");
    assert!((px[2] - 0.04).abs() < 1e-6, "blue mismatch: {px:?}");

    // Over-black height reading has no cliff across alpha = 1e-5 for colour channels.
    for prop in [1, 4] {
        let mut edge = Pixels::made(5, 3, |i| {
            let x = i % 5;
            let a = match x {
                0 => 0.0,
                1 => 0.5e-5,
                2 => 1.5e-5,
                3 => 2.5e-5,
                _ => 3.5e-5,
            };
            [a, 0.0, 0.0, a]
        });
        let params = glass_values(100.0, 0.0, 0.0, prop);
        glass(&mut edge, &params, &ONE);
        for x in 1..4 {
            let p = edge.get(x, 1);
            assert!(
                p.iter().all(|v| v.is_finite()),
                "non-finite at x={x}: {p:?}"
            );
            assert!(
                p[0] <= p[3] + 1e-6 && p[1] <= p[3] + 1e-6 && p[2] <= p[3] + 1e-6,
                "invalid premultiplied colour at x={x}: {p:?}"
            );
        }
        // Without the old a > 1e-5 cliff, pixel x=2 does not swing to zero or saturate.
        let p2 = edge.get(2, 1);
        assert!(p2[0] > 0.0 && p2[0] <= p2[3]);
    }

    // Non-finite samples become finite transparent or clamped premultiplied values.
    let mut nan_img = Pixels::made(5, 5, |i| match i {
        12 => [f32::NAN, f32::NAN, f32::NAN, f32::NAN],
        13 => [f32::NAN, 0.25, 0.25, 0.5],
        _ => [0.5, 0.5, 0.5, 1.0],
    });
    let params = glass_values(20.0, 0.0, 0.0, 0);
    glass(&mut nan_img, &params, &ONE);
    assert_eq!(nan_img.get(2, 2), [0.0; 4]);
    let p_nan_r = nan_img.get(3, 2);
    assert!(
        p_nan_r.iter().all(|v| v.is_finite()),
        "non-finite: {p_nan_r:?}"
    );
    assert_eq!(p_nan_r[3], 0.5);
    assert_eq!(p_nan_r[0], 0.0);
}

#[test]
fn a_disc_grows_a_dot_into_a_disc() {
    let mut pixels = Pixels::transparent(15, 13);
    let at = 6 * 15 + 7;
    pixels.data_mut()[at] = [1.0; 4];
    let values = [
        ParamValue::Number(4.0),
        ParamValue::Choice(0),
        ParamValue::Choice(1),
        ParamValue::Choice(0),
        ParamValue::Choice(0),
        ParamValue::Choice(1),
    ];
    let space = Space::default();
    minimax(&mut pixels, &values, &space);
    for (i, pixel) in pixels.data().iter().enumerate() {
        let (x, y) = ((i % 15) as f32 - 7.0, (i / 15) as f32 - 6.0);
        // How much of the px at the end of its row the disc covers.
        let reach = (16.0 - y * y).max(0.0).sqrt();
        let wanted = if x.abs() <= reach.floor() && y.abs() <= 4.0 {
            1.0
        } else if x.abs() == reach.floor() + 1.0 && y.abs() <= 4.0 {
            reach.fract()
        } else {
            0.0
        };
        assert!((pixel[3] - wanted).abs() < 1e-6, "{x} {y}: {pixel:?}");
    }
}

#[test]
fn a_disc_wider_than_the_picture_takes_the_most_of_it() {
    let mut pixels = Pixels::transparent(4, 3);
    pixels.data_mut()[5] = [0.5, 0.0, 0.0, 1.0];
    let values = [
        ParamValue::Number(900.0),
        ParamValue::Choice(0),
        ParamValue::Choice(1),
        ParamValue::Choice(0),
        ParamValue::Choice(1),
        ParamValue::Choice(1),
    ];
    minimax(&mut pixels, &values, &Space::default());
    assert!(
        pixels
            .data()
            .iter()
            .all(|pixel| *pixel == [0.5, 0.0, 0.0, 1.0])
    );
}
