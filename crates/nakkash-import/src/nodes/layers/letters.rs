//! What of a text's letters moves or is done to them one by one: how far
//! apart they are, their colour, how many of them are written, and how each
//! is turned; and how the whole text is turned ([D406]). A text layer's
//! style holds still, so what moves is an animator over it.
//!
//! [D406]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D406-what-moves-of-the-letters-of-a-composition-of-nodes.md

use super::Lowering;
use super::fill::{clamped, color};
use super::place::{number, vector};
use super::text::LINE;
use crate::channel::{Channel, Kind};
use crate::model::{Child, Color, Group, Property, Stream, Value as Kept};
use crate::nodes::graph::Id;

/// The letters of a text beside its font and size.
pub(super) struct Letters {
    /// The space between them, in thousandths of the text's size.
    pub(super) apart: f64,
    /// Their colour, when they are drawn.
    pub(super) paint: Option<Color>,
    /// What moves of them.
    pub(super) animators: Vec<Child>,
}

impl Lowering<'_> {
    /// The letters of the text `id`, whose lines are `line` px high.
    pub(super) fn letters(&mut self, id: Id, line: f64) -> Letters {
        let mut animators = Vec::new();
        // Between letters, a share of `Size`, of which a line is a part too.
        let apart = self.number(id, "CharacterSpacing", 1.0).scaled(1.0, -1.0);
        let apart = match apart.still() {
            Some(apart) => apart / LINE * 1000.0,
            None => {
                let px = apart.scaled(line / LINE, 0.0);
                let px = self.stream(&[&px], Kind::Numbers, number);
                animators.push(animator(None, "ADBE Text Tracking Amount", px));
                0.0
            }
        };
        let paint = self.paint_of(id, &mut animators);
        let turn = self.number(id, "CharacterAngleY", 0.0);
        if turn.still() != Some(0.0) {
            let turn = self.stream(&[&turn], Kind::Numbers, number);
            animators.push(animator(None, "ADBE Text Rotation Y", turn));
        }
        self.written(id, &mut animators);
        Letters {
            apart,
            paint,
            animators,
        }
    }

    /// The colour of the letters of `id`, when they are drawn: the one they
    /// start with where it moves, and an animator that gives the others.
    fn paint_of(&mut self, id: Id, animators: &mut Vec<Child>) -> Option<Color> {
        let on = self.fixed(id, "Enabled1", 1.0) != 0.0;
        let parts = ["Red1", "Green1", "Blue1"].map(|name| self.number(id, name, 1.0));
        if !on {
            return None;
        }
        if parts.iter().any(|part| part.still().is_none()) {
            let [r, g, b] = &parts;
            let moving = self.stream(&[r, g, b], Kind::Straight, color);
            animators.push(animator(None, "ADBE Text Fill Color", moving));
        }
        let [r, g, b] = parts.map(|part| part.at(self.clock.start));
        Some(clamped(Color { r, g, b, a: 1.0 }))
    }

    /// Hides the letters of `id` that are not written: those before its
    /// `Start` and after its `End`, shares of all of them.
    fn written(&mut self, id: Id, animators: &mut Vec<Child>) {
        let [start, end] = [("Start", 0.0), ("End", 1.0)].map(|(name, usual)| {
            let share = self.number(id, name, usual);
            (share.still() != Some(usual)).then_some(share)
        });
        for (share, side) in [
            (start, "ADBE Text Percent End"),
            (end, "ADBE Text Percent Start"),
        ] {
            let Some(share) = share else { continue };
            let share = self.stream(&[&share], Kind::Numbers, |v| {
                let share = v.first().copied().unwrap_or_default().clamp(0.0, 1.0);
                number(&[share * 100.0])
            });
            let hidden = Stream::Static(Kept::Number(0.0));
            animators.push(animator(
                Some(Property::new(side, share)),
                "ADBE Text Opacity",
                hidden,
            ));
        }
    }

    /// How the text `id`, `tall` times as large as it is set, stands: its
    /// size and its angles about its centre.
    ///
    /// Turned about an axis in the picture it is as narrow as it is seen
    /// from far away: the file states no perspective.
    pub(super) fn turned_text(&mut self, id: Id, tall: &Channel) -> Vec<Child> {
        let [x, y, z] = ["AngleX", "AngleY", "AngleZ"].map(|name| self.number(id, name, 0.0));
        let mut children = Vec::new();
        let flat = [&x, &y].iter().all(|angle| angle.still() == Some(0.0));
        if !flat {
            self.note(
                id,
                "how deep a text looks that turns about `AngleX` or `AngleY` (flat)",
            );
            if x.still() != Some(0.0) && y.still() != Some(0.0) {
                self.note(id, "a slant by `AngleX` and `AngleY` at once (left out)");
            }
            let scale = self.stream(&[tall, &x, &y], Kind::Bent, |v| {
                let [across, down] = [v[2], v[1]].map(|angle| angle.to_radians().cos());
                Kept::Vector3([v[0] * across, v[0] * down, 1.0])
            });
            children.push(Property::new("ADBE Scale", scale).into());
        } else if tall.still() != Some(1.0) {
            let scale = self.stream(&[tall, tall, &Channel::Still(1.0)], Kind::Numbers, vector);
            children.push(Property::new("ADBE Scale", scale).into());
        }
        if z.still() != Some(0.0) {
            // The file turns the other way.
            let turn = self.stream(&[&z.scaled(-1.0, 0.0)], Kind::Numbers, number);
            children.push(self.driven(id, "AngleZ", "ADBE Rotate Z", turn));
        }
        children
    }
}

/// An animator that gives `value` to `match_name` of the letters in the
/// range one side of which `side` is, or of all of them.
fn animator(side: Option<Property>, match_name: &str, value: Stream) -> Child {
    let range = side.map(|side| Group::new("ADBE Text Selector", vec![side.into()]).into());
    let animator = Group::new(
        "ADBE Text Animator",
        vec![
            Group::new("ADBE Text Selectors", range.into_iter().collect()).into(),
            Group::new(
                "ADBE Text Animator Properties",
                vec![Property::new(match_name, value).into()],
            )
            .into(),
        ],
    );
    animator.into()
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/letters.rs"]
mod tests;
