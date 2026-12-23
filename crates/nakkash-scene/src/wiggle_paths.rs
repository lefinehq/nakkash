//! Wiggle paths: subdivides outline segments and displaces vertices smoothly
//! over time with configurable detail, correlation, and corner/smooth joins.

use kurbo::{BezPath, CubicBez, Line, ParamCurve, PathEl, PathSeg, Point, QuadBez, Vec2};
use nakkash_format::item::props;

use crate::state::ItemState;

/// Applies the `wiggle-paths` modifier `item` at `time` seconds to each outline
/// at `at` in `outlines`.
pub(crate) fn apply(item: &ItemState, at: &[usize], time: f64, outlines: &mut [BezPath]) {
    let size = item.number(props::WIGGLE_PATHS_SIZE);
    let detail = item.number(props::WIGGLE_PATHS_DETAIL);
    if !size.is_finite() || size == 0.0 || !detail.is_finite() {
        return;
    }
    let wiggles = item.number(props::WIGGLE_PATHS_WIGGLES).max(0.0);
    let correlation = item.number(props::WIGGLE_PATHS_CORRELATION).clamp(0.0, 1.0);
    let temporal_phase = item.number(props::WIGGLE_PATHS_TEMPORAL_PHASE) / 360.0;
    let spatial_phase = item.number(props::WIGGLE_PATHS_SPATIAL_PHASE) / 360.0;
    let seed = item.number(props::WIGGLE_PATHS_SEED).round() as i64 as u32;
    let smooth = item.setting("points") == "smooth";
    let steps = detail.round().clamp(1.0, 200.0) as usize;
    let t = time * wiggles + temporal_phase;
    for &i in at {
        outlines[i] = wiggle_path(
            &outlines[i],
            size,
            steps,
            t,
            correlation,
            spatial_phase,
            seed.wrapping_add(i as u32),
            smooth,
        );
    }
}

fn hash_unit(k: i64, seed: u32) -> f64 {
    let mut h = (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ u64::from(seed).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    ((h >> 11) as f64) * (1.0 / (1u64 << 53) as f64) * 2.0 - 1.0
}

fn smooth_noise(x: f64, seed: u32) -> f64 {
    let i = x.floor() as i64;
    let f = x - i as f64;
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash_unit(i, seed);
    let b = hash_unit(i + 1, seed);
    a + (b - a) * u
}

#[allow(clippy::too_many_arguments)]
fn wiggle_path(
    path: &BezPath,
    size: f64,
    steps: usize,
    t: f64,
    correlation: f64,
    spatial_phase: f64,
    seed: u32,
    smooth: bool,
) -> BezPath {
    let mut out = BezPath::new();
    let mut segs: Vec<PathSeg> = Vec::new();
    let mut start = Point::ZERO;
    let mut cur = Point::ZERO;
    let mut has_subpath = false;
    let mut subpath_idx = 0u32;

    let mut flush = |out: &mut BezPath, segs: &mut Vec<PathSeg>, closed: bool| {
        if segs.is_empty() {
            return;
        }
        let s_seed = seed.wrapping_add(subpath_idx.wrapping_mul(1013));
        subpath_idx = subpath_idx.wrapping_add(1);
        wiggle_subpath(
            out,
            segs,
            closed,
            size,
            steps,
            t,
            correlation,
            spatial_phase,
            s_seed,
            smooth,
        );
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
                segs.push(PathSeg::Quad(QuadBez::new(cur, p1, p2)));
                cur = p2;
            }
            PathEl::CurveTo(p1, p2, p3) => {
                segs.push(PathSeg::Cubic(CubicBez::new(cur, p1, p2, p3)));
                cur = p3;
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

#[allow(clippy::too_many_arguments)]
fn wiggle_subpath(
    out: &mut BezPath,
    segs: &[PathSeg],
    closed: bool,
    size: f64,
    steps: usize,
    t: f64,
    correlation: f64,
    spatial_phase: f64,
    seed: u32,
    smooth: bool,
) {
    let mut pts: Vec<Point> = Vec::with_capacity(segs.len() * steps + 1);
    for (si, &seg) in segs.iter().enumerate() {
        let start_k = usize::from(si > 0);
        for k in start_k..=steps {
            let u = k as f64 / steps as f64;
            pts.push(seg.eval(u));
        }
    }
    if closed && pts.len() > 1 {
        pts.pop();
    }
    let n = pts.len();
    if n == 0 {
        return;
    }
    let shared = Vec2::new(
        smooth_noise(t, seed ^ 0x1111) * size,
        smooth_noise(t, seed ^ 0x2222) * size,
    );
    let displaced: Vec<Point> = pts
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let sp = i as f64 * (1.0 - correlation * 0.85) + spatial_phase;
            let local = Vec2::new(
                smooth_noise(t + sp * 1.7, seed ^ 0x3333u32.wrapping_add(i as u32 * 17)) * size,
                smooth_noise(t + sp * 1.7, seed ^ 0x4444u32.wrapping_add(i as u32 * 31)) * size,
            );
            let d = shared * correlation + local * (1.0 - correlation);
            p + d
        })
        .collect();

    out.move_to(displaced[0]);
    if !smooth || n < 3 {
        for &p in &displaced[1..] {
            out.line_to(p);
        }
        if closed {
            out.close_path();
        }
        return;
    }
    // Smooth Catmull-Rom cubics through the displaced vertices.
    let seg_count = if closed { n } else { n - 1 };
    let at = |idx: isize| -> Point {
        if closed {
            displaced[idx.rem_euclid(n as isize) as usize]
        } else {
            displaced[idx.clamp(0, (n - 1) as isize) as usize]
        }
    };
    for i in 0..seg_count {
        let p0 = at(i as isize - 1);
        let p1 = at(i as isize);
        let p2 = at(i as isize + 1);
        let p3 = at(i as isize + 2);
        let c1 = p1 + (p2 - p0) / 6.0;
        let c2 = p2 - (p3 - p1) / 6.0;
        out.curve_to(c1, c2, p2);
    }
    if closed {
        out.close_path();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wiggle_paths_subdivides_and_displaces_smoothly() {
        let mut p = BezPath::new();
        p.move_to(Point::new(0.0, 0.0));
        p.line_to(Point::new(100.0, 0.0));
        p.line_to(Point::new(100.0, 100.0));
        p.close_path();
        let w = wiggle_path(&p, 20.0, 4, 0.5, 0.5, 0.0, 1, true);
        assert!(w.elements().len() > p.elements().len());
        assert_eq!(w.elements().last(), Some(&PathEl::ClosePath));
    }
}
