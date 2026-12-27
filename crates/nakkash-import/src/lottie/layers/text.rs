//! Texts: words in one style, over time, and the animators that move their
//! characters.
//!
//! The player lays a text by what the file keeps of its fonts: the outline
//! and the advance of each character it was exported with. Those become a
//! font of their own ([`super::glyphs`]), so the words stay words.

use super::stream::{Clock, color, number, point, space, stream};
use super::{Lowering, note, still};
use crate::layered::groups;
use crate::lottie::model::{Animator, Document, Layer, Text};
use crate::model::{
    Caps, CharacterStyle, Child, Color, ControlKind, Expression, Group, Interpolation,
    Justification, Kerning, Keyframe, ParagraphStyle, Property, Run, Stream, TextDocument,
    TextFrame, Value,
};

/// What an animator gives: its key, the property that takes it and what
/// kind of value it is.
const GIVES: &[(&str, &str, As)] = &[
    ("a", "ADBE Text Anchor Point 3D", As::Space),
    ("p", "ADBE Text Position 3D", As::Space),
    ("s", "ADBE Text Scale 3D", As::Space),
    ("r", "ADBE Text Rotation", As::Number),
    ("rx", "ADBE Text Rotation X", As::Number),
    ("ry", "ADBE Text Rotation Y", As::Number),
    ("sk", "ADBE Text Skew", As::Number),
    ("sa", "ADBE Text Skew Axis", As::Opposite),
    ("o", "ADBE Text Opacity", As::Number),
    ("fc", "ADBE Text Fill Color", As::Color),
    ("sc", "ADBE Text Stroke Color", As::Color),
    ("sw", "ADBE Text Stroke Width", As::Number),
    ("t", "ADBE Text Tracking Amount", As::Number),
];

/// How high `words` in `size` px stand at the most, broken to `width` with
/// lines `leading` px apart: with letters as wide as they are high, and a
/// first line of twice their size, which it takes however close the lines
/// are.
fn tallest(words: &str, width: f64, size: f64, leading: f64) -> f64 {
    let lines = words.split('\n').map(|line| {
        let wide = line.chars().count() as f64 * size;
        (wide / width.max(1.0)).ceil().clamp(1.0, 1_000.0)
    });
    2.0 * size + lines.sum::<f64>() * leading
}

/// What kind of value an animator gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum As {
    Number,
    /// A number the player counts the other way.
    Opposite,
    Color,
    Space,
}

/// The settings of a selector no key moves.
const SETTINGS: [(&str, &str); 5] = [
    ("r", "ADBE Text Range Units"),
    ("b", "ADBE Text Range Type2"),
    ("sh", "ADBE Text Range Shape"),
    ("rn", "ADBE Text Randomize Order"),
    ("m", "ADBE Text Selector Mode"),
];
/// The properties of how a selector chooses.
const CHOICE: [(&str, &str); 4] = [
    ("a", "ADBE Text Selector Max Amount"),
    ("sm", "ADBE Text Selector Smoothness"),
    ("xe", "ADBE Text Levels Max Ease"),
    ("ne", "ADBE Text Levels Min Ease"),
];

impl Lowering<'_> {
    /// `text`, what `layer` draws.
    pub(super) fn text(&mut self, text: &Text, layer: &Layer, clock: Clock, at: &str) -> Group {
        let mut keys: Vec<Keyframe> = Vec::with_capacity(text.documents.len());
        for (frame, document) in &text.documents {
            let value = Value::Text(Box::new(self.document(document, at)));
            keys.push(Keyframe {
                time: clock.at(*frame),
                value,
                in_interpolation: Interpolation::Hold,
                out_interpolation: Interpolation::Hold,
                in_ease: Vec::new(),
                out_ease: Vec::new(),
                spatial: None,
                continuous: false,
                auto_bezier: false,
                roving: false,
                progress: Vec::new(),
            });
        }
        let mut children: Vec<Child> = Vec::new();
        let words = match (keys.len(), keys.pop()) {
            (1, Some(only)) => Some(Stream::Static(only.value)),
            (_, Some(last)) => {
                keys.push(last);
                Some(Stream::Animated(keys))
            }
            (_, None) => None,
        };
        if let Some(words) = words {
            let mut words = Property::new("ADBE Text Document", words);
            words.expression = text.expression.as_deref().map(|text| Expression {
                text: super::expression::written(text),
                enabled: true,
            });
            if let Some(slot) = &text.slot {
                words.name = self.marked(slot, ControlKind::Text);
            }
            children.push(words.into());
        }
        if let Some(mask) = text.along
            && mask < layer.masks.len()
        {
            let mut path = vec![Property::new(
                "ADBE Text Path",
                Stream::Static(Value::Mask(mask as u32 + 1)),
            )];
            for (key, name) in [
                ("r", "ADBE Text Reverse Path"),
                ("p", "ADBE Text Perpendicular To Path"),
                ("a", "ADBE Text Force Align Path"),
                ("f", "ADBE Text First Margin"),
                ("l", "ADBE Text Last Margin"),
            ] {
                if let Some(kept) = text.path.get(key) {
                    let value = stream(kept, clock, number(1.0), None);
                    path.push(self.finished(name, value, kept, at));
                }
            }
            let path = path.into_iter().map(Child::from).collect();
            children.push(Group::new("ADBE Text Path Options", path).into());
        }
        if !text.animators.is_empty() {
            let animators = text.animators.iter();
            let animators = animators
                .map(|animator| self.animator(animator, clock, at).into())
                .collect();
            children.push(Group::new("ADBE Text Animators", animators).into());
            children.push(self.anchors(text, clock, at).into());
        }
        Group::new(groups::TEXT, children)
    }

    /// What the characters of `text` turn and scale about.
    fn anchors(&mut self, text: &Text, clock: Clock, at: &str) -> Group {
        let (by, aligned) = &text.anchor;
        let by = Value::Number((*by).clamp(1, 4) as f64);
        let mut more: Vec<Child> =
            vec![Property::new("ADBE Text Anchor Point Option", Stream::Static(by)).into()];
        if let Some(aligned) = aligned {
            let value = stream(aligned, clock, point([1.0; 2]), None);
            let value = self.finished("ADBE Text Anchor Point Align", value, aligned, at);
            more.push(value.into());
        }
        Group::new("ADBE Text More Options", more)
    }

    /// `document` in the font of its outlines, where the file has them, and
    /// else in the one it names.
    fn document(&mut self, document: &Document, at: &str) -> TextDocument {
        let words = match document.capitals {
            1 => document.words.to_uppercase(),
            _ => document.words.clone(),
        };
        let font = self.fonts.name(&document.font);
        let mut style = CharacterStyle::plain(font, document.size.max(0.01));
        let filled = |[r, g, b]: [f64; 3]| Color { r, g, b, a: 1.0 };
        style.fill = document.fill.map(filled);
        style.stroke = document.stroke.map(filled);
        style.stroke_width = document.stroke_width;
        style.stroke_over_fill = document.stroke_over;
        style.tracking = document.tracking;
        style.baseline_shift = document.raised;
        style.kerning = Kerning::None;
        style.ligatures = false;
        style.auto_leading = false;
        // Without a distance the player takes that of its own fonts.
        style.leading = match document.leading {
            Some(leading) if leading > 0.0 => leading,
            _ => document.size * 1.2,
        };
        if document.capitals == 2 {
            style.caps = Caps::Small;
        }
        let align = match document.align {
            1 => Justification::Right,
            2 => Justification::Center,
            0 => Justification::Left,
            _ => {
                let what = "a justified text (set from the left, as the player sets it)";
                note(&mut self.notes, self.item, at, what);
                Justification::Left
            }
        };
        let mut paragraph = ParagraphStyle::plain(align);
        // The player breaks a line before the letter that would pass the box,
        // and leaves out the tracking after it, which a scene counts.
        let after = style.tracking / 1000.0 * document.size;
        let aside = match align {
            Justification::Center => 0.5,
            Justification::Right => 1.0,
            _ => 0.0,
        };
        let frame = match document.frame {
            Some([left, top, width, height]) => TextFrame::Box {
                left: left - after * aside,
                top: top + self.fonts.lower(&document.font) * document.size,
                width: (width + after).max(1.0),
                // The player lets lines run on below the box.
                height: height.max(tallest(&words, width, document.size, style.leading)),
            },
            None => TextFrame::Point,
        };
        // The player sets the lines after the first one px lower.
        let mut paragraphs = Vec::new();
        let mut from = 0;
        for (i, line) in words.split('\n').enumerate() {
            paragraph.space_after = if i == 0 { 1.0 } else { 0.0 };
            let to = (from + line.len() + 1).min(words.len());
            paragraphs.push(Run {
                range: from..to,
                style: paragraph,
            });
            from = to;
        }
        if let [only] = paragraphs.as_mut_slice() {
            only.style.space_after = 0.0;
        }
        TextDocument {
            paragraphs,
            characters: vec![Run {
                range: 0..words.len(),
                style,
            }],
            text: words,
            frame,
            lines: Vec::new(),
        }
    }

    /// `animator` and the characters it moves.
    fn animator(&mut self, animator: &Animator, clock: Clock, at: &str) -> Group {
        let at = format!("{at}/{}", animator.name.as_deref().unwrap_or("animator"));
        let mut gives: Vec<Child> = Vec::new();
        for (key, kept) in &animator.gives {
            let Some((_, name, what)) = GIVES.iter().find(|(known, ..)| known == key) else {
                let what = match key.as_str() {
                    "fh" | "fs" | "fb" => "an animator's hue, saturation or brightness (left out)",
                    _ => "a value of an animator the reader does not know (left out)",
                };
                note(&mut self.notes, self.item, &at, what);
                continue;
            };
            let value = match what {
                As::Number => stream(kept, clock, number(1.0), None),
                As::Opposite => stream(kept, clock, number(-1.0), None),
                As::Color => stream(kept, clock, color, None),
                As::Space => {
                    let rest = if *key == "s" { 100.0 } else { 0.0 };
                    stream(kept, clock, space([1.0; 3], rest), None)
                }
            };
            gives.push(self.finished(name, value, kept, &at).into());
        }
        let selector = &animator.selector;
        let mut chosen: Vec<Child> = Vec::new();
        let counts = selector
            .settings
            .get("r")
            .is_some_and(|units| *units == 2.0);
        let ends = match counts {
            true => [
                ("s", "ADBE Text Index Start"),
                ("e", "ADBE Text Index End"),
                ("o", "ADBE Text Index Offset"),
            ],
            false => [
                ("s", "ADBE Text Percent Start"),
                ("e", "ADBE Text Percent End"),
                ("o", "ADBE Text Percent Offset"),
            ],
        };
        for (key, name) in ends.into_iter().chain(CHOICE) {
            if let Some(kept) = selector.properties.get(key) {
                let value = stream(kept, clock, number(1.0), None);
                chosen.push(self.finished(name, value, kept, &at).into());
            }
        }
        for (key, name) in SETTINGS {
            let value = selector.settings.get(key).copied();
            let value = value.or_else(|| {
                let kept = selector.properties.contains_key(key);
                kept.then(|| still(&selector.properties, key, 0.0))
            });
            if let Some(value) = value {
                chosen.push(Property::new(name, Stream::Static(Value::Number(value))).into());
            }
        }
        let mut made = Group::new(
            "ADBE Text Animator",
            vec![
                Group::new(
                    "ADBE Text Selectors",
                    vec![Group::new("ADBE Text Selector", chosen).into()],
                )
                .into(),
                Group::new("ADBE Text Animator Properties", gives).into(),
            ],
        );
        made.name.clone_from(&animator.name);
        made
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/lottie/layers/text.rs"]
mod tests;
