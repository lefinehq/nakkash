//! A title as a composition of its texts. The file has the words, how they
//! are set, and the values its editor gave the template. The template
//! itself, which draws and moves them, it only names.

use super::{Lowering, Place, Stage};
use crate::fcpxml::model::{Param, Run as Words, Style, Template, Text};
use crate::fcpxml::value;
use crate::layered::groups;
use crate::model::{
    CharacterStyle, Child, Color, Composition, Group, ItemKind, Justification, Layer, LayerKind,
    ParagraphStyle, Run, Span, Stream, TextDocument, TextFrame, Value,
};
use crate::timeline::{self, grouped, property};

/// How the key of each value ends that says where a text is: its place from
/// the middle of the frame, y up, its scale, and what it scales about.
const POSITION: &str = "/1/100/101";
const SCALE: &str = "/1/100/105";
const ANCHOR: &str = "/1/100/107";

/// Those of its box: how it is laid out, `1 (Paragraph)` in lines between
/// margins, and each margin from the text's own place, y up.
const LAYOUT: &str = "/2/314";
const LEFT: &str = "/2/323";
const RIGHT: &str = "/2/324";
const TOP: &str = "/2/325";
const BOTTOM: &str = "/2/326";
const SHRINK: &str = "/2/370";

/// Those of the words of a text no `text` element has.
const WORDS: &str = "/2/354";

/// How many lines of a text without a size of its own fill the frame.
const LINES: f64 = 18.0;

/// The space from one line to the next, by the size of the text.
const LEADING: f64 = 1.2;

/// The most of a text that is set, in bytes: past any title.
const LONGEST: usize = 100_000;

const WHITE: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

impl<'p> Lowering<'p> {
    /// The composition of the texts of the title at `place`, which lasts as
    /// long as it shows; none when it has no words.
    pub(super) fn title(
        &mut self,
        stage: &Stage<'p>,
        place: &Place<'p>,
        template: &'p Template,
        texts: &'p [Text],
    ) -> Option<u32> {
        let effect = self.project.effects.get(&template.effect);
        let name = effect.map_or("", |effect| effect.name.as_str());
        let words = worded(texts, &template.params);
        let texts = words.as_deref().unwrap_or(texts);
        let set: Vec<&Text> = texts.iter().filter(|text| text.has_words()).collect();
        if set.is_empty() {
            self.note(
                &place.at,
                format!("the title template `{name}`, which is not in the file (drawn as nothing)"),
            );
            return None;
        }
        self.note_once(
            stage,
            format!(
                "the title template `{name}`, which is not in the file (its words alone, where the \
                 file places them)"
            ),
        );
        for what in lost(&set, &template.params) {
            self.note(&place.at, what);
        }
        let shows = place.shows();
        let span = Span {
            start: 0.0,
            end: shows.end - shows.start,
        };
        let middle = stage.size.map(|side| side / 2.0);
        let mut below = 0.0;
        let mut layers = Vec::new();
        for (i, text) in set.iter().enumerate() {
            let values = Values {
                params: &template.params,
                i,
            };
            let document = document(text, stage, values.frame())?;
            // One the file has no place for is a line under the one before.
            let [x, y] = values.point(POSITION).unwrap_or([0.0, -below]);
            let lines = document.text.split('\n').count() as f64;
            below = lines * size(&text.runs[0].style, stage) * LEADING - y;
            let [anchor, scale] = [
                values.point(ANCHOR).unwrap_or([0.0; 2]),
                values.point(SCALE).unwrap_or([1.0; 2]),
            ];
            let transform = vec![
                property(
                    "ADBE Anchor Point",
                    Value::Vector3([anchor[0], -anchor[1], 0.0]),
                ),
                property(
                    "ADBE Position",
                    Value::Vector3([middle[0] + x, middle[1] - y, 0.0]),
                ),
                property("ADBE Scale", Value::Vector3([scale[0], scale[1], 1.0])),
            ];
            let name = match i {
                0 => place.clip.name.clone(),
                _ => format!("{} {}", place.clip.name, i + 1),
            };
            let mut layer = Layer::new(self.numbers.next(), name, LayerKind::Text, span);
            let words = Stream::Static(Value::Text(Box::new(document)));
            layer.properties.children = vec![
                Group::new(
                    groups::TEXT,
                    vec![crate::model::Property::new("ADBE Text Document", words).into()],
                )
                .into(),
            ];
            layer
                .properties
                .children
                .extend(grouped(transform, shadow(text), Vec::new()));
            layers.push(layer);
        }
        let composition = Composition {
            layers,
            ..Composition::new(timeline::whole(stage.size), stage.rate, span.end)
        };
        Some(self.item(&place.clip.name, ItemKind::Composition(composition)))
    }
}

impl Text {
    fn has_words(&self) -> bool {
        self.runs.iter().any(|run| !run.text.is_empty())
    }
}

/// The values given to a template, as far as they are the `i`th text's. The
/// file does not say which text a value is of: the first of a kind is taken
/// for the first text's, the second for the second's.
struct Values<'t> {
    params: &'t [Param],
    i: usize,
}

impl Values<'_> {
    fn of(&self, key: &str) -> Option<&str> {
        ending(self.params, key)
            .nth(self.i)
            .and_then(|param| param.value.as_deref())
    }

    fn point(&self, key: &str) -> Option<[f64; 2]> {
        self.of(key).and_then(value::numbers)
    }

    /// What the text flows into, in the px of its layer.
    fn frame(&self) -> TextFrame {
        let margin = |key: &str| self.of(key).and_then(value::number);
        let sides = [LEFT, TOP, RIGHT, BOTTOM].map(margin);
        let boxed = self
            .of(LAYOUT)
            .is_some_and(|layout| layout.starts_with('1'));
        match sides {
            [Some(left), Some(top), Some(right), Some(bottom)]
                if boxed && right > left && top > bottom =>
            {
                TextFrame::Box {
                    left,
                    top: -top,
                    width: right - left,
                    height: top - bottom,
                }
            }
            _ => TextFrame::Point,
        }
    }
}

/// The values of `params` whose key ends in `key`.
fn ending<'t>(params: &'t [Param], key: &str) -> impl Iterator<Item = &'t Param> {
    params
        .iter()
        .flat_map(|param| std::iter::once(param).chain(&param.params))
        .filter(move |param| param.key.as_deref().is_some_and(|own| own.ends_with(key)))
}

/// The words `params` give the template, for a title without texts.
fn worded(texts: &[Text], params: &[Param]) -> Option<Vec<Text>> {
    if !texts.is_empty() {
        return None;
    }
    let text = |param: &Param| Text {
        runs: vec![Words {
            text: param.value.clone().unwrap_or_default(),
            style: Style::default(),
        }],
    };
    Some(ending(params, WORDS).map(text).collect())
}

/// What of `texts` and their `params` the composition does not have.
fn lost(texts: &[&Text], params: &[Param]) -> Vec<String> {
    let runs = || texts.iter().flat_map(|text| &text.runs);
    let mut lost: Vec<String> = runs()
        .flat_map(|run| &run.style.other)
        .map(|name| format!("the text setting `{name}` (left out)"))
        .collect();
    if params.iter().any(|param| param.keys > 0) {
        lost.push("a value of a title that changes over time (its first alone)".into());
    }
    let shrinks = |param: &Param| {
        param
            .value
            .as_deref()
            .is_some_and(|by| !by.starts_with('0'))
    };
    if ending(params, SHRINK).any(shrinks) {
        lost.push("a text that shrinks into its margins (set at its stated size)".into());
    }
    let shadows = |text: &&Text| {
        let mut own = text.runs.iter().map(|run| run.style.shadow);
        let first = own.next();
        own.any(|shadow| Some(shadow) != first)
    };
    if texts.iter().any(shadows) {
        lost.push("a shadow of a part of a text (the first one's, of all of it)".into());
    }
    lost.sort();
    lost.dedup();
    lost
}

/// `text` in the px of a frame as `stage`'s, flowing into `frame`.
fn document(text: &Text, stage: &Stage<'_>, frame: TextFrame) -> Option<TextDocument> {
    let mut words = String::new();
    let mut characters = Vec::new();
    let mut starts = Vec::new();
    for run in text.runs.iter().filter(|run| !run.text.is_empty()) {
        let start = words.len();
        for c in run.text.chars().take(LONGEST.saturating_sub(start)) {
            words.push(match c {
                '\r' | '\u{3}' | '\u{2028}' | '\u{2029}' => '\n',
                c => c,
            });
        }
        if words.len() > start {
            starts.push((start, run));
            characters.push(Run {
                range: start..words.len(),
                style: character(&run.style, stage),
            });
        }
    }
    // Each paragraph is aligned as its first words are.
    let mut paragraphs: Vec<Run<ParagraphStyle>> = Vec::new();
    let mut start = 0;
    for line in words.split_inclusive('\n') {
        let first = starts.partition_point(|(from, _)| *from <= start);
        let (_, run) = starts.get(first.checked_sub(1)?)?;
        let end = start + line.len();
        paragraphs.push(Run {
            range: start..end,
            style: ParagraphStyle::plain(aligned(&run.style)),
        });
        start = end;
    }
    (!words.is_empty()).then_some(TextDocument {
        text: words,
        paragraphs,
        characters,
        frame,
        lines: Vec::new(),
    })
}

/// How large text in `style` is, in px.
fn size(style: &Style, stage: &Stage<'_>) -> f64 {
    style.size.unwrap_or(stage.size[1] / LINES)
}

fn aligned(style: &Style) -> Justification {
    match style.alignment.as_deref() {
        Some("center") => Justification::Center,
        Some("right") => Justification::Right,
        Some("justified") => Justification::JustifyLastLeft,
        _ => Justification::Left,
    }
}

/// `style` as characters of a text layer.
fn character(style: &Style, stage: &Stage<'_>) -> CharacterStyle {
    let size = size(style, stage);
    let outlined = style.stroke_width.is_some_and(|width| width != 0.0);
    let plain = CharacterStyle::plain(font(style), size);
    CharacterStyle {
        fill: Some(style.color.unwrap_or(WHITE)),
        // A width below zero is how some files have an outline on a fill.
        stroke: style.stroke.filter(|_| outlined),
        stroke_width: style.stroke_width.unwrap_or(0.0).abs(),
        tracking: style.kerning.unwrap_or(0.0) / size * 1000.0,
        baseline_shift: style.baseline.unwrap_or(0.0),
        auto_leading: style.line_spacing.is_none(),
        leading: style
            .line_spacing
            .map_or(0.0, |more| (size * LEADING + more).max(0.0)),
        ..plain
    }
}

/// The name of the font of `style`: its family and its face in one word, as
/// most fonts name themselves. The import finds a font by any name it gives
/// itself, so what matters is which face it is; a family alone is its
/// regular one.
fn font(style: &Style) -> String {
    let word = |text: &str| -> String { text.chars().filter(|c| !c.is_whitespace()).collect() };
    let family = word(style.font.as_deref().unwrap_or("Helvetica"));
    let mut face = word(style.face.as_deref().unwrap_or_default());
    if face.eq_ignore_ascii_case("regular") {
        face.clear();
    }
    let lower = face.to_lowercase();
    // A face that is as bold or as slanted as the text says so itself.
    if style.bold == Some(true) && face.is_empty() {
        face.push_str("Bold");
    }
    if style.italic == Some(true) && !lower.contains("italic") && !lower.contains("oblique") {
        face.push_str("Italic");
    }
    match face.is_empty() {
        true => family,
        false => format!("{family}-{face}"),
    }
}

/// The effect that casts the shadow of `text`, if it has one.
fn shadow(text: &Text) -> Vec<Child> {
    let style = text.runs.first().map(|run| &run.style);
    let Some((style, color)) = style.and_then(|style| Some((style, style.shadow?))) else {
        return Vec::new();
    };
    // How far it falls, and where: the file turns against the clock from the
    // right, the effect with it from the top.
    let [distance, angle] = style.shadow_offset.unwrap_or([0.0; 2]);
    let blur = style.shadow_blur.unwrap_or(0.0);
    vec![timeline::shadow(color, color.a * 100.0, 90.0 - angle, distance, blur).into()]
}

#[cfg(test)]
#[path = "../../../tests/unit/fcpxml/layers/title.rs"]
mod tests;
