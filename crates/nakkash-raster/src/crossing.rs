//! Planes that cross, resolved px by px ([D131]).
//!
//! Each plane of a crossing group is drawn alone onto the canvas's grid
//! ([`Plane::pixels`]), and its depth at any point of the canvas is known
//! exactly: through the inverse of its projection a canvas point maps back
//! onto the plane with a third coordinate of `1 / w`, its nearness, which
//! is affine across the canvas. At each px the planes that cover it are
//! laid farthest first, so where two planes cross, each hides the other
//! on its own side of the line where they meet.
//!
//! - **Ties.** Two planes whose nearness differs by at most [`TIE`] of the
//!   larger are one plane at that point, and keep the group's order: the
//!   later is laid over the earlier, as two layers in one plane are.
//! - **Edges.** Where the order at a px's four corners and its centre is
//!   one order, the px is laid once. Where it changes inside the px, the
//!   line where the planes meet runs through it, and the px is the mean of
//!   [`SUBSAMPLES`] × [`SUBSAMPLES`] points across it, each laid in its own
//!   order, so the meeting line is smoothed as an outline's edge is.
//!
//! - **Spheres.** A sphere's nearness is `1 / depth` of where the ray
//!   through the point meets it, or meets its limb nearest, exact at any
//!   point ([D160]); it takes part as a plane does.
//!
//! [D131]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D131-planes-that-cross-are-resolved-px-by-px.md
//! [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md

use kurbo::{Affine, Point};

use crate::blend::BlendMode;
use crate::pixels::{Pixel, Pixels};

/// How close, as a share of the larger, two nearnesses are to be one
/// depth: a millionth, 0.002 px at a depth of 2,000 px, far under the
/// gap of any two layers laid apart on purpose and far over the rounding
/// of two matrices that place one plane.
pub(crate) const TIE: f64 = 1e-6;

/// Points across each side of a px the meeting line of two planes runs
/// through.
pub(crate) const SUBSAMPLES: usize = 4;

/// One plane of a crossing group.
pub(crate) struct Plane {
    /// What it draws, laid onto the canvas's grid, before its opacity.
    pub(crate) pixels: Pixels,
    /// Its opacity, 0 to 1.
    pub(crate) opacity: f32,
    /// Its nearness at each point of the canvas.
    pub(crate) nearness: Nearness,
}

/// How near a member of a crossing group is at a point of the canvas: `1 /
/// w`, with `w` its depth in front of the camera.
pub(crate) enum Nearness {
    /// A plane's, `n[0]·x + n[1]·y + n[2]` at `(x, y)`: the last row of
    /// the inverse of its map to the canvas.
    Flat([f64; 3]),
    /// A sphere's, cast at the point its second maps the canvas's px to.
    Sphere(Box<crate::SphereDraw>, Affine),
    /// A solid's, of the face the ray through the px meets ([D161]).
    ///
    /// [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md
    Solid(Box<crate::solid::Caster>),
}

impl Plane {
    fn nearness_at(&self, x: f64, y: f64) -> f64 {
        match &self.nearness {
            Nearness::Flat([a, b, c]) => a * x + b * y + c,
            Nearness::Sphere(sphere, back) => {
                let at = *back * Point::new(x, y);
                sphere.nearness(at.x, at.y)
            }
            Nearness::Solid(solid) => solid.nearness_on_grid(x, y),
        }
    }
}

/// The planes of a group, each laid onto a `width` by `height` grid,
/// composited px by px, the farthest first: what the group lays on the
/// canvas.
pub(crate) fn composite(planes: &[Plane], width: u16, height: u16) -> Pixels {
    let w = usize::from(width);
    Pixels::made(width, height, |i| {
        let covering: Vec<usize> = (0..planes.len())
            .filter(|&k| planes[k].pixels.data()[i][3] > 0.0 && planes[k].opacity > 0.0)
            .collect();
        let (x, y) = ((i % w) as f64, (i / w) as f64);
        match covering.len() {
            0 => [0.0; 4],
            1 => laid(planes, &covering, i),
            _ => {
                let centre = order(planes, &covering, x + 0.5, y + 0.5);
                let corners = [(x, y), (x + 1.0, y), (x, y + 1.0), (x + 1.0, y + 1.0)];
                if corners
                    .iter()
                    .all(|&(cx, cy)| order(planes, &covering, cx, cy) == centre)
                {
                    return laid(planes, &centre, i);
                }
                let step = 1.0 / SUBSAMPLES as f64;
                let mut sum = [0.0_f32; 4];
                for sy in 0..SUBSAMPLES {
                    for sx in 0..SUBSAMPLES {
                        let at = order(
                            planes,
                            &covering,
                            x + (sx as f64 + 0.5) * step,
                            y + (sy as f64 + 0.5) * step,
                        );
                        let p = laid(planes, &at, i);
                        for c in 0..4 {
                            sum[c] += p[c];
                        }
                    }
                }
                let n = (SUBSAMPLES * SUBSAMPLES) as f32;
                sum.map(|v| v / n)
            }
        }
    })
}

/// The planes of `covering`, in the group's order, sorted the farthest
/// first at `(x, y)`; ties keep the group's order. An insertion sort: the
/// tie makes the comparison no total order, which a library sort may
/// refuse, and a px is covered by few planes.
fn order(planes: &[Plane], covering: &[usize], x: f64, y: f64) -> Vec<usize> {
    let near: Vec<f64> = covering
        .iter()
        .map(|&k| planes[k].nearness_at(x, y))
        .collect();
    let mut at: Vec<usize> = Vec::with_capacity(covering.len());
    for slot in 0..covering.len() {
        // After every plane at least as far as it, or tied with it.
        let mut place = at.len();
        while place > 0 {
            let before = at[place - 1];
            let (a, b) = (near[before], near[slot]);
            let tie = (a - b).abs() <= TIE * a.abs().max(b.abs());
            if tie || a <= b {
                break;
            }
            place -= 1;
        }
        at.insert(place, slot);
    }
    at.into_iter().map(|slot| covering[slot]).collect()
}

/// The px `i` of the planes `order`, laid in that order over nothing, each
/// at its opacity, as the float canvas lays a layer.
fn laid(planes: &[Plane], order: &[usize], i: usize) -> Pixel {
    order.iter().fold([0.0; 4], |below, &k| {
        let plane = &planes[k];
        let [r, g, b, a] = plane.pixels.data()[i];
        let a = a.clamp(0.0, 1.0);
        let o = plane.opacity.clamp(0.0, 1.0);
        let within = |c: f32| c.clamp(0.0, a) * o;
        BlendMode::Normal.lay(below, [within(r), within(g), within(b), a * o])
    })
}

#[cfg(test)]
#[path = "../tests/unit/crossing.rs"]
mod tests;
