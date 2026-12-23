//! From the file's elements to the [`Project`] model: which element holds
//! what, and what one that is left out stands for.
//!
//! What an attribute stands for when it is left out follows the format's
//! published document type; the few places where files say otherwise are
//! marked.

use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;

use roxmltree::{Document, Node};

use super::model::{
    Angle, Asset, Blend, Clip, Content, Crop, Effect, Fade, Filter, Fit, Key, KeyEase, Level,
    Marker, Param, Problem, Project, Run, Sequence, SequenceKind, Shape, Sides, Spine, Stream,
    Style, Template, Text, TimePoint, Transform, Transition,
};
use super::value;
use crate::xml::{self, Reach};

/// The most clips connected to one another, or inside one another.
const DEEPEST: usize = 64;

/// The elements of a clip that say nothing of its picture or its sound.
const ORGANISING: [&str; 7] = [
    "note",
    "metadata",
    "keyword",
    "rating",
    "analysis-marker",
    "hidden-clip-marker",
    "reserved",
];

/// The elements that are clips.
const CLIPS: [&str; 12] = [
    "asset-clip",
    "audio",
    "audition",
    "caption",
    "clip",
    "gap",
    "mc-clip",
    "ref-clip",
    "spine",
    "sync-clip",
    "title",
    "video",
];

/// Reads the whole project.
pub(super) fn decode(document: &Document<'_>) -> Project {
    let root = document.root_element();
    let resources: Vec<Node<'_, '_>> = root
        .descendants()
        .filter(|node| node.has_tag_name("resources"))
        .flat_map(|resources| resources.children().filter(Node::is_element))
        .collect();
    let named = |tag: &'static str| {
        resources
            .iter()
            .filter(move |node| node.has_tag_name(tag))
            .filter_map(|node| Some((node.attribute("id")?.to_owned(), *node)))
    };
    let formats: HashMap<String, Format> = named("format")
        .map(|(id, node)| (id, Format::of(node)))
        .collect();
    let mut reader = Reader {
        project: Project {
            version: root.attribute("version").map(str::to_owned),
            effects: named("effect")
                .map(|(id, node)| (id, effect(node)))
                .collect(),
            ..Project::default()
        },
        formats,
        lengths: HashMap::new(),
        names: HashMap::new(),
        sequence: None,
        at: String::new(),
    };
    for (id, node) in named("asset") {
        let asset = reader.asset(node);
        reader.lengths.insert(id.clone(), asset.duration);
        reader.names.insert(id.clone(), asset.name.clone());
        reader.project.assets.insert(id, asset);
    }
    let media: Vec<(String, Node<'_, '_>)> = named("media").collect();
    for (id, node) in &media {
        if let Some(name) = node.attribute("name") {
            reader.names.insert(id.clone(), name.to_owned());
        }
        let length = node
            .child("sequence")
            .and_then(|sequence| value::time(sequence.attribute("duration")?));
        if let Some(length) = length {
            reader.lengths.insert(id.clone(), length);
        }
    }
    let projects = root
        .descendants()
        .filter(|node| node.has_tag_name("project"));
    for (index, project) in projects
        .filter_map(|project| Some((project, project.child("sequence")?)))
        .enumerate()
    {
        let (project, sequence) = project;
        let id = format!("project {}", index + 1);
        let name = project.attribute("name").unwrap_or("Project");
        reader.sequence(id, name, SequenceKind::Project, sequence);
    }
    for (id, node) in &media {
        let name = node.attribute("name").unwrap_or(id);
        if let Some(sequence) = node.child("sequence") {
            reader.sequence(id.clone(), name, SequenceKind::Compound, sequence);
        } else if let Some(multicam) = node.child("multicam") {
            reader.sequence(id.clone(), name, SequenceKind::Multicam, multicam);
        }
    }
    reader.passed_over(root);
    reader.project
}

/// What a clip or a sequence names as its format.
#[derive(Debug, Clone, Copy, Default)]
struct Format {
    size: [u32; 2],
    pixel_aspect: f64,
    /// 0 for a still's.
    rate: f64,
}

impl Format {
    /// The format of the element `node`; what it leaves out, its name may
    /// say.
    fn of(node: Node<'_, '_>) -> Format {
        let side = |name: &str| node.attribute(name)?.trim().parse::<u32>().ok();
        let known = node.attribute("name").and_then(value::named_format);
        let size = match (side("width"), side("height")) {
            (Some(width), Some(height)) => [width, height],
            _ => known.map_or([0; 2], |(size, _)| size),
        };
        let part = |name: &str| node.attribute(name).and_then(value::number);
        let aspect = part("paspH").zip(part("paspV")).map(|(h, v)| h / v);
        Format {
            size,
            pixel_aspect: aspect
                .filter(|aspect| (0.1..=10.0).contains(aspect))
                .unwrap_or(1.0),
            rate: node
                .attribute("frameDuration")
                .and_then(value::rate)
                .or(known.map(|(_, rate)| rate))
                .unwrap_or(0.0),
        }
    }
}

/// The effect of the element `node`.
fn effect(node: Node<'_, '_>) -> Effect {
    let text = |name: &str| node.attribute(name).unwrap_or_default().to_owned();
    Effect {
        name: text("name"),
        uid: text("uid"),
    }
}

/// The reading of one file.
struct Reader {
    project: Project,
    formats: HashMap<String, Format>,
    /// How long each asset and each compound clip is, by id.
    lengths: HashMap<String, f64>,
    /// What each of them is called, by id.
    names: HashMap<String, String>,
    /// The id of the sequence being read.
    sequence: Option<String>,
    /// Where in it the reader is, for the problems.
    at: String,
}

/// A clip's times as its element states them.
struct Times {
    offset: Option<f64>,
    start: Option<f64>,
    duration: f64,
}

impl Reader {
    /// Notes `what` about where the reader is.
    fn problem(&mut self, what: impl Into<String>) {
        self.project.problems.push(Problem {
            at: self.at.clone(),
            what: what.into(),
            sequence: self.sequence.clone(),
        });
    }

    /// Notes `what` once in the sequence, whatever clip it is about.
    fn problem_once(&mut self, what: &str) {
        let at = self.at.split('/').next().unwrap_or_default().to_owned();
        let problem = Problem {
            at,
            what: what.to_owned(),
            sequence: self.sequence.clone(),
        };
        if !self.project.problems.contains(&problem) {
            self.project.problems.push(problem);
        }
    }

    /// Counts the elements that say nothing of the picture or the sound.
    fn passed_over(&mut self, root: Node<'_, '_>) {
        for node in root.descendants().filter(Node::is_element) {
            let name = node.tag_name().name();
            let parent = node.parent().map(|parent| parent.tag_name().name());
            // What is in one of them is part of it.
            let clip_of_an_event = parent == Some("event") && CLIPS.contains(&name);
            let organising = ORGANISING.contains(&name)
                || matches!(
                    name,
                    "keyword-collection" | "smart-collection" | "collection-folder"
                );
            if clip_of_an_event {
                *self
                    .project
                    .skipped
                    .entry("clip in no project".to_owned())
                    .or_default() += 1;
            } else if organising && parent != Some("collection-folder") {
                *self.project.skipped.entry(name.to_owned()).or_default() += 1;
            }
        }
    }

    /// The format an element names, if the file holds it.
    fn format(&self, node: Node<'_, '_>) -> Option<Format> {
        self.formats.get(node.attribute("format")?).copied()
    }

    /// The asset of the element `node`.
    fn asset(&self, node: Node<'_, '_>) -> Asset {
        let format = self.format(node).unwrap_or(Format {
            pixel_aspect: 1.0,
            ..Format::default()
        });
        let original = node
            .all("media-rep")
            .find(|file| file.attribute("kind") != Some("proxy-media"))
            .or_else(|| node.child("media-rep"));
        let address = original
            .and_then(|file| file.attribute("src"))
            .or_else(|| node.attribute("src"));
        let time = |name: &str| node.attribute(name).and_then(value::time).unwrap_or(0.0);
        let has = |name: &str| {
            node.attribute(name)
                .is_some_and(|text| value::is_on(Some(text)))
        };
        let (picture, sound) = (has("hasVideo"), has("hasAudio"));
        Asset {
            name: node.attribute("name").unwrap_or_default().to_owned(),
            path: address.map(xml::path),
            start: time("start"),
            duration: time("duration").max(0.0),
            // One that states neither has the picture its format is of.
            picture: picture || !sound,
            sound,
            size: format.size,
            pixel_aspect: format.pixel_aspect,
            frame_rate: format.rate,
        }
    }

    /// Reads the sequence of the element `node`, a `sequence` or a
    /// `multicam`.
    fn sequence(&mut self, id: String, name: &str, kind: SequenceKind, node: Node<'_, '_>) {
        self.sequence = Some(id.clone());
        self.at = name.to_owned();
        let format = self.format(node).unwrap_or_else(|| {
            self.problem("a format the file does not hold");
            Format {
                pixel_aspect: 1.0,
                ..Format::default()
            }
        });
        let start = node.attribute("tcStart").and_then(value::time);
        let angles: Vec<Angle> = match kind {
            SequenceKind::Multicam => node
                .all("mc-angle")
                .map(|angle| Angle {
                    id: angle.attribute("angleID").map(str::to_owned),
                    name: angle.attribute("name").map(str::to_owned),
                    spine: self.spine(angle, 0),
                })
                .collect(),
            SequenceKind::Project | SequenceKind::Compound => node
                .child("spine")
                .map(|spine| Angle {
                    spine: self.spine(spine, 0),
                    ..Angle::default()
                })
                .into_iter()
                .collect(),
        };
        self.project.sequences.push(Sequence {
            id,
            name: name.to_owned(),
            kind,
            size: format.size,
            pixel_aspect: format.pixel_aspect,
            frame_rate: format.rate,
            duration: node
                .attribute("duration")
                .and_then(value::time)
                .filter(|duration| *duration > 0.0),
            start: start.unwrap_or(0.0),
            angles,
        });
        self.sequence = None;
    }

    /// The clips and transitions in `node`. One without an offset follows
    /// the one before it.
    fn spine(&mut self, node: Node<'_, '_>, depth: usize) -> Spine {
        let mut spine = Spine::default();
        let mut end = 0.0;
        for child in node.children().filter(Node::is_element) {
            let name = child.tag_name().name();
            if name == "transition" {
                spine.transitions.extend(self.transition(child, end));
            } else if CLIPS.contains(&name) {
                if let Some(clip) = self.clip(child, end, depth) {
                    end = clip.end();
                    spine.clips.push(clip);
                }
            } else if !ORGANISING.contains(&name) {
                self.problem(format!("the element `{name}` (left out)"));
            }
        }
        spine
    }

    /// A transition, which starts where the clip before it ends when it does
    /// not say.
    fn transition(&mut self, node: Node<'_, '_>, end: f64) -> Option<Transition> {
        let name = node.attribute("name").unwrap_or("transition").to_owned();
        let times = self.times(node, &name, None)?;
        let filter = |tag: &str| node.child(tag).map(filter);
        Some(Transition {
            offset: times.offset.unwrap_or(end),
            duration: times.duration,
            picture: filter("filter-video"),
            sound: filter("filter-audio"),
            name,
        })
    }

    /// The times of the element `node`, called `name`, which lasts `length`
    /// when it does not say; `None`, noted, when they do not read.
    fn times(&mut self, node: Node<'_, '_>, name: &str, length: Option<f64>) -> Option<Times> {
        let mut unread = None;
        let mut time = |attribute: &str| {
            let text = node.attribute(attribute)?;
            let time = value::time(text);
            if time.is_none() {
                unread = Some(text.to_owned());
            }
            time
        };
        let (offset, start) = (time("offset"), time("start"));
        let duration = time("duration").or(length).filter(|length| *length >= 0.0);
        let what = match (unread, duration) {
            (Some(text), _) => format!("a time that does not read, `{text}` (left out)"),
            (None, None) => "no length, and nothing that tells it (left out)".to_owned(),
            (None, Some(duration)) => {
                return Some(Times {
                    offset,
                    start,
                    duration,
                });
            }
        };
        let outer = self.at.len();
        self.at = format!("{}/{name}", self.at);
        self.problem(what);
        self.at.truncate(outer);
        None
    }

    /// The clip of the element `node`, which begins at `end` when it does
    /// not say.
    fn clip(&mut self, node: Node<'_, '_>, end: f64, depth: usize) -> Option<Clip> {
        if node.has_tag_name("audition") {
            return self.audition(node, end, depth);
        }
        let tag = node.tag_name().name();
        let source = node.attribute("ref").unwrap_or_default();
        let name = [
            node.attribute("name"),
            self.names.get(source).map(String::as_str),
            Some(tag),
        ]
        .into_iter()
        .flatten()
        .find(|name| !name.is_empty())
        .unwrap_or(tag)
        .to_owned();
        let outer = self.at.len();
        if depth >= DEEPEST {
            self.problem(format!(
                "clips connected to one another past {DEEPEST} deep (left out)"
            ));
            return None;
        }
        // A spine lasts as long as what is on it.
        let length = match tag {
            "spine" => Some(0.0),
            _ => self.lengths.get(source).copied(),
        };
        let times = self.times(node, &name, length)?;
        self.at = format!("{}/{name}", self.at);
        let made = self.placed(node, name, times, end, depth);
        self.at.truncate(outer);
        Some(made)
    }

    /// The clip chosen of the takes an `audition` holds: the first.
    fn audition(&mut self, node: Node<'_, '_>, end: f64, depth: usize) -> Option<Clip> {
        let mut takes = node
            .children()
            .filter(|child| CLIPS.contains(&child.tag_name().name()));
        let chosen = takes.next()?;
        let others = takes.count();
        if others > 0 {
            self.problem(format!(
                "the other takes of an audition, {others} (the chosen one is used)"
            ));
        }
        let at = node.attribute("offset").and_then(value::time);
        let mut clip = self.clip(chosen, at.unwrap_or(end), depth + 1)?;
        clip.offset = at.unwrap_or(clip.offset);
        clip.lane = lane(node);
        Some(clip)
    }

    /// The clip of the element `node`, its times read.
    fn placed(
        &mut self,
        node: Node<'_, '_>,
        name: String,
        times: Times,
        end: f64,
        depth: usize,
    ) -> Clip {
        let tag = node.tag_name().name();
        let plays = node.attribute("srcEnable").unwrap_or("all");
        let split = |name: &str| node.attribute(name).and_then(value::time);
        let mut clip = Clip {
            name,
            content: Content::Gap,
            lane: lane(node),
            offset: times.offset.unwrap_or(end),
            start: times.start,
            duration: times.duration,
            enabled: value::is_on(node.attribute("enabled")),
            picture: tag != "audio" && !matches!(plays, "audio" | "none"),
            sound: tag != "video" && !matches!(plays, "video" | "none"),
            heard: split("audioStart")
                .or(times.start)
                .zip(split("audioDuration"))
                // One of the clip's own time is not cut apart.
                .filter(|heard| {
                    let own = (times.start.unwrap_or(0.0), times.duration);
                    [heard.0 - own.0, heard.1 - own.1]
                        .iter()
                        .any(|off| off.abs() > 1e-6)
                })
                .map(|(start, duration)| [start, duration]),
            retime: Vec::new(),
            conformed: None,
            fit: Fit::Fit,
            transform: None,
            crop: None,
            corners: None,
            blend: None,
            volume: None,
            filters: Vec::new(),
            settings: Vec::new(),
            markers: Vec::new(),
            connected: Vec::new(),
        };
        if tag == "spine" {
            let spine = self.spine(node, depth + 1);
            let edge = |clips: &[Clip]| clips.first().map_or(0.0, |clip| clip.offset);
            let ends = spine.clips.iter().map(Clip::end);
            clip.duration = ends.fold(0.0, f64::max) - edge(&spine.clips);
            clip.content = Content::Storyline { spine };
            return clip;
        }
        let mut inside = Vec::new();
        let mut unreadable = Vec::new();
        for child in node.children().filter(Node::is_element) {
            let name = child.tag_name().name();
            if CLIPS.contains(&name) {
                let hung = self.clip(child, clip.start.unwrap_or(0.0), depth + 1);
                let own = matches!(tag, "clip" | "sync-clip");
                inside.extend(hung.map(|hung| (own, hung)));
            } else if self.adjusts(child, &mut clip).is_err() {
                unreadable.push(name);
            }
        }
        for name in unreadable {
            self.problem(format!("a `{name}` that does not read (left out)"));
        }
        clip.content = self.content(node, &mut clip);
        let begins = clip.start.unwrap_or(0.0);
        for (own, hung) in inside {
            let part = own
                && (hung.lane == 0
                    || tag == "sync-clip" && spans(&hung, begins, begins + clip.duration));
            match &mut clip.content {
                Content::Joined { clips } if part => clips.push(hung),
                _ => clip.connected.push(hung),
            }
        }
        clip
    }

    /// What the clip of the element `node` is.
    fn content(&mut self, node: Node<'_, '_>, clip: &mut Clip) -> Content {
        let id = node.attribute("ref").unwrap_or_default().to_owned();
        let template = |id: String| Template {
            effect: id,
            params: node.all("param").map(param).collect(),
        };
        match node.tag_name().name() {
            "gap" => Content::Gap,
            "clip" | "sync-clip" => Content::Joined { clips: Vec::new() },
            "title" => {
                let texts = texts(node);
                Content::Title {
                    template: template(id),
                    texts,
                }
            }
            "caption" => Content::Caption {
                role: node.attribute("role").map(str::to_owned),
                texts: texts(node),
            },
            "ref-clip" => Content::Compound { id },
            "mc-clip" => self.multicam(node, id, clip),
            _ if self.project.assets.contains_key(&id) => Content::Asset { id },
            _ if self.project.effects.contains_key(&id) => Content::Generator(template(id)),
            _ => {
                self.problem(format!(
                    "a source the file does not hold, `{id}` (left out)"
                ));
                Content::Missing { id }
            }
        }
    }

    /// Which angles a multicam clip shows and plays.
    fn multicam(&mut self, node: Node<'_, '_>, id: String, clip: &mut Clip) -> Content {
        let (mut picture, mut sound) = (None, None);
        for source in node.all("mc-source") {
            let angle = source.attribute("angleID").map(str::to_owned);
            let plays = source.attribute("srcEnable").unwrap_or("all");
            if matches!(plays, "all" | "video") {
                picture = angle.clone();
            }
            if matches!(plays, "all" | "audio") {
                sound = angle;
            }
            // What is changed of an angle is changed of the clip that shows
            // it; its place and level are the clip's own.
            for child in source.children().filter(Node::is_element) {
                let name = child.tag_name().name();
                if name.starts_with("filter-") {
                    clip.filters.push(filter(child));
                } else if is_changed(child) {
                    clip.settings.push(name.to_owned());
                }
            }
        }
        if node.child("mc-source").is_none() {
            self.problem("no chosen angle (nothing of it is drawn)");
        }
        Content::Multicam { id, picture, sound }
    }

    /// Reads the setting of `clip` the element `node` is. An error when it
    /// does not read.
    fn adjusts(&mut self, node: Node<'_, '_>, clip: &mut Clip) -> Result<(), Unread> {
        let name = node.tag_name().name();
        let on = value::is_on(node.attribute("enabled"));
        match name {
            _ if ORGANISING.contains(&name) => {}
            // Read with the clip's content.
            "text" | "text-style-def" | "mc-source" => {}
            "param" if matches!(clip_tag(node), "title" | "video" | "audio") => {}
            "marker" | "chapter-marker" => clip.markers.push(marker(node)?),
            "timeMap" => clip.retime = self.retime(node)?,
            "conform-rate" => clip.conformed = conformed(node),
            _ if !on => {}
            "adjust-transform" => clip.transform = Some(self.transform(node)?),
            "adjust-crop" => clip.crop = crop(node)?,
            "adjust-corners" => clip.corners = Some(corners(node)?),
            "adjust-conform" => {
                let kind = node.attribute("type").unwrap_or("fit");
                clip.fit = Fit::from_str(kind).map_err(|_| Unread)?;
            }
            "adjust-blend" => {
                let amount = self.level(node, 1.0, value::number)?;
                clip.blend = Some(Blend {
                    amount,
                    mode: node.attribute("mode").map(str::to_owned),
                });
            }
            "adjust-volume" => clip.volume = Some(self.level(node, 0.0, value::decibels)?),
            "filter-video" | "filter-audio" => clip.filters.push(filter(node)),
            "audio-channel-source" | "audio-role-source" if is_alone(node) => {
                // What is changed of the only sound a clip has is changed of
                // the clip.
                clip.sound &= value::is_on(node.attribute("active"));
                for child in node.children().filter(Node::is_element) {
                    let name = child.tag_name().name();
                    if name == "adjust-volume" && clip.volume.is_some() {
                        clip.settings.push(name.to_owned());
                    } else {
                        self.adjusts(child, clip)?;
                    }
                }
                if picks(node) {
                    clip.settings.push(name.to_owned());
                }
            }
            "filter-video-mask" => {
                clip.filters.extend(
                    node.children()
                        .filter(|child| child.has_tag_name("filter-video"))
                        .map(filter),
                );
                clip.settings.push(name.to_owned());
            }
            _ => {
                if is_changed(node) {
                    clip.settings.push(name.to_owned());
                }
            }
        }
        Ok(())
    }

    /// What the source shows over time.
    fn retime(&mut self, node: Node<'_, '_>) -> Result<Vec<TimePoint>, Unread> {
        match node.attribute("frameSampling") {
            None | Some("floor" | "nearest-neighbor") => {}
            Some(other) => self.problem(format!(
                "frames made between those of its source, `{other}` (the nearest is shown)"
            )),
        }
        let mut points = node
            .all("timept")
            .map(|point| {
                Some(TimePoint {
                    time: value::time(point.attribute("time")?)?,
                    value: value::time(point.attribute("value")?)?,
                    smooth: matches!(point.attribute("interp"), Some("smooth" | "smooth2")),
                })
            })
            .collect::<Option<Vec<_>>>()
            .ok_or(Unread)?;
        points.sort_by(|a, b| a.time.total_cmp(&b.time));
        Ok(points)
    }

    fn transform(&mut self, node: Node<'_, '_>) -> Result<Transform, Unread> {
        let point = value::numbers::<2>;
        // One number scales both ways.
        let scale = |text: &str| point(text).or_else(|| value::number(text).map(|n| [n, n]));
        Ok(Transform {
            position: self.stream(node, "position", [0.0; 2], point, Kind::Path)?,
            anchor: self.stream(node, "anchor", [0.0; 2], point, Kind::Path)?,
            scale: self.stream(node, "scale", [1.0; 2], scale, Kind::Value)?,
            rotation: self.stream(node, "rotation", 0.0, value::number, Kind::Value)?,
        })
    }

    /// The amount of the element `node`, `rest` when it states none.
    fn level(
        &mut self,
        node: Node<'_, '_>,
        rest: f64,
        read: impl Fn(&str) -> Option<f64>,
    ) -> Result<Level, Unread> {
        let value = self.stream(node, "amount", rest, read, Kind::Level)?;
        let param = node
            .all("param")
            .find(|param| param.attribute("name") == Some("amount"));
        // A few files have the fades beside the param they belong in.
        let fade = |tag: &str| {
            param
                .and_then(|param| param.child(tag))
                .or_else(|| node.child(tag))
                .and_then(|fade| {
                    Some(Fade {
                        duration: value::time(fade.attribute("duration")?)
                            .filter(|length| *length > 0.0)?,
                        shape: fade
                            .attribute("type")
                            .and_then(|shape| Shape::from_str(shape).ok())
                            .unwrap_or(match tag {
                                "fadeIn" => Shape::EaseIn,
                                _ => Shape::EaseOut,
                            }),
                    })
                })
        };
        Ok(Level {
            value,
            fade_in: fade("fadeIn"),
            fade_out: fade("fadeOut"),
        })
    }

    /// The value `name` of the element `node`: its attribute, or the `param`
    /// of that name with its keys, or `rest`.
    fn stream<T: Copy>(
        &mut self,
        node: Node<'_, '_>,
        name: &str,
        rest: T,
        read: impl Fn(&str) -> Option<T>,
        kind: Kind,
    ) -> Result<Stream<T>, Unread> {
        let param = node
            .all("param")
            .find(|param| param.attribute("name") == Some(name));
        let text = param
            .and_then(|param| param.attribute("value"))
            .or_else(|| node.attribute(name));
        let still = match text {
            Some(text) => read(text).ok_or(Unread)?,
            None => rest,
        };
        let Some(param) = param else {
            return Ok(Stream::Still(still));
        };
        if param.child("param").is_some() {
            self.problem(format!(
                "a {name} set by its parts (by the whole alone, where that is stated)"
            ));
        }
        let Some(keys) = param.child("keyframeAnimation") else {
            return Ok(Stream::Still(still));
        };
        let mut made = keys
            .all("keyframe")
            .map(|key| {
                let ease = self.ease(key, kind);
                Some(Key {
                    time: value::time(key.attribute("time")?)?,
                    value: read(key.attribute("value")?)?,
                    ease,
                    bends: kind == Kind::Path && key.attribute("curve") != Some("linear"),
                })
            })
            .collect::<Option<Vec<_>>>()
            .ok_or(Unread)?;
        made.sort_by(|a, b| a.time.total_cmp(&b.time));
        Ok(match made.is_empty() {
            true => Stream::Still(still),
            false => Stream::Keyed(made),
        })
    }

    /// How the value of `kind` moves about the `keyframe` element `key`.
    fn ease(&mut self, key: Node<'_, '_>, kind: Kind) -> KeyEase {
        let curve = key.attribute("curve");
        match key.attribute("interp") {
            Some("linear") => KeyEase::Linear,
            Some("ease") => KeyEase::Both,
            Some("easeIn") => KeyEase::In,
            Some("easeOut") => KeyEase::Out,
            // Words no version of the format has, which some files do.
            Some("bezier" | "smooth") => KeyEase::Smooth,
            Some("hold") => KeyEase::Hold,
            Some(other) => {
                self.problem_once(&format!(
                    "keys that move by a curve the format does not have, `{other}` (straight)"
                ));
                KeyEase::Linear
            }
            None => match (kind, curve) {
                (Kind::Path, _) | (_, Some("linear")) | (Kind::Level, None) => KeyEase::Linear,
                (Kind::Value, _) | (Kind::Level, Some(_)) => KeyEase::Smooth,
            },
        }
    }
}

/// What a keyed value is, which says what its keys leave out: a point moves
/// evenly along a path that bends, a scale or a turn eases. A level's keys
/// never state a curve in the files that were read, and are taken straight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Path,
    Value,
    Level,
}

/// An element whose attributes do not read.
struct Unread;

/// The lane of a clip.
fn lane(node: Node<'_, '_>) -> i32 {
    node.attribute("lane")
        .and_then(|lane| lane.trim().parse().ok())
        .unwrap_or(0)
}

/// The name of the element `node` is in.
fn clip_tag<'a>(node: Node<'a, '_>) -> &'a str {
    node.parent()
        .map(|parent| parent.tag_name().name())
        .unwrap_or_default()
}

/// Whether `hung`, in a lane of a synchronised clip, is one of the clips
/// that were joined rather than connected to it since: it covers the whole
/// time from `start` to `end`, and is no title. The file does not say which
/// it is.
fn spans(hung: &Clip, start: f64, end: f64) -> bool {
    /// Less than a frame of any rate.
    const NEAR: f64 = 1e-3;
    !matches!(
        hung.content,
        Content::Title { .. } | Content::Caption { .. }
    ) && hung.offset <= start + NEAR
        && hung.end() >= end - NEAR
}

/// Whether the setting the element `node` states changes anything.
fn is_changed(node: Node<'_, '_>) -> bool {
    let is = |name: &str, rest: &str| node.attribute(name).is_none_or(|text| text == rest);
    let on = value::is_on(node.attribute("active")) && value::is_on(node.attribute("enabled"));
    let children = node.children().any(|child| child.is_element());
    match node.tag_name().name() {
        "adjust-colorConform" => !is("conformType", "conformNone"),
        "adjust-panner" => !is("amount", "0") || children,
        // Where a channel or a role comes from, and what is changed of it.
        "audio-channel-source" | "audio-role-source" => !on || children || picks(node),
        "sync-source" => node.children().filter(Node::is_element).any(is_changed),
        _ => on,
    }
}

/// Whether `node`, a channel or a role a clip plays, is the only one it
/// states.
fn is_alone(node: Node<'_, '_>) -> bool {
    let is_source = |node: &Node<'_, '_>| {
        node.has_tag_name("audio-channel-source") || node.has_tag_name("audio-role-source")
    };
    node.parent()
        .is_some_and(|parent| parent.children().filter(is_source).count() == 1)
}

/// Whether `node`, a channel a clip plays, leaves out the first of its
/// file's.
fn picks(node: Node<'_, '_>) -> bool {
    node.attribute("srcCh").is_some_and(|channels| {
        let first = channels.split(',').next().unwrap_or_default();
        first.trim() != "1"
    })
}

fn marker(node: Node<'_, '_>) -> Result<Marker, Unread> {
    Ok(Marker {
        time: node
            .attribute("start")
            .and_then(value::time)
            .ok_or(Unread)?,
        duration: node
            .attribute("duration")
            .and_then(value::time)
            .unwrap_or(0.0)
            .max(0.0),
        text: node.attribute("value").unwrap_or_default().to_owned(),
        chapter: node.has_tag_name("chapter-marker"),
    })
}

/// The rate of a source that plays frame for frame, unless it keeps its
/// speed.
fn conformed(node: Node<'_, '_>) -> Option<f64> {
    if !value::is_on(node.attribute("scaleEnabled")) {
        return None;
    }
    let rate = node.attribute("srcFrameRate")?.trim();
    // The rates video has, to two digits.
    let exact = [
        ("23.98", 24_000.0),
        ("29.97", 30_000.0),
        ("47.95", 48_000.0),
        ("59.94", 60_000.0),
        ("119.88", 120_000.0),
    ]
    .iter()
    .find(|(name, _)| *name == rate)
    .map(|(_, thousands)| thousands / 1001.0);
    exact
        .or_else(|| value::number(rate))
        .filter(|rate| (0.1..=1000.0).contains(rate))
}

fn sides(node: Node<'_, '_>) -> Result<Sides, Unread> {
    let side = |name: &str| match node.attribute(name) {
        Some(text) => value::number(text).ok_or(Unread),
        None => Ok(0.0),
    };
    Ok(Sides {
        left: side("left")?,
        top: side("top")?,
        right: side("right")?,
        bottom: side("bottom")?,
    })
}

fn crop(node: Node<'_, '_>) -> Result<Option<Crop>, Unread> {
    let one = |tag: &str| node.child(tag).map(sides).transpose();
    Ok(match node.attribute("mode") {
        Some("trim") => one("trim-rect")?.map(Crop::Trim),
        Some("crop") => one("crop-rect")?.map(Crop::Fill),
        Some("pan") => {
            let ends = node
                .all("pan-rect")
                .map(sides)
                .collect::<Result<Vec<_>, _>>()?;
            match ends.as_slice() {
                [from, .., to] => Some(Crop::Pan([*from, *to])),
                [only] => Some(Crop::Fill(*only)),
                [] => None,
            }
        }
        _ => return Err(Unread),
    })
}

fn corners(node: Node<'_, '_>) -> Result<[[f64; 2]; 4], Unread> {
    let corner = |name: &str| match node.attribute(name) {
        Some(text) => value::numbers(text).ok_or(Unread),
        None => Ok([0.0; 2]),
    };
    Ok([
        corner("topLeft")?,
        corner("topRight")?,
        corner("botLeft")?,
        corner("botRight")?,
    ])
}

fn filter(node: Node<'_, '_>) -> Filter {
    Filter {
        // One without a name goes by its effect's id.
        name: node
            .attribute("name")
            .or_else(|| node.attribute("ref"))
            .unwrap_or_default()
            .to_owned(),
        effect: node.attribute("ref").map(str::to_owned),
        enabled: value::is_on(node.attribute("enabled")),
        sound: node.has_tag_name("filter-audio"),
        params: node.all("param").map(param).collect(),
    }
}

/// A value of a template or an effect, with those one step inside it; the
/// format nests them no deeper in a way that means anything here.
fn param(node: Node<'_, '_>) -> Param {
    let own = |node: Node<'_, '_>| Param {
        name: node.attribute("name").unwrap_or_default().to_owned(),
        key: node.attribute("key").map(str::to_owned),
        value: node.attribute("value").map(str::to_owned),
        keys: node
            .child("keyframeAnimation")
            .map_or(0, |keys| keys.all("keyframe").count()),
        params: Vec::new(),
    };
    Param {
        params: node.all("param").map(own).collect(),
        ..own(node)
    }
}

/// The texts of a title or a caption, each run with the style it names and
/// what it states itself.
fn texts(node: Node<'_, '_>) -> Vec<Text> {
    let styles: BTreeMap<&str, Node<'_, '_>> = node
        .all("text-style-def")
        .filter_map(|def| Some((def.attribute("id")?, def.child("text-style")?)))
        .collect();
    node.all("text")
        .map(|text| {
            let mut runs = Vec::new();
            for part in text.children() {
                let (words, own) = match part.is_element() {
                    true if part.has_tag_name("text-style") => (part.text(), Some(part)),
                    // Words outside every style; the blanks that lay the
                    // file out are none.
                    false if part.is_text() => {
                        let words = part.text().filter(|words| !words.trim().is_empty());
                        (words, None)
                    }
                    _ => (None, None),
                };
                let Some(words) = words.filter(|words| !words.is_empty()) else {
                    continue;
                };
                let mut style = Style::default();
                let named = own.and_then(|own| styles.get(own.attribute("ref")?).copied());
                for states in [named, own].into_iter().flatten() {
                    style.states(states);
                }
                runs.push(Run {
                    text: words.to_owned(),
                    style,
                });
            }
            Text { runs }
        })
        .collect()
}

impl Style {
    /// Takes over what the `text-style` element `node` states.
    fn states(&mut self, node: Node<'_, '_>) {
        for attribute in node.attributes() {
            let text = attribute.value();
            let read = match attribute.name() {
                "ref" => true,
                "font" => put(&mut self.font, Some(text.to_owned())),
                "fontFace" => put(&mut self.face, Some(text.to_owned())),
                "fontSize" => put(&mut self.size, value::number(text).filter(|n| *n > 0.0)),
                "bold" => put(&mut self.bold, Some(value::is_on(Some(text)))),
                "italic" => put(&mut self.italic, Some(value::is_on(Some(text)))),
                "fontColor" => put(&mut self.color, value::color(text)),
                "strokeColor" => put(&mut self.stroke, value::color(text)),
                "strokeWidth" => put(&mut self.stroke_width, value::number(text)),
                "shadowColor" => put(&mut self.shadow, value::color(text)),
                "shadowOffset" => put(&mut self.shadow_offset, value::numbers(text)),
                "shadowBlurRadius" => put(&mut self.shadow_blur, value::number(text)),
                "alignment" => put(&mut self.alignment, Some(text.to_owned())),
                "lineSpacing" => put(&mut self.line_spacing, value::number(text)),
                "kerning" => put(&mut self.kerning, value::number(text)),
                "baseline" => put(&mut self.baseline, value::number(text)),
                _ => false,
            };
            let name = attribute.name().to_owned();
            if !read && !self.other.contains(&name) {
                self.other.push(name);
            }
        }
    }
}

/// Puts `value` in `place`, where there is one, and says whether there was.
fn put<T>(place: &mut Option<T>, value: Option<T>) -> bool {
    let read = value.is_some();
    if read {
        *place = value;
    }
    read
}

#[cfg(test)]
#[path = "../../tests/unit/fcpxml/decode.rs"]
mod tests;
