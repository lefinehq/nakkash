//! `extract`: the layer kept where one level of its straight colour lies
//! in a range, and made transparent elsewhere, with soft ramps beyond
//! either end; or, inverted, kept outside the range instead.
//!
//! The range's ends are 8-bit levels, 0 to 255, as the original's
//! histogram reads them: a level is kept when it rounds to a step from `black` to `white`,
//! so the range runs from half a step below `black` to half a step above
//! `white`. Two extracts whose ranges meet at neighbouring steps, 0–38 and
//! 39–119, then split every level between them, with neither a gap nor an
//! overlap. Past each end the alpha falls to nothing over its softness.

use crate::channel::{Level, Reading};
use crate::colour::{choice, number};
use crate::effect::{ParamValue, Space};
use crate::par;
use crate::pixels::Pixels;

/// The steps of an 8-bit level.
const STEPS: f32 = 255.0;

/// The levels `extract`'s `channel` reads, in the order of its choices.
pub const EXTRACT_LEVELS: [Level; 5] = [
    Level::Luminance,
    Level::Red,
    Level::Green,
    Level::Blue,
    Level::Alpha,
];

/// `extract`'s plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extract {
    /// The level read off each pixel's straight colour.
    pub level: Level,
    /// The kept range, from its low end to just short of its high end, in
    /// 8-bit steps, 0 to 255: half a step below the black point, half a
    /// step above the white point. Whole points give ends on half steps,
    /// which a float holds exactly, so neighbouring ranges meet exactly.
    pub range: [f32; 2],
    /// How far below the low end and above the high end the alpha falls to
    /// nothing, in 8-bit steps; 0 for a hard edge.
    pub softness: [f32; 2],
    /// Whether the range is cut out rather than kept.
    pub inverted: bool,
}

/// `extract`'s plan from its values: `black`, `white`, `black-softness`,
/// `white-softness`, then `channel` and `keep`.
pub(crate) fn extract_plan(values: &[ParamValue], _: &Space) -> Extract {
    extract_from(values)
}

fn extract_from(values: &[ParamValue]) -> Extract {
    Extract {
        level: EXTRACT_LEVELS[choice(values, 4).min(EXTRACT_LEVELS.len() - 1)],
        range: [number(values, 0) - 0.5, number(values, 1) + 0.5],
        softness: [number(values, 2), number(values, 3)].map(|s| s.max(0.0)),
        inverted: choice(values, 5) == 1,
    }
}

/// Whether `extract` amplifies 8-bit input rounding via hard cuts or ramps
/// narrower than the full 8-bit span.
pub(crate) fn extract_steep(values: &[ParamValue]) -> bool {
    let plan = extract_from(values);
    (plan.range[0] > 0.0 && plan.softness[0] < STEPS)
        || (plan.range[1] < STEPS && plan.softness[1] < STEPS)
}

impl Extract {
    /// How much of a pixel whose level is `level`, 0 to 1, stays, 0 to 1.
    pub fn kept(&self, level: f32) -> f32 {
        let level = level * STEPS;
        let [low, high] = self.range;
        let [soft_low, soft_high] = self.softness;
        let kept = if level < low {
            fade(low - level, soft_low)
        } else if level >= high {
            fade(level - high, soft_high)
        } else {
            1.0
        };
        match self.inverted {
            true => 1.0 - kept,
            false => kept,
        }
    }
}

/// What stays of a level `distance` past an end of the range whose ramp
/// is `softness` long: all of it at the end, nothing from `softness` on;
/// nothing at all without a ramp.
fn fade(distance: f32, softness: f32) -> f32 {
    match softness > 0.0 {
        true => (1.0 - distance / softness).max(0.0),
        false => 0.0,
    }
}

/// `extract`: see [`Extract`]. Each pixel, premultiplied, is scaled by how
/// much of it stays.
pub(crate) fn extract(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let plan = extract_plan(values, space);
    par::each(pixels.data_mut(), |_, pixel| {
        if pixel[3] <= 0.0 {
            return;
        }
        let kept = plan.kept(plan.level.of(*pixel, Reading::Straight));
        *pixel = pixel.map(|c| c * kept);
    });
}

#[cfg(test)]
#[path = "../tests/unit/extract.rs"]
mod tests;
