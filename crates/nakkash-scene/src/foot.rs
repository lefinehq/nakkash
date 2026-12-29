//! Contours that start at their foot: where the original of a composition of
//! nodes starts what joining shapes leaves ([D484]).
//!
//! [D484]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D484-a-merge-may-start-its-outlines-at-their-foot.md

use kurbo::{BezPath, ParamCurve, ParamCurveExtrema, PathEl, PathSeg, Point};

/// How far apart, in px, two points are that count as one, or as high.
const NEAR: f64 = 1e-3;

/// The closed contours of `path`, each the other way round and from the end of the
/// first side that rises from its lowest point, the left of two as low. A
/// side that is a curve rises from its very start.
pub(crate) fn first(path: &BezPath) -> Vec<BezPath> {
    let mut out = Vec::new();
    let mut from = 0;
    let elements = path.elements();
    for at in 1..=elements.len() {
        if at < elements.len() && !matches!(elements[at], PathEl::MoveTo(_)) {
            continue;
        }
        let contour = BezPath::from_vec(elements[from..at].to_vec());
        from = at;
        out.push(turned(&contour));
    }
    out
}

/// One contour the other way round, from its foot.
fn turned(contour: &BezPath) -> BezPath {
    let mut sides: Vec<PathSeg> = contour.segments().map(|side| side.reverse()).collect();
    sides.reverse();
    sides.retain(|side| (side.end() - side.start()).hypot() > NEAR || !is_line(side));
    let Some((at, part)) = foot(&sides) else {
        return contour.clone();
    };
    if part > 0.0 {
        let side = sides[at];
        sides.splice(
            at..=at,
            [side.subsegment(0.0..part), side.subsegment(part..1.0)],
        );
        sides.rotate_left(at + 1);
    } else {
        sides.rotate_left(at);
    }
    let flat = |side: &PathSeg| is_line(side) && (side.end().y - side.start().y).abs() <= NEAR;
    let mut skip = sides.iter().take_while(|side| flat(side)).count();
    if sides.get(skip).is_some_and(is_line) {
        skip += 1;
    }
    let count = sides.len();
    sides.rotate_left(skip % count);
    let mut out = BezPath::new();
    out.move_to(sides[0].start());
    for side in sides {
        out.push(side.as_path_el());
    }
    out.close_path();
    out
}

/// Whether `side` is straight: combining areas leaves lines as cubics.
fn is_line(side: &PathSeg) -> bool {
    let (from, to) = (side.start(), side.end());
    let way = to - from;
    let far = |point: Point| (way.cross(point - from) / way.hypot().max(NEAR)).abs() <= NEAR;
    match side {
        PathSeg::Line(_) => true,
        PathSeg::Quad(quad) => far(quad.p1),
        PathSeg::Cubic(cubic) => far(cubic.p1) && far(cubic.p2),
    }
}

/// The side the lowest point of `sides` is on, the left of two as low, and
/// how far along: 0 at its start, never at its end.
fn foot(sides: &[PathSeg]) -> Option<(usize, f64)> {
    let mut best: Option<(Point, usize, f64)> = None;
    for (at, side) in sides.iter().enumerate() {
        let inner = side.extrema().into_iter();
        for part in std::iter::once(0.0).chain(inner) {
            // An extremum at an end is that end.
            let point = side.eval(part);
            if (point - side.end()).hypot() <= NEAR {
                continue;
            }
            let part = match (point - side.start()).hypot() <= NEAR {
                true => 0.0,
                false => part,
            };
            let lower = best.is_none_or(|(low, _, _)| {
                point.y > low.y + NEAR || (point.y >= low.y - NEAR && point.x < low.x - NEAR)
            });
            if lower {
                best = Some((point, at, part));
            }
        }
    }
    best.map(|(_, at, part)| (at, part))
}

#[cfg(test)]
#[path = "../tests/unit/foot.rs"]
mod tests;
