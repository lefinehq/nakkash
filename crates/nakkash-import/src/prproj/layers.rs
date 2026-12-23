//! From a `.prproj` [`Project`](super::Project) to the layered project every
//! format maps through: a sequence becomes a composition, a clip a layer, a
//! graphic a composition of its texts and shapes, a clip's motion and
//! opacity its layer's transform, and its effects the layer's, by the match
//! names they share with the other formats.
//!
//! - **Stacking.** The top track's clips are the first layers. A track that
//!   is switched off keeps its clips, switched off.
//! - **Order of a clip's chain.** The last component of a clip applies first,
//!   so its effects are the layer's in the reverse of the file's order, then
//!   its motion, then its opacity with its masks. A layer cuts its masks
//!   before its effects, so a clip with both becomes two: one inside a
//!   composition of its own, with the effects, and one that shows it, cut.
//! - **Transitions** ([`fade`]) are the fades of the clips they join.
//! - **What it cannot carry over** goes into the notes the report opens
//!   with, with where.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::model::{
    Clip, Component, MediaKind, Project, Ramp, Sequence, Source as Shown, Stream as Param, Track,
    Value as Stored,
};
use crate::format::Note;
use crate::layered::{Numbers, groups};
use crate::model::{
    BlendMode, Child, Composition, Control, Ease, EffectDefinition, Footage, Group, Interpolation,
    Item, ItemKind, Keyframe, Layer, LayerKind, Parameter, Property, Source, Span, Stream,
    TrackMatte, Value,
};

mod cut;
mod fade;
mod graphic;
mod stream;

use fade::Fades;
use stream::Clock;

/// The components that place a clip, which are no effects.
const MOTION: &str = "ADBE Motion";
const OPACITY: &str = "ADBE Opacity";

/// The effect that cuts a clip to the picture of another track.
const TRACK_MATTE: &str = "ADBE Legacy Key Track Matte";

/// The components of a sound: how loud it is, and each of its channels.
const VOLUME: &str = "Internal Volume";
const CHANNELS: &str = "Internal Channel Volume";
/// What a level that changes nothing is stored as: 15 dB below the loudest,
/// and half of it in older files, whose first parameter is named [`OLDER`].
const UNITY: f64 = 0.177_827_939_391;
const OLDER_UNITY: f64 = 0.5;
const OLDER: &str = "Bypass";

/// Effects that are another by an older name, with the same parameters.
const ALIASES: [(&str, &str); 1] = [("ADBE Geometry", "ADBE Geometry2")];

/// The size of a sequence whose own does not read.
const FALLBACK_SIZE: [u32; 2] = [1920, 1080];

/// The most frames keyed one by one in one project, so rates and lengths no
/// film has cannot fill memory: eleven hours at 25 a second.
const MOST_FRAMES: usize = 1_000_000;

/// The most layers copied into track mattes in one project.
const MOST_COPIES: usize = 100_000;

/// Percent, as a factor.
const PERCENT: f64 = 0.01;

/// `project` as a layered project, and what it cannot carry over.
pub(super) fn layered(project: &Project) -> (crate::model::Project, Vec<Note>) {
    let mut numbers = Numbers::default();
    let compositions: HashMap<&str, u32> = project
        .sequences
        .iter()
        .map(|sequence| (sequence.id.as_str(), numbers.next()))
        .collect();
    let notes = project
        .problems
        .iter()
        .map(|problem| Note {
            item: problem
                .sequence
                .as_deref()
                .and_then(|id| compositions.get(id).copied()),
            at: problem.at.clone(),
            what: problem.what.clone(),
        })
        .collect();
    let mut lowering = Lowering {
        project,
        looping: loops(project),
        numbers,
        compositions,
        parts: HashMap::new(),
        open: Vec::new(),
        voices: HashMap::new(),
        voiced: HashSet::new(),
        footage: HashMap::new(),
        items: Vec::new(),
        within: None,
        effects: BTreeMap::new(),
        mattes: Vec::new(),
        members: HashMap::new(),
        copies: MOST_COPIES,
        frames: MOST_FRAMES,
        notes,
    };
    for (index, sequence) in project.sequences.iter().enumerate() {
        let id = lowering.compositions[sequence.id.as_str()];
        lowering.sequence(index, sequence, id, Part::Whole);
    }
    while let Some((index, part, id)) = lowering.open.pop() {
        lowering.sequence(index, &project.sequences[index], id, part);
    }
    let mut items = lowering.items;
    items.sort_by_key(|item| item.id);
    let mut layered = crate::model::Project::of(items);
    layered.skipped.clone_from(&project.skipped);
    layered.effects = lowering.effects;
    (layered, lowering.notes)
}

/// The links from a sequence to one it shows, by their indexes, that close
/// a loop: a sequence cannot show itself, at any depth.
fn loops(project: &Project) -> HashSet<(usize, usize)> {
    let index: HashMap<&str, usize> = project
        .sequences
        .iter()
        .enumerate()
        .map(|(i, sequence)| (sequence.id.as_str(), i))
        .collect();
    let shows: Vec<Vec<usize>> = project
        .sequences
        .iter()
        .map(|sequence| {
            let mut shown: Vec<usize> = sequence
                .video
                .iter()
                .chain(&sequence.audio)
                .flat_map(|track| &track.clips)
                .filter_map(|clip| match &clip.source {
                    Shown::Sequence(id) => index.get(id.as_str()).copied(),
                    Shown::Media(_) | Shown::Missing => None,
                })
                .collect();
            shown.sort_unstable();
            shown.dedup();
            shown
        })
        .collect();
    let mut looping = HashSet::new();
    let mut done = vec![false; shows.len()];
    let mut open = vec![false; shows.len()];
    for root in 0..shows.len() {
        // A walk with its own stack, so a long chain of sequences cannot
        // exhaust the thread's.
        let mut stack = vec![(root, 0)];
        while let Some((at, next)) = stack.pop() {
            if next == 0 {
                if done[at] {
                    continue;
                }
                open[at] = true;
            }
            match shows[at].get(next) {
                Some(&shown) => {
                    stack.push((at, next + 1));
                    if open[shown] {
                        looping.insert((at, shown));
                    } else {
                        stack.push((shown, 0));
                    }
                }
                None => {
                    open[at] = false;
                    done[at] = true;
                }
            }
        }
    }
    looping
}

/// The making of a layered project.
struct Lowering<'p> {
    project: &'p Project,
    /// The links between sequences that close a loop.
    looping: HashSet<(usize, usize)>,
    numbers: Numbers,
    /// The item each sequence becomes, by its id.
    compositions: HashMap<&'p str, u32>,
    /// The item a part of a sequence becomes, by the index of the sequence.
    parts: HashMap<(usize, Part), u32>,
    /// Those of them not made yet, with their items.
    open: Vec<(usize, Part, u32)>,
    /// In the sequence being made, the clip with the sound of the sequence
    /// each clip of picture shows, where the two play as one. A clip goes by
    /// its address, which only it has.
    voices: HashMap<*const Clip, &'p Clip>,
    /// Those clips of sound the layer of a picture plays.
    voiced: HashSet<*const Clip>,
    /// The item each media item became, by its id and the size it has there:
    /// none for its sound.
    footage: HashMap<(&'p str, [u32; 2]), u32>,
    items: Vec<Item>,
    /// The item of the sequence being made, which notes are tied to.
    within: Option<u32>,
    /// Which parameters of the effects met are points, which the project
    /// keeps in fractions of a layer.
    effects: BTreeMap<String, EffectDefinition>,
    /// The layers a track matte cuts in the sequence being made.
    mattes: Vec<Matted>,
    /// What is in each group of the graphic being made, and not drawn yet.
    members: HashMap<u32, Vec<&'p Component>>,
    /// How many layers may still be copied into mattes.
    copies: usize,
    /// How many frames may still be keyed one by one.
    frames: usize,
    notes: Vec<Note>,
}

/// How much of a sequence a composition holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    Whole,
    /// The video track of this index alone, with every sound: one camera of
    /// several.
    Camera(usize),
    /// Its sounds, and those of the sequences on its sound tracks.
    Sound,
}

/// What a clip's layer shows.
struct Content {
    /// The item, or none for a layer that shows nothing.
    item: Option<u32>,
    /// Its size in px, which the clip's anchor point is a fraction of.
    size: [f64; 2],
    /// Whether it plays in time, so the clip's in point and speed matter.
    plays: bool,
    /// Whether it is the clip's own texts and shapes.
    graphic: bool,
}

/// A layer that the picture of another track cuts.
struct Matted {
    /// The composition of its own it is in, or none for the sequence's.
    item: Option<u32>,
    /// Its number, and the size in px of the frame it is in.
    layer: u32,
    size: [f64; 2],
    span: Span,
    /// The number of the track.
    track: Option<u32>,
    kind: TrackMatte,
    name: String,
    at: String,
}

/// Where a clip is.
struct Place<'p> {
    /// The index of its sequence in the project.
    index: usize,
    sequence: &'p Sequence,
    clip: &'p Clip,
    /// The size of the sequence's frame.
    size: [f64; 2],
    /// When its layer shows, longer than the clip where a transition does.
    span: Span,
    fades: Fades,
    /// Where it is, for the report.
    at: String,
}

impl<'p> Lowering<'p> {
    /// Notes `what` at `at`, in the sequence being made.
    fn note(&mut self, at: &str, what: impl Into<String>) {
        self.notes.push(Note {
            item: self.within,
            at: at.to_owned(),
            what: what.into(),
        });
    }

    /// Adds an item and gives its id.
    fn item(&mut self, name: &str, kind: ItemKind) -> u32 {
        let id = self.numbers.next();
        self.push(id, name, kind);
        id
    }

    fn push(&mut self, id: u32, name: &str, kind: ItemKind) {
        self.items.push(Item {
            id,
            name: name.to_owned(),
            folder: None,
            kind,
        });
    }

    /// Adds the composition the `part` of `sequence`, the project's
    /// `index`th, becomes, as the item `id`.
    fn sequence(&mut self, index: usize, sequence: &'p Sequence, id: u32, part: Part) {
        self.within = Some(id);
        self.voices = voices(sequence, part);
        self.voiced.clear();
        let at = sequence.name.as_str();
        let size = self.size(sequence.size, at);
        if sequence.pixel_aspect != 1.0 {
            self.note(at, "non-square pixels (drawn square)");
        }
        if sequence.linear {
            self.note(
                at,
                "layers blended as linear light (blended as the stored values, so what is half \
                 see-through is darker over a dark picture)",
            );
        }
        let mut composition = Composition::new(size, sequence.frame_rate, sequence.duration());
        let size = size.map(f64::from);
        // The layers of each video track, by its number.
        let mut tracks: Vec<Vec<Layer>> = sequence
            .video
            .iter()
            .enumerate()
            .map(|(number, track)| match part.shows(number) {
                true => self.track(index, sequence, track, size),
                false => Vec::new(),
            })
            .collect();
        let mattes = std::mem::take(&mut self.mattes);
        self.track_mattes(sequence, &mut tracks, mattes, &composition);
        composition
            .layers
            .extend(tracks.into_iter().rev().flatten());
        for track in &sequence.audio {
            for clip in track.clips.iter().rev() {
                let place = Place::of(index, sequence, clip, size, Fades::default());
                if let Some(mut layer) = self.sound(&place) {
                    layer.switches.enabled &= !track.muted;
                    layer.switches.audio &= !track.muted;
                    composition.layers.push(layer);
                }
            }
        }
        let name = match part {
            Part::Whole => sequence.name.clone(),
            Part::Camera(camera) => format!("{} camera {}", sequence.name, camera + 1),
            Part::Sound => format!("{} sound", sequence.name),
        };
        composition.part_of = (part != Part::Whole).then(|| self.compositions[&*sequence.id]);
        self.push(id, &name, ItemKind::Composition(composition));
    }

    /// The layers of one video track, the top one first: each clip over the
    /// one before it, unless its transition has it under that one.
    fn track(
        &mut self,
        index: usize,
        sequence: &'p Sequence,
        track: &'p Track,
        size: [f64; 2],
    ) -> Vec<Layer> {
        let (fades, dips) = self.fades(track, &sequence.name, size);
        let mut layers: Vec<Layer> = dips.into_iter().map(|dip| self.dip(&dip, size)).collect();
        let mut under = false;
        for (clip, fades) in track.clips.iter().zip(fades).rev() {
            layers.push(self.clip(&Place::of(index, sequence, clip, size, fades)));
            // The clip after this one lies under it.
            if under {
                let last = layers.len() - 1;
                layers.swap(last - 1, last);
            }
            under = fades.under;
        }
        for layer in &mut layers {
            layer.switches.enabled &= !track.muted;
            layer.switches.audio &= !track.muted;
        }
        layers
    }

    /// `size` as a composition holds it: a size none can have is noted.
    fn size(&mut self, size: [u32; 2], at: &str) -> [u16; 2] {
        let fits = |side: u32| u16::try_from(side).ok().filter(|side| *side > 0);
        match (fits(size[0]), fits(size[1])) {
            (Some(width), Some(height)) => [width, height],
            _ => {
                let [width, height] = FALLBACK_SIZE;
                self.note(
                    at,
                    format!(
                        "a frame of {}x{} px (drawn at {width}x{height})",
                        size[0], size[1]
                    ),
                );
                FALLBACK_SIZE.map(|side| side as u16)
            }
        }
    }

    /// The layer a clip of picture becomes.
    fn clip(&mut self, place: &Place<'p>) -> Layer {
        let clip = place.clip;
        let mut content = self.content(place);
        let clock = Clock {
            start: clip.start,
            in_point: clip.in_point,
            speed: clip.speed,
            backwards: clip.reversed && content.plays && !remapped(clip),
        };
        let mut layer = Layer::new(self.numbers.next(), &clip.name, LayerKind::Av, place.span);
        layer.source = content.item;
        layer.switches.null = content.item.is_none() && !clip.adjustment;
        // The sound of a picture that shows longer than its cut, under a
        // transition, still starts and ends at the cut.
        let voice = self
            .voices
            .remove(&std::ptr::from_ref(clip))
            .filter(|_| place.span == place.cut());
        self.voiced.extend(voice.map(std::ptr::from_ref));
        layer.switches.audio = voice.is_some();
        let mut effects = Vec::new();
        if content.plays {
            effects.extend(self.timing(&mut layer, clip));
        }
        if !content.graphic && clip.components.iter().any(graphic::is_content) {
            self.note(
                &place.at,
                "a text or shape on a clip that is no graphic (left out)",
            );
        }
        let mut stages: Vec<&Component> = clip
            .components
            .iter()
            .rev()
            .filter(|component| !is_placing(component) && !graphic::is_drawing(component))
            .skip(match content.graphic {
                true => graphic::inner_effects(clip),
                false => 0,
            })
            .collect();
        // Wherever it is in the chain, a matte lies on the clip's own frame:
        // an effect that moves the picture moves the cut with it.
        stages.sort_by_key(|component| component.match_name != TRACK_MATTE);
        let opacity = applied(clip, OPACITY);
        for (index, component) in stages.iter().enumerate() {
            if component.match_name != TRACK_MATTE {
                effects.extend(self.effects(component, content.size, clock, &place.at));
                continue;
            }
            if !component.enabled {
                continue;
            }
            let matted = matted(component, &layer, content.size, place);
            // What applies after the matte moves and changes the picture
            // with its cut, so the two go into a composition of their own.
            let last = stages[index + 1..].iter().all(|later| !later.enabled);
            if last && applied(clip, MOTION).is_none() && opacity.is_none() {
                self.mattes.push(matted);
                continue;
            }
            layer.properties.children = grouped(centred(content.size), effects, Vec::new());
            effects = Vec::new();
            layer = self.wrapped(layer, content.size, place);
            self.mattes.push(Matted {
                item: layer.source,
                ..matted
            });
            content.plays = false;
        }
        let masks = match opacity {
            Some(opacity) => self.masks(opacity, clock, &place.at),
            None => Vec::new(),
        };
        let motion = self.motion(place, &content, clock);
        let changed = effects.iter().any(|child| matches!(child, Child::Group(_)));
        if changed && !masks.is_empty() && !clip.adjustment {
            // The masks cut what the effects made of the clip.
            layer.properties.children = grouped(centred(content.size), effects, Vec::new());
            layer = self.wrapped(layer, content.size, place);
            effects = Vec::new();
        }
        let mut transform = motion;
        let blend = opacity.map_or(Ok(BlendMode::Normal), blend);
        let blend = blend.unwrap_or_else(|code| {
            self.note(
                &place.at,
                format!("a blend mode the reader does not know, {code} (drawn as normal)"),
            );
            BlendMode::Normal
        });
        if clip.adjustment && !changed && blend != BlendMode::Normal {
            self.note(
                &place.at,
                "the blend mode of an adjustment clip without effects (it changes nothing)",
            );
        }
        let faded =
            opacity.and_then(|opacity| stream::numbers(&opacity.param(1)?.value, PERCENT, clock));
        let faded = place.fades.over(faded, place.span);
        match faded {
            fade::Faded::By(Some(opacity)) => transform.push(shown_at(opacity)),
            fade::Faded::By(None) => {}
            // In a composition of its own it would have nothing to adjust.
            fade::Faded::Twice(own, fade) if clip.adjustment => {
                let rate = place.sequence.frame_rate;
                let both = stream::product(&own, &fade, place.span, rate, &mut self.frames);
                transform.push(shown_at(both));
            }
            fade::Faded::Twice(own, fade) => {
                transform.push(shown_at(own));
                layer.properties.children = grouped(transform, effects, masks);
                layer = self.wrapped(layer, place.size, place);
                layer.blend_mode = blend;
                layer.switches.enabled = clip.enabled;
                let mut outer = centred(place.size);
                outer.push(shown_at(fade));
                layer.properties.children = grouped(outer, Vec::new(), Vec::new());
                self.voice(&mut layer, voice, place);
                return layer;
            }
        }
        layer.blend_mode = blend;
        layer.switches.enabled = clip.enabled;
        layer.switches.adjustment = clip.adjustment;
        layer.properties.children = grouped(transform, effects, masks);
        self.voice(&mut layer, voice, place);
        layer
    }

    /// Sets how loud `layer`, of the clip of picture at `place`, plays the
    /// clip of its sound, if it does.
    fn voice(&mut self, layer: &mut Layer, sound: Option<&'p Clip>, place: &Place<'p>) {
        if let Some(sound) = sound {
            let at = format!("{}/{}", place.sequence.name, sound.name);
            self.volume(
                layer,
                &Place {
                    clip: sound,
                    at,
                    ..*place
                },
            );
        }
    }

    /// `layer` in a composition of its own, of `size` px, and a layer that
    /// shows that one over the same time.
    fn wrapped(&mut self, layer: Layer, size: [f64; 2], place: &Place<'_>) -> Layer {
        let sides = self.size(size.map(|side| side.round() as u32), &place.at);
        let name = layer.name.clone();
        let sound = layer.switches.audio;
        let composition = Composition {
            layers: vec![layer],
            ..Composition::new(sides, place.sequence.frame_rate, place.span.end)
        };
        let item = self.item(&name, ItemKind::Composition(composition));
        let mut outer = Layer::new(self.numbers.next(), name, LayerKind::Av, place.span);
        outer.start_time = 0.0;
        outer.source = Some(item);
        outer.switches.audio = sound;
        outer
    }

    /// The transform a clip's motion gives its layer: the middle of its
    /// picture on the middle of the frame when it has none.
    fn motion(&mut self, place: &Place<'p>, content: &Content, clock: Clock) -> Vec<Child> {
        let clip = place.clip;
        let fit = match clip.fitted {
            true => (place.size[0] / content.size[0]).min(place.size[1] / content.size[1]),
            false => 1.0,
        };
        let Some(motion) = applied(clip, MOTION) else {
            let mut transform = vec![
                property("ADBE Anchor Point", Value::Vector3([0.5, 0.5, 0.0])),
                property(
                    "ADBE Position",
                    Value::Vector3([place.size[0] / 2.0, place.size[1] / 2.0, 0.0]),
                ),
            ];
            if fit != 1.0 {
                transform.push(property("ADBE Scale", Value::Vector3([fit, fit, 1.0])));
            }
            return transform;
        };
        let frame = Frame {
            space: place.size,
            anchor: Anchor::Fraction(content.size),
            rate: place.sequence.frame_rate,
            fit,
        };
        let on = motion
            .param(7)
            .is_some_and(|param| !matches!(param.value, Param::Still(Stored::Number(0.0))));
        if on {
            self.note(&place.at, "a filter against flicker (drawn without it)");
        }
        self.placed(motion, &PLACED, &frame, clock, &place.at)
    }

    /// `component` as the layer's effects, its parameters by their numbers,
    /// points in fractions of `space` px.
    fn effects(
        &mut self,
        component: &Component,
        space: [f64; 2],
        clock: Clock,
        at: &str,
    ) -> Vec<Child> {
        let at = format!("{at}/{}", component.match_name);
        if component.enabled && !component.masks.is_empty() {
            self.note(&at, "a mask on an effect (the effect applies everywhere)");
        }
        match component.match_name.as_str() {
            cut::CROP => self.crop(component, clock, &at),
            _ => vec![Child::Group(self.effect(component, space, clock))],
        }
    }

    /// `component` as the effect of the same match name, its parameters by
    /// their numbers, points in fractions of `space` px.
    fn effect(&mut self, component: &Component, space: [f64; 2], clock: Clock) -> Group {
        let match_name = ALIASES
            .iter()
            .find(|(older, _)| *older == component.match_name)
            .map_or(component.match_name.as_str(), |(_, name)| name);
        let mut children = Vec::new();
        for param in &component.params {
            let name = format!("{match_name}-{:04}", param.id);
            if let Some(Stored::Point(_)) = param.value.first() {
                self.point(match_name, &name);
            }
            children.push(Child::Property(Property {
                name: param.name.clone(),
                ..Property::new(name, stream::effect(&param.value, space, clock))
            }));
        }
        Group {
            name: component.name.clone(),
            enabled: component.enabled,
            ..Group::new(match_name, children)
        }
    }

    /// Records that the parameter `name` of the effect `match_name` is a
    /// point.
    fn point(&mut self, match_name: &str, name: &str) {
        let definition = self
            .effects
            .entry(match_name.to_owned())
            .or_insert_with(|| EffectDefinition {
                name: match_name.to_owned(),
                parameters: Vec::new(),
            });
        if definition.parameter(name).is_none() {
            definition.parameters.push(Parameter {
                match_name: name.to_owned(),
                name: name.to_owned(),
                invisible: false,
                animatable: true,
                control: Control::Point {
                    default: vec![0.5; 2],
                },
            });
        }
    }

    /// Gives each layer in `mattes` its matte: the picture of the track it
    /// names, over the same time, which is not drawn itself.
    fn track_mattes(
        &mut self,
        sequence: &Sequence,
        tracks: &mut [Vec<Layer>],
        mattes: Vec<Matted>,
        whole: &Composition,
    ) {
        let mut consumed: HashSet<u32> = HashSet::new();
        for matted in mattes {
            let Span { start, end } = matted.span;
            let other = sequence
                .video
                .iter()
                .position(|track| track.id.is_some() && track.id == matted.track);
            let mut picture: Vec<Layer> = other
                .and_then(|other| tracks.get(other))
                .into_iter()
                .flatten()
                .filter(|layer| {
                    layer.in_point < end && layer.out_point > start && layer.switches.enabled
                })
                .cloned()
                .collect();
            if picture.is_empty() {
                self.note(
                    &matted.at,
                    "a matte track with no picture there (drawn uncut)",
                );
                continue;
            }
            // Each cut has a copy of its matte's layers.
            let Some(left) = self.copies.checked_sub(picture.len()) else {
                self.note(
                    &matted.at,
                    "more track mattes than any film has (drawn uncut)",
                );
                continue;
            };
            self.copies = left;
            for layer in &mut picture {
                consumed.insert(layer.id);
                layer.id = self.numbers.next();
                layer.switches.audio = false;
            }
            let frame = [whole.width, whole.height].map(f64::from);
            let item = self.item(
                &matted.name,
                ItemKind::Composition(Composition {
                    layers: picture,
                    ..whole.clone()
                }),
            );
            let mut layer = Layer::new(
                self.numbers.next(),
                &matted.name,
                LayerKind::Av,
                matted.span,
            );
            layer.start_time = 0.0;
            layer.source = Some(item);
            layer.switches.enabled = false;
            layer.switches.audio = false;
            // The frame of the matte lies over that of what it cuts.
            let mut transform = centred(matted.size);
            if matted.size != frame {
                let [x, y] = [0, 1].map(|i| matted.size[i] / frame[i]);
                transform.push(property("ADBE Scale", Value::Vector3([x, y, 1.0])));
            }
            layer.properties.children = grouped(transform, Vec::new(), Vec::new());
            let layers = match matted.item {
                Some(item) => self.items.iter_mut().find_map(|made| match &mut made.kind {
                    ItemKind::Composition(composition) if made.id == item => {
                        Some(&mut composition.layers)
                    }
                    _ => None,
                }),
                None => tracks
                    .iter_mut()
                    .find(|layers| layers.iter().any(|layer| layer.id == matted.layer)),
            };
            let Some(layers) = layers else {
                continue;
            };
            if let Some(cut) = layers.iter_mut().find(|layer| layer.id == matted.layer) {
                cut.matte_layer = Some(layer.id);
                cut.track_matte = matted.kind;
            }
            layers.push(layer);
        }
        // A matte is no picture of its own.
        for layer in tracks.iter_mut().flatten() {
            layer.switches.enabled &= !consumed.contains(&layer.id);
        }
    }

    /// What `place`'s clip shows, its item added when it is new.
    fn content(&mut self, place: &Place<'p>) -> Content {
        let nothing = Content {
            item: None,
            size: place.size,
            plays: false,
            graphic: false,
        };
        match &place.clip.source {
            Shown::Missing => nothing,
            Shown::Sequence(id) => {
                let Some(shown) = self.nested(id, place) else {
                    return nothing;
                };
                let sequence = &self.project.sequences[shown];
                let part = place.clip.camera.map_or(Part::Whole, Part::Camera);
                Content {
                    item: Some(self.part(shown, part)),
                    size: usable(sequence.size).map(f64::from),
                    plays: true,
                    graphic: false,
                }
            }
            Shown::Media(id) => {
                let Some(media) = self.project.media.get(id) else {
                    return nothing;
                };
                if matches!(media.kind, MediaKind::Graphic) {
                    return self.graphic(place, media);
                }
                Content {
                    item: Some(self.footage(id, false, place)),
                    size: match media.size {
                        [0, _] | [_, 0] => place.size,
                        size => size.map(f64::from),
                    },
                    plays: media.duration > 0.0,
                    graphic: false,
                }
            }
        }
    }

    /// The index of the sequence `id`, which the clip at `place` shows or
    /// plays, unless there is none it can.
    fn nested(&mut self, id: &str, place: &Place<'p>) -> Option<usize> {
        let Some(shown) = self.project.sequences.iter().position(|s| s.id == *id) else {
            self.note(
                &place.at,
                "a sequence the file does not hold (drawn as nothing)",
            );
            return None;
        };
        if self.looping.contains(&(place.index, shown)) {
            self.note(
                &place.at,
                "a sequence that shows itself (drawn as nothing here)",
            );
            return None;
        }
        Some(shown)
    }

    /// The item of the `part` of the sequence `index`, made later when it is
    /// new.
    fn part(&mut self, index: usize, part: Part) -> u32 {
        if part == Part::Whole {
            return self.compositions[self.project.sequences[index].id.as_str()];
        }
        if let Some(item) = self.parts.get(&(index, part)) {
            return *item;
        }
        let item = self.numbers.next();
        self.parts.insert((index, part), item);
        self.open.push((index, part, item));
        item
    }

    /// The footage item of the media `id`, or of its sound.
    fn footage(&mut self, id: &'p str, sound: bool, place: &Place<'_>) -> u32 {
        let media = &self.project.media[id];
        if let MediaKind::Generated { code } = &media.kind {
            self.note(
                &place.at,
                format!("a picture its editing tool makes, `{code}` (drawn as nothing)"),
            );
        }
        let size = match media.size {
            _ if sound => [0; 2],
            // A matte fills the frame it is shown in.
            [0, _] | [_, 0] if !matches!(media.kind, MediaKind::File { .. }) => {
                place.size.map(|side| side as u32)
            }
            size => size,
        };
        if let Some(item) = self.footage.get(&(id, size)) {
            return *item;
        }
        let footage = Footage {
            width: size[0],
            height: size[1],
            pixel_aspect: media.pixel_aspect,
            frame_rate: media.frame_rate,
            duration: media.duration,
            source: match &media.kind {
                MediaKind::File { path } if path.is_empty() => Source::File { path: None },
                MediaKind::File { path } => Source::File {
                    path: Some(path.clone()),
                },
                MediaKind::Matte { color } => Source::Solid { color: *color },
                MediaKind::Generated { .. } | MediaKind::Graphic => Source::Placeholder,
            },
        };
        let item = self.item(&media.name, ItemKind::Footage(footage));
        self.footage.insert((id, size), item);
        item
    }

    /// Sets when `layer`'s own time starts and how fast it runs, so it shows
    /// of its source what `clip` does; the property that remaps its time
    /// where its speed varies.
    fn timing(&mut self, layer: &mut Layer, clip: &Clip) -> Option<Child> {
        if let Some(second) = clip.hold {
            let key = |time: f64| Keyframe {
                out_interpolation: Interpolation::Hold,
                ..stream::straight(time, Value::Number(second))
            };
            return Some(Child::Property(Property::new(
                "ADBE Time Remapping",
                Stream::Animated(vec![key(clip.start), key(clip.end)]),
            )));
        }
        if remapped(clip) {
            return Some(remap(clip));
        }
        match clip.reversed {
            false => {
                layer.stretch = 1.0 / clip.speed;
                layer.start_time = clip.start - clip.in_point / clip.speed;
            }
            true => {
                // Its in point counts back from the end of its source.
                let from = match clip.source_duration > 0.0 {
                    true => clip.source_duration - clip.in_point,
                    false => clip.out_point,
                };
                layer.stretch = -1.0 / clip.speed;
                layer.start_time = clip.start + from / clip.speed;
            }
        }
        None
    }

    /// Sets how loud `layer` plays the sound of the clip at `place`, and
    /// notes what else changes that.
    fn volume(&mut self, layer: &mut Layer, place: &Place<'_>) {
        let clip = place.clip;
        let clock = Clock {
            start: clip.start,
            in_point: clip.in_point,
            speed: clip.speed,
            backwards: clip.reversed,
        };
        let older = clip.components.iter().any(|component| {
            component.match_name.starts_with(VOLUME)
                && component.param(0).and_then(|param| param.name.as_deref()) == Some(OLDER)
        });
        let unity = if older { OLDER_UNITY } else { UNITY };
        for component in clip.components.iter().filter(|component| component.enabled) {
            let name = component.match_name.as_str();
            let at = format!("{}/{name}", place.at);
            if name.starts_with(CHANNELS) {
                let even =
                    |value: &Stored| matches!(value, Stored::Number(n) if (n - unity).abs() < 1e-6);
                let levels = component.params.iter().skip(1);
                if levels
                    .into_iter()
                    .any(|param| !matches!(&param.value, Param::Still(value) if even(value)))
                {
                    self.note(&at, "channels at levels of their own (played alike)");
                }
                continue;
            }
            if !name.starts_with(VOLUME) {
                self.note(&at, "an effect on a sound (played without it)");
                continue;
            }
            if let Some(Param::Still(Stored::Number(mute))) =
                component.param(0).map(|param| &param.value)
                && *mute != 0.0
            {
                layer.switches.audio = false;
            }
            let Some(level) = component
                .param(1)
                .and_then(|param| stream::numbers(&param.value, 1.0 / unity, clock))
            else {
                continue;
            };
            if level == Stream::Static(Value::Number(1.0)) {
                continue;
            }
            let levels = Property::new("ADBE Audio Levels", stream::decibels(level));
            layer.properties.children.push(Child::Group(Group::new(
                "ADBE Audio Group",
                vec![levels.into()],
            )));
        }
    }

    /// The layer a clip of sound becomes, or `None` where the layer of its
    /// picture plays it, or nothing can.
    fn sound(&mut self, place: &Place<'p>) -> Option<Layer> {
        let clip = place.clip;
        let source = match &clip.source {
            Shown::Media(id) if self.project.media.contains_key(id) => {
                self.footage(id, true, place)
            }
            Shown::Sequence(_) if self.voiced.contains(&std::ptr::from_ref(clip)) => return None,
            Shown::Sequence(id) => {
                let shown = self.nested(id, place)?;
                self.part(shown, Part::Sound)
            }
            Shown::Media(_) | Shown::Missing => return None,
        };
        let mut layer = Layer::new(self.numbers.next(), &clip.name, LayerKind::Av, place.span);
        layer.source = Some(source);
        layer.switches.enabled = clip.enabled;
        layer.switches.audio = clip.enabled;
        if let Some(remap) = self.timing(&mut layer, clip) {
            layer.properties.children.push(remap);
        }
        self.volume(&mut layer, place);
        Some(layer)
    }

    /// The transform properties `component` gives by `ids`.
    fn placed(
        &mut self,
        component: &Component,
        ids: &Placing,
        frame: &Frame,
        clock: Clock,
        at: &str,
    ) -> Vec<Child> {
        let value = |id: u32| component.param(id).map(|param| &param.value);
        let mut properties = Vec::new();
        let mut put = |name: &str, stream: Option<Stream>| {
            properties.extend(stream.map(|stream| Child::Property(Property::new(name, stream))));
        };
        let anchor = value(ids.anchor).and_then(|anchor| match frame.anchor {
            // A layer with a source keeps its anchor in fractions of it.
            Anchor::Fraction(size) => {
                let mean = f64::midpoint(size[0], size[1]);
                stream::points(anchor, size, [1.0, 1.0], mean, clock, 3)
            }
            Anchor::Px => stream::points(anchor, frame.space, frame.space, 1.0, clock, 3),
        });
        put("ADBE Anchor Point", anchor);
        let position = value(ids.position)
            .and_then(|position| stream::points(position, frame.space, frame.space, 1.0, clock, 3));
        put("ADBE Position", position);
        let uniform = match value(ids.uniform) {
            Some(Param::Still(Stored::Switch(on))) => *on,
            Some(Param::Keyed(_)) => {
                self.note(
                    at,
                    "a uniform scale switched on and off over time (its width scales by itself)",
                );
                false
            }
            _ => true,
        };
        if let Some(height) = value(ids.scale) {
            let width = match uniform {
                true => height,
                false => value(ids.width).unwrap_or(height),
            };
            put(
                "ADBE Scale",
                stream::scale(
                    width,
                    height,
                    PERCENT * frame.fit,
                    clock,
                    frame.rate,
                    &mut self.frames,
                ),
            );
        }
        let rotation = value(ids.rotation).and_then(|turn| stream::numbers(turn, 1.0, clock));
        put("ADBE Rotate Z", rotation);
        if self.frames == 0 {
            self.note(
                at,
                "a width and a height keyed apart for longer than any film (keyed coarsely)",
            );
        }
        properties
    }
}

/// The blend mode an opacity component sets: its menu's, or the one older
/// versions kept, in an order of its own. The code of one no menu has.
fn blend(opacity: &Component) -> Result<BlendMode, i64> {
    let choice = |id: u32| match opacity.param(id).and_then(|param| param.value.first()) {
        Some(Stored::Choice(choice)) => Some(*choice),
        Some(Stored::Number(n)) => Some(n.round() as i64),
        _ => None,
    };
    let (table, code): (&[(i64, BlendMode)], i64) = match (choice(3), choice(2)) {
        (Some(code), _) => (&BLENDS, code),
        (None, Some(code)) => (&OLDER_BLENDS, code),
        (None, None) => return Ok(BlendMode::Normal),
    };
    table
        .iter()
        .find(|(listed, _)| *listed == code)
        .map(|(_, mode)| *mode)
        .ok_or(code)
}

impl Part {
    /// Whether the video track of the index `track` is part of it.
    fn shows(self, track: usize) -> bool {
        match self {
            Part::Whole => true,
            Part::Camera(camera) => camera == track,
            Part::Sound => false,
        }
    }
}

/// For each clip of picture the `part` of `sequence` draws, the clip with
/// the sound of the sequence it shows, where it plays the same of it over
/// the same time: one layer can be both.
fn voices<'p>(sequence: &'p Sequence, part: Part) -> HashMap<*const Clip, &'p Clip> {
    let place = |clip: &'p Clip| match &clip.source {
        Shown::Sequence(id) => Some((id.as_str(), clip.start.to_bits())),
        Shown::Media(_) | Shown::Missing => None,
    };
    let mut heard: HashMap<(&str, u64), Vec<&'p Clip>> = HashMap::new();
    let tracks = sequence.audio.iter().filter(|track| !track.muted);
    for clip in tracks
        .flat_map(|track| &track.clips)
        .filter(|clip| clip.enabled)
    {
        if let Some(place) = place(clip) {
            heard.entry(place).or_default().push(clip);
        }
    }
    let mut voices = HashMap::new();
    for (number, track) in sequence.video.iter().enumerate() {
        if track.muted || !part.shows(number) {
            continue;
        }
        // A picture that is off plays nothing.
        for clip in track.clips.iter().filter(|clip| clip.enabled) {
            let sounds = place(clip).and_then(|place| heard.get_mut(&place));
            // The last put in is the likeliest, and the only one looked at,
            // so no file can make the search long.
            if let Some(sound) =
                sounds.and_then(|sounds| sounds.pop_if(|sound| as_one(clip, sound)))
            {
                voices.insert(std::ptr::from_ref(clip), sound);
            }
        }
    }
    voices
}

/// Whether two clips play the same of their source over the same time.
fn as_one(a: &Clip, b: &Clip) -> bool {
    a.start == b.start
        && a.end == b.end
        && a.in_point == b.in_point
        && a.speed == b.speed
        && a.reversed == b.reversed
        && a.hold == b.hold
        && a.remap == b.remap
}

impl<'p> Place<'p> {
    /// Where `clip` is in `sequence`, the project's `index`th, whose frame is
    /// `size` px.
    fn of(
        index: usize,
        sequence: &'p Sequence,
        clip: &'p Clip,
        size: [f64; 2],
        fades: Fades,
    ) -> Place<'p> {
        Place {
            index,
            sequence,
            clip,
            size,
            span: fades.span(clip),
            fades,
            at: format!("{}/{}", sequence.name, clip.name),
        }
    }

    /// When its clip shows without its transitions.
    fn cut(&self) -> Span {
        Span {
            start: self.clip.start,
            end: self.clip.end,
        }
    }
}

/// Whether the speed of `clip` varies, so its layer's time is remapped.
fn remapped(clip: &Clip) -> bool {
    clip.remap.len() > 1
}

/// The property that shows of a clip's source what its varying speed does.
/// Between where the speed starts and is done changing, the source moves on
/// smoothly from the one speed to the other.
fn remap(clip: &Clip) -> Child {
    let keys = &clip.remap;
    let at = |time: f64| clip.start + (time - clip.in_point) / clip.speed;
    // How fast the source runs from the key at `i`, a second of the layer's.
    let pace = |i: usize| {
        let (from, to) = (keys.get(i)?, keys.get(i + 1)?);
        Some((to.source - from.source) / (at(to.time) - at(from.time)))
    };
    let made = keys
        .iter()
        .enumerate()
        .map(|(i, key)| {
            let mut made = stream::straight(at(key.time), Value::Number(key.source));
            let ease = |pace: Option<f64>| Ease {
                speed: pace.filter(|pace| pace.is_finite()).unwrap_or(0.0),
                influence: 1.0 / 3.0,
            };
            match key.ramp {
                Ramp::Start => {
                    made.out_interpolation = Interpolation::Bezier;
                    made.out_ease = vec![ease(i.checked_sub(1).and_then(pace).or(pace(i)))];
                }
                Ramp::End => {
                    made.in_interpolation = Interpolation::Bezier;
                    made.in_ease = vec![ease(pace(i).or(i.checked_sub(1).and_then(pace)))];
                }
                Ramp::None => {}
            }
            made
        })
        .collect();
    Child::Property(Property::new("ADBE Time Remapping", Stream::Animated(made)))
}

/// The parameters of a component that place what it moves, by number.
struct Placing {
    position: u32,
    /// The scale, or its height where the width scales by itself.
    scale: u32,
    width: u32,
    /// Whether the width scales with the height.
    uniform: u32,
    rotation: u32,
    anchor: u32,
}

/// A clip's motion.
const PLACED: Placing = Placing {
    position: 1,
    scale: 2,
    width: 3,
    uniform: 4,
    rotation: 5,
    anchor: 6,
};

/// The space a component places something in.
struct Frame {
    /// The size its positions are fractions of, in px.
    space: [f64; 2],
    anchor: Anchor,
    /// The frame rate of the composition, for what is keyed at every frame.
    rate: f64,
    /// What its scale is multiplied by.
    fit: f64,
}

/// The unit the layered model keeps an anchor point in.
enum Anchor {
    /// Fractions of the layer's source, of this size in px.
    Fraction([f64; 2]),
    /// Px, on a layer without a source.
    Px,
}

/// The blend modes in the order of the menu, its dividers counted.
const BLENDS: [(i64, BlendMode); 27] = [
    (0, BlendMode::Normal),
    (1, BlendMode::Dissolve),
    (3, BlendMode::Darken),
    (4, BlendMode::Multiply),
    (5, BlendMode::ColorBurn),
    (6, BlendMode::LinearBurn),
    (7, BlendMode::DarkerColor),
    (9, BlendMode::Lighten),
    (10, BlendMode::Screen),
    (11, BlendMode::ColorDodge),
    (12, BlendMode::LinearDodge),
    (13, BlendMode::LighterColor),
    (15, BlendMode::Overlay),
    (16, BlendMode::SoftLight),
    (17, BlendMode::HardLight),
    (18, BlendMode::VividLight),
    (19, BlendMode::LinearLight),
    (20, BlendMode::PinLight),
    (21, BlendMode::HardMix),
    (23, BlendMode::Difference),
    (24, BlendMode::Exclusion),
    (25, BlendMode::Subtract),
    (26, BlendMode::Divide),
    (28, BlendMode::Hue),
    (29, BlendMode::Saturation),
    (30, BlendMode::Color),
    (31, BlendMode::Luminosity),
];

/// The blend modes as older versions number them: by their English names,
/// with the two that came later at the end.
const OLDER_BLENDS: [(i64, BlendMode); 27] = [
    (0, BlendMode::Color),
    (1, BlendMode::ColorBurn),
    (2, BlendMode::ColorDodge),
    (3, BlendMode::Darken),
    (4, BlendMode::DarkerColor),
    (5, BlendMode::Difference),
    (6, BlendMode::Dissolve),
    (7, BlendMode::Exclusion),
    (8, BlendMode::HardLight),
    (9, BlendMode::HardMix),
    (10, BlendMode::Hue),
    (11, BlendMode::Lighten),
    (12, BlendMode::LighterColor),
    (13, BlendMode::LinearBurn),
    (14, BlendMode::LinearDodge),
    (15, BlendMode::LinearLight),
    (16, BlendMode::Luminosity),
    (17, BlendMode::Multiply),
    (18, BlendMode::Normal),
    (19, BlendMode::Overlay),
    (20, BlendMode::PinLight),
    (21, BlendMode::Saturation),
    (22, BlendMode::Screen),
    (23, BlendMode::SoftLight),
    (24, BlendMode::VividLight),
    (25, BlendMode::Subtract),
    (26, BlendMode::Divide),
];

/// Whether `component` places its clip rather than changing its picture.
fn is_placing(component: &Component) -> bool {
    matches!(component.match_name.as_str(), MOTION | OPACITY)
}

/// The component `match_name` of `clip`, when it applies.
fn applied<'c>(clip: &'c Clip, match_name: &str) -> Option<&'c Component> {
    clip.components
        .iter()
        .find(|component| component.match_name == match_name && component.enabled)
}

/// The property `name` with one value.
fn property(name: &str, value: Value) -> Child {
    Child::Property(Property::new(name, Stream::Static(value)))
}

/// The property that shows a layer as far as `opacity`.
fn shown_at(opacity: Stream) -> Child {
    Child::Property(Property::new("ADBE Opacity", opacity))
}

/// The transform of a layer of `size` px in a composition as large.
fn centred(size: [f64; 2]) -> Vec<Child> {
    vec![
        property("ADBE Anchor Point", Value::Vector3([0.5, 0.5, 0.0])),
        property(
            "ADBE Position",
            Value::Vector3([size[0] / 2.0, size[1] / 2.0, 0.0]),
        ),
    ]
}

/// `layer`, of `size` px, as the track matte `component` cuts it.
fn matted(component: &Component, layer: &Layer, size: [f64; 2], place: &Place<'_>) -> Matted {
    let whole = |id: u32| match component.param(id).map(|param| &param.value) {
        Some(Param::Still(Stored::Number(n))) => Some(n.round() as i64),
        Some(Param::Still(Stored::Choice(choice))) => Some(*choice),
        Some(Param::Still(Stored::Switch(on))) => Some(i64::from(*on)),
        _ => None,
    };
    Matted {
        item: None,
        layer: layer.id,
        size,
        span: place.span,
        track: whole(1).and_then(|id| u32::try_from(id).ok()),
        kind: match (whole(2) == Some(1), whole(3) == Some(1)) {
            (false, false) => TrackMatte::Alpha,
            (false, true) => TrackMatte::AlphaInverted,
            (true, false) => TrackMatte::Luma,
            (true, true) => TrackMatte::LumaInverted,
        },
        name: format!("{} matte", layer.name),
        at: format!("{}/{TRACK_MATTE}", place.at),
    }
}

/// The groups of a layer from its transform, its effects and its masks,
/// those that hold something. A property among the effects is the layer's
/// own.
fn grouped(transform: Vec<Child>, effects: Vec<Child>, masks: Vec<Child>) -> Vec<Child> {
    let (own, effects): (Vec<Child>, Vec<Child>) = effects
        .into_iter()
        .partition(|child| matches!(child, Child::Property(_)));
    let groups = [
        (groups::MASKS, masks),
        (groups::EFFECTS, effects),
        (groups::TRANSFORM, transform),
    ]
    .into_iter()
    .filter(|(_, children)| !children.is_empty())
    .map(|(name, children)| Child::Group(Group::new(name, children)));
    own.into_iter().chain(groups).collect()
}

/// `size`, or the fallback where a frame cannot have it.
fn usable(size: [u32; 2]) -> [u32; 2] {
    match size
        .iter()
        .all(|side| (1..=u32::from(u16::MAX)).contains(side))
    {
        true => size,
        false => FALLBACK_SIZE,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/prproj/layers.rs"]
mod tests;
