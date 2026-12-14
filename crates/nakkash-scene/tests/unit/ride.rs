//! Unit tests for `src/ride.rs`: the point a share of the way along an
//! outline, by arc length ([D158]).
//!
//! [D158]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md

use super::*;
use kurbo::{Circle, Shape};
use rstest::rstest;

fn svg(d: &str) -> BezPath {
    BezPath::from_svg(d).unwrap()
}

fn close(a: (Point, Vec2), point: (f64, f64), way: (f64, f64)) {
    let (p, w) = a;
    assert!(
        (p - Point::new(point.0, point.1)).hypot() < 1e-6,
        "{p:?} is not {point:?}"
    );
    assert!(
        (w - Vec2::new(way.0, way.1)).hypot() < 1e-6,
        "{w:?} is not {way:?}"
    );
}

/// A closed square, 100 px a side, wound clockwise from its top left.
const SQUARE: &str = "M0,0 L100,0 L100,100 L0,100 Z";

#[rstest]
#[case::the_start(0.0, (0.0, 0.0), (1.0, 0.0))]
#[case::an_eighth(0.125, (50.0, 0.0), (1.0, 0.0))]
#[case::a_corner(0.25, (100.0, 0.0), (1.0, 0.0))]
#[case::half(0.5, (100.0, 100.0), (0.0, 1.0))]
#[case::the_closing_side(0.875, (0.0, 50.0), (0.0, -1.0))]
#[case::a_whole_lap_arrives(1.0, (0.0, 0.0), (0.0, -1.0))]
#[case::wraps_on(1.25, (100.0, 0.0), (1.0, 0.0))]
#[case::wraps_back(-0.25, (0.0, 100.0), (-1.0, 0.0))]
#[case::two_laps_arrive(2.0, (0.0, 0.0), (0.0, -1.0))]
fn a_closed_outline_wraps(
    #[case] progress: f64,
    #[case] point: (f64, f64),
    #[case] way: (f64, f64),
) {
    close(point_along(&svg(SQUARE), progress).unwrap(), point, way);
}

#[rstest]
#[case::the_start(0.0, (0.0, 0.0), (1.0, 0.0))]
#[case::half(0.5, (30.0, 5.0), (0.0, 1.0))]
#[case::the_end(1.0, (30.0, 40.0), (0.0, 1.0))]
#[case::held_past_the_end(1.5, (30.0, 40.0), (0.0, 1.0))]
#[case::held_before_the_start(-1.0, (0.0, 0.0), (1.0, 0.0))]
fn an_open_polyline_holds_its_ends(
    #[case] progress: f64,
    #[case] point: (f64, f64),
    #[case] way: (f64, f64),
) {
    close(
        point_along(&svg("M0,0 L30,0 L30,40"), progress).unwrap(),
        point,
        way,
    );
}

/// On a circle the point stays on it, half way round is opposite the
/// start, and the way is square to the radius, within what four cubics
/// miss a true circle by (0.03 px on a radius of 100).
#[rstest]
#[case(0.0)]
#[case(0.1)]
#[case(0.5)]
#[case(0.73)]
fn a_circle_is_ridden_by_arc_length(#[case] progress: f64) {
    let circle = Circle::new((0.0, 0.0), 100.0).to_path(1e-9);
    let (point, way) = point_along(&circle, progress).unwrap();
    assert!((point.to_vec2().hypot() - 100.0).abs() < 0.05, "{point:?}");
    assert!(point.to_vec2().dot(way).abs() < 0.1, "{way:?}");
    let (start, _) = point_along(&circle, 0.0).unwrap();
    let (half, _) = point_along(&circle, 0.5).unwrap();
    assert!((half.to_vec2() + start.to_vec2()).hypot() < 0.05);
    // Equal shares are equal angles.
    let (quarter, _) = point_along(&circle, 0.25).unwrap();
    assert!(start.to_vec2().dot(quarter.to_vec2()).abs() < 5.0);
}

#[test]
fn an_outline_of_no_length_has_a_point_and_no_way() {
    close(
        point_along(&svg("M5,5 L5,5"), 0.5).unwrap(),
        (5.0, 5.0),
        (0.0, 0.0),
    );
    assert_eq!(point_along(&BezPath::new(), 0.5), None);
}

#[test]
fn a_cubic_whose_handle_sits_on_its_end_still_has_a_way() {
    let (_, way) = point_along(&svg("M0,0 C0,0 100,0 100,0"), 0.0).unwrap();
    assert!((way - Vec2::new(1.0, 0.0)).hypot() < 1e-3, "{way:?}");
}

#[test]
fn subpaths_follow_one_another_and_do_not_wrap() {
    // Two strokes of 10 px: 0.75 is half way along the second.
    let path = svg("M0,0 L10,0 M0,20 L10,20");
    close(point_along(&path, 0.75).unwrap(), (5.0, 20.0), (1.0, 0.0));
    close(point_along(&path, 1.5).unwrap(), (10.0, 20.0), (1.0, 0.0));
}
