//! Spheres ([D160]): a sphere drawn per px of the canvas from the ray the
//! camera casts through it, so its outline is exact under perspective (an
//! ellipse off the camera's axis, not a disc), its normal is exact at
//! every px, and it is lit by the shading planes take ([`crate::shade`]).
//!
//! - **The ray.** A px centre `(X, Y)` of the canvas is the ray from the
//!   camera along `((X − cx)/zoom, (Y − cy)/zoom, 1)` in the camera's
//!   space, whose distance along it is its depth. In the sphere's own
//!   space, where it is a sphere of its radius round the origin, the ray
//!   runs from `e` along `D`, both affine in `(X, Y)`.
//! - **The outline.** `f = (e·D)² − |D|²(|e|² − r²)`, the discriminant of
//!   where the ray meets the sphere, is above 0 inside the outline and 0 on
//!   it. Its signed distance from the px centre in px is `f / |∇f|`, so a
//!   px is covered `clamp(0.5 + f / |∇f|, 0, 1)`: an analytic edge, as a
//!   filled path's is. A sphere stretched by an uneven scale is an
//!   ellipsoid, drawn exactly the same way in its own space.
//! - **The surface.** Inside, the nearer hit `p = e + tD`, with normal
//!   `p / r`; at an edge px the ray misses, the point of the limb nearest
//!   it. Its colour is the sphere's, shaded at that point of space by the
//!   lights with the sphere's material, the normal carried there by the
//!   inverse transpose of its matrix.
//! - **A sweep.** A sphere may be only the part of its surface that lies
//!   between two half planes through its Y axis ([D489]). The ray then meets
//!   the nearer wall where there is one, else the farther one from inside.
//!   At a cut a px is averaged from [`SPLIT`] rays a side.
//! - **Depth.** The hit's distance along the ray is its depth in front of
//!   the camera, so a sphere is resolved px by px against planes that
//!   cross it ([`crate::crossing`]) with the depth planes have.
//!
//! [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md
//! [D489]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D489-a-sphere-may-be-swept-part-of-the-way-round.md

use std::sync::Arc;

use kurbo::{Affine, Point};

use crate::pixels::{Pixel, Pixels};
use crate::shade::{self, Lighting, Vec3, cross, dot, scale, sub, unit};

/// How many rays a side a px at a cut of a swept sphere is averaged from.
const SPLIT: usize = 8;

/// The part of a sphere between two half planes through its Y axis, which
/// is its up and down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sweep {
    /// The way each half plane goes from the axis: along X, and along Z
    /// towards the viewer.
    ends: [[f64; 2]; 2],
    /// Whether it is more than half of the sphere.
    wide: bool,
}

impl Sweep {
    /// The part from `start` to `end`, in degrees round the axis from X, by
    /// way of the side that faces the viewer. `None` for all of it.
    pub fn of(start: f64, end: f64) -> Option<Sweep> {
        let round = end - start;
        (round < 360.0).then(|| Sweep {
            ends: [start, start + round.max(0.0)].map(|a| {
                let a = a.rem_euclid(360.0).to_radians();
                [a.cos(), a.sin()]
            }),
            wide: round > 180.0,
        })
    }

    /// Whether the point `at` of the sphere's own space is in it.
    pub(crate) fn holds(&self, at: Vec3) -> bool {
        let to = [at[0], -at[2]];
        let turn = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
        let [start, end] = self.ends;
        let (after, before) = (turn(start, to) >= 0.0, turn(to, end) >= 0.0);
        if self.wide {
            after || before
        } else {
            after && before
        }
    }

    /// Writes what it is into `h` ([`crate::identity`]).
    pub(crate) fn ident(h: &mut crate::identity::Hasher, sweep: &Sweep) {
        sweep.ends.iter().flatten().for_each(|&x| h.f64(x));
        h.bool(sweep.wide);
    }
}

/// How far along `way` from `start` a line enters and leaves the ball of
/// `radius` round the origin; `None` where it misses it.
pub(crate) fn meets(start: Vec3, way: Vec3, radius: f64) -> Option<[f64; 2]> {
    let (ed, dd) = (dot(start, way), dot(way, way));
    let f = ed * ed - dd * (dot(start, start) - radius * radius);
    (f >= 0.0 && dd > 0.0).then(|| [-1.0, 1.0].map(|side| (-ed + side * f.sqrt()) / dd))
}

/// A sphere as the display list holds it: how a canvas px is cast into its
/// own space, its radius and colour, and its lighting.
#[derive(Debug, Clone, PartialEq)]
pub struct SphereDraw {
    /// From the camera's space, whose origin is the camera, X right, Y
    /// down and Z the way it looks, to the sphere's own space, where it is
    /// a sphere of `radius` round the origin: a 4 × 4 matrix by columns.
    pub from_camera: [[f64; 4]; 4],
    /// Its radius in its own space, in px.
    pub radius: f64,
    /// The part of it there is; `None` for all of it.
    pub sweep: Option<Sweep>,
    /// The camera's zoom: the distance in px at which a plane facing it
    /// shows at 100 %.
    pub zoom: f64,
    /// Where the camera's axis meets the canvas.
    pub centre: [f64; 2],
    /// The colour of its surface, straight RGBA from 0 to 1.
    pub color: [f64; 4],
    /// The lights that shade it, its `world` the matrix from its own space
    /// to its composition's; `None` draws it unlit, in its colour alone.
    pub lighting: Option<Arc<Lighting>>,
}

/// The sphere cast at one canvas point: how far inside its outline it is,
/// and where its surface is met.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cast {
    /// The signed distance of the point from the outline in canvas px,
    /// above 0 inside.
    pub(crate) inside: f64,
    /// The point of the surface the ray meets, or of the limb nearest it,
    /// in the sphere's own space.
    pub(crate) point: Vec3,
    /// The distance along the ray to it: its depth in front of the camera.
    pub(crate) depth: f64,
}

impl SphereDraw {
    /// The ray through canvas point `(x, y)` in the sphere's own space: its
    /// start, the camera, and its direction, and the direction's change per
    /// canvas px across and down.
    fn ray(&self, x: f64, y: f64) -> (Vec3, Vec3, [Vec3; 2]) {
        let m = &self.from_camera;
        let column = |c: usize| [m[c][0], m[c][1], m[c][2]];
        let (a, b, c) = (column(0), column(1), column(2));
        let eye = column(3);
        let (u, v) = (
            (x - self.centre[0]) / self.zoom,
            (y - self.centre[1]) / self.zoom,
        );
        let d = std::array::from_fn(|r| a[r] * u + b[r] * v + c[r]);
        (
            eye,
            d,
            [scale(a, 1.0 / self.zoom), scale(b, 1.0 / self.zoom)],
        )
    }

    /// The sphere cast at canvas point `(x, y)`; `None` when the camera is
    /// in the sphere or the ray leads away from it.
    pub(crate) fn cast(&self, x: f64, y: f64) -> Option<Cast> {
        let (e, d, [dx, dy]) = self.ray(x, y);
        let r = self.radius;
        let k = dot(e, e) - r * r;
        let ed = dot(e, d);
        let dd = dot(d, d);
        // The ray from the camera runs towards the centre: -e·D > 0.
        if k <= 0.0 || ed >= 0.0 || dd <= 0.0 {
            return None;
        }
        let f = ed * ed - dd * k;
        let slope = |dir: Vec3| 2.0 * ed * dot(e, dir) - 2.0 * k * dot(d, dir);
        let grad = slope(dx).hypot(slope(dy));
        let inside = match grad > 0.0 {
            true => f / grad,
            false if f > 0.0 => f64::INFINITY,
            false => f64::NEG_INFINITY,
        };
        let (depth, point) = match f >= 0.0 {
            true => {
                let t = (-ed - f.sqrt()) / dd;
                (t, std::array::from_fn(|c| e[c] + t * d[c]))
            }
            false => {
                // The ray's nearest approach to the centre, carried out to
                // the surface.
                let t = -ed / dd;
                let near: Vec3 = std::array::from_fn(|c| e[c] + t * d[c]);
                let limb = unit(near).map_or(near, |n| scale(n, r));
                (t, limb)
            }
        };
        Some(Cast {
            inside,
            point,
            depth,
        })
    }

    /// Its colour where `cast` meets it, straight RGB, and how much of it
    /// shows there.
    fn colour(&self, cast: &Cast) -> (Vec3, f64) {
        let colour = [self.color[0], self.color[1], self.color[2]];
        let Some(lighting) = &self.lighting else {
            return (colour, 1.0);
        };
        let m = &lighting.world;
        let column = |c: usize| [m[c][0], m[c][1], m[c][2]];
        let (a, b, c) = (column(0), column(1), column(2));
        let p = cast.point;
        let point = std::array::from_fn(|r| a[r] * p[0] + b[r] * p[1] + c[r] * p[2] + m[3][r]);
        // The inverse transpose of the matrix's turn and stretch carries
        // a normal; its scale does not matter once it is a unit.
        let local = scale(p, 1.0 / self.radius);
        let carried = [cross(b, c), cross(c, a), cross(a, b)];
        let normal: Vec3 = std::array::from_fn(|r| {
            carried[0][r] * local[0] + carried[1][r] * local[1] + carried[2][r] * local[2]
        });
        let normal =
            unit(normal).unwrap_or_else(|| unit(sub(lighting.eye, point)).unwrap_or(local));
        let normal = match dot(a, cross(b, c)) < 0.0 {
            // A mirrored matrix turns the carried normal inside out.
            true => scale(normal, -1.0),
            false => normal,
        };
        let colour = shade::lit(&shade::Under::of(lighting), point, normal, colour);
        let shown = lighting
            .depths
            .map_or(1.0, |depths| depths.share(sub(point, lighting.eye)));
        shade::faded(colour, shown)
    }

    /// The premultiplied px of the sphere at canvas point `(x, y)`, the
    /// centre of a px `px` canvas px wide (how many canvas px one px of the
    /// grid spans), and its depth there.
    fn px(&self, x: f64, y: f64, px: f64) -> Option<(Pixel, f64)> {
        if let Some(sweep) = &self.sweep {
            return self.swept(sweep, x, y, px);
        }
        let cast = self.cast(x, y)?;
        let cover = (0.5 + cast.inside / px).clamp(0.0, 1.0);
        let alpha = self.color[3].clamp(0.0, 1.0) * cover;
        if alpha <= 0.0 {
            return None;
        }
        let (rgb, shown) = self.colour(&cast);
        let a = (alpha * shown) as f32;
        Some((
            [rgb[0] as f32 * a, rgb[1] as f32 * a, rgb[2] as f32 * a, a],
            cast.depth,
        ))
    }

    /// Where the ray through canvas point `(x, y)` meets the part `sweep` of
    /// the sphere, and whether that is its outside.
    fn wall(&self, sweep: &Sweep, x: f64, y: f64) -> Option<(Cast, bool)> {
        let (e, d, _) = self.ray(x, y);
        let meets = meets(e, d, self.radius)?;
        [true, false]
            .into_iter()
            .zip(meets)
            .map(|(outside, depth)| {
                let point = std::array::from_fn(|c| e[c] + depth * d[c]);
                let cast = Cast {
                    inside: f64::INFINITY,
                    point,
                    depth,
                };
                (cast, outside)
            })
            .find(|(cast, _)| cast.depth > 0.0 && sweep.holds(cast.point))
    }

    /// As [`SphereDraw::px`], of the part `sweep` of it: one ray where the px
    /// shows one wall, else the mean of many.
    fn swept(&self, sweep: &Sweep, x: f64, y: f64, px: f64) -> Option<(Pixel, f64)> {
        let whole = |at: &Cast| {
            let (rgb, shown) = self.colour(at);
            let a = (self.color[3].clamp(0.0, 1.0) * shown) as f32;
            [rgb[0] as f32 * a, rgb[1] as f32 * a, rgb[2] as f32 * a, a]
        };
        let middle = self.wall(sweep, x, y);
        let which = |hit: &Option<(Cast, bool)>| hit.map(|(_, outside)| outside);
        let half = px / 2.0;
        let even = [[-half, -half], [half, -half], [-half, half], [half, half]]
            .iter()
            .all(|[dx, dy]| which(&self.wall(sweep, x + dx, y + dy)) == which(&middle));
        if even {
            return middle.map(|(cast, _)| (whole(&cast), cast.depth));
        }
        let mut sum = [0.0; 4];
        let mut depth = middle.map(|(cast, _)| cast.depth);
        for k in 0..SPLIT * SPLIT {
            let [dx, dy] =
                [k % SPLIT, k / SPLIT].map(|k| ((k as f64 + 0.5) / SPLIT as f64 - 0.5) * px);
            if let Some((cast, _)) = self.wall(sweep, x + dx, y + dy) {
                depth.get_or_insert(cast.depth);
                for (sum, c) in sum.iter_mut().zip(whole(&cast)) {
                    *sum += c / (SPLIT * SPLIT) as f32;
                }
            }
        }
        depth.map(|depth| (sum, depth))
    }

    /// The sphere drawn on a `width` by `height` grid, whose px `to_grid`
    /// maps canvas points to: premultiplied colour, nothing where it does
    /// not show.
    pub(crate) fn draw(&self, to_grid: Affine, width: u16, height: u16) -> Pixels {
        let back = to_grid.inverse();
        // How many canvas px a px of the grid spans, its mean side.
        let px = back.determinant().abs().sqrt();
        let w = usize::from(width);
        let span = self.span(to_grid, width, height);
        Pixels::made(width, height, |i| {
            let (gx, gy) = (i % w, i / w);
            if !span.is_some_and(|[x0, y0, x1, y1]| gx >= x0 && gx < x1 && gy >= y0 && gy < y1) {
                return [0.0; 4];
            }
            let at = back * Point::new(gx as f64 + 0.5, gy as f64 + 0.5);
            self.px(at.x, at.y, px).map_or([0.0; 4], |(p, _)| p)
        })
    }

    /// The px of a `width` by `height` grid whose px `to_grid` maps canvas
    /// points to that the sphere may cover, `[x0, y0, x1, y1]` with the
    /// ends left out: the box of the outline of the ball round it,
    /// widened by a px for its edge.
    fn span(&self, to_grid: Affine, width: u16, height: u16) -> Option<[usize; 4]> {
        let whole = [0, 0, usize::from(width), usize::from(height)];
        let on_grid = match self.reach()? {
            Some(bounds) => to_grid.transform_rect_bbox(bounds).inflate(1.0, 1.0),
            None => return Some(whole),
        };
        let clamp = |v: f64, most: usize| v.clamp(0.0, most as f64) as usize;
        let span = [
            clamp(on_grid.x0.floor(), whole[2]),
            clamp(on_grid.y0.floor(), whole[3]),
            clamp(on_grid.x1.ceil(), whole[2]),
            clamp(on_grid.y1.ceil(), whole[3]),
        ];
        (span[0] < span[2] && span[1] < span[3]).then_some(span)
    }

    /// Where on the canvas it may show: the box of the outline of the ball
    /// round it, where the cone of rays that touch the ball meets the
    /// canvas. `None` when it shows nowhere, or when the camera's plane
    /// cuts the ball and its outline is no ellipse.
    pub(crate) fn bounds(&self) -> Option<kurbo::Rect> {
        self.reach().flatten()
    }

    /// As [`SphereDraw::bounds`], `Some(None)` where the outline is no
    /// ellipse and it may show anywhere.
    fn reach(&self) -> Option<Option<kurbo::Rect>> {
        let (c, r) = self.ball()?;
        if c[2] <= r {
            return Some(None);
        }
        let tangents = |across: f64| {
            let a = c[2] * c[2] - r * r;
            let half = (across * across + c[2] * c[2] - r * r).max(0.0).sqrt() * r;
            [(across * c[2] - half) / a, (across * c[2] + half) / a]
        };
        let ([u0, u1], [v0, v1]) = (tangents(c[0]), tangents(c[1]));
        Some(Some(kurbo::Rect::new(
            self.centre[0] + self.zoom * u0,
            self.centre[1] + self.zoom * v0,
            self.centre[0] + self.zoom * u1,
            self.centre[1] + self.zoom * v1,
        )))
    }

    /// The ball the sphere fits in, in the camera's space: its centre and
    /// radius, of the longest axis of its stretch. `None` when its matrix
    /// cannot be undone or it is wholly behind the camera.
    fn ball(&self) -> Option<(Vec3, f64)> {
        let m = &self.from_camera;
        let column = |c: usize| [m[c][0], m[c][1], m[c][2]];
        let (a, b, c) = (column(0), column(1), column(2));
        let det = dot(a, cross(b, c));
        if det == 0.0 || !det.is_finite() {
            return None;
        }
        // The rows of the inverse of the turn and stretch, from camera to
        // own space: the camera's matrix by columns.
        let rows = [cross(b, c), cross(c, a), cross(a, b)].map(|row| scale(row, 1.0 / det));
        let to_camera = |v: Vec3| -> Vec3 { std::array::from_fn(|r| dot(rows[r], v)) };
        let centre = to_camera(scale(column(3), -1.0));
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(to_camera);
        let r = self.radius * stretch(axes);
        (centre[2] >= -r).then_some((centre, r))
    }

    /// How deep the part `sweep` of it is at canvas point `(x, y)`, or as
    /// near to that as half a px.
    fn swept_depth(&self, sweep: &Sweep, x: f64, y: f64) -> Option<f64> {
        let around = [
            [0.0, 0.0],
            [-0.5, -0.5],
            [0.5, -0.5],
            [-0.5, 0.5],
            [0.5, 0.5],
        ];
        around
            .iter()
            .find_map(|[dx, dy]| self.wall(sweep, x + dx, y + dy))
            .map(|(cast, _)| cast.depth)
    }

    /// Its nearness, `1 / depth`, at canvas point `(x, y)`, where it is
    /// met or at the limb nearest; 0 where it is not cast.
    pub(crate) fn nearness(&self, x: f64, y: f64) -> f64 {
        if let Some(sweep) = &self.sweep {
            // At a cut, where its px shows it though its middle does not.
            let near = self.swept_depth(sweep, x, y);
            return near.map_or(0.0, |depth| 1.0 / depth);
        }
        self.cast(x, y)
            .filter(|cast| cast.depth > 0.0)
            .map_or(0.0, |cast| 1.0 / cast.depth)
    }
}

/// How far a matrix whose columns are `axes` stretches any direction at
/// most: its longest column when the columns are square to each other (a
/// turn and a scale, as layers make), else the root of the sum of their
/// squares, which is never less.
pub(crate) fn stretch(axes: [Vec3; 3]) -> f64 {
    let [a, b, c] = axes;
    let lengths = axes.map(shade::length);
    let longest = lengths.into_iter().fold(0.0, f64::max);
    let square = |x: Vec3, y: Vec3| dot(x, y).abs() <= 1e-9 * longest * longest;
    match square(a, b) && square(b, c) && square(a, c) {
        true => longest,
        false => lengths.iter().map(|l| l * l).sum::<f64>().sqrt(),
    }
}

/// Writes what `sphere` is into `h`, for its node's identity
/// ([`crate::identity`]).
pub(crate) fn ident(h: &mut crate::identity::Hasher, sphere: &SphereDraw) {
    let SphereDraw {
        from_camera,
        radius,
        sweep,
        zoom,
        centre,
        color,
        lighting,
    } = sphere;
    from_camera.iter().flatten().for_each(|&x| h.f64(x));
    h.f64(*radius);
    h.option(sweep.as_ref(), Sweep::ident);
    h.f64(*zoom);
    centre.iter().chain(color).for_each(|&x| h.f64(x));
    h.option(lighting.as_deref(), shade::ident);
}

#[cfg(test)]
#[path = "../tests/unit/sphere.rs"]
mod tests;
