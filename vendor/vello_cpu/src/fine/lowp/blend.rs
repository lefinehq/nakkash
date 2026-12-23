// Copyright 2025 the Vello Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use crate::fine::{highp, u8_to_f32};
use crate::peniko::BlendMode;
use fearless_simd_macros::simd;
use vello_common::fearless_simd::*;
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
}
