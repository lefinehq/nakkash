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
use crate::channel::{Channel, Kind, straight};
use crate::layered::own_text;
use crate::model::{Child, Color, Group, Interpolation, Property, Stream, Value as Kept};
use crate::nodes::graph::Id;

/// How wide an outline is that states nothing, as a share of the text's size.
pub(super) const THICK: f64 = 0.02;

/// What a share of a text may be off by its rounding, in letters.
const HAIR: f64 = 1e-6;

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
    /// Where they stand about, from the middle of their foot, in widths of
    /// the picture.
    pivot: Option<String>,
}

impl Names {
    /// Those of what stands as one: each `Character`, `Word` or `Line`.
    fn of(part: &str) -> Names {
        Names {
            size: ["X", "Y"].map(|axis| format!("{part}Size{axis}")),
            shear: ["X", "Y"].map(|axis| format!("{part}Shear{axis}")),
            angle: ["X", "Y", "Z"].map(|axis| format!("{part}Angle{axis}")),
            pivot: Some(format!("{part}Pivot")),
        }
    }

    /// Those of a letter as the shading element `element` has it.
    fn by(element: usize) -> Names {
        Names {
            size: ["X", "Y"].map(|axis| format!("Size{axis}{element}")),
            shear: ["X", "Y"].map(|axis| format!("Shear{axis}{element}")),
            angle: ["X", "Y", "Z"].map(|axis| format!("Angle{axis}{element}")),
            pivot: None,
        }
    }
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
    /// shading element `element` has them, `outlined` or filled. It says
    /// `texts`, each from its frame on.
    pub(super) fn letters(
        &mut self,
        id: Id,
        line: f64,
        element: usize,
        outlined: bool,
        texts: &[(f64, String)],
    ) -> Letters {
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
                animators.push(animator(Vec::new(), "ADBE Text Tracking Amount", px));
                0.0
            }
        };
        let paint = self.paint_of(id, element, outlined, &mut animators);
        let thick = match outlined {
            true => self.thickness(id, line, element, &mut animators),
            false => 0.0,
        };
        // An element stands about each letter's foot, and then the letter.
        let (own, all) = (Names::by(element), Names::of("Character"));
        for names in [&own, &all] {
            let stands = self.stands(id, names, &middle);
            animators.extend(together(stands));
        }
        // Then its word stands about the middle of its own foot, and then
        // its line: the space after their last letter is not of them.
        for (part, code) in [("Word", 1.0), ("Line", 2.0)] {
            let mut stands = self.stands(id, &Names::of(part), &middle);
            if !stands.is_empty() {
                let about = Stream::Static(Kept::Number(code));
                stands.push(Property::new(own_text::ABOUT, about).into());
            }
            animators.extend(together(stands));
        }
        let size = line / LINE;
        for follower in self.followers(id) {
            let mut all_of_it = self.stands(follower, &all, &middle);
            all_of_it.extend(self.stands(follower, &own, &middle));
            all_of_it.extend(self.followed(follower, element, outlined, size));
            if let Some(turns) = self.turns(follower) {
                all_of_it.extend(turns);
            }
            animators.extend(together(all_of_it));
        }
        self.written(id, texts, &mut animators);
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

    /// Whether the letters of the shading element `element` of `id` lean or
    /// have a size of their own, each by itself, with its word or its line.
    pub(super) fn reshaped(&mut self, id: Id, element: usize) -> bool {
        let stands = ["Character", "Word", "Line"].map(Names::of);
        let all = std::iter::once(Names::by(element)).chain(stands);
        let ways: Vec<(String, f64)> = all
            .flat_map(|names| {
                let sizes = names.size.map(|name| (name, 1.0));
                names.shear.map(|name| (name, 0.0)).into_iter().chain(sizes)
            })
            .collect();
        ways.iter()
            .any(|(name, usual)| self.unfollowed(id, name, *usual).still() != Some(*usual))
    }

    /// `aside`, right and down, as far as a shading element of the text `id`
    /// is from the letters: it leans and turns by itself, is moved, and then
    /// leans and turns with its letter, its word and its line, so it moves
    /// the way these stand ([D482]).
    ///
    /// [D482]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D482-an-element-moves-aside-the-way-its-letters-stand.md
    pub(super) fn standing(&mut self, id: Id, aside: [f64; 2]) -> [Channel; 2] {
        let stands = ["Character", "Word", "Line"].map(Names::of);
        let mut ways = Vec::new();
        for names in &stands {
            let [across, up] = &names.shear;
            let way = [across, up, &names.angle[2]].map(|name| self.unfollowed(id, name, 0.0));
            if way.iter().any(|part| part.still() != Some(0.0)) {
                ways.push(way);
            }
        }
        let still = ways.iter().flatten().all(|part| part.still().is_some());
        let moved = |frame: f64| {
            let [mut x, mut y] = aside;
            for [across, up, turn] in &ways {
                let (across, up) = (across.at(frame), up.at(frame));
                (x, y) = (x + across * y, y + up * x);
                let (sin, cos) = libm::sincos(turn.at(frame).to_radians());
                (x, y) = (cos * x + sin * y, cos * y - sin * x);
            }
            [x, y]
        };
        if still || aside == [0.0; 2] {
            return moved(self.clock.start).map(Channel::Still);
        }
        let close = super::computed::CLOSE;
        [0, 1].map(|side| Channel::each_frame(self.clock, close, |frame| moved(frame)[side]))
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
        // The file turns the other way about the first and the last.
        let turns = [
            "ADBE Text Rotation X",
            "ADBE Text Rotation Y",
            "ADBE Text Rotation",
        ];
        let mut at = 0;
        let angles = names.angle.each_ref().map(|name| {
            let way = [-1.0, 1.0, -1.0][at];
            at += 1;
            self.unfollowed(id, name, 0.0).scaled(way, 0.0)
        });
        for (name, turn) in turns.into_iter().zip(self.stood(&angles)) {
            if let Some(turn) = turn {
                found.push(Property::new(name, turn).into());
            }
        }
        let [across, down] = match &names.pivot {
            Some(name) if !found.is_empty() => self.pivot(id, name, middle),
            _ => [middle.clone(), Channel::Still(0.0)],
        };
        let moved = [&across, &down]
            .iter()
            .any(|side| side.still() != Some(0.0));
        if !found.is_empty() && moved {
            let still = Channel::Still(0.0);
            let anchor = self.stream(&[&across, &down, &still], Kind::Numbers, vector);
            found.push(Property::new("ADBE Text Anchor Point 3D", anchor).into());
        }
        found
    }

    /// Where the letters of `id` stand about, right of and below the middle
    /// of their room's foot, in px: `middle` right of it, and what the input
    /// `name` says, both sides of which are widths of the picture ([D457]).
    ///
    /// [D457]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D457-the-rest-of-the-titles-of-a-drp.md
    fn pivot(&mut self, id: Id, name: &str, middle: &Channel) -> [Channel; 2] {
        if self.follows(id, name) || self.graph.input(id, name).is_none() {
            return [middle.clone(), Channel::Still(0.0)];
        }
        let size = self.size(id);
        let spot = self.spot(id, name, [0.0; 2]);
        let [x, y] = self.sides_of(spot, size);
        let x = match (middle.still(), x.still()) {
            (Some(middle), _) => x.scaled(size[0], middle),
            (None, Some(x)) => middle.scaled(1.0, x * size[0]),
            (None, None) => Channel::each_frame(self.clock, super::computed::CLOSE, |frame| {
                middle.at(frame) + x.at(frame) * size[0]
            }),
        };
        [x, y.scaled(-size[0], 0.0)]
    }

    /// What the follower `id` does to the letters drawn as the element
    /// `element` beside standing them: where they are, how opaque and how
    /// soft, and their colour. The text is of the size `size` px.
    fn followed(&mut self, id: Id, element: usize, outlined: bool, size: f64) -> Vec<Child> {
        let named = |name: &str| format!("{name}{element}");
        // None of these changes the turns the letters take.
        self.seen(id, &["LastCharacter", "RandomSeed", "ThisValue"]);
        let mut found = Vec::new();
        let [x, y] = match self.spot(id, &named("Offset"), [0.0; 2]) {
            Spot::Sides(x, y) => [x, y],
            path @ Spot::Path(..) => {
                let size = self.size(id);
                self.sides_of(path, size)
            }
        };
        let depth = self.number(id, &named("OffsetZ"), 0.0);
        if [&x, &y, &depth]
            .iter()
            .any(|side| side.still() != Some(0.0))
        {
            let sides = [
                x.scaled(size, 0.0),
                y.scaled(-size, 0.0),
                depth.scaled(size, 0.0),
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

    /// The turns the letters take at what the follower `id` does: each comes
    /// `Delay` frames after the one before.
    fn turns(&mut self, id: Id) -> Option<[Child; 2]> {
        let delay = self.number(id, "Delay", 0.0);
        let order = self.fixed(id, "Order", 0.0);
        self.seen(id, &FOLLOWER_PANEL);
        if delay.still().is_some_and(|delay| delay <= 0.0) {
            return None;
        }
        let delay = self.stream(&[&delay], Kind::Numbers, number);
        Some([
            Property::new(own_text::STAGGER, delay).into(),
            Property::new(own_text::TURNS, Stream::Static(Kept::Number(order))).into(),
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
            animators.push(animator(Vec::new(), name, moving));
        }
        let [r, g, b] = parts.map(|part| part.at(self.clock.start));
        // In a scene only the front of the letters is as see-through.
        let a = match self.unit {
            Some(_) => self.fixed(id, &format!("Alpha{element}"), 1.0),
            None => 1.0,
        };
        clamped(Color { r, g, b, a })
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
        animators.push(animator(Vec::new(), "ADBE Text Stroke Width", px));
        0.0
    }

    /// Hides the letters of `id` that are not written: those before its
    /// `Start` and after its `End`, shares of all of them. A letter is there
    /// or not, never faint: it comes as soon as any of it is written, and
    /// goes as soon as any of it is passed ([D473]).
    ///
    /// [D473]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D473-a-letter-is-written-whole.md
    fn written(&mut self, id: Id, texts: &[(f64, String)], animators: &mut Vec<Child>) {
        let [start, end] = [("Start", 0.0), ("End", 1.0)].map(|(name, usual)| {
            let share = self.number(id, name, usual);
            (share.still() != Some(usual)).then_some(share)
        });
        if start.is_none() && end.is_none() {
            return;
        }
        // A range without a smooth side chooses the letters whose middle is
        // in it, so it is half a letter further on.
        let half = self.half_a_letter(texts);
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
            let range = vec![
                Property::new(side, share),
                Property::new("ADBE Text Percent Offset", half.clone()),
                Property::new(
                    "ADBE Text Selector Smoothness",
                    Stream::Static(Kept::Number(0.0)),
                ),
            ];
            animators.push(animator(range, "ADBE Text Opacity", hidden));
        }
    }

    /// Half a letter of `texts` in percent of all of their letters, each from
    /// its frame on. It is a hair less, so that a share that ends right
    /// between two letters does so whatever its rounding.
    fn half_a_letter(&self, texts: &[(f64, String)]) -> Stream {
        let half = |text: &str| {
            let letters = text.chars().filter(|c| !matches!(c, '\r' | '\n'));
            number(&[(0.5 - HAIR) / letters.count().max(1) as f64 * 100.0])
        };
        match texts {
            [(_, text)] => Stream::Static(half(text)),
            keys => Stream::Animated(
                keys.iter()
                    .map(|(frame, text)| {
                        let mut key = straight(self.clock.seconds(*frame), half(text));
                        key.out_interpolation = Interpolation::Hold;
                        key
                    })
                    .collect(),
            ),
        }
    }

    /// How the text `id`, `tall` times as large as it is set, stands: its
    /// size and its angles about its centre.
    pub(super) fn turned_text(&mut self, id: Id, tall: &Channel) -> Vec<Child> {
        let mut children = Vec::new();
        if tall.still() != Some(1.0) {
            let scale = self.stream(&[tall, tall, &Channel::Still(1.0)], Kind::Numbers, vector);
            children.push(Property::new("ADBE Scale", scale).into());
        }
        children.extend(self.in_space(id));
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
/// range that `range` states, or of all of them where it states none.
pub(super) fn animator(range: Vec<Property>, match_name: &str, value: Stream) -> Child {
    let range = (!range.is_empty()).then(|| {
        let range = range.into_iter().map(Child::from).collect();
        Group::new("ADBE Text Selector", range).into()
    });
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
