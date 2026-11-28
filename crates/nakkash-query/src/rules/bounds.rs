//! Bounds rules: `offscreen` for the canvas, `unsafe` for the title-safe area inside it.
//!
//! Under a pivot that pushes in, they measure a layer where the layout put
//! it, at the pivot's scale 1 ([D95]): a push-in crops what sits next to
//! its focus on purpose.
//!
//! [D95]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d95-a-push-in-and-a-matched-push-are-checked-as-the-layout-and-the-beats-not-as-their-crossing

use super::{EPSILON, Overshoot, Rule, draws, list_at, overshoot, visible};
use crate::report::{Code, Severity};
use kurbo::{Affine, Rect};
use nakkash_format::Value;
use nakkash_format::property::Prop;
use nakkash_scene::{
    ContentState, FrameState, Node, NodeState, PropertyTrack, SceneGraph, Visit, local_transform,
};

/// The title-safe area keeps this fraction of the canvas free on each side.
const SAFE_INSET: f64 = 0.05;

/// A visible node must lie inside the canvas.
pub(super) const OFFSCREEN: Rule = Rule {
    code: Code::Offscreen,
    severity: Severity::Error,
    suppressed_by: None,
    evaluate: offscreen,
    // Aim at the safe area so one edit clears both rules.
    areas: |graph| (canvas(graph), safe_area(graph)),
};

/// A visible node should lie inside the title-safe area.
pub(super) const UNSAFE: Rule = Rule {
    code: Code::Unsafe,
    severity: Severity::Warning,
    // An off-screen node is also outside the safe area; say it once.
    suppressed_by: Some(Code::Offscreen),
    evaluate: outside_safe_area,
    areas: |graph| (safe_area(graph), safe_area(graph)),
};

/// The whole canvas.
fn canvas(graph: &SceneGraph) -> Rect {
    Rect::new(0.0, 0.0, graph.root.width, graph.root.height)
}

/// The title-safe area of the canvas.
fn safe_area(graph: &SceneGraph) -> Rect {
    let (dx, dy) = (
        graph.root.width * SAFE_INSET,
        graph.root.height * SAFE_INSET,
    );
    Rect::new(dx, dy, graph.root.width - dx, graph.root.height - dy)
}

fn offscreen(visit: &Visit<'_>, graph: &SceneGraph) -> Option<Overshoot> {
    if !(visible(visit) && draws(visit)) || shows_a_comp(visit) || adjusts(visit, graph) {
        return None;
    }
    overshoot(visit, canvas(graph)).or_else(|| wider_text(visit, canvas(graph)))
}

/// A text wider or taller than `area`: a shape that size may be a backdrop
/// cropped on purpose, but words that size are cut, by what they reach past
/// it on its farther side.
fn wider_text(visit: &Visit<'_>, area: Rect) -> Option<Overshoot> {
    if !matches!(visit.node.content, ContentState::Text { .. }) {
        return None;
    }
    let b = visit.drawn()?;
    let x = (area.x0 - b.x0).max(b.x1 - area.x1);
    let y = (area.y0 - b.y0).max(b.y1 - area.y1);
    let amount = x.max(y);
    (amount > EPSILON).then_some(Overshoot { amount })
}

fn outside_safe_area(visit: &Visit<'_>, graph: &SceneGraph) -> Option<Overshoot> {
    if !(visible(visit) && draws(visit)) || shows_a_comp(visit) || adjusts(visit, graph) {
        return None;
    }
    overshoot(visit, safe_area(graph))
}

/// Whether the node shows a composition. Its box is the composition's
/// canvas, which may be larger than what it draws there; what it draws is
/// measured at its own layers, at any depth, so the canvas is not, and a
/// composition placed, scaled or cropped whole is judged by its content.
fn shows_a_comp(visit: &Visit<'_>) -> bool {
    matches!(visit.node.content, ContentState::Comp(..))
}

/// Whether the node is an adjustment layer: its effects change what is
/// below it where its box lies, and it draws nothing of its own, so a box
/// past the edge cuts nothing and only leaves less of the canvas adjusted.
fn adjusts(visit: &Visit<'_>, graph: &SceneGraph) -> bool {
    graph
        .node_at(&visit.ids)
        .is_some_and(|(node, _)| node.adjust)
}

/// The node in `visit` as it lands at frame `state` with every pivot it
/// moves with in its own composition that has pushed in back at scale 1,
/// for the bounds rules to measure ([D95]); `None` when no such pivot is
/// pushed in at the frame, and the node is measured as drawn.
///
/// A pivot has pushed in when its scale is above 1 on both axes and its
/// scale track starts at 1 or below on both: it rose from the layout's
/// scale. A pivot scaled up for good is the layout, and is measured as
/// drawn. A node seen through a camera, or matted, whose matte may or may
/// not move with the pivot, is measured as drawn too.
///
/// [D95]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d95-a-push-in-and-a-matched-push-are-checked-as-the-layout-and-the-beats-not-as-their-crossing
pub(crate) fn before_push_in<'a>(
    visit: &Visit<'a>,
    graph: &SceneGraph,
    state: &FrameState,
) -> Option<Visit<'a>> {
    if visit.projected {
        return None;
    }
    let (_, comp) = graph.node_at(&visit.ids)?;
    let (own, outer) = visit.ids.split_last()?;
    let (around, list) = list_at(outer, state)?;
    let mut at = comp.nodes.iter().position(|n| n.id == *own)?;
    if comp.nodes[at].matte.is_some() {
        return None;
    }
    // Innermost pivot first: each undoes its own scale on what it carries,
    // the outer ones' scale still in place, so the next undoes its own.
    let mut undo: Option<Affine> = None;
    while let Some(parent) = comp.nodes[at].parent {
        if let Some(back) = pushed_in(&comp.nodes[parent], list.nodes.get(parent)?) {
            undo = Some(back * undo.unwrap_or(Affine::IDENTITY));
        }
        at = parent;
    }
    let mut laid = visit.clone();
    laid.transform = around * undo? * visit.node.transform;
    Some(laid)
}

/// For a pivot that has pushed in at the frame ([`before_push_in`]), the
/// transform in its composition that takes what it carries back to where
/// its scale 1 puts it.
fn pushed_in(node: &Node, state: &NodeState) -> Option<Affine> {
    if !matches!(state.content, ContentState::Pivot) {
        return None;
    }
    let scale = Prop::SCALE.index();
    let [x, y] = state.values[scale].as_point()?;
    let above = |s: f64| s > 1.0 + EPSILON;
    if !(above(x) && above(y)) || first_scale(&node.tracks[scale]).into_iter().any(above) {
        return None;
    }
    let world = state.transform;
    if world.determinant().abs() <= EPSILON {
        return None;
    }
    let mut laid = state.values.clone();
    laid[scale] = Value::Point([1.0, 1.0]);
    let own = local_transform(&state.values);
    Some(world * own.inverse() * local_transform(&laid) * world.inverse())
}

/// The components of a scale track's first key.
fn first_scale(track: &PropertyTrack) -> Vec<f64> {
    match track {
        PropertyTrack::Whole(track) => track.keys()[0].value.components().to_vec(),
        PropertyTrack::Split(tracks) => tracks
            .iter()
            .map(|t| t.keys()[0].value.components()[0])
            .collect(),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/rules/bounds.rs"]
mod tests;
