//! Unit tests for `src/fit.rs`: lines, corners and curves within tolerance.

use super::*;

/// The curve through lattice points left where they are.
fn on_lattice(points: &[[i32; 2]], closed: bool) -> Curve {
    let placed: Vec<Point> = points
        .iter()
        .map(|p| [f64::from(p[0]), f64::from(p[1])])
        .collect();
    fit(points, &placed, closed, FIT)
}

const FIT: Fit = Fit {
    tolerance: 0.5,
    corner: 60.0,
    corner_reach: CORNER_REACH,
};

/// The lattice boundary of a digital disc of radius `r`, as the planar
/// map traces it: unit steps around the pixels whose centres lie inside.
fn disc_boundary(r: f64) -> Vec<[i32; 2]> {
    let n = (2.0 * r).ceil() as usize + 4;
    let c = n as f64 / 2.0;
    let inside = |x: i32, y: i32| {
        let (dx, dy) = (f64::from(x) + 0.5 - c, f64::from(y) + 0.5 - c);
        x >= 0 && y >= 0 && dx * dx + dy * dy <= r * r
    };
    let label = crate::grid::Grid::from_fn(n, n, |x, y| u32::from(inside(x as i32, y as i32)));
    let map = crate::planar::build(&label, |l| l == 1);
    map.edges[0].points.clone()
}

/// The points a curve passes through, sampled.
fn samples(curve: &Curve) -> Vec<Point> {
    let mut out = vec![curve.start];
    let mut from = curve.start;
    for s in &curve.segments {
        match *s {
            Segment::Line(p) => out.push(p),
            Segment::Cubic(a, b, p) => {
                for k in 1..=32 {
                    out.push(bezier(&[from, a, b, p], f64::from(k) / 32.0));
                }
            }
        }
        from = s.end();
    }
    out
}

#[test]
fn a_straight_run_is_one_line() {
    let points: Vec<[i32; 2]> = (0..=20).map(|x| [x, 3]).collect();
    let curve = on_lattice(&points, false);
    assert_eq!(curve.start, [0.0, 3.0]);
    assert_eq!(curve.segments, vec![Segment::Line([20.0, 3.0])]);
}

#[test]
fn a_square_keeps_its_corners() {
    let mut points = Vec::new();
    for x in 0..10 {
        points.push([x, 0]);
    }
    for y in 0..10 {
        points.push([10, y]);
    }
    for x in (1..=10).rev() {
        points.push([x, 10]);
    }
    for y in (0..=10).rev() {
        points.push([0, y]);
    }
    let curve = on_lattice(&points, true);
    let ends: Vec<Point> = curve.segments.iter().map(|s| s.end()).collect();
    let near = |a: Point, b: Point| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9;
    for corner in [[10.0, 0.0], [10.0, 10.0], [0.0, 10.0], [0.0, 0.0]] {
        assert!(
            ends.iter().any(|e| near(*e, corner)),
            "{corner:?} in {ends:?}"
        );
    }
    assert!(
        curve.segments.iter().all(|s| matches!(s, Segment::Line(_))),
        "{curve:?}"
    );
}

#[test]
fn a_disc_is_a_few_smooth_curves_near_its_circle() {
    let r = 20.0;
    let points = disc_boundary(r);
    let curve = on_lattice(&points, true);
    assert!(
        curve.segments.len() <= 12,
        "{} segments",
        curve.segments.len()
    );
    let c = ((2.0 * r).ceil() + 4.0) / 2.0;
    for p in samples(&curve) {
        let off = ((p[0] - c).hypot(p[1] - c) - r).abs();
        assert!(off < 1.0, "{p:?} is {off} px off the circle");
    }
}

#[test]
fn reversing_twice_gives_the_curve_back() {
    let curve = on_lattice(&disc_boundary(9.0), true);
    let back = curve.reversed();
    assert_eq!(back.start, curve.segments.last().map(|s| s.end()).unwrap());
    assert_eq!(back.reversed(), curve);
}

#[test]
fn a_corner_sits_where_its_sides_cross() {
    // An L whose corner point was placed half a pixel off: its sides'
    // lines put it back.
    let mut points: Vec<[i32; 2]> = (0..=12).map(|x| [x, 0]).collect();
    points.extend((1..=12).map(|y| [12, y]));
    let mut placed: Vec<Point> = points
        .iter()
        .map(|p| [f64::from(p[0]), f64::from(p[1])])
        .collect();
    placed[12] = [11.5, 0.5];
    let curve = fit(&points, &placed, false, FIT);
    let ends: Vec<Point> = curve.segments.iter().map(|s| s.end()).collect();
    assert!(
        ends.iter()
            .any(|e| (e[0] - 12.0).abs() < 1e-9 && e[1].abs() < 1e-9),
        "{ends:?}"
    );
}
