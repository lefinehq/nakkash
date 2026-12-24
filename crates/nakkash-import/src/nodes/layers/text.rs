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
use super::letters::Letters;
use super::motion::moves;
use super::place::Move;
use super::{Lowering, Picture, Single, transform_of};
use crate::channel::straight;
use crate::layered::groups;
use crate::model::{
    CharacterStyle, Group, Interpolation, Justification, LayerKind, ParagraphStyle, Property, Run,
    Span, Stream, TextDocument, TextFrame, Value as Kept,
};
use crate::nodes::graph::{Id, Source};
use crate::nodes::model::Value;

/// The size of a text that states none, in widths of the picture.
const SIZE: f64 = 0.08;
/// The font of a text that states none.
const FONT: [&str; 2] = ["Open Sans", "Bold"];
/// How high a line is, in widths of the picture times the text's size.
pub(super) const LINE: f64 = 0.8;
/// How high a capital stands, in lines: 0.7 em in a line of 1.2.
const CAPITAL: f64 = 0.7 / 1.2;
/// The most modifiers a text's words are followed through.
const MAX_MODIFIERS: usize = 16;
/// How many shading elements a text has; the first is its letters.
const ELEMENTS: std::ops::RangeInclusive<usize> = 2..=8;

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

impl Lowering<'_> {
    /// The text `id` draws.
    pub(super) fn words(&mut self, id: Id) -> Option<Picture> {
        let size = self.size(id);
        let span = self.drawn_span(id);
        self.seen(id, &PANEL);
        for element in ELEMENTS {
            if self.fixed(id, &format!("Enabled{element}"), 0.0) != 0.0 {
                self.note(
                    id,
                    format!("shading element {element}, such as an outline or a shadow (left out)"),
                );
            }
        }
        self.elements_read(id);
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
        let Letters {
            apart,
            paint,
            animators,
        } = self.letters(id, base);
        let across = self.fixed(id, "HorizontalLeftCenterRight", 0.0);
        let up = self.fixed(id, "VerticalTopCenterBottom", 0.0);
        if up < 1.0 {
            self.note(
                id,
                "how high a text stands that hangs from its top or middle (by its capitals)",
            );
        }
        let justification = match across {
            side if side < -0.5 => Justification::Left,
            side if side > 0.5 => Justification::Right,
            _ => Justification::Center,
        };
        let style = CharacterStyle {
            auto_leading: false,
            leading: base * spacing,
            tracking: apart,
            fill: paint,
            ..CharacterStyle::plain("", base)
        };
        let lines = texts
            .iter()
            .map(|(_, text)| text.split('\n').count())
            .max()
            .unwrap_or(1);
        let document = |text: &str, font: &str| {
            Kept::Text(Box::new(TextDocument {
                text: text.to_owned(),
                paragraphs: vec![Run {
                    range: 0..text.len(),
                    style: ParagraphStyle::plain(justification),
                }],
                characters: vec![Run {
                    range: 0..text.len(),
                    style: CharacterStyle {
                        font: font.to_owned(),
                        ..style.clone()
                    },
                }],
                frame: TextFrame::Point,
                lines: Vec::new(),
            }))
        };
        let words = |font: &str| match texts.as_slice() {
            [(_, text)] => Stream::Static(document(text, font)),
            keys => Stream::Animated(
                keys.iter()
                    .map(|(frame, text)| {
                        let mut key = straight(self.clock.seconds(*frame), document(text, font));
                        key.out_interpolation = Interpolation::Hold;
                        key
                    })
                    .collect(),
            ),
        };
        // A text is set in one font, so one that changes it is as many.
        let sets: Vec<(Span, Stream)> = (0..fonts.len())
            .map(|i| {
                let at = |i: usize| fonts.get(i).map(|(frame, _)| self.clock.seconds(*frame));
                let start = at(i).filter(|_| i > 0).unwrap_or(span.start);
                let set = Span {
                    start: start.clamp(span.start, span.end),
                    end: at(i + 1).map_or(span.end, |end| end.clamp(span.start, span.end)),
                };
                (set, words(&fonts[i].1))
            })
            .filter(|(set, _)| fonts.len() == 1 || set.end > set.start)
            .collect();
        // The block of lines about its centre, from the first line's foot. A
        // text that hangs from its bottom stands on its last line's foot.
        let (top, bottom) = (-CAPITAL * base, (lines - 1) as f64 * base * spacing);
        let anchor = f64::midpoint(top, bottom) + up.clamp(-1.0, 1.0) * (bottom - top) / 2.0;
        let by = Move::to(self.spot(id, "Center", [0.5, 0.5]));
        let mut children = vec![
            Property::new(
                "ADBE Anchor Point",
                Stream::Static(Kept::Vector3([0.0, anchor, 0.0])),
            )
            .into(),
        ];
        children.extend(self.positions(id, &by, size));
        children.extend(self.turned_text(id, &tall.scaled(1.0 / base, 0.0)));
        let name = self.graph.tool(id).name.clone();
        let mut layers = Vec::with_capacity(sets.len());
        for (set, words) in sets {
            let mut layer = self.layer(&name, LayerKind::Text, set);
            let words = self.driven(id, "StyledText", "ADBE Text Document", words);
            let mut text = Group::new(groups::TEXT, vec![words]);
            if !animators.is_empty() {
                let animators = Group::new(ANIMATORS, animators.clone());
                text.children.push(animators.into());
            }
            layer.properties.children.push(text.into());
            transform_of(&mut layer).children.clone_from(&children);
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
        let picture = self.whole(id, picture, false);
        let alpha = self.number(id, "Alpha1", 1.0);
        let picture = self.masked_by(id, picture);
        Some(self.faded(id, picture, &alpha, "Alpha1"))
    }

    /// Marks what the shading elements after the first state as read: each
    /// is noted whole.
    fn elements_read(&mut self, id: Id) {
        let names: Vec<String> = self
            .graph
            .tool(id)
            .inputs
            .iter()
            .map(|input| input.name.clone())
            .filter(|name| name.ends_with(|last: char| ('2'..='8').contains(&last)))
            .collect();
        self.asked.entry(id).or_default().extend(names);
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
                    self.note(
                        id,
                        format!("a `{kind}` modifier on its words (the words alone)"),
                    );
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

/// `text` with its lines apart as the model has them.
fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/text.rs"]
mod tests;
