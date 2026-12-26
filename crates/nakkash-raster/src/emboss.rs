//! Directional emboss: shades each colour channel independently around
//! mid-grey by the difference between bilinearly sampled neighbours on
//! opposite sides along the layer's facing angle, preserving alpha ([D185]).
//!
//! [D185]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D185-emboss-shades-each-channel-by-its-directional-difference.md

use vello_cpu::kurbo::Vec2;

use crate::colour::number;
use crate::effect::{ParamValue, Space};
use crate::par;
use crate::pixels::{Pixel, Pixels};

/// `emboss`'s plan: per-channel directional difference across `offset` grid px
/// each side of every pixel, scaled by `contrast` and mixed back with the
/// layer's original pixels by `blend`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Emboss {
    /// Grid-space step from each pixel to the forward sample, in pixels.
    pub offset: [f32; 2],
    /// Contrast factor applied to the directional channel difference.
    pub contrast: f32,
    /// Blend with original fraction, 0 to 1.
    pub blend: f32,
}

/// [`Emboss`] from `emboss`'s values in `space`: `relief` px of the layer
/// along `direction` degrees clockwise from straight up (`0°`), mapped onto
/// the grid through the linear part of `space.transform`.
pub(crate) fn emboss_plan(values: &[ParamValue], space: &Space) -> Emboss {
    let relief = f64::from(number(values, 0));
    let direction = f64::from(number(values, 1)).to_radians();
    let step = Vec2::new(direction.sin(), -direction.cos()) * relief;
    let [a, b, c, d, ..] = space.transform.as_coeffs();
    let on_grid = Vec2::new(a * step.x + c * step.y, b * step.x + d * step.y);
    let offset = if on_grid.x.is_finite() && on_grid.y.is_finite() {
        [on_grid.x as f32, on_grid.y as f32]
    } else {
        [0.0, 0.0]
    };
    Emboss {
        offset,
        contrast: number(values, 2).max(0.0),
        blend: number(values, 3).clamp(0.0, 1.0),
    }
}

/// Bilinearly samples `source` at continuous pixel-index coordinates `(x, y)`
/// clamped to `[0, width - 1]` × `[0, height - 1]`.
#[inline]
fn sample_bilinear_clamped(source: &Pixels, x: f32, y: f32) -> Pixel {
    let (w, h) = (usize::from(source.width()), usize::from(source.height()));
    let max_x = (w - 1) as f32;
    let max_y = (h - 1) as f32;
    let cx = x.clamp(0.0, max_x);
    let cy = y.clamp(0.0, max_y);
    let x0 = cx.floor() as usize;
    let y0 = cy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = cx - x0 as f32;
    let ty = cy - y0 as f32;
    let data = source.data();
    let p00 = data[y0 * w + x0];
    let p10 = data[y0 * w + x1];
    let p01 = data[y1 * w + x0];
    let p11 = data[y1 * w + x1];
    std::array::from_fn(|c| {
        let top = p00[c] + (p10[c] - p00[c]) * tx;
        let bottom = p01[c] + (p11[c] - p01[c]) * tx;
        top + (bottom - top) * ty
    })
}

/// Whether `emboss` amplifies 8-bit input rounding past `fast` quality's
/// two-level bound ([D435]).
///
/// [D435]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D435-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn emboss_steep(values: &[ParamValue]) -> bool {
    let relief = number(values, 0);
    let contrast = number(values, 2).max(0.0);
    let blend = number(values, 3).clamp(0.0, 1.0);
    relief.is_finite()
        && relief != 0.0
        && blend < 1.0
        && 2.0 * contrast * (1.0 - blend) + blend > 1.0
}

/// `emboss`, see [`Emboss`].
pub(crate) fn emboss(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let Emboss {
        offset: [ox, oy],
        contrast,
        blend,
    } = emboss_plan(values, space);
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    if width == 0 || height == 0 || blend >= 1.0 {
        return;
    }
    let source = pixels.clone();
    par::rows(
        pixels.data_mut(),
        width,
        || (),
        |y, row, ()| {
            let fy = y as f32;
            for (x, out) in row.iter_mut().enumerate() {
                let me = source.data()[y * width + x];
                let a = me[3];
                if a <= 0.0 {
                    *out = [0.0; 4];
                    continue;
                }
                let fx = x as f32;
                let pos = sample_bilinear_clamped(&source, fx + ox, fy + oy);
                let neg = sample_bilinear_clamped(&source, fx - ox, fy - oy);
                for c in 0..3 {
                    let e = (0.5 + contrast * (pos[c] - neg[c])).clamp(0.0, 1.0);
                    out[c] = e * a * (1.0 - blend) + me[c] * blend;
                }
                out[3] = a;
            }
        },
    );
}

#[cfg(test)]
#[path = "../tests/unit/emboss.rs"]
mod tests;
