//! Draws a value of a [`Form`], as the scene writes it, for a key at a
//! [`Place`]: the canvas it lands on, the frames it lasts, the layers and
//! compositions it may name.
//!
//! The forms that hold forms of their own (items, tracks, styles) are drawn
//! by [`super::items`], [`super::tracks`] and
//! [`style`]; the compositions and layers are left empty here and filled by
//! the generator, which validates each layer as it adds it.

use nakkash_format::item::ANIMATORS;
use nakkash_format::preset::builtin_presets;
use nakkash_format::text::{STYLE_KEYS, Setter};
use nakkash_format::{NAMED_CURVES, PART_PROPS};
use serde_json::{Map, Value, json};

use super::forms::{self, Form, STYLE, Use};
use super::rng::Rng;
use super::{items, tracks, values};

/// The family of the faces built into the engine, which need no file and
/// no fetch.
pub const FAMILY: &str = "Inter Variable";

/// Words a text is set from: Latin, with marks, and Greek and Cyrillic,
/// all of which the built-in faces cover. A script they do not cover is
/// refused when a run names their font, so it is left out.
const WORDS: [&str; 13] = [
    "Away",
    "the",
    "quick",
    "brown",
    "fox",
    "ŞIK",
    "çağ",
    "Öl",
    "naïve",
    "Привет",
    "1234",
    "AVAWAY",
    "Ωμέγα",
];

/// The frame rates a scene or composition is drawn at.
const FPS: [i64; 6] = [10, 12, 24, 25, 30, 60];

/// Where a key is drawn: what it may name and the space it lands in.
#[derive(Debug, Clone)]
pub struct Place<'a> {
    /// The canvas or composition the layer is on, in px.
    pub extent: (f64, f64),
    /// The frames the scene or composition lasts.
    pub frames: i64,
    /// The ids of the layers before it in its list.
    pub earlier: &'a [String],
    /// The ids of the compositions it may show.
    pub comps: &'a [String],
    /// The content key of the layer.
    pub content: &'static str,
    /// The layer as drawn so far.
    pub layer: &'a Map<String, Value>,
    /// How deep in groups it is.
    pub depth: usize,
}

impl Place<'_> {
    /// The text the layer sets, or none.
    pub fn text(&self) -> &str {
        self.layer
            .get(nakkash_format::key::TEXT)
            .and_then(Value::as_str)
            .unwrap_or("")
    }
}

/// A value of `form` for `key` at `place`, or none when nothing of it can
/// be drawn there: a parent with no layer before it.
pub fn form(rng: &mut Rng, form: Form, key: &str, place: &Place) -> Option<Value> {
    let (w, h) = place.extent;
    let value = match form {
        Form::Version => json!(1),
        Form::Size => json!(format!("{}x{}", 2 * rng.int(16, 160), 2 * rng.int(16, 160))),
        Form::Fps => json!(rng.pick(&FPS).copied().unwrap_or(24)),
        Form::Dur => json!(format!("{}f", rng.int(2, place.frames.max(2)))),
        Form::Colour => values::colour(rng),
        Form::Shutter => shutter(rng),
        Form::Comps => json!({}),
        Form::Layers => json!([]),
        Form::Id => json!(format!("l{}", place.earlier.len())),
        Form::Text => json!(text(rng)),
        Form::Rect => rect(rng, place.extent),
        Form::Items => Value::from(items::list(rng, key, place)?),
        Form::CompRef => json!(rng.pick(place.comps)?),
        Form::True => json!(true),
        Form::Bone => bone(rng),
        Form::Flag => json!(rng.chance(0.8)),
        Form::Slant => match rng.chance(0.5) {
            true => json!(rng.chance(0.8)),
            false => values::json(round(45.0 * rng.unit())),
        },
        Form::PairKerns => pair_kerns(rng),
        Form::Font => font(rng),
        Form::Style => Value::Object(style(rng, place, |key| !key.on_layer)),
        Form::Runs => runs(rng, place)?,
        Form::Paragraphs => paragraphs(rng, place)?,
        Form::Box => json!([rng.int(8, w as i64), rng.int(8, h as i64)]),
        Form::Fit => fit(rng, place),
        Form::At => json!(format!("{} {}", coord(rng, w), coord(rng, h))),
        Form::Entrance => behaviour(rng, place, place.content == nakkash_format::key::TEXT)?,
        Form::Exit => behaviour(rng, place, false)?,
        Form::Anim => Value::Object(tracks::anim(rng, &nakkash_format::property::LAYER, place)?),
        Form::Parent => json!(rng.pick(place.earlier)?),
        Form::Span => {
            let start = rng.int(0, place.frames - 1);
            json!(format!("{start}-{}f", rng.int(start + 1, place.frames + 4)))
        }
        Form::Offset => json!(format!("{}f", rng.int(-place.frames, place.frames))),
        Form::Stretch => values::json(rng.int(25, 400) as f64 / 100.0),
        Form::Matte => {
            let id = rng.pick(place.earlier)?;
            json!(format!("{id} {}", rng.pick(&forms::matte_modes())?))
        }
        Form::Choice(names) => json!(rng.pick(&names())?),
        Form::Number(lo, hi) => values::json(round(lo + (hi - lo) * rng.unit())),
        Form::Leading => match rng.chance(0.3) {
            true => json!("auto"),
            false => json!(rng.int(0, 80)),
        },
        Form::Dashes => json!([rng.int(0, 12), rng.int(1, 12)]),
        Form::Fraction => json!([fraction(rng), fraction(rng)]),
    };
    Some(value)
}

/// One to four words, now and then over two lines.
fn text(rng: &mut Rng) -> String {
    let words: Vec<&str> = (0..rng.int(1, 4))
        .filter_map(|_| rng.pick(&WORDS).copied())
        .collect();
    match rng.chance(0.2) && words.len() > 1 {
        true => format!("{}\n{}", words[0], words[1..].join(" ")),
        false => words.join(" "),
    }
}

/// A rectangle within the extent, now and then with round corners.
fn rect(rng: &mut Rng, (w, h): (f64, f64)) -> Value {
    let (rw, rh) = (rng.int(1, w as i64), rng.int(1, h as i64));
    match rng.chance(0.3) {
        true => json!(format!("{rw}x{rh} r{}", rng.int(0, rw.min(rh) / 2 + 2))),
        false => json!(format!("{rw}x{rh}")),
    }
}

/// A bone of 1 to 400 px, now and then with a limit up to a turn wide.
fn bone(rng: &mut Rng) -> Value {
    let length = rng.int(1, 400);
    match rng.chance(0.3) {
        true => {
            let min = rng.int(-180, 180);
            json!(format!("{length} limit {min} {}", min + rng.int(0, 359)))
        }
        false => json!(format!("{length}")),
    }
}

/// A font of the built-in faces, now and then with a weight.
fn font(rng: &mut Rng) -> Value {
    let size = rng.int(6, 72);
    match rng.chance(0.5) {
        true => json!(format!("{FAMILY} {size} {}", 100 * rng.int(1, 9))),
        false => json!(format!("{FAMILY} {size}")),
    }
}

/// Kerns for up to three pairs of the characters generated words use.
fn pair_kerns(rng: &mut Rng) -> Value {
    const CHARACTERS: [char; 6] = ['A', 'T', 'o', 'e', 'r', ' '];
    let pairs = (0..rng.int(0, 3)).filter_map(|_| {
        let pair = String::from_iter([*rng.pick(&CHARACTERS)?, *rng.pick(&CHARACTERS)?]);
        Some((pair, json!(rng.int(-200, 200))))
    });
    Value::Object(pairs.collect())
}

/// A shutter angle, now and then with a phase and a count of samples.
fn shutter(rng: &mut Rng) -> Value {
    let angle = rng.int(0, 720);
    match (rng.chance(0.5), rng.chance(0.5)) {
        (true, true) => json!(format!("{angle} {} {}", rng.int(-360, 360), rng.int(2, 8))),
        (true, false) => json!(format!("{angle} {}", rng.int(-360, 360))),
        _ => json!(format!("{angle}")),
    }
}

/// One axis of a place: px over the extent, now and then past it, or
/// `center`.
fn coord(rng: &mut Rng, extent: f64) -> String {
    match rng.chance(0.25) {
        true => "center".to_owned(),
        false => rng
            .int(-(extent as i64) / 4, extent as i64 * 5 / 4)
            .to_string(),
    }
}

/// How a text fits: `shrink` alone in a box, else a size to shrink or wrap
/// into.
fn fit(rng: &mut Rng, place: &Place) -> Value {
    let (w, h) = place.extent;
    match place.layer.contains_key(nakkash_format::key::BOX) {
        true => json!("shrink"),
        false => {
            let how = *rng.pick(&["shrink", "wrap"]).unwrap_or(&"shrink");
            json!(format!(
                "{how} {}x{}",
                rng.int(8, w as i64),
                rng.int(8, h as i64)
            ))
        }
    }
}

/// An entrance or exit: a built-in preset that moves only what fits the
/// layer, with a distance, a length, a curve and a start, each now and
/// then; when `parts`, now and then over the parts of a text, with a
/// preset that moves only what parts can (`PART_PROPS`).
fn behaviour(rng: &mut Rng, place: &Place, parts: bool) -> Option<Value> {
    let by_parts = parts && rng.chance(0.5);
    let movable = |spec: &nakkash_format::preset::PresetSpec| {
        !by_parts
            || spec
                .props
                .iter()
                .all(|(t, _)| PART_PROPS.contains(&t.prop.name()))
    };
    let presets: Vec<&str> = builtin_presets()
        .iter()
        .filter(|(_, spec)| super::fits::preset(spec, place.layer, place.content) && movable(spec))
        .map(|(name, _)| name.as_str())
        .collect();
    let mut words = vec![(*rng.pick(&presets)?).to_owned()];
    let frames = place.frames.max(2);
    let mut maybe = |rng: &mut Rng, word: String| {
        if rng.chance(0.4) {
            words.push(word);
        }
    };
    let px = format!("{}px", rng.int(0, 200));
    maybe(rng, px);
    let length = format!("{}f", rng.int(1, frames));
    maybe(rng, length);
    let curve = tracks::curve(rng);
    maybe(rng, curve);
    let at = format!("@{}f", rng.int(0, frames - 1));
    maybe(rng, at);
    let setting = |name: &str| -> &'static [&'static str] {
        ANIMATORS[0]
            .settings
            .iter()
            .find(|s| s.name == name)
            .map_or(&[], |s| s.choices)
    };
    if let Some(by) = rng.pick(setting("by")).filter(|_| by_parts) {
        words.push((*by).to_owned());
        words.push(format!("stagger {}f", rng.int(0, 6)));
        if let Some(order) = rng.pick(setting("order")).filter(|_| rng.chance(0.5)) {
            words.push((*order).to_owned());
        }
    }
    Some(json!(words.join(" ")))
}

/// A style object: each key `takes` allows, drawn by its row's chance.
pub fn style(
    rng: &mut Rng,
    place: &Place,
    takes: impl Fn(&nakkash_format::text::StyleKey) -> bool,
) -> Map<String, Value> {
    let mut style = Map::new();
    for (row, key) in STYLE.iter().zip(&STYLE_KEYS) {
        let Use::Draw(form, chance) = row.use_ else {
            continue;
        };
        if takes(key)
            && rng.chance(chance)
            && let Some(value) = self::form(rng, form, row.key, place)
        {
            style.insert(row.key.to_owned(), value);
        }
    }
    style
}

/// One to three character styles, each over a range of the text's
/// characters.
fn runs(rng: &mut Rng, place: &Place) -> Option<Value> {
    let chars = i64::try_from(place.text().chars().count())
        .ok()
        .filter(|n| *n > 0)?;
    let list: Vec<Value> = (0..rng.int(1, 3))
        .map(|_| {
            let mut style = style(rng, place, |k| matches!(k.set, Setter::Character(_)));
            let start = rng.int(0, chars - 1);
            style.insert(RANGE.to_owned(), json!([start, rng.int(start + 1, chars)]));
            Value::Object(style)
        })
        .collect();
    Some(Value::from(list))
}

/// A style for each of the text's first paragraphs, one to as many as
/// it has, which its line breaks end.
fn paragraphs(rng: &mut Rng, place: &Place) -> Option<Value> {
    let count = i64::try_from(place.text().split('\n').count()).ok()?;
    let list: Vec<Value> = (0..rng.int(1, count))
        .map(|_| Value::Object(style(rng, place, |k| matches!(k.set, Setter::Paragraph(_)))))
        .collect();
    Some(Value::from(list))
}

/// The key of a run that names the characters it styles.
const RANGE: &str = "range";

/// A fraction from -1 to 1, to two decimals.
fn fraction(rng: &mut Rng) -> Value {
    values::json(round(2.0 * rng.unit() - 1.0))
}

/// `n` to two decimals.
fn round(n: f64) -> f64 {
    (n * 100.0).round() / 100.0
}

/// Every curve a key may name: the named ones, then each shape of each
/// family.
pub fn curve_names() -> Vec<String> {
    let named = NAMED_CURVES.iter().map(|(name, _)| (*name).to_owned());
    let shaped = nakkash_format::SHAPES.iter().flat_map(|(shape, _)| {
        nakkash_format::FAMILIES
            .iter()
            .map(move |(family, _)| format!("{shape}-{family}"))
    });
    named.chain(shaped).collect()
}

#[cfg(test)]
#[path = "../../tests/unit/generate/draw.rs"]
mod tests;
