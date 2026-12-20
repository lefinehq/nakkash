//! The centreline of the ink: its skeleton, as a graph of lines between
//! ends and junctions, with the spurs of its outline's bumps pruned.
//!
//! 1. **Thinning.** The ink's pixels are peeled in order of their distance
//!    to the nearest pixel outside it, shallowest first (distance-ordered
//!    homotopic thinning, after Pudney, 1998), each depth in sub-passes one
//!    side at a time ([`thin`]). A pixel goes when it is simple, its
//!    removal joining or splitting nothing (Yokoi's 8-connectivity number
//!    is 1), and it is not an end, a pixel with one neighbour left. What stays is one pixel wide, runs along the middle of
//!    each band, since the band's middle is peeled last, and keeps the
//!    ink's topology: a ring stays a ring and a piece stays one piece.
//! 2. **Graph.** A skeleton pixel with other than two neighbours is a node:
//!    an end (one), a junction (three or more), a dot (none). Touching node
//!    pixels are one node, sitting at its deepest pixel. The runs of
//!    two-neighbour pixels between nodes are edges; a run that closes on
//!    itself with no node is a ring.
//! 3. **Pruning.** A bump in an outline, and the outer side of a corner,
//!    leave a short branch from the middle out to the edge: a spur. A
//!    branch from a junction to an end is a spur when the end's disc lies
//!    within the junction's disc grown by √2 and a pixel ([`spur`]): the
//!    whole of what it draws, the line's own width already draws. All the
//!    spurs of a round go at once, so a fork at a line's square end loses
//!    both its prongs, never only one; a junction whose every branch is a
//!    spur keeps its longest.
use std::cmp::Reverse;
use std::collections::BTreeMap;

use crate::distance::nearest;
use crate::grid::Grid;

/// No node: a ring's ends.
pub(crate) const NONE: u32 = u32::MAX;

/// The eight neighbours, anticlockwise from east (Yokoi's order).
const AROUND: [(isize, isize); 8] = [
    (1, 0),
    (1, -1),
    (0, -1),
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// The most rounds of pruning.
const PRUNE_ROUNDS: usize = 8;
/// How many pixels in from an end its disc is held against.
const TRIM_REACH: usize = 4;
/// How fast the radius falls, per px, along an end that is trimmed.
const TRIM_SLOPE: f64 = 0.5;

/// A node of the skeleton.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Node {
    /// Its pixel, the deepest of its cluster.
    pub at: [i32; 2],
    /// The distance from that pixel to the nearest pixel outside the ink:
    /// the radius of the ink there, in px.
    pub radius: f64,
    /// The pixels of its cluster.
    pub pixels: Vec<[i32; 2]>,
}

/// A line of the skeleton between two nodes, or a ring.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Edge {
    /// Its pixels in order, from its first node's pixel to its last's; a
    /// ring's first pixel is not repeated.
    pub pixels: Vec<[i32; 2]>,
    /// Its first node, or [`NONE`] for a ring.
    pub from: u32,
    /// Its last node, or [`NONE`] for a ring.
    pub to: u32,
    /// Whether pruning left it.
    pub alive: bool,
}

/// The skeleton of a mask, as a graph.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Graph {
    /// The nodes.
    pub nodes: Vec<Node>,
    /// The edges, pruned ones marked dead.
    pub edges: Vec<Edge>,
}

/// The skeleton of the `true` cells of `mask`, given each cell's squared
/// distance to the nearest `false` one.
///
/// Depth by depth, shallowest first, the outline is peeled in four
/// sub-passes, one a side (north, south, east, west, after Rosenfeld): a
/// pass looks only at cells whose neighbour on its side was outside when
/// it began, so a line's end recedes at most a pixel a pass and is an end
/// (one neighbour) before it can be eaten, whatever the scan's order.
/// Within a pass, cells go one at a time in raster order, each only while
/// simple, so the topology holds.
pub(crate) fn thin(mask: &Grid<bool>, depth: &Grid<f32>) -> Grid<bool> {
    let mut on = mask.clone();
    let (w, h) = (mask.width, mask.height);
    let set = |on: &Grid<bool>, x: isize, y: isize| on.get(x, y) == Some(true);
    let mut levels: Vec<u32> = mask
        .cells
        .iter()
        .zip(&depth.cells)
        .filter(|(m, _)| **m)
        .map(|(_, d)| d.to_bits())
        .collect();
    levels.sort_unstable();
    levels.dedup();
    // The cells on the outline: set, with a side outside.
    let mut listed = Grid::filled(w, h, false);
    let mut outline: Vec<usize> = Vec::new();
    let sides = [(0isize, -1isize), (0, 1), (1, 0), (-1, 0)];
    for y in 0..h {
        for x in 0..w {
            let at = mask.index(x, y);
            let (xi, yi) = (x as isize, y as isize);
            if mask.cells[at] && sides.iter().any(|&(dx, dy)| !set(mask, xi + dx, yi + dy)) {
                listed.cells[at] = true;
                outline.push(at);
            }
        }
    }
    for level in levels {
        loop {
            let mut changed = false;
            for &(dx, dy) in &sides {
                outline.retain(|&at| on.cells[at]);
                outline.sort_unstable();
                let candidates: Vec<usize> = outline
                    .iter()
                    .copied()
                    .filter(|&at| {
                        let (x, y) = ((at % w) as isize, (at / w) as isize);
                        depth.cells[at].to_bits() <= level && !set(&on, x + dx, y + dy)
                    })
                    .collect();
                for at in candidates {
                    let (x, y) = ((at % w) as isize, (at / w) as isize);
                    let around = neighbourhood(&on, x, y);
                    if around.iter().filter(|n| **n).count() <= 1 || yokoi(&around) != 1 {
                        continue;
                    }
                    on.cells[at] = false;
                    changed = true;
                    for &(nx, ny) in &AROUND {
                        let (qx, qy) = (x + nx, y + ny);
                        if set(&on, qx, qy) {
                            let q = on.index(qx as usize, qy as usize);
                            if !listed.cells[q] {
                                listed.cells[q] = true;
                                outline.push(q);
                            }
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }
    on
}

/// Which of a cell's eight neighbours are set, in [`AROUND`]'s order.
fn neighbourhood(on: &Grid<bool>, x: isize, y: isize) -> [bool; 8] {
    AROUND.map(|(dx, dy)| on.get(x + dx, y + dy) == Some(true))
}

/// Yokoi's 8-connectivity number: how many pieces of the set its
/// neighbours would be split into by removing the cell. A cell is simple
/// when it is 1.
fn yokoi(around: &[bool; 8]) -> u32 {
    let off = |k: usize| u32::from(!around[k % 8]);
    [0, 2, 4, 6]
        .iter()
        .map(|&k| off(k) - off(k) * off(k + 1) * off(k + 2))
        .sum()
}

/// The skeleton of `mask` as a graph, pruned: its nodes, its edges and
/// its rings, given each cell's squared distance to the nearest `false`
/// one.
pub(crate) fn graph_of(mask: &Grid<bool>, depth: &Grid<f32>) -> Graph {
    let skeleton = thin(mask, depth);
    let mut graph = build(&skeleton, depth);
    prune(&mut graph);
    trim_ends(&mut graph, depth);
    graph
}

/// Trims each end of the skeleton back to where the ink's radius stops
/// falling fast: an end pixel whose radius is below that of one of the
/// next [`TRIM_REACH`] pixels in by [`TRIM_SLOPE`] of the distance between
/// them is a branch into a corner of a blunt end (where the radius falls
/// by 1 in √2), and goes. A line tapering to a point at a half angle
/// under 26° keeps its point; a blunter one loses a little, which
/// carrying the end on to the ink's tip ([`crate::strokes`]) gives back.
fn trim_ends(graph: &mut Graph, depth: &Grid<f32>) {
    let degree = degrees(graph);
    let radius = |p: [i32; 2]| f64::from(depth.at(p[0] as usize, p[1] as usize)).sqrt();
    for e in 0..graph.edges.len() {
        let edge = &graph.edges[e];
        if !edge.alive || edge.from == NONE {
            continue;
        }
        for at_end in [false, true] {
            let node = if at_end {
                graph.edges[e].to
            } else {
                graph.edges[e].from
            };
            if degree[node as usize] != 1 || graph.edges[e].from == graph.edges[e].to {
                continue;
            }
            let pixels = &mut graph.edges[e].pixels;
            if at_end {
                pixels.reverse();
            }
            while pixels.len() > 2 {
                let end = pixels[0];
                let inside = (1..=TRIM_REACH.min(pixels.len() - 1)).any(|k| {
                    let q = pixels[k];
                    let d = libm::hypot(f64::from(end[0] - q[0]), f64::from(end[1] - q[1]));
                    radius(q) - radius(end) >= TRIM_SLOPE * d
                });
                if !inside {
                    break;
                }
                pixels.remove(0);
            }
            let first = pixels[0];
            if at_end {
                pixels.reverse();
            }
            let n = &mut graph.nodes[node as usize];
            n.at = first;
            n.radius = radius(first);
        }
    }
}

/// The graph of a one-pixel-wide skeleton.
pub(crate) fn build(skeleton: &Grid<bool>, depth: &Grid<f32>) -> Graph {
    let at = |p: [i32; 2]| skeleton.index(p[0] as usize, p[1] as usize);
    let on = |x: isize, y: isize| skeleton.get(x, y) == Some(true);
    let neighbours = |p: [i32; 2]| -> Vec<[i32; 2]> {
        AROUND
            .iter()
            .map(|&(dx, dy)| [p[0] + dx as i32, p[1] + dy as i32])
            .filter(|q| on(q[0] as isize, q[1] as isize))
            .collect()
    };
    // Node pixels, and their clusters.
    let mut node_of: BTreeMap<usize, u32> = BTreeMap::new();
    let mut nodes: Vec<Node> = Vec::new();
    for y in 0..skeleton.height {
        for x in 0..skeleton.width {
            let p = [x as i32, y as i32];
            if !skeleton.at(x, y) || node_of.contains_key(&at(p)) || neighbours(p).len() == 2 {
                continue;
            }
            // The touching node pixels, by a flood in a fixed order.
            let id = nodes.len() as u32;
            let mut pixels = vec![p];
            node_of.insert(at(p), id);
            let mut k = 0;
            while k < pixels.len() {
                for q in neighbours(pixels[k]) {
                    if neighbours(q).len() != 2 && !node_of.contains_key(&at(q)) {
                        node_of.insert(at(q), id);
                        pixels.push(q);
                    }
                }
                k += 1;
            }
            pixels.sort_by_key(|q| (q[1], q[0]));
            let deepest = *pixels
                .iter()
                .max_by(|a, b| {
                    depth.cells[at(**a)]
                        .total_cmp(&depth.cells[at(**b)])
                        .then(at(**b).cmp(&at(**a)))
                })
                .expect("a node has a pixel");
            nodes.push(Node {
                at: deepest,
                radius: f64::from(depth.cells[at(deepest)]).sqrt(),
                pixels,
            });
        }
    }
    let mut visited = Grid::filled(skeleton.width, skeleton.height, false);
    let mut edges: Vec<Edge> = Vec::new();
    let mut touching: BTreeMap<(u32, u32), ()> = BTreeMap::new();
    for (id, node) in nodes.iter().enumerate() {
        let id = id as u32;
        for &p in &node.pixels {
            for q in neighbours(p) {
                if let Some(&other) = node_of.get(&at(q)) {
                    // Two nodes side by side: an edge with nothing between.
                    if other != id
                        && touching
                            .insert((id.min(other), id.max(other)), ())
                            .is_none()
                    {
                        edges.push(Edge {
                            pixels: vec![node.at, nodes[other as usize].at],
                            from: id,
                            to: other,
                            alive: true,
                        });
                    }
                    continue;
                }
                if visited.cells[at(q)] {
                    continue;
                }
                // Walk the run of two-neighbour pixels to the next node.
                let mut pixels = vec![node.at, q];
                visited.cells[at(q)] = true;
                let (mut previous, mut current) = (p, q);
                let to = loop {
                    let next = neighbours(current).into_iter().find(|r| *r != previous);
                    let Some(next) = next else {
                        break NONE;
                    };
                    if let Some(&end) = node_of.get(&at(next)) {
                        pixels.push(nodes[end as usize].at);
                        break end;
                    }
                    if visited.cells[at(next)] {
                        break NONE;
                    }
                    visited.cells[at(next)] = true;
                    pixels.push(next);
                    (previous, current) = (current, next);
                };
                // A pixel bulging off a node and back to it is no line.
                if to == NONE || (to == id && pixels.len() <= 4) {
                    continue;
                }
                edges.push(Edge {
                    pixels,
                    from: id,
                    to,
                    alive: true,
                });
            }
        }
    }
    // Rings: runs of two-neighbour pixels no node reached.
    for y in 0..skeleton.height {
        for x in 0..skeleton.width {
            let p = [x as i32, y as i32];
            if !skeleton.at(x, y) || visited.cells[at(p)] || node_of.contains_key(&at(p)) {
                continue;
            }
            visited.cells[at(p)] = true;
            let mut pixels = vec![p];
            let mut previous = p;
            let mut current = neighbours(p)[0];
            while current != p && !visited.cells[at(current)] {
                visited.cells[at(current)] = true;
                pixels.push(current);
                let next = neighbours(current).into_iter().find(|r| *r != previous);
                let Some(next) = next else { break };
                (previous, current) = (current, next);
            }
            if pixels.len() >= 3 {
                edges.push(Edge {
                    pixels,
                    from: NONE,
                    to: NONE,
                    alive: true,
                });
            }
        }
    }
    Graph { nodes, edges }
}

/// How many live edge ends each node has.
pub(crate) fn degrees(graph: &Graph) -> Vec<usize> {
    let mut degree = vec![0usize; graph.nodes.len()];
    for edge in graph.edges.iter().filter(|e| e.alive && e.from != NONE) {
        degree[edge.from as usize] += 1;
        degree[edge.to as usize] += 1;
    }
    degree
}

/// Whether a branch from junction `junction` to end `end` is a spur: the
/// end's disc lies inside the junction's disc grown by √2 and a pixel. A
/// bump's spur reaches the edge from the middle, `r + 1` from the
/// junction; a corner's reaches `√2 · r`.
pub(crate) fn spur(junction: &Node, end: &Node) -> bool {
    let d = libm::hypot(
        f64::from(junction.at[0] - end.at[0]),
        f64::from(junction.at[1] - end.at[1]),
    );
    d + end.radius <= std::f64::consts::SQRT_2 * junction.radius + 1.0
}

/// Prunes the spurs, a round at a time, all of a round's at once.
fn prune(graph: &mut Graph) {
    for _ in 0..PRUNE_ROUNDS {
        let degree = degrees(graph);
        // Each junction's spurs, by edge index.
        let mut spurs: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (i, edge) in graph.edges.iter().enumerate() {
            if !edge.alive || edge.from == NONE || edge.from == edge.to {
                continue;
            }
            let (a, b) = (edge.from as usize, edge.to as usize);
            let (junction, end) = match (degree[a], degree[b]) {
                (d, 1) if d >= 3 => (a, b),
                (1, d) if d >= 3 => (b, a),
                _ => continue,
            };
            if spur(&graph.nodes[junction], &graph.nodes[end]) {
                spurs.entry(junction as u32).or_default().push(i);
            }
        }
        if spurs.is_empty() {
            return;
        }
        for (junction, mut list) in spurs {
            if list.len() == degree[junction as usize] {
                // Every branch a spur: keep the longest.
                let longest = *list
                    .iter()
                    .max_by_key(|&&i| (graph.edges[i].pixels.len(), Reverse(i)))
                    .expect("a spur");
                list.retain(|&i| i != longest);
            }
            for i in list {
                graph.edges[i].alive = false;
            }
        }
    }
}

/// The junctions of the ink's skeleton, pruned: where three or more lines
/// meet, each as its pixel's centre and the ink's radius there, in px.
pub(crate) fn junctions(mask: &Grid<bool>) -> Vec<[f64; 3]> {
    let depth = nearest(&mask.map(|is| !is)).distance_squared;
    let graph = graph_of(mask, &depth);
    let degree = degrees(&graph);
    graph
        .nodes
        .iter()
        .zip(&degree)
        .filter(|(_, d)| **d >= 3)
        .map(|(n, _)| [f64::from(n.at[0]) + 0.5, f64::from(n.at[1]) + 0.5, n.radius])
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/skeleton.rs"]
mod tests;
