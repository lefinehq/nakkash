//! The written form of every key the format's tables list but do not
//! describe: one row per key of a scene, a composition, a layer and a text
//! style, in the tables' own order ([D103]).
//!
//! The registries say what a property holds; nothing says how `rect`,
//! `at`, `span` or `font` are written but their grammars. A row names the
//! [`Form`] the generator draws for its key, how often an optional key is
//! written, or why the key is left out. A test holds each table to the
//! format's list of keys, so a new key fails it until it has a row.
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md

use nakkash_format::shorthand::MATTE_MODES;
use nakkash_format::text::{
    ALIGNS, ANCHORS_BY, CAPS, COMPOSERS, KERNINGS, MISSING_GLYPHS, OUTLINES, PAINT_ORDERS,
    PAINTS_ACROSS, SCRIPTS, STROKE_CAPS, STROKE_JOINS, STROKE_SPACES,
};
use nakkash_format::{BLEND_MODES, key};

/// How a key's value is written.
#[derive(Debug, Clone, Copy)]
pub enum Form {
    /// The format version, `1`.
    Version,
    /// A canvas size, `<width>x<height>`.
    Size,
    /// Frames per second.
    Fps,
    /// A length in frames, `<n>f`.
    Dur,
    /// A colour, `#RRGGBB`.
    Colour,
    /// A shutter, `<angle> [<phase> [<samples>]]`.
    Shutter,
    /// The compositions, each drawn from the composition table.
    Comps,
    /// A list of layers, each drawn from the layer table.
    Layers,
    /// A layer's id, unique in its list.
    Id,
    /// A line or two of words.
    Text,
    /// A rectangle, `<width>x<height> [r<radius>]`.
    Rect,
    /// A list of items of the kinds the key holds (`tree::ITEM_LISTS`).
    Items,
    /// The id of a composition of the scene.
    CompRef,
    /// `true`: a content that is only a flag (`pivot`, `camera`).
    True,
    /// A bone, `<length> [limit <min> <max>]`.
    Bone,
    /// `true` or `false`.
    Flag,
    /// `true`, `false` or an angle in degrees.
    Slant,
    /// Kerns by pair of characters, `{"AT": -80}`.
    PairKerns,
    /// A font, `<family> <size> [<weight>]`.
    Font,
    /// An object of text style keys, each from the style table.
    Style,
    /// A list of character styles, each over a range of the text.
    Runs,
    /// A list of paragraph styles, one for each paragraph in turn.
    Paragraphs,
    /// A size `[width, height]`.
    Box,
    /// How a text fits, `shrink <w>x<h>` or `wrap <w>x<h>`.
    Fit,
    /// A place, `<x> <y>`, each px or `center`.
    At,
    /// An entrance, `<preset> [<n>px] [<n>f] [<curve>] [@<time>]`, which
    /// on a text may run over its parts, `word stagger 3f`.
    Entrance,
    /// An exit, written as an entrance is; it moves the whole layer, as an
    /// exit cannot move a text's parts.
    Exit,
    /// Tracks of the layer's properties.
    Anim,
    /// The id of an earlier layer of the same list.
    Parent,
    /// A stretch of the layer's time, `<start>-<end>f`.
    Span,
    /// A time, `<n>f`.
    Offset,
    /// A factor above zero.
    Stretch,
    /// An earlier layer of the same list and a mode, `<id> <mode>`.
    Matte,
    /// One of a list of names.
    Choice(fn() -> Vec<&'static str>),
    /// A number from the first to the second, inclusive.
    Number(f64, f64),
    /// `auto` or a number of px.
    Leading,
    /// The lengths of dashes and gaps, in px.
    Dashes,
    /// A point of two fractions from -1 to 1.
    Fraction,
}

/// Whether and how a key is drawn.
#[derive(Debug, Clone, Copy)]
pub enum Use {
    /// Drawn with this chance, or always when the format requires the key.
    Draw(Form, f64),
    /// What a layer draws: one of these is chosen for each layer.
    Content(Form),
    /// Never drawn, for this reason.
    Left(&'static str),
}

/// One key and how it is drawn.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    /// The key.
    pub key: &'static str,
    /// How it is drawn.
    pub use_: Use,
    /// Keys it is drawn only beside: `adjust` lays the layer's `fx`.
    pub needs: &'static [&'static str],
    /// Keys it is never drawn beside, either way round: `at` and
    /// `position` both place a layer.
    pub apart: &'static [&'static str],
    /// Contents it is never drawn on, beyond what `ONLY_ON` says: a pivot
    /// has nothing for a finish to land on.
    pub not_on: &'static [&'static str],
}

impl Row {
    /// The row, drawn only beside `keys`.
    const fn needs(self, keys: &'static [&'static str]) -> Row {
        Row {
            needs: keys,
            ..self
        }
    }

    /// The row, never drawn beside `keys`.
    const fn apart(self, keys: &'static [&'static str]) -> Row {
        Row {
            apart: keys,
            ..self
        }
    }

    /// The row, never drawn on `contents`.
    const fn not_on(self, contents: &'static [&'static str]) -> Row {
        Row {
            not_on: contents,
            ..self
        }
    }
}

const fn of(key: &'static str, use_: Use) -> Row {
    Row {
        key,
        use_,
        needs: &[],
        apart: &[],
        not_on: &[],
    }
}

const fn draw(key: &'static str, form: Form, chance: f64) -> Row {
    of(key, Use::Draw(form, chance))
}

const fn content(key: &'static str, form: Form) -> Row {
    of(key, Use::Content(form))
}

const fn left(key: &'static str, why: &'static str) -> Row {
    of(key, Use::Left(why))
}

/// The contents a finish does not land on: those that draw nothing of
/// their own, and spheres, which have no outline in a plane (D160).
const NO_FINISH: &[&str] = &[
    key::PIVOT,
    key::CAMERA,
    key::LIGHT,
    key::BONE,
    key::AUDIO,
    key::SPHERE,
];

/// Names out of a table of named values.
fn names<T>(table: &[(&'static str, T)]) -> Vec<&'static str> {
    table.iter().map(|(name, _)| *name).collect()
}

/// Why the keys of media are left out.
const MEDIA: &str = "reads a media file; drawn from a folder of fixtures once one is given";

/// The scene keys, in `SCENE_KEYS` order.
pub const SCENE: [Row; 17] = [
    draw(key::NAKKASH, Form::Version, 1.0),
    draw(key::SIZE, Form::Size, 1.0),
    draw(key::FPS, Form::Fps, 0.5),
    draw(key::DUR, Form::Dur, 1.0),
    draw(key::BG, Form::Colour, 0.7),
    draw(key::SHUTTER, Form::Shutter, 0.15),
    left(
        key::LABELS,
        "names moments; spans and offsets are drawn in frames instead",
    ),
    left(
        key::PRESETS,
        "a scene's own presets; entrances draw the built-in ones",
    ),
    left(
        key::STYLES,
        "styles that layers inherit; a layer's own style is drawn instead",
    ),
    left(key::EASES, "named curves; keys draw the built-in curves"),
    left(
        key::FONTS,
        "font files; text is set in the built-in faces, which need no file",
    ),
    left(
        key::SLOTS,
        "a template's inputs, which change no frame until they are filled",
    ),
    left(key::ROLES, "names layers for agents; changes no frame"),
    left(
        key::LOCKS,
        "keeps agents' edits off layers; changes no frame",
    ),
    left(key::LOOKS, "names looks for agents; changes no frame"),
    draw(key::COMPS, Form::Comps, 0.3),
    draw(key::LAYERS, Form::Layers, 1.0),
];

/// The composition keys, in `COMP_KEYS` order.
pub const COMP: [Row; 8] = [
    draw(key::SIZE, Form::Size, 1.0),
    draw(key::FPS, Form::Fps, 0.2),
    draw(key::DUR, Form::Dur, 1.0),
    draw(key::BG, Form::Colour, 0.4),
    draw(key::SHUTTER, Form::Shutter, 0.1),
    left(
        key::LABELS,
        "names moments; spans and offsets are drawn in frames instead",
    ),
    left(
        key::SLOTS,
        "a template's inputs, which change no frame until they are filled",
    ),
    draw(key::LAYERS, Form::Layers, 1.0),
];

/// The layer keys, in `LAYER_KEYS` order. Its properties are drawn from
/// the layer registry, not from here.
pub const LAYER: [Row; 56] = [
    draw(key::ID, Form::Id, 1.0),
    left(
        key::INHERITS,
        "names styles of the scene's `styles`, which are left out",
    ),
    content(key::TEXT, Form::Text),
    content(key::RECT, Form::Rect),
    content(key::SHAPES, Form::Items),
    content(key::COMP, Form::CompRef),
    left(
        key::OVERRIDES,
        "addresses into the instance's composition; not drawn yet",
    ),
    left(key::IMAGE, MEDIA),
    left(key::VIDEO, MEDIA),
    left(key::AUDIO, MEDIA),
    content(key::PIVOT, Form::True),
    content(key::CAMERA, Form::True),
    content(
        key::LIGHT,
        Form::Choice(|| nakkash_format::light::light_kind_names().collect()),
    ),
    // Only on a light whose kind fades, which `fits::key` asks.
    draw(
        key::FALLOFF,
        Form::Choice(|| nakkash_format::light::falloff_names().collect()),
        0.5,
    ),
    // A sphere's radius rests in `sphere`, so `radius` only animates it
    // (D160).
    content(key::SPHERE, Form::Number(4.0, 240.0)).apart(&["radius"]),
    // A solid's bevel profile shapes its bevel (D161).
    draw(
        key::BEVEL_SHAPE,
        Form::Choice(|| nakkash_format::solid::bevel_shape_names().collect()),
        0.5,
    )
    .needs(&["bevel"]),
    content(key::BONE, Form::Bone),
    draw(key::FONT, Form::Font, 0.5),
    draw(key::FILL, Form::Colour, 0.7),
    draw(key::STYLE, Form::Style, 0.3),
    draw(key::RUNS, Form::Runs, 0.2),
    draw(key::PARAGRAPHS, Form::Paragraphs, 0.1),
    draw(key::BOX, Form::Box, 0.2),
    left(key::CROP, MEDIA),
    left(key::CONTINUOUS, MEDIA),
    draw(key::FIT, Form::Fit, 0.15),
    left(key::ALPHA, MEDIA),
    left(key::FRAME_RATE, MEDIA),
    left(key::CUTOUT, MEDIA),
    left(key::TRACKS, MEDIA),
    draw(key::ANIMATE, Form::Items, 0.3),
    draw(key::AT, Form::At, 0.4).apart(&["position", "target"]),
    draw(key::IN, Form::Entrance, 0.3),
    draw(key::OUT, Form::Exit, 0.2),
    draw(key::ANIM, Form::Anim, 0.6),
    draw(key::PARENT, Form::Parent, 0.25),
    left(
        key::IK,
        "a chain needs a bone whose parent is a bone and a target outside it; not drawn yet",
    ),
    draw(key::SPAN, Form::Span, 0.25),
    draw(key::OFFSET, Form::Offset, 0.1),
    draw(key::STRETCH, Form::Stretch, 0.1),
    // A sphere has no outline in a plane to cut or land on (D160).
    draw(key::MASK, Form::Items, 0.2).not_on(&[key::SPHERE]),
    draw(key::FX, Form::Items, 0.35),
    draw(key::FINISH, Form::Items, 0.15)
        .not_on(NO_FINISH)
        .apart(&[key::ADJUST]),
    draw(key::ADJUST, Form::Flag, 0.05).needs(&[key::FX]),
    draw(key::COLLAPSE, Form::Flag, 0.4).apart(&[key::ADJUST]),
    draw(key::HIDDEN, Form::Flag, 0.03),
    draw(key::MATTE, Form::Matte, 0.15),
    left(
        key::DUCK,
        "names layers of the list that play a sound file, which no scene drawn here has",
    ),
    draw(key::BLEND, Form::Choice(|| BLEND_MODES.to_vec()), 0.2),
    draw(key::MBLUR, Form::Flag, 0.2),
    draw(key::THREE_D, Form::Flag, 0.15).not_on(&[key::CAMERA, key::LIGHT, key::SPHERE, key::BONE]),
    // `camera` needs a 3D layer and `path` no camera `target` (D129); a
    // flat layer turning along its path is valid on every other layer.
    draw(key::AUTO_ORIENT, Form::Choice(|| vec!["off", "path"]), 0.1)
        .not_on(&[key::CAMERA, key::LIGHT]),
    left(
        key::ALONG,
        "names a shape item or mask of another layer of the list; not drawn yet",
    ),
    left(
        key::CHECK,
        "tells `check` what a layer breaks on purpose; it draws nothing",
    ),
    left(
        key::SEEN_BY,
        "names camera layers of the list; not drawn yet",
    ),
    left(
        key::HIDDEN_FROM,
        "names camera layers of the list; not drawn yet",
    ),
];

/// The modes a matte is read in.
pub fn matte_modes() -> Vec<&'static str> {
    names(&MATTE_MODES)
}

/// Language tags a text may be set in, Latin and not.
const LANGS: [&str; 6] = ["en", "tr", "de", "pt-BR", "ar", "ja"];

/// The text style keys, in `STYLE_KEYS` order.
pub const STYLE: [Row; 42] = [
    draw("font", Form::Font, 0.3),
    draw("italic", Form::Flag, 0.2),
    draw("fill", Form::Colour, 0.4),
    draw("stroke", Form::Colour, 0.2),
    draw("stroke-width", Form::Number(0.0, 12.0), 0.2),
    draw("stroke-join", Form::Choice(|| names(&STROKE_JOINS)), 0.1),
    draw("stroke-space", Form::Choice(|| names(&STROKE_SPACES)), 0.05),
    draw("stroke-dash", Form::Dashes, 0.1),
    draw("stroke-cap", Form::Choice(|| names(&STROKE_CAPS)), 0.1),
    draw("paint", Form::Choice(|| names(&PAINT_ORDERS)), 0.1),
    draw("tracking", Form::Number(-200.0, 800.0), 0.3),
    draw("kerning", Form::Choice(|| names(&KERNINGS)), 0.1),
    draw("optical-pairs", Form::PairKerns, 0.1),
    draw("horizontal-scale", Form::Number(0.25, 3.0), 0.15),
    draw("vertical-scale", Form::Number(0.25, 3.0), 0.15),
    draw("leading", Form::Leading, 0.2),
    draw("baseline", Form::Number(-30.0, 30.0), 0.1),
    draw("caps", Form::Choice(|| names(&CAPS)), 0.15),
    draw("script", Form::Choice(|| names(&SCRIPTS)), 0.1),
    draw("faux-bold", Form::Flag, 0.1),
    draw("faux-italic", Form::Slant, 0.1),
    draw("outlines", Form::Choice(|| names(&OUTLINES)), 0.05),
    draw(
        "missing-glyphs",
        Form::Choice(|| names(&MISSING_GLYPHS)),
        0.05,
    ),
    draw("lang", Form::Choice(|| LANGS.to_vec()), 0.1),
    draw("align", Form::Choice(|| names(&ALIGNS)), 0.3),
    draw("indent-first", Form::Number(-40.0, 60.0), 0.1),
    draw("indent-start", Form::Number(0.0, 60.0), 0.1),
    draw("indent-end", Form::Number(0.0, 60.0), 0.1),
    draw("space-before", Form::Number(0.0, 60.0), 0.1),
    draw("space-after", Form::Number(0.0, 60.0), 0.1),
    draw("auto-leading", Form::Number(0.0, 3.0), 0.1),
    draw("composer", Form::Choice(|| names(&COMPOSERS)), 0.05),
    draw("anchor-by", Form::Choice(|| names(&ANCHORS_BY)), 0.2),
    draw("anchor-align", Form::Fraction, 0.15),
    left(
        "path",
        "names one of the layer's masks, which a generated text layer has no id for",
    ),
    draw("path-reverse", Form::Flag, 0.05),
    draw("path-perpendicular", Form::Flag, 0.05),
    draw("path-force-align", Form::Flag, 0.05),
    left(
        "path-margins",
        "does nothing without `path`, which is never drawn",
    ),
    draw("paint-across", Form::Choice(|| names(&PAINTS_ACROSS)), 0.1),
    left("box", "is an object, which no form here draws"),
    left("gradient", "is an object, which no form here draws"),
];

/// The row of `key` in `table`.
pub fn row<'a>(table: &'a [Row], key: &str) -> Option<&'a Row> {
    table.iter().find(|row| row.key == key)
}

#[cfg(test)]
#[path = "../../tests/unit/generate/forms.rs"]
mod tests;
