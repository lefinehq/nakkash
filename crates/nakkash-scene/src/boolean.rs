//! Boolean operations on outlines: the area two outlines cover together,
//! one without the other, both, or one but not both.
//!
//! An outline covers the points it winds around, as a fill of the
//! `nonzero` rule paints it; an open subpath is closed by a straight line,
//! as a fill closes it. A result is made of simple closed contours that do
//! not cross: outer ones run clockwise on the screen and holes the other
//! way, so it covers the same area under either fill rule. Curves stay curves: the contours are cubic
//! pieces of the inputs, cut where they cross, within [`ACCURACY`].
//!
//! Shape modifiers that work on areas build on this: merging outlines
//! today, and any later one that needs a union or a difference.

use kurbo::{BezPath, PathEl, Shape};
use linesweeper::topology::{BinaryWindingNumber, Topology};

/// How far, in the outlines' own units, a result may stray from the exact
/// one: a thousandth of a pixel at scale 1.
pub(crate) const ACCURACY: f64 = 1e-3;

/// How two areas combine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    /// What either covers.
    Union,
    /// What the first covers and the second does not.
    Difference,
    /// What both cover.
    Intersection,
    /// What one covers and the other does not.
    Xor,
}

impl Op {
    /// Whether a point is in the result, from whether each side covers it.
    fn keeps(self, a: bool, b: bool) -> bool {
        match self {
            Op::Union => a || b,
            Op::Difference => a && !b,
            Op::Intersection => a && b,
            Op::Xor => a != b,
        }
    }
}

/// The area `a` covers combined by `op` with the area `b` covers, as
/// simple contours. An outline with a coordinate that is not finite covers
/// nothing.
pub(crate) fn combine(a: &BezPath, b: &BezPath, op: Op) -> BezPath {
    let (a, b) = (finite(closed(a)), finite(closed(b)));
    let eps = accuracy(&a, &b);
    let Ok(topology) = Topology::<BinaryWindingNumber>::from_paths_binary(&a, &b, eps) else {
        unreachable!("every subpath was closed")
    };
    let contours = topology.contours(|w| op.keeps(w.shape_a != 0, w.shape_b != 0));
    let mut out = BezPath::new();
    for contour in contours.contours() {
        out.extend(contour.path.iter());
    }
    out
}

/// The area `path` covers, as simple contours: the outline with its
/// crossings resolved.
pub(crate) fn region(path: &BezPath) -> BezPath {
    combine(path, &BezPath::new(), Op::Union)
}

/// The area `path` winds round clockwise on the screen more often than the
/// other way, as simple contours.
pub(crate) fn wound(path: &BezPath) -> BezPath {
    let (path, none) = (finite(closed(path)), BezPath::new());
    let eps = accuracy(&path, &none);
    let Ok(topology) = Topology::<BinaryWindingNumber>::from_paths_binary(&path, &none, eps) else {
        unreachable!("every subpath was closed")
    };
    let mut out = BezPath::new();
    for contour in topology.contours(|w| w.shape_a > 0).contours() {
        out.extend(contour.path.iter());
    }
    out
}

/// `path` with every open subpath closed, and without subpaths that have no
/// segment.
fn closed(path: &BezPath) -> BezPath {
    let mut out = BezPath::new();
    // Whether a subpath is being written, and whether it has a segment yet.
    let (mut open, mut drawn) = (false, false);
    let mut pending = None;
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if open && drawn {
                    out.close_path();
                }
                (open, drawn) = (true, false);
                pending = Some(p);
            }
            PathEl::ClosePath => {
                if open && drawn {
                    out.close_path();
                }
                (open, drawn) = (false, false);
            }
            segment => {
                if let Some(p) = pending.take() {
                    out.move_to(p);
                }
                out.push(segment);
                drawn = true;
            }
        }
    }
    if open && drawn {
        out.close_path();
    }
    out
}

/// `path`, or nothing if a coordinate of it is not finite.
fn finite(path: BezPath) -> BezPath {
    match path.is_finite() {
        true => path,
        false => BezPath::new(),
    }
}

/// The finest accuracy the sweep is asked for, as a share of the largest
/// coordinate: 2^20 units in the last place of it, about 2.3 × 10⁻¹⁰.
///
/// The sweep's own choice is 64 units in the last place, an analysis its
/// authors made for lines; on cubics it can lose the order of two curves
/// and panic (an unwrap of `None` in `linesweeper`'s curve module, or a
/// debug assertion on the same order in a debug build). A repeater whose
/// copies scale by hundreds of percent each reaches it within a few
/// copies (case `crash-linesweeper-exclude-4092`). Of 400 random merges
/// of such repeaters, 64 units panicked on 1 in an optimised build and 14
/// in a debug one; 2^20 on none in either, nor on any of the cases' sweeps
/// at any scale from 2^-175 to 1. Below a reach of about 4.3 × 10⁶ px
/// [`ACCURACY`] is the coarser, so this changes nothing a canvas shows.
const RELATIVE_ACCURACY: f64 = f64::EPSILON * 1_048_576.0;

/// The sweep's accuracy for two outlines: [`ACCURACY`], or coarser where
/// their coordinates are so large that floating point cannot do better
/// ([`RELATIVE_ACCURACY`] of the largest).
fn accuracy(a: &BezPath, b: &BezPath) -> f64 {
    let bounds = [a, b]
        .into_iter()
        .filter(|p| !p.elements().is_empty())
        .map(|p| p.bounding_box())
        .reduce(|x, y| x.union(y));
    let reach = bounds.map_or(0.0, |r| {
        r.min_x()
            .abs()
            .max(r.max_x().abs())
            .max(r.min_y().abs())
            .max(r.max_y().abs())
    });
    ACCURACY.max(reach * RELATIVE_ACCURACY)
}

#[cfg(test)]
#[path = "../tests/unit/boolean.rs"]
mod tests;
