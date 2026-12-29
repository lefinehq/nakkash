//! Outlines about a middle with y up, for the formats that measure so: the
//! ones a size makes, and their paths in the layered model, whose y is down.

use crate::model::{Path, Vertex};

/// The handle of a quarter circle drawn as one cubic, as a share of its
/// radius.
const ROUND: f64 = 0.552_284_749_8;
/// The points of an outline, from its middle with y up.
pub(crate) type Outline = Vec<Vertex>;

/// `vertices` as a path with y down, each side as many px as stated.
pub(crate) fn in_px(mut vertices: Outline, closed: bool, [across, up]: [f64; 2]) -> Path {
    let px = |[x, y]: [f64; 2]| [x * across, -y * up];
    for vertex in &mut vertices {
        *vertex = Vertex {
            point: px(vertex.point),
            in_tangent: px(vertex.in_tangent),
            out_tangent: px(vertex.out_tangent),
        };
    }
    Path { closed, vertices }
}

/// A corner without handles.
pub(crate) fn corner(point: [f64; 2]) -> Vertex {
    Vertex {
        point,
        in_tangent: [0.0; 2],
        out_tangent: [0.0; 2],
    }
}

/// An ellipse from its right end, counter-clockwise.
pub(crate) fn ellipse(width: f64, height: f64) -> Outline {
    let (x, y) = (width / 2.0, height / 2.0);
    [
        ([x, 0.0], [0.0, y]),
        ([0.0, y], [-x, 0.0]),
        ([-x, 0.0], [0.0, -y]),
        ([0.0, -y], [x, 0.0]),
    ]
    .map(|(point, along)| Vertex {
        point,
        in_tangent: along.map(|side| -side * ROUND),
        out_tangent: along.map(|side| side * ROUND),
    })
    .into()
}

/// A rectangle as a line around it is written: [`rounded`] from the middle
/// of its right side ([D456]).
///
/// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
pub(crate) fn written(width: f64, height: f64, radius: f64) -> Outline {
    let mut outline = rounded(width, height, radius);
    // The right side goes up to where the last corner starts to be round.
    let last = if radius > 0.0 { outline.pop() } else { None };
    outline.splice(0..0, [corner([width / 2.0, 0.0])].into_iter().chain(last));
    outline
}

/// The box around the words of a text, as a line around it is written:
/// [`rounded`] from its upper left corner, clockwise ([D485]).
///
/// [D485]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D485-the-box-of-a-text-is-a-shape-where-its-outline-is-drawn.md
pub(crate) fn around_words(width: f64, height: f64, radius: f64) -> Outline {
    let mut outline = rounded(width, height, radius);
    outline.reverse();
    for vertex in &mut outline {
        std::mem::swap(&mut vertex.in_tangent, &mut vertex.out_tangent);
    }
    // Of four corners the third is now the upper left; of eight points the
    // sixth is where the round one starts.
    let first = if radius > 0.0 { 5 } else { 2 };
    outline.rotate_left(first);
    outline
}

/// A rectangle from the right end of its top, counter-clockwise, its
/// corners round by `radius`.
pub(crate) fn rounded(width: f64, height: f64, radius: f64) -> Outline {
    let (x, y) = (width / 2.0, height / 2.0);
    if radius <= 0.0 {
        return [[x, y], [-x, y], [-x, -y], [x, -y]].map(corner).into();
    }
    let (r, k) = (radius, radius * ROUND);
    let starts = |point: [f64; 2], in_tangent: [f64; 2]| Vertex {
        in_tangent,
        ..corner(point)
    };
    let ends = |point: [f64; 2], out_tangent: [f64; 2]| Vertex {
        out_tangent,
        ..corner(point)
    };
    vec![
        starts([x - r, y], [k, 0.0]),
        ends([r - x, y], [-k, 0.0]),
        starts([-x, y - r], [0.0, k]),
        ends([-x, r - y], [0.0, -k]),
        starts([r - x, -y], [-k, 0.0]),
        ends([x - r, -y], [k, 0.0]),
        starts([x, r - y], [0.0, -k]),
        ends([x, y - r], [0.0, k]),
    ]
}
