//! Step 3 (Evaluate): every node's values, transform and content at one
//! frame, compositions at their nodes' own time; or at one moment of a
//! motion-blur shutter, where what changes by jumps is read as the
//! shutter's frame sees it ([`Moment`]).

use std::sync::Arc;

use kurbo::{Affine, Rect, Vec2};
use nakkash_format::property::{PROPERTIES, Prop, PropertySpec};
use nakkash_format::units::Time;
use nakkash_format::value::ValueType;
use nakkash_format::{AutoOrient, Value};
use tracing::instrument;

use crate::animate::{self, AnimatorState, COUNTS, Parts, Turns};
use crate::clock;
use crate::shadow::Caster;
use crate::shape::{self, ShapeDraw};
use crate::space::{self, View};
use crate::{
    CompGraph, ContentState, FrameState, ItemNode, ItemState, Light, Node, NodeContent, NodeState,
    PropertyTrack, SceneGraph, TextNode, Timing,
};
use nakkash_format::item::props;

/// A time a scene is evaluated at: a frame, or a moment of the motion-blur
/// shutter open around one ([D57]).
///
/// A moment sees what moves without jumps as it is at the moment, and what
/// changes by jumps as the shutter's frame sees it, so motion blur never
/// blends two values a jump keeps apart:
///
/// - a track's value never crosses a jump between the frame and the moment
///   ([`Track::sample_near`]): the end of a held span, a step, two keys on
///   one frame;
/// - a text's keyed words ([D92]) are the frame's;
/// - a video shows the frame's frame of its clip.
///
/// [D57]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D057-motion-blur-samples-a-layer-motion-over-the-shutter.md
/// [D92]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D092-a-text-layer-words-may-be-keyed.md
/// [`Track::sample_near`]: crate::Track::sample_near
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// When it is, in frames; it may be fractional.
    pub frame: f64,
    /// The frame whose shutter it is a moment of, in frames of the same
    /// clock; `frame` itself for a frame.
    pub anchor: f64,
}

impl Moment {
    /// The frame `frame` itself.
    pub const fn at(frame: f64) -> Moment {
        Moment {
            frame,
            anchor: frame,
        }
    }

    /// The same moment on a node's own clock.
    fn local(self, timing: &Timing) -> Moment {
        self.map(|frame| timing.local(frame))
    }

    /// The moment with its time and its anchor's each changed by `f`.
    pub(crate) fn map(self, f: impl Fn(f64) -> f64) -> Moment {
        Moment {
            frame: f(self.frame),
            anchor: f(self.anchor),
        }
    }
}

/// Evaluates every node of `graph` at `frame`, which may be fractional (sub-frame samples).
pub fn evaluate(graph: &SceneGraph, frame: f64) -> FrameState {
    evaluate_at(graph, Moment::at(frame))
}

/// Evaluates every node of `graph` at `moment`.
// `trace`: it runs per frame, and costs one cached level check when disabled.
#[instrument(level = "trace", skip(graph))]
pub fn evaluate_at(graph: &SceneGraph, moment: Moment) -> FrameState {
    evaluate_nodes(graph, &graph.root, moment)
}

/// Evaluates the composition at `index` of `graph.comps` at its own `frame`.
///
/// # Panics
/// If `index` is not a composition of `graph`.
pub fn evaluate_comp(graph: &SceneGraph, index: usize, frame: f64) -> FrameState {
    evaluate_comp_at(graph, index, Moment::at(frame))
}

/// Evaluates the composition at `index` of `graph.comps` at `moment` of
/// its own clock.
///
/// # Panics
/// If `index` is not a composition of `graph`.
pub fn evaluate_comp_at(graph: &SceneGraph, index: usize, moment: Moment) -> FrameState {
    evaluate_nodes(graph, &graph.comps[index], moment)
}

/// The state of the nodes of `comp`, one canvas, at `moment` of its clock.
fn evaluate_nodes(graph: &SceneGraph, comp: &CompGraph, moment: Moment) -> FrameState {
    let (nodes, fps) = (comp.nodes.as_slice(), comp.fps);
    let frame = moment.frame;
    let mut values: Vec<Vec<Value>> = nodes.iter().map(|n| values(n, moment, fps)).collect();
    let mut world: Vec<Option<Placed>> = vec![None; nodes.len()];
    let camera = camera(comp, frame);
    let mut ridden = vec![false; nodes.len()];
    let turning = Turning::of(comp, camera, moment, &mut values, &mut world, &mut ridden);
    for i in 0..nodes.len() {
        settle(&turning, &mut values, &mut world, &mut ridden, i);
    }
    pose(comp, &turning, &mut values, &mut world, None);
    for i in 0..nodes.len() {
        place(&turning, &values, &mut world, i);
    }
    let view = view_of(comp, camera, &values, &world);
    let lights = lights_of(comp, camera, frame, &values, &world);
    let at = At {
        graph,
        comp,
        view: &view,
        camera,
        moment,
    };
    let mut nodes: Vec<NodeState> = values
        .into_iter()
        .zip(world)
        .enumerate()
        .map(|(i, (values, world))| {
            let world = world.expect("every transform is computed");
            node_state(at, i, values, world, Need::Draw)
        })
        .collect();
    // Corner pins rest on where other nodes land, so they are resolved
    // once every node is placed.
    let pins = crate::pin::of_frame(graph, comp, &nodes);
    for (node, pins) in nodes.iter_mut().zip(pins) {
        node.pins = pins;
    }
    let casters = crate::shadow::casters(&lights, &nodes);
    FrameState {
        frame,
        fps,
        nodes,
        view,
        lights,
        casters,
    }
}

/// How much of a node a motion-blur moment needs ([`evaluate_node_at`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Need {
    /// Everything its canvas's evaluation holds of it, a composition
    /// node's own composition too: what a layer drawn afresh at each
    /// moment reads.
    Draw,
    /// Everything but a composition node's own composition, which is left
    /// unevaluated (`ContentState::Comp(index, None)`): what a layer drawn
    /// once and moved reads at each moment, its transform, plane, box and
    /// corner pins.
    Place,
}

/// One node of a canvas at one moment, as [`evaluate_node_at`] evaluates
/// it.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeMoment {
    /// The node, as its canvas's whole evaluation has it (but for what
    /// [`Need::Place`] leaves out).
    pub node: NodeState,
    /// The camera its canvas is seen through then.
    pub view: View,
    /// The lights that shade its canvas's 3D nodes then, as
    /// [`FrameState::lights`] holds them.
    pub lights: Vec<Light>,
    /// What casts shadows on its canvas then, as [`FrameState::casters`]
    /// holds them.
    pub casters: Vec<Caster>,
}

/// Node `i` of a canvas evaluated at `moment` of the canvas's clock, and
/// the canvas's camera then: the root's canvas when `comp` is `None`,
/// else the composition at that index of `graph.comps`.
///
/// It evaluates only what the node depends on: the values and places of
/// the node, its parents, the camera and its lights and their parents,
/// and the nodes its
/// corner pins rest on and their parents, and, where a light casts
/// shadows, what casts them, each with the nodes whose
/// outlines it rides and theirs in turn ([D158]), and the node's own
/// content. Each
/// is computed as [`evaluate_at`] and [`evaluate_comp_at`] compute it, so
/// the node and the view are those of the whole canvas's evaluation, bit
/// for bit, but for a composition node's own composition under
/// [`Need::Place`]. Motion blur reads one node at each of its moments; the
/// whole canvas would evaluate every other node's shapes, words and
/// compositions too ([D90]).
///
/// [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
/// [D158]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md
///
/// # Panics
/// If `comp` is not a composition of `graph`, or `i` not a node of the
/// canvas.
pub fn evaluate_node_at(
    graph: &SceneGraph,
    comp: Option<usize>,
    moment: Moment,
    i: usize,
    need: Need,
) -> NodeMoment {
    let canvas = comp.map_or(&graph.root, |index| &graph.comps[index]);
    let nodes = canvas.nodes.as_slice();
    let frame = moment.frame;
    let camera = camera(canvas, frame);
    let pivots: Vec<usize> = nodes[i]
        .pivots
        .iter()
        .flatten()
        .flat_map(|corners| corners.iter().copied())
        .collect();
    // The nodes whose values are read: each of those placed, their
    // parents, which place them, and the nodes whose outlines they ride.
    let mut read = vec![false; nodes.len()];
    let mark = |read: &mut [bool], start: usize| reads(nodes, read, start);
    // A canvas with no light reads none, so a node is read as before.
    let lit = nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| matches!(node.content, NodeContent::Light(_)))
        .map(|(k, _)| k);
    let casting = lit
        .clone()
        .any(|k| crate::shadow::casts(&values(&nodes[k], moment, canvas.fps)));
    let casters: Vec<usize> = match casting {
        true => (0..nodes.len())
            .filter(|&k| Caster::may_be(&nodes[k]))
            .collect(),
        false => Vec::new(),
    };
    for start in std::iter::once(i)
        .chain(casters.iter().copied())
        .chain(camera)
        .chain(lit)
        .chain(pivots.iter().copied())
    {
        mark(&mut read, start);
    }
    // A bone a chain turns is posed from the chain's target and pole and
    // both its bones, which may hang from other chains: read those too,
    // until nothing more is read.
    let mut more = true;
    while more {
        more = false;
        for chain in &canvas.chains {
            if read[chain.upper] || read[chain.lower] {
                for start in [chain.lower, chain.target].into_iter().chain(chain.pole) {
                    more |= mark(&mut read, start);
                }
            }
        }
    }
    let mut values: Vec<Vec<Value>> = nodes
        .iter()
        .zip(&read)
        .map(|(node, &read)| match read {
            true => values(node, moment, canvas.fps),
            false => Vec::new(),
        })
        .collect();
    let mut world: Vec<Option<Placed>> = vec![None; nodes.len()];
    let mut ridden = vec![false; nodes.len()];
    let turning = Turning::of(canvas, camera, moment, &mut values, &mut world, &mut ridden);
    for (k, _) in read.iter().enumerate().filter(|(_, read)| **read) {
        settle(&turning, &mut values, &mut world, &mut ridden, k);
    }
    pose(canvas, &turning, &mut values, &mut world, Some(&read));
    for (k, _) in read.iter().enumerate().filter(|(_, read)| **read) {
        place(&turning, &values, &mut world, k);
    }
    let view = view_of(canvas, camera, &values, &world);
    let lights = lights_of(canvas, camera, frame, &values, &world);
    let at = At {
        graph,
        comp: canvas,
        view: &view,
        camera,
        moment,
    };
    let state = |k: usize, need: Need| {
        let placed = world[k].expect("every node read is placed");
        node_state(at, k, values[k].clone(), placed, need)
    };
    let mut node = state(i, need);
    if crate::pin::has_pin(&node) {
        // A pin reads where its pivots land, which no pivot's own
        // composition changes.
        let landed: Vec<(usize, NodeState)> =
            pivots.iter().map(|&k| (k, state(k, Need::Place))).collect();
        let of = |k: usize| match k == i {
            true => &node,
            false => {
                &landed
                    .iter()
                    .find(|(at, _)| *at == k)
                    .expect("every pivot is evaluated")
                    .1
            }
        };
        let pins = crate::pin::pins(graph, canvas, &nodes[i], &of, i);
        node.pins = pins;
    }
    let cast: Vec<NodeState> = casters.iter().map(|&k| state(k, Need::Place)).collect();
    let casters = crate::shadow::casters(&lights, &cast);
    NodeMoment {
        node,
        view,
        lights,
        casters,
    }
}

/// Where and when nodes are evaluated: the canvas `comp` of `graph`, seen
/// through `view`, at `moment` of its clock.
#[derive(Clone, Copy)]
struct At<'a> {
    graph: &'a SceneGraph,
    comp: &'a CompGraph,
    view: &'a View,
    /// The camera node `view` is through, `None` for the default view.
    camera: Option<usize>,
    moment: Moment,
}

/// Whether another node of `nodes` reads node `i`'s drawing, as its matte
/// or by an effect: a hidden node read so is still drawn, into the mask or
/// for the effect.
fn read_by_another(nodes: &[Node], i: usize) -> bool {
    nodes
        .iter()
        .any(|n| n.matte.is_some_and(|(source, _)| source == i) || n.inputs.contains(&Some(i)))
}

/// The state of node `i` of `at.comp` at `at.moment`, from its `values`
/// and its place `world` then; its corner pins are left empty, to be
/// resolved once the nodes they rest on are placed.
fn node_state(at: At<'_>, i: usize, values: Vec<Value>, world: Placed, need: Need) -> NodeState {
    let At {
        graph,
        comp,
        view,
        camera,
        moment,
    } = at;
    let (node, fps, frame) = (&comp.nodes[i], comp.fps, moment.frame);
    let matte = read_by_another(&comp.nodes, i);
    let local = clock::held(node, moment.local(&node.timing), fps);
    let remap = |values: &[Value]| {
        values[Prop::REMAP.index()]
            .as_number()
            .expect("remap is a number")
    };
    // What its content shows: its own frame, or the time it remaps
    // to, at the moment and at its anchor.
    let content = Moment {
        frame: node.timing.content(local.frame, remap(&values), fps),
        anchor: match moment.frame == moment.anchor {
            true => node.timing.content(local.anchor, remap(&values), fps),
            false => {
                let at_anchor = sample(PROPERTIES, &node.tracks, Moment::at(local.anchor));
                node.timing.content(local.anchor, remap(&at_anchor), fps)
            }
        },
    };
    // Outside its span, or while its composition is seen through a camera
    // it is not seen through ([D133]), it is not shown.
    //
    // [D133]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D133-a-layer-may-be-seen-through-some-cameras-only.md
    let mut shown = node.timing.shows_in(frame, comp.duration_frames) && node.seen.through(camera);
    let content = match &node.content {
        NodeContent::Text {
            text,
            keys,
            animators,
            gradient,
            path,
        } => {
            // Animators count the parts of the words shown now.
            // Keyed words change by jumps: a moment shows the
            // anchor's.
            let text = crate::text::shown(text, keys, local.anchor);
            // Text set along a mask stands where its outline is now
            // ([D302]); one of no length sets it on straight lines.
            //
            // [D302]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D302-text-may-be-set-along-one-of-its-layer-masks.md
            let along = path.as_ref().and_then(|mask| {
                let outline = crate::ride::mask_outline(mask, local);
                crate::along::Along::new(&outline, text.content.whole.path.reverse)
            });
            ContentState::Text {
                text: match gradient {
                    Some(gradient) => Arc::new(recolored(text, gradient, local)),
                    None => text.clone(),
                },
                glyphs: match animators.is_empty() && along.is_none() {
                    true => Vec::new(),
                    false => {
                        let animators: Vec<AnimatorState> = animators
                            .iter()
                            .zip(items_at(animators, local))
                            .map(|(node, item)| AnimatorState {
                                turns: turns(node, &item, &text.parts, local, fps),
                                item,
                                applies: node.written.clone(),
                                time: local.frame / fps,
                            })
                            .collect();
                        animate::glyph_states(text, &text.parts, &animators, along.as_ref())
                    }
                },
            }
        }
        NodeContent::Rect(r) => ContentState::Rect(*r),
        NodeContent::Shapes(items) => ContentState::Shapes(shape::draws(items, local, fps)),
        NodeContent::Comp(index) => {
            let inner_comp = &graph.comps[*index];
            // The node's own time, in seconds, is the composition's, on
            // its frames as any time in seconds is ([D282]): a remap to
            // 0.208333…s of a 30 fps list is 6.249999999999999 of its
            // frames, and frame 5 of a 24 fps composition, where a hold
            // key on that frame applies.
            //
            // [D282]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D282-seconds-within-a-millionth-of-a-second-of-a-frame-are-on-it.md
            let inner = content.map(|frame| Time::Seconds(frame / fps).to_frames(inner_comp.fps));
            // A remap may show the composition's very end, its last
            // moment included, as a layer's time cannot.
            shown &= match node.timing.remaps {
                true => (0.0..=inner_comp.duration_frames).contains(&inner.frame),
                false => (0.0..inner_comp.duration_frames).contains(&inner.frame),
            };
            let state = (shown && (!node.hidden || matte) && need == Need::Draw)
                .then(|| Box::new(evaluate_comp_at(graph, *index, inner)));
            ContentState::Comp(*index, state)
        }
        NodeContent::Image(image) => ContentState::Image(Arc::clone(image)),
        // A clip's frames change by jumps: a moment shows the
        // anchor's.
        NodeContent::Video(video) => ContentState::Video {
            video: Arc::clone(video),
            seconds: content.anchor / fps,
        },
        NodeContent::Audio(_) => ContentState::Audio,
        NodeContent::Pivot => ContentState::Pivot,
        NodeContent::Bone(_) => ContentState::Bone,
        NodeContent::Camera { .. } => ContentState::Camera,
        NodeContent::Light(_) => ContentState::Light,
        NodeContent::Sphere { .. } => ContentState::Sphere,
        NodeContent::Filter => ContentState::Filter,
    };
    let local_bounds = match &content {
        ContentState::Text { text, glyphs } if !glyphs.is_empty() => {
            text.with_boxes(animate::bounds(text, glyphs))
        }
        // Keyed words cover the lines shown now; a text's own
        // words cover its box.
        ContentState::Text { text, .. } => text.with_boxes(text.layout.bounds()),
        // A sphere's radius animates, and its box with it.
        ContentState::Sphere => {
            let r = values[Prop::RADIUS.index()]
                .as_number()
                .expect("radius is a number");
            Rect::new(-r, -r, r, r)
        }
        ContentState::Shapes(draws) => draws
            .iter()
            .map(ShapeDraw::bounds)
            .reduce(|a, b| a.union(b))
            .unwrap_or(Rect::ZERO),
        _ => node.bounds,
    };
    NodeState {
        id: node.id.clone(),
        values,
        transform: world.flat,
        space: world.space,
        plane: match &node.content {
            NodeContent::Camera { .. } | NodeContent::Light(_) => None,
            _ => world.space.map(|space| view.plane(space)),
        },
        shown,
        hidden: node.hidden,
        content,
        own_box: node.bounds,
        local_bounds,
        fill: node.fill,
        mask: items_at(&node.mask, local),
        fx: items_at(&node.fx, local),
        finish: items_at(&node.finish, local),
        seconds: local.frame / fps,
        pins: Vec::new(),
    }
}

/// The camera node `comp` is seen through at `frame`: its last camera node
/// that shows, if any.
fn camera(comp: &CompGraph, frame: f64) -> Option<usize> {
    comp.nodes.iter().rposition(|node| {
        matches!(node.content, NodeContent::Camera { .. })
            && !node.hidden
            && node.timing.shows_in(frame, comp.duration_frames)
    })
}

/// The view through `camera`, a node of `comp` whose values and place are
/// computed, or the default camera.
fn view_of(
    comp: &CompGraph,
    camera: Option<usize>,
    values: &[Vec<Value>],
    world: &[Option<Placed>],
) -> View {
    camera.map_or_else(
        || View::default_for(comp.width, comp.height),
        |i| {
            let number = |prop: Prop| {
                values[i][prop.index()]
                    .as_number()
                    .expect("a number property")
            };
            let zoom = number(Prop::ZOOM);
            let space = world[i]
                .and_then(|placed| placed.space)
                .expect("a camera is placed in space");
            View::camera(space, zoom, comp.width, comp.height)
                .with_dof(space::Dof {
                    focus_distance: number(Prop::FOCUS_DISTANCE),
                    aperture: number(Prop::APERTURE),
                    blur_level: number(Prop::BLUR_LEVEL),
                })
                .with_depths(space::Depths {
                    near: number(Prop::NEAR),
                    opaque: number(Prop::OPAQUE_AT),
                    clear: number(Prop::CLEAR_AT),
                })
        },
    )
}

/// The lights of `comp` at `frame` ([D159]): each light node that is not
/// hidden, shows in its span and is seen through `camera`, placed by its
/// computed `values` and `world`, in paint order.
///
/// [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
fn lights_of(
    comp: &CompGraph,
    camera: Option<usize>,
    frame: f64,
    values: &[Vec<Value>],
    world: &[Option<Placed>],
) -> Vec<Light> {
    comp.nodes
        .iter()
        .enumerate()
        .filter_map(|(i, node)| {
            let NodeContent::Light(light) = &node.content else {
                return None;
            };
            let shows = !node.hidden
                && node.timing.shows_in(frame, comp.duration_frames)
                && node.seen.through(camera);
            let space = world[i]
                .and_then(|placed| placed.space)
                .expect("a light is placed in space");
            shows.then(|| Light::placed(light.kind, light.falloff, &values[i], space))
        })
        .collect()
}

/// `text` with the colours its gradient has at `local`: those of the `stop`
/// items of `gradient`, in order of where they are then ([D457]).
///
/// [D457]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D457-the-rest-of-the-titles-of-a-drp.md
fn recolored(text: &TextNode, gradient: &ItemNode, local: Moment) -> TextNode {
    let stops = items_at(&gradient.items, local);
    let mut stops: Vec<(f64, [f64; 4])> = stops
        .iter()
        .map(|stop| {
            let [r, g, b, a] = stop.color(props::STOP_COLOR);
            let offset = stop.number(props::STOP_OFFSET).clamp(0.0, 1.0);
            let opacity = stop.number(props::STOP_OPACITY).clamp(0.0, 1.0);
            (offset, [r, g, b, a * opacity])
        })
        .collect();
    stops.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    let mut text = text.clone();
    if let Some(gradient) = &mut text.content.whole.gradient {
        gradient.stops = stops;
    }
    text
}

/// Items at a moment `local` of a node's own clock.
pub(crate) fn items_at(items: &[ItemNode], local: Moment) -> Vec<ItemState> {
    items
        .iter()
        .map(|item| ItemState {
            kind: item.kind,
            id: item.id.clone(),
            values: sample(item.kind.registry.rows, &item.tracks, local),
            mix: item.mix.as_ref().map_or(1.0, |track| {
                track
                    .sample_near(local.frame, local.anchor, ValueType::Number)
                    .as_number()
                    .expect("mix is a number")
                    .clamp(0.0, 1.0)
            }),
            settings: item.settings.clone(),
            items: items_at(&item.items, local),
            integrals: item.integrals.clone(),
        })
        .collect()
}

/// A staggered animator as each part sees it at `local`: as it was each
/// part's wait earlier, and at what time of the layer's own, in seconds of
/// `fps` frames. The stagger, order and seed are read at `local`.
fn turns(
    node: &ItemNode,
    item: &ItemState,
    parts: &Parts,
    local: Moment,
    fps: f64,
) -> Option<Turns> {
    let stagger = item.number(props::ANIMATOR_STAGGER);
    if stagger <= 0.0 {
        return None;
    }
    let by = COUNTS
        .iter()
        .position(|c| *c == item.setting("by"))
        .expect("every count has a row");
    let waits = animate::waits(
        item.setting("order"),
        item.number(props::ANIMATOR_SEED),
        parts.counts[by],
    );
    let (parts, times) = waits
        .into_iter()
        .map(|wait| {
            let earlier = local.map(|frame| frame - wait * stagger);
            let mut seen = items_at(std::slice::from_ref(node), earlier);
            let seen = seen.pop().expect("one item in, one out");
            (seen, earlier.frame / fps)
        })
        .unzip();
    Some(Turns { by, parts, times })
}

/// The values of every node of `comp` at `moment` of its clock, its
/// rides added and its chains posed: what [`evaluate_comp_at`] reads them from, without the
/// rest of each node's state.
pub(crate) fn posed_values(comp: &CompGraph, moment: Moment) -> Vec<Vec<Value>> {
    let mut values: Vec<Vec<Value>> = comp
        .nodes
        .iter()
        .map(|n| values(n, moment, comp.fps))
        .collect();
    let mut world: Vec<Option<Placed>> = vec![None; comp.nodes.len()];
    let camera = camera(comp, moment.frame);
    let mut ridden = vec![false; comp.nodes.len()];
    let turning = Turning::of(comp, camera, moment, &mut values, &mut world, &mut ridden);
    for i in 0..comp.nodes.len() {
        settle(&turning, &mut values, &mut world, &mut ridden, i);
    }
    pose(comp, &turning, &mut values, &mut world, None);
    values
}

/// Poses each chain of `comp` in turn, those whose lower bone is `read`
/// when only some nodes are: writes the bones' `rotate`, and the upper
/// bone's `scale`, from what the solver gives ([D127]), placing in `world`
/// what each chain reads.
///
/// The chains come in solve order, so whatever a chain reads is placed
/// from values no later chain changes, and placing it now caches the place
/// the whole frame uses. The camera and what it hangs from are placed
/// before, by `turning`, and so are the outlines layers ride and what
/// riders hang from ([`settle`]); validation keeps all of them off every
/// chain's bones.
/// A chain under a parent that flattens it to a line or a point has no
/// space to solve in, and keeps its keyed turns.
///
/// [D127]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md
fn pose(
    comp: &CompGraph,
    turning: &Turning<'_>,
    values: &mut [Vec<Value>],
    world: &mut [Option<Placed>],
    read: Option<&[bool]>,
) {
    let nodes = comp.nodes.as_slice();
    let bone = |k: usize| match nodes[k].content {
        NodeContent::Bone(bone) => bone,
        _ => unreachable!("validation keeps chains to bones"),
    };
    let point = |values: &[Vec<Value>], k: usize, prop: Prop| {
        let [x, y] = values[k][prop.index()]
            .as_point()
            .expect("a point property");
        kurbo::Point::new(x, y)
    };
    for chain in &comp.chains {
        if read.is_some_and(|read| !read[chain.lower]) {
            continue;
        }
        let above = nodes[chain.upper].parent.map_or(Affine::IDENTITY, |p| {
            let parent = place(turning, values, world, p);
            parent.space.map_or(parent.flat, space::flatten)
        });
        let det = above.determinant();
        if det == 0.0 || !det.is_finite() {
            continue;
        }
        let into = above.inverse();
        // Where a node's anchor lands, in the upper bone's parent's space.
        let mut landed = |k: usize| {
            let placed = place(turning, values, world, k);
            let flat = placed.space.map_or(placed.flat, space::flatten);
            into * (flat * point(values, k, Prop::ANCHOR))
        };
        let target = landed(chain.target);
        let pole = chain.pole.map(&mut landed);
        let (upper, lower) = (bone(chain.upper), bone(chain.lower));
        let solved = crate::rig::solve(&crate::rig::Reach {
            root: point(values, chain.upper, Prop::POSITION),
            joint: point(values, chain.lower, Prop::POSITION)
                - point(values, chain.upper, Prop::ANCHOR),
            length: lower.length,
            target,
            pole,
            bend: chain.bend,
            stretch: chain.stretch,
            upper_limit: upper.limit,
            lower_limit: lower.limit,
        });
        values[chain.upper][Prop::ROTATE.index()] = Value::Number(solved.upper);
        values[chain.upper][Prop::SCALE.index()] = Value::Point([solved.stretch, 1.0]);
        values[chain.lower][Prop::ROTATE.index()] = Value::Number(solved.lower);
    }
}

/// One node's values at the parent's `moment`, sampled at its own time.
fn values(node: &Node, moment: Moment, fps: f64) -> Vec<Value> {
    let local = clock::held(node, moment.local(&node.timing), fps);
    sample(PROPERTIES, &node.tracks, local)
}

/// The value of each of `rows` from its track at `local`, each component
/// clamped to its row's range.
pub(crate) fn sample(rows: &[PropertySpec], tracks: &[PropertyTrack], local: Moment) -> Vec<Value> {
    // `zip` would silently drop a missing track, so check the invariant.
    debug_assert_eq!(tracks.len(), rows.len());
    rows.iter()
        .zip(tracks)
        .map(|(spec, track)| {
            let value = track.sample_near(local.frame, local.anchor, spec.ty);
            // A custom curve may spring past its target; opacity must not.
            match spec.range {
                None => value,
                Some((lo, hi)) => {
                    let clamped: Vec<f64> =
                        value.components().iter().map(|v| v.clamp(lo, hi)).collect();
                    value.with_components(&clamped)
                }
            }
        })
        .collect()
}

/// Where a node is: flat on the canvas and, for a 3D node, in space.
#[derive(Debug, Clone, Copy)]
struct Placed {
    /// To the canvas; a 3D node's plane seen straight on.
    flat: Affine,
    /// To the composition's space, for a 3D node or camera.
    space: Option<glam::DMat4>,
}

/// What the nodes of one canvas turn by themselves by ([D129]): their own
/// motion, read from their tracks around the moment, and where the camera
/// they may face is.
///
/// [D129]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D129-a-layer-may-turn-by-itself-along-its-path-or-to-face-the.md
struct Turning<'a> {
    /// The canvas, which a rider's heading evaluates again around the
    /// moment.
    comp: &'a CompGraph,
    nodes: &'a [Node],
    moment: Moment,
    /// Its canvas's frames a second, which a node's held time steps on.
    fps: f64,
    /// Where the camera is in the composition's space; `None` while the
    /// camera itself and the nodes it hangs from are placed, which do not
    /// turn to face it.
    eye: Option<glam::DVec3>,
}

impl<'a> Turning<'a> {
    /// The turning of `comp`'s nodes at `moment`, seen through `camera`
    /// (its node, or the default camera): the camera and its parents are
    /// placed first, into `world`, to find where it is, after the rides
    /// they and the outlines they ride take, in `values` ([`settle`]).
    fn of(
        comp: &'a CompGraph,
        camera: Option<usize>,
        moment: Moment,
        values: &mut [Vec<Value>],
        world: &mut [Option<Placed>],
        ridden: &mut [bool],
    ) -> Turning<'a> {
        let mut turning = Turning {
            comp,
            nodes: &comp.nodes,
            moment,
            fps: comp.fps,
            eye: None,
        };
        let eye = match camera {
            Some(i) => {
                settle(&turning, values, world, ridden, i);
                place(&turning, values, world, i)
                    .space
                    .expect("a camera is placed in space")
                    .w_axis
                    .truncate()
            }
            None => {
                let default = View::default_for(comp.width, comp.height);
                default.matrix.inverse().w_axis.truncate()
            }
        };
        turning.eye = Some(eye);
        turning
    }

    /// How node `i`, at `values` under `above`, turns by itself before its
    /// orientation, if it does: a 3D node or a camera by a turn of space,
    /// whose Z then points along its path or away from the camera.
    fn turn(&self, i: usize, values: &[Value], above: glam::DMat4) -> Option<glam::DMat4> {
        let node = &self.nodes[i];
        let at = || {
            let [x, y] = values[Prop::POSITION.index()]
                .as_point()
                .expect("a point property");
            let z = values[Prop::Z.index()]
                .as_number()
                .expect("a number property");
            glam::DVec3::new(x, y, z)
        };
        match node.auto_orient {
            AutoOrient::Off => None,
            AutoOrient::Path => {
                let heading = self.heading(i, true)?;
                space::aim(glam::DVec3::ZERO, heading)
            }
            AutoOrient::Camera => {
                // The camera seen from the node's parent, whose space its
                // position is in.
                let eye = above.inverse().transform_point3(self.eye?);
                space::aim(eye, at())
            }
        }
    }
}

impl Turning<'_> {
    /// The way node `i` moves at the moment, in its parent's space ([D129]),
    /// in depth too with `depth`.
    ///
    /// A node that rides an outline ([D158]) moves with the ride: the way
    /// is the change of where it rides, its canvas evaluated as far as the
    /// ride reads a [`HEADING_STEP`] of the canvas's frames either side
    /// ([`ridden_at`]), so an outline that moves or turns turns its rider
    /// too. Where that is no change, the way the outline runs where it
    /// sits, facing the way its `along-progress` last went (forwards if it
    /// never moves): a rider parked on its outline faces along it.
    ///
    /// [D129]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D129-a-layer-may-turn-by-itself-along-its-path-or-to-face-the.md
    /// [D158]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md
    fn heading(&self, i: usize, depth: bool) -> Option<glam::DVec3> {
        let node = &self.nodes[i];
        if node.along.is_none() {
            return heading(node, self.moment, self.fps, depth);
        }
        let seen = |way: glam::DVec3| match depth {
            true => way,
            false => glam::DVec3::new(way.x, way.y, 0.0),
        };
        let at = |frame: f64| {
            let moment = Moment {
                frame,
                anchor: self.moment.anchor,
            };
            ridden_at(self, i, moment)
        };
        let (before, _) = at(self.moment.frame - HEADING_STEP);
        let (after, _) = at(self.moment.frame + HEADING_STEP);
        if let Some(now) = seen(after - before).try_normalize() {
            return Some(now);
        }
        let (_, way) = at(self.moment.frame);
        seen(way * progress_way(node, self.moment, self.fps)).try_normalize()
    }
}

/// Puts node `start` and each node it hangs from on the outline it rides,
/// if it rides one and has not yet ([`ride`]), so that placing `start`
/// reads where they ride.
fn settle(
    turning: &Turning<'_>,
    values: &mut [Vec<Value>],
    world: &mut [Option<Placed>],
    ridden: &mut [bool],
    start: usize,
) {
    let mut at = Some(start);
    while let Some(k) = at {
        ride(turning, values, world, ridden, k);
        at = turning.nodes[k].parent;
    }
}

/// Node `k` on the outline it rides ([D158]): its position, and its depth
/// when it is 3D, grow by the point `along-progress` of the way along the
/// outline, taken into its parent's space, so its own position and depth
/// are offsets from the ride. Its parents and the outline's layer are
/// settled and placed first, so they are placed from their own rides.
/// Returns the point and the way the outline runs there, in that space;
/// `None` for a node that rides nothing or has ridden already.
///
/// [D158]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md
fn ride(
    turning: &Turning<'_>,
    values: &mut [Vec<Value>],
    world: &mut [Option<Placed>],
    ridden: &mut [bool],
    k: usize,
) -> Option<(glam::DVec3, glam::DVec3)> {
    let node = &turning.nodes[k];
    let along = node.along.as_ref()?;
    if std::mem::replace(&mut ridden[k], true) {
        return None;
    }
    if let Some(parent) = node.parent {
        settle(turning, values, world, ridden, parent);
    }
    settle(turning, values, world, ridden, along.node);
    let (point, way) = ride_point(turning, values, world, k);
    let own = &mut values[k];
    let [x, y] = own[Prop::POSITION.index()]
        .as_point()
        .expect("a point property");
    own[Prop::POSITION.index()] = Value::Point([x + point.x, y + point.y]);
    if node.three_d {
        let z = own[Prop::Z.index()].as_number().expect("a number property");
        own[Prop::Z.index()] = Value::Number(z + point.z);
    }
    Some((point, way))
}

/// The point node `k` rides to, and the way its outline runs there, in its
/// parent's space: the outline at the ridden node's own time, through that
/// node's place (its space for a 3D node; seen straight on for a flat
/// rider). Nothing, at the parent's origin, for an outline with no
/// segment or a parent that flattens its space to a line or a point.
fn ride_point(
    turning: &Turning<'_>,
    values: &[Vec<Value>],
    world: &mut [Option<Placed>],
    k: usize,
) -> (glam::DVec3, glam::DVec3) {
    let nodes = turning.nodes;
    let node = &nodes[k];
    let along = node.along.as_ref().expect("a node that rides");
    let ridden = &nodes[along.node];
    let local = clock::held(ridden, turning.moment.local(&ridden.timing), turning.fps);
    let progress = values[k][Prop::ALONG_PROGRESS.index()]
        .as_number()
        .expect("a number property");
    let none = (glam::DVec3::ZERO, glam::DVec3::ZERO);
    let Some((at, way)) = crate::ride::point_along(&along.outline(local), progress) else {
        return none;
    };
    let path = place(turning, values, world, along.node);
    let parent = node.parent.map(|p| place(turning, values, world, p));
    match node.three_d {
        true => {
            let above = parent.map_or(glam::DMat4::IDENTITY, |p| {
                p.space.unwrap_or_else(|| space::lift(p.flat))
            });
            let det = above.determinant();
            if det == 0.0 || !det.is_finite() {
                return none;
            }
            let from = path.space.unwrap_or_else(|| space::lift(path.flat));
            let into = above.inverse() * from;
            (
                into.transform_point3(glam::DVec3::new(at.x, at.y, 0.0)),
                into.transform_vector3(glam::DVec3::new(way.x, way.y, 0.0)),
            )
        }
        false => {
            let above = parent.map_or(Affine::IDENTITY, |p| p.space.map_or(p.flat, space::flatten));
            let det = above.determinant();
            if det == 0.0 || !det.is_finite() {
                return none;
            }
            let into = above.inverse() * path.flat;
            let (point, ahead) = (into * at, into * (at + way));
            (
                glam::DVec3::new(point.x, point.y, 0.0),
                glam::DVec3::new(ahead.x - point.x, ahead.y - point.y, 0.0),
            )
        }
    }
}

/// Where node `k`, which rides an outline, sits at `moment` in its
/// parent's space, its depth included, and the way the outline runs there:
/// its canvas evaluated at `moment` only as far as the ride reads, each
/// node as a frame evaluates it. Seen with the eye `turning` has: while the
/// camera itself is placed there is none, and the camera and what it rides
/// and hangs from never face it.
fn ridden_at(turning: &Turning<'_>, k: usize, moment: Moment) -> (glam::DVec3, glam::DVec3) {
    let (comp, nodes) = (turning.comp, turning.nodes);
    let camera = turning.eye.and_then(|_| camera(comp, moment.frame));
    let mut read = vec![false; nodes.len()];
    for start in std::iter::once(k).chain(camera) {
        reads(nodes, &mut read, start);
    }
    let mut values: Vec<Vec<Value>> = nodes
        .iter()
        .zip(&read)
        .map(|(node, &read)| match read {
            true => values(node, moment, comp.fps),
            false => Vec::new(),
        })
        .collect();
    let mut world: Vec<Option<Placed>> = vec![None; nodes.len()];
    let mut ridden = vec![false; nodes.len()];
    let around = match turning.eye {
        Some(_) => Turning::of(comp, camera, moment, &mut values, &mut world, &mut ridden),
        None => Turning {
            comp,
            nodes,
            moment,
            fps: comp.fps,
            eye: None,
        },
    };
    let way = ride(&around, &mut values, &mut world, &mut ridden, k)
        .map_or(glam::DVec3::ZERO, |(_, way)| way);
    let [x, y] = values[k][Prop::POSITION.index()]
        .as_point()
        .expect("a point property");
    let z = values[k][Prop::Z.index()]
        .as_number()
        .expect("a number property");
    (glam::DVec3::new(x, y, z), way)
}

/// Which way node `k`'s `along-progress` goes at `moment`: 1 forwards, −1
/// backwards; where it holds, the way it last went, else the way it next
/// goes, else forwards.
fn progress_way(node: &Node, moment: Moment, fps: f64) -> f64 {
    let local = clock::held(node, moment.local(&node.timing), fps);
    let track = &node.tracks[Prop::ALONG_PROGRESS.index()];
    let at = |frame: f64| {
        track
            .sample_near(frame, local.anchor, ValueType::Number)
            .as_number()
            .expect("a number property")
    };
    let keys = key_frames(track);
    let first = keys.iter().copied().reduce(f64::min);
    let last = keys.iter().copied().reduce(f64::max);
    let now = local.frame;
    let changes = [
        Some(at(now + HEADING_STEP) - at(now - HEADING_STEP)),
        first.map(|first| at(now) - at(first.min(now))),
        last.map(|last| at(last.max(now)) - at(now)),
    ];
    match changes.into_iter().flatten().find(|change| *change != 0.0) {
        Some(change) if change < 0.0 => -1.0,
        _ => 1.0,
    }
}

/// Marks in `read` node `start` and what placing it reads: its parents and
/// the nodes whose outlines they ride, and theirs in turn. Whether it
/// marked any node not marked before.
fn reads(nodes: &[Node], read: &mut [bool], start: usize) -> bool {
    let mut stack = vec![start];
    let mut marked = false;
    while let Some(k) = stack.pop() {
        if std::mem::replace(&mut read[k], true) {
            continue;
        }
        marked = true;
        stack.extend(nodes[k].parent);
        stack.extend(nodes[k].along.as_ref().map(|ride| ride.node));
    }
    marked
}

/// The way `node` moves at `moment`, in its parent's space: the change of
/// its position (and of its depth, with `depth`) a frame either side. Where
/// it stands still, the way it last moved, else the way it next moves,
/// which keeps it turned as its path ends or before it starts, as a path's
/// tangent at its end does. `None` for a node that never moves.
fn heading(node: &Node, moment: Moment, fps: f64, depth: bool) -> Option<glam::DVec3> {
    let local = clock::held(node, moment.local(&node.timing), fps);
    let track = |prop: Prop| &node.tracks[prop.index()];
    let position = track(Prop::POSITION);
    let z = track(Prop::Z);
    let at = |frame: f64| {
        let [x, y] = position
            .sample_near(frame, local.anchor, ValueType::Point)
            .as_point()
            .expect("a point property");
        let z = match depth {
            true => z
                .sample_near(frame, local.anchor, ValueType::Number)
                .as_number()
                .expect("a number property"),
            false => 0.0,
        };
        glam::DVec3::new(x, y, z)
    };
    let way = |from: f64, to: f64| (at(to) - at(from)).try_normalize();
    if let Some(now) = way(local.frame - HEADING_STEP, local.frame + HEADING_STEP) {
        return Some(now);
    }
    // The frames its motion can change at: its keys.
    let mut keys: Vec<f64> = [position, z].into_iter().flat_map(key_frames).collect();
    keys.sort_by(f64::total_cmp);
    keys.dedup();
    let before = keys
        .iter()
        .rev()
        .filter(|&&k| k <= local.frame)
        .find_map(|&k| way(k - HEADING_STEP, k));
    before.or_else(|| {
        keys.iter()
            .filter(|&&k| k >= local.frame)
            .find_map(|&k| way(k, k + HEADING_STEP))
    })
}

/// How far either side of a moment its heading is read, in frames: close
/// enough to be the path's tangent, far enough to move every curve.
const HEADING_STEP: f64 = 1.0 / 64.0;

/// The frames of `track`'s keys.
fn key_frames(track: &PropertyTrack) -> Vec<f64> {
    match track {
        PropertyTrack::Whole(track) => track.keys().iter().map(|key| key.frame).collect(),
        PropertyTrack::Split(tracks) => tracks
            .iter()
            .flat_map(|track| track.keys().iter().map(|key| key.frame))
            .collect(),
    }
}

/// Node `i`'s place, its parents' first. Validation rules out parent
/// cycles, so the recursion ends.
///
/// A 3D node under a flat parent moves with the parent's transform lifted
/// into space; a flat node under a 3D parent moves with the parent seen
/// straight on, without its depth. A node that turns by itself turns as
/// `turning` says ([D129]).
///
/// [D129]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D129-a-layer-may-turn-by-itself-along-its-path-or-to-face-the.md
fn place(
    turning: &Turning<'_>,
    values: &[Vec<Value>],
    world: &mut [Option<Placed>],
    i: usize,
) -> Placed {
    if let Some(done) = world[i] {
        return done;
    }
    let nodes = turning.nodes;
    let parent = nodes[i].parent.map(|p| place(turning, values, world, p));
    let node = &nodes[i];
    let placed = match (node.three_d, &node.content) {
        (true, content) => {
            let above = parent.map_or(glam::DMat4::IDENTITY, |p| {
                p.space.unwrap_or_else(|| space::lift(p.flat))
            });
            let turn = turning.turn(i, &values[i], above);
            let own = match (content, turn) {
                (NodeContent::Camera { .. } | NodeContent::Light(_), Some(turn)) => {
                    space::camera_turned(&values[i], turn)
                }
                (NodeContent::Camera { aim }, None) => space::camera_matrix(&values[i], *aim),
                // A light is placed as a camera is: its position, its turn
                // towards its target, then its own turns.
                (NodeContent::Light(light), None) => space::camera_matrix(&values[i], light.aim),
                (_, turn) => space::oriented_matrix(&values[i], turn),
            };
            let matrix = above * own;
            Placed {
                flat: space::flatten(matrix),
                space: Some(matrix),
            }
        }
        (false, _) => {
            let above = parent.map_or(Affine::IDENTITY, |p| p.space.map_or(p.flat, space::flatten));
            // A flat node turns in its plane: its X axis along its path.
            let turn = match node.auto_orient {
                AutoOrient::Path => turning
                    .heading(i, false)
                    .map(|way| way.y.atan2(way.x).to_degrees()),
                AutoOrient::Off | AutoOrient::Camera => None,
            };
            Placed {
                flat: above * oriented_transform(&values[i], turn),
                space: None,
            }
        }
    };
    world[i] = Some(placed);
    placed
}

/// A node's own transform from its values, one per property in registry
/// order: move its anchor to the origin, scale, turn clockwise, then move the
/// anchor to its position.
///
/// # Panics
/// If `values` does not follow the registry's types.
pub fn local_transform(values: &[Value]) -> Affine {
    oriented_transform(values, None)
}

/// A node's own transform from its values, as [`local_transform`], its
/// rotation grown by `turn` degrees when it turns along its path ([D129]).
///
/// [D129]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D129-a-layer-may-turn-by-itself-along-its-path-or-to-face-the.md
///
/// # Panics
/// If `values` does not follow the registry's types.
pub fn oriented_transform(values: &[Value], turn: Option<f64>) -> Affine {
    let point = |prop: Prop| {
        let [x, y] = values[prop.index()].as_point().expect("a point property");
        Vec2::new(x, y)
    };
    let rotate = values[Prop::ROTATE.index()]
        .as_number()
        .expect("a number property");
    let rotate = match turn {
        Some(turn) => rotate + turn,
        None => rotate,
    };
    let scale = point(Prop::SCALE);
    Affine::translate(point(Prop::POSITION))
        * Affine::rotate(rotate.to_radians())
        * Affine::scale_non_uniform(scale.x, scale.y)
        * Affine::translate(-point(Prop::ANCHOR))
}

#[cfg(test)]
#[path = "../tests/unit/evaluate.rs"]
mod tests;
