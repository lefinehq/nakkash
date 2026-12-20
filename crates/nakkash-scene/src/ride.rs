//! Riding an outline ([D158]): a layer placed at a share of the way along
//! an outline another layer draws, by arc length.
//!
//! The outline is one item of the ridden layer, a shape item that draws an
//! outline or a mask, sampled at that layer's own time and taken through
//! the groups around it into the layer's own coordinates ([`Ride::outline`]).
//! [`point_along`] finds the point and the way the outline runs there;
//! evaluation takes both into the rider's parent's space and adds them to
//! the rider's position and depth, before its chains are posed and before
//! anything is placed.
//!
//! [D158]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md

use kurbo::{Affine, BezPath, ParamCurve, ParamCurveArclen, PathEl, PathSeg, Point, Vec2};
use nakkash_format::item::props::MASK_PATH;

use crate::evaluate::{Moment, sample};
use crate::graph::ItemNode;
use crate::shape::{self, bezier};
use crate::state::ItemState;
use crate::track::ARC_ACCURACY;

/// The outline a node rides, compiled: the ridden node, and its item with
/// the groups around it, kept even when hidden, since a guide need not
/// draw.
#[derive(Debug, Clone, PartialEq)]
pub struct Ride {
    /// The index of the node in the same list that holds the outline.
    pub node: usize,
    /// The groups around the item, outermost first, each without its items.
    pub groups: Vec<ItemNode>,
    /// The item: a shape item that draws an outline, or a mask.
    pub item: ItemNode,
    /// Whether `item` is a mask of the node rather than a shape item.
    pub mask: bool,
}

impl Ride {
    /// The outline at `local`, a moment of the ridden node's own clock, in
    /// that node's own coordinates: the item's outline through the
    /// transforms of the groups around it. A mask's is its path as written.
    pub(crate) fn outline(&self, local: Moment) -> BezPath {
        let into = self.groups.iter().fold(Affine::IDENTITY, |into, group| {
            into * shape::group_transform(&state(group, local)).0
        });
        let item = state(&self.item, local);
        let outline = match self.mask {
            true => bezier(item.path(MASK_PATH)),
            false => shape::outline(&item).expect("validation keeps rides to outlines"),
        };
        into * outline
    }
}

/// The outline of mask `node` at `local`, a moment of its layer's own
/// clock, in that layer's coordinates: its path as written.
pub(crate) fn mask_outline(node: &ItemNode, local: Moment) -> BezPath {
    bezier(state(node, local).path(MASK_PATH))
}

/// One item's own values at `local`, without its items.
fn state(node: &ItemNode, local: Moment) -> ItemState {
    ItemState {
        kind: node.kind,
        id: node.id.clone(),
        values: sample(node.kind.registry.rows, &node.tracks, local),
        mix: 1.0,
        settings: node.settings.clone(),
        items: Vec::new(),
        integrals: node.integrals.clone(),
    }
}

/// The point `progress` of the way along `path` by arc length, and the unit
/// way the path runs there (zero where it has none, as on a path of no
/// length).
///
/// 0 is the path's start and 1 its end. A closed outline (one subpath that
/// closes, or ends where it starts) wraps, so 1.25 is a quarter of the way
/// round again and −0.25 three quarters, a whole lap past 0 sitting at the
/// end with the way it arrives; an open one holds its ends.
/// Subpaths follow one another in order, the jump between them taking no
/// length. `None` for a path with no segment.
pub fn point_along(path: &BezPath, progress: f64) -> Option<(Point, Vec2)> {
    let segments: Vec<PathSeg> = path.segments().collect();
    let lengths: Vec<f64> = segments.iter().map(|s| s.arclen(ARC_ACCURACY)).collect();
    let total: f64 = lengths.iter().sum();
    let first = *segments.first()?;
    if !(total > 0.0 && total.is_finite()) {
        return Some((first.eval(0.0), Vec2::ZERO));
    }
    // Round a closed outline, each whole lap ends at the end, not back at
    // the start, so a rider that stops there keeps the way it arrived.
    let share = match (closed(path), progress.rem_euclid(1.0)) {
        (true, 0.0) if progress > 0.0 => 1.0,
        (true, share) => share,
        (false, _) => progress.clamp(0.0, 1.0),
    };
    let mut left = share * total;
    // The segment the point lies on, skipping those of no length; the
    // last with length when rounding runs past the end.
    let last = lengths.iter().rposition(|&l| l > 0.0)?;
    for (i, (segment, &length)) in segments.iter().zip(&lengths).enumerate() {
        if length <= 0.0 {
            continue;
        }
        if left <= length || i == last {
            let t = segment.inv_arclen(left.min(length), ARC_ACCURACY);
            return Some((segment.eval(t), way(*segment, t)));
        }
        left -= length;
    }
    None
}

/// Whether `path` is one subpath that closes, or ends where it starts.
pub(crate) fn closed(path: &BezPath) -> bool {
    let elements = path.elements();
    let starts = elements
        .iter()
        .filter(|el| matches!(el, PathEl::MoveTo(_)))
        .count();
    let (Some(PathEl::MoveTo(start)), Some(end)) = (elements.first(), elements.last()) else {
        return false;
    };
    starts == 1
        && match end {
            PathEl::ClosePath => true,
            end => end.end_point() == Some(*start),
        }
}

/// The unit way `segment` runs at `t`: its derivative, or where that
/// vanishes (a cubic whose handle sits on its end) the chord about `t`.
pub(crate) fn way(segment: PathSeg, t: f64) -> Vec2 {
    use kurbo::ParamCurveDeriv;
    let deriv = match segment {
        PathSeg::Line(line) => line.p1 - line.p0,
        PathSeg::Quad(quad) => quad.deriv().eval(t).to_vec2(),
        PathSeg::Cubic(cubic) => cubic.deriv().eval(t).to_vec2(),
    };
    let deriv = match deriv.hypot() > 1e-9 {
        true => deriv,
        false => segment.eval((t + 1e-4).min(1.0)) - segment.eval((t - 1e-4).max(0.0)),
    };
    let length = deriv.hypot();
    match length > 0.0 && length.is_finite() {
        true => deriv / length,
        false => Vec2::ZERO,
    }
}

#[cfg(test)]
#[path = "../tests/unit/ride.rs"]
mod tests;
