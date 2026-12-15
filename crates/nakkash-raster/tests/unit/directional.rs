//! Unit tests for `src/directional.rs`.

use rstest::rstest;
use vello_cpu::kurbo::{Affine, Point, Rect, Vec2};

use super::*;
use crate::effect::Effect;

use ParamValue::Number;

/// A space at the grid's origin, its layer the `width` by `height` box.
fn space(transform: Affine, width: f64, height: f64) -> Space {
    Space {
        transform,
        bounds: Some(Rect::new(0.0, 0.0, width, height)),
        input: None,
        time: 0.0,
        sound: None,
        outline: None,
        outlines: Vec::new(),
        totals: Vec::new(),
        original: None,
    }
}

/// A `width` by `height` grid, opaque, with `level` of each pixel's
/// centre in all three colour channels.
fn graded(width: u16, height: u16, level: impl Fn(f64, f64) -> f32 + Sync) -> Pixels {
    Pixels::made(width, height, |i| {
        let (x, y) = (
            (i % usize::from(width)) as f64 + 0.5,
            (i / usize::from(width)) as f64 + 0.5,
        );
        let v = level(x, y);
        [v, v, v, 1.0]
    })
}

/// The flat mean of `pixels` over `length` px of the line through the
/// centre of pixel (`x`, `y`) along `along`, half each way, from many
/// bilinear samples: the blur worked out the slow way.
fn brute(pixels: &Pixels, x: usize, y: usize, along: Vec2, length: f64) -> [f32; 4] {
    let steps = 4000;
    let centre = Point::new(x as f64 + 0.5, y as f64 + 0.5);
    let mut sum = [0.0f64; 4];
    for k in 0..steps {
        let u = (k as f64 + 0.5) / steps as f64 - 0.5;
        let p = centre + along * (u * length);
        let s = pixels.sample(p.x, p.y);
        for c in 0..4 {
            sum[c] += f64::from(s[c]);
        }
    }
    sum.map(|s| (s / steps as f64) as f32)
}

#[test]
fn the_plan_turns_degrees_clockwise_from_up_into_the_grid() {
    let plain = space(Affine::IDENTITY, 64.0, 64.0);
    // 0 streaks up and down, 90 left and right.
    let up = directional_blur_plan(&[Number(10.0), Number(0.0)], &plain);
    assert!((up.along - Vec2::new(0.0, -1.0)).hypot() < 1e-9, "{up:?}");
    assert_eq!(up.length, 10.0);
    let right = directional_blur_plan(&[Number(10.0), Number(90.0)], &plain);
    assert!(
        (right.along - Vec2::new(1.0, 0.0)).hypot() < 1e-9,
        "{right:?}"
    );
    // A turn and a half less is the same line.
    let back = directional_blur_plan(&[Number(10.0), Number(-270.0)], &plain);
    assert!((back.along - right.along).hypot() < 1e-9, "{back:?}");
    // The layer drawn at half size and turned a quarter: its length halves
    // and its up points right on the grid.
    let turned = space(
        Affine::rotate(std::f64::consts::FRAC_PI_2) * Affine::scale(0.5),
        64.0,
        64.0,
    );
    let plan = directional_blur_plan(&[Number(10.0), Number(0.0)], &turned);
    assert!((plan.length - 5.0).abs() < 1e-9, "{plan:?}");
    assert!(
        (plan.along - Vec2::new(1.0, 0.0)).hypot() < 1e-9,
        "{plan:?}"
    );
    // No length is no blur, with no direction.
    let none = directional_blur_plan(&[Number(0.0), Number(30.0)], &plain);
    assert!(none.none());
    assert_eq!(none.along, Vec2::ZERO);
}

#[test]
fn no_length_leaves_every_bit() {
    let mut pixels = graded(17, 9, |x, y| ((x * 7.0 + y * 3.0) % 11.0 / 11.0) as f32);
    let before = pixels.clone();
    directional_blur(
        &mut pixels,
        &[Number(0.0), Number(45.0)],
        &space(Affine::IDENTITY, 17.0, 9.0),
    );
    assert_eq!(pixels.data(), before.data());
}

#[test]
fn a_blur_along_rows_leaves_a_ramp_down_the_columns_alone() {
    // Every row one level: streaking along rows changes nothing inside,
    // whatever the length.
    let mut pixels = graded(32, 16, |_, y| (y / 16.0) as f32);
    let before = pixels.clone();
    directional_blur(
        &mut pixels,
        &[Number(9.0), Number(90.0)],
        &space(Affine::IDENTITY, 32.0, 16.0),
    );
    for (x, y) in [(10, 0), (16, 8), (20, 15)] {
        let (got, want) = (pixels.get(x, y), before.get(x, y));
        assert!((got[0] - want[0]).abs() < 1e-5, "{x} {y}: {got:?} {want:?}");
    }
}

#[test]
fn a_vertical_blur_spreads_a_bright_row_up_and_down_evenly() {
    // One white row on black: a vertical blur 8 px long spreads it over
    // the 8 rows about it, an eighth of white in each, the same above and
    // below, and leaves rows further away black.
    let mut pixels = graded(8, 32, |_, y| if (y - 16.5).abs() < 0.1 { 1.0 } else { 0.0 });
    directional_blur(
        &mut pixels,
        &[Number(8.0), Number(0.0)],
        &space(Affine::IDENTITY, 8.0, 32.0),
    );
    let at = |y: i64| pixels.get(4, y)[0];
    assert!((at(16) - 1.0 / 8.0).abs() < 1e-4, "{}", at(16));
    for d in 1..=3 {
        assert!((at(16 - d) - at(16 + d)).abs() < 1e-5, "{d}");
        assert!(at(16 + d) > 0.0);
    }
    assert!(at(10) < 1e-6 && at(22) < 1e-6, "{} {}", at(10), at(22));
    // The light is kept: what was one row of white still sums to one.
    let total: f32 = (0..32).map(at).sum();
    assert!((total - 1.0).abs() < 1e-4, "{total}");
}

#[rstest]
#[case::up(0.0, 6.0)]
#[case::right(90.0, 11.0)]
#[case::slanted(30.0, 7.5)]
#[case::steep(-316.0, 13.0)]
#[case::nearly_flat(91.3, 20.0)]
fn every_pixel_is_the_mean_along_its_line(#[case] degrees: f64, #[case] length: f64) {
    let mut pixels = graded(40, 30, |x, y| {
        (0.5 + 0.4 * (x * 0.2).sin() * (y * 0.15 + 1.0).cos()) as f32
    });
    let before = pixels.clone();
    let space = space(Affine::IDENTITY, 40.0, 30.0);
    let values = [Number(length as f32), Number(degrees as f32)];
    let plan = directional_blur_plan(&values, &space);
    directional_blur(&mut pixels, &values, &space);
    // Pixels whose stretch stays inside the grid; the edges have a test
    // of their own.
    for (x, y) in [(20, 15), (12, 13), (25, 17), (18, 10)] {
        let want = brute(&before, x, y, plan.along, plan.length);
        let got = pixels.get(x as i64, y as i64);
        for c in [0, 3] {
            assert!(
                (got[c] - want[c]).abs() < 5e-3,
                "{degrees}° {length} px at {x},{y}: {got:?} want {want:?}"
            );
        }
    }
}

#[test]
fn colour_fades_out_past_the_edges_and_none_comes_in() {
    // A white grid streaked sideways: its middle stays white, its left
    // and right edges lose what the stretch reads beyond them, and its
    // alpha fades with its colour, premultiplied.
    let mut pixels = graded(20, 4, |_, _| 1.0);
    directional_blur(
        &mut pixels,
        &[Number(10.0), Number(90.0)],
        &space(Affine::IDENTITY, 20.0, 4.0),
    );
    let [r, _, _, a] = pixels.get(10, 2);
    assert!((r - 1.0).abs() < 1e-5 && (a - 1.0).abs() < 1e-5);
    let [r, _, _, a] = pixels.get(0, 2);
    assert!(a < 0.6 && a > 0.5, "{a}");
    assert!((r - a).abs() < 1e-6);
}

#[test]
fn the_lines_cover_every_pixel_of_the_grid() {
    for degrees in [0.0f64, 17.0, 45.0, 90.0, 133.0, 180.0, 271.0] {
        let a = degrees.to_radians();
        let plan = DirectionalBlur {
            along: Vec2::new(a.sin(), -a.cos()),
            length: 5.0,
        };
        let lines = plan.lines(23, 11);
        for i in 0..23 * 11 {
            let p = crate::line::centre_of(i, 23);
            let space = lines.space_of(p);
            assert!(
                space >= 0.0 && space <= lines.count as f64,
                "{degrees}° pixel {i}: {space}"
            );
            let u = p.to_vec2().dot(lines.along);
            assert!(u >= lines.first && u <= lines.first + lines.samples as f64 - 1.0);
        }
    }
}

#[test]
fn reach_grows_with_the_length_and_spills_past_the_box() {
    let effect = Effect::new("directional-blur", &[("length", Number(40.0))]).unwrap();
    assert_eq!(effect.reach(), crate::effect::Reach::Within(21.0));
    assert_eq!(effect.spills(), Some(21.0));
}
