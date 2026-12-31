//! The shading elements of a text: its letters drawn up to eight times over
//! one another, each time filled or as an outline, in a colour, a place and
//! a softness of their own ([D455]). The first is what a text looks like
//! that states none; an outline, a shadow and a box are kept ready after it.
//!
//! [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md

use super::arithmetic::Sum;
use super::computed::Wants;
use super::effect::{WIDTH, affect, blackness, softened};
use super::fill::{clamped, ends, gradient_of, recolored};
use super::letters::THICK;
use super::place::{Move, Spot};
use super::{Lowering, Picture};
use crate::channel::{Channel, straight};
use crate::layered::{groups, own_text};
use crate::model::{
    BlendMode, Child, Color, Group, Keyframe, Layer, LineJoin, Property, Stream, Value as Kept,
};
use crate::nodes::graph::{Id, Source};
use crate::nodes::model::{Key, Stop, Value};

/// How far, as a share of the way from one gradient to the next, the
/// straight lines between the keys of one that moves may be from its curve.
const STRAIGHT: f64 = 1.0 / 1024.0;
/// How many elements a text has.
const ELEMENTS: usize = 8;
/// The colours of those that state none; the rest are white.
const COLORS: [[f64; 3]; 4] = [[1.0; 3], [1.0, 0.0, 0.0], [0.0; 3], [0.0, 0.0, 1.0]];
/// What the elements are that do not say, by the number of the file.
const SHAPES: [f64; ELEMENTS] = [0.0, 1.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0];
/// The element that is a shadow, how far right and up it is in sizes of the
/// text, and how soft.
const SHADOW: usize = 3;
const ASIDE: [f64; 2] = [0.05, -0.05];
const SOFT: f64 = 5.0;
/// The number of the file for a box around each letter.
const LETTER: f64 = 3.0;
/// The number of the file for an element painted with a gradient.
const GRADIENT: f64 = 2.0;

/// What an element draws of the letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    Fill,
    Outline,
    /// A box behind the letters, filled or only its edge.
    Box {
        edge: bool,
    },
}

/// A shading element that is drawn.
pub(super) struct Element {
    /// Its number, counted from 1, which ends the names of its inputs.
    pub(super) at: usize,
    pub(super) shape: Shape,
    pub(super) join: LineJoin,
    /// It is drawn only where the letters are not.
    pub(super) outside: bool,
    /// How far right and up of the letters it is, in sizes of the text,
    /// where that holds still.
    pub(super) aside: Option<[f64; 2]>,
    /// Where it does not, or counts in widths of the picture.
    moving: Option<[Channel; 2]>,
    /// It is a box around more than one letter, which moves by widths of
    /// the picture instead of sizes of the text.
    wide: bool,
    /// Its alpha.
    pub(super) alpha: Channel,
    /// Its colour is black, which adds nothing where it is see-through.
    black: bool,
    /// It is painted with a gradient that is see-through somewhere.
    pub(super) sheer: bool,
}

impl Element {
    /// Whether what is below the whole text shows through it, while it hides
    /// the elements behind it all the same. A gradient shows both.
    pub(super) fn is_clear(&self) -> bool {
        self.alpha.still() != Some(1.0)
    }

    /// Whether its colours add to what shows through it.
    pub(super) fn adds(&self) -> bool {
        self.sheer || (self.is_clear() && !self.black)
    }
}

impl Lowering<'_> {
    /// The shading elements the text `id` draws, the hindmost first.
    pub(super) fn elements(&mut self, id: Id) -> Vec<Element> {
        let mut elements: Vec<(f64, Element)> = Vec::new();
        for at in 1..=ELEMENTS {
            let named = |name: &str| format!("{name}{at}");
            let first = f64::from(u8::from(at == 1));
            let there = self.fixed(id, &named("Enabled"), first) != 0.0
                && self.unfollowed(id, &named("Opacity"), 1.0).still() != Some(0.0);
            if !there {
                continue;
            }
            let usual = SHAPES.get(at - 1).copied().unwrap_or_default();
            let shape = match self.fixed(id, &named("ElementShape"), usual) {
                0.0 => Shape::Fill,
                1.0 => Shape::Outline,
                2.0 => Shape::Box { edge: false },
                _ => Shape::Box { edge: true },
            };
            let join = match self.fixed(id, &named("JoinStyle"), 1.0) {
                1.0 => LineJoin::Round,
                2.0 => LineJoin::Bevel,
                _ => LineJoin::Miter,
            };
            let usual = if at == SHADOW { ASIDE } else { [0.0; 2] };
            let [x, y] = match self.follows(id, &named("Offset")) {
                true => [0.0; 2].map(Channel::Still),
                false => match self.spot(id, &named("Offset"), usual) {
                    Spot::Sides(x, y) => [x, y],
                    path @ Spot::Path(..) => {
                        let size = self.size(id);
                        self.sides_of(path, size)
                    }
                },
            };
            let wide = matches!(shape, Shape::Box { .. })
                && self.fixed(id, &named("Level"), LETTER) < LETTER;
            let aside = x.still().zip(y.still()).map(|(x, y)| [x, y]);
            let aside = aside.filter(|aside| !wide || *aside == [0.0; 2]);
            let alpha = self.number(id, &named("Alpha"), 1.0);
            let black = self
                .shade(id, at)
                .iter()
                .all(|channel| channel.still() == Some(0.0));
            let sheer =
                self.fixed(id, &named("Type"), 0.0) == GRADIENT && self.sees_through(id, at);
            let element = Element {
                at,
                shape,
                join,
                outside: self.fixed(id, &named("OutsideOnly"), 0.0) != 0.0,
                aside,
                moving: aside.is_none().then_some([x, y]),
                wide,
                alpha,
                black,
                sheer,
            };
            if self.fixed(id, &named("Type"), 0.0) != GRADIENT {
                self.unless(id, &[(&named("Type"), 0.0)]);
            }
            if matches!(shape, Shape::Box { .. }) {
                let turned = ["AngleX", "AngleY"].map(named);
                self.unless(id, &turned.each_ref().map(|name| (name.as_str(), 0.0)));
            }
            let usual = (ELEMENTS + 1 - at) as f64;
            let front = self.fixed(id, &named("PriorityBack"), usual);
            elements.push((front, element));
        }
        self.elements_read(id);
        // Of two as far in front the earlier is.
        elements.sort_by(|(a, one), (b, other)| a.total_cmp(b).then(other.at.cmp(&one.at)));
        elements.into_iter().map(|(_, element)| element).collect()
    }

    /// Marks what the shading elements state as read: what of it is not
    /// drawn is noted by now, and those that are not there draw nothing.
    fn elements_read(&mut self, id: Id) {
        let names: Vec<String> = self
            .graph
            .tool(id)
            .inputs
            .iter()
            .map(|input| input.name.clone())
            .filter(|name| name.ends_with(|last: char| ('1'..='8').contains(&last)))
            .collect();
        self.asked.entry(id).or_default().extend(names);
    }

    /// What only a scene's text has of `element` of `id`, whose size is
    /// `size` px: the corners of an outline, or a box, whose sides are
    /// shares of that size ([D455]). With `full` nothing of a gradient is
    /// see-through.
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    pub(super) fn own_text(
        &mut self,
        id: Id,
        element: &Element,
        size: f64,
        full: bool,
    ) -> Option<Group> {
        let still = |name: &str, value: Kept| Property::new(name, Stream::Static(value)).into();
        let Shape::Box { edge } = element.shape else {
            let mut own: Vec<Child> = Vec::new();
            if element.shape == Shape::Outline {
                own.push(still(
                    own_text::JOIN,
                    Kept::Number(match element.join {
                        LineJoin::Miter => 0.0,
                        LineJoin::Round => 1.0,
                        _ => 2.0,
                    }),
                ));
                // The letters stand in space, lean or are made larger, and
                // the line around what is seen of them is not ([D481]).
                //
                // [D481]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D481-a-stroke-may-be-measured-on-its-canvas.md
                let grows = self.number(id, "Size", 1.0).still().is_none();
                let away = self.stands_in_space(id);
                if away && !grows || !away && self.reshaped(id, element.at) {
                    own.push(still(own_text::SPACE, Kept::Number(2.0)));
                }
            }
            own.extend(self.graded(id, element, full));
            if element.shape == Shape::Outline {
                let wide = self.number(id, &format!("Thickness{}", element.at), THICK);
                let wide = wide.at(self.clock.start).max(0.0) * size;
                own.extend(self.dashed(id, element, wide));
            }
            return (!own.is_empty()).then(|| Group::new(groups::OWN_TEXT, own));
        };
        let named = |name: &str| format!("{name}{}", element.at);
        let around = self.fixed(id, &named("Level"), LETTER).clamp(0.0, 3.0);
        let mut pad = ["ExtendHorizontal", "ExtendVertical"]
            .map(|name| self.fixed(id, &named(name), 0.0) * size);
        let mut round = self.fixed(id, &named("Round"), 0.0).max(0.0) * size;
        let mut wide = self.fixed(id, &named("Thickness"), THICK).max(0.0) * size;
        if edge && element.outside {
            // The outer half of the edge, round at the corners: an edge half
            // as wide about its middle.
            pad = pad.map(|pad| pad + wide / 4.0);
            round += wide / 4.0;
            wide /= 2.0;
        }
        let parts = self.shade(id, element.at);
        if parts.iter().any(|part| part.still().is_none()) {
            self.note(
                id,
                format!("keys on the colour of box {} (its first)", element.at),
            );
        }
        let [r, g, b] = parts.map(|part| part.at(self.clock.start));
        let paint = Kept::Color(clamped(Color { r, g, b, a: 1.0 }));
        let mut children = vec![
            still(own_text::AROUND, Kept::Number(around)),
            still(own_text::PAD, Kept::Vector2(pad)),
            still(own_text::ROUND, Kept::Number(round)),
        ];
        // Sized, then slanted, then turned about its middle.
        let [wider, higher] = ["SizeX", "SizeY"].map(|name| self.unfollowed(id, &named(name), 1.0));
        let [across, up, turn] =
            ["ShearX", "ShearY", "AngleZ"].map(|name| self.unfollowed(id, &named(name), 0.0));
        if [&wider, &higher, &across, &up, &turn]
            .iter()
            .any(|part| part.still().is_none())
        {
            self.note(
                id,
                format!("a box {} that turns or grows (as it starts)", element.at),
            );
        }
        let [wider, higher, across, up, turn] =
            [wider, higher, across, up, turn].map(|part| part.at(self.clock.start));
        if [wider, higher, across, up, turn] != [1.0, 1.0, 0.0, 0.0, 0.0] {
            let (sin, cos) = libm::sincos(-turn.to_radians());
            let turned = |x: f64, y: f64| Kept::Vector2([cos * x - sin * y, sin * x + cos * y]);
            children.push(still(own_text::MATRIX, turned(wider, up * wider)));
            children.push(still(own_text::MATRIX, turned(across * higher, higher)));
        }
        if edge {
            children.push(still(own_text::EDGE, paint));
            children.push(still(own_text::EDGE_WIDTH, Kept::Number(wide)));
            children.extend(self.dashed(id, element, wide));
        } else {
            children.push(still(own_text::FILL, paint));
            children.extend(self.graded(id, element, full));
        }
        Some(Group::new(groups::OWN_TEXT, children))
    }

    /// How round, in px, the corners of the box are that is all the text `id`
    /// draws; `None` where it draws more, a box for each line or letter, or
    /// one that is turned, set aside or only an edge.
    pub(super) fn box_alone(&mut self, id: Id) -> Option<f64> {
        let elements = self.elements(id);
        let [element] = elements.as_slice() else {
            return None;
        };
        let named = |name: &str| format!("{name}{}", element.at);
        let whole = element.shape == Shape::Box { edge: false }
            && !element.outside
            && element.aside == Some([0.0; 2])
            && self.fixed(id, &named("Level"), LETTER) <= 0.0;
        let rests = [
            ("SizeX", 1.0),
            ("SizeY", 1.0),
            ("ShearX", 0.0),
            ("ShearY", 0.0),
        ];
        let plain = rests
            .into_iter()
            .chain([("AngleZ", 0.0)])
            .all(|(name, usual)| self.unfollowed(id, &named(name), usual).still() == Some(usual));
        if !whole || !plain {
            return None;
        }
        let tall = self.number(id, "Size", self.usual_size()).still()?;
        let size = tall * self.size(id)[0];
        Some(self.fixed(id, &named("Round"), 0.0).max(0.0) * size)
    }

    /// How the line of `element` of `id`, `wide` px across, is broken: into
    /// dashes, dots, or both in turn, as far apart as they are long ([D456]).
    ///
    /// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
    fn dashed(&mut self, id: Id, element: &Element, wide: f64) -> Vec<Child> {
        // Its ends are round, so a dot has no length.
        let marks: &[f64] = match self.fixed(id, &format!("LineStyle{}", element.at), 0.0) {
            1.0 => &[2.0],
            2.0 => &[0.0],
            3.0 => &[2.0, 0.0],
            4.0 => &[2.0, 0.0, 0.0],
            _ => &[],
        };
        let lengths = marks.iter().flat_map(|mark| [mark * wide, 2.0 * wide]);
        lengths
            .map(|px| Property::new(own_text::DASH, Stream::Static(Kept::Number(px))).into())
            .collect()
    }

    /// The gradient `element` of `id` paints the letters or the box with, where it has
    /// one: laid over each letter, word or line anew, from its foot up
    /// where nothing turns it; with `full`, see-through nowhere.
    fn graded(&mut self, id: Id, element: &Element, full: bool) -> Vec<Child> {
        let named = |name: &str| format!("{name}{}", element.at);
        if self.fixed(id, &named("Type"), 0.0) != GRADIENT {
            return Vec::new();
        }
        let mut stops = self.stops(id, element.at);
        if full {
            stops = recolored(&stops, |[r, g, b, _]| [r, g, b, 1.0]);
        }
        let level = self.fixed(id, &named("ShadingMappingLevel"), 4.0);
        let boxed = matches!(element.shape, Shape::Box { .. });
        if boxed && level != 2.0 {
            self.note(
                id,
                "a gradient on a box by its letters, words or picture (by its line)",
            );
        }
        let around = match level {
            _ if boxed => 1.0,
            0.0 | 1.0 => {
                self.note(
                    id,
                    "a gradient across a text or the picture (across its lines)",
                );
                0.0
            }
            // Along an outline every letter stands by itself, as a word does.
            3.0 if self.fixed(id, "LayoutType", 0.0) >= 2.0 => 3.0,
            _ => (level - 1.0).clamp(1.0, 3.0),
        };
        let angle = self.fixed(id, &named("ShadingMappingAngle"), 0.0);
        let [size, aspect] = ["ShadingMappingSize", "ShadingMappingAspect"]
            .map(|name| self.fixed(id, &named(name), 1.0));
        let numbers = [
            (own_text::GRADIENT_ANGLE, (-90.0 - angle).rem_euclid(360.0)),
            (own_text::GRADIENT_SCALE, (size * aspect).max(0.0)),
            (own_text::GRADIENT_AROUND, around),
            (
                own_text::GRADIENT_OF,
                match element.shape {
                    Shape::Fill => 0.0,
                    Shape::Outline => 1.0,
                    Shape::Box { .. } => 2.0,
                },
            ),
        ];
        let still = |name: &str, value: Kept| Property::new(name, Stream::Static(value)).into();
        let first = still(
            own_text::GRADIENT,
            Kept::Gradient(Box::new(gradient_of(&stops))),
        );
        let moves = self
            .moving_stops(id, element.at, full)
            .map(|moves| Property::new(own_text::GRADIENT_MOVES, Stream::Animated(moves)).into());
        std::iter::once(first)
            .chain(moves)
            .chain(numbers.map(|(name, n)| still(name, Kept::Number(n))))
            .collect()
    }

    /// The colours of the gradient of element `at` of `id` over time, where
    /// they move: between two keys each colour goes straight from where and
    /// what it is in the one to where and what it is in the other, as far as
    /// the curve of their row says ([D457]). With `full`, see-through
    /// nowhere.
    ///
    /// [D457]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D457-the-rest-of-the-titles-of-a-drp.md
    fn moving_stops(&mut self, id: Id, at: usize, full: bool) -> Option<Vec<Keyframe>> {
        let source = self.read(id, &format!("ShadingGradient{at}"), Wants::Other);
        let Source::Keys(keys) = source else {
            return None;
        };
        let held: Vec<&[Stop]> = keys
            .iter()
            .filter_map(|key| match &key.value {
                Some(Value::Gradient(stops)) if !stops.is_empty() => Some(stops.as_slice()),
                _ => None,
            })
            .collect();
        if held.len() < 2 || held.len() != keys.len() {
            return None;
        }
        // How far along the row of keys each frame is.
        let clock = self.clock;
        let places: Vec<Key> = keys
            .iter()
            .enumerate()
            .map(|(place, key)| Key {
                number: place as f64,
                value: None,
                left: key
                    .left
                    .map(|[frame, way]| [frame, way - key.number + place as f64]),
                right: key
                    .right
                    .map(|[frame, way]| [frame, way - key.number + place as f64]),
                ..key.clone()
            })
            .collect();
        let (row, _) = Channel::of(&places, clock)?;
        let last = held.len() - 1;
        let mut frames = bends(clock.start, clock.end, |frame| row.at(frame));
        frames.extend(keys.iter().map(|key| key.frame));
        frames.retain(|frame| (clock.start..=clock.end).contains(frame));
        frames.sort_by(f64::total_cmp);
        frames.dedup();
        let moves = frames.into_iter().map(|frame| {
            let place = row.at(frame).clamp(0.0, last as f64);
            let from = (place as usize).min(last - 1);
            let mut stops = between(held[from], held[from + 1], place - from as f64);
            if full {
                stops = recolored(&stops, |[r, g, b, _]| [r, g, b, 1.0]);
            }
            let value = Kept::Gradient(Box::new(gradient_of(&stops)));
            straight(clock.seconds(frame), value)
        });
        let moves: Vec<Keyframe> = moves.collect();
        (moves.len() > 1).then_some(moves)
    }

    /// Whether the gradient of element `at` of `id` is see-through anywhere,
    /// at any time.
    fn sees_through(&mut self, id: Id, at: usize) -> bool {
        let clear = |stops: &[Stop]| stops.iter().any(|stop| stop.color[3] < 1.0);
        if let Source::Keys(keys) = self.read(id, &format!("ShadingGradient{at}"), Wants::Other) {
            return keys.iter().any(|key| match &key.value {
                Some(Value::Gradient(stops)) => clear(stops),
                _ => false,
            });
        }
        clear(&self.stops(id, at))
    }

    /// The colours of the gradient of element `at` of `id`.
    fn stops(&mut self, id: Id, at: usize) -> Vec<Stop> {
        match self.read(id, &format!("ShadingGradient{at}"), Wants::Other) {
            Source::Value(Value::Gradient(stops)) if !stops.is_empty() => stops.clone(),
            Source::Nothing => ends(),
            Source::Keys(keys) => match keys.first().and_then(|key| key.value.as_ref()) {
                Some(Value::Gradient(stops)) if !stops.is_empty() => stops.clone(),
                _ => ends(),
            },
            _ => {
                self.note(
                    id,
                    "a gradient on letters that is computed (from black to white)",
                );
                ends()
            }
        }
    }

    /// The colour of element `at` of `id`.
    pub(super) fn shade(&mut self, id: Id, at: usize) -> [Channel; 3] {
        let usual = COLORS.get(at - 1).copied().unwrap_or([1.0; 3]);
        [("Red", 0), ("Green", 1), ("Blue", 2)]
            .map(|(name, part)| self.number(id, &format!("{name}{at}"), usual[part]))
    }

    /// `picture`, the letters of `id` as `element` draws them, as soft as it
    /// is and moved aside as far as it moves. The text is of the size `size`
    /// px.
    pub(super) fn shaded(
        &mut self,
        id: Id,
        mut picture: Picture,
        element: &Element,
        size: f64,
    ) -> Picture {
        let usual = if element.at == SHADOW { SOFT } else { 0.0 };
        let soft = ["SoftnessX", "SoftnessY"]
            .map(|name| self.unfollowed(id, &format!("{name}{}", element.at), usual));
        let both = soft[0] == soft[1];
        let width = picture.size[0];
        let glow = self.unfollowed(id, &format!("SoftnessGlow{}", element.at), 0.0);
        // How much of the letters is soft: all, where nothing else is said.
        let blend = self.unfollowed(id, &format!("SoftnessBlend{}", element.at), 1.0);
        let sharp = blend.scaled(-1.0, 1.0);
        let blurred = soft
            .iter()
            .any(|soft| soft.still().is_none_or(|soft| soft > 0.0));
        let before = (blurred && sharp.still() != Some(0.0)).then(|| {
            let before = self.single(id, picture.clone());
            self.twin(&before)
        });
        for (soft, along) in soft.iter().zip([1.0 + f64::from(u8::from(!both)), 3.0]) {
            if soft.still().is_some_and(|soft| soft <= 0.0) {
                continue;
            }
            picture = self.settled(id, picture);
            let blur = self.blur(&softened(&soft.scaled(1.0 / WIDTH, 0.0), width), along);
            affect(&mut picture, blur);
            if both {
                break;
            }
        }
        if blurred {
            picture = self.glowing(id, picture, &glow, element.at);
        }
        if let Some(before) = before {
            // Where the glow ends the letters as they were show again.
            let name = format!("SoftnessBlend{}", element.at);
            let before = self.faded(id, before, &sharp, &name);
            let stronger = self.single(id, picture);
            let soft = self.faded(id, stronger, &blend, &name);
            picture = self.summed(id, before, soft, Sum::Blended(BlendMode::Add));
        }
        let Some([x, y]) = &element.moving else {
            return picture;
        };
        let to = picture.size;
        let unit = if element.wide { to[0] } else { size };
        let spot = Spot::Sides(x.scaled(unit / to[0], 0.5), y.scaled(unit / to[1], 0.5));
        let picture = self.whole(id, picture, false);
        self.moved(id, picture, &Move::to(spot), to)
    }

    /// `picture`, soft letters of `id`, as strong as `glow` makes them: its
    /// colours and its alpha are divided by what the glow leaves of 1, and
    /// stop at 1 ([D456]).
    ///
    /// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
    fn glowing(&mut self, id: Id, picture: Picture, glow: &Channel, at: usize) -> Picture {
        /// The strongest glow that is still counted.
        const MOST: f64 = 0.99;
        let Some(glow) = glow.still() else {
            self.note(id, "a glow of soft letters that changes (left out)");
            return picture;
        };
        if glow > MOST {
            self.note(id, "a glow of soft letters without an end (almost)");
        }
        let times = 1.0 / (1.0 - glow.clamp(0.0, MOST));
        self.strengthened(id, picture, times, &format!("SoftnessGlow{at}"))
    }

    /// `picture` with its colours and its alpha `times` as strong, 1 or
    /// more, which the input `name` of `id` says; each stops at 1.
    pub(super) fn strengthened(
        &mut self,
        id: Id,
        mut picture: Picture,
        times: f64,
        name: &str,
    ) -> Picture {
        let mut left = times;
        while left > 1.0 {
            // A layer over itself is at most twice as strong.
            let once = left.min(2.0);
            picture = self.single(id, picture);
            let more = self.twin(&picture);
            let more = self.faded(id, more, &Channel::Still(once - 1.0), name);
            picture = self.summed(id, picture, more, Sum::Blended(BlendMode::Add));
            left /= once;
        }
        picture
    }

    /// `picture`, which `element` of `id` draws, as one layer of its opacity.
    pub(super) fn dimmed(&mut self, id: Id, picture: Picture, element: &Element) -> Picture {
        let name = format!("Opacity{}", element.at);
        let opacity = self.unfollowed(id, &name, 1.0);
        let mut picture = self.whole(id, picture, false);
        if opacity.still() != Some(1.0) {
            picture = self.faded(id, picture, &opacity, &name);
            if element.is_clear() {
                picture.single = None;
                picture = self.whole(id, picture, false);
            }
        }
        picture
    }

    /// `picture`, which `element` of `id` alone draws, as see-through as
    /// its alpha says.
    pub(super) fn thin_shade(&mut self, id: Id, picture: Picture, element: &Element) -> Picture {
        let name = format!("Alpha{}", element.at);
        self.thinned(id, picture, &element.alpha, &name, element.black)
    }

    /// `behind`, elements of `id` further back, less where `front`, one
    /// layer, is drawn.
    pub(super) fn hidden_by(&mut self, id: Id, behind: Picture, front: &Picture) -> Picture {
        let matte = self.twin(front);
        // A matte is one layer, and one that hangs from others is not.
        let matte = match matte.layers.len() {
            0 | 1 => matte,
            _ => self.whole(id, matte, true),
        };
        let picture = self.matted_with(id, behind, matte, true);
        self.whole(id, picture, false)
    }

    /// The text `id` whose elements `drawn` are as see-through as they say,
    /// with what their colours add there: `full` is the same text with
    /// nothing see-through.
    pub(super) fn with_added(&mut self, id: Id, drawn: Picture, full: Picture) -> Picture {
        let mut own = self.settled(id, drawn);
        affect(&mut own, blackness());
        self.strong(id, own, full)
    }

    /// `picture`, the outline of the letters of `id`, where the letters are
    /// not.
    pub(super) fn outside(&mut self, id: Id, picture: Picture) -> Picture {
        let mut letters = match picture.layers.first() {
            Some(layer) if picture.layers.len() == 1 && layer.source.is_none() => layer.clone(),
            _ => {
                self.note(id, "`OutsideOnly` of a text in several fonts (all of it)");
                return picture;
            }
        };
        letters.id = self.numbers.next();
        if let Some(blur) = picture
            .layers
            .first()
            .and_then(|layer| self.blurs.get(&layer.id).copied())
        {
            self.blurs.insert(letters.id, blur);
        }
        filled(&mut letters);
        let matte = Picture {
            size: picture.size,
            layers: vec![letters],
            single: None,
        };
        self.matted_with(id, picture, matte, true)
    }
}

/// Fills the letters of `layer` and takes their outline away.
fn filled(layer: &mut Layer) {
    let texts = layer
        .properties
        .children
        .iter_mut()
        .filter_map(|child| match child {
            Child::Group(group) if group.match_name == groups::TEXT => Some(group),
            _ => None,
        });
    for text in texts.flat_map(|group| &mut group.children) {
        let Child::Property(words) = text else {
            continue;
        };
        let values: Vec<&mut Kept> = match &mut words.value {
            Stream::Static(value) => vec![value],
            Stream::Animated(keys) => keys.iter_mut().map(|key| &mut key.value).collect(),
        };
        for value in values {
            if let Kept::Text(document) = value {
                for run in &mut document.characters {
                    run.style.stroke = None;
                    run.style.fill = Some(Color {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: 1.0,
                    });
                }
            }
        }
    }
}

/// The frames from `start` to `end` between which straight lines come within
/// [`STRAIGHT`] of `value`, as few as one pass over them finds.
fn bends(start: f64, end: f64, value: impl Fn(f64) -> f64) -> Vec<f64> {
    let mut kept = vec![start];
    let (mut from, mut before) = ((start, value(start)), start);
    let mut ways = (f64::NEG_INFINITY, f64::INFINITY);
    let count = (end - start).max(0.0).ceil() as usize;
    for frame in (1..=count).map(|i| start + i as f64) {
        let at = value(frame);
        let way = |from: (f64, f64), off: f64| (at + off - from.1) / (frame - from.0);
        let here = way(from, 0.0);
        if here < ways.0 || here > ways.1 {
            // No line from there passes near all of them: one starts at the
            // frame before.
            kept.push(before);
            from = (before, value(before));
            ways = (f64::NEG_INFINITY, f64::INFINITY);
        }
        ways = (
            ways.0.max(way(from, -STRAIGHT)),
            ways.1.min(way(from, STRAIGHT)),
        );
        before = frame;
    }
    kept.push(before);
    kept
}

/// The colours a `share` of the way from those of `from` to those of `to`,
/// each on its own; the nearer ones where there are not as many.
fn between(from: &[Stop], to: &[Stop], share: f64) -> Vec<Stop> {
    if from.len() != to.len() {
        return match share < 0.5 {
            true => from.to_vec(),
            false => to.to_vec(),
        };
    }
    let mix = |a: f64, b: f64| a + (b - a) * share;
    let pairs = from.iter().zip(to);
    let mixed = pairs.map(|(a, b)| Stop {
        offset: mix(a.offset, b.offset),
        color: std::array::from_fn(|i| mix(a.color[i], b.color[i])),
    });
    mixed.collect()
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/shades.rs"]
mod tests;
