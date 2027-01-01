//! Trim: cutting outlines down to a stretch of their length.
//!
//! A stretch runs from `start` to `end`, and the offset (360° is once around)
//! moves it along. When `start` is after `end`, the stretch runs backwards
//! from `start` to `end` (so later trims, dashes, and tapers read it from
//! `start`, and wrapped open pieces reverse their order too). Lengths are arc
//! lengths in the space each outline sits in. A stretch that runs past the
//! end goes on from the beginning: as one line around a single closed
//! outline, or as a second piece otherwise. An empty stretch leaves nothing,
//! so a capped stroke draws no dot. A whole stretch keeps closed outlines
//! closed; on a single closed outline, `offset` rotates where it starts and
//! `start` after `end` reverses its direction; on other outlines, `start`
//! after `end` reverses each outline in place without splitting.

use kurbo::{BezPath, ParamCurve, ParamCurveArclen, PathEl, PathSeg, Point};
use nakkash_format::item::props;

use crate::state::ItemState;
use crate::track::ARC_ACCURACY;

/// Cuts the outlines at `at` in `outlines` by the trim `item`: each on its
/// own, or as one line in order when its mode is `joined`.
pub(crate) fn apply(item: &ItemState, at: &[usize], outlines: &mut [BezPath]) {
    let stretch = Stretch::of(item);
    if stretch == Stretch::Identity {
        return;
    }
    match item.setting("mode") {
        "joined" => {
            let cut = stretch.cut(&at.iter().map(|&i| &outlines[i]).collect::<Vec<_>>());
            for (&i, path) in at.iter().zip(cut) {
                outlines[i] = path;
            }
        }
        _ => {
            for &i in at {
                let [path] = <[BezPath; 1]>::try_from(stretch.cut(&[&outlines[i]]))
                    .expect("one outline in, one out");
                outlines[i] = path;
            }
        }
    }
}

/// Wraps `x` into `[0, 1)`, mapping non-finite values and rounding artifacts
/// such as `-1e-17 - floor(-1e-17) == 1.0` to `0.0`.
fn wrap_unit(x: f64) -> f64 {
    let f = x - x.floor();
    if !(0.0..1.0).contains(&f) { 0.0 } else { f }
}

/// The part of a line a trim keeps, as shares of its length.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Stretch {
    /// All of it, forward from the start (no-op).
    Identity,
    /// All of it, with a non-zero `from` in `[0, 1)` and/or reversed.
    Whole {
        /// Where a single closed outline's seam moves.
        from: f64,
        /// Whether the outline runs backwards.
        reversed: bool,
    },
    /// None of it.
    Empty,
    /// From `from` in `[0, 1)` for `width` in `(0, 1)`, possibly wrapping past 1.
    Part {
        /// Where it starts.
        from: f64,
        /// How much it keeps.
        width: f64,
        /// Whether the stretch runs backwards.
        reversed: bool,
    },
}

impl Stretch {
    /// The stretch the trim `item` keeps.
    fn of(item: &ItemState) -> Stretch {
        let (a, b) = (item.number(props::TRIM_START), item.number(props::TRIM_END));
        let reversed = a > b;
        let (start, end) = (a.min(b), a.max(b));
        let width = end - start;
        if width <= 0.0 {
            return Stretch::Empty;
        }
        let from = wrap_unit(start + item.number(props::TRIM_OFFSET) / 360.0);
        if width >= 1.0 {
            return match !reversed && from == 0.0 {
                true => Stretch::Identity,
                false => Stretch::Whole { from, reversed },
            };
        }
        Stretch::Part {
            from,
            width,
            reversed,
        }
    }

    /// `paths` cut as one line, in order: one path out for each path in.
    fn cut(self, paths: &[&BezPath]) -> Vec<BezPath> {
        let mut out = vec![BezPath::new(); paths.len()];
        match self {
            Stretch::Identity => paths.iter().map(|&p| p.clone()).collect(),
            Stretch::Empty => out,
            Stretch::Whole { from, reversed } => {
                let line = Line::of(paths);
                if line.length <= 0.0 {
                    return paths.iter().map(|&p| p.clone()).collect();
                }
                if line.round {
                    let target = line.segs[0].path;
                    let a = from * line.length;
                    match reversed {
                        false => {
                            if a <= 0.0 {
                                return paths.iter().map(|&p| p.clone()).collect();
                            }
                            let last = line.emit(a, line.length, None, &mut out);
                            line.emit(0.0, a, last, &mut out);
                        }
                        true => {
                            let last = if a > 0.0 {
                                line.emit_rev(0.0, a, None, &mut out)
                            } else {
                                None
                            };
                            line.emit_rev(a, line.length, last, &mut out);
                        }
                    }
                    if !out[target].elements().is_empty() {
                        out[target].close_path();
                    }
                    out
                } else if reversed {
                    paths.iter().map(|&p| reverse_outline(p)).collect()
                } else {
                    paths.iter().map(|&p| p.clone()).collect()
                }
            }
            Stretch::Part {
                from,
                width,
                reversed,
            } => {
                let line = Line::of(paths);
                if line.length <= 0.0 {
                    return paths.iter().map(|&p| p.clone()).collect();
                }
                let (a, b) = (from * line.length, (from + width) * line.length);
                match (reversed, b <= line.length) {
                    (false, true) => {
                        line.emit(a, b, None, &mut out);
                    }
                    (false, false) => {
                        let last = line.emit(a, line.length, None, &mut out);
                        // Around a single closed outline the stretch goes on as one line.
                        let on = line.round.then_some(last).flatten();
                        line.emit(0.0, b - line.length, on, &mut out);
                    }
                    (true, true) => {
                        line.emit_rev(a, b, None, &mut out);
                    }
                    (true, false) => {
                        let last = line.emit_rev(0.0, b - line.length, None, &mut out);
                        // Around a single closed outline the stretch goes on as one line.
                        let on = line.round.then_some(last).flatten();
                        line.emit_rev(a, line.length, on, &mut out);
                    }
                }
                out
            }
        }
    }
}

/// One segment of a line.
struct Seg {
    /// The segment.
    seg: PathSeg,
    /// Which path it belongs to, by position in the line.
    path: usize,
    /// Which subpath of the line it belongs to.
    sub: usize,
    /// How far along the line it starts.
    start: f64,
    /// Its arc length.
    length: f64,
}

/// Paths laid end to end as one line.
struct Line {
    /// Every segment, in order.
    segs: Vec<Seg>,
    /// The total arc length.
    length: f64,
    /// Whether the line is a single closed outline, so it goes on round.
    round: bool,
}

impl Line {
    fn of(paths: &[&BezPath]) -> Line {
        let mut segs = Vec::new();
        let (mut sub, mut length, mut closed) = (0, 0.0, Vec::new());
        for (path, outline) in paths.iter().enumerate() {
            let (mut first, mut last) = (Point::ZERO, Point::ZERO);
            let mut push = |seg: PathSeg, sub: usize, length: &mut f64| {
                let arc = seg.arclen(ARC_ACCURACY);
                segs.push(Seg {
                    seg,
                    path,
                    sub,
                    start: *length,
                    length: arc,
                });
                *length += arc;
            };
            for el in outline.elements() {
                match *el {
                    PathEl::MoveTo(p) => {
                        sub = closed.len();
                        closed.push(false);
                        (first, last) = (p, p);
                    }
                    PathEl::LineTo(p) => {
                        push(PathSeg::Line(kurbo::Line::new(last, p)), sub, &mut length);
                        last = p;
                    }
                    PathEl::QuadTo(c, p) => {
                        push(
                            PathSeg::Quad(kurbo::QuadBez::new(last, c, p)),
                            sub,
                            &mut length,
                        );
                        last = p;
                    }
                    PathEl::CurveTo(c1, c2, p) => {
                        let cubic = kurbo::CubicBez::new(last, c1, c2, p);
                        push(PathSeg::Cubic(cubic), sub, &mut length);
                        last = p;
                    }
                    PathEl::ClosePath => {
                        if last != first {
                            push(
                                PathSeg::Line(kurbo::Line::new(last, first)),
                                sub,
                                &mut length,
                            );
                        }
                        closed[sub] = true;
                        last = first;
                    }
                }
            }
        }
        Line {
            segs,
            length,
            round: closed == [true],
        }
    }

    /// Appends the stretch from `a` to `b` along the line to the paths in
    /// `out`, going on from subpath `on` if it ends where `a` lies; returns
    /// the subpath it ended on.
    fn emit(&self, a: f64, b: f64, on: Option<usize>, out: &mut [BezPath]) -> Option<usize> {
        let mut pen = on;
        for s in &self.segs {
            if let Some(piece) = subseg(s, a, b) {
                push_seg(&mut out[s.path], piece, &mut pen, s.sub);
            }
        }
        pen
    }

    /// Appends the stretch from `b` back to `a` along the line to the paths in
    /// `out`, reversing both segment order and each segment's direction, going
    /// on from subpath `on` if it ends where `b` lies; returns the subpath it
    /// ended on.
    fn emit_rev(&self, a: f64, b: f64, on: Option<usize>, out: &mut [BezPath]) -> Option<usize> {
        let mut pen = on;
        for s in self.segs.iter().rev() {
            if let Some(piece) = subseg(s, a, b) {
                push_seg(&mut out[s.path], piece.reverse(), &mut pen, s.sub);
            }
        }
        pen
    }
}

/// The non-degenerate portion of `s` falling within `[a, b]` along the line.
fn subseg(s: &Seg, a: f64, b: f64) -> Option<PathSeg> {
    let end = s.start + s.length;
    if s.length <= 0.0 || end <= a || s.start >= b {
        return None;
    }
    let t0 = match a > s.start {
        true => s.seg.inv_arclen(a - s.start, ARC_ACCURACY),
        false => 0.0,
    };
    let t1 = match b < end {
        true => s.seg.inv_arclen(b - s.start, ARC_ACCURACY),
        false => 1.0,
    };
    (t1 > t0).then(|| s.seg.subsegment(t0..t1))
}

/// Appends `piece` to `path`, starting a new subpath unless `pen` matches `sub`.
fn push_seg(path: &mut BezPath, piece: PathSeg, pen: &mut Option<usize>, sub: usize) {
    if *pen != Some(sub) {
        path.move_to(piece.start());
    }
    match piece {
        PathSeg::Line(l) => path.line_to(l.p1),
        PathSeg::Quad(q) => path.quad_to(q.p1, q.p2),
        PathSeg::Cubic(c) => path.curve_to(c.p1, c.p2, c.p3),
    }
    *pen = Some(sub);
}

/// Reverses subpath order, segment order, and each segment's direction,
/// materializing implicit closing lines and keeping closed subpaths closed.
fn reverse_outline(outline: &BezPath) -> BezPath {
    let mut subs: Vec<(Vec<PathSeg>, bool)> = Vec::new();
    let (mut first, mut last) = (Point::ZERO, Point::ZERO);
    for el in outline.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                subs.push((Vec::new(), false));
                (first, last) = (p, p);
            }
            PathEl::LineTo(p) => {
                if let Some((segs, _)) = subs.last_mut() {
                    segs.push(PathSeg::Line(kurbo::Line::new(last, p)));
                }
                last = p;
            }
            PathEl::QuadTo(c, p) => {
                if let Some((segs, _)) = subs.last_mut() {
                    segs.push(PathSeg::Quad(kurbo::QuadBez::new(last, c, p)));
                }
                last = p;
            }
            PathEl::CurveTo(c1, c2, p) => {
                if let Some((segs, _)) = subs.last_mut() {
                    segs.push(PathSeg::Cubic(kurbo::CubicBez::new(last, c1, c2, p)));
                }
                last = p;
            }
            PathEl::ClosePath => {
                if let Some((segs, closed)) = subs.last_mut() {
                    if last != first {
                        segs.push(PathSeg::Line(kurbo::Line::new(last, first)));
                    }
                    *closed = true;
                }
                last = first;
            }
        }
    }
    let mut out = BezPath::new();
    for (segs, closed) in subs.into_iter().rev() {
        let Some(last_seg) = segs.last() else {
            continue;
        };
        out.move_to(last_seg.end());
        for seg in segs.into_iter().rev() {
            match seg.reverse() {
                PathSeg::Line(l) => out.line_to(l.p1),
                PathSeg::Quad(q) => out.quad_to(q.p1, q.p2),
                PathSeg::Cubic(c) => out.curve_to(c.p1, c.p2, c.p3),
            }
        }
        if closed {
            out.close_path();
        }
    }
    out
}

#[cfg(test)]
#[path = "../tests/unit/trim.rs"]
mod tests;
