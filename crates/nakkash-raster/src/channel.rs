//! Channel effects: effects that rebuild a layer's channels from levels
//! read off pixels, its own or another layer's. `set-matte` takes the
//! layer's alpha from a level of a matte layer; `shift-channels` takes
//! each channel from a level of the layer's own colour.
//!
//! A [`Level`] is one number a pixel gives, 0 to 1: one of its channels, a
//! measure of its colour such as luminance or hue, or a fixed level. The
//! effects here and the displacement map read pixels through it.

use std::borrow::Cow;

use vello_cpu::kurbo::{Affine, Point, Rect};

use crate::ToLayer;

use crate::colour::{BoxTest, LUMA, choice};
use crate::distort::Lay;
use crate::effect::{ParamValue, Space};
use crate::pixels::{Pixel, Pixels};

/// One level of a pixel, 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Its red.
    Red,
    /// Its green.
    Green,
    /// Its blue.
    Blue,
    /// Its alpha.
    Alpha,
    /// The mean of its red, green and blue.
    Intensity,
    /// Its largest colour.
    Value,
    /// Its luma, by Rec. 601 weights.
    Luminance,
    /// Its hue, a turn from red through yellow, green and blue back to red;
    /// 0 for a grey.
    Hue,
    /// The mean of its largest and smallest colour.
    Lightness,
    /// Its saturation, as the hue-lightness-saturation model measures it.
    Saturation,
    /// 1.
    Full,
    /// 0.
    Off,
}

/// How a pixel's colour is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// As it is, apart from its alpha: a half-transparent white reads 1.
    Straight,
    /// Laid over black, as the pixels keep it: a half-transparent white
    /// reads 0.5.
    OverBlack,
}

impl Level {
    /// The level of `pixel`, premultiplied, with its colour read as
    /// `reading` says. Alpha, full and off do not depend on the reading.
    pub fn of(self, [r, g, b, a]: Pixel, reading: Reading) -> f32 {
        let [r, g, b] = match reading {
            Reading::OverBlack => [r, g, b],
            Reading::Straight if a > 0.0 => [r / a, g / a, b / a],
            Reading::Straight => [0.0; 3],
        };
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let level = match self {
            Level::Red => r,
            Level::Green => g,
            Level::Blue => b,
            Level::Alpha => a,
            Level::Intensity => (r + g + b) / 3.0,
            Level::Value => max,
            Level::Luminance => r * LUMA[0] + g * LUMA[1] + b * LUMA[2],
            Level::Hue => {
                let d = max - min;
                if d <= 0.0 {
                    0.0
                } else if max == r {
                    ((g - b) / d).rem_euclid(6.0) / 6.0
                } else if max == g {
                    ((b - r) / d + 2.0) / 6.0
                } else {
                    ((r - g) / d + 4.0) / 6.0
                }
            }
            Level::Lightness => (max + min) / 2.0,
            Level::Saturation => {
                let (l, d) = ((max + min) / 2.0, max - min);
                if d <= 0.0 {
                    0.0
                } else {
                    d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-6)
                }
            }
            Level::Full => 1.0,
            Level::Off => 0.0,
        };
        if level.is_nan() {
            0.0
        } else {
            level.clamp(0.0, 1.0)
        }
    }
}

/// The levels of `set-matte`'s `channel`, in the order of its choices.
const MATTE_LEVELS: [Level; 10] = [
    Level::Alpha,
    Level::Red,
    Level::Green,
    Level::Blue,
    Level::Luminance,
    Level::Hue,
    Level::Lightness,
    Level::Saturation,
    Level::Full,
    Level::Off,
];

/// The placements of `set-matte`'s `behaviour`, in the order of its
/// choices.
const MATTE_LAYS: [Lay; 2] = [Lay::Stretch, Lay::Center];

/// A layer's box, its own or, for a layer without one, the frame's, as
/// effects that work inside it see it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerBox {
    /// From the layer's own coordinates to pixels of the grid.
    pub transform: Affine,
    /// The layer's own box, when it has one.
    pub bounds: Option<Rect>,
}

impl LayerBox {
    /// The box of the layer in `space`.
    pub(crate) fn of(space: &Space) -> LayerBox {
        LayerBox {
            transform: space.transform,
            bounds: space.layer_box(),
        }
    }

    /// The box on a grid of `width` by `height` pixels, in the layer's own
    /// coordinates: its own, or the bounding box of the grid's.
    pub fn rect(&self, width: u16, height: u16) -> Rect {
        self.bounds.unwrap_or_else(|| {
            let frame = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
            ToLayer::of(self.transform).bounding_box(frame)
        })
    }

    /// Which pixels of a grid of `width` by `height` lie in the box.
    pub fn test(&self, width: u16, height: u16) -> BoxTest {
        BoxTest {
            back: ToLayer::of(self.transform),
            bounds: self.rect(width, height),
        }
    }
}

/// `set-matte`'s plan: the layer's alpha from a level of the matte layer
/// (its own drawing when it reads none) at the same place, the matte's box
/// stretched over the layer's or centred on it. Inverted, the level is
/// turned into its opposite. Composited, it multiplies the layer's own
/// alpha; otherwise it replaces it inside the layer's box, over the
/// layer's straight colour, black where the layer drew nothing, or over the
/// colour as it was multiplied by the alpha it had.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SetMatte {
    /// The level of the matte read.
    pub level: Level,
    /// Whether the level is turned into its opposite.
    pub inverted: bool,
    /// Whether the matte's box is stretched over the layer's, rather than
    /// centred on it at its own size.
    pub stretch: bool,
    /// Whether the level multiplies the layer's alpha, rather than
    /// replacing it inside the layer's box.
    pub composite: bool,
    /// How the matte's colour is read: laid over black with `premultiply`
    /// on.
    pub reading: Reading,
    /// Whether what a replaced alpha multiplied stays as it was, up to the
    /// new one, rather than the straight colour.
    pub light: bool,
    /// The layer's box.
    pub area: LayerBox,
    /// The box of the matte layer, when the effect reads one that has a
    /// box; the layer's own box otherwise.
    pub matte_bounds: Option<Rect>,
}

/// [`SetMatte`] from `set-matte`'s values in `space`.
pub(crate) fn set_matte_plan(values: &[ParamValue], space: &Space) -> SetMatte {
    SetMatte {
        level: MATTE_LEVELS[choice(values, 0)],
        inverted: choice(values, 1) == 1,
        stretch: MATTE_LAYS[choice(values, 2)] == Lay::Stretch,
        composite: choice(values, 3) == 0,
        reading: match choice(values, 4) {
            0 => Reading::OverBlack,
            _ => Reading::Straight,
        },
        light: choice(values, 5) == 1,
        area: LayerBox::of(space),
        matte_bounds: space.input.as_ref().and_then(|input| input.bounds),
    }
}

/// Whether `set-matte` replaces alpha (raising faint edge pixels) or reads
/// hue or saturation.
pub(crate) fn set_matte_steep(values: &[ParamValue]) -> bool {
    let level = MATTE_LEVELS[choice(values, 0)];
    let composite = choice(values, 3) == 0;
    !composite || matches!(level, Level::Hue | Level::Saturation)
}

/// `set-matte`, see [`SetMatte`]. With `premultiply` on, the matte's
/// colour is read laid over black.
pub(crate) fn set_matte(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let SetMatte {
        level,
        inverted,
        stretch,
        composite,
        reading,
        light,
        area,
        matte_bounds,
    } = set_matte_plan(values, space);
    let lay = match stretch {
        true => Lay::Stretch,
        false => Lay::Center,
    };
    let test = area.test(pixels.width(), pixels.height());
    if !test.back.is_finite() {
        if !composite {
            return;
        }
        let m = level.of([0.0; 4], reading);
        let m = if inverted { 1.0 - m } else { m };
        for pixel in pixels.data_mut() {
            *pixel = pixel.map(|c| c * m);
        }
        return;
    }
    let target = test.bounds;
    // A matte layer is read where it is; the layer's own pixels are copied,
    // as they are written while read.
    let (matte, matte_box, matte_origin) = match &space.input {
        Some(input) => (
            Cow::Borrowed(input.pixels()),
            matte_bounds.unwrap_or(target),
            input.origin,
        ),
        None => (Cow::Owned(pixels.clone()), target, [0.0, 0.0]),
    };
    let to: Affine = area.transform;
    let width = usize::from(pixels.width());
    for (i, pixel) in pixels.data_mut().iter_mut().enumerate() {
        let at = test.centre(i % width, i / width);
        if !composite && !target.contains(at) {
            continue;
        }
        let [mx, my] = lay.point(target, matte_box, [at.x, at.y]);
        let there = to * Point::new(mx, my);
        let m = level.of(
            matte.sample(there.x - matte_origin[0], there.y - matte_origin[1]),
            reading,
        );
        let m = if inverted { 1.0 - m } else { m };
        *pixel = match composite {
            true => pixel.map(|c| c * m),
            false if light => {
                let [r, g, b, _] = *pixel;
                [r.min(m), g.min(m), b.min(m), m]
            }
            false => {
                let a = pixel[3];
                let straight = |c: f32| if a > 0.0 { c / a } else { 0.0 };
                [
                    straight(pixel[0]) * m,
                    straight(pixel[1]) * m,
                    straight(pixel[2]) * m,
                    m,
                ]
            }
        };
    }
}

/// The levels of `shift-channels`' four settings, `alpha-from`,
/// `red-from`, `green-from` and `blue-from`, in the order of their
/// choices: each lists its own channel first.
const SHIFT_LEVELS: [[Level; 10]; 4] = {
    use Level::{Alpha, Blue, Full, Green, Hue, Lightness, Luminance, Off, Red, Saturation};
    [
        [
            Alpha, Red, Green, Blue, Luminance, Hue, Lightness, Saturation, Full, Off,
        ],
        [
            Red, Alpha, Green, Blue, Luminance, Hue, Lightness, Saturation, Full, Off,
        ],
        [
            Green, Alpha, Red, Blue, Luminance, Hue, Lightness, Saturation, Full, Off,
        ],
        [
            Blue, Alpha, Red, Green, Luminance, Hue, Lightness, Saturation, Full, Off,
        ],
    ]
};

/// `shift-channels`' plan: each channel of the layer becomes a level of
/// its straight colour and alpha as they were. Where the layer drew
/// nothing its colour reads black, so only a full alpha raises it, inside
/// the layer's box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShiftChannels {
    /// The levels the alpha, red, green and blue take, in that order.
    pub levels: [Level; 4],
    /// The layer's box, which a full alpha fills.
    pub area: LayerBox,
}

impl ShiftChannels {
    /// Whether the alpha is full, so pixels the layer left empty inside its
    /// box change too.
    pub fn fills(&self) -> bool {
        self.levels[0] == Level::Full
    }
}

/// [`ShiftChannels`] from `shift-channels`' values in `space`.
pub(crate) fn shift_channels_plan(values: &[ParamValue], space: &Space) -> ShiftChannels {
    ShiftChannels {
        levels: std::array::from_fn(|i| SHIFT_LEVELS[i][choice(values, i)]),
        area: LayerBox::of(space),
    }
}

/// Whether `shift-channels` replaces alpha with another level (possibly
/// raising faint alpha) or reads hue or saturation.
pub(crate) fn shift_channels_steep(values: &[ParamValue]) -> bool {
    let levels: [Level; 4] = std::array::from_fn(|i| SHIFT_LEVELS[i][choice(values, i)]);
    !matches!(levels[0], Level::Alpha | Level::Off)
        || levels
            .iter()
            .any(|l| matches!(l, Level::Hue | Level::Saturation))
}

/// `shift-channels`, see [`ShiftChannels`].
pub(crate) fn shift_channels(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = shift_channels_plan(values, space);
    let [alpha, red, green, blue] = plan.levels;
    let fills = plan.fills();
    let test = plan.area.test(pixels.width(), pixels.height());
    let width = usize::from(pixels.width());
    for (i, pixel) in pixels.data_mut().iter_mut().enumerate() {
        if pixel[3] <= 0.0 && (!fills || !test.contains(i % width, i / width)) {
            continue;
        }
        let was = *pixel;
        let a = alpha.of(was, Reading::Straight);
        let [r, g, b] = [red, green, blue].map(|level| level.of(was, Reading::Straight));
        *pixel = [r * a, g * a, b * a, a];
    }
}

/// Converts HSL (`h`, `s`, `l` in 0..=1) to RGB (each in 0..=1).
fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    if s <= 0.0 {
        return [l; 3];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue_to_rgb = |mut t: f32| -> f32 {
        t = t.rem_euclid(1.0);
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
    [
        hue_to_rgb(h + 1.0 / 3.0),
        hue_to_rgb(h),
        hue_to_rgb(h - 1.0 / 3.0),
    ]
}

/// Whether `channel-combiner` amplifies 8-bit input rounding via colour-space
/// conversions, hue/saturation readings, or alpha replacement.
pub(crate) fn channel_combiner_steep(values: &[ParamValue]) -> bool {
    let from = choice(values, 0);
    let to = choice(values, 1);
    let solid_alpha = choice(values, 3) == 1;
    solid_alpha
        || matches!(from, 0 | 1 | 3 | 9 | 12 | 13)
        || (from >= 5 && matches!(to, 0 | 4 | 5 | 6 | 10 | 11))
}

/// `channel-combiner`: converts colour spaces or copies a scalar channel/level
/// (`from`) into a target channel (`to`), with optional inversion and solid alpha.
pub(crate) fn channel_combiner(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let from = choice(values, 0);
    let to = choice(values, 1);
    let invert = choice(values, 2) == 1;
    let solid_alpha = choice(values, 3) == 1;
    let area = LayerBox::of(space);
    let test = area.test(pixels.width(), pixels.height());
    let width = usize::from(pixels.width());
    let fills_empty = solid_alpha || (invert && (to == 4 || to == 10));

    for (i, pixel) in pixels.data_mut().iter_mut().enumerate() {
        let was = *pixel;
        if was[3] <= 0.0 && (!fills_empty || !test.contains(i % width, i / width)) {
            continue;
        }
        let a0 = was[3];
        let [mut r, mut g, mut b] = if a0 > 0.0 {
            [was[0] / a0, was[1] / a0, was[2] / a0]
        } else {
            [0.0; 3]
        };
        let mut a = a0;

        match from {
            // RGB -> HLS (stored in R=H, G=L, B=S)
            0 => {
                let h = Level::Hue.of(was, Reading::Straight);
                let l = Level::Lightness.of(was, Reading::Straight);
                let s = Level::Saturation.of(was, Reading::Straight);
                [r, g, b] = [h, l, s];
            }
            // HLS -> RGB
            1 => {
                [r, g, b] = hsl_to_rgb(r, b, g);
            }
            // RGB -> YUV (Rec. 601)
            2 => {
                let y = 0.299 * r + 0.587 * g + 0.114 * b;
                let u = (-0.14713 * r - 0.28886 * g + 0.436 * b) + 0.5;
                let v = (0.615 * r - 0.51499 * g - 0.10001 * b) + 0.5;
                [r, g, b] = [y, u, v].map(|c| c.clamp(0.0, 1.0));
            }
            // YUV -> RGB
            3 => {
                let (y, u, v) = (r, g - 0.5, b - 0.5);
                r = (y + 1.13983 * v).clamp(0.0, 1.0);
                g = (y - 0.39465 * u - 0.58060 * v).clamp(0.0, 1.0);
                b = (y + 2.03211 * u).clamp(0.0, 1.0);
            }
            // Straight to Premultiplied
            4 => {
                [r, g, b] = [was[0], was[1], was[2]];
            }
            // Scalar source routed into `to`
            _ => {
                let mut val = match from {
                    5 => r,
                    6 => g,
                    7 => b,
                    8 => a0,
                    9 => Level::Hue.of(was, Reading::Straight),
                    10 => Level::Lightness.of(was, Reading::Straight),
                    11 => Level::Luminance.of(was, Reading::Straight),
                    12 => Level::Saturation.of(was, Reading::Straight),
                    13 => Level::Saturation.of(was, Reading::Straight) * a0,
                    14 => r.min(g).min(b),
                    _ => r.max(g).max(b), // 15: max-rgb
                }
                .clamp(0.0, 1.0);
                if invert {
                    val = 1.0 - val;
                }
                match to {
                    0 => {
                        let h = Level::Hue.of(was, Reading::Straight);
                        let s = Level::Saturation.of(was, Reading::Straight);
                        [r, g, b] = hsl_to_rgb(h, s, val);
                    }
                    1 => r = val,
                    2 => g = val,
                    3 => b = val,
                    4 => a = val,
                    5 => {
                        let l = Level::Lightness.of(was, Reading::Straight);
                        let s = Level::Saturation.of(was, Reading::Straight);
                        [r, g, b] = hsl_to_rgb(val, s, l);
                    }
                    6 => {
                        let h = Level::Hue.of(was, Reading::Straight);
                        let l = Level::Lightness.of(was, Reading::Straight);
                        [r, g, b] = hsl_to_rgb(h, val, l);
                    }
                    7 => [r, g, b] = [val, 0.0, 0.0],
                    8 => [r, g, b] = [0.0, val, 0.0],
                    9 => [r, g, b] = [0.0, 0.0, val],
                    10 => {
                        [r, g, b] = [0.0, 0.0, 0.0];
                        a = val;
                    }
                    11 => [r, g, b] = hsl_to_rgb(val, 1.0, 0.5),
                    12 => [r, g, b] = [val, val, val],
                    _ => [r, g, b] = hsl_to_rgb(0.0, val, 0.5),
                }
            }
        }
        if solid_alpha {
            a = 1.0;
        }
        *pixel = [
            (r * a).clamp(0.0, 1.0),
            (g * a).clamp(0.0, 1.0),
            (b * a).clamp(0.0, 1.0),
            a.clamp(0.0, 1.0),
        ];
    }
}

#[cfg(test)]
#[path = "../tests/unit/channel.rs"]
mod tests;
