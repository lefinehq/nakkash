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
/// direction and the lengths of its smooth handles: half a step of the
/// segment each reaches into.
#[derive(Debug, Clone, Copy)]
struct Sample {
    point: Point,
    tangent: Vec2,
    arriving: f64,
    leaving: f64,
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
    let half_steps: Vec<f64> = segs
        .iter()
        .map(|seg| seg.arclen(1e-3) / (2 * steps) as f64)
        .collect();
    let mut samples: Vec<Sample> = Vec::with_capacity(segs.len() * steps + 1);
    let mut dir = 1.0_f64;
    let mut place = |point: Point, tangent: Vec2, arriving: f64, leaving: f64| {
        samples.push(Sample {
            point: point + normal_of(tangent) * (size * dir),
            tangent,
            arriving,
            leaving,
        });
        dir = -dir;
    };
    for (i, (&seg, &half_step)) in segs.iter().zip(&half_steps).enumerate() {
        // The vertex the segment leaves, and its ridges.
        let before = match i {
            0 if closed => Some(segs.len() - 1),
            0 => None,
            i => Some(i - 1),
        };
        let (point, leaving) = eval_seg(seg, 0.0);
        match before {
            Some(before) => {
                let tangent = through(segs[before], seg).unwrap_or(leaving);
                place(point, tangent, half_steps[before], half_step);
            }
            None => place(point, leaving, half_step, half_step),
        }
        for k in 1..steps {
            let t = seg.inv_arclen(2.0 * half_step * k as f64, 1e-3);
            let (point, tangent) = eval_seg(seg, t);
            place(point, tangent, half_step, half_step);
        }
    }
    if !closed && let (Some(&seg), Some(&half_step)) = (segs.last(), half_steps.last()) {
        let (point, tangent) = eval_seg(seg, 1.0);
        place(point, tangent, half_step, half_step);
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
            let c1 = a.point + a.tangent * a.leaving;
            let c2 = b.point - b.tangent * b.arriving;
            out.curve_to(c1, c2, b.point);
        } else {
            out.line_to(b.point);
        }
    }
    if closed {
        out.close_path();
    }
}

/// The direction an outline runs in at the vertex between `before` and
/// `after`: the one from the vertex before it to the vertex after it. None
/// where the two are one point.
fn through(before: PathSeg, after: PathSeg) -> Option<Vec2> {
    let across = after.end() - before.start();
    let length = across.hypot();
    (length > 1e-6).then(|| across / length)
}

#[cfg(test)]
#[path = "../tests/unit/zigzag.rs"]
mod tests;
