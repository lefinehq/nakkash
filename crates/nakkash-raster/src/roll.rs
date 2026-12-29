//! Layers rolled round a cylinder ([D462]): what a 3D layer draws, wound
//! round an upright cylinder it touches along its middle, and cast px by px
//! as the camera sees it, the far side through what the near one leaves
//! clear.
//!
//! In the layer's own space the cylinder stands behind its plane: its axis
//! runs down behind the middle of the layer's box, as far back as it is
//! round, so a point `s` px right of the middle lies `s / radius` round it.
//!
//! [D462]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D462-a-3d-layer-may-be-rolled-round-a-cylinder.md

use kurbo::{Affine, Point, Rect};

use crate::pixels::{Pixel, Pixels};
use crate::shade::{self, Lighting, Vec3, length};

/// How a layer is rolled, and how the canvas's rays reach its own space.
#[derive(Debug, Clone, PartialEq)]
pub struct RollDraw {
    /// From the camera's space, whose origin is the camera, X right, Y
    /// down and Z the way it looks, to the layer's own space: a 4 × 4
    /// matrix by columns.
    pub from_camera: [[f64; 4]; 4],
    /// The way back, from the layer's own space to the camera's.
    pub to_camera: [[f64; 4]; 4],
    /// The camera's zoom.
    pub zoom: f64,
    /// Where the camera's axis meets the canvas.
    pub centre: [f64; 2],
    /// From the coordinates the layer's projection lands in (its parent's)
    /// to the canvas the camera sees.
    pub from_parent: Affine,
    /// The box that is rolled, in the layer's own space.
    pub bounds: Rect,
    /// How far round its width goes, in radians, away from the camera at
    /// its sides; less than 0 towards it.
    pub turn: f64,
    /// How far in front of the camera it starts to show, in px along the
    /// way it looks.
    pub near: f64,
}

/// How many points a px is cast at, each way.
const CASTS: usize = 3;
/// How many places round the cylinder, and down it, are asked how large
/// they are seen.
const PROBES: (usize, usize) = (48, 8);
/// The nearest to the camera, in shares of its zoom, a place is asked.
const NEAREST: f64 = 0.02;

impl RollDraw {
    /// How far the cylinder's side is from its axis; less than 0 for one in
    /// front of the layer's plane.
    fn radius(&self) -> f64 {
        self.bounds.width() / self.turn
    }

    /// How many px of the canvas one of the layer is as large as, where it is
    /// seen largest; `None` where none of it is seen.
    pub(crate) fn density(&self, width: u16, height: u16) -> Option<f64> {
        let m = &self.to_camera;
        let column = |c: usize| [m[c][0], m[c][1], m[c][2]];
        let stretch = length(column(0)).max(length(column(1)));
        let (r, middle) = (self.radius(), self.bounds.center().x);
        // A little past the canvas too: a place is seen between two asked.
        let on = |at: f64, side: u16| {
            let side = f64::from(side);
            (-side / 2.0..=side * 1.5).contains(&at)
        };
        let (round, down) = PROBES;
        let mut most: Option<f64> = None;
        for i in 0..=round {
            let (sin, cos) = (self.turn * (i as f64 / round as f64 - 0.5)).sin_cos();
            for j in 0..=down {
                let y = self.bounds.y0 + self.bounds.height() * j as f64 / down as f64;
                let p = [middle + r * sin, y, r * (1.0 - cos)];
                let at: Vec3 = std::array::from_fn(|k| {
                    m[0][k] * p[0] + m[1][k] * p[1] + m[2][k] * p[2] + m[3][k]
                });
                let depth = at[2];
                if depth < self.near.max(NEAREST * self.zoom) {
                    continue;
                }
                let [x, y] = [0, 1].map(|k| at[k] / depth * self.zoom + self.centre[k]);
                if on(x, width) && on(y, height) {
                    let large = self.zoom / depth * stretch;
                    most = Some(most.map_or(large, |most| most.max(large)));
                }
            }
        }
        most.filter(|most| most.is_finite() && *most > 0.0)
    }

    /// What it shows on a `width` by `height` grid whose px `to_view` maps
    /// to the canvas the camera sees: `drawing`, the layer's own on a buffer
    /// `local` maps its coordinates to, lit by `lighting`.
    pub(crate) fn draw(
        &self,
        drawing: &Pixels,
        local: Affine,
        to_view: Affine,
        lighting: Option<&Lighting>,
        (width, height): (u16, u16),
    ) -> Pixels {
        let w = usize::from(width);
        let step = 1.0 / CASTS as f64;
        Pixels::made(width, height, |i| {
            let (gx, gy) = ((i % w) as f64, (i / w) as f64);
            let mut sum = [0.0_f32; 4];
            for k in 0..CASTS * CASTS {
                let at = [k % CASTS, k / CASTS].map(|n| (n as f64 + 0.5) * step);
                let at = to_view * Point::new(gx + at[0], gy + at[1]);
                let seen = self.seen(at, drawing, local, lighting);
                for (sum, c) in sum.iter_mut().zip(seen) {
                    *sum += c;
                }
            }
            sum.map(|c| c / (CASTS * CASTS) as f32)
        })
    }

    /// The premultiplied colour the canvas point `at` shows: the near side
    /// over the far one.
    fn seen(
        &self,
        at: Point,
        drawing: &Pixels,
        local: Affine,
        lighting: Option<&Lighting>,
    ) -> Pixel {
        let m = &self.from_camera;
        let (u, v) = (
            (at.x - self.centre[0]) / self.zoom,
            (at.y - self.centre[1]) / self.zoom,
        );
        let e: Vec3 = std::array::from_fn(|r| m[3][r]);
        let d: Vec3 = std::array::from_fn(|r| m[0][r] * u + m[1][r] * v + m[2][r]);
        let (r, middle) = (self.radius(), self.bounds.center().x);
        // Across the axis: |(x − middle, z − r)| = |r|.
        let (px, pz) = (e[0] - middle, e[2] - r);
        let (a, b, c) = (
            d[0] * d[0] + d[2] * d[2],
            px * d[0] + pz * d[2],
            px * px + pz * pz - r * r,
        );
        let inside = b * b - a * c;
        if a <= 0.0 || inside.is_nan() || inside <= 0.0 {
            return [0.0; 4];
        }
        let root = inside.sqrt();
        let mut out = [0.0_f32; 4];
        for t in [(-b + root) / a, (-b - root) / a] {
            if t <= self.near.max(0.0) {
                continue;
            }
            let point: Vec3 = std::array::from_fn(|c| e[c] + t * d[c]);
            let (sin, cos) = ((point[0] - middle) / r, 1.0 - point[2] / r);
            let across = middle + r * sin.atan2(cos);
            if !(self.bounds.x0..=self.bounds.x1).contains(&across)
                || !(self.bounds.y0..=self.bounds.y1).contains(&point[1])
            {
                continue;
            }
            let read = local * Point::new(across, point[1]);
            let p = drawing.sample(read.x, read.y);
            if p[3] <= 0.0 {
                continue;
            }
            let (rgb, shown) = match lighting {
                None => ([p[0], p[1], p[2]], 1.0),
                Some(lighting) => {
                    let straight = std::array::from_fn(|c| f64::from(p[c] / p[3]));
                    let normal = [sin, 0.0, -cos];
                    let (rgb, shown) = shade::shade_local(lighting, point, normal, straight, false);
                    (rgb.map(|c| c as f32 * p[3]), shown as f32)
                }
            };
            let alpha = p[3] * shown;
            let over = [rgb[0] * shown, rgb[1] * shown, rgb[2] * shown, alpha];
            out = std::array::from_fn(|c| over[c] + out[c] * (1.0 - alpha));
        }
        out
    }
}

/// Writes what `roll` is into `h`, for its layer's identity
/// ([`crate::identity`]).
pub(crate) fn ident(h: &mut crate::identity::Hasher, roll: &RollDraw) {
    let RollDraw {
        from_camera,
        // It says the same.
        to_camera: _,
        zoom,
        centre,
        from_parent,
        bounds,
        turn,
        near,
    } = roll;
    from_camera.iter().flatten().for_each(|&x| h.f64(x));
    centre.iter().for_each(|&x| h.f64(x));
    h.affine(*from_parent);
    for x in [
        *zoom, *turn, *near, bounds.x0, bounds.y0, bounds.x1, bounds.y1,
    ] {
        h.f64(x);
    }
}

#[cfg(test)]
#[path = "../tests/unit/roll.rs"]
mod tests;
