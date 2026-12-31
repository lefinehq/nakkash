//! Light sweep (`light-sweep`): sweeps a directional beam of light across a
//! layer's pixels and highlights its alpha edges.

use crate::colour::{choice, number, rgb};
use crate::effect::{ParamValue, Space};
use crate::par;
use crate::pixels::Pixels;

/// Reads a `ParamValue::Point`.
fn point(values: &[ParamValue], i: usize) -> [f32; 2] {
    match values[i] {
        ParamValue::Point(p) => p,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// Evaluates the beam profile at normalized distance `u` in `0..=1`.
fn profile(shape: usize, u: f32) -> f32 {
    if u >= 1.0 {
        return 0.0;
    }
    match shape {
        // sharp (default)
        0 => {
            let t = 1.0 - u;
            t * t
        }
        // smooth
        1 => 0.5 * (1.0 + (std::f32::consts::PI * u).cos()),
        // linear
        _ => 1.0 - u,
    }
}

/// Separable box blur of a single-channel `f32` alpha plane with integer radius `r`.
fn box_blur_alpha(src: &[f32], width: usize, height: usize, r: usize) -> Vec<f32> {
    if r == 0 || width == 0 || height == 0 {
        return src.to_vec();
    }
    let mut tmp = vec![0.0_f32; width * height];
    let win = (2 * r + 1) as f32;
    let inv = 1.0 / win;
    // Horizontal pass (zero-padded outside image bounds so borders count as edges).
    for y in 0..height {
        let row = &src[y * width..(y + 1) * width];
        let out = &mut tmp[y * width..(y + 1) * width];
        let mut sum: f32 = row.iter().take(r.min(width - 1) + 1).sum();
        for x in 0..width {
            out[x] = sum * inv;
            let add_x = x + r + 1;
            if add_x < width {
                sum += row[add_x];
            }
            if x >= r {
                sum -= row[x - r];
            }
        }
    }
    let mut dst = vec![0.0_f32; width * height];
    // Vertical pass.
    for x in 0..width {
        let mut sum = 0.0_f32;
        for dy in 0..=r.min(height - 1) {
            sum += tmp[dy * width + x];
        }
        for y in 0..height {
            dst[y * width + x] = sum * inv;
            let add_y = y + r + 1;
            if add_y < height {
                sum += tmp[add_y * width + x];
            }
            if y >= r {
                sum -= tmp[(y - r) * width + x];
            }
        }
    }
    dst
}

/// Whether `light-sweep` amplifies 8-bit input rounding past `fast` quality's
/// two-level bound ([D502]).
///
/// [D502]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D502-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn light_sweep_steep(values: &[ParamValue]) -> bool {
    let intensity = number(values, 0).max(0.0);
    let width = number(values, 3);
    let edge_intensity = number(values, 4).max(0.0);
    let edge_thickness = number(values, 5).max(0.0);
    let reception = choice(values, 8);
    if !width.is_finite() || width <= 1e-6 || (intensity <= 0.0 && edge_intensity <= 0.0) {
        return false;
    }
    let edge_active = edge_intensity > 0.0 && edge_thickness > 0.0;
    if reception == 2 {
        intensity
            + if edge_active {
                3.0 * edge_intensity
            } else {
                0.0
            }
            > 1.0
    } else {
        edge_active && (intensity.min(1.0) + 2.0 * edge_intensity > 1.0)
    }
}

/// `light-sweep`: sweeps a directional beam across `pixels` and highlights its
/// alpha edges according to `reception` (`add`, `composite`, or `cutout`).
pub(crate) fn light_sweep(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let intensity = number(values, 0).max(0.0);
    let [cx, cy] = point(values, 1);
    let direction_deg = f64::from(number(values, 2));
    let width_px = f64::from(number(values, 3));
    let edge_intensity = number(values, 4).max(0.0);
    let edge_thickness = f64::from(number(values, 5)).max(0.0);
    let light_rgb = rgb(values, 6);
    let shape = choice(values, 7);
    let reception = choice(values, 8);

    let (w, h) = (usize::from(pixels.width()), usize::from(pixels.height()));
    if w == 0 || h == 0 || !width_px.is_finite() || width_px <= 1e-6 {
        if reception == 2 {
            // Cutout with zero width draws nothing.
            for p in pixels.data_mut() {
                *p = [0.0; 4];
            }
        }
        return;
    }
    if intensity <= 0.0 && edge_intensity <= 0.0 {
        if reception == 2 {
            for p in pixels.data_mut() {
                *p = [0.0; 4];
            }
        }
        return;
    }

    let back = space.to_layer();
    if !back.is_finite() {
        return;
    }

    // Precompute blurred alpha when edge highlighting is active.
    let edge_blur = if edge_intensity > 0.0 && edge_thickness > 0.0 {
        let [sa, sb, sc, sd, _, _] = space.transform.as_coeffs();
        let px_scale = ((sa * sa + sb * sb).sqrt() + (sc * sc + sd * sd).sqrt()) * 0.5;
        let radius = ((edge_thickness * 0.5 * px_scale).round().max(1.0) as usize).min(64);
        let alpha: Vec<f32> = pixels.data().iter().map(|p| p[3]).collect();
        Some(box_blur_alpha(&alpha, w, h, radius))
    } else {
        None
    };

    let theta = direction_deg.to_radians();
    // Normal perpendicular to the bar (`0°` = vertical bar, normal `(1, 0)`).
    let (nx, ny) = (theta.cos(), theta.sin());
    let half_width = width_px;
    let cx = f64::from(cx);
    let cy = f64::from(cy);

    par::each(pixels.data_mut(), |idx, pixel| {
        let alpha = pixel[3];
        if alpha <= 0.0 {
            return;
        }
        let lp = back.pixel(idx % w, idx / w);
        let dist = ((lp.x - cx) * nx + (lp.y - cy) * ny).abs();
        let u = (dist / half_width) as f32;
        let beam = profile(shape, u);
        if beam <= 0.0 {
            if reception == 2 {
                *pixel = [0.0; 4];
            }
            return;
        }
        let edge_factor = edge_blur.as_ref().map_or(0.0, |blurred| {
            ((alpha - blurred[idx]).clamp(0.0, 1.0) * 2.0).clamp(0.0, 1.0)
        });
        let strength = beam * (intensity + edge_intensity * edge_factor);
        match reception {
            // add
            0 => {
                let r = (pixel[0] + light_rgb[0] * strength * alpha).clamp(0.0, alpha);
                let g = (pixel[1] + light_rgb[1] * strength * alpha).clamp(0.0, alpha);
                let b = (pixel[2] + light_rgb[2] * strength * alpha).clamp(0.0, alpha);
                *pixel = [r, g, b, alpha];
            }
            // composite
            1 => {
                let t = strength.clamp(0.0, 1.0);
                let inv_t = 1.0 - t;
                let r = (pixel[0] * inv_t + light_rgb[0] * t * alpha).clamp(0.0, alpha);
                let g = (pixel[1] * inv_t + light_rgb[1] * t * alpha).clamp(0.0, alpha);
                let b = (pixel[2] * inv_t + light_rgb[2] * t * alpha).clamp(0.0, alpha);
                *pixel = [r, g, b, alpha];
            }
            // cutout
            _ => {
                let out_a = (alpha * strength).clamp(0.0, 1.0);
                *pixel = [
                    light_rgb[0] * out_a,
                    light_rgb[1] * out_a,
                    light_rgb[2] * out_a,
                    out_a,
                ];
            }
        }
    });
}

#[cfg(test)]
#[path = "../tests/unit/light_sweep.rs"]
mod tests;
