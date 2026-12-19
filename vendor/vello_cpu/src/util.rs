// Copyright 2025 the Vello Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use crate::peniko::ImageQuality;
use vello_common::encode::EncodedImage;
use vello_common::fearless_simd::{f32x4, prelude::*, u8x32};
use vello_common::math::FloatExt;
use vello_common::util::{Div255Ext, narrow, widen};

pub(crate) mod scalar {
    /// Perform an approximate division by 255.
    ///
    /// There are three reasons for having this method.
    /// 1) Divisions are slower than shifting + adding, and the compiler does not seem to replace
    ///    divisions by 255 with an equivalent (this was verified by benchmarking; doing / 255 was
    ///    significantly slower).
    /// 2) Integer divisions are usually not available in SIMD, so this provides a good baseline
    ///    implementation.
    /// 3) There are two options for performing the division: One is to perform the division
    ///    in a way that completely preserves the rounding semantics of a integer division by
    ///    255. This could be achieved using [`div_255_exact`].
    ///    The second approach (used here) has slightly different rounding behavior to a
    ///    normal division by 255, but is much faster (see <https://github.com/linebender/vello/issues/904>)
    ///    and therefore preferable for the high-performance pipeline.
    ///
    /// Four properties worth mentioning:
    /// - This actually calculates the ceiling of `val / 256`.
    /// - Within the allowed range for `val`, rounding errors do not appear for values divisible by 255, i.e. any call `div_255(val * 255)` will always yield `val`.
    /// - If there is a discrepancy, this division will always yield a value 1 higher than the original.
    /// - This holds for values of `val` up to and including `65279`. You should not call this function with higher values.
    #[allow(
        dead_code,
        reason = "the fast pipeline rounds through `div_255_round` (D226); kept with its tests"
    )]
    #[inline(always)]
    pub(crate) const fn div_255(val: u16) -> u16 {
        debug_assert!(
            val < 65280,
            "the properties of `div_255` do not hold for values of `65280` or greater"
        );
        (val + 255) >> 8
    }

    /// Changed for nakkash (D226): division by 255 rounded to the nearest
    /// whole value, `round(val / 255)`,
    /// for values up to `65152`: the scalar form of
    /// [`Div255RoundExt`](super::Div255RoundExt).
    #[inline(always)]
    pub(crate) const fn div_255_round(val: u16) -> u16 {
        let v = val + 128;
        (v + (v >> 8)) >> 8
    }

    /// Perform an exact division by 255.
    ///
    /// This yields the same result as `val / 255`, but is slower than [`div_255`].
    /// This holds for values of `val` up to and including `65279`. You should not call this
    /// function with higher values.
    #[allow(dead_code, reason = "documents the scalar version of `div_255_exact`")]
    #[inline(always)]
    pub(crate) const fn div_255_exact(val: u16) -> u16 {
        debug_assert!(
            val < 65280,
            "`div_255_exact` overflows for values of `65280` or greater"
        );
        (val + (val >> 8) + 1) >> 8
    }

    #[cfg(test)]
    mod tests {
        use crate::util::scalar::{div_255, div_255_exact, div_255_round};

        #[test]
        fn div_255_properties() {
            for i in 0_u16..256 * 255 {
                let expected = i / 255;
                let actual = div_255(i);

                assert!(
                    expected <= actual,
                    "In case of a discrepancy, the division should yield a value higher than the original."
                );

                let diff = expected.abs_diff(actual);
                assert!(diff <= 1, "Rounding error shouldn't be higher than 1.");

                if i % 255 == 0 {
                    assert_eq!(diff, 0, "Division should be accurate for multiples of 255.");
                }
            }
        }

        #[test]
        fn div_255_exact_matches_integer_division() {
            for i in 0_u16..256 * 255 {
                assert_eq!(div_255_exact(i), i / 255);
            }
        }

        #[test]
        fn div_255_round_rounds_to_the_nearest_value() {
            for i in 0_u16..=65152 {
                assert_eq!(u32::from(div_255_round(i)), (u32::from(i) * 2 + 255) / 510);
            }
        }
    }
}

/// Changed for nakkash (D226): division by 255 rounded to the nearest whole
/// value, for values up to `65152`: `round(v / 255)`, exactly. The fast pipeline's every product of
/// two 8-bit values is brought back to 8 bits through this, so each step is
/// off by at most half a level, as a float pipeline rounded once would be,
/// where [`Div255Ext::div_255`] is off by up to a whole level, always up,
/// and the steps of a layer drawn through several of them add up.
pub(crate) trait Div255RoundExt {
    fn div_255_round(self) -> Self;
}

impl<T> Div255RoundExt for T
where
    T: Div255Ext
        + Copy
        + core::ops::Add<Output = T>
        + core::ops::Add<u16, Output = T>
        + core::ops::Shr<u32, Output = T>,
{
    #[inline(always)]
    fn div_255_round(self) -> Self {
        let v = self + 128_u16;
        (v + (v >> 8_u32)) >> 8_u32
    }
}

/// Changed for nakkash (D226): the product of two vectors of 8-bit values
/// over 255, widened, rounded to the nearest whole value ([`Div255RoundExt`]).
#[inline(always)]
pub(crate) fn normalized_mul_u8<S, V>(a: V, b: V) -> <V::Widened as SimdCombine<S>>::Combined
where
    S: Simd,
    V: SimdWiden<S>,
    V::Widened: SimdCombine<S>,
    <V::Widened as SimdCombine<S>>::Combined: Div255RoundExt,
{
    let a = widen(a);
    let b = widen(b);
    (a * b).div_255_round()
}

pub(crate) trait NormalizedMulExt {
    fn normalized_mul(self, other: Self) -> Self;
}

impl<S: Simd> NormalizedMulExt for u8x32<S> {
    #[inline(always)]
    fn normalized_mul(self, other: Self) -> Self {
        narrow(normalized_mul_u8(self, other))
    }
}

pub(crate) trait EncodedImageExt {
    fn has_skew(&self) -> bool;
    fn nearest_neighbor(&self) -> bool;
}

impl EncodedImageExt for EncodedImage {
    fn has_skew(&self) -> bool {
        !(self.x_advance.y as f32).is_nearly_zero() || !(self.y_advance.x as f32).is_nearly_zero()
    }

    fn nearest_neighbor(&self) -> bool {
        self.sampler.quality == ImageQuality::Low
    }
}

pub(crate) trait Premultiply {
    fn premultiply(self, alphas: Self) -> Self;
    fn unpremultiply(self, alphas: Self) -> Self;
}

impl<S: Simd> Premultiply for f32x4<S> {
    #[inline(always)]
    fn premultiply(self, alphas: Self) -> Self {
        self * alphas
    }

    #[inline(always)]
    fn unpremultiply(self, alphas: Self) -> Self {
        let zero = Self::splat(alphas.simd, 0.0);
        let divided = self / alphas;

        self.simd
            .select_f32x4(self.simd.simd_eq_f32x4(alphas, zero), zero, divided)
    }
}
