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
use super::motion::moves;
use super::place::{Move, Spot};
use super::shades::{Element, Shape};
use super::{Lowering, Picture, Single, transform_of};
use crate::channel::{Channel, Clock, straight};
use crate::layered::groups;
use crate::model::{
    CharacterStyle, Child, Group, Interpolation, Justification, LayerKind, ParagraphStyle,
    Property, Run, Span, Stream, TextDocument, TextFrame, Value as Kept,
};
use crate::nodes::graph::{Id, Source};
use crate::nodes::model::Value;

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
const PANEL: [&str; 17] = [
    "AdvancedFontControls",
    "CharacterSpacingClone",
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
    "VerticalJustificationNew",
];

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
    /// By how much of its height it hangs.
    hung: f64,
    justification: Justification,
    style: CharacterStyle,
    /// Its words, each with the frame they start at.
    texts: Vec<(f64, String)>,
    /// Its fonts, each with the time it is there.
    sets: Vec<(Span, String)>,
    /// What moves it.
    placed: Vec<Child>,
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
            frame: TextFrame::Hung { by: self.hung },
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
    /// The text `id` draws.
    pub(super) fn words(&mut self, id: Id) -> Option<Picture> {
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
        let tall = self.number(id, "Size", SIZE);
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
        let spacing = self.fixed(id, "LineSpacing", 1.0);
        let fonts = self.fonts(id);
        let across = self.fixed(id, "HorizontalLeftCenterRight", 0.0);
        let up = self.fixed(id, "VerticalTopCenterBottom", 0.0);
        let hung = (1.0 - up.clamp(-1.0, 1.0)) / 2.0;
        let justification = match across {
            side if side < -0.5 => Justification::Left,
            side if side > 0.5 => Justification::Right,
            _ => Justification::Center,
        };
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
        let anchor = (lines - 1) as f64 * base * spacing * (1.0 - hung);
        let spot = self.spot(id, "Center", [0.5, 0.5]);
        let by = Move::to(self.framed(id, spot, [across, up]));
        // The whole layout may be scaled once more, about its centre.
        let layout = self.number(id, "LayoutSize", 1.0);
        let tall = match (tall.still(), layout.still()) {
            (_, Some(layout)) => tall.scaled(layout, 0.0),
            (Some(tall), None) => layout.scaled(tall, 0.0),
            (None, None) => {
                Channel::each_frame(self.clock, CLOSE, |frame| tall.at(frame) * layout.at(frame))
            }
        };
        let mut placed = self.positions(id, &by, size);
        placed.extend(self.turned_text(id, &tall.scaled(1.0 / base, 0.0)));
        let setting = Setting {
            name: self.graph.tool(id).name.clone(),
            size,
            base,
            anchor,
            hung,
            justification,
            style,
            texts,
            sets,
            placed,
        };
        // Colours that keep their strength where they are see-through are
        // added to what shows there: the text is drawn once more for it, as
        // if nothing were see-through.
        let several = elements.len() > 1;
        let adds = elements
            .iter()
            .any(|element| element.adds() && (several || element.sheer));
        if let ([element], false) = (elements.as_slice(), adds) {
            let picture = self.element(id, &setting, element, false);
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
    fn element(&mut self, id: Id, setting: &Setting, element: &Element, full: bool) -> Picture {
        let (size, base) = (setting.size, setting.base);
        let outlined = element.shape == Shape::Outline;
        let letters = self.letters(id, base, element.at, outlined);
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
        let mut layers = Vec::with_capacity(setting.sets.len());
        for (set, font) in &setting.sets {
            let mut layer = self.layer(&setting.name, LayerKind::Text, *set);
            let words = setting.words(self.clock, font, &style);
            let words = self.driven(id, "StyledText", "ADBE Text Document", words);
            let mut text = Group::new(groups::TEXT, vec![words]);
            text.children.extend(own.clone().map(Child::from));
            if !letters.animators.is_empty() && !boxed {
                let animators = Group::new(ANIMATORS, letters.animators.clone());
                text.children.push(animators.into());
            }
            layer.properties.children.push(text.into());
            // What moves the letters aside is in px of the text as it is
            // set, so it grows with it.
            let [right, up] = element.aside.unwrap_or_default();
            let aside = [-right * base / LINE, setting.anchor + up * base / LINE, 0.0];
            let rests = Stream::Static(Kept::Vector3(aside));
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
        let mut picture = self.whole(id, picture, false);
        if element.outside && !boxed {
            picture = self.outside(id, picture);
        }
        self.shaded(id, picture, element, base / LINE)
    }

    /// `spot`, the centre of the text `id`, moved to the side of its frame
    /// its lines start at, where it is laid out in one: `across` and `up`
    /// say which, from -1 to 1.
    fn framed<'s>(&mut self, id: Id, spot: Spot<'s>, [across, up]: [f64; 2]) -> Spot<'s> {
        if self.fixed(id, "LayoutType", 0.0) != 1.0 {
            self.unless(id, &[("LayoutType", 0.0)]);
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
fn stacked(size: [f64; 2], drawn: Vec<Picture>) -> Picture {
    Picture {
        size,
        // The first of the layers is the one in front.
        layers: drawn.into_iter().rev().flat_map(|p| p.layers).collect(),
        single: None,
    }
}

/// `text` with its lines apart as the model has them.
fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/text.rs"]
mod tests;
