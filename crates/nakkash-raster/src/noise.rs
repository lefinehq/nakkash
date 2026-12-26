//! `add-noise`: every pixel's colour moved by a random amount, drawn afresh
//! for every moment of the layer's own time ([D153]).
//! ([D153]).
//!
//! The draws are hashed, never taken from a generator that runs: from the
//! layer px a pixel shows, the moment, a seed and the channel. The same
//! frame is the same bits on any number of threads and in any run, and a
//! pattern sticks to the layer as it moves, one draw a px of the layer.
//!
//! [D153]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D153-noise-moves-each-level-by-a-hashed-draw-for-each-moment.md

use crate::colour::{choice, number};
use crate::effect::{ParamValue, Space};
use crate::generate::lattice;
use crate::par;
use crate::pixels::Pixels;

/// Mixed into a moment's seed, so `add-noise` draws apart from the other
/// hashed effects.
const NOISE_SEED: u64 = 0x6E6F_6973_6532_0000;

/// What happens to a level that noise moves past black or white.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clipping {
    /// It is held at black or white.
    Clip,
    /// It comes round from the other end: a level a little past white
    /// becomes a little above black, as the original's levels wrap when
    /// it does not clip them.
    Wrap,
}

/// `add-noise`'s plan: each colour level of a pixel moved by half `amount`
/// times a draw between -1 and 1, so the moves span `amount` in all ([D198]),
/// one draw for all three channels or one for each.
///
/// [D198]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D198-noise-spreads-its-amount-across-both-sides.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Noise {
    /// How wide the moves spread in all, 0 to 1: a draw of 1 moves a level
    /// up by half of it, a draw of -1 down by half.
    pub amount: f32,
    /// Whether each channel draws its own (colour noise), or all three
    /// share one, so the noise is grey.
    pub color: bool,
    /// What happens past black and white.
    pub clipping: Clipping,
    /// The seed of this moment's draws: [`Noise::moment_seed`].
    pub seed: u32,
}

impl Noise {
    /// The seed of the draws at `time`, the layer's own time in seconds,
    /// with the effect's own `seed`: a different pattern at every moment
    /// and for every seed, the same for the same pair. `-0` is `0`.
    pub fn moment_seed(time: f64, seed: u32) -> u32 {
        let mut h = (time + 0.0).to_bits() ^ NOISE_SEED ^ u64::from(seed).rotate_left(32);
        // SplitMix64's finaliser: every bit of the time and the seed
        // reaches every bit of the result.
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= h >> 31;
        (h ^ (h >> 32)) as u32
    }

    /// The draw for channel `channel` of the layer px `at`, -1 to 1.
    pub fn draw(&self, [x, y]: [i32; 2], channel: i32) -> f32 {
        2.0 * lattice([x, y, channel], self.seed) - 1.0
    }

    /// How far the red, green and blue levels of the layer px `at` move:
    /// at most half the amount either way.
    pub fn offsets(&self, at: [i32; 2]) -> [f32; 3] {
        let half = 0.5 * self.amount;
        match self.color {
            true => std::array::from_fn(|c| half * self.draw(at, c as i32)),
            false => [half * self.draw(at, 0); 3],
        }
    }

    /// `level` moved by `offset`, clipped or wrapped back into 0 to 1. A
    /// move is at most a half, so one wrap brings any level back.
    pub fn moved(&self, level: f32, offset: f32) -> f32 {
        let moved = level + offset;
        match self.clipping {
            Clipping::Clip => moved.clamp(0.0, 1.0),
            Clipping::Wrap if moved > 1.0 => moved - 1.0,
            Clipping::Wrap if moved < 0.0 => moved + 1.0,
            Clipping::Wrap => moved,
        }
    }
}

/// [`Noise`] from `add-noise`'s values at the layer's time in `space`.
pub(crate) fn noise_plan(values: &[ParamValue], space: &Space) -> Noise {
    // The registry holds a seed to 0 to 100,000.
    let seed = number(values, 1).round() as u32;
    Noise {
        amount: number(values, 0),
        seed: Noise::moment_seed(space.time, seed),
        color: choice(values, 2) == 0,
        clipping: match choice(values, 3) {
            0 => Clipping::Clip,
            _ => Clipping::Wrap,
        },
    }
}

/// Whether `add-noise` wraps straight colour levels across 0/1 so 8-bit input
/// rounding jumps past `fast` quality's two-level bound ([D435]).
///
/// [D435]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D435-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn add_noise_steep(values: &[ParamValue]) -> bool {
    number(values, 0) > 0.0 && choice(values, 3) != 0
}

/// `add-noise`: each straight colour level moved by [`Noise::offsets`] of
/// the layer px the pixel's centre shows, and clipped or wrapped; alpha,
/// and pixels with none, are kept.
pub(crate) fn noise(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = noise_plan(values, space);
    let back = space.to_layer();
    // No amount moves nothing, and a transform with no inverse shows no
    // px of the layer.
    if plan.amount <= 0.0 || !back.is_finite() {
        return;
    }
    let width = usize::from(pixels.width());
    par::each(pixels.data_mut(), |i, pixel| {
        let alpha = pixel[3];
        if alpha <= 0.0 {
            return;
        }
        let at = back.pixel(i % width, i / width);
        // A px of the layer past ±2³¹ draws as the last one.
        let offsets = plan.offsets([at.x.floor() as i32, at.y.floor() as i32]);
        for c in 0..3 {
            pixel[c] = plan.moved(pixel[c] / alpha, offsets[c]) * alpha;
        }
    });
}

#[cfg(test)]
#[path = "../tests/unit/noise.rs"]
mod tests;
