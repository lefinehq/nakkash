//! What a `.drp` says of its timelines, in its own units: times are frames
//! of the timeline, counted from its start code, and what a clip shows is
//! counted from the first of its source.

use serde::Serialize;

/// A timeline, or what is laid out as one and shown by a clip.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Timeline {
    /// What clips that show it name it by.
    pub id: String,
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: TimelineKind,
    /// The size of its frame, in px.
    pub size: [u32; 2],
    /// Frames a second.
    pub frame_rate: f64,
    /// The first frame, as its start code has it.
    pub start: f64,
    /// How many frames it lasts.
    pub duration: f64,
    /// Its picture has a grade of its own, which is not read.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub graded: bool,
    /// Its tracks: those of pictures from the lowest up, then those of
    /// sounds.
    pub tracks: Vec<Track>,
}

/// What a [`Timeline`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineKind {
    /// A timeline of the project.
    Timeline,
    /// Clips made into one.
    Compound,
    /// Pictures and sounds of one moment, an angle on each track.
    Multicam,
    /// Clips made into one for a composition of nodes, which is given each
    /// track. Until it has one, what it shows is the first ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    Worked,
}

/// A track of a timeline.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Track {
    /// Its name, where it has one of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The angle it holds, of a multicam clip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angle: Option<String>,
    /// What plays on it.
    pub kind: TrackKind,
    /// It is switched off, and plays nothing.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// The other switches that are set, as bits whose meaning is not known.
    #[serde(skip_serializing_if = "is_zero")]
    pub switches: i64,
    /// Its clips.
    pub clips: Vec<Placed>,
    /// Its transitions.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub transitions: Vec<Transition>,
}

/// What a [`Track`] holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    /// Pictures.
    Video,
    /// Sounds.
    Audio,
    /// Subtitles, or another kind.
    Other,
}

/// A clip on a track.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Placed {
    /// Its name.
    pub name: String,
    /// What the application calls its kind, where it is no plain clip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// It is switched off, and plays nothing.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// The frame it starts on.
    pub start: f64,
    /// How many frames it lasts.
    pub duration: f64,
    /// The frame of its source it starts with, in frames of the timeline.
    #[serde(rename = "in")]
    pub from: f64,
    /// The file, timeline or multicam clip it shows, by its id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media: Option<String>,
    /// Where its file was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The angle it shows of a multicam clip.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angle: Option<String>,
    /// Which of the sounds of its source it plays, from 0.
    #[serde(skip_serializing_if = "is_zero")]
    pub channel: i64,
    /// Its composition of nodes, by its place among the project's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub composition: Option<usize>,
    /// How fast it plays.
    pub speed: Speed,
    /// It has a grade, which is not read.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub graded: bool,
    /// What is changed of it.
    #[serde(flatten)]
    pub settings: Settings,
}

/// How fast a clip plays its source.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Speed {
    /// As its source does.
    Own,
    /// By the straight lines between these points, each a second on the
    /// clip's own clock, on which it starts at `in`, and the second of the
    /// source shown then. The first and the last line go on.
    Along(Vec<[f64; 2]>),
    /// By a curve, which is not read.
    Curve,
}

/// What a clip changes of its picture. Lengths are in widths and heights of
/// the picture as `Scaling` lays it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Settings {
    /// How a picture of another shape or size is laid into the frame.
    pub scaling: Scaling,
    /// How large it is, across and down: 1 as it is laid.
    pub zoom: [f64; 2],
    /// How far it has moved, right and up.
    pub position: [f64; 2],
    /// The point it grows and turns about, right and up of its middle.
    pub anchor: [f64; 2],
    /// How far it is turned, in degrees against the clock.
    pub rotation: f64,
    /// How far its top and its right side lean away: a point `y` half
    /// heights up is drawn `1 + y * lean` times as near to the middle.
    pub lean: [f64; 2],
    /// Whether it is mirrored, across and down.
    pub flip: [bool; 2],
    /// How much is cut off on the left, at the top, on the right and at the
    /// bottom.
    pub crop: [f64; 4],
    /// How soft the cut is: outwards from it above 0, inwards below.
    pub softness: f64,
    /// Whether the cut stays where it is in the frame while the picture is
    /// moved, zoomed and turned behind it.
    pub crop_stays: bool,
    /// How much of it shows, 0 to 1.
    pub opacity: f64,
    /// How many frames it takes to come in from nothing, and to go out.
    pub fades: [f64; 2],
    /// How it mixes with what is below it, by the number of the choice.
    pub composite: u64,
    /// Whether a frame that falls between two of its own is a mix of both.
    pub blends: bool,
    /// What else it states, which is not read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
}

/// How a picture is laid into a frame of another shape or size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scaling {
    /// All of it seen, as large as that lets it be.
    #[default]
    Fit,
    /// Px on px.
    Own,
    /// The whole frame covered.
    Fill,
    /// Drawn out to the frame.
    Stretch,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            scaling: Scaling::Fit,
            zoom: [1.0; 2],
            position: [0.0; 2],
            anchor: [0.0; 2],
            rotation: 0.0,
            lean: [0.0; 2],
            flip: [false; 2],
            crop: [0.0; 4],
            softness: 0.0,
            crop_stays: false,
            opacity: 1.0,
            fades: [0.0; 2],
            composite: 0,
            blends: false,
            left_out: Vec::new(),
        }
    }
}

/// A transition on a track.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Transition {
    /// What the application calls it.
    pub name: String,
    /// The number of the filter that makes it, where the file keeps one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<u64>,
    /// What is changed of it, which is not read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
    /// The frame it starts on.
    pub start: f64,
    /// How many frames it lasts.
    pub duration: f64,
    /// Its composition of nodes, by its place among the project's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub composition: Option<usize>,
}

/// A file of the project.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Media {
    /// Its name.
    pub name: String,
    /// Where it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The size of its picture, in px: 0 where it has none, or the project
    /// does not say.
    pub size: [u32; 2],
    /// Frames a second; 0 for a still or a sound.
    pub frame_rate: f64,
    /// How long it lasts, in seconds; 0 for a still.
    pub duration: f64,
    /// It has a picture.
    pub picture: bool,
    /// It has a sound.
    pub sound: bool,
}

/// Something of the timelines the reader could not follow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    /// The timeline it is in, by its id; none for the whole project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeline: Option<String>,
    /// Where it is.
    pub at: String,
    /// What it is, and what is done in its place.
    pub what: String,
}

/// Whether nothing is to be said of `n`.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "how the serializer calls it"
)]
fn is_zero(n: &i64) -> bool {
    *n == 0
}
