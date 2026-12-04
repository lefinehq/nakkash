//! Béziers fitted to an edge's lattice points.
//!
//! 1. **Corners.** At each point the line turns by the angle between the
//!    chords [`REACH`] points back and [`REACH`] points on; where that is
//!    at least the corner angle and the most within reach, the point is a
//!    corner. An edge's ends, its nodes, are always held and stay exactly
//!    on the lattice, so neighbours meet there. A corner is held where the
//!    lines of its two sides cross ([`sharpen`]): its own pixel, covered
//!    by both sides, says little about where it is.
//! 2. **Smoothing.** Between held points the staircase of pixel corners,
//!    each moved between pixels where the antialiasing puts the edge, is
//!    smoothed by a binomial filter, twice, which leaves the line the
//!    stairs stand for.
//! 3. **Fit.** Each run between held points is fitted by Schneider's
//!    algorithm (Graphics Gems, 1990): a straight line when every point is
//!    within the tolerance of the chord, else a cubic by least squares
//!    with the run's end tangents, its parameters improved by Newton's
//!    method, split at the worst point (with one tangent shared, so the
//!    curve stays smooth there) until every point is within tolerance.
//!
//! A closed edge with no corner is held at its point of sharpest turn,
//! with one tangent on both sides of it, so it closes smoothly.

/// How many points back and on a turn is measured over.
pub(crate) const REACH: usize = 4;
/// How many points an end tangent is measured over.
const TANGENT_REACH: usize = 5;
/// How many points next to a corner its sides' lines leave out.
const CORNER_SKIP: usize = 2;
/// How many points past those each side's line is fitted to.
const SIDE_POINTS: usize = 6;
/// The least angle between a corner's sides for it to be moved to where
/// they cross, in degrees.
const LEAST_ANGLE: f64 = 20.0;
/// The farthest a boundary's corner moves to where its sides cross, in px.
pub(crate) const CORNER_REACH: f64 = 1.5;
/// The most Newton rounds per fit.
const NEWTON_ROUNDS: usize = 4;

/// A point in px.
pub(crate) type Point = [f64; 2];

/// One piece of a curve, from where the last one ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Segment {
    /// A straight line to the point.
    Line(Point),
    /// A cubic bézier through two handles to the point.
    Cubic(Point, Point, Point),
}

impl Segment {
    /// Where it ends.
    pub fn end(self) -> Point {
        match self {
            Segment::Line(p) | Segment::Cubic(_, _, p) => p,
        }
    }
}

/// A fitted edge: where it starts, and its pieces in order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Curve {
    /// The first point.
    pub start: Point,
    /// The pieces, each from the end of the one before.
    pub segments: Vec<Segment>,
}

impl Curve {
    /// The same curve run from its end to its start.
    pub fn reversed(&self) -> Curve {
        let mut segments = Vec::with_capacity(self.segments.len());
        let mut ends: Vec<Point> = vec![self.start];
        ends.extend(self.segments.iter().map(|s| s.end()));
        for (i, segment) in self.segments.iter().enumerate().rev() {
            let to = ends[i];
            segments.push(match *segment {
                Segment::Line(_) => Segment::Line(to),
                Segment::Cubic(a, b, _) => Segment::Cubic(b, a, to),
            });
        }
        Curve {
            start: self.segments.last().map_or(self.start, |s| s.end()),
            segments,
        }
    }
}

/// How an edge is fitted.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fit {
    /// The farthest a curve may stray from the smoothed points, in px.
    pub tolerance: f64,
    /// The least turn that is a corner, in degrees.
    pub corner: f64,
    /// The farthest a corner moves to where its sides cross, in px.
    pub corner_reach: f64,
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}

fn scale(a: Point, s: f64) -> Point {
    [a[0] * s, a[1] * s]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn length(a: Point) -> f64 {
    libm::sqrt(dot(a, a))
}

fn unit(a: Point) -> Point {
    let l = length(a);
    match l > 0.0 {
        true => scale(a, 1.0 / l),
        false => [0.0, 0.0],
    }
}

/// The angle the line turns by at each point, in degrees, over chords
/// [`REACH`] points long; 0 where the chords do not fit on an open edge.
fn turns(points: &[[i32; 2]], closed: bool) -> Vec<f64> {
    let n = match closed {
        true => points.len() - 1,
        false => points.len(),
    };
    let at = |i: isize| -> Option<Point> {
        let i = match closed {
            true => i.rem_euclid(n as isize) as usize,
            false if i < 0 || i as usize >= n => return None,
            false => i as usize,
        };
        Some([f64::from(points[i][0]), f64::from(points[i][1])])
    };
    let reach = REACH.min(n / 3).max(1) as isize;
    (0..n as isize)
        .map(|i| match (at(i - reach), at(i), at(i + reach)) {
            (Some(a), Some(b), Some(c)) => {
                let (u, v) = (sub(b, a), sub(c, b));
                let cos = dot(u, v) / (length(u) * length(v)).max(f64::MIN_POSITIVE);
                libm::acos(cos.clamp(-1.0, 1.0)).to_degrees()
            }
            _ => 0.0,
        })
        .collect()
}

/// The corners: points turning by at least `corner` degrees, each the
/// sharpest within reach (the first of equals).
fn corners(turn: &[f64], closed: bool, corner: f64) -> Vec<usize> {
    let n = turn.len();
    let reach = REACH.min(n / 3).max(1);
    (0..n)
        .filter(|&i| {
            turn[i] >= corner
                && (1..=reach).all(|k| {
                    let (before, after) = match closed {
                        true => (Some((i + n - k) % n), Some((i + k) % n)),
                        false => (i.checked_sub(k), (i + k < n).then_some(i + k)),
                    };
                    before.is_none_or(|j| turn[i] > turn[j])
                        && after.is_none_or(|j| turn[i] >= turn[j])
                })
        })
        .collect()
}

/// Smooths `points` between held ones, twice by `[1 4 6 4 1] / 16`; a
/// held point does not move and the filter does not reach past one.
/// `cyclic` smooths a ring with nothing held.
fn smooth(points: &mut [Point], held: &[bool], cyclic: bool) {
    let n = points.len();
    if n < 3 {
        return;
    }
    const TAPS: [f64; 5] = [1.0, 4.0, 6.0, 4.0, 1.0];
    for _ in 0..2 {
        let before = points.to_vec();
        for i in 0..n {
            if held[i] {
                continue;
            }
            let mut sum = [0.0, 0.0];
            for (k, tap) in TAPS.iter().enumerate() {
                let offset = k as isize - 2;
                let j = match cyclic {
                    true => (i as isize + offset).rem_euclid(n as isize) as usize,
                    false => {
                        // Stop at the held points on either side.
                        let mut j = i as isize;
                        let stepping = offset.signum();
                        for _ in 0..offset.abs() {
                            let next = j + stepping;
                            if next < 0 || next as usize >= n {
                                break;
                            }
                            j = next;
                            if held[j as usize] {
                                break;
                            }
                        }
                        j as usize
                    }
                };
                sum = add(sum, scale(before[j], *tap));
            }
            points[i] = scale(sum, 1.0 / 16.0);
        }
    }
}

/// The corners of a line through `points` (a ring's last point repeating
/// its first when `closed`): where it turns by `corner` degrees or more.
pub(crate) fn corners_of(points: &[[i32; 2]], closed: bool, corner: f64) -> Vec<usize> {
    if points.len() <= 2 {
        return Vec::new();
    }
    corners(&turns(points, closed), closed, corner)
}

/// The curve through an edge: its corners found on its lattice `points`,
/// its line through `placed`, the same points moved between pixels
/// ([`crate::subpixel`]), the ends not moved.
pub(crate) fn fit(points: &[[i32; 2]], placed: &[Point], closed: bool, fit: Fit) -> Curve {
    let start = placed[0];
    if points.len() <= 2 {
        let segments = placed.iter().skip(1).map(|p| Segment::Line(*p)).collect();
        return Curve { start, segments };
    }
    let turn = turns(points, closed);
    let corner_at = corners(&turn, closed, fit.corner);
    let mut out = Vec::new();
    match closed {
        false => {
            let mut smoothed: Vec<Point> = placed.to_vec();
            let mut held = vec![false; smoothed.len()];
            held[0] = true;
            *held.last_mut().expect("points") = true;
            for &c in &corner_at {
                held[c] = true;
            }
            sharpen(&mut smoothed, &held, &corner_at, false, fit.corner_reach);
            smooth(&mut smoothed, &held, false);
            fit_runs(&smoothed, &held, None, fit.tolerance, &mut out);
            Curve {
                start,
                segments: out,
            }
        }
        true => {
            let n = points.len() - 1;
            let ring: Vec<Point> = placed[..n].to_vec();
            let (first, smooth_start) = match corner_at.first() {
                Some(&c) => (c, false),
                None => {
                    let sharpest = (0..n)
                        .max_by(|&a, &b| turn[a].total_cmp(&turn[b]).then(b.cmp(&a)))
                        .expect("a ring has points");
                    (sharpest, true)
                }
            };
            let mut smoothed: Vec<Point> = (0..=n).map(|i| ring[(first + i) % n]).collect();
            let mut held = vec![false; n + 1];
            for &c in &corner_at {
                held[(c + n - first) % n] = true;
            }
            held[n] = held[0];
            match smooth_start {
                true => {
                    // Nothing held: smooth the ring as a ring.
                    let mut cyclic = smoothed[..n].to_vec();
                    smooth(&mut cyclic, &vec![false; n], true);
                    smoothed[..n].copy_from_slice(&cyclic);
                    smoothed[n] = smoothed[0];
                    held[0] = true;
                    held[n] = true;
                    let reach = TANGENT_REACH.min(n / 2).max(1);
                    let tangent = unit(sub(cyclic[reach % n], cyclic[(n - reach) % n]));
                    fit_runs(&smoothed, &held, Some(tangent), fit.tolerance, &mut out);
                }
                false => {
                    // The corners again, counted from the first, on the ring.
                    let rotated: Vec<usize> =
                        corner_at.iter().map(|&c| (c + n - first) % n).collect();
                    let mut ring = smoothed[..n].to_vec();
                    sharpen(&mut ring, &held[..n], &rotated, true, fit.corner_reach);
                    smoothed[..n].copy_from_slice(&ring);
                    smoothed[n] = smoothed[0];
                    smooth(&mut smoothed, &held, false);
                    fit_runs(&smoothed, &held, None, fit.tolerance, &mut out);
                }
            }
            Curve {
                start: smoothed[0],
                segments: out,
            }
        }
    }
}

/// Fits each run between held points; `through` is the tangent at a
/// smooth start and end of a ring.
fn fit_runs(
    points: &[Point],
    held: &[bool],
    through: Option<Point>,
    tolerance: f64,
    out: &mut Vec<Segment>,
) {
    let marks: Vec<usize> = (0..points.len()).filter(|&i| held[i]).collect();
    for pair in marks.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let run = &points[a..=b];
        let first = a == 0;
        let last = b == points.len() - 1;
        let start_tangent = match (first, through) {
            (true, Some(t)) => t,
            _ => end_tangent(run, false),
        };
        let end = match (last, through) {
            (true, Some(t)) => scale(t, -1.0),
            _ => end_tangent(run, true),
        };
        fit_cubic(run, start_tangent, end, tolerance * tolerance, out);
    }
}

/// The tangent at the start of `run` pointing into it, or at its end
/// pointing back into it: towards the mean of the points from the second
/// to the [`TANGENT_REACH`]th, past the one next to a corner, which its
/// antialiased pixel bends.
fn end_tangent(run: &[Point], at_end: bool) -> Point {
    let n = run.len();
    let from = if at_end { n - 1 } else { 0 };
    let step = |k: usize| if at_end { from - k } else { from + k };
    let reach = TANGENT_REACH.min(n - 1);
    let first = if reach >= 2 { 2 } else { 1 };
    let mut sum = [0.0, 0.0];
    for k in first..=reach.max(1) {
        sum = add(sum, run[step(k)]);
    }
    let count = (reach.max(1) + 1 - first) as f64;
    let t = unit(sub(scale(sum, 1.0 / count), run[from]));
    match t == [0.0, 0.0] {
        true => unit(sub(run[n - 1 - from], run[from])),
        false => t,
    }
}

/// The line through points, by least squares: their mean and the
/// direction they spread most along.
fn line_through(points: &[Point]) -> (Point, Point) {
    let n = points.len() as f64;
    let mean = scale(points.iter().fold([0.0, 0.0], |a, p| add(a, *p)), 1.0 / n);
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for p in points {
        let d = sub(*p, mean);
        xx += d[0] * d[0];
        xy += d[0] * d[1];
        yy += d[1] * d[1];
    }
    let angle = 0.5 * libm::atan2(2.0 * xy, xx - yy);
    (mean, [libm::cos(angle), libm::sin(angle)])
}

/// Moves each corner to where the lines of its two sides cross: each line
/// fitted to [`SIDE_POINTS`] points past the [`CORNER_SKIP`] nearest the
/// corner, whose pixels the corner's antialiasing shares between its two
/// sides. A corner stays where it is when a side is too short, the lines
/// meet at under [`LEAST_ANGLE`] degrees, or they cross more than
/// `reach` px away. `cyclic` reads the points as a ring.
fn sharpen(points: &mut [Point], held: &[bool], corners: &[usize], cyclic: bool, reach: f64) {
    let n = points.len();
    let at = |i: isize| -> Option<usize> {
        match cyclic {
            true => Some(i.rem_euclid(n as isize) as usize),
            false => (i >= 0 && (i as usize) < n).then_some(i as usize),
        }
    };
    let before = points.to_vec();
    for &c in corners {
        let side = |sign: isize| -> Option<Vec<Point>> {
            let mut out = Vec::new();
            for k in 1..=(CORNER_SKIP + SIDE_POINTS) as isize {
                let i = at(c as isize + sign * k)?;
                if held[i] && i != c {
                    break;
                }
                if k as usize > CORNER_SKIP {
                    out.push(before[i]);
                }
            }
            (out.len() >= 3).then_some(out)
        };
        let (Some(a), Some(b)) = (side(-1), side(1)) else {
            continue;
        };
        let ((pa, da), (pb, db)) = (line_through(&a), line_through(&b));
        let cross = da[0] * db[1] - da[1] * db[0];
        if cross.abs() < libm::sin(LEAST_ANGLE.to_radians()) {
            continue;
        }
        let w = sub(pb, pa);
        let t = (w[0] * db[1] - w[1] * db[0]) / cross;
        let meet = add(pa, scale(da, t));
        if length(sub(meet, before[c])) <= reach {
            points[c] = meet;
        }
    }
}

/// The point at `u` of the cubic `b`.
fn bezier(b: &[Point; 4], u: f64) -> Point {
    let v = 1.0 - u;
    let (b0, b1, b2, b3) = (v * v * v, 3.0 * u * v * v, 3.0 * u * u * v, u * u * u);
    [
        b[0][0] * b0 + b[1][0] * b1 + b[2][0] * b2 + b[3][0] * b3,
        b[0][1] * b0 + b[1][1] * b1 + b[2][1] * b2 + b[3][1] * b3,
    ]
}

/// Schneider's fit, as the module says.
fn fit_cubic(points: &[Point], t1: Point, t2: Point, tolerance_sq: f64, out: &mut Vec<Segment>) {
    let n = points.len();
    let (first, last) = (points[0], points[n - 1]);
    let chord = sub(last, first);
    let chord_length = length(chord);
    // A line when every point is within the tolerance of the chord.
    let straight = points.iter().all(|p| {
        let v = sub(*p, first);
        let off = match chord_length > 0.0 {
            true => (v[0] * chord[1] - v[1] * chord[0]) / chord_length,
            false => length(v),
        };
        off * off <= tolerance_sq
    });
    if n <= 2 || straight {
        out.push(Segment::Line(last));
        return;
    }
    let mut u = chord_lengths(points);
    let mut curve = generate(points, &u, t1, t2);
    let (mut error, mut split) = worst(points, &curve, &u);
    if error > tolerance_sq && error <= 4.0 * tolerance_sq {
        for _ in 0..NEWTON_ROUNDS {
            u = reparameterise(points, &u, &curve);
            curve = generate(points, &u, t1, t2);
            (error, split) = worst(points, &curve, &u);
            if error <= tolerance_sq {
                break;
            }
        }
    }
    if error <= tolerance_sq || n <= 3 {
        out.push(Segment::Cubic(curve[1], curve[2], curve[3]));
        return;
    }
    let split = split.clamp(1, n - 2);
    let mut centre = unit(sub(points[split - 1], points[split + 1]));
    if centre == [0.0, 0.0] {
        centre = unit([-chord[1], chord[0]]);
    }
    fit_cubic(&points[..=split], t1, centre, tolerance_sq, out);
    fit_cubic(&points[split..], scale(centre, -1.0), t2, tolerance_sq, out);
}

/// Each point's parameter by its share of the length along the points.
fn chord_lengths(points: &[Point]) -> Vec<f64> {
    let mut u = Vec::with_capacity(points.len());
    let mut total = 0.0;
    u.push(0.0);
    for pair in points.windows(2) {
        total += length(sub(pair[1], pair[0]));
        u.push(total);
    }
    if total > 0.0 {
        for v in &mut u {
            *v /= total;
        }
    }
    u
}

/// The cubic with the given end tangents nearest the points at their
/// parameters, by least squares on the two handle lengths.
fn generate(points: &[Point], u: &[f64], t1: Point, t2: Point) -> [Point; 4] {
    let (first, last) = (points[0], points[points.len() - 1]);
    let mut c = [[0.0; 2]; 2];
    let mut x = [0.0; 2];
    for (p, &t) in points.iter().zip(u) {
        let v = 1.0 - t;
        let (b0, b1, b2, b3) = (v * v * v, 3.0 * t * v * v, 3.0 * t * t * v, t * t * t);
        let a = [scale(t1, b1), scale(t2, b2)];
        c[0][0] += dot(a[0], a[0]);
        c[0][1] += dot(a[0], a[1]);
        c[1][1] += dot(a[1], a[1]);
        let rest = sub(*p, add(scale(first, b0 + b1), scale(last, b2 + b3)));
        x[0] += dot(a[0], rest);
        x[1] += dot(a[1], rest);
    }
    c[1][0] = c[0][1];
    let det = c[0][0] * c[1][1] - c[1][0] * c[0][1];
    let (mut left, mut right) = match det.abs() > f64::EPSILON {
        true => (
            (x[0] * c[1][1] - x[1] * c[0][1]) / det,
            (c[0][0] * x[1] - c[1][0] * x[0]) / det,
        ),
        false => (0.0, 0.0),
    };
    let span = length(sub(last, first));
    let small = 1e-6 * span;
    if left < small || right < small || left > 2.0 * span || right > 2.0 * span {
        left = span / 3.0;
        right = span / 3.0;
    }
    [
        first,
        add(first, scale(t1, left)),
        add(last, scale(t2, right)),
        last,
    ]
}

/// The worst squared distance from a point to the curve at its parameter,
/// and the point's index.
fn worst(points: &[Point], curve: &[Point; 4], u: &[f64]) -> (f64, usize) {
    let mut most = (0.0, points.len() / 2);
    for (i, (p, &t)) in points
        .iter()
        .zip(u)
        .enumerate()
        .skip(1)
        .take(points.len().saturating_sub(2))
    {
        let d = sub(bezier(curve, t), *p);
        let e = dot(d, d);
        if e > most.0 {
            most = (e, i);
        }
    }
    most
}

/// Each parameter moved by one Newton step towards the curve's nearest
/// point to its point.
fn reparameterise(points: &[Point], u: &[f64], curve: &[Point; 4]) -> Vec<f64> {
    let d1: [Point; 3] = std::array::from_fn(|i| scale(sub(curve[i + 1], curve[i]), 3.0));
    let d2: [Point; 2] = std::array::from_fn(|i| scale(sub(d1[i + 1], d1[i]), 2.0));
    points
        .iter()
        .zip(u)
        .map(|(p, &t)| {
            let q = bezier(curve, t);
            let v = 1.0 - t;
            let q1 = add(
                add(scale(d1[0], v * v), scale(d1[1], 2.0 * t * v)),
                scale(d1[2], t * t),
            );
            let q2 = add(scale(d2[0], v), scale(d2[1], t));
            let diff = sub(q, *p);
            let numerator = dot(diff, q1);
            let denominator = dot(q1, q1) + dot(diff, q2);
            match denominator.abs() > f64::EPSILON {
                true => (t - numerator / denominator).clamp(0.0, 1.0),
                false => t,
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/fit.rs"]
mod tests;
