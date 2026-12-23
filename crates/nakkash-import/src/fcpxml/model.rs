//! An `.fcpxml` project as its file has it: sequences, each a spine of clips
//! with others connected to them, and the media, titles and effects those
//! name.
//!
//! Times are seconds. A clip has a clock of its own, which its keys, its
//! retiming and what is connected to it are on: `start` is what that clock
//! shows when the clip begins. Points and crops are per cent of the frame's
//! height with y up, as the file has them. What the reader could not follow
//! is in [`Project::problems`], so nothing is left out in silence.

use std::collections::BTreeMap;

use serde::Serialize;
use strum::{Display, EnumString};

use crate::model::Color;

/// A whole `.fcpxml` file.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Project {
    /// The version of the format, as the file states it.
    pub version: Option<String>,
    /// Every sequence: the projects', then those of compound and multicam
    /// clips.
    pub sequences: Vec<Sequence>,
    /// The files clips show, by the id clips name them by.
    pub assets: BTreeMap<String, Asset>,
    /// The title templates, generators and effects clips use, by id.
    pub effects: BTreeMap<String, Effect>,
    /// What the reader could not follow or does not know, with where.
    pub problems: Vec<Problem>,
    /// The elements that say nothing of the picture or the sound, such as
    /// keywords and ratings, by name, with how often each appears.
    pub skipped: BTreeMap<String, usize>,
}

/// Something the reader could not follow or does not know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// Where it is, as `sequence/clip`.
    pub at: String,
    /// What it is, and what is done in its place.
    pub what: String,
    /// The id of the sequence it is in, so an import reports only what the
    /// scene it writes draws.
    pub sequence: Option<String>,
}

/// One sequence.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sequence {
    /// Its id: its resource's, or `project 1` for the first project.
    pub id: String,
    /// Its name.
    pub name: String,
    /// What it belongs to.
    pub kind: SequenceKind,
    /// The width and height of its frame, in px; 0 when the file states
    /// none.
    pub size: [u32; 2],
    /// Its pixel aspect ratio: 1 for square pixels.
    pub pixel_aspect: f64,
    /// Frames per second; 0 when the file states none.
    pub frame_rate: f64,
    /// How long it lasts, where the file says.
    pub duration: Option<f64>,
    /// What its clock shows at its first frame.
    pub start: f64,
    /// What it plays: one spine, or one for each angle of a multicam clip.
    pub angles: Vec<Angle>,
}

/// What a [`Sequence`] belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Display)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum SequenceKind {
    /// A project: a timeline someone edits and renders.
    Project,
    /// A compound clip, which other sequences show.
    Compound,
    /// A multicam clip, of which other sequences show an angle at a time.
    Multicam,
}

/// A spine of a sequence.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Angle {
    /// The id clips choose it by, for an angle of a multicam clip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The name of the angle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What is on it.
    #[serde(flatten)]
    pub spine: Spine,
}

/// Clips one after another, and the transitions between them.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Spine {
    /// Its clips and gaps, in the file's order.
    pub clips: Vec<Clip>,
    /// Its transitions, in the file's order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<Transition>,
}

/// A transition between two clips of a spine, or into or out of one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Transition {
    /// Its name.
    pub name: String,
    /// When it starts, on its spine's clock.
    pub offset: f64,
    /// How long it lasts.
    pub duration: f64,
    /// What it does to the pictures, if anything.
    pub picture: Option<Filter>,
    /// What it does to the sounds, if anything.
    pub sound: Option<Filter>,
}

/// One clip: what it shows or plays, when, and what is changed about it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Clip {
    /// Its name.
    pub name: String,
    /// What it is.
    pub content: Content,
    /// Over which others it lies: above what it is connected to when it is
    /// positive, below when negative.
    pub lane: i32,
    /// When it begins, on the clock of what it is in or connected to.
    pub offset: f64,
    /// What its own clock shows then, where the file says.
    pub start: Option<f64>,
    /// How long it lasts.
    pub duration: f64,
    /// It is switched on.
    pub enabled: bool,
    /// Whether it shows its picture.
    pub picture: bool,
    /// Whether it plays its sound.
    pub sound: bool,
    /// When its sound begins on its own clock and how long it lasts, where
    /// that is cut apart from the picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heard: Option<[f64; 2]>,
    /// What its source shows at moments of its clock, straight between
    /// them, where it does not play at its own speed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub retime: Vec<TimePoint>,
    /// The rate of its source, where that plays frame for frame at the
    /// rate of the sequence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conformed: Option<f64>,
    /// How its picture is fitted to the frame.
    pub fit: Fit,
    /// How it is moved, scaled and turned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform>,
    /// What is cut off its sides.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<Crop>,
    /// How far each corner is pulled away, in the order top left, top
    /// right, bottom left, bottom right.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corners: Option<[[f64; 2]; 4]>,
    /// How much of it shows, and how it mixes with what is below.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blend: Option<Blend>,
    /// How loud it is, in decibels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<Level>,
    /// Its effects, the first applied first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<Filter>,
    /// The other settings of it, by the name of their element, which the
    /// import does not follow.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<String>,
    /// Its markers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<Marker>,
    /// The clips that hang on it, at offsets on its clock.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub connected: Vec<Clip>,
}

impl Clip {
    /// When it ends, on the clock its offset is on.
    pub fn end(&self) -> f64 {
        self.offset + self.duration
    }
}

/// What a [`Clip`] is.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", tag = "is")]
pub enum Content {
    /// Nothing, for a while.
    Gap,
    /// A file, by its asset's id.
    Asset {
        /// The id.
        id: String,
    },
    /// Something the file does not hold, by the id that is missing.
    Missing {
        /// The id.
        id: String,
    },
    /// A picture a template makes, such as a colour or a background.
    Generator(Template),
    /// Texts a template sets.
    Title {
        /// The template and its values.
        #[serde(flatten)]
        template: Template,
        /// The texts.
        texts: Vec<Text>,
    },
    /// The sequence of a compound clip, by its id.
    Compound {
        /// The id.
        id: String,
    },
    /// An angle of a multicam clip.
    Multicam {
        /// The id of its sequence.
        id: String,
        /// The id of the angle whose picture shows, if one does.
        picture: Option<String>,
        /// The id of the angle whose sound plays, if one does.
        sound: Option<String>,
    },
    /// Clips joined into one: what it shows, on its own clock.
    Joined {
        /// Those with a lane lie over or under the others.
        clips: Vec<Clip>,
    },
    /// A spine of its own, connected as one.
    Storyline {
        /// The spine.
        #[serde(flatten)]
        spine: Spine,
    },
    /// A caption, which is shown apart from the picture.
    Caption {
        /// The language and format it is for.
        role: Option<String>,
        /// Its words.
        texts: Vec<Text>,
    },
}

/// A template a clip uses and the values it gives it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Template {
    /// The id of the effect that names the template.
    pub effect: String,
    /// The values.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
}

/// A value given to a template or an effect, as the file writes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Param {
    /// The name its control shows, in the language the file was saved in.
    pub name: String,
    /// Which of the template's values it is: numbers joined by `/`.
    pub key: Option<String>,
    /// Its value.
    pub value: Option<String>,
    /// How many keys it has.
    #[serde(skip_serializing_if = "is_zero")]
    pub keys: usize,
    /// The values inside it, for one that is a group.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
}

/// Whether there are none, for serde.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "the signature serde calls"
)]
fn is_zero(count: &usize) -> bool {
    *count == 0
}

/// An effect on a clip, or what a transition does.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Filter {
    /// Its name.
    pub name: String,
    /// The id of the effect it is, where the file names one.
    pub effect: Option<String>,
    /// It is switched on.
    pub enabled: bool,
    /// It changes the sound, not the picture.
    pub sound: bool,
    /// Its values.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
}

/// A title template, a generator or an effect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Effect {
    /// Its name.
    pub name: String,
    /// What the application knows it by: a path to a template, or a code.
    pub uid: String,
}

/// A file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Asset {
    /// Its name.
    pub name: String,
    /// Where it is, on the machine the project was saved on.
    pub path: Option<String>,
    /// What its clock shows at its first frame.
    pub start: f64,
    /// How long it lasts; 0 for a still.
    pub duration: f64,
    /// It has a picture.
    pub picture: bool,
    /// It has sound.
    pub sound: bool,
    /// The width and height of its picture in px; 0 when the file states
    /// none.
    pub size: [u32; 2],
    /// Its pixel aspect ratio: 1 for square pixels.
    pub pixel_aspect: f64,
    /// Frames per second it plays at; 0 for a still.
    pub frame_rate: f64,
}

/// A moment of a clip whose speed is changed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TimePoint {
    /// When it is, on the clip's clock.
    pub time: f64,
    /// What its source's clock shows then.
    pub value: f64,
    /// The speed may ease from one side of it to the other.
    pub smooth: bool,
}

/// How a picture is fitted to the frame before anything moves it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Display, EnumString)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum Fit {
    /// All of it is in the frame.
    #[default]
    Fit,
    /// It covers the frame.
    Fill,
    /// It keeps its size.
    None,
}

/// How a clip is moved, scaled and turned about its anchor.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Transform {
    /// Where it is, from the middle of the frame.
    pub position: Stream<[f64; 2]>,
    /// What it scales and turns about, from its own middle.
    pub anchor: Stream<[f64; 2]>,
    /// Its scale across and up, 1 for its size.
    pub scale: Stream<[f64; 2]>,
    /// How far it is turned, in degrees.
    pub rotation: Stream<f64>,
}

/// How a clip shows, and mixes with what is below it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Blend {
    /// How much of it shows, 0 to 1.
    pub amount: Level,
    /// The mode, as the file writes it: `4 (Multiply)`.
    pub mode: Option<String>,
}

/// An amount over time that also comes in and goes out.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Level {
    /// The amount.
    pub value: Stream<f64>,
    /// How it comes in from nothing at the clip's start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fade_in: Option<Fade>,
    /// How it goes out to nothing at the clip's end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fade_out: Option<Fade>,
}

/// How an amount comes in or goes out.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Fade {
    /// How long it takes.
    pub duration: f64,
    /// Its curve.
    pub shape: Shape,
}

/// The curve of a [`Fade`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Display, EnumString)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum Shape {
    /// Even.
    Linear,
    /// The one the file calls `easeIn`.
    EaseIn,
    /// The one the file calls `easeOut`.
    EaseOut,
    /// The one the file calls `easeInOut`.
    EaseInOut,
}

/// What is cut off the sides of a clip.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Crop {
    /// The sides are gone.
    Trim(Sides),
    /// What is left fills the frame.
    Fill(Sides),
    /// What is left fills the frame, and changes from the clip's start to
    /// its end.
    Pan([Sides; 2]),
}

/// How much is cut off each side.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct Sides {
    /// Off the left.
    pub left: f64,
    /// Off the top.
    pub top: f64,
    /// Off the right.
    pub right: f64,
    /// Off the bottom.
    pub bottom: f64,
}

/// A value over time.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stream<T> {
    /// One value at all times.
    Still(T),
    /// Keys in time order, on the clip's clock.
    Keyed(Vec<Key<T>>),
}

/// One key.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Key<T> {
    /// When it is, on the clip's clock.
    pub time: f64,
    /// Its value.
    pub value: T,
    /// How the value moves about it.
    pub ease: KeyEase,
    /// The path of a point bends through it.
    pub bends: bool,
}

/// How a value moves about a [`Key`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Display)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum KeyEase {
    /// At an even speed on both sides.
    Linear,
    /// It slows down into the key.
    In,
    /// It speeds up out of the key.
    Out,
    /// It slows down into the key and speeds up out of it.
    Both,
    /// Without a jump of its speed.
    Smooth,
    /// It holds until the next key.
    Hold,
}

/// A text: its runs, each in one style.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Text {
    /// The runs, in order.
    pub runs: Vec<Run>,
}

/// Words in one style.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Run {
    /// The words.
    pub text: String,
    /// Their style.
    #[serde(flatten)]
    pub style: Style,
}

/// The style of a [`Run`], as far as the file states it.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Style {
    /// The family of its font.
    pub font: Option<String>,
    /// The face of the family.
    pub face: Option<String>,
    /// Its size.
    pub size: Option<f64>,
    /// It is bold.
    pub bold: Option<bool>,
    /// It is italic.
    pub italic: Option<bool>,
    /// Its colour.
    pub color: Option<Color>,
    /// The colour of its outline.
    pub stroke: Option<Color>,
    /// The width of its outline.
    pub stroke_width: Option<f64>,
    /// The colour of its shadow.
    pub shadow: Option<Color>,
    /// How far its shadow falls, and at what angle in degrees.
    pub shadow_offset: Option<[f64; 2]>,
    /// How soft its shadow is.
    pub shadow_blur: Option<f64>,
    /// How its lines align: `left`, `center`, `right` or `justified`.
    pub alignment: Option<String>,
    /// The space added between its lines.
    pub line_spacing: Option<f64>,
    /// The space added between its characters.
    pub kerning: Option<f64>,
    /// How far it is raised.
    pub baseline: Option<f64>,
    /// What else the file states of it, by attribute, which the import does
    /// not follow.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other: Vec<String>,
}

/// A marker on a clip.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Marker {
    /// When it is, on the clip's clock.
    pub time: f64,
    /// How long it lasts.
    pub duration: f64,
    /// Its text.
    pub text: String,
    /// It starts a chapter.
    pub chapter: bool,
}
