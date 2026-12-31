//! Bloat: moves the points of an outline towards its middle and the handles
//! between them away from it, so its sides swell; the other way round, its
//! points stretch out and its sides sink in (D451).

use kurbo::{BezPath, PathEl, Point, Rect};
use nakkash_format::item::props;

use crate::state::ItemState;

/// What the middle of an outline is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Center {
    /// The middle of the box around its points.
    Box,
    /// The mean of its points.
    Mean,
}

impl Center {
    /// The middle of `first` and the points after it.
    fn of(self, first: Point, rest: impl ExactSizeIterator<Item = Point>) -> Point {
        match self {
            Center::Box => rest
                .fold(Rect::from_points(first, first), |around, p| {
                    around.union_pt(p)
                })
                .center(),
            Center::Mean => {
                let count = (rest.len() + 1) as f64;
                let sum = rest.fold(first.to_vec2(), |sum, p| sum + p.to_vec2());
                (sum / count).to_point()
            }
        }
    }
}

/// Applies the `bloat` modifier `item` to each outline at `at` in `outlines`.
pub(crate) fn apply(item: &ItemState, at: &[usize], outlines: &mut [BezPath]) {
    let amount = item.number(props::BLOAT_AMOUNT);
    if !amount.is_finite() || amount == 0.0 {
        return;
    }
    let center = match item.setting("center") {
        "mean" => Center::Mean,
        _ => Center::Box,
    };
    for &i in at {
        outlines[i] = bloat(&outlines[i], amount, center);
    }
}

/// The two handles of a side and the point it ends at.
type Side = [Point; 3];

/// How far apart, in px, the ends of a closed outline may lie and still be
/// one point.
const TOUCHING: f64 = 1e-9;

/// `path` with the points of each subpath moved `amount` of their way to its
/// own `center`, and the handles as much of theirs away
/// from it. A straight side has its handles at its ends.
pub(crate) fn bloat(path: &BezPath, amount: f64, center: Center) -> BezPath {
    let mut out = BezPath::new();
    let mut sides: Vec<Side> = Vec::new();
    // Where the subpath being read starts; none between two of them.
    let mut start: Option<Point> = None;
    let mut cur = Point::ZERO;
    for el in path.elements() {
        let side = match *el {
            PathEl::MoveTo(p) => {
                if let Some(start) = start.replace(p) {
                    subpath(&mut out, start, &sides, false, amount, center);
                    sides.clear();
                }
                cur = p;
                continue;
            }
            PathEl::ClosePath => {
                if let Some(start) = start.take() {
                    // The last side may be left to the closing.
                    if cur.distance(start) > TOUCHING {
                        sides.push([cur, start, start]);
                    }
                    subpath(&mut out, start, &sides, true, amount, center);
                    sides.clear();
                    cur = start;
                }
                continue;
            }
            PathEl::LineTo(p) => [cur, p, p],
            PathEl::QuadTo(handle, p) => {
                [cur.lerp(handle, 2.0 / 3.0), p.lerp(handle, 2.0 / 3.0), p]
            }
            PathEl::CurveTo(leaving, arriving, p) => [leaving, arriving, p],
        };
        start.get_or_insert(cur);
        cur = side[2];
        sides.push(side);
    }
    if let Some(start) = start {
        subpath(&mut out, start, &sides, false, amount, center);
    }
    out
}

/// Adds the subpath from `start` along `sides` to `out`, bloated by `amount`.
fn subpath(
    out: &mut BezPath,
    start: Point,
    sides: &[Side],
    closed: bool,
    amount: f64,
    center: Center,
) {
    // A closed outline ends on its first point, which counts once.
    let ends = &sides[..sides.len().saturating_sub(usize::from(closed))];
    let middle = center.of(start, ends.iter().map(|side| side[2]));
    let point = |p: Point| p.lerp(middle, amount);
    let handle = |p: Point| p.lerp(middle, -amount);
    out.move_to(point(start));
    for &[leaving, arriving, end] in sides {
        out.curve_to(handle(leaving), handle(arriving), point(end));
    }
    if closed {
        out.close_path();
    }
}

#[cfg(test)]
#[path = "../tests/unit/bloat.rs"]
mod tests;
