//! A puppet ([D130]): a mesh laid over the outlines a modifier reaches, bent
//! as rigidly as it can be so its pins land where they are moved, turned
//! and grown, and the outlines carried with it. It bends the outlines'
//! points, before any paint draws them, so strokes keep their width and
//! stay sharp at any bend.
//!
//! - **Mesh.** A lattice of squares `spacing` px wide, aligned to the
//!   group's origin, each split into two triangles along the same diagonal.
//!   A triangle is in the mesh when its centre is inside an outline
//!   (non-zero winding) or within `expansion` of one. Its points are
//!   numbered row by row, so the system below is banded.
//! - **Solve.** As-rigid-as-possible in the local and global steps of
//!   Sorkine and Alexa: first the mesh is bent with every point's turn held
//!   at none, then [`ROUNDS`] times each point takes the turn that best fits
//!   its edges as bent, and the points are placed again to fit those turns.
//!   Edges weigh 1, more under starch. A pin that holds its position pulls
//!   its point to where it is moved by a stiff spring; one that holds its
//!   turn sets the turn and scale of its triangle's points. A faint spring
//!   holds every point at rest, so a part of the mesh no pin reaches stays
//!   where it is.
//! - **Carry.** Each segment is cut into pieces no longer than `spacing`,
//!   so a curve follows the bend along its length, and every point of the
//!   outlines, handles too, moves with the triangle it lies in (outside the
//!   mesh, with the nearest one).
//!
//! The same arithmetic in the same order at every call, through `libm`, so
//! a bend is the same bits on every machine; nothing is kept between
//! frames.
//!
//! [D130]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d130-a-puppet-bends-vector-outlines-over-a-mesh-before-they-are-drawn

use kurbo::{
    Affine, BezPath, Line, ParamCurve, ParamCurveArclen, ParamCurveNearest, PathEl, PathSeg, Point,
    Shape, Vec2,
};
use nakkash_format::item::props;

use crate::state::ItemState;

/// How many times the turns are fitted again after the first bend.
pub const ROUNDS: usize = 200;

/// The most points a mesh may have: a puppet over a wider area takes a
/// wider spacing, so memory and time stay bounded.
pub const MOST_POINTS: usize = 40_000;

/// The pull of a pin on its point, against an edge's 1.
const PIN_PULL: f64 = 1.0e5;

/// The pull holding every point at rest, against an edge's 1.
const REST_PULL: f64 = 1.0e-9;

/// How much starch of amount 1 multiplies an edge's weight at its middle.
const STARCH_STIFFNESS: f64 = 100.0;

/// Bends the outlines at `above`, each with its transform into the
/// puppet's group space, by the puppet `item`'s pins.
pub(crate) fn apply(item: &ItemState, above: &[(usize, Affine)], outlines: &mut [BezPath]) {
    let pins: Vec<Pin> = item.items.iter().filter_map(Pin::of).collect();
    if above.is_empty() || pins.iter().all(Pin::at_rest) {
        return;
    }
    let starch: Vec<Starch> = item.items.iter().filter_map(Starch::of).collect();
    let placed: Vec<(usize, Affine, BezPath)> = above
        .iter()
        .filter(|(_, into)| into.determinant() != 0.0 && into.determinant().is_finite())
        .map(|&(at, into)| (at, into, into * &outlines[at]))
        .collect();
    let paths: Vec<&BezPath> = placed.iter().map(|(_, _, path)| path).collect();
    let Some(mesh) = Mesh::over(
        &paths,
        item.number(props::PUPPET_SPACING),
        item.number(props::PUPPET_EXPANSION),
    ) else {
        return;
    };
    let bent = mesh.bend(&pins, &starch);
    for (at, into, path) in placed {
        let carried = carry(&path, &mesh, &bent);
        outlines[at] = into.inverse() * &carried;
    }
}

/// `[x, y]` as a point.
fn point([x, y]: [f64; 2]) -> Point {
    Point::new(x, y)
}

/// One pin, read from its item.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pin {
    /// Where it holds the mesh at rest.
    at: Point,
    /// Where it has moved its point.
    to: Point,
    /// The turn and scale of the mesh around it, as a matrix's columns.
    turn: [f64; 4],
    /// It turns or grows the mesh: its turn is not 0 or its scale not 1.
    turns: bool,
    /// It holds its point where `to` is.
    position: bool,
    /// It holds the turn and scale around it.
    bend: bool,
}

impl Pin {
    fn of(item: &ItemState) -> Option<Pin> {
        if item.kind.name != "pin" {
            return None;
        }
        let at = point(item.point(props::PIN_AT));
        let [dx, dy] = item.point(props::PIN_MOVE);
        let (degrees, scale) = (item.number(props::PIN_TURN), item.number(props::PIN_SCALE));
        let angle = degrees.to_radians();
        let (sin, cos) = (libm::sin(angle) * scale, libm::cos(angle) * scale);
        let holds = item.setting("holds");
        Some(Pin {
            at,
            to: at + Vec2::new(dx, dy),
            turn: [cos, sin, -sin, cos],
            turns: degrees != 0.0 || scale != 1.0,
            position: holds != "turn",
            bend: holds != "position",
        })
    }

    /// Whether it asks for no change: the mesh then stays as it is.
    fn at_rest(&self) -> bool {
        (!self.position || self.to == self.at) && (!self.bend || !self.turns)
    }
}

/// One starched area, read from its item.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Starch {
    at: Point,
    amount: f64,
    extent: f64,
}

impl Starch {
    fn of(item: &ItemState) -> Option<Starch> {
        (item.kind.name == "starch").then(|| Starch {
            at: point(item.point(props::STARCH_AT)),
            amount: item.number(props::STARCH_AMOUNT),
            extent: item.number(props::STARCH_EXTENT),
        })
    }

    /// How much it multiplies the weight of an edge whose middle is at `p`.
    fn stiffens(&self, p: Point) -> f64 {
        if self.extent <= 0.0 {
            return 0.0;
        }
        let t = (p - self.at).hypot2() / (self.extent * self.extent);
        match t < 1.0 {
            true => self.amount * STARCH_STIFFNESS * (1.0 - t) * (1.0 - t),
            false => 0.0,
        }
    }
}

/// A lattice mesh over some outlines.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Mesh {
    /// The lattice's top left point.
    origin: Point,
    /// The side of its squares.
    spacing: f64,
    /// Squares across and down.
    columns: usize,
    rows: usize,
    /// For each lattice point, row by row, its number in the mesh, if a
    /// triangle of the mesh has it.
    number: Vec<Option<usize>>,
    /// Each mesh point at rest.
    rest: Vec<Point>,
    /// Each triangle of the lattice, two a square (upper right, then lower
    /// left), as its points' numbers when it is in the mesh.
    triangles: Vec<Option<[usize; 3]>>,
}

impl Mesh {
    /// The mesh over `paths`, or `None` when no triangle is in it.
    pub(crate) fn over(paths: &[&BezPath], spacing: f64, expansion: f64) -> Option<Mesh> {
        let bounds = paths
            .iter()
            .map(|path| path.bounding_box())
            .reduce(|a, b| a.union(b))?;
        if !(bounds.is_finite() && spacing.is_finite() && expansion.is_finite()) {
            return None;
        }
        let reach = bounds.inflate(expansion, expansion);
        // Wider squares while the lattice would hold too many points.
        let mut spacing = spacing.max(1.0);
        let lattice = |spacing: f64| {
            let x0 = libm::floor(reach.x0 / spacing) * spacing;
            let y0 = libm::floor(reach.y0 / spacing) * spacing;
            let columns = (libm::ceil((reach.x1 - x0) / spacing) as usize).max(1);
            let rows = (libm::ceil((reach.y1 - y0) / spacing) as usize).max(1);
            (Point::new(x0, y0), columns, rows)
        };
        let (mut origin, mut columns, mut rows) = lattice(spacing);
        while (columns + 1) * (rows + 1) > MOST_POINTS {
            spacing *= 2.0;
            (origin, columns, rows) = lattice(spacing);
        }
        let inside = Inside::of(paths, origin, spacing, columns, rows, expansion);
        let mut number = vec![None; (columns + 1) * (rows + 1)];
        let mut triangles = vec![None; 2 * columns * rows];
        for row in 0..rows {
            for column in 0..columns {
                for half in 0..2 {
                    let cell = 2 * (row * columns + column) + half;
                    if inside.kept[cell] {
                        let corners = corners(column, row, half, columns);
                        triangles[cell] = Some(corners);
                        for c in corners {
                            number[c] = Some(0);
                        }
                    }
                }
            }
        }
        let mut rest = Vec::new();
        for (k, slot) in number.iter_mut().enumerate() {
            if slot.is_some() {
                *slot = Some(rest.len());
                let (column, row) = (k % (columns + 1), k / (columns + 1));
                rest.push(origin + Vec2::new(column as f64 * spacing, row as f64 * spacing));
            }
        }
        if rest.is_empty() {
            return None;
        }
        let triangles = triangles
            .into_iter()
            .map(|corners| corners.map(|c: [usize; 3]| c.map(|k| number[k].expect("numbered"))))
            .collect();
        Some(Mesh {
            origin,
            spacing,
            columns,
            rows,
            number,
            rest,
            triangles,
        })
    }

    /// How many points it has.
    pub(crate) fn points(&self) -> usize {
        self.rest.len()
    }

    /// Its edges, each once, lower number first, in order.
    fn edges(&self) -> Vec<(usize, usize)> {
        let mut edges: Vec<(usize, usize)> = self
            .triangles
            .iter()
            .flatten()
            .flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)])
            .map(|(a, b)| (a.min(b), a.max(b)))
            .collect();
        edges.sort_unstable();
        edges.dedup();
        edges
    }

    /// The mesh's points bent by `pins` under `starch`.
    pub(crate) fn bend(&self, pins: &[Pin], starch: &[Starch]) -> Vec<Point> {
        let n = self.points();
        let edges: Vec<(usize, usize, f64)> = self
            .edges()
            .into_iter()
            .map(|(a, b)| {
                let middle = self.rest[a].midpoint(self.rest[b]);
                let weight = 1.0 + starch.iter().map(|s| s.stiffens(middle)).sum::<f64>();
                (a, b, weight)
            })
            .collect();
        // Each pin on the triangle it falls in, by its corners' weights.
        let held: Vec<(Pin, [usize; 3], [f64; 3])> = pins
            .iter()
            .filter_map(|pin| {
                let (corners, weights) = self.locate(pin.at)?;
                Some((*pin, corners, clamp(weights)))
            })
            .collect();
        let mut matrix = Banded::new(n, self.columns + 3);
        for k in 0..n {
            matrix.add(k, k, REST_PULL);
        }
        for &(a, b, w) in &edges {
            matrix.add(a, a, w);
            matrix.add(b, b, w);
            matrix.add(a, b, -w);
        }
        for (pin, corners, weights) in &held {
            if !pin.position {
                continue;
            }
            for i in 0..3 {
                for j in 0..3 {
                    if corners[i] <= corners[j] {
                        matrix.add(corners[i], corners[j], PIN_PULL * weights[i] * weights[j]);
                    }
                }
            }
        }
        let Some(factor) = matrix.factor() else {
            return self.rest.clone();
        };
        // Turns held by pins, by point.
        let mut fixed: Vec<Option<[f64; 4]>> = vec![None; n];
        for (pin, corners, _) in &held {
            if pin.bend {
                for c in corners {
                    fixed[*c] = Some(pin.turn);
                }
            }
        }
        let identity = [1.0, 0.0, 0.0, 1.0];
        let mut turns: Vec<[f64; 4]> = fixed.iter().map(|f| f.unwrap_or(identity)).collect();
        let mut bent = self.solve(&factor, &edges, &held, &turns);
        for _ in 0..ROUNDS {
            turns = self.fit_turns(&edges, &bent, &fixed);
            bent = self.solve(&factor, &edges, &held, &turns);
        }
        bent
    }

    /// The points that best keep each edge as its points' turns carry it,
    /// with the pins' pulls and the pull to rest.
    fn solve(
        &self,
        factor: &Banded,
        edges: &[(usize, usize, f64)],
        held: &[(Pin, [usize; 3], [f64; 3])],
        turns: &[[f64; 4]],
    ) -> Vec<Point> {
        let n = self.points();
        let mut x = vec![0.0; n];
        let mut y = vec![0.0; n];
        for k in 0..n {
            x[k] += REST_PULL * self.rest[k].x;
            y[k] += REST_PULL * self.rest[k].y;
        }
        for &(a, b, w) in edges {
            let e = self.rest[a] - self.rest[b];
            let (ta, tb) = (turns[a], turns[b]);
            let m = [0, 1, 2, 3].map(|i| (ta[i] + tb[i]) / 2.0);
            let (ex, ey) = (m[0] * e.x + m[2] * e.y, m[1] * e.x + m[3] * e.y);
            x[a] += w * ex;
            y[a] += w * ey;
            x[b] -= w * ex;
            y[b] -= w * ey;
        }
        for (pin, corners, weights) in held {
            if pin.position {
                for i in 0..3 {
                    x[corners[i]] += PIN_PULL * weights[i] * pin.to.x;
                    y[corners[i]] += PIN_PULL * weights[i] * pin.to.y;
                }
            }
        }
        factor.solve(&mut x);
        factor.solve(&mut y);
        x.into_iter()
            .zip(y)
            .map(|(x, y)| Point::new(x, y))
            .collect()
    }

    /// Each point's turn that best carries its edges at rest onto `bent`,
    /// or the one a pin holds there.
    fn fit_turns(
        &self,
        edges: &[(usize, usize, f64)],
        bent: &[Point],
        fixed: &[Option<[f64; 4]>],
    ) -> Vec<[f64; 4]> {
        // Per point, the sums of `e · e'` and `e × e'` over its edges.
        let mut sums = vec![(0.0, 0.0); self.points()];
        for &(a, b, w) in edges {
            let (e, f) = (self.rest[a] - self.rest[b], bent[a] - bent[b]);
            let (dot, cross) = (w * e.dot(f), w * e.cross(f));
            for k in [a, b] {
                sums[k].0 += dot;
                sums[k].1 += cross;
            }
        }
        sums.iter()
            .zip(fixed)
            .map(|(&(dot, cross), fixed)| {
                fixed.unwrap_or_else(|| {
                    let angle = libm::atan2(cross, dot);
                    let (sin, cos) = (libm::sin(angle), libm::cos(angle));
                    [cos, sin, -sin, cos]
                })
            })
            .collect()
    }

    /// The triangle of the mesh `p` falls in, or the nearest one, as its
    /// corners and `p`'s weights on them (which sum to 1, and are negative
    /// on the far side of a corner outside the triangle).
    pub(crate) fn locate(&self, p: Point) -> Option<([usize; 3], [f64; 3])> {
        let local = (p - self.origin) / self.spacing;
        let column = (libm::floor(local.x) as i64).clamp(0, self.columns as i64 - 1);
        let row = (libm::floor(local.y) as i64).clamp(0, self.rows as i64 - 1);
        let (column, row) = (column as usize, row as usize);
        let fx = local.x - column as f64;
        let fy = local.y - row as f64;
        let own = 2 * (row * self.columns + column) + usize::from(fy > fx);
        let cell = match self.triangles[own] {
            Some(_) => own,
            None => self.nearest(p)?,
        };
        let corners = self.triangles[cell].expect("a triangle of the mesh");
        let [a, b, c] = corners.map(|k| self.rest[k]);
        Some((corners, barycentric(p, a, b, c)))
    }

    /// The triangle of the mesh whose centre is nearest `p`, the first in
    /// order on a tie.
    fn nearest(&self, p: Point) -> Option<usize> {
        self.triangles
            .iter()
            .enumerate()
            .filter_map(|(cell, corners)| {
                let [a, b, c] = corners.as_ref()?.map(|k| self.rest[k]);
                let centre = Point::new((a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0);
                Some((cell, (centre - p).hypot2()))
            })
            .fold(None, |best: Option<(usize, f64)>, (cell, d)| match best {
                Some((_, nearest)) if nearest <= d => best,
                _ => Some((cell, d)),
            })
            .map(|(cell, _)| cell)
    }

    /// Where `p` goes when the mesh is bent to `bent`.
    pub(crate) fn carry(&self, p: Point, bent: &[Point]) -> Point {
        match self.locate(p) {
            None => p,
            Some((corners, [u, v, w])) => {
                let [a, b, c] = corners.map(|k| bent[k].to_vec2());
                (a * u + b * v + c * w).to_point()
            }
        }
    }
}

/// The lattice points of triangle `half` (0 upper right, 1 lower left) of
/// the square at `column`, `row`.
fn corners(column: usize, row: usize, half: usize, columns: usize) -> [usize; 3] {
    let at = |c: usize, r: usize| r * (columns + 1) + c;
    let (tl, tr) = (at(column, row), at(column + 1, row));
    let (bl, br) = (at(column, row + 1), at(column + 1, row + 1));
    match half {
        0 => [tl, tr, br],
        _ => [tl, br, bl],
    }
}

/// `p`'s weights on the corners `a`, `b`, `c`.
fn barycentric(p: Point, a: Point, b: Point, c: Point) -> [f64; 3] {
    let (v0, v1, v2) = (b - a, c - a, p - a);
    let det = v0.cross(v1);
    let v = v2.cross(v1) / det;
    let w = v0.cross(v2) / det;
    [1.0 - v - w, v, w]
}

/// Weights moved onto the triangle: negative ones set to 0, the rest
/// scaled to sum to 1, so a pin off the mesh holds its nearest point.
fn clamp(weights: [f64; 3]) -> [f64; 3] {
    let kept = weights.map(|w| w.max(0.0));
    let sum: f64 = kept.iter().sum();
    match sum > 0.0 {
        true => kept.map(|w| w / sum),
        false => [1.0 / 3.0; 3],
    }
}

/// Which triangles of a lattice are in the mesh.
struct Inside {
    kept: Vec<bool>,
}

impl Inside {
    /// A triangle is kept when its centre is inside a path or within
    /// `expansion` of one. Insides are read a row of centres at a time,
    /// from where the paths cross the row; nearness a segment at a time,
    /// over the centres near it.
    fn of(
        paths: &[&BezPath],
        origin: Point,
        spacing: f64,
        columns: usize,
        rows: usize,
        expansion: f64,
    ) -> Inside {
        let mut kept = vec![false; 2 * columns * rows];
        // The centre of triangle `half` of a square is a third of the way
        // across and down it from one corner: (2/3, 1/3) upper right,
        // (1/3, 2/3) lower left.
        let centre = |column: usize, row: usize, half: usize| {
            let (u, v) = match half {
                0 => (2.0 / 3.0, 1.0 / 3.0),
                _ => (1.0 / 3.0, 2.0 / 3.0),
            };
            origin + Vec2::new((column as f64 + u) * spacing, (row as f64 + v) * spacing)
        };
        let segments: Vec<Vec<PathSeg>> = paths.iter().map(|p| p.segments().collect()).collect();
        for row in 0..rows {
            for half in 0..2 {
                let y = centre(0, row, half).y;
                for path in &segments {
                    let crossings =
                        crossings(path, y, origin.x, origin.x + columns as f64 * spacing);
                    for column in 0..columns {
                        let x = centre(column, row, half).x;
                        let winding: i32 = crossings
                            .iter()
                            .filter(|(at, _)| *at > x)
                            .map(|(_, up)| *up)
                            .sum();
                        if winding != 0 {
                            kept[2 * (row * columns + column) + half] = true;
                        }
                    }
                }
            }
        }
        if expansion > 0.0 {
            for seg in segments.iter().flatten() {
                let near = seg
                    .bounding_box()
                    .inflate(expansion + spacing, expansion + spacing);
                let from = |v: f64, n: usize| {
                    (libm::floor(v / spacing).max(0.0) as usize).min(n.saturating_sub(1))
                };
                let (c0, c1) = (
                    from(near.x0 - origin.x, columns),
                    from(near.x1 - origin.x, columns),
                );
                let (r0, r1) = (
                    from(near.y0 - origin.y, rows),
                    from(near.y1 - origin.y, rows),
                );
                for row in r0..=r1 {
                    for column in c0..=c1 {
                        for half in 0..2 {
                            let cell = 2 * (row * columns + column) + half;
                            if !kept[cell]
                                && seg.nearest(centre(column, row, half), 1e-6).distance_sq
                                    <= expansion * expansion
                            {
                                kept[cell] = true;
                            }
                        }
                    }
                }
            }
        }
        Inside { kept }
    }
}

/// Where `path`, closed, crosses the line at height `y` between `x0` and
/// `x1`, and whether downwards (+1) or upwards (-1), in order along it.
fn crossings(path: &[PathSeg], y: f64, x0: f64, x1: f64) -> Vec<(f64, i32)> {
    let line = Line::new((x0 - 1.0, y), (x1 + 1.0, y));
    let mut found = Vec::new();
    let mut each = |seg: PathSeg| {
        for hit in seg.intersect_line(line) {
            let t = hit.segment_t;
            // An end shared by two segments counts once, at the start of
            // the later.
            if t >= 1.0 {
                continue;
            }
            // Which way the path runs there, from a step either side.
            let ahead = seg.eval((t + 1e-6).min(1.0)) - seg.eval((t - 1e-6).max(0.0));
            if ahead.y != 0.0 {
                found.push((line.eval(hit.line_t).x, if ahead.y > 0.0 { 1 } else { -1 }));
            }
        }
    };
    let mut start: Option<Point> = None;
    let mut last: Option<Point> = None;
    for seg in path {
        let (s, e) = (seg.start(), seg.end());
        if last.is_some_and(|l| l != s) {
            // A new subpath: close the one before.
            if let (Some(a), Some(b)) = (last, start)
                && a != b
            {
                each(PathSeg::Line(Line::new(a, b)));
            }
            start = Some(s);
        }
        start.get_or_insert(s);
        each(*seg);
        last = Some(e);
    }
    if let (Some(a), Some(b)) = (last, start)
        && a != b
    {
        each(PathSeg::Line(Line::new(a, b)));
    }
    found
}

/// `path` carried by the bent mesh: each segment cut into pieces no longer
/// than the mesh's spacing, and every point moved with its triangle.
fn carry(path: &BezPath, mesh: &Mesh, bent: &[Point]) -> BezPath {
    let to = |p: Point| mesh.carry(p, bent);
    let mut out = BezPath::new();
    let mut at = Point::ZERO;
    let mut start = Point::ZERO;
    for el in path.elements() {
        let seg = match *el {
            PathEl::MoveTo(p) => {
                out.move_to(to(p));
                (at, start) = (p, p);
                continue;
            }
            PathEl::ClosePath => {
                if at != start {
                    out.line_to(to(start));
                }
                out.close_path();
                at = start;
                continue;
            }
            PathEl::LineTo(p) => PathSeg::Line(Line::new(at, p)),
            PathEl::QuadTo(c, p) => PathSeg::Quad(kurbo::QuadBez::new(at, c, p)),
            PathEl::CurveTo(c1, c2, p) => PathSeg::Cubic(kurbo::CubicBez::new(at, c1, c2, p)),
        };
        let length = seg.arclen(1e-3);
        let pieces = (libm::ceil(length / mesh.spacing) as usize).clamp(1, 4096);
        for k in 0..pieces {
            let piece = seg.subsegment(k as f64 / pieces as f64..(k + 1) as f64 / pieces as f64);
            match piece {
                PathSeg::Line(l) => out.line_to(to(l.p1)),
                PathSeg::Quad(q) => out.quad_to(to(q.p1), to(q.p2)),
                PathSeg::Cubic(c) => out.curve_to(to(c.p1), to(c.p2), to(c.p3)),
            }
        }
        at = seg.end();
    }
    out
}

/// A symmetric banded matrix, its upper band kept row by row, and its
/// Cholesky factor once [`Banded::factor`] has run.
#[derive(Debug, Clone)]
struct Banded {
    n: usize,
    /// How many entries right of the diagonal a row keeps.
    band: usize,
    /// Row `i`'s entries `(i, i..=i + band)`.
    values: Vec<f64>,
}

impl Banded {
    fn new(n: usize, band: usize) -> Banded {
        Banded {
            n,
            band,
            values: vec![0.0; n * (band + 1)],
        }
    }

    /// Adds `v` at `(i, j)` and `(j, i)`, `i <= j`, which lie in the band.
    fn add(&mut self, i: usize, j: usize, v: f64) {
        let (i, j) = (i.min(j), i.max(j));
        debug_assert!(
            j - i <= self.band,
            "{i} {j} outside a band of {}",
            self.band
        );
        self.values[i * (self.band + 1) + (j - i)] += v;
    }

    fn at(&self, i: usize, j: usize) -> f64 {
        self.values[i * (self.band + 1) + (j - i)]
    }

    /// Its Cholesky factor `Uᵀ U`, `U` upper, kept in place; `None` when it
    /// is not positive definite.
    fn factor(mut self) -> Option<Banded> {
        let (n, band) = (self.n, self.band);
        for i in 0..n {
            let mut d = self.at(i, i);
            for k in i.saturating_sub(band)..i {
                let u = self.at(k, i);
                d -= u * u;
            }
            if d.is_nan() || d <= 0.0 {
                return None;
            }
            let d = libm::sqrt(d);
            self.values[i * (band + 1)] = d;
            for j in i + 1..(i + band + 1).min(n) {
                let mut s = self.at(i, j);
                for k in j.saturating_sub(band)..i {
                    s -= self.at(k, i) * self.at(k, j);
                }
                self.values[i * (band + 1) + (j - i)] = s / d;
            }
        }
        Some(self)
    }

    /// Solves `Uᵀ U x = b` in place, `b` given in `x`.
    fn solve(&self, x: &mut [f64]) {
        let (n, band) = (self.n, self.band);
        for i in 0..n {
            let mut s = x[i];
            let from = i.saturating_sub(band);
            for (k, xk) in x[from..i].iter().enumerate() {
                s -= self.at(from + k, i) * xk;
            }
            x[i] = s / self.at(i, i);
        }
        for i in (0..n).rev() {
            let mut s = x[i];
            let to = (i + band + 1).min(n);
            for (j, xj) in x[i + 1..to].iter().enumerate() {
                s -= self.at(i, i + 1 + j) * xj;
            }
            x[i] = s / self.at(i, i);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/puppet.rs"]
mod tests;
