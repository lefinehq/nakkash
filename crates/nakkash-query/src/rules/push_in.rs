//! Push-ins, which the bounds rules measure as the layout ([D95]).
//!
//! A pivot has pushed in at a frame when its scale is above its laid-out
//! scale on both axes: the scale its track starts at, or 1 where it starts
//! lower. A layer that moves with such a pivot, in its own composition or
//! through a `comp` layer in one around it, is measured where it would
//! land with every such pivot back at its laid-out scale, and inside the
//! canvases of the compositions around it as they would land then. A push-in
//! crops what sits next to its focus on purpose; what the layout itself
//! puts across the edge is still found.
//!
//! [D95]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d95-a-push-in-and-a-matched-push-are-checked-as-the-layout-and-the-beats-not-as-their-crossing

use super::EPSILON;
use kurbo::{Affine, Rect};
use nakkash_format::Value;
use nakkash_format::property::Prop;
use nakkash_scene::{
    CompGraph, ContentState, FrameState, Node, NodeState, PropertyTrack, SceneGraph, Visit,
    local_transform,
};

/// The clips the compositions around the nodes of a walk let them draw in,
/// kept as the walk goes, level by level: what [`before_push_in`] keeps of
/// the levels outside every push-in.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Canvases {
    /// The clip of the nodes at each depth of the node last entered, the
    /// scene's own first; one more when that node shows a composition.
    clips: Vec<Option<Rect>>,
}

impl Canvases {
    /// The clips before a walk starts: nothing limits the scene's own nodes.
    pub fn new() -> Canvases {
        Canvases { clips: vec![None] }
    }

    /// Takes `visit`, the next node of a walk of `graph`, in the walk's order.
    pub fn enter(&mut self, visit: &Visit<'_>, graph: &SceneGraph) {
        self.clips.truncate(visit.depth() + 1);
        if let ContentState::Comp(index, Some(_)) = visit.node.content {
            self.clips.push(Some(inside(
                visit.clip,
                visit.transform,
                &graph.comps[index],
            )));
        }
    }

    /// The clip the nodes at `depth` around the last node entered draw in;
    /// `None` past its depth.
    fn at(&self, depth: usize) -> Option<Option<Rect>> {
        self.clips.get(depth).copied()
    }
}

/// The clip of the nodes of `comp`, whose canvas lands through `transform`
/// on the scene's, inside `outer`, the clip of the `comp` node showing it.
fn inside(outer: Option<Rect>, transform: Affine, comp: &CompGraph) -> Rect {
    let canvas = transform.transform_rect_bbox(Rect::new(0.0, 0.0, comp.width, comp.height));
    outer.map_or(canvas, |outer| outer.intersect(canvas))
}

/// The node in `visit` as it lands at frame `state` with every pivot it
/// moves with that has pushed in back at its laid-out scale, at any level
/// of composition around it, for the bounds rules to measure ([D95]);
/// `canvases` holds the clips of the walk that met it. `None` when no such
/// pivot is pushed in at the frame, and the node is measured as drawn.
///
/// Levels outside every push-in keep their transform and clip. Inside the
/// outermost one, each composition's canvas clips where it would land at
/// the laid-out scale. A node seen through a camera, or matted at or inside
/// the level of a push-in, whose matte may or may not move with the pivot,
/// is measured as drawn too.
///
/// [D95]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d95-a-push-in-and-a-matched-push-are-checked-as-the-layout-and-the-beats-not-as-their-crossing
pub(crate) fn before_push_in<'a>(
    visit: &Visit<'a>,
    graph: &SceneGraph,
    state: &FrameState,
    canvases: &Canvases,
) -> Option<Visit<'a>> {
    if visit.projected {
        return None;
    }
    let last = visit.depth();
    // From the scene's level in: the transform of this level's canvas to
    // the scene's as laid out, and, once a push-in is undone, the clip its
    // nodes draw in then.
    let mut around = Affine::IDENTITY;
    let mut clip: Option<Option<Rect>> = None;
    let mut list = state;
    for depth in 0..=last {
        let (_, comp) = graph.node_at(&visit.ids[..=depth])?;
        let at = comp.nodes.iter().position(|n| n.id == visit.ids[depth])?;
        let undo = undo_in(comp, list, at);
        if clip.is_none() && undo.is_some() {
            clip = Some(canvases.at(depth)?);
        }
        if clip.is_some() && comp.nodes[at].matte.is_some() {
            return None;
        }
        let node = list.nodes.get(at)?;
        let transform = around * undo.unwrap_or(Affine::IDENTITY) * node.transform;
        if depth == last {
            let mut laid = visit.clone();
            laid.transform = transform;
            laid.clip = clip?;
            return Some(laid);
        }
        let ContentState::Comp(index, Some(inner)) = &node.content else {
            return None;
        };
        around = transform;
        if let Some(outer) = &mut clip {
            *outer = Some(inside(*outer, around, &graph.comps[*index]));
        }
        list = inner;
    }
    None
}

/// The transform in `comp`, evaluated as `list`, that takes what node `at`
/// moves with back to where its pivots that have pushed in put it at their
/// laid-out scale; `None` when none has.
fn undo_in(comp: &CompGraph, list: &FrameState, mut at: usize) -> Option<Affine> {
    // Innermost pivot first: each undoes its own scale on what it carries,
    // the outer ones' scale still in place, so the next undoes its own.
    let mut undo: Option<Affine> = None;
    while let Some(parent) = comp.nodes[at].parent {
        let back = list
            .nodes
            .get(parent)
            .and_then(|state| pushed_in(&comp.nodes[parent], state));
        if let Some(back) = back {
            undo = Some(back * undo.unwrap_or(Affine::IDENTITY));
        }
        at = parent;
    }
    undo
}

/// For a pivot that has pushed in at the frame, the transform in its
/// composition that takes what it carries back to where its laid-out scale
/// puts it.
fn pushed_in(node: &Node, state: &NodeState) -> Option<Affine> {
    if !matches!(state.content, ContentState::Pivot) {
        return None;
    }
    let scale = Prop::SCALE.index();
    let [x, y] = state.values[scale].as_point()?;
    let [lx, ly] = laid_out_scale(&node.tracks[scale])?;
    if !(x > lx + EPSILON && y > ly + EPSILON) {
        return None;
    }
    let world = state.transform;
    if world.determinant().abs() <= EPSILON {
        return None;
    }
    let mut laid = state.values.clone();
    laid[scale] = Value::Point([lx, ly]);
    let own = local_transform(&state.values);
    Some(world * own.inverse() * local_transform(&laid) * world.inverse())
}

/// The scale a pivot's layout gives it, axis by axis: where its scale
/// track starts, or 1 where that is lower. A pivot laid out smaller is
/// still measured at 1, its full size, so what 1 cuts is found.
pub(crate) fn laid_out_scale(track: &PropertyTrack) -> Option<[f64; 2]> {
    let first = match track {
        PropertyTrack::Whole(track) => track.keys().first()?.value.as_point()?,
        PropertyTrack::Split(tracks) => {
            let [x, y] = tracks.as_slice() else {
                return None;
            };
            let first = |t: &nakkash_scene::Track| t.keys().first()?.value.as_number();
            [first(x)?, first(y)?]
        }
    };
    Some(first.map(|s| s.max(1.0)))
}

#[cfg(test)]
#[path = "../../tests/unit/rules/push_in.rs"]
mod tests;
