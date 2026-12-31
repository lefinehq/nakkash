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
use super::joins::{self, Shape, Way};
use super::model::{
    Media, Placed, Scaling, Settings, Speed, Timeline, TimelineKind, Track, TrackKind, Transition,
};
use crate::format::Note;
use crate::layered::{Numbers, REMAP, groups};
use crate::model::{
    BlendMode, Child, Composition, Control, EffectDefinition, Footage, Group, Item, ItemKind,
    Keyframe, Layer, LayerKind, Parameter, Property, Source, Span, Stream, TrackMatte, Value,
    Vertex,
};
use crate::nodes::{self, Made};
use crate::timeline::{
    self, Curve, Dip, Faded, Fades, MOST_FRAMES, decibels, grouped, property, shown_at, straight,
};

/// The rate of a timeline whose own does not read.
const FALLBACK_RATE: f64 = 24.0;
/// Shapes and sizes closer than this are one.
const NEAR: f64 = 1e-3;
/// What it calls a crossfade of two sounds whose levels add up to the whole
/// throughout.
const EVEN_FADE: &str = "Cross Fade 0DB";
/// What it calls a clip that changes those below it.
const ADJUSTMENT: &str = "Adjustment Clip";

/// How a picture mixes with what is below it, by the numbers the
/// application's published guide for scripts gives its modes. Those between
/// and after these make a matte of a picture, or have no counterpart.
const MODES: [(u64, BlendMode); 27] = [
    (1, BlendMode::Add),
    (2, BlendMode::Subtract),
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
    (14, BlendMode::HueClamped),
    (15, BlendMode::SaturationClamped),
    (16, BlendMode::ColorClamped),
    // The guide calls it a mask of brightness; it draws the brightness of
    // the clip in the colours below.
    (17, BlendMode::LuminosityClamped),
    (18, BlendMode::Divide),
    (19, BlendMode::LinearDodge),
    (20, BlendMode::LinearBurn),
    (21, BlendMode::LinearLight),
    (22, BlendMode::VividLight),
    (23, BlendMode::PinLight),
    (24, BlendMode::HardMix),
    (25, BlendMode::LighterColor),
    (26, BlendMode::DarkerColor),
    (27, BlendMode::Normal),
];

/// How far from a cut a soft one is half through, and how wide it is as the
/// standard deviation of a Gaussian, in widths of the picture for a softness
/// of 1. One that softens inwards is nearer ([D455]).
///
/// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
const SOFT_OUT: f64 = 2.65 / 1920.0;
const SOFT_IN: f64 = 2.07 / 1920.0;
const SOFT_WIDE: f64 = 1.014 / 1920.0;
/// The standard deviation of a unit of a mask's feather ([D317]), and of a
/// blur's blurriness.
///
/// [D317]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D317-a-mask-feather-fades-over-its-whole-width.md
const FEATHERED: f64 = 0.37;
const DEVIATION: f64 = 0.3;
/// How far ahead of its time a source plays, in frames of its own: a scene
/// states times in millionths of a second, and a frame that starts as one of
/// the timeline does must not come one later for it.
const HAIR: f64 = 1e-2;
/// The nearest a leaning side may come: past the eye there is no picture.
const NEAREST: f64 = 0.02;

/// How wide a transition that blurs does so at its most, as the standard
/// deviation of a Gaussian, in heights of the frame ([D455]).
///
/// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
const BLURRED: f64 = 0.1945;

/// The effect that darkens a picture, by the white it gives, and leaves it as
/// covering.
const LEVELS: &str = "ADBE Pro Levels2";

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
    /// The one of its tracks of pictures that is to be seen, counted from 0.
    track: Option<usize>,
    /// The px of the frame it is drawn for, where those are not its own: a
    /// timeline in another is made anew for the frame of that ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    size: Option<[u16; 2]>,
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
    /// The items they are made of, and the picture that a clip has put into
    /// one of them.
    made: Vec<Item>,
    given: HashMap<u32, Vec<u32>>,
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
    /// What the effects that are used have for parameters.
    effects: BTreeMap<String, EffectDefinition>,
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
    /// How many frames a second a film has.
    rate: Option<f64>,
    /// Whether the speed of the clip is in it already.
    paced: bool,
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
        made: std::mem::take(&mut made.layered.project.to_mut().items),
        given: HashMap::new(),
        numbers: std::mem::take(&mut made.numbers),
        parts: HashMap::new(),
        open: Vec::new(),
        footage: HashMap::new(),
        items: Vec::new(),
        within: 0,
        frames: MOST_FRAMES,
        notes: Vec::new(),
        effects: BTreeMap::new(),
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
                track: None,
                size: None,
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
    made.layered
        .project
        .to_mut()
        .effects
        .append(&mut lowering.effects);
    let mut items = lowering.items;
    items.sort_by_key(|item| item.id);
    let mut all = lowering.made;
    all.append(&mut items);
    made.layered.project.to_mut().items = all;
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
        let own = timeline::sides(timeline.size).unwrap_or(timeline::FALLBACK_SIZE);
        let size = part.size.unwrap_or(own);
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
            if !sound && part.track.is_some_and(|track| track + 1 != *count) {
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
        let name = match part.track {
            Some(track) if track > 0 => format!("{name} track {}", track + 1),
            _ => name,
        };
        let duration = (timeline.length() / rate).max(1.0 / rate);
        // So one shown in part alone is not taken for a film.
        let whole = Part {
            angle: None,
            deaf: false,
            track: None,
            size: None,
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
        if track.off {
            return;
        }
        if track.switches != 0 && !track.clips.is_empty() {
            let what = format!(
                "the switches {} of a track, whose meaning is not known (taken as on)",
                track.switches
            );
            self.note(at, what);
        }
        let mut clips: Vec<&Placed> = track.clips.iter().filter(|clip| !clip.off).collect();
        clips.sort_by(|a, b| a.start.total_cmp(&b.start));
        let spans: Vec<Span> = clips.iter().map(|clip| stage.span(clip)).collect();
        let mut edges = vec![Edges::default(); clips.len()];
        let mut dips = Vec::new();
        let mut mixes: Vec<Mixing> = Vec::new();
        for transition in &track.transitions {
            let covers = |into: usize| self.covers(stage, clips[into]);
            let leans = |clip: usize| clips[clip].settings.lean != [0.0; 2];
            let composite = |clip: usize| clips[clip].settings.composite;
            let joined = join(
                transition, sound, stage, &spans, &mut edges, covers, leans, composite,
            );
            if joined.is_none() {
                let what = format!("the transition `{}` (a cut in its place)", transition.name);
                self.note(at, what);
                continue;
            }
            for what in &transition.left_out {
                let what = format!("of the transition `{}`, {what} (left out)", transition.name);
                self.note(at, what);
            }
            if joined == Some(Way::Dip) {
                let [start, end] = stage.mixes(transition);
                let points = [start, f64::midpoint(start, end), end];
                dips.push(Dip::new(&transition.name, 0.0, points));
            }
        }
        for edges in &edges {
            mixes.extend(edges.mixed[1]);
        }
        let below = stage.layers.len();
        // What parts lies over what it parts for.
        let mut beside = Beside::default();
        for ((clip, span), edges) in clips.into_iter().zip(spans).zip(edges) {
            if span.end <= span.start {
                continue;
            }
            let at = format!("{at}/{}", clip.name);
            self.clip(stage, clip, span, edges, sound, &mut beside, &at);
        }
        for mixing in mixes {
            let own = beside.mixed.extract_if(.., |(own, ..)| *own == mixing);
            let own = own.map(|(_, role, layer)| (role, layer)).collect();
            self.mix(stage, mixing, own, below);
        }
        stage.layers.append(&mut beside.over);
        for dip in dips {
            let item = self.footage_item(dip.name(), dip.footage(stage.size));
            stage
                .layers
                .push(dip.layer(self.numbers.next(), item, stage.size));
        }
    }

    /// Plays `clip`, which is cut to `span` and goes in and out by `edges`,
    /// on `stage`; what of it lies over the next clip or mixes with one goes
    /// to `beside`.
    #[expect(clippy::too_many_arguments, reason = "one clip and where it goes")]
    fn clip(
        &mut self,
        stage: &mut Stage<'p>,
        clip: &'p Placed,
        span: Span,
        mut edges: Edges,
        sound: bool,
        beside: &mut Beside,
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
        let settings = &clip.settings;
        if settings.fades != [0.0; 2] {
            match sound {
                true => self.note(at, "how a sound fades in and out (left out)"),
                false => stage.fade(&mut edges.fades, settings.fades, span),
            }
        }
        // A fade may be between two frames; a clip starts and ends on one.
        let shows = edges.fades.span(span);
        let shows = Span {
            start: stage.next(shows.start),
            end: stage.next(shows.end),
        };
        let shown = match settings.blends && !sound {
            true => self.blended(stage, clip, shown, shows, at),
            false => shown,
        };
        // It is blurred in the frame, with what of it is seen there.
        let blurs = |passing: Option<Passing>| passing.is_some_and(|by| by.way == Way::Blur);
        let framed =
            !sound && (blurs(edges.into) || blurs(edges.out)) && !self.is_the_frame(stage, clip);
        edges.framed = framed;
        let (shown, set) = match framed {
            true => {
                let shown = self.in_the_frame(stage, clip, shown, shows, at);
                let settings = Settings {
                    composite: clip.settings.composite,
                    ..Settings::default()
                };
                let clip = Placed {
                    settings,
                    ..clip.clone()
                };
                (shown, Cow::Owned(clip))
            }
            false => (shown, Cow::Borrowed(clip)),
        };
        let clip = set.as_ref();
        let mut layer = Layer::new(0, &clip.name, LayerKind::Av, shows);
        layer.source = Some(shown.item);
        layer.switches.audio = sound;
        layer.start_time = shown.starts.unwrap_or(span.start);
        if sound {
            let whole = Stream::Static(Value::Number(1.0));
            if edges.fades != Fades::default() {
                let loud = edges
                    .fades
                    .swell(whole, shows, stage.rate, &mut self.frames);
                layer.properties.children.push(
                    Group::new(
                        groups::AUDIO,
                        vec![Property::new("ADBE Audio Levels", decibels(loud)).into()],
                    )
                    .into(),
                );
            }
            layer.id = self.numbers.next();
            stage.layers.push(layer);
            return;
        }
        for piece in edges.pieces(shows) {
            if piece.shows.end <= piece.shows.start {
                continue;
            }
            let mut layer = Layer {
                id: self.numbers.next(),
                in_point: piece.shows.start,
                out_point: piece.shows.end,
                ..layer.clone()
            };
            if let Some(starts) = shown.starts.filter(|_| !shown.paced) {
                self.paces(&mut layer, clip, starts, at);
            }
            if let Some(rate) = shown.rate {
                lead(&mut layer, HAIR / rate);
            }
            self.placed(stage, &mut layer, clip, shown.size, &piece, at);
            match (piece.part, piece.mixed) {
                (Some(_), _) => beside.over.push(layer),
                (None, Some((mixing, role))) => beside.mixed.push((mixing, role, layer)),
                (None, None) => stage.layers.push(layer),
            }
        }
    }

    /// Puts on `stage` the `layers` of two pictures that mix by `mixing`,
    /// neither of which hides the other. The first `below` layers of the
    /// stage are under them. Over any of those the two are a composition of
    /// their own, as they are mixed before they are laid over it ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    fn mix(
        &mut self,
        stage: &mut Stage<'p>,
        mixing: Mixing,
        layers: Vec<(Role, Layer)>,
        below: usize,
    ) {
        let [start, end] = mixing.over;
        let there = |layer: &Layer| layer.in_point < end && layer.out_point > start;
        let over = stage.layers.iter().take(below).any(there);
        let name = layers.iter().filter(|(role, _)| *role == Role::Itself);
        let name: Vec<&str> = name.map(|(_, layer)| layer.name.as_str()).collect();
        let both = name.len() > 1;
        let name = name.join(" to ");
        let (mut own, mut hides) = (Vec::new(), Vec::new());
        let (mut shared, mut mattes) = (Vec::new(), Vec::new());
        for (role, layer) in layers {
            match role {
                Role::Itself => own.push(layer),
                Role::Hides => hides.push(layer),
                Role::Shared => shared.push(layer),
                Role::Matte => mattes.push(layer),
            }
        }
        // Each is seen through the other.
        if let [_, _] = shared.as_slice()
            && let [_, _] = mattes.as_slice()
        {
            mattes.reverse();
            for (mut layer, mut matte) in shared.into_iter().zip(mattes) {
                // A matte is no picture of its own.
                matte.switches.enabled = false;
                layer.track_matte = TrackMatte::Alpha;
                layer.matte_layer = Some(matte.id);
                own.extend([layer, matte]);
            }
        }
        if !both || !over {
            stage.layers.extend(own);
            return;
        }
        let mode = MODES.iter().find(|(number, _)| *number == mixing.composite);
        let mode = mode.map_or(BlendMode::Normal, |(_, mode)| *mode);
        if hides.is_empty() {
            self.together(stage, mixing.over, &name, own, mode);
        } else {
            let hidden = format!("what {name} hides");
            self.together(stage, mixing.over, &hidden, hides, BlendMode::Normal);
            self.together(stage, mixing.over, &name, own, BlendMode::Add);
        }
    }

    /// Puts on `stage`, over `over` and laid by `mode`, one layer called
    /// `name`: a composition of `layers`, which are on the clock of the
    /// stage.
    fn together(
        &mut self,
        stage: &mut Stage<'p>,
        [start, end]: [f64; 2],
        name: &str,
        layers: Vec<Layer>,
        mode: BlendMode,
    ) {
        let item = self.numbers.next();
        let mixed = Composition {
            layers: layers.into_iter().rev().collect(),
            ..Composition::new(
                stage.size.map(|side| side.min(f64::from(u16::MAX)) as u16),
                stage.rate,
                end,
            )
        };
        self.push(item, name, ItemKind::Composition(mixed));
        let shows = Span { start, end };
        let mut layer = Layer::new(self.numbers.next(), name, LayerKind::Av, shows);
        layer.source = Some(item);
        layer.start_time = 0.0;
        layer.switches.audio = false;
        layer.blend_mode = mode;
        let middle = [stage.size[0] / 2.0, stage.size[1] / 2.0, 0.0];
        layer.properties.children = grouped(
            vec![
                property("ADBE Anchor Point", Value::Vector3([0.5, 0.5, 0.0])),
                property("ADBE Position", Value::Vector3(middle)),
            ],
            Vec::new(),
            Vec::new(),
        );
        stage.layers.push(layer);
    }

    /// Puts `layer`, of `size` px, where the settings of `clip` have it.
    fn placed(
        &mut self,
        stage: &Stage<'p>,
        layer: &mut Layer,
        clip: &Placed,
        size: [f64; 2],
        piece: &Piece,
        at: &str,
    ) {
        let settings = &clip.settings;
        let laid = settings.laid(stage.size, size);
        let [across, down] = settings.flip.map(|flip| if flip { -1.0 } else { 1.0 });
        let lean = [settings.lean[0] * across, settings.lean[1] * down];
        // The point it turns about stays where it is: it is on the picture,
        // which may be mirrored, and in the frame.
        let anchor = settings.anchor;
        let middle = [
            settings.position[0] + anchor[0],
            settings.position[1] + anchor[1],
        ];
        let shown = [size[0] * laid[0], size[1] * laid[1]];
        let scale = [
            settings.zoom[0] * laid[0] * across,
            settings.zoom[1] * laid[1] * down,
        ];
        let lay = Lay {
            anchor: [0.5 + across * anchor[0], 0.5 - down * anchor[1]],
            // From the middle of the frame.
            place: [shown[0] * middle[0], -shown[1] * middle[1]],
            scale: [scale[0] * size[0], scale[1] * size[1]],
            // Theirs turns against the clock.
            turned: -settings.rotation,
        };
        let place = |[right, down]: [f64; 2]| {
            Value::Vector3([
                stage.size[0] * 0.5 + lay.place[0] + right,
                stage.size[1] * 0.5 + lay.place[1] + down,
                0.0,
            ])
        };
        let place = match piece.moves(stage) {
            keys if keys.is_empty() => Stream::Static(place([0.0; 2])),
            keys => {
                let keys = keys.into_iter();
                Stream::Animated(keys.map(|(time, by)| straight(time, place(by))).collect())
            }
        };
        let mut transform = vec![
            property(
                "ADBE Anchor Point",
                Value::Vector3([lay.anchor[0], lay.anchor[1], 0.0]),
            ),
            Property::new("ADBE Position", place).into(),
        ];
        if scale != [1.0; 2] {
            transform.push(property(
                "ADBE Scale",
                Value::Vector3([scale[0], scale[1], 1.0]),
            ));
        }
        if settings.rotation != 0.0 {
            transform.push(property("ADBE Rotate Z", Value::Number(lay.turned)));
        }
        let span = Span {
            start: layer.in_point,
            end: layer.out_point,
        };
        let own =
            (settings.opacity != 1.0).then_some(Stream::Static(Value::Number(settings.opacity)));
        if let Faded::By(Some(opacity)) = piece.edges.fades.over(own, span) {
            transform.push(shown_at(opacity));
        }
        let mut cut = settings.cut(size);
        if settings.crop_stays
            && let Some(Child::Group(cut)) = &mut cut
        {
            lay.hold(cut, shown);
        }
        let masks = self.masks(stage, &lay, cut, piece);
        let mut effects = match leaning(lean) {
            Some(corners) => vec![self.pinned(corners)],
            None if lean == [0.0; 2] => Vec::new(),
            None => {
                self.note(
                    at,
                    "a picture that leans past the one who looks (left upright)",
                );
                Vec::new()
            }
        };
        effects.extend(piece.edges.effects(stage, scale[0].abs()));
        if let Some((_, Role::Hides)) = piece.mixed {
            let black = property(&format!("{LEVELS}-0008"), Value::Number(0.0));
            effects.push(Group::new(LEVELS, vec![black]).into());
        }
        let composite = &settings.composite;
        if *composite != 0 {
            match MODES.iter().find(|(number, _)| number == composite) {
                Some((_, mode)) => layer.blend_mode = *mode,
                None => self.note(
                    at,
                    format!("the composite mode {composite} (laid over as it is)"),
                ),
            }
        }
        if let Some(blend) = piece.blend {
            layer.blend_mode = blend;
        }
        layer
            .properties
            .children
            .extend(grouped(transform, effects, masks));
    }

    /// The masks of `piece` of a picture that lies as `lay`: those of the
    /// wipes it comes in and goes out by, and its own, `cut`.
    fn masks(
        &mut self,
        stage: &Stage<'p>,
        lay: &Lay,
        cut: Option<Child>,
        piece: &Piece,
    ) -> Vec<Child> {
        const SUBTRACTS: u32 = 2;
        const INTERSECTS: u32 = 3;
        let mut masks: Vec<Group> = Vec::new();
        let edges = &piece.edges;
        if let Some(into) = edges.into {
            masks.extend(self.wipe(stage, lay, into));
        }
        let mut keeps: Vec<Group> = Vec::new();
        if let Some(Child::Group(cut)) = cut {
            keeps.push(cut);
        }
        let half = stage.size.map(|side| side / 2.0);
        let still = |area: [f64; 4]| {
            let outline = joins::area(area).iter().map(|v| lay.back(v)).collect();
            timeline::mask(Stream::Static(timeline::outline(outline)))
        };
        // What moves is the frame, not what the picture has beyond it.
        let whole = [-half[0], -half[1], half[0], half[1]];
        match piece.part {
            Some([right, down]) => {
                let side = |sign: f64, half: f64| match sign {
                    0.0 => [-half, half],
                    sign => [(half * sign).min(0.0), (half * sign).max(0.0)],
                };
                let ([left, right], [top, bottom]) = (side(right, half[0]), side(down, half[1]));
                keeps.push(still([left, top, right, bottom]));
            }
            None if edges.moves() && !lay.fills(half) => keeps.push(still(whole)),
            None => {}
        }
        for mut keep in keeps {
            if let Some(mask) = &mut keep.mask
                && !masks.is_empty()
            {
                mask.mode = INTERSECTS;
            }
            masks.push(keep);
        }
        if let Some(out) = edges.out.filter(|out| out.alone) {
            let gone = match out.way {
                Way::Part { .. } => Vec::new(),
                // Under the frame that comes in, whatever that shows.
                Way::Slide => vec![self.slid_under(stage, lay, out)],
                _ => self.wipe(stage, lay, out),
            };
            for mut gone in gone {
                if let Some(mask) = &mut gone.mask {
                    mask.mode = SUBTRACTS;
                }
                masks.push(gone);
            }
        }
        for (at, group) in masks.iter_mut().enumerate() {
            if let Some(mask) = &mut group.mask {
                mask.id = at as u32 + 1;
            }
        }
        masks.into_iter().map(Child::from).collect()
    }

    /// The masks of the shapes `passing` wipes in, on a picture that lies as
    /// `lay`; none where it does not wipe.
    fn wipe(&mut self, stage: &Stage<'p>, lay: &Lay, passing: Passing) -> Vec<Group> {
        let shape = match passing.way {
            Way::Wipe(shape) => shape,
            // A frame that parts hides what is under it, whatever it shows:
            // that is seen where the parts have left.
            Way::Part { quarters } if passing.beside => match quarters {
                true => Shape::Cross,
                false => Shape::Middle,
            },
            _ => return Vec::new(),
        };
        let [start, end] = passing.over;
        let times = match shape.is_even() {
            true => vec![start, end],
            false => timeline::every_frame(start, end, stage.rate, &mut self.frames),
        };
        let mut keys: Vec<Vec<Keyframe>> = Vec::new();
        for time in times {
            let share = (time - start) / (end - start);
            let outlines = shape.outlines(stage.size, share);
            keys.resize_with(outlines.len(), Vec::new);
            for (keys, outline) in keys.iter_mut().zip(outlines) {
                let outline = outline.iter().map(|v| lay.back(v)).collect();
                keys.push(straight(time, timeline::outline(outline)));
            }
        }
        let masks = keys.into_iter();
        masks
            .map(|keys| timeline::mask(Stream::Animated(keys)))
            .collect()
    }

    /// The mask of the frame that `passing` slides in from the left, on a
    /// picture that lies as `lay`.
    fn slid_under(&self, stage: &Stage<'p>, lay: &Lay, passing: Passing) -> Group {
        let [x, y] = stage.size.map(|side| side / 2.0);
        let keys = [-x, x].into_iter().zip(passing.over).map(|(edge, time)| {
            let area = joins::area([-3.0 * x, -2.0 * y, edge, 2.0 * y]);
            let outline = area.iter().map(|v| lay.back(v)).collect();
            straight(time, timeline::outline(outline))
        });
        timeline::mask(Stream::Animated(keys.collect()))
    }

    /// The effect that lays a picture with its corners at `corners`, in
    /// widths and heights of it from its top left.
    fn pinned(&mut self, corners: [[f64; 2]; 4]) -> Child {
        const PIN: &str = "ADBE Corner Pin";
        const RESTS: [[f64; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
        self.effects
            .entry(PIN.to_owned())
            .or_insert_with(|| EffectDefinition {
                name: "Corner Pin".to_owned(),
                parameters: RESTS
                    .iter()
                    .enumerate()
                    .map(|(at, rest)| Parameter {
                        control: Control::Point {
                            default: rest.to_vec(),
                        },
                        match_name: format!("{PIN}-{:04}", at + 1),
                        name: String::new(),
                        invisible: false,
                        animatable: true,
                    })
                    .collect(),
            });
        let corner = |(at, corner): (usize, [f64; 2])| {
            property(&format!("{PIN}-{:04}", at + 1), Value::Vector2(corner))
        };
        Group::new(PIN, corners.into_iter().enumerate().map(corner).collect()).into()
    }

    /// Has `layer` show of its source what the speed of `clip` says, where
    /// the clip's own clock is at 0 at `starts`.
    fn paces(&mut self, layer: &mut Layer, clip: &Placed, starts: f64, at: &str) {
        let points = match &clip.speed {
            Speed::Own => return,
            Speed::Curve => {
                self.note(at, "a change of its speed (it plays at 100 %)");
                return;
            }
            Speed::Along(points) => points,
        };
        let [first, second, ..] = points.as_slice() else {
            return;
        };
        let rate = (second[1] - first[1]) / (second[0] - first[0]);
        if points.len() == 2 && rate.abs() > NEAR {
            layer.stretch = 1.0 / rate;
            layer.start_time = starts + first[0] - first[1] / rate;
            return;
        }
        let shown = |time: f64| along(points, time - starts);
        let (start, end) = (layer.in_point, layer.out_point);
        let within = points.iter().map(|[clock, _]| clock + starts);
        let mut times: Vec<f64> = within.filter(|time| *time > start && *time < end).collect();
        times.insert(0, start);
        times.push(end);
        let key = |time: f64| straight(time, Value::Number(shown(time)));
        let keys = times.into_iter().map(key).collect();
        let remap = Property::new(REMAP, Stream::Animated(keys));
        layer.properties.children.push(remap.into());
    }

    /// Whether the picture of `clip` is the whole frame and nothing past it.
    fn is_the_frame(&self, stage: &Stage<'_>, clip: &Placed) -> bool {
        let media = clip.media.as_ref();
        let media = media.and_then(|id| self.project.media.get(id));
        self.covers(stage, clip)
            && media.is_some_and(|media| {
                let size = media.size.map(f64::from);
                let laid = clip.settings.laid(stage.size, size);
                (0..2).all(|side| {
                    let long = size[side] * laid[side] * clip.settings.zoom[side];
                    (long - stage.size[side]).abs() < NEAR * stage.size[side]
                })
            })
    }

    /// `shown` where `clip` has it over `shows`, as a picture of the frame.
    fn in_the_frame(
        &mut self,
        stage: &Stage<'p>,
        clip: &Placed,
        shown: Shown,
        shows: Span,
        at: &str,
    ) -> Shown {
        let whole = Span {
            start: 0.0,
            end: shows.end - shows.start,
        };
        let starts = shown.starts.map(|starts| starts - shows.start);
        let mut layer = Layer::new(self.numbers.next(), &clip.name, LayerKind::Av, whole);
        layer.source = Some(shown.item);
        layer.switches.audio = false;
        layer.start_time = starts.unwrap_or(0.0);
        if let Some(starts) = starts.filter(|_| !shown.paced) {
            self.paces(&mut layer, clip, starts, at);
        }
        if let Some(rate) = shown.rate {
            lead(&mut layer, HAIR / rate);
        }
        let alone = Placed {
            settings: Settings {
                composite: 0,
                ..clip.settings.clone()
            },
            ..clip.clone()
        };
        let piece = Piece {
            shows: whole,
            edges: Edges::default(),
            blend: None,
            part: None,
            mixed: None,
        };
        self.placed(stage, &mut layer, &alone, shown.size, &piece, at);
        let item = self.numbers.next();
        let frame = Composition {
            layers: vec![layer],
            ..Composition::new(
                stage.size.map(|side| side.min(f64::from(u16::MAX)) as u16),
                stage.rate,
                whole.end,
            )
        };
        let name = format!("{} in the frame", clip.name);
        self.push(item, &name, ItemKind::Composition(frame));
        Shown {
            item,
            size: stage.size,
            starts: Some(shows.start),
            rate: None,
            paced: true,
        }
    }

    /// The film `shown` of `clip` over `shows`, each frame that falls between
    /// two of its own a mix of both: how far it is past the first is how much
    /// of the second there is ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    fn blended(
        &mut self,
        stage: &Stage<'p>,
        clip: &Placed,
        shown: Shown,
        shows: Span,
        at: &str,
    ) -> Shown {
        let (Some(starts), Some(rate), false) = (shown.starts, shown.rate, shown.paced) else {
            if shown.paced {
                self.note(at, "a mix of the frames it falls between (the first alone)");
            }
            return shown;
        };
        if clip.speed == Speed::Curve {
            return shown;
        }
        let second = |time: f64| match &clip.speed {
            Speed::Along(points) if points.len() > 1 => along(points, time - starts),
            _ => time - starts,
        };
        let length = shows.end - shows.start;
        let mut keys = Vec::new();
        for time in timeline::every_frame(shows.start, shows.end, stage.rate, &mut self.frames) {
            let frame = second(time) * rate;
            let past = frame - (frame + HAIR).floor();
            let past = if past < HAIR { 0.0 } else { past };
            keys.push(straight(time - shows.start, Value::Number(past)));
        }
        if keys.is_empty() || keys.iter().all(|key| key.value == Value::Number(0.0)) {
            return shown;
        }
        let whole = Span {
            start: 0.0,
            end: length,
        };
        let film = |lowering: &mut Self, ahead: f64, opacity: Option<Stream>| {
            let id = lowering.numbers.next();
            let mut layer = Layer::new(id, &clip.name, LayerKind::Av, whole);
            layer.source = Some(shown.item);
            layer.switches.audio = false;
            layer.start_time = starts - shows.start;
            lowering.paces(&mut layer, clip, starts - shows.start, at);
            let of_time = layer.properties.children.iter_mut();
            let remap = of_time.filter_map(|child| match child {
                Child::Property(property) if property.match_name == REMAP => Some(property),
                _ => None,
            });
            let mut moved = false;
            for property in remap {
                moved = true;
                if let Stream::Animated(keys) = &mut property.value {
                    for key in keys {
                        if let Value::Number(second) = &mut key.value {
                            *second += ahead;
                        }
                    }
                }
            }
            if !moved {
                layer.start_time -= ahead * layer.stretch;
            }
            lead(&mut layer, HAIR / rate);
            let [across, down] = shown.size.map(|side| side / 2.0);
            let mut transform = vec![
                property("ADBE Anchor Point", Value::Vector3([0.5, 0.5, 0.0])),
                property("ADBE Position", Value::Vector3([across, down, 0.0])),
            ];
            transform.extend(opacity.map(|by| Property::new("ADBE Opacity", by).into()));
            let mut groups = grouped(transform, Vec::new(), Vec::new());
            layer.properties.children.append(&mut groups);
            layer
        };
        let next = film(self, 1.0 / rate, Some(Stream::Animated(keys)));
        let first = film(self, 0.0, None);
        let item = self.numbers.next();
        let mix = Composition {
            layers: vec![next, first],
            ..Composition::new(
                shown.size.map(|side| side.min(f64::from(u16::MAX)) as u16),
                stage.rate,
                length,
            )
        };
        let name = format!("{} blended", clip.name);
        self.push(item, &name, ItemKind::Composition(mix));
        Shown {
            item,
            size: shown.size,
            starts: Some(shows.start),
            rate: None,
            paced: true,
        }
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
            if clip.kind.as_deref() == Some(ADJUSTMENT) {
                self.note(
                    at,
                    "its composition of nodes, on what is below it (it is imported by itself)",
                );
                return None;
            }
            if clip.media.is_none() {
                return self.composed(composition, starts, at);
            }
            let own = self.pictured(stage, clip, starts, sound, at)?;
            return match sound {
                true => Some(own),
                false => Some(self.worked(stage, clip, composition, own, span, at)),
            };
        }
        self.pictured(stage, clip, starts, sound, at)
    }

    /// The media `clip` shows, whose first frame is at `starts`, or why there
    /// is none, noted.
    fn pictured(
        &mut self,
        stage: &Stage<'p>,
        clip: &'p Placed,
        starts: f64,
        sound: bool,
        at: &str,
    ) -> Option<Shown> {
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
            return self.nested(stage, clip, index, 0, starts, sound, at);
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
        if sound {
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
            rate: Some(media.frame_rate).filter(|rate| !sound && !still && *rate > 0.0),
            paced: false,
        })
    }

    /// What the composition of nodes `composition` of `clip` makes of `own`,
    /// the picture the clip shows over `span`.
    fn worked(
        &mut self,
        stage: &Stage<'p>,
        clip: &'p Placed,
        composition: usize,
        own: Shown,
        span: Span,
        at: &str,
    ) -> Shown {
        let item = self.composed.get(composition).copied().flatten();
        let (Some(item), Some(nodes)) = (item, self.compositions.get(composition)) else {
            self.note(
                at,
                "its composition of nodes, which gives no picture (left out)",
            );
            return own;
        };
        let side =
            |side: Option<f64>, usual: f64| side.filter(|side| *side >= 1.0).unwrap_or(usual);
        let size = [
            side(nodes.frame.width, own.size[0]),
            side(nodes.frame.height, own.size[1]),
        ];
        // Its first frame is the first of the source, so what comes before
        // the clip is there too; a still has none.
        let frames = nodes
            .global_range
            .map_or(0.0, |[first, last]| last + 1.0 - first);
        let before = own.starts.map_or(0.0, |starts| span.start - starts);
        let length = (frames / stage.rate).max(before + span.end - span.start);
        let mut given = vec![self.whole(stage, clip, &own, size, length, 0, at)];
        // Each track of a clip of several is a picture of its own.
        let index = clip.media.as_deref().and_then(|id| self.index.get(id));
        let project = self.project;
        if let Some(&index) = index
            && let Some(timeline) = project.timelines.get(index)
            && timeline.kind == TimelineKind::Worked
        {
            let starts = own.starts.unwrap_or(span.start);
            let pictures = |track: &&Track| track.kind == TrackKind::Video;
            for track in 1..timeline.tracks.iter().filter(pictures).count() {
                if let Some(shown) = self.nested(stage, clip, index, track, starts, false, at) {
                    given.push(self.whole(stage, clip, &shown, size, length, track, at));
                }
            }
        }
        Shown {
            item: self.give(item, given),
            size,
            starts: Some(span.start - before),
            rate: None,
            paced: true,
        }
    }

    /// The composition of `size`, `length` seconds long, that the nodes of
    /// `clip` take `own`, its track `track`, from.
    #[expect(clippy::too_many_arguments, reason = "one picture and its place")]
    fn whole(
        &mut self,
        stage: &Stage<'p>,
        clip: &Placed,
        own: &Shown,
        size: [f64; 2],
        length: f64,
        track: usize,
        at: &str,
    ) -> u32 {
        let mut picture = Layer::new(
            self.numbers.next(),
            &clip.name,
            LayerKind::Av,
            Span {
                start: 0.0,
                end: length,
            },
        );
        picture.source = Some(own.item);
        picture.switches.audio = false;
        if own.starts.is_some() {
            self.paces(&mut picture, clip, 0.0, at);
        }
        if let Some(rate) = own.rate {
            lead(&mut picture, HAIR / rate);
        }
        picture.properties.children = grouped(
            vec![
                property("ADBE Anchor Point", Value::Vector3([0.5, 0.5, 0.0])),
                property(
                    "ADBE Position",
                    Value::Vector3([size[0] / 2.0, size[1] / 2.0, 0.0]),
                ),
            ],
            Vec::new(),
            Vec::new(),
        );
        let given = self.numbers.next();
        let whole = Composition {
            layers: vec![picture],
            ..Composition::new(
                size.map(|side| side.min(f64::from(u16::MAX)) as u16),
                stage.rate,
                length,
            )
        };
        let name = match track {
            0 => format!("{} picture", clip.name),
            track => format!("{} picture of track {}", clip.name, track + 1),
        };
        self.push(given, &name, ItemKind::Composition(whole));
        given
    }

    /// The composition `item` with the pictures `given`, one for each track,
    /// where its nodes leave one to be given: itself the first time, and then
    /// a copy.
    fn give(&mut self, item: u32, given: Vec<u32>) -> u32 {
        let mut within = vec![item];
        let mut at = 0;
        while let Some(id) = within.get(at).copied() {
            at += 1;
            let found = self.made.iter().find(|item| item.id == id);
            if let Some(ItemKind::Composition(inner)) = found.map(|item| &item.kind) {
                for source in inner.layers.iter().filter_map(|layer| layer.source) {
                    if !within.contains(&source) {
                        within.push(source);
                    }
                }
            }
        }
        let before = self.given.get(&item).cloned();
        self.given.entry(item).or_insert_with(|| given.clone());
        let again = before.is_some();
        let before = before.unwrap_or_default();
        let mut becomes: HashMap<u32, u32> = HashMap::new();
        for id in within {
            let track = before.iter().position(|before| *before == id);
            if let Some(given) = track.and_then(|track| given.get(track)) {
                becomes.insert(id, *given);
            }
            let found = self.made.iter().find(|item| item.id == id);
            let Some(found) = found else {
                continue;
            };
            match &found.kind {
                ItemKind::Footage(footage) => {
                    let track = match footage.source {
                        Source::Placeholder => 0,
                        Source::Track(track) => track as usize,
                        _ => continue,
                    };
                    if let Some(given) = given.get(track) {
                        becomes.insert(id, *given);
                    }
                }
                ItemKind::Composition(_) if again => {
                    let copy = Item {
                        id: self.numbers.next(),
                        ..found.clone()
                    };
                    becomes.insert(id, copy.id);
                    self.made.push(copy);
                }
                _ => {}
            }
        }
        let own = |id: u32| becomes.get(&id).copied().unwrap_or(id);
        let made: HashSet<u32> = becomes.values().copied().chain([item]).collect();
        for item in &mut self.made {
            // Where it is given once, everything that has the placeholder is
            // of this clip alone.
            if again && !made.contains(&item.id) {
                continue;
            }
            if let ItemKind::Composition(inner) = &mut item.kind {
                for layer in &mut inner.layers {
                    layer.source = layer.source.map(own);
                }
            }
        }
        own(item)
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
            rate: None,
            paced: false,
        })
    }

    /// The timeline `index`, whose first frame is at `starts`, or its sound;
    /// of a clip of tracks for nodes the track `track`.
    #[expect(clippy::too_many_arguments, reason = "one timeline and its place")]
    fn nested(
        &mut self,
        stage: &Stage<'p>,
        clip: &'p Placed,
        index: usize,
        track: usize,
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
        if sound {
            self.paced(clip, at);
        }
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
            TimelineKind::Timeline | TimelineKind::Compound | TimelineKind::Worked => None,
        };
        let own = timeline::sides(timeline.size).unwrap_or(timeline::FALLBACK_SIZE);
        let size = stage.size.map(|side| side.min(f64::from(u16::MAX)) as u16);
        Some(Shown {
            item: self.part(Part {
                index,
                angle,
                deaf: sound,
                // Its other tracks are for the nodes it may have.
                track: (timeline.kind == TimelineKind::Worked && !sound).then_some(track),
                size: (size != own && !sound).then_some(size),
            }),
            size: size.map(f64::from),
            starts: Some(starts),
            rate: None,
            paced: false,
        })
    }

    /// Notes how fast the sound of `clip` plays, where that is not as its
    /// source does.
    fn paced(&mut self, clip: &Placed, at: &str) {
        match &clip.speed {
            Speed::Own => {}
            Speed::Along(points) if points.len() == 2 => {
                let times = (points[1][1] - points[0][1]) / (points[1][0] - points[0][0]);
                let percent = nakkash_format::fmt_num((times * 1000.0).round() / 10.0);
                self.note(at, format!("a speed of {percent} % (it plays at 100 %)"));
            }
            Speed::Along(_) | Speed::Curve => {
                self.note(at, "a change of its speed (it plays at 100 %)");
            }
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
            rate: None,
            paced: false,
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
        if clip.composition.is_some() {
            return false;
        }
        let settings = &clip.settings;
        // However large, as long as nothing else is changed of it.
        let laid = settings.laid(stage.size, [width, height]);
        let sides = [width * laid[0], height * laid[1]];
        let filled = sides
            .iter()
            .zip(settings.zoom)
            .zip(stage.size)
            .all(|((side, zoom), frame)| side * zoom >= frame * (1.0 - NEAR));
        filled
            && Settings {
                zoom: [1.0; 2],
                scaling: Scaling::Fit,
                ..settings.clone()
            } == Settings::default()
    }
}

impl Settings {
    /// How many px of a frame of `frame` px a px of a picture of `size` px
    /// takes, across and down, before any zoom.
    fn laid(&self, frame: [f64; 2], size: [f64; 2]) -> [f64; 2] {
        let sides = [frame[0] / size[0], frame[1] / size[1]];
        match self.scaling {
            Scaling::Fit => [sides[0].min(sides[1]); 2],
            Scaling::Fill => [sides[0].max(sides[1]); 2],
            Scaling::Stretch => sides,
            Scaling::Own => [1.0; 2],
        }
    }

    /// The mask that cuts a picture of `size` px, if it is cut.
    fn cut(&self, size: [f64; 2]) -> Option<Child> {
        if self.crop == [0.0; 4] && self.softness >= 0.0 {
            return None;
        }
        if self.softness == 0.0 {
            return Some(timeline::cut(self.crop));
        }
        // Half of a soft cut lies past it, or before it.
        let past = self.softness
            * if self.softness > 0.0 {
                SOFT_OUT
            } else {
                SOFT_IN
            };
        let past = [past, past * size[0] / size[1]];
        let [left, top, right, bottom] = self.crop;
        let mut cut = timeline::cut([
            left - past[0],
            top - past[1],
            right - past[0],
            bottom - past[1],
        ]);
        if let Child::Group(mask) = &mut cut {
            let feather = self.softness.abs() * SOFT_WIDE / FEATHERED * size[0];
            mask.children
                .push(property("ADBE Mask Feather", Value::Vector2([feather; 2])));
        }
        Some(cut)
    }
}

/// Where the corners of a picture go that leans by `lean`, in widths and
/// heights of it from its top left; none where it does not lean, or leans
/// past the one who looks.
fn leaning(lean: [f64; 2]) -> Option<[[f64; 2]; 4]> {
    if lean == [0.0; 2] || 1.0 - lean[0].abs() - lean[1].abs() < NEAREST {
        return None;
    }
    let corner = |[right, up]: [f64; 2]| {
        let away = 1.0 + lean[0] * right + lean[1] * up;
        [0.5 + 0.5 * right / away, 0.5 - 0.5 * up / away]
    };
    Some([[-1.0, 1.0], [1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]].map(corner))
}

/// Has the film `layer` shows play `hair` seconds of its own ahead, where a
/// scene does not state its time to the full.
fn lead(layer: &mut Layer, hair: f64) {
    let whole = |time: f64| (time * 1e6 - (time * 1e6).round()).abs() < NEAR;
    if !whole(layer.start_time) || !whole(layer.stretch) {
        layer.start_time -= hair * layer.stretch;
    }
}

/// What the straight lines through `points` have at `time`, the first and
/// the last going on.
fn along(points: &[[f64; 2]], time: f64) -> f64 {
    let after = points.partition_point(|[clock, _]| *clock <= time);
    let line = after.clamp(1, points.len() - 1);
    let ([from, shows], [to, last]) = (points[line - 1], points[line]);
    shows + (last - shows) * (time - from) / (to - from)
}

/// How a clip comes in and goes out.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Edges {
    /// How much of it shows, or sounds.
    fades: Fades,
    /// What more a transition does as it comes in, and as it goes out.
    into: Option<Passing>,
    out: Option<Passing>,
    /// How it mixes with the clip before it, and with the one after it,
    /// where neither hides the other.
    mixed: [Option<Mixing>; 2],
    /// Its picture is one of the frame, which may leave some of it empty.
    framed: bool,
}

/// Two pictures that mix, neither of which hides the other.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mixing {
    way: Way,
    /// The seconds it starts and ends at.
    over: [f64; 2],
    /// How far ahead of those each frame is mixed ([`Passing::ahead`]).
    ahead: f64,
    /// How both are laid over what is below them.
    composite: u64,
}

/// What a layer of a picture that mixes with another is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// The picture, as much as it is there.
    Itself,
    /// How much it hides of what is below, in black.
    Hides,
    /// What of it lies where the other picture is as well: the matte after
    /// it on the stage is the other's.
    Shared,
    /// Where it is, as the matte of what the other shares.
    Matte,
}

/// The layers of a track that are not simply the next on its stage.
#[derive(Default)]
struct Beside {
    /// Those over the clips after them.
    over: Vec<Layer>,
    /// Those that mix, each with how and as what.
    mixed: Vec<(Mixing, Role, Layer)>,
}

/// A transition, for one of the pictures it joins.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Passing {
    way: Way,
    /// The seconds it starts and ends at.
    over: [f64; 2],
    /// Half a frame, by which a mix is ahead: that of a frame is as in its
    /// middle ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    ahead: f64,
    /// Whether what goes out would show beside what comes in.
    alone: bool,
    /// Whether what comes in would show beside what goes out.
    beside: bool,
}

/// A stretch of a clip that is one layer.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Piece {
    shows: Span,
    edges: Edges,
    /// How it mixes, where a transition says.
    blend: Option<BlendMode>,
    /// Which half or quarter of a frame that parts it is: right and down of
    /// the middle, -1 the other way, 0 for both.
    part: Option<[f64; 2]>,
    /// How it mixes with another clip, and as what, if that is all it is
    /// for.
    mixed: Option<(Mixing, Role)>,
}

impl Edges {
    /// The layers a clip that shows over `shows` takes.
    fn pieces(self, shows: Span) -> Vec<Piece> {
        let mut own = Piece {
            shows,
            edges: self,
            blend: None,
            part: None,
            mixed: None,
        };
        let mut pieces = Vec::new();
        let mut last: Vec<Piece> = Vec::new();
        if let [Some(mixing), _] = self.mixed {
            let end = mixing.over[1];
            pieces.extend(self.roles(mixing, true).map(|(role, edges, blend)| Piece {
                shows: Span {
                    end: end.min(shows.end),
                    ..shows
                },
                edges,
                blend: Some(blend),
                mixed: Some((mixing, role)),
                ..own
            }));
            own.shows.start = end;
        }
        if let [_, Some(mixing)] = self.mixed {
            let start = mixing.over[0];
            last.extend(self.roles(mixing, false).map(|(role, edges, blend)| Piece {
                shows: Span {
                    start: start.max(own.shows.start),
                    ..shows
                },
                edges,
                blend: Some(blend),
                mixed: Some((mixing, role)),
                ..own
            }));
            own.shows.end = start;
        }
        if let Some(into) = self.into.filter(|_| self.mixed[0].is_none()) {
            let [start, end] = into.over;
            let blend = match into.way {
                Way::Add => Some(BlendMode::Add),
                Way::Lighter => Some(BlendMode::LighterLuma),
                _ => None,
            };
            if into.way == Way::Dip {
                own.shows.start = f64::midpoint(start, end);
            }
            // It mixes so only while both are there.
            if blend.is_some() {
                pieces.push(Piece {
                    shows: Span {
                        end: end.min(shows.end),
                        ..shows
                    },
                    blend,
                    ..own
                });
                own.shows.start = end;
                own.edges.into = None;
            }
        }
        let Some(out) = self.out.filter(|_| last.is_empty()) else {
            pieces.push(own);
            pieces.extend(last);
            return pieces;
        };
        let [start, end] = out.over;
        match out.way {
            Way::Dip => own.shows.end = f64::midpoint(start, end),
            Way::Part { quarters } => {
                own.shows.end = start;
                own.edges.out = None;
                let downs: &[f64] = if quarters { &[-1.0, 1.0] } else { &[0.0] };
                let parts = downs.iter().flat_map(|down| [[-1.0, *down], [1.0, *down]]);
                let after = Span {
                    start: start.max(shows.start),
                    ..shows
                };
                let part = |part| Piece {
                    shows: after,
                    edges: Edges { into: None, ..self },
                    blend: None,
                    part: Some(part),
                    mixed: None,
                };
                pieces.push(own);
                pieces.extend(parts.map(part));
                return pieces;
            }
            _ => {}
        }
        pieces.push(own);
        pieces
    }

    /// The layers a clip takes while it mixes with another, as the one that
    /// comes `in` or as the one that goes: what each is for, how it comes
    /// and goes, and how it is laid over those before it.
    ///
    /// Two pictures dissolve into their sum, each as much as it is there. In
    /// an additive dissolve one that is alone is there as much as the other
    /// is not; where both are, each is all there until the other is. In a
    /// non-additive one the brighter of the two shows, each darkened, and
    /// they hide what is below as in a dissolve ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    fn roles(self, mixing: Mixing, comes: bool) -> impl Iterator<Item = (Role, Edges, BlendMode)> {
        let [start, end] = mixing.over.map(|time| time - mixing.ahead);
        let middle = f64::midpoint(start, end);
        let laid = |blend| if comes { blend } else { BlendMode::Normal };
        // As it is with nothing done to it on this side.
        let mut plain = self;
        match comes {
            true => (plain.into, plain.fades.into) = (None, None),
            false => (plain.out, plain.fades.out) = (None, None),
        }
        let faded = |over: [f64; 2]| {
            let mut edges = plain;
            match comes {
                true => edges.fades.comes_in(over, [0.0, 1.0], Curve::Even),
                false => edges.fades.goes_out(over, [0.0, 1.0], Curve::Even),
            }
            edges
        };
        let add = laid(BlendMode::Add);
        let roles = match mixing.way {
            Way::Add => {
                let mut both = plain;
                both.fades
                    .comes_in([start, middle], [0.0, 1.0], Curve::Even);
                both.fades.goes_out([middle, end], [0.0, 1.0], Curve::Even);
                let alone = match comes {
                    true => [middle, end],
                    false => [start, middle],
                };
                vec![
                    (Role::Itself, faded(alone), add),
                    (Role::Shared, both, BlendMode::Add),
                    (Role::Matte, plain, BlendMode::Normal),
                ]
            }
            Way::Lighter => vec![
                (Role::Itself, self, laid(BlendMode::LighterLuma)),
                (Role::Hides, faded([start, end]), add),
            ],
            _ => vec![(Role::Itself, self, add)],
        };
        roles.into_iter()
    }

    /// Whether a transition moves its picture.
    fn moves(&self) -> bool {
        let moves = |passing: &Passing| matches!(passing.way, Way::Push | Way::Slide);
        self.into.as_ref().is_some_and(moves) || self.out.is_some_and(|out| out.way == Way::Push)
    }

    /// The effects of its transitions on a picture that is `wide` times as
    /// wide in the frame of `stage` as it is itself.
    fn effects(&self, stage: &Stage<'_>, wide: f64) -> Vec<Child> {
        const BLUR: &str = "ADBE Gaussian Blur 2";
        const COMBINER: &str = "ADBE Channel Combiner";
        let sides = [(self.into, [0.0, 1.0]), (self.out, [1.0, 0.0])];
        let there = sides
            .into_iter()
            .filter_map(|(passing, there)| Some((passing?, there)));
        let mut blurred = Vec::new();
        let mut lit = Vec::new();
        for (passing, there) in there {
            let [start, end] = passing.over.map(|time| time - passing.ahead);
            let middle = f64::midpoint(start, end);
            let key = |keys: &mut Vec<Keyframe>, time: f64, value: f64| {
                keys.push(straight(time, Value::Number(value)));
            };
            match passing.way {
                Way::Blur => {
                    let most = BLURRED * stage.size[1] / wide / DEVIATION;
                    key(&mut blurred, start, most * (1.0 - there[0]));
                    key(&mut blurred, end, most * (1.0 - there[1]));
                }
                // All of the first is there until the middle, and of the
                // second from there on.
                Way::Add | Way::Lighter => {
                    if there[0] == 0.0 {
                        key(&mut lit, start, 0.0);
                        key(&mut lit, middle, 1.0);
                    } else {
                        key(&mut lit, middle, 1.0);
                        key(&mut lit, end, 0.0);
                    }
                }
                _ => {}
            }
        }
        let mut effects = Vec::new();
        let keyed = |name: String, keys| Property::new(name, Stream::Animated(keys)).into();
        if !blurred.is_empty() {
            // Past the frame lies its mirror image.
            let sideways = [("0002", 2.0), ("0003", 2.0)];
            let mut blur = vec![keyed(format!("{BLUR}-0001"), blurred)];
            blur.extend(sideways.map(|(parameter, value)| {
                property(&format!("{BLUR}-{parameter}"), Value::Number(value))
            }));
            effects.push(Group::new(BLUR, blur).into());
            if self.framed {
                // What the blur leaves half there is dark as well: its
                // colours are those over black, and covered by as much again.
                let dark = property(&format!("{COMBINER}-0005"), Value::Number(5.0));
                effects.push(Group::new(COMBINER, vec![dark]).into());
            }
        }
        if !lit.is_empty() {
            let white = keyed(format!("{LEVELS}-0008"), lit);
            effects.push(Group::new(LEVELS, vec![white]).into());
        }
        effects
    }
}

impl Piece {
    /// How far right and down its picture is of its place, in px, over time;
    /// nothing where it stays.
    fn moves(&self, stage: &Stage<'_>) -> Vec<(f64, [f64; 2])> {
        let [wide, high] = stage.size;
        let mut keys = Vec::new();
        if let Some(into) = self.edges.into
            && let Way::Push | Way::Slide = into.way
        {
            keys.extend([(into.over[0], [-wide, 0.0]), (into.over[1], [0.0; 2])]);
        }
        if let Some(out) = self.edges.out {
            let gone = match (out.way, self.part) {
                (Way::Push, _) => Some([wide, 0.0]),
                (_, Some([right, down])) => Some([right * wide / 2.0, down * high / 2.0]),
                _ => None,
            };
            if let Some(gone) = gone {
                keys.extend([(out.over[0], [0.0; 2]), (out.over[1], gone)]);
            }
        }
        keys
    }
}

/// How a picture lies in the frame.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Lay {
    /// The point it is placed by, in widths and heights of it from its top
    /// left.
    anchor: [f64; 2],
    /// Where that is, in px from the middle of the frame.
    place: [f64; 2],
    /// Its width and height in px, less than nothing where it is mirrored.
    scale: [f64; 2],
    /// How far it is turned about that point, in degrees with the clock.
    turned: f64,
}

impl Lay {
    /// `vertex` of the frame, in px from its middle, on the picture, in
    /// widths and heights of it from its top left.
    fn back(&self, vertex: &Vertex) -> Vertex {
        let (sin, cos) = self.turned.to_radians().sin_cos();
        let turn = |[x, y]: [f64; 2]| {
            [
                (x * cos + y * sin) / self.scale[0],
                (y * cos - x * sin) / self.scale[1],
            ]
        };
        let [x, y] = vertex.point;
        let [across, down] = turn([x - self.place[0], y - self.place[1]]);
        Vertex {
            point: [across + self.anchor[0], down + self.anchor[1]],
            in_tangent: turn(vertex.in_tangent),
            out_tangent: turn(vertex.out_tangent),
        }
    }

    /// Has `cut`, the mask of a picture that is laid `laid` px large into the
    /// middle of the frame, stay there however the picture lies.
    fn hold(&self, cut: &mut Group, laid: [f64; 2]) {
        for child in &mut cut.children {
            let Child::Property(property) = child else {
                continue;
            };
            match &mut property.value {
                Stream::Static(Value::Path(outline)) => {
                    for vertex in &mut outline.vertices {
                        let [across, down] = vertex.point;
                        *vertex = self.back(&Vertex {
                            point: [(across - 0.5) * laid[0], (down - 0.5) * laid[1]],
                            in_tangent: [0.0; 2],
                            out_tangent: [0.0; 2],
                        });
                    }
                }
                // The edge is as wide in the frame, too.
                Stream::Static(Value::Vector2(feather)) => {
                    for (wide, (laid, scale)) in feather.iter_mut().zip(laid.iter().zip(self.scale))
                    {
                        *wide *= (laid / scale).abs();
                    }
                }
                _ => {}
            }
        }
    }

    /// Whether its edges are those of a frame of twice `half` px.
    fn fills(&self, [x, y]: [f64; 2]) -> bool {
        joins::area([-x, -y, x, y]).iter().all(|corner| {
            let [across, down] = self.back(corner).point;
            let edge = |at: f64| at.abs().min((at - 1.0).abs()) < NEAR;
            edge(across) && edge(down)
        })
    }
}

/// Puts `transition` on the clips at `spans` it joins, as `edges`, whether
/// of pictures or of `sound`. `covers` says whether the clip that comes in
/// hides the one that goes, `leans` whether one leans, which no shape is cut
/// from, `plain` whether one is laid over what is below it as it is. How it
/// does it, if that is known.
#[expect(clippy::too_many_arguments, reason = "what it asks of the clips")]
fn join(
    transition: &Transition,
    sound: bool,
    stage: &Stage<'_>,
    spans: &[Span],
    edges: &mut [Edges],
    covers: impl Fn(usize) -> bool,
    leans: impl Fn(usize) -> bool,
    composite: impl Fn(usize) -> u64,
) -> Option<Way> {
    if transition.composition.is_some() || transition.duration <= 0.0 {
        return None;
    }
    let way = match sound {
        true => (transition.name == EVEN_FADE).then_some(Way::Mix)?,
        false => joins::way(transition.kind, &transition.name)?,
    };
    let start = stage.seconds(transition.start);
    let over = [start, start + transition.duration / stage.rate];
    let (out, into) = timeline::joined(spans, over);
    let shaped = matches!(
        way,
        Way::Wipe(_) | Way::Part { .. } | Way::Push | Way::Slide
    );
    if shaped && [out, into].into_iter().flatten().any(leans) {
        return None;
    }
    let mixes = match sound {
        true => over,
        false => stage.mixes(transition),
    };
    // One that is mixed with what is below lets that through.
    let hidden = into.is_some_and(|into| !sound && covers(into) && composite(into) == 0);
    let passing = (!sound && way != Way::Mix).then_some(Passing {
        way,
        over,
        ahead: over[0] - mixes[0],
        alone: !hidden,
        beside: !out.is_some_and(|out| covers(out) && composite(out) == 0),
    });
    let laid = |clip: Option<usize>| clip.map(&composite);
    let mixes_so = match way {
        Way::Mix | Way::Blur => laid(out) == laid(into),
        Way::Add | Way::Lighter => laid(out) == Some(0) && laid(into) == Some(0),
        _ => false,
    };
    if let (Some(out), Some(into), true) = (out, into, mixes_so && !sound && !hidden) {
        let mixing = Mixing {
            way,
            over,
            ahead: over[0] - mixes[0],
            composite: composite(into),
        };
        edges[out].mixed[1] = Some(mixing);
        edges[into].mixed[0] = Some(mixing);
    }
    if let Some(out) = out {
        // Under a picture that covers the frame a clip stays whole; under
        // one that does not, it has to go.
        let gone = match way {
            Way::Mix | Way::Blur if !hidden => [0.0, 1.0],
            _ => [0.0; 2],
        };
        edges[out].fades.goes_out(mixes, gone, Curve::Even);
        edges[out].out = passing;
    }
    if let Some(into) = into {
        let there = match way {
            Way::Mix | Way::Blur => [0.0, 1.0],
            _ => [1.0; 2],
        };
        edges[into].fades.comes_in(mixes, there, Curve::Even);
        edges[into].into = passing;
    }
    out.or(into).map(|_| way)
}

impl Stage<'_> {
    /// The second of the composition the frame `frame` of the timeline is at.
    fn seconds(&self, frame: f64) -> f64 {
        (frame - self.timeline.start) / self.rate
    }

    /// The seconds `transition` mixes two pictures between: each frame is
    /// mixed as in its middle ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    fn mixes(&self, transition: &Transition) -> [f64; 2] {
        let start = self.seconds(transition.start - 0.5);
        [start, start + transition.duration / self.rate]
    }

    /// The first frame at or after `time`, in seconds.
    fn next(&self, time: f64) -> f64 {
        (time * self.rate - NEAR).ceil() / self.rate
    }

    /// Has a clip that is cut to `span` come in over the first of `frames`
    /// and go out over the second, where no transition does. The last frame
    /// is all gone.
    fn fade(&self, fades: &mut Fades, frames: [f64; 2], span: Span) {
        let [into, out] = frames.map(|frames| frames / self.rate);
        if into > 0.0 && fades.into.is_none() {
            fades.comes_in([span.start, span.start + into], [0.0, 1.0], Curve::Even);
        }
        if out > 0.0 && fades.out.is_none() {
            let gone = span.end - 1.0 / self.rate;
            let starts = (span.end - out).min(gone - NEAR / self.rate);
            fades.goes_out([starts, gone], [0.0, 1.0], Curve::Even);
        }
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
