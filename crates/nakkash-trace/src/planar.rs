//! The planar map of a labelled picture: the boundaries between regions as
//! edges, each traced once and shared by the two regions it parts, and
//! each region as loops of those edges.
//!
//! Boundaries run along the cracks between pixels, on the lattice of pixel
//! corners: pixel `(x, y)` covers `[x, x + 1] × [y, y + 1]`, so a lattice
//! point is a point of the scene in px. A region's loops keep it on their
//! left as they go, turning left wherever the region stops ahead: that
//! counts regions as 4-connected, as they were labelled, and makes outer
//! loops and holes run opposite ways, so they fill by `nonzero`.
//!
//! A **node** is a lattice point where three or more labels meet, or two
//! meet across a diagonal. Between two nodes a loop runs along one other
//! region; that run is an **edge**, and the neighbour tracing the same run
//! the other way finds it by its far end and takes it reversed. A loop
//! with no node is an edge of its own (an island), found from the other
//! side by its topmost, then leftmost, point. Since both neighbours draw
//! one edge with one fit, they meet with no gap and no overlap.

use std::collections::HashMap;

use crate::grid::Grid;

/// The label of everything outside the picture.
pub(crate) const OUTSIDE: u32 = u32::MAX;

/// The steps along the lattice: east, south, west, north (`y` down).
const STEP: [[i32; 2]; 4] = [[1, 0], [0, 1], [-1, 0], [0, -1]];

/// A boundary between two regions.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Edge {
    /// The lattice points along it, ends included; a closed edge ends on
    /// its first point.
    pub points: Vec<[i32; 2]>,
    /// The label on its left, going from its first point to its last.
    pub left: u32,
    /// The label on its right.
    pub right: u32,
    /// Whether it is a loop with no node.
    pub closed: bool,
}

/// One edge as a loop of a face runs along it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Side {
    /// The edge.
    pub edge: u32,
    /// Whether the loop runs along it from its last point to its first.
    pub reversed: bool,
}

/// A region and its loops: the outer one and its holes, each a ring of
/// edges joined end to end.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Face {
    /// The region's label.
    pub label: u32,
    /// Its loops.
    pub loops: Vec<Vec<Side>>,
}

/// The edges and the faces made of them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Map {
    /// Every edge, once.
    pub edges: Vec<Edge>,
    /// The faces traced, in the order of their first pixels.
    pub faces: Vec<Face>,
}

/// The labelled picture, read with [`OUTSIDE`] beyond its sides.
struct Lattice<'a> {
    label: &'a Grid<u32>,
}

impl Lattice<'_> {
    fn at(&self, x: i32, y: i32) -> u32 {
        self.label.get(x as isize, y as isize).unwrap_or(OUTSIDE)
    }

    /// The pixel on the left of the crack leaving `v` in direction `d`.
    fn left(&self, v: [i32; 2], d: usize) -> u32 {
        let [x, y] = v;
        match d {
            0 => self.at(x, y - 1),
            1 => self.at(x, y),
            2 => self.at(x - 1, y),
            _ => self.at(x - 1, y - 1),
        }
    }

    /// The pixel on its right.
    fn right(&self, v: [i32; 2], d: usize) -> u32 {
        let [x, y] = v;
        match d {
            0 => self.at(x, y),
            1 => self.at(x - 1, y),
            2 => self.at(x - 1, y - 1),
            _ => self.at(x, y - 1),
        }
    }

    /// Whether three or more labels meet at `v`, or two across a diagonal.
    fn is_node(&self, v: [i32; 2]) -> bool {
        let [x, y] = v;
        let (tl, tr, bl, br) = (
            self.at(x - 1, y - 1),
            self.at(x, y - 1),
            self.at(x - 1, y),
            self.at(x, y),
        );
        if tl == br && tr == bl && tl != tr {
            return true;
        }
        let mut seen = [tl, tr, bl, br];
        seen.sort_unstable();
        let distinct = 1 + seen.windows(2).filter(|w| w[0] != w[1]).count();
        distinct >= 3
    }

    /// The direction a loop keeping `face` on its left leaves `v` by, having
    /// arrived going `d`.
    fn turn(&self, v: [i32; 2], d: usize, face: u32) -> usize {
        if self.left(v, d) != face {
            (d + 3) % 4
        } else if self.right(v, d) != face {
            d
        } else {
            (d + 1) % 4
        }
    }
}

/// The lattice point one step from `v` in direction `d`.
fn step(v: [i32; 2], d: usize) -> [i32; 2] {
    [v[0] + STEP[d][0], v[1] + STEP[d][1]]
}

/// The planar map of the regions of `label` for which `traced` holds; the
/// others are only neighbours.
pub(crate) fn build(label: &Grid<u32>, traced: impl Fn(u32) -> bool) -> Map {
    let lattice = Lattice { label };
    let stride = label.width + 1;
    let vertex = |v: [i32; 2]| v[1] as usize * stride + v[0] as usize;
    let mut visited = vec![0u8; stride * (label.height + 1)];
    let mut map = Map::default();
    let mut face_of: HashMap<u32, usize> = HashMap::new();
    // Edges by their first crack: lattice point and direction; closed ones
    // by their topmost, leftmost point alone.
    let mut by_start: HashMap<u64, u32> = HashMap::new();
    let key = |v: [i32; 2], d: usize| (vertex(v) as u64) << 3 | d as u64;
    let cycle_key = |v: [i32; 2]| (vertex(v) as u64) << 3 | 4;
    let mut steps: Vec<([i32; 2], usize)> = Vec::new();
    for y in 0..label.height {
        for x in 0..label.width {
            let face = label.at(x, y);
            if !traced(face) {
                continue;
            }
            let (xi, yi) = (x as i32, y as i32);
            // The top side of the pixel, run west to keep it on the left.
            let start = ([xi + 1, yi], 2usize);
            if lattice.at(xi, yi - 1) == face || visited[vertex(start.0)] & (1 << start.1) != 0 {
                continue;
            }
            steps.clear();
            let (mut v, mut d) = start;
            loop {
                visited[vertex(v)] |= 1 << d;
                steps.push((v, d));
                let next = step(v, d);
                let turn = lattice.turn(next, d, face);
                (v, d) = (next, turn);
                if (v, d) == start {
                    break;
                }
            }
            let index = *face_of.entry(face).or_insert_with(|| {
                map.faces.push(Face {
                    label: face,
                    loops: Vec::new(),
                });
                map.faces.len() - 1
            });
            let ring = edges_of(
                &lattice,
                &steps,
                face,
                &mut map.edges,
                &mut by_start,
                key,
                cycle_key,
            );
            map.faces[index].loops.push(ring);
        }
    }
    map
}

/// The edges of one traced loop, new ones added to `edges`.
fn edges_of(
    lattice: &Lattice<'_>,
    steps: &[([i32; 2], usize)],
    face: u32,
    edges: &mut Vec<Edge>,
    by_start: &mut HashMap<u64, u32>,
    key: impl Fn([i32; 2], usize) -> u64,
    cycle_key: impl Fn([i32; 2]) -> u64,
) -> Vec<Side> {
    let nodes: Vec<usize> = (0..steps.len())
        .filter(|&i| lattice.is_node(steps[i].0))
        .collect();
    let Some(&first) = nodes.first() else {
        // An island: one closed edge, from its topmost, leftmost point.
        let top = (0..steps.len())
            .min_by_key(|&i| (steps[i].0[1], steps[i].0[0]))
            .expect("a loop has steps");
        let k = cycle_key(steps[top].0);
        if let Some(&edge) = by_start.get(&k) {
            return vec![Side {
                edge,
                reversed: true,
            }];
        }
        let mut points: Vec<[i32; 2]> = (0..steps.len())
            .map(|i| steps[(top + i) % steps.len()].0)
            .collect();
        points.push(steps[top].0);
        let (v, d) = steps[top];
        edges.push(Edge {
            points,
            left: face,
            right: lattice.right(v, d),
            closed: true,
        });
        let edge = (edges.len() - 1) as u32;
        by_start.insert(k, edge);
        return vec![Side {
            edge,
            reversed: false,
        }];
    };
    let n = steps.len();
    let mut ring = Vec::new();
    let mut at = first;
    loop {
        // One run from the node at `at` to the next node.
        let mut end = (at + 1) % n;
        while !lattice.is_node(steps[end].0) {
            end = (end + 1) % n;
        }
        let run: Vec<([i32; 2], usize)> = match end > at {
            true => steps[at..end].to_vec(),
            false => steps[at..].iter().chain(&steps[..end]).copied().collect(),
        };
        let (last_v, last_d) = *run.last().expect("a run has a step");
        let far = step(last_v, last_d);
        let back = key(far, (last_d + 2) % 4);
        match by_start.get(&back) {
            Some(&edge) => ring.push(Side {
                edge,
                reversed: true,
            }),
            None => {
                let (v, d) = run[0];
                let mut points: Vec<[i32; 2]> = run.iter().map(|s| s.0).collect();
                points.push(far);
                edges.push(Edge {
                    points,
                    left: face,
                    right: lattice.right(v, d),
                    closed: false,
                });
                let edge = (edges.len() - 1) as u32;
                by_start.insert(key(v, d), edge);
                ring.push(Side {
                    edge,
                    reversed: false,
                });
            }
        }
        at = end;
        if at == first {
            break;
        }
    }
    ring
}

#[cfg(test)]
#[path = "../tests/unit/planar.rs"]
mod tests;
