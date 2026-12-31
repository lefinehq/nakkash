//! From an evaluated frame to the display list `nakkash-raster` draws
//! ([D34]): the one place that knows both scenes and pixels, so the scene
//! crates never touch pixels and the rasteriser never sees a scene.
//!
//! Every visible node becomes one layer under its canvas transform, with its
//! opacity and effects; what it draws becomes the layer's leaves, and an
//! image layer's leaf is its picture, which the caller decodes. A nested
//! composition is a layer clipped to the composition's canvas and isolated,
//! holding the composition's background and its own nodes at the time the
//! scene evaluated it. A collapsed one is neither clipped nor given its
//! background: its nodes draw straight into the canvas it sits in, under its
//! transform, and its effects run over that canvas in its coordinates, with
//! its own canvas where it lands there as its box (the box around it, when
//! it is turned).
//!
//! Frames blend gamma-encoded values, as the rasteriser does: the scene
//! format has no colour-space key yet, and linear-light blending ([D21]) is
//! refused by the rasteriser until it can draw it.
//!
//! [D21]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D021-linear-light-float-compositing.md
//! [D34]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D034-a-layer-tree-renderer-on-vello-cpu.md

mod effect;
mod mask;
mod shape;
mod text;

use nakkash_format::item::props::{
    ECHO_COUNT, ECHO_TIME, TIME_DISPLACE_MAX, TIME_DISPLACE_RESOLUTION,
};
use nakkash_format::key::{AUDIO, BLEND, IMAGE, VIDEO};
use nakkash_format::property::Prop;
use nakkash_format::shorthand::{MatteMode, RectShape};
use nakkash_format::{ImageContent, MediaAlpha, Place, Result, VideoContent};
use nakkash_format::{Input, Reads, Value};
use nakkash_raster::kurbo::{Affine, Rect, RoundedRect, Shape};
use nakkash_raster::{
    BlendMode, Blending, Clip, Color, DrawStyle, EchoSample, Effect, FillRule, Frame, Heard,
    Homography, ImageDraw, Layer, Matte, MatteMode as RasterMatte, Node, Paint, ParamValue,
    PathDraw, Picture, Projection, RollDraw, Shared, SolidDraw, SphereDraw, Sweep, shade, shadow,
    time_displace_steps,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::pictures::Still;

use nakkash_format::shorthand::Shutter;
use nakkash_scene::space::{self, View};
use nakkash_scene::{
    CompGraph, ContentState, FrameState, GlyphState, ItemState, Moment, Need, Node as GraphNode,
    NodeMoment, NodeState, SceneGraph,
};

/// How closely curves are flattened into the outlines this module builds
/// from shapes, such as a rounded rectangle's corners, in pixels.
const TOLERANCE: f64 = 0.01;

/// Finds the picture or vector footage an image layer's `image` names,
/// decoded with `alpha` interpretation.
pub(crate) type Pictures<'a> = dyn Fn(&str, MediaAlpha) -> Result<Still> + 'a;

/// Finds the sound an audio layer's `audio` plays, laid out for the mix.
pub(crate) type Sounds<'a> = dyn Fn(&str) -> Result<std::sync::Arc<nakkash_audio::Sound>> + 'a;

/// Finds the frame a video layer's `video` shows at a time in seconds, or
/// `None` outside the clip.
pub(crate) type Clips<'a> = dyn Fn(&str, &VideoContent, f64) -> Result<Option<Picture>> + 'a;

/// What drawing one frame reads besides the frame's state: the compiled
/// scene, and the pictures and clips its image and video layers name.
#[derive(Clone, Copy)]
pub(crate) struct Sources<'a> {
    /// The compiled scene.
    pub(crate) graph: &'a SceneGraph,
    /// The pictures of image layers.
    pub(crate) pictures: &'a Pictures<'a>,
    /// The frames of video layers.
    pub(crate) clips: &'a Clips<'a>,
    /// The sounds of audio layers, stereo at the mix rate.
    pub(crate) sounds: &'a Sounds<'a>,
    /// The moments motion blur has evaluated so far.
    pub(crate) moments: &'a Moments<'a>,
    /// The compositions drawn so far this frame, by the time they show.
    pub(crate) instances: &'a Instances,
}

/// The children of each composition a frame shows, by its index and the
/// frame of its own clock it shows: a composition at one frame draws the
/// same wherever it is shown, so its children are made once a frame, and
/// the layers that show it share them and one [`Shared`] mark, which lets
/// the rasteriser draw them once at each transform.
#[derive(Default)]
pub(crate) struct Instances(RefCell<HashMap<(usize, u64), Instance>>);

/// The mark and the children of one composition at one frame.
type Instance = (Shared, Vec<Node>);

impl Instances {
    /// The mark and the children of composition `index` at `frame`, as
    /// `make` makes them the first time.
    fn of(
        &self,
        index: usize,
        frame: f64,
        make: impl FnOnce() -> Result<Vec<Node>>,
    ) -> Result<(Shared, Vec<Node>)> {
        let key = (index, frame.to_bits());
        if let Some((shared, children)) = self.0.borrow().get(&key) {
            return Ok((shared.clone(), children.clone()));
        }
        let children = make()?;
        let shared = Shared::new();
        self.0
            .borrow_mut()
            .insert(key, (shared.clone(), children.clone()));
        Ok((shared, children))
    }
}

/// A canvas the engine draws: the scene's root, or a composition of
/// `graph.comps`, which motion blur evaluates at other moments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Canvas {
    /// The scene's root.
    Root,
    /// The composition at this index.
    Comp(usize),
}

impl Canvas {
    /// Its compiled composition.
    fn graph(self, graph: &SceneGraph) -> &CompGraph {
        match self {
            Canvas::Root => &graph.root,
            Canvas::Comp(index) => &graph.comps[index],
        }
    }
}

/// States of the nodes motion blur samples, at the moments it samples,
/// each evaluated alone and kept, so lists that blur a node at a moment
/// evaluate it once.
///
/// A moment evaluates only what the blurred node depends on
/// ([`nakkash_scene::evaluate_node_at`]): its values and its parents',
/// the camera's, the places its corner pins rest on, and its own content,
/// whose own composition only when it is drawn afresh at each moment
/// ([`Need`]). It is the node as the whole canvas's evaluation has it, bit
/// for bit; the whole canvas would evaluate every other node's shapes,
/// words and compositions, which no blurred node reads ([D90]).
///
/// A render keeps them for one display list. The gates keep them for every
/// list they make of one frame ([D90]): the frame whole, and the frame
/// with layers hidden or with compositions' backgrounds left out, which
/// change what is drawn but nothing that is evaluated. A moment is
/// evaluated from the graph, never from the frame's state, so the layers a
/// list hides do not reach it either.
///
/// [D90]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md
pub(crate) struct Moments<'a> {
    /// The graph the moments are evaluated in.
    graph: &'a SceneGraph,
    /// Each node's state, by its canvas, the bits of its moment's frame
    /// and anchor, its index and what was needed of it.
    states: RefCell<HashMap<MomentKey, Rc<NodeMoment>>>,
}

/// A node at a moment: its canvas, the bits of the moment's frame and
/// anchor, its index in the canvas and what is needed of it.
type MomentKey = (Canvas, u64, u64, usize, Need);

impl<'a> Moments<'a> {
    /// No moment yet, to be evaluated in `graph`.
    pub(crate) fn new(graph: &'a SceneGraph) -> Moments<'a> {
        Moments {
            graph,
            states: RefCell::default(),
        }
    }

    /// Node `i` of `canvas` evaluated at `moment` of the canvas's clock,
    /// as much of it as `need` asks, and the canvas's view then.
    fn at(&self, canvas: Canvas, moment: Moment, i: usize, need: Need) -> Rc<NodeMoment> {
        let key = (
            canvas,
            moment.frame.to_bits(),
            moment.anchor.to_bits(),
            i,
            need,
        );
        if let Some(state) = self.states.borrow().get(&key) {
            return Rc::clone(state);
        }
        let comp = match canvas {
            Canvas::Root => None,
            Canvas::Comp(index) => Some(index),
        };
        let state = Rc::new(nakkash_scene::evaluate_node_at(
            self.graph, comp, moment, i, need,
        ));
        self.states.borrow_mut().insert(key, Rc::clone(&state));
        state
    }

    /// Each node state it holds, by its canvas, node and need, with
    /// whether its content holds a composition evaluated: in no order.
    #[cfg(test)]
    fn held(&self) -> Vec<(Canvas, usize, Need, bool)> {
        self.states
            .borrow()
            .iter()
            .map(|(&(canvas, _, _, i, need), state)| {
                let inner = matches!(state.node.content, ContentState::Comp(_, Some(_)));
                (canvas, i, need, inner)
            })
            .collect()
    }
}

/// The display list of `state`, one frame of `sources.graph`'s scene, drawn
/// over the root composition's background (a clear one draws nothing), with
/// the image layers' pictures and the video layers' frames from `sources`.
///
/// # Errors
/// A diagnostic for an effect the rasteriser has no row for, or a parameter
/// it rejects, at the effect's place in the layer's `fx`; or the one
/// `sources` returns, at the layer's `image` or `video`.
pub(crate) fn display_list(sources: Sources<'_>, state: &FrameState) -> Result<Frame> {
    let graph = sources.graph;
    let background = graph.root.background;
    Ok(Frame {
        background: opaque_enough(background).then(|| color(background)),
        blending: Blending::Gamma,
        nodes: nodes(sources, Canvas::Root, state)?,
    })
}

/// The layers of one canvas's nodes, back to front: `at` is the canvas,
/// `state` its nodes' state at this frame.
fn nodes(sources: Sources<'_>, at: Canvas, state: &FrameState) -> Result<Vec<Node>> {
    let read = ReadLayers::default();
    let mut nodes = Vec::new();
    for group in paint_groups(state, &at.graph(sources.graph).nodes) {
        let drawn: Vec<Node> = group
            .iter()
            .filter_map(|&i| matted(sources, at, state, i, &read).transpose())
            .collect::<Result<_>>()?;
        match group.len() {
            1 => drawn.into_iter().for_each(|node| match node {
                Node::Layer(layer) if passes_through(&layer) => nodes.extend(layer.children),
                node => nodes.push(node),
            }),
            _ => {
                let ids: Vec<&str> = group.iter().map(|&i| state.nodes[i].id.as_str()).collect();
                tracing::debug!(frame = state.frame, ids = ?ids, "planes cross");
                nodes.extend(crossing(drawn));
            }
        }
    }
    Ok(nodes)
}

/// The drawn layers of planes that cross ([D131]), back to front: one
/// group the rasteriser resolves px by px, holding those it can (a
/// projected layer laid plainly: normal blend mode, not adjusting, no
/// finish; a matte cuts it where it lands, so it may have one), after the
/// others, which draw whole in turn.
///
/// [D131]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D131-planes-that-cross-are-resolved-px-by-px.md
fn crossing(drawn: Vec<Node>) -> Vec<Node> {
    let resolvable = |node: &Node| match node {
        Node::Layer(layer) => {
            (layer.projection.is_some() || matches!(layer.children.as_slice(), [Node::Sphere(_)]))
                && layer.blend == BlendMode::Normal
                && !layer.adjust
                && layer.finishes.is_empty()
        }
        _ => false,
    };
    let (planes, whole): (Vec<Node>, Vec<Node>) = drawn.into_iter().partition(resolvable);
    let mut nodes = whole;
    match planes.len() {
        0 => {}
        1 => nodes.extend(planes),
        _ => nodes.push(Node::Layer(Layer {
            crossing: true,
            ..Layer::new(planes)
        })),
    }
    nodes
}

/// The layers of one canvas that its effects read, each drawn once and
/// shared by every effect that reads it, so the rasteriser draws it once
/// too: by the layer's index in the canvas.
#[derive(Default)]
struct ReadLayers(RefCell<HashMap<usize, Arc<Node>>>);

impl ReadLayers {
    /// The node of layer `source`, as `draw` makes it the first time.
    fn node(&self, source: usize, draw: impl FnOnce() -> Result<Node>) -> Result<Arc<Node>> {
        if let Some(node) = self.0.borrow().get(&source) {
            return Ok(Arc::clone(node));
        }
        let node = Arc::new(draw()?);
        self.0.borrow_mut().insert(source, Arc::clone(&node));
        Ok(node)
    }
}

/// The visible nodes of `state` that draw, in the order they draw ([D58]): list
/// order, except that each run of adjacent 3D nodes draws back to front
/// ([`back_to_front`]); a flat node between two runs keeps them apart, and
/// so does an adjusting one, 3D or not, which keeps its place in the list
/// and adjusts only what is listed below it ([D319]). `list` is the
/// canvas's nodes, which `state` holds the states of.
///
/// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
/// [D319]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D319-an-adjusting-layer-splits-a-run-of-3d-layers.md
#[cfg(test)]
pub(crate) fn paint_order(state: &FrameState, list: &[GraphNode]) -> Vec<usize> {
    paint_groups(state, list).into_iter().flatten().collect()
}

/// The visible nodes of `state` that draw, in groups in the order they
/// draw ([`paint_order`]): one node to a group, but for 3D nodes whose
/// planes cross where both show, which are one group, back to front, so
/// the rasteriser resolves them px by px ([D131]).
///
/// [D131]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D131-planes-that-cross-are-resolved-px-by-px.md
pub(crate) fn paint_groups(state: &FrameState, list: &[GraphNode]) -> Vec<Vec<usize>> {
    // A node that draws nothing, such as a pivot, splits no run.
    let visible: Vec<usize> = (0..state.nodes.len())
        .filter(|&i| state.nodes[i].visible())
        .filter(|&i| {
            !matches!(
                state.nodes[i].content,
                ContentState::Pivot
                    | ContentState::Bone
                    | ContentState::Audio
                    | ContentState::Camera
                    | ContentState::Comp(_, None)
            )
        })
        .collect();
    let deep = |i: usize| state.nodes[i].space.is_some();
    // An adjusting node is a run of its own ([D319]).
    let adjusts = |i: usize| list.get(i).is_some_and(|node| node.adjust);
    let mut order = Vec::with_capacity(visible.len());
    let together = |&a: &usize, &b: &usize| deep(a) == deep(b) && !adjusts(a) && !adjusts(b);
    for run in visible.chunk_by(together) {
        match deep(run[0]) {
            true => order.extend(back_to_front(state, run)),
            false => order.extend(run.iter().map(|&i| vec![i])),
        }
    }
    order
}

/// A 3D node as the paint order sees it: its shape in the camera's space,
/// where it shows on the canvas, and how deep its centre is.
struct Seen {
    shape: Body,
    footprint: Option<Rect>,
    depth: f64,
}

/// The shape of a 3D node in the camera's space.
enum Body {
    /// A plane's box, by its corners.
    Plane([glam::DVec3; 4]),
    /// A sphere's ball ([D160]).
    ///
    /// [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md
    Ball(nakkash_scene::sphere::Ball),
    /// A solid's box ([D161]).
    ///
    /// [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md
    Slab(nakkash_scene::solid::Slab),
}

/// Which of two 3D nodes draws first so the nearer hides the other where
/// they overlap: `Less` when `a` is behind `b`; `None` when what they are
/// says nothing that holds, and they are resolved px by px. Planes by
/// [`space::depth_order`]; a sphere and a plane by which side of the plane
/// the sphere lies, two spheres by their power from the camera
/// ([`nakkash_scene::sphere`]).
fn depth_order(a: &Body, b: &Body) -> Option<std::cmp::Ordering> {
    use nakkash_scene::solid::{self, slab_order};
    use nakkash_scene::sphere::{ball_order, plane_order};
    match (a, b) {
        (Body::Plane(a), Body::Plane(b)) => space::depth_order(a, b),
        (Body::Plane(plane), Body::Ball(ball)) => plane_order(plane, ball),
        (Body::Ball(ball), Body::Plane(plane)) => plane_order(plane, ball).map(|o| o.reverse()),
        (Body::Ball(a), Body::Ball(b)) => ball_order(a, b),
        (Body::Slab(slab), Body::Plane(plane)) => solid::plane_order(slab, plane),
        (Body::Plane(plane), Body::Slab(slab)) => {
            solid::plane_order(slab, plane).map(|o| o.reverse())
        }
        (Body::Slab(slab), Body::Ball(ball)) => solid::ball_order(slab, ball),
        (Body::Ball(ball), Body::Slab(slab)) => solid::ball_order(slab, ball).map(|o| o.reverse()),
        (Body::Slab(a), Body::Slab(b)) => slab_order(a, b),
    }
}

/// How deep a node is extruded when it is a solid ([D161]): a 3D `rect`,
/// `shapes` or `text` node whose `extrude` is above 0 now.
///
/// [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md
fn extruded(node: &NodeState) -> Option<f64> {
    let solid = matches!(
        node.content,
        ContentState::Rect(_) | ContentState::Shapes(_) | ContentState::Text { .. }
    );
    let extrude = node.number(Prop::EXTRUDE);
    (solid && node.space.is_some() && extrude > 0.0).then_some(extrude)
}

/// How far round a node is rolled, in radians ([D462]): a 3D `rect`, image,
/// video or composition node whose `roll` is not 0 now.
///
/// [D462]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D462-a-3d-layer-may-be-rolled-round-a-cylinder.md
fn turned_round(node: &NodeState) -> Option<f64> {
    let boxed = matches!(
        node.content,
        ContentState::Rect(_)
            | ContentState::Image(_)
            | ContentState::Video { .. }
            | ContentState::Comp(..)
    );
    let turn = node.number(Prop::ROLL).to_radians();
    let shows = turn != 0.0 && node.local_bounds.area() > 0.0;
    (boxed && node.space.is_some() && shows).then_some(turn)
}

/// The cylinder a node is rolled round, seen through `seen`.
fn roll(node: &NodeState, seen: Sight<'_>, turn: f64) -> Option<Arc<RollDraw>> {
    let world = node.space?;
    let view = seen.view;
    let to_camera = view.matrix * world;
    Some(Arc::new(RollDraw {
        from_camera: to_camera.inverse().to_cols_array_2d(),
        to_camera: to_camera.to_cols_array_2d(),
        zoom: view.zoom,
        centre: view.centre.to_array(),
        from_parent: to_group(node, world, view).inverse(),
        bounds: node.local_bounds,
        turn,
        near: view.depths.map_or(0.0, |depths| depths.near),
    }))
}

/// The box of the outline of a solid's walls, which may stand out from what
/// it draws.
fn walled(node: &NodeState) -> nakkash_raster::kurbo::Rect {
    let out = node.number(Prop::BEVEL_OUT).max(0.0);
    node.local_bounds.inflate(out, out)
}

/// The 3D nodes `run` of `state`, in list order, in the order they draw.
/// Where the boxes of two show over each other, the one wholly behind the
/// other's plane draws first ([`space::depth_order`]), and of two in one
/// plane the first in the list; this holds a layer laid just in front of a
/// larger one in front, however far apart their centres are. Otherwise, and
/// to break a cycle, the node whose centre is deepest draws first, then the
/// first in the list.
///
/// Two whose boxes show over each other and whose planes say nothing that
/// holds, each crossing the other's plane, are one group with every node
/// they so meet ([D131]): the group takes the place of its members, its
/// orders theirs, its depth its deepest centre's and its place in the list
/// its first member's. A run with no such pair draws as it always did.
///
/// [D131]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D131-planes-that-cross-are-resolved-px-by-px.md
fn back_to_front(state: &FrameState, run: &[usize]) -> Vec<Vec<usize>> {
    let seen: Vec<Seen> = run
        .iter()
        .map(|&i| {
            let node = &state.nodes[i];
            let world = node.space.expect("a 3D node");
            let bounds = node.local_bounds;
            if matches!(node.content, ContentState::Sphere) {
                let radius = node.number(Prop::RADIUS);
                let ball = nakkash_scene::sphere::Ball::of(&state.view, world, radius);
                return Seen {
                    footprint: ball.footprint(&state.view),
                    depth: ball.centre.z,
                    shape: Body::Ball(ball),
                };
            }
            if let Some(extrude) = extruded(node) {
                use nakkash_scene::solid::Slab;
                let bounds = walled(node);
                let slab = Slab::of(&state.view, world, bounds, extrude);
                return Seen {
                    footprint: Slab::footprint(&state.view, world, bounds, extrude),
                    depth: slab.depth(),
                    shape: Body::Slab(slab),
                };
            }
            if let Some(turn) = turned_round(node) {
                use nakkash_scene::solid::Slab;
                // A cylinder stands in the box it fills.
                let (radius, middle) = (bounds.width() / turn, bounds.center().x);
                let (half, deep) = (radius.abs(), 2.0 * radius.abs());
                let bounds = nakkash_raster::kurbo::Rect::new(
                    middle - half,
                    bounds.y0,
                    middle + half,
                    bounds.y1,
                );
                let to_axis = f64::from(radius < 0.0) * -deep;
                let world =
                    world * glam::DMat4::from_translation(glam::DVec3::new(0.0, 0.0, to_axis));
                let slab = Slab::of(&state.view, world, bounds, deep);
                return Seen {
                    footprint: Slab::footprint(&state.view, world, bounds, deep),
                    depth: slab.depth(),
                    shape: Body::Slab(slab),
                };
            }
            Seen {
                shape: Body::Plane(state.view.corners(world, bounds)),
                footprint: space::bbox(&space::outline(state.view.plane(world), bounds)),
                depth: state.view.depth(world, bounds.center()),
            }
        })
        .collect();
    // Each node's group: the smallest index it is joined to by crossing.
    let mut group: Vec<usize> = (0..run.len()).collect();
    let mut orders = Vec::new();
    for a in 0..run.len() {
        for b in a + 1..run.len() {
            let overlap = match (seen[a].footprint, seen[b].footprint) {
                (Some(fa), Some(fb)) => fa.intersect(fb).area() > 0.0,
                _ => false,
            };
            if !overlap {
                continue;
            }
            match depth_order(&seen[a].shape, &seen[b].shape) {
                Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal) => orders.push((a, b)),
                Some(std::cmp::Ordering::Greater) => orders.push((b, a)),
                None => {
                    let (ga, gb) = (root(&mut group, a), root(&mut group, b));
                    group[ga.max(gb)] = ga.min(gb);
                }
            }
        }
    }
    let group: Vec<usize> = (0..run.len()).map(|n| root(&mut group, n)).collect();
    // `after[g]` holds the groups that draw after `g`; `waiting[g]` counts
    // the groups `g` draws after that have not drawn yet.
    let mut after = vec![Vec::new(); run.len()];
    let mut waiting = vec![0_usize; run.len()];
    for (a, b) in orders {
        let (first, then) = (group[a], group[b]);
        if first != then {
            after[first].push(then);
            waiting[then] += 1;
        }
    }
    // A group's depth is its deepest member's centre.
    let mut depth = vec![f64::NEG_INFINITY; run.len()];
    for n in 0..run.len() {
        depth[group[n]] = depth[group[n]].max(seen[n].depth);
    }
    // The deepest first, then the first in the list.
    let deeper = |a: usize, b: usize| depth[a].total_cmp(&depth[b]).then_with(|| b.cmp(&a));
    let mut left: Vec<usize> = (0..run.len()).filter(|&n| group[n] == n).collect();
    let mut order = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let free = left.iter().copied().filter(|&n| waiting[n] == 0);
        let next = free
            .max_by(|&a, &b| deeper(a, b))
            .or_else(|| left.iter().copied().max_by(|&a, &b| deeper(a, b)))
            .expect("a group left");
        left.retain(|&n| n != next);
        for &then in &after[next] {
            waiting[then] = waiting[then].saturating_sub(1);
        }
        // A group's members, the deepest centre first, then list order.
        let mut members: Vec<usize> = (0..run.len()).filter(|&n| group[n] == next).collect();
        members.sort_by(|&a, &b| {
            seen[b]
                .depth
                .total_cmp(&seen[a].depth)
                .then_with(|| a.cmp(&b))
        });
        order.push(members.into_iter().map(|n| run[n]).collect());
    }
    order
}

/// The group `n` is in: the root of its chain in `group`, each link on
/// the way pointed straight at it.
fn root(group: &mut [usize], n: usize) -> usize {
    let mut top = n;
    while group[top] != top {
        top = group[top];
    }
    let mut at = n;
    while group[at] != top {
        let next = group[at];
        group[at] = top;
        at = next;
    }
    top
}

/// The canvas of `comp`, from its top left.
fn canvas(comp: &CompGraph) -> Rect {
    Rect::new(0.0, 0.0, comp.width, comp.height)
}

/// The canvas of `comp` seen from `layer`, in its own coordinates, for a
/// flat layer with effects and no box of its own, or one that `adjusts` what
/// is below it ([`Layer::frame`]): its effects meet the box of the
/// composition they are drawn in, which lands with the composition, rather
/// than the grid they run on. `None` for another layer with a box, one
/// without effects, or one seen through a camera.
fn frame_seen(layer: &Layer, adjusts: bool, comp: &CompGraph) -> Option<Rect> {
    if (layer.bounds.is_some() && !adjusts)
        || layer.effects.is_empty()
        || layer.projection.is_some()
    {
        return None;
    }
    let det = layer.transform.determinant();
    if !det.is_finite() || det.abs() <= 1e-12 {
        return None;
    }
    Some((layer.transform.inverse() * canvas(comp).to_path(TOLERANCE)).bounding_box())
}

/// The coordinate space a layer's effects run in, used to place `echo`
/// samples evaluated at offset moments into the same coordinates as the
/// frame's layer.
#[derive(Debug, Clone, Copy)]
enum EchoSpace {
    Canvas,
    EffectSpace(Affine),
    Local,
    SphereGroup(Affine),
    Adjust(Affine),
}

/// Evaluation context for lowering one layer's effects, sound, inputs, and
/// time echoes at `frame` on canvas `at`.
#[derive(Clone, Copy)]
struct EvalContext<'a> {
    at: Canvas,
    frame: f64,
    fps: f64,
    i: usize,
    read: Option<&'a ReadLayers>,
    state: Option<&'a FrameState>,
}

/// The layer of node `i` of the canvas `at`, with its matte if it has
/// one, or `None` when it draws nothing.
fn matted(
    sources: Sources<'_>,
    at: Canvas,
    state: &FrameState,
    i: usize,
    read: &ReadLayers,
) -> Result<Option<Node>> {
    let list = &at.graph(sources.graph).nodes;
    let drawn = match blurs(&list[i]) {
        true => blurred(sources, at, state, i)?,
        false => layer_at(
            sources,
            &list[i],
            Sight::of(state),
            &state.nodes[i],
            nakkash_scene::pin::collapses(&list[i], &state.nodes[i]),
            None,
            false,
            false,
            EvalContext {
                at,
                frame: state.frame,
                fps: state.fps,
                i,
                read: Some(read),
                state: Some(state),
            },
        )?,
    };
    let Some(Node::Layer(mut drawn)) = drawn else {
        return Ok(None);
    };
    // An adjusting layer applies its effects to what is below it, where it
    // draws.
    drawn.adjust |= list[i].adjust;
    drawn.blend = BlendMode::named(list[i].blend)
        .map_err(|e| e.at(BLEND).under(Place::of_layer(&state.nodes[i].id)))?;
    drawn.finishes = effect::finishes(&state.nodes[i])
        .map_err(|e| e.under(Place::of_layer(&state.nodes[i].id)))?;
    let Some((source, mode)) = list[i].matte else {
        return Ok(Some(Node::Layer(drawn)));
    };
    // The matte layer draws into the mask whether or not it is hidden, and
    // nothing outside its span; it may be matted in turn.
    let matte = &state.nodes[source];
    let source = match matte.shown {
        true => matted(sources, at, state, source, read)?,
        false => None,
    };
    Ok(Some(Node::Layer(Layer {
        matte: Some(Matte {
            source: Box::new(source.unwrap_or_else(|| Node::Layer(Layer::new(Vec::new())))),
            mode: match mode {
                MatteMode::Alpha => RasterMatte::Alpha,
                MatteMode::AlphaInverted => RasterMatte::AlphaInverted,
                MatteMode::Luma => RasterMatte::Luma,
                MatteMode::LumaInverted => RasterMatte::LumaInverted,
            },
        }),
        ..drawn
    })))
}

/// Lowers node `ctx.i` with its first `fx_limit` effects (or all when `None`),
/// attaching audio windows, input layers, and time-offset `echo` samples.
#[allow(clippy::too_many_arguments)]
fn layer_at(
    sources: Sources<'_>,
    compiled: &GraphNode,
    seen: Sight<'_>,
    node: &NodeState,
    collapse: bool,
    fx_limit: Option<usize>,
    full_opacity: bool,
    force_3d_vector_canvas: bool,
    ctx: EvalContext<'_>,
) -> Result<Option<Node>> {
    let (drawn, mut echo_space) = drawing_up_to(
        sources,
        compiled,
        seen,
        node,
        collapse,
        fx_limit,
        full_opacity,
        force_3d_vector_canvas,
    )?;
    let Some(Node::Layer(mut drawn)) = drawn else {
        return Ok(None);
    };
    drawn.frame = frame_seen(&drawn, compiled.adjust, ctx.at.graph(sources.graph));
    if compiled.adjust {
        echo_space = EchoSpace::Adjust(node.transform);
    }
    let list = &ctx.at.graph(sources.graph).nodes;
    let fx_slice = fx_limit.map_or(node.fx.as_slice(), |n| &node.fx[..n]);
    let wrap_3d_vector = force_3d_vector_canvas
        || (node.space.is_some()
            && matches!(
                node.content,
                ContentState::Shapes(_) | ContentState::Text { .. }
            )
            && fx_slice.iter().any(|item| item.kind.name == "echo"));
    hear(
        sources,
        list,
        ctx.frame,
        ctx.fps,
        fx_slice,
        ctx.i,
        &mut drawn.effects,
    )?;
    attach_inputs(sources, list, ctx, node, fx_slice, &mut drawn)?;
    for (e, item) in fx_slice.iter().enumerate() {
        if item.mix == 0.0 {
            continue;
        }
        // The frames the effect's samples are drawn at, in order; `None`
        // for the current moment.
        let moments: Vec<Option<f64>> = match item.kind.name {
            "echo" => {
                let count = item.number(ECHO_COUNT).round().max(0.0) as usize;
                let dt = item.number(ECHO_TIME);
                (1..=count)
                    .map(|k| (dt != 0.0).then_some(ctx.frame + (k as f64) * dt * ctx.fps))
                    .collect()
            }
            // Steps of 1/`resolution` s either way, `-n..=n`.
            "time-displace" => {
                let resolution = item.number(TIME_DISPLACE_RESOLUTION).max(1.0);
                let n = time_displace_steps(item.number(TIME_DISPLACE_MAX), resolution) as i64;
                (-n..=n)
                    .map(|k| (k != 0).then_some(ctx.frame + k as f64 / resolution * ctx.fps))
                    .collect()
            }
            _ => continue,
        };
        if moments.is_empty() {
            continue;
        }
        let echoes = {
            let mut samples = Vec::with_capacity(moments.len());
            for moment in moments {
                let Some(frame_k) = moment else {
                    samples.push(EchoSample::Current);
                    continue;
                };
                let sample = match echo_space {
                    EchoSpace::Adjust(filter_tx) => {
                        let det = filter_tx.determinant();
                        if !det.is_finite() || det.abs() <= 1e-12 {
                            EchoSample::Empty
                        } else {
                            let state_k = match ctx.at {
                                Canvas::Root => {
                                    nakkash_scene::evaluate_at(sources.graph, Moment::at(frame_k))
                                }
                                Canvas::Comp(idx) => nakkash_scene::evaluate_comp_at(
                                    sources.graph,
                                    idx,
                                    Moment::at(frame_k),
                                ),
                            };
                            if !state_k.nodes[ctx.i].shown {
                                EchoSample::Empty
                            } else {
                                let read_k = ReadLayers::default();
                                let mut below = Vec::new();
                                for group in
                                    paint_groups(&state_k, &ctx.at.graph(sources.graph).nodes)
                                {
                                    let indices: Vec<usize> =
                                        group.into_iter().filter(|&j| j < ctx.i).collect();
                                    if indices.is_empty() {
                                        continue;
                                    }
                                    let group_len = indices.len();
                                    let group_nodes: Vec<Node> = indices
                                        .into_iter()
                                        .filter_map(|j| {
                                            matted(sources, ctx.at, &state_k, j, &read_k)
                                                .transpose()
                                        })
                                        .collect::<Result<_>>()?;
                                    if group_len > 1 {
                                        below.extend(crossing(group_nodes));
                                    } else {
                                        below.extend(group_nodes);
                                    }
                                }
                                if e > 0 {
                                    let node_k = &state_k.nodes[ctx.i];
                                    let pre_fx = effect::pinned_up_to(
                                        effect::effects_up_to(
                                            node_k,
                                            &compiled.outlines,
                                            Affine::IDENTITY,
                                            Some(e),
                                        ),
                                        node_k,
                                        Some(e),
                                    )
                                    .map_err(|err| err.under(Place::of_layer(&node_k.id)))?;
                                    if let Some(mut pre_fx) = pre_fx {
                                        hear(
                                            sources,
                                            list,
                                            frame_k,
                                            ctx.fps,
                                            &node_k.fx[..e],
                                            ctx.i,
                                            &mut pre_fx,
                                        )?;
                                        let mut filter_layer = Layer {
                                            transform: node_k.transform,
                                            projection: projection(node_k),
                                            opacity: 1.0,
                                            masks: mask::masks(node_k),
                                            effects: pre_fx,
                                            adjust: true,
                                            time: node_k.seconds,
                                            ..Layer::new(Vec::new())
                                        };
                                        let sub_ctx = EvalContext {
                                            at: ctx.at,
                                            frame: frame_k,
                                            fps: ctx.fps,
                                            i: ctx.i,
                                            read: None,
                                            state: Some(&state_k),
                                        };
                                        attach_inputs(
                                            sources,
                                            list,
                                            sub_ctx,
                                            node_k,
                                            &node_k.fx[..e],
                                            &mut filter_layer,
                                        )?;
                                        below.push(Node::Layer(filter_layer));
                                    }
                                }
                                if below.is_empty() {
                                    EchoSample::Empty
                                } else {
                                    EchoSample::Node(Arc::new(Node::Layer(Layer {
                                        transform: filter_tx.inverse(),
                                        isolate: true,
                                        ..Layer::new(below)
                                    })))
                                }
                            }
                        }
                    }
                    _ => {
                        let m_k =
                            sources
                                .moments
                                .at(ctx.at, Moment::at(frame_k), ctx.i, Need::Draw);
                        if !m_k.node.shown {
                            EchoSample::Empty
                        } else {
                            let seen_k = Sight {
                                view: &m_k.view,
                                lights: &m_k.lights,
                                casters: &m_k.casters,
                            };
                            let collapse_k = nakkash_scene::pin::collapses(compiled, &m_k.node);
                            let sample_node = layer_at(
                                sources,
                                compiled,
                                seen_k,
                                &m_k.node,
                                collapse_k,
                                Some(e),
                                true,
                                wrap_3d_vector,
                                EvalContext {
                                    at: ctx.at,
                                    frame: frame_k,
                                    fps: ctx.fps,
                                    i: ctx.i,
                                    read: None,
                                    state: None,
                                },
                            )?;
                            match sample_node {
                                Some(Node::Layer(mut sample)) => {
                                    match echo_space {
                                        EchoSpace::Canvas | EchoSpace::Adjust(_) => {}
                                        EchoSpace::EffectSpace(space_0) => {
                                            sample.transform = space_0.inverse() * sample.transform;
                                        }
                                        EchoSpace::SphereGroup(to_group_0) => {
                                            if to_group_0 != Affine::IDENTITY
                                                && to_group_0.determinant().abs() > 1e-12
                                            {
                                                sample.transform =
                                                    to_group_0.inverse() * sample.transform;
                                            }
                                        }
                                        EchoSpace::Local => {
                                            sample.transform = Affine::IDENTITY;
                                            sample.projection = None;
                                        }
                                    }
                                    EchoSample::Node(Arc::new(Node::Layer(sample)))
                                }
                                _ => EchoSample::Empty,
                            }
                        }
                    }
                };
                samples.push(sample);
            }
            samples
        };
        drawn.effects[e] = drawn.effects[e].clone().with_echoes(echoes);
    }
    if fx_limit.is_none() && !full_opacity {
        drawn = dof_blur(drawn, node, compiled, seen, collapse)?;
    }
    Ok(Some(Node::Layer(drawn)))
}

/// Blurs a 3D layer according to the camera's depth of field ([D244]) when its
/// centre lies off the focus plane.
///
/// [D244]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D244-camera-depth-of-field-blurs-out-of-focus-3d-layers.md
fn dof_blur(
    mut drawn: Layer,
    node: &NodeState,
    compiled: &GraphNode,
    seen: Sight<'_>,
    collapse: bool,
) -> Result<Layer> {
    if seen.view.dof.is_none()
        || compiled.adjust
        || matches!(node.content, ContentState::Filter)
        || (collapse && matches!(node.content, ContentState::Comp(..)))
    {
        return Ok(drawn);
    }
    let Some(world) = node.space else {
        return Ok(drawn);
    };
    let depth = if matches!(node.content, ContentState::Sphere) {
        let radius = node.number(Prop::RADIUS);
        nakkash_scene::sphere::Ball::of(seen.view, world, radius)
            .centre
            .z
    } else if let Some(extrude) = extruded(node) {
        nakkash_scene::solid::Slab::of(seen.view, world, walled(node), extrude).depth()
    } else {
        seen.view.depth(world, node.local_bounds.center())
    };
    let coc = seen.view.coc(depth);
    // Empirically calibrated on the corpus's depth-of-field cameras (`m595`,
    // `m604`, `m787`): `0.12` blurriness units (`sigma = 0.036`) per unit of
    // circle of confusion ([D244]).
    let blurriness = (coc * 0.12).min(500.0);
    if blurriness <= 0.1 {
        return Ok(drawn);
    }
    let blur = Effect::new(
        "gaussian-blur",
        &[
            ("blurriness", ParamValue::Number(blurriness as f32)),
            ("dimensions", ParamValue::Choice(0)),
            ("edges", ParamValue::Choice(0)),
        ],
    )?;
    let opacity = drawn.opacity;
    drawn.opacity = 1.0;
    let group = to_group(node, world, seen.view);
    if group != Affine::IDENTITY && group.determinant().abs() > 1e-12 {
        Ok(Layer {
            transform: group,
            opacity,
            effects: vec![blur],
            ..Layer::new(vec![Node::Layer(Layer {
                transform: group.inverse(),
                ..Layer::new(vec![Node::Layer(drawn)])
            })])
        })
    } else {
        Ok(Layer {
            opacity,
            effects: vec![blur],
            ..Layer::new(vec![Node::Layer(drawn)])
        })
    }
}

/// Attaches each effect's read input layer to `drawn.effects`.
fn attach_inputs(
    sources: Sources<'_>,
    list: &[GraphNode],
    ctx: EvalContext<'_>,
    node: &NodeState,
    fx_slice: &[ItemState],
    drawn: &mut Layer,
) -> Result<()> {
    let own = fx_slice
        .iter()
        .any(|item| {
            item.kind
                .input
                .is_some_and(|input| input.reads == Reads::Laid)
        })
        .then(|| Layer {
            transform: Affine::IDENTITY,
            projection: None,
            opacity: 1.0,
            blend: BlendMode::default(),
            effects: Vec::new(),
            matte: None,
            adjust: false,
            motion: Vec::new(),
            bounds: None,
            ..drawn.clone()
        });
    for ((effect, input), item) in drawn
        .effects
        .iter_mut()
        .zip(&list[ctx.i].inputs)
        .zip(fx_slice)
    {
        let Some(source) = *input else {
            if let (
                Some(own),
                Some(Input {
                    reads: Reads::Laid, ..
                }),
            ) = (&own, item.kind.input)
            {
                *effect = effect.clone().with_input(Node::Layer(own.clone()));
            }
            continue;
        };
        let build_source = || -> Result<Node> {
            let drawn = match ctx.state {
                Some(state) => match state.nodes[source].shown {
                    true => layer_at(
                        sources,
                        &list[source],
                        Sight::of(state),
                        &state.nodes[source],
                        false,
                        None,
                        true,
                        false,
                        EvalContext {
                            at: ctx.at,
                            frame: state.frame,
                            fps: state.fps,
                            i: source,
                            read: ctx.read,
                            state: Some(state),
                        },
                    )?,
                    false => None,
                },
                None => {
                    let m_src =
                        sources
                            .moments
                            .at(ctx.at, Moment::at(ctx.frame), source, Need::Draw);
                    match m_src.node.shown {
                        true => layer_at(
                            sources,
                            &list[source],
                            Sight {
                                view: &m_src.view,
                                lights: &m_src.lights,
                                casters: &m_src.casters,
                            },
                            &m_src.node,
                            false,
                            None,
                            true,
                            false,
                            EvalContext {
                                at: ctx.at,
                                frame: ctx.frame,
                                fps: ctx.fps,
                                i: source,
                                read: None,
                                state: None,
                            },
                        )?,
                        false => None,
                    }
                }
            };
            Ok(Node::Layer(match drawn {
                Some(Node::Layer(drawn)) => Layer {
                    transform: Affine::IDENTITY,
                    projection: None,
                    opacity: 1.0,
                    ..drawn
                },
                _ => Layer::new(Vec::new()),
            }))
        };
        let node_arc = match ctx.read {
            Some(read) => read.node(source, build_source)?,
            None => Arc::new(build_source()?),
        };
        let laid_read = matches!(
            item.kind.input,
            Some(Input {
                reads: Reads::Laid,
                ..
            })
        );
        let node_arc = match (laid_read, &*node_arc) {
            (true, Node::Layer(read)) => {
                let around = canvas(ctx.at.graph(sources.graph));
                let from = match ctx.state {
                    Some(state) => effect_box(sources, &state.nodes[source], around),
                    None => {
                        let m_src =
                            sources
                                .moments
                                .at(ctx.at, Moment::at(ctx.frame), source, Need::Place);
                        effect_box(sources, &m_src.node, around)
                    }
                };
                let (space, onto) = match nakkash_scene::pin::collapses(&list[ctx.i], node) {
                    true if matches!(
                        node.content,
                        ContentState::Comp(..) | ContentState::Image(_)
                    ) =>
                    {
                        (Affine::IDENTITY, around)
                    }
                    true => (
                        effect_space(node).inverse() * node.transform,
                        effect_box(sources, node, around),
                    ),
                    false => (Affine::IDENTITY, effect_box(sources, node, around)),
                };
                Arc::new(Node::Layer(Layer {
                    transform: space * laid(item, from, onto),
                    bounds: None,
                    ..read.clone()
                }))
            }
            _ => node_arc,
        };
        *effect = effect.clone().with_input(node_arc);
    }
    Ok(())
}

/// A node's effect box in its own coordinates: what its content fills (a
/// rect, an image's or video's frame, a composition's canvas), or for
/// content without a box of its own, `around`, the canvas it sits in, with
/// its middle on the node's origin.
fn effect_box(sources: Sources<'_>, node: &NodeState, around: Rect) -> Rect {
    nakkash_scene::pin::effect_box(sources.graph, node, around)
}

/// From the coordinates of a layer an effect reads, whose effect box is
/// `from`, to those of the layer it is on, whose box is `onto`: the box
/// stretched over the other, or its middle on the other's, as the
/// effect's `behaviour` setting says.
fn laid(item: &ItemState, from: Rect, onto: Rect) -> Affine {
    let behaviour = item
        .kind
        .settings
        .iter()
        .zip(&item.settings)
        .find(|(setting, _)| setting.name == "behaviour")
        .and_then(|(setting, &choice)| setting.choices.get(choice).copied());
    match behaviour {
        Some("stretch") if from.width() > 0.0 && from.height() > 0.0 => {
            Affine::translate(onto.origin().to_vec2())
                * Affine::scale_non_uniform(
                    onto.width() / from.width(),
                    onto.height() / from.height(),
                )
                * Affine::translate(-from.origin().to_vec2())
        }
        _ => Affine::translate(onto.center() - from.center()),
    }
}

/// Gives each effect of node `i` that reads a layer's sound the window it
/// asks for: `duration` ms of what that layer plays, centred `offset` ms
/// after the canvas's time, mixed in the canvas's clock.
///
/// # Errors
/// A sound file that cannot be read, at its audio layer.
fn hear(
    sources: Sources<'_>,
    list: &[GraphNode],
    frame: f64,
    fps: f64,
    items: &[ItemState],
    i: usize,
    effects: &mut [Effect],
) -> Result<()> {
    for ((effect, input), item) in effects.iter_mut().zip(&list[i].inputs).zip(items) {
        let (
            Some(source),
            Some(Input {
                reads: Reads::Sound,
                ..
            }),
        ) = (*input, item.kind.input)
        else {
            continue;
        };
        let value = |name: &str| {
            item.kind
                .registry
                .prop(name)
                .and_then(|prop| item.values.get(prop.index()))
                .and_then(Value::as_number)
                .unwrap_or(0.0)
        };
        let (duration, offset) = (value("duration") / 1000.0, value("offset") / 1000.0);
        let centre = frame / fps + offset;
        let frames = (centre - duration / 2.0) * fps..(centre + duration / 2.0) * fps;
        let routes = nakkash_scene::routes_from(sources.graph, list, source);
        let canvas = crate::mix::Canvas { nodes: list, fps };
        let sound = |route: &nakkash_scene::Route| {
            (sources.sounds)(route.path())
                .map_err(|e| e.at(AUDIO).under(Place::of_layer(route.id(sources.graph))))
        };
        let heard = crate::mix::mix_in(sources.graph, canvas, &routes, frames, sound)?;
        let [left, right] = heard.channels() else {
            continue;
        };
        *effect = effect.clone().with_sound(Heard {
            left: left.clone(),
            right: right.clone(),
            rate: heard.rate() as f32,
        });
    }
    Ok(())
}

/// Whether `node` is drawn blurred along its motion: it asks to be, and it
/// is neither an adjusting layer nor one whose effects read another layer,
/// which are drawn at the frame's moment only.
fn blurs(node: &GraphNode) -> bool {
    node.mblur && !node.adjust && node.inputs.iter().all(Option::is_none)
}

/// How many times its shutter's samples a `comp` layer, or one with
/// effects, may take, drawn once and moved or drawn at each moment: each
/// is a pass over the frame's pixels, so fewer than a drawing without
/// effects made at every moment.
const MOVED_GROWTH: u32 = 2;

/// Node `i` of the canvas `at` blurred along its motion ([D57]), over the
/// canvas's open shutter. How far its corners, or its glyphs' under its
/// text's animators, travel over the shutter, in px ([`travel`]),
/// decides the number of moments `n`: the shutter's samples, up to
/// [`Shutter::MAX_GROWTH`] times as many. Whether it draws is decided at
/// the frame: a moment outside its span still moves it, with its drawing
/// at the frame, so a layer does not fade in or out at its ends.
///
/// - A shape, text, rect or video layer without effects, or an image
///   layer with masks, is drawn at each moment, at `1/n` of its opacity
///   and added, in a group of its own, so what moves inside it blurs too.
///   The group is a shutter (`Layer::shutter`): the rasteriser sums it in
///   floats at either quality, so a layer that stands still keeps its
///   colour exactly.
/// - An image layer without masks or effects is drawn once at the frame
///   and moved to where each moment puts it (`Layer::motion`, or
///   `Projection::samples` for a 3D one): its picture is the same at every
///   moment, so this is the same drawing, held once.
/// - A `comp` layer, or one with effects, is drawn once at the frame and
///   moved the same way, up to [`MOVED_GROWTH`] times its samples. A
///   composition's content blurs by its own shutter, as a nested
///   composition's does in the projects the import reads. What else changes
///   inside the layer over the shutter, its shapes, glyphs and masks, is
///   averaged over the moments first, and the effects run once, over that
///   ([`content_over_shutter`], [D434]).
/// - A layer with an effect whose drawing runs on with time
///   (`ItemKind::timed`, such as particles) is drawn at each moment as a
///   shape is, effects and all, up to [`MOVED_GROWTH`] times its samples:
///   moved once, its particles would stand still over the shutter.
///
/// [D57]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D057-motion-blur-samples-a-layer-motion-over-the-shutter.md
/// [D434]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D434-what-moves-inside-a-layer-with-effects-blurs-too.md
fn blurred(sources: Sources<'_>, at: Canvas, state: &FrameState, i: usize) -> Result<Option<Node>> {
    let graph = sources.graph;
    let comp = at.graph(graph);
    let node = &comp.nodes[i];
    let frame_node = &state.nodes[i];
    let shutter = comp.shutter;
    // The layer as the frame draws it, without blur.
    let at_frame = || {
        layer_at(
            sources,
            node,
            Sight::of(state),
            frame_node,
            nakkash_scene::pin::collapses(node, frame_node),
            None,
            false,
            false,
            EvalContext {
                at,
                frame: state.frame,
                fps: state.fps,
                i,
                read: None,
                state: Some(state),
            },
        )
    };
    if !shutter.open() {
        return at_frame();
    }
    // A picture without masks draws the same at every moment, so drawing it
    // once and moving it is exact, and it holds one drawing rather than one
    // per moment: a 3D picture seen up close took a gigabyte a frame.
    let still = matches!(frame_node.content, ContentState::Image(_)) && frame_node.mask.is_empty();
    let comp = matches!(frame_node.content, ContentState::Comp(..));
    // A sphere is drawn afresh at each moment: what it draws is cast from
    // the camera, so no move of a drawing made once shows it ([D160]).
    //
    // [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md
    let sphere = matches!(frame_node.content, ContentState::Sphere);
    // So is a solid: its walls are cast from the camera too ([D161]).
    //
    // [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md
    // And a rolled layer.
    let solid = extruded(frame_node).is_some() || turned_round(frame_node).is_some();
    // An effect whose drawing runs on with time, such as particles, draws
    // something else at every moment, which a drawing moved as a whole
    // cannot show: its layer is drawn at each moment, at its time then.
    let timed = frame_node.fx.iter().any(|item| item.kind.timed);
    let moved = !timed && !sphere && !solid && (still || comp || !frame_node.fx.is_empty());
    // Each moment of the frame's shutter: what changes by jumps, such as
    // keyed words, is read as the frame sees it ([`Moment`]). A layer moved
    // reads where the node is at each moment, not what it draws then.
    let need = match moved {
        true => Need::Place,
        false => Need::Draw,
    };
    let moment = |frame: f64| {
        let moment = Moment {
            frame,
            anchor: state.frame,
        };
        sources.moments.at(at, moment, i, need)
    };
    let opens = moment(state.frame + shutter.phase / 360.0);
    let closes = moment(state.frame + (shutter.phase + shutter.angle) / 360.0);
    // A moment drawn with effects, once and moved or afresh, is a pass over
    // the frame's pixels.
    let growth = match !still && (comp || !frame_node.fx.is_empty()) {
        true => MOVED_GROWTH,
        false => Shutter::MAX_GROWTH,
    };
    let most = shutter.samples * growth;
    let travel = travel(&opens, &closes).ceil();
    let n = match travel.is_finite() {
        true => (travel.min(f64::from(most)) as u32).max(shutter.samples),
        false => most,
    };
    if moved {
        let Some(Node::Layer(drawn)) = at_frame()? else {
            return Ok(None);
        };
        let sampled: Vec<Rc<NodeMoment>> = shutter.moments(state.frame, n).map(moment).collect();
        let collapse = nakkash_scene::pin::collapses(node, frame_node);
        let changing = changes(frame_node, &sampled);
        let drawn = match changing {
            true => Layer {
                children: vec![content_over_shutter(
                    sources, node, frame_node, &drawn, collapse, &sampled,
                )?],
                masks: Vec::new(),
                shared: None,
                ..drawn
            },
            false => drawn,
        };
        // A 3D node is laid through its plane at each moment, as a whole
        // map: its plane at the frame may be edge-on and have no inverse.
        if let Some(projection) = drawn.projection.clone() {
            let samples: Vec<Homography> = sampled
                .iter()
                .filter_map(|m| m.node.plane.map(homography))
                .collect();
            // A still 3D layer keeps its frame projection without redundant
            // samples ([D211], [D342]).
            //
            // [D211]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D211-motion-blur-blurs-motion-only.md
            // [D342]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D342-still-moved-layers-skip-motion-blur.md
            if samples.len() == n as usize && samples.iter().all(|&s| s == projection.matrix) {
                return Ok(Some(Node::Layer(drawn)));
            }
            return Ok(Some(Node::Layer(Layer {
                projection: Some(Projection {
                    samples,
                    ..projection
                }),
                ..drawn
            })));
        }
        // What a collapsed layer draws has landed, moves and all, before its
        // effects run ([D434]).
        //
        // [D434]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D434-what-moves-inside-a-layer-with-effects-blurs-too.md
        let transforms_still = (changing && collapse)
            || sampled
                .iter()
                .all(|m| m.node.transform == frame_node.transform);
        // A corner pin is laid through its corners at each moment too,
        // paired with the layer's move then ([D89]).
        //
        // [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
        let pins_still = frame_node.pins.iter().enumerate().all(|(p, pin)| {
            sampled.iter().all(|m| {
                let at_moment = m
                    .node
                    .pins
                    .get(p)
                    .filter(|mp| mp.fault.is_none() && mp.fx == pin.fx)
                    .unwrap_or(pin);
                *at_moment == *pin
            })
        });
        // A still moved layer skips motion-blur moves and pin moments so
        // whole-box and widened-grid paths run as without blur ([D211], [D342]).
        //
        // [D211]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D211-motion-blur-blurs-motion-only.md
        // [D342]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D342-still-moved-layers-skip-motion-blur.md
        if transforms_still && pins_still {
            return Ok(Some(Node::Layer(drawn)));
        }
        let motion = if transforms_still {
            vec![Affine::IDENTITY; sampled.len()]
        } else {
            let back = frame_node.transform.inverse();
            sampled.iter().map(|m| m.node.transform * back).collect()
        };
        let effects = if pins_still {
            drawn.effects
        } else {
            effect::with_moments(
                drawn.effects,
                frame_node,
                |k| &sampled[k].node,
                sampled.len(),
            )
            .map_err(|e| e.under(Place::of_layer(&frame_node.id)))?
        };
        return Ok(Some(Node::Layer(Layer {
            motion,
            effects,
            ..drawn
        })));
    }
    let mut samples = Vec::with_capacity(n as usize);
    for frame in shutter.moments(state.frame, n) {
        let at_moment = moment(frame);
        let sampled = &at_moment.node;
        let outside;
        let sampled = match (sampled.shown, timed) {
            (true, true) => sampled,
            // Only motion blurs ([D211]): the layer's own time and its
            // effects' values are the frame's, so an effect drawing anew
            // each moment, such as noise, draws the frame's pattern.
            //
            // [D211]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D211-motion-blur-blurs-motion-only.md
            (true, false) => {
                outside = NodeState {
                    seconds: frame_node.seconds,
                    fx: frame_node.fx.clone(),
                    ..sampled.clone()
                };
                &outside
            }
            (false, _) => {
                outside = NodeState {
                    transform: sampled.transform,
                    ..frame_node.clone()
                };
                &outside
            }
        };
        let seen = Sight {
            view: &at_moment.view,
            lights: &at_moment.lights,
            casters: &at_moment.casters,
        };
        if let Some(Node::Layer(drawn)) = layer_at(
            sources,
            node,
            seen,
            sampled,
            nakkash_scene::pin::collapses(node, sampled),
            None,
            false,
            false,
            EvalContext {
                at,
                frame,
                fps: state.fps,
                i,
                read: None,
                state: None,
            },
        )? {
            samples.push(Node::Layer(Layer {
                opacity: drawn.opacity / n as f32,
                blend: BlendMode::Add,
                ..drawn
            }));
        }
    }
    // Moments that all draw alike are the layer standing still: drawn once,
    // as the frame draws it, it keeps its colour to the bit, where a sum of
    // shares of its opacity rounds otherwise ([D211]).
    //
    // [D211]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D211-motion-blur-blurs-motion-only.md
    if samples.len() == n as usize
        && let Some((first, rest)) = samples.split_first()
    {
        let first = nakkash_raster::node_identity(first);
        if rest
            .iter()
            .all(|sample| nakkash_raster::node_identity(sample) == first)
        {
            return at_frame();
        }
    }
    Ok((!samples.is_empty()).then(|| {
        Node::Layer(Layer {
            shutter: true,
            ..Layer::new(samples)
        })
    }))
}

/// Whether what `node` draws, or a mask that cuts it, is another at any of
/// `sampled`'s moments than at the frame. What a composition draws is not
/// compared: its layers blur by its own shutter.
fn changes(node: &NodeState, sampled: &[Rc<NodeMoment>]) -> bool {
    let comp = matches!(node.content, ContentState::Comp(..));
    sampled
        .iter()
        .filter(|m| m.node.shown)
        .any(|m| m.node.mask != node.mask || (!comp && m.node.content != node.content))
}

/// The content of `drawn`, the layer of `node` at the frame, averaged over
/// the moments `sampled`, for its effects to run over once ([D434]): each
/// moment's content cut by its masks then, at `1/n`, added in a shutter
/// ([`Layer::shutter`]).
///
/// The layer's own move is left to the caller, unless it is collapsed: its
/// effects then run where it has landed, so each moment lands by its own.
///
/// [D434]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D434-what-moves-inside-a-layer-with-effects-blurs-too.md
fn content_over_shutter(
    sources: Sources<'_>,
    compiled: &GraphNode,
    node: &NodeState,
    drawn: &Layer,
    collapse: bool,
    sampled: &[Rc<NodeMoment>],
) -> Result<Node> {
    let share = 1.0 / sampled.len() as f32;
    let comp = matches!(node.content, ContentState::Comp(..));
    let onto = drawn.transform.inverse();
    let mut samples = Vec::with_capacity(sampled.len());
    for m in sampled {
        // Outside its span the layer moves with its drawing at the frame, as
        // a layer drawn at each moment does.
        let from = match m.node.shown {
            true => &m.node,
            false => node,
        };
        let alone = NodeState {
            content: match comp {
                true => node.content.clone(),
                false => from.content.clone(),
            },
            mask: from.mask.clone(),
            transform: match collapse {
                true => m.node.transform,
                false => node.transform,
            },
            fx: Vec::new(),
            pins: Vec::new(),
            ..node.clone()
        };
        let seen = Sight {
            view: &m.view,
            lights: &m.lights,
            casters: &m.casters,
        };
        let (layer, _) =
            drawing_up_to(sources, compiled, seen, &alone, collapse, None, true, false)?;
        if let Some(Node::Layer(layer)) = layer {
            samples.push(Node::Layer(Layer {
                transform: match collapse {
                    true => onto * layer.transform,
                    false => Affine::IDENTITY,
                },
                projection: None,
                opacity: share,
                blend: BlendMode::Add,
                rasterized: false,
                ..layer
            }));
        }
    }
    Ok(Node::Layer(Layer {
        shutter: true,
        ..Layer::new(samples)
    }))
}

/// How far, in px of the canvas, a node moves from `from` to `to`: the
/// most any corner of its box moves, or any corner of a glyph its text's
/// animators place ([`glyph_travel`]).
fn travel(from: &NodeMoment, to: &NodeMoment) -> f64 {
    glyph_travel(from, to).max(box_travel(&from.node, &to.node))
}

/// How far, in px of the canvas, the corners of a node's box move from
/// `from` to `to`: the most any of them moves.
fn box_travel(from: &NodeState, to: &NodeState) -> f64 {
    // A 3D node's corners as the camera sees them; one behind the camera
    // counts as far, so the layer takes the most samples.
    let corners = |node: &NodeState| {
        let b = node.local_bounds;
        [(b.x0, b.y0), (b.x1, b.y0), (b.x1, b.y1), (b.x0, b.y1)].map(|(x, y)| {
            let p = nakkash_raster::kurbo::Point::new(x, y);
            match node.plane {
                None => node.transform * p,
                Some(plane) => space::project(plane, p).unwrap_or(
                    nakkash_raster::kurbo::Point::new(f64::INFINITY, f64::INFINITY),
                ),
            }
        })
    };
    // A corner pin's corners as they land, so a pin whose pivots move fast
    // takes as many samples as a layer that does.
    let pinned = |node: &NodeState| -> Vec<nakkash_raster::kurbo::Point> {
        node.pins
            .iter()
            .flat_map(|pin| pin.to)
            .map(|p| match node.plane {
                None => node.transform * p,
                Some(plane) => space::project(plane, p).unwrap_or(
                    nakkash_raster::kurbo::Point::new(f64::INFINITY, f64::INFINITY),
                ),
            })
            .collect()
    };
    let pins = match from.pins.len() == to.pins.len() {
        true => pinned(from)
            .into_iter()
            .zip(pinned(to))
            .map(|(a, b)| a.distance(b))
            .fold(0.0, f64::max),
        false => f64::INFINITY,
    };
    corners(from)
        .into_iter()
        .zip(corners(to))
        .map(|(a, b)| a.distance(b))
        .fold(pins, f64::max)
}

/// How far, in px of the canvas, the corners of a text node's glyphs move
/// from `from` to `to` where its animators place them: each glyph's box
/// from its origin across its advance and up by its run's size, moved by
/// its state and, on a 3D layer, carried to its depth as the camera of
/// each moment sees it ([`View::in_depth`]). Animators move glyphs, not
/// the layer, so the layer's box can stand still while its glyphs sweep
/// the frame; 0 when no animator moves them. A glyph its plane cannot show
/// at either end is left out.
fn glyph_travel(from: &NodeMoment, to: &NodeMoment) -> f64 {
    let (ContentState::Text { text, glyphs: a }, ContentState::Text { glyphs: b, .. }) =
        (&from.node.content, &to.node.content)
    else {
        return 0.0;
    };
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    // Where a point of glyph `g`'s layout lands on the canvas at one end.
    let lands = |m: &NodeMoment, g: &GlyphState, p: nakkash_raster::kurbo::Point| {
        let node = &m.node;
        let map = match (node.space, g.depth != 0.0) {
            (Some(world), true) => m.view.in_depth(world, g.depth)?,
            _ => Affine::IDENTITY,
        };
        let p = map * g.transform * p;
        match node.plane {
            None => Some(node.transform * p),
            Some(plane) => space::project(plane, p),
        }
    };
    let boxes = text.layout.runs.iter().flat_map(|run| {
        run.glyphs
            .iter()
            .map(move |g| Rect::new(g.x, g.y - run.size, g.x + g.advance, g.y))
    });
    boxes
        .zip(a.iter().zip(b))
        .filter(|(_, (a, b))| a.opacity > 0.0 || b.opacity > 0.0)
        .flat_map(|(r, (a, b))| {
            [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)].map(|(x, y)| {
                let p = nakkash_raster::kurbo::Point::new(x, y);
                match (lands(from, a, p), lands(to, b, p)) {
                    (Some(p), Some(q)) => p.distance(q),
                    _ => 0.0,
                }
            })
        })
        .fold(0.0, f64::max)
}

/// The space a collapsed flat layer's effects run in: for a `shapes` or
/// `text` layer ([D120]), the canvas it sits in, scaled about where the
/// layer's anchor lands there by the geometric mean of the layer's own
/// scale, never below 1, as `√|sx·sy|`. `.aep` projects run such a layer's
/// effects after its transform, yet its lengths (a shadow's distance and
/// softness, a glow's radius) grow with the layer's own magnification and do
/// not shrink with it; neither its parents' scale nor its rotation moves
/// them. Points stay where they are on the canvas. A flat `continuous`
/// image layer with effects ([D517]) runs them in unscaled composition
/// space (`Affine::IDENTITY`).
///
/// [D120]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D120-a-collapsed-shape-or-text-layer-runs-its-effects-after-its.md
/// [D517]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D517-continuous-image-layers-run-effects-after-transform.md
fn effect_space(node: &NodeState) -> Affine {
    if matches!(node.content, ContentState::Image(_)) {
        return Affine::IDENTITY;
    }
    let [sx, sy] = node.values[nakkash_format::property::Prop::SCALE.index()]
        .as_point()
        .unwrap_or([1.0, 1.0]);
    Affine::translate(node.transform.translation()) * Affine::scale((sx * sy).abs().sqrt().max(1.0))
}

/// The layer of one node as [`drawing_up_to`] draws it, collapsed into the
/// canvas it sits in only when `collapse` says so: a composition's layers
/// drawn straight into it ([D54]), a shape or text layer's effects run
/// over it after its transform ([D120]), or a flat `continuous` image
/// layer's effects run over it in composition coordinates ([D517]).
///
/// [D54]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D054-a-collapsed-composition-draws-into-the-canvas-it-sits-in.md
/// [D120]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D120-a-collapsed-shape-or-text-layer-runs-its-effects-after-its.md
/// [D517]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D517-continuous-image-layers-run-effects-after-transform.md
#[allow(clippy::too_many_arguments)]
fn drawing_up_to(
    sources: Sources<'_>,
    compiled: &GraphNode,
    seen: Sight<'_>,
    node: &NodeState,
    collapse: bool,
    fx_limit: Option<usize>,
    full_opacity: bool,
    force_3d_vector_canvas: bool,
) -> Result<(Option<Node>, EchoSpace)> {
    let view = seen.view;
    let opacity = if full_opacity {
        1.0
    } else {
        node.number(Prop::OPACITY) as f32
    };
    if opacity <= 0.0 {
        return Ok((None, EchoSpace::Local));
    }
    let fx_slice = fx_limit.map_or(node.fx.as_slice(), |n| &node.fx[..n]);
    let wrap_3d_vector = force_3d_vector_canvas
        || (node.space.is_some()
            && matches!(
                node.content,
                ContentState::Shapes(_) | ContentState::Text { .. }
            )
            && fx_slice.iter().any(|item| item.kind.name == "echo"));
    let mut clip = None;
    let mut isolate = false;
    let mut bounds = None;
    let mut shared = None;
    let mut rasterized = false;
    let children = match &node.content {
        ContentState::Rect(shape) => {
            bounds = Some(Rect::new(0.0, 0.0, shape.width, shape.height));
            vec![rect(shape, node.fill)]
        }
        ContentState::Shapes(draws) => shape::draws(draws),
        ContentState::Text { text, glyphs } => {
            let space = node.space.map(|world| (view, world));
            text::draws(text, glyphs, space, extruded(node).is_some())
        }
        ContentState::Image(content) => {
            bounds = Some(content.frame);
            image(content, sources.pictures)
                .map_err(|e| e.under(Place::of_layer(&node.id)))?
                .into_iter()
                .collect()
        }
        ContentState::Video {
            video: content,
            seconds,
        } => {
            bounds = Some(content.frame);
            video(content, *seconds, sources.clips)
                .map_err(|e| e.under(Place::of_layer(&node.id)))?
                .into_iter()
                .collect()
        }
        ContentState::Comp(index, Some(inner)) if collapse => {
            let comp = &sources.graph.comps[*index];
            let inner = joined(inner, seen, node);
            let children = nodes(sources, Canvas::Comp(*index), &inner)?;
            if children.is_empty() {
                return Ok((None, EchoSpace::Canvas));
            }
            let Some(effects) = effect::pinned_up_to(
                effect::effects_up_to(node, &compiled.outlines, Affine::IDENTITY, fx_limit),
                node,
                fx_limit,
            )
            .map_err(|e| e.under(Place::of_layer(&node.id)))?
            else {
                return Ok((None, EchoSpace::Canvas));
            };
            // Its masks cut its layers in the composition's own
            // coordinates, where they land, before its effects run; with
            // none, nothing cuts them, the composition's canvas neither
            // (D54, D135).
            let masks = mask::masks(node);
            // Its own blend modes reach what is below unless its effects
            // or masks need its drawing on its own. An adjusting layer
            // inside applies to what is below it in the canvas the
            // composition sits in, so its move is laid into each of its
            // layers, and [`nodes`] lays them among that canvas's ([D312]).
            //
            // [D312]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D312-an-adjusting-layer-in-a-collapsed-composition-adjusts-what-is-below-it.md
            let isolate = !effects.is_empty() || !masks.is_empty();
            let adjusts = children
                .iter()
                .any(|n| matches!(n, Node::Layer(l) if l.adjust));
            let content = match masks.is_empty() {
                true if adjusts => lifted(node.transform, children),
                true => moved(node.transform, children),
                false => vec![Node::Layer(Layer {
                    transform: node.transform,
                    masks,
                    ..Layer::new(children)
                })],
            };
            return Ok((
                Some(Node::Layer(Layer {
                    opacity: opacity.min(1.0),
                    effects,
                    isolate,
                    // Its box is its composition's canvas where it lands: the
                    // box effects tile and wrap, as an uncollapsed one's.
                    bounds: Some(node.transform.transform_rect_bbox(canvas(comp))),
                    time: node.seconds,
                    ..Layer::new(content)
                })),
                EchoSpace::Canvas,
            ));
        }
        ContentState::Comp(index, Some(inner)) => {
            let comp = &sources.graph.comps[*index];
            let canvas = canvas(comp);
            clip = Some(Clip::Rect(canvas));
            bounds = Some(canvas);
            isolate = true;
            // Every layer of the frame that shows this composition at this
            // time draws the same children: they are made once and the
            // layers share them.
            let (instance, children) = sources.instances.of(*index, inner.frame, || {
                let mut children = Vec::new();
                // The background lasts the composition's length, as a
                // layer without a span does: a remap to its very end
                // shows neither ([D307]).
                //
                // [D307]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D307-a-composition-remapped-to-its-end-draws-no-background.md
                if opaque_enough(comp.background) && inner.frame < comp.duration_frames {
                    children.push(fill(canvas.to_path(TOLERANCE), color(comp.background)));
                }
                children.extend(nodes(sources, Canvas::Comp(*index), inner)?);
                Ok(children)
            })?;
            shared = Some(instance);
            // An uncollapsed composition is drawn as pixels on its own grid,
            // then resamples them where it lands ([D122]), unless it asks
            // to be drawn there.
            rasterized = !compiled.continuous;
            children
        }
        ContentState::Comp(_, None)
        | ContentState::Audio
        | ContentState::Pivot
        | ContentState::Bone
        | ContentState::Camera
        | ContentState::Light => Vec::new(),
        ContentState::Sphere => {
            let Some((draw, to_group)) = sphere(node, seen) else {
                return Ok((None, EchoSpace::Local));
            };
            let Some(effects) = effect::pinned_up_to(
                effect::effects_up_to(node, &compiled.outlines, Affine::IDENTITY, fx_limit),
                node,
                fx_limit,
            )
            .map_err(|e| e.under(Place::of_layer(&node.id)))?
            else {
                return Ok((None, EchoSpace::Local));
            };
            return Ok((
                Some(Node::Layer(Layer {
                    transform: to_group,
                    opacity: opacity.min(1.0),
                    effects,
                    time: node.seconds,
                    ..Layer::new(vec![Node::Sphere(draw)])
                })),
                EchoSpace::SphereGroup(to_group),
            ));
        }
        ContentState::Filter => {
            let Some(effects) = effect::pinned_up_to(
                effect::effects_up_to(node, &compiled.outlines, Affine::IDENTITY, fx_limit),
                node,
                fx_limit,
            )
            .map_err(|e| e.under(Place::of_layer(&node.id)))?
            else {
                return Ok((None, EchoSpace::Adjust(node.transform)));
            };
            return Ok((
                Some(Node::Layer(Layer {
                    transform: node.transform,
                    projection: projection(node),
                    opacity: opacity.min(1.0),
                    masks: mask::masks(node),
                    effects,
                    adjust: true,
                    time: node.seconds,
                    ..Layer::new(Vec::new())
                })),
                EchoSpace::Adjust(node.transform),
            ));
        }
    };
    if children.is_empty() && !fx_slice.iter().any(|item| item.kind.outline.is_some()) {
        // Effects change what the layer drew, so without content there is
        // nothing for them to change, but for those that paint along an
        // outline: what they paint is their own.
        return Ok((None, EchoSpace::Local));
    }
    // A collapsed shape or text layer's effects run in its effect space,
    // so their points, which the scene gives in px of the canvas it sits in,
    // and the outlines of its masks are moved there (D120).
    let space = match collapse {
        true => effect_space(node),
        false => Affine::IDENTITY,
    };
    let back = space.inverse();
    let to = match collapse {
        true => back * node.transform,
        false => Affine::IDENTITY,
    };
    let Some(effects) = effect::pinned_up_to(
        effect::effects_up_to(node, &compiled.outlines, to, fx_limit),
        node,
        fx_limit,
    )
    .map_err(|e| e.under(Place::of_layer(&node.id)))?
    else {
        return Ok((None, EchoSpace::Local));
    };
    if collapse {
        // It lands first, cut by its masks in its own coordinates, and its
        // effects run over that landing in their space.
        let landed = Layer {
            transform: to,
            masks: mask::masks(node),
            ..Layer::new(children)
        };
        return Ok((
            Some(Node::Layer(Layer {
                transform: space,
                opacity: opacity.min(1.0),
                effects: effects
                    .into_iter()
                    .map(|e| e.with_points_moved(back))
                    .collect(),
                isolate,
                time: node.seconds,
                ..Layer::new(vec![Node::Layer(landed)])
            })),
            EchoSpace::EffectSpace(space),
        ));
    }
    let solid = extruded(node).and_then(|extrude| solid(node, compiled, seen, extrude));
    let rolled = turned_round(node).and_then(|turn| roll(node, seen, turn));
    let projection = lit_projection(node, seen).map(|projection| Projection {
        solid: solid.clone(),
        roll: rolled,
        ..projection
    });
    if solid.is_some() && !effects.is_empty() {
        // A solid's effects run on the canvas it is seen on, as a
        // sphere's do (D161).
        let solid = Layer {
            transform: node.transform,
            projection,
            clip,
            isolate,
            bounds,
            time: node.seconds,
            ..Layer::new(children)
        };
        return Ok((
            Some(Node::Layer(Layer {
                opacity: opacity.min(1.0),
                effects,
                time: node.seconds,
                ..Layer::new(vec![Node::Layer(solid)])
            })),
            EchoSpace::Canvas,
        ));
    }
    if wrap_3d_vector {
        let plane = Layer {
            transform: node.transform,
            projection,
            opacity: 1.0,
            clip,
            masks: mask::masks(node),
            isolate,
            bounds,
            time: node.seconds,
            ..Layer::new(children)
        };
        if effects.is_empty() {
            return Ok((
                Some(Node::Layer(Layer {
                    opacity: opacity.min(1.0),
                    ..plane
                })),
                EchoSpace::Canvas,
            ));
        }
        return Ok((
            Some(Node::Layer(Layer {
                opacity: opacity.min(1.0),
                effects,
                time: node.seconds,
                ..Layer::new(vec![Node::Layer(plane)])
            })),
            EchoSpace::Canvas,
        ));
    }
    Ok((
        Some(Node::Layer(Layer {
            transform: node.transform,
            projection,
            opacity: opacity.min(1.0),
            clip,
            masks: mask::masks(node),
            effects,
            isolate,
            bounds,
            time: node.seconds,
            shared,
            rasterized,
            ..Layer::new(children)
        })),
        EchoSpace::Local,
    ))
}

/// The state of a collapsed composition's nodes as they join the canvas
/// the `comp` node `node` sits in, seen through that canvas's camera and
/// lit by its lights, `seen` ([D58], [D159]): each 3D node's matrix of
/// space continues the node's own (its matrix when it is 3D, else its
/// transform at depth 0), and its plane is the outer camera's, in the
/// coordinates of the group `node`'s transform moves. The composition's
/// own lights, as its own camera, are left out.
///
/// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
/// [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
fn joined(inner: &FrameState, seen: Sight<'_>, node: &NodeState) -> FrameState {
    let view = seen.view;
    let outer = node.space.unwrap_or_else(|| space::lift(node.transform));
    let back = space::projective(node.transform).inverse() * to_canvas_group(node, view);
    let mut joined = inner.clone();
    joined.view = *view;
    joined.lights = seen.lights.to_vec();
    joined.casters = seen.casters.to_vec();
    for inside in &mut joined.nodes {
        let Some(own) = inside.space else {
            continue;
        };
        let world = outer * own;
        inside.space = Some(world);
        inside.plane = inside.plane.map(|_| back * view.plane(world));
    }
    joined
}

/// The projective map from the canvas the camera sees to the coordinates
/// the group a `comp` node `node` sits in is drawn in ([D264]): none for a
/// node of that canvas, and for a node of a collapsed composition that is
/// itself collapsed, what the outer compositions' moves undo, which
/// [`joined`] carried into its plane. Without it, a 3D layer two collapsed
/// compositions deep took the outer composition's move twice (m604).
///
/// [D264]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D264-a-3d-layer-nested-in-collapsed-compositions-takes-each-move-once.md
fn to_canvas_group(node: &NodeState, view: &View) -> glam::DMat3 {
    let (Some(world), Some(plane)) = (node.space, node.plane) else {
        return glam::DMat3::IDENTITY;
    };
    let seen_plane = view.plane(world);
    if plane == seen_plane {
        return glam::DMat3::IDENTITY;
    }
    let m = plane * seen_plane.inverse();
    match m.is_finite() {
        true => m,
        false => glam::DMat3::IDENTITY,
    }
}

/// How a 3D node's drawing is laid onto its canvas: its plane through the
/// camera ([D58]); `None` for a flat node, which its transform places.
///
/// [D58]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D058-2-5d-layers-are-planes-projected-through-a-camera.md
fn projection(node: &NodeState) -> Option<Projection> {
    node.plane.map(|plane| Projection::new(homography(plane)))
}

/// The sphere a sphere node draws ([D160]), seen through and lit by
/// `seen`, and the map from the canvas the camera sees to the coordinates
/// its layer is drawn in: none for a node of that canvas, and the group's
/// own for one of a collapsed composition, whose plane [`joined`] carries
/// there. `None` for a sphere with no place in space.
///
/// [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md
fn sphere(node: &NodeState, seen: Sight<'_>) -> Option<(SphereDraw, Affine)> {
    let world = node.space?;
    let view = seen.view;
    let to_group = to_group(node, world, view);
    let color = node.values[Prop::COLOR.index()]
        .as_color()
        .expect("a colour row");
    let lighting = (!seen.lights.is_empty()).then(|| Arc::new(lighting(node, world, seen)));
    let draw = SphereDraw {
        from_camera: (view.matrix * world).inverse().to_cols_array_2d(),
        radius: node.number(Prop::RADIUS),
        sweep: Sweep::of(node.number(Prop::SWEEP_START), node.number(Prop::SWEEP_END)),
        zoom: view.zoom,
        centre: view.centre.to_array(),
        color,
        lighting,
    };
    Some((draw, to_group))
}

/// The solid a 3D `rect`, `shapes` or `text` node extruded `extrude` px is
/// ([D161]), seen through `seen`: how the canvas's rays reach its own
/// space, and its back's map to the coordinates its plane lands in. `None`
/// for a node with no place in space.
///
/// [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md
fn solid(
    node: &NodeState,
    compiled: &GraphNode,
    seen: Sight<'_>,
    extrude: f64,
) -> Option<Arc<SolidDraw>> {
    let world = node.space?;
    let view = seen.view;
    let to_group = to_group(node, world, view);
    let back =
        view.plane(world * glam::DMat4::from_translation(glam::DVec3::new(0.0, 0.0, extrude)));
    let color = |prop: Prop| node.values[prop.index()].as_color().expect("a colour row");
    let [bevel, out] = [Prop::BEVEL, Prop::BEVEL_OUT].map(|prop| node.number(prop));
    Some(Arc::new(SolidDraw {
        from_camera: (view.matrix * world).inverse().to_cols_array_2d(),
        zoom: view.zoom,
        centre: view.centre.to_array(),
        from_parent: to_group.inverse(),
        back: Homography::from(to_group) * homography(back),
        extrude,
        bevel,
        bevel_out: out,
        // As deep as it is wide unless it says.
        bevel_depth: Some(node.number(Prop::BEVEL_DEPTH))
            .filter(|deep| *deep > 0.0)
            .unwrap_or(bevel + out),
        bevel_back: node.number(Prop::BEVEL_BACK),
        profile: nakkash_raster::profile_index(compiled.bevel_shape.name)
            .expect("the format's and the rasteriser's bevel tables are in step"),
        side: color(Prop::SIDE),
        side_specular: color(Prop::SIDE_SPECULAR_COLOR),
        side_shininess: node.number(Prop::SIDE_SHININESS),
        near: view.depths.map_or(0.0, |depths| depths.near),
    }))
}

/// The map from the canvas a 3D node's camera sees to the coordinates its
/// layer is drawn in: none for a node of that canvas, and the group's own
/// for one of a collapsed composition, whose plane [`joined`] carries
/// there.
fn to_group(node: &NodeState, world: glam::DMat4, view: &View) -> Affine {
    let seen_plane = view.plane(world);
    match node.plane {
        Some(plane) if plane != seen_plane => {
            let m = plane * seen_plane.inverse();
            let w = m.z_axis.z;
            Some(Affine::new([
                m.x_axis.x / w,
                m.x_axis.y / w,
                m.y_axis.x / w,
                m.y_axis.y / w,
                m.z_axis.x / w,
                m.z_axis.y / w,
            ]))
            .filter(Affine::is_finite)
            .unwrap_or(Affine::IDENTITY)
        }
        _ => Affine::IDENTITY,
    }
}

/// What a canvas's 3D nodes are seen through and lit by at one moment.
#[derive(Clone, Copy)]
struct Sight<'a> {
    /// The camera.
    view: &'a View,
    /// The lights; none draws them unlit.
    lights: &'a [nakkash_scene::Light],
    /// What casts shadows in their light.
    casters: &'a [nakkash_scene::shadow::Caster],
}

impl<'a> Sight<'a> {
    /// The camera and lights of a canvas's evaluation.
    fn of(state: &'a FrameState) -> Sight<'a> {
        Sight {
            view: &state.view,
            lights: &state.lights,
            casters: &state.casters,
        }
    }
}

/// How a 3D node that draws is laid onto its canvas, as [`projection`],
/// and shaded by the lights of `seen` ([D159]) when there are any, as far as
/// its camera shows it.
///
/// [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md
fn lit_projection(node: &NodeState, seen: Sight<'_>) -> Option<Projection> {
    let projection = projection(node)?;
    let plain = seen.lights.is_empty() && seen.view.depths.is_none();
    let (Some(world), false) = (node.space, plain) else {
        return Some(projection);
    };
    Some(Projection {
        lighting: Some(Arc::new(lighting(node, world, seen))),
        ..projection
    })
}

/// The rasteriser's lighting of a 3D node whose matrix to its
/// composition's space is `world`: the lights of `seen`, the camera's
/// place, and the node's material at this moment.
fn lighting(node: &NodeState, world: glam::DMat4, seen: Sight<'_>) -> shade::Lighting {
    const IN_STEP: &str = "the scene's and the rasteriser's tables are in step";
    let v3 = |v: glam::DVec3| v.to_array();
    let lights: Arc<[shade::Light]> = seen
        .lights
        .iter()
        .map(|light| shade::Light {
            kind: shade::light_index(light.kind.name).expect(IN_STEP),
            falloff: shade::falloff_index(light.falloff.name).expect(IN_STEP),
            color: light.color,
            intensity: light.intensity,
            position: v3(light.position),
            direction: v3(light.direction),
            radius: light.radius,
            cone: light.cone,
            cone_feather: light.cone_feather,
            cone_spill: light.cone_spill,
            shadow: light.shadow,
            shadow_softness: light.shadow_softness,
            shadow_bias: light.shadow_bias,
        })
        .collect();
    let eye = seen
        .view
        .matrix
        .inverse()
        .transform_point3(glam::DVec3::ZERO);
    let number = |prop: Prop| node.number(prop);
    // The way the camera looks, in the composition's space.
    let way = seen.view.matrix.inverse().z_axis.truncate();
    let depths = seen.view.depths.map(|shown| shade::Depths {
        way: v3(way.normalize_or(glam::DVec3::Z)),
        near: shown.near,
        opaque: shown.opaque,
        clear: shown.clear,
    });
    let me = nakkash_scene::shadow::Caster::of(node);
    shade::Lighting {
        casters: seen.casters.iter().map(caster).collect(),
        own: seen.casters.iter().position(|c| me == Some(*c)),
        depths,
        world: world.to_cols_array_2d(),
        eye: v3(eye),
        lights,
        material: shade::Material {
            ambient: number(Prop::AMBIENT),
            diffuse: number(Prop::DIFFUSE),
            specular: number(Prop::SPECULAR),
            shininess: number(Prop::SHININESS),
            metal: number(Prop::METAL),
            rim: number(Prop::RIM),
            rim_power: number(Prop::RIM_POWER),
            bands: number(Prop::BANDS).round().max(0.0) as u32,
            band_softness: number(Prop::BAND_SOFTNESS),
            specular_color: {
                let color = node.values[Prop::SPECULAR_COLOR.index()].as_color();
                let [r, g, b, _] = color.expect("a colour row");
                [r, g, b]
            },
            // What is seen of a solid is its outside.
            two_sided: match extruded(node) {
                Some(_) => 1.0,
                None => number(Prop::TWO_SIDED),
            },
        },
    }
}

/// What casts a shadow, as the rasteriser has it ([D488]).
///
/// [D488]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D488-a-spot-light-casts-shadows.md
fn caster(caster: &nakkash_scene::shadow::Caster) -> shadow::Caster {
    use nakkash_scene::shadow::Form;
    shadow::Caster {
        from_world: caster.world.inverse().to_cols_array_2d(),
        form: match caster.form {
            Form::Sphere {
                radius,
                sweep: [start, end],
            } => shadow::Form::Ball {
                radius,
                sweep: Sweep::of(start, end),
            },
            Form::Rect { size, corner } => shadow::Form::Sheet { size, corner },
        },
        opacity: caster.opacity,
    }
}

/// A scene's projective matrix as the rasteriser's.
fn homography(plane: glam::DMat3) -> Homography {
    Homography::new(plane.transpose().to_cols_array_2d())
}

/// A rect node: its box, with rounded corners, filled with its colour.
fn rect(shape: &RectShape, rgba: [f64; 4]) -> Node {
    let (width, height) = (shape.width, shape.height);
    // Corners larger than half the shorter side would overlap; they meet instead.
    let radius = shape.radius.clamp(0.0, width.min(height) / 2.0);
    let outline = RoundedRect::new(0.0, 0.0, width, height, radius).to_path(TOLERANCE);
    fill(outline, color(rgba))
}

/// An image node: its picture, or the part `crop` names, fitted to its box
/// as its `fit` says; `None` for a layer with no file yet. Vector footage
/// ([D70]) is drawn into a picture the size of the rectangle it lands on
/// once, which is then transformed like any picture, or, `continuous`,
/// laid over that rectangle as vectors, drawn at the output's resolution
/// every frame. The picture's errors are placed at `image`, and name the
/// file.
///
/// [D70]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D070-vector-footage-is-drawn-from-its-outlines.md
fn image(content: &ImageContent, pictures: &Pictures<'_>) -> Result<Option<Node>> {
    let Some(path) = &content.path else {
        return Ok(None);
    };
    let frame = content.frame;
    match pictures(path, content.alpha).map_err(|e| e.at(IMAGE))? {
        Still::Picture(picture) => {
            let whole = whole(&picture);
            let fitted = content.fit.place(content.crop.unwrap_or(whole), frame);
            // A picture shown whole is laid over its rectangle; a part of
            // one is cut, as a crop always was.
            let part = (content.crop.is_some() || fitted.shown != whole).then_some(fitted.shown);
            Ok(Some(placed(picture, part, fitted.rect)))
        }
        Still::Drawing(drawing) => {
            let region = content.crop.unwrap_or_else(|| drawing.bounds());
            let fitted = content.fit.place(region, frame);
            if content.continuous {
                return Ok(Some(drawing.placed(fitted.shown, fitted.rect)));
            }
            let side = |length: f64| length.abs().ceil().max(1.0) as u32;
            let picture = drawing
                .picture(
                    fitted.shown,
                    side(fitted.rect.width()),
                    side(fitted.rect.height()),
                )
                .map_err(|e| e.at(IMAGE))?;
            Ok(Some(Node::Image(ImageDraw {
                picture,
                rect: fitted.rect,
            })))
        }
    }
}

/// A video node: the frame its clip shows `seconds` into the layer's own
/// time, fitted to its box as its `fit` says; `None` for a layer with no
/// file yet, and before or after its clip. With a `cutout`, the frame's
/// alpha is the baked matte's times its own. The clip's errors are placed
/// at `video`, and name the file; the matte's at `cutout`.
fn video(content: &VideoContent, seconds: f64, clips: &Clips<'_>) -> Result<Option<Node>> {
    let Some(path) = &content.path else {
        return Ok(None);
    };
    let placed_at_video = |e: nakkash_format::Diagnostic| match e.path {
        Some(_) => e,
        None => e.at(VIDEO),
    };
    let Some(picture) = clips(path, content, seconds).map_err(placed_at_video)? else {
        return Ok(None);
    };
    let whole = whole(&picture);
    let fitted = content.fit.place(whole, content.frame);
    let part = (fitted.shown != whole).then_some(fitted.shown);
    Ok(Some(placed(picture, part, fitted.rect)))
}

/// The whole of `picture`, in its pixels from its top-left corner.
fn whole(picture: &Picture) -> Rect {
    Rect::new(
        0.0,
        0.0,
        f64::from(picture.width()),
        f64::from(picture.height()),
    )
}

/// `picture` laid over `rect`: all of it, stretched, or, when `part` names
/// a part of it in its pixels, the whole picture placed so that part lands
/// on `rect`, and cut to `rect`.
fn placed(picture: Picture, part: Option<Rect>, rect: Rect) -> Node {
    let Some(part) = part else {
        return Node::Image(ImageDraw { picture, rect });
    };
    let (sx, sy) = (rect.width() / part.width(), rect.height() / part.height());
    let x0 = rect.x0 - part.x0 * sx;
    let y0 = rect.y0 - part.y0 * sy;
    let whole = Rect::new(
        x0,
        y0,
        x0 + f64::from(picture.width()) * sx,
        y0 + f64::from(picture.height()) * sy,
    );
    Node::Layer(Layer {
        clip: Some(Clip::Rect(rect)),
        ..Layer::new(vec![Node::Image(ImageDraw {
            picture,
            rect: whole,
        })])
    })
}

/// `path` filled with `color` by the non-zero rule.
fn fill(path: nakkash_raster::kurbo::BezPath, color: Color) -> Node {
    Node::Path(PathDraw {
        path,
        paint: Paint::Solid(color),
        style: DrawStyle::Fill(FillRule::NonZero),
    })
}

/// A scene colour, straight RGBA from 0 to 1, as the rasteriser's.
fn color([r, g, b, a]: [f64; 4]) -> Color {
    Color::rgba(r as f32, g as f32, b as f32, a as f32)
}

/// Whether a colour leaves any mark: its alpha is above zero.
fn opaque_enough(rgba: [f64; 4]) -> bool {
    rgba[3] > 0.0
}

/// Wraps `children` in a layer that only moves them, or returns them as they
/// are under the identity.
/// Whether `layer` only holds a collapsed composition's layers, among them
/// an adjusting one, and does nothing to them on its own: full opacity, the
/// normal blend mode, no effects, masks, matte, finishes, clip, motion or
/// plane. Its layers are then laid among those of the canvas it sits in,
/// so an adjusting one applies to what that canvas drew below it ([D312]).
/// Otherwise the rasteriser draws it on its own, and they adjust only the
/// composition's layers below them.
///
/// [D312]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D312-an-adjusting-layer-in-a-collapsed-composition-adjusts-what-is-below-it.md
fn passes_through(layer: &Layer) -> bool {
    !layer.adjust
        && !layer.isolate
        && layer.opacity >= 1.0
        && layer.blend == BlendMode::Normal
        && layer.clip.is_none()
        && layer.effects.is_empty()
        && layer.masks.is_empty()
        && layer.finishes.is_empty()
        && layer.matte.is_none()
        && layer.motion.is_empty()
        && !layer.shutter
        && layer.projection.is_none()
        && layer.transform == Affine::IDENTITY
        && layer
            .children
            .iter()
            .any(|child| matches!(child, Node::Layer(l) if l.adjust))
}

/// `children` moved by `transform`, as [`moved`] moves them, but with each
/// adjusting layer among them moved on its own rather than in a group, so
/// it stays a sibling of the others and of what [`nodes`] lays them among
/// ([D312]). The runs of other nodes between them move as groups that only
/// move, so their blend modes still reach what is below.
///
/// [D312]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D312-an-adjusting-layer-in-a-collapsed-composition-adjusts-what-is-below-it.md
fn lifted(transform: Affine, children: Vec<Node>) -> Vec<Node> {
    if transform == Affine::IDENTITY {
        return children;
    }
    // A move without an inverse shows nothing: whatever the grouping.
    if transform.determinant().abs() < f64::EPSILON {
        return moved(transform, children);
    }
    let mut out = Vec::new();
    let mut run = Vec::new();
    for child in children {
        match child {
            Node::Layer(layer) if layer.adjust => {
                out.extend(moved(transform, std::mem::take(&mut run)));
                out.push(Node::Layer(adjust_moved(transform, layer)));
            }
            node => run.push(node),
        }
    }
    out.extend(moved(transform, run));
    out
}

/// The adjusting layer `layer` with `transform` laid onto the coordinates
/// it is drawn in, as a group moving it by `transform` would: its plane or
/// its own transform and moves, and its matte, which is drawn in those
/// coordinates. `transform` has an inverse.
fn adjust_moved(transform: Affine, mut layer: Layer) -> Layer {
    match &mut layer.projection {
        Some(projection) => {
            let by = Homography::from(transform);
            projection.matrix = by * projection.matrix;
            for sample in &mut projection.samples {
                *sample = by * *sample;
            }
        }
        None => {
            layer.transform = transform * layer.transform;
            let back = transform.inverse();
            for step in &mut layer.motion {
                *step = transform * *step * back;
            }
        }
    }
    if let Some(matte) = &mut layer.matte {
        let source = std::mem::replace(&mut *matte.source, Node::Layer(Layer::new(Vec::new())));
        *matte.source = Node::Layer(Layer {
            transform,
            ..Layer::new(vec![source])
        });
    }
    layer
}

fn moved(transform: Affine, children: Vec<Node>) -> Vec<Node> {
    if transform == Affine::IDENTITY {
        return children;
    }
    vec![Node::Layer(Layer {
        transform,
        ..Layer::new(children)
    })]
}

#[cfg(test)]
#[path = "../../tests/unit/render/mod.rs"]
mod tests;
