//! Spheres as the paint order sees them ([D160]): where one shows on the
//! canvas, and which of a sphere and a plane, or of two spheres, hides the
//! other. Drawing them is the rasteriser's (`nakkash_raster::sphere`).
//!
//! [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md

use std::cmp::Ordering;

use glam::{DMat4, DVec3};
use kurbo::Rect;

use crate::space::{NEAR, ON_PLANE, View};

/// How far a footprint reaches when the sphere's outline is no ellipse
/// (the camera's plane cuts the sphere), in px each way: all of any
/// canvas.
const EVERYWHERE: f64 = 1e9;

/// A sphere in the camera's space, whose origin is the camera: its centre
/// and a radius it fits in. A sphere stretched by a scale that is not even
/// is an ellipsoid; its ball is a sphere round it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ball {
    /// Its centre in the camera's space.
    pub centre: DVec3,
    /// The radius it fits in, in px of the camera's space.
    pub radius: f64,
}

impl Ball {
    /// The ball of a sphere of `radius` round the origin of a node whose
    /// matrix to the composition's space is `world`, seen through `view`.
    pub fn of(view: &View, world: DMat4, radius: f64) -> Ball {
        let m = view.matrix * world;
        let axes = [m.x_axis, m.y_axis, m.z_axis].map(|axis| axis.truncate());
        let lengths = axes.map(DVec3::length);
        let longest = lengths.into_iter().fold(0.0, f64::max);
        // Axes square to each other (a turn and a scale, as layers make)
        // stretch no direction past the longest; others, a shear from a
        // parent, by no more than the root of the sum of their squares.
        let square = |a: DVec3, b: DVec3| a.dot(b).abs() <= 1e-9 * longest * longest;
        let [x, y, z] = axes;
        let stretch = match square(x, y) && square(y, z) && square(x, z) {
            true => longest,
            false => lengths.iter().map(|l| l * l).sum::<f64>().sqrt(),
        };
        Ball {
            centre: m.transform_point3(DVec3::ZERO),
            radius: radius * stretch,
        }
    }

    /// Its power from the camera: the square of the distance to its centre
    /// less the square of its radius. Of two balls apart, the one of the
    /// lower power is in front wherever both show.
    pub fn power(&self) -> f64 {
        self.centre.length_squared() - self.radius * self.radius
    }

    /// Where it shows on the canvas `view` draws: the box of its outline,
    /// the ellipse where the cone of rays that touch it meets the canvas.
    /// `None` when it shows nowhere: wholly behind the camera, or round it.
    /// When the camera's plane cuts it, its outline is no ellipse and the
    /// box is everywhere.
    pub fn footprint(&self, view: &View) -> Option<Rect> {
        let DVec3 { x, y, z } = self.centre;
        let r = self.radius;
        if self.power() <= 0.0 || z < -r {
            return None;
        }
        if z <= r + NEAR {
            return Some(Rect::new(-EVERYWHERE, -EVERYWHERE, EVERYWHERE, EVERYWHERE));
        }
        let [x0, x1] = tangents(x, z, r);
        let [y0, y1] = tangents(y, z, r);
        let (zoom, c) = (view.zoom, view.centre);
        Some(Rect::new(
            c.x + zoom * x0,
            c.y + zoom * y0,
            c.x + zoom * x1,
            c.y + zoom * y1,
        ))
    }
}

/// The two slopes `u` (across over depth) of the lines through the camera
/// that touch a ball whose centre is `across` to the side and `z` deep,
/// of radius `r`, with `z > r`: the roots of
/// `(z² − r²)u² − 2·across·z·u + across² − r² = 0`, lower first.
fn tangents(across: f64, z: f64, r: f64) -> [f64; 2] {
    let a = z * z - r * r;
    let half = (across * across + z * z - r * r).max(0.0).sqrt() * r;
    [(across * z - half) / a, (across * z + half) / a]
}

/// Which of a flat rectangle, by its corners in the camera's space, and a
/// ball draws first so the nearer hides the other: `Less` when the
/// rectangle is behind the ball, `Greater` when it is in front. A ball
/// wholly on one side of the rectangle's plane is in front of it or behind
/// it wherever both show. `None` when the plane cuts the ball, or is seen
/// edge-on: the two are resolved px by px.
pub fn plane_order(plane: &[DVec3; 4], ball: &Ball) -> Option<Ordering> {
    let origin = plane[0];
    let normal = (plane[1] - origin)
        .cross(plane[3] - origin)
        .try_normalize()?;
    let normal = match normal.dot(-origin) {
        towards if towards.abs() <= ON_PLANE => return None,
        towards if towards < 0.0 => -normal,
        _ => normal,
    };
    let off = normal.dot(ball.centre - origin);
    match off {
        off if off > ball.radius + ON_PLANE => Some(Ordering::Less),
        off if off < -(ball.radius + ON_PLANE) => Some(Ordering::Greater),
        _ => None,
    }
}

/// Which of two balls draws first: `Less` when `a` is behind `b`,
/// `Greater` when it is in front, `Equal` when neither is. Two balls apart
/// are ordered by their power from the camera, which holds wherever both
/// show; `None` when they meet, to be resolved px by px.
pub fn ball_order(a: &Ball, b: &Ball) -> Option<Ordering> {
    let apart = a.centre.distance(b.centre) > a.radius + b.radius + ON_PLANE;
    apart.then(|| b.power().total_cmp(&a.power()))
}

#[cfg(test)]
#[path = "../tests/unit/sphere.rs"]
mod tests;
