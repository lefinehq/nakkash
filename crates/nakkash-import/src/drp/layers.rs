//! From the timelines of a `.drp` to the layered project every format maps
//! through ([D405]): a timeline becomes a composition, a clip a layer over
//! the time it plays, the clips of a higher track over those of a lower.
//!
//! - **What a clip shows** is a file, a timeline or an angle of a multicam
//!   clip, or its own composition of nodes, which the project holds already
//!   ([`crate::nodes`]).
//! - **Pictures and sounds** are layers apart, as they are clips apart.
//! - **What it cannot carry over** goes into the notes the report opens
//!   with, with where.
//!
//! [D405]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D405-the-timelines-of-a-drp-import.md

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};

use super::Project;
use super::model::{
    Media, Placed, Settings, Speed, Timeline, TimelineKind, Track, TrackKind, Transition,
};
use crate::format::Note;
use crate::layered::{Numbers, groups};
use crate::model::{
    BlendMode, Composition, Footage, Group, Item, ItemKind, Layer, LayerKind, Property, Source,
    Span, Stream, Value,
};
use crate::nodes::{self, Made};
use crate::timeline::{
    self, Curve, Faded, Fades, MOST_FRAMES, centred, decibels, grouped, property, shown_at,
};

/// The rate of a timeline whose own does not read.
const FALLBACK_RATE: f64 = 24.0;
/// Shapes and sizes closer than this are one.
const NEAR: f64 = 1e-3;
/// What the application calls its dissolve of two pictures.
const DISSOLVE: &str = "Cross Dissolve";
/// What it calls a crossfade of two sounds whose levels add up to the whole
/// throughout.
const EVEN_FADE: &str = "Cross Fade 0DB";
/// What it calls a clip that changes those below it.
const ADJUSTMENT: &str = "Adjustment Clip";

/// How a picture mixes with what is below it, by the numbers the
/// application's published guide for scripts gives its modes. Those between
/// and after these make a matte of a picture, or have no counterpart.
const MODES: [(u64, BlendMode); 21] = [
    (1, BlendMode::Add),
    (3, BlendMode::Difference),
    (4, BlendMode::Multiply),
    (5, BlendMode::Screen),
    (6, BlendMode::Overlay),
    (7, BlendMode::HardLight),
    (8, BlendMode::SoftLight),
    (9, BlendMode::Darken),
    (10, BlendMode::Lighten),
    (11, BlendMode::ColorDodge),
    (12, BlendMode::ColorBurn),
    (13, BlendMode::Exclusion),
    (14, BlendMode::Hue),
    (15, BlendMode::Saturation),
    (16, BlendMode::Color),
    (19, BlendMode::LinearDodge),
    (20, BlendMode::LinearBurn),
    (21, BlendMode::LinearLight),
    (22, BlendMode::VividLight),
    (23, BlendMode::PinLight),
    (24, BlendMode::HardMix),
];

/// What the report says of a grade.
const GRADE: &str = "its colour grade, which is not read (left out)";

/// How much of a timeline a composition holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Part<'p> {
    /// Its place among the timelines.
    index: usize,
    /// The angle it is of, of a multicam clip.
    angle: Option<&'p str>,
    /// Its sounds alone.
    deaf: bool,
}

/// The making of the compositions.
struct Lowering<'p> {
    project: &'p Project,
    /// Its compositions of nodes, each with a frame.
    compositions: &'p [Cow<'p, nodes::Composition>],
    /// Where each timeline is, by its id.
    index: HashMap<&'p str, usize>,
    /// The links between timelines that close a loop.
    looping: HashSet<(usize, usize)>,
    /// What each composition of nodes became.
    composed: Vec<Option<u32>>,
    numbers: Numbers,
    /// The item each part of a timeline becomes.
    parts: HashMap<Part<'p>, u32>,
    /// Those of them not made yet.
    open: Vec<(Part<'p>, u32)>,
    /// The item of each file, by where it is known from, as a picture or as
    /// a sound.
    footage: HashMap<(&'p str, bool), u32>,
    items: Vec<Item>,
    /// The item of the composition being made, which notes are tied to.
    within: u32,
    /// How many frames may still be keyed one by one.
    frames: usize,
    notes: Vec<Note>,
}

/// The composition being made.
struct Stage<'p> {
    timeline: &'p Timeline,
    index: usize,
    size: [f64; 2],
    rate: f64,
    layers: Vec<Layer>,
}

/// What a layer shows.
struct Shown {
    item: u32,
    /// The size of its picture, in px.
    size: [f64; 2],
    /// Which second of the composition its first is at; none for a still.
    starts: Option<f64>,
}

/// The timelines of `project`, beside its compositions of nodes, which are
/// `made` already.
pub(super) fn add<'p>(
    project: &'p Project,
    compositions: &'p [Cow<'p, nodes::Composition>],
    made: &mut Made,
) {
    let index: HashMap<&str, usize> = project
        .timelines
        .iter()
        .enumerate()
        .map(|(at, timeline)| (timeline.id.as_str(), at))
        .collect();
    let shows: Vec<Vec<usize>> = project
        .timelines
        .iter()
        .map(|timeline| {
            let clips = timeline.tracks.iter().flat_map(|track| &track.clips);
            let mut shown: Vec<usize> = clips
                .filter_map(|clip| index.get(clip.media.as_deref()?).copied())
                .collect();
            shown.sort_unstable();
            shown.dedup();
            shown
        })
        .collect();
    let mut lowering = Lowering {
        project,
        compositions,
        looping: timeline::loops(&shows),
        index,
        composed: made.shown.clone(),
        numbers: std::mem::take(&mut made.numbers),
        parts: HashMap::new(),
        open: Vec::new(),
        footage: HashMap::new(),
        items: Vec::new(),
        within: 0,
        frames: MOST_FRAMES,
        notes: Vec::new(),
    };
    // Clips made into one that no timeline shows are in the media, not in a
    // film. In a project without a timeline they are all there is.
    let films =
        |timeline: &Timeline| timeline.kind == TimelineKind::Timeline && !timeline.is_empty();
    let any = project.timelines.iter().any(films);
    for (index, timeline) in project.timelines.iter().enumerate() {
        if films(timeline) || (!any && !timeline.is_empty()) {
            lowering.part(Part {
                index,
                angle: None,
                deaf: false,
            });
        }
    }
    while let Some((part, item)) = lowering.open.pop() {
        lowering.composition(part, item);
    }
    let mut notes = lowering.problems();
    notes.append(&mut made.layered.notes);
    notes.append(&mut lowering.notes);
    made.layered.notes = notes;
    let mut items = lowering.items;
    items.sort_by_key(|item| item.id);
    made.layered.project.to_mut().items.append(&mut items);
}

impl<'p> Lowering<'p> {
    /// Notes `what` at `at`, in the composition being made.
    fn note(&mut self, at: &str, what: impl Into<String>) {
        self.notes.push(Note {
            item: Some(self.within),
            at: at.to_owned(),
            what: what.into(),
        });
    }

    /// The problems of the reader, each tied to the composition of the
    /// timeline it is in; those of one that nothing draws are of no scene.
    fn problems(&self) -> Vec<Note> {
        let mut items: BTreeMap<&str, u32> = BTreeMap::new();
        for (part, item) in &self.parts {
            let id = self.project.timelines[part.index].id.as_str();
            let first = items.entry(id).or_insert(*item);
            *first = (*first).min(*item);
        }
        let problems = self.project.problems.iter();
        problems
            .filter_map(|problem| {
                Some(Note {
                    item: match &problem.timeline {
                        Some(id) => Some(*items.get(id.as_str())?),
                        None => None,
                    },
                    at: problem.at.clone(),
                    what: problem.what.clone(),
                })
            })
            .collect()
    }

    /// The item of `part`, made later when it is new.
    fn part(&mut self, part: Part<'p>) -> u32 {
        if let Some(item) = self.parts.get(&part) {
            return *item;
        }
        let item = self.numbers.next();
        self.parts.insert(part, item);
        self.open.push((part, item));
        item
    }

    /// Adds the item `id`.
    fn push(&mut self, id: u32, name: &str, kind: ItemKind) {
        self.items.push(Item {
            id,
            name: name.to_owned(),
            folder: None,
            kind,
        });
    }

    /// Makes the composition `part` becomes, as the item `id`.
    fn composition(&mut self, part: Part<'p>, id: u32) {
        let timeline = &self.project.timelines[part.index];
        self.within = id;
        // What does not read was told by the reader.
        let size = timeline::sides(timeline.size).unwrap_or(timeline::FALLBACK_SIZE);
        let rate = match timeline.frame_rate > 0.0 {
            true => timeline.frame_rate,
            false => FALLBACK_RATE,
        };
        if timeline.graded && !part.deaf {
            self.note(&timeline.name, GRADE);
        }
        let mut stage = Stage {
            timeline,
            index: part.index,
            size: size.map(f64::from),
            rate,
            layers: Vec::new(),
        };
        let mut counts = [0_usize; 2];
        for track in &timeline.tracks {
            let sound = match track.kind {
                TrackKind::Video => false,
                TrackKind::Audio => true,
                TrackKind::Other => {
                    if !track.clips.is_empty() {
                        let clips = track.clips.len();
                        let what =
                            format!("{clips} subtitles, or clips of another kind (left out)");
                        self.note(&timeline.name, what);
                    }
                    continue;
                }
            };
            let count = &mut counts[usize::from(sound)];
            *count += 1;
            if part.angle.is_some() && track.angle.as_deref() != part.angle || part.deaf && !sound {
                continue;
            }
            let at = match &track.name {
                Some(name) => format!("{}/{name}", timeline.name),
                None => format!(
                    "{}/{} {count}",
                    timeline.name,
                    if sound { "audio" } else { "video" }
                ),
            };
            self.track(&mut stage, track, sound, &at);
        }
        let name = match (part.angle, part.deaf) {
            (None, false) => timeline.name.clone(),
            (Some(angle), false) => format!("{} {angle}", timeline.name),
            (None, true) => format!("{} sound", timeline.name),
            (Some(angle), true) => format!("{} {angle} sound", timeline.name),
        };
        let duration = (timeline.length() / rate).max(1.0 / rate);
        // So one shown in part alone is not taken for a film.
        let whole = Part {
            angle: None,
            deaf: false,
            ..part
        };
        let composition = Composition {
            layers: stage.layers.into_iter().rev().collect(),
            part_of: self.parts.get(&whole).copied().filter(|whole| *whole != id),
            ..Composition::new(size, rate, duration)
        };
        self.push(id, &name, ItemKind::Composition(composition));
    }

    /// Plays the clips of `track` on `stage`.
    fn track(&mut self, stage: &mut Stage<'p>, track: &'p Track, sound: bool, at: &str) {
        if track.switches != 0 && !track.clips.is_empty() {
            let what = format!(
                "the switches {} of a track, whose meaning is not known (taken as on)",
                track.switches
            );
            self.note(at, what);
        }
        let mut clips: Vec<&Placed> = track.clips.iter().collect();
        clips.sort_by(|a, b| a.start.total_cmp(&b.start));
        let spans: Vec<Span> = clips.iter().map(|clip| stage.span(clip)).collect();
        let mut fades = vec![Fades::default(); clips.len()];
        for transition in &track.transitions {
            let covers = |into: usize| self.covers(stage, clips[into]);
            if !join(transition, sound, stage, &spans, &mut fades, covers) {
                let what = format!("the transition `{}` (a cut in its place)", transition.name);
                self.note(at, what);
            }
        }
        for ((clip, span), fades) in clips.into_iter().zip(spans).zip(fades) {
            if span.end <= span.start {
                continue;
            }
            let at = format!("{at}/{}", clip.name);
            self.clip(stage, clip, span, fades, sound, &at);
        }
    }

    /// Plays `clip`, which is cut to `span` and goes in and out by `fades`,
    /// on `stage`.
    fn clip(
        &mut self,
        stage: &mut Stage<'p>,
        clip: &'p Placed,
        span: Span,
        fades: Fades,
        sound: bool,
        at: &str,
    ) {
        for what in &clip.settings.left_out {
            self.note(at, format!("{what} (left out)"));
        }
        if clip.graded && !sound {
            self.note(at, GRADE);
        }
        let Some(shown) = self.shown(stage, clip, span, sound, at) else {
            return;
        };
        let shows = fades.span(span);
        let mut layer = Layer::new(self.numbers.next(), &clip.name, LayerKind::Av, shows);
        layer.source = Some(shown.item);
        layer.switches.audio = sound;
        layer.start_time = shown.starts.unwrap_or(span.start);
        if sound {
            let whole = Stream::Static(Value::Number(1.0));
            if fades != Fades::default() {
                let loud = fades.swell(whole, shows, stage.rate, &mut self.frames);
                layer.properties.children.push(
                    Group::new(
                        groups::AUDIO,
                        vec![Property::new("ADBE Audio Levels", decibels(loud)).into()],
                    )
                    .into(),
                );
            }
        } else {
            self.placed(stage, &mut layer, clip, shown.size, fades, at);
        }
        stage.layers.push(layer);
    }

    /// Puts `layer`, of `size` px, where the settings of `clip` have it.
    fn placed(
        &mut self,
        stage: &Stage<'p>,
        layer: &mut Layer,
        clip: &Placed,
        size: [f64; 2],
        fades: Fades,
        at: &str,
    ) {
        let Settings {
            zoom,
            position,
            crop_right,
            composite,
            left_out: _,
        } = &clip.settings;
        let fit = (stage.size[0] / size[0]).min(stage.size[1] / size[1]);
        let mut transform = centred(size);
        transform[1] = property(
            "ADBE Position",
            Value::Vector3([
                stage.size[0] * (0.5 + position[0]),
                stage.size[1] * (0.5 - position[1]),
                0.0,
            ]),
        );
        let scale = zoom.map(|zoom| zoom * fit);
        if scale != [1.0; 2] {
            transform.push(property(
                "ADBE Scale",
                Value::Vector3([scale[0], scale[1], 1.0]),
            ));
        }
        let span = Span {
            start: layer.in_point,
            end: layer.out_point,
        };
        if let Faded::By(Some(opacity)) = fades.over(None, span) {
            transform.push(shown_at(opacity));
        }
        let masks = match *crop_right > 0.0 {
            true => vec![timeline::cut([0.0, 0.0, *crop_right, 0.0])],
            false => Vec::new(),
        };
        if *composite != 0 {
            match MODES.iter().find(|(number, _)| number == composite) {
                Some((_, mode)) => layer.blend_mode = *mode,
                None => self.note(
                    at,
                    format!("the composite mode {composite} (laid over as it is)"),
                ),
            }
        }
        layer
            .properties
            .children
            .extend(grouped(transform, Vec::new(), masks));
    }

    /// What `clip`, cut to `span`, shows or plays, or why nothing, noted.
    fn shown(
        &mut self,
        stage: &Stage<'p>,
        clip: &'p Placed,
        span: Span,
        sound: bool,
        at: &str,
    ) -> Option<Shown> {
        let starts = span.start - clip.from / stage.rate;
        if let Some(composition) = clip.composition {
            if clip.media.is_none() && clip.kind.as_deref() != Some(ADJUSTMENT) {
                return self.composed(composition, starts, at);
            }
            self.note(
                at,
                "its composition of nodes, on what it shows (it is imported by itself)",
            );
            // Of one that shows nothing of its own there is no more to say.
            clip.media.as_ref()?;
        }
        let Some(id) = clip.media.as_deref() else {
            return match &clip.path {
                Some(path) => Some(self.lost(stage, path, clip, starts, sound)),
                None => {
                    let what = match clip.kind.as_deref() {
                        Some(kind) => format!("a clip of the kind `{kind}` (drawn as nothing)"),
                        None => "a clip that says not what it shows (drawn as nothing)".to_owned(),
                    };
                    self.note(at, what);
                    None
                }
            };
        };
        if let Some(&index) = self.index.get(id) {
            return self.nested(stage, clip, index, starts, sound, at);
        }
        let project = self.project;
        let Some((id, media)) = project.media.get_key_value(id) else {
            return match &clip.path {
                Some(path) => Some(self.lost(stage, path, clip, starts, sound)),
                None => {
                    self.note(
                        at,
                        "a file the project does not describe (drawn as nothing)",
                    );
                    None
                }
            };
        };
        if !(if sound { media.sound } else { media.picture }) {
            return None;
        }
        let still = !sound && media.duration <= 0.0;
        if !still {
            self.paced(clip, at);
        }
        if sound && clip.channel > 0 {
            let what = format!(
                "the sound {} of its file (its first plays)",
                clip.channel + 1
            );
            self.note(at, what);
        }
        let size = match media.size {
            [0, _] | [_, 0] => stage.size.map(|side| side as u32),
            size => size,
        };
        Some(Shown {
            item: self.file(id, media, clip.path.as_deref(), size, sound),
            size: size.map(f64::from),
            starts: (!still).then_some(starts),
        })
    }

    /// The composition of nodes `composition`, whose frame 0 is at `starts`.
    fn composed(&mut self, composition: usize, starts: f64, at: &str) -> Option<Shown> {
        let item = self.composed.get(composition).copied().flatten();
        let Some(item) = item else {
            self.note(
                at,
                "its composition of nodes, which gives no picture (drawn as nothing)",
            );
            return None;
        };
        let own = self.compositions.get(composition)?;
        // Its own frames may start before the clip's source does.
        let first = own.global_range.map_or(0.0, |[first, _]| first);
        let rate = own
            .frame
            .rate
            .filter(|rate| *rate > 0.0)
            .unwrap_or(FALLBACK_RATE);
        let side = |side: Option<f64>, usual: u16| {
            side.filter(|side| *side >= 1.0).unwrap_or(f64::from(usual))
        };
        let [width, height] = timeline::FALLBACK_SIZE;
        Some(Shown {
            item,
            size: [side(own.frame.width, width), side(own.frame.height, height)],
            starts: Some(starts + if first.is_finite() { first / rate } else { 0.0 }),
        })
    }

    /// The timeline `index`, whose first frame is at `starts`, or its sound.
    fn nested(
        &mut self,
        stage: &Stage<'p>,
        clip: &'p Placed,
        index: usize,
        starts: f64,
        sound: bool,
        at: &str,
    ) -> Option<Shown> {
        if self.looping.contains(&(stage.index, index)) {
            self.note(at, "a timeline that shows itself (drawn as nothing here)");
            return None;
        }
        let project = self.project;
        let timeline = &project.timelines[index];
        self.paced(clip, at);
        let angle = match timeline.kind {
            TimelineKind::Multicam => {
                let angle = clip.angle.as_deref();
                let known =
                    |track: &Track| track.angle.is_some() && track.angle.as_deref() == angle;
                if !timeline.tracks.iter().any(known) {
                    self.note(
                        at,
                        "an angle the multicam clip does not have (drawn as nothing)",
                    );
                    return None;
                }
                angle
            }
            TimelineKind::Timeline | TimelineKind::Compound => None,
        };
        let size = timeline::sides(timeline.size).unwrap_or(timeline::FALLBACK_SIZE);
        Some(Shown {
            item: self.part(Part {
                index,
                angle,
                deaf: sound,
            }),
            size: size.map(f64::from),
            starts: Some(starts),
        })
    }

    /// Notes how fast `clip` plays, where that is not as its source does.
    fn paced(&mut self, clip: &Placed, at: &str) {
        match clip.speed {
            Speed::Own => {}
            Speed::Times(times) => {
                let percent = nakkash_format::fmt_num((times * 1000.0).round() / 10.0);
                self.note(at, format!("a speed of {percent} % (it plays at 100 %)"));
            }
            Speed::Curve => self.note(at, "a change of its speed (it plays at 100 %)"),
        }
    }

    /// The item of the file `media`, which clips name `id`.
    fn file(
        &mut self,
        id: &'p str,
        media: &'p Media,
        path: Option<&str>,
        size: [u32; 2],
        sound: bool,
    ) -> u32 {
        if let Some(item) = self.footage.get(&(id, sound)) {
            return *item;
        }
        let path = media.path.as_deref().or(path).map(str::to_owned);
        let [width, height] = if sound { [0; 2] } else { size };
        let item = self.footage_item(
            &media.name,
            Footage {
                width,
                height,
                pixel_aspect: 1.0,
                frame_rate: media.frame_rate,
                duration: media.duration,
                alpha: crate::model::AlphaMode::Straight,
                source: Source::File { path },
            },
        );
        self.footage.insert((id, sound), item);
        item
    }

    /// The file at `path`, which the project says no more of than `clip`.
    fn lost(
        &mut self,
        stage: &Stage<'p>,
        path: &'p str,
        clip: &Placed,
        starts: f64,
        sound: bool,
    ) -> Shown {
        let size = if sound { [0.0; 2] } else { stage.size };
        let item = match self.footage.get(&(path, sound)) {
            Some(item) => *item,
            None => {
                let item = self.footage_item(
                    &clip.name,
                    Footage {
                        width: size[0] as u32,
                        height: size[1] as u32,
                        pixel_aspect: 1.0,
                        frame_rate: stage.rate,
                        duration: (clip.from.max(0.0) + clip.duration) / stage.rate,
                        alpha: crate::model::AlphaMode::Straight,
                        source: Source::File {
                            path: Some(path.to_owned()),
                        },
                    },
                );
                self.footage.insert((path, sound), item);
                item
            }
        };
        Shown {
            item,
            size: stage.size,
            starts: Some(starts),
        }
    }

    fn footage_item(&mut self, name: &str, footage: Footage) -> u32 {
        let id = self.numbers.next();
        self.push(id, name, ItemKind::Footage(footage));
        id
    }

    /// Whether the picture of `clip` leaves nothing of the frame uncovered,
    /// as far as the project shows.
    fn covers(&self, stage: &Stage<'_>, clip: &Placed) -> bool {
        let media = clip
            .media
            .as_ref()
            .and_then(|id| self.project.media.get(id));
        let Some([width, height]) = media.filter(|m| m.picture).map(|m| m.size.map(f64::from))
        else {
            return false;
        };
        let settings = &clip.settings;
        let shape = (width * stage.size[1]) / (height * stage.size[0]);
        (shape - 1.0).abs() < NEAR
            && settings.position == [0.0; 2]
            && settings.zoom.iter().all(|zoom| *zoom >= 1.0)
            && settings.crop_right <= 0.0
            && settings.composite == 0
            && settings.left_out.is_empty()
    }
}

/// Puts `transition` on the clips at `spans` it joins, as `fades`, whether
/// of pictures or of `sound`. `covers` says whether the clip that comes in
/// hides the one that goes. Whether it is one that is known.
fn join(
    transition: &Transition,
    sound: bool,
    stage: &Stage<'_>,
    spans: &[Span],
    fades: &mut [Fades],
    covers: impl Fn(usize) -> bool,
) -> bool {
    let known = if sound { EVEN_FADE } else { DISSOLVE };
    if transition.name != known || transition.composition.is_some() || transition.duration <= 0.0 {
        return false;
    }
    let start = stage.seconds(transition.start);
    let over = [start, start + transition.duration / stage.rate];
    let (out, into) = timeline::joined(spans, over);
    // Under a picture that covers the frame a clip stays whole; under one
    // that does not, it has to go.
    let gone = match into {
        Some(into) if !sound && covers(into) => [0.0; 2],
        _ => [0.0, 1.0],
    };
    if let Some(out) = out {
        fades[out].goes_out(over, gone, Curve::Even);
    }
    if let Some(into) = into {
        fades[into].comes_in(over, [0.0, 1.0], Curve::Even);
    }
    out.or(into).is_some()
}

impl Stage<'_> {
    /// The second of the composition the frame `frame` of the timeline is at.
    fn seconds(&self, frame: f64) -> f64 {
        (frame - self.timeline.start) / self.rate
    }

    /// When `clip` plays.
    fn span(&self, clip: &Placed) -> Span {
        Span {
            start: self.seconds(clip.start),
            end: self.seconds(clip.start + clip.duration),
        }
    }
}

impl Timeline {
    /// Whether nothing is on it.
    pub(super) fn is_empty(&self) -> bool {
        self.tracks.iter().all(|track| track.clips.is_empty())
    }

    /// How many frames it lasts: as it says, or until its last clip ends.
    fn length(&self) -> f64 {
        if self.duration > 0.0 {
            return self.duration;
        }
        let clips = self.tracks.iter().flat_map(|track| &track.clips);
        let ends = clips.map(|clip| clip.start + clip.duration - self.start);
        ends.fold(0.0, f64::max)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/drp/layers.rs"]
mod tests;
