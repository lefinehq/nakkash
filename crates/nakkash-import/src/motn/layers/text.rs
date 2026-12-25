//! Texts, which stay text: their words, the styles of their letters, and the
//! box their lines are in.
//!
//! The file says how large a text is without a unit. That the size is that
//! of its font's em, and how far apart its lines are, is our reading, which
//! the report says.

use super::place::Own;
use super::{Lowering, Stage, group_of};
use crate::channel::Channel;
use crate::layered::groups;
use crate::model::{
    Caps, CharacterStyle, Child, Color, Expression, Justification, Layer, LayerKind,
    ParagraphStyle, Property, Run, Stream, TextDocument, TextFrame, Value,
};
use crate::motn::model::{Extra, Node, Param, Style, find};

/// The words.
const WORDS: [u64; 2] = [2, 369];
/// How the lines are laid out: 1 in a box, and the sides of that from the
/// text's own place, y up.
const LAYOUT: [u64; 2] = [2, 314];
const LEFT: [u64; 2] = [2, 323];
const RIGHT: [u64; 2] = [2, 324];
const TOP: [u64; 2] = [2, 325];
const BOTTOM: [u64; 2] = [2, 326];
/// Where in its box the text stands: 0 at the top, 1 in the middle, 2 at
/// the bottom.
const STANDS: [u64; 3] = [2, 373, 2];

/// The parameters of a paragraph.
const ALIGNED: [u64; 1] = [401];
const LINES: [u64; 1] = [404];

/// The parameters of a style of letters.
const FONT: [u64; 1] = [83];
const SIZE: [u64; 1] = [3];
const TRACKING: [u64; 2] = [81, 79];
const BASELINE: [u64; 1] = [6];
const SLANT: [u64; 1] = [7];
const SCALE: [[u64; 2]; 2] = [[8, 1], [8, 2]];
const CAPITALS: [u64; 1] = [12];
const FACE: [u64; 1] = [14];
const FACE_COLOR: [u64; 2] = [14, 16];
const FACE_OPACITY: [u64; 2] = [14, 19];
const OUTLINE: [u64; 1] = [30];
const OUTLINE_COLOR: [u64; 2] = [30, 32];
const OUTLINE_WIDTH: [u64; 2] = [30, 36];
const SHADOW: [u64; 1] = [21];
const SHADOW_OPACITY: [u64; 2] = [21, 26];
const SHADOW_DISTANCE: [u64; 2] = [21, 27];
const SHADOW_BLUR: [[u64; 3]; 2] = [[21, 75, 1], [21, 75, 2]];
/// Those whole parts of a style that have no counterpart.
const LOST: [(u64, &str); 2] = [
    (38, "a glow of a text (left out)"),
    (89, "letters with depth (flat)"),
];

/// The font and the size of a style that states none.
const USUAL_FONT: &str = "Helvetica";
const USUAL_SIZE: f64 = 48.0;
/// From one line to the next, by the size of the text.
const LEADING: f64 = 1.2;
/// The shadow of a text that states nothing of it.
const USUAL_SHADOW: [f64; 2] = [0.75, 5.0];
/// Down and to the right, against the clock from the right.
const USUAL_ANGLE: f64 = 1.75 * std::f64::consts::PI;
/// The most of a text that is set, in bytes: past any title.
const LONGEST: usize = 100_000;

const BLACK: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};
const WHITE: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

/// A style of letters of `node`, or none where the file has none.
#[derive(Clone, Copy)]
struct Letters<'p> {
    node: &'p Node,
    style: Option<&'p Style>,
}

impl<'p> Lowering<'p> {
    /// The text layer `node` is.
    pub(super) fn text(&mut self, node: &'p Node, stage: Stage) -> Option<Layer> {
        let Extra::Text(text) = &node.extra else {
            return None;
        };
        if text.words.trim().is_empty() {
            self.note(node, "a text without words (left out)");
            return None;
        }
        self.note_file("the size of a text and the space between its lines, which have no stated unit (its font's em, and 1.2 of it)");
        let frame = self.text_frame(node);
        let words = &text.words[..text.words.floor_char_boundary(LONGEST)];
        if words.len() < text.words.len() {
            self.note(
                node,
                format!("a text past its first {LONGEST} bytes (left out)"),
            );
        }
        let (paragraphs, more) = self.paragraphs(node, words, &text.paragraphs);
        let mut characters: Vec<Run<CharacterStyle>> = Vec::new();
        let mut shadow = None;
        for (range, id) in runs(words, text) {
            let letters = Letters {
                node,
                style: text.styles.iter().find(|style| Some(style.id) == id),
            };
            if characters.is_empty() {
                shadow = self.shadow_of(letters);
            } else if self.has(letters, &SHADOW) != shadow.is_some() {
                self.note(node, "a shadow of a part of a text (as the first letters')");
            }
            characters.push(Run {
                range,
                style: self.character(letters, more),
            });
        }
        let document = TextDocument {
            text: words.to_owned(),
            paragraphs,
            characters,
            frame,
            lines: Vec::new(),
        };
        let layer = self.layer(&node.name, LayerKind::Text, &stage);
        let mut layer = self.finished(node, layer, &stage, Own::Origin);
        let document = Stream::Static(Value::Text(Box::new(document)));
        group_of(&mut layer, groups::TEXT).children =
            vec![self.marked(node, &WORDS, Property::new("ADBE Text Document", document))];
        if let Some(shadow) = shadow {
            group_of(&mut layer, groups::EFFECTS)
                .children
                .insert(0, shadow);
        }
        self.stand(node, &mut layer, frame);
        Some(layer)
    }

    /// How each line of `words`, those of `node`, is aligned, by `styles`, of
    /// which the file has one for each; and how much further apart than usual
    /// they are.
    fn paragraphs(
        &mut self,
        node: &'p Node,
        words: &str,
        styles: &'p [Style],
    ) -> (Vec<Run<ParagraphStyle>>, f64) {
        let mut made = Vec::new();
        let mut apart: Vec<f64> = Vec::new();
        let mut start = 0;
        for (i, line) in words.split_inclusive('\n').enumerate() {
            let letters = Letters {
                node,
                style: styles.get(i).or(styles.last()),
            };
            let aligned = match self.of_style(letters, &ALIGNED, 0.0) {
                1.0 => Justification::Center,
                2.0 => Justification::Right,
                3.0 => Justification::JustifyLastLeft,
                // The same title is centred in one file at hand and has this
                // in another.
                4.0 => Justification::JustifyLastCenter,
                5.0 => Justification::JustifyLastRight,
                6.0 => Justification::JustifyAll,
                _ => Justification::Left,
            };
            apart.push(self.of_style(letters, &LINES, 0.0));
            let end = start + line.len();
            made.push(Run {
                range: start..end,
                style: ParagraphStyle::plain(aligned),
            });
            start = end;
        }
        // A line after the last break has a style and no words.
        for style in styles.iter().skip(made.len()) {
            let letters = Letters {
                node,
                style: Some(style),
            };
            self.of_style(letters, &ALIGNED, 0.0);
            self.of_style(letters, &LINES, 0.0);
        }
        let first = apart.first().copied().unwrap_or(0.0);
        if apart.iter().any(|more| *more != first) {
            self.note(
                node,
                "lines that are further apart than others (all as the first)",
            );
        }
        (made, first)
    }

    /// How high the lines of `node` are together, where they are as the file
    /// has them.
    pub(super) fn lines_high(&mut self, node: &'p Node) -> Option<Channel> {
        let Extra::Text(text) = &node.extra else {
            return None;
        };
        if self.fixed(node, &LAYOUT, 0.0) == 1.0 {
            return None;
        }
        let letters = Letters {
            node,
            style: text.styles.first(),
        };
        let size = self.of_style(letters, &SIZE, USUAL_SIZE);
        let paragraph = Letters {
            node,
            style: text.paragraphs.first(),
        };
        let more = self.of_style(paragraph, &LINES, 0.0);
        let lines = text.words.split('\n').count() as f64;
        Some(Channel::Still(lines * (size * LEADING + more)))
    }

    /// What the lines of `node` flow into, in the px of its layer.
    fn text_frame(&mut self, node: &'p Node) -> TextFrame {
        if self.fixed(node, &LAYOUT, 0.0) != 1.0 {
            return TextFrame::Point;
        }
        let [left, right, top, bottom] =
            [LEFT, RIGHT, TOP, BOTTOM].map(|side| self.fixed(node, &side, 0.0));
        if right <= left || top <= bottom {
            self.note(
                node,
                "a text in a box whose sides the file does not state (set without one)",
            );
            return TextFrame::Point;
        }
        TextFrame::Box {
            left,
            top: -top,
            width: right - left,
            height: top - bottom,
        }
    }

    /// Moves the text in `layer` to where `node` has it stand in `frame`:
    /// how high its lines are is known once they are laid out.
    fn stand(&mut self, node: &'p Node, layer: &mut Layer, frame: TextFrame) {
        let stands = self.fixed(node, &STANDS, 0.0);
        if stands == 0.0 {
            return;
        }
        let TextFrame::Box { top, height, .. } = frame else {
            self.note(
                node,
                "how a text without a box stands about its place (on its first line)",
            );
            return;
        };
        // The share of what the text leaves of its box that is above it.
        let share = if stands == 1.0 { 0.5 } else { 1.0 };
        let at = top + height * share;
        let transform = group_of(layer, groups::TRANSFORM);
        for child in &mut transform.children {
            if let Child::Property(property) = child
                && property.match_name == "ADBE Anchor Point"
            {
                property.expression = Some(Expression {
                    text: format!(
                        "var r = sourceRectAtTime(time, false), v = value.slice(); \
                         v[1] += r.top + r.height * {share} - ({at:?}); v"
                    ),
                    enabled: true,
                });
            }
        }
    }

    /// The parameter of `letters` that `path` leads to, which counts as
    /// read.
    fn style_param(&mut self, letters: Letters<'p>, path: &[u64]) -> Option<&'p Param> {
        let param = find(&letters.style?.params, path)?;
        self.read[param.place] = true;
        Some(param)
    }

    /// Whether the part of `letters` that `path` leads to is there and on.
    fn has(&mut self, letters: Letters<'p>, path: &[u64]) -> bool {
        self.style_param(letters, path)
            .is_some_and(|param| !param.off)
    }

    /// The number in `letters` that `path` leads to: the first, where it
    /// moves.
    fn of_style(&mut self, letters: Letters<'p>, path: &[u64], usual: f64) -> f64 {
        let Letters {
            node,
            style: Some(style),
        } = letters
        else {
            return usual;
        };
        let channel = self.number_in(node, &style.params, path, style.offset, usual);
        let whole: Vec<u64> = [5, style.id].iter().chain(path).copied().collect();
        let channel = self.driven(node, &whole, channel);
        let name = find(&style.params, path).map_or("", |param| param.name.as_str());
        self.settled(node, name, &channel)
    }

    /// The colour in `letters` that `path` leads to.
    fn color_of(&mut self, letters: Letters<'p>, path: [u64; 2], usual: Color) -> Color {
        let [r, g, b] = [(1, usual.r), (2, usual.g), (3, usual.b)].map(|(part, usual)| {
            self.of_style(letters, &[path[0], path[1], part], usual)
                .clamp(0.0, 1.0)
        });
        Color { r, g, b, a: 1.0 }
    }

    /// `letters` as those of a text layer, whose lines are `more` px further
    /// apart than usual.
    fn character(&mut self, letters: Letters<'p>, more: f64) -> CharacterStyle {
        let node = letters.node;
        for (part, what) in LOST {
            if self.has(letters, &[part]) {
                self.note(node, what);
            }
        }
        let chosen = letters
            .style
            .and_then(|style| self.chosen(node, &[5, style.id, FONT[0]]));
        let own = self.style_param(letters, &FONT);
        let font = chosen
            .or(own)
            .and_then(|param| param.text.clone())
            .unwrap_or_else(|| USUAL_FONT.to_owned());
        let size = self.of_style(letters, &SIZE, USUAL_SIZE).max(0.0);
        let slant = self.of_style(letters, &SLANT, 0.0);
        if slant != 0.0 {
            self.note(
                node,
                format!("letters slanted by {slant} degrees (as a made-up italic)"),
            );
        }
        let filled = find_style(letters, &FACE).is_none_or(|param| !param.off);
        let fill = Color {
            a: self.of_style(letters, &FACE_OPACITY, 1.0).clamp(0.0, 1.0),
            ..self.color_of(letters, FACE_COLOR, WHITE)
        };
        let outlined = self.has(letters, &OUTLINE);
        let [across, up] = SCALE.map(|path| self.of_style(letters, &path, 1.0));
        CharacterStyle {
            fill: filled.then_some(fill),
            stroke: outlined.then(|| {
                // The colour of one that states none is not known; the
                // parts files give are red as by default.
                self.color_of(letters, OUTLINE_COLOR, Color { r: 1.0, ..BLACK })
            }),
            stroke_width: match outlined {
                true => self.of_style(letters, &OUTLINE_WIDTH, 1.0).max(0.0),
                false => 0.0,
            },
            faux_italic: slant != 0.0,
            tracking: self.of_style(letters, &TRACKING, 0.0) * 1000.0,
            baseline_shift: self.of_style(letters, &BASELINE, 0.0),
            horizontal_scale: across,
            vertical_scale: up,
            caps: match self.of_style(letters, &CAPITALS, 0.0) == 0.0 {
                true => Caps::Normal,
                false => Caps::All,
            },
            auto_leading: more == 0.0,
            leading: match more == 0.0 {
                true => 0.0,
                false => (size * LEADING + more).max(0.0),
            },
            ..CharacterStyle::plain(font, size)
        }
    }

    /// The effect that casts the shadow of `letters`, when they have one.
    fn shadow_of(&mut self, letters: Letters<'p>) -> Option<Child> {
        if !self.has(letters, &SHADOW) {
            return None;
        }
        let opacity = self.of_style(letters, &SHADOW_OPACITY, USUAL_SHADOW[0]);
        let distance = self.of_style(letters, &SHADOW_DISTANCE, USUAL_SHADOW[1]);
        let [blur, other] = SHADOW_BLUR.map(|path| self.of_style(letters, &path, 0.0));
        if blur != other {
            self.note(
                letters.node,
                "a shadow softer one way than the other (as soft across)",
            );
        }
        Some(self.cast(BLACK, opacity, USUAL_ANGLE, distance, blur))
    }
}

/// The parameter of `letters` that `path` leads to.
fn find_style<'p>(letters: Letters<'p>, path: &[u64]) -> Option<&'p Param> {
    find(&letters.style?.params, path)
}

/// The stretches of `words` with the number of the style each has: that of
/// the first where the file gives none.
pub(super) fn runs(
    words: &str,
    text: &crate::motn::model::Text,
) -> Vec<(std::ops::Range<usize>, Option<u64>)> {
    let first = text
        .runs
        .first()
        .map(|run| run.style)
        .or(text.styles.first().map(|style| style.id));
    let mut made: Vec<(std::ops::Range<usize>, Option<u64>)> = Vec::new();
    let mut sorted: Vec<_> = text.runs.iter().collect();
    sorted.sort_by_key(|run| run.start);
    // The file counts in UTF-16 units.
    let mut unit = 0;
    let mut next = 0;
    let mut current = None;
    for (at, letter) in words.char_indices() {
        while let Some(run) = sorted.get(next).filter(|run| run.start <= unit) {
            current = Some(*run);
            next += 1;
        }
        let style = current
            .filter(|run| unit < run.start.saturating_add(run.length))
            .map(|run| run.style)
            .or(first);
        let end = at + letter.len_utf8();
        match made.last_mut() {
            Some((range, own)) if *own == style => range.end = end,
            _ => made.push((at..end, style)),
        }
        unit += letter.len_utf16();
    }
    made
}
