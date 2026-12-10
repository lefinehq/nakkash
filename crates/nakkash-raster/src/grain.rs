//! Film grain ([D148]): every pixel's colour moved by a grain that is the
//! same in every render, changed in place on the layer's pixels.
//!
//! The grain is white noise on cells of the layer's own coordinates, each
//! cell an independent standard normal number drawn from the lattice hash
//! the generators share ([`crate::generate::lattice`]), by the Box–Muller
//! transform. It may be softened by a Gaussian, and it changes in time on
//! whole steps of the layer's own time, `rate` a second, so a still grain
//! and a grain that changes every frame are one rule. How much shows at a
//! pixel follows its luma: all of `amount` at mid grey, `shadows` of it at
//! black and `highlights` at white.
//!
//! The grain field is worked out on a grid padded by as far as its blur
//! reaches, so a pixel's grain never depends on how large the grid it is
//! drawn on is, nor on where that grid's edges fall.
//!
//! [D148]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D148-grain-is-seeded-white-noise-on-cells-of-the-layer.md

use std::f32::consts::TAU;

use vello_cpu::kurbo::{Affine, Point};

use crate::blur::{self, Edges};
use crate::colour::number;
use crate::effect::{ParamValue, Space};
use crate::generate::lattice;
use crate::par;
use crate::pixels::Pixels;

/// The smallest grain cell, in px of the layer: the registry's lower
/// bound, so a cell never has no size.
const MIN_SIZE: f32 = 0.1;

/// Added to the layer's time in steps before it is cut to a whole step, so
/// a frame's time that rounding left a hair short of its step still falls
/// in it: frame `n` at `n / fps` with `rate` equal to `fps` is step `n`.
const STEP_SLACK: f64 = 1e-6;

/// How many lattice seeds one `seed` spans: two draws for each of the two
/// pairs of normal numbers a cell takes.
const DRAWS_PER_SEED: u32 = 4;

/// Luma weights, Rec. 601, as `tint` reads them.
const LUMA: [f32; 3] = [0.299, 0.587, 0.114];

/// `grain`'s values on one layer's pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grain {
    /// From pixels of the grid back to the layer's own coordinates.
    pub back: Affine,
    /// The grain's standard deviation, in levels from 0 to 1, before it is
    /// softened.
    pub amount: f32,
    /// The side of a grain cell, in px of the layer.
    pub size: f32,
    /// The standard deviation of the Gaussian that softens the grain, in
    /// pixels of the grid along x and y.
    pub sigma: [f32; 2],
    /// How much each colour channel has a grain of its own, 0 to 1.
    pub chroma: f32,
    /// The share of `amount` at luma 0.
    pub shadows: f32,
    /// The share of `amount` at luma 1.
    pub highlights: f32,
    /// The step of time the grain is drawn for.
    pub step: i32,
    /// Which grain it is.
    pub seed: u32,
}

impl Grain {
    /// The share of `amount` a pixel of luma `luma` shows: straight from
    /// `shadows` at 0 to all of it at one half, then to `highlights` at 1.
    pub fn response(&self, luma: f32) -> f32 {
        let luma = luma.clamp(0.0, 1.0);
        match luma < 0.5 {
            true => self.shadows + (1.0 - self.shadows) * (luma * 2.0),
            false => 1.0 + (self.highlights - 1.0) * ((luma - 0.5) * 2.0),
        }
    }

    /// The grain cell the layer's point `at` lies in.
    pub fn cell(&self, at: Point) -> [i32; 2] {
        let size = f64::from(self.size);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "cells past ±2³¹ only repeat the hash's pattern"
        )]
        [(at.x / size).floor() as i32, (at.y / size).floor() as i32]
    }

    /// The four standard normal numbers of `cell` at this step: the grain
    /// shared by every channel, then one for each of red, green and blue.
    /// Each pair comes from two uniform lattice draws by the Box–Muller
    /// transform, its cosine and its sine.
    pub fn normals(&self, [x, y]: [i32; 2]) -> [f32; 4] {
        let base = self.seed.wrapping_mul(DRAWS_PER_SEED);
        let pair = |first: u32| {
            // The lattice draws from 0 up to but not 1; one less is above
            // 0, so its logarithm is finite.
            let near = 1.0 - lattice([x, y, self.step], base.wrapping_add(first));
            let turn = TAU * lattice([x, y, self.step], base.wrapping_add(first + 1));
            let length = (-2.0 * near.ln()).sqrt();
            [length * turn.cos(), length * turn.sin()]
        };
        let [shared, red] = pair(0);
        let [green, blue] = pair(2);
        [shared, red, green, blue]
    }

    /// How far the softening blur reaches from a pixel along x and y, in
    /// whole pixels of the grid: three box passes, each as wide as its
    /// radius and the pixel beyond it.
    pub fn padding(&self) -> [usize; 2] {
        self.sigma.map(|sigma| match sigma > 0.0 {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a positive reach of a few thousand pixels"
            )]
            true => (3.0 * (blur::gaussian_radius(sigma) + 1.0)).ceil() as usize,
            false => 0,
        })
    }
}

/// [`Grain`] from `grain`'s values in `space`: `amount`, `size`,
/// `softness` (in cells), `chroma`, `shadows`, `highlights`, `rate` and
/// `seed`.
pub(crate) fn grain_plan(values: &[ParamValue], space: &Space) -> Grain {
    let size = number(values, 1).max(MIN_SIZE);
    let softness = number(values, 2) * size;
    let [a, b, c, d, ..] = space.transform.as_coeffs();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "px per layer unit are small numbers"
    )]
    let scale = [a.hypot(b) as f32, c.hypot(d) as f32];
    let rate = f64::from(number(values, 6));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "steps of a film's length fit in 32 bits"
    )]
    let step = (space.time * rate + STEP_SLACK).floor() as i32;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the registry holds a seed to 0 to 100,000"
    )]
    let seed = number(values, 7).round() as u32;
    Grain {
        back: space.transform.inverse(),
        amount: number(values, 0),
        size,
        sigma: scale.map(|s| softness * s),
        chroma: number(values, 3),
        shadows: number(values, 4),
        highlights: number(values, 5),
        step,
        seed,
    }
}

/// The grain field of a `width` by `height` grid, padded by
/// [`Grain::padding`] each way and softened: each pixel the normals of
/// the cell its centre lies in, then blurred.
fn field(plan: &Grain, width: usize, height: usize) -> (Pixels, [usize; 2]) {
    let limit = usize::from(u16::MAX);
    let [px, py] = plan.padding();
    let pad = [
        px.min(limit.saturating_sub(width) / 2),
        py.min(limit.saturating_sub(height) / 2),
    ];
    let size = [width + 2 * pad[0], height + 2 * pad[1]];
    let mut field = Pixels::transparent(
        u16::try_from(size[0]).expect("padded to fit"),
        u16::try_from(size[1]).expect("padded to fit"),
    );
    par::each(field.data_mut(), |i, value| {
        #[expect(
            clippy::cast_precision_loss,
            reason = "grid places are small numbers"
        )]
        let at = Point::new(
            (i % size[0]) as f64 - pad[0] as f64 + 0.5,
            (i / size[0]) as f64 - pad[1] as f64 + 0.5,
        );
        *value = plan.normals(plan.cell(plan.back * at));
    });
    blur::gaussian(&mut field, plan.sigma, Edges::Transparent);
    (field, pad)
}

/// `grain`: each pixel's straight colour moved by `amount` times its
/// luma's response times its grain, held to 0 to 1; alpha is kept. A
/// channel's grain is the shared grain and its own mixed by `chroma`, and
/// scaled back to one standard deviation, so `amount` is the deviation
/// whatever the mix.
pub(crate) fn grain(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = grain_plan(values, space);
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    let (field, [px, py]) = field(&plan, width, height);
    let stride = usize::from(field.width());
    let (shared, own) = (1.0 - plan.chroma, plan.chroma);
    let norm = shared.hypot(own);
    let grains = field.data();
    par::each(pixels.data_mut(), |i, p| {
        let alpha = p[3];
        if alpha.is_nan() || alpha <= 0.0 {
            return;
        }
        let g = grains[(i / width + py) * stride + i % width + px];
        let straight = [p[0] / alpha, p[1] / alpha, p[2] / alpha];
        let luma: f32 = straight.iter().zip(LUMA).map(|(c, w)| c * w).sum();
        let moved = plan.amount * plan.response(luma);
        for c in 0..3 {
            let grain = (shared * g[0] + own * g[c + 1]) / norm;
            p[c] = (straight[c] + moved * grain).clamp(0.0, 1.0) * alpha;
        }
    });
}

#[cfg(test)]
#[path = "../tests/unit/grain.rs"]
mod tests;
