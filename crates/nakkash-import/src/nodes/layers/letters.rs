//! What of a text's letters moves or is done to them one by one: how far
//! apart they are, their colour, how many of them are written, and how each
//! is turned; and how the whole text is turned ([D406]). A text layer's
//! style holds still, so what moves is an animator over it.
//!
//! [D406]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D406-what-moves-of-the-letters-of-a-composition-of-nodes.md

use super::Lowering;
use super::effect::{WIDTH, softened};
use super::fill::{clamped, color};
use super::place::{Spot, number, vector};
use super::text::LINE;
use crate::channel::{Channel, Kind};
use crate::layered::own_text;
use crate::model::{Child, Color, Group, Property, Stream, Value as Kept};
use crate::nodes::graph::Id;

/// How wide an outline is that states nothing, as a share of the text's size.
pub(super) const THICK: f64 = 0.02;

/// The inputs of a follower that only say which part of its panel is open.
const FOLLOWER_PANEL: [&str; 6] = [
    "SelectElement",
    "SelectTransform",
    "Softness1",
    "TransformRotation",
    "TransformShear",
    "TransformSize",
];

/// The names of the inputs that say how letters stand.
struct Names {
    size: [String; 2],
    shear: [String; 2],
    angle: [String; 3],
}

/// The letters of a text beside its font and size.
pub(super) struct Letters {
    /// The space between them, in thousandths of the text's size.
    pub(super) apart: f64,
    /// The colour of what is drawn of them, their fill or their outline.
    pub(super) paint: Color,
    /// How wide their outline is, in px.
    pub(super) thick: f64,
    /// What moves of them.
    pub(super) animators: Vec<Child>,
}

impl Lowering<'_> {
    /// The letters of the text `id`, whose lines are `line` px high, as its
    /// shading element `element` has them, `outlined` or filled.
    pub(super) fn letters(&mut self, id: Id, line: f64, element: usize, outlined: bool) -> Letters {
        let mut animators = Vec::new();
        // Between letters, a share of `Size`, of which a line is a part too.
        let apart = self.number(id, "CharacterSpacing", 1.0).scaled(1.0, -1.0);
        // Each letter stands about its own middle, not that of the room it has.
        let middle = apart.scaled(-line / LINE / 2.0, 0.0);
        let apart = match apart.still() {
            Some(apart) => apart / LINE * 1000.0,
            None => {
                let px = apart.scaled(line / LINE, 0.0);
                let px = self.stream(&[&px], Kind::Numbers, number);
                animators.push(animator(None, "ADBE Text Tracking Amount", px));
                0.0
            }
        };
        let paint = self.paint_of(id, element, outlined, &mut animators);
        let thick = match outlined {
            true => self.thickness(id, line, element, &mut animators),
            false => 0.0,
        };
        // An element stands about each letter's foot, and then the letter.
        let own = Names {
            size: [format!("SizeX{element}"), format!("SizeY{element}")],
            shear: [format!("ShearX{element}"), format!("ShearY{element}")],
            angle: ["X", "Y", "Z"].map(|axis| format!("Angle{axis}{element}")),
        };
        let all = Names {
            size: ["CharacterSizeX", "CharacterSizeY"].map(str::to_owned),
            shear: ["CharacterShearX", "CharacterShearY"].map(str::to_owned),
            angle: ["X", "Y", "Z"].map(|axis| format!("CharacterAngle{axis}")),
        };
        for names in [&own, &all] {
            let stands = self.stands(id, names, &middle);
            animators.extend(together(stands));
        }
        let size = line / LINE;
        for follower in self.followers(id) {
            let mut all_of_it = self.stands(follower, &all, &middle);
            all_of_it.extend(self.stands(follower, &own, &middle));
            all_of_it.extend(self.followed(follower, element, outlined, size));
            if let Some(turns) = self.turns(follower, id) {
                all_of_it.extend(turns);
            }
            animators.extend(together(all_of_it));
        }
        self.written(id, &mut animators);
        Letters {
            apart,
            paint,
            thick,
            animators,
        }
    }

    /// Whether a follower between `id` and its words states the input `name`,
    /// which then takes the place of the text's own ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    pub(super) fn follows(&self, id: Id, name: &str) -> bool {
        self.followers(id)
            .into_iter()
            .any(|follower| self.graph.input(follower, name).is_some())
    }

    /// The input `name` of `id`, or `usual` where a follower states it.
    pub(super) fn unfollowed(&mut self, id: Id, name: &str, usual: f64) -> Channel {
        match self.follows(id, name) {
            true => Channel::Still(usual),
            false => self.number(id, name, usual),
        }
    }

    /// How large, how slanted and how turned the inputs `names` of `id` make
    /// each letter, about the middle of its foot, which is `middle` px right
    /// of the middle of its room ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    fn stands(&mut self, id: Id, names: &Names, middle: &Channel) -> Vec<Child> {
        let mut found = Vec::new();
        let [across, up] = names
            .size
            .each_ref()
            .map(|name| self.unfollowed(id, name, 1.0));
        if [&across, &up].iter().any(|size| size.still() != Some(1.0)) {
            let size = [across, up, Channel::Still(1.0)].map(|size| size.scaled(100.0, 0.0));
            let size = self.stream(&size.each_ref(), Kind::Numbers, vector);
            found.push(Property::new("ADBE Text Scale 3D", size).into());
        }
        let [across, up] = &names.shear;
        let slant = self.unfollowed(id, across, 0.0);
        let slants = slant.still() != Some(0.0);
        if slants {
            let slant = self.stream(&[&slant], Kind::Bent, |v| {
                number(&[-v.first().copied().unwrap_or_default().atan().to_degrees()])
            });
            found.push(Property::new("ADBE Text Skew", slant).into());
        }
        let rise = self.unfollowed(id, up, 0.0);
        if rise.still() != Some(0.0) && slants {
            self.note(
                id,
                format!("`{up}` of letters that `{across}` slants too (left out)"),
            );
        } else if rise.still() != Some(0.0) {
            // What is right of the middle goes down.
            let rise = self.stream(&[&rise], Kind::Bent, |v| {
                number(&[v.first().copied().unwrap_or_default().atan().to_degrees()])
            });
            let axis = Stream::Static(Kept::Number(90.0));
            found.push(Property::new("ADBE Text Skew", rise).into());
            found.push(Property::new("ADBE Text Skew Axis", axis).into());
        }
        // The file turns the other way in the picture.
        let turns = [
            "ADBE Text Rotation X",
            "ADBE Text Rotation Y",
            "ADBE Text Rotation",
        ];
        for ((name, to), way) in names.angle.iter().zip(turns).zip([1.0, 1.0, -1.0]) {
            let turn = self.unfollowed(id, name, 0.0);
            if turn.still() != Some(0.0) {
                if way > 0.0 {
                    self.note(
                        id,
                        format!("how deep letters look that turn by `{name}` (each flat)"),
                    );
                }
                let turn = self.stream(&[&turn.scaled(way, 0.0)], Kind::Numbers, number);
                found.push(Property::new(to, turn).into());
            }
        }
        if !found.is_empty() && middle.still() != Some(0.0) {
            let still = Channel::Still(0.0);
            let anchor = self.stream(&[middle, &still, &still], Kind::Numbers, vector);
            found.push(Property::new("ADBE Text Anchor Point 3D", anchor).into());
        }
        found
    }

    /// What the follower `id` does to the letters drawn as the element
    /// `element` beside standing them: where they are, how opaque and how
    /// soft, and their colour. The text is of the size `size` px.
    fn followed(&mut self, id: Id, element: usize, outlined: bool, size: f64) -> Vec<Child> {
        let named = |name: &str| format!("{name}{element}");
        let mut found = Vec::new();
        let [x, y] = match self.spot(id, &named("Offset"), [0.0; 2]) {
            Spot::Sides(x, y) => [x, y],
            path @ Spot::Path(..) => {
                let size = self.size(id);
                self.sides_of(path, size)
            }
        };
        if [&x, &y].iter().any(|side| side.still() != Some(0.0)) {
            let sides = [
                x.scaled(size, 0.0),
                y.scaled(-size, 0.0),
                Channel::Still(0.0),
            ];
            let aside = self.stream(&sides.each_ref(), Kind::Numbers, vector);
            found.push(Property::new("ADBE Text Position 3D", aside).into());
        }
        let opacity = self.number(id, &named("Opacity"), 1.0);
        if opacity.still() != Some(1.0) {
            let opacity = self.stream(&[&opacity], Kind::Numbers, |v| {
                number(&[v.first().copied().unwrap_or_default().clamp(0.0, 1.0) * 100.0])
            });
            found.push(Property::new("ADBE Text Opacity", opacity).into());
        }
        let width = self.size(id)[0];
        let soft = ["SoftnessX", "SoftnessY"].map(|name| self.number(id, &named(name), 0.0));
        if soft.iter().any(|soft| soft.still() != Some(0.0)) {
            let soft = soft.map(|soft| softened(&soft.scaled(1.0 / WIDTH, 0.0), width));
            let soft = self.stream(&soft.each_ref(), Kind::Numbers, |v| {
                let at = |i: usize| v.get(i).copied().unwrap_or_default().max(0.0);
                Kept::Vector2([at(0), at(1)])
            });
            found.push(Property::new("ADBE Text Blur", soft).into());
        }
        let colored = ["Red", "Green", "Blue"].map(named);
        if colored
            .iter()
            .any(|name| self.graph.input(id, name).is_some())
        {
            let [r, g, b] = self.shade(id, element);
            let paint = self.stream(&[&r, &g, &b], Kind::Straight, color);
            let to = match outlined {
                true => "ADBE Text Stroke Color",
                false => "ADBE Text Fill Color",
            };
            found.push(Property::new(to, paint).into());
        }
        found
    }

    /// The turns the letters of the text `text` take at what the follower
    /// `id` does: each comes `Delay` frames after the one before.
    fn turns(&mut self, id: Id, text: Id) -> Option<[Child; 2]> {
        let delay = self.fixed(id, "Delay", 0.0);
        let order = self.fixed(id, "Order", 0.0);
        self.seen(id, &FOLLOWER_PANEL);
        if delay <= 0.0 {
            return None;
        }
        let order = match order {
            0.0..=3.0 => order,
            _ => {
                self.note(
                    text,
                    "letters that take turns in a random order (in another)",
                );
                4.0
            }
        };
        let still = |name, n| Property::new(name, Stream::Static(Kept::Number(n))).into();
        Some([
            still(own_text::STAGGER, delay),
            still(own_text::TURNS, order),
        ])
    }

    /// The colour the shading element `element` of `id` gives the letters:
    /// the one they start with where it moves, and an animator that gives
    /// the others.
    fn paint_of(
        &mut self,
        id: Id,
        element: usize,
        outlined: bool,
        animators: &mut Vec<Child>,
    ) -> Color {
        let parts = self.shade(id, element);
        if parts.iter().any(|part| part.still().is_none()) {
            let [r, g, b] = &parts;
            let moving = self.stream(&[r, g, b], Kind::Straight, color);
            let name = match outlined {
                true => "ADBE Text Stroke Color",
                false => "ADBE Text Fill Color",
            };
            animators.push(animator(None, name, moving));
        }
        let [r, g, b] = parts.map(|part| part.at(self.clock.start));
        clamped(Color { r, g, b, a: 1.0 })
    }

    /// How wide the outline of `element` of `id` is, in px of a text whose
    /// lines are `line` px high: a share of `Size`, half of it on each side
    /// of the letters' edge ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    fn thickness(&mut self, id: Id, line: f64, element: usize, animators: &mut Vec<Child>) -> f64 {
        let thick = self.number(id, &format!("Thickness{element}"), THICK);
        let thick = thick.scaled(line / LINE, 0.0);
        if let Some(thick) = thick.still() {
            return thick.max(0.0);
        }
        let px = self.stream(&[&thick], Kind::Numbers, number);
        animators.push(animator(None, "ADBE Text Stroke Width", px));
        0.0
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

/// An animator that does all of `does` to every letter; none for nothing.
fn together(does: Vec<Child>) -> Option<Child> {
    if does.is_empty() {
        return None;
    }
    let parts = vec![
        Group::new("ADBE Text Selectors", Vec::new()).into(),
        Group::new("ADBE Text Animator Properties", does).into(),
    ];
    Some(Group::new("ADBE Text Animator", parts).into())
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
