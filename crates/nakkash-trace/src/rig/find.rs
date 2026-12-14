//! The figure's medial axis as a tree, its limbs, and the joints along
//! them ([D141]).
//!
//! [D141]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D141-a-traced-figure-is-split-into-rig-parts-along-its-medial.md

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::grid::Grid;
use crate::quantize::TRANSPARENT;
use crate::skeleton::{self, Graph, NONE};

/// A branch whose end reaches past its junction's disc by less than this
/// share of the junction's radius is a bump of the outline, not a limb's
/// or a finger's end, and is pruned.
pub(crate) const SALIENCE: f64 = 0.5;
/// The most rounds of pruning.
const PRUNE_ROUNDS: usize = 32;
/// A leaf is a limb of its own when it leaves every limb found before it
/// within this share of its own distance from the centre; a leaf that
/// leaves later (a finger, a toe, an eye's bump) belongs to that limb.
pub(crate) const BRANCH: f64 = 0.5;
/// How far out a limb's root joint (shoulder, hip) is looked for: this
/// share of its length past where it leaves the other limbs.
pub(crate) const ROOT_REACH: f64 = 0.5;
/// Where along a limb, from its root, its last joint (wrist, ankle) is
/// looked for, as shares of its length past the root.
pub(crate) const END_RANGE: (f64, f64) = (0.4, 0.95);
/// Where along a limb its narrowest pixel is taken as its end joint when
/// its colour does not change.
pub(crate) const NARROW_RANGE: (f64, f64) = (0.55, 0.92);
/// How far each side of a change of colour along a limb the colours must
/// hold, as a share of the limb's half-width, for the change to be a joint.
const CHANGE_HOLD: f64 = 0.6;
/// The greatest angle from straight up, in degrees, of a head.
const HEAD_CONE: f64 = 60.0;
/// The least downward share of a leg's direction (its sine below level).
const LEG_DOWN: f64 = 0.5;

/// The medial axis of the figure as a tree of pixels.
#[derive(Debug, Clone)]
pub(crate) struct Tree {
    /// Its pixels.
    pub pixels: Vec<[i32; 2]>,
    /// The figure's half-width at each: the distance to the nearest pixel
    /// outside it.
    pub radius: Vec<f64>,
    /// Each pixel's neighbours on the axis.
    pub neighbours: Vec<Vec<u32>>,
}

/// The medial axis of `figure`, given each pixel's squared distance to
/// the nearest pixel outside it, pruned of the outline's bumps.
pub(crate) fn tree_of(figure: &Grid<bool>, depth: &Grid<f32>) -> Tree {
    let thin = skeleton::thin(figure, depth);
    let mut graph = skeleton::build(&thin, depth);
    prune(&mut graph);
    let mut id = Grid::filled(figure.width, figure.height, NONE);
    let mut tree = Tree {
        pixels: Vec::new(),
        radius: Vec::new(),
        neighbours: Vec::new(),
    };
    let mut add = |tree: &mut Tree, p: [i32; 2]| -> u32 {
        let at = id.index(p[0] as usize, p[1] as usize);
        if id.cells[at] == NONE {
            id.cells[at] = tree.pixels.len() as u32;
            tree.pixels.push(p);
            tree.radius.push(f64::from(depth.cells[at]).sqrt());
            tree.neighbours.push(Vec::new());
        }
        id.cells[at]
    };
    let link = |tree: &mut Tree, a: u32, b: u32| {
        if a != b && !tree.neighbours[a as usize].contains(&b) {
            tree.neighbours[a as usize].push(b);
            tree.neighbours[b as usize].push(a);
        }
    };
    for edge in graph.edges.iter().filter(|e| e.alive && e.from != NONE) {
        let mut before: Option<u32> = None;
        for &p in &edge.pixels {
            let i = add(&mut tree, p);
            if let Some(b) = before {
                link(&mut tree, b, i);
            }
            before = Some(i);
        }
        // An edge's ends meet at their node's pixel.
        for (node, end) in [
            (edge.from, edge.pixels[0]),
            (edge.to, *edge.pixels.last().expect("an edge has pixels")),
        ] {
            let at = add(&mut tree, graph.nodes[node as usize].at);
            let e = add(&mut tree, end);
            link(&mut tree, at, e);
        }
    }
    tree
}

/// Prunes, a round at a time, every end branch that reaches past its
/// junction's disc by less than [`SALIENCE`] of its radius.
fn prune(graph: &mut Graph) {
    for _ in 0..PRUNE_ROUNDS {
        let degree = skeleton::degrees(graph);
        let mut cut = Vec::new();
        for (e, edge) in graph.edges.iter().enumerate() {
            if !edge.alive || edge.from == NONE || edge.from == edge.to {
                continue;
            }
            let (a, b) = (edge.from as usize, edge.to as usize);
            let (junction, end) = match (degree[a], degree[b]) {
                (1, d) if d >= 3 => (b, a),
                (d, 1) if d >= 3 => (a, b),
                _ => continue,
            };
            let reach = arc(&edge.pixels) + graph.nodes[end].radius - graph.nodes[junction].radius;
            if reach < SALIENCE * graph.nodes[junction].radius {
                cut.push(e);
            }
        }
        if cut.is_empty() {
            break;
        }
        // One branch a junction a round, the first in edge order: two short
        // branches of one junction may be the two halves of one end.
        let mut taken = vec![false; graph.nodes.len()];
        for e in cut {
            let edge = &graph.edges[e];
            let degree_from = degree[edge.from as usize];
            let junction = if degree_from == 1 { edge.to } else { edge.from } as usize;
            if !taken[junction] {
                taken[junction] = true;
                graph.edges[e].alive = false;
            }
        }
    }
}

/// The length of a run of 8-connected pixels.
fn arc(pixels: &[[i32; 2]]) -> f64 {
    pixels.windows(2).map(|w| step(w[0], w[1])).sum()
}

/// The length of one step between neighbouring pixels.
fn step(a: [i32; 2], b: [i32; 2]) -> f64 {
    libm::hypot(f64::from(a[0] - b[0]), f64::from(a[1] - b[1]))
}

/// Distances along the tree from `from`, and each pixel's previous pixel
/// on its way there (`NONE` for `from` and for pixels it does not reach).
pub(crate) fn walk(tree: &Tree, from: u32) -> (Vec<f64>, Vec<u32>) {
    let n = tree.pixels.len();
    let mut distance = vec![f64::INFINITY; n];
    let mut previous = vec![NONE; n];
    let mut heap = BinaryHeap::new();
    distance[from as usize] = 0.0;
    heap.push(Reverse((0u64, from)));
    while let Some(Reverse((bits, i))) = heap.pop() {
        let d = f64::from_bits(bits);
        if d > distance[i as usize] {
            continue;
        }
        for &j in &tree.neighbours[i as usize] {
            let next = d + step(tree.pixels[i as usize], tree.pixels[j as usize]);
            if next < distance[j as usize] {
                distance[j as usize] = next;
                previous[j as usize] = i;
                heap.push(Reverse((next.to_bits(), j)));
            }
        }
    }
    (distance, previous)
}

/// The reached pixel farthest along, the lowest index on a tie.
pub(crate) fn farthest(distance: &[f64]) -> u32 {
    let mut best: Option<usize> = None;
    for (i, d) in distance.iter().enumerate() {
        if d.is_finite() && best.is_none_or(|b| *d > distance[b]) {
            best = Some(i);
        }
    }
    best.unwrap_or(0) as u32
}

/// The path from the walk's start to `to`, start first.
pub(crate) fn path_to(previous: &[u32], to: u32) -> Vec<u32> {
    let mut path = vec![to];
    let mut at = to;
    while previous[at as usize] != NONE {
        at = previous[at as usize];
        path.push(at);
    }
    path.reverse();
    path
}

/// What a limb is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Limb {
    /// The head, on its neck.
    Head,
    /// An arm: upper arm, forearm and hand.
    Arm,
    /// A leg: thigh, shin and foot.
    Leg,
    /// Anything else that reaches out of the trunk on its own: an
    /// accessory.
    Other,
}

/// A limb found on the tree.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    /// What it is.
    pub limb: Limb,
    /// Its path from the centre to its end.
    pub path: Vec<u32>,
    /// The distance along the path at each of its pixels.
    pub along: Vec<f64>,
    /// Its joints, as indices into the path, root first: the neck for a
    /// head, the shoulder, elbow and wrist of an arm, the hip, knee and
    /// ankle of a leg, the root of anything else.
    pub joints: Vec<usize>,
}

/// The figure's centre and limbs.
#[derive(Debug, Clone)]
pub(crate) struct Figure {
    /// The centre of the tree: the middle of its longest path.
    pub centre: u32,
    /// Distances from the centre, and the way back to it.
    pub distance: Vec<f64>,
    /// The previous pixel towards the centre.
    pub previous: Vec<u32>,
    /// The limbs, in the order they were found.
    pub limbs: Vec<Found>,
}

/// Finds the centre and the limbs of `tree`, with each pixel's fill
/// colour to place the joints where colours change.
pub(crate) fn find(tree: &Tree, fills: &Grid<u16>) -> Figure {
    let deepest = (0..tree.pixels.len())
        .max_by(|&a, &b| tree.radius[a].total_cmp(&tree.radius[b]).then(b.cmp(&a)))
        .expect("a tree with pixels") as u32;
    let (from_deepest, _) = walk(tree, deepest);
    let a = farthest(&from_deepest);
    let (from_a, back_a) = walk(tree, a);
    let b = farthest(&from_a);
    let longest = path_to(&back_a, b);
    let half = from_a[b as usize] / 2.0;
    let centre = *longest
        .iter()
        .find(|&&p| from_a[p as usize] >= half)
        .expect("the longest path reaches its middle");
    let (distance, previous) = walk(tree, centre);

    // Leaves, farthest first.
    let mut leaves: Vec<u32> = (0..tree.pixels.len() as u32)
        .filter(|&i| tree.neighbours[i as usize].len() == 1 && distance[i as usize].is_finite())
        .collect();
    leaves.sort_by(|&x, &y| {
        distance[y as usize]
            .total_cmp(&distance[x as usize])
            .then(x.cmp(&y))
    });
    let mut paths: Vec<Vec<u32>> = Vec::new();
    for leaf in leaves {
        let path = path_to(&previous, leaf);
        let own = distance[leaf as usize];
        let leaves_at = paths
            .iter()
            .map(|p| distance[p[shared(p, &path)] as usize])
            .fold(0.0, f64::max);
        if leaves_at <= BRANCH * own {
            paths.push(path);
        }
    }

    // Where each leaves the others, and its joints.
    let mut found: Vec<Found> = Vec::new();
    for (k, path) in paths.iter().enumerate() {
        let split = paths
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != k)
            .map(|(_, other)| shared(other, path))
            .max()
            .unwrap_or(0);
        let along: Vec<f64> = path.iter().map(|&p| distance[p as usize]).collect();
        found.push(Found {
            limb: Limb::Other,
            path: path.clone(),
            along,
            joints: vec![split],
        });
    }
    classify(tree, &mut found);
    for limb in &mut found {
        let split = limb.joints[0];
        limb.joints = match limb.limb {
            Limb::Head => vec![neck(tree, limb, split)],
            Limb::Arm | Limb::Leg => three(tree, limb, split, fills),
            Limb::Other => vec![root(tree, limb, split)],
        };
    }
    Figure {
        centre,
        distance,
        previous,
        limbs: found,
    }
}

/// The index of the last pixel two paths from the centre share.
fn shared(a: &[u32], b: &[u32]) -> usize {
    a.iter()
        .zip(b)
        .take_while(|(x, y)| x == y)
        .count()
        .saturating_sub(1)
}

/// Names the limbs: the head is the one reaching most nearly straight up,
/// within [`HEAD_CONE`]; the legs the two longest reaching down; the arms
/// the two of the rest that leave the trunk highest; the rest are other.
fn classify(tree: &Tree, found: &mut [Found]) {
    let direction = |f: &Found| -> [f64; 2] {
        let a = tree.pixels[f.path[0] as usize];
        let b = tree.pixels[*f.path.last().expect("a path") as usize];
        let (dx, dy) = (f64::from(b[0] - a[0]), f64::from(b[1] - a[1]));
        let l = libm::hypot(dx, dy).max(1e-9);
        [dx / l, dy / l]
    };
    let up_cos = libm::cos(HEAD_CONE.to_radians());
    let head = (0..found.len())
        .filter(|&k| -direction(&found[k])[1] >= up_cos)
        .min_by(|&x, &y| {
            direction(&found[x])[1]
                .total_cmp(&direction(&found[y])[1])
                .then(x.cmp(&y))
        });
    if let Some(h) = head {
        found[h].limb = Limb::Head;
    }
    let mut legs: Vec<usize> = (0..found.len())
        .filter(|&k| found[k].limb == Limb::Other && direction(&found[k])[1] >= LEG_DOWN)
        .collect();
    let length = |f: &Found| f.along.last().copied().unwrap_or(0.0) - f.along[f.joints[0]];
    legs.sort_by(|&x, &y| {
        length(&found[y])
            .total_cmp(&length(&found[x]))
            .then(x.cmp(&y))
    });
    for &k in legs.iter().take(2) {
        found[k].limb = Limb::Leg;
    }
    let leaves_y = |f: &Found| tree.pixels[f.path[f.joints[0]] as usize][1];
    let mut arms: Vec<usize> = (0..found.len())
        .filter(|&k| found[k].limb == Limb::Other)
        .collect();
    arms.sort_by(|&x, &y| {
        leaves_y(&found[x])
            .cmp(&leaves_y(&found[y]))
            .then(x.cmp(&y))
    });
    for &k in arms.iter().take(2) {
        found[k].limb = Limb::Arm;
    }
}

/// A limb's root: where the trunk's taper ends. From where the limb
/// leaves the others to its middle, the half-width falls fast while the
/// axis is still in the trunk and slowly along the limb; the root is the
/// pixel lying farthest below the chord of that fall.
fn root(tree: &Tree, limb: &Found, split: usize) -> usize {
    let n = limb.path.len();
    let (s0, s1) = (limb.along[split], limb.along[n - 1]);
    let middle_s = s0 + ROOT_REACH * (s1 - s0);
    let middle = (split..n)
        .find(|&i| limb.along[i] >= middle_s)
        .unwrap_or(n - 1);
    if middle <= split {
        return split;
    }
    let r = |i: usize| tree.radius[limb.path[i] as usize];
    let (r0, rm, sm) = (r(split), r(middle), limb.along[middle]);
    let below = |i: usize| {
        let t = (limb.along[i] - s0) / (sm - s0).max(1e-9);
        r0 + t * (rm - r0) - r(i)
    };
    (split..=middle)
        .max_by(|&x, &y| below(x).total_cmp(&below(y)).then(y.cmp(&x)))
        .unwrap_or(split)
}

/// A neck: the narrowest pixel between the head's widest (over the outer
/// half of the path past where it leaves the others) and the trunk's
/// widest short of the head's disc.
fn neck(tree: &Tree, limb: &Found, split: usize) -> usize {
    let r = |i: usize| tree.radius[limb.path[i] as usize];
    let n = limb.path.len();
    let half = (limb.along[split] + limb.along[n - 1]) / 2.0;
    let widest = |range: std::ops::Range<usize>, keep: &dyn Fn(usize) -> bool| {
        range
            .filter(|&i| keep(i))
            .max_by(|&x, &y| r(x).total_cmp(&r(y)).then(y.cmp(&x)))
    };
    let Some(head) = widest(split..n, &|i| limb.along[i] >= half) else {
        return split;
    };
    let reach = limb.along[head] - r(head);
    let trunk = widest(0..head, &|i| limb.along[i] <= reach).unwrap_or(split);
    (trunk..=head)
        .min_by(|&x, &y| r(x).total_cmp(&r(y)).then(x.cmp(&y)))
        .unwrap_or(head)
}

/// An arm's or a leg's three joints: its root, its end joint where its
/// colour first changes in [`END_RANGE`] of its length (a sleeve's cuff, a
/// trouser's hem), else where it is narrowest there, and the middle joint
/// halfway between, along the axis.
fn three(tree: &Tree, limb: &Found, split: usize, fills: &Grid<u16>) -> Vec<usize> {
    three_from(tree, limb, root(tree, limb, split), fills)
}

/// An arm's or a leg's three joints from its root `first`, as [`three`]
/// places them past it.
pub(crate) fn three_from(tree: &Tree, limb: &Found, first: usize, fills: &Grid<u16>) -> Vec<usize> {
    let n = limb.path.len();
    let (s0, s1) = (limb.along[first], limb.along[n - 1]);
    let length = (s1 - s0).max(1e-9);
    let within = |i: usize| {
        let t = (limb.along[i] - s0) / length;
        (END_RANGE.0..=END_RANGE.1).contains(&t)
    };
    let colour = |i: usize| {
        let p = tree.pixels[limb.path[i] as usize];
        fills.at(p[0] as usize, p[1] as usize)
    };
    let own = median((first..n).map(|i| tree.radius[limb.path[i] as usize]));
    let hold = CHANGE_HOLD * own;
    let steady = |from: usize, forward: bool, c: u16| -> bool {
        let s = limb.along[from];
        let mut i = from;
        loop {
            if colour(i) != c {
                return false;
            }
            if (limb.along[i] - s).abs() >= hold {
                return true;
            }
            match forward {
                true if i + 1 < n => i += 1,
                false if i > 0 => i -= 1,
                _ => return false,
            }
        }
    };
    // A change may pass through a band narrower than the hold (a hem's
    // shadow, a cuff's line): the colours either side are what count.
    let change = (first + 1..n).filter(|&i| within(i)).find_map(|i| {
        let before = colour(i - 1);
        if before == TRANSPARENT || colour(i) == before || !steady(i - 1, false, before) {
            return None;
        }
        let after = (i..n)
            .take_while(|&j| limb.along[j] - limb.along[i] <= hold)
            .find(|&j| {
                colour(j) != before && colour(j) != TRANSPARENT && steady(j, true, colour(j))
            })?;
        let s = (limb.along[i] + limb.along[after]) / 2.0;
        (i..=after).find(|&k| limb.along[k] >= s)
    });
    let end = change
        .or_else(|| turn(tree, limb, first, own))
        .unwrap_or_else(|| {
            (first..n)
                .filter(|&i| {
                    let t = (limb.along[i] - s0) / length;
                    (NARROW_RANGE.0..=NARROW_RANGE.1).contains(&t)
                })
                .min_by(|&x, &y| {
                    tree.radius[limb.path[x] as usize]
                        .total_cmp(&tree.radius[limb.path[y] as usize])
                        .then(x.cmp(&y))
                })
                .unwrap_or(n - 1)
        });
    let middle_s = (limb.along[first] + limb.along[end]) / 2.0;
    let middle = (first..=end)
        .find(|&i| limb.along[i] >= middle_s)
        .unwrap_or(end);
    vec![first, middle, end]
}

/// Where a limb's axis turns most within [`NARROW_RANGE`] of its length
/// past `first`, by more than [`TURN`] between the way it comes in and
/// the way it goes on over `reach` px each side: a foot drawn from the
/// side, a hand bent at the wrist.
fn turn(tree: &Tree, limb: &Found, first: usize, reach: f64) -> Option<usize> {
    let n = limb.path.len();
    let (s0, s1) = (limb.along[first], limb.along[n - 1]);
    let at = |i: usize| tree.pixels[limb.path[i] as usize];
    let way = |a: usize, b: usize| {
        let (p, q) = (at(a), at(b));
        libm::atan2(f64::from(q[1] - p[1]), f64::from(q[0] - p[0]))
    };
    let mut best: Option<(f64, usize)> = None;
    for i in first..n {
        let t = (limb.along[i] - s0) / (s1 - s0).max(1e-9);
        if !(NARROW_RANGE.0..=NARROW_RANGE.1).contains(&t) {
            continue;
        }
        let back = (first..i)
            .rev()
            .find(|&k| limb.along[i] - limb.along[k] >= reach);
        let ahead = (i + 1..n).find(|&k| limb.along[k] - limb.along[i] >= reach);
        let (Some(b), Some(a)) = (back, ahead) else {
            continue;
        };
        let mut d = (way(i, a) - way(b, i)).abs();
        if d > std::f64::consts::PI {
            d = 2.0 * std::f64::consts::PI - d;
        }
        if d.to_degrees() > TURN && best.is_none_or(|(e, _)| d > e) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| i)
}

/// The least turn of a limb's axis, degrees, that is a joint.
pub(crate) const TURN: f64 = 35.0;

/// The median of some values, the lower of the two middle ones; 0 for none.
fn median(values: impl Iterator<Item = f64>) -> f64 {
    let mut v: Vec<f64> = values.collect();
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    v[(v.len() - 1) / 2]
}
