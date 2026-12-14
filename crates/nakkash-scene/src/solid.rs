//! Solids as the paint order sees them ([D161]): the box a solid fills in
//! the camera's space, where it shows on the canvas, and which of it and a
//! plane, a sphere or another solid hides the other. Drawing them is the
//! rasteriser's (`nakkash_raster::solid`).
//!
//! A solid lies within the box of its layer's outline swept back `extrude`
//! px, a convex body of six faces. Two bodies one of these faces parts,
//! each wholly on its own side, are ordered by the side the camera is on:
//! what lies on the camera's side of the face can hide what lies beyond
//! it, never the other way. Where no face parts them, they are resolved px
//! by px ([D131]).
//!
//! [D131]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D131-planes-that-cross-are-resolved-px-by-px.md
//! [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md

use std::cmp::Ordering;

use glam::{DMat4, DVec3};
use kurbo::Rect;

use crate::space::{self, ON_PLANE, View};
use crate::sphere::Ball;

/// The box a solid fills, in the camera's space: the corners of its
/// outline's box at its front, then at its back, each top left first and
/// clockwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slab {
    /// Its eight corners.
    pub corners: [DVec3; 8],
}

impl Slab {
    /// The slab of a node whose matrix to its composition's space is
    /// `world`, its outline within `bounds`, pushed back `extrude` px along
    /// its own Z, seen through `view`.
    pub fn of(view: &View, world: DMat4, bounds: Rect, extrude: f64) -> Slab {
        let front = view.corners(world, bounds);
        let back = view.corners(world * back_of(extrude), bounds);
        Slab {
            corners: [
                front[0], front[1], front[2], front[3], back[0], back[1], back[2], back[3],
            ],
        }
    }

    /// Where it shows on the canvas `view` draws: the box of its front's
    /// and back's outlines; `None` where it shows nowhere.
    pub fn footprint(view: &View, world: DMat4, bounds: Rect, extrude: f64) -> Option<Rect> {
        let mut points = space::outline(view.plane(world), bounds);
        points.extend(space::outline(view.plane(world * back_of(extrude)), bounds));
        space::bbox(&points)
    }

    /// The depth in front of the camera of its middle.
    pub fn depth(&self) -> f64 {
        self.corners.iter().map(|c| c.z).sum::<f64>() / 8.0
    }

    /// Its six faces, each a point on it and its outward normal; none for
    /// a face of no area.
    fn faces(&self) -> Vec<(DVec3, DVec3)> {
        let c = &self.corners;
        let middle = c.iter().copied().sum::<DVec3>() / 8.0;
        let quads = [
            [0, 1, 2, 3],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        quads
            .iter()
            .filter_map(|q| {
                let [a, b, _, d] = q.map(|i| c[i]);
                let n = (b - a).cross(d - a).try_normalize()?;
                let n = match n.dot(a - middle) < 0.0 {
                    true => -n,
                    false => n,
                };
                Some((a, n))
            })
            .collect()
    }

    /// Which of the slab and a body one of the slab's faces parts from it
    /// draws first: `Less` when the slab is behind, `Greater` when it is in
    /// front. `beyond` says whether the body lies wholly outside a face.
    fn parted(&self, beyond: impl Fn(DVec3, DVec3) -> bool) -> Option<Ordering> {
        self.faces().into_iter().find_map(|(at, n)| {
            // The camera, at the origin, on the body's side of the face
            // sees the body in front of the slab.
            beyond(at, n).then(|| match n.dot(-at) > 0.0 {
                true => Ordering::Less,
                false => Ordering::Greater,
            })
        })
    }
}

/// The matrix that moves a node's own space `extrude` px along its Z.
fn back_of(extrude: f64) -> DMat4 {
    DMat4::from_translation(DVec3::new(0.0, 0.0, extrude))
}

/// Whether every one of `points` lies on the outer side of the face at
/// `at` with outward normal `n`, or on it.
fn all_beyond(points: &[DVec3], at: DVec3, n: DVec3) -> bool {
    points.iter().all(|&p| n.dot(p - at) >= -ON_PLANE)
}

/// Which of a slab and a flat rectangle, by its corners in the camera's
/// space, draws first: `Less` when the slab is behind it. The slab wholly
/// on one side of the rectangle's plane, or the rectangle wholly beyond a
/// face of the slab; `None` when neither holds.
pub fn plane_order(slab: &Slab, plane: &[DVec3; 4]) -> Option<Ordering> {
    let parted = |p: &[DVec3; 4]| slab.parted(|at, n| all_beyond(p, at, n));
    parted(plane).or_else(|| {
        // The slab's corners against the rectangle's plane.
        let origin = plane[0];
        let normal = (plane[1] - origin)
            .cross(plane[3] - origin)
            .try_normalize()?;
        let towards = normal.dot(-origin);
        if towards.abs() <= ON_PLANE {
            return None;
        }
        let normal = if towards < 0.0 { -normal } else { normal };
        let offs = slab.corners.map(|c| normal.dot(c - origin));
        match (
            offs.iter().all(|&o| o >= -ON_PLANE),
            offs.iter().all(|&o| o <= ON_PLANE),
        ) {
            // On the camera's side of the plane: in front.
            (true, false) => Some(Ordering::Greater),
            (false, true) => Some(Ordering::Less),
            // Within the plane: the list decides.
            (true, true) => Some(Ordering::Equal),
            (false, false) => None,
        }
    })
}

/// Which of a slab and a ball draws first: `Less` when the slab is behind
/// it; `None` when no face of the slab parts them.
pub fn ball_order(slab: &Slab, ball: &Ball) -> Option<Ordering> {
    slab.parted(|at, n| n.dot(ball.centre - at) >= ball.radius - ON_PLANE)
}

/// Which of two slabs draws first: `Less` when `a` is behind `b`; `None`
/// when no face of either parts them.
pub fn slab_order(a: &Slab, b: &Slab) -> Option<Ordering> {
    a.parted(|at, n| all_beyond(&b.corners, at, n)).or_else(|| {
        b.parted(|at, n| all_beyond(&a.corners, at, n))
            .map(Ordering::reverse)
    })
}

#[cfg(test)]
#[path = "../tests/unit/solid.rs"]
mod tests;
