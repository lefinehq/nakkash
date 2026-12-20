//! Twist: rotates each point of an outline around a centre by an angle
//! proportional to its distance from the centre, subdividing curves so
//! straight segments spiral smoothly.

use kurbo::{
    BezPath, CubicBez, Line, ParamCurve, ParamCurveArclen, PathEl, PathSeg, Point, QuadBez,
};
use nakkash_format::item::props;

use crate::state::ItemState;

/// Applies the `twist` modifier `item` to each outline at `at` in `outlines`.
pub(crate) fn apply(item: &ItemState, at: &[usize], outlines: &mut [BezPath]) {
    let angle = item.number(props::TWIST_ANGLE);
    if !angle.is_finite() || angle == 0.0 {
        return;
    }
    let center = item.point(props::TWIST_CENTER);
    let center = Point::new(center[0], center[1]);
    let rad_per_px = angle.to_radians() / 100.0;
    for &i in at {
        outlines[i] = twist(&outlines[i], center, rad_per_px);
    }
}

/// Rotates `p` around `center` by `rad_per_px * distance(p, center)`.
fn warp(p: Point, center: Point, rad_per_px: f64) -> Point {
    let dx = p.x - center.x;
    let dy = p.y - center.y;
    let r = dx.hypot(dy);
    if r <= 1e-9 {
        return p;
    }
    let (sin, cos) = (r * rad_per_px).sin_cos();
    Point::new(
        center.x + dx * cos - dy * sin,
        center.y + dx * sin + dy * cos,
    )
}

/// Twists every segment of `path` around `center`, subdividing segments into
/// smooth cubic sub-curves so straight lines bend cleanly.
pub(crate) fn twist(path: &BezPath, center: Point, rad_per_px: f64) -> BezPath {
    let mut out = BezPath::new();
    let mut start = Point::ZERO;
    let mut cur = Point::ZERO;
    let emit_seg = |out: &mut BezPath, seg: PathSeg| {
        let len = seg.arclen(0.5);
        let steps = ((len / 12.0).ceil() as usize).clamp(4, 64);
        let dt = 1.0 / steps as f64;
        for s in 0..steps {
            let t0 = s as f64 * dt;
            let t1 = (s + 1) as f64 * dt;
            let sub = seg.subsegment(t0..t1);
            let c = match sub {
                PathSeg::Line(l) => CubicBez::new(
                    l.p0,
                    l.p0.lerp(l.p1, 1.0 / 3.0),
                    l.p0.lerp(l.p1, 2.0 / 3.0),
                    l.p1,
                ),
                PathSeg::Quad(q) => q.raise(),
                PathSeg::Cubic(c) => c,
            };
            out.curve_to(
                warp(c.p1, center, rad_per_px),
                warp(c.p2, center, rad_per_px),
                warp(c.p3, center, rad_per_px),
            );
        }
    };

    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                start = p;
                cur = p;
                out.move_to(warp(p, center, rad_per_px));
            }
            PathEl::LineTo(p) => {
                if (p - cur).hypot2() > 1e-12 {
                    emit_seg(&mut out, PathSeg::Line(Line::new(cur, p)));
                    cur = p;
                }
            }
            PathEl::QuadTo(p1, p2) => {
                emit_seg(&mut out, PathSeg::Quad(QuadBez::new(cur, p1, p2)));
                cur = p2;
            }
            PathEl::CurveTo(p1, p2, p3) => {
                emit_seg(&mut out, PathSeg::Cubic(CubicBez::new(cur, p1, p2, p3)));
                cur = p3;
            }
            PathEl::ClosePath => {
                if (start - cur).hypot2() > 1e-12 {
                    emit_seg(&mut out, PathSeg::Line(Line::new(cur, start)));
                }
                out.close_path();
                cur = start;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twist_rotates_points_by_distance_from_center() {
        let mut p = BezPath::new();
        p.move_to(Point::new(0.0, 0.0));
        p.line_to(Point::new(100.0, 0.0));
        let twisted = twist(&p, Point::ZERO, std::f64::consts::FRAC_PI_2 / 100.0);
        // Origin stays fixed; (100, 0) rotates 90 deg to ~(0, 100).
        let els = twisted.elements();
        assert_eq!(els[0], PathEl::MoveTo(Point::ZERO));
        let PathEl::CurveTo(_, _, end) = els.last().copied().unwrap() else {
            panic!("expected curve_to");
        };
        assert!(
            end.x.abs() < 1e-6 && (end.y - 100.0).abs() < 1e-6,
            "{end:?}"
        );
    }
}
