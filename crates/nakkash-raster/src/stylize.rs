//! Lighting, optical vignette, stylize, and timecode overlay effects:
//! `spotlight` (3D cone light projected onto the 2D layer plane), `vignette`
//! (optical `cos^4` lens falloff), `cartoon` (smoothed step-shaded fill and
//! Sobel ink edges), and `timecode` (formatted timecode / frame-counter overlay).

use vello_cpu::kurbo::Point;

use crate::blur::{Edges, gaussian};
use crate::colour::{LUMA, choice, number, rgb};
use crate::distort::layer_box;
use crate::effect::{ParamValue, Space};
use crate::pixels::Pixels;

/// Reads a `ParamValue::Point` at index `i`.
fn point(values: &[ParamValue], i: usize) -> [f32; 2] {
    match values[i] {
        ParamValue::Point(p) => p,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// Smooth Hermite interpolation between `edge0` and `edge1`.
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `spotlight`: projects a 3D cone spotlight from `(from.x, from.y, z_height)`
/// aimed at `(to.x, to.y, 0)` onto the layer plane.
pub(crate) fn spotlight(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let from = point(values, 0);
    let to = point(values, 1);
    let height_pct = number(values, 2).clamp(0.0, 100.0);
    let cone_deg = number(values, 3).clamp(0.0, 360.0);
    let softness = number(values, 4).clamp(0.0, 1.0);
    let light_rgb = rgb(values, 5);
    let intensity = number(values, 6).max(0.0);
    let render = choice(values, 7);

    let bounds = layer_box(pixels, space);
    let diag = ((bounds.width() as f32).hypot(bounds.height() as f32)).max(1.0);
    let z_h = (height_pct / 100.0 * diag * 0.5).max(1.0);
    let lx = from[0];
    let ly = from[1];

    let ax = to[0] - lx;
    let ay = to[1] - ly;
    let az = -z_h;
    let axis_len = (ax * ax + ay * ay + az * az).sqrt().max(1e-6);
    let axis = [ax / axis_len, ay / axis_len, az / axis_len];

    let half_cone = cone_deg.to_radians();
    let inner_cone = half_cone * (1.0 - 0.5 * softness);
    let outer_cone = half_cone * (1.0 + 0.5 * softness);

    let back = space.to_layer();
    let width = usize::from(pixels.width());
    for (i, pixel) in pixels.data_mut().iter_mut().enumerate() {
        let a = pixel[3];
        if a <= 0.0 {
            continue;
        }
        let lp = back.pixel(i % width, i / width);
        let rx = lp.x as f32 - lx;
        let ry = lp.y as f32 - ly;
        let rz = -z_h;
        let dist = (rx * rx + ry * ry + rz * rz).sqrt().max(1e-6);
        let dot = ((rx * axis[0] + ry * axis[1] + rz * axis[2]) / dist).clamp(-1.0, 1.0);
        let theta = dot.acos();
        let cone = if half_cone <= 1e-5 {
            0.0
        } else {
            1.0 - smoothstep(inner_cone, outer_cone, theta)
        };
        let lit = cone * 2.0 * intensity;
        match render {
            // light-shadow (default): preserves ambient illumination and adds
            // modulated spotlight illumination inside the cone.
            0 => {
                for c in 0..3 {
                    pixel[c] = (pixel[c] + pixel[c] * light_rgb[c] * lit).clamp(0.0, a);
                }
            }
            // light-only: draws pure spotlight colour weighted by layer alpha.
            1 => {
                for c in 0..3 {
                    pixel[c] = (light_rgb[c] * lit * a).clamp(0.0, a);
                }
            }
            // light-add: adds modulated spotlight light onto the layer.
            2 => {
                for c in 0..3 {
                    pixel[c] = (pixel[c] + pixel[c] * light_rgb[c] * lit).clamp(0.0, a);
                }
            }
            // light-add-plus: adds direct spotlight colour over the layer.
            _ => {
                for c in 0..3 {
                    pixel[c] = (pixel[c] + light_rgb[c] * lit * a).clamp(0.0, a);
                }
            }
        }
    }
}

/// How far `vignette`'s light has fallen at a point, 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Falloff {
    /// `cos^4` of the angle a lens of this focal length, in px, sees a
    /// point at from its axis at `center`.
    Lens { center: [f32; 2], focal: f32 },
    /// A smooth step across a band of the layer's box, measured in shares
    /// of the way from its middle to its corners.
    Frame {
        /// The box's middle.
        middle: [f32; 2],
        /// Half its width and height.
        half: [f32; 2],
        /// Below 0 the shape turns from the ellipse to the box, above 0 to
        /// a circle.
        roundness: f32,
        /// Where the light starts to fall, and where it has.
        band: [f32; 2],
    },
}

impl Falloff {
    /// How far the light has fallen at `p`, in the layer's coordinates.
    fn at(self, [x, y]: [f32; 2]) -> f32 {
        match self {
            Falloff::Lens { center, focal } => {
                let r = (x - center[0]).hypot(y - center[1]);
                let cos_t = focal / r.hypot(focal);
                1.0 - cos_t * cos_t * cos_t * cos_t
            }
            Falloff::Frame {
                middle,
                half,
                roundness,
                band: [from, to],
            } => {
                let (dx, dy) = (x - middle[0], y - middle[1]);
                let (u, v) = (dx / half[0], dy / half[1]);
                let ellipse = u.hypot(v) * std::f32::consts::FRAC_1_SQRT_2;
                let other = match roundness > 0.0 {
                    true => dx.hypot(dy) / half[0].hypot(half[1]),
                    false => u.abs().max(v.abs()),
                };
                let out = ellipse + (other - ellipse) * roundness.abs();
                if to <= from {
                    return if out >= from { 1.0 } else { 0.0 };
                }
                let share = ((out - from) / (to - from)).clamp(0.0, 1.0);
                share * share * (3.0 - 2.0 * share)
            }
        }
    }
}

/// The band `vignette`'s light falls across at `midpoint` and `feather`, in
/// shares of the way from the layer's middle to its corners: measured at 16
/// settings, see [D376].
///
/// [D376]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D376-a-vignette-may-follow-its-layer-s-box.md
fn frame_band(midpoint: f32, feather: f32) -> [f32; 2] {
    let middle = 0.4384 + 0.5374 * midpoint + 0.0679 * feather;
    let half = feather * (0.2843 + 0.519 * midpoint);
    [middle - half, middle + half]
}

/// `vignette`: darkens the layer away from its middle (or brightens it when
/// `amount < 0`), as its [`Falloff`] says.
pub(crate) fn vignette(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let amount = number(values, 0);
    let fov_deg = number(values, 1).clamp(0.0, 120.0);
    let center = point(values, 2);
    let pin_highlights = number(values, 3).clamp(0.0, 1.0);
    let frame = choice(values, 7) == 1;
    if amount.abs() < 1e-6 || (!frame && fov_deg <= 1e-4) {
        return;
    }

    let bounds = layer_box(pixels, space);
    let falloff = match frame {
        true => Falloff::Frame {
            middle: [bounds.center().x as f32, bounds.center().y as f32],
            half: [bounds.width(), bounds.height()].map(|side| 0.5 * (side as f32).max(1.0)),
            roundness: number(values, 5).clamp(-1.0, 1.0),
            band: frame_band(
                number(values, 4).clamp(0.0, 1.0),
                number(values, 6).clamp(0.0, 1.0),
            ),
        },
        false => {
            let half_width = 0.5 * (bounds.width() as f32).max(1.0);
            let half_fov = (fov_deg * 0.5).to_radians();
            Falloff::Lens {
                center,
                focal: half_width / half_fov.tan().max(1e-4),
            }
        }
    };

    let back = space.to_layer();
    let width = usize::from(pixels.width());
    for (i, pixel) in pixels.data_mut().iter_mut().enumerate() {
        let a = pixel[3];
        if a <= 0.0 {
            continue;
        }
        let lp = back.pixel(i % width, i / width);
        let drop = falloff.at([lp.x as f32, lp.y as f32]) * amount;
        let mut factor = (1.0 - drop).max(0.0);
        if pin_highlights > 0.0 && factor < 1.0 {
            let luma = ((pixel[0] * LUMA[0] + pixel[1] * LUMA[1] + pixel[2] * LUMA[2]) / a)
                .clamp(0.0, 1.0);
            factor += (1.0 - factor) * luma * pin_highlights;
        }
        for ch in pixel.iter_mut().take(3) {
            *ch = (*ch * factor).clamp(0.0, a);
        }
    }
}

/// `cartoon`: smooths detail, quantises shading into soft bands, and overlays
/// Sobel gradient ink edges.
pub(crate) fn cartoon(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let detail_radius = number(values, 0).clamp(0.001, 40.0);
    let _detail_threshold = number(values, 1).clamp(0.001, 100.0);
    let shading_steps = number(values, 2).clamp(2.0, 30.0);
    let shading_smoothness = number(values, 3).clamp(0.0, 1.0);
    let edge_threshold = number(values, 4).clamp(1.0, 10.0);
    let edge_width = number(values, 5).clamp(0.001, 20.0);
    let edge_softness = number(values, 6).clamp(0.0, 1.0);
    let edge_opacity = number(values, 7).clamp(0.0, 1.0);
    let edge_enhancement = number(values, 8).clamp(-100.0, 100.0);
    let edge_black_level = number(values, 9).clamp(-10.0, 10.0);
    let edge_contrast = number(values, 10).clamp(0.0, 5.0);
    let render = choice(values, 11);

    let w = usize::from(pixels.width());
    let h = usize::from(pixels.height());
    if w == 0 || h == 0 {
        return;
    }

    let [a, b, c, d, ..] = space.transform.as_coeffs();
    let scale = ((a * d - b * c).abs().sqrt() as f32).max(1e-3);

    // Pre-smooth for cleaner shading bands and gradient detection.
    let mut smoothed = pixels.clone();
    let sigma = (detail_radius * 0.25 * scale).min(12.0);
    if sigma > 0.25 {
        gaussian(&mut smoothed, [sigma, sigma], Edges::Repeat);
    }

    // Compute luminance grid of smoothed buffer for Sobel edges.
    let luma: Vec<f32> = smoothed
        .data()
        .iter()
        .map(|p| {
            if p[3] > 1e-6 {
                (p[0] * LUMA[0] + p[1] * LUMA[1] + p[2] * LUMA[2]) / p[3]
            } else {
                0.0
            }
        })
        .collect();

    let need_fill = render == 0 || render == 1;
    let need_edges = render == 0 || render == 2;
    let enh_scale = (1.0 + edge_enhancement / 100.0).max(0.0);
    let black_bias = (edge_black_level * 0.02).clamp(-0.2, 0.2);
    let thresh_lo = (edge_threshold * 0.04).max(0.005);
    let thresh_hi = thresh_lo + (0.04 + 0.16 * edge_softness);
    let grad_gain = (edge_width.sqrt() * (0.5 + edge_contrast) * enh_scale).max(0.0);

    let orig = pixels.data().to_vec();
    let smooth_data = smoothed.data();
    let out = pixels.data_mut();

    for y in 0..h {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(h - 1);
        for x in 0..w {
            let idx = y * w + x;
            let a0 = orig[idx][3];
            if a0 <= 0.0 {
                out[idx] = [0.0; 4];
                continue;
            }
            let edge = if need_edges && grad_gain > 0.0 {
                let xm = x.saturating_sub(1);
                let xp = (x + 1).min(w - 1);
                let gx = -luma[ym * w + xm] + luma[ym * w + xp] - 2.0 * luma[y * w + xm]
                    + 2.0 * luma[y * w + xp]
                    - luma[yp * w + xm]
                    + luma[yp * w + xp];
                let gy = -luma[ym * w + xm] - 2.0 * luma[ym * w + x] - luma[ym * w + xp]
                    + luma[yp * w + xm]
                    + 2.0 * luma[yp * w + x]
                    + luma[yp * w + xp];
                let mag = (gx * gx + gy * gy).sqrt() * 0.25 * grad_gain + black_bias;
                smoothstep(thresh_lo, thresh_hi, mag) * edge_opacity
            } else {
                0.0
            };

            if render == 2 {
                // Edges only: black ink where edges are detected, transparent elsewhere.
                let ea = (edge * a0).clamp(0.0, 1.0);
                out[idx] = [0.0, 0.0, 0.0, ea];
                continue;
            }

            let mut rgb_s = if need_fill {
                let sp = smooth_data[idx];
                let sa = sp[3].max(1e-6);
                let mut s = [
                    (sp[0] / sa).clamp(0.0, 1.0),
                    (sp[1] / sa).clamp(0.0, 1.0),
                    (sp[2] / sa).clamp(0.0, 1.0),
                ];
                // Soft posterisation along luminance.
                let y0 = (s[0] * LUMA[0] + s[1] * LUMA[1] + s[2] * LUMA[2]).clamp(0.0, 1.0);
                let scaled = y0 * shading_steps;
                let band = scaled.floor();
                let frac = scaled - band;
                let soft_frac = smoothstep(
                    0.5 - 0.5 * shading_smoothness,
                    0.5 + 0.5 * shading_smoothness,
                    frac,
                );
                let y_q = ((band + soft_frac) / shading_steps).clamp(0.0, 1.0);
                if y0 > 1e-5 {
                    let ratio = y_q / y0;
                    for ch in &mut s {
                        *ch = (*ch * ratio).clamp(0.0, 1.0);
                    }
                }
                s
            } else {
                [
                    (orig[idx][0] / a0).clamp(0.0, 1.0),
                    (orig[idx][1] / a0).clamp(0.0, 1.0),
                    (orig[idx][2] / a0).clamp(0.0, 1.0),
                ]
            };

            if need_edges && edge > 0.0 {
                let keep = 1.0 - edge;
                for ch in &mut rgb_s {
                    *ch *= keep;
                }
            }
            out[idx] = [rgb_s[0] * a0, rgb_s[1] * a0, rgb_s[2] * a0, a0];
        }
    }
}

/// 5x7 monospaced bitmap glyphs for timecode characters (`0`-`9`, `:`, `;`, `+`, `-`).
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x0E, 0x11, 0x01, 0x06, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        ';' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x08],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        _ => [0x00; 7],
    }
}

/// Formats `frame` into the requested display format (`0=smpte`, `1=frames`,
/// `2=feet-35mm`, `3=feet-16mm`).
fn format_timecode(frame: i64, fps: f64, display: usize, drop_frame: bool) -> String {
    let neg = frame < 0;
    let abs_f = frame.unsigned_abs();
    let sign = if neg { "-" } else { "" };
    match display {
        1 => format!("{sign}{abs_f:05}"),
        2 => {
            let feet = abs_f / 16;
            let rem = abs_f % 16;
            format!("{sign}{feet:04}+{rem:02}")
        }
        3 => {
            let feet = abs_f / 40;
            let rem = abs_f % 40;
            format!("{sign}{feet:04}+{rem:02}")
        }
        _ => {
            let rate = fps.round().max(1.0) as u64;
            let ff = abs_f % rate;
            let total_s = abs_f / rate;
            let ss = total_s % 60;
            let mm = (total_s / 60) % 60;
            let hh = (total_s / 3600) % 100;
            let sep = if drop_frame { ';' } else { ':' };
            format!("{sign}{hh:02}:{mm:02}:{ss:02}{sep}{ff:02}")
        }
    }
}

/// `timecode`: renders a formatted timecode or frame counter at `position` in
/// layer coordinates, with optional backing box and composite toggle.
pub(crate) fn timecode(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let time_units = f64::from(number(values, 0).clamp(1.0, 1000.0));
    let starting_frame = f64::from(number(values, 1));
    let pos = point(values, 2);
    let size = number(values, 3).clamp(8.0, 128.0);
    let text_rgb = rgb(values, 4);
    let box_rgb = rgb(values, 5);
    let opacity = number(values, 6).clamp(0.0, 1.0);
    let display = choice(values, 7);
    let _source = choice(values, 8);
    let drop_frame = choice(values, 9) == 1;
    let show_box = choice(values, 10) == 0;
    let composite = choice(values, 11) == 0;

    if !composite {
        pixels.data_mut().fill([0.0; 4]);
    }
    if opacity <= 0.0 {
        return;
    }

    let frame = (space.time * time_units + starting_frame).floor() as i64;
    let label = format_timecode(frame, time_units, display, drop_frame);
    let chars: Vec<char> = label.chars().collect();
    if chars.is_empty() {
        return;
    }

    // Pixel cell size in layer coordinates: 7 vertical cells = `size` px.
    let cell = size / 7.0;
    let char_adv = cell * 6.0;
    let total_w = chars.len() as f32 * char_adv - cell;
    let total_h = size;
    let pad = cell * 1.2;

    // Position is the centre of the timecode box in layer coordinates.
    let x0 = pos[0] - total_w * 0.5;
    let y0 = pos[1] - total_h * 0.5;
    let bx0 = x0 - pad;
    let by0 = y0 - pad * 0.7;
    let bx1 = x0 + total_w + pad;
    let by1 = y0 + total_h + pad * 0.7;

    let back = space.to_layer();
    let width = usize::from(pixels.width());
    let height = usize::from(pixels.height());

    // Project bounding box corners to grid coordinates to skip untouched pixels.
    let corners = [
        space.transform * Point::new(f64::from(bx0), f64::from(by0)),
        space.transform * Point::new(f64::from(bx1), f64::from(by0)),
        space.transform * Point::new(f64::from(bx0), f64::from(by1)),
        space.transform * Point::new(f64::from(bx1), f64::from(by1)),
    ];
    let gx0 = corners
        .iter()
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min)
        .floor()
        .max(0.0) as usize;
    let gy0 = corners
        .iter()
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min)
        .floor()
        .max(0.0) as usize;
    let gx1 = (corners
        .iter()
        .map(|p| p.x)
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil() as usize)
        .min(width);
    let gy1 = (corners
        .iter()
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil() as usize)
        .min(height);

    let data = pixels.data_mut();
    for gy in gy0..gy1 {
        for gx in gx0..gx1 {
            let lp = back.pixel(gx, gy);
            let lx = lp.x as f32;
            let ly = lp.y as f32;
            if lx < bx0 || lx > bx1 || ly < by0 || ly > by1 {
                continue;
            }
            let mut hit_text = false;
            if lx >= x0 && lx < x0 + total_w && ly >= y0 && ly < y0 + total_h {
                let ci = ((lx - x0) / char_adv).floor() as usize;
                if let Some(&ch) = chars.get(ci) {
                    let cx = (lx - x0) - ci as f32 * char_adv;
                    let col = (cx / cell).floor() as i32;
                    let row = ((ly - y0) / cell).floor() as i32;
                    if (0..5).contains(&col) && (0..7).contains(&row) {
                        let bits = glyph_5x7(ch)[row as usize];
                        if (bits & (1 << (4 - col))) != 0 {
                            hit_text = true;
                        }
                    }
                }
            }
            let paint = if hit_text {
                Some((text_rgb, opacity))
            } else if show_box {
                Some((box_rgb, opacity))
            } else {
                None
            };
            if let Some((rgb_c, a)) = paint {
                let p = &mut data[gy * width + gx];
                for c in 0..3 {
                    p[c] = rgb_c[c] * a + p[c] * (1.0 - a);
                }
                p[3] = a + p[3] * (1.0 - a);
            }
        }
    }
}

/// Whether `spotlight` amplifies 8-bit input rounding past `fast` quality's
/// two-level bound ([D502]).
///
/// [D502]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D502-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn spotlight_steep(values: &[ParamValue]) -> bool {
    let cone_deg = number(values, 3).clamp(0.0, 360.0);
    let light_rgb = rgb(values, 5);
    let intensity = number(values, 6).max(0.0);
    let render = choice(values, 7);
    let max_rgb = light_rgb[0].max(light_rgb[1]).max(light_rgb[2]);
    matches!(render, 0 | 2) && cone_deg.to_radians() > 1e-5 && intensity > 0.0 && max_rgb > 0.0
}

/// Whether `vignette` amplifies 8-bit input rounding past `fast` quality's
/// two-level bound ([D502]).
///
/// [D502]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D502-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn vignette_steep(values: &[ParamValue]) -> bool {
    let amount = number(values, 0);
    let fov_deg = number(values, 1).clamp(0.0, 120.0);
    let frame = choice(values, 7) == 1;
    amount < -1e-6 && (frame || fov_deg > 1e-4)
}

/// Whether `cartoon` amplifies 8-bit input rounding past `fast` quality's
/// two-level bound ([D502]).
///
/// [D502]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D502-steep-lighting-stylize-matte-and-map-effects-draw-their-input-in-floats.md
pub(crate) fn cartoon_steep(values: &[ParamValue]) -> bool {
    let edge_opacity = number(values, 7).clamp(0.0, 1.0);
    let edge_enhancement = number(values, 8).clamp(-100.0, 100.0);
    let render = choice(values, 11);
    render != 2 || (edge_opacity > 0.0 && edge_enhancement > -100.0)
}

#[cfg(test)]
#[path = "../tests/unit/stylize.rs"]
mod tests;
