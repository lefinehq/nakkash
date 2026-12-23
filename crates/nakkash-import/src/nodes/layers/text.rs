//! Texts, which stay text: their words, font and colour, and where their
//! lines stand about their centre.
//!
//! The file measures a letter in widths of the picture. No sample at hand
//! has the frame its application drew of a text, so that its size is that of
//! the font's em, and how far apart and how high its lines stand, is our
//! reading, which the report says of each text.

use super::computed::{Computed, Wants};
use super::place::{Move, vector};
use super::{Lowering, Picture, Single, transform_of};
use crate::layered::groups;
use crate::model::{
    CharacterStyle, Color, Group, Interpolation, Justification, LayerKind, ParagraphStyle,
    Property, Run, Stream, TextDocument, TextFrame, Value as Kept,
};
use crate::nodes::channel::{Channel, Kind, straight};
use crate::nodes::graph::{Id, Source};
use crate::nodes::model::Value;

/// The size of a text that states none, in widths of the picture.
const SIZE: f64 = 0.08;
/// The font of a text that states none.
const FONT: [&str; 2] = ["Open Sans", "Bold"];
/// From one line to the next, in ems, times the text's own line spacing.
const LINE: f64 = 1.2;
/// How high a capital stands, in ems.
const CAPITAL: f64 = 0.7;
/// The most modifiers a text's words are followed through.
const MAX_MODIFIERS: usize = 16;
/// How many shading elements a text has; the first is its letters.
const ELEMENTS: std::ops::RangeInclusive<usize> = 2..=8;

/// The inputs that only say which part of its panel is open.
const PANEL: [&str; 11] = [
    "AdvancedFontControls",
    "HorizontalJustificationNew",
    "LayoutRotation",
    "ManualFontKerningPlacement",
    "Select",
    "SelectElement",
    "SelectTransform",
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
        self.note(id, "the size and place of a text (as its font's em)");
        let em = self.number(id, "Size", SIZE).scaled(size[0], 0.0);
        // Letters are set once, as large as they start, and scaled.
        let base = em
            .still()
            .or(em.keys().map(|(_, value)| value).find(|value| *value > 0.0))
            .filter(|em| *em > 0.0)
            .unwrap_or(1.0);
        let spacing = self.fixed(id, "LineSpacing", 1.0) * LINE;
        let font = self.font(id);
        let paint = self.letters(id);
        let across = self.fixed(id, "HorizontalLeftCenterRight", 0.0);
        let up = self.fixed(id, "VerticalTopCenterBottom", 0.0);
        let justification = match across {
            side if side < -0.5 => Justification::Left,
            side if side > 0.5 => Justification::Right,
            _ => Justification::Center,
        };
        let style = CharacterStyle {
            auto_leading: false,
            leading: base * spacing,
            fill: paint,
            ..CharacterStyle::plain(font, base)
        };
        let lines = texts
            .iter()
            .map(|(_, text)| text.split('\n').count())
            .max()
            .unwrap_or(1);
        let document = |text: &str| {
            Kept::Text(Box::new(TextDocument {
                text: text.to_owned(),
                paragraphs: vec![Run {
                    range: 0..text.len(),
                    style: ParagraphStyle::plain(justification),
                }],
                characters: vec![Run {
                    range: 0..text.len(),
                    style: style.clone(),
                }],
                frame: TextFrame::Point,
                lines: Vec::new(),
            }))
        };
        let words = match texts.as_slice() {
            [(_, text)] => Stream::Static(document(text)),
            keys => Stream::Animated(
                keys.iter()
                    .map(|(frame, text)| {
                        let mut key = straight(self.clock.seconds(*frame), document(text));
                        key.out_interpolation = Interpolation::Hold;
                        key
                    })
                    .collect(),
            ),
        };
        let name = self.graph.tool(id).name.clone();
        let mut layer = self.layer(&name, LayerKind::Text, span);
        let words = self.driven(id, "StyledText", "ADBE Text Document", words);
        layer
            .properties
            .children
            .push(Group::new(groups::TEXT, vec![words]).into());
        // The block of lines about its centre, from the first line's foot.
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
        if em.still().is_none() {
            let scale = em.scaled(1.0 / base, 0.0);
            let one = Channel::Still(1.0);
            let scale = self.stream(&[&scale, &scale, &one], Kind::Numbers, vector);
            children.push(Property::new("ADBE Scale", scale).into());
        }
        transform_of(&mut layer).children = children;
        let picture = Picture {
            size,
            layers: vec![layer],
            single: Some(Single {
                origin: [0.0; 2],
                unit: None,
                free: false,
            }),
        };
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

    /// The font of `id` by its PostScript name, as fonts mostly make it of
    /// their family and style.
    fn font(&mut self, id: Id) -> String {
        let [family, style] = [("Font", FONT[0]), ("Style", FONT[1])]
            .map(|(name, usual)| self.choice(id, name).unwrap_or(usual.into()))
            .map(|name| name.split_whitespace().collect::<String>());
        match style.is_empty() {
            true => family,
            false => format!("{family}-{style}"),
        }
    }

    /// The colour of the letters of `id`, when they are drawn.
    fn letters(&mut self, id: Id) -> Option<Color> {
        let on = self.fixed(id, "Enabled1", 1.0) != 0.0;
        let [r, g, b] = ["Red1", "Green1", "Blue1"].map(|name| self.fixed(id, name, 1.0));
        on.then(|| super::fill::clamped(Color { r, g, b, a: 1.0 }))
    }
}

/// `text` with its lines apart as the model has them.
fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/text.rs"]
mod tests;
