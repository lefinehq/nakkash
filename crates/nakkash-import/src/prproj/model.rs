//! A `.prproj` project as its file has it: sequences of tracks, clips on
//! them, the media they show, and each clip's chain of components (its
//! motion, its opacity, its effects, and a graphic's texts and shapes).
//!
//! Times are seconds. Points are fractions of the frame, percentages and
//! degrees as the file stores them. What the reader could not follow is in
//! [`Project::problems`], so nothing is left out in silence.

use std::collections::BTreeMap;

use serde::Serialize;
use strum::Display;

use super::graphic::{ShapeStyle, Text};
use crate::model::{Color, Path};

/// A whole `.prproj` project.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Project {
    /// The version of the project object, which grows with each release of
    /// the editing tool, where the file states one.
    pub version: Option<u32>,
    /// Every sequence, in file order.
    pub sequences: Vec<Sequence>,
    /// The media the sequences' clips show, by the id clips name them by.
    pub media: BTreeMap<String, Media>,
    /// What the reader could not follow or does not know, with where.
    pub problems: Vec<Problem>,
    /// The objects no sequence led to, by name, with how often each appears.
    pub skipped: BTreeMap<String, usize>,
}

/// Something the reader could not follow or does not know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// Where it is, as `sequence/clip/component`.
    pub at: String,
    /// What it is, and what is done in its place.
    pub what: String,
    /// The id of the sequence it is in, so an import reports only what the
    /// scene it writes draws.
    pub sequence: Option<String>,
}

/// One sequence: a timeline of tracks.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sequence {
    /// Its id, a UUID.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The width and height of its frame, in px.
    pub size: [u32; 2],
    /// Its pixel aspect ratio: 1 for square pixels.
    pub pixel_aspect: f64,
    /// Frames per second.
    pub frame_rate: f64,
    /// Its video tracks, the lowest first.
    pub video: Vec<Track>,
    /// Its audio tracks, the first first.
    pub audio: Vec<Track>,
    /// Its layers are blended as linear light rather than as the values
    /// they are stored as.
    pub linear: bool,
}

impl Sequence {
    /// When its last clip ends.
    pub fn duration(&self) -> f64 {
        self.video
            .iter()
            .chain(&self.audio)
            .flat_map(|track| &track.clips)
            .map(|clip| clip.end)
            .fold(0.0, f64::max)
    }
}

/// One track of a sequence.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Track {
    /// Its number, which an effect that reads another track names it by.
    pub id: Option<u32>,
    /// Its output is switched off.
    pub muted: bool,
    /// Its clips, in time order.
    pub clips: Vec<Clip>,
    /// Its transitions between them, in time order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<Transition>,
}

/// A transition from one clip to the next, or into or out of one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Transition {
    /// Its match name, without the prefix that says who hosts it.
    pub match_name: String,
    /// The name shown for it, if any.
    pub name: Option<String>,
    /// When it starts, in the sequence's seconds.
    pub start: f64,
    /// When it ends, in the sequence's seconds.
    pub end: f64,
    /// How far through it is at its start and at its end, 0 to 1.
    pub progress: [f64; 2],
}

/// One clip on a track.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Clip {
    /// Its name.
    pub name: String,
    /// When it starts, in the sequence's seconds.
    pub start: f64,
    /// When it ends, in the sequence's seconds.
    pub end: f64,
    /// The first second of its source it shows, counted from the source's
    /// end when it plays backwards.
    pub in_point: f64,
    /// Where in its source it stops, counted as `in_point` is.
    pub out_point: f64,
    /// How long its whole source is, in seconds; 0 when the file does not
    /// say.
    pub source_duration: f64,
    /// How fast its source plays: 1 at its own speed.
    pub speed: f64,
    /// Its source plays backwards.
    pub reversed: bool,
    /// The second of its source it shows at each second it plays, where its
    /// speed varies: the keys' times are on the clock `in_point` is on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remap: Vec<RemapKey>,
    /// The second of its source it holds still at, if it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold: Option<f64>,
    /// The video track of the sequence it shows alone, counted from 0, on a
    /// clip that cuts between cameras.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<usize>,
    /// It is switched on.
    pub enabled: bool,
    /// Its effects apply to the tracks below it, and it draws nothing.
    pub adjustment: bool,
    /// Its picture is scaled to fit inside the sequence's frame before its
    /// motion applies.
    pub fitted: bool,
    /// What it shows.
    pub source: Source,
    /// The width and height of the frame its components work in, in px.
    pub frame: [u32; 2],
    /// Its components in the file's order: the last is applied first, so
    /// its opacity and its motion lead the list.
    pub components: Vec<Component>,
}

/// One key of a clip whose speed varies.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RemapKey {
    /// When it is, on the clock the clip's in point is on.
    pub time: f64,
    /// The second of the source shown then.
    pub source: f64,
    /// Whether the speed starts or ends changing at it.
    pub ramp: Ramp,
}

/// What the speed of a clip does at a [`RemapKey`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ramp {
    /// It changes at once.
    #[default]
    None,
    /// It starts to change, smoothly, up to the next key.
    Start,
    /// It is done changing.
    End,
}

/// What a clip shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Another sequence, by its id.
    Sequence(String),
    /// A media item, by its id.
    Media(String),
    /// Something the file does not hold.
    Missing,
}

/// A media item: a file, or a picture the editing tool makes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Media {
    /// Its name.
    pub name: String,
    /// What it is.
    #[serde(flatten)]
    pub kind: MediaKind,
    /// Its width and height in px; 0 for a sound.
    pub size: [u32; 2],
    /// Its pixel aspect ratio: 1 for square pixels.
    pub pixel_aspect: f64,
    /// Frames per second it plays at; 0 for a still.
    pub frame_rate: f64,
    /// How long it lasts, in seconds; 0 for a still.
    pub duration: f64,
}

/// What a [`Media`] item is.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "media", rename_all = "snake_case")]
pub enum MediaKind {
    /// A file, at the path the project stores.
    File {
        /// The path on the machine the project was saved on.
        path: String,
    },
    /// Texts and shapes, which are components of the clip that shows it.
    Graphic,
    /// One colour over the frame.
    Matte {
        /// The colour.
        color: Color,
    },
    /// Another picture the tool makes, by its four-letter code: bars, a
    /// countdown.
    Generated {
        /// The code.
        code: String,
    },
}

/// One link of a clip's chain: its motion, its opacity, an effect, a text
/// or a shape.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Component {
    /// The match name, such as `ADBE Motion` or `ADBE Gaussian Blur 2`,
    /// without the prefix that says who hosts the effect.
    pub match_name: String,
    /// The name the user or the tool gave this one, if any.
    pub name: Option<String>,
    /// Whether it applies.
    pub enabled: bool,
    /// Its number in its clip, which the group it is in names it by.
    pub id: Option<u32>,
    /// The number of the group of a graphic it is in, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<u32>,
    /// Its parameters, in the file's order.
    pub params: Vec<Param>,
    /// The masks it applies within.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub masks: Vec<Component>,
}

impl Component {
    /// Its parameter numbered `id`.
    pub fn param(&self, id: u32) -> Option<&Param> {
        self.params.iter().find(|param| param.id == id)
    }
}

/// One parameter of a component.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Param {
    /// Its number, the one its match name ends in.
    pub id: u32,
    /// The name its control shows, if it shows one.
    pub name: Option<String>,
    /// Its value, or its keys.
    pub value: Stream,
    /// The bytes of a value the reader does not know, for an effect whose
    /// import reads them itself.
    #[serde(skip)]
    pub(crate) kept: Option<Vec<u8>>,
}

/// A parameter's value over time.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stream {
    /// One value at all times.
    Still(Value),
    /// Keys in time order, on the source's clock, as a clip's in point is.
    Keyed(Vec<Key>),
}

impl Stream {
    /// Its value, or its first key's.
    pub fn first(&self) -> Option<&Value> {
        match self {
            Stream::Still(value) => Some(value),
            Stream::Keyed(keys) => keys.first().map(|key| &key.value),
        }
    }
}

/// One key.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Key {
    /// When it is, in the source's seconds.
    pub time: f64,
    /// Its value.
    pub value: Value,
    /// How the value moves about it.
    pub mode: Mode,
    /// How fast the value moves into it, in its units per second, and how
    /// far that reaches into the segment, 0 to 1.
    pub arrive: [f64; 2],
    /// How fast it leaves, laid out as `arrive`.
    pub leave: [f64; 2],
    /// The handles of its motion path, into it and out of it, as offsets
    /// from its value, on a point.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handles: Option<[[f64; 2]; 2]>,
}

/// How a value moves about a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Display)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum Mode {
    /// Straight.
    Linear,
    /// It holds until the next key.
    Hold,
    /// By the eases.
    Bezier,
}

/// A parameter's value.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Value {
    /// A number, in its control's own units.
    Number(f64),
    /// On or off.
    Switch(bool),
    /// One of a menu's choices, counted from 0.
    Choice(i64),
    /// A point, in fractions of the frame.
    Point([f64; 2]),
    /// A colour.
    Color(Color),
    /// A text and its style.
    Text(Box<Text>),
    /// A shape's outline, in px of the frame.
    Path(Path),
    /// A shape's paints.
    Style(Box<ShapeStyle>),
    /// Data the reader does not know, by its length in bytes.
    Data(usize),
}
