//! Captions: a file of timed words ([`read`]) laid into a scene as one text
//! layer whose words are keyed ([`lay`], [D537]).
//!
//! [D537]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D537-a-caption-file-becomes-a-text-layer.md

mod grouped;
mod timed;

use nakkash_format::units::Time;
use nakkash_format::{Diagnostic, Document, Kind, Result, key};
use nakkash_text::{FontSet, Slant, Typesetter, glance_width, is_korean, rough_width};
use serde_json::{Map, Value, json};

use crate::geometry::missing_glyphs;
use crate::vary::typeface::nearest;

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
/// The most lines a cue made of single words takes.
const LINES: f64 = 2.0;
/// The most lines any cue takes: one with more is set smaller.
const MOST_LINES: f64 = 3.0;
/// How far up from the foot of the canvas the last line ends at least, as a
/// share of the height: the title-safe area `check` measures.
const FOOT: f64 = 0.05;
/// How far below its baseline a line goes, in sizes.
const BELOW: f64 = 0.3;
/// The family captions are set in when it has their characters.
const FAMILY: &str = "Inter Variable";
/// The weight captions are set in, or the nearest the family has.
const WEIGHT: u16 = 700;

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

/// How [`lay`] lays captions.
#[derive(Debug, Clone, Copy)]
pub struct Laying<'a> {
    /// The text layer they become.
    pub id: &'a str,
    /// When in the scene the captions' time 0 is.
    pub at: &'a str,
    /// How single words are put together.
    pub grouping: Grouping,
    /// The family a new layer is set in; one that has the characters when
    /// not said ([`family`]).
    pub font: Option<&'a str>,
    /// The fonts the scene loads.
    pub fonts: &'a FontSet,
}

/// Lays `captions` into the scene `doc` as `laying` says. A text layer of
/// its id keeps its look and place, and gets these words in place of its
/// own; without one, a layer is added on top, centred low on the canvas.
///
/// # Errors
/// When its time is no time, the layer is there and is no text layer, its
/// grouping asks for words the file does not time, no font has the words'
/// characters, or the scene would not read.
pub fn lay(doc: &Document, captions: Captions, laying: &Laying<'_>) -> Result<Laid> {
    let Laying {
        id, at, grouping, ..
    } = *laying;
    let at = at.parse::<Time>()?.to_frames(doc.scene().root.fps) / doc.scene().root.fps;
    let canvas = doc.scene().root.size;
    let (width, height) = (f64::from(canvas.width), f64::from(canvas.height));
    let tall = height > width;
    let (size, down) = match tall {
        true => (width * SIZE_TALL, height * DOWN_TALL),
        false => (height * SIZE, height * DOWN),
    };
    let size = size.round().max(1.0);
    let (Captions::Cues(read) | Captions::Words(read)) = &captions;
    let words = read.iter().fold(String::new(), |all, cue| all + &cue.text);
    let wide = (width * WIDE).min(glance_width(&words) * size);
    let cues = match captions {
        Captions::Words(words) => grouped::cues(&words, grouping, wide * LINES / size),
        Captions::Cues(cues) if grouping == Grouping::Lines => cues,
        Captions::Cues(_) => {
            return Err(Diagnostic::new(
                Kind::Invalid,
                "the file times its lines and not each word, so it cannot be cut into fewer",
            )
            .expected("JSON that gives each word its `start` and `end`"));
        }
    };
    // A cue of many lines starts higher, so that its last stays on screen.
    let lines = |cue: &Cue| -> f64 {
        let lines = cue.text.split('\n');
        lines
            .map(|line| (rough_width(line) * size / wide).ceil().max(1.0))
            .sum()
    };
    let lines = cues.iter().map(lines).fold(1.0, f64::max).min(MOST_LINES);
    let below = ((lines - 1.0) * LINE + BELOW) * size;
    let down = down.min(height * (1.0 - FOOT) - below);
    let mut style = json!({"align": "center"});
    if is_korean(&words) {
        // Korean breaks at its spaces when it is said to be Korean.
        style["lang"] = json!("ko");
    }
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
            (key::FONT): font(laying, &words, size)?,
            (key::FILL): "#FFFFFF",
            (key::STYLE): style,
            "position": [(width / 2.0).round(), down.round()],
            "anchor": [0, 0],
            (key::FIT): format!(
                "wrap {}x{}",
                wide.round(),
                (size * LINE * MOST_LINES).round()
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
    let laid = Document::from_value(scene.clone())?;
    let missing = missing_glyphs(
        laid.scene(),
        &id.parse()?,
        &mut Typesetter::new(laying.fonts.clone()),
    )?;
    if !missing.is_empty() {
        let missing = named(&words, |c| missing.contains(&c));
        return Err(Diagnostic::new(
            Kind::Invalid,
            format!("the font of the layer `{id}` has no glyph for `{missing}`"),
        )
        .expected(FONT_EXPECTED));
    }
    Ok(Laid {
        scene,
        cues: cues.len(),
        from: at + cues.first().map_or(0.0, |cue| cue.start),
        to: at + cues.iter().map(|cue| cue.end).fold(0.0, f64::max),
        kept,
    })
}

/// What a caption's font must be.
const FONT_EXPECTED: &str = "a font with every character of the captions: add its file to the \
                             scene's `fonts`, and name its family with `--font` or in the layer";

/// The most characters without a glyph that are named.
const NAMED: usize = 8;

/// The first [`NAMED`] characters of `words` that `missing` picks, each once,
/// in the order they are read.
fn named(words: &str, missing: impl Fn(char) -> bool) -> String {
    let mut named = Vec::new();
    for c in words.chars().filter(|&c| missing(c)) {
        if named.len() < NAMED && !named.contains(&c) {
            named.push(c);
        }
    }
    named.into_iter().collect()
}

/// The font a new layer of the words `words` is set in at `size`, as a scene
/// writes it: of the family `laying` names, else the first that has all
/// their characters, [`FAMILY`] and then the scene's own in the order they
/// are loaded.
fn font(laying: &Laying<'_>, words: &str, size: f64) -> Result<String> {
    let faces = || {
        let upright = |face: &&nakkash_text::Face| face.slant == Slant::Normal;
        laying.fonts.faces().iter().filter(upright)
    };
    let family = match laying.font {
        Some(name) => faces()
            .find(|face| nakkash_text::name_key(&face.family) == nakkash_text::name_key(name))
            .ok_or_else(|| {
                let mut names: Vec<&str> = faces().map(|face| face.family.as_str()).collect();
                names.dedup();
                Diagnostic::unknown("font", name, names)
            })?,
        None => faces()
            .filter(|face| face.family == FAMILY)
            .chain(faces())
            .find(|face| face.covers(words))
            .ok_or_else(|| {
                let missing = named(words, |c| {
                    !faces().any(|face| face.covers(c.encode_utf8(&mut [0; 4])))
                });
                Diagnostic::new(
                    Kind::Invalid,
                    match missing.is_empty() {
                        true => "no font of the scene has all the captions' characters".to_owned(),
                        false => format!("no font of the scene has a glyph for `{missing}`"),
                    },
                )
                .expected(FONT_EXPECTED)
            })?,
    };
    let weights: Vec<u16> = faces()
        .filter(|face| face.family == family.family)
        .map(|face| face.weight.round() as u16)
        .collect();
    Ok(format!(
        "{} {size} {}",
        family.family,
        nearest(&weights, WEIGHT)
    ))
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
