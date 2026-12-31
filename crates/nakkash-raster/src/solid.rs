//! Solids ([D161]): a 3D layer's outline pushed back into a slab with
//! walls, its front edge bevelled, drawn per px of the canvas from the ray
//! the camera casts through it.
//!
//! - **The outline** is what the layer's drawing fills and strokes, in its
//!   own coordinates: each filled outline with its fill rule, each stroke's
//!   outline by the non-zero rule, inside wherever any is
//!   ([`outline`]). Curves are cut into straight pieces within a tolerance
//!   from how densely the canvas sees them, and each piece keeps the
//!   curve's normal at its ends, so a wall px takes the normal the curve
//!   has there and a round outline gives a smooth wall, not facets.
//! - **The slab.** In the layer's own space the solid is the outline swept
//!   from depth 0 (the front, the layer's own plane) to `extrude` along its
//!   Z axis, away from a camera that sees its front. A ray enters it
//!   through a cap where it crosses the cap's plane inside the outline, or
//!   through a wall where its track across the layer's plane crosses the
//!   outline into it ([`Caster::cast`]): exact, with no tessellation.
//! - **The bevel.** With `bevel` above 0 the front edge is cut back by a
//!   profile of [`PROFILES`]: the solid is where a distance in the plane
//!   of the outline's signed distance `s` and the depth `z` is below 0, a
//!   bound that never overshoots, so a ray that reaches the bevel's zone is
//!   marched to the surface by it ([`Caster::traced`]). Its normal is the
//!   profile's slope carried along the outline's normal.
//! - **What it shows.** The caps are the layer's drawing, drawn once on a
//!   buffer as a plane's is and laid through the cap's map as a plane is,
//!   lit by the cap's normal; the front is cut to the bevel's inset, the
//!   back mixed with `side`. A wall or bevel px takes the drawing's colour
//!   at the outline just inside it, with `side` laid over by its alpha,
//!   shaded on its own normal by [`shade::shade`]. Where the face a px
//!   shows changes inside it (an outline's edge, a bevel's, the slab's
//!   silhouette), it is the mean of [`SUBSAMPLES`] × [`SUBSAMPLES`]
//!   points, as crossing planes are ([D131]).
//!
//! [D131]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D131-planes-that-cross-are-resolved-px-by-px.md
//! [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md

use std::f64::consts::FRAC_1_SQRT_2;

use vello_cpu::kurbo::{
    self, Affine, BezPath, CubicBez, ParamCurve, ParamCurveDeriv, PathEl, Point, Rect,
};

use crate::cells::Cells;
use crate::homography::Homography;
use crate::list::Node;
use crate::pixels::{Pixel, Pixels};
use crate::projected::{self, Buffer, Plan};
use crate::shade::{self, Lighting, Vec3, length};
use crate::style::{DrawStyle, FillRule};

/// Points across each side of a px where the face it shows changes.
pub(crate) const SUBSAMPLES: usize = crate::crossing::SUBSAMPLES;

/// How far a straight piece of a cut curve strays from it at most, in px
/// of the buffer the cap is drawn on.
pub(crate) const CHORD: f64 = 0.125;

/// The most pieces one curve is cut into.
const MOST_PIECES: usize = 256;

/// The most steps a ray is marched through a bevel's zone.
const MARCH: usize = 64;

/// How close a marched ray comes to the bevel to have met it, as a share
/// of a canvas px there.
const MET: f64 = 0.01;

/// How near to an end of a piece of an outline, as a share of it, what meets
/// it there meets its end.
const WHERE: f64 = 1e-9;

/// How many times as far as its sides the point of a widened corner may be
/// before it is cut off.
pub(crate) const MITER: f64 = 4.0;

/// How many times as far as its sides a widened corner is looked for: past
/// its point by one.
const REACH: f64 = MITER + 1.0;

/// Coverage at which a cap's laid px counts as whole.
const WHOLE: f32 = 0.999;

/// How far inside the outline a wall's colour is read, in px of the cap's
/// buffer: past the edge's own smoothing.
pub(crate) const INWARD: f64 = 1.5;

/// A solid as the display list holds it, beside the projection of its
/// front ([`crate::Projection::solid`]): how a canvas px is cast into the
/// layer's own space, how deep it is pushed back and how its front edge is
/// bevelled. Its outline is what the layer's children draw.
#[derive(Debug, Clone, PartialEq)]
pub struct SolidDraw {
    /// From the camera's space, whose origin is the camera, X right, Y
    /// down and Z the way it looks, to the layer's own space: a 4 × 4
    /// matrix by columns.
    pub from_camera: [[f64; 4]; 4],
    /// The camera's zoom.
    pub zoom: f64,
    /// Where the camera's axis meets the canvas.
    pub centre: [f64; 2],
    /// From the coordinates the layer's projection lands in (its parent's)
    /// to the canvas the camera sees: none for a layer of that canvas, the
    /// way back from a collapsed composition's group for one of it.
    pub from_parent: Affine,
    /// The back cap's map, from the layer's own coordinates at depth
    /// `extrude` to its parent's, as [`crate::Projection::matrix`] maps
    /// the front.
    pub back: Homography,
    /// How deep the outline is pushed back, in px of the layer's space;
    /// above 0.
    pub extrude: f64,
    /// How far in from the outline the front edge is bevelled, in px.
    pub bevel: f64,
    /// How far out from the outline the walls stand, the bevel going on to
    /// them past it, in px: the front keeps the outline, and its corners
    /// stay sharp on the way.
    pub bevel_out: f64,
    /// How far back into its depth the bevel goes, in px, within `extrude`.
    pub bevel_depth: f64,
    /// How far forward from the back the back edge is bevelled, as far
    /// across as the front's, in px, within `extrude`; 0 for a sharp one.
    pub bevel_back: f64,
    /// The bevel's profile: a row of [`PROFILES`].
    pub profile: usize,
    /// The colour of the walls and back, straight RGBA from 0 to 1, laid
    /// by its alpha over the colour the front shows at the edge.
    pub side: [f64; 4],
    /// The colour of the highlights there, laid by its alpha over the
    /// front's.
    pub side_specular: [f64; 4],
    /// How tight they are; 0 is as tight as on the front.
    pub side_shininess: f64,
    /// How far in front of the camera it starts to show, in px along the
    /// way it looks: cut there, it shows its inside.
    pub near: f64,
}

/// One profile a bevel follows from the front face to the wall: the
/// distance of a point `s` from the outline (below 0 inside) and `z` deep
/// from the front, of a bevel `b` px, with its slope along `s` and `z`.
pub struct Profile {
    /// The name scenes write as the value of `bevel-shape`.
    pub name: &'static str,
    /// The distance and its slope.
    pub corner: fn(s: f64, z: f64, b: f64) -> (f64, [f64; 2]),
}

/// Every bevel profile, in the order of the scene format's
/// `BEVEL_SHAPES`.
pub static PROFILES: [Profile; 2] = [
    Profile {
        name: "round",
        corner: round,
    },
    Profile {
        name: "flat",
        corner: flat,
    },
];

/// The row of [`PROFILES`] called `name`.
pub fn profile_index(name: &str) -> Option<usize> {
    PROFILES.iter().position(|p| p.name == name)
}

/// The front edge rounded by a quarter circle of radius `b`: the distance
/// to a box's corner rounded by `b`, exact.
fn round(s: f64, z: f64, b: f64) -> (f64, [f64; 2]) {
    let q = [s + b, b - z];
    if q[0] > 0.0 && q[1] > 0.0 {
        let l = q[0].hypot(q[1]);
        return (l - b, [q[0] / l, -q[1] / l]);
    }
    match q[0] >= q[1] {
        true => (s, [1.0, 0.0]),
        false => (-z, [0.0, -1.0]),
    }
}

/// The front edge cut off by one band at 45°, `b` in and `b` deep: the
/// greatest of the distances to the front, the wall and the band's plane,
/// a bound that is exact on the faces.
fn flat(s: f64, z: f64, b: f64) -> (f64, [f64; 2]) {
    let band = (s - z + b) * FRAC_1_SQRT_2;
    [
        (s, [1.0, 0.0]),
        (-z, [0.0, -1.0]),
        (band, [FRAC_1_SQRT_2, -FRAC_1_SQRT_2]),
    ]
    .into_iter()
    .fold((f64::NEG_INFINITY, [0.0; 2]), |a, b| match b.0 > a.0 {
        true => b,
        false => a,
    })
}

/// A straight piece of the outline, with the outline's normals at its ends
/// (to the right of its way, of unit length).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Edge {
    a: [f64; 2],
    b: [f64; 2],
    na: [f64; 2],
    nb: [f64; 2],
}

/// One filled outline of the drawing, cut into pieces, with its fill rule.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Region {
    rule: FillRule,
    edges: Vec<Edge>,
}

/// The outline of what `nodes` fill and stroke, in the coordinates
/// `transform` maps theirs to, curves cut within `tolerance` there.
pub(crate) fn outline(nodes: &[Node], transform: Affine, tolerance: f64) -> Vec<Region> {
    let mut regions = Vec::new();
    for node in nodes {
        match node {
            Node::Path(draw) => {
                let (path, rule) = match &draw.style {
                    DrawStyle::Fill(rule) => (draw.path.clone(), *rule),
                    // A dash pattern finer than the outline is cut to is
                    // its solid stroke there, or nothing when its dashes
                    // cover none of it (D188).
                    DrawStyle::Stroke(stroke) => (
                        kurbo::stroke(
                            draw.path.iter(),
                            &match stroke.seen_solid(2.0 * CHORD / tolerance) {
                                Some((_, cover)) if cover <= 0.0 => continue,
                                Some((solid, _)) => solid.to_vello(),
                                None => stroke.to_vello(),
                            },
                            &kurbo::StrokeOpts::default(),
                            tolerance.max(1e-3),
                        ),
                        FillRule::NonZero,
                    ),
                };
                let edges = pieces(&(transform * path), tolerance);
                if !edges.is_empty() {
                    regions.push(Region { rule, edges });
                }
            }
            Node::Layer(layer) => {
                regions.extend(outline(
                    &layer.children,
                    transform * layer.transform,
                    tolerance,
                ));
            }
            Node::Glyphs(draw) => {
                // A font that draws its glyphs in colours has no outline.
                for path in crate::glyph::outlines(draw).unwrap_or_default() {
                    let stroke = match &draw.style {
                        DrawStyle::Fill(_) => None,
                        DrawStyle::Stroke(stroke) => Some(stroke.to_vello()),
                    };
                    let path = match stroke {
                        None => path,
                        Some(stroke) => kurbo::stroke(
                            path.iter(),
                            &stroke,
                            &kurbo::StrokeOpts::default(),
                            tolerance.max(1e-3),
                        ),
                    };
                    let edges = pieces(&(transform * path), tolerance);
                    if !edges.is_empty() {
                        let rule = FillRule::NonZero;
                        regions.push(Region { rule, edges });
                    }
                }
            }
            Node::Image(_) | Node::Sphere(_) => {}
        }
    }
    regions
}

/// `path` cut into straight pieces within `tolerance`, every subpath
/// closed as a fill closes it.
fn pieces(path: &BezPath, tolerance: f64) -> Vec<Edge> {
    let mut edges = Vec::new();
    let (mut start, mut at) = (Point::ZERO, Point::ZERO);
    let line = |edges: &mut Vec<Edge>, a: Point, b: Point| {
        let n = right(b - a);
        if let Some(n) = n {
            edges.push(Edge {
                a: [a.x, a.y],
                b: [b.x, b.y],
                na: n,
                nb: n,
            });
        }
    };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                line(&mut edges, at, start);
                (start, at) = (p, p);
            }
            PathEl::LineTo(p) => {
                line(&mut edges, at, p);
                at = p;
            }
            PathEl::QuadTo(p1, p2) => {
                let quad = kurbo::QuadBez::new(at, p1, p2);
                curve(&mut edges, quad.raise(), tolerance);
                at = p2;
            }
            PathEl::CurveTo(p1, p2, p3) => {
                curve(&mut edges, CubicBez::new(at, p1, p2, p3), tolerance);
                at = p3;
            }
            PathEl::ClosePath => {
                line(&mut edges, at, start);
                at = start;
            }
        }
    }
    line(&mut edges, at, start);
    edges
}

/// `c` cut into even pieces, as few as keep each within `tolerance` of it:
/// a piece of parameter `h` strays at most `M·h²/8`, with `M` the bound of
/// its second derivative.
fn curve(edges: &mut Vec<Edge>, c: CubicBez, tolerance: f64) {
    let second =
        |a: Point, b: Point, c: Point| (a.to_vec2() - 2.0 * b.to_vec2() + c.to_vec2()).hypot();
    let most = 6.0 * second(c.p0, c.p1, c.p2).max(second(c.p1, c.p2, c.p3));
    let n = (most / (8.0 * tolerance.max(1e-9))).sqrt().ceil();
    let n = (n as usize).clamp(1, MOST_PIECES);
    let deriv = c.deriv();
    let chord = c.p3 - c.p0;
    let normal = |t: f64| right(deriv.eval(t).to_vec2()).or_else(|| right(chord));
    for i in 0..n {
        let (t0, t1) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
        let (a, b) = (c.eval(t0), c.eval(t1));
        let Some(flat) = right(b - a) else {
            continue;
        };
        edges.push(Edge {
            a: [a.x, a.y],
            b: [b.x, b.y],
            na: normal(t0).unwrap_or(flat),
            nb: normal(t1).unwrap_or(flat),
        });
    }
}

/// The way along `edge`, of unit length.
fn way(edge: &Edge) -> [f64; 2] {
    let v = [edge.b[0] - edge.a[0], edge.b[1] - edge.a[1]];
    let l = v[0].hypot(v[1]);
    v.map(|side| side / l)
}

/// The unit normal to the right of `v`; `None` for no length.
fn right(v: kurbo::Vec2) -> Option<[f64; 2]> {
    let l = v.hypot();
    (l > 1e-12 && l.is_finite()).then(|| [v.y / l, -v.x / l])
}

/// How often `e` winds round `p`, as one piece of an outline.
fn winds(e: &Edge, p: [f64; 2]) -> i32 {
    let (a, b) = (e.a, e.b);
    if (a[1] <= p[1]) == (b[1] <= p[1]) {
        return 0;
    }
    let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
    match (x > p[0], b[1] > a[1]) {
        (false, _) => 0,
        (true, true) => 1,
        (true, false) => -1,
    }
}

/// The box of `e`.
fn boxed(e: &Edge) -> Rect {
    Rect::from_points((e.a[0], e.a[1]), (e.b[0], e.b[1]))
}

/// Which face of a solid a ray meets first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Face {
    /// The flat of the front cap, the layer's own plane.
    Front,
    /// The flat of the back cap.
    Back,
    /// A wall or the bevel.
    Side,
}

/// Where a ray meets a solid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hit {
    /// Which face.
    pub(crate) face: Face,
    /// How far along the ray: its depth in front of the camera.
    pub(crate) depth: f64,
    /// The point, in the layer's own space.
    pub(crate) point: Vec3,
    /// The outward normal there, in the layer's own space.
    pub(crate) normal: Vec3,
    /// It is met from within, through an open cap.
    pub(crate) within: bool,
}

/// What an outline holds: the union of what is filled.
#[derive(Debug, Clone, PartialEq)]
struct Outline {
    regions: Vec<Region>,
    /// Which region each piece of all of them is of, and its place there,
    /// by how high it is.
    pieces: Vec<(u32, u32)>,
    rows: Cells,
    /// The pieces of the outlines that bound the union, inside on one side
    /// and outside on the other: an outline within another bounds nothing.
    boundary: Vec<Edge>,
    /// Those by where they are.
    cells: Cells,
}

/// The walls as they are met from inside: every piece of every outline, those
/// within another or within its own bends too, moved out as far as the walls
/// stand.
#[derive(Debug, Clone, PartialEq)]
struct Lining {
    /// Its pieces, their normals outward.
    pieces: Vec<Edge>,
    /// Those by where they are.
    cells: Cells,
}

impl Lining {
    /// That of `outline`, moved `out` px: each point as far as keeps both of
    /// its sides that far out. Where that turns a short side round, those
    /// beside it cross and go on past each other.
    fn of(outline: &Outline, tolerance: f64, out: f64) -> Lining {
        let mut pieces = Vec::new();
        for region in &outline.regions {
            let edges = &region.edges;
            // The outlines of one region wind alike, so all have their out
            // where most of what bounds the union has it.
            let most: f64 = edges.iter().filter_map(|e| outline.out(e, tolerance)).sum();
            let side = if most < 0.0 { -1.0 } else { 1.0 };
            // Where each outline of it starts.
            let mut start = 0;
            while start < edges.len() {
                let joined = |k: usize| edges.get(k + 1).is_some_and(|e| e.a == edges[k].b);
                let mut last = start;
                while edges[last].b != edges[start].a && joined(last) {
                    last += 1;
                }
                let run = &edges[start..=last];
                let closed = run[run.len() - 1].b == run[0].a;
                let moved = |at: [f64; 2], one: [f64; 2], other: [f64; 2]| {
                    let half = 1.0 + one[0] * other[0] + one[1] * other[1];
                    let far = side * out / half.max(2.0 / (MITER * MITER));
                    [
                        at[0] + (one[0] + other[0]) * far,
                        at[1] + (one[1] + other[1]) * far,
                    ]
                };
                for (k, e) in run.iter().enumerate() {
                    let before = match k {
                        0 if closed => run[run.len() - 1].nb,
                        0 => e.na,
                        _ => run[k - 1].nb,
                    };
                    let after = match run.get(k + 1) {
                        Some(next) => next.na,
                        None if closed => run[0].na,
                        None => e.nb,
                    };
                    pieces.push(Edge {
                        a: moved(e.a, before, e.na),
                        b: moved(e.b, e.nb, after),
                        na: e.na.map(|n| n * side),
                        nb: e.nb.map(|n| n * side),
                    });
                }
                start = last + 1;
            }
        }
        let boxes: Vec<Rect> = pieces.iter().map(boxed).collect();
        let cells = Cells::of(&boxes, false);
        Lining { pieces, cells }
    }
}

/// A corner an outline sticks out with: where it is, and the outward
/// normals and the ways along the outline of the pieces before and after.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Corner {
    at: [f64; 2],
    before: ([f64; 2], [f64; 2]),
    after: ([f64; 2], [f64; 2]),
}

/// The outline of a drawing whose walls stand out from it.
#[derive(Debug, Clone, PartialEq)]
struct Drawn {
    outline: Outline,
    corners: Vec<Corner>,
    /// Those by where their points widened by `out` may reach.
    reach: Cells,
    out: f64,
}

/// A solid with its outline, ready to cast rays at.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Caster {
    /// Its `bevel` all the way from the front's edge to the walls.
    draw: SolidDraw,
    /// The outline of its walls.
    walls: Outline,
    /// They as they are met from inside.
    lining: Lining,
    /// The drawing's own, where the walls stand out from it.
    drawn: Option<Drawn>,
    /// Its drawing is clear, so its caps are open and what shows through
    /// them is the inside of its walls.
    open: bool,
    /// The box of the outline, in the layer's own coordinates.
    bounds: Rect,
    /// From the painter's grid to the canvas the camera sees.
    to_view: Affine,
}

impl Outline {
    /// The outline of what `regions` fill, cut to `tolerance`.
    fn of(regions: Vec<Region>, tolerance: f64) -> Outline {
        let pieces: Vec<(u32, u32)> = regions
            .iter()
            .enumerate()
            .flat_map(|(r, region)| (0..region.edges.len()).map(move |e| (r as u32, e as u32)))
            .collect();
        let boxes: Vec<Rect> = regions.iter().flat_map(|r| &r.edges).map(boxed).collect();
        let mut outline = Outline {
            regions,
            pieces,
            rows: Cells::of(&boxes, true),
            boundary: Vec::new(),
            cells: Cells::of(&[], false),
        };
        // A piece may bound the union on one side of where another crosses it
        // and lie within it on the other, so it is cut there first.
        let all: Vec<Edge> = outline
            .regions
            .iter()
            .flat_map(|r| &r.edges)
            .copied()
            .collect();
        let boxes: Vec<Rect> = all.iter().map(boxed).collect();
        let cells = Cells::of(&boxes, false);
        let mut met = Vec::new();
        for edge in &all {
            cells.along(edge.a, edge.b, &mut met);
            let mut cuts: Vec<f64> = met
                .iter()
                .filter_map(|&k| crossing(edge.a, edge.b, &all[k as usize]))
                .map(|(s, _)| s)
                .filter(|s| (WHERE..=1.0 - WHERE).contains(s))
                .chain([1.0])
                .collect();
            cuts.sort_by(f64::total_cmp);
            cuts.dedup_by(|a, b| *a - *b < WHERE);
            let mut from = 0.0;
            for to in cuts {
                let part = part(edge, from, to);
                if outline.out(&part, tolerance).is_some() {
                    outline.boundary.push(part);
                }
                from = to;
            }
        }
        outline.sort();
        outline
    }

    /// Sorts the pieces of its boundary by where they are.
    fn sort(&mut self) {
        let boxes: Vec<Rect> = self.boundary.iter().map(boxed).collect();
        self.cells = Cells::of(&boxes, false);
    }

    /// Whether what lies along the normal of `e` is outside it, 1, or what
    /// lies the other way, -1; `None` where both are or neither is.
    fn out(&self, e: &Edge, tolerance: f64) -> Option<f64> {
        // Probed a hundredth of the tolerance off the piece's middle.
        let off = tolerance.max(1e-9) * 0.01;
        let mid = [(e.a[0] + e.b[0]) / 2.0, (e.a[1] + e.b[1]) / 2.0];
        let n = lerp_normal(e, 0.5);
        let probe = |k: f64| [mid[0] + n[0] * k, mid[1] + n[1] * k];
        let ahead = self.inside(probe(off));
        (ahead != self.inside(probe(-off))).then_some(if ahead { -1.0 } else { 1.0 })
    }

    /// Whether `p` is inside the outline.
    fn inside(&self, p: [f64; 2]) -> bool {
        // The pieces of one region follow one another.
        let filled = |region: u32, winds: i32| match self.regions[region as usize].rule {
            FillRule::NonZero => winds != 0,
            FillRule::EvenOdd => winds % 2 != 0,
        };
        let mut now: Option<(u32, i32)> = None;
        for &k in self.rows.at(p) {
            let (region, piece) = self.pieces[k as usize];
            let winds = winds(&self.regions[region as usize].edges[piece as usize], p);
            now = match now {
                Some((same, sum)) if same == region => Some((same, sum + winds)),
                Some((before, sum)) if filled(before, sum) => return true,
                _ => Some((region, winds)),
            };
        }
        now.is_some_and(|(region, winds)| filled(region, winds))
    }

    /// The signed distance of `p` from the outline, below 0 inside, and
    /// the outline's outward normal nearest it: the curve's own where the
    /// nearest point is inside a piece, else the way from the corner.
    fn distance(&self, p: [f64; 2]) -> (f64, [f64; 2]) {
        let mut best = (f64::INFINITY, [0.0; 2], [0.0; 2]);
        let mut which = usize::MAX;
        self.cells.around(p, |k| {
            let e = &self.boundary[k];
            let ab = [e.b[0] - e.a[0], e.b[1] - e.a[1]];
            let ap = [p[0] - e.a[0], p[1] - e.a[1]];
            let u =
                ((ap[0] * ab[0] + ap[1] * ab[1]) / (ab[0] * ab[0] + ab[1] * ab[1])).clamp(0.0, 1.0);
            let q = [e.a[0] + u * ab[0], e.a[1] + u * ab[1]];
            let d = (p[0] - q[0]).hypot(p[1] - q[1]);
            // Of two as near the first.
            if d < best.0 || (d == best.0 && k < which) {
                let n = match u > 0.0 && u < 1.0 {
                    true => lerp_normal(e, u),
                    false => [0.0; 2],
                };
                (best, which) = ((d, q, n), k);
            }
            best.0
        });
        let (d, q, curve) = best;
        let inside = self.inside(p);
        let away = [p[0] - q[0], p[1] - q[1]];
        let sign = if inside { -1.0 } else { 1.0 };
        let geometric = match d > 1e-9 {
            true => Some([sign * away[0] / d, sign * away[1] / d]),
            false => None,
        };
        let normal = match (geometric, curve == [0.0; 2]) {
            (Some(g), true) => g,
            (Some(g), false) => match curve[0] * g[0] + curve[1] * g[1] < 0.0 {
                true => [-curve[0], -curve[1]],
                false => curve,
            },
            (None, _) => {
                let probe = [q[0] + curve[0] * 1e-6, q[1] + curve[1] * 1e-6];
                match self.inside(probe) {
                    true => [-curve[0], -curve[1]],
                    false => curve,
                }
            }
        };
        (sign * d, normal)
    }
}

impl Drawn {
    /// `outline` with every piece that bounds it turned so its normal is
    /// the way out, and the corners it sticks out with.
    fn of(mut outline: Outline, out: f64) -> Drawn {
        let turned: Vec<Edge> = outline
            .boundary
            .iter()
            .map(|e| {
                let n = lerp_normal(e, 0.5);
                let mid = [(e.a[0] + e.b[0]) / 2.0, (e.a[1] + e.b[1]) / 2.0];
                let off = 1e-3 * (e.b[0] - e.a[0]).hypot(e.b[1] - e.a[1]);
                match outline.inside([mid[0] + n[0] * off, mid[1] + n[1] * off]) {
                    true => Edge {
                        a: e.b,
                        b: e.a,
                        na: e.nb.map(|v| -v),
                        nb: e.na.map(|v| -v),
                    },
                    false => *e,
                }
            })
            .collect();
        outline.boundary = turned;
        outline.sort();
        let mut starts: Vec<&Edge> = outline.boundary.iter().collect();
        let order =
            |a: &[f64; 2], b: &[f64; 2]| a[0].total_cmp(&b[0]).then_with(|| a[1].total_cmp(&b[1]));
        starts.sort_by(|a, b| order(&a.a, &b.a));
        let mut corners = Vec::new();
        for before in &outline.boundary {
            let first = starts.partition_point(|e| order(&e.a, &before.b).is_lt());
            let same = starts[first..].iter().take_while(|e| e.a == before.b);
            for after in same {
                let (ways, normals) = ([before, *after].map(way), [before.nb, after.na]);
                // The way out is to the right: it sticks out where it turns
                // to the left.
                if ways[0][0] * ways[1][1] - ways[0][1] * ways[1][0] > 0.0 {
                    corners.push(Corner {
                        at: before.b,
                        before: (normals[0], ways[0]),
                        after: (normals[1], ways[1]),
                    });
                }
            }
        }
        let far = REACH * out;
        let boxes: Vec<Rect> = corners
            .iter()
            .map(|corner| {
                let [x, y] = corner.at;
                Rect::new(x - far, y - far, x + far, y + far)
            })
            .collect();
        let reach = Cells::of(&boxes, false);
        Drawn {
            outline,
            corners,
            reach,
            out,
        }
    }

    /// How far `p` is out from the outline, below 0 inside, and the way
    /// that grows: past a corner that sticks out it counts from the lines
    /// of its two sides, so what is as far out all round has corners as
    /// sharp.
    fn around(&self, p: [f64; 2]) -> (f64, [f64; 2]) {
        let nearest = self.outline.distance(p);
        if nearest.0 <= 0.0 {
            return nearest;
        }
        // Far out only how far it is at the least is asked for: the point
        // of a corner may have come as near.
        let far = REACH * self.out;
        if nearest.0 > far {
            return (nearest.0 - MITER * self.out + self.out, nearest.1);
        }
        let mut best = nearest;
        for &k in self.reach.at(p) {
            let corner = &self.corners[k as usize];
            let along = |v: [f64; 2]| v[0] * (p[0] - corner.at[0]) + v[1] * (p[1] - corner.at[1]);
            let ((n0, w0), (n1, w1)) = (corner.before, corner.after);
            if along(w0) >= 0.0 && along(w1) <= 0.0 {
                let (d0, d1) = (along(n0), along(n1));
                let (d, n) = if d0 >= d1 { (d0, n0) } else { (d1, n1) };
                if (0.0..best.0).contains(&d) {
                    best = (d, n);
                }
            }
        }
        best
    }

    /// What it fills with all that is within its `out` of it.
    fn widened(&self, tolerance: f64) -> Vec<Region> {
        let stroke = kurbo::Stroke::new(2.0 * self.out)
            .with_join(kurbo::Join::Miter)
            .with_miter_limit(MITER);
        let options = kurbo::StrokeOpts::default();
        let mut regions = self.outline.regions.clone();
        for region in &self.outline.regions {
            let mut path = BezPath::new();
            let mut at = None;
            let mut start = [0.0; 2];
            for e in &region.edges {
                if at != Some(e.a) {
                    path.move_to((e.a[0], e.a[1]));
                    start = e.a;
                }
                match e.b == start {
                    true => path.close_path(),
                    false => path.line_to((e.b[0], e.b[1])),
                }
                at = (e.b != start).then_some(e.b);
            }
            let wide = kurbo::stroke(path.iter(), &stroke, &options, tolerance.max(1e-3));
            let edges = pieces(&wide, tolerance);
            if !edges.is_empty() {
                let rule = FillRule::NonZero;
                regions.push(Region { rule, edges });
            }
        }
        regions
    }
}

impl Caster {
    /// `draw` with the outline of `children`, the layer's drawing, cut to
    /// `tolerance` in its own coordinates; cast from a grid `to_view` maps
    /// to the camera's canvas. `None` when nothing is drawn.
    pub(crate) fn new(
        draw: SolidDraw,
        children: &[Node],
        tolerance: f64,
        to_view: Affine,
    ) -> Option<Caster> {
        let regions = outline(children, Affine::IDENTITY, tolerance);
        let has_bevel = draw.bevel_depth > 0.0;
        let out = match has_bevel {
            true => draw.bevel_out.max(0.0),
            false => 0.0,
        };
        let (walls, drawn) = match out > 0.0 {
            true => {
                let drawn = Drawn::of(Outline::of(regions, tolerance), out);
                let walls = Outline::of(drawn.widened(tolerance), tolerance);
                (walls, Some(drawn))
            }
            false => (Outline::of(regions, tolerance), None),
        };
        let lining = match &drawn {
            Some(drawn) => Lining::of(&drawn.outline, tolerance, out),
            None => Lining::of(&walls, tolerance, 0.0),
        };
        let bounds = walls
            .regions
            .iter()
            .flat_map(|r| &r.edges)
            .map(|e| Rect::from_points((e.a[0], e.a[1]), (e.b[0], e.b[1])))
            .reduce(|a, b| a.union(b))?;
        Some(Caster {
            draw: SolidDraw {
                bevel: match has_bevel {
                    true => draw.bevel.max(0.0) + out,
                    false => 0.0,
                },
                bevel_out: out,
                bevel_depth: draw.bevel_depth.clamp(0.0, draw.extrude),
                bevel_back: match has_bevel {
                    true => draw.bevel_back.clamp(0.0, draw.extrude),
                    false => 0.0,
                },
                ..draw
            },
            lining,
            walls,
            drawn,
            open: false,
            bounds,
            to_view,
        })
    }

    /// It with its caps open where `cap`, its drawing, shows nothing.
    pub(crate) fn opened(mut self, cap: &Pixels) -> Caster {
        self.open = cap.data().iter().all(|p| p[3] <= 0.0);
        self
    }

    /// The ray through canvas point `(x, y)` in the layer's own space: its
    /// start, the camera, and its direction, whose step is a unit of depth.
    fn ray(&self, x: f64, y: f64) -> (Vec3, Vec3) {
        let m = &self.draw.from_camera;
        let column = |c: usize| [m[c][0], m[c][1], m[c][2]];
        let (u, v) = (
            (x - self.draw.centre[0]) / self.draw.zoom,
            (y - self.draw.centre[1]) / self.draw.zoom,
        );
        let (a, b, c) = (column(0), column(1), column(2));
        (
            column(3),
            std::array::from_fn(|r| a[r] * u + b[r] * v + c[r]),
        )
    }

    /// The outline of the drawing itself.
    fn drawn(&self) -> &Outline {
        match &self.drawn {
            Some(drawn) => &drawn.outline,
            None => &self.walls,
        }
    }

    /// How far `p` is out from the walls' outline as the bevel counts it,
    /// below 0 inside, and the way it falls off there.
    fn inset(&self, p: [f64; 2]) -> (f64, [f64; 2]) {
        match &self.drawn {
            Some(drawn) => {
                let (s, n) = drawn.around(p);
                (s - self.draw.bevel_out, n)
            }
            None => self.walls.distance(p),
        }
    }

    /// The distance bound of the bevelled solid at `q`, in the layer's own
    /// space, and its outward normal.
    fn sdf(&self, q: Vec3) -> (f64, Vec3) {
        let (s, n) = self.inset([q[0], q[1]]);
        let profile = &PROFILES[self.draw.profile.min(PROFILES.len() - 1)];
        let edge = |z: f64, deep: f64| {
            // A bevel deeper than it is wide is one as deep as wide,
            // stretched: no point is nearer to it than the smaller of the
            // two says.
            let stretch = match deep > 0.0 && self.draw.bevel > 0.0 {
                true => self.draw.bevel / deep,
                false => 1.0,
            };
            let (d, g) = (profile.corner)(s, z * stretch, self.draw.bevel);
            let g = [g[0], g[1] * stretch];
            let steep = g[0].hypot(g[1]).max(1e-12);
            (d / steep.max(1.0), [g[0] / steep, g[1] / steep])
        };
        let (mut d, mut g) = edge(q[2], self.draw.bevel_depth);
        let back = q[2] - self.draw.extrude;
        if self.draw.bevel_back > 0.0 {
            let (behind, slope) = edge(-back, self.draw.bevel_back);
            if behind > d {
                (d, g) = (behind, [slope[0], -slope[1]]);
            }
        }
        match back > d {
            true => (back, [0.0, 0.0, 1.0]),
            false => (d, [g[0] * n[0], g[0] * n[1], g[1]]),
        }
    }

    /// The solid cast at canvas point `(x, y)`: the face the ray meets
    /// first, or the inside of the one it meets through an open cap;
    /// `None` when it meets none, or the camera is inside it.
    pub(crate) fn cast(&self, x: f64, y: f64) -> Option<Hit> {
        let (e, d) = self.ray(x, y);
        let near = self.draw.near;
        if near <= 0.0 {
            return self.shown(e, d);
        }
        // Cast from where it starts to show.
        let from: Vec3 = std::array::from_fn(|c| e[c] + near * d[c]);
        let within = (0.0..=self.draw.extrude).contains(&from[2])
            && self.walls.inside([from[0], from[1]])
            && (self.draw.bevel <= 0.0 || self.sdf(from).0 <= 0.0);
        if within {
            return self.left(e, d, near, true);
        }
        let hit = self.shown(from, d)?;
        Some(Hit {
            depth: hit.depth + near,
            ..hit
        })
    }

    /// The face the ray from `e` along `d` shows, through an open cap too.
    fn shown(&self, e: Vec3, d: Vec3) -> Option<Hit> {
        let hit = self.met(e, d)?;
        match self.open && hit.face != Face::Side {
            true => self.left(e, d, hit.depth, true),
            false => Some(hit),
        }
    }

    /// Where the ray from `e` along `d`, inside the solid at `t`, leaves it
    /// through a wall or the bevel; `None` where it does through a cap.
    fn left(&self, e: Vec3, d: Vec3, mut t: f64, whole: bool) -> Option<Hit> {
        // Past the cap it came in by.
        t += MET * self.px() * t;
        let meets = |z: f64| match d[2].abs() > 1e-12 {
            true => (z - e[2]) / d[2],
            false => f64::INFINITY,
        };
        let far = meets(0.0).max(meets(self.draw.extrude));
        if self.draw.bevel <= 0.0 {
            return self.through_wall(e, d, [t, far], whole);
        }
        // Up to the bevel's depth a bevel is what it leaves through, and
        // past where the back's starts, and between them a wall.
        let deep = self.draw.bevel_depth;
        let ends = (self.draw.extrude - self.draw.bevel_back).max(deep);
        let mut turns = [deep, ends].map(meets);
        turns.sort_by(f64::total_cmp);
        for next in turns.into_iter().chain([far]) {
            let next = next.min(far);
            if next <= t {
                continue;
            }
            let mid = e[2] + (t + next.min(t + 1e6)) / 2.0 * d[2];
            let hit = match (deep..=ends).contains(&mid) {
                true => self.through_wall(e, d, [t, next], whole),
                false => self.through_bevel(e, d, t, next),
            };
            if hit.is_some() {
                return hit;
            }
            t = next;
        }
        None
    }

    /// The wall the ray from `e` along `d` leaves through between `from`,
    /// where it is inside the walls, and `to`: with `whole` also one of
    /// another outline or bend that it meets from before.
    fn through_wall(&self, e: Vec3, d: Vec3, [from, to]: [f64; 2], whole: bool) -> Option<Hit> {
        let (_, hi) = slab_2d([e[0], e[1]], [d[0], d[1]], self.bounds.inflate(1.0, 1.0))?;
        let to = to.min(hi);
        if to <= from {
            return None;
        }
        let at = |t: f64| [e[0] + t * d[0], e[1] + t * d[1]];
        let (p0, p1) = (at(from), at(to));
        let mut met = Vec::new();
        self.lining.cells.along(p0, p1, &mut met);
        let (s, edge) = met
            .iter()
            .map(|&k| &self.lining.pieces[k as usize])
            .filter(|e| {
                whole || lerp_normal(e, 0.5)[0] * d[0] + lerp_normal(e, 0.5)[1] * d[1] > 0.0
            })
            .filter_map(|edge| crossing(p0, p1, edge).map(|(s, u)| (s, lerp(edge, u))))
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        let t = from + s * (to - from);
        Some(Hit {
            face: Face::Side,
            depth: t,
            point: std::array::from_fn(|c| e[c] + t * d[c]),
            normal: [edge.na[0], edge.na[1], 0.0],
            within: true,
        })
    }

    /// Where the ray from `e` along `d` leaves through the bevel between
    /// `t`, where it is inside the solid, and `to`.
    fn through_bevel(&self, e: Vec3, d: Vec3, mut t: f64, to: f64) -> Option<Hit> {
        let speed = length(d);
        let near = MET * self.px();
        let bevel = self.draw.bevel;
        for _ in 0..4 * MARCH {
            let q: Vec3 = std::array::from_fn(|c| e[c] + t * d[c]);
            if t > to || !(0.0..=self.draw.extrude).contains(&q[2]) {
                return None;
            }
            // How far in it is of the bevel: by the flat of a cap, of where
            // the bevel starts from.
            let (s, n) = self.inset([q[0], q[1]]);
            let (dist, normal) = self.sdf(q);
            let (dist, normal) = match normal[0] == 0.0 && normal[1] == 0.0 {
                true => {
                    let share = |z: f64, deep: f64| match deep > 0.0 {
                        true => (1.0 - z / deep).max(0.0),
                        false => 0.0,
                    };
                    let front = share(q[2], self.draw.bevel_depth);
                    let back = share(self.draw.extrude - q[2], self.draw.bevel_back);
                    (s + bevel * front.max(back), [n[0], n[1], 0.0])
                }
                false => (dist, normal),
            };
            if dist >= -near * t {
                return Some(Hit {
                    face: Face::Side,
                    depth: t,
                    point: q,
                    normal,
                    within: true,
                });
            }
            t -= dist / speed;
        }
        None
    }

    /// A canvas px at depth 1, in the layer's own units.
    fn px(&self) -> f64 {
        let m = &self.draw.from_camera;
        length([m[0][0], m[0][1], m[0][2]]) / self.draw.zoom
    }

    /// The face the ray from `e` along `d` meets first.
    fn met(&self, e: Vec3, d: Vec3) -> Option<Hit> {
        let depth = self.draw.extrude;
        let bevel = self.draw.bevel;
        // The part of the ray within the slab's depth, and the cap it
        // enters through.
        let (mut t0, mut t1, mut entry) = match d[2].abs() > 1e-12 {
            true => {
                let (ta, tb) = ((0.0 - e[2]) / d[2], (depth - e[2]) / d[2]);
                match ta < tb {
                    true => (ta, tb, Some(Face::Front)),
                    false => (tb, ta, Some(Face::Back)),
                }
            }
            false if (0.0..=depth).contains(&e[2]) => (0.0, f64::INFINITY, None),
            false => return None,
        };
        if t1 <= 0.0 {
            return None;
        }
        if t0 <= 0.0 {
            (t0, entry) = (0.0, None);
        }
        // Within the outline's box, across the layer's plane.
        let cap_entry = |t: f64, face: Face| Hit {
            face,
            depth: t,
            point: [e[0] + t * d[0], e[1] + t * d[1], e[2] + t * d[2]],
            normal: match face {
                Face::Back => [0.0, 0.0, 1.0],
                _ => [0.0, 0.0, -1.0],
            },
            within: false,
        };
        let (lo, hi) = slab_2d([e[0], e[1]], [d[0], d[1]], self.bounds.inflate(1e-6, 1e-6))?;
        let entered_at_cap = t0 >= lo;
        t0 = t0.max(lo);
        t1 = t1.min(hi);
        if t1 < t0 {
            return None;
        }
        let at = |t: f64| [e[0] + t * d[0], e[1] + t * d[1]];
        let point = |t: f64| [e[0] + t * d[0], e[1] + t * d[1], e[2] + t * d[2]];
        let start_inside = self.walls.inside(at(t0));
        match (entry.filter(|_| entered_at_cap), start_inside) {
            (Some(Face::Back), true) => {
                if self.draw.bevel_back > 0.0 && self.inset(at(t0)).0 > -bevel {
                    return self.traced(e, d, t0, t1);
                }
                return Some(Hit {
                    face: Face::Back,
                    depth: t0,
                    point: point(t0),
                    normal: [0.0, 0.0, 1.0],
                    within: false,
                });
            }
            (Some(Face::Front), true) => {
                if bevel <= 0.0 || self.inset(at(t0)).0 <= -bevel {
                    return Some(Hit {
                        face: Face::Front,
                        depth: t0,
                        point: point(t0),
                        normal: [0.0, 0.0, -1.0],
                        within: false,
                    });
                }
                return self.traced(e, d, t0, t1);
            }
            // The camera is inside the solid.
            (None, true) if t0 <= 0.0 => return None,
            _ => {}
        }
        // Where the track crosses the outline, nearest first; the first
        // crossing into it is a wall.
        let (p0, p1) = (at(t0), at(t1));
        let mut met = Vec::new();
        self.walls.cells.along(p0, p1, &mut met);
        let mut crossings: Vec<(f64, Edge)> = met
            .iter()
            .map(|&k| &self.walls.boundary[k as usize])
            .filter_map(|edge| crossing(p0, p1, edge).map(|(s, u)| (s, lerp(edge, u))))
            .collect();
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let track = [d[0], d[1]];
        for (k, &(s, ref edge)) in crossings.iter().enumerate() {
            let next = crossings.get(k + 1).map_or(1.0, |c| c.0);
            let mid = (s + next) / 2.0;
            if !self
                .walls
                .inside([p0[0] + mid * (p1[0] - p0[0]), p0[1] + mid * (p1[1] - p0[1])])
            {
                continue;
            }
            let t = t0 + s * (t1 - t0);
            // Entering through a cap at a point of the outline itself.
            if s == 0.0
                && let Some(face) = entry.filter(|_| entered_at_cap)
            {
                let cut = match face {
                    Face::Front => bevel,
                    _ => self.draw.bevel_back,
                };
                return match cut > 0.0 {
                    true => self.traced(e, d, t, t1),
                    false => Some(cap_entry(t, face)),
                };
            }
            let hit = point(t);
            let ends = self.draw.extrude - self.draw.bevel_back;
            if bevel > 0.0 && (hit[2] < self.draw.bevel_depth || hit[2] > ends) {
                return self.traced(e, d, t, t1);
            }
            let n = match edge.na[0] * track[0] + edge.na[1] * track[1] > 0.0 {
                true => [-edge.na[0], -edge.na[1]],
                false => edge.na,
            };
            return Some(Hit {
                face: Face::Side,
                depth: t,
                point: hit,
                normal: [n[0], n[1], 0.0],
                within: false,
            });
        }
        None
    }

    /// The ray from `e` along `d` marched from `t` through the bevel's
    /// zone to the bevelled surface, by steps its distance bound allows;
    /// `None` when it leaves the slab's depth at `t1` first.
    fn traced(&self, e: Vec3, d: Vec3, mut t: f64, t1: f64) -> Option<Hit> {
        let speed = length(d);
        let px = self.px();
        for _ in 0..MARCH {
            if t > t1 {
                return None;
            }
            let q = std::array::from_fn(|c| e[c] + t * d[c]);
            let (dist, normal) = self.sdf(q);
            if dist <= MET * px * t {
                return Some(Hit {
                    face: Face::Side,
                    depth: t,
                    point: q,
                    normal,
                    within: false,
                });
            }
            t += dist / speed;
        }
        None
    }

    /// Its nearness, `1 / depth`, at canvas point `(x, y)` where a ray
    /// meets it; 0 where none does.
    pub(crate) fn nearness(&self, x: f64, y: f64) -> f64 {
        self.cast(x, y)
            .filter(|hit| hit.depth > 0.0)
            .map_or(0.0, |hit| 1.0 / hit.depth)
    }

    /// Its nearness at point `(x, y)` of the grid it was made for.
    pub(crate) fn nearness_on_grid(&self, x: f64, y: f64) -> f64 {
        let at = self.to_view * Point::new(x, y);
        self.nearness(at.x, at.y)
    }

    /// The face a ray through grid point `(x, y)` meets: 0 none, 1 the
    /// front, 2 the back, 3 a wall or the bevel.
    fn face_at(&self, x: f64, y: f64) -> (u8, Option<Hit>) {
        let at = self.to_view * Point::new(x, y);
        let hit = self.cast(at.x, at.y);
        let face = match hit.map(|h| h.face) {
            None => 0,
            Some(Face::Front) => 1,
            Some(Face::Back) => 2,
            Some(Face::Side) => 3,
        };
        (face, hit)
    }

    /// What the solid shows on a `width` by `height` grid: its caps laid
    /// from `cap`, the layer's drawing on the buffer `plan` places, through
    /// the first two of `maps` (the front's and the back's, to the grid),
    /// and its walls and bevel cast px by px, all lit by `lighting`.
    pub(crate) fn draw(
        &self,
        cap: &Pixels,
        plan: &Plan,
        maps: &[Homography],
        lighting: Option<&Lighting>,
        width: u16,
        height: u16,
    ) -> Pixels {
        let eye = [
            self.draw.from_camera[3][0],
            self.draw.from_camera[3][1],
            self.draw.from_camera[3][2],
        ];
        let density = plan.local.determinant().abs().sqrt();
        let back_local = plan.local.inverse();
        let mut out = Pixels::transparent(width, height);
        // The caps' drawings, lit: the front's seen from the camera's side
        // of the layer's plane, the back's from behind it.
        let front = (eye[2] < 0.0).then(|| {
            let mut front = cap.clone();
            if let Some(lighting) = lighting {
                shade::shade_pixels(&mut front, lighting, plan.local);
            }
            front
        });
        let back = (eye[2] > self.draw.extrude).then(|| {
            let mut back = cap.clone();
            let side = self.draw.side;
            crate::par::each(back.data_mut(), |_, p| *p = sided(*p, side));
            if let Some(lighting) = lighting {
                let lighting = self.at_back(lighting);
                shade::shade_pixels(&mut back, &lighting, plan.local);
            }
            back
        });
        // Each laid as a plane is; the front cut to the bevel's inset.
        let cut = |cap: &Pixels| {
            let mut cut = cap.clone();
            // Where nothing is cut in from the outline the drawing's own
            // edge is the cap's.
            if self.draw.bevel > self.draw.bevel_out {
                let w = usize::from(cut.width());
                let bevel = self.draw.bevel;
                crate::par::each(cut.data_mut(), |i, p| {
                    if p[3] <= 0.0 {
                        return;
                    }
                    let at = back_local * Point::new((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
                    let s = self.inset([at.x, at.y]).0;
                    let keep = (1.0 + (-s - bevel) * density).clamp(0.0, 1.0) as f32;
                    *p = p.map(|c| c * keep);
                });
            }
            cut
        };
        let mut lay = |cap: &Pixels, landing| {
            let laid = projected::lay(Buffer::Floats(cap), &[landing], 1.0, width, height);
            add(&mut out, &laid);
        };
        if let (Some(front), Some(landing)) = (&front, plan.landing(maps, 0)) {
            lay(&cut(front), landing);
        }
        // A back wider than the drawing is cast px by px below.
        let bevelled = self.draw.bevel_back > 0.0;
        let wide = self.drawn.is_some() && !bevelled;
        if let (Some(back), Some(landing), false) = (&back, plan.landing(maps, 1), wide) {
            match bevelled {
                true => lay(&cut(back), landing),
                false => lay(back, landing),
            }
        }
        // The walls and the bevel, where the grid sees the slab. A px whose
        // centre and corners meet a wall or the bevel, or meet faces that
        // differ, is cast whole, its caps' points read from their drawings,
        // so where a wall meets a cap the two share the px with nothing
        // between and nothing over; a px wholly on a cap, or off the solid,
        // keeps what the caps laid.
        let Some([x0, y0, x1, y1]) = self.span(maps, width, height) else {
            return out;
        };
        let cols = x1 - x0 + 1;
        let mut corners = vec![0_u8; cols * (y1 - y0 + 1)];
        crate::par::each(&mut corners, |i, face| {
            let (cx, cy) = (x0 + i % cols, y0 + i / cols);
            *face = self.face_at(cx as f64, cy as f64).0;
        });
        let inward = INWARD / density.max(1e-9);
        // A cap's point reads its drawing there; by the outline, where the
        // drawing's own edge is smoothed, `inward` inside it, since the
        // points of the px already say how much of it the cap covers.
        let read = |drawing: &Option<Pixels>, hit: &Hit| -> Pixel {
            let Some(drawing) = drawing else {
                return [0.0; 4];
            };
            let at = self.pulled([hit.point[0], hit.point[1]], inward);
            let at = plan.local * Point::new(at[0], at[1]);
            drawing.sample(at.x, at.y)
        };
        let along = lighting.map(|lighting| self.along_sides(lighting));
        let colour = |hit: &Hit| match hit.face {
            Face::Side => self.colour(hit, cap, plan.local, inward, along.as_ref()),
            Face::Front => read(&front, hit),
            Face::Back => read(&back, hit),
        };
        // What fades with its depth shows the inside of the walls behind it.
        let fades = lighting
            .and_then(|lighting| lighting.depths)
            .is_some_and(|depths| depths.opaque != depths.clear);
        let seen = |x: f64, y: f64, hit: &Hit| {
            let near = colour(hit);
            // The bevel shows nothing behind it, as in the originals.
            let beveled = hit.face == Face::Side && hit.point[2] < self.draw.bevel_depth;
            if !fades || hit.within || beveled || near[3] >= WHOLE {
                return near;
            }
            let at = self.to_view * Point::new(x, y);
            let (e, d) = self.ray(at.x, at.y);
            let Some(behind) = self.left(e, d, hit.depth, false).map(|hit| colour(&hit)) else {
                return near;
            };
            std::array::from_fn(|c| near[c] + behind[c] * (1.0 - near[3]))
        };
        let w = usize::from(width);
        crate::par::each(out.data_mut(), |i, p| {
            let (gx, gy) = (i % w, i / w);
            if gx < x0 || gx >= x1 || gy < y0 || gy >= y1 {
                return;
            }
            let k = (gy - y0) * cols + (gx - x0);
            let around = [
                corners[k],
                corners[k + 1],
                corners[k + cols],
                corners[k + cols + 1],
            ];
            let (mx, my) = (gx as f64 + 0.5, gy as f64 + 0.5);
            let (face, hit) = self.face_at(mx, my);
            const SIDE: u8 = 3;
            let one = around.iter().all(|&f| f == face);
            // Wholly on a cap the caps' own laying stands, but where the
            // drawing's smoothed edge left it short of whole by the outline.
            const MISS: u8 = 0;
            if one && (face == MISS || (face != SIDE && p[3] >= WHOLE)) {
                return;
            }
            *p = match (one, hit) {
                (true, Some(hit)) => seen(mx, my, &hit),
                _ => {
                    let step = 1.0 / SUBSAMPLES as f64;
                    let mut sum = [0.0_f32; 4];
                    for sy in 0..SUBSAMPLES {
                        for sx in 0..SUBSAMPLES {
                            let x = gx as f64 + (sx as f64 + 0.5) * step;
                            let y = gy as f64 + (sy as f64 + 0.5) * step;
                            let (_, hit) = self.face_at(x, y);
                            if let Some(hit) = hit {
                                for (s, c) in sum.iter_mut().zip(seen(x, y, &hit)) {
                                    *s += c;
                                }
                            }
                        }
                    }
                    sum.map(|s| s / (SUBSAMPLES * SUBSAMPLES) as f32)
                }
            };
        });
        out
    }

    /// The premultiplied colour of a wall or bevel at `hit`: the drawing's
    /// on `cap` (whose px `local` maps the layer's coordinates to) read
    /// `inward` inside the outline, with `side` over it, shaded on the
    /// hit's normal.
    fn colour(
        &self,
        hit: &Hit,
        cap: &Pixels,
        local: Affine,
        inward: f64,
        lighting: Option<&Lighting>,
    ) -> Pixel {
        let n = hit.normal;
        let across = n[0].hypot(n[1]);
        let at = match across > 1e-9 {
            true => [
                hit.point[0] - n[0] / across * inward,
                hit.point[1] - n[1] / across * inward,
            ],
            false => [hit.point[0], hit.point[1]],
        };
        let at = self.pulled(at, inward);
        let read = local * Point::new(at[0], at[1]);
        let p = sided(cap.sample(read.x, read.y), self.draw.side);
        let a = p[3];
        if a <= 0.0 {
            return [0.0; 4];
        }
        let straight: Vec3 = std::array::from_fn(|c| f64::from(p[c] / a));
        let (rgb, shown) = match lighting {
            Some(lighting) => shade::shade_local(lighting, hit.point, n, straight, hit.within),
            None => (straight, 1.0),
        };
        let a = a * shown as f32;
        [rgb[0] as f32 * a, rgb[1] as f32 * a, rgb[2] as f32 * a, a]
    }

    /// `p`, or where it is pulled to along the outline's normal to lie at
    /// least `inward` inside the drawing's: past the drawing's smoothed edge, where its
    /// colour is whole. Pulled twice, so a corner's two edges both let go.
    fn pulled(&self, mut p: [f64; 2], inward: f64) -> [f64; 2] {
        for _ in 0..2 {
            let (s, n) = self.drawn().distance(p);
            if s <= -inward {
                break;
            }
            let pull = inward + s;
            p = [p[0] - n[0] * pull, p[1] - n[1] * pull];
        }
        p
    }

    /// `lighting` with the highlights of the walls and the bevel.
    fn along_sides(&self, lighting: &Lighting) -> Lighting {
        let mut lighting = lighting.clone();
        let [.., over] = self.draw.side_specular;
        for (own, side) in lighting
            .material
            .specular_color
            .iter_mut()
            .zip(self.draw.side_specular)
        {
            *own += (side - *own) * over;
        }
        if self.draw.side_shininess > 0.0 {
            lighting.material.shininess = self.draw.side_shininess;
        }
        lighting
    }

    /// `lighting` with its matrix moved to the back cap's plane.
    fn at_back(&self, lighting: &Lighting) -> Lighting {
        let mut world = lighting.world;
        let depth = world[2];
        for (at, along) in world[3].iter_mut().zip(depth).take(3) {
            *at += along * self.draw.extrude;
        }
        Lighting {
            world,
            ..lighting.clone()
        }
    }

    /// The px of a `width` by `height` grid the slab may cover, through
    /// `maps` (the front's and the back's), as `[x0, y0, x1, y1)`: all of
    /// it when a corner of the slab is behind the camera.
    fn span(&self, maps: &[Homography], width: u16, height: u16) -> Option<[usize; 4]> {
        let b = self.bounds;
        let corners = [
            Point::new(b.x0, b.y0),
            Point::new(b.x1, b.y0),
            Point::new(b.x1, b.y1),
            Point::new(b.x0, b.y1),
        ];
        let mut seen: Option<Rect> = None;
        for map in &maps[..2] {
            for &c in &corners {
                let Some(p) = map.project(c) else {
                    return Some([0, 0, usize::from(width), usize::from(height)]);
                };
                seen = Some(seen.map_or(Rect::from_points(p, p), |r| r.union_pt(p)));
            }
        }
        let seen = seen?.inflate(2.0, 2.0);
        let clamp = |v: f64, most: u16| v.clamp(0.0, f64::from(most)) as usize;
        let span = [
            clamp(seen.x0.floor(), width),
            clamp(seen.y0.floor(), height),
            clamp(seen.x1.ceil(), width),
            clamp(seen.y1.ceil(), height),
        ];
        (span[0] < span[2] && span[1] < span[3]).then_some(span)
    }
}

/// The maps of a solid's layer at depths from its front, `front`, to its
/// back, `back`: the two, then three between, evenly. A plane's map
/// changes with depth only in its third column, so they are exact.
pub(crate) fn slices(front: Homography, back: Homography) -> Vec<Homography> {
    let (f, b) = (front.rows(), back.rows());
    let at = |k: f64| {
        Homography::new(std::array::from_fn(|r| {
            std::array::from_fn(|c| f[r][c] + (b[r][c] - f[r][c]) * k)
        }))
    };
    vec![front, back, at(0.25), at(0.5), at(0.75)]
}

/// `p`, premultiplied, with `side` laid over it by its alpha.
fn sided(p: Pixel, side: [f64; 4]) -> Pixel {
    let k = side[3].clamp(0.0, 1.0) as f32;
    if k <= 0.0 {
        return p;
    }
    let a = p[3] + (1.0 - p[3]) * k;
    std::array::from_fn(|c| match c {
        3 => a,
        _ => p[c] * (1.0 - k) + side[c] as f32 * k * a,
    })
}

/// `laid` added onto `out`, premultiplied, alpha kept within 1: what two
/// faces that never overlap show together.
fn add(out: &mut Pixels, laid: &Pixels) {
    for (o, l) in out.data_mut().iter_mut().zip(laid.data()) {
        for c in 0..4 {
            o[c] += l[c];
        }
        o[3] = o[3].min(1.0);
    }
}

/// The normal of `edge` a share `u` along it, of unit length.
fn lerp_normal(edge: &Edge, u: f64) -> [f64; 2] {
    let n = [
        edge.na[0] + (edge.nb[0] - edge.na[0]) * u,
        edge.na[1] + (edge.nb[1] - edge.na[1]) * u,
    ];
    let l = n[0].hypot(n[1]);
    match l > 1e-12 {
        true => [n[0] / l, n[1] / l],
        false => edge.na,
    }
}

/// `edge` from the share `from` of its way to the share `to`.
fn part(edge: &Edge, from: f64, to: f64) -> Edge {
    if from <= 0.0 && to >= 1.0 {
        return *edge;
    }
    let at = |u: f64| match u {
        u if u <= 0.0 => edge.a,
        u if u >= 1.0 => edge.b,
        u => std::array::from_fn(|c| edge.a[c] + u * (edge.b[c] - edge.a[c])),
    };
    Edge {
        a: at(from),
        b: at(to),
        na: lerp_normal(edge, from),
        nb: lerp_normal(edge, to),
    }
}

/// `edge` with its normal at a share `u` along it, as its first.
fn lerp(edge: &Edge, u: f64) -> Edge {
    Edge {
        na: lerp_normal(edge, u),
        ..*edge
    }
}

/// Where the segment from `p0` to `p1` crosses `edge`: the share along the
/// segment and along the edge, each in [0, 1].
fn crossing(p0: [f64; 2], p1: [f64; 2], edge: &Edge) -> Option<(f64, f64)> {
    let r = [p1[0] - p0[0], p1[1] - p0[1]];
    let q = [edge.b[0] - edge.a[0], edge.b[1] - edge.a[1]];
    let denom = r[0] * q[1] - r[1] * q[0];
    if denom.abs() <= 1e-300 {
        return None;
    }
    let w = [edge.a[0] - p0[0], edge.a[1] - p0[1]];
    let s = (w[0] * q[1] - w[1] * q[0]) / denom;
    let u = (w[0] * r[1] - w[1] * r[0]) / denom;
    ((0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&u)).then_some((s, u))
}

/// The part of the line from `e` along `d`, by its parameter, inside
/// `bounds`: `None` when it misses.
pub(crate) fn slab_2d(e: [f64; 2], d: [f64; 2], bounds: Rect) -> Option<(f64, f64)> {
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    for (o, v, a, b) in [
        (e[0], d[0], bounds.x0, bounds.x1),
        (e[1], d[1], bounds.y0, bounds.y1),
    ] {
        if v.abs() <= 1e-300 {
            if o < a || o > b {
                return None;
            }
            continue;
        }
        let (ta, tb) = ((a - o) / v, (b - o) / v);
        lo = lo.max(ta.min(tb));
        hi = hi.min(ta.max(tb));
    }
    (lo <= hi).then_some((lo, hi))
}

/// Writes what `solid` is into `h`, for its node's identity
/// ([`crate::identity`]).
pub(crate) fn ident(h: &mut crate::identity::Hasher, solid: &SolidDraw) {
    let SolidDraw {
        from_camera,
        zoom,
        centre,
        from_parent,
        back,
        extrude,
        bevel,
        bevel_out,
        bevel_back,
        bevel_depth,
        profile,
        side,
        side_specular,
        side_shininess,
        near,
    } = solid;
    from_camera.iter().flatten().for_each(|&x| h.f64(x));
    h.f64(*zoom);
    centre
        .iter()
        .chain(side)
        .chain(side_specular)
        .for_each(|&x| h.f64(x));
    h.affine(*from_parent);
    h.homography(back);
    h.f64(*extrude);
    h.f64(*bevel);
    h.f64(*bevel_out);
    h.f64(*bevel_back);
    h.f64(*side_shininess);
    h.f64(*near);
    h.f64(*bevel_depth);
    h.f64(*profile as f64);
}

#[cfg(test)]
#[path = "../tests/unit/solid.rs"]
mod tests;
