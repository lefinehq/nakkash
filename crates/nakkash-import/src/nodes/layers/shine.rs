//! Glows, a key of what is light, and the tint of a colour wheel ([D463]).
//!
//! These files keep colours multiplied by their alpha and work on that, so
//! each of these works on the picture over black, and its alpha goes its own
//! way.
//!
//! [D463]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D463-glows-a-key-of-light-and-the-tint-of-a-wheel.md

use super::arithmetic::Sum;
use super::effect::{affect, blackness, filled, levels, softened};
use super::fill::color;
use super::matte::{ALPHA, Taken};
use super::place::{Move, number};
use super::{Lowering, Picture};
use crate::channel::{Channel, Kind};
use crate::model::{BlendMode, Color, Group, Property, Stream, TrackMatte, Value as Kept};
use crate::nodes::graph::Id;

/// How large the blur of a glow is where the file states none, and what
/// share of its strength it keeps back.
const GLOW: (f64, f64) = (10.0, 0.8);
/// The strongest glow that is counted.
const MOST: f64 = 0.99;
/// How many times as bright a soft glow is where the file states none.
const GAIN: f64 = 2.0;
/// The channels a tool works on, each a switch that is on.
const CHANNELS: [(&str, f64); 4] = [("Red", 1.0), ("Green", 1.0), ("Blue", 1.0), ("Alpha", 1.0)];
/// How much of the light of a colour each of its parts gives.
const LUMA: [f64; 3] = [0.299, 0.587, 0.114];
/// The most of a picture that is given the tint of a wheel.
const MOST_TINT: f64 = 0.98;
/// The effect whose three colours light picks from.
const TONES: &str = "ADBE Tritone";

impl Lowering<'_> {
    /// How large the blur of the glow `id` is along rows and columns.
    fn glow_size(&mut self, id: Id) -> Channel {
        self.filtered(id);
        self.seen(id, &["ClippingMode"]);
        let across = self.number(id, "XGlowSize", GLOW.0);
        if self.fixed(id, "LockXY", 1.0) == 0.0 {
            let down = self.number(id, "YGlowSize", GLOW.0);
            if down != across {
                self.note(id, "a glow wider than it is high (as high as wide)");
            }
        } else {
            self.seen(id, &["YGlowSize"]);
        }
        across
    }

    /// The picture of `id` as light as its blur makes it: its colours and
    /// its alpha blurred and divided by what the glow leaves of 1, and as
    /// much of that in place of its own as `Blend` says.
    pub(super) fn glow(&mut self, id: Id) -> Option<Picture> {
        let picture = self.taken(id)?;
        self.unless(id, &CHANNELS);
        let size = self.glow_size(id);
        let glow = self.fixed(id, "Glow", GLOW.1);
        if glow > MOST {
            self.note(id, "a glow without an end (almost)");
        }
        let blend = self.number(id, "Blend", 1.0);
        let times = 1.0 / (1.0 - glow.clamp(0.0, MOST));
        let picture = self.single(id, picture);
        let mut soft = self.twin(&picture);
        let blur = self.framed_blur(&size, picture.size[0], 1.0);
        affect(&mut soft, blur);
        let (share, times) = match blend.still() {
            Some(blend) if blend * times <= 1.0 => (Channel::Still(blend * times), 1.0),
            Some(blend) => (Channel::Still(1.0), blend * times),
            None => (blend.clone(), times),
        };
        let soft = self.faded(id, soft, &share, "Blend");
        let soft = self.strengthened(id, soft, times, "Glow");
        let made = match blend.still() == Some(1.0) {
            true => soft,
            false => {
                let own = self.faded(id, picture, &blend.scaled(-1.0, 1.0), "Blend");
                self.summed(id, own, soft, Sum::Blended(BlendMode::Add))
            }
        };
        Some(self.masked_by(id, made))
    }

    /// The picture of `id` with the blur of what of it is lighter than
    /// `Threshold` laid over it as light on light: its colours `Gain` times
    /// as bright, its alpha as it is.
    pub(super) fn soft_glow(&mut self, id: Id) -> Option<Picture> {
        let picture = self.taken(id)?;
        self.unless(id, &CHANNELS);
        let size = self.glow_size(id);
        let from = self.fixed(id, "Threshold", 0.0).clamp(0.0, 0.99);
        let gain = self.fixed(id, "Gain", GAIN).max(0.0);
        let blend = self.number(id, "Blend", 1.0);
        let picture = self.single(id, picture);
        let still = |level: f64| Stream::Static(number(&[level]));
        let alpha = self.twin(&picture);
        let alpha = self.picked(id, alpha, [Taken::Own(ALPHA); 3]);
        let mut made = Vec::new();
        for (own, gain) in [(picture, gain), (alpha, 1.0)] {
            let mut light = self.twin(&own);
            light = self.blackened(id, light);
            light = self.single(id, light);
            if from > 0.0 {
                affect(&mut light, levels([still(from), still(1.0)]));
            }
            let blur = self.framed_blur(&size, light.size[0], 1.0);
            affect(&mut light, blur);
            // Up to twice as bright and more: what becomes white is that
            // much darker.
            if gain > 1.0 {
                affect(&mut light, levels([still(0.0), still(1.0 / gain)]));
            }
            let share = match gain < 1.0 {
                true => blend.scaled(gain, 0.0),
                false => blend.clone(),
            };
            let light = self.faded(id, light, &share, "Blend");
            made.push(self.blended(id, [own, light], Sum::Blended(BlendMode::Screen)));
        }
        let (alpha, colors) = (made.pop()?, made.pop()?);
        let made = self.rejoined(id, colors, alpha);
        Some(self.masked_by(id, made))
    }

    /// The picture of `id` over its shadow: as it is, of one colour, soft and
    /// moved. A light at a distance leaves none to see ([D492]).
    ///
    /// [D492]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D492-what-a-shadow-and-a-disjoint-merge-show.md
    pub(super) fn shadowed(&mut self, id: Id) -> Option<Picture> {
        let picture = self.taken(id)?;
        self.filtered(id);
        let [r, g, b] = ["Red", "Green", "Blue"].map(|part| self.fixed(id, part, 0.0));
        self.unless(id, &[("ShadowAngle", 0.0), ("ZDistance", 0.0)]);
        if self.fixed(id, "LightDistance", 0.0) != 0.0 {
            let rest = [
                "Alpha",
                "Blend",
                "Softness",
                "ShadowOffset",
                "LightPosition",
            ];
            self.seen(id, &rest);
            return Some(self.masked_by(id, picture));
        }
        let through = self.number(id, "Alpha", 1.0);
        let blend = self.number(id, "Blend", 1.0);
        let softness = self.number(id, "Softness", 0.0);
        let to = self.spot(id, "ShadowOffset", [0.5, 0.5]);
        let size = picture.size;
        let picture = self.single(id, picture);
        let mut shadow = self.twin(&picture);
        affect(&mut shadow, blackness());
        if softness.still() != Some(0.0) {
            let blur = self.blur(&softened(&softness, size[0]), 1.0);
            affect(&mut shadow, blur);
        }
        let shadow = self.moved(id, shadow, &Move::to(to), size);
        let shadow = match [r, g, b] == [0.0; 3] {
            true => self.faded(id, shadow, &through, "Alpha"),
            // Its colour is as strong however see-through it is.
            false => {
                let shadow = self.whole(id, shadow, true);
                let shadow = self.single(id, shadow);
                let [mut colors, mut alpha] = [&shadow, &shadow].map(|own| self.twin(own));
                affect(&mut colors, filled(Color { r, g, b, a: 1.0 }));
                affect(
                    &mut alpha,
                    filled(Color {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    }),
                );
                let alpha = self.faded(id, alpha, &through, "Alpha");
                let [colors, alpha] = [colors, alpha].map(|picture| self.blackened(id, picture));
                let [colors, alpha] = [colors, alpha].map(|picture| self.single(id, picture));
                self.rejoined(id, colors, alpha)
            }
        };
        let shadow = self.faded(id, shadow, &blend, "Blend");
        let mut layers = picture.layers;
        layers.extend(shadow.layers);
        let both = Picture {
            size,
            layers,
            single: None,
        };
        Some(self.masked_by(id, both))
    }

    /// The picture of `id` with its colours and its alpha each times its own
    /// one of `gains`, over which none goes past 1.
    pub(super) fn gained_apart(&mut self, id: Id, gains: [Channel; 4]) -> Option<Picture> {
        // The model's number of the first parameter of each channel's.
        const LEVELS: &str = "ADBE Pro Levels2";
        const FIRST: [u32; 3] = [11, 18, 25];
        self.seen(id, &["ColorRanges"]);
        let picture = self.taken(id)?;
        let picture = self.single(id, picture);
        let alpha = self.twin(&picture);
        let alpha = self.picked(id, alpha, [Taken::Own(ALPHA); 3]);
        let [red, green, blue, through] = gains;
        let sides = [
            (picture, [red, green, blue]),
            (alpha, [through.clone(), through.clone(), through]),
        ];
        let [colors, alpha] = sides.map(|(picture, gains)| {
            let over = self.blackened(id, picture);
            let mut over = self.single(id, over);
            let mut parts = Vec::new();
            for (first, gain) in FIRST.into_iter().zip(gains) {
                if gain.still() == Some(1.0) {
                    continue;
                }
                // What becomes white, and what white becomes.
                let white = self.stream(&[&gain], Kind::Bent, |v| number(&[1.0 / v[0].max(1.0)]));
                let becomes =
                    self.stream(&[&gain], Kind::Bent, |v| number(&[v[0].clamp(0.0, 1.0)]));
                for (at, value) in [(first + 1, white), (first + 4, becomes)] {
                    parts.push(Property::new(format!("{LEVELS}-{at:04}"), value).into());
                }
            }
            if !parts.is_empty() {
                affect(&mut over, Group::new(LEVELS, parts));
            }
            over
        });
        let made = self.rejoined(id, colors, alpha);
        Some(self.masked_by(id, made))
    }

    /// The picture of `id` where it is light: nothing of what is as dark as
    /// `Low`, and all of what is as light as `High`.
    pub(super) fn keyed_by_light(&mut self, id: Id) -> Option<Picture> {
        let picture = self.taken(id)?;
        self.filtered(id);
        self.unless(
            id,
            &[
                ("BlurSize", 0.0),
                ("XBlurSize", 0.0),
                ("ContractExpand", 0.0),
                ("Gamma", 1.0),
                ("Invert", 0.0),
                ("Threshold", 0.0),
                ("Garbage.MaskNest", 1.0),
            ],
        );
        let [low, high] = [("Low", 0.0), ("High", 1.0)].map(|(name, usual)| {
            let level = self.number(id, name, usual);
            self.stream(&[&level], Kind::Numbers, number)
        });
        let picture = self.single(id, picture);
        let mut light = self.twin(&picture);
        // White as far as the picture is light, over black.
        let size = picture.size;
        light.single = None;
        let white = self.white(id, size);
        let white = self.matted_with(id, white, light, false);
        let white = Self::by_light(white);
        let grey = self.blackened(id, white);
        let mut grey = self.single(id, grey);
        affect(&mut grey, levels([low, high]));
        let kept = self.matted_with(id, picture, grey, false);
        let kept = Self::by_light(kept);
        Some(self.masked_by(id, kept))
    }

    /// `picture`, cut by a matte, cut by how light that is.
    fn by_light(mut picture: Picture) -> Picture {
        for layer in &mut picture.layers {
            if layer.track_matte == TrackMatte::Alpha {
                layer.track_matte = TrackMatte::Luma;
            }
        }
        picture
    }

    /// How far the hue `angle` turns round to, 0 to 1 from red, is from the
    /// grey as light as it.
    fn tone(angle: f64) -> [f64; 3] {
        let hue = angle.rem_euclid(1.0) * 6.0;
        let part = |from: f64| {
            let far = (hue - from).rem_euclid(6.0);
            ((far - 3.0).abs() - 1.0).clamp(0.0, 1.0)
        };
        let hue = [0.0, 2.0, 4.0].map(part);
        let light: f64 = hue.iter().zip(LUMA).map(|(part, luma)| part * luma).sum();
        hue.map(|part| part - light)
    }

    /// `picture` with the tint the wheel of the corrector `id` is turned to:
    /// as light as it is, of the hue `WheelTintAngle1` turns round to and as
    /// full as that light can be, as much in place of its own colours as
    /// `WheelTintLength1` says.
    pub(super) fn wheeled(&mut self, id: Id, picture: Picture) -> Picture {
        // Which light is dark and which is not says nothing of the wheel of
        // all of it.
        self.seen(id, &["ColorRanges", "HistogramIgnoreTransparent"]);
        let much = self.fixed(id, "WheelTintLength1", 0.0).clamp(0.0, 1.0);
        let angle = self.fixed(id, "WheelTintAngle1", 0.0);
        if much == 0.0 {
            return picture;
        }
        let tone = Self::tone(angle);
        // The middle grey's colour lies past black or white: it goes as far
        // as it can and there is more of it.
        let far = tone.iter().fold(0.0_f64, |far, part| far.max(part.abs()));
        let within = (0.5 / far.max(0.5)).max(much / MOST_TINT);
        let share = much / within;
        let middle = tone.map(|part| 0.5 + part * within);
        let picture = self.single(id, picture);
        let mut alpha = self.twin(&picture);
        alpha = self.picked(id, alpha, [Taken::Own(ALPHA); 3]);
        alpha = self.blackened(id, alpha);
        let mut colors = self.blackened(id, picture);
        colors = self.single(id, colors);
        alpha = self.single(id, alpha);
        let grey = |level: f64| Stream::Static(color(&[level; 3]));
        let left = (1.0 - much) / (1.0 - share);
        if left > 1.0 + 1e-6 {
            // What is then taken of its own colours too much goes in first.
            let much = Stream::Static(number(&[100.0 * (1.0 - left)]));
            let parts = [("0001", grey(0.0)), ("0002", grey(1.0)), ("0003", much)];
            let parts = parts.map(|(at, value)| Property::new(format!("ADBE Tint-{at}"), value));
            let parts = parts.map(Into::into).to_vec();
            affect(&mut colors, Group::new("ADBE Tint", parts));
        }
        let [r, g, b] = middle;
        let parts = [
            ("0001", grey(1.0)),
            (
                "0002",
                Stream::Static(Kept::Color(Color { r, g, b, a: 1.0 })),
            ),
            ("0003", grey(0.0)),
            ("0004", Stream::Static(number(&[100.0 * (1.0 - share)]))),
        ];
        let parts = parts.map(|(at, value)| Property::new(format!("{TONES}-{at}"), value).into());
        affect(&mut colors, Group::new(TONES, parts.to_vec()));
        self.rejoined(id, colors, alpha)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/shine.rs"]
mod tests;
