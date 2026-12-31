//! Pictures of noise ([D465]).
//!
//! [D465]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D465-simplex-noise-and-what-it-is-for.md

use super::effect::affect;
use super::glitch::parameters;
use super::place::{Spot, number, vector};
use super::{Lowering, Picture};
use crate::channel::{Channel, Kind};
use crate::model::{Color, Group, Stream, Value as Kept};
use crate::nodes::graph::Id;
use crate::nodes::model::Stop;

/// The model's noise.
pub(super) const NOISE: &str = "SimplexNoise";
/// How many cells of it lie across a picture, and how many layers it has,
/// where the file states neither.
const CELLS: f64 = 2.0;
const DETAIL: f64 = 2.0;
/// The most layers it has.
const MOST_DETAIL: f64 = 20.0;
/// How far through the noise a rate of 1 goes at each frame, in cells.
const EACH_FRAME: f64 = 0.1;
/// The type that takes its colours from a gradient, and the shape of one
/// that is a disc.
const GRADIENT: f64 = 1.0;
const DISC: f64 = 5.0;

/// A colour and its alpha.
type Shade = [f64; 4];

impl Lowering<'_> {
    /// The noise `id` fills its picture with.
    pub(super) fn noise(&mut self, id: Id) -> Picture {
        let size = self.size(id);
        let detail = self.number(id, "Detail", DETAIL);
        if self.fixed(id, "Type", 0.0) != GRADIENT {
            self.seen(id, &["Gradient", "GradientType", "Start", "End", "Offset"]);
            let ends = [("Color1", [0.0; 4]), ("Color2", [1.0; 4])].map(|(name, usual)| {
                let mut shade = usual;
                for (channel, side) in shade.iter_mut().zip(["Red", "Green", "Blue", "Alpha"]) {
                    *channel = self.fixed(id, &format!("{name}{side}"), *channel);
                }
                shade
            });
            return self.between(id, size, &detail, ends);
        }
        for name in ["Color1", "Color2"] {
            for side in ["Red", "Green", "Blue", "Alpha"] {
                self.seen(id, &[&format!("{name}{side}")]);
            }
        }
        let stops = self.stops_of(id);
        let shape = self.fixed(id, "GradientType", 0.0);
        if shape == DISC && detail.still() == Some(0.0) {
            // What makes the noise says nothing where there is none.
            let none = [
                "Angle",
                "Brightness",
                "Center",
                "Contrast",
                "Discontinuous",
                "Inverted",
                "LockXY",
                "Seethe",
                "SeetheRate",
                "XScale",
                "YScale",
            ];
            self.seen(id, &none);
            return self.disc(id, size, &stops);
        }
        self.seen(id, &["Start", "End", "Offset"]);
        let ends = match stops.as_slice() {
            [low, high] if shape == 0.0 && low.offset <= 0.0 && high.offset >= 1.0 => {
                [low.color, high.color]
            }
            [low, .., high] => {
                self.note(id, "noise coloured by a gradient (by its two ends alone)");
                [low.color, high.color]
            }
            [one] => [one.color; 2],
            [] => [[0.0; 4], [1.0; 4]],
        };
        self.between(id, size, &detail, ends)
    }

    /// The noise of `id` from the colour `ends[0]` to `ends[1]`, both as
    /// strong as they are stated where they are see-through ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    fn between(&mut self, id: Id, size: [f64; 2], detail: &Channel, ends: [Shade; 2]) -> Picture {
        let covered = |[r, g, b, a]: Shade| [r, g, b].iter().all(|side| *side <= a);
        if ends.into_iter().all(covered) {
            let ends = ends.map(|[r, g, b, a]| {
                let [r, g, b] = [r, g, b].map(|side| if a > 0.0 { side / a } else { 0.0 });
                [r, g, b, a]
            });
            let picture = self.speckled(id, size, detail, ends);
            return self.masked_by(id, picture);
        }
        let own = self.speckled(id, size, detail, ends.map(|[.., a]| [0.0, 0.0, 0.0, a]));
        let own = self.masked_by(id, own);
        let colours = ends.map(|[r, g, b, _]| [r, g, b, 1.0]);
        let colours = self.speckled(id, size, detail, colours);
        let colours = self.masked_by(id, colours);
        self.strong(id, own, colours)
    }

    /// One layer of the noise of `id`.
    fn speckled(&mut self, id: Id, size: [f64; 2], detail: &Channel, ends: [Shade; 2]) -> Picture {
        let span = self.drawn_span(id);
        let white = Color {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        let mut picture = self.plain(id, size, white, span);
        let across = self.number(id, "XScale", CELLS);
        let down = match self.fixed(id, "LockXY", 1.0) != 0.0 {
            true => {
                self.seen(id, &["YScale"]);
                across.clone()
            }
            false => self.number(id, "YScale", CELLS),
        };
        // A cell is a share of the width, both ways.
        let [across, down] = [across, down].map(|cells| {
            self.stream(&[&cells], Kind::Bent, |v| {
                number(&[size[0] / v[0].max(1e-3)])
            })
        });
        let centre = self.spot(id, "Center", [0.5, 0.5]);
        let [x, y] = self.sides_of(centre, size);
        // It reads the corner of each px, and counts them from the foot.
        let [x, y] = [x.scaled(size[0], 0.5), y.scaled(-size[1], size[1] - 0.5)];
        let none = Channel::Still(0.0);
        let centre = self.stream(&[&x, &y, &none], Kind::Along, vector);
        let seethe = self.number(id, "Seethe", 0.0);
        let rate = self.fixed(id, "SeetheRate", 0.0) * EACH_FRAME;
        let [first, last] = [self.clock.start, self.clock.end];
        let runs = match rate == 0.0 {
            true => none,
            false => Channel::through(&[(first, first * rate), (last, last * rate)]),
        };
        let depth = self.stream(&[&seethe, &runs], Kind::Straight, |v| {
            number(&[v[0] + v[1]])
        });
        let detail = self.stream(&[detail], Kind::Numbers, |v| {
            number(&[v[0].clamp(0.0, MOST_DETAIL)])
        });
        let sides = [
            ("Turn", "Angle", 0.0, -1.0),
            ("Contrast", "Contrast", 1.0, 1.0),
            ("Brightness", "Brightness", 0.0, 0.5),
        ]
        .map(|(part, name, usual, times)| {
            let side = self.number(id, name, usual).scaled(times, 0.0);
            (part, self.stream(&[&side], Kind::Numbers, number))
        });
        let switches =
            [("Layers", "Discontinuous"), ("Polarity", "Inverted")].map(|(part, name)| {
                let on = self.fixed(id, name, 0.0) != 0.0;
                (part, Stream::Static(Kept::Number(f64::from(u8::from(on)))))
            });
        let [low, high] = ends.map(|[r, g, b, a]| {
            Stream::Static(Kept::Color(super::fill::clamped(Color { r, g, b, a })))
        });
        let parts = [
            ("Width", across),
            ("Height", down),
            ("Center", centre),
            ("Depth", depth),
            ("Detail", detail),
            ("Low", low),
            ("High", high),
        ];
        let parts = parts.into_iter().chain(sides).chain(switches);
        affect(&mut picture, Group::new(NOISE, parameters(NOISE, parts)));
        picture
    }

    /// The disc of colours of `id`, which begins `Offset` of its radius
    /// away from its middle.
    fn disc(&mut self, id: Id, size: [f64; 2], stops: &[Stop]) -> Picture {
        let span = self.drawn_span(id);
        let from = self.fixed(id, "Offset", 0.0);
        let start = self.spot(id, "Start", [0.5, 0.5]);
        let end = self.spot(id, "End", [0.5, 1.0]);
        if from <= -1.0 {
            self.note(
                id,
                "a disc of colours that begins behind its middle (left out)",
            );
            return Picture::empty(size);
        }
        let [from_x, from_y] = self.sides_of(start.clone(), size);
        let [to_x, to_y] = self.sides_of(end, size);
        let mut far = |near: &Channel, far: &Channel| match (near.still(), far.still()) {
            (Some(near), Some(far)) => Channel::Still(near + (far - near) * (1.0 + from)),
            _ if from == 0.0 => far.clone(),
            _ => {
                self.note(id, "`Offset` of a disc of colours that moves (left out)");
                far.clone()
            }
        };
        let end = Spot::Sides(far(&from_x, &to_x), far(&from_y, &to_y));
        let stops: Vec<Stop> = stops
            .iter()
            .map(|stop| Stop {
                offset: (stop.offset + from) / (1.0 + from),
                color: stop.color,
            })
            .collect();
        self.graded_all(id, size, span, &stops, [2.0, 1.0], [&start, &end])
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/noise.rs"]
mod tests;
