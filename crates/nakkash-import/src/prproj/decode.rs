//! Walks the objects of a `.prproj` file into a [`Project`]: from each
//! sequence to its tracks, their clips, what each clip shows and its chain
//! of components. The only place that knows which element holds what.
//!
//! What it meets on the way and does not know is a [`Problem`] with its
//! place, and the objects no sequence leads to are counted in
//! [`Project::skipped`].

use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nakkash_format::Result;
use roxmltree::{Document, Node};

use super::graph::Graph;
use super::graphic::{ShapeStyle, Text, outline};
use super::model::{
    Clip, Component, Key, Media, MediaKind, Mode, Param, Problem, Project, Ramp, RemapKey,
    Sequence, Source, Stream, Track, Transition, Value,
};
use crate::model::Color;
use crate::xml::Reach;

/// The clock's ticks in one second. Every time in the file is a count of
/// them, and every rate the ticks one frame lasts.
const TICKS: f64 = 254_016_000_000.0;

/// The rate of a sequence whose own does not read.
const FALLBACK_RATE: f64 = 25.0;

/// The rates a film or a file has, in frames a second.
const RATES: RangeInclusive<f64> = 1.0..=1000.0;

/// The ids of a sequence's track groups of picture and of sound.
const VIDEO: &str = "VideoTrackGroup";
const AUDIO: &str = "AudioTrackGroup";

/// The settings of a clip's parts the reader reads or knows to change no
/// frame, by the element they are in. Any other is reported, so a setting
/// the reader has not met does not go unnoticed.
const KNOWN: [(&str, &[&str]); 5] = [
    ("TrackItem", &["Node", "Start", "End"]),
    (
        "ClipTrackItem",
        &[
            "ComponentOwner",
            "TrackItem",
            "SubClip",
            "IsMuted",
            "HeadTransition",
            "TailTransition",
        ],
    ),
    (
        "VideoClipTrackItem",
        &[
            "ClipTrackItem",
            "FrameRect",
            "PixelAspectRatio",
            "ToneMapSettings",
            "SelectionComponents",
        ],
    ),
    (
        "Clip",
        &[
            "Node",
            "MarkerOwner",
            "Source",
            "ClipID",
            "InPoint",
            "OutPoint",
            "InUse",
            "PlaybackSpeed",
            "PlayBackwards",
            "TimeRemapping",
            "SelectedTrackIndex",
            "IsMulticam",
        ],
    ),
    (
        "VideoClip",
        &[
            "Clip",
            "AdjustmentLayer",
            "TimeInterpolationType",
            "FrameBlend",
            "FrameHold",
            "FrameHoldStart",
            "ScaleToFramePolicy",
            "ScaleToFrameSize",
            "PosterFrame",
            "FieldProcessing",
            "HoldFilters",
            "DeinterlaceOnHold",
            "ReverseFieldDominance",
        ],
    ),
];

/// Reads the project in `document`.
///
/// # Errors
/// An invalid diagnostic when its objects link to one another without end.
pub(super) fn decode(document: &Document<'_>) -> Result<Project> {
    let graph = Graph::of(document);
    let mut decoder = Decoder {
        graph: &graph,
        project: Project::default(),
        within: None,
    };
    let sequences = graph.all(document, "Sequence");
    decoder.project.version = document
        .root_element()
        .all("Project")
        .find_map(|node| node.attribute("Version")?.parse().ok());
    let mut met = HashSet::new();
    for node in sequences {
        if !met.insert(node.attribute("ObjectUID")) {
            let name = node.text_of("Name").unwrap_or("Sequence");
            decoder.within = None;
            decoder.problem(name, "a second sequence with the id of another (left out)");
            continue;
        }
        let sequence = decoder.sequence(node)?;
        decoder.project.sequences.push(sequence);
    }
    graph.check()?;
    let mut project = decoder.project;
    project.skipped = graph.unmet(document);
    Ok(project)
}

/// What the walk holds.
struct Decoder<'g, 'a, 'd> {
    graph: &'g Graph<'a, 'd>,
    project: Project,
    /// The id of the sequence being read.
    within: Option<String>,
}

impl<'a, 'd> Decoder<'_, 'a, 'd> {
    /// Notes `what` at `at`.
    fn problem(&mut self, at: &str, what: impl Into<String>) {
        self.project.problems.push(Problem {
            at: at.to_owned(),
            what: what.into(),
            sequence: self.within.clone(),
        });
    }

    /// The object the child `name` of `node` names, if any.
    fn linked(&self, node: Node<'a, 'd>, path: &[&str]) -> Result<Option<Node<'a, 'd>>> {
        match node.down(path) {
            Some(link) => self.graph.follow(link),
            None => Ok(None),
        }
    }

    /// The objects the elements `item` under `path` of `node` name, in the
    /// order of their `Index`; `None` for each the file does not hold.
    fn list(
        &self,
        node: Node<'a, 'd>,
        path: &[&str],
        item: &'static str,
    ) -> Result<Vec<Option<Node<'a, 'd>>>> {
        let Some(list) = node.down(path) else {
            return Ok(Vec::new());
        };
        let mut links: Vec<(u32, Node<'a, 'd>)> = list
            .all(item)
            .map(|link| {
                let index = link.attribute("Index").and_then(|i| i.parse().ok());
                (index.unwrap_or(u32::MAX), link)
            })
            .collect();
        links.sort_by_key(|(index, _)| *index);
        links
            .into_iter()
            .map(|(_, link)| self.graph.follow(link))
            .collect()
    }

    /// One sequence.
    fn sequence(&mut self, node: Node<'a, 'd>) -> Result<Sequence> {
        let name = node.text_of("Name").unwrap_or("Sequence").to_owned();
        self.within = node.attribute("ObjectUID").map(str::to_owned);
        let mut sequence = Sequence {
            id: node.attribute("ObjectUID").unwrap_or_default().to_owned(),
            size: [0, 0],
            pixel_aspect: 1.0,
            frame_rate: FALLBACK_RATE,
            video: Vec::new(),
            audio: Vec::new(),
            linear: false,
            name,
        };
        let at = sequence.name.clone();
        for entry in node
            .child("TrackGroups")
            .into_iter()
            .flat_map(|groups| groups.all("TrackGroup"))
        {
            let Some(group) = self.linked(entry, &["Second"])? else {
                self.problem(&at, "a track group the file does not hold (left out)");
                continue;
            };
            match group.tag_name().name() {
                VIDEO => {
                    sequence.size = rect(group.text_of("FrameRect"));
                    sequence.pixel_aspect = ratio(group.text_of("PixelAspectRatio"));
                    match rate(group.child("TrackGroup")) {
                        Some(rate) => sequence.frame_rate = rate,
                        None => self.problem(
                            &at,
                            format!("a frame rate it cannot read ({FALLBACK_RATE} a second)"),
                        ),
                    }
                    sequence.linear = flag(group, "AllowLinearCompositing");
                    if let Some(owner) = self.linked(group, &["ComponentOwner", "Components"])?
                        && !self
                            .list(owner, &["ComponentChain", "Components"], "Component")?
                            .is_empty()
                    {
                        self.problem(&at, "effects on the whole sequence (left out)");
                    }
                    sequence.video = self.tracks(group, &at)?;
                }
                AUDIO => sequence.audio = self.tracks(group, &at)?,
                other => {
                    let items = self
                        .list(group, &["TrackGroup", "Tracks"], "Track")?
                        .into_iter()
                        .flatten()
                        .flat_map(|track| track.descendants())
                        .filter(|node| node.has_tag_name("TrackItem"))
                        .count();
                    if items > 0 {
                        self.problem(
                            &at,
                            format!("{items} clips on a `{other}`, captions or data (left out)"),
                        );
                    }
                }
            }
        }
        Ok(sequence)
    }

    /// The tracks of a track group, the lowest first.
    fn tracks(&mut self, group: Node<'a, 'd>, at: &str) -> Result<Vec<Track>> {
        let mut tracks = Vec::new();
        for node in self.list(group, &["TrackGroup", "Tracks"], "Track")? {
            let Some(clips) = node.and_then(|track| track.child("ClipTrack")) else {
                self.problem(at, "a track the file does not hold (left out)");
                continue;
            };
            let mut track = Track {
                id: clips
                    .child("Track")
                    .and_then(|track| track.text_of("ID")?.parse().ok()),
                muted: clips
                    .child("Track")
                    .is_some_and(|track| flag(track, "IsMuted")),
                clips: Vec::new(),
                transitions: Vec::new(),
            };
            for item in self.list(clips, &["ClipItems", "TrackItems"], "TrackItem")? {
                match item {
                    Some(item) => track.clips.extend(self.clip(item, at)?),
                    None => self.problem(at, "a clip the file does not hold (left out)"),
                }
            }
            track.clips.sort_by(|a, b| a.start.total_cmp(&b.start));
            for item in self
                .list(clips, &["TransitionItems", "TrackItems"], "TrackItem")?
                .into_iter()
                .flatten()
            {
                track.transitions.extend(self.transition(item, at)?);
            }
            track
                .transitions
                .sort_by(|a, b| a.start.total_cmp(&b.start));
            tracks.push(track);
        }
        Ok(tracks)
    }

    /// One transition, or `None` for one that takes no time.
    fn transition(&mut self, item: Node<'a, 'd>, at: &str) -> Result<Option<Transition>> {
        let base = item.child("TransitionTrackItem");
        let span = base.and_then(|base| base.child("TrackItem"));
        let edge = |name: &str| span.and_then(|span| seconds(span.text_of(name)));
        let start = edge("Start").unwrap_or(0.0);
        let Some(end) = edge("End").filter(|end| *end > start) else {
            self.problem(at, "a transition that ends where it starts (left out)");
            return Ok(None);
        };
        let of = |name: &str| base.and_then(|base| base.text_of(name));
        let match_name = match of("MatchName") {
            Some(name) => Some(name),
            // Older files name it on its component alone.
            None => self
                .linked(item, &["VideoFilterComponent"])?
                .and_then(|component| component.text_of("MatchName")),
        };
        let share = |name: &str, rest: f64| {
            let share = item.text_of(name).and_then(number).unwrap_or(rest);
            share.clamp(0.0, 1.0)
        };
        let progress = [share("StartPercent", 0.0), share("EndPercent", 1.0)];
        Ok(Some(Transition {
            match_name: hosted(match_name.unwrap_or_default()).to_owned(),
            name: of("DisplayName").map(str::to_owned),
            start,
            end,
            progress: match flag(item, "Reverse") {
                true => [1.0 - progress[0], 1.0 - progress[1]],
                false => progress,
            },
        }))
    }

    /// One clip, or `None`, with a problem, for one that never shows.
    fn clip(&mut self, item: Node<'a, 'd>, at: &str) -> Result<Option<Clip>> {
        let Some(owner) = item.child("ClipTrackItem") else {
            self.problem(
                at,
                format!("a `{}` on a track (left out)", item.tag_name().name()),
            );
            return Ok(None);
        };
        let sub = self.linked(owner, &["SubClip"])?;
        let name = sub
            .and_then(|sub| sub.text_of("Name"))
            .unwrap_or("Clip")
            .to_owned();
        let at = format!("{at}/{name}");
        let span = owner.child("TrackItem");
        let edge = |name: &str| span.and_then(|span| seconds(span.text_of(name)));
        let start = edge("Start").unwrap_or(0.0);
        let Some(end) = edge("End").filter(|end| *end > start) else {
            self.problem(&at, "a clip that ends where it starts (left out)");
            return Ok(None);
        };
        self.unknown_settings(item, &at);
        self.unknown_settings(owner, &at);
        span.into_iter()
            .for_each(|span| self.unknown_settings(span, &at));
        let shown = match sub {
            Some(sub) => self.linked(sub, &["Clip"])?,
            None => None,
        };
        // A clip of picture or sound wraps the settings both have.
        let base = shown.map(|shown| shown.child("Clip").unwrap_or(shown));
        for part in [shown, base].into_iter().flatten() {
            self.unknown_settings(part, &at);
        }
        let of = |name: &str| base.and_then(|base| base.text_of(name));
        let speed = of("PlaybackSpeed")
            .and_then(number)
            .filter(|speed| *speed != 0.0)
            .unwrap_or(1.0);
        let in_point = seconds(of("InPoint")).unwrap_or(0.0);
        let setting = |name: &str| shown.and_then(|shown| shown.text_of(name));
        let hold = match setting("FrameHold") {
            None | Some("0") => None,
            Some("4") => seconds(setting("FrameHoldStart")).or(Some(in_point)),
            Some(mode) => {
                self.problem(
                    &at,
                    format!("a frame hold the reader does not know, {mode} (it plays on)"),
                );
                None
            }
        };
        let blended = matches!(setting("TimeInterpolationType"), Some("1" | "2"))
            || setting("FrameBlend") == Some("true") && speed != 1.0;
        if blended {
            self.problem(
                &at,
                "frames blended where its speed changes (each frame is shown as it is)",
            );
        }
        let remap = match base {
            Some(base) => self.remap(base, &at)?,
            None => Vec::new(),
        };
        let source_duration = match base {
            Some(base) => self
                .linked(base, &["Source"])?
                .and_then(|source| seconds(source.text_of("OriginalDuration")))
                .filter(|duration| *duration > 0.0)
                .unwrap_or(0.0),
            None => 0.0,
        };
        let clip = Clip {
            start,
            end,
            in_point,
            out_point: seconds(of("OutPoint")).unwrap_or(in_point + (end - start) * speed.abs()),
            reversed: base.is_some_and(|base| flag(base, "PlayBackwards")) != (speed < 0.0),
            speed: speed.abs(),
            source_duration,
            remap,
            hold,
            camera: base
                .filter(|base| flag(*base, "IsMulticam"))
                .map(|base| base.text_of("SelectedTrackIndex"))
                .map(|index| index.and_then(|index| index.parse().ok()).unwrap_or(0)),
            fitted: matches!(setting("ScaleToFramePolicy"), Some("1"))
                || setting("ScaleToFrameSize") == Some("true"),
            enabled: !flag(owner, "IsMuted"),
            adjustment: shown.is_some_and(|shown| flag(shown, "AdjustmentLayer")),
            source: match base {
                Some(base) => self.source(base, &at)?,
                None => Source::Missing,
            },
            frame: rect(item.text_of("FrameRect")),
            components: self.components(owner, &at)?,
            name,
        };
        if clip.source == Source::Missing {
            self.problem(&at, "a source the file does not hold (drawn as nothing)");
        }
        Ok(Some(clip))
    }

    /// The keys of a clip whose speed varies, in time order.
    fn remap(&mut self, clip: Node<'a, 'd>, at: &str) -> Result<Vec<RemapKey>> {
        let Some(remapping) = self.linked(clip, &["TimeRemapping"])? else {
            return Ok(Vec::new());
        };
        let Some(speed) = self.linked(remapping, &["Keyframes"])? else {
            self.problem(
                at,
                "a varying speed the file does not hold (it plays evenly)",
            );
            return Ok(Vec::new());
        };
        let mut keys: Vec<RemapKey> = speed
            .text_of("Keyframes")
            .unwrap_or_default()
            .split(';')
            .filter_map(|key| {
                let mut fields = key.trim().split(',');
                Some(RemapKey {
                    time: seconds(fields.next())?,
                    source: number(fields.next()?)?,
                    ramp: match fields.next() {
                        Some("7") => Ramp::Start,
                        Some("8") => Ramp::End,
                        _ => Ramp::None,
                    },
                })
            })
            .collect();
        keys.sort_by(|a, b| a.time.total_cmp(&b.time));
        keys.dedup_by(|b, a| a.time == b.time);
        Ok(keys)
    }

    /// Notes each element of `part`, a part of a clip, that [`KNOWN`] does
    /// not list for it.
    fn unknown_settings(&mut self, part: Node<'a, 'd>, at: &str) {
        let name = part.tag_name().name();
        let Some((_, known)) = KNOWN.iter().find(|(tag, _)| *tag == name) else {
            return;
        };
        let mut unknown: Vec<&str> = part
            .children()
            .filter(Node::is_element)
            .map(|child| child.tag_name().name())
            .filter(|child| !known.contains(child))
            .collect();
        unknown.sort_unstable();
        unknown.dedup();
        for setting in unknown {
            self.problem(
                at,
                format!("a clip setting the reader does not know, `{setting}` (left out)"),
            );
        }
    }

    /// What `clip` shows, its media item read into the project.
    fn source(&mut self, clip: Node<'a, 'd>, at: &str) -> Result<Source> {
        let Some(source) = self.linked(clip, &["Source"])? else {
            return Ok(Source::Missing);
        };
        if let Some(sequence) = self.linked(source, &["SequenceSource", "Sequence"])? {
            let id = sequence.attribute("ObjectUID").unwrap_or_default();
            return Ok(Source::Sequence(id.to_owned()));
        }
        let Some(media) = self.linked(source, &["MediaSource", "Media"])? else {
            return Ok(Source::Missing);
        };
        let id = media
            .attribute("ObjectUID")
            .or_else(|| media.attribute("ObjectID"))
            .unwrap_or_default()
            .to_owned();
        if !self.project.media.contains_key(&id) {
            let read = self.media(media, at)?;
            self.project.media.insert(id.clone(), read);
        }
        Ok(Source::Media(id))
    }

    /// One media item.
    fn media(&mut self, node: Node<'a, 'd>, at: &str) -> Result<Media> {
        let stream = self.linked(node, &["VideoStream"])?;
        let still = stream.is_some_and(|stream| flag(stream, "IsStill"));
        let path = node
            .text_of("FilePath")
            .or_else(|| node.text_of("ActualMediaFilePath"))
            .or_else(|| node.text_of("RelativePath"))
            .unwrap_or_default();
        let sound = match stream {
            Some(_) => None,
            None => self.linked(node, &["AudioStream"])?,
        };
        Ok(Media {
            name: node
                .text_of("Title")
                .unwrap_or_else(|| crate::map::file_name(path))
                .to_owned(),
            kind: match made(path) {
                None => MediaKind::File {
                    path: path.to_owned(),
                },
                Some(code) => match code.as_str() {
                    "GRFV" => MediaKind::Graphic,
                    "COLR" => MediaKind::Matte {
                        color: node
                            .child("ImporterPrefs")
                            .and_then(|settings| self.graph.packed(settings))
                            .and_then(matte_color)
                            .unwrap_or_else(|| {
                                self.problem(at, "a matte colour it cannot read (drawn black)");
                                BLACK
                            }),
                    },
                    "BLAK" => MediaKind::Matte { color: BLACK },
                    _ => MediaKind::Generated { code },
                },
            },
            size: rect(stream.and_then(|stream| stream.text_of("FrameRect"))),
            pixel_aspect: ratio(stream.and_then(|stream| stream.text_of("PixelAspectRatio"))),
            frame_rate: match still {
                true => 0.0,
                false => rate(stream).unwrap_or(0.0),
            },
            duration: match still {
                true => 0.0,
                false => seconds(
                    stream
                        .or(sound)
                        .and_then(|stream| stream.text_of("Duration")),
                )
                .unwrap_or(0.0),
            },
        })
    }

    /// The components of the chain the clip `owner` has.
    fn components(&mut self, owner: Node<'a, 'd>, at: &str) -> Result<Vec<Component>> {
        let Some(chain) = self.linked(owner, &["ComponentOwner", "Components"])? else {
            return Ok(Vec::new());
        };
        let mut components = self.chain(
            chain,
            &["ComponentChain", "Components"],
            "Component",
            at,
            Nesting::Clip,
        )?;
        // The groups of a graphic: which component is in which.
        if let Some(map) = self.linked(chain, &["ComponentGroupMap"])? {
            let mut parents: HashMap<u32, Option<u32>> = HashMap::new();
            for pin in self
                .list(map, &["PinVector"], "PinVectorItem")?
                .into_iter()
                .flatten()
            {
                let id = |name: &str| pin.text_of(name).and_then(|id| id.parse::<u32>().ok());
                if let Some(child) = id("ChildPinID") {
                    parents.insert(child, id("ParentPinID").filter(|parent| *parent != child));
                }
            }
            for component in &mut components {
                component.group = component
                    .id
                    .and_then(|id| parents.get(&id).copied())
                    .flatten();
            }
        }
        Ok(components)
    }

    /// The components the elements `item` under `path` of `node` name.
    fn chain(
        &mut self,
        node: Node<'a, 'd>,
        path: &[&str],
        item: &'static str,
        at: &str,
        nesting: Nesting,
    ) -> Result<Vec<Component>> {
        let mut components = Vec::new();
        for node in self.list(node, path, item)? {
            match node {
                Some(node) => components.extend(self.component(node, at, nesting)?),
                None => self.problem(at, "an effect the file does not hold (left out)"),
            }
        }
        Ok(components)
    }

    /// One component; `None`, with a problem, for one without a match name.
    fn component(
        &mut self,
        node: Node<'a, 'd>,
        at: &str,
        nesting: Nesting,
    ) -> Result<Option<Component>> {
        // A component of sound wraps the settings both kinds have.
        let base = node
            .child("Component")
            .or_else(|| node.down(&["AudioComponent", "Component"]));
        let of = |name: &str| base.and_then(|base| base.text_of(name));
        let named = node
            .text_of("MatchName")
            .or_else(|| node.text_of("FilterMatchName"));
        let Some(match_name) = named else {
            self.problem(
                at,
                format!(
                    "a `{}` the reader does not know (left out)",
                    node.tag_name().name()
                ),
            );
            return Ok(None);
        };
        let match_name = hosted(match_name).to_owned();
        let at = format!("{at}/{match_name}");
        let mut params = Vec::new();
        if let Some(base) = base {
            let listed = self.list(base, &["Params"], "Param")?;
            // The effects the editing tool draws by itself number none of
            // their parameters, so those go by their place.
            let placed = listed
                .iter()
                .flatten()
                .all(|param| param.text_of("ParameterID") == Some("-1"));
            for (index, param) in listed.into_iter().enumerate() {
                match param {
                    Some(param) if param.has_tag_name("AudioComponentParam") => {
                        params.extend(level(param, index));
                    }
                    Some(param) => {
                        params.extend(self.param(param, placed.then_some(index), &match_name, &at))
                    }
                    None => self.problem(&at, "a parameter the file does not hold (left out)"),
                }
            }
        }
        Ok(Some(Component {
            name: of("InstanceName").map(str::to_owned),
            enabled: !base.is_some_and(|base| flag(base, "Bypass")),
            id: of("ID").and_then(|id| id.parse().ok()),
            group: None,
            params,
            masks: match nesting {
                Nesting::Clip => {
                    self.chain(node, &["SubComponents"], "SubComponent", &at, Nesting::Mask)?
                }
                Nesting::Mask => Vec::new(),
            },
            match_name,
        }))
    }

    /// One parameter; `None` for one that only heads a group of others, and
    /// one without a number, which no table can name. One of a component
    /// that numbers none goes by its place `index`, counted from 1.
    /// `component` is the match name of what it is a parameter of.
    fn param(
        &mut self,
        node: Node<'a, 'd>,
        index: Option<usize>,
        component: &str,
        at: &str,
    ) -> Option<Param> {
        let control = Control::of(node);
        if control == Control::Heading {
            return None;
        }
        let id = match index {
            Some(index) => u32::try_from(index).ok()?.checked_add(1)?,
            None => node.text_of("ParameterID")?.parse().ok()?,
        };
        let name = node.text_of("Name").map(str::to_owned);
        let packed = Packed::of(component, id);
        // A parameter that does not vary may still hold the keys it had.
        let varies = node.text_of("IsTimeVarying") != Some("false");
        let keys: Vec<Key> = match node.text_of("Keyframes").filter(|_| varies) {
            Some(keys) => keys
                .split(';')
                .filter(|key| !key.trim().is_empty())
                .filter_map(|key| match control {
                    Control::Blob => packed.key(key),
                    _ => control.key(key),
                })
                .collect(),
            None => Vec::new(),
        };
        let value = match (keys.is_empty(), control) {
            (false, _) => Stream::Keyed(in_order(keys)),
            (true, Control::Blob) => Stream::Still(
                node.child("StartKeyframeValue")
                    .and_then(|value| self.graph.packed(value))
                    .and_then(|value| packed.value(value))
                    .unwrap_or(Value::Data(0)),
            ),
            (true, _) => match node
                .text_of("StartKeyframe")
                .and_then(|key| control.key(key))
            {
                Some(key) => Stream::Still(key.value),
                None => {
                    self.problem(at, format!("a value of parameter {id} it cannot read"));
                    return None;
                }
            },
        };
        let kept = (READ_LATER == component && matches!(value, Stream::Still(Value::Data(_))))
            .then(|| match node.child("StartKeyframeValue") {
                Some(value) => self.graph.packed(value).and_then(bytes_of),
                // A file leaves the element out where there is nothing.
                None => Some(Vec::new()),
            })
            .flatten()
            .filter(|bytes| bytes.len() <= MOST_KEPT);
        Some(Param {
            id,
            name,
            value,
            kept,
        })
    }
}

/// One parameter of a component of sound. They have no numbers, so it goes
/// by its place. A file leaves out a switch that is off, which comes first,
/// and a level at the top of its scale.
fn level(node: Node<'_, '_>, index: usize) -> Option<Param> {
    let control = Control::Number;
    let keys: Vec<Key> = node
        .text_of("Keyframes")
        .unwrap_or_default()
        .split(';')
        .filter_map(|key| control.key(key))
        .collect();
    let value = match keys.is_empty() {
        false => Stream::Keyed(in_order(keys)),
        true => Stream::Still(
            node.text_of("StartKeyframe")
                .and_then(|key| control.key(key))
                .map_or(Value::Number(f64::from(index != 0)), |key| key.value),
        ),
    };
    Some(Param {
        id: u32::try_from(index).ok()?,
        name: node.text_of("Name").map(str::to_owned),
        value,
        kept: None,
    })
}

/// What a component is part of. A mask has no masks of its own, so a file
/// where one does cannot nest them without end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Nesting {
    /// A clip's chain.
    Clip,
    /// Another component, which applies within it.
    Mask,
}

/// `keys` in time order; of several at one time the last counts.
fn in_order(mut keys: Vec<Key>) -> Vec<Key> {
    keys.sort_by(|a, b| a.time.total_cmp(&b.time));
    let mut ordered: Vec<Key> = Vec::with_capacity(keys.len());
    for key in keys {
        match ordered.last_mut() {
            Some(last) if last.time == key.time => *last = key,
            _ => ordered.push(key),
        }
    }
    ordered
}

/// What a parameter's control holds, by the code the file stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Control {
    /// A number: a whole one, a slider or an angle.
    Number,
    /// On or off.
    Switch,
    /// A colour.
    Color,
    /// A point.
    Point,
    /// A menu.
    Choice,
    /// Data of its effect's own.
    Blob,
    /// The start or end of a group of parameters, or a button: no value.
    Heading,
}

/// The classes of the parameters that hold a colour, a switch and a whole
/// number.
const COLORS: &str = "0fde4e9f-f895-4ba3-b0fe-9a6feafda583";
const SWITCHES: &str = "cc12343e-f113-4d3b-ae05-b287db77d461";
const WHOLES: &str = "6e02e8bb-2569-46b2-8ab1-4ab11c43e9c8";

/// How a key moves, by the codes the file stores.
const HOLD: &str = "4";
const BEZIER: &str = "5";

impl Control {
    /// The control of the parameter `param`. Newer files leave its code out
    /// where the element's name, or its class, says as much.
    fn of(param: Node<'_, '_>) -> Control {
        match param.tag_name().name() {
            "ArbVideoComponentParam" => return Control::Blob,
            "PointComponentParam" => return Control::Point,
            _ => {}
        }
        match param.text_of("ParameterControlType") {
            Some("4") => Control::Switch,
            Some("5") => Control::Color,
            Some("6") => Control::Point,
            Some("7" | "10") => Control::Choice,
            Some("11" | "12" | "16") => Control::Heading,
            Some(_) => Control::Number,
            None => match param.attribute("ClassID") {
                Some(COLORS) => Control::Color,
                Some(SWITCHES) => Control::Switch,
                // A whole number that cannot take the values between two of
                // its keys is a menu's choice.
                Some(WHOLES) if flag(param, "DiscontinuousInterpolate") => Control::Choice,
                _ => Control::Number,
            },
        }
    }

    /// The key `text` spells: its time, its value, how it moves, then the
    /// speed and the influence into it and out of it, and for a point the
    /// handles of its path.
    fn key(self, text: &str) -> Option<Key> {
        let fields: Vec<&str> = text.trim().split(',').collect();
        let field = |i: usize| fields.get(i).copied();
        let ease = |i: usize| {
            [
                field(i).and_then(number).unwrap_or(0.0),
                field(i + 1).and_then(number).unwrap_or(0.0).clamp(0.0, 1.0),
            ]
        };
        let pair = |i: usize| Some([number(field(i)?)?, number(field(i + 1)?)?]);
        Some(Key {
            time: seconds(field(0))?,
            value: self.value(field(1)?)?,
            mode: match field(2) {
                Some(HOLD) => Mode::Hold,
                Some(BEZIER) => Mode::Bezier,
                _ => Mode::Linear,
            },
            arrive: ease(4),
            leave: ease(6),
            handles: match self {
                // A path that is straight at the key keeps handles it does
                // not use.
                Control::Point if field(8) != Some("0") => {
                    pair(10).zip(pair(12)).map(|(into, out)| [into, out])
                }
                _ => None,
            },
        })
    }

    /// The value `text` spells.
    fn value(self, text: &str) -> Option<Value> {
        Some(match self {
            Control::Number => Value::Number(number(text).or_else(|| switch(text))?),
            Control::Switch => Value::Switch(match text {
                "true" => true,
                "false" => false,
                other => number(other)? != 0.0,
            }),
            // A control no panel shows has a menu's code, whatever it holds.
            Control::Choice => match text.parse() {
                Ok(choice) => Value::Choice(choice),
                Err(_) => Value::Number(number(text).or_else(|| switch(text))?),
            },
            Control::Color => Value::Color(wide_color(text.parse().ok()?)),
            Control::Point => {
                let (x, y) = text.split_once(':')?;
                Value::Point([number(x)?, number(y)?])
            }
            Control::Blob | Control::Heading => return None,
        })
    }
}

/// `true` and `false` as 1 and 0.
fn switch(text: &str) -> Option<f64> {
    match text {
        "true" => Some(1.0),
        "false" => Some(0.0),
        _ => None,
    }
}

/// The bytes `packed` spells in base64.
fn bytes_of(packed: &str) -> Option<Vec<u8>> {
    let packed: String = packed.split_ascii_whitespace().collect();
    STANDARD.decode(packed).ok()
}

/// The effect whose data its mapping reads, so its bytes are kept.
const READ_LATER: &str = "ADBE Lumetri";

/// The most bytes of one value kept: twice the longest its mapping reads.
const MOST_KEPT: usize = 4096;

/// What a packed value holds, by the parameter it is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Packed {
    /// A text's document.
    Text,
    /// A shape's paints.
    Style,
    /// An outline, or data of an effect's own.
    Other,
}

impl Packed {
    /// What the parameter `id` of the component `match_name` holds.
    fn of(match_name: &str, id: u32) -> Packed {
        match (match_name, id) {
            (super::TEXT, 1) => Packed::Text,
            (super::SHAPE, 2) => Packed::Style,
            _ => Packed::Other,
        }
    }

    /// One key: when it is, and its value. It has no interpolation of its
    /// own: a text holds until the next key, an outline moves straight to it.
    fn key(self, text: &str) -> Option<Key> {
        let (time, packed) = text.split_once(',')?;
        let value = self.value(packed)?;
        Some(Key {
            time: seconds(Some(time))?,
            mode: match value {
                Value::Path(_) => Mode::Linear,
                _ => Mode::Hold,
            },
            value,
            arrive: [0.0; 2],
            leave: [0.0; 2],
            handles: None,
        })
    }

    /// The value kept as base64 in `packed`, by its length alone where it is
    /// laid out other than the reader knows.
    fn value(self, packed: &str) -> Option<Value> {
        let bytes = bytes_of(packed)?;
        let read = match self {
            Packed::Text => Text::read(&bytes).map(|text| Value::Text(Box::new(text))),
            Packed::Style => ShapeStyle::read(&bytes).map(|style| Value::Style(Box::new(style))),
            Packed::Other => outline(&bytes).map(Value::Path),
        };
        Some(read.unwrap_or(Value::Data(bytes.len())))
    }
}

/// A colour in 64 bits: alpha, red, green and blue, 16 each, the high byte
/// of each its 8-bit level.
fn wide_color(packed: u64) -> Color {
    let channel = |shift: u32| ((packed >> shift) & 0xFF) as f64 / 255.0;
    Color {
        r: channel(40),
        g: channel(24),
        b: channel(8),
        a: channel(56),
    }
}

/// Opaque black.
const BLACK: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// The colour of a matte, the first three bytes of the settings its media
/// item keeps: red, green, blue.
fn matte_color(settings: &str) -> Option<Color> {
    let packed: String = settings.split_ascii_whitespace().collect();
    let bytes = STANDARD.decode(packed).ok()?;
    let [r, g, b, ..] = bytes.as_slice() else {
        return None;
    };
    let level = |byte: &u8| f64::from(*byte) / 255.0;
    Some(Color {
        r: level(r),
        g: level(g),
        b: level(b),
        a: 1.0,
    })
}

/// The four-letter code of a picture the editing tool makes, which its
/// media item keeps as a number where a file has its path.
fn made(path: &str) -> Option<String> {
    let code: u32 = path.parse().ok()?;
    let letters = code.to_be_bytes();
    letters
        .iter()
        .all(|b| b.is_ascii_graphic() || *b == b' ')
        .then(|| letters.iter().map(|b| char::from(*b)).collect())
}

/// `match_name` without the prefix that says who hosts the effect.
fn hosted(match_name: &str) -> &str {
    match match_name.split_once('.') {
        Some((host, name)) if host.len() == 2 => name,
        _ => match_name,
    }
}

/// A finite number.
fn number(text: &str) -> Option<f64> {
    text.trim().parse().ok().filter(|n: &f64| n.is_finite())
}

/// Whether the child `name` of `node` says yes.
fn flag(node: Node<'_, '_>, name: &str) -> bool {
    node.text_of(name) == Some("true")
}

/// A count of ticks, in seconds.
fn seconds(ticks: Option<&str>) -> Option<f64> {
    let ticks: i64 = ticks?.trim().parse().ok()?;
    Some(ticks as f64 / TICKS)
}

/// The frames per second of `node`'s `FrameRate`, the ticks of one frame.
fn rate(node: Option<Node<'_, '_>>) -> Option<f64> {
    let ticks: i64 = node?.text_of("FrameRate")?.parse().ok()?;
    let rate = TICKS / ticks as f64;
    RATES.contains(&rate).then_some(rate)
}

/// The width and height of a rectangle written `left,top,right,bottom`.
fn rect(text: Option<&str>) -> [u32; 2] {
    let edges: Vec<i64> = text
        .unwrap_or_default()
        .split(',')
        .filter_map(|edge| edge.trim().parse().ok())
        .collect();
    let side = |from: i64, to: i64| u32::try_from(to.saturating_sub(from)).unwrap_or(0);
    match edges.as_slice() {
        [left, top, right, bottom] => [side(*left, *right), side(*top, *bottom)],
        _ => [0, 0],
    }
}

/// A ratio written `1,1`; 1 when it does not read.
fn ratio(text: Option<&str>) -> f64 {
    text.and_then(|text| {
        let (width, height) = text.split_once(',')?;
        Some(number(width)? / number(height)?)
    })
    .filter(|ratio| ratio.is_finite() && *ratio > 0.0)
    .unwrap_or(1.0)
}

#[cfg(test)]
#[path = "../../tests/unit/prproj/decode.rs"]
mod tests;
