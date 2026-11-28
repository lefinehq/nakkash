//! Matched pushes, which `overlap` leaves alone while they run ([D95]).
//!
//! A matched push is two layers of one list: the outgoing one leaves by an
//! `out` and the incoming one arrives by an `in` of the same push preset
//! (every property it moves starts a whole canvas away), with the same
//! curve, over the same frames of the list's clock. The two move as one,
//! and what each carries crosses the other only past the frames they hold,
//! so text of one is not compared with text of the other while they move.
//!
//! [D95]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d95-a-push-in-and-a-matched-push-are-checked-as-the-layout-and-the-beats-not-as-their-crossing

use super::list_at;
use nakkash_format::preset::{PresetSpec, Start};
use nakkash_format::shorthand::Behaviour;
use nakkash_format::{Layer, Scene};
use nakkash_scene::{CompGraph, FrameState, Node, SceneGraph, address_of};
use std::collections::BTreeMap;
use std::ops::Range;

/// Frames of a list's clock closer than this are the same frame: times
/// written in seconds land on frames with float noise.
const SAME_FRAME: f64 = 1e-3;

/// One matched push in one list of the scene, as drawn.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Push {
    /// The ids of the `comp` nodes around the list, outermost first; empty
    /// for the scene's own layers.
    list: Vec<String>,
    /// The first and last frame of the list's clock the two move over.
    frames: (f64, f64),
    /// What the outgoing layer, then the incoming one, carries, by place in
    /// [`SceneGraph::paths`]: the layer, the layers that move with it, and
    /// everything inside those.
    sides: [Vec<Range<usize>>; 2],
}

impl Push {
    /// Whether the nodes at `a` and `b` in the paths ride opposite sides of
    /// the push.
    pub(crate) fn parts(&self, a: usize, b: usize) -> bool {
        let on = |side: &Vec<Range<usize>>, i: usize| side.iter().any(|r| r.contains(&i));
        let [out, came] = &self.sides;
        (on(out, a) && on(came, b)) || (on(out, b) && on(came, a))
    }
}

/// Every matched push of `scene`, compiled as `graph`, whose nodes are at
/// `paths`.
pub(crate) fn pushes(scene: &Scene, graph: &SceneGraph, paths: &[Vec<&str>]) -> Vec<Push> {
    // The nodes of each list as drawn, in paint order, which is the order
    // of its composition's nodes.
    let mut lists: BTreeMap<&[&str], Vec<usize>> = BTreeMap::new();
    for (index, ids) in paths.iter().enumerate() {
        if let Some((_, outer)) = ids.split_last() {
            lists.entry(outer).or_default().push(index);
        }
    }
    let mut found = Vec::new();
    for (outer, members) in lists {
        let Some((_, comp)) = graph.node_at(&paths[members[0]]) else {
            continue;
        };
        if comp.nodes.len() != members.len() {
            continue;
        }
        let layers: Vec<Option<&Layer>> = members
            .iter()
            .map(|&i| scene.layer(&address_of(&paths[i]).layers))
            .collect();
        for (o, out) in layers.iter().enumerate() {
            let Some(leaving) = out.and_then(|l| exit_frames(l, &comp.nodes[o], comp, scene))
            else {
                continue;
            };
            for (n, came) in layers.iter().enumerate() {
                let Some(arriving) =
                    came.and_then(|l| entrance_frames(l, &comp.nodes[n], comp, scene))
                else {
                    continue;
                };
                if n == o || !leaving.matches(&arriving) {
                    continue;
                }
                found.push(Push {
                    list: outer.iter().map(|id| (*id).to_owned()).collect(),
                    frames: leaving.frames,
                    sides: [o, n].map(|at| carried(at, comp, &members, paths)),
                });
            }
        }
    }
    found
}

/// The pushes of `pushes` under way at frame `state` of the scene, by
/// their place in it.
pub(crate) fn under_way(pushes: &[Push], state: &FrameState) -> Vec<usize> {
    pushes
        .iter()
        .enumerate()
        .filter(|(_, push)| {
            let ids: Vec<&str> = push.list.iter().map(String::as_str).collect();
            list_at(&ids, state).is_some_and(|(_, list)| {
                let (first, last) = push.frames;
                list.frame >= first - SAME_FRAME && list.frame <= last + SAME_FRAME
            })
        })
        .map(|(i, _)| i)
        .collect()
}

/// One layer's half of a push: its preset, its curve and the frames of its
/// list's clock its move starts and ends on.
struct Half<'s> {
    spec: &'s PresetSpec,
    behaviour: &'s Behaviour,
    frames: (f64, f64),
}

impl Half<'_> {
    /// Whether `other` is the same push over the same frames.
    fn matches(&self, other: &Half<'_>) -> bool {
        let same = |a: f64, b: f64| (a - b).abs() < SAME_FRAME;
        self.spec == other.spec
            && self.behaviour.curve == other.behaviour.curve
            && same(self.frames.0, other.frames.0)
            && same(self.frames.1, other.frames.1)
    }
}

/// The layer's push preset for `behaviour`: one that moves the whole layer
/// and starts every property it moves a whole canvas away.
fn push_preset<'s>(behaviour: &Behaviour, scene: &'s Scene) -> Option<&'s PresetSpec> {
    let spec = scene.preset(&behaviour.preset)?;
    let whole_canvas = |start: &Start| matches!(start, Start::Height(_) | Start::Width(_));
    (behaviour.parts.is_none()
        && !spec.props.is_empty()
        && spec.props.iter().all(|(_, start)| whole_canvas(start)))
    .then_some(spec)
}

/// The layer's exit, when it is a push, over the frames of its list's
/// clock, as the compiler keys it: it ends on the last frame the layer
/// shows.
fn exit_frames<'s>(
    layer: &'s Layer,
    node: &Node,
    comp: &CompGraph,
    scene: &'s Scene,
) -> Option<Half<'s>> {
    let behaviour = layer.exit.as_ref()?;
    let spec = push_preset(behaviour, scene)?;
    let timing = node.timing;
    let end = Behaviour::last_shown(timing.span.map_or(comp.duration_frames, |(_, end)| end));
    let (start, end) = behaviour.exit_frames(timing.local(end), comp.fps);
    Some(Half {
        spec,
        behaviour,
        frames: in_list(node, start, end),
    })
}

/// The layer's entrance, when it is a push, over the frames of its list's
/// clock.
fn entrance_frames<'s>(
    layer: &'s Layer,
    node: &Node,
    comp: &CompGraph,
    scene: &'s Scene,
) -> Option<Half<'s>> {
    let behaviour = layer.enter.as_ref()?;
    let spec = push_preset(behaviour, scene)?;
    let (start, end) = behaviour.frames(comp.fps);
    Some(Half {
        spec,
        behaviour,
        frames: in_list(node, start, end),
    })
}

/// The frames `start` and `end` of the node's own time on its list's
/// clock, earlier first.
fn in_list(node: &Node, start: f64, end: f64) -> (f64, f64) {
    let timing = node.timing;
    let at = |local: f64| timing.offset + local * timing.stretch;
    let (a, b) = (at(start), at(end));
    (a.min(b), a.max(b))
}

/// What the node at `at` of `comp`'s list carries, by place in the paths:
/// it and the nodes that move with it, each with everything inside it.
/// `members` are the list's nodes' places in the paths, in its order.
fn carried(
    at: usize,
    comp: &CompGraph,
    members: &[usize],
    paths: &[Vec<&str>],
) -> Vec<Range<usize>> {
    let moves_with = |mut i: usize| loop {
        if i == at {
            return true;
        }
        match comp.nodes[i].parent {
            Some(parent) => i = parent,
            None => return false,
        }
    };
    members
        .iter()
        .enumerate()
        .filter(|&(i, _)| moves_with(i))
        .map(|(_, &index)| {
            let ids = &paths[index];
            let inside = paths[index + 1..]
                .iter()
                .take_while(|p| p.starts_with(ids))
                .count();
            index..index + 1 + inside
        })
        .collect()
}
