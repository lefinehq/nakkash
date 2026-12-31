//! `color-key`: a linear key. Each pixel's distance from a key colour,
//! measured in RGB, by hue or by chroma, makes it transparent within
//! `tolerance` of the colour and fades it back in over `softness` beyond;
//! with `operation` `keep` the same range is all that stays.
//!
//! Every distance runs from 0, the key colour itself, to 1, the farthest a
//! colour can be in that measure, so `tolerance` and `softness` are shares
//! of the whole range whichever measure is chosen. A colour past the
//! tolerance fades back in as the square of how far past it is
//! ([`ColorKey::kept`]), as the original does (D142):
//!
//! - **rgb**: the straight colours' Euclidean distance over that of black
//!   from white, √3.
//! - **hue**: the turn between the two hues, over half a turn: opposite
//!   hues are 1 apart. A grey has no hue and counts as red, as the hue of
//!   `hue-saturation` does.
//! - **chroma**: the distance between the two colours' Rec. 601 chroma,
//!   their (Cb, Cr), over the largest such distance, that of blue from
//!   yellow: lightness is left out, so a dark and a light red are one.

use crate::colour::{LUMA, choice, number, rgb};
use crate::effect::{ParamValue, Space};
use crate::par;
use crate::pixels::Pixels;

/// How a colour's distance from the key colour is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    /// Euclidean in straight RGB.
    Rgb,
    /// By the turn between hues.
    Hue,
    /// In the chroma plane, lightness left out.
    Chroma,
}

/// `color-key`'s plan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorKey {
    /// The key colour, straight RGB.
    pub color: [f32; 3],
    /// How the distance is measured.
    pub matching: Match,
    /// The distance, 0 to 1, within which a colour is keyed out entirely.
    pub tolerance: f32,
    /// How far past `tolerance` a colour fades back in, 0 to 1.
    pub softness: f32,
    /// Whether the keyed colours are all that stays, rather than all that
    /// goes.
    pub keep: bool,
}

impl ColorKey {
    /// How far `colour`, straight RGB, is from the key colour, 0 to 1.
    pub fn distance(&self, colour: [f32; 3]) -> f32 {
        let [r, g, b] = colour;
        let [kr, kg, kb] = self.color;
        match self.matching {
            Match::Rgb => {
                let (dr, dg, db) = (r - kr, g - kg, b - kb);
                (dr * dr + dg * dg + db * db).sqrt() / 3f32.sqrt()
            }
            Match::Hue => {
                let turn = (hue(colour) - hue(self.color)).abs();
                turn.min(1.0 - turn) * 2.0
            }
            Match::Chroma => {
                let ([cb, cr], [kcb, kcr]) = (chroma(colour), chroma(self.color));
                let (db, dr) = (cb - kcb, cr - kcr);
                (db * db + dr * dr).sqrt() / CHROMA_SPAN
            }
        }
    }

    /// The share of a pixel `distance` from the key colour that stays: 0
    /// within `tolerance`, then the square of how far past it the colour
    /// is over [`SOFTNESS_REACH`] times `softness`, up to 1; a hard edge at
    /// the tolerance without softness. The other way round when keeping.
    pub fn kept(&self, distance: f32) -> f32 {
        let past = distance - self.tolerance;
        let reach = SOFTNESS_REACH * self.softness;
        let out = match reach > 0.0 {
            true => (past / reach).clamp(0.0, 1.0).powi(2),
            false => f32::from(u8::from(past > 0.0)),
        };
        match self.keep {
            true => 1.0 - out,
            false => out,
        }
    }
}

/// How far past the tolerance, in softnesses, a colour comes back
/// entirely. The original fades a colour back in as the square of its
/// distance, reaching the whole of it at 2.6 times the softness: fitted on
/// the template's clips keyed on black at a softness of 0.10 (D142).
pub const SOFTNESS_REACH: f32 = 2.6;

/// The hue of `colour`, straight RGB, in turns from red, 0 to 1; 0 for a
/// grey.
fn hue([r, g, b]: [f32; 3]) -> f32 {
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    if d <= 0.0 {
        return 0.0;
    }
    let sixths = match max {
        m if m == r => (g - b) / d,
        m if m == g => (b - r) / d + 2.0,
        _ => (r - g) / d + 4.0,
    };
    (sixths / 6.0).rem_euclid(1.0)
}

/// The Rec. 601 chroma of `colour`, straight RGB: how far blue and red
/// stand from its luma, (B − Y, R − Y).
fn chroma(colour: [f32; 3]) -> [f32; 2] {
    let [r, g, b] = colour;
    let y = r * LUMA[0] + g * LUMA[1] + b * LUMA[2];
    [b - y, r - y]
}

/// The largest distance between two chromas, that of blue from yellow:
/// blue's chroma is (1 − 0.114, −0.114) and yellow's its opposite, so
/// it is twice the length √(0.886² + 0.114²).
const CHROMA_SPAN: f32 = 2.0 * 0.893_304;

/// `color-key`'s plan from its values: `color`, `tolerance`, `softness`
/// (both shares 0 to 1), then the `match` and `operation` choices.
pub(crate) fn color_key_plan(values: &[ParamValue], _: &Space) -> ColorKey {
    color_key_from(values)
}

fn color_key_from(values: &[ParamValue]) -> ColorKey {
    ColorKey {
        color: rgb(values, 0),
        tolerance: number(values, 1),
        softness: number(values, 2),
        matching: match choice(values, 3) {
            0 => Match::Rgb,
            1 => Match::Hue,
            _ => Match::Chroma,
        },
        keep: choice(values, 4) == 1,
    }
}

/// Whether `color-key` amplifies 8-bit input rounding via hue singularities,
/// hard cuts, or steep softness ramps.
pub(crate) fn color_key_steep(values: &[ParamValue]) -> bool {
    let key = color_key_from(values);
    key.tolerance < 1.0
        && (key.matching == Match::Hue
            || key.softness <= 0.0
            || 2.0 / (SOFTNESS_REACH * key.softness) > 1.0)
}

/// `color-key`: see [`ColorKey`]. Each pixel's straight colour is measured
/// and its alpha scaled by the share that stays.
pub(crate) fn color_key(pixels: &mut Pixels, values: &[ParamValue], space: &Space) {
    let key = color_key_plan(values, space);
    par::each(pixels.data_mut(), |_, pixel| {
        let alpha = pixel[3];
        if alpha <= 0.0 {
            return;
        }
        let straight = [pixel[0] / alpha, pixel[1] / alpha, pixel[2] / alpha];
        let kept = key.kept(key.distance(straight));
        *pixel = pixel.map(|c| c * kept);
    });
}

#[cfg(test)]
#[path = "../tests/unit/key.rs"]
mod tests;
