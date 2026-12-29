//! The objects of a file as the layered project every format maps through
//! ([D381]). An object becomes a layer, over the time it shows, and a group
//! a null its objects hang from, so what moves a group moves them. Where
//! something is done to a group as a whole, it is a composition of its own.
//!
//! What has no counterpart is a note with the place of its object, and so is
//! every parameter that differs from its default and that nothing read:
//! nothing is left out in silence.
//!
//! [D381]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D381-a-motn-imports-as-layers-hung-from-its-groups.md

use std::collections::{HashMap, HashSet};

use crate::channel::{Budget, Channel, Clock, Kind as Moves, stream};
use crate::format::Note;
use crate::layered::{Numbers, groups};
use crate::marks::Marks;
use crate::model::{
    Child, Composition, Group, Item, ItemKind, Layer, LayerKind, Project as Kept, Span, Stream,
    Value,
};
use crate::template::Control;
use crate::timeline::whole;

use drive::{Drivers, Key, LAYER, Measured};

use super::LINEAR;
use super::model::{Extra, Kind, Node, Param, Project, Track, find};

mod drive;
mod mask;
mod media;
mod place;
mod shape;
mod slots;
mod text;
mod unseen;

/// The most layers a file may become.
const MAX_LAYERS: usize = 100_000;
/// The most notes kept.
const MAX_NOTES: usize = 10_000;
/// The place that stands for the project itself.
const ROOT: usize = usize::MAX;
/// How long a file lasts that does not say, in frames.
const FRAMES: f64 = 300.0;

/// What a file becomes.
pub(super) struct Lowered {
    pub(super) project: Kept,
    pub(super) notes: Vec<Note>,
    /// What it publishes.
    pub(super) panel: Vec<Control>,
}

/// `file` as a composition of layers, with those of its groups that are
/// compositions of their own.
pub(super) fn lower(file: &Project) -> Lowered {
    let mut lowering = Lowering::new(file);
    lowering.settings();
    let frame = lowering.frame;
    let stage = Stage {
        home: frame.map(|side| side / 2.0),
        parent: None,
        span: lowering.span(),
        on: true,
        deep: false,
        within: ROOT,
        bare: false,
    };
    lowering.stages.insert(ROOT, stage);
    let layers = lowering.stack(&file.nodes, stage);
    let root = lowering.composition("Project", frame, layers);
    if let Some(Item {
        kind: ItemKind::Composition(composition),
        ..
    }) = lowering.items.iter_mut().find(|item| item.id == root)
    {
        composition.background = file.background;
    }
    lowering.placed();
    lowering.unmoved();
    lowering.unread();
    // The project's own composition comes first.
    lowering.items.sort_by_key(|item| item.id != root);
    let slots = std::mem::take(&mut lowering.slots);
    let panel = slots.panel(&mut lowering.items, &[root]);
    Lowered {
        project: Kept::of(lowering.items),
        notes: lowering.notes,
        panel,
    }
}

/// Where objects are put.
#[derive(Debug, Clone, Copy)]
struct Stage {
    /// Where the origin of what they are in is, in px of the composition or
    /// of the null they hang from.
    home: [f64; 2],
    /// The null they hang from.
    parent: Option<u32>,
    /// When what they are in shows.
    span: Span,
    /// What they are in is switched on.
    on: bool,
    /// What they are in is turned out of the frame's plane.
    deep: bool,
    /// The place of the object whose composition they are in, `ROOT` in the
    /// project's own.
    within: usize,
    /// An object is drawn for others to show, who move and mix it.
    bare: bool,
}

/// The walk over one file.
struct Lowering<'p> {
    file: &'p Project,
    /// The objects by the number others refer to them by.
    by_id: HashMap<u64, &'p Node>,
    /// What each object is in, by its place.
    above: Vec<Option<&'p Node>>,
    clock: Clock,
    frame: [f64; 2],
    numbers: Numbers,
    items: Vec<Item>,
    notes: Vec<Note>,
    /// The notes made, each once, by the place of their object.
    told: HashSet<(usize, String)>,
    /// The parameters something asked for, by their places.
    read: Vec<bool>,
    /// The objects that became something.
    drawn: Vec<&'p Node>,
    /// The nulls and stages of the groups around, by the place of each: a
    /// matte is put where its object is.
    stages: HashMap<usize, Stage>,
    /// The layers each object became, by its place.
    made: HashMap<usize, Vec<u32>>,
    /// The compositions of objects that others show.
    shared: HashMap<usize, u32>,
    /// The objects that are being shown, against those that show themselves.
    open: HashSet<usize>,
    /// What sets the parameters of objects from outside.
    drivers: Drivers<'p>,
    /// The parameters that are set so, as they were worked out.
    known: HashMap<Key, Channel>,
    /// Those that follow the size of a text.
    measured: HashMap<Key, Measured>,
    /// Those being worked out, against those that set themselves.
    following: HashSet<Key>,
    /// The behaviours something was made of, by their places.
    used: HashSet<usize>,
    /// What the file publishes.
    slots: Marks<Key>,
    /// The parameters whose property a slot sets.
    live: HashSet<Key>,
    /// The published parameters others were worked out from: the parameter,
    /// and the object and the parameter that follow it.
    followed: Vec<(Key, &'p Node, Vec<u64>)>,
    budget: Budget,
    /// How many more layers may be made.
    layers: usize,
}

impl<'p> Lowering<'p> {
    fn new(file: &'p Project) -> Lowering<'p> {
        let mut by_id = HashMap::new();
        let mut above = vec![None; file.places];
        for node in file.all() {
            if let Some(id) = node.id {
                by_id.entry(id).or_insert(node);
            }
            for inner in node.inner() {
                above[inner.place] = Some(node);
            }
        }
        let frames = if file.frames >= 1.0 {
            file.frames
        } else {
            FRAMES
        };
        Lowering {
            drivers: Drivers::new(file, &by_id, &above),
            known: HashMap::new(),
            measured: HashMap::new(),
            following: HashSet::new(),
            used: HashSet::new(),
            slots: slots::published(file, &by_id, &above),
            live: HashSet::new(),
            followed: Vec::new(),
            made: HashMap::new(),
            file,
            by_id,
            above,
            clock: Clock {
                start: 0.0,
                rate: file.frame_rate,
                end: frames,
                looks: 1,
            },
            frame: whole(file.size.map(f64::from)).map(f64::from),
            numbers: Numbers::default(),
            items: Vec::new(),
            notes: Vec::new(),
            told: HashSet::new(),
            read: vec![false; file.params],
            drawn: Vec::new(),
            stages: HashMap::new(),
            shared: HashMap::new(),
            open: HashSet::new(),
            budget: Budget(crate::timeline::MOST_FRAMES),
            layers: MAX_LAYERS,
        }
    }

    // --- notes -----------------------------------------------------------

    /// Notes what the file itself leaves open or could not be read of it.
    fn settings(&mut self) {
        let file = self.file;
        if file.frames < 1.0 {
            self.note_file(format!(
                "the length, which the file does not state (taken as {FRAMES} frames)"
            ));
        }
        if file.pixel_aspect != 1.0 {
            self.note_file("pixels that are not square (drawn as square)");
        }
        for problem in &file.problems {
            self.push(problem.at.clone(), problem.what.clone());
        }
    }

    fn push(&mut self, at: String, what: String) {
        if self.notes.len() < MAX_NOTES {
            self.notes.push(Note {
                item: None,
                at,
                what,
            });
        }
    }

    /// Notes `what` of the whole file, once.
    fn note_file(&mut self, what: impl Into<String>) {
        let what = what.into();
        if self.told.insert((ROOT, what.clone())) {
            self.push("project".to_owned(), what);
        }
    }

    /// Notes that `what` of `node` is not carried over, once.
    fn note(&mut self, node: &'p Node, what: impl Into<String>) {
        let what = what.into();
        if self.told.insert((node.place, what.clone())) {
            let at = self.path(node);
            self.push(at, what);
        }
    }

    /// Where `node` is, as the report writes places: the names of what it
    /// is in and its own.
    fn path(&self, node: &'p Node) -> String {
        let mut names = vec![node.name.as_str()];
        let mut at = self.above[node.place];
        while let Some(node) = at {
            names.push(&node.name);
            at = self.above[node.place];
        }
        names.reverse();
        names.join("/")
    }

    /// Notes each parameter that is not as by default and that nothing
    /// asked for, of the objects that became something.
    fn unread(&mut self) {
        for node in std::mem::take(&mut self.drawn) {
            for on in node.behaviors.iter().filter(|on| on.enabled) {
                if !self.used.contains(&on.place) {
                    self.note(node, format!("the behaviour `{}` (left out)", on.kind));
                }
            }
            let styles = match &node.extra {
                Extra::Text(text) => [&text.styles, &text.paragraphs].map(Vec::as_slice),
                _ => [&[][..]; 2],
            };
            let styles = styles.into_iter().flatten().flat_map(|style| &style.params);
            let params = node.params.iter().chain(styles);
            // Each with the name of what it is under, which tells one `X` from
            // another.
            let mut open: Vec<(&'p Param, Vec<u64>, &'p str)> =
                params.map(|param| (param, vec![param.id], "")).collect();
            open.reverse();
            while let Some((param, path, around)) = open.pop() {
                if param.off || unseen::is_unseen(&node.kind, &path) {
                    continue;
                }
                if !self.read[param.place] && differs(param) {
                    let name = match around.is_empty() {
                        true => param.name.clone(),
                        false => format!("{around}/{}", param.name),
                    };
                    self.note(node, format!("`{name}`"));
                }
                for under in param.params.iter().rev() {
                    let mut path = path.clone();
                    path.push(under.id);
                    open.push((under, path, &param.name));
                }
            }
        }
    }

    /// Has each expression that measures the layer of an object name that
    /// layer, now that all have their places. One whose layer is in another
    /// composition is taken away and noted.
    fn placed(&mut self) {
        let mut lost: Vec<(usize, String)> = Vec::new();
        for item in &mut self.items {
            let ItemKind::Composition(composition) = &mut item.kind else {
                continue;
            };
            let ids = composition.layers.iter().map(|layer| layer.id);
            let at: HashMap<u32, usize> = ids.zip(1..).collect();
            for layer in &mut composition.layers {
                let name = &layer.name;
                each(&mut layer.properties, &mut |property| {
                    let Some(expression) = &mut property.expression else {
                        return;
                    };
                    let mut text = String::new();
                    for (i, part) in expression.text.split(LAYER).enumerate() {
                        if i % 2 == 0 {
                            text.push_str(part);
                            continue;
                        }
                        let place: usize = part.parse().unwrap_or(ROOT);
                        let layers = self.made.get(&place).into_iter().flatten();
                        let Some(at) = layers.filter_map(|id| at.get(id)).next() else {
                            lost.push((place, name.clone()));
                            property.expression = None;
                            return;
                        };
                        text.push_str(&format!("thisComp.layer({at})"));
                    }
                    expression.text = text;
                });
            }
        }
        for (place, name) in lost {
            if let Some(node) = self.file.all().find(|node| node.place == place) {
                let what = "which follows it from another composition (as stored)";
                self.note(node, format!("`{name}`, {what}"));
            }
        }
    }

    // --- values ----------------------------------------------------------

    /// The parameter of `node` that `path` leads to, which counts as read.
    fn param(&mut self, node: &'p Node, path: &[u64]) -> Option<&'p Param> {
        let param = node.param(path)?;
        self.read[param.place] = true;
        Some(param)
    }

    /// Whether the part of `node` that `path` leads to is there and on.
    fn is_on(&self, node: &Node, path: &[u64]) -> bool {
        node.param(path).is_some_and(|param| !param.off)
    }

    /// The parameter of `node` that `path` leads to over time, `usual`
    /// where the file does not state it.
    fn number(&mut self, node: &'p Node, path: &[u64], usual: f64) -> Channel {
        let offset = node.timing.map_or(0.0, |timing| timing.offset);
        let own = self.number_in(node, &node.params, path, offset, usual);
        self.driven(node, path, own)
    }

    /// The parameter in `params`, of `node`, that `path` leads to, whose
    /// keys count from `offset`.
    fn number_in(
        &mut self,
        node: &'p Node,
        params: &'p [Param],
        path: &[u64],
        offset: f64,
        usual: f64,
    ) -> Channel {
        let Some(param) = find(params, path) else {
            return Channel::Still(usual);
        };
        self.read[param.place] = true;
        let usual = param.default.unwrap_or(usual);
        match &param.value {
            Some(track) => self.track(node, &param.name, track, offset),
            None => Channel::Still(usual),
        }
    }

    /// `track`, which `node` calls `name`, with its keys at their frames.
    fn track(&mut self, node: &'p Node, name: &str, track: &'p Track, offset: f64) -> Channel {
        if let Some(value) = track.fixed() {
            return Channel::Still(value);
        }
        let mut codes: Vec<i64> = track.keys.iter().filter_map(|key| key.code).collect();
        codes.sort_unstable();
        codes.dedup();
        for code in codes.into_iter().filter(|code| *code != LINEAR) {
            self.note(
                node,
                format!("keys of `{name}` with the code {code}, which nobody has explained (straight lines)"),
            );
        }
        if let Some(code) = track.after {
            self.note(
                node,
                format!("`{name}` after its last key, by the code {code} (it stays)"),
            );
        }
        let rate = self.clock.rate;
        let keys: Vec<crate::nodes::Key> = track
            .keys
            .iter()
            .map(|key| {
                let frame = (key.time + offset) * rate;
                let handle = |by: Option<[f64; 2]>| {
                    by.map(|[time, value]| [frame + time * rate, key.value + value])
                };
                crate::nodes::Key {
                    frame,
                    number: key.value,
                    value: None,
                    left: handle(key.before),
                    right: handle(key.after),
                    linear: key.code.is_some(),
                    steps_in: false,
                    flags: Vec::new(),
                }
            })
            .collect();
        Channel::of(&keys, self.clock).map_or(Channel::Still(track.value), |(channel, _)| channel)
    }

    /// The parameter of `node` that `path` leads to, when only one value of
    /// it can be used: the first, where it moves.
    fn fixed(&mut self, node: &'p Node, path: &[u64], usual: f64) -> f64 {
        let channel = self.number(node, path, usual);
        let name = node.param(path).map_or("", |param| param.name.as_str());
        self.settled(node, name, &channel)
    }

    /// The one value of `channel`, which `node` calls `name`.
    fn settled(&mut self, node: &'p Node, name: &str, channel: &Channel) -> f64 {
        channel.still().unwrap_or_else(|| {
            self.note(node, format!("keys of `{name}` (its first value is kept)"));
            channel.at(0.0)
        })
    }

    /// The stream of what `make` makes of `channels`.
    fn stream(
        &mut self,
        channels: &[&Channel],
        moves: Moves,
        make: impl Fn(&[f64]) -> Value,
    ) -> Stream {
        stream(channels, moves, self.clock, &mut self.budget, make)
    }

    // --- layers ----------------------------------------------------------

    /// All along the file.
    fn span(&self) -> Span {
        Span {
            start: 0.0,
            end: self.clock.end / self.clock.rate,
        }
    }

    /// When `node`, on `stage`, shows, if it does.
    fn shows(&mut self, node: &'p Node, stage: &Stage) -> Option<Span> {
        let span = match node.timing {
            // Its last frame shows too. A last frame before the first is how
            // the file writes one that has no time of its own.
            Some(timing) if timing.last >= timing.start => Span {
                start: timing.start.max(stage.span.start),
                end: (timing.last + 1.0 / self.clock.rate).min(stage.span.end),
            },
            _ => stage.span,
        };
        if span.end - span.start < 0.5 / self.clock.rate {
            self.note(
                node,
                "an object that shows at no time of the file (left out)",
            );
            return None;
        }
        Some(span)
    }

    /// The layers of `nodes`, the first on top.
    fn stack(&mut self, nodes: &'p [Node], stage: Stage) -> Vec<Layer> {
        let mut layers = Vec::new();
        for node in nodes {
            layers.extend(self.object(node, stage));
        }
        layers
    }

    /// The layers `node` becomes.
    fn object(&mut self, node: &'p Node, stage: Stage) -> Vec<Layer> {
        match node.kind {
            // The object of the project itself, its controls, its files and
            // the master of its sound draw nothing.
            Kind::Project | Kind::Rig | Kind::Widget | Kind::Media | Kind::Clip | Kind::Output => {
                return Vec::new();
            }
            Kind::Audio => {
                for sound in &node.children {
                    if sound.kind != Kind::Output {
                        self.note(sound, "a sound (left out)");
                    }
                }
                return Vec::new();
            }
            Kind::Group
            | Kind::Shape
            | Kind::Text
            | Kind::Image
            | Kind::Generator
            | Kind::CloneLayer => {}
            _ => {
                self.note(node, format!("`{}` (left out)", node.kind));
                return Vec::new();
            }
        }
        if self.layers == 0 {
            self.note_file(format!("the layers past the first {MAX_LAYERS} (left out)"));
            return Vec::new();
        }
        let Some(span) = self.shows(node, &stage) else {
            return Vec::new();
        };
        let stage = Stage {
            span,
            on: stage.on && node.enabled,
            ..stage
        };
        self.drawn.push(node);
        self.stages.insert(node.place, stage);
        for on in node.filters.iter().filter(|on| on.enabled) {
            self.note(
                node,
                format!("the filter `{}` (left out)", media::plugin(on)),
            );
        }
        if node.kind == Kind::Group {
            return self.group(node, stage);
        }
        let drawn = self.drawn.len();
        match self.leaf(node, stage) {
            Some(layer) => self.matted(node, layer, stage.within),
            None => {
                // It is noted whole.
                self.drawn.truncate(drawn - 1);
                Vec::new()
            }
        }
    }

    /// The layer that draws the one thing `node` is.
    fn leaf(&mut self, node: &'p Node, stage: Stage) -> Option<Layer> {
        let layer = match node.kind {
            Kind::Shape => self.shape(node, stage),
            Kind::Text => self.text(node, stage),
            Kind::Image => self.image(node, stage),
            Kind::Generator => self.generator(node, stage),
            _ => self.clone_layer(node, stage),
        }?;
        self.made.entry(node.place).or_default().push(layer.id);
        Some(layer)
    }

    /// The layers of the group `node`: those in it, hung from a null where
    /// it is moved, or one that shows them as a composition of its own.
    fn group(&mut self, node: &'p Node, stage: Stage) -> Vec<Layer> {
        let opacity = self.opacity(node);
        if opacity.still() == Some(0.0) {
            self.note(node, "a group no part of which is ever seen (left out)");
            self.drawn.retain(|other| other.place != node.place);
            return Vec::new();
        }
        if !self.is_whole(node, &opacity) {
            let moved = self.transform(node, &stage, place::Own::Origin);
            if moved.is_rest {
                return self.stack(&node.children, stage);
            }
            let mut null = self.layer(&node.name, LayerKind::Av, &stage);
            null.switches.null = true;
            null.switches.three_d = moved.deep;
            group_of(&mut null, groups::TRANSFORM).children = moved.children;
            let hung = Stage {
                home: [0.0; 2],
                parent: Some(null.id),
                deep: moved.deep,
                ..stage
            };
            self.stages.insert(node.place, hung);
            let mut layers = self.stack(&node.children, hung);
            layers.push(null);
            return layers;
        }
        let cut = self.cut(node);
        let size = cut.unwrap_or(self.frame);
        let inner = Stage {
            home: size.map(|side| side / 2.0),
            parent: None,
            on: true,
            deep: false,
            within: node.place,
            bare: false,
            ..stage
        };
        self.stages.insert(node.place, inner);
        let layers = self.stack(&node.children, inner);
        let item = self.composition(&node.name, size, layers);
        let mut layer = self.layer(&node.name, LayerKind::Av, &stage);
        layer.source = Some(item);
        // What is outside of the frame shows, unless the group is cut to its
        // own, or is a picture by itself in which something mixes with, or
        // cuts, what is under it.
        layer.switches.collapse = cut.is_none() && !place::is_apart(node);
        let layer = self.finished(node, layer, &stage, place::Own::Middle(size));
        self.matted(node, layer, stage.within)
    }

    /// An empty layer called `name` over the time of `stage`.
    fn layer(&mut self, name: &str, kind: LayerKind, stage: &Stage) -> Layer {
        self.layers = self.layers.saturating_sub(1);
        let mut layer = Layer::new(self.numbers.next(), name, kind, stage.span);
        // Every layer counts from the start of the file, as keys do here.
        layer.start_time = 0.0;
        layer.parent = stage.parent;
        layer.switches.enabled = stage.on;
        layer
    }

    /// The composition called `name`, of `size`, that holds `layers`.
    fn composition(&mut self, name: &str, size: [f64; 2], layers: Vec<Layer>) -> u32 {
        let mut composition = Composition::new(whole(size), self.clock.rate, self.span().end);
        composition.layers = layers;
        self.add(name, ItemKind::Composition(composition))
    }

    fn add(&mut self, name: &str, kind: ItemKind) -> u32 {
        let id = self.numbers.next();
        self.items.push(Item {
            id,
            name: name.to_owned(),
            folder: None,
            kind,
        });
        id
    }
}

/// Does `change` to each property below `group`.
fn each(group: &mut Group, change: &mut impl FnMut(&mut crate::model::Property)) {
    for child in &mut group.children {
        match child {
            Child::Group(inner) => each(inner, change),
            Child::Property(property) => change(property),
        }
    }
}

/// Whether `param` states something other than its default.
fn differs(param: &Param) -> bool {
    let changed = param.value.as_ref().is_some_and(|track| {
        let value = track.fixed();
        value.is_none() || value != Some(param.default.unwrap_or(0.0))
    });
    changed || param.outline.is_some()
}

/// The group `name` of `layer`, made where it has none.
fn group_of<'l>(layer: &'l mut Layer, name: &str) -> &'l mut Group {
    let children = &mut layer.properties.children;
    let found = children
        .iter()
        .position(|child| matches!(child, Child::Group(group) if group.match_name == name));
    let at = found.unwrap_or_else(|| {
        children.push(Group::new(name, Vec::new()).into());
        children.len() - 1
    });
    match &mut children[at] {
        Child::Group(group) => group,
        Child::Property(_) => unreachable!("the place of a group"),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/motn/layers.rs"]
pub(crate) mod tests;
