//! What a `.json` or `.lottie` file holds, as the format says it: frames as
//! frames, percents as percents, and every shape and effect under the code
//! the file gives it. It derives `Serialize`, so `nakkash inspect --json`
//! prints it as it is.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::format::Embedded;
use crate::model::Path;

/// A file: one animation, or the several of a `.lottie`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct File {
    /// Its animations, in its own order.
    pub animations: Vec<Animation>,
    /// The pictures and sounds inside the file.
    #[serde(skip)]
    pub embedded: Vec<Embedded>,
}

/// One animation.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Animation {
    /// The name the file gives it, or its name in the archive.
    pub name: String,
    /// The version of the exporter it was written by.
    pub version: Option<String>,
    /// Frames a second.
    pub frame_rate: f64,
    /// The first frame.
    pub first: f64,
    /// The frame it ends before.
    pub last: f64,
    /// Its width and height, in px.
    pub size: [f64; 2],
    /// Its layers, the top one first.
    pub layers: Vec<Layer>,
    /// The compositions, pictures and sounds its layers show.
    pub assets: Vec<Asset>,
    /// The fonts its texts name.
    pub fonts: Vec<Font>,
    /// The outlines of the characters its texts show.
    pub glyphs: Vec<Glyph>,
    /// Its markers.
    pub markers: Vec<Marker>,
    /// The values it lets a player set.
    pub slots: Vec<Slot>,
    /// What the reader does not know, by where it is, and how often.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub skipped: BTreeMap<String, usize>,
    /// What the reader could not follow.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<Problem>,
}

/// Something the reader could not follow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// Where it is.
    pub at: String,
    /// What it is, and what stands in its place.
    pub what: String,
}

/// A composition, picture or sound that layers show.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Asset {
    /// What layers name it by.
    pub id: String,
    /// Its name.
    pub name: Option<String>,
    /// What it is.
    #[serde(flatten)]
    pub kind: AssetKind,
}

/// What an [`Asset`] is.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    /// A composition of these layers, the top one first.
    Layers(Vec<Layer>),
    /// A file.
    File {
        /// Its path beside the animation, or the name it is embedded under.
        path: String,
        /// Its size, for a picture.
        size: [f64; 2],
    },
}

/// A font a text names.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Font {
    /// The name texts use, its PostScript name.
    pub name: String,
    /// Its family.
    pub family: String,
    /// Its style.
    pub style: String,
    /// How far its letters rise, at a size of 100 px.
    pub ascent: Option<f64>,
}

/// The outline of one character of a font.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Glyph {
    /// The character, or several drawn as one.
    pub character: String,
    /// The family of its font.
    pub family: String,
    /// The style of its font.
    pub style: String,
    /// How far it moves the next character on, at a size of 100 px.
    pub advance: f64,
    /// Its outline, at a size of 100 px.
    #[serde(skip)]
    pub paths: Vec<Path>,
}

/// A named stretch of time.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Marker {
    /// Its first frame.
    pub frame: f64,
    /// How many frames it lasts.
    pub frames: f64,
    /// What it says.
    pub comment: String,
}

/// A value a player may set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Slot {
    /// What properties name it by.
    pub id: String,
}

/// One layer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Layer {
    /// Its name.
    pub name: String,
    /// The number other layers name it by.
    pub index: Option<i64>,
    /// The layer it hangs from, by number.
    pub parent: Option<i64>,
    /// The frame it shows from.
    pub first: f64,
    /// The frame it shows until.
    pub last: f64,
    /// The frame its composition starts on.
    pub start: f64,
    /// How much slower its composition plays.
    pub stretch: f64,
    /// It is switched off.
    pub hidden: bool,
    /// It is there only to cut other layers.
    pub cuts: bool,
    /// What cuts it.
    pub matte: Option<Matte>,
    /// The code of its blend mode.
    pub blend: i64,
    /// It is in space.
    pub three_d: bool,
    /// It turns along its path.
    pub oriented: bool,
    /// Where it sits: its properties by key.
    pub transform: Properties,
    /// The masks that cut it, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub masks: Vec<Mask>,
    /// Its effects, the first applied first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
    /// What it draws.
    pub content: Content,
}

/// The layer that cuts another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Matte {
    /// The code of how it cuts.
    pub mode: i64,
    /// Its number; without one it is the layer above.
    pub layer: Option<i64>,
}

/// What a layer draws.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Content {
    /// A composition.
    Composition {
        /// Its asset.
        asset: String,
        /// The size it is cut to.
        size: [f64; 2],
        /// The second of it that shows, where the file keys that.
        remap: Option<Box<Property>>,
    },
    /// A rectangle of one colour.
    Solid {
        /// Its size.
        size: [f64; 2],
        /// Its colour, as a web colour.
        color: String,
    },
    /// A picture.
    Image {
        /// Its asset.
        asset: String,
    },
    /// A sound.
    Sound {
        /// Its asset.
        asset: String,
    },
    /// Nothing: it carries other layers.
    Null,
    /// Shapes, the top one first.
    Shapes(Vec<Shape>),
    /// A text.
    Text(Box<Text>),
    /// Something the reader does not know, by its code.
    Other(i64),
}

/// Properties by the key the file gives each.
pub type Properties = BTreeMap<String, Property>;

/// A value, still or keyed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Property {
    /// The value.
    pub value: Track,
    /// The expression that gives it instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expression: Option<String>,
    /// The slot that gives it, by its id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
}

/// A value over time.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Track {
    /// One value at all times.
    Still(Raw),
    /// Keys, in the order of the file.
    Keys(Vec<Key>),
}

/// A value as the file writes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Raw {
    /// Numbers: one, a point, a colour or a gradient's stops.
    Numbers(Vec<f64>),
    /// A path.
    Path(Path),
}

/// One key.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Key {
    /// Its frame.
    pub frame: f64,
    /// Its value.
    pub value: Raw,
    /// The value holds until the next key.
    pub hold: bool,
    /// The cubic of the share of the way to the next key over the share of
    /// the time, `[x1, y1, x2, y2]`, for each dimension or for all.
    pub ease: Vec<[f64; 4]>,
    /// The handles of the path to the next key: the one that leaves this
    /// key, from its value, and the one that arrives, from the next one's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bend: Option<[Vec<f64>; 2]>,
}

/// One shape, style or modifier.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shape {
    /// Its code.
    pub code: String,
    /// Its name.
    pub name: Option<String>,
    /// It is switched off.
    pub hidden: bool,
    /// Its settings that no key moves, by key.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub settings: BTreeMap<String, f64>,
    /// Its properties.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: Properties,
    /// The lengths of its dashes and gaps, in turn.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dashes: Vec<Property>,
    /// The shapes in it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Shape>,
}

/// One mask.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mask {
    /// Its name.
    pub name: Option<String>,
    /// The letter of how it combines with those before it.
    pub mode: String,
    /// It keeps what is outside its path.
    pub inverted: bool,
    /// Its path, opacity, expansion and feather, by key.
    pub properties: Properties,
}

/// One effect.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Effect {
    /// Its code.
    pub code: i64,
    /// Its name.
    pub name: String,
    /// The name of its kind, where the file keeps it.
    pub match_name: Option<String>,
    /// It is switched on.
    pub enabled: bool,
    /// Its parameters, in order.
    pub values: Vec<EffectValue>,
}

/// One parameter of an effect.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EffectValue {
    /// Its code.
    pub code: i64,
    /// Its name.
    pub name: String,
    /// The name of its kind, where the file keeps it.
    pub match_name: Option<String>,
    /// Its value; none for a heading.
    pub value: Option<Property>,
}

/// The content of a text layer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Text {
    /// The words and their style, with the frame each holds from.
    pub documents: Vec<(f64, Document)>,
    /// The expression that gives the words instead.
    pub expression: Option<String>,
    /// The slot that gives the words.
    pub slot: Option<String>,
    /// What moves its characters.
    pub animators: Vec<Animator>,
    /// The mask it stands along, by its place among the layer's.
    pub along: Option<usize>,
    /// The settings of standing along a mask.
    pub path: Properties,
    /// What its characters turn and scale about: the code of the part, and
    /// how far from its rest.
    pub anchor: (i64, Option<Property>),
}

/// Words in one style.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Document {
    /// The words; lines end at `\n`.
    pub words: String,
    /// The name of the font.
    pub font: String,
    /// The size, in px.
    pub size: f64,
    /// The code of how lines align.
    pub align: i64,
    /// Extra space between characters, in thousandths of the size.
    pub tracking: f64,
    /// The distance between lines, in px.
    pub leading: Option<f64>,
    /// How far the characters are raised, in px.
    pub raised: f64,
    /// The colour the characters are filled with.
    pub fill: Option<[f64; 3]>,
    /// The colour of their outline.
    pub stroke: Option<[f64; 3]>,
    /// The width of the outline, in px.
    pub stroke_width: f64,
    /// The outline is drawn over the fill.
    pub stroke_over: bool,
    /// The code of the capitals: 1 for all, 2 for small ones.
    pub capitals: i64,
    /// The box the text flows in: its corner and its size.
    pub frame: Option<[f64; 4]>,
}

/// What moves the characters of a text.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Animator {
    /// Its name.
    pub name: Option<String>,
    /// What it gives, by key.
    pub gives: Properties,
    /// The characters it gives it to.
    pub selector: Selector,
}

/// The characters an [`Animator`] moves.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Selector {
    /// Its settings, by key.
    pub settings: BTreeMap<String, f64>,
    /// Its properties, by key.
    pub properties: Properties,
}
