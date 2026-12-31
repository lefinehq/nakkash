//! Colour effects: each changes every pixel on its own, on its straight
//! (not premultiplied) colour, and keeps its alpha unless it works on the
//! alpha channel.
//!
//! The formulas follow the usual definitions of these corrections. Where a
//! project's effect has more than one reading, the one chosen is said at
//! the function.

use nakkash_format::spline::Spline;
use vello_cpu::kurbo::{Point, Rect};

use crate::ToLayer;

use crate::effect::{Curve, ParamValue, Space};
use crate::par;
use crate::pixels::Pixels;

/// Rec. 601 luma weights, which tints and colourising read lightness by.
pub const LUMA: [f32; 3] = [0.299, 0.587, 0.114];

/// Runs `change` on the straight RGBA of every pixel that is not
/// transparent, and premultiplies the result again.
pub(crate) fn each(pixels: &mut Pixels, change: impl Fn([f32; 4]) -> [f32; 4] + Sync) {
    par::each(pixels.data_mut(), |_, pixel| {
        let alpha = pixel[3];
        if alpha <= 0.0 {
            return;
        }
        let straight = [pixel[0] / alpha, pixel[1] / alpha, pixel[2] / alpha, alpha];
        let [r, g, b, a] = change(straight).map(|c| c.clamp(0.0, 1.0));
        *pixel = [r * a, g * a, b * a, a];
    });
}

/// The number in `values[i]`.
pub(crate) fn number(values: &[ParamValue], i: usize) -> f32 {
    match values[i] {
        ParamValue::Number(n) => n,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// The choice in `values[i]`.
pub(crate) fn choice(values: &[ParamValue], i: usize) -> usize {
    match values[i] {
        ParamValue::Choice(c) => usize::from(c),
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// The colour in `values[i]`, as straight RGB.
pub(crate) fn rgb(values: &[ParamValue], i: usize) -> [f32; 3] {
    match values[i] {
        ParamValue::Color(c) => [c.r, c.g, c.b],
        _ => unreachable!("`Effect::new` checks the parameter types"),
    }
}

/// Which of a pixel's four channels a `channel` choice changes: `rgb`
/// (0) the three colours, then red, green, blue and alpha.
fn channels(choice: usize) -> &'static [usize] {
    match choice {
        0 => &[0, 1, 2],
        1 => &[0],
        2 => &[1],
        3 => &[2],
        _ => &[3],
    }
}

/// Which pixels' centres lie in a layer's box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxTest {
    /// From pixels of the grid to the layer's own coordinates.
    pub back: ToLayer,
    /// The box, in the layer's own coordinates.
    pub bounds: Rect,
}

impl BoxTest {
    /// The centre of the pixel at column `x`, row `y`, in the layer's own
    /// coordinates.
    pub fn centre(&self, x: usize, y: usize) -> Point {
        self.back.pixel(x, y)
    }

    /// Whether the centre of the pixel at column `x`, row `y` lies in the
    /// box.
    pub fn contains(&self, x: usize, y: usize) -> bool {
        self.bounds.contains(self.centre(x, y))
    }
}

/// `fill`'s plan on pixels: the colour, at its alpha times the effect's
/// opacity, laid "source-atop" each pixel, or "xor" each pixel of the
/// layer's box when inverted; then every pixel faded by `layer-opacity`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fill {
    /// The colour, straight red, green and blue.
    pub rgb: [f32; 3],
    /// How much of it replaces the content: its alpha times the opacity.
    pub share: f32,
    /// What every channel of the result, alpha too, is multiplied by
    /// afterwards: the effect's `layer-opacity`.
    pub fade: f32,
    /// Whether it fills where the content is not, rather than the content.
    pub inverted: bool,
    /// Inverted, the layer's box, where it fills; `None` for every pixel,
    /// and when not inverted.
    pub inside: Option<BoxTest>,
}

/// [`Fill`] from `fill`'s values in `space`.
pub(crate) fn fill_plan(values: &[ParamValue], space: &Space) -> Fill {
    let [
        ParamValue::Color(color),
        ParamValue::Number(opacity),
        ParamValue::Number(layer_opacity),
        ParamValue::Choice(invert),
        ..,
    ] = values
    else {
        unreachable!("`Effect::new` checks the fill parameters");
    };
    let inverted = *invert != 0;
    Fill {
        rgb: [color.r, color.g, color.b],
        share: color.a * opacity,
        fade: *layer_opacity,
        inverted,
        inside: match inverted {
            true => space.bounds.map(|bounds| BoxTest {
                back: space.to_layer(),
                bounds,
            }),
            false => None,
        },
    }
}

/// `tint`'s plan: each colour's luma picks a colour between `black` and
/// `white`, which replaces it by `amount`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tint {
    /// The colour luma 0 picks, straight RGB.
    pub black: [f32; 3],
    /// The colour luma 1 picks, straight RGB.
    pub white: [f32; 3],
    /// How much of the picked colour replaces the pixel's, 0 to 1.
    pub amount: f32,
}

/// [`Tint`] from `tint`'s values.
pub(crate) fn tint_plan(values: &[ParamValue], _: &Space) -> Tint {
    Tint {
        black: rgb(values, 0),
        white: rgb(values, 1),
        amount: number(values, 2),
    }
}

/// `tint`, see [`Tint`].
pub(crate) fn tint(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let Tint {
        black,
        white,
        amount,
    } = tint_plan(values, space);
    each(pixels, |[r, g, b, a]| {
        let luma = r * LUMA[0] + g * LUMA[1] + b * LUMA[2];
        let tinted: [f32; 3] = std::array::from_fn(|c| black[c] + (white[c] - black[c]) * luma);
        [
            r + (tinted[0] - r) * amount,
            g + (tinted[1] - g) * amount,
            b + (tinted[2] - b) * amount,
            a,
        ]
    });
}

/// `tritone`'s plan: each colour's luma picks a colour on the line from
/// `shadows` (luma 0) through `midtones` (luma ½) to `highlights` (luma 1),
/// and keeps `blend` of its own colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tritone {
    /// The colour luma 0 picks, straight RGB.
    pub shadows: [f32; 3],
    /// The colour luma ½ picks, straight RGB.
    pub midtones: [f32; 3],
    /// The colour luma 1 picks, straight RGB.
    pub highlights: [f32; 3],
    /// How much of the pixel's own colour stays, 0 to 1.
    pub blend: f32,
}

impl Tritone {
    /// The colour `luma` picks: the two stops either side of it, mixed by
    /// where it lies between them. Luma outside 0 to 1 picks an end.
    pub fn pick(&self, luma: f32) -> [f32; 3] {
        let luma = luma.clamp(0.0, 1.0);
        let (from, to, share) = match luma < 0.5 {
            true => (self.shadows, self.midtones, luma * 2.0),
            false => (self.midtones, self.highlights, luma * 2.0 - 1.0),
        };
        std::array::from_fn(|c| from[c] + (to[c] - from[c]) * share)
    }
}

/// [`Tritone`] from `tritone`'s values.
pub(crate) fn tritone_plan(values: &[ParamValue], _: &Space) -> Tritone {
    tritone_from(values)
}

fn tritone_from(values: &[ParamValue]) -> Tritone {
    Tritone {
        shadows: rgb(values, 0),
        midtones: rgb(values, 1),
        highlights: rgb(values, 2),
        blend: number(values, 3),
    }
}

/// Whether `tritone` amplifies 8-bit input rounding past unit slope.
pub(crate) fn tritone_steep(values: &[ParamValue]) -> bool {
    let plan = tritone_from(values);
    let gain = 1.0 - plan.blend.clamp(0.0, 1.0);
    let seg =
        |a: [f32; 3], b: [f32; 3]| (0..3).map(|c| (b[c] - a[c]).abs()).fold(0.0_f32, f32::max);
    2.0 * gain * seg(plan.shadows, plan.midtones).max(seg(plan.midtones, plan.highlights)) > 1.0
}

/// `tritone`, see [`Tritone`].
pub(crate) fn tritone(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = tritone_plan(values, space);
    each(pixels, |[r, g, b, a]| {
        let toned = plan.pick(r * LUMA[0] + g * LUMA[1] + b * LUMA[2]);
        [
            toned[0] + (r - toned[0]) * plan.blend,
            toned[1] + (g - toned[1]) * plan.blend,
            toned[2] + (b - toned[2]) * plan.blend,
            a,
        ]
    });
}

/// `toner`: maps pixel luminance across 2 (`duotone`), 3 (`tritone`), or 5
/// (`pentone`) tonal colour stops, or fills with `midtones` (`solid`), then
/// blends back with the original colour by `blend`.
pub(crate) fn toner(pixels: &mut Pixels, values: &[ParamValue], _: &Space) {
    let shadows = rgb(values, 0);
    let darktones = rgb(values, 1);
    let midtones = rgb(values, 2);
    let brights = rgb(values, 3);
    let highlights = rgb(values, 4);
    let blend = number(values, 5).clamp(0.0, 1.0);
    let mode = choice(values, 6);
    let lerp3 = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
        [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
        ]
    };
    each(pixels, |[r, g, b, a]| {
        let luma = (r * LUMA[0] + g * LUMA[1] + b * LUMA[2]).clamp(0.0, 1.0);
        let toned = match mode {
            // duotone
            1 => lerp3(shadows, highlights, luma),
            // pentone
            2 => {
                let stops = [shadows, darktones, midtones, brights, highlights];
                let scaled = luma * 4.0;
                let i = (scaled.floor() as usize).min(3);
                lerp3(stops[i], stops[i + 1], scaled - i as f32)
            }
            // solid
            3 => midtones,
            // tritone (default)
            _ => {
                if luma < 0.5 {
                    lerp3(shadows, midtones, luma * 2.0)
                } else {
                    lerp3(midtones, highlights, luma * 2.0 - 1.0)
                }
            }
        };
        [
            toned[0] + (r - toned[0]) * blend,
            toned[1] + (g - toned[1]) * blend,
            toned[2] + (b - toned[2]) * blend,
            a,
        ]
    });
}

/// Whether `toner` amplifies 8-bit input rounding past unit slope.
pub(crate) fn toner_steep(values: &[ParamValue]) -> bool {
    let gain = 1.0 - number(values, 5).clamp(0.0, 1.0);
    let seg =
        |a: [f32; 3], b: [f32; 3]| (0..3).map(|c| (b[c] - a[c]).abs()).fold(0.0_f32, f32::max);
    match choice(values, 6) {
        1 | 3 => false,
        2 => {
            let stops = [
                rgb(values, 0),
                rgb(values, 1),
                rgb(values, 2),
                rgb(values, 3),
                rgb(values, 4),
            ];
            let max_seg = stops
                .windows(2)
                .map(|w| seg(w[0], w[1]))
                .fold(0.0_f32, f32::max);
            4.0 * gain * max_seg > 1.0
        }
        _ => {
            let max_seg =
                seg(rgb(values, 0), rgb(values, 2)).max(seg(rgb(values, 2), rgb(values, 4)));
            2.0 * gain * max_seg > 1.0
        }
    }
}

/// `color-threshold`: binarizes luminance, RGB, saturation, or alpha against
/// `level`, optionally inverted, and blends back with the original by `blend`.
pub(crate) fn color_threshold(pixels: &mut Pixels, values: &[ParamValue], _: &Space) {
    let level = number(values, 0).clamp(0.0, 1.0);
    let blend = number(values, 1).clamp(0.0, 1.0);
    let channel = choice(values, 2);
    let invert = choice(values, 3) == 1;
    let pick = |v: f32| -> f32 {
        let on = if invert { v < level } else { v >= level };
        if on { 1.0 } else { 0.0 }
    };
    if channel == 3 {
        // Alpha threshold: operates directly on premultiplied alpha while preserving RGB colour.
        for p in pixels.data_mut() {
            let a_in = p[3].clamp(0.0, 1.0);
            let a_t = pick(a_in);
            let a_out = a_t + (a_in - a_t) * blend;
            if a_out <= 0.0 {
                *p = [0.0; 4];
            } else if a_in > 1e-5 {
                let s = a_out / a_in;
                p[0] = (p[0] * s).clamp(0.0, a_out);
                p[1] = (p[1] * s).clamp(0.0, a_out);
                p[2] = (p[2] * s).clamp(0.0, a_out);
                p[3] = a_out;
            } else {
                *p = [0.0, 0.0, 0.0, a_out];
            }
        }
        return;
    }
    each(pixels, |[r, g, b, a]| {
        let out = match channel {
            // rgb
            1 => [pick(r), pick(g), pick(b)],
            // saturation
            2 => {
                let hi = r.max(g).max(b);
                let lo = r.min(g).min(b);
                let sat = if hi > 1e-6 { (hi - lo) / hi } else { 0.0 };
                let v = pick(sat);
                [v, v, v]
            }
            // luminance (default)
            _ => {
                let luma = r * LUMA[0] + g * LUMA[1] + b * LUMA[2];
                let v = pick(luma);
                [v, v, v]
            }
        };
        [
            out[0] + (r - out[0]) * blend,
            out[1] + (g - out[1]) * blend,
            out[2] + (b - out[2]) * blend,
            a,
        ]
    });
}

/// Whether `color-threshold` amplifies 8-bit input rounding (any blend below
/// 1 applies a binary cut).
pub(crate) fn color_threshold_steep(values: &[ParamValue]) -> bool {
    number(values, 1).clamp(0.0, 1.0) < 1.0
}

/// Added to a level times the bands before it is cut to its band, so a
/// level on a band's lower edge that rounding left a hair short of it,
/// such as 8-bit 102 at 255 levels, still falls in it.
const POSTERIZE_SLACK: f32 = 1e-4;

/// `posterize`'s plan: each colour channel cut into `levels` bands of
/// equal width, every level in a band drawn as one of `levels` levels
/// spread evenly from black to white ([D154]).
///
/// [D154]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D154-a-posterize-cuts-each-channel-into-bands-of-equal-width.md
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Posterize {
    /// How many levels each channel keeps: a whole number, 2 to 255.
    pub levels: f32,
}

impl Posterize {
    /// The level `level` is drawn as: the band it falls in, of `levels`
    /// bands from 0 to 1 with white in the top one, as a share of the
    /// highest band. Black and white stay; at 255 levels no level moves
    /// by more than one step of 8 bits.
    pub fn level(&self, level: f32) -> f32 {
        let top = self.levels - 1.0;
        ((level.clamp(0.0, 1.0) * self.levels + POSTERIZE_SLACK).floor()).min(top) / top
    }
}

/// [`Posterize`] from `posterize`'s values: `level` to the nearest whole
/// number, held to 2 to 255.
pub(crate) fn posterize_plan(values: &[ParamValue], _: &Space) -> Posterize {
    posterize_from(values)
}

fn posterize_from(values: &[ParamValue]) -> Posterize {
    Posterize {
        levels: number(values, 0).round().clamp(2.0, 255.0),
    }
}

/// Whether `posterize` amplifies 8-bit input rounding (any quantization below
/// 255 levels introduces step discontinuities).
pub(crate) fn posterize_steep(values: &[ParamValue]) -> bool {
    posterize_from(values).levels < 255.0
}

/// `posterize`: each straight colour channel through [`Posterize::level`];
/// alpha is kept.
pub(crate) fn posterize(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = posterize_plan(values, space);
    each(pixels, |[r, g, b, a]| {
        [plan.level(r), plan.level(g), plan.level(b), a]
    });
}

/// `hue-saturation`'s plan: in `adjust`, hues turn by `hue` degrees,
/// saturation and lightness move towards their ends by their shares; in
/// `colorize`, every colour takes the `colorize-` hue and saturation and
/// keeps its own HSL lightness, moved by `colorize-lightness`, so a
/// lighter colour is as saturated. Lightness at 1 is white
/// and at -1 black. A share moves a value towards 0 when below 0, towards 1
/// when above.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HueSaturation {
    /// Each colour's hue turned, its saturation and lightness moved.
    Adjust {
        /// How far hues turn, in turns.
        turn: f32,
        /// How far saturation moves, -1 to 1.
        saturation: f32,
        /// How far lightness moves, -1 to 1.
        lightness: f32,
    },
    /// Every colour given one hue and saturation at its own lightness.
    Colorize {
        /// The hue, a turn from 0 to 1.
        hue: f32,
        /// The saturation, 0 to 1.
        saturation: f32,
        /// How far lightness moves, -1 to 1.
        lightness: f32,
    },
}

/// [`HueSaturation`] from `hue-saturation`'s values.
pub(crate) fn hue_saturation_plan(values: &[ParamValue], _: &Space) -> HueSaturation {
    hue_saturation_from(values)
}

fn hue_saturation_from(values: &[ParamValue]) -> HueSaturation {
    match choice(values, 6) == 1 {
        false => HueSaturation::Adjust {
            turn: number(values, 0) / 360.0,
            saturation: number(values, 1),
            lightness: number(values, 2),
        },
        true => HueSaturation::Colorize {
            hue: (number(values, 3) / 360.0).rem_euclid(1.0),
            saturation: number(values, 4),
            lightness: number(values, 5),
        },
    }
}

/// Whether `hue-saturation` amplifies 8-bit input rounding via saturation
/// boost or hue-rotation singularities near grey.
pub(crate) fn hue_saturation_steep(values: &[ParamValue]) -> bool {
    match hue_saturation_from(values) {
        HueSaturation::Adjust {
            turn, saturation, ..
        } => saturation > 0.0 || turn.rem_euclid(1.0) != 0.0,
        HueSaturation::Colorize {
            saturation,
            lightness,
            ..
        } => (1.0 + saturation.clamp(0.0, 1.0)) * (1.0 - lightness.clamp(-1.0, 1.0).abs()) > 1.0,
    }
}

/// `hue-saturation`, see [`HueSaturation`].
pub(crate) fn hue_saturation(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let towards = |value: f32, by: f32| match by < 0.0 {
        true => value * (1.0 + by),
        false => value + (1.0 - value) * by,
    };
    let lighten = |[r, g, b]: [f32; 3], by: f32| [r, g, b].map(|c| towards(c, by));
    match hue_saturation_plan(values, space) {
        HueSaturation::Adjust {
            turn,
            saturation,
            lightness,
        } => {
            each(pixels, |[r, g, b, a]| {
                let [h, s, l] = to_hsl([r, g, b]);
                let turned = from_hsl([(h + turn).rem_euclid(1.0), towards(s, saturation), l]);
                let [r, g, b] = lighten(turned, lightness);
                [r, g, b, a]
            });
        }
        HueSaturation::Colorize {
            hue,
            saturation,
            lightness,
        } => {
            each(pixels, |[r, g, b, a]| {
                let [_, _, own] = to_hsl([r, g, b]);
                let [r, g, b] = from_hsl([hue, saturation, towards(own, lightness)]);
                [r, g, b, a]
            });
        }
    }
}

/// `exposure`'s plan: light times 2 to the `exposure`, plus `offset`,
/// raised to 1/`gamma`. In `linear` space the values are decoded from sRGB
/// first and encoded again after, as the light a camera records.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Exposure {
    /// What light is multiplied by: 2 to the `exposure`.
    pub scale: f32,
    /// What is added to it after.
    pub offset: f32,
    /// The gamma the result is raised to 1 over.
    pub gamma: f32,
    /// Whether values are decoded from sRGB first and encoded after.
    pub linear: bool,
}

/// [`Exposure`] from `exposure`'s values.
pub(crate) fn exposure_plan(values: &[ParamValue], _: &Space) -> Exposure {
    exposure_from(values)
}

fn exposure_from(values: &[ParamValue]) -> Exposure {
    Exposure {
        scale: number(values, 0).exp2(),
        offset: number(values, 1),
        gamma: number(values, 2),
        linear: choice(values, 3) == 0,
    }
}

/// Whether `exposure` amplifies 8-bit input rounding past unit slope.
pub(crate) fn exposure_steep(values: &[ParamValue]) -> bool {
    let e = exposure_from(values);
    !(e.scale.is_finite() && e.offset.is_finite() && e.gamma.is_finite())
        || e.gamma <= 0.0
        || e.scale > 1.0
        || e.gamma != 1.0
        || (e.linear && e.offset != 0.0)
}

/// `exposure`, see [`Exposure`].
pub(crate) fn exposure(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let Exposure {
        scale,
        offset,
        gamma,
        linear,
    } = exposure_plan(values, space);
    let change = |c: f32| {
        let light = if linear { decode(c) } else { c };
        let light = (light * scale + offset).max(0.0).powf(1.0 / gamma);
        if linear { encode(light) } else { light }
    };
    each(pixels, |[r, g, b, a]| [change(r), change(g), change(b), a]);
}

/// How steeply `brightness-contrast`'s brightness bends its curve: its
/// power is 2 to this times the brightness's size, fitted to the original's
/// levels ([evidence B1](https://github.com/lefinehq/nakkash/blob/main/docs/design/aep-evidence.md#brightness-and-contrast)).
pub const BRIGHTNESS_STEEPNESS: f32 = 1.7;

/// How the shape of `brightness-contrast`'s brightness curve follows its
/// power: the shape is the power raised to this, fitted with
/// [`BRIGHTNESS_STEEPNESS`].
pub const BRIGHTNESS_SHAPE: f32 = 0.21;

/// The least contrast `brightness-contrast`'s curves take: any lower
/// draws as this, as the original does.
pub const LEAST_CONTRAST: f32 = -0.5;

/// `brightness-contrast`'s plan: each colour level bent by curves that keep
/// black and white, or moved along a straight line (`legacy`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BrightnessContrast {
    /// The level, held to 0 to 1, first moved by `contrast` times
    /// `x(1 − x)(2x − 1)`, an S curve about mid grey (`contrast` at least
    /// [`LEAST_CONTRAST`]); then, while `power` is not 1, through
    /// `1 − (1 − x^shape)^power` to brighten, or the inverse of that
    /// curve, `(1 − (1 − x)^(1/power))^(1/shape)`, to darken.
    Curved {
        /// The share of the S curve added.
        contrast: f32,
        /// 2 to [`BRIGHTNESS_STEEPNESS`] times the brightness's size.
        power: f32,
        /// `power` to [`BRIGHTNESS_SHAPE`].
        shape: f32,
        /// Whether the brightness is below 0, so the curve is inverted.
        darken: bool,
    },
    /// The level plus `offset`, its distance from mid grey then times
    /// `slope`, unclipped until the result; an infinite slope is a
    /// threshold, mid grey and above going to 1.
    Legacy {
        /// The brightness, added to the level.
        offset: f32,
        /// `1 / (1 − contrast)` for a contrast of 0 or more, `1 + contrast`
        /// below.
        slope: f32,
    },
}

impl BrightnessContrast {
    /// What the level `c`, straight, becomes, before it is held to 0 to 1.
    pub fn level(&self, c: f32) -> f32 {
        match *self {
            BrightnessContrast::Curved {
                contrast,
                power,
                shape,
                darken,
            } => {
                let x = c.clamp(0.0, 1.0);
                // Rounding may take the curve a bit past 0 or 1, which a
                // power would turn into nothing.
                let x = (x + contrast * x * (1.0 - x) * (2.0 * x - 1.0)).clamp(0.0, 1.0);
                match (power == 1.0, darken) {
                    (true, _) => x,
                    (false, false) => 1.0 - (1.0 - x.powf(shape)).max(0.0).powf(power),
                    (false, true) => (1.0 - (1.0 - x).max(0.0).powf(1.0 / power))
                        .max(0.0)
                        .powf(1.0 / shape),
                }
            }
            BrightnessContrast::Legacy { offset, slope } => {
                let from_grey = c + offset - 0.5;
                match slope.is_finite() {
                    true => from_grey * slope + 0.5,
                    false => f32::from(u8::from(from_grey >= 0.0)),
                }
            }
        }
    }
    /// The maximum absolute slope of the transfer curve on `[0, 1]`.
    pub fn max_slope(&self) -> f32 {
        match *self {
            BrightnessContrast::Curved {
                contrast,
                power,
                shape,
                darken,
            } => {
                if darken && power > 1.0 {
                    return f32::INFINITY;
                }
                let contrast_slope = if contrast > 0.0 {
                    1.0 + 0.5 * contrast
                } else {
                    1.0 - contrast
                };
                let bright_slope = if power > 1.0 && shape > 1.0 {
                    let u = (shape - 1.0) / (power * shape - 1.0);
                    if u > 0.0 && u < 1.0 {
                        power * shape * u.powf((shape - 1.0) / shape) * (1.0 - u).powf(power - 1.0)
                    } else {
                        1.0
                    }
                } else {
                    1.0
                };
                contrast_slope * bright_slope
            }
            BrightnessContrast::Legacy { slope, .. } => {
                if slope.is_finite() {
                    slope.abs()
                } else {
                    f32::INFINITY
                }
            }
        }
    }

    /// Whether the transfer curve amplifies 8-bit input rounding past unit
    /// slope.
    pub fn steep(&self) -> bool {
        self.max_slope() > 1.0
    }
}

/// [`BrightnessContrast`] from `brightness-contrast`'s values.
pub(crate) fn brightness_contrast_plan(values: &[ParamValue], _: &Space) -> BrightnessContrast {
    brightness_contrast_from(values)
}

fn brightness_contrast_from(values: &[ParamValue]) -> BrightnessContrast {
    let (brightness, contrast) = (number(values, 0), number(values, 1));
    match choice(values, 2) {
        0 => {
            let power = (BRIGHTNESS_STEEPNESS * brightness.abs()).exp2();
            BrightnessContrast::Curved {
                contrast: contrast.max(LEAST_CONTRAST),
                power,
                shape: power.powf(BRIGHTNESS_SHAPE),
                darken: brightness < 0.0,
            }
        }
        _ => BrightnessContrast::Legacy {
            offset: brightness,
            slope: match contrast >= 0.0 {
                true => 1.0 / (1.0 - contrast),
                false => 1.0 + contrast,
            },
        },
    }
}

/// Whether `brightness-contrast` amplifies 8-bit input rounding past unit
/// slope.
pub(crate) fn brightness_contrast_steep(values: &[ParamValue]) -> bool {
    brightness_contrast_from(values).steep()
}

/// `brightness-contrast`, see [`BrightnessContrast`].
pub(crate) fn brightness_contrast(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = brightness_contrast_plan(values, space);
    each(pixels, |[r, g, b, a]| {
        [plan.level(r), plan.level(g), plan.level(b), a]
    });
}

/// `photo-filter`: physical optical filter in linear sRGB multiplying by
/// `1 - density * (1 - filter_linear)` and, when `preserve-luminosity` is `on`,
/// restoring each pixel's original CIE L*a*b* lightness (`L*`).
pub(crate) fn photo_filter(pixels: &mut Pixels, values: &[ParamValue], _: &Space) {
    let density = number(values, 0).clamp(0.0, 1.0);
    if density <= 0.0 {
        return;
    }
    let filter_lin = rgb(values, 1).map(srgb_to_linear);
    let preserve = choice(values, 2) == 0;
    let tint = filter_lin.map(|c| 1.0 - density * (1.0 - c));
    each(pixels, |[r, g, b, a]| {
        let src_lin = [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b)];
        let filtered = [
            src_lin[0] * tint[0],
            src_lin[1] * tint[1],
            src_lin[2] * tint[2],
        ];
        let out_lin = if preserve {
            let l_src = linear_to_lab(src_lin)[0];
            let [_, la, lb] = linear_to_lab(filtered);
            lab_to_linear([l_src, la, lb])
        } else {
            filtered
        };
        [
            linear_to_srgb(out_lin[0]),
            linear_to_srgb(out_lin[1]),
            linear_to_srgb(out_lin[2]),
            a,
        ]
    });
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn linear_to_lab([r, g, b]: [f32; 3]) -> [f32; 3] {
    // D65 sRGB -> CIE XYZ normalized to D65 white point (0.95047, 1.0, 1.08883).
    let x = (0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b) / 0.950_47;
    let y = 0.212_672_9 * r + 0.715_152_2 * g + 0.072_175 * b;
    let z = (0.019_333_9 * r + 0.119_192 * g + 0.950_304_1 * b) / 1.088_83;
    let f = |t: f32| {
        const EPS: f32 = 216.0 / 24389.0;
        const K: f32 = 24389.0 / 27.0;
        if t > EPS {
            t.cbrt()
        } else {
            (K * t + 16.0) / 116.0
        }
    };
    let (fx, fy, fz) = (f(x.max(0.0)), f(y.max(0.0)), f(z.max(0.0)));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn lab_to_linear([l, a, b]: [f32; 3]) -> [f32; 3] {
    let fy = (l + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b / 200.0;
    let inv = |t: f32| {
        const DELTA: f32 = 6.0 / 29.0;
        if t > DELTA {
            t * t * t
        } else {
            3.0 * DELTA * DELTA * (t - 4.0 / 29.0)
        }
    };
    let x = inv(fx) * 0.950_47;
    let y = inv(fy);
    let z = inv(fz) * 1.088_83;
    [
        3.240_454_2 * x - 1.537_138_5 * y - 0.498_531_4 * z,
        -0.969_266 * x + 1.876_010_8 * y + 0.041_556 * z,
        0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z,
    ]
}

/// `levels`' plan: each level of the channels maps from `input_black`–
/// `input_white` to `output_black`–`output_white` through a power of
/// 1/`gamma`, clipped. An input range of no width is a threshold at
/// `input_white`; a gamma not above 0 sends every level to `output_black`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    /// The level that maps to `output_black`.
    pub input_black: f32,
    /// The level that maps to `output_white`.
    pub input_white: f32,
    /// The gamma levels are raised to 1 over, between the two.
    pub gamma: f32,
    /// What `input_black` becomes.
    pub output_black: f32,
    /// What `input_white` becomes.
    pub output_white: f32,
    /// The channels changed: 0, 1 and 2 red, green and blue, 3 alpha.
    pub channels: &'static [usize],
}

/// [`Levels`] from `levels`' values.
pub(crate) fn levels_plan(values: &[ParamValue], _: &Space) -> Levels {
    levels_from(values)
}

fn levels_from(values: &[ParamValue]) -> Levels {
    let [input_black, input_white, gamma, output_black, output_white] =
        std::array::from_fn(|i| number(values, i));
    Levels {
        input_black,
        input_white,
        gamma,
        output_black,
        output_white,
        channels: channels(choice(values, 5)),
    }
}

/// Whether `levels` raises faint alpha or amplifies 8-bit input rounding past
/// unit slope.
pub(crate) fn levels_steep(values: &[ParamValue]) -> bool {
    let l = levels_from(values);
    let in_span = (l.input_white - l.input_black).abs();
    let out_span = (l.output_white - l.output_black).abs();
    if l.channels.contains(&3) {
        if l.gamma <= 0.0 {
            return l.output_black > 0.0;
        }
        if l.output_black > 0.0
            || l.input_black < 0.0
            || l.gamma > 1.0
            || in_span <= f32::EPSILON
            || l.output_white > l.input_white
            || l.output_black > l.output_white
        {
            return true;
        }
    }
    if l.gamma <= 0.0 || out_span <= 0.0 {
        return false;
    }
    if in_span <= f32::EPSILON || l.gamma > 1.0 {
        return true;
    }
    (out_span / in_span) / l.gamma > 1.0
}

/// `levels`, see [`Levels`].
pub(crate) fn levels(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let Levels {
        input_black,
        input_white,
        gamma,
        output_black,
        output_white,
        channels: changed,
    } = levels_plan(values, space);
    let span = input_white - input_black;
    let map = |c: f32| {
        let t = match span.abs() > f32::EPSILON {
            true => ((c - input_black) / span).clamp(0.0, 1.0),
            false => f32::from(u8::from(c >= input_white)),
        };
        let t = if gamma > 0.0 {
            t.powf(1.0 / gamma)
        } else {
            0.0
        };
        output_black + (output_white - output_black) * t
    };
    each(pixels, |mut pixel: [f32; 4]| {
        for &c in changed {
            pixel[c] = map(pixel[c]);
        }
        pixel
    });
}

/// `invert`'s plan: each level of the channels becomes 1 minus itself, and
/// `blend` of the original stays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Invert {
    /// How much of the original stays, 0 to 1.
    pub blend: f32,
    /// The channels changed: 0, 1 and 2 red, green and blue, 3 alpha.
    pub channels: &'static [usize],
}

/// [`Invert`] from `invert`'s values.
pub(crate) fn invert_plan(values: &[ParamValue], _: &Space) -> Invert {
    invert_from(values)
}

fn invert_from(values: &[ParamValue]) -> Invert {
    Invert {
        blend: number(values, 0),
        channels: channels(choice(values, 1)),
    }
}

/// Whether `invert` raises faint alpha (exposing unpremultiplied edge colour
/// rounding).
pub(crate) fn invert_steep(values: &[ParamValue]) -> bool {
    let inv = invert_from(values);
    inv.channels.contains(&3) && inv.blend < 1.0
}

/// `invert`, see [`Invert`].
pub(crate) fn invert(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let Invert {
        blend,
        channels: changed,
    } = invert_plan(values, space);
    each(pixels, |mut pixel: [f32; 4]| {
        for &c in changed {
            pixel[c] = (1.0 - pixel[c]) * (1.0 - blend) + pixel[c] * blend;
        }
        pixel
    });
}

/// `black-white`'s plan: a colour's grey is its lowest level, plus what
/// its highest has over its middle by the share of its primary (red, green
/// or blue), plus what its middle has over its lowest by the share of the
/// secondary the two make (yellow, cyan or magenta). White stays white and
/// each pure hue turns as light as its share. With `tint`, the grey takes
/// the hue and saturation of the tint colour, mixed in by `tint`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlackWhite {
    /// The shares of reds, yellows, greens, cyans, blues and magentas.
    pub share: [f32; 6],
    /// How much of the tinted grey replaces the grey, 0 to 1.
    pub tint: f32,
    /// The tint colour's hue, a turn from 0 to 1.
    pub hue: f32,
    /// The tint colour's saturation, 0 to 1.
    pub saturation: f32,
}

/// [`BlackWhite`] from `black-white`'s values.
pub(crate) fn black_white_plan(values: &[ParamValue], _: &Space) -> BlackWhite {
    black_white_from(values)
}

fn black_white_from(values: &[ParamValue]) -> BlackWhite {
    // reds, yellows, greens, cyans, blues, magentas
    let share: [f32; 6] = std::array::from_fn(|i| number(values, i));
    let (tint, [h, s, _]) = (number(values, 6), to_hsl(rgb(values, 7)));
    BlackWhite {
        share,
        tint,
        hue: h,
        saturation: s,
    }
}

/// Whether `black-white` amplifies 8-bit input rounding via out-of-range
/// channel shares.
pub(crate) fn black_white_steep(values: &[ParamValue]) -> bool {
    black_white_from(values)
        .share
        .iter()
        .any(|&s| !(0.0..=1.0).contains(&s))
}

/// `black-white`, see [`BlackWhite`].
pub(crate) fn black_white(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let BlackWhite {
        share,
        tint,
        hue: h,
        saturation: s,
    } = black_white_plan(values, space);
    each(pixels, |[r, g, b, a]| {
        let grey = grey(share, [r, g, b]).clamp(0.0, 1.0);
        let tinted = from_hsl([h, s, grey]);
        let [r, g, b] = tinted.map(|c| grey + (c - grey) * tint);
        [r, g, b, a]
    });
}

/// The grey of `rgb` under the six hues' shares.
fn grey(share: [f32; 6], [r, g, b]: [f32; 3]) -> f32 {
    // Each channel's primary share, and the secondary share of each pair.
    const PRIMARY: [usize; 3] = [0, 2, 4];
    let secondary = |i: usize, j: usize| match (i.min(j), i.max(j)) {
        (0, 1) => 1,
        (1, 2) => 3,
        _ => 5,
    };
    let levels = [r, g, b];
    let mut order = [0, 1, 2];
    order.sort_by(|&i, &j| levels[j].total_cmp(&levels[i]));
    let [high, middle, low] = order;
    levels[low]
        + (levels[high] - levels[middle]) * share[PRIMARY[high]]
        + (levels[middle] - levels[low]) * share[secondary(high, middle)]
}

/// `curves`' plan: each colour level goes through its channel's curve,
/// then red, green and blue through the `rgb` curve, and alpha through its
/// own. A curve works as a table of 256 levels, in whole steps of 1/255 as
/// 8-bit tools keep it, read between its steps.
#[derive(Debug, Clone, PartialEq)]
pub struct Curves {
    /// The tables of the `rgb`, `red`, `green`, `blue` and `alpha` curves,
    /// in that order; `None` for a straight line, which changes nothing.
    pub tables: [Option<CurveTable>; 5],
}

impl Curves {
    /// Whether it changes anything.
    pub fn any(&self) -> bool {
        !self.tables.iter().all(Option::is_none)
    }
}

/// [`Curves`] from `curves`' values.
pub(crate) fn curves_plan(values: &[ParamValue], _: &Space) -> Curves {
    let curve = |i: usize| match values[i] {
        ParamValue::Curve(c) => c,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    };
    Curves {
        tables: std::array::from_fn(|i| CurveTable::new(&curve(i))),
    }
}

/// Whether `curves` raises faint alpha or has a composed per-channel slope
/// above 1.
pub(crate) fn curves_steep(values: &[ParamValue]) -> bool {
    let curve = |i: usize| match values[i] {
        ParamValue::Curve(c) => c,
        _ => unreachable!("`Effect::new` checks the parameter types"),
    };
    if (0..5).all(|i| curve(i).points().is_empty()) {
        return false;
    }
    let tables: [Option<CurveTable>; 5] = std::array::from_fn(|i| CurveTable::new(&curve(i)));
    if let Some(CurveTable(lut)) = &tables[4]
        && (lut[0] > 0.0 || (1..256).any(|i| lut[i] > i as f32 / 255.0 + 1e-6))
    {
        return true;
    }
    let table_slope = |t: &Option<CurveTable>| {
        t.as_ref().map_or(1.0_f32, |CurveTable(lut)| {
            (0..255)
                .map(|i| (lut[i + 1] - lut[i]).abs() * 255.0)
                .fold(0.0_f32, f32::max)
        })
    };
    let rgb_slope = table_slope(&tables[0]);
    rgb_slope * table_slope(&tables[1]) > 1.0 + 1e-4
        || rgb_slope * table_slope(&tables[2]) > 1.0 + 1e-4
        || rgb_slope * table_slope(&tables[3]) > 1.0 + 1e-4
        || table_slope(&tables[4]) > 1.0 + 1e-4
}

/// `curves`, see [`Curves`].
pub(crate) fn curves(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = curves_plan(values, space);
    if !plan.any() {
        return;
    }
    let tables = plan.tables;
    let read = |table: &Option<CurveTable>, c: f32| table.as_ref().map_or(c, |t| t.read(c));
    each(pixels, |[r, g, b, a]| {
        let [r, g, b] =
            [(r, 1), (g, 2), (b, 3)].map(|(c, i)| read(&tables[0], read(&tables[i], c)));
        [r, g, b, read(&tables[4], a)]
    });
}

/// A curve as 256 output levels: the level each input of a whole step of
/// 1/255 gives, itself rounded to a whole step.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveTable(pub [f32; 256]);

impl CurveTable {
    /// The table of `curve`, or `None` for the straight line.
    fn new(curve: &Curve) -> Option<CurveTable> {
        let points = curve.points();
        if points.is_empty() {
            return None;
        }
        let points: Vec<[f64; 2]> = points.iter().map(|p| p.map(f64::from)).collect();
        let spline = Spline::new(&points);
        Some(CurveTable(std::array::from_fn(|i| {
            (spline.at(i as f64 / 255.0) * 255.0)
                .round()
                .clamp(0.0, 255.0) as f32
                / 255.0
        })))
    }

    /// The level `c` maps to, read linearly between the table's steps.
    pub fn read(&self, c: f32) -> f32 {
        let x = c.clamp(0.0, 1.0) * 255.0;
        let i = (x.floor() as usize).min(254);
        let t = x - i as f32;
        self.0[i] + (self.0[i + 1] - self.0[i]) * t
    }
}

/// sRGB's transfer function, from encoded values to light.
pub(crate) fn decode(c: f32) -> f32 {
    match c <= 0.040_45 {
        true => c / 12.92,
        false => ((c + 0.055) / 1.055).powf(2.4),
    }
}

/// sRGB's transfer function, from light to encoded values.
pub(crate) fn encode(light: f32) -> f32 {
    match light <= 0.003_130_8 {
        true => light * 12.92,
        false => 1.055 * light.powf(1.0 / 2.4) - 0.055,
    }
}

/// Hue, saturation and lightness of `rgb`, each 0 to 1.
fn to_hsl([r, g, b]: [f32; 3]) -> [f32; 3] {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    if d <= f32::EPSILON {
        return [0.0, 0.0, l];
    }
    let s = match l > 0.5 {
        true => d / (2.0 - max - min),
        false => d / (max + min),
    };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h / 6.0, s, l]
}

/// The RGB of a hue, saturation and lightness, each 0 to 1.
fn from_hsl([h, s, l]: [f32; 3]) -> [f32; 3] {
    if s <= 0.0 {
        return [l; 3];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let channel = |t: f32| {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [channel(h + 1.0 / 3.0), channel(h), channel(h - 1.0 / 3.0)]
}

/// A pixel's straight colour, for tests.
#[cfg(test)]
pub(crate) fn straight(pixel: crate::pixels::Pixel) -> [f32; 4] {
    let a = pixel[3];
    match a > 0.0 {
        true => [pixel[0] / a, pixel[1] / a, pixel[2] / a, a],
        false => [0.0; 4],
    }
}

/// Whether `broadcast-colors` cuts pixels discontinuously (`key-out-unsafe`
/// or `key-out-safe`).
pub(crate) fn broadcast_colors_steep(values: &[ParamValue]) -> bool {
    matches!(choice(values, 2), 2 | 3)
}

/// `broadcast-colors`: clamps or keys pixels whose composite NTSC/PAL signal
/// amplitude exceeds `max-amplitude` IRE ([D251]).
///
/// [D251]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D251-broadcast-colors-constrains-composite-signal-amplitude.md
pub(crate) fn broadcast_colors(pixels: &mut Pixels, values: &[ParamValue], _space: &Space) {
    let limit = number(values, 0).clamp(0.0, 120.0);
    let pal = choice(values, 1) == 1;
    let action = choice(values, 2);
    let (pedestal, gain, min_ire) = if pal {
        (0.0_f32, 100.0_f32, -20.0_f32)
    } else {
        (7.5_f32, 92.5_f32, -20.0_f32)
    };
    par::each(pixels.data_mut(), |_, pixel| {
        let a = pixel[3];
        if a <= 0.0 {
            return;
        }
        let inv = 1.0 / a;
        let r = (pixel[0] * inv).clamp(0.0, 1.0);
        let g = (pixel[1] * inv).clamp(0.0, 1.0);
        let b = (pixel[2] * inv).clamp(0.0, 1.0);
        // BT.601 YUV / YIQ luma + chroma vector magnitude.
        let mut y: f32 = 0.299 * r + 0.587 * g + 0.114 * b;
        let mut u: f32 = -0.14713 * r - 0.28886 * g + 0.436 * b;
        let mut v: f32 = 0.615 * r - 0.51499 * g - 0.10001 * b;
        let y_ire = pedestal + gain * y;
        let c_ire = gain * u.hypot(v);
        let hi = y_ire + c_ire;
        let lo = y_ire - c_ire;
        let unsafe_px = hi > limit || lo < min_ire;
        match action {
            // key-out-unsafe
            2 => {
                if unsafe_px {
                    *pixel = [0.0; 4];
                }
                return;
            }
            // key-out-safe
            3 => {
                if !unsafe_px {
                    *pixel = [0.0; 4];
                }
                return;
            }
            _ => {
                if !unsafe_px {
                    return;
                }
            }
        }
        if action == 1 {
            // reduce-saturation: shrink chroma vector to fit within [min_ire, limit].
            let max_c = (limit - y_ire).min(y_ire - min_ire).max(0.0);
            let scale = if c_ire > 1e-6 {
                (max_c / c_ire).min(1.0)
            } else {
                1.0
            };
            u *= scale;
            v *= scale;
        } else {
            // reduce-luminance: lower Y to bring peak within limit.
            let target_y_ire = (limit - c_ire).clamp(pedestal, pedestal + gain);
            y = ((target_y_ire - pedestal) / gain).clamp(0.0, 1.0);
        }
        let nr = (y + 1.13983 * v).clamp(0.0, 1.0);
        let ng = (y - 0.39465 * u - 0.58060 * v).clamp(0.0, 1.0);
        let nb = (y + 2.03211 * u).clamp(0.0, 1.0);
        *pixel = [nr * a, ng * a, nb * a, a];
    });
}

/// `remove-color-matting`: un-premultiplies a background matte colour from
/// semi-transparent pixels (`straight_out = (straight - bg * (1 - a)) / a`).
pub(crate) fn remove_color_matting(pixels: &mut Pixels, values: &[ParamValue], _space: &Space) {
    let bg = rgb(values, 0);
    let clipping = choice(values, 1) == 0;
    for pixel in pixels.data_mut() {
        let a = pixel[3];
        if a <= 1e-6 {
            *pixel = [0.0; 4];
            continue;
        }
        let s = [pixel[0] / a, pixel[1] / a, pixel[2] / a];
        let inv_a = 1.0 / a;
        let clear = 1.0 - a;
        for c in 0..3 {
            let mut u = (s[c] - bg[c] * clear) * inv_a;
            u = if clipping {
                u.clamp(0.0, 1.0)
            } else {
                u.max(0.0)
            };
            pixel[c] = u * a;
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/colour.rs"]
mod tests;
