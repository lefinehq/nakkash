//! Unit tests for `src/fine.rs`.

use vello_cpu::kurbo::{Circle, ParamCurve, ParamCurveNearest, Rect, Shape as _};
use vello_cpu::{Pixmap, Resources};

use super::*;

/// How much of each pixel of a 40 x 40 grid `draw` covers.
fn covered(draw: impl FnOnce(&mut RenderContext)) -> Vec<f64> {
    let mut ctx = RenderContext::new(40, 40);
    ctx.set_paint(crate::style::Color::WHITE.to_vello());
    draw(&mut ctx);
    ctx.flush();
    let mut pixmap = Pixmap::new(40, 40);
    ctx.render(&mut pixmap, &mut Resources::new());
    pixmap
        .data()
        .iter()
        .map(|p| f64::from(p.a) / 255.0)
        .collect()
}

/// The furthest any of `seen` is from the share of its pixel that `inside`
/// holds, counted on 32 x 32 places.
fn furthest(seen: &[f64], inside: impl Fn(f64, f64) -> bool) -> f64 {
    let share = |pixel: usize| {
        let places = (0..32 * 32).filter(|place| {
            let at = |n: usize| (n as f64 + 0.5) / 32.0;
            let x = (pixel % 40) as f64 + at(place % 32);
            let y = (pixel / 40) as f64 + at(place / 32);
            inside(x, y)
        });
        places.count() as f64 / 1024.0
    };
    seen.iter()
        .enumerate()
        .map(|(pixel, seen)| (seen - share(pixel)).abs())
        .fold(0.0, f64::max)
}

#[test]
fn a_small_circle_is_round() {
    let circle = Circle::new((2.0, 2.0), 0.7).to_path(1e-6);
    let seen = covered(|ctx| fill(ctx, &circle, Affine::scale(10.0)));
    let off = furthest(&seen, |x, y| (x - 20.0).hypot(y - 20.0) < 7.0);
    assert!(off < 0.02, "{off}");
}

#[test]
fn a_line_round_a_circle_is_as_wide_everywhere() {
    let circle = Circle::new((2.0, 2.0), 1.2).to_path(1e-6);
    let seen = covered(|ctx| stroke(ctx, &circle, &Stroke::new(0.3), Affine::scale(10.0)));
    let off = furthest(&seen, |x, y| {
        ((x - 20.0).hypot(y - 20.0) - 12.0).abs() < 1.5
    });
    assert!(off < 0.02, "{off}");
}

#[test]
fn lines_stay_close_to_their_curve_at_every_size() {
    let curve = kurbo::CubicBez::new((0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0));
    for scale in [0.1, 3.0, 400.0] {
        let made = lines(&curve.to_path(1e-9), Affine::scale(scale)).into_owned();
        let far = made
            .segments()
            .map(|line| curve.nearest(line.eval(0.5), 1e-12).distance_sq.sqrt() * scale)
            .fold(0.0, f64::max);
        // What flattens keeps to its tolerance by an estimate.
        assert!(far <= CLOSE * 1.5, "{far} at {scale}");
    }
}

#[test]
fn what_has_no_curves_is_left_as_it_is() {
    let square = Rect::new(0.0, 0.0, 4.0, 4.0).to_path(0.1);
    assert!(matches!(lines(&square, Affine::IDENTITY), Cow::Borrowed(_)));
}

#[test]
fn a_curve_of_no_sensible_size_ends() {
    let huge = Circle::new((0.0, 0.0), 1e12).to_path(1e6);
    assert!(lines(&huge, Affine::scale(1e6)).elements().len() < 200_000);
    let lost = Circle::new((f64::NAN, 0.0), 1.0).to_path(0.1);
    assert_eq!(
        lines(&lost, Affine::IDENTITY).elements().len(),
        lost.elements().len()
    );
    assert!(matches!(lines(&huge, Affine::scale(0.0)), Cow::Borrowed(_)));
}
