//! `grade`: the basic corrections of a colour grade in one step ([D375]):
//! white balance, saturation, white and black points, contrast, exposure,
//! highlights, shadows and vibrance.
//!
//! Each control works where it was measured to: white balance, saturation
//! and the white and black points on light, which a level is to the power of
//! [`GAMMA`]; the others on the levels themselves, by curves that keep black
//! and white where they are. A control at its rest is left out, so a grade
//! at rest changes no bit.
//!
//! [D375]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D375-a-grade-is-one-effect-on-light-of-gamma-2-4.md

use crate::colour::number;
use crate::effect::{ParamValue, Space};
use crate::par;
use crate::pixels::Pixels;

/// The power that takes a level to light.
pub const GAMMA: f32 = 2.4;

/// Rec. 709's shares of red, green and blue in the luminance of light.
pub const LUMINANCE: [f32; 3] = [0.2126, 0.7152, 0.0722];

/// How sharply an exposure above 0 bends into white: the power its gain is
/// summed by, and the power of the level it falls with.
pub const SHOULDER: [f32; 2] = [1.6, 2.1];

/// The depth of the contrast curve at contrast 1.
const CONTRAST: f32 = 0.22;

/// The stops of level, not of light, that highlights of 1 add to black.
const HIGHLIGHTS: f32 = 0.245;

/// The slope shadows of 1 add at black, and the steepest cut they come to.
const SHADOWS: f32 = 1.52;

/// The light blacks of 1 add to black.
const BLACKS: f32 = 0.02;

/// The share of the vibrance that saturates a colour near grey.
const VIBRANCE: f32 = 0.6;

/// `grade`'s plan: what its values come to for every pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grade {
    /// What the white balance multiplies each colour's light by; it keeps
    /// the luminance of a grey.
    pub balance: [f32; 3],
    /// How far colours are from grey, 1 as they are.
    pub saturation: f32,
    /// What the white point multiplies light by.
    pub whites: f32,
    /// The light added to black, falling to none at white.
    pub blacks: f32,
    /// The depth of the curve about mid grey: above 0 it steepens it.
    pub contrast: f32,
    /// What a level near black is multiplied by.
    pub exposure: f32,
    /// How far that gain falls towards white: 0 for an exposure not above
    /// 0, which is the same everywhere.
    pub shoulder: f32,
    /// The stops a level near black gains, falling to none at white.
    pub highlights: f32,
    /// The slope added at black, falling to none at white.
    pub shadows: f32,
    /// How far colours are taken from grey (above 0, the less saturated
    /// the more) or towards it.
    pub vibrance: f32,
}

impl Grade {
    /// Whether a control that works on light is off its rest.
    pub fn on_light(&self) -> bool {
        self.balance != [1.0; 3]
            || self.saturation != 1.0
            || self.whites != 1.0
            || self.blacks != 0.0
    }

    /// Whether it changes nothing.
    pub fn rests(&self) -> bool {
        !self.on_light()
            && self.contrast == 0.0
            && self.exposure == 1.0
            && self.highlights == 0.0
            && self.shadows == 0.0
            && self.vibrance == 0.0
    }

    /// The colour `level`, straight red, green and blue, becomes.
    pub fn level(&self, level: [f32; 3]) -> [f32; 3] {
        let mut c = level.map(hold);
        if self.on_light() {
            c = self.light(c.map(decode)).map(encode);
        }
        if self.contrast != 0.0 {
            c = c.map(|x| {
                hold(x - self.contrast * (std::f32::consts::TAU * x).sin() / std::f32::consts::TAU)
            });
        }
        if self.exposure != 1.0 {
            let gain = self.exposed(c);
            c = c.map(|x| hold(x * gain));
        }
        if self.highlights != 0.0 {
            let y = brightness(c);
            let gain = (self.highlights * (1.0 - y * y * y * y)).exp2();
            c = c.map(|x| hold(x * gain));
        }
        if self.shadows != 0.0 {
            c = c.map(|x| {
                let left = 1.0 - x;
                hold(x + self.shadows * x * left * left * left)
            });
        }
        if self.vibrance != 0.0 {
            let y = luminance(c);
            let from_grey = match self.vibrance > 0.0 {
                true => 1.0 + self.vibrance * (1.0 - (most(c) - least(c))),
                false => 1.0 + self.vibrance,
            };
            c = c.map(|x| hold(y + (x - y) * from_grey));
        }
        c
    }

    /// The corrections of `light`.
    fn light(&self, light: [f32; 3]) -> [f32; 3] {
        let mut c: [f32; 3] = std::array::from_fn(|i| hold(light[i] * self.balance[i]));
        if self.saturation != 1.0 {
            let y = luminance(c);
            let mut from_grey = self.saturation;
            if from_grey > 1.0 {
                // The more saturated a colour is, the less it gains, so a
                // pure one stays inside what can be shown.
                let most = most(c);
                let plain = match most > 0.0 {
                    true => encode(least(c) / most),
                    false => 1.0,
                };
                from_grey = 1.0 + (from_grey - 1.0) * plain;
            }
            c = c.map(|x| hold(y + (x - y) * from_grey));
        }
        c.map(|x| {
            let x = hold(x * self.whites);
            hold(x + self.blacks * (1.0 - x))
        })
    }

    /// What the exposure multiplies the colour `c` by: less the brighter
    /// it is, and never so much that a channel passes white, so its hue
    /// stays.
    fn exposed(&self, c: [f32; 3]) -> f32 {
        if self.shoulder == 0.0 {
            return self.exposure;
        }
        let [sum, fall] = SHOULDER;
        let gain = self.exposure / (1.0 + self.shoulder * brightness(c).powf(fall)).powf(1.0 / sum);
        gain.min(1.0 / most(c).max(1e-6)).max(1.0)
    }
}

/// `c` held to 0 to 1; what is no number is 0.
#[expect(clippy::manual_clamp, reason = "`clamp` keeps what is no number")]
fn hold(c: f32) -> f32 {
    c.max(0.0).min(1.0)
}

/// The light of a level.
fn decode(c: f32) -> f32 {
    c.powf(GAMMA)
}

/// The level of a light.
fn encode(c: f32) -> f32 {
    c.powf(1.0 / GAMMA)
}

/// The luminance of `c`, light or levels.
fn luminance([r, g, b]: [f32; 3]) -> f32 {
    r * LUMINANCE[0] + g * LUMINANCE[1] + b * LUMINANCE[2]
}

/// The level of the grey as bright as the levels `c`.
fn brightness(c: [f32; 3]) -> f32 {
    hold(encode(luminance(c.map(decode))))
}

/// The highest of three.
fn most([r, g, b]: [f32; 3]) -> f32 {
    r.max(g).max(b)
}

/// The lowest of three.
fn least([r, g, b]: [f32; 3]) -> f32 {
    r.min(g).min(b)
}

/// [`Grade`] from `grade`'s values.
pub(crate) fn grade_plan(values: &[ParamValue], _: &Space) -> Grade {
    let [
        stops,
        temperature,
        magenta,
        contrast,
        highlights,
        shadows,
        whites,
        blacks,
        saturation,
        vibrance,
    ] = std::array::from_fn(|i| number(values, i));
    // A stop warmer or cooler for red against blue, a stop and half of one
    // back for green against both; then a grey's luminance is put back.
    let balance = [
        (temperature + magenta / 2.0).exp2(),
        (-magenta).exp2(),
        (-temperature + magenta / 2.0).exp2(),
    ];
    let grey = match temperature == 0.0 && magenta == 0.0 {
        true => 1.0,
        false => luminance(balance),
    };
    let exposure = (stops / GAMMA).exp2();
    Grade {
        balance: balance.map(|gain| gain / grey),
        saturation,
        whites: whites.exp2(),
        blacks: BLACKS * blacks,
        contrast: CONTRAST * contrast,
        exposure,
        shoulder: match stops > 0.0 {
            true => exposure.powf(SHOULDER[0]) - 1.0,
            false => 0.0,
        },
        highlights: HIGHLIGHTS * highlights,
        shadows: shadow_slope(shadows),
        vibrance: match vibrance > 0.0 {
            true => VIBRANCE * vibrance,
            false => vibrance,
        },
    }
}

/// The slope `shadows` adds at black: straight, then bending below -0.5
/// towards -1, where shadows would turn over, so a darker level never comes
/// out the brighter.
fn shadow_slope(shadows: f32) -> f32 {
    let half = SHADOWS / 2.0;
    match shadows >= -0.5 {
        true => SHADOWS * shadows,
        false => -half - (1.0 - half) * (1.0 - (SHADOWS * (shadows + 0.5) / (1.0 - half)).exp()),
    }
}

/// `grade`, see [`Grade`].
pub(crate) fn grade(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = grade_plan(values, space);
    if plan.rests() {
        return;
    }
    par::each(pixels.data_mut(), |_, pixel| {
        let alpha = pixel[3];
        if !alpha.is_finite() || alpha <= 0.0 {
            return;
        }
        let straight = [pixel[0] / alpha, pixel[1] / alpha, pixel[2] / alpha];
        let [r, g, b] = plan.level(straight);
        *pixel = [r * alpha, g * alpha, b * alpha, alpha];
    });
}

#[cfg(test)]
#[path = "../tests/unit/grade.rs"]
mod tests;
