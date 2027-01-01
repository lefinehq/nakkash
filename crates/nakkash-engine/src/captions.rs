//! Captions: a file of timed words ([`read`]) laid into a scene as one text
//! layer whose words are keyed ([`lay`], [D537]).
//!
//! [D537]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D537-a-caption-file-becomes-a-text-layer.md

mod grouped;
mod timed;

use nakkash_format::units::Time;
use nakkash_format::{Diagnostic, Document, Kind, Result, key};
use serde_json::{Map, Value, json};

pub use grouped::Grouping;

/// The size of captions, as a share of the canvas's shorter side.
const SIZE: f64 = 0.045;
/// The same on a canvas taller than it is wide, which is watched on a phone.
const SIZE_TALL: f64 = 0.06;
/// Where the first line stands, as a share of the height.
const DOWN: f64 = 0.86;
/// The same on a canvas taller than it is wide, where the buttons and the
/// text of the app it is watched in cover what is below.
const DOWN_TALL: f64 = 0.7;
/// The widest a line gets, as a share of the width.
const WIDE: f64 = 0.8;
/// A line's height, in sizes, as the font sets it by itself.
const LINE: f64 = 1.25;
/// A letter's width, in sizes, in a line of average words.
const LETTER: f64 = 0.55;
/// The most lines a cue made of single words takes.
const LINES: f64 = 2.0;
/// The most letters of a line that is read at a glance.
const LINE_LETTERS: f64 = 42.0;

/// Words shown together, from one time to another, in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    /// When they come.
    pub start: f64,
    /// When they go.
    pub end: f64,
    /// The words, a line break between lines.
    pub text: String,
}

/// What a caption file holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Captions {
    /// Cues, as their maker broke them.
    Cues(Vec<Cue>),
    /// Single words, each with its time.
    Words(Vec<Cue>),
}

/// Reads a caption file: SubRip (`.srt`) or WebVTT (`.vtt`), or JSON that
/// gives each word or each sentence its `start` and `end` in seconds.
/// Told apart by what it holds, not by its name.
///
/// # Errors
/// A syntax diagnostic naming the line that cannot be read, or an
/// invalid-value one when it holds no words.
pub fn read(text: &str) -> Result<Captions> {
    let text = text.trim_start_matches('\u{feff}');
    let captions = match text.trim_start().starts_with(['{', '[']) {
        true => grouped::read(text)?,
        false => Captions::Cues(timed::read(text)?),
    };
    let (Captions::Cues(cues) | Captions::Words(cues)) = &captions;
    match cues.is_empty() {
        true => Err(Diagnostic::new(Kind::Invalid, "the file holds no captions")
            .expected("an SRT or WebVTT file, or JSON words with their `start` and `end`")),
        false => Ok(captions),
    }
}

/// What [`lay`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct Laid {
    /// The scene with the captions in it.
    pub scene: Value,
    /// How many cues there are.
    pub cues: usize,
    /// When the first comes, in seconds of the scene.
    pub from: f64,
    /// When the last goes.
    pub to: f64,
    /// Whether the layer was there already and kept its look.
    pub kept: bool,
}

/// Lays `captions` into the scene `doc` as the text layer `id`, its time 0
/// at the scene's time `at`, grouped by `grouping` when they are single
/// words. A text layer of that id keeps its look and place, and gets these
/// words in place of its own; without one, a layer is added on top, centred
/// low on the canvas.
///
/// # Errors
/// When `at` is no time, the layer `id` is there and is no text layer, `grouping` asks for
/// words the file does not time, or the scene would not read.
pub fn lay(
    doc: &Document,
    captions: Captions,
    id: &str,
    at: &str,
    grouping: Grouping,
) -> Result<Laid> {
    let at = at.parse::<Time>()?.to_frames(doc.scene().root.fps) / doc.scene().root.fps;
    let canvas = doc.scene().root.size;
    let (width, height) = (f64::from(canvas.width), f64::from(canvas.height));
    let tall = height > width;
    let (size, down) = match tall {
        true => (width * SIZE_TALL, height * DOWN_TALL),
        false => (height * SIZE, height * DOWN),
    };
    let size = size.round().max(1.0);
    let wide = (width * WIDE).min(LINE_LETTERS * size * LETTER);
    let letters = wide / (size * LETTER);
    let cues = match captions {
        Captions::Words(words) => grouped::cues(&words, grouping, (letters * LINES) as usize),
        Captions::Cues(cues) if grouping == Grouping::Lines => cues,
        Captions::Cues(_) => {
            return Err(Diagnostic::new(
                Kind::Invalid,
                "the file times its lines and not each word, so it cannot be cut into fewer",
            )
            .expected("JSON that gives each word its `start` and `end`"));
        }
    };
    let keys = keys(&cues);
    let first = cues
        .first()
        .map_or_else(String::new, |cue| cue.text.clone());
    let offset = json!(seconds(at));

    let mut scene = doc.raw().clone();
    let layers = scene
        .get_mut(key::LAYERS)
        .and_then(Value::as_array_mut)
        .ok_or_else(|| Diagnostic::new(Kind::Missing, "the scene has no `layers`"))?;
    let there = layers
        .iter_mut()
        .find(|layer| layer.get(key::ID).and_then(Value::as_str) == Some(id));
    let kept = there.is_some();
    match there {
        Some(layer) => rewrite(layer, id, &first, keys, offset)?,
        None => layers.push(json!({
            (key::ID): id,
            (key::TEXT): first,
            (key::FONT): format!("Inter Variable {size} 700"),
            (key::FILL): "#FFFFFF",
            (key::STYLE): {"align": "center"},
            "position": [(width / 2.0).round(), down.round()],
            "anchor": [0, 0],
            (key::FIT): format!(
                "wrap {}x{}",
                wide.round(),
                (size * LINE * 3.0).round()
            ),
            (key::FINISH): [{
                "shadow": 0,
                "size": (size * 0.35).round().max(1.0),
                "spread": 0.3,
                "opacity": 0.7
            }],
            (key::OFFSET): offset,
            (key::ANIM): {(key::TEXT): keys}
        })),
    }
    Document::from_value(scene.clone())?;
    Ok(Laid {
        scene,
        cues: cues.len(),
        from: at + cues.first().map_or(0.0, |cue| cue.start),
        to: at + cues.iter().map(|cue| cue.end).fold(0.0, f64::max),
        kept,
    })
}

/// Gives the text layer `layer` the words `keys` in place of its own, and
/// leaves the rest of it as it is.
fn rewrite(layer: &mut Value, id: &str, first: &str, keys: Value, offset: Value) -> Result<()> {
    let layer = layer
        .as_object_mut()
        .filter(|layer| layer.contains_key(key::TEXT))
        .ok_or_else(|| {
            Diagnostic::new(Kind::Conflict, format!("the layer `{id}` is no text layer"))
                .expected("`--id` with another name, or the name of a text layer")
        })?;
    layer.insert(key::TEXT.to_owned(), json!(first));
    layer.insert(key::OFFSET.to_owned(), offset);
    let anim = layer
        .entry(key::ANIM)
        .or_insert_with(|| Value::Object(Map::new()));
    if let Some(anim) = anim.as_object_mut() {
        anim.insert(key::TEXT.to_owned(), keys);
    }
    Ok(())
}

/// The keys of the words that show `cues`, in order of time: at each time a
/// cue comes or goes, those shown then, one above another where several are.
fn keys(cues: &[Cue]) -> Value {
    let mut times: Vec<f64> = cues.iter().flat_map(|cue| [cue.start, cue.end]).collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let mut keys: Vec<(f64, String)> = Vec::new();
    for time in times {
        let shown: Vec<&str> = cues
            .iter()
            .filter(|cue| cue.start <= time && time < cue.end)
            .map(|cue| cue.text.as_str())
            .collect();
        let words = shown.join("\n");
        if keys.last().is_none_or(|(_, before)| *before != words) {
            keys.push((time, words));
        }
    }
    // The first key's words hold before it too.
    if keys.first().is_some_and(|(time, _)| *time > 0.0) {
        keys.insert(0, (0.0, String::new()));
    }
    keys.into_iter()
        .map(|(time, words)| json!([seconds(time), words]))
        .collect()
}

/// A time as the scene writes it, to the millisecond.
fn seconds(time: f64) -> String {
    format!("{}s", (time * 1000.0).round() / 1000.0)
}

#[cfg(test)]
#[path = "../tests/unit/captions.rs"]
mod tests;
