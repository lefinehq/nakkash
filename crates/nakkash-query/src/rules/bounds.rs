//! Bounds rules: `offscreen` for the canvas, `unsafe` for the title-safe area inside it.
//!
//! A shape larger than an area may bleed past it on purpose; words that
//! size are cut, and both rules measure them. Under a pivot that pushes in,
//! they measure a layer where the layout put it ([`super::push_in`]).

use super::{Overshoot, Rule, draws, overshoot, visible};
use crate::report::{Code, Severity};
use kurbo::Rect;
use nakkash_scene::{ContentState, SceneGraph, Visit};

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
    overshoot(visit, canvas(graph), bleeds(visit))
}

fn outside_safe_area(visit: &Visit<'_>, graph: &SceneGraph) -> Option<Overshoot> {
    if !(visible(visit) && draws(visit)) || shows_a_comp(visit) || adjusts(visit, graph) {
        return None;
    }
    overshoot(visit, safe_area(graph), bleeds(visit))
}

/// Whether the node may bleed past an area it is larger than on purpose:
/// a shape or a picture that size may be a backdrop cropped by the edge,
/// but words that size are cut.
pub(crate) fn bleeds(visit: &Visit<'_>) -> bool {
    !matches!(visit.node.content, ContentState::Text { .. })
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

#[cfg(test)]
#[path = "../../tests/unit/rules/bounds.rs"]
mod tests;
