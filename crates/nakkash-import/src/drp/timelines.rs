//! The timelines of a project, from its files ([D405]): the folders of its
//! media say which timelines, compound and multicam clips there are, how
//! large and how fast, and which files; a file for each holds its tracks.
//!
//! - A number of frames is a whole number, and where it is none, `|` and the
//!   rest as the sixteen digits of a number of eight bytes, the lowest first.
//! - The rate, the start and the length of a timeline are such numbers too,
//!   the last two in seconds. The size of a frame is two whole numbers of
//!   eight bytes, the highest first.
//! - What a clip shows, and what a track belongs to, is named by id.
//!
//! What places a clip has to read, or the file is damaged. Any other value
//! that does not read is named, and its usual one stands.
//!
//! [D405]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D405-the-timelines-of-a-drp-import.md

use std::collections::{BTreeMap, HashMap};

use nakkash_format::{Diagnostic, Kind, Result};
use roxmltree::{Node, NodeId};

use super::kept::Left;
use super::message::{Field, Message, Unread, unpack};
use super::model::{
    Media, Placed, Problem, Settings, Speed, Timeline, TimelineKind, Track, TrackKind, Transition,
};
use super::settings;
use super::table::{Kept, entries};
use crate::unpack::hex;
use crate::xml::Reach;

/// The most clips and transitions of all timelines together.
pub const MAX_PLACED: usize = 200_000;
/// The furthest frame a clip may be at: a year at 60 a second.
const FURTHEST: f64 = 2e9;
/// What the names of the elements of the media begin with.
const POOLED: &str = "Sm2Mp";
/// The element of a track.
const TRACK: &str = "Sm2TiTrack";
/// The element of a transition.
const TRANSITION: &str = "Sm2TiTransition";
/// The element of one version of a grade.
const VERSION: &str = "ListMgt..LmVersion";
/// The two ways from a clip of the media to the timeline it is.
const TO_TIMELINE: [&[&str]; 2] = [
    &["Sequence", "Sm2Sequence"],
    &[
        "TimelineSharedHandle",
        "Sm2Timeline",
        "Sequence",
        "Sm2Sequence",
    ],
];

/// The timelines of a project as far as its files were read.
#[derive(Debug, Default)]
pub(super) struct Reader {
    /// Each timeline, with the id its tracks name it by.
    timelines: Vec<(String, Timeline)>,
    media: BTreeMap<String, Media>,
    /// The tracks met so far, by the id of their timeline.
    tracks: HashMap<String, Vec<Track>>,
    problems: Vec<Problem>,
    /// How many clips and transitions there are.
    placed: usize,
}

/// What a project says of its timelines.
#[derive(Debug, Default)]
pub(super) struct Timelines {
    pub(super) timelines: Vec<Timeline>,
    pub(super) media: BTreeMap<String, Media>,
    pub(super) problems: Vec<Problem>,
}

impl Reader {
    /// Whether the file `text` may hold what is read here.
    pub(super) fn wants(text: &str) -> bool {
        text.contains(TRACK) || text.contains(POOLED)
    }

    /// Adds what `root`, a file of the project, holds. `composed` says which
    /// of the project's compositions each element that keeps one shows.
    ///
    /// # Errors
    /// An invalid diagnostic when the place of a clip does not read, there
    /// are too many, or what is packed is more than is `left`.
    pub(super) fn file(
        &mut self,
        root: Node<'_, '_>,
        composed: &HashMap<NodeId, usize>,
        left: &mut Left,
    ) -> Result<()> {
        for node in root.descendants().filter(Node::is_element) {
            let name = node.tag_name().name();
            if name == TRACK {
                self.track(node, composed, left)?;
            } else if name.starts_with(POOLED)
                && let Some(id) = node.attribute("DbId")
            {
                self.pooled(id, node, left)?;
            }
        }
        Ok(())
    }

    /// Everything read, each track with its timeline.
    pub(super) fn done(mut self) -> Timelines {
        let mut timelines = Vec::with_capacity(self.timelines.len());
        // Tracks name a timeline by another id than clips do.
        let ids: HashMap<&str, &str> = self
            .timelines
            .iter()
            .map(|(own, timeline)| (own.as_str(), timeline.id.as_str()))
            .collect();
        for problem in &mut self.problems {
            if let Some(of) = &mut problem.timeline
                && let Some(id) = ids.get(of.as_str())
            {
                *of = (*id).to_owned();
            }
        }
        for (id, mut timeline) in self.timelines {
            timeline.tracks = self.tracks.remove(&id).unwrap_or_default();
            timelines.push(timeline);
        }
        let lost: usize = self
            .tracks
            .values()
            .flatten()
            .map(|track| track.clips.len())
            .sum();
        if lost > 0 {
            self.problems.push(Problem {
                timeline: None,
                at: "project".to_owned(),
                what: format!(
                    "{lost} clips of a timeline the project does not describe (left out)"
                ),
            });
        }
        Timelines {
            timelines,
            media: self.media,
            problems: self.problems,
        }
    }

    /// Notes `what` at `at`, in the timeline whose tracks name it `of`.
    fn problem(&mut self, of: Option<&str>, at: &str, what: String) {
        self.problems.push(Problem {
            timeline: of.map(str::to_owned),
            at: at.to_owned(),
            what,
        });
    }

    /// Adds the element `node` of the media: a timeline, or a file.
    fn pooled(&mut self, id: &str, node: Node<'_, '_>, left: &mut Left) -> Result<()> {
        let name = node.text_of("Name").unwrap_or("untitled").to_owned();
        let sequence = TO_TIMELINE.iter().find_map(|path| node.down(path));
        if let Some(sequence) = sequence {
            let kind = match node.tag_name().name() {
                "Sm2MpCompoundClip" => TimelineKind::Compound,
                "Sm2MpMulticamClip" => TimelineKind::Multicam,
                "Sm2MpFusionClip" => TimelineKind::Worked,
                _ => TimelineKind::Timeline,
            };
            let own = sequence.attribute("DbId").unwrap_or(id).to_owned();
            let timeline = self.timeline(id, name, kind, sequence);
            self.timelines.push((own, timeline));
            return Ok(());
        }
        let picture = node.down(&["Video", "BtVideoInfo"]);
        let sound = node.child("EmbeddedAudioVec").and_then(|all| {
            all.descendants()
                .find(|inner| inner.has_tag_name("BtAudioInfo"))
        });
        if picture.is_none() && sound.is_none() {
            return Ok(());
        }
        let media = self.media(name, picture, sound, left)?;
        self.media.insert(id.to_owned(), media);
        Ok(())
    }

    /// The timeline `sequence` describes, without its tracks yet.
    fn timeline(
        &mut self,
        id: &str,
        name: String,
        kind: TimelineKind,
        sequence: Node<'_, '_>,
    ) -> Timeline {
        let value = |name: &str| bytes(sequence.text_of(name));
        let rate = value("FrameRate").and_then(|bytes| real(&bytes, 0));
        let frame_rate = rate.filter(|rate| (0.01..=1000.0).contains(rate));
        let size = value("Resolution").and_then(|bytes| size(&bytes));
        let extents = value("MediaExtents").and_then(|bytes| {
            let sane = |seconds: &f64| (0.0..=FURTHEST).contains(seconds);
            Some([real(&bytes, 0).filter(sane)?, real(&bytes, 1).filter(sane)?])
        });
        for (read, what) in [
            (frame_rate.is_some(), "its frame rate"),
            (size.is_some(), "the size of its frame"),
            (extents.is_some(), "when it starts and how long it lasts"),
        ] {
            if !read {
                self.problem(Some(id), &name, format!("{what} (does not read)"));
            }
        }
        let frame_rate = frame_rate.unwrap_or_default();
        // They are kept in seconds, a hair off the frame.
        let [start, duration] = extents
            .unwrap_or_default()
            .map(|seconds| (seconds * frame_rate).round());
        Timeline {
            id: id.to_owned(),
            name,
            kind,
            size: size.unwrap_or_default(),
            frame_rate,
            start,
            duration,
            graded: graded(sequence),
            tracks: Vec::new(),
        }
    }

    /// The file whose `picture` and `sound` the project describes.
    fn media(
        &mut self,
        name: String,
        picture: Option<Node<'_, '_>>,
        sound: Option<Node<'_, '_>>,
        left: &mut Left,
    ) -> Result<Media> {
        let kept = |node: Option<Node<'_, '_>>, name: &str| bytes(node?.text_of(name));
        let mut path = None;
        for clip in [kept(picture, "Clip"), kept(sound, "Clip")]
            .into_iter()
            .flatten()
        {
            match unpack(&clip, left) {
                Ok(message) => path = path.or_else(|| self::path(&message)),
                Err(Unread::Spent) => return Err(spent()),
                Err(Unread::Damaged(_)) => {}
            }
        }
        let time = kept(picture, "Time").unwrap_or_default();
        let time = entries(&time).unwrap_or_default();
        let frames = match time.get("NumFrames") {
            Some(Kept::Number(frames)) => *frames as f64,
            _ => 0.0,
        };
        let rate = match time.get("FrameRate") {
            Some(Kept::Bytes(rate)) => real(rate, 0),
            _ => None,
        };
        let rate = rate.filter(|rate| (0.01..=1000.0).contains(rate));
        let geometry = kept(picture, "Geometry").unwrap_or_default();
        let size = match entries(&geometry).unwrap_or_default().get("Resolution") {
            Some(Kept::Bytes(size)) => self::size(size),
            _ => None,
        };
        if picture.is_some() && size.is_none() {
            self.problem(
                None,
                &name,
                "the size of a file, which does not read (it fills the frame)".to_owned(),
            );
        }
        // One frame stands still, whatever rate it is given.
        let (frame_rate, duration) = match (picture, rate) {
            (Some(_), Some(rate)) if frames > 1.0 => (rate, frames / rate),
            (Some(_), _) => (0.0, 0.0),
            (None, _) => (0.0, sounds(kept(sound, "TracksBA").as_deref())),
        };
        Ok(Media {
            name,
            path,
            size: size.unwrap_or_default(),
            frame_rate,
            duration,
            picture: picture.is_some(),
            sound: sound.is_some(),
        })
    }

    /// Adds the track `node` to those of its timeline.
    fn track(
        &mut self,
        node: Node<'_, '_>,
        composed: &HashMap<NodeId, usize>,
        left: &mut Left,
    ) -> Result<()> {
        let of = node.text_of("Sequence").unwrap_or_default();
        let items = node.child("Items");
        let elements = || {
            let elements = items.into_iter().flat_map(|items| items.children());
            elements.filter_map(|element| element.children().find(Node::is_element))
        };
        if node.ancestors().skip(1).any(|n| n.has_tag_name(TRACK)) {
            let hidden = elements().count();
            if hidden > 0 {
                let what = format!("{hidden} clips in further layers of a track (left out)");
                self.problem(Some(of), "tracks", what);
            }
            return Ok(());
        }
        let kind = match node.text_of("Type") {
            Some("0") => TrackKind::Video,
            Some("1") => TrackKind::Audio,
            _ => TrackKind::Other,
        };
        let fields = bytes(node.text_of("FieldsBlob")).unwrap_or_default();
        let angle = match entries(&fields).unwrap_or_default().remove("AngleId") {
            Some(Kept::Text(angle)) => Some(angle),
            _ => None,
        };
        let mut track = Track {
            name: node.text_of("UserDefinedName").map(str::to_owned),
            angle,
            kind,
            off: number(node, "Flags") & OFF != 0,
            switches: number(node, "Flags") & !OFF,
            clips: Vec::new(),
            transitions: Vec::new(),
        };
        for element in elements() {
            self.placed += 1;
            if self.placed > MAX_PLACED {
                return Err(Diagnostic::new(
                    Kind::Invalid,
                    format!("the project's timelines hold more than {MAX_PLACED} clips"),
                )
                .expected("a smaller project"));
            }
            // A transition or a clip keeps its composition at most once.
            let composition = element
                .descendants()
                .find_map(|inner| composed.get(&inner.id()).copied());
            match element.has_tag_name(TRANSITION) {
                true => {
                    let transition = self.transition(element, of, composition, left)?;
                    track.transitions.push(transition);
                }
                false => {
                    let clip = self.clip(element, of, composition, left)?;
                    track.clips.push(clip);
                }
            }
        }
        self.tracks.entry(of.to_owned()).or_default().push(track);
        Ok(())
    }

    /// The transition `node`, on a track of the timeline `of`.
    fn transition(
        &mut self,
        node: Node<'_, '_>,
        of: &str,
        composition: Option<usize>,
        left: &mut Left,
    ) -> Result<Transition> {
        let name = node
            .text_of("PrettyType")
            .or_else(|| node.text_of("Name"))
            .unwrap_or("transition");
        let kept = bytes(node.text_of("EffectFiltersBA"));
        let (kind, left_out) = match kept.map(|kept| settings::passing(&kept, left)) {
            None => (None, Vec::new()),
            Some(Ok(read)) => read,
            Some(Err(Unread::Spent)) => return Err(spent()),
            Some(Err(Unread::Damaged(why))) => {
                let what = format!("what is changed of it, which does not read: {why}");
                self.problem(Some(of), name, what);
                (None, Vec::new())
            }
        };
        Ok(Transition {
            start: place(node, "Start", name)?,
            duration: place(node, "Duration", name)?,
            composition,
            kind,
            left_out,
            name: name.to_owned(),
        })
    }

    /// The clip `node`, on a track of the timeline `of`.
    fn clip(
        &mut self,
        node: Node<'_, '_>,
        of: &str,
        composition: Option<usize>,
        left: &mut Left,
    ) -> Result<Placed> {
        let kind = node.text_of("PrettyType").map(str::to_owned);
        let name = node.text_of("Name").or(kind.as_deref()).unwrap_or("clip");
        let settings = match bytes(node.text_of("EffectFiltersBA")) {
            None => Settings::default(),
            Some(kept) => match settings::read(&kept, left) {
                Ok(settings) => settings,
                Err(Unread::Spent) => return Err(spent()),
                Err(Unread::Damaged(why)) => {
                    let what = format!("what is changed of it, which does not read: {why}");
                    self.problem(Some(of), name, what);
                    Settings::default()
                }
            },
        };
        let fields = match bytes(node.text_of("FieldsBlob")).map(|kept| unpack(&kept, left)) {
            Some(Err(Unread::Spent)) => return Err(spent()),
            Some(Ok(fields)) => fields,
            // Files of earlier versions keep a table there, which has no
            // angle.
            Some(Err(Unread::Damaged(_))) | None => Vec::new(),
        };
        let angle = Message::read(&fields).and_then(|fields| fields.inside(1)?.text(3));
        Ok(Placed {
            off: number(node, "Flags") & OFF != 0,
            start: place(node, "Start", name)?,
            duration: place(node, "Duration", name)?,
            from: place(node, "In", name)?,
            media: node.text_of("MediaRef").map(str::to_owned),
            path: node.text_of("MediaFilePath").map(str::to_owned),
            angle: angle.filter(|angle| !angle.is_empty()),
            channel: number(node, "MediaTrackIdx"),
            composition,
            speed: speed(
                &bytes(node.text_of("MediaTimemapBA")).unwrap_or_default(),
                bytes(node.text_of("MediaFrameRate")).and_then(|rate| real(&rate, 0)),
            ),
            graded: graded(node),
            settings,
            name: name.to_owned(),
            kind,
        })
    }
}

/// The switch of a clip and of a track that turns it off.
const OFF: i64 = 2;

/// Whether the clip or the timeline `node` has a grade: it keeps versions
/// of one, of which one is active, and each says whether it corrects
/// anything. Where none is said to be active, any that does counts.
fn graded(node: Node<'_, '_>) -> bool {
    let Some(table) = node.down(&["pLmVerTable", "ListMgt..LmVersionTable"]) else {
        return false;
    };
    let versions = || table.descendants().filter(|n| n.has_tag_name(VERSION));
    let corrects = |version: Node<'_, '_>| version.text_of("HasCorrection") == Some("true");
    let active = table.text_of("pActive");
    match versions().find(|version| active.is_some() && version.attribute("DbId") == active) {
        Some(version) => corrects(version),
        None => versions().any(corrects),
    }
}

/// The number of frames the element `name` of `node` holds, 0 where it is
/// empty or not there.
///
/// # Errors
/// An invalid diagnostic, for the clip `of`, when it holds something else,
/// or a frame no film has.
fn place(node: Node<'_, '_>, name: &str, of: &str) -> Result<f64> {
    let Some(text) = node.text_of(name) else {
        return Ok(0.0);
    };
    frames(text)
        .filter(|frames| frames.abs() <= FURTHEST)
        .ok_or_else(|| {
            Diagnostic::new(
                Kind::Invalid,
                format!("the clip `{of}`: `{name}` is no number of frames: `{text}`"),
            )
            .expected("a whole number, or one with `|` and the sixteen digits of the rest")
        })
}

/// The number of frames `text` writes.
fn frames(text: &str) -> Option<f64> {
    let (whole, rest) = match text.split_once('|') {
        Some((whole, rest)) => (whole, real(&hex(rest).ok()?, 0)?),
        None => (text, 0.0),
    };
    let frames = whole.trim().parse::<i64>().ok()? as f64 + rest;
    frames.is_finite().then_some(frames)
}

/// The whole number the element `name` of `node` holds, else 0.
fn number(node: Node<'_, '_>, name: &str) -> i64 {
    let text = node.text_of(name);
    text.and_then(|text| text.parse().ok()).unwrap_or_default()
}

/// The bytes `text` writes in digits, where it is there and does.
fn bytes(text: Option<&str>) -> Option<Vec<u8>> {
    hex(text?).ok()
}

/// The real number at place `at` of `bytes`, the lowest byte first.
fn real(bytes: &[u8], at: usize) -> Option<f64> {
    let eight = bytes.get(at * 8..)?.first_chunk::<8>()?;
    Some(f64::from_le_bytes(*eight)).filter(|n| n.is_finite())
}

/// The size `bytes` hold, two whole numbers from the highest byte.
fn size(bytes: &[u8]) -> Option<[u32; 2]> {
    let side = |at: usize| {
        let eight = bytes.get(at * 8..)?.first_chunk::<8>()?;
        let side = u32::try_from(u64::from_be_bytes(*eight)).ok()?;
        Some(side).filter(|side| *side > 0)
    };
    Some([side(0)?, side(1)?])
}

/// Where the file was that the unpacked `message` names: its folder and its
/// name, joined as the folder is written.
fn path(message: &[u8]) -> Option<String> {
    let message = Message::read(message)?;
    let name = message.text(2).filter(|name| !name.is_empty())?;
    let folder = message.text(1).unwrap_or_default();
    let mark = match folder.contains('\\') && !folder.contains('/') {
        true => '\\',
        false => '/',
    };
    Some(match folder.is_empty() {
        true => name,
        false => format!("{}{mark}{name}", folder.trim_end_matches(mark)),
    })
}

/// How long the first of the sounds in `kept` lasts, in seconds: a table of
/// tables, one for each.
fn sounds(kept: Option<&[u8]>) -> f64 {
    let all = entries(kept.unwrap_or_default()).unwrap_or_default();
    let Some(Kept::Bytes(first)) = all.get("0") else {
        return 0.0;
    };
    let first = entries(first).unwrap_or_default();
    let number = |name: &str| match first.get(name) {
        Some(Kept::Number(n)) if *n > 0 => *n as f64,
        _ => 0.0,
    };
    let (samples, rate) = (number("Duration"), number("SampleRate"));
    match rate > 0.0 {
        true => samples / rate,
        false => 0.0,
    }
}

/// How fast a clip plays by `map`, which says when of its source it shows at
/// a time, whose frames are at `rate`.
///
/// It is a mark and numbers: the time of the last frame alone, for a source
/// that plays as it is, or before the two ends of a line, each a time and
/// the time of the source it shows. Else it is a table, whose points are a
/// message ([D455]).
///
/// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
fn speed(map: &[u8], rate: Option<f64>) -> Speed {
    let numbers: Vec<f64> = match (map.split_first(), map.split_first_chunk::<8>()) {
        // The highest byte first, in files of version 18 and later.
        (Some((2, numbers)), _) if numbers.len().is_multiple_of(8) => numbers
            .chunks_exact(8)
            .filter_map(|n| Some(f64::from_be_bytes(*n.first_chunk()?)))
            .collect(),
        (_, Some(([0, 0, 0, 0, 0, 0, 0, 1], numbers))) => numbers
            .chunks_exact(8)
            .filter_map(|n| Some(f64::from_le_bytes(*n.first_chunk()?)))
            .collect(),
        (None, _) => return Speed::Own,
        _ => return points(map).map_or(Speed::Curve, Speed::Along),
    };
    match numbers.as_slice() {
        [_] => Speed::Own,
        [_, from, to, shows, last] => {
            let (lasts, plays) = (to - from, last - shows);
            // Its last frame lies between two of the timeline's.
            let frame = 2.0 / rate.filter(|rate| *rate > 0.0).unwrap_or(24.0);
            match lasts > 0.0 && plays.is_finite() {
                true if (plays - lasts).abs() <= frame => Speed::Own,
                true => Speed::Along(vec![[*from, *shows], [*to, *last]]),
                false => Speed::Curve,
            }
        }
        _ => Speed::Curve,
    }
}

/// The points of the table `map`, or `None` where it holds none, or what
/// makes more than straight lines of them.
fn points(map: &[u8]) -> Option<Vec<[f64; 2]>> {
    /// The points, in the message; the two sides of one, in it.
    const POINT: u64 = 1;
    const CLOCK: u64 = 1;
    const SOURCE: u64 = 2;
    /// What stands before the message.
    const MARK: u8 = 0x80;
    let table = entries(map).ok()?;
    let Some(Kept::Bytes([MARK, points @ ..])) = table.get("KeyframesBA") else {
        return None;
    };
    let points: Vec<[f64; 2]> = Message::read(points)?
        .all(POINT)
        .map(|point| {
            let point = point.message()?;
            let side = |number: u64| match point.field(number) {
                None => Some(0.0),
                Some(Field::Real(n)) if n.is_finite() => Some(n),
                Some(_) => None,
            };
            let known = point.only(&[CLOCK, SOURCE]);
            known.then_some([side(CLOCK)?, side(SOURCE)?])
        })
        .collect::<Option<_>>()?;
    let onwards = points.windows(2).all(|pair| pair[1][0] > pair[0][0]);
    (points.len() >= 2 && onwards).then_some(points)
}

/// The error where what is packed is more than a project may hold.
fn spent() -> Diagnostic {
    Diagnostic::new(
        Kind::Invalid,
        format!(
            "what the project's clips keep unpacks past {} MiB",
            super::MAX_UNPACKED >> 20
        ),
    )
    .expected("a smaller project")
}

#[cfg(test)]
#[path = "../../tests/unit/drp/timelines.rs"]
mod tests;
