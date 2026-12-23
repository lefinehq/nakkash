//! From an `.fcpxml` [`Project`](super::Project) to the layered project
//! every format maps through ([D357]): a sequence becomes a composition, a
//! clip a layer over the time it plays, wherever in the spines and lanes it
//! hangs.
//!
//! - **Stacking.** The lanes of a sequence lie over one another whichever
//!   clip each hangs on: what is in the first lane covers the whole spine,
//!   and a lane of a clip in a lane lies within that one.
//! - **Clocks.** A clip's keys, and what hangs on it, are on its own clock;
//!   [`flow`] follows that one into the clock of its source.
//! - **Pictures and sounds** are layers apart ([`picture`], [`sound`]),
//!   since one may last longer than the other, except that the layer of a
//!   nested sequence plays its sound where the two go together.
//! - **What it cannot carry over** goes into the notes the report opens
//!   with, with where. What the file leaves open, and is drawn by a choice
//!   of ours, is noted once in each sequence.
//!
//! [D357]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D357-a-fcpxml-imports-as-its-timelines.md

use std::collections::{BTreeMap, HashMap, HashSet};

use super::model::{Angle, Clip, Content, Filter, Project, Sequence, SequenceKind, Spine};
use crate::format::Note;
use crate::layered::Numbers;
use crate::model::{
    CompMarker, Composition, EffectDefinition, Item, ItemKind, Layer, Marker, Span,
};
use crate::timeline::{self, MOST_FRAMES};

mod flow;
mod join;
mod picture;
mod place;
mod rectangle;
mod sound;
mod stream;
mod title;

use flow::Flow;
use join::Joins;

/// The rate of a sequence whose own the file does not state.
const FALLBACK_RATE: f64 = 30.0;

/// Times closer than this are one: less than a frame of any rate.
const NEAR: f64 = 1e-3;

/// `project` as a layered project, and what it cannot carry over.
pub(super) fn layered(project: &Project) -> (crate::model::Project, Vec<Note>) {
    let index: HashMap<&str, usize> = project
        .sequences
        .iter()
        .enumerate()
        .map(|(i, sequence)| (sequence.id.as_str(), i))
        .collect();
    let mut lowering = Lowering {
        project,
        looping: timeline::loops(&shown(project, &index)),
        index,
        numbers: Numbers::default(),
        parts: HashMap::new(),
        open: Vec::new(),
        footage: HashMap::new(),
        items: Vec::new(),
        effects: BTreeMap::new(),
        within: None,
        frames: MOST_FRAMES,
        notes: Vec::new(),
        said: HashSet::new(),
    };
    // A compound clip no project shows is in the library, not in a film. In
    // a file without a project it is all there is.
    let films = |sequence: &&Sequence| sequence.kind == SequenceKind::Project;
    let any = project.sequences.iter().any(|sequence| films(&sequence));
    for (i, sequence) in project.sequences.iter().enumerate() {
        if films(&sequence) || !any {
            lowering.part(i, Part::Whole(0));
        }
    }
    while let Some((index, part, item)) = lowering.open.pop() {
        lowering.sequence(index, part, item);
    }
    lowering.problems();
    let mut items = lowering.items;
    items.sort_by_key(|item| item.id);
    let mut layered = crate::model::Project::of(items);
    layered.skipped.clone_from(&project.skipped);
    layered.effects = lowering.effects;
    (layered, lowering.notes)
}

/// For each sequence, those its clips show, at any depth.
fn shown(project: &Project, index: &HashMap<&str, usize>) -> Vec<Vec<usize>> {
    project
        .sequences
        .iter()
        .map(|sequence| {
            let mut found = Vec::new();
            let spines = sequence.angles.iter().map(|angle| &angle.spine);
            let mut open: Vec<&Clip> = spines.flat_map(|spine| &spine.clips).collect();
            while let Some(clip) = open.pop() {
                match &clip.content {
                    Content::Compound { id } | Content::Multicam { id, .. } => {
                        found.extend(index.get(id.as_str()));
                    }
                    Content::Joined { clips } => open.extend(clips),
                    Content::Storyline { spine } => open.extend(&spine.clips),
                    _ => {}
                }
                open.extend(&clip.connected);
            }
            found.sort_unstable();
            found.dedup();
            found
        })
        .collect()
}

/// The making of a layered project.
struct Lowering<'p> {
    project: &'p Project,
    /// Where each sequence is in the project, by its id.
    index: HashMap<&'p str, usize>,
    /// The links between sequences that close a loop.
    looping: HashSet<(usize, usize)>,
    numbers: Numbers,
    /// The item each part of a sequence becomes.
    parts: HashMap<(usize, Part), u32>,
    /// Those of them not made yet, with their items.
    open: Vec<(usize, Part, u32)>,
    /// The item each source became, by its id and its size there: none for
    /// its sound.
    footage: HashMap<(&'p str, [u32; 2]), u32>,
    items: Vec<Item>,
    /// Which parameters of the effects met are points.
    effects: BTreeMap<String, EffectDefinition>,
    /// The item of the composition being made, which notes are tied to.
    within: Option<u32>,
    /// How many frames may still be keyed one by one.
    frames: usize,
    notes: Vec<Note>,
    /// What was noted of a whole composition, so it is said once.
    said: HashSet<(Option<u32>, String)>,
}

/// How much of a sequence a composition holds, by the angle it is of: the
/// only one, of any but a multicam clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    /// Its pictures and sounds.
    Whole(usize),
    /// Its sounds alone.
    Sound(usize),
}

/// The composition being made.
struct Stage<'p> {
    /// The index of its sequence in the project.
    index: usize,
    /// The name of that sequence, as places in the report start.
    name: &'p str,
    /// The size of its frame, in px.
    size: [f64; 2],
    rate: f64,
    /// Its pictures are left out.
    deaf: bool,
    /// Its layers so far, each with the lanes it lies in.
    layers: Vec<(Vec<i32>, Layer)>,
    markers: Vec<CompMarker>,
    /// How many captions it has.
    captions: usize,
}

/// A clip where it plays.
struct Place<'p> {
    clip: &'p Clip,
    /// When it plays, in the composition's seconds.
    span: Span,
    /// What its own clock shows when it begins.
    start: f64,
    /// How it comes in and goes out by the transitions beside it.
    joins: Joins,
    /// Where it is, for the report.
    at: String,
    /// The lanes it lies in, the outermost first.
    lanes: Vec<i32>,
}

impl<'p> Lowering<'p> {
    /// Notes `what` at `at`, in the composition being made.
    fn note(&mut self, at: &str, what: impl Into<String>) {
        self.notes.push(Note {
            item: self.within,
            at: at.to_owned(),
            what: what.into(),
        });
    }

    /// Notes `what` of the whole composition being made, once.
    fn note_once(&mut self, stage: &Stage<'_>, what: impl Into<String>) {
        let what = what.into();
        if self.said.insert((self.within, what.clone())) {
            self.note(stage.name, what);
        }
    }

    /// The problems of the reader, each tied to the composition of the
    /// sequence it is in, before the notes of the making.
    fn problems(&mut self) {
        let mut items: HashMap<&str, u32> = HashMap::new();
        for ((index, _), item) in &self.parts {
            let id = self.project.sequences[*index].id.as_str();
            let first = items.entry(id).or_insert(*item);
            *first = (*first).min(*item);
        }
        let read = self
            .project
            .problems
            .iter()
            .filter_map(|problem| {
                Some(Note {
                    item: match &problem.sequence {
                        // One no scene can draw has nothing to report.
                        Some(id) => Some(*items.get(id.as_str())?),
                        None => None,
                    },
                    at: problem.at.clone(),
                    what: problem.what.clone(),
                })
            })
            .collect::<Vec<_>>();
        self.notes.splice(0..0, read);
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

    /// The item of the `part` of the sequence `index`, made later when it is
    /// new.
    fn part(&mut self, index: usize, part: Part) -> u32 {
        if let Some(item) = self.parts.get(&(index, part)) {
            return *item;
        }
        let item = self.numbers.next();
        self.parts.insert((index, part), item);
        self.open.push((index, part, item));
        item
    }

    /// Makes the composition the `part` of the sequence `index` becomes, as
    /// the item `id`.
    fn sequence(&mut self, index: usize, part: Part, id: u32) {
        let sequence = &self.project.sequences[index];
        self.within = Some(id);
        let at = sequence.name.as_str();
        let size = timeline::sides(sequence.size).unwrap_or_else(|| {
            let [width, height] = timeline::FALLBACK_SIZE;
            self.note(
                at,
                format!(
                    "a frame of {}x{} px (drawn at {width}x{height})",
                    sequence.size[0], sequence.size[1]
                ),
            );
            timeline::FALLBACK_SIZE
        });
        if sequence.pixel_aspect != 1.0 {
            self.note(at, "non-square pixels (drawn square)");
        }
        let rate = match sequence.frame_rate > 0.0 {
            true => sequence.frame_rate,
            false => {
                self.note(
                    at,
                    format!("no frame rate (drawn at {FALLBACK_RATE} a second)"),
                );
                FALLBACK_RATE
            }
        };
        let (Part::Whole(angle) | Part::Sound(angle)) = part;
        let mut stage = Stage {
            index,
            name: at,
            size: size.map(f64::from),
            rate,
            deaf: matches!(part, Part::Sound(_)),
            layers: Vec::new(),
            markers: Vec::new(),
            captions: 0,
        };
        let spine = sequence.angles.get(angle).map(|angle| &angle.spine);
        if let Some(spine) = spine {
            self.spine(&mut stage, spine, -sequence.origin(), Vec::new(), at);
        }
        let name = match (part, sequence.angles.len()) {
            (Part::Whole(_), 0 | 1) => at.to_owned(),
            (Part::Whole(angle), _) => format!("{at} {}", sequence.angles[angle].called(angle)),
            (Part::Sound(_), 0 | 1) => format!("{at} sound"),
            (Part::Sound(angle), _) => {
                format!("{at} {} sound", sequence.angles[angle].called(angle))
            }
        };
        let duration = sequence.length().max(1.0 / rate);
        let composition = Composition {
            // So one shown in part alone is not taken for a film.
            part_of: self
                .parts
                .get(&(index, Part::Whole(0)))
                .copied()
                .filter(|whole| *whole != id),
            ..self.composition(stage, size, duration)
        };
        self.push(id, &name, ItemKind::Composition(composition));
    }

    /// The composition of what is on `stage`.
    fn composition(&mut self, stage: Stage<'p>, size: [u16; 2], duration: f64) -> Composition {
        if stage.captions > 0 {
            self.note(
                stage.name,
                format!("captions, {} (left out)", stage.captions),
            );
        }
        let Stage {
            rate,
            mut layers,
            mut markers,
            ..
        } = stage;
        // The later of two in the same lanes lies on top, as the clip that
        // comes in over a dissolve does.
        layers.sort_by(|(a, _), (b, _)| over(a, b));
        markers.sort_by(|a, b| a.time.total_cmp(&b.time));
        Composition {
            layers: layers.into_iter().rev().map(|(_, layer)| layer).collect(),
            markers,
            ..Composition::new(size, rate, duration)
        }
    }

    /// Plays the clips of `spine`, whose clock shows zero at `zero`, on
    /// `stage`, in `lanes`.
    fn spine(
        &mut self,
        stage: &mut Stage<'p>,
        spine: &'p Spine,
        zero: f64,
        lanes: Vec<i32>,
        at: &str,
    ) {
        let (joins, dips) = self.joins(stage, spine, zero, at);
        for (clip, joins) in spine.clips.iter().zip(joins) {
            let begins = zero + clip.offset;
            self.clip(stage, clip, begins, joins, lanes.clone(), at);
        }
        for dip in dips {
            let item = self.item(dip.name(), ItemKind::Footage(dip.footage(stage.size)));
            let layer = dip.layer(self.numbers.next(), item, stage.size);
            stage.layers.push((lanes.clone(), layer));
        }
    }

    /// Plays `clip` from `begins` on, joined to its neighbours by `joins`,
    /// on `stage`, in `lanes`, and what hangs on it.
    fn clip(
        &mut self,
        stage: &mut Stage<'p>,
        clip: &'p Clip,
        begins: f64,
        joins: Joins,
        lanes: Vec<i32>,
        at: &str,
    ) {
        let place = Place {
            clip,
            span: Span {
                start: begins,
                end: begins + clip.duration,
            },
            start: clip.start.unwrap_or_else(|| self.first(clip)),
            joins,
            at: format!("{at}/{}", clip.name),
            lanes,
        };
        match &clip.content {
            Content::Gap | Content::Missing { .. } => {}
            Content::Caption { .. } => stage.captions += 1,
            Content::Storyline { spine } => {
                let first = spine.clips.first().map_or(0.0, |clip| clip.offset);
                let lanes = place.lanes.clone();
                self.spine(stage, spine, begins - first, lanes, &place.at);
            }
            _ => self.play(stage, &place),
        }
        stage.markers.extend(marked(&place, stage.rate));
        for hung in &clip.connected {
            let mut lanes = place.lanes.clone();
            lanes.push(hung.lane);
            let begins = begins + (hung.offset - place.start);
            self.clip(stage, hung, begins, Joins::default(), lanes, at);
        }
    }

    /// Shows and plays the clip at `place`.
    fn play(&mut self, stage: &mut Stage<'p>, place: &Place<'p>) {
        self.left_out(stage, place);
        let flow = self.flow(stage, place);
        let one = self.single(stage, place, &flow);
        let parts = match &one {
            Some(parts) => parts.as_slice(),
            None => &[(place.clip, flow)],
        };
        for (part, _) in parts {
            if let Content::Compound { id } | Content::Multicam { id, .. } = &part.content
                && let Err(why) = self.nested(stage, id)
            {
                self.note(&place.at, why);
                return;
            }
        }
        let mut heard = false;
        if !stage.deaf {
            for (part, flow) in parts.iter().filter(|(part, _)| part.picture) {
                heard |= self.picture(stage, place, part, flow);
            }
        }
        if !heard {
            for (part, flow) in parts.iter().filter(|(part, _)| part.sound) {
                self.sound(stage, place, part, flow);
            }
        }
    }

    /// Notes the effects and settings of the clip at `place` the scene does
    /// not have.
    fn left_out(&mut self, stage: &Stage<'_>, place: &Place<'_>) {
        // Where only sounds play, what a picture loses is said elsewhere.
        let counts = |filter: &&Filter| filter.enabled && (filter.sound || !stage.deaf);
        for filter in place.clip.filters.iter().filter(counts) {
            let kind = if filter.sound {
                "sound effect"
            } else {
                "effect"
            };
            self.note(
                &place.at,
                format!("the {kind} `{}` (left out)", filter.name),
            );
        }
        for setting in &place.clip.settings {
            self.note(&place.at, format!("the setting `{setting}` (left out)"));
        }
    }

    /// What `clip`'s clock shows when it begins and the file does not say:
    /// zero, or the first moment of a file whose clock starts later.
    fn first(&self, clip: &Clip) -> f64 {
        match &clip.content {
            Content::Asset { id } => self.project.assets.get(id).map_or(0.0, |asset| asset.start),
            Content::Compound { id } | Content::Multicam { id, .. } => self
                .index
                .get(id.as_str())
                .map_or(0.0, |index| self.project.sequences[*index].start),
            _ => 0.0,
        }
    }

    /// The clock of what the clip at `place` shows, over the composition's
    /// time.
    fn flow(&mut self, stage: &Stage<'p>, place: &Place<'p>) -> Flow {
        let clip = place.clip;
        let own = Flow::from(place.span.start, place.start);
        // A source of another rate shows a frame of its own for each of the
        // sequence's, or for each two of them where its rate is twice that.
        let rate = clip.conformed.map_or(1.0, |source| {
            let whole = (source / stage.rate).round().max(1.0);
            stage.rate * whole / source
        });
        if clip.retime.is_empty() {
            return match own {
                Flow::Even { at, shows, .. } => Flow::Even { at, shows, rate },
                changing @ Flow::Changing(_) => changing,
            };
        }
        let flow = own.retimed(&clip.retime);
        if matches!(flow, Flow::Changing(_)) && clip.retime.iter().any(|point| point.smooth) {
            self.note_once(
                stage,
                "how one speed eases into the next, which the file does not state (it changes at \
                 once)",
            );
        }
        let first = self.first(clip);
        flow.read(|shows| first + (shows - first) * rate)
    }

    /// The one clip a joined clip at `place` holds, with the sounds that go
    /// with it, each with its clock, where nothing is changed of it: they
    /// play as the clip itself then. `flow` is the clock inside `place`.
    fn single(
        &self,
        stage: &Stage<'p>,
        place: &Place<'p>,
        flow: &Flow,
    ) -> Option<Vec<(&'p Clip, Flow)>> {
        let Content::Joined { clips } = &place.clip.content else {
            return None;
        };
        let [only] = clips.as_slice() else {
            return None;
        };
        let reads = |clip: &Clip, flow: &Flow| {
            let first = clip.start.unwrap_or_else(|| self.first(clip));
            flow.clone().read(|shows| first + (shows - clip.offset))
        };
        let (shows, plays) = (place.shows(), place.plays());
        let span = Span {
            start: shows.start.min(plays.start),
            end: shows.end.max(plays.end),
        };
        // A frame's worth of a file that ends early is no reason to nest it.
        let covers = |clip: &Clip, flow: &Flow| {
            let [from, to] = flow.over(span);
            let frame = 1.0 / stage.rate;
            clip.offset <= from + frame && clip.end() >= to - frame
        };
        let plain = |clip: &Clip| clip.enabled && clip.is_plain();
        let inner = reads(only, flow);
        let sounds = &only.connected;
        let fits = plain(only)
            && covers(only, flow)
            && matches!(
                only.content,
                Content::Asset { .. } | Content::Generator(_) | Content::Compound { .. }
            )
            && sounds.iter().all(|sound| {
                plain(sound)
                    && !sound.picture
                    && sound.connected.is_empty()
                    && matches!(sound.content, Content::Asset { .. })
                    && covers(sound, &inner)
            });
        fits.then(|| {
            let sounds = sounds.iter().map(|sound| (sound, reads(sound, &inner)));
            let sounds: Vec<_> = sounds.collect();
            std::iter::once((only, inner)).chain(sounds).collect()
        })
    }

    /// The composition of the clips joined into the one at `place`, or of
    /// their sounds alone, and what its clock shows at its start.
    fn joined(
        &mut self,
        stage: &Stage<'p>,
        place: &Place<'p>,
        clips: &'p [Clip],
        deaf: bool,
    ) -> (u32, f64) {
        let first = clips.iter().map(|clip| clip.offset);
        let first = first.reduce(f64::min).unwrap_or(0.0);
        let end = clips.iter().map(Clip::end).fold(first, f64::max);
        let mut inner = Stage {
            deaf: deaf || stage.deaf,
            layers: Vec::new(),
            markers: Vec::new(),
            captions: 0,
            ..*stage
        };
        for clip in clips {
            self.clip(
                &mut inner,
                clip,
                clip.offset - first,
                Joins::default(),
                vec![clip.lane],
                &place.at,
            );
        }
        // Its markers are of its own time, which no other names.
        inner.markers.clear();
        let duration = (end - first).max(1.0 / stage.rate);
        let size = timeline::whole(stage.size);
        let composition = self.composition(inner, size, duration);
        let name = match deaf {
            true => format!("{} sound", place.clip.name),
            false => place.clip.name.clone(),
        };
        let item = self.item(&name, ItemKind::Composition(composition));
        (item, first)
    }

    /// The index of the sequence `id`, or why the composition on `stage`
    /// cannot show it.
    fn nested(&self, stage: &Stage<'_>, id: &str) -> Result<usize, &'static str> {
        match self.index.get(id) {
            None => Err("a sequence the file does not hold (drawn as nothing)"),
            Some(&shown) if self.looping.contains(&(stage.index, shown)) => {
                Err("a sequence that shows itself (drawn as nothing here)")
            }
            Some(&shown) => Ok(shown),
        }
    }
}

impl Place<'_> {
    /// When its picture shows: longer than the clip where a transition
    /// needs it.
    fn shows(&self) -> Span {
        self.joins.picture.span(self.span)
    }

    /// When its sound plays.
    fn plays(&self) -> Span {
        match self.clip.heard {
            Some(own) => self.heard(own),
            None => self.joins.sound.span(self.span),
        }
    }

    /// When a part of the clip plays that its own clock has as `[start,
    /// duration]`.
    fn heard(&self, [start, duration]: [f64; 2]) -> Span {
        let begins = self.span.start + (start - self.start);
        Span {
            start: begins,
            end: begins + duration.max(0.0),
        }
    }
}

impl Clip {
    /// Whether it plays its source as it is: nothing places, changes or
    /// retimes it.
    fn is_plain(&self) -> bool {
        self.retime.is_empty()
            && self.conformed.is_none()
            && self.fit == super::Fit::Fit
            && self.transform.is_none()
            && self.crop.is_none()
            && self.corners.is_none()
            && self.blend.is_none()
            && self.volume.is_none()
            && self.heard.is_none()
            && self.filters.is_empty()
            && self.settings.is_empty()
    }
}

impl Angle {
    /// What it is called, being the `index`th.
    fn called(&self, index: usize) -> String {
        match self.name.as_ref().or(self.id.as_ref()) {
            Some(name) => name.clone(),
            None => format!("angle {}", index + 1),
        }
    }
}

impl Sequence {
    /// What the clocks of its spines show at its first frame: its own start,
    /// or less where a spine counts from zero all the same.
    fn origin(&self) -> f64 {
        let firsts = self.angles.iter().filter_map(|angle| {
            let first = angle.spine.clips.first()?;
            Some(first.offset)
        });
        firsts.fold(self.start, f64::min)
    }

    /// How long it lasts: as it says, or until its last clip ends.
    fn length(&self) -> f64 {
        self.duration.unwrap_or_else(|| {
            let clips = self.angles.iter().flat_map(|angle| &angle.spine.clips);
            clips.map(Clip::end).fold(0.0, f64::max) - self.origin()
        })
    }

    /// The seconds since its first frame when a clip that shows it has its
    /// clock at `shows`.
    fn since(&self, shows: f64, starts: f64) -> f64 {
        // A clip that begins before the sequence does counts from zero.
        match starts < self.start - NEAR {
            true => shows,
            false => shows - self.start,
        }
    }
}

/// The markers of the clip at `place` that fall in the time it plays, in the
/// composition's.
fn marked(place: &Place<'_>, rate: f64) -> Vec<CompMarker> {
    let Span { start, end } = place.span;
    place
        .clip
        .markers
        .iter()
        .filter_map(|marker| {
            let time = start + (marker.time - place.start);
            let text = marker.text.clone();
            // One as long as a frame marks a moment.
            let lasts = marker.duration > 1.5 / rate;
            (start - NEAR..end - NEAR)
                .contains(&time)
                .then(|| CompMarker {
                    time: time.max(0.0),
                    marker: Marker {
                        comment: if marker.chapter {
                            String::new()
                        } else {
                            text.clone()
                        },
                        chapter: if marker.chapter { text } else { String::new() },
                        duration: if lasts { marker.duration } else { 0.0 },
                        ..Marker::default()
                    },
                })
        })
        .collect()
}

/// Whether what is in the lanes `a` lies under or over what is in `b`. What
/// hangs in no further lane is in lane 0 of each.
fn over(a: &[i32], b: &[i32]) -> std::cmp::Ordering {
    let lane = |lanes: &[i32], i: usize| lanes.get(i).copied().unwrap_or(0);
    (0..a.len().max(b.len()))
        .map(|i| lane(a, i).cmp(&lane(b, i)))
        .find(|order| order.is_ne())
        .unwrap_or(std::cmp::Ordering::Equal)
}

#[cfg(test)]
#[path = "../../tests/unit/fcpxml/layers.rs"]
mod tests;
