//! Layer finishes ([D99], [D171], [D226]): effects laid where a layer lands
//! in its composition, after its masks, effects, transform, 3D projection,
//! and track matte. Shadows and outer glows lie under the layer; inset
//! shades and outlines change the layer's own landed pixels first.
//!
//! [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
//! [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
//! [D171]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D171-layer-finish-shadows-render-where-the-layer-lands.md

use vello_cpu::kurbo::{Affine, Point, Vec2};

use crate::blur::{Edges, blur, gaussian_radius};
use crate::generate::lattice;
use crate::list::{Finish, InsetFinish, InsetSource, OutlineFinish, OutlinePosition, ShadowFinish};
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

/// Fixed seed for inset noise jitter, apart from the shadow's so the two
/// patterns do not line up.
const INSET_NOISE_SEED: u32 = 0x494E_5354;

/// How many px of the landed grid one composition px spans along each axis
/// of `parent`.
fn grid_scales(parent: Affine) -> [f32; 2] {
    let [a, b, c, d, ..] = parent.as_coeffs();
    [a.hypot(b) as f32, c.hypot(d) as f32]
}

/// How far, in composition px, an inset or outline finish reads around a
/// pixel: what the landed grid must hold past the canvas so the finish does
/// not see an edge where the canvas ends ([D226]).
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
pub(crate) fn body_reach(finish: &Finish) -> f32 {
    match finish {
        Finish::Shadow(_) => 0.0,
        Finish::Inset(inset) => {
            let size = inset.size.max(0.0);
            let sigma = SIGMA_PER_SHADOW_SIZE * size * (1.0 - inset.choke.clamp(0.0, 1.0));
            let moved = match inset.source {
                InsetSource::Moved { distance, .. } => distance.max(0.0),
                InsetSource::Edge | InsetSource::Center => 0.0,
            };
            moved + size + 3.0 * gaussian_radius(sigma).ceil() + 2.0
        }
        Finish::Outline(outline) => outline.size.max(0.0) + 2.0,
    }
}

/// How far an outline draws past its layer's landed outline, in
/// composition px.
pub(crate) fn outline_reach(outline: &OutlineFinish) -> f32 {
    match outline.position {
        OutlinePosition::Outside => outline.size.max(0.0),
        OutlinePosition::Center => outline.size.max(0.0) / 2.0,
        OutlinePosition::Inside => 0.0,
    }
}

/// `plane` shrunk over an elliptical disc of semi-axes `(rx, ry)` px: the
/// minimum over the disc, counting past the grid as covered, so a layer cut
/// by the grid's edge grows no edge there.
fn erode_disc(plane: &[f32], width: usize, height: usize, rx: f32, ry: f32) -> Vec<f32> {
    if rx <= 0.0 && ry <= 0.0 {
        return plane.to_vec();
    }
    let outside: Vec<f32> = par::map(plane, |_, &a| 1.0 - a);
    let grown = dilate_disc_transparent(&outside, width, height, rx, ry);
    par::map(&grown, |_, &o| (1.0 - o).clamp(0.0, 1.0))
}

/// `plane` blurred by a Gaussian of `sigma` px along each axis, reading past
/// the grid as `0`.
fn blur_plane(plane: Vec<f32>, width: u16, height: u16, sigma: [f32; 2]) -> Vec<f32> {
    if sigma[0] <= 0.0 && sigma[1] <= 0.0 {
        return plane;
    }
    let mut scratch = Pixels::made(width, height, |i| [0.0, 0.0, 0.0, plane[i]]);
    blur(&mut scratch, &Blur::gaussian(sigma, Edges::Transparent));
    par::map(scratch.data(), |_, p| p[3].clamp(0.0, 1.0))
}

/// The share of each landed pixel an inset finish shades, 0 to 1, before
/// its opacity: `1 - inside` for a moved outside or an edge, `inside` for a
/// centre, where `inside` is the layer's alpha (moved for a shadow), choked
/// by `size * choke` and blurred by the rest of `size` ([D226]).
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
pub(crate) fn inset_coverage(
    alpha: &[f32],
    width: u16,
    height: u16,
    inset: &InsetFinish,
    parent: Affine,
) -> Vec<f32> {
    let (wide, high) = (usize::from(width), usize::from(height));
    let scales = grid_scales(parent);
    let size = inset.size.max(0.0);
    let choke = inset.choke.clamp(0.0, 1.0);
    let inside: Vec<f32> = match inset.source {
        InsetSource::Moved {
            direction,
            distance,
        } => {
            let towards = direction.to_radians();
            let distance = distance.max(0.0);
            let along = Vec2::new(
                f64::from(towards.sin() * distance),
                f64::from(-towards.cos() * distance),
            );
            let [a, b, c, d, ..] = parent.as_coeffs();
            let offset = (Affine::new([a, b, c, d, 0.0, 0.0]) * along.to_point()).to_vec2();
            if offset == Vec2::ZERO {
                alpha.to_vec()
            } else {
                let plane = Pixels::made(width, height, |i| [0.0, 0.0, 0.0, alpha[i]]);
                // Past the grid counts as covered, as in `erode_disc`.
                par::map(alpha, |i, _| {
                    let x = (i % wide) as f64 + 0.5 - offset.x;
                    let y = (i / wide) as f64 + 0.5 - offset.y;
                    let inside_grid = x >= 0.0 && y >= 0.0 && x < wide as f64 && y < high as f64;
                    match inside_grid {
                        true => plane.sample(x, y)[3].clamp(0.0, 1.0),
                        false => 1.0,
                    }
                })
            }
        }
        InsetSource::Edge | InsetSource::Center => alpha.to_vec(),
    };
    let choked = erode_disc(
        &inside,
        wide,
        high,
        size * choke * scales[0],
        size * choke * scales[1],
    );
    let sigma = SIGMA_PER_SHADOW_SIZE * size * (1.0 - choke);
    let blurred = blur_plane(
        choked,
        width,
        height,
        [sigma * scales[0], sigma * scales[1]],
    );
    match inset.source {
        InsetSource::Center => blurred,
        InsetSource::Moved { .. } | InsetSource::Edge => par::map(&blurred, |_, &v| 1.0 - v),
    }
}

/// The share of each landed pixel an outline covers, 0 to 1: the band
/// between the layer's alpha grown and shrunk by the parts of `size` its
/// position gives ([D226]).
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
pub(crate) fn outline_coverage(
    alpha: &[f32],
    width: u16,
    height: u16,
    outline: &OutlineFinish,
    parent: Affine,
) -> Vec<f32> {
    let (wide, high) = (usize::from(width), usize::from(height));
    let scales = grid_scales(parent);
    let size = outline.size.max(0.0);
    let (out_r, in_r) = match outline.position {
        OutlinePosition::Outside => (size, 0.0),
        OutlinePosition::Inside => (0.0, size),
        OutlinePosition::Center => (size / 2.0, size / 2.0),
    };
    let grown = dilate_disc_transparent(alpha, wide, high, out_r * scales[0], out_r * scales[1]);
    let shrunk = erode_disc(alpha, wide, high, in_r * scales[0], in_r * scales[1]);
    par::map(&grown, |i, &g| (g - shrunk[i]).clamp(0.0, 1.0))
}

/// `landed` with the layer's inset shades and outlines laid on it, in list
/// order ([D226]). Inset shades read the layer's alpha before any outline
/// and keep each pixel's alpha; an outline lays its band by its mode, and
/// may cover what the layer did not.
///
/// [D226]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D226-outline-inner-shadow-and-glow-finishes.md
pub(crate) fn style_body(mut landed: Pixels, finishes: &[Finish], parent: Affine) -> Pixels {
    if !finishes
        .iter()
        .any(|f| matches!(f, Finish::Inset(_) | Finish::Outline(_)))
    {
        return landed;
    }
    let (width, height) = (landed.width(), landed.height());
    let wide = usize::from(width);
    let alpha: Vec<f32> = par::map(landed.data(), |_, p| p[3].clamp(0.0, 1.0));
    if alpha.iter().all(|&a| a <= 0.0) {
        return landed;
    }
    let parent_inv = match parent.determinant().abs() > 1e-12 {
        true => parent.inverse(),
        false => Affine::IDENTITY,
    };
    for finish in finishes {
        match finish {
            Finish::Shadow(_) => {}
            Finish::Inset(inset) => {
                let opacity = inset.opacity.clamp(0.0, 1.0) * inset.color.a.clamp(0.0, 1.0);
                if opacity <= 0.0 {
                    continue;
                }
                let coverage = inset_coverage(&alpha, width, height, inset, parent);
                let noise = inset.noise.clamp(0.0, 1.0);
                let color =
                    [inset.color.r, inset.color.g, inset.color.b].map(|c| c.clamp(0.0, 1.0));
                let mode = inset.mode;
                let pixels = landed.data_mut();
                par::rows(
                    pixels,
                    wide,
                    || (),
                    |y, row, ()| {
                        for (x, p) in row.iter_mut().enumerate() {
                            let a = p[3];
                            if a <= 0.0 {
                                continue;
                            }
                            let mut k = coverage[y * wide + x] * opacity;
                            if noise > 0.0 {
                                let at = parent_inv * Point::new(x as f64 + 0.5, y as f64 + 0.5);
                                let draw = lattice(
                                    [at.x.floor() as i32, at.y.floor() as i32, 0],
                                    INSET_NOISE_SEED,
                                );
                                k = (k * (1.0 + noise * (2.0 * draw - 1.0))).clamp(0.0, 1.0);
                            }
                            if k <= 0.0 {
                                continue;
                            }
                            let base =
                                [p[0] / a, p[1] / a, p[2] / a, 1.0].map(|c| c.clamp(0.0, 1.0));
                            let laid =
                                mode.lay(base, [color[0] * k, color[1] * k, color[2] * k, k]);
                            *p = [laid[0] * a, laid[1] * a, laid[2] * a, a];
                        }
                    },
                );
            }
            Finish::Outline(outline) => {
                let opacity = outline.opacity.clamp(0.0, 1.0) * outline.color.a.clamp(0.0, 1.0);
                if opacity <= 0.0 || outline.size <= 0.0 {
                    continue;
                }
                let band = outline_coverage(&alpha, width, height, outline, parent);
                let color =
                    [outline.color.r, outline.color.g, outline.color.b].map(|c| c.clamp(0.0, 1.0));
                let mode = outline.mode;
                let pixels = landed.data_mut();
                par::rows(
                    pixels,
                    wide,
                    || (),
                    |y, row, ()| {
                        for (x, p) in row.iter_mut().enumerate() {
                            let k = band[y * wide + x] * opacity;
                            if k <= 0.0 {
                                continue;
                            }
                            *p = mode.lay(*p, [color[0] * k, color[1] * k, color[2] * k, k]);
                        }
                    },
                );
            }
        }
    }
    landed
}

#[cfg(test)]
#[path = "../tests/unit/finish.rs"]
mod tests;
