//! What the tools of shapes make of a text among them: each a picture, so
//! that the text stays one ([D468]).
//!
//! [D468]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D468-what-is-done-to-a-text-among-shapes.md

use super::place::{Move, Spot};
use super::shape::MAX_INPUTS;
use super::{Lowering, Picture};
use crate::channel::Channel;
use crate::model::Color;
use crate::nodes::graph::Id;

/// How far what is computed at each frame may stray.
const CLOSE: f64 = 1e-5;
/// The most copies of a text that are drawn.
const MOST_COPIES: f64 = 100.0;

impl Lowering<'_> {
    /// `picture` as far out, or in where it is below 0, as the `sExpand`
    /// `id` says: each side goes out by half of what it says.
    pub(super) fn grown_words(&mut self, id: Id, picture: Picture) -> Picture {
        let amount = self.number(id, "Amount", 0.0);
        self.unless(id, &[("JoinStyle", 1.0)]);
        self.grown_by(id, picture, &amount)
    }

    /// `picture` with its edge `amount` halves of its width further out.
    fn grown_by(&mut self, id: Id, picture: Picture, amount: &Channel) -> Picture {
        let far = amount.scaled(picture.size[0] / 2.0, 0.0);
        self.spread(id, picture, &far, 1.0, true)
    }

    /// The line around `picture` that the `sOutline` `id` draws.
    pub(super) fn lined_words(&mut self, id: Id, picture: Picture) -> Picture {
        self.unless(id, &[("WritePosition", 0.0), ("WriteLength", 1.0)]);
        self.seen(id, &["CapStyle", "MiterLimit"]);
        self.unless(id, &[("JoinStyle", 1.0)]);
        let thick = self.number(id, "Thickness", 0.01);
        let picture = self.single(id, picture);
        let outer = self.twin(&picture);
        let outer = self.grown_by(id, outer, &thick);
        let inner = self.grown_by(id, picture, &thick.scaled(-1.0, 0.0));
        self.matted_with(id, outer, inner, true)
    }

    /// The two pictures `inputs` of the `sBoolean` `id` as one it paints
    /// itself: where either is, both are, the first alone or one of the two.
    pub(super) fn combined_words(
        &mut self,
        id: Id,
        inputs: [Option<Picture>; 2],
        size: [f64; 2],
    ) -> Option<Picture> {
        let mode = self.choice(id, "Operation");
        let mode = mode.as_deref().unwrap_or("Intersection").to_owned();
        let shape = match (inputs, mode.as_str()) {
            ([Some(one), Some(other)], mode) => {
                let [one, other] = [one, other].map(|picture| self.single(id, picture));
                match mode {
                    "Union" => over(size, one, other),
                    "Subtract" => self.matted_with(id, one, other, true),
                    "Intersection" => self.matted_with(id, one, other, false),
                    _ => {
                        let (own, its) = (self.twin(&one), self.twin(&other));
                        let one = self.matted_with(id, one, its, true);
                        let other = self.matted_with(id, other, own, true);
                        over(size, one, other)
                    }
                }
            }
            (_, "Intersection") | ([None, _], "Subtract") => return None,
            ([one, other], _) => one.or(other)?,
        };
        let style = self.look.color.unwrap_or(id);
        let [r, g, b] = ["Red", "Green", "Blue"].map(|name| self.fixed(style, name, 1.0));
        self.unless(style, &[("Alpha", 1.0)]);
        let span = self.drawn_span(id);
        let ground = self.plain(id, size, Color { r, g, b, a: 1.0 }, span);
        let shape = self.single(id, shape);
        Some(self.matted_with(id, ground, shape, false))
    }

    /// `picture` with the copies of it the `sDuplicate` `id` makes, each a
    /// step further along than the one before and behind it.
    pub(super) fn repeated_words(&mut self, id: Id, picture: Picture) -> Picture {
        let size = picture.size;
        let tall = size[0] / size[1];
        let copies = self.fixed(id, "Copies", 1.0).round().max(0.0);
        if copies > MOST_COPIES {
            self.note(id, format!("more than {MOST_COPIES} copies (left out)"));
        }
        let [x, y] = ["XOffset", "YOffset"].map(|name| self.number(id, name, 0.0));
        let sides = ["XSize", "YSize"].map(|name| self.number(id, name, 1.0));
        let turn = self.number(id, "ZRotation", 0.0);
        let later = self.number(id, "TimeOffset", 0.0);
        self.which_way(id);
        let picture = self.single(id, picture);
        let mut layers = Vec::new();
        for k in 0..=copies.min(MOST_COPIES) as i32 {
            let step = f64::from(k);
            let clock = self.clock;
            let by = Move {
                pivot: [0.5; 2].map(Channel::Still),
                spot: Spot::Sides(x.scaled(step, 0.5), y.scaled(step * tall, 0.5)),
                size: sides.each_ref().map(|side| match side.still() {
                    Some(side) => Channel::Still(side.powi(k)),
                    None => Channel::each_frame(clock, CLOSE, |frame| side.at(frame).powi(k)),
                }),
                turn: turn.scaled(step, 0.0),
            };
            let copy = self.twin(&picture);
            let copy = self.later(id, copy, &later, step);
            layers.append(&mut self.moved(id, copy, &by, size).layers);
        }
        Picture {
            size,
            layers,
            single: None,
        }
    }

    /// Notes copies of `id` that move the way they are turned: each is drawn
    /// moved the one way, and turned.
    pub(super) fn which_way(&mut self, id: Id) {
        self.seen(id, &["Polyline"]);
        let one_way = self
            .choice(id, "AxisMode")
            .is_none_or(|mode| mode == "Absolute");
        let still = |channel: Channel, value: f64| channel.still() == Some(value);
        let turns = !still(self.number(id, "ZRotation", 0.0), 0.0)
            || !still(self.number(id, "XSize", 1.0), 1.0)
            || !still(self.number(id, "YSize", 1.0), 1.0);
        let moves = !still(self.number(id, "XOffset", 0.0), 0.0)
            || !still(self.number(id, "YOffset", 0.0), 0.0);
        if !one_way && turns && moves {
            self.note(
                id,
                "copies that go the way they are turned (all the same way)",
            );
        }
    }

    /// Of the inputs of the `Switch` `id`, the wired ones with how much each
    /// shows: all or nothing, as the number `Source` says, to the nearest.
    pub(super) fn switched(&mut self, id: Id) -> Vec<(String, Channel)> {
        let source = self.number(id, "Source", 0.0);
        let clock = self.clock;
        // What it does not show it still takes.
        for at in 0..MAX_INPUTS {
            self.seen(id, &[&format!("Input{at}"), &format!("Name{at}")]);
        }
        (0..MAX_INPUTS)
            .map(|at| (at, format!("Input{at}")))
            .filter(|(_, name)| self.graph.input(id, name).is_some())
            .collect::<Vec<_>>()
            .into_iter()
            .map(|(at, name)| {
                let on = |number: f64| f64::from(u8::from(number.round() == f64::from(at as u32)));
                let shown = match source.still() {
                    Some(number) => Channel::Still(on(number)),
                    None => Channel::each_frame(clock, 0.0, |frame| on(source.at(frame))),
                };
                (name, shown)
            })
            .filter(|(_, shown)| shown.still() != Some(0.0))
            .collect()
    }
}

/// `one` with `other` over it.
fn over(size: [f64; 2], one: Picture, other: Picture) -> Picture {
    let mut layers = other.layers;
    layers.extend(one.layers);
    Picture {
        size,
        layers,
        single: None,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/worded.rs"]
mod tests;
