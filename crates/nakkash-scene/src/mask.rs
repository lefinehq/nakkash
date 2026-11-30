//! Where a layer's masks may let it draw, as a box in its own coordinates
//! ([D55]): what a check that measures boxes, not px, can know of them.
//!
//! The box is conservative: no px the masks keep falls outside it, though
//! many inside it may be cut. A mask that adds keeps no more than its
//! outline, grown by its expansion and feather; one that intersects keeps
//! no more than the masks before it and its outline both; one that
//! subtracts, or one that keeps the outside of its outline, never makes
//! the box smaller, since what it keeps is not a box.
//!
//! [D55]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d55-masks-are-items-that-cut-a-layers-content-before-its-effects

use kurbo::{Rect, Shape};
use nakkash_format::item::props::{MASK_EXPAND, MASK_FEATHER, MASK_OPACITY, MASK_PATH};

use crate::ItemState;
use crate::shape::bezier;

/// How a mask's mode combines what it keeps with what the masks before it
/// keep, as boxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Combine {
    /// It keeps what they keep, and what it covers: the boxes' union.
    Joins,
    /// It keeps no more than what they keep and it covers both: the boxes'
    /// intersection.
    Narrows,
    /// It keeps no more than they keep: their box.
    Takes,
    /// It does not cut: it is passed over.
    Skipped,
}

/// Each choice of the mask kind's `mode` setting, by name, and how it
/// combines its box. Masks combine px by px as the rasteriser does: `add`
/// and `lighten` keep the more of the two, `difference` keeps where either
/// is, `intersect` and `darken` keep the less, `subtract` takes its own away.
pub(crate) const MODES: [(&str, Combine); 7] = [
    ("add", Combine::Joins),
    ("lighten", Combine::Joins),
    ("difference", Combine::Joins),
    ("intersect", Combine::Narrows),
    ("darken", Combine::Narrows),
    ("subtract", Combine::Takes),
    ("none", Combine::Skipped),
];

/// The px beyond a mask's grown outline that its edge may still reach: the
/// rasteriser's edge smoothing and the last px of the box passes its
/// feather is blurred by.
const EDGE: f64 = 3.0;

/// The box, in the layer's own coordinates, outside which `masks`, a
/// layer's masks at one frame in order, keep nothing: `None` when they may
/// keep px anywhere (no mask cuts, or what they keep is no box), an empty
/// box when they keep nothing.
pub fn mask_box(masks: &[ItemState]) -> Option<Rect> {
    let mut cutting = masks
        .iter()
        .map(|mask| (combine(mask), mask))
        .filter(|(combine, _)| *combine != Some(Combine::Skipped))
        .peekable();
    // The masks start from nothing when the first one adds, from the whole
    // layer when it takes or narrows.
    let mut kept = match cutting.peek()?.0? {
        Combine::Joins => Some(Rect::ZERO),
        _ => None,
    };
    for (combine, mask) in cutting {
        let own = covered(mask);
        kept = match combine? {
            Combine::Joins => kept.zip(own).map(|(a, b)| joined(a, b)),
            Combine::Narrows => narrowed(kept, own),
            Combine::Takes | Combine::Skipped => kept,
        };
    }
    kept
}

/// How `mask` combines, by its mode; `None` for a mode [`MODES`] does not
/// name, which keeps the box from saying anything.
fn combine(mask: &ItemState) -> Option<Combine> {
    let mode = mask.setting("mode");
    MODES
        .iter()
        .find(|(name, _)| *name == mode)
        .map(|(_, combine)| *combine)
}

/// The box `mask` covers on its own: its outline's, grown by its expansion
/// and feather; an empty box when it covers nothing, `None` when it covers
/// what is outside its outline.
fn covered(mask: &ItemState) -> Option<Rect> {
    if mask.number(MASK_OPACITY) <= 0.0 {
        return Some(Rect::ZERO);
    }
    if mask.setting("keep") == "outside" {
        return None;
    }
    let outline = bezier(mask.path(MASK_PATH));
    if outline.elements().is_empty() {
        return Some(Rect::ZERO);
    }
    let grow = mask.number(MASK_EXPAND).max(0.0) + EDGE;
    let [fx, fy] = mask.point(MASK_FEATHER);
    Some(outline.bounding_box().inflate(grow + fx, grow + fy))
}

/// The box both `a` and `b` lie in; one of them when the other is empty.
fn joined(a: Rect, b: Rect) -> Rect {
    match (a.area() > 0.0, b.area() > 0.0) {
        (false, _) => b,
        (_, false) => a,
        _ => a.union(b),
    }
}

/// The part of `a` inside `b`, where `None` is everywhere.
pub(crate) fn narrowed(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.intersect(b)),
        (a, b) => a.or(b),
    }
}

#[cfg(test)]
#[path = "../tests/unit/mask.rs"]
mod tests;
