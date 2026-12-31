//! `simplex-noise`: gradient noise on a lattice of simplices, summed in
//! layers of twice the detail and half the weight ([D465]). It is the noise
//! Ken Perlin described in 2001, on the permutation he published, with a
//! kernel as wide as the lattice allows.
//!
//! A cell of the lattice is `scale-x` px by `scale-y` px, counted to the
//! right and up from `center`, and turned by `rotation`; `depth` goes
//! through a third dimension. The layer numbered `n` from 0 reads the
//! lattice at `2^n` times its point, `50.3 n` further along every axis, and
//! weighs `2^-n`. `detail` says how many layers there are, and a fraction
//! of it weighs the last.
//!
//! [D465]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D465-simplex-noise-and-what-it-is-for.md

use vello_cpu::kurbo::Point;

use crate::colour::{choice, number, rgb};
use crate::effect::{ParamValue, Space};
use crate::generate::{alpha, each_in_layer, point};
use crate::pixels::Pixels;

/// The square of how far a corner of the lattice reaches: 0.3 times the
/// square root of 3.
const REACH: f64 = 0.519_615_242_270_663_2;
/// What brings the sum of the four corners to half of -1 to 1.
const HEIGHT: f64 = 33.284_057_58 / 2.0;
/// How far along every axis each layer lies from the one before.
const APART: f64 = 50.3;
/// The most layers that are summed: what more would add is less than a
/// shade of 16 bits.
const MOST_LAYERS: f64 = 20.0;

/// The slopes a corner may have. The last four fill the 16 places of a hash
/// of four bits.
const SLOPES: [[f64; 3]; 16] = [
    [0.0, 1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, 1.0],
    [0.0, -1.0, -1.0],
    [1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, 1.0],
    [-1.0, 0.0, -1.0],
    [1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, 1.0],
];

/// Perlin's permutation of the numbers below 256.
#[rustfmt::skip]
const PERMUTATION: [u8; 256] = [
    151, 160, 137, 91, 90, 15, 131, 13, 201, 95, 96, 53, 194, 233, 7, 225,
    140, 36, 103, 30, 69, 142, 8, 99, 37, 240, 21, 10, 23, 190, 6, 148,
    247, 120, 234, 75, 0, 26, 197, 62, 94, 252, 219, 203, 117, 35, 11, 32,
    57, 177, 33, 88, 237, 149, 56, 87, 174, 20, 125, 136, 171, 168, 68, 175,
    74, 165, 71, 134, 139, 48, 27, 166, 77, 146, 158, 231, 83, 111, 229, 122,
    60, 211, 133, 230, 220, 105, 92, 41, 55, 46, 245, 40, 244, 102, 143, 54,
    65, 25, 63, 161, 1, 216, 80, 73, 209, 76, 132, 187, 208, 89, 18, 169,
    200, 196, 135, 130, 116, 188, 159, 86, 164, 100, 109, 198, 173, 186, 3, 64,
    52, 217, 226, 250, 124, 123, 5, 202, 38, 147, 118, 126, 255, 82, 85, 212,
    207, 206, 59, 227, 47, 16, 58, 17, 182, 189, 28, 42, 223, 183, 170, 213,
    119, 248, 152, 2, 44, 154, 163, 70, 221, 153, 101, 155, 167, 43, 172, 9,
    129, 22, 39, 253, 19, 98, 108, 110, 79, 113, 224, 232, 178, 185, 112, 104,
    218, 246, 97, 228, 251, 34, 242, 193, 238, 210, 144, 12, 191, 179, 162, 241,
    81, 51, 145, 235, 249, 14, 239, 107, 49, 192, 214, 31, 181, 199, 106, 157,
    184, 84, 204, 176, 115, 121, 50, 45, 127, 4, 150, 254, 138, 236, 205, 93,
    222, 114, 67, 29, 24, 72, 243, 141, 128, 195, 78, 66, 215, 61, 156, 180,
];

/// The slope of the corner `[i, j, k]` of the lattice.
fn slope([i, j, k]: [i64; 3]) -> [f64; 3] {
    let place =
        |at: i64, more: u8| PERMUTATION[(at.rem_euclid(256) as usize + usize::from(more)) % 256];
    SLOPES[usize::from(place(k, place(j, place(i, 0))) & 15)]
}

/// One layer of the noise at `[x, y, z]`, from about -0.5 to 0.5.
pub(crate) fn layer([x, y, z]: [f64; 3]) -> f64 {
    let skew = (x + y + z) / 3.0;
    let cell = [x, y, z].map(|v| (v + skew).floor());
    let back = cell.iter().sum::<f64>() / 6.0;
    let near = [x - cell[0] + back, y - cell[1] + back, z - cell[2] + back];
    // The axes in the order the way from the near corner to the far one
    // takes them, the longest first.
    let [a, b, c] = near;
    let rank = [
        u8::from(a >= b) + u8::from(a >= c),
        u8::from(a < b) + u8::from(b >= c),
        u8::from(a < c) + u8::from(b < c),
    ];
    let mut sum = 0.0;
    for step in 0..4u8 {
        let on = rank.map(|rank| rank + step >= 3);
        let shift = f64::from(step) / 6.0;
        let away: [f64; 3] =
            std::array::from_fn(|axis| near[axis] - f64::from(u8::from(on[axis])) + shift);
        let left = REACH - away.iter().map(|v| v * v).sum::<f64>();
        if left <= 0.0 {
            continue;
        }
        let corner = std::array::from_fn(|axis| cell[axis] as i64 + i64::from(on[axis]));
        let rise: f64 = slope(corner).iter().zip(away).map(|(s, v)| s * v).sum();
        sum += left.powi(4) * rise;
    }
    HEIGHT * sum
}

/// `detail` layers of the noise at `p`; `folded` turns what is below the
/// middle of each up.
fn layers(p: [f64; 3], detail: f64, folded: bool) -> f64 {
    let detail = detail.min(MOST_LAYERS);
    let mut sum = 0.0;
    let (mut times, mut weight) = (1.0, 1.0);
    for n in 0..detail.ceil().max(0.0) as u32 {
        let n = f64::from(n);
        let level = layer(p.map(|v| v * times + APART * n));
        let share = weight * (detail - n).min(1.0);
        sum += share * if folded { 2.0 * level.abs() } else { level };
        times *= 2.0;
        weight /= 2.0;
    }
    sum
}

/// `simplex-noise`, from its values: `scale-x`, `scale-y`, `center`,
/// `rotation`, `depth`, `detail`, `contrast`, `brightness`, `low`, `high`,
/// `layers`, `polarity`.
pub(crate) fn simplex_noise(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let wide = |at: usize| f64::from(number(values, at));
    let cell = [0, 1].map(|at| wide(at).max(1e-3));
    let center = point(values, 2).map(f64::from);
    // Turned with the clock on a picture whose y goes down is turned
    // against it where y goes up.
    let (sin, cos) = (-wide(3)).to_radians().sin_cos();
    let [depth, detail, contrast, brightness] = [4, 5, 6, 7].map(wide);
    let folded = choice(values, 10) == 1;
    let invert = choice(values, 11) == 1;
    let ends = [8, 9].map(|at| {
        let (color, a) = (rgb(values, at), alpha(values, at));
        [color[0] * a, color[1] * a, color[2] * a, a]
    });
    let middle = if folded { 0.0 } else { 0.5 };
    let inv = space.transform.inverse();
    each_in_layer(pixels, space.to_layer(), |_, _, [column, row]| {
        let p = inv * Point::new(f64::from(column) + 0.5, f64::from(row) + 0.5);
        let x = (p.x - center[0]) / cell[0];
        let y = (center[1] - p.y) / cell[1];
        let p = [x * cos + y * sin, y * cos - x * sin, depth];
        let level = middle + layers(p, detail, folded) * contrast + brightness;
        let level = level.clamp(0.0, 1.0) as f32;
        let level = if invert { 1.0 - level } else { level };
        // Mixed as they cover, so a colour that is clear adds nothing.
        let [r, g, b, a]: [f32; 4] =
            std::array::from_fn(|i| ends[0][i] + (ends[1][i] - ends[0][i]) * level);
        if a <= 0.0 {
            return [0.0; 4];
        }
        [r / a, g / a, b / a, a]
    });
}

#[cfg(test)]
#[path = "../tests/unit/simplex.rs"]
mod tests;
