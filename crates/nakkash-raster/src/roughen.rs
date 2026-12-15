//! Roughen edges: erodes and textures a layer's alpha border using an
//! inward Gaussian edge ramp modulated by multi-octave fractal noise ([D170]).
//!
//! [D170]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D170-roughen-edges-erodes-alpha-borders-with-fractal-noise.md

use vello_cpu::kurbo::{Affine, Point};

use crate::blur::gaussian_radius;
use crate::colour::{choice, number, rgb};
use crate::effect::{ParamValue, Space};
use crate::generate::value_noise;
use crate::par;
use crate::pixels::Pixels;

/// Gaussian standard deviation per unit of `border` px, so ~3σ spans `border`
/// px inward from the original alpha edge.
pub const SIGMA_PER_BORDER: f32 = 0.35;

/// Base fractal noise cell width, in layer px per unit of `scale`.
pub const CELL_PER_SCALE: f32 = 0.25;

/// Salt mixed into the seed for secondary pitting noise in `rusty` modes.
const RUST_SEED: u32 = 0x9e37_79b9;

/// Salt mixed into the seed for fine grain noise in `photocopy` modes.
const PHOTOCOPY_SEED: u32 = 0x85eb_ca6b;

/// How `roughen-edges` shapes the alpha border and colours the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoughenEdgeType {
    /// Smooth fractal noise roughens the alpha border while keeping layer colours.
    Roughen,
    /// Smooth fractal border roughening that tints the border towards `edge-color`.
    RoughenColor,
    /// High-contrast cutout erosion with a crisper inset threshold.
    Cut,
    /// Ridged fractal tendrils producing spiky edges along the border.
    Spiky,
    /// Pitted, corroded fractal texture along the border while keeping layer colours.
    Rusty,
    /// Pitted border corrosion that tints the corroded border towards `edge-color`.
    RustyColor,
    /// High-contrast speckled photocopier edge erosion while keeping layer colours.
    Photocopy,
    /// High-contrast photocopier edge erosion that fills surviving pixels with `edge-color`.
    PhotocopyColor,
}

/// `roughen-edges`' resolved plan in grid and layer coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoughenEdges {
    /// Horizontal inward border width, in grid px.
    pub border_x: f32,
    /// Vertical inward border width, in grid px.
    pub border_y: f32,
    /// Straight border tint or fill RGB (`edge-color`).
    pub edge_color: [f32; 3],
    /// Contrast boost applied across the roughened border, `0..=10`.
    pub sharpness: f32,
    /// Strength of the fractal noise modulation, `0..=1`.
    pub influence: f32,
    /// Horizontal cell width of the base noise octave, in layer px.
    pub cell_x: f32,
    /// Vertical cell width of the base noise octave, in layer px.
    pub cell_y: f32,
    /// Fractal origin offset, in layer px.
    pub offset: [f32; 2],
    /// Fractional octave count summed by the fractal pattern, `1..=10`.
    pub complexity: f32,
    /// Third-axis noise coordinate, in turns (`evolution / 360`).
    pub evolution: f32,
    /// Pattern seed.
    pub seed: u32,
    /// Selected edge shaping and colouring mode.
    pub edge_type: RoughenEdgeType,
}

/// The point in `values[i]`.
fn point(values: &[ParamValue], i: usize) -> [f32; 2] {
    match values[i] {
        ParamValue::Point(p) => p,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// How many grid pixels one unit of the layer's x and y axes spans.
fn scales(space: &Space) -> [f32; 2] {
    let [a, b, c, d, ..] = space.transform.as_coeffs();
    [a.hypot(b) as f32, c.hypot(d) as f32]
}

/// [`RoughenEdges`] from `roughen-edges`' values in `space`.
pub(crate) fn roughen_edges_plan(values: &[ParamValue], space: &Space) -> RoughenEdges {
    use RoughenEdgeType::*;
    const EDGE_TYPES: [RoughenEdgeType; 8] = [
        Roughen,
        RoughenColor,
        Cut,
        Spiky,
        Rusty,
        RustyColor,
        Photocopy,
        PhotocopyColor,
    ];
    let border = number(values, 0).max(0.0);
    let edge_color = rgb(values, 1);
    let sharpness = number(values, 2).clamp(0.0, 10.0);
    let influence = number(values, 3).clamp(0.0, 1.0);
    let scale = number(values, 4).clamp(10.0, 1_000.0);
    let stretch = number(values, 5).clamp(-100.0, 100.0);
    let offset = point(values, 6);
    let complexity = number(values, 7).clamp(1.0, 10.0);
    let evolution = number(values, 8) / 360.0;
    let seed = number(values, 9).max(0.0) as u32;
    let edge_type = EDGE_TYPES
        .get(choice(values, 10))
        .copied()
        .unwrap_or(Roughen);

    let [sx, sy] = scales(space);
    let base_cell = (scale * CELL_PER_SCALE).max(1.0);
    let factor = 2.0_f32.powf(stretch / 50.0);
    RoughenEdges {
        border_x: border * sx,
        border_y: border * sy,
        edge_color,
        sharpness,
        influence,
        cell_x: (base_cell * factor).max(0.5),
        cell_y: (base_cell / factor).max(0.5),
        offset,
        complexity,
        evolution,
        seed,
        edge_type,
    }
}

/// One extended box pass along a single-channel `f32` `line` with transparent
/// out-of-bounds neighbours.
fn box_pass_scalar(line: &mut [f32], whole: usize, part: f32, padded: &mut Vec<f32>) {
    let n = line.len();
    if n == 0 || (whole == 0 && part <= 0.0) {
        return;
    }
    let pad = whole + 1;
    padded.clear();
    padded.resize(pad, 0.0);
    padded.extend_from_slice(line);
    padded.resize(n + 2 * pad, 0.0);

    let width = (2 * whole + 1) as f32 + 2.0 * part;
    let mut sum = 0.0f64;
    for &v in &padded[1..2 * whole + 2] {
        sum += f64::from(v);
    }
    let span = 2 * whole + 2;
    let mut run = 1 + padded[..span]
        .iter()
        .rev()
        .take_while(|&&p| p.to_bits() == padded[span].to_bits())
        .count();
    let mut i = 0;
    while i < n {
        let (low, high) = (padded[i], padded[i + span]);
        let out = ((sum + f64::from(part) * f64::from(low + high)) as f32) / width;
        line[i] = out;
        if run > span && high.is_finite() && sum.is_finite() {
            let mut end = i + span;
            while end + 1 < padded.len() && padded[end + 1].to_bits() == high.to_bits() {
                end += 1;
            }
            let last = (end - span).min(n - 1);
            line[i + 1..=last].fill(out);
            run += last - i;
            i = last;
        }
        if i + 1 < n {
            let (leaving, entering) = (padded[i + 1], padded[i + span]);
            sum += f64::from(entering) - f64::from(leaving);
            run = if padded[i + 1 + span].to_bits() == padded[i + span].to_bits() {
                run + 1
            } else {
                1
            };
        }
        i += 1;
    }
}

/// Three extended box passes approximating a Gaussian of `sigma` along rows
/// then columns of a `width × height` single-channel plane, treating beyond the
/// bounds as zero.
fn blur_alpha_plane(plane: &mut [f32], width: usize, height: usize, sigma: [f32; 2]) {
    const PASSES: usize = 3;
    if width == 0 || height == 0 {
        return;
    }
    let blur_line = |line: &mut [f32], whole: usize, part: f32, padded: &mut Vec<f32>| {
        if line.iter().all(|v| v.to_bits() == 0) {
            return;
        }
        for _ in 0..PASSES {
            box_pass_scalar(line, whole, part, padded);
        }
    };
    if sigma[0] > 0.0 && sigma[0].is_finite() {
        let radius = gaussian_radius(sigma[0]).max(0.0);
        let (whole, part) = (radius.floor() as usize, radius.fract());
        if whole > 0 || part > 0.0 {
            par::rows(plane, width, Vec::new, |_, row, padded| {
                blur_line(row, whole, part, padded);
            });
        }
    }
    if sigma[1] > 0.0 && sigma[1].is_finite() {
        let radius = gaussian_radius(sigma[1]).max(0.0);
        let (whole, part) = (radius.floor() as usize, radius.fract());
        if whole > 0 || part > 0.0 {
            let held = par::columns_holding(plane, width, |v| v.to_bits() != 0);
            let mut bands = vec![0.0f32; width * height];
            par::columns_in(
                plane,
                width,
                height,
                &mut bands,
                |x| held[x],
                Vec::new,
                |column, padded| blur_line(column, whole, part, padded),
            );
        }
    }
}

/// Multi-octave quintic value noise in `0..=1`, supporting smooth fractional
/// `complexity` and optional ridged folding (`1 - |2n - 1|`) squared.
fn fbm(nx: f32, ny: f32, nz: f32, complexity: f32, seed: u32, ridged: bool) -> f32 {
    let octaves = complexity.ceil().clamp(1.0, 10.0) as u32;
    let mut sum = 0.0f32;
    let mut total = 0.0f32;
    let mut weight = 1.0f32;
    let mut freq = 1.0f32;
    for octave in 0..octaves {
        let share = (complexity - octave as f32).clamp(0.0, 1.0);
        if share <= 0.0 {
            break;
        }
        let n = value_noise([nx * freq, ny * freq, nz], seed.wrapping_add(octave), 0);
        let sample = if ridged {
            let r = 1.0 - (2.0 * n - 1.0).abs();
            r * r
        } else {
            n
        };
        let w = weight * share;
        sum += sample * w;
        total += w;
        weight *= 0.5;
        freq *= 2.0;
    }
    if total > 0.0 {
        (sum / total).clamp(0.0, 1.0)
    } else {
        0.5
    }
}

/// `roughen-edges`: erodes and textures the layer's alpha border inward by
/// `border` px in layer space and optionally tints or fills with `edge-color`.
/// When `border <= 0`, the layer is left untouched.
pub(crate) fn roughen_edges(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    use RoughenEdgeType::*;
    let plan = roughen_edges_plan(values, space);
    if !plan.border_x.is_finite()
        || !plan.border_y.is_finite()
        || (plan.border_x <= 0.0 && plan.border_y <= 0.0)
    {
        return;
    }
    let (width, height) = (usize::from(pixels.width()), usize::from(pixels.height()));
    if width == 0 || height == 0 {
        return;
    }

    let mut alpha = par::map(pixels.data(), |_, p: &[f32; 4]| p[3].clamp(0.0, 1.0));
    blur_alpha_plane(
        &mut alpha,
        width,
        height,
        [
            plan.border_x * SIGMA_PER_BORDER,
            plan.border_y * SIGMA_PER_BORDER,
        ],
    );

    let inv = if space.transform.determinant().abs() > 1e-12 {
        space.transform.inverse()
    } else {
        Affine::IDENTITY
    };
    let alpha_ref = &alpha;

    par::rows(
        pixels.data_mut(),
        width,
        || (),
        |y, row, ()| {
            let ly_grid = y as f64 + 0.5;
            for (x, p) in row.iter_mut().enumerate() {
                let a_orig = p[3].clamp(0.0, 1.0);
                if a_orig <= 0.0 {
                    *p = [0.0; 4];
                    continue;
                }
                let a_blur = alpha_ref[y * width + x].clamp(0.0, 1.0);
                let d = (2.0 * a_blur - 1.0).clamp(0.0, 1.0);
                let layer_pt = inv * Point::new(x as f64 + 0.5, ly_grid);
                let nx = (layer_pt.x as f32 - plan.offset[0]) / plan.cell_x;
                let ny = (layer_pt.y as f32 - plan.offset[1]) / plan.cell_y;
                let nz = plan.evolution;

                let (f, g, gain) = match plan.edge_type {
                    Roughen | RoughenColor => {
                        let f = fbm(nx, ny, nz, plan.complexity, plan.seed, false);
                        let g = d + 1.5 * plan.influence * (1.0 - d) * (2.0 * f - 1.0);
                        let gain = (1.0 + plan.sharpness).powi(2);
                        (f, g, gain)
                    }
                    Cut => {
                        let f = fbm(nx, ny, nz, plan.complexity, plan.seed, false);
                        let d_cut = (d - 0.15 * (1.0 - d)).clamp(0.0, 1.0);
                        let g = d_cut + 1.8 * plan.influence * (1.0 - d) * (2.0 * f - 1.0);
                        let gain = (1.0 + plan.sharpness * 2.0).powi(2) * 2.0;
                        (f, g, gain)
                    }
                    Spiky => {
                        let f_ridge = fbm(nx * 1.5, ny * 1.5, nz, plan.complexity, plan.seed, true);
                        let f = (f_ridge * 1.5).clamp(0.0, 1.0);
                        let g = d + 1.8 * plan.influence * (1.0 - d) * (2.0 * f - 1.0);
                        let gain = (1.0 + plan.sharpness * 1.5).powi(2);
                        (f, g, gain)
                    }
                    Rusty | RustyColor => {
                        let f_base = fbm(nx, ny, nz, plan.complexity, plan.seed, false);
                        let f_pit = fbm(
                            nx * 2.5,
                            ny * 2.5,
                            nz,
                            plan.complexity,
                            plan.seed ^ RUST_SEED,
                            true,
                        );
                        let f = (0.55 * f_base + 0.45 * (1.0 - f_pit)).clamp(0.0, 1.0);
                        let g = d + 1.9 * plan.influence * (1.0 - d) * (2.0 * f - 1.0);
                        let gain = (1.0 + plan.sharpness * 1.25).powi(2);
                        (f, g, gain)
                    }
                    Photocopy | PhotocopyColor => {
                        let f_base = fbm(nx, ny, nz, plan.complexity, plan.seed, false);
                        let f_grain =
                            value_noise([nx * 4.0, ny * 4.0, nz], plan.seed ^ PHOTOCOPY_SEED, 1);
                        let f = (0.5 * f_base + 0.5 * f_grain).clamp(0.0, 1.0);
                        let g = d + 2.0 * plan.influence * (1.0 - d) * (2.0 * f - 1.0);
                        let gain = (1.0 + plan.sharpness).powi(2) * 3.0;
                        (f, g, gain)
                    }
                };

                let shaped = ((g - 0.5) * gain + 0.5).clamp(0.0, 1.0);
                let out_a = (a_orig * shaped).clamp(0.0, 1.0);
                if out_a <= 0.0 {
                    *p = [0.0; 4];
                    continue;
                }
                let orig_rgb = [
                    (p[0] / a_orig).clamp(0.0, 1.0),
                    (p[1] / a_orig).clamp(0.0, 1.0),
                    (p[2] / a_orig).clamp(0.0, 1.0),
                ];
                let out_rgb = match plan.edge_type {
                    RoughenColor => {
                        let tint = ((1.0 - d) * (1.0 + plan.influence * (1.0 - f))).clamp(0.0, 1.0);
                        std::array::from_fn(|c| {
                            orig_rgb[c] + (plan.edge_color[c] - orig_rgb[c]) * tint
                        })
                    }
                    RustyColor => {
                        let tint =
                            ((1.0 - d) * (1.25 + plan.influence * (1.0 - f))).clamp(0.0, 1.0);
                        std::array::from_fn(|c| {
                            orig_rgb[c] + (plan.edge_color[c] - orig_rgb[c]) * tint
                        })
                    }
                    PhotocopyColor => plan.edge_color,
                    Roughen | Cut | Spiky | Rusty | Photocopy => orig_rgb,
                };
                *p = [
                    out_rgb[0] * out_a,
                    out_rgb[1] * out_a,
                    out_rgb[2] * out_a,
                    out_a,
                ];
            }
        },
    );
}

#[cfg(test)]
#[path = "../tests/unit/roughen.rs"]
mod tests;
