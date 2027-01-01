use kurbo::{Arc, Cap, Circle, ParamCurve, PathSeg, Point, Rect, Shape, Vec2};
use proptest::prelude::*;
use rstest::rstest;

use super::*;

/// A circle of 100 px, closed, its curves ending where they began.
fn circle() -> BezPath {
    Circle::new((0.0, 0.0), 100.0).to_path(0.01)
}

/// A half circle closed by the line back to its start.
fn half() -> BezPath {
    let mut path = Arc::new((0.0, 0.0), (100.0, 100.0), 0.0, 3.0, 0.0).to_path(0.01);
    path.close_path();
    path
}

/// The farthest a point of `path` lies from the circle of 100 px.
fn off_circle(path: &BezPath) -> f64 {
    path.segments()
        .flat_map(|seg: PathSeg| (0..=8).map(move |i| seg.eval(f64::from(i) / 8.0)))
        .map(|p: Point| (p.to_vec2().hypot() - 100.0).abs())
        .fold(0.0, f64::max)
}

#[rstest]
#[case::from_its_start(0.0)]
#[case::from_inside_the_dash(150.0)]
fn a_dash_longer_than_a_circle_is_the_circle(#[case] offset: f64) {
    let whole = circle();
    let cut = dash(&whole, offset, &[1000.0, 50.0]);
    assert_eq!(cut.elements().len(), whole.elements().len());
    assert!(matches!(cut.elements().last(), Some(PathEl::ClosePath)));
    assert!(off_circle(&cut) < 0.1, "{}", off_circle(&cut));
}

/// The outline of the dashed circle is the outline of the circle: no
/// straight cut, no spike, and no cap where the circle begins.
#[rstest]
#[case(Cap::Butt)]
#[case(Cap::Round)]
#[case(Cap::Square)]
fn a_circle_in_one_dash_is_stroked_as_without_dashes(#[case] cap: Cap) {
    let plain = Stroke::new(10.0).with_caps(cap);
    let dashed = plain.clone().with_dashes(0.0, [1000.0, 50.0]);
    let (a, b) = (
        stroke(&circle(), &plain, 0.01),
        stroke(&circle(), &dashed, 0.01),
    );
    assert!(
        (a.area() - b.area()).abs() < 0.1,
        "{} {}",
        a.area(),
        b.area()
    );
    let (a, b) = (a.bounding_box(), b.bounding_box());
    for (a, b) in [(a.x0, b.x0), (a.y0, b.y0), (a.x1, b.x1), (a.y1, b.y1)] {
        assert!((a - b).abs() < 0.01, "{a} {b}");
    }
}

#[test]
fn every_subpath_is_closed_by_itself() {
    let mut two = circle();
    two.extend((kurbo::Affine::translate(Vec2::new(500.0, 0.0)) * circle()).iter());
    let cut = dash(&two, 0.0, &[1000.0, 50.0]);
    let closes = |path: &BezPath| {
        (path.elements().iter().enumerate())
            .filter(|(_, el)| matches!(el, PathEl::ClosePath))
            .map(|(i, _)| i)
            .collect::<Vec<_>>()
    };
    assert_eq!(closes(&cut), closes(&two));
}

#[test]
fn an_outline_closed_by_a_line_keeps_its_line() {
    let whole = half();
    let cut = dash(&whole, 0.0, &[1000.0, 50.0]);
    assert!((cut.area() - whole.area()).abs() < 1e-6);
    assert!(matches!(cut.elements().last(), Some(PathEl::ClosePath)));
}

proptest! {
    /// Where the pattern breaks every subpath, the dashes are kurbo's, bit
    /// for bit.
    #[test]
    #[expect(clippy::disallowed_methods, reason = "compared with kurbo's own")]
    fn a_broken_outline_is_cut_as_kurbo_cuts_it(
        on in 1.0..200.0f64,
        gap in 1.0..200.0f64,
        offset in -500.0..500.0f64,
        round in any::<bool>(),
    ) {
        let path = if round {
            circle()
        } else {
            Rect::new(0.0, 0.0, 150.0, 90.0).to_path(0.1)
        };
        let pattern = [on, gap];
        let ours = dash(&path, offset, &pattern);
        let theirs: BezPath = kurbo::dash(path.iter(), offset, &pattern).collect();
        prop_assert_eq!(ours.elements(), theirs.elements());
        let style = Stroke::new(8.0).with_dashes(offset, pattern);
        let theirs = kurbo::stroke(path.iter(), &style, &StrokeOpts::default(), 0.05);
        let ours = stroke(&path, &style, 0.05);
        prop_assert_eq!(ours.elements(), theirs.elements());
    }
}
