//! A starfield: stars on a grid over the layer's box that fly towards the
//! viewer, each coloured by what the layer drew where it is, drawn in place
//! of the layer ([D138]).
//!
//! The field is a volume seen from in front of the box's centre. Each cell
//! of a square grid of `spacing` × [`CELL`] px holds one star, strayed from
//! the cell's middle by up to `scatter` % of a cell on each axis. A star
//! has a depth from 1, the box's own plane, to [`NEAR`]; at depth `z` it
//! is seen `1 / z` times as far from the centre as its grid point, and
//! `1 / z` times its size. The field flies on at `speed` passes of the
//! depths a second, `phase` degrees a pass ahead, and a star that reaches
//! [`NEAR`] starts again at the box's plane, fading in over [`FADE_IN`] of
//! a pass. Every random draw comes from the star's cell, so any frame draws
//! alone and the same cell is the same star at every time.
//!
//! [D138]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D138-a-starfield-flies-its-layer-grid-towards-the-viewer.md

use vello_cpu::kurbo::{Point, Rect};

use crate::colour::number;
use crate::effect::{ParamValue, Space};
use crate::particles::{Paint, cover_box};
use crate::pixels::Pixels;

/// The side of a grid cell, in px of the layer, for each unit of
/// `spacing`: m846's field (`spacing` 4) shows about 3,000 stars a million
/// px, which cells of 12 px give at the depths the field spans.
pub const CELL: f32 = 3.0;

/// How far across a star of `size` 100 is on the box's plane, in px of the
/// layer: m846's stars (`size` 40) are one to two px across far away and
/// up to five near, most of them bright to their middle.
pub const STAR: f32 = 3.0;

/// The nearest depth a star flies to, as a share of the box's plane's: it
/// is seen four times as far out and four times as large there.
pub const NEAR: f32 = 0.25;

/// The share of a pass over which a star that starts again fades in.
pub const FADE_IN: f32 = 0.1;

/// The most stars one frame draws, which keeps a frame's cost bounded.
pub const MOST_STARS: usize = 400_000;

/// A random number from 0 to 1, the same for the same cell and draw.
fn random(cell: [i64; 2], draw: u32) -> f32 {
    let mut h = (cell[0] as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (cell[1] as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ u64::from(draw).wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// The layer's box, or for a layer without one the part of its plane the
/// grid shows.
fn field(pixels: &Pixels, space: &Space) -> Option<Rect> {
    if let Some(bounds) = space.layer_box() {
        return Some(bounds);
    }
    let inverse = space.transform.inverse();
    let (w, h) = (f64::from(pixels.width()), f64::from(pixels.height()));
    let corners = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)].map(|(x, y)| inverse * Point::new(x, y));
    let mut out = Rect::from_points(corners[0], corners[1]);
    for p in &corners[2..] {
        out = out.union_pt(*p);
    }
    out.is_finite().then_some(out)
}

/// `starfield`: in place of the layer, stars on a grid of `spacing` ×
/// [`CELL`] px over its box, strayed by up to `scatter` % of a cell, flying
/// towards the viewer at `speed` passes a second from `phase` degrees of
/// one; each `size` % of [`STAR`] px across on the box's plane and coloured
/// by the layer's pixel under it; the layer's own drawing mixed back in by
/// `blend`, 0 to 1.
pub(crate) fn starfield(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let [scatter, speed, phase, spacing, size, blend] = std::array::from_fn(|i| number(values, i));
    let mut out = Pixels::transparent(pixels.width(), pixels.height());
    let cell = spacing.max(f32::EPSILON) * CELL;
    if let Some(field) = field(pixels, space) {
        let centre = field.center();
        let (cx, cy) = (centre.x as f32, centre.y as f32);
        let [a, b, c, d, ..] = space.transform.as_coeffs();
        let scale = ((a * d - b * c).abs().sqrt()) as f32;
        // The cells whose middles lie in the box, by their index from the
        // centre's: a star is seen farther out than its grid point, so one
        // whose point is outside the box never shows inside it.
        let across = |lo: f64, hi: f64, mid: f32| {
            let lo = ((lo as f32 - mid) / cell).floor() as i64;
            let hi = ((hi as f32 - mid) / cell).ceil() as i64;
            (lo, hi)
        };
        let (i0, i1) = across(field.x0, field.x1, cx);
        let (j0, j1) = across(field.y0, field.y1, cy);
        let count = (i1 - i0 + 1).saturating_mul(j1 - j0 + 1);
        // Past the cap, cells farther apart are taken.
        let step = match usize::try_from(count) {
            Ok(n) if n <= MOST_STARS => 1,
            _ => ((count as f64 / MOST_STARS as f64).sqrt().ceil()) as i64,
        };
        let pass = (space.time as f32) * speed + phase / 360.0;
        let stray = scatter / 100.0 * cell;
        let mut j = j0;
        while j <= j1 {
            let mut i = i0;
            while i <= i1 {
                let draw = |n: u32| random([i, j], n);
                let point = [
                    cx + i as f32 * cell + (draw(0) - 0.5) * stray,
                    cy + j as f32 * cell + (draw(1) - 0.5) * stray,
                ];
                // How far through its pass the star is: 0 on the box's plane.
                let through = (draw(2) + pass).rem_euclid(1.0);
                let z = 1.0 - (1.0 - NEAR) * through;
                let seen = [cx + (point[0] - cx) / z, cy + (point[1] - cy) / z];
                if field.contains(Point::new(f64::from(seen[0]), f64::from(seen[1]))) {
                    let fade = (through / FADE_IN).min(1.0);
                    let radius = STAR * size.max(0.0) / 100.0 / z / 2.0 * scale;
                    let at = space.transform * Point::new(f64::from(seen[0]), f64::from(seen[1]));
                    let under = pixels.get(at.x.floor() as i64, at.y.floor() as i64);
                    dot(&mut out, [at.x as f32, at.y as f32], radius, under, fade);
                }
                i += step;
            }
            j += step;
        }
    }
    let blend = blend.clamp(0.0, 1.0);
    if blend > 0.0 {
        for (o, p) in out.data_mut().iter_mut().zip(pixels.data()) {
            *o = std::array::from_fn(|c| o[c] * (1.0 - blend) + p[c] * blend);
        }
    }
    *pixels = out;
}

/// Lays a star `radius` px at `centre`, the colour of `under` (a
/// premultiplied pixel) at `fade` of its opacity: a disc with a soft pixel
/// at its edge, and one under half a pixel across a pixel's disc as faint
/// as its area is small.
fn dot(out: &mut Pixels, centre: [f32; 2], radius: f32, under: [f32; 4], fade: f32) {
    if under[3] <= 0.0 || radius <= 0.0 {
        return;
    }
    let color = std::array::from_fn(|c| (under[c] / under[3]).clamp(0.0, 1.0));
    let drawn = radius.max(0.5);
    let paint = Paint {
        color,
        opacity: (under[3] * fade * (radius / drawn).powi(2)).clamp(0.0, 1.0),
        transfer: 0,
    };
    let reach = drawn + 1.0;
    let bounds = [
        centre[0] - reach,
        centre[1] - reach,
        centre[0] + reach,
        centre[1] + reach,
    ];
    cover_box(out, bounds, paint, |x, y| {
        let d = (x - centre[0]).hypot(y - centre[1]);
        (drawn - d + 0.5).clamp(0.0, 1.0)
    });
}

#[cfg(test)]
#[path = "../tests/unit/starfield.rs"]
mod tests;
