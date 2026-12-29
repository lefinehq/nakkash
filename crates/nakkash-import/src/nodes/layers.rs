//! A composition of nodes as the layered project every format maps through
//! ([D361]). Each output becomes a composition. From it the wires are
//! followed back: a merge puts its foreground over the layers of its
//! background, so a chain of merges is a stack of layers, and a transform
//! moves the layer it is on, or a null that layer hangs from, so a chain of
//! them stays exact. A picture of several layers that something is done to
//! as a whole, or that several tools use, is a composition of its own.
//!
//! What a tool does that has no counterpart is a note with the tool's place:
//! nothing is left out in silence.
//!
//! [D361]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D361-a-composition-of-nodes-imports-as-stacks-of-layers.md

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::bake::{Ask, Layouts, TextAt};
use crate::format::{Evaluated, Note};
use crate::layered::{Numbers, groups};
use crate::map::ExpressionReport;
use crate::marks::Marks;
use crate::model::{
    Child, Composition as Stack, Group, Item, ItemKind, Layer, LayerKind, MotionBlur, Project,
    Property, Span, Stream, Value as Kept,
};
use crate::template::Control;

use super::formula::Refusal;
use super::graph::{Graph, Id, Port, Source};
use super::model::{Composition, Value};
use super::texts;
use crate::channel::{Budget, Channel, Clock, Kind, stream};
use computed::{Computed, Formulas, Wants};

mod arithmetic;
pub(super) mod computed;
mod crop;
mod depth;
mod displace;
mod edges;
mod effect;
mod fill;
mod glitch;
mod letters;
mod mask;
mod matte;
mod motion;
mod noise;
mod place;
mod scene;
mod shades;
mod shape;
mod sheet;
mod shine;
mod slots;
mod strewn;
mod text;
mod time;
mod worded;

/// How far wires are followed from an output, in tools.
const DEEPEST: usize = 300;
/// The most layers a file may become.
const MAX_LAYERS: usize = 100_000;
/// The most frames keyed one by one.
const MAX_FRAMES: usize = 1_000_000;
/// The most notes kept.
const MAX_NOTES: usize = 10_000;
/// The longest a composition may be, in frames.
const LONGEST: f64 = 10_000_000.0;
/// The largest side of a picture, in px.
const LARGEST: f64 = 30_000.0;

/// The picture and rate of a composition that states none. No file at hand
/// states these values, while it states others, and a file leaves out what
/// is as by default.
const FRAME: [f64; 2] = [1920.0, 1080.0];
const RATE: f64 = 30.0;
/// How long tools without a composition last when none of them says, in
/// seconds.
const LENGTH: f64 = 5.0;

/// How many times a frame what is computed is looked at where moments
/// between two frames are shown.
const LOOKS: u8 = 4;

/// The tools a composition ends in.
const OUTPUTS: [&str; 2] = ["Saver", "MediaOut"];
/// The tools that are only remarks on others.
const REMARKS: [&str; 2] = ["Note", "Underlay"];
/// The most kinds of tools an error names.
const MAX_NAMED: usize = 5;
/// The tools that hand their picture on as it is: wires, outputs, and the
/// number of bits it is kept in.
const PASSING: [&str; 4] = ["Saver", "MediaOut", "PipeRouter", "ChangeDepth"];
/// The inputs a tool takes its picture from, the main one first.
const PICTURES: [&str; 7] = [
    "Input",
    "Background",
    "Input1",
    "Image1",
    "Foreground",
    "MainInput1",
    // Of a tool that stretches the keys of what it takes.
    "Keyframes",
];
/// The tools that stretch the keys of what they take.
const STRETCHES: [&str; 2] = ["KeyStretcher", "KeyStretcherMod"];
/// What starts the kind of a filter that comes with a plugin, and the input
/// such a one takes its picture from.
const PLUGIN: (&str, &str) = ("ofx.", "Source");
/// The tools that draw a picture of their own.
const CREATORS: [&str; 7] = [
    "Background",
    "TextPlus",
    "Loader",
    "MediaIn",
    "sRender",
    "FastNoise",
    "Renderer3D",
];

/// The inputs that change nothing of a picture: how it is kept and
/// computed, the pages of a panel, and scripts, which are never run.
const UNSEEN: [&str; 22] = [
    "AudioTrack",
    "Clip",
    "ClipTimeEnd",
    "ClipTimeStart",
    "Comments",
    "CreateDir",
    "Depth",
    "FilterMethod",
    "FlattenTransform",
    "HiQOnly",
    "HoldFrames",
    "Index",
    "LeftAudio",
    "MediaID",
    "MissingFrames",
    "OutputFormat",
    "PerformDepthMerge",
    "PixelAspect",
    "ProcessWhenBlendIs00",
    "ReferenceSize",
    "ResetSize",
    "RightAudio",
];
/// What the names of the inputs of a colour's parts have in them.
const PARTS: [&str; 3] = ["Red", "Green", "Blue"];
/// The inputs a tool of `kind` takes its picture from, the main one first.
fn pictures(kind: &str) -> impl Iterator<Item = &'static str> + use<> {
    let plugin = kind.starts_with(PLUGIN.0).then_some(PLUGIN.1);
    PICTURES.into_iter().chain(plugin)
}

/// What starts the settings of the file format a loader reads.
const FILE_SETTINGS: &str = "Clip1.";
/// The endings of more of them.
const UNSEEN_ENDS: [&str; 5] = ["Nest", "Script", "Scripts", "LogVersion", "Separator"];

/// Something of the file that is not carried over, and the tool it is in.
struct Finding {
    tool: Option<Id>,
    what: String,
}

/// A picture as layers of a composition of `size`, the first on top.
#[derive(Clone)]
struct Picture {
    size: [f64; 2],
    layers: Vec<Layer>,
    /// What may still be done to it as one layer, the first; those after it
    /// are the nulls it hangs from.
    single: Option<Single>,
}

/// A picture that is one layer.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Single {
    /// Where the top left of the picture is in the layer's own space, and
    /// how its anchor is stored.
    origin: [f64; 2],
    /// The size its anchor is stored in fractions of, or none for px.
    unit: Option<[f64; 2]>,
    /// Its transform is at rest, so it can still take one.
    free: bool,
}

/// What a composition becomes.
pub(super) struct Lowered {
    pub(super) project: Project,
    pub(super) panel: Vec<Control>,
    pub(super) notes: Vec<Note>,
    /// What the expressions became.
    pub(super) expressions: Vec<Evaluated>,
    /// The items its outputs became.
    pub(super) shown: Vec<u32>,
    /// The texts whose sizes its expressions read, which are not known.
    pub(super) texts: Vec<TextAt>,
}

/// What the compositions of one file share: the ids given out, and how much
/// they may still become together.
#[derive(Debug)]
pub(super) struct Allowance {
    pub(super) numbers: Numbers,
    /// How many more frames may be keyed one by one.
    budget: Budget,
    /// How many more layers may be made.
    layers: usize,
    /// How much more expressions may compute.
    work: computed::Work,
    /// The sizes of texts expressions may read.
    sizes: computed::Sizes,
}

impl Allowance {
    /// All of it, with the sizes `layouts` has of texts.
    pub(super) fn measured(layouts: &Layouts) -> Allowance {
        Allowance {
            sizes: computed::Sizes {
                part: 0,
                layouts: Rc::new(layouts.clone()),
            },
            ..Allowance::default()
        }
    }
}

impl Default for Allowance {
    fn default() -> Allowance {
        Allowance {
            numbers: Numbers::default(),
            budget: Budget(MAX_FRAMES),
            layers: MAX_LAYERS,
            work: computed::Work::default(),
            sizes: computed::Sizes::default(),
        }
    }
}

/// `composition` as compositions of layers, one for each of its outputs,
/// within what is left of `allowance`.
pub(super) fn lower(composition: &Composition, allowance: &mut Allowance) -> Lowered {
    let composition = &*texts::apart(composition);
    let graph = Graph::new(composition);
    let mut lowering = Lowering::new(composition, graph, std::mem::take(allowance));
    let roots = lowering.roots();
    let mut made: Vec<(u32, Id)> = Vec::new();
    for root in roots {
        let picture = lowering.output(root);
        let name = lowering.graph.tool(root).name.clone();
        made.push((lowering.item(&name, picture), root));
    }
    lowering.unread();
    let mut notes: Vec<Note> = lowering
        .stated
        .drain(..)
        .map(|what| Note {
            item: None,
            at: "composition".to_owned(),
            what,
        })
        .collect();
    let findings = std::mem::take(&mut lowering.findings);
    let mut evaluated: Vec<Option<(Id, ExpressionReport)>> =
        lowering.evaluated.drain(..).map(Some).collect();
    let mut expressions = Vec::new();
    for (item, root) in &made {
        let drawn = match made.len() {
            1 => None,
            _ => Some(lowering.reached(*root)),
        };
        for kept in &mut evaluated {
            // One that several outputs use is reported once.
            let here = |(id, _): &mut (Id, ExpressionReport)| {
                drawn.as_ref().is_none_or(|drawn| drawn.contains(id))
            };
            if let Some((_, report)) = kept.take_if(here) {
                expressions.push(Evaluated {
                    item: *item,
                    report,
                });
            }
        }
        for finding in &findings {
            let here = match (&drawn, finding.tool) {
                (Some(drawn), Some(tool)) => drawn.contains(&tool),
                _ => true,
            };
            if here && notes.len() < MAX_NOTES {
                notes.push(Note {
                    item: Some(*item),
                    at: finding
                        .tool
                        .map_or_else(|| "composition".to_owned(), |tool| lowering.path(tool)),
                    what: finding.what.clone(),
                });
            }
        }
    }
    *allowance = Allowance {
        numbers: std::mem::take(&mut lowering.numbers),
        budget: lowering.budget,
        layers: lowering.layers,
        work: lowering.formulas.left(),
        sizes: computed::Sizes {
            part: lowering.sizes.part + 1,
            layouts: Rc::clone(&lowering.sizes.layouts),
        },
    };
    let texts = lowering.unmeasured();
    let shown: Vec<u32> = made.iter().map(|(item, _)| *item).collect();
    let mut items = lowering.items;
    let panel = lowering.slots.panel(&mut items, &shown);
    Lowered {
        project: Project::of(items),
        panel,
        notes,
        expressions,
        shown,
        texts,
    }
}

/// The walk over one composition.
struct Lowering<'c> {
    graph: Graph<'c>,
    clock: Clock,
    /// The frame after the last of the composition, which [`Lowering::over`]
    /// leaves as it is.
    ends: f64,
    /// The composition's own picture.
    frame: [f64; 2],
    /// The first and last frame it renders.
    range: [f64; 2],
    /// The file is tools alone, saved to be put after others: it states no
    /// timeline, which a whole composition always does.
    loose: bool,
    formulas: Formulas,
    /// What each expression met became.
    evaluated: Vec<(Id, ExpressionReport)>,
    numbers: Numbers,
    items: Vec<Item>,
    /// What the file leaves open for all of it.
    stated: Vec<String>,
    findings: Vec<Finding>,
    /// The findings made, each once.
    told: HashSet<(Option<Id>, String)>,
    /// How many inputs take each tool's picture.
    uses: HashMap<Id, usize>,
    /// The compositions of the tools several inputs use.
    shared: HashMap<Id, Option<(u32, [f64; 2])>>,
    /// The tools being followed, against wires in a circle.
    open: HashSet<Id>,
    budget: Budget,
    /// How many more layers may be made.
    layers: usize,
    /// The inputs asked for of each tool that was drawn.
    asked: HashMap<Id, HashSet<String>>,
    /// The shape whose alpha its whole picture gets, not its paint.
    thin: Option<Id>,
    /// What is drawn is among shapes, whose pictures are outlines still.
    outlined: bool,
    /// What the tools between a picture and its shape make of its looks.
    look: shape::Look,
    /// The inputs published for others to set.
    slots: Marks<(Id, String)>,
    /// The motion blur of each layer that has one, and of the nulls it
    /// hangs from, by their ids.
    blurs: HashMap<u32, MotionBlur>,
    /// The text of which only its alpha is taken, by a mask, while it is
    /// drawn ([D457]).
    ///
    /// [D457]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D457-the-rest-of-the-titles-of-a-drp.md
    masking: Option<Id>,
    /// The sizes of texts expressions may read.
    sizes: computed::Sizes,
    /// The layer each still text became, and how that lies in its picture:
    /// where its own start is, and how much it is scaled.
    lettered: HashMap<Id, (u32, [f64; 2], [f64; 2])>,
    /// How many px one unit of the scene that is being put together is: its
    /// words are as many of them large as those of a picture are widths.
    unit: Option<f64>,
}

impl<'c> Lowering<'c> {
    fn new(composition: &'c Composition, graph: Graph<'c>, allowed: Allowance) -> Lowering<'c> {
        let side = |stated: Option<f64>, usual: f64| {
            stated
                .filter(|side| side.is_finite() && *side >= 1.0)
                .map_or(usual, |side| side.round().min(LARGEST))
        };
        let frame = [
            side(composition.frame.width, FRAME[0]),
            side(composition.frame.height, FRAME[1]),
        ];
        let mut stated = Vec::new();
        let rate = composition
            .frame
            .rate
            .filter(|r| (0.01..=1000.0).contains(r));
        if rate.is_none() {
            stated.push(format!(
                "the frame rate, which the file does not state (taken as {RATE} a second)"
            ));
        }
        let rate = rate.unwrap_or(RATE);
        let [start, last] = composition
            .global_range
            .filter(|[first, last]| first.is_finite() && last.is_finite() && last >= first)
            .unwrap_or_else(|| {
                let length = length(&graph).unwrap_or_else(|| {
                    stated.push(format!(
                        "the length, which the file does not state (taken as {LENGTH} seconds)"
                    ));
                    LENGTH * rate
                });
                [0.0, length - 1.0]
            });
        let mut uses: HashMap<Id, usize> = HashMap::new();
        for id in graph.ids() {
            for input in &graph.tool(id).inputs {
                if let Source::Tool(port) = graph.source(id, &input.name) {
                    *uses.entry(port.tool).or_default() += 1;
                }
            }
        }
        // Moments between two frames are shown by what is blurred by its
        // motion, and by a copy that is so much later.
        let between = graph.ids().any(|id| {
            let tool = graph.tool(id);
            let blurs = |name: &str| {
                matches!(
                    graph.source(id, name),
                    Source::Value(Value::Number(on)) if *on != 0.0
                )
            };
            blurs("MotionBlur")
                || (tool.kind.ends_with("Duplicate") && graph.input(id, "TimeOffset").is_some())
        });
        Lowering {
            slots: slots::published(&graph),
            asked: HashMap::new(),
            thin: None,
            outlined: false,
            look: shape::Look::default(),
            graph,
            clock: Clock {
                start,
                rate,
                end: start + (last - start + 1.0).min(LONGEST),
                looks: match between {
                    true => LOOKS,
                    false => 1,
                },
            },
            ends: start + (last - start + 1.0).min(LONGEST),
            frame,
            loose: composition.global_range.is_none() && composition.render_range.is_none(),
            range: composition
                .render_range
                .filter(|[first, last]| first.is_finite() && last.is_finite())
                .unwrap_or([start, last]),
            formulas: Formulas::within(allowed.work),
            evaluated: Vec::new(),
            numbers: allowed.numbers,
            items: Vec::new(),
            stated,
            findings: Vec::new(),
            told: HashSet::new(),
            uses,
            shared: HashMap::new(),
            open: HashSet::new(),
            budget: allowed.budget,
            layers: allowed.layers,
            blurs: HashMap::new(),
            masking: None,
            sizes: allowed.sizes,
            lettered: HashMap::new(),
            unit: None,
        }
    }

    /// The texts whose sizes were read and are not known, by the layers they
    /// became.
    fn unmeasured(&self) -> Vec<TextAt> {
        let holds = |layer: u32| {
            self.items.iter().find_map(|item| match &item.kind {
                ItemKind::Composition(stack) => stack
                    .layers
                    .iter()
                    .any(|other| other.id == layer)
                    .then_some(item.id),
                _ => None,
            })
        };
        let read = self.formulas.unmeasured.iter();
        read.filter_map(|(id, boxes)| {
            let (layer, from, scale) = *self.lettered.get(id)?;
            Some(TextAt {
                of: (self.sizes.part, id.number()),
                ask: Ask {
                    comp: holds(layer)?,
                    layer,
                    time: self.span().start,
                    extents: *boxes,
                },
                from,
                scale,
            })
        })
        .collect()
    }

    /// The tools the compositions are made from: the outputs that are on,
    /// one for each picture; without any, the last tool that nothing uses.
    fn roots(&mut self) -> Vec<Id> {
        let mut shown: HashSet<Port> = HashSet::new();
        let outputs: Vec<Id> = self
            .graph
            .ids()
            .filter(|id| {
                let tool = self.graph.tool(*id);
                OUTPUTS.contains(&tool.kind.as_str()) && !tool.off
            })
            .filter(|id| match self.graph.source(*id, "Input") {
                Source::Tool(port) => shown.insert(port),
                _ => false,
            })
            .collect();
        if !outputs.is_empty() {
            return outputs;
        }
        let used = self.graph.used();
        let ends: Vec<Id> = self
            .graph
            .ids()
            .filter(|id| self.graph.groups(*id).next().is_none())
            .filter(|id| !used.contains(id) && self.draws(*id))
            .collect();
        if ends.is_empty() {
            self.endless(&used);
        }
        if ends.len() > 1 {
            self.stated.push(format!(
                "{} other tools wired to no output (left out)",
                ends.len() - 1
            ));
        }
        ends.last().copied().into_iter().collect()
    }

    /// Says what the file ends in, as none of it gives a picture.
    fn endless(&mut self, used: &HashSet<Id>) {
        let mut kinds: Vec<&str> = Vec::new();
        for id in self.graph.ids() {
            let shown = self.graph.shown_by(id).map_or(id, |port| port.tool);
            let kind = self.graph.tool(shown).kind.as_str();
            let ends = self.graph.groups(id).next().is_none() && !used.contains(&id);
            if ends && !REMARKS.contains(&kind) && !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        let what = match kinds.as_slice() {
            [] => "it holds no tool that gives a picture".to_owned(),
            kinds => {
                let named = kinds.iter().take(MAX_NAMED);
                let named: Vec<String> = named.map(|kind| format!("`{kind}`")).collect();
                let more = match kinds.len().saturating_sub(MAX_NAMED) {
                    0 => String::new(),
                    more => format!(" and {more} more"),
                };
                format!(
                    "it ends in tools that give no picture nakkash draws: {}{more}",
                    named.join(", ")
                )
            }
        };
        // What else it leaves open is of no picture either.
        self.stated = vec![what];
    }

    /// Whether `id` gives a picture: a tool that draws one, or takes one.
    fn draws(&self, id: Id) -> bool {
        let tool = self.graph.tool(id);
        if self.graph.group(id).is_some() {
            return self.graph.shown_by(id).is_some_and(|port| {
                self.graph.group(port.tool).is_none() && self.draws(port.tool)
            });
        }
        CREATORS.contains(&tool.kind.as_str())
            || pictures(&tool.kind).any(|name| {
                self.graph.input(id, name).is_some_and(|i| i.link.is_some())
                    || self.graph.publishes(id, name)
            })
    }

    /// The tools `root` is made from.
    fn reached(&self, root: Id) -> HashSet<Id> {
        let mut reached = HashSet::from([root]);
        let mut open = vec![root];
        while let Some(id) = open.pop() {
            let tool = self.graph.tool(id);
            let shown = self.graph.shown_by(id).map(|port| port.tool);
            let wired =
                tool.inputs
                    .iter()
                    .filter_map(|input| match self.graph.source(id, &input.name) {
                        Source::Tool(port) => Some(port.tool),
                        _ => None,
                    });
            for next in wired.chain(shown) {
                if reached.insert(next) {
                    open.push(next);
                }
            }
        }
        reached
    }

    /// Where `id` is, as the report writes places: its groups and its name.
    fn path(&self, id: Id) -> String {
        let mut names: Vec<&str> = self
            .graph
            .groups(id)
            .map(|group| self.graph.tool(group).name.as_str())
            .collect();
        names.reverse();
        names.push(&self.graph.tool(id).name);
        names.join("/")
    }

    /// Notes that `what` of `tool` is not carried over, once.
    fn note(&mut self, tool: impl Into<Option<Id>>, what: impl Into<String>) {
        let (tool, what) = (tool.into(), what.into());
        if self.findings.len() < MAX_NOTES && self.told.insert((tool, what.clone())) {
            self.findings.push(Finding { tool, what });
        }
    }

    /// Notes each input a tool states that nothing asked for, of the tools
    /// that were drawn as what they are.
    fn unread(&mut self) {
        let mut drawn: Vec<(Id, HashSet<String>)> = self.asked.drain().collect();
        drawn.sort_unstable_by_key(|(id, _)| *id);
        for (id, asked) in drawn {
            let tool = self.graph.tool(id);
            for input in &tool.inputs {
                let name = input.name.as_str();
                // An instance lists what it does not take from its original,
                // mostly without a value.
                let says = input.value.is_some() || input.link.is_some();
                if !says && input.expression.is_none() {
                    continue;
                }
                // The application's own inputs start with a capital, even
                // where a file does not declare those it added.
                let own = tool.controls.iter().all(|control| control.name != name)
                    && name.starts_with(|first: char| first.is_ascii_uppercase());
                let seen = own
                    && !UNSEEN.contains(&name)
                    && !name.starts_with(FILE_SETTINGS)
                    && !UNSEEN_ENDS.iter().any(|end| name.ends_with(end));
                if seen && !asked.contains(name) {
                    self.note(id, format!("`{name}` of a `{}`", tool.kind));
                }
            }
        }
    }

    // --- values ----------------------------------------------------------

    /// What the input `name` of `id` takes its value from, which is asked
    /// for as `wants` says.
    ///
    /// Every value of the file is read here, and here alone is it known
    /// that an expression computes it. Where that is not evaluated it is
    /// noted, and the value or the wire stored beside it stands in.
    fn read(&mut self, id: Id, name: &str, wants: Wants) -> Source<'c> {
        let asked = self.asked.entry(id).or_default();
        if !asked.contains(name) {
            asked.insert(name.to_owned());
        }
        if self.graph.input(id, name).is_some_and(|input| input.off) {
            self.note(id, format!("`{name}` is switched off (used all the same)"));
        }
        match self.computed(id, name, wants) {
            Some(Ok(computed)) => return Source::Computed(computed),
            Some(Err(Refusal(why))) => {
                if let Some(kind) = self.modified(id, name) {
                    self.note(
                        id,
                        format!("a `{kind}` modifier on `{name}` {why} (it stays as by default)"),
                    );
                    return Source::Nothing;
                }
                let stored = self
                    .graph
                    .input(id, name)
                    .is_some_and(|input| input.value.is_some() || input.link.is_some());
                let stays = match stored {
                    true => "the value stored with it is used",
                    false => "it stays as by default",
                };
                self.note(id, format!("an expression on `{name}` {why} ({stays})"));
            }
            None => {}
        }
        match self.graph.source(id, name) {
            // Words that several tools take are published once.
            Source::Tool(port)
                if wants != Wants::Other
                    && port.tool != id
                    && self.graph.tool(port.tool).kind == "PublishText"
                    && self.enter(port.tool) =>
            {
                let source = self.read(port.tool, "Value", wants);
                self.leave(port.tool);
                source
            }
            source => source,
        }
    }

    /// Takes the inputs `names` of `id` as known to change nothing here.
    fn seen(&mut self, id: Id, names: &[&str]) {
        let asked = self.asked.entry(id).or_default();
        asked.extend(names.iter().map(|name| (*name).to_owned()));
    }

    /// The stream of what `make` makes of `channels`.
    fn stream(
        &mut self,
        channels: &[&Channel],
        kind: Kind,
        make: impl Fn(&[f64]) -> Kept,
    ) -> Stream {
        stream(channels, kind, self.clock, &mut self.budget, make)
    }

    /// The property `match_name` of `value`, which is what the input `name`
    /// of `id` gives: where that, or the input its expression names, is
    /// published, a slot sets it.
    fn driven(&mut self, id: Id, name: &str, match_name: &str, value: Stream) -> Child {
        let mut property = Property::new(match_name, value);
        property.name = self
            .set_by(id, name)
            .and_then(|(id, name)| self.slots.mark(&(id, name)));
        property.into()
    }

    /// The property `match_name` of the colour `value`, which the inputs of
    /// `id` give that are called `red` and as that for the other two parts:
    /// one control sets all three, so they have to come from one.
    fn colored(&mut self, id: Id, red: &str, match_name: &str, value: Stream) -> Child {
        let mut property = Property::new(match_name, value);
        let [first, green, blue] =
            PARTS.map(|part| self.set_by(id, &red.replacen(PARTS[0], part, 1)));
        if let Some((from, name)) = first {
            let part = |part: &str| Some((from, name.replacen(PARTS[0], part, 1)));
            if green == part(PARTS[1]) && blue == part(PARTS[2]) {
                property.name = self.slots.mark(&(from, name.clone()));
            }
        }
        property.into()
    }

    /// The input `name` of `id` over time, `usual` where it states nothing.
    fn number(&mut self, id: Id, name: &str, usual: f64) -> Channel {
        let mut at = (id, name.to_owned());
        // A published number stands for the input it is wired to.
        for _ in 0..DEEPEST {
            match self.read(at.0, &at.1, Wants::Number) {
                Source::Computed(Computed::Number(channel)) => return channel,
                Source::Value(Value::Number(n)) if n.is_finite() => return Channel::Still(*n),
                Source::Keys(keys) => {
                    let Some((channel, passed)) = Channel::of(keys, self.clock) else {
                        break;
                    };
                    for flag in passed {
                        self.note(id, format!("`{flag}` on the keys of `{name}`"));
                    }
                    return channel;
                }
                Source::Tool(port) => {
                    let kind = self.graph.tool(port.tool).kind.as_str();
                    if STRETCHES.contains(&kind) {
                        if !self.enter(port.tool) {
                            break;
                        }
                        let number = self.number(port.tool, "Keyframes", usual);
                        self.leave(port.tool);
                        return self.stretched_number(port.tool, &number);
                    }
                    if kind != "PublishNumber" {
                        self.modifier(id, name, kind);
                        break;
                    }
                    at = (port.tool, "Value".to_owned());
                }
                _ => break,
            }
        }
        Channel::Still(usual)
    }

    /// Notes the modifier `kind` that computes the input `name` of `id`.
    fn modifier(&mut self, id: Id, name: &str, kind: &str) {
        self.note(
            id,
            format!("a `{kind}` modifier on `{name}` (it stays as by default)"),
        );
    }

    /// The input `name` of `id` at the start: a setting that does not move.
    fn fixed(&mut self, id: Id, name: &str, usual: f64) -> f64 {
        let channel = self.number(id, name, usual);
        channel.still().unwrap_or_else(|| {
            self.note(id, format!("keys on `{name}` (its first value is used)"));
            channel.at(self.clock.start)
        })
    }

    /// The choice the input `name` of `id` holds.
    fn choice(&mut self, id: Id, name: &str) -> Option<Cow<'c, str>> {
        match self.read(id, name, Wants::Text) {
            Source::Value(Value::Choice(choice) | Value::Text(choice)) => Some(choice.into()),
            Source::Computed(Computed::Text(texts)) => {
                let (_, choice) = texts.first()?;
                Some(choice.to_string().into())
            }
            Source::Keys(keys) => {
                let first = keys.iter().find_map(|key| match &key.value {
                    Some(Value::Choice(choice) | Value::Text(choice)) => Some(choice),
                    _ => None,
                })?;
                if keys.len() > 1 {
                    self.note(id, format!("keys on `{name}` (its first value is used)"));
                }
                Some(first.into())
            }
            _ => None,
        }
    }

    /// Notes each of `names` that `id` sets away from the value beside it.
    fn unless(&mut self, id: Id, names: &[(&str, f64)]) {
        for (name, usual) in names {
            if self.number(id, name, *usual) != Channel::Still(*usual) {
                self.note(id, format!("`{name}`"));
            }
        }
    }

    /// The size of the picture the tool `id` draws.
    fn size(&mut self, id: Id) -> [f64; 2] {
        if let Some(unit) = self.unit
            && self.graph.tool(id).kind == "Text3D"
        {
            return [unit; 2];
        }
        if self.fixed(id, "UseFrameFormatSettings", 0.0) != 0.0 {
            // Its own size stays in the file, unused.
            self.seen(id, &["Width", "Height"]);
            return self.frame;
        }
        ["Width", "Height"]
            .map(|side| self.graph.input(id, side).is_some().then_some(side))
            .iter()
            .zip(self.frame)
            .map(|(side, usual)| match side {
                Some(side) => self.fixed(id, side, usual).round().clamp(1.0, LARGEST),
                None => usual,
            })
            .collect::<Vec<f64>>()
            .try_into()
            .unwrap_or(self.frame)
    }

    // --- pictures --------------------------------------------------------

    /// The whole of an output, or of the last tool, never moved.
    fn output(&mut self, id: Id) -> Picture {
        let picture = match self.graph.shown_by(id) {
            Some(port) => self.picture(port.tool),
            None => self.picture(id),
        };
        picture.unwrap_or(Picture::empty(self.frame))
    }

    /// The picture on the input `name` of `id`; `None` when nothing is.
    fn wired(&mut self, id: Id, name: &str) -> Option<Picture> {
        match self.read(id, name, Wants::Other) {
            Source::Tool(port) => self.picture(port.tool),
            Source::Missing(link) => {
                let name = link.tool.clone();
                Some(self.placeholder(id, &name))
            }
            _ if self.graph.publishes(id, name) => {
                let name = self.graph.tool(id).name.clone();
                Some(self.placeholder(id, &name))
            }
            _ => None,
        }
    }

    /// The picture `id` gives: one that several inputs use is made once, as
    /// a composition each of them shows.
    fn picture(&mut self, id: Id) -> Option<Picture> {
        if let Some(shared) = self.shared.get(&id) {
            let (item, size) = (*shared)?;
            return Some(self.showing(id, item, size));
        }
        if !self.enter(id) {
            return None;
        }
        let picture = self.draw(id);
        self.leave(id);
        let several = self.uses.get(&id).copied().unwrap_or_default() > 1;
        // A plain colour costs no more than a layer that shows it.
        let plain = self.graph.tool(id).kind == "Background";
        if !several || plain {
            return picture;
        }
        let Some(picture) = picture else {
            self.shared.insert(id, None);
            return None;
        };
        let size = picture.size;
        let name = self.graph.tool(id).name.clone();
        let item = self.item(&name, picture);
        self.shared.insert(id, Some((item, size)));
        Some(self.showing(id, item, size))
    }

    /// Whether the wires may be followed into `id`: not too deep, not in a
    /// circle, and not for more layers than a file may become.
    fn enter(&mut self, id: Id) -> bool {
        if self.open.len() >= DEEPEST {
            self.note(
                id,
                format!("tools wired more than {DEEPEST} deep (left out)"),
            );
            return false;
        }
        if self.layers == 0 {
            self.note(None, format!("more than {MAX_LAYERS} layers (left out)"));
            return false;
        }
        if !self.open.insert(id) {
            self.note(id, "wires in a circle (left out)");
            return false;
        }
        true
    }

    fn leave(&mut self, id: Id) {
        self.open.remove(&id);
    }

    /// What `id` makes of its inputs.
    fn draw(&mut self, id: Id) -> Option<Picture> {
        let tool = self.graph.tool(id);
        let kind = tool.kind.as_str();
        if tool.off || PASSING.contains(&kind) {
            let picture = self.passed(id);
            // It draws nothing itself, so nothing it states is missed.
            self.asked.remove(&id);
            return picture;
        }
        let made = match kind {
            "Merge" => self.merge(id),
            "MultiMerge" => self.stacked(id),
            "Dissolve" => self.dissolve(id),
            "Switch" => self.switched_to(id),
            "Transform" => self.transform(id),
            "ofx.com.blackmagicdesign.resolvefx.Transform" => self.slid(id),
            "Background" => Some(self.background(id)),
            "FastNoise" => Some(self.noise(id)),
            "Loader" => self.loader(id),
            "MediaIn" => Some(self.placeholder(id, &tool.name)),
            "sRender" => Some(self.shapes(id)),
            "Scale" | "BetterResize" => self.resize(id),
            "Crop" => self.cropped(id),
            "SetDomain" => self.bounded(id),
            "TimeStretcher" => self.retimed(id),
            "KeyStretcher" => self.stretched(id),
            "TextPlus" => self.words(id),
            "Renderer3D" => self.rendered(id),
            "BrightnessContrast" => self.levelled(id, ["Gain", "Brightness"]),
            "ColorCorrector" => self.levelled(id, ["MasterRGBGain", "MasterRGBBrightness"]),
            "Blur" => self.blurred(id),
            "ErodeDilate" => self.grown(id),
            "DirectionalBlur" => self.streaked(id),
            "ofx.com.blackmagicdesign.resolvefx.PrismBlur" => self.thrown(id),
            "ofx.com.blackmagicdesign.resolvefx.MosaicBlur" => self.blocks(id),
            "TV" => self.slipped(id),
            "Displace" => self.displaced(id),
            "Fuse.Duplicate" => self.copied(id),
            "DVE" => self.spun(id),
            "Paint" => self.brushed(id),
            "ColorGain" => self.gained(id),
            "FilmGrain" => self.grained(id),
            "Glow" => self.glow(id),
            "Shadow" => self.shadowed(id),
            "SoftGlow" => self.soft_glow(id),
            "LumaKeyer" => self.keyed_by_light(id),
            "ChannelBoolean" => self.recombined(id),
            "MatteControl" => self.controlled(id),
            "AlphaMultiply" => self.multiplied(id),
            _ if kind == "BitmapMask" || mask::OUTLINES.contains(&kind) => {
                Some(self.mask_picture(id))
            }
            _ => self.unlike(id),
        };
        if made.is_none() {
            // What it would do to a picture says nothing without one.
            self.asked.remove(&id);
        }
        made
    }

    /// The picture `id` takes, as it is, and a note that nothing here does
    /// what `id` does to it.
    fn unlike(&mut self, id: Id) -> Option<Picture> {
        let kind = self.graph.tool(id).kind.as_str();
        let picture = self.passed(id);
        let done = match picture.is_some() {
            true => "its input goes through as it is",
            false => "drawn as nothing",
        };
        self.note(id, format!("`{kind}` ({done})"));
        // The whole tool is noted, so its inputs need not be.
        self.asked.remove(&id);
        picture
    }

    /// The picture a tool takes, as it is.
    fn passed(&mut self, id: Id) -> Option<Picture> {
        let name = pictures(&self.graph.tool(id).kind).find(|name| {
            self.graph.input(id, name).is_some_and(|i| i.link.is_some())
                || self.graph.publishes(id, name)
        })?;
        self.wired(id, name)
    }

    /// The picture `id`, a tool that does nothing but change one, works on.
    /// In a file of loose tools one that nothing is wired to waits for the
    /// picture it is put after, which is someone's to give.
    fn taken(&mut self, id: Id) -> Option<Picture> {
        let tool = self.graph.tool(id);
        let waits = self.loose
            && pictures(&tool.kind).all(|name| {
                !self.graph.publishes(id, name)
                    && self.graph.input(id, name).is_none_or(|i| i.link.is_none())
            });
        match waits {
            true => Some(self.placeholder(id, &tool.name)),
            false => self.passed(id),
        }
    }

    // --- building --------------------------------------------------------

    /// The whole length, in seconds.
    fn span(&self) -> Span {
        Span {
            start: 0.0,
            end: self.clock.seconds(self.clock.end),
        }
    }

    /// The part of the length that `id` draws in: from its `GlobalIn` to
    /// its `GlobalOut`, where it states them.
    fn drawn_span(&mut self, id: Id) -> Span {
        let mut span = self.span();
        for (name, more) in [("GlobalIn", 0.0), ("GlobalOut", 1.0)] {
            if self.graph.input(id, name).is_none() {
                continue;
            }
            let frame = self.fixed(id, name, f64::NAN);
            if frame.is_nan() {
                continue;
            }
            let time = self.clock.seconds(frame + more);
            match more == 0.0 {
                true => span.start = time.clamp(0.0, span.end),
                false => span.end = time.clamp(span.start, span.end),
            }
        }
        span
    }

    /// A new layer called `name`, over `span`.
    fn layer(&mut self, name: &str, kind: LayerKind, span: Span) -> Layer {
        self.layers = self.layers.saturating_sub(1);
        let mut layer = Layer::new(self.numbers.next(), name, kind, span);
        // Every layer counts from the start of the composition, as the
        // frames of the file do.
        layer.start_time = 0.0;
        layer
    }

    /// The item that `picture` becomes as a composition called `name`.
    fn item(&mut self, name: &str, picture: Picture) -> u32 {
        let size = picture.size.map(|side| side as u16);
        let mut stack = Stack::new(size, self.clock.rate, self.span().end);
        stack.motion_blur = self.shutter_of(&picture.layers);
        stack.layers = picture.layers;
        self.add(name, ItemKind::Composition(stack))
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

    /// One layer, named for `id`, that shows the item `item`, of `size`.
    fn showing(&mut self, id: Id, item: u32, size: [f64; 2]) -> Picture {
        let name = self.graph.tool(id).name.clone();
        let mut layer = self.layer(&name, LayerKind::Av, self.span());
        layer.source = Some(item);
        layer.switches.continuous = self.outlined;
        Picture {
            size,
            layers: vec![layer],
            single: Some(Single {
                origin: [0.0; 2],
                unit: Some(size),
                free: true,
            }),
        }
    }

    /// `picture` as one layer: itself when it is one, and as `free` as
    /// asked, else a layer that shows a composition of it.
    fn whole(&mut self, id: Id, picture: Picture, free: bool) -> Picture {
        match picture.single {
            Some(single) if single.free || !free => picture,
            _ => {
                let size = picture.size;
                let name = self.graph.tool(id).name.clone();
                let item = self.item(&name, picture);
                self.showing(id, item, size)
            }
        }
    }
}

impl Picture {
    /// Whether it is a layer and what [`Lowering::thinned`] adds of it to
    /// what is below, which only layers straight below it are.
    fn is_thinned(&self) -> bool {
        self.layers.len() == 2 && self.adds()
    }

    /// Whether some of its layers add to what is below a layer of theirs, as
    /// those of [`Self::is_thinned`] do, and the others lie over it.
    fn adds(&self) -> bool {
        use crate::model::BlendMode::{Add, Normal};
        let is_pair = |pair: &[Layer]| {
            let [added, own] = pair else { return false };
            added.blend_mode == Add && own.blend_mode == Normal && added.name == own.name
        };
        let pairs = self.layers.windows(2).filter(|pair| is_pair(pair)).count();
        let blended = |layer: &&Layer| layer.blend_mode != Normal;
        self.single.is_none() && pairs > 0 && self.layers.iter().filter(blended).count() == pairs
    }

    /// A picture of `size` with nothing on it.
    fn empty(size: [f64; 2]) -> Picture {
        Picture {
            size,
            layers: Vec::new(),
            single: None,
        }
    }
}

/// The group of `layer` called `match_name`, made where there is none.
fn group_of<'l>(layer: &'l mut Layer, match_name: &str) -> &'l mut Group {
    let children = &mut layer.properties.children;
    let at = children
        .iter()
        .position(|child| matches!(child, Child::Group(g) if g.match_name == match_name));
    let at = at.unwrap_or_else(|| {
        children.push(Child::Group(Group::new(match_name, Vec::new())));
        children.len() - 1
    });
    match &mut children[at] {
        Child::Group(group) => group,
        Child::Property(_) => unreachable!("a group is at its place"),
    }
}

/// The transform of `layer`.
fn transform_of(layer: &mut Layer) -> &mut Group {
    group_of(layer, groups::TRANSFORM)
}

/// How many frames tools without a composition last, by the last frame one
/// of them draws or keys.
fn length(graph: &Graph<'_>) -> Option<f64> {
    let mut last: Option<f64> = None;
    let mut reach = |frame: f64| {
        if frame.is_finite() && frame > 0.0 {
            last = Some(last.map_or(frame, |last| last.max(frame)));
        }
    };
    for id in graph.ids() {
        if let Source::Value(Value::Number(frame)) = graph.source(id, "GlobalOut") {
            reach(*frame);
        }
        if let super::model::Body::Spline(keys) = &graph.tool(id).body
            && let Some(key) = keys.last()
        {
            reach(key.frame);
        }
    }
    last.map(|last| last.ceil() + 1.0)
}

#[cfg(test)]
#[path = "../../tests/unit/nodes/layers.rs"]
mod tests;
