//! `roughen-edges`: breaks up a layer's alpha outline using multi-octave
//! fractal noise over a blurred edge band, and optionally tints the edge
//! in a secondary colour ([D170]).
//!
//! [D170]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D170-roughen-edges-modulates-blurred-alpha-with-fractal-noise.md

use crate::ToLayer;

use crate::blur::{self, Edges};
use crate::colour::{choice, number, rgb};
use crate::effect::{ParamValue, Space};
use crate::generate::value_noise;
use crate::par;
use crate::pixels::Pixels;

/// Blur standard deviation per unit of `border` in layer px: keeps the
/// blurred boundary localized to the border width rather than bridging
/// concave corners across large shapes.
pub const SIGMA_PER_BORDER: f32 = 0.14;

/// Base noise cell size in layer px when `scale` is 1.
pub const ROUGHEN_CELL: f32 = 24.0;

/// Which edge style and optional colouring `roughen-edges` applies along
/// the alpha boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoughenEdge {
    /// Balanced organic erosion and protrusion along the edge.
    Roughen,
    /// `Roughen` with the eroded border tinted by `color`.
    RoughenColor,
    /// Sharper, angular cuts biased inward from the edge.
    Cut,
    /// Needle-like ridged protrusions along the edge.
    Spiky,
    /// Blotchy folded corrosion pockets along the edge.
    Rusty,
    /// `Rusty` with corroded crevices and borders tinted by `color`.
    RustyColor,
    /// Higher-frequency grainy edge breakup with crisp contrast.
    Photocopy,
    /// `Photocopy` with degraded border areas tinted by `color`.
    PhotocopyColor,
}

/// `roughen-edges`' plan: how far the alpha blurs into an edge band, how
/// fractal noise distorts that band, and whether edge colour blends in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoughenEdges {
    /// From grid pixel coordinates to the layer's own coordinates.
    pub back: ToLayer,
    /// Blur standard deviation along the grid's x and y axes, in grid px.
    pub sigma: [f32; 2],
    /// Straight RGB edge tint used in colour edge modes.
    pub color: [f32; 3],
    /// Transition contrast multiplier along the roughened boundary.
    pub sharpness: f32,
    /// Weight of fractal noise distortion, 0 to 1.
    pub influence: f32,
    /// Base noise cell width and height in layer px, after `scale` and `stretch`.
    pub cell: [f32; 2],
    /// Noise origin offset in layer px.
    pub offset: [f32; 2],
    /// Number of fractal octaves summed; the last octave weighs by its fraction.
    pub complexity: f32,
    /// Third noise coordinate, one unit per full revolution of `evolution`.
    pub evolution: f32,
    /// Base lattice seed; octave `k` uses `seed.wrapping_add(k)`.
    pub seed: u32,
    /// Edge style and optional colouring mode.
    pub edge: RoughenEdge,
}

/// The point in `values[i]`.
fn point(values: &[ParamValue], i: usize) -> [f32; 2] {
    match values[i] {
        ParamValue::Point(p) => p,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// [`RoughenEdges`] from `roughen-edges`' values in `space`.
pub(crate) fn roughen_edges_plan(values: &[ParamValue], space: &Space) -> RoughenEdges {
    let border = number(values, 0).max(0.0);
    let [a, b, c, d, ..] = space.transform.as_coeffs();
    let [sx, sy] = [a.hypot(b) as f32, c.hypot(d) as f32];
    let base_sigma = border * SIGMA_PER_BORDER;
    let base_cell = (number(values, 4).max(0.01) * ROUGHEN_CELL).max(1e-3);
    let stretch = number(values, 5).clamp(-1.0, 1.0);
    let ratio = 2.0f32.powf(2.0 * stretch);
    let edge = match choice(values, 10) {
        1 => RoughenEdge::RoughenColor,
        2 => RoughenEdge::Cut,
        3 => RoughenEdge::Spiky,
        4 => RoughenEdge::Rusty,
        5 => RoughenEdge::RustyColor,
        6 => RoughenEdge::Photocopy,
        7 => RoughenEdge::PhotocopyColor,
        _ => RoughenEdge::Roughen,
    };
    RoughenEdges {
        back: space.to_layer(),
        sigma: [base_sigma * sx, base_sigma * sy],
        color: rgb(values, 1),
        sharpness: number(values, 2).max(0.0),
        influence: number(values, 3).clamp(0.0, 1.0),
        cell: [(base_cell * ratio).max(1e-3), (base_cell / ratio).max(1e-3)],
        offset: point(values, 6),
        complexity: number(values, 7).clamp(1.0, 10.0),
        evolution: number(values, 8) / 360.0,
        seed: number(values, 9).max(0.0).round() as u32,
        edge,
    }
}

/// How each octave transforms raw lattice value noise `0..=1`.
#[derive(Clone, Copy)]
enum OctaveShape {
    /// Smooth value noise as returned (`0..=1`).
    Raw,
    /// Sharp needle-like ridges `(1 - |3(n - 0.5)|)^2`.
    Ridged,
    /// Folded corrosion creases `|3(n - 0.5)|`.
    Turbulent,
}

/// Evaluates multi-octave 3D value noise at `[u, v, evolution]`.
#[allow(clippy::too_many_arguments)]
fn fbm(
    u: f32,
    v: f32,
    evolution: f32,
    complexity: f32,
    seed: u32,
    kind: usize,
    persistence: f32,
    shape: OctaveShape,
) -> f32 {
    let octaves = complexity.ceil() as u32;
    let (mut sum, mut total, mut weight, mut freq) = (0.0f32, 0.0f32, 1.0f32, 1.0f32);
    for octave in 0..octaves {
        let share = (complexity - octave as f32).min(1.0);
        let n = value_noise(
            [u * freq, v * freq, evolution],
            seed.wrapping_add(octave),
            kind,
        );
        let val = match shape {
            OctaveShape::Raw => n,
            OctaveShape::Ridged => {
                let ridge = 1.0 - ((n - 0.5) * 3.0).clamp(-1.0, 1.0).abs();
                ridge * ridge
            }
            OctaveShape::Turbulent => ((n - 0.5) * 3.0).clamp(-1.0, 1.0).abs(),
        };
        sum += val * weight * share;
        total += weight * share;
        weight *= persistence;
        freq *= 2.0;
    }
    if total > 0.0 { sum / total } else { 0.5 }
}

/// Computes `(a_out, color_mix)` for a pixel inside the edge band given its
/// blurred alpha `ab`, noise coordinates `[u, v]`, and the effect plan.
fn eval_edge(ab: f32, u: f32, v: f32, plan: &RoughenEdges) -> (f32, f32) {
    let env = 2.0 * ab.min(1.0 - ab);
    let max_sigma = plan.sigma[0].max(plan.sigma[1]);
    // Scale contrast gain with blur width when sharpness > 0 so large borders
    // retain crisp boundaries while sharpness == 0 leaves the blur soft.
    let gain = 1.0 + plan.sharpness * (0.65 * max_sigma + 4.0 * plan.sharpness);
    let threshold = |val: f32, k: f32| ((val - 0.56) * k + 0.5).clamp(0.0, 1.0);

    match plan.edge {
        RoughenEdge::Roughen | RoughenEdge::RoughenColor => {
            let f = fbm(
                u,
                v,
                plan.evolution,
                plan.complexity,
                plan.seed,
                0,
                0.58,
                OctaveShape::Raw,
            );
            let signed = ((f - 0.5) * 2.5).clamp(-1.0, 1.0);
            let val = ab + plan.influence * env * 1.5 * signed;
            let a_out = threshold(val, gain);
            let color_mix = match plan.edge {
                RoughenEdge::RoughenColor => ((1.0 - val) * 2.0).clamp(0.0, 1.0),
                _ => 0.0,
            };
            (a_out, color_mix)
        }
        RoughenEdge::Cut => {
            let f = fbm(
                u,
                v,
                plan.evolution,
                plan.complexity,
                plan.seed,
                0,
                0.58,
                OctaveShape::Raw,
            );
            let d = ((f - 0.5) * 2.5).clamp(-1.0, 1.0);
            let signed = (d.signum() * d.abs().powf(0.75) - 0.12).clamp(-1.0, 1.0);
            let val = ab + plan.influence * env * 1.5 * signed;
            (threshold(val, gain), 0.0)
        }
        RoughenEdge::Spiky => {
            let f = fbm(
                u,
                v,
                plan.evolution,
                plan.complexity,
                plan.seed,
                0,
                0.58,
                OctaveShape::Ridged,
            );
            let signed = ((f - 0.35) * 2.8).clamp(-1.0, 1.0);
            let val = ab + plan.influence * env * 1.8 * signed;
            (threshold(val, gain), 0.0)
        }
        RoughenEdge::Rusty => {
            let f = fbm(
                u,
                v,
                plan.evolution,
                plan.complexity,
                plan.seed,
                0,
                0.62,
                OctaveShape::Turbulent,
            );
            let signed = ((0.35 - f) * 2.2).clamp(-1.0, 1.0);
            let val = ab + plan.influence * env * 1.5 * signed;
            (threshold(val, gain), 0.0)
        }
        RoughenEdge::RustyColor => {
            let f = fbm(
                u,
                v,
                plan.evolution,
                plan.complexity,
                plan.seed,
                0,
                0.62,
                OctaveShape::Turbulent,
            );
            let signed_a = ((0.55 - f) * 1.8).clamp(-1.0, 1.0);
            let val_a = ab + plan.influence * env * 1.5 * signed_a;
            let a_out = threshold(val_a, gain);
            let color_mix =
                ((1.0 - ab) * 1.6 + plan.influence * env * (f - 0.25) * 1.5).clamp(0.0, 1.0);
            (a_out, color_mix)
        }
        RoughenEdge::Photocopy | RoughenEdge::PhotocopyColor => {
            let f = fbm(
                u * 2.0,
                v * 2.0,
                plan.evolution,
                plan.complexity,
                plan.seed,
                1,
                0.65,
                OctaveShape::Raw,
            );
            let signed = ((f - 0.5) * 3.2).clamp(-1.0, 1.0);
            let val = ab + plan.influence * env * 1.5 * signed;
            let photo_gain = 1.0 + plan.sharpness * (1.2 * max_sigma + 8.0 * plan.sharpness);
            let a_out = threshold(val, photo_gain);
            let color_mix = match plan.edge {
                RoughenEdge::PhotocopyColor => ((1.0 - val) * 2.0).clamp(0.0, 1.0),
                _ => 0.0,
            };
            (a_out, color_mix)
        }
    }
}

/// Whether `roughen-edges` amplifies 8-bit input rounding past `fast` quality's
/// two-level bound ([D435]).
///
/// [D435]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D435-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn roughen_edges_steep(values: &[ParamValue]) -> bool {
    let border = number(values, 0);
    border.is_finite() && border > 0.0
}

/// `roughen-edges`, see [`RoughenEdges`].
pub(crate) fn roughen_edges(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = roughen_edges_plan(values, space);
    if !plan.sigma[0].is_finite()
        || !plan.sigma[1].is_finite()
        || (plan.sigma[0] <= 0.0 && plan.sigma[1] <= 0.0)
        || !plan.back.is_finite()
        || pixels.width() == 0
        || pixels.height() == 0
    {
        return;
    }

    let mut blurred = pixels.clone();
    blur::gaussian(&mut blurred, plan.sigma, Edges::Transparent);

    let width = usize::from(pixels.width());
    let blurred_data = blurred.data();
    par::rows(
        pixels.data_mut(),
        width,
        || (),
        |y, row, ()| {
            let row_offset = y * width;
            for (x, p) in row.iter_mut().enumerate() {
                let orig = *p;
                let a0 = orig[3].clamp(0.0, 1.0);
                let b = blurred_data[row_offset + x];
                let ab = b[3].clamp(0.0, 1.0);
                if ab <= 1e-6 {
                    *p = [0.0; 4];
                    continue;
                }
                if ab >= 1.0 - 1e-6 && a0 >= 1.0 - 1e-6 {
                    continue;
                }

                let lp = plan.back.pixel(x, y);
                let u = (lp.x as f32 - plan.offset[0]) / plan.cell[0];
                let v = (lp.y as f32 - plan.offset[1]) / plan.cell[1];
                let (a_out, color_mix) = eval_edge(ab, u, v, &plan);
                if a_out <= 0.0 {
                    *p = [0.0; 4];
                    continue;
                }

                for c in 0..3 {
                    let blur_straight = (b[c] / ab).clamp(0.0, 1.0);
                    // Preserve crisp interior straight RGB while filling outward
                    // protrusions from the blurred premultiplied colour's straight tint.
                    let straight = (orig[c] + blur_straight * (1.0 - a0)).clamp(0.0, 1.0);
                    let edge_tint = plan.color[c].clamp(0.0, 1.0);
                    let rgb_c = straight + (edge_tint - straight) * color_mix;
                    p[c] = rgb_c * a_out;
                }
                p[3] = a_out;
            }
        },
    );
}

#[cfg(test)]
#[path = "../tests/unit/roughen.rs"]
mod tests;
