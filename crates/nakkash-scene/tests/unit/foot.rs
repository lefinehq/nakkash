//! Unit tests for `src/foot.rs`: where a contour starts, as the original's
//! own frames show it.

use kurbo::{BezPath, Circle, Point, Rect, Shape, Vec2};

use super::*;

/// Where each of `contours` starts and goes next.
fn starts(contours: &[BezPath]) -> Vec<(Point, Point)> {
    let first = |contour: &BezPath| contour.segments().next().expect("a side");
    let sides = contours.iter().map(first);
    sides.map(|side| (side.start(), side.eval(0.01))).collect()
}

/// A rectangle with a point halfway up its right side.
fn marked(rect: Rect) -> BezPath {
    let mut path = BezPath::new();
    path.move_to((rect.x1, rect.center().y));
    for to in [
        (rect.x1, rect.y1),
        (rect.x0, rect.y1),
        (rect.x0, rect.y0),
        (rect.x1, rect.y0),
    ] {
        path.line_to(to);
    }
    path.close_path();
    path
}

#[test]
fn a_contour_starts_where_the_first_rising_side_ends() {
    let rect = Rect::new(0.0, 0.0, 40.0, 20.0);
    let [(start, next)] = starts(&first(&rect.to_path(0.1)))[..] else {
        panic!("one contour");
    };
    assert_eq!(start, Point::new(40.0, 0.0));
    assert!(next.x < start.x, "against the clock: {next:?}");
    // A point halfway up is the end of that side.
    let [(start, next)] = starts(&first(&marked(rect)))[..] else {
        panic!("one contour");
    };
    assert_eq!(start, Point::new(40.0, 10.0));
    assert!(next.y < start.y, "{next:?}");
}

#[test]
fn a_curve_rises_from_its_very_start() {
    let round = Rect::new(0.0, 0.0, 40.0, 20.0).to_rounded_rect(5.0);
    let [(start, next)] = starts(&first(&round.to_path(1e-4)))[..] else {
        panic!("one contour");
    };
    assert!((start - Point::new(35.0, 20.0)).hypot() < 0.01, "{start:?}");
    assert!(next.x > start.x, "{next:?}");
    // The lowest point of a circle whose own start is elsewhere.
    let mut circle = Circle::new((0.0, 0.0), 10.0).to_path(1e-4);
    circle.apply_affine(kurbo::Affine::rotate(0.4));
    let whole = circle.area().abs();
    let turned = first(&circle);
    let [(start, next)] = starts(&turned)[..] else {
        panic!("one contour");
    };
    assert!((start - Point::new(0.0, 10.0)).hypot() < 0.05, "{start:?}");
    assert!(next.x > start.x, "{next:?}");
    assert!((turned[0].area().abs() - whole).abs() < 1e-6);
}

#[test]
fn each_contour_starts_by_itself_and_the_left_foot_counts() {
    let mut legs = BezPath::new();
    legs.move_to((0.0, 0.0));
    for to in [
        (60.0, 0.0),
        (60.0, 30.0),
        (50.0, 30.0),
        (50.0, 10.0),
        (10.0, 10.0),
        (10.0, 30.0),
        (0.0, 30.0),
    ] {
        legs.line_to(to);
    }
    legs.close_path();
    let other = marked(Rect::new(0.0, 0.0, 10.0, 10.0) + Vec2::new(100.0, 0.0));
    legs.extend(other.iter());
    let found = starts(&first(&legs));
    let points: Vec<Point> = found.iter().map(|(start, _)| *start).collect();
    assert_eq!(points, [Point::new(10.0, 10.0), Point::new(110.0, 5.0)]);
}

#[test]
fn a_straight_cubic_is_a_line() {
    let rect = marked(Rect::new(0.0, 0.0, 40.0, 20.0));
    let mut bent = BezPath::new();
    for element in rect.segments() {
        if bent.elements().is_empty() {
            bent.move_to(element.start());
        }
        let cubic = element.to_cubic();
        bent.curve_to(cubic.p1, cubic.p2, cubic.p3);
    }
    bent.close_path();
    let [(start, _)] = starts(&first(&bent))[..] else {
        panic!("one contour");
    };
    assert_eq!(start, Point::new(40.0, 10.0));
}
