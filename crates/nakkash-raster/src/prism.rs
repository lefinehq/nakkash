//! `prism`: the layer's light drawn out along rays from a point, each
//! colour as far as a prism throws it, so edges fringe from blue at the
//! picture through red and green back to blue ([D460]).
//!
//! Every pixel reads the layer at [`STEPS`] points from itself towards
//! `center`, the last nearly `distance` per cent of the way, and each
//! colour weighs them by its own part of the rainbow ([`share`]). Of that
//! goes `strength` into the pixel, and the rest is what was there. Only
//! colours are drawn out: a colour that lands where the layer is clear, or
//! brighter than its alpha allows, makes the pixel as opaque as itself.
//!
//! [D460]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D460-a-prism-and-blocks-of-a-size.md

use vello_cpu::kurbo::Point;

use crate::blur::{self, Edges};
use crate::colour::number;
use crate::effect::{ParamValue, Space};
use crate::par;
use crate::pixels::Pixels;

/// How many points each pixel reads.
const STEPS: usize = 32;

/// How much of the light at `h`, a turn of the hues, is the colour whose own
/// hue is 0: all of it within a sixth of a turn, none beyond a third.
fn share(h: f64) -> f64 {
    let off = ((h + 0.5).rem_euclid(1.0) - 0.5).abs();
    (2.0 - 6.0 * off).clamp(0.0, 1.0)
}

/// The weights of red, green and blue at each step, each adding up to 1.
fn weights() -> [[f32; 3]; STEPS] {
    let hues = [1.0 / 3.0, 2.0 / 3.0, 0.0];
    let at = |k: usize, hue: f64| share(k as f64 / STEPS as f64 - hue);
    let sums = hues.map(|hue| (0..STEPS).map(|k| at(k, hue)).sum::<f64>());
    std::array::from_fn(|k| std::array::from_fn(|c| (at(k, hues[c]) / sums[c]) as f32))
}

/// `prism`, from its values: `distance`, `strength`, `center`, `softness`.
pub(crate) fn prism(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let distance = f64::from(number(values, 0)) / 100.0;
    let strength = number(values, 1).clamp(0.0, 1.0);
    let ParamValue::Point([x, y]) = values[2] else {
        unreachable!("`Effect::new` checks the parameter types");
    };
    let sigma = blur::scales(space).map(|scale| scale * number(values, 3).max(0.0));
    let centre = space.transform * Point::new(f64::from(x), f64::from(y));
    let thrown = strength > 0.0 && distance != 0.0;
    let softened = sigma.iter().any(|sigma| *sigma > 0.0);
    if !(thrown || softened) {
        return;
    }
    let source = pixels.clone();
    if thrown {
        let weights = weights();
        let width = usize::from(pixels.width());
        par::rows(
            pixels.data_mut(),
            width,
            || (),
            |row, line, ()| {
                let y = row as f64 + 0.5;
                for (column, pixel) in line.iter_mut().enumerate() {
                    let x = column as f64 + 0.5;
                    let mut light = [0.0f32; 3];
                    for (k, weights) in weights.iter().enumerate() {
                        let near = distance * k as f64 / STEPS as f64;
                        let read =
                            source.sample(x + (centre.x - x) * near, y + (centre.y - y) * near);
                        for c in 0..3 {
                            light[c] += weights[c] * read[c];
                        }
                    }
                    for c in 0..3 {
                        pixel[c] += (light[c] - pixel[c]) * strength;
                    }
                }
            },
        );
    }
    if softened {
        blur::gaussian(pixels, sigma, Edges::Transparent);
    }
    par::each_with(pixels.data_mut(), source.data(), |_, pixel, was| {
        let [r, g, b, _] = *pixel;
        pixel[3] = was[3].max(r).max(g).max(b);
    });
}

#[cfg(test)]
#[path = "../tests/unit/prism.rs"]
mod tests;
