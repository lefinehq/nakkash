//! Layer finishes ([D99], [D171]): effects laid where a layer lands in its
//! composition, after its masks, effects, transform, 3D projection, and track
//! matte.
//!
//! [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
//! [D171]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D171-layer-finish-shadows-render-where-the-layer-lands.md

use vello_cpu::kurbo::{Affine, Point, Vec2};

use crate::blur::{Edges, blur, gaussian_radius};
use crate::generate::lattice;
use crate::list::ShadowFinish;
use crate::par;
use crate::pixels::Pixels;
use crate::plan::Blur;

/// Standard deviation of a shadow finish's Gaussian blur per unit of
/// un-spread `size` ([D171]), measured across corpus drop-shadow references
/// (`2.0 * SIGMA_PER_SOFTNESS`).
///
/// [D171]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D171-layer-finish-shadows-render-where-the-layer-lands.md
pub const SIGMA_PER_SHADOW_SIZE: f32 = 0.42;

/// Fixed seed for shadow noise jitter so the pattern stays identical across
/// frames and thread counts without depending on layer time.
const SHADOW_NOISE_SEED: u32 = 0x5348_4144;

/// Shadow offset and reach in parent (composition) coordinates:
/// `(offset, spread_radius, blur_sigma, blur_reach)`.
pub(crate) fn shadow_parent_reach(shadow: &ShadowFinish) -> (Vec2, f32, f32, f32) {
    let direction = shadow.direction.to_radians();
    let distance = shadow.distance.max(0.0);
    let offset = Vec2::new(
        f64::from(direction.sin() * distance),
        f64::from(-direction.cos() * distance),
    );
    let spread = shadow.spread.clamp(0.0, 1.0);
    let size = shadow.size.max(0.0);
    let spread_r = size * spread;
    let sigma = SIGMA_PER_SHADOW_SIZE * size * (1.0 - spread);
    let blur_reach = if sigma > 0.0 {
        3.0 * (gaussian_radius(sigma).ceil() + 1.0)
    } else {
        0.0
    };
    (offset, spread_r, sigma, blur_reach)
}

/// Shadow offset, spread radii, blur sigmas, and total pixel reach on a
/// grid mapped from composition coordinates by `parent`:
/// `(offset_px, spread_rx_ry, sigma_x_y, total_reach_x_y)`.
pub(crate) fn shadow_offset_and_reach(
    shadow: &ShadowFinish,
    parent: Affine,
) -> (Vec2, [f32; 2], [f32; 2], [f32; 2]) {
    let (towards, spread_r, sigma, _) = shadow_parent_reach(shadow);
    let [a, b, c, d, ..] = parent.as_coeffs();
    let linear = Affine::new([a, b, c, d, 0.0, 0.0]);
    let offset = (linear * towards.to_point()).to_vec2();
    let scales = [a.hypot(b) as f32, c.hypot(d) as f32];
    let spread_px = [spread_r * scales[0], spread_r * scales[1]];
    let sigma_px = [sigma * scales[0], sigma * scales[1]];
    let reach = |spread_i: f32, sigma_i: f32| {
        let blur_r = if sigma_i > 0.0 {
            3.0 * (gaussian_radius(sigma_i).ceil() + 1.0)
        } else {
            0.0
        };
        spread_i.ceil() + blur_r
    };
    (
        offset,
        spread_px,
        sigma_px,
        [
            reach(spread_px[0], sigma_px[0]),
            reach(spread_px[1], sigma_px[1]),
        ],
    )
}

/// Each value of `plane`'s rows, `width` long, replaced by the maximum over
/// the window `half` either side of it along its row, padding outside the
/// row with `0.0` (transparent).
fn window_rows_max_transparent(plane: &[f32], width: usize, half: usize) -> Vec<f32> {
    let mut out = plane.to_vec();
    if half == 0 || width == 0 {
        return out;
    }
    let span = 2 * half + 1;
    par::rows(
        &mut out,
        width,
        || (Vec::new(), Vec::new(), Vec::new()),
        |y, row, (padded, ahead, behind): &mut (Vec<f32>, Vec<f32>, Vec<f32>)| {
            let source = &plane[y * width..(y + 1) * width];
            let n = width + 2 * half;
            padded.clear();
            padded.resize(half, 0.0);
            padded.extend_from_slice(source);
            padded.resize(n, 0.0);
            ahead.resize(n, 0.0);
            behind.resize(n, 0.0);
            for i in 0..n {
                ahead[i] = match i % span {
                    0 => padded[i],
                    _ => ahead[i - 1].max(padded[i]),
                };
            }
            for i in (0..n).rev() {
                behind[i] = match i + 1 == n || (i + 1) % span == 0 {
                    true => padded[i],
                    false => behind[i + 1].max(padded[i]),
                };
            }
            for (x, o) in row.iter_mut().enumerate() {
                *o = behind[x].max(ahead[x + span - 1]);
            }
        },
    );
    out
}

/// Elliptical dilation of `plane` (`width × height`) with integer semi-axes
/// `(rx, ry)`, treating out-of-bounds pixels as `0.0`.
fn ellipse_dilate_int(
    plane: &[f32],
    width: usize,
    height: usize,
    rx: usize,
    ry: usize,
) -> Vec<f32> {
    if (rx == 0 && ry == 0) || width == 0 || height == 0 {
        return plane.to_vec();
    }
    if ry == 0 {
        return window_rows_max_transparent(plane, width, rx);
    }
    let ry_f = ry as f64;
    let rx_f = rx as f64;
    let mut rows: Vec<(usize, Vec<i64>)> = Vec::new();
    for dy in -(ry as i64)..=(ry as i64) {
        let frac = 1.0 - (dy as f64 / ry_f) * (dy as f64 / ry_f);
        let half = if frac > 0.0 {
            (rx_f * frac.sqrt()).floor() as usize
        } else {
            0
        };
        match rows.iter_mut().find(|(h, _)| *h == half) {
            Some((_, dys)) => dys.push(dy),
            None => rows.push((half, vec![dy])),
        }
    }
    let mut out = vec![0.0_f32; width * height];
    for (half, dys) in rows {
        let across = window_rows_max_transparent(plane, width, half);
        par::rows(
            &mut out,
            width,
            || (),
            |y, row, ()| {
                for &dy in &dys {
                    let from = y as i64 + dy;
                    if from < 0 || from >= height as i64 {
                        continue;
                    }
                    let read = &across[from as usize * width..(from as usize + 1) * width];
                    for (o, &v) in row.iter_mut().zip(read) {
                        *o = o.max(v);
                    }
                }
            },
        );
    }
    out
}

/// Dilates `plane` (`width × height`) over an elliptical disc of semi-axes
/// `(rx, ry)` in px, blending linearly between adjacent integer steps when
/// fractional and padding out-of-bounds pixels with `0.0`.
pub(crate) fn dilate_disc_transparent(
    plane: &[f32],
    width: usize,
    height: usize,
    rx: f32,
    ry: f32,
) -> Vec<f32> {
    if width == 0 || height == 0 || !rx.is_finite() || !ry.is_finite() {
        return plane.to_vec();
    }
    let rx = rx.max(0.0).min(width as f32);
    let ry = ry.max(0.0).min(height as f32);
    let max_r = rx.max(ry);
    if max_r <= 0.0 {
        return plane.to_vec();
    }
    let lo = max_r.floor();
    let share = max_r - lo;
    let scale_lo = lo / max_r;
    let rx_lo = (rx * scale_lo).round() as usize;
    let ry_lo = (ry * scale_lo).round() as usize;
    let lower = ellipse_dilate_int(plane, width, height, rx_lo, ry_lo);
    if share <= 0.0 {
        return lower;
    }
    let scale_hi = (lo + 1.0) / max_r;
    let rx_hi = (rx * scale_hi).round() as usize;
    let ry_hi = (ry * scale_hi).round() as usize;
    if rx_hi == rx_lo && ry_hi == ry_lo {
        return lower;
    }
    let upper = ellipse_dilate_int(plane, width, height, rx_hi, ry_hi);
    par::map(&lower, |i, &l| l + (upper[i] - l) * share)
}

/// Crops `pixels` to the sub-rectangle `[left, top, out_w, out_h]` without
/// copying when `pixels` already matches that rectangle.
pub(crate) fn crop_pixels(pixels: Pixels, [left, top, out_w, out_h]: [u16; 4]) -> Pixels {
    if left == 0 && top == 0 && pixels.width() == out_w && pixels.height() == out_h {
        return pixels;
    }
    let wide = usize::from(pixels.width());
    let (left, top, out_w_u) = (usize::from(left), usize::from(top), usize::from(out_w));
    let data = pixels.data();
    Pixels::made(out_w, out_h, |i| {
        let ox = i % out_w_u;
        let oy = i / out_w_u;
        data[(oy + top) * wide + (ox + left)]
    })
}

/// Renders one `shadow` finish from `landed` (the layer's pixels drawn at full
/// opacity on the widened buffer, before finishes), returning the cropped
/// `out_w × out_h` shadow buffer ready to composite onto the target canvas.
pub(crate) fn render_shadow(
    landed: &Pixels,
    shadow: &ShadowFinish,
    parent: Affine,
    [left, top, out_w, out_h]: [u16; 4],
) -> Pixels {
    let opacity = shadow.opacity.clamp(0.0, 1.0) * shadow.color.a.clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return Pixels::transparent(out_w, out_h);
    }
    let (wide, high) = (usize::from(landed.width()), usize::from(landed.height()));
    let (offset, spread_px, sigma_px, _) = shadow_offset_and_reach(shadow, parent);

    let mut alpha = if offset == Vec2::ZERO {
        par::map(landed.data(), |_, p| p[3].clamp(0.0, 1.0))
    } else {
        Pixels::made(landed.width(), landed.height(), |i| {
            let x = (i % wide) as f64 + 0.5 - offset.x;
            let y = (i / wide) as f64 + 0.5 - offset.y;
            let a = landed.sample(x, y)[3].clamp(0.0, 1.0);
            [0.0, 0.0, 0.0, a]
        })
        .data()
        .iter()
        .map(|p| p[3])
        .collect::<Vec<f32>>()
    };

    if alpha.iter().all(|&a| a <= 0.0) {
        return Pixels::transparent(out_w, out_h);
    }

    if spread_px[0] > 0.0 || spread_px[1] > 0.0 {
        alpha = dilate_disc_transparent(&alpha, wide, high, spread_px[0], spread_px[1]);
    }

    let blurred_alpha: Vec<f32> = if sigma_px[0] > 0.0 || sigma_px[1] > 0.0 {
        let mut scratch = Pixels::made(landed.width(), landed.height(), |i| {
            [0.0, 0.0, 0.0, alpha[i]]
        });
        blur(&mut scratch, &Blur::gaussian(sigma_px, Edges::Transparent));
        par::map(scratch.data(), |_, p| p[3].clamp(0.0, 1.0))
    } else {
        alpha
    };

    let noise = shadow.noise.clamp(0.0, 1.0);
    let parent_inv = parent.inverse();
    let parent_inv = if parent.determinant().abs() > 1e-12
        && parent_inv.as_coeffs().iter().all(|v| v.is_finite())
    {
        parent_inv
    } else {
        Affine::IDENTITY
    };
    let (left_u, top_u, out_w_u) = (usize::from(left), usize::from(top), usize::from(out_w));
    let landed_data = landed.data();
    let [r, g, b] = [
        shadow.color.r.clamp(0.0, 1.0),
        shadow.color.g.clamp(0.0, 1.0),
        shadow.color.b.clamp(0.0, 1.0),
    ];

    Pixels::made(out_w, out_h, |i| {
        let ox = i % out_w_u;
        let oy = i / out_w_u;
        let src_i = (oy + top_u) * wide + (ox + left_u);
        let mut a = blurred_alpha[src_i].clamp(0.0, 1.0);
        if a <= 0.0 {
            return [0.0; 4];
        }
        if noise > 0.0 {
            let at = parent_inv * Point::new(ox as f64 + 0.5, oy as f64 + 0.5);
            let draw = lattice(
                [at.x.floor() as i32, at.y.floor() as i32, 0],
                SHADOW_NOISE_SEED,
            );
            a = (a * (1.0 + noise * (2.0 * draw - 1.0))).clamp(0.0, 1.0);
        }
        a *= opacity;
        if shadow.knockout {
            a *= 1.0 - landed_data[src_i][3].clamp(0.0, 1.0);
        }
        [r * a, g * a, b * a, a]
    })
}

#[cfg(test)]
#[path = "../tests/unit/finish.rs"]
mod tests;
