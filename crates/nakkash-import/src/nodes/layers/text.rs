//! Texts, which stay text: their words, font and colour, and where their
//! lines stand about their centre. What of their letters moves is done by
//! animators ([`letters`](super::letters)).
//!
//! The file states the height of a line in widths of the picture, times
//! 1.25 ([D388]): the font's ascent and descent together fill it, so how
//! large its letters are is known with the font, once the import has it
//! ([`TextSize::Line`](crate::format::TextSize::Line)).
//!
//! [D388]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D388-a-text-of-a-composition-of-nodes-is-sized-by-its-line.md

use super::computed::{Computed, Wants};
use super::fill::clamped;
use super::letters::animator;
use super::mask::atom;
use super::motion::moves;
use super::place::{Move, Spot, vector};
use super::shades::{Element, Shape};
use super::shape::TEXT;
use super::{Lowering, Picture, Single, transform_of};
use crate::channel::{Channel, Clock, Kind, straight};
use crate::layered::groups;
use crate::model::{
    CharacterStyle, Child, Color, Group, Interpolation, Justification, LayerKind, ParagraphStyle,
    Path, Property, Run, Span, Stream, TextDocument, TextFrame, Value as Kept, Vertex,
};
use crate::nodes::graph::{Id, Source};
use crate::nodes::model::Value;
use crate::nodes::texts::OF_SEVERAL;

/// The size of a text that states none, in widths of the picture.
const SIZE: f64 = 0.08;
/// The font of a text that states none.
const FONT: [&str; 2] = ["Open Sans", "Bold"];
/// How high a line is, in widths of the picture times the text's size.
pub(super) const LINE: f64 = 0.8;
/// The most modifiers a text's words are followed through.
const MAX_MODIFIERS: usize = 16;
/// The sides of the frame of a text that states none, in shares of the
/// picture's.
const FRAME: f64 = 0.5;
/// How far off a size read at each frame may be, in px.
const CLOSE: f64 = 0.01;
/// The modifier that moves the letters of a text one after another.
const FOLLOWER: &str = "StyledTextFollower";
/// The group of a text's animators.
const ANIMATORS: &str = "ADBE Text Animators";

/// The inputs that only say which part of its panel is open.
const PANEL: [&str; 21] = [
    "AdvancedFontControls",
    "Alignment",
    "CharacterSpacingClone",
    "HorizontalJustification",
    "HorizontalJustificationNew",
    "LayoutRotation",
    "LineSpacingClone",
    "ManualFontKerningPlacement",
    "Position1",
    "Rotation1",
    "Select",
    "SelectElement",
    "SelectTransform",
    "Shear1",
    "Size1",
    "TransformRotation",
    "TransformShear",
    "TransformSize",
    "VAlignment",
    "VerticalJustification",
    "VerticalJustificationNew",
];

/// How the lines of a text spread, in px, from how they are set.
struct Spread {
    /// How much further each is from the one before.
    apart: Channel,
    /// How far down all of them go, so that they hang by what they do.
    down: Channel,
}

/// How a text is set, whatever its elements draw of it.
struct Setting {
    /// The name of its tool.
    name: String,
    /// The size of the picture.
    size: [f64; 2],
    /// The height of its lines as they are set, in px.
    base: f64,
    /// How far the foot of its first line is above what it is placed by.
    anchor: f64,
    /// How much further apart its lines are than they are set, in px, where
    /// that changes.
    spread: Option<Spread>,
    /// By how much of its height it hangs, and whether by all of it.
    hung: f64,
    whole: bool,
    /// How far what it hangs by moves its letters down, in px as if the
    /// height it hangs by were that of a line, where that changes.
    hangs: Option<Channel>,
    /// Whether it is set around a circle.
    round: bool,
    /// How much of its lines is left of where `justification` starts them.
    aside: f64,
    justification: Justification,
    style: CharacterStyle,
    /// Its words, each with the frame they start at.
    texts: Vec<(f64, String)>,
    /// Its fonts, each with the time it is there.
    sets: Vec<(Span, String)>,
    /// What moves it.
    placed: Vec<Child>,
    /// The outline it is set along, about its centre in px, where it is.
    along: Option<Property>,
    /// How far from the ends of that its lines end, in px.
    margins: [f64; 2],
}

impl Setting {
    /// `text` in `font`, as `style` says.
    fn document(&self, text: &str, font: &str, style: &CharacterStyle) -> Kept {
        Kept::Text(Box::new(TextDocument {
            text: text.to_owned(),
            paragraphs: vec![Run {
                range: 0..text.len(),
                style: ParagraphStyle::plain(self.justification),
            }],
            characters: vec![Run {
                range: 0..text.len(),
                style: CharacterStyle {
                    font: font.to_owned(),
                    ..style.clone()
                },
            }],
            frame: TextFrame::Hung {
                by: self.hung,
                whole: self.whole,
                moves: self.hangs.is_some(),
                round: self.round,
                aside: self.aside,
            },
            lines: Vec::new(),
        }))
    }

    /// Its words over time.
    fn words(&self, clock: Clock, font: &str, style: &CharacterStyle) -> Stream {
        match self.texts.as_slice() {
            [(_, text)] => Stream::Static(self.document(text, font, style)),
            keys => Stream::Animated(
                keys.iter()
                    .map(|(frame, text)| {
                        let words = self.document(text, font, style);
                        let mut key = straight(clock.seconds(*frame), words);
                        key.out_interpolation = Interpolation::Hold;
                        key
                    })
                    .collect(),
            ),
        }
    }
}

impl Lowering<'_> {
    /// The text `id` draws, over the colour behind it where it has one.
    pub(super) fn words(&mut self, id: Id) -> Option<Picture> {
        let words = self.lettered(id);
        let there = self.number(id, "Alpha", 0.0);
        let parts = ["Red", "Green", "Blue"].map(|name| self.number(id, name, 0.0));
        if there.still() == Some(0.0) {
            return words;
        }
        if parts.iter().any(|part| part.still().is_none()) {
            self.note(id, "keys on the colour behind a text (its first)");
        }
        let [r, g, b] = parts.map(|part| part.at(self.clock.start));
        let size = self.size(id);
        let span = self.drawn_span(id);
        let ground = self.plain(id, size, clamped(Color { r, g, b, a: 1.0 }), span);
        let ground = self.faded(id, ground, &there, "Alpha");
        Some(match words {
            Some(words) => stacked(size, vec![ground, words]),
            None => ground,
        })
    }

    /// The size of a text that states none: a unit in a scene.
    pub(super) fn usual_size(&self) -> f64 {
        if self.unit.is_some() { 1.0 } else { SIZE }
    }

    /// The words of the text `id`.
    fn lettered(&mut self, id: Id) -> Option<Picture> {
        let size = self.size(id);
        let span = self.drawn_span(id);
        self.seen(id, &PANEL);
        let elements = self.elements(id);
        let texts = self.texts(id);
        if texts.iter().all(|(_, text)| text.trim().is_empty()) {
            self.note(id, "a text without words (left out)");
            self.asked.remove(&id);
            return None;
        }
        let tall = self.number(id, "Size", self.usual_size());
        let tall = tall.scaled(size[0] * LINE, 0.0);
        // Letters are set once, as large as they start, and scaled.
        let base = tall
            .still()
            .or(tall
                .keys()
                .map(|(_, value)| value)
                .find(|value| *value > 0.0))
            .filter(|tall| *tall > 0.0)
            .unwrap_or(1.0);
        // Lines are set as far apart as they start, and spread from there.
        let apart = self.number(id, "LineSpacing", 1.0);
        let spacing = apart.at(self.clock.start);
        let fonts = self.fonts(id);
        let across = self.fixed(id, "HorizontalLeftCenterRight", 0.0);
        let hangs = self.number(id, "VerticalTopCenterBottom", 0.0);
        let (up, moves) = (hangs.at(self.clock.start), hangs.still().is_none());
        let hangs = |frame: f64| (1.0 - hangs.at(frame).clamp(-1.0, 1.0)) / 2.0;
        let hung = hangs(self.clock.start);
        let (justification, aligned) = match across {
            side if side < -0.5 => (Justification::Left, -1.0),
            side if side > 0.5 => (Justification::Right, 1.0),
            _ => (Justification::Center, 0.0),
        };
        let aside = (across.clamp(-1.0, 1.0) - aligned) / 2.0;
        let style = CharacterStyle {
            auto_leading: false,
            leading: base * spacing,
            ..CharacterStyle::plain("", base)
        };
        let lines = texts
            .iter()
            .map(|(_, text)| text.split('\n').count())
            .max()
            .unwrap_or(1);
        if lines > 1 && !self.followers(id).is_empty() {
            self.note(
                id,
                "letters that take turns over several lines (each line a turn early)",
            );
        }
        // A text is set in one font, so one that changes it is as many.
        let sets: Vec<(Span, String)> = (0..fonts.len())
            .map(|i| {
                let at = |i: usize| fonts.get(i).map(|(frame, _)| self.clock.seconds(*frame));
                let start = at(i).filter(|_| i > 0).unwrap_or(span.start);
                let set = Span {
                    start: start.clamp(span.start, span.end),
                    end: at(i + 1).map_or(span.end, |end| end.clamp(span.start, span.end)),
                };
                (set, fonts[i].1.clone())
            })
            .filter(|(set, _)| fonts.len() == 1 || set.end > set.start)
            .collect();
        // Down from the first line's foot: a text that hangs from its bottom
        // stands on its last line's. The rest is as its font says.
        let between = (lines - 1) as f64 * base;
        let above = between * (1.0 - hung);
        let anchor = above * spacing;
        let spread = (lines > 1 && (moves || apart.still().is_none())).then(|| Spread {
            apart: apart.scaled(base, -spacing * base),
            down: match moves {
                true => Channel::each_frame(self.clock, CLOSE, |frame| {
                    anchor - between * (1.0 - hangs(frame)) * apart.at(frame)
                }),
                false => apart.scaled(-above, spacing * above),
            },
        });
        let hangs = moves
            .then(|| Channel::each_frame(self.clock, CLOSE, |frame| (hangs(frame) - hung) * base));
        let spot = if self.graph.tool(id).kind == TEXT {
            // One among shapes stands as they do, off the middle and by
            // widths both ways.
            match self.spot(id, "Center", [0.0, 0.0]) {
                Spot::Sides(x, y) => {
                    Spot::Sides(x.scaled(1.0, 0.5), y.scaled(size[0] / size[1], 0.5))
                }
                Spot::Path(..) => {
                    self.note(id, "a path on `Center` (it stays in the middle)");
                    Spot::middle()
                }
            }
        } else {
            self.spot(id, "Center", [0.5, 0.5])
        };
        let spot = self.framed(id, spot, [across, up]);
        let high = lines as f64 * base * spacing;
        let by = Move::to(self.scrolled(id, spot, high));
        // The whole layout may be scaled once more, about its centre.
        let layout = self.number(id, "LayoutSize", 1.0);
        let tall = match (tall.still(), layout.still()) {
            (_, Some(layout)) => tall.scaled(layout, 0.0),
            (Some(tall), None) => layout.scaled(tall, 0.0),
            (None, None) => {
                Channel::each_frame(self.clock, CLOSE, |frame| tall.at(frame) * layout.at(frame))
            }
        };
        let along = self.set_along(id, size);
        let margins = self.margins(id, along.as_ref(), across);
        let mut placed = self.positions(id, &by, size);
        placed.extend(self.turned_text(id, &tall.scaled(1.0 / base, 0.0)));
        let setting = Setting {
            name: self.graph.tool(id).name.clone(),
            size,
            base,
            anchor,
            spread,
            hung,
            hangs,
            whole: self.fixed(id, "LayoutType", 0.0) == 1.0
                && self.fixed(id, OF_SEVERAL, 0.0) != 0.0,
            round: self.fixed(id, "LayoutType", 0.0) == 2.0,
            aside,
            justification,
            style,
            texts,
            sets,
            placed,
            along,
            margins,
        };
        // In a scene each stands by itself, the solid of it with it.
        if self.unit.is_some() {
            let parts = elements.iter().flat_map(|element| {
                let name = format!("Opacity{}", element.at);
                let opacity = self.unfollowed(id, &name, 1.0);
                let picture = self.element(id, &setting, element, false);
                self.faded(id, picture, &opacity, &name).layers
            });
            return Some(Picture {
                size,
                layers: parts.collect(),
                single: None,
            });
        }
        // Colours that keep their strength where they are see-through are
        // added to what shows there: the text is drawn once more for it, as
        // if nothing were see-through.
        let several = elements.len() > 1;
        let adds = self.masking != Some(id)
            && elements
                .iter()
                .any(|element| element.adds() && (several || element.sheer));
        if let ([element], false) = (elements.as_slice(), adds) {
            let picture = self.element(id, &setting, element, false);
            self.keep_place(id, &picture);
            let picture = self.masked_by(id, picture);
            let picture = self.dimmed(id, picture, element);
            return Some(self.thin_shade(id, picture, element));
        }
        let full = adds.then(|| self.together(id, &setting, &elements, true));
        let drawn = self.together(id, &setting, &elements, false);
        match full {
            Some(full) => Some(self.with_added(id, drawn, full)),
            None => Some(drawn),
        }
    }

    /// Keeps how the one layer of `picture`, the text `id`, lies in it, for
    /// expressions that read how large it is; where it moves they cannot.
    fn keep_place(&mut self, id: Id, picture: &Picture) {
        let [layer] = picture.layers.as_slice() else {
            return;
        };
        if layer.kind != LayerKind::Text || moves(layer) {
            return;
        }
        let side = |name: &str, usual: [f64; 2]| {
            let mut all = layer.properties.properties();
            let found = all.find(|property| property.match_name == name);
            let value = found.map(|property| property.value.value_at(0.0));
            let numbers = value.as_ref().and_then(Kept::numbers);
            numbers.map_or(usual, |n| [n[0], n[1]])
        };
        let scale = side("ADBE Scale", [1.0; 2]);
        let (place, anchor) = (
            side("ADBE Position", [0.0; 2]),
            side("ADBE Anchor Point", [0.0; 2]),
        );
        let from = std::array::from_fn(|axis| place[axis] - anchor[axis] * scale[axis]);
        self.lettered.insert(id, (layer.id, from, scale));
    }

    /// The `elements` of the text `id` over one another; with `full`, only
    /// their colours, as strong as if none were see-through.
    fn together(&mut self, id: Id, setting: &Setting, elements: &[Element], full: bool) -> Picture {
        let mut drawn: Vec<Picture> = Vec::with_capacity(elements.len());
        for element in elements {
            let picture = self.element(id, setting, element, false);
            let mut picture = self.dimmed(id, picture, element);
            if full && element.sheer {
                // What is behind a gradient shows where it is see-through.
                let colors = self.element(id, setting, element, true);
                let colors = self.dimmed(id, colors, element);
                picture = self.with_added(id, picture, colors);
            } else if !full && element.is_clear() {
                if !drawn.is_empty() {
                    let behind = stacked(setting.size, std::mem::take(&mut drawn));
                    drawn.push(self.hidden_by(id, behind, &picture));
                }
                let name = format!("Alpha{}", element.at);
                picture = self.faded(id, picture, &element.alpha, &name);
            }
            drawn.push(picture);
        }
        let picture = stacked(setting.size, drawn);
        self.masked_by(id, picture)
    }

    /// What `element` of the text `id` draws, as soft and as far aside as it
    /// is; with `full`, with nothing of its gradient see-through.
    ///
    /// [D457]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D457-the-rest-of-the-titles-of-a-drp.md
    fn element(&mut self, id: Id, setting: &Setting, element: &Element, full: bool) -> Picture {
        let (size, base) = (setting.size, setting.base);
        let outlined = element.shape == Shape::Outline;
        let letters = self.letters(id, base, element.at, outlined, &setting.texts);
        let mut style = CharacterStyle {
            tracking: letters.apart,
            ..setting.style.clone()
        };
        let boxed = matches!(element.shape, Shape::Box { .. });
        if outlined {
            style.stroke = Some(letters.paint);
            style.stroke_width = letters.thick;
            style.line_join = element.join;
        }
        style.fill = (element.shape == Shape::Fill).then_some(letters.paint);
        let own = self.own_text(id, element, base / LINE, full);
        let deep = self.is_deep(id, element.at);
        let nearer = self.fixed(id, &format!("OffsetZ{}", element.at), 0.0) * base / LINE;
        // What moves the letters aside is in px of the text as it is set, so
        // it grows with it. Letters along an outline are each moved the way
        // they face there ([D457]).
        let [right, up] = element.aside.unwrap_or_default();
        let aside = [right * base / LINE, -up * base / LINE];
        let turns = setting.along.is_some() && !boxed && aside != [0.0; 2];
        let aside = match boxed {
            true => aside.map(Channel::Still),
            false => self.standing(id, aside),
        };
        let turned = turns.then(|| {
            let by = [&aside[0], &aside[1], &Channel::Still(0.0)];
            self.stream(&by, Kind::Numbers, vector)
        });
        let aside = match turns {
            true => [0.0; 2].map(Channel::Still),
            false => aside,
        };
        let mut layers = Vec::with_capacity(setting.sets.len());
        for (set, font) in &setting.sets {
            let mut layer = self.layer(&setting.name, LayerKind::Text, *set);
            let words = setting.words(self.clock, font, &style);
            let words = self.driven(id, "StyledText", "ADBE Text Document", words);
            let mut text = Group::new(groups::TEXT, vec![words]);
            text.children.extend(own.clone().map(Child::from));
            let spread = setting.spread.iter().flat_map(|spread| {
                [
                    ("ADBE Text Line Spacing", &spread.apart),
                    ("ADBE Text Position 3D", &spread.down),
                ]
            });
            // Last, where the import looks for it once it has the font.
            let hangs = setting.hangs.iter();
            let hangs = hangs.map(|down| ("ADBE Text Position 3D", down));
            let ways: Vec<Child> = spread
                .chain(hangs)
                .map(|(name, down)| {
                    let way = [&Channel::Still(0.0), down];
                    animator(Vec::new(), name, self.stream(&way, Kind::Numbers, vector))
                })
                .collect();
            let own = letters.animators.iter().filter(|_| !boxed).cloned();
            let turned = turned
                .clone()
                .map(|by| animator(Vec::new(), "ADBE Text Position 3D", by));
            let animators: Vec<Child> = own.chain(turned).chain(ways).collect();
            if !animators.is_empty() {
                let animators = Group::new(ANIMATORS, animators);
                text.children.push(animators.into());
            }
            if let Some(outline) = &setting.along {
                // A mask that cuts nothing.
                let line = atom(0, 0, false, outline.clone());
                let which = Stream::Static(Kept::Mask(1));
                let which = Property::new("ADBE Text Path", which);
                let mut options = vec![which.into()];
                for (name, margin) in ["ADBE Text First Margin", "ADBE Text Last Margin"]
                    .into_iter()
                    .zip(setting.margins)
                {
                    let margin = Stream::Static(Kept::Number(margin));
                    options.push(Property::new(name, margin).into());
                }
                let options = Group::new("ADBE Text Path Options", options);
                text.children.push(options.into());
                let masks = Group::new(groups::MASKS, vec![line.into()]);
                layer.properties.children.push(masks.into());
            }
            layer.properties.children.push(text.into());
            let rests = [
                &aside[0].scaled(-1.0, 0.0),
                &aside[1].scaled(-1.0, setting.anchor),
                &Channel::Still(-nearer),
            ];
            let rests = self.stream(&rests, Kind::Numbers, vector);
            let children = &mut transform_of(&mut layer).children;
            *children = vec![Property::new("ADBE Anchor Point", rests).into()];
            children.extend(setting.placed.iter().cloned());
            layers.push(layer);
        }
        let single = (layers.len() == 1).then_some(Single {
            origin: [0.0; 2],
            unit: None,
            free: false,
        });
        let mut picture = Picture {
            size,
            layers,
            single,
        };
        if let Some(blur) = self.shutter(id)
            && picture.layers.iter().any(moves)
        {
            self.blur_motion(&mut picture.layers, blur);
        }
        let mut outside = element.outside && !boxed;
        if deep {
            // What is cut away turns with the letters.
            if outside && picture.layers.len() == 1 {
                picture = self.outside(id, picture);
                outside = false;
            }
            picture = self.before_eye(id, picture);
        }
        let mut picture = self.whole(id, picture, false);
        if outside {
            picture = self.outside(id, picture);
        }
        self.shaded(id, picture, element, base / LINE)
    }

    /// `spot`, the centre of the text `id`, moved to the side of its frame
    /// its lines start at, where it is laid out in one: `across` and `up`
    /// say which, from -1 to 1.
    fn framed<'s>(&mut self, id: Id, spot: Spot<'s>, [across, up]: [f64; 2]) -> Spot<'s> {
        if self.fixed(id, "LayoutType", 0.0) != 1.0 {
            return spot;
        }
        let sides = [("LayoutWidth", across), ("LayoutHeight", up)];
        let guessed = sides
            .iter()
            .any(|(name, side)| *side != 0.0 && self.graph.input(id, name).is_none());
        if guessed {
            self.note(
                id,
                "a frame of a text whose size the file does not state (half the picture)",
            );
        }
        let aside = sides.map(|(name, side)| self.fixed(id, name, FRAME) * side / 2.0);
        if aside == [0.0; 2] {
            return spot;
        }
        let size = self.size(id);
        let [x, y] = self.sides_of(spot, size);
        // Where the lines hang from the top, that is above the centre.
        Spot::Sides(x.scaled(1.0, aside[0]), y.scaled(1.0, -aside[1]))
    }

    /// `spot`, the centre of the text `id`, moved as far as it is scrolled
    /// through its frame: from just above it to just below, or from its left
    /// to its right ([D456]). Its lines are `high` px together.
    ///
    /// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
    fn scrolled<'s>(&mut self, id: Id, spot: Spot<'s>, high: f64) -> Spot<'s> {
        let way = self.fixed(id, "Scroll", 0.0);
        let at = self.number(id, "ScrollPosition", 0.5);
        if self.fixed(id, "LayoutType", 0.0) != 1.0 || !(way == 1.0 || way == 2.0) {
            return spot;
        }
        let size = self.size(id);
        let [x, y] = self.sides_of(spot, size);
        // The way through is a frame and the lines long; across, the file
        // counts the lines' share of the height in one of the width.
        let lines = high / size[1];
        let long = |name: &str, lowering: &mut Self| lowering.fixed(id, name, FRAME);
        match way == 1.0 {
            true => {
                let far = long("LayoutHeight", self) + lines;
                Spot::Sides(x, sum(self.clock, &y, &at.scaled(-far, far / 2.0)))
            }
            false => {
                let far = long("LayoutWidth", self) + high / size[0] * size[1] / size[0];
                Spot::Sides(sum(self.clock, &x, &at.scaled(far, -far / 2.0)), y)
            }
        }
    }

    /// The outline the words of `id` are set along, on a picture of `size`:
    /// around a circle, from its foot by its left and its top, or along a
    /// path.
    fn set_along(&mut self, id: Id, size: [f64; 2]) -> Option<Property> {
        let outline = match self.fixed(id, "LayoutType", 0.0) as u32 {
            2 => {
                let across = self.number(id, "LayoutWidth", FRAME);
                self.seen(id, &["LayoutHeight", "PositionOnPath"]);
                self.stream(&[&across], Kind::Straight, |v| ring(v[0] * size[0] / 2.0))
            }
            3 => {
                let lines = self.lines(id, "Path")?;
                self.stream(&lines.channels(), Kind::Straight, |v| {
                    let mut vertices = lines.between(v, 1.0);
                    for vertex in &mut vertices {
                        for point in [
                            &mut vertex.point,
                            &mut vertex.in_tangent,
                            &mut vertex.out_tangent,
                        ] {
                            *point = [point[0] * size[0], -point[1] * size[1]];
                        }
                    }
                    Kept::Path(Path {
                        closed: false,
                        vertices,
                    })
                })
            }
            _ => return None,
        };
        Some(Property::new("ADBE Mask Shape", outline))
    }

    /// How far from the ends of the outline `along` the lines of `id` end,
    /// so that their left, middle or right, as `across` says, stands as far
    /// along it as the file has it: half way, and on a path at its share
    /// `PositionOnPath` ([D456]).
    ///
    /// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
    fn margins(&mut self, id: Id, along: Option<&Property>, across: f64) -> [f64; 2] {
        let Some(Kept::Path(path)) = along.map(|along| along.value.value_at(0.0)) else {
            return [0.0; 2];
        };
        let share = match self.fixed(id, "LayoutType", 0.0) == 3.0 {
            true => self.fixed(id, "PositionOnPath", 0.5),
            false => 0.5,
        };
        let long = length(&path);
        let (before, after) = (share * long, (1.0 - share) * long);
        match across {
            side if side < -0.5 => [before, 0.0],
            side if side > 0.5 => [0.0, after],
            _ => [(before - after).max(0.0), (after - before).max(0.0)],
        }
    }

    /// The followers between `id` and its words, the nearest to the words
    /// first: each does to every letter what it states, in turns.
    pub(super) fn followers(&self, id: Id) -> Vec<Id> {
        let mut found = Vec::new();
        let mut at = (id, "StyledText");
        for _ in 0..MAX_MODIFIERS {
            let Source::Tool(port) = self.graph.source(at.0, at.1) else {
                break;
            };
            if self.graph.tool(port.tool).kind == FOLLOWER {
                found.push(port.tool);
            }
            let words = ["Text", "StyledText"].into_iter();
            let Some(through) = words
                .into_iter()
                .find(|name| self.graph.input(port.tool, name).is_some())
            else {
                break;
            };
            at = (port.tool, through);
        }
        found.reverse();
        found
    }

    /// The words of `id`, each with the frame they start at, through the
    /// modifiers that style them.
    fn texts(&mut self, id: Id) -> Vec<(f64, String)> {
        let start = self.clock.start;
        let mut at = (id, "StyledText");
        for _ in 0..MAX_MODIFIERS {
            match self.read(at.0, at.1, Wants::Words) {
                Source::Computed(Computed::Text(texts)) => {
                    let texts = texts.iter();
                    return texts.map(|(frame, text)| (*frame, lines(text))).collect();
                }
                Source::Value(Value::Text(text)) => return vec![(start, lines(text))],
                Source::Value(Value::Styled(styled)) => {
                    if styled.styles > 0 {
                        self.note(id, "styles of single characters (all as the text's)");
                    }
                    let text = styled.text.as_deref().unwrap_or_default();
                    return vec![(start, lines(text))];
                }
                Source::Keys(keys) => {
                    return keys
                        .iter()
                        .filter_map(|key| match &key.value {
                            Some(Value::Text(text)) => Some((key.frame, lines(text))),
                            Some(Value::Styled(styled)) => {
                                Some((key.frame, lines(styled.text.as_deref()?)))
                            }
                            _ => None,
                        })
                        .collect();
                }
                Source::Tool(port) => {
                    let kind = self.graph.tool(port.tool).kind.as_str();
                    let through = ["Text", "StyledText"]
                        .into_iter()
                        .find(|name| self.graph.input(port.tool, name).is_some());
                    if kind != FOLLOWER {
                        self.note(
                            id,
                            format!("a `{kind}` modifier on its words (the words alone)"),
                        );
                    }
                    match through {
                        Some(name) => at = (port.tool, name),
                        None => return Vec::new(),
                    }
                }
                _ => return Vec::new(),
            }
        }
        Vec::new()
    }

    /// The fonts of `id` by their PostScript names, as fonts mostly make
    /// them of their family and style, each with the frame it starts at;
    /// never none.
    fn fonts(&mut self, id: Id) -> Vec<(f64, String)> {
        let [family, style] = [("Font", FONT[0]), ("Style", FONT[1])]
            .map(|(name, usual)| self.named(id, name, usual));
        // The name that holds at `frame`: that of the last key at or before
        // it, or the first.
        let at = |names: &[(f64, String)], frame: f64| {
            let after = names.partition_point(|(start, _)| *start <= frame);
            let name = names.get(after.saturating_sub(1));
            name.map_or_else(String::new, |(_, name)| name.split_whitespace().collect())
        };
        let mut frames: Vec<f64> = family
            .iter()
            .chain(&style)
            .map(|(frame, _)| *frame)
            .collect();
        frames.sort_by(f64::total_cmp);
        let mut fonts: Vec<(f64, String)> = Vec::new();
        for frame in frames {
            let (family, style) = (at(&family, frame), at(&style, frame));
            let font = match style.is_empty() {
                true => family,
                false => format!("{family}-{style}"),
            };
            match fonts.last_mut() {
                Some((_, last)) if *last == font => {}
                // Both changed at once, and the first of the two was read.
                Some((start, last)) if *start == frame => *last = font,
                _ => fonts.push((frame, font)),
            }
        }
        fonts
    }

    /// The names the input `name` of `id` holds, each with the frame it
    /// starts at, in order; never none.
    fn named(&mut self, id: Id, name: &str, usual: &str) -> Vec<(f64, String)> {
        let start = self.clock.start;
        let names: Vec<(f64, String)> = match self.read(id, name, Wants::Text) {
            Source::Value(Value::Choice(name) | Value::Text(name)) => vec![(start, name.clone())],
            Source::Computed(Computed::Text(texts)) => texts
                .iter()
                .map(|(frame, name)| (*frame, name.to_string()))
                .collect(),
            Source::Keys(keys) => keys
                .iter()
                .filter_map(|key| match &key.value {
                    Some(Value::Text(name) | Value::Choice(name)) => {
                        Some((key.frame, name.clone()))
                    }
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        match names.is_empty() {
            true => vec![(start, usual.to_owned())],
            false => names,
        }
    }
}

/// `drawn` over one another, the last in front.
pub(super) fn stacked(size: [f64; 2], drawn: Vec<Picture>) -> Picture {
    Picture {
        size,
        // The first of the layers is the one in front.
        layers: drawn.into_iter().rev().flat_map(|p| p.layers).collect(),
        single: None,
    }
}

/// The sum of two channels.
fn sum(clock: Clock, one: &Channel, other: &Channel) -> Channel {
    match (one.still(), other.still()) {
        (Some(one), _) => other.scaled(1.0, one),
        (_, Some(other)) => one.scaled(1.0, other),
        _ => Channel::each_frame(clock, CLOSE, |frame| one.at(frame) + other.at(frame)),
    }
}

/// The circle of the radius `far` about the origin, from its foot clockwise.
fn ring(far: f64) -> Kept {
    /// How long a handle is that bends a quarter of a circle of radius 1.
    const BEND: f64 = 0.552_284_749_830_793_6;
    let ways = [[0.0, 1.0], [-1.0, 0.0], [0.0, -1.0], [1.0, 0.0], [0.0, 1.0]];
    let vertex = |[x, y]: [f64; 2]| {
        // The way on is a quarter turn on from the way out.
        let on = [-y * far * BEND, x * far * BEND];
        Vertex {
            point: [x * far, y * far],
            in_tangent: [-on[0], -on[1]],
            out_tangent: on,
        }
    };
    Kept::Path(Path {
        closed: false,
        vertices: ways.map(vertex).to_vec(),
    })
}

/// How long the open `path` is.
fn length(path: &Path) -> f64 {
    let add = |[x, y]: [f64; 2], [dx, dy]: [f64; 2]| kurbo::Point::new(x + dx, y + dy);
    let ends = path.vertices.iter().zip(path.vertices.iter().skip(1));
    ends.map(|(a, b)| {
        let curve = kurbo::CubicBez::new(
            add(a.point, [0.0; 2]),
            add(a.point, a.out_tangent),
            add(b.point, b.in_tangent),
            add(b.point, [0.0; 2]),
        );
        kurbo::ParamCurveArclen::arclen(&curve, 0.01)
    })
    .sum()
}

/// `text` with its lines apart as the model has them.
fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/text.rs"]
mod tests;
