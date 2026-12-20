//! Zigzag: turns each segment of an outline into alternating ridges and
//! valleys displaced along the segment normal.

use kurbo::{
    BezPath, CubicBez, Line, ParamCurve, ParamCurveArclen, ParamCurveDeriv, PathEl, PathSeg, Point,
    Vec2,
};
use nakkash_format::item::props;

use crate::state::ItemState;

/// Applies the `zigzag` modifier `item` to each outline at `at` in `outlines`.
pub(crate) fn apply(item: &ItemState, at: &[usize], outlines: &mut [BezPath]) {
    let size = item.number(props::ZIGZAG_SIZE);
    let ridges = item.number(props::ZIGZAG_RIDGES);
    if !size.is_finite() || size == 0.0 || !ridges.is_finite() {
        return;
    }
    let smooth = item.setting("points") == "smooth";
    let count = ridges.round().clamp(0.0, 10_000.0) as usize;
    for &i in at {
        outlines[i] = zigzag(&outlines[i], size, count, smooth);
    }
}

/// One displaced sample point on a zigzagged subpath, with its tangent
/// direction and local half-step length for smooth handles.
#[derive(Debug, Clone, Copy)]
struct Sample {
    point: Point,
    tangent: Vec2,
    handle_len: f64,
}

/// Evaluates `seg` at parameter `t` in `0..=1`, returning `(point, unit_tangent)`.
fn eval_seg(seg: PathSeg, t: f64) -> (Point, Vec2) {
    let p = seg.eval(t);
    let mut d = match seg {
        PathSeg::Line(l) => l.p1 - l.p0,
        PathSeg::Quad(q) => q.deriv().eval(t).to_vec2(),
        PathSeg::Cubic(c) => c.deriv().eval(t).to_vec2(),
    };
    if d.hypot2() < 1e-12 {
        d = seg.end() - seg.start();
    }
    let len = d.hypot();
    let unit = if len > 1e-12 { d / len } else { Vec2::ZERO };
    (p, unit)
}

/// Normal vector perpendicular to `unit_tangent` (90° counter-clockwise in
/// y-down canvas coordinates: `(-ty, tx)`).
fn normal_of(unit_tangent: Vec2) -> Vec2 {
    Vec2::new(-unit_tangent.y, unit_tangent.x)
}

/// Displaces every subpath of `path` by `size` px with `count` interior
/// ridges per segment.
pub(crate) fn zigzag(path: &BezPath, size: f64, count: usize, smooth: bool) -> BezPath {
    let mut out = BezPath::new();
    let mut segs: Vec<PathSeg> = Vec::new();
    let mut start = Point::ZERO;
    let mut cur = Point::ZERO;
    let mut has_subpath = false;

    let flush = |out: &mut BezPath, segs: &mut Vec<PathSeg>, closed: bool| {
        if segs.is_empty() {
            return;
        }
        zigzag_subpath(out, segs, closed, size, count, smooth);
        segs.clear();
    };

    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if has_subpath {
                    flush(&mut out, &mut segs, false);
                }
                start = p;
                cur = p;
                has_subpath = true;
            }
            PathEl::LineTo(p) => {
                if (p - cur).hypot2() > 1e-12 {
                    segs.push(PathSeg::Line(Line::new(cur, p)));
                    cur = p;
                }
            }
            PathEl::QuadTo(p1, p2) => {
                segs.push(PathSeg::Quad(kurbo::QuadBez::new(cur, p1, p2)));
                cur = p2;
            }
            PathEl::CurveTo(p1, p2, p3) => {
                if (p3 - cur).hypot2() > 1e-12
                    || (p1 - cur).hypot2() > 1e-12
                    || (p2 - p3).hypot2() > 1e-12
                {
                    segs.push(PathSeg::Cubic(CubicBez::new(cur, p1, p2, p3)));
                    cur = p3;
                }
            }
            PathEl::ClosePath => {
                if (start - cur).hypot2() > 1e-12 {
                    segs.push(PathSeg::Line(Line::new(cur, start)));
                }
                flush(&mut out, &mut segs, true);
                cur = start;
                has_subpath = false;
            }
        }
    }
    if has_subpath {
        flush(&mut out, &mut segs, false);
    }
    out
}

fn zigzag_subpath(
    out: &mut BezPath,
    segs: &[PathSeg],
    closed: bool,
    size: f64,
    count: usize,
    smooth: bool,
) {
    let steps = count + 1;
    let mut samples: Vec<Sample> = Vec::with_capacity(segs.len() * steps + 1);
    let mut dir = 1.0_f64;

    for (si, &seg) in segs.iter().enumerate() {
        let seg_len = seg.arclen(1e-3);
        let step_len = seg_len / (steps as f64);
        let handle_len = step_len * 0.5;
        let is_last_seg = si + 1 == segs.len();
        let end_k = if !closed && is_last_seg {
            steps
        } else {
            steps - 1
        };
        for k in 0..=end_k {
            let t = if k == 0 {
                0.0
            } else if k == steps {
                1.0
            } else {
                seg.inv_arclen(step_len * (k as f64), 1e-3)
            };
            let (p, tangent) = eval_seg(seg, t);
            let n = normal_of(tangent);
            samples.push(Sample {
                point: p + n * (size * dir),
                tangent,
                handle_len,
            });
            dir = -dir;
        }
    }

    if samples.is_empty() {
        return;
    }

    out.move_to(samples[0].point);
    let m = samples.len();
    let edge_count = if closed { m } else { m - 1 };
    for i in 0..edge_count {
        let a = samples[i];
        let b = samples[(i + 1) % m];
        if smooth {
            let c1 = a.point + a.tangent * a.handle_len;
            let c2 = b.point - b.tangent * b.handle_len;
            out.curve_to(c1, c2, b.point);
        } else {
            out.line_to(b.point);
        }
    }
    if closed {
        out.close_path();
    }
}

#[cfg(test)]
#[path = "../tests/unit/zigzag.rs"]
mod tests;
