//! Boundaries placed between pixels, read from the antialiasing.
//!
//! A boundary traced along the cracks between pixels is only as fine as
//! the pixels. The picture says more: a pixel on a boundary between colour
//! A and colour B that is a mix of the two is covered by B for the share
//! its colour lies along the line from A to B. Read across a crack, the
//! pixel on A's side covered by B for a share `a`, and the pixel on B's
//! side covered by A for a share `b`, put the edge `a − b` px into A's side
//! from the crack: where the coverage crosses one half. Each point of a
//! boundary moves by the offsets of the two cracks it joins, along their
//! normals: halfway between them when the cracks run on straight, by each
//! along its own normal at a turn. A pixel whose colour is no mix of the
//! two (a third colour, at a junction) says nothing, and a boundary's
//! ends, the nodes its neighbours share, never move.

use crate::fit::Point;
use crate::grid::Grid;

/// How far, in sRGB levels, a pixel may lie from the line between the two
/// colours and still be read as a mix of them.
const MIX: f32 = 24.0;

/// The left normal of each direction, east, south, west, north (`y` down).
const NORMAL: [[f64; 2]; 4] = [[0.0, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]];

/// The pixels on the left and on the right of the crack leaving `v` in
/// direction `d`.
fn sides(v: [i32; 2], d: usize) -> ([i32; 2], [i32; 2]) {
    let [x, y] = v;
    match d {
        0 => ([x, y - 1], [x, y]),
        1 => ([x, y], [x - 1, y]),
        2 => ([x - 1, y], [x - 1, y - 1]),
        _ => ([x - 1, y - 1], [x, y - 1]),
    }
}

/// The direction of the step from `a` to `b`, one lattice unit apart.
fn direction(a: [i32; 2], b: [i32; 2]) -> usize {
    match (b[0] - a[0], b[1] - a[1]) {
        (1, 0) => 0,
        (0, 1) => 1,
        (-1, 0) => 2,
        _ => 3,
    }
}

/// The share of the way from `from` to `to` that `p` lies, or `None` when
/// it lies more than [`MIX`] levels off that line.
pub(crate) fn share(p: [u8; 3], from: [u8; 3], to: [u8; 3]) -> Option<f32> {
    let (p, a, b) = (p.map(f32::from), from.map(f32::from), to.map(f32::from));
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let length = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    if length < 1.0 {
        return None;
    }
    let t = (v[0] * d[0] + v[1] * d[1] + v[2] * d[2]) / length;
    let off = [v[0] - t * d[0], v[1] - t * d[1], v[2] - t * d[2]];
    let off = (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt();
    (off <= MIX).then_some(t.clamp(0.0, 1.0))
}

/// The points of a boundary through `points`, each moved to where the
/// antialiasing puts the edge. `colours` gives, for the pixels left and
/// right of a crack, the colours of the regions on each side, or `None`
/// where there is nothing to read (the picture's border, transparency).
pub(crate) fn place(
    points: &[[i32; 2]],
    closed: bool,
    rgb: &Grid<[u8; 3]>,
    colours: impl Fn([i32; 2], [i32; 2]) -> Option<([u8; 3], [u8; 3])>,
) -> Vec<Point> {
    let pixel = |p: [i32; 2]| rgb.get(p[0] as isize, p[1] as isize);
    // Each crack's direction and how far its edge lies into the left side.
    let cracks: Vec<(usize, f64)> = points
        .windows(2)
        .map(|w| {
            let d = direction(w[0], w[1]);
            let (left, right) = sides(w[0], d);
            let offset = match (colours(left, right), pixel(left), pixel(right)) {
                (Some((a, b)), Some(on_a), Some(on_b)) => {
                    let into_a = share(on_a, a, b).unwrap_or(0.0);
                    let into_b = share(on_b, b, a).unwrap_or(0.0);
                    f64::from(into_a - into_b).clamp(-0.5, 0.5)
                }
                _ => 0.0,
            };
            (d, offset)
        })
        .collect();
    let n = cracks.len();
    let moved = |i: usize, before: (usize, f64), after: (usize, f64)| -> Point {
        let base = [f64::from(points[i][0]), f64::from(points[i][1])];
        let (n1, n2) = (NORMAL[before.0], NORMAL[after.0]);
        match before.0 == after.0 {
            true => {
                let o = (before.1 + after.1) / 2.0;
                [base[0] + n1[0] * o, base[1] + n1[1] * o]
            }
            false => [
                base[0] + n1[0] * before.1 + n2[0] * after.1,
                base[1] + n1[1] * before.1 + n2[1] * after.1,
            ],
        }
    };
    let mut out: Vec<Point> = points
        .iter()
        .map(|p| [f64::from(p[0]), f64::from(p[1])])
        .collect();
    match closed {
        true if n > 0 => {
            for i in 0..n {
                out[i] = moved(i, cracks[(i + n - 1) % n], cracks[i]);
            }
            out[n] = out[0];
        }
        _ => {
            for i in 1..n {
                out[i] = moved(i, cracks[i - 1], cracks[i]);
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "../tests/unit/subpixel.rs"]
mod tests;
