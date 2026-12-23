//! The model an `.motn`, `.moti`, `.moef` or `.motr` file is read into: its
//! objects as they are nested, each with its parameters by number, its keys
//! on its own clock and the behaviours, filters and masks on it. Numbers keep
//! the file's units; nothing is worked out here.

use serde::Serialize;
use strum::{Display, EnumIter};

use crate::model::Color;

/// A file: its settings, its objects, and what it publishes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Project {
    /// The version of the application that saved it, as it writes it.
    pub version: Option<String>,
    /// The frame, in px.
    pub size: [u32; 2],
    /// Frames a second.
    pub frame_rate: f64,
    /// How long it lasts, in frames.
    pub frames: f64,
    /// The width of a px over its height.
    pub pixel_aspect: f64,
    /// The colour behind everything.
    pub background: Color,
    /// How the background shows: 0 only while working, others as the
    /// application counts them.
    pub background_mode: i64,
    /// The parameters it offers to those who use it, in order.
    pub published: Vec<Published>,
    /// Its markers, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
    /// Its objects, the first on top, with rigs and media among them.
    pub nodes: Vec<Node>,
    /// How many objects it holds, at any depth.
    #[serde(skip)]
    pub(super) places: usize,
    /// How many parameters they have.
    #[serde(skip)]
    pub(super) params: usize,
    /// What the reader could not follow.
    pub problems: Vec<Problem>,
    /// The elements it passed over, by name.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub skipped: std::collections::BTreeMap<String, usize>,
}

/// Something of a file the reader could not follow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// Where it is: the names of the objects around it.
    pub at: String,
    /// What it is.
    pub what: String,
}

/// A parameter offered to those who use the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Published {
    /// What it is called there.
    pub name: String,
    /// The object it is of, by its id.
    pub object: u64,
    /// The parameter, by the numbers that lead to it; none for the whole
    /// object.
    pub channel: Vec<u64>,
}

/// A moment marked on the timeline.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Marker {
    /// When it is, in seconds.
    pub time: f64,
    /// What it means, by the application's number.
    pub kind: i64,
}

/// An object: a layer, or something on one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Node {
    /// The number others refer to it by.
    pub id: Option<u64>,
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: Kind,
    /// Whether it is switched on.
    pub enabled: bool,
    /// When it shows, where the file says.
    pub timing: Option<Timing>,
    /// Its parameters.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    /// What only some kinds of object have.
    #[serde(skip_serializing_if = "Extra::is_none")]
    pub extra: Extra,
    /// The objects in it, the first on top.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
    /// The behaviours on it, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub behaviors: Vec<Node>,
    /// The filters on it, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<Node>,
    /// The masks on it, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub masks: Vec<Node>,
    /// Its place among all objects of the file.
    #[serde(skip)]
    pub(super) place: usize,
}

/// What an object is, by the code of its kind. It prints as its name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Display, EnumIter)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "title_case")]
pub enum Kind {
    /// The project's own object.
    Project,
    /// Objects moved and shown together.
    Group,
    /// An outline, filled or drawn. As a mask, what it covers stays.
    Shape,
    /// Text.
    Text,
    /// A picture or a clip.
    Image,
    /// A picture a plugin draws, such as one colour.
    Generator,
    /// The picture of another object.
    CloneLayer,
    /// Where a scene with depth is seen from.
    Camera,
    /// Copies of an object in a pattern.
    Replicator,
    /// What a replicator copies.
    ReplicatorCell,
    /// A source of particles.
    Emitter,
    /// What an emitter gives out.
    ParticleCell,
    /// Text a program writes, such as a counter.
    TextGenerator,
    /// The master of the sound.
    Output,
    /// The files the project uses.
    Media,
    /// One of those files.
    Clip,
    /// A sound.
    Audio,
    /// Controls together.
    Rig,
    /// A control that sets parameters of others.
    Widget,
    /// The picture of another object cuts this one.
    ImageMask,
    /// A filter.
    Filter,
    /// A parameter follows another.
    Link,
    /// A parameter follows a control.
    RigBehavior,
    /// The object comes in and goes out.
    #[strum(to_string = "Fade In/Fade Out")]
    Fade,
    /// The object stays beside another.
    AlignTo,
    /// Letters change one after another.
    SequenceText,
    /// Letters appear one after another.
    TypeOn,
    /// The text moves through its box.
    ScrollText,
    /// A parameter goes past its end and swings back.
    Overshoot,
    /// A parameter swings.
    Oscillate,
    /// A parameter goes from one value to another.
    Ramp,
    /// A parameter changes evenly.
    Rate,
    /// A parameter stops changing.
    Stop,
    /// A parameter wanders.
    Wriggle,
    /// The object goes along a path.
    MotionPath,
    /// The object goes from one place to another.
    Move,
    /// The object turns evenly.
    Spin,
    /// The object wanders.
    RandomMotion,
    /// The object falls.
    Gravity,
    /// The object slows down.
    Drag,
    /// The object is pulled to another.
    Spring,
    /// The points of an outline follow a picture.
    TrackPoints,
    /// Particles change size as they age.
    ScaleOverLife,
    /// A drawn line follows how hard the pen was pressed.
    ApplyPenPressure,
    /// A drawn line follows how fast the pen was.
    ApplyPenSpeed,
    /// A kind the reader does not know, by the file's word for it.
    #[strum(to_string = "{0}")]
    Other(String),
}

/// What only some kinds of object have.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Extra {
    /// Nothing more.
    #[default]
    None,
    /// The words of a text.
    Text(Text),
    /// The file of a clip.
    File(File),
    /// What a control offers.
    Widget(Widget),
    /// The plugin a filter or a generator is of.
    Plugin(Plugin),
    /// The parameter a behaviour changes.
    Target(Target),
}

impl Extra {
    fn is_none(&self) -> bool {
        matches!(self, Extra::None)
    }
}

/// When an object shows, in seconds of the project.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Timing {
    /// The first frame it shows in.
    pub start: f64,
    /// The last frame it shows in.
    pub last: f64,
    /// Where 0 of its own clock is, which its keys are on.
    pub offset: f64,
}

/// A parameter of an object, or several under one name.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Param {
    /// Its number, the same in every language.
    pub id: u64,
    /// Its name, in the language the application ran in.
    pub name: String,
    /// It, or the part of the object it stands for, is switched off.
    pub off: bool,
    /// Its value, where it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Track>,
    /// What it is unless changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<f64>,
    /// Its text: the name of a font.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The outline it holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<Outline>,
    /// Those under it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    /// Its place among all parameters of the file.
    #[serde(skip)]
    pub(super) place: usize,
}

/// A number, over time where it has keys.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Track {
    /// Its value without keys.
    pub value: f64,
    /// Its keys, in order of time, on the clock of its object.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<Key>,
    /// How it goes on after the last, by the application's number, where
    /// it is not held.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<i64>,
}

/// A key of a [`Track`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Key {
    /// When it is, in seconds.
    pub time: f64,
    /// The value there.
    pub value: f64,
    /// How the track moves on, by the application's number; none for a
    /// curve through the handles.
    pub code: Option<i64>,
    /// The handle before it, as seconds and value from the key.
    pub before: Option<[f64; 2]>,
    /// The handle after it.
    pub after: Option<[f64; 2]>,
}

/// The points of an outline drawn by hand, in px with y up.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outline {
    /// The last point joins the first.
    pub closed: bool,
    /// Its points, in order.
    pub points: Vec<Point>,
}

/// A point of an [`Outline`], each part across and up.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Point {
    /// Where it is.
    pub at: [Track; 2],
    /// The handle into it, from the point.
    pub into: [Track; 2],
    /// The handle out of it.
    pub out: [Track; 2],
}

/// The words of a text and how they are set.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Text {
    /// The words.
    pub words: String,
    /// The styles its runs refer to.
    pub styles: Vec<Style>,
    /// Which style each stretch has.
    pub runs: Vec<Run>,
    /// The parameters of its paragraphs, each with the number of its style.
    pub paragraphs: Vec<Style>,
}

/// A style of letters or of paragraphs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Style {
    /// Its number.
    pub id: u64,
    /// Its parameters.
    pub params: Vec<Param>,
    /// Where 0 of its keys is, in seconds of the project.
    pub offset: f64,
}

/// A stretch of a text with one style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Run {
    /// The style's number.
    pub style: u64,
    /// Where it starts, in UTF-16 units.
    pub start: usize,
    /// How long it is, in the same.
    pub length: usize,
}

/// The file of a clip, and what is known of it when it is not there.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct File {
    /// Its path as stored.
    pub path: Option<String>,
    /// Its size, in px.
    pub size: Option<[f64; 2]>,
    /// How long it lasts, in seconds.
    pub duration: Option<f64>,
}

/// What a control offers.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Widget {
    /// What sort of control it is.
    pub kind: WidgetKind,
    /// The names of its choices, with the value of each.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<(i64, String)>,
}

/// The sorts of control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Display)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum WidgetKind {
    /// On or off (1).
    Checkbox,
    /// One of several choices (2).
    Menu,
    /// A number (3).
    Slider,
    /// A number the reader does not know.
    #[default]
    Unknown,
}

/// The plugin an object is of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plugin {
    /// Its code, the same in every language.
    pub code: String,
    /// Its name.
    pub name: String,
}

/// The parameter a behaviour changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Target {
    /// The parameter, by the numbers that lead to it from its object.
    pub channel: Vec<u64>,
    /// The parameter a link takes its value from, likewise.
    pub source: Vec<u64>,
    /// The parts of a link: each parameter it takes a value from, that of
    /// the target it goes to, and which of its own parameters shift and
    /// bound it.
    pub parts: Vec<LinkPart>,
}

/// One number a link hands on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkPart {
    /// Where it comes from.
    pub source: Vec<u64>,
    /// The number of the target's part it goes to.
    pub to: u64,
    /// The parameter of the link that is added to it.
    pub shift: Option<u64>,
    /// The parameters that bound it.
    pub bounds: [Option<u64>; 2],
}

impl Track {
    /// A number that stays.
    pub(super) fn still(value: f64) -> Track {
        Track {
            value,
            keys: Vec::new(),
            after: None,
        }
    }

    /// Its value when it has one at all times. One key is no change.
    pub fn fixed(&self) -> Option<f64> {
        let first = self.keys.first().map_or(self.value, |key| key.value);
        let level = |handle: Option<[f64; 2]>| handle.is_none_or(|[_, value]| value == 0.0);
        let still = self.keys.len() < 2
            || self
                .keys
                .iter()
                .all(|key| key.value == first && level(key.before) && level(key.after));
        still.then_some(first)
    }
}

impl Param {
    /// The parameter `path` leads to from here.
    pub fn at(&self, path: &[u64]) -> Option<&Param> {
        path.iter().try_fold(self, |param, id| {
            param.params.iter().find(|under| under.id == *id)
        })
    }
}

/// The parameter `path` leads to in `params`.
pub(super) fn find<'p>(params: &'p [Param], path: &[u64]) -> Option<&'p Param> {
    let (first, rest) = path.split_first()?;
    params.iter().find(|param| param.id == *first)?.at(rest)
}

impl Node {
    /// The parameter `path` leads to.
    pub fn param(&self, path: &[u64]) -> Option<&Param> {
        find(&self.params, path)
    }

    /// Every object in and on it, each before those in it.
    pub fn inner(&self) -> impl Iterator<Item = &Node> {
        [&self.masks, &self.filters, &self.behaviors, &self.children]
            .into_iter()
            .flatten()
    }
}

impl Project {
    /// Every object of the file, each before those in it.
    pub fn all(&self) -> impl Iterator<Item = &Node> {
        let mut open: Vec<&Node> = self.nodes.iter().rev().collect();
        std::iter::from_fn(move || {
            let node = open.pop()?;
            let from = open.len();
            open.extend(node.inner());
            open[from..].reverse();
            Some(node)
        })
    }
}
