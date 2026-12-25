// Copyright 2025 the Vello Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use crate::fine::{Splat4thExt, highp, u8_to_f32};
use crate::peniko::{BlendMode, Mix};
use fearless_simd_macros::simd;
use vello_common::fearless_simd::*;
use vello_common::mask::Mask;
use vello_common::util::f32_to_u8;

// Changed for nakkash (D310): the published u8 mixes (multiply, screen,
// overlay, darken, lighten, hard-light, difference, exclusion) rounded each
// product, then the mixed colour, then the compose, each to a level, and a
// mode whose result moves twice as far as the layer's colour or alpha
// (hard-light, difference) doubled the layer's own rounding as well: a
// faint edge came out 3 levels from the float pipeline. Every mode but
// `normal` is now mixed and composed in floats from the 8-bit values and
// rounded once, as the published fallback already did for the other modes'
// mix alone.

/// A px of `src_c` mixed with `bg_c` by `blend_mode` and composed onto it,
/// lerped with `bg_c` by `alpha_mask` when given: worked out in floats from
/// the 8-bit values, as the float pipeline works them out, and rounded to
/// the nearest level once.
#[inline(never)]
#[simd]
pub(crate) fn mix_and_compose<S: Simd>(
    src_c: u8x32<S>,
    bg_c: u8x32<S>,
    blend_mode: BlendMode,
    alpha_mask: Option<u8x32<S>>,
) -> u8x32<S> {
    use crate::fine::highp::compose::ComposeExt;
    let simd = src_c.simd;
    let (src_1, src_2) = to_f32(src_c);
    let (bg_1, bg_2) = to_f32(bg_c);
    let (mask_1, mask_2) = match alpha_mask.map(to_f32) {
        Some((a, b)) => (Some(a), Some(b)),
        None => (None, None),
    };
    let mixed_1 = highp::blend::mix(src_1, bg_1, blend_mode);
    let mixed_2 = highp::blend::mix(src_2, bg_2, blend_mode);
    let res_1 = blend_mode.compose(simd, mixed_1, bg_1, mask_1);
    let res_2 = blend_mode.compose(simd, mixed_2, bg_2, mask_2);
    to_u8(res_1, res_2)
}

// Changed for nakkash (D396): composites translucent, masked, or blended
// layers in floats from the 8-bit `source` and `target` buffers with `opacity`
// kept in `f32`, rounding to 8 bits once instead of quantizing `opacity` and
// rounding after each separate opacity, mask, and composite pass.

/// Composites `source` onto `target` with `opacity` kept in `f32`, optional
/// layer `mask` (returning `0` outside its bounds, matching the highp path),
/// `blend_mode`, and optional strip coverage `alphas`, rounding once to `u8`.
#[inline(never)]
#[simd]
pub(crate) fn composite_layer<S: Simd>(
    simd: S,
    target: &mut [u8],
    source: &[u8],
    start_x: u16,
    row_y: u16,
    blend_mode: BlendMode,
    opacity: f32,
    mask: Option<&Mask>,
    alphas: Option<&[u8]>,
) {
    use crate::fine::highp::compose::ComposeExt;
    let inv_255 = f32x16::splat(simd, 1.0 / 255.0);
    let one = f32x16::splat(simd, 1.0);
    let op = f32x16::splat(simd, opacity);
    let scale_255 = f32x16::splat(simd, 255.0);
    let half = f32x16::splat(simd, 0.5);
    let default_blend = blend_mode == BlendMode::default();
    let default_mix = matches!(blend_mode.mix, Mix::Normal);
    let mut alpha_cols = alphas.map(|a| a.chunks_exact(4));

    for (col_idx, (dest_col, src_col)) in target
        .as_chunks_mut::<16>()
        .0
        .iter_mut()
        .zip(source.as_chunks::<16>().0.iter())
        .enumerate()
    {
        let mut src = u8_to_f32(u8x16::from_slice(simd, src_col)) * inv_255;
        let bg = u8_to_f32(u8x16::from_slice(simd, dest_col)) * inv_255;
        if opacity != 1.0 {
            src *= op;
        }
        if let Some(m) = mask {
            let x = u32::try_from(col_idx)
                .ok()
                .and_then(|c| u32::from(start_x).checked_add(c));
            let sample = |dy: u16| {
                if let Some(x) = x
                    && let Ok(x) = u16::try_from(x)
                    && x < m.width()
                    && let Some(y) = row_y.checked_add(dy)
                    && y < m.height()
                {
                    m.sample(x, y)
                } else {
                    0
                }
            };
            let m_col = [sample(0), sample(1), sample(2), sample(3)];
            src *= expand_col_f32(simd, &m_col, inv_255);
        }
        let cov = alpha_cols
            .as_mut()
            .map(|it| expand_col_f32(simd, it.next().expect("alpha column for strip"), inv_255));
        let res = if default_blend {
            match cov {
                Some(cov) => {
                    let inv = src.splat_4th().mul_add(-cov, one);
                    bg.mul_add(inv, src * cov)
                }
                None => {
                    let inv = one - src.splat_4th();
                    bg.mul_add(inv, src)
                }
            }
        } else {
            let mixed = if default_mix {
                src
            } else {
                highp::blend::mix(src, bg, blend_mode)
            };
            blend_mode.compose(simd, mixed, bg, cov)
        };
        f32_to_u8(scale_255.mul_add(res, half)).store_slice(dest_col);
    }
}

#[inline(always)]
fn expand_col_f32<S: Simd>(simd: S, col: &[u8], inv_255: f32x16<S>) -> f32x16<S> {
    let base = f32x4::from_slice(
        simd,
        &[
            f32::from(col[0]),
            f32::from(col[1]),
            f32::from(col[2]),
            f32::from(col[3]),
        ],
    );
    let res = f32x16::block_splat(base);
    let zip_low = res.zip_low(res);
    zip_low.zip_low(zip_low) * inv_255
}

#[inline(always)]
fn to_f32<S: Simd>(val: u8x32<S>) -> (f32x16<S>, f32x16<S>) {
    let simd = val.simd;
    let (a, b) = simd.split_u8x32(val);
    let mut a = u8_to_f32(a);
    let mut b = u8_to_f32(b);
    a *= f32x16::splat(simd, 1.0 / 255.0);
    b *= f32x16::splat(simd, 1.0 / 255.0);
    (a, b)
}

#[inline(always)]
fn to_u8<S: Simd>(val1: f32x16<S>, val2: f32x16<S>) -> u8x32<S> {
    let val1 =
        f32_to_u8(f32x16::splat(val1.simd, 255.0).mul_add(val1, f32x16::splat(val1.simd, 0.5)));
    let val2 =
        f32_to_u8(f32x16::splat(val2.simd, 255.0).mul_add(val2, f32x16::splat(val2.simd, 0.5)));

    val1.simd.combine_u8x16(val1, val2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fine::highp::compose::ComposeExt;
    use crate::peniko::{Compose, Mix};
    use vello_common::fearless_simd::Fallback;

    const MIXES: [Mix; 15] = [
        Mix::Multiply,
        Mix::Screen,
        Mix::Overlay,
        Mix::Darken,
        Mix::Lighten,
        Mix::ColorDodge,
        Mix::ColorBurn,
        Mix::HardLight,
        Mix::SoftLight,
        Mix::Difference,
        Mix::Exclusion,
        Mix::Hue,
        Mix::Saturation,
        Mix::Color,
        Mix::Luminosity,
    ];

    fn lowp_first_pixel(mix: Mix, src: [u8; 4], bg: [u8; 4], mask: Option<u8>) -> [u8; 4] {
        let simd = Fallback::new();
        let src = u8x32::from_slice(simd, &src.repeat(8));
        let bg = u8x32::from_slice(simd, &bg.repeat(8));
        let mask = mask.map(|m| u8x32::splat(simd, m));
        let res = mix_and_compose(src, bg, BlendMode::new(mix, Compose::SrcOver), mask);
        let mut out = [0; 32];
        res.store_slice(&mut out);
        out[..4].try_into().unwrap()
    }

    fn highp_first_pixel(mix: Mix, src: [u8; 4], bg: [u8; 4], mask: Option<u8>) -> [u8; 4] {
        let simd = Fallback::new();
        let to_f32 = |pixel: [u8; 4]| {
            let pixel = pixel.map(|component| component as f32 * (1.0 / 255.0));
            f32x16::from_slice(simd, &pixel.repeat(4))
        };
        let (src, bg) = (to_f32(src), to_f32(bg));
        let mask = mask.map(|m| f32x16::splat(simd, m as f32 * (1.0 / 255.0)));
        let blend_mode = BlendMode::new(mix, Compose::SrcOver);
        let mixed = highp::blend::mix(src, bg, blend_mode);
        let res = blend_mode.compose(simd, mixed, bg, mask);
        let res = f32_to_u8(f32x16::splat(simd, 255.0).mul_add(res, f32x16::splat(simd, 0.5)));
        let mut out = [0; 16];
        res.store_slice(&mut out);
        out[..4].try_into().unwrap()
    }

    /// The 8-bit pipeline lays a blended px as the float pipeline lays the
    /// same 8-bit values, rounded once: on premultiplied px of every alpha,
    /// with and without a coverage mask, including the inputs that made the
    /// published u8 mixes wrap.
    #[test]
    fn a_blended_px_is_the_float_pipelines_rounded_once() {
        let levels = [0_u8, 1, 2, 20, 92, 128, 129, 131, 193, 254, 255];
        for mix in MIXES {
            for &sa in &levels {
                for &ba in &levels {
                    for &s in levels.iter().filter(|&&s| s <= sa) {
                        for &b in levels.iter().filter(|&&b| b <= ba) {
                            let src = [s, s / 2, sa.min(s.saturating_add(9)), sa];
                            let bg = [b, ba - b / 3, b / 4, ba];
                            for mask in [None, Some(0), Some(77), Some(255)] {
                                assert_eq!(
                                    lowp_first_pixel(mix, src, bg, mask),
                                    highp_first_pixel(mix, src, bg, mask),
                                    "{mix:?} src {src:?} bg {bg:?} mask {mask:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    fn highp_layer_col(
        src: [u8; 4],
        bg: [u8; 4],
        blend_mode: BlendMode,
        opacity: f32,
        mask: Option<u8>,
        alpha: Option<u8>,
    ) -> [u8; 4] {
        let simd = Fallback::new();
        let inv_255 = f32x16::splat(simd, 1.0 / 255.0);
        let to_f32_px = |px: [u8; 4]| {
            let v = px.map(|c| f32::from(c) * (1.0 / 255.0));
            f32x16::from_slice(simd, &v.repeat(4))
        };
        let mut s = to_f32_px(src) * f32x16::splat(simd, opacity);
        let b = to_f32_px(bg);
        if let Some(m) = mask {
            s *= expand_col_f32(simd, &[m; 4], inv_255);
        }
        let cov = alpha.map(|a| expand_col_f32(simd, &[a; 4], inv_255));
        let res = if blend_mode == BlendMode::default() {
            let one = f32x16::splat(simd, 1.0);
            match cov {
                Some(cov) => {
                    let inv = s.splat_4th().mul_add(-cov, one);
                    b.mul_add(inv, s * cov)
                }
                None => {
                    let inv = one - s.splat_4th();
                    b.mul_add(inv, s)
                }
            }
        } else {
            let mixed = if matches!(blend_mode.mix, Mix::Normal) {
                s
            } else {
                highp::blend::mix(s, b, blend_mode)
            };
            blend_mode.compose(simd, mixed, b, cov)
        };
        let out_v = f32_to_u8(f32x16::splat(simd, 255.0).mul_add(res, f32x16::splat(simd, 0.5)));
        let mut out = [0_u8; 16];
        out_v.store_slice(&mut out);
        out[..4].try_into().unwrap()
    }

    #[test]
    fn a_translucent_or_masked_layer_matches_highp_rounded_once() {
        let simd = Fallback::new();
        let mask_data = alloc::vec![200_u8, 127, 63, 10];
        let mask = Mask::from_parts(mask_data, 1, 4);
        let modes = [
            BlendMode::default(),
            BlendMode::new(Mix::Multiply, Compose::SrcOver),
            BlendMode::new(Mix::Difference, Compose::SrcOver),
            BlendMode::new(Mix::Normal, Compose::SrcAtop),
        ];
        let opacities = [0.99_f32, 0.995, 0.5, 1.0];
        let src_px = [140_u8, 110, 80, 152];
        let bg_px = [255_u8, 255, 255, 255];

        for mode in modes {
            for opacity in opacities {
                for use_mask in [false, true] {
                    for start_x in [0_u16, 1_u16] {
                        for alpha in [None, Some(180_u8)] {
                            // 2 columns (8 pixels): col 0 is in-bounds when start_x == 0,
                            // col 1 is always out-of-bounds (must sample 0, not 255).
                            let mut target = bg_px.repeat(8);
                            let source = src_px.repeat(8);
                            let alphas_buf = alpha.map(|a| [a; 8]);
                            composite_layer(
                                simd,
                                &mut target,
                                &source,
                                start_x,
                                0,
                                mode,
                                opacity,
                                use_mask.then_some(&mask),
                                alphas_buf.as_ref().map(<[u8; 8]>::as_slice),
                            );
                            for col in 0_u16..2 {
                                for row in 0_u16..4 {
                                    let expected_mask = use_mask.then(|| {
                                        if start_x + col < mask.width() && row < mask.height() {
                                            mask.sample(start_x + col, row)
                                        } else {
                                            0
                                        }
                                    });
                                    let expected = highp_layer_col(
                                        src_px,
                                        bg_px,
                                        mode,
                                        opacity,
                                        expected_mask,
                                        alpha,
                                    );
                                    let off = usize::from(col) * 16 + usize::from(row) * 4;
                                    assert_eq!(
                                        &target[off..off + 4],
                                        &expected,
                                        "{mode:?} op={opacity} use_mask={use_mask} start_x={start_x} alpha={alpha:?} col={col} row={row}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
