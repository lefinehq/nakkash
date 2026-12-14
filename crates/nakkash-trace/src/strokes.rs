//! Ink as strokes: each line of the ink drawn as a stroke along its
//! centreline, its width along it a taper ([D124]), and what no line
//! explains drawn as a filled outline.
//!
//! 1. **Centreline.** The ink's skeleton, pruned, as a graph
//!    ([`crate::skeleton`]).
//! 2. **Junctions.** Where three or more lines meet, two of them that run
//!    on into each other within [`CONTINUE`] degrees, and whose widths are
//!    within a factor of two, are one line through it, the straightest pair
//!    first (good continuation). The rest end there: their round caps lie
//!    inside the lines they meet. Where two lines meet (a spur pruned off a
//!    junction), they run on whatever their angle, as a corner. Lines
//!    joined end to end that come back to where they started are a closed
//!    stroke.
//! 3. **Across the line.** At each point of a line, the ink's coverage,
//!    read from the antialiasing as the share of the way each pixel's
//!    colour lies from the fill under it to the ink, is sampled along the
//!    normal (bilinear, every quarter pixel) out to where it falls below
//!    one half and starts rising again. Its integral is the line's width
//!    there, and its centroid the line's middle, both to a fraction of a
//!    pixel, from the picture as it is: no upscaling. A sample within a
//!    junction's disc, or whose normal reaches a dark fill or never leaves
//!    the ink, measures more than its line and is left out.
//! 4. **Ends.** An end that is no junction is carried along its tangent to
//!    where the coverage falls below a half, less half its width, so its
//!    round cap ends where the ink does.
//! 5. **Fit.** The middle is fitted with béziers as the fills' boundaries
//!    are ([`crate::fit`]), and the widths, smoothed over a pixel, by the
//!    closest taper ([`crate::profile`]). A line whose widths stray from
//!    the taper by more than the tolerance is cut at its deepest dip, and
//!    each piece fitted again; the pieces meet end to end at one width,
//!    under their round caps.
//! 6. **What is left.** The strokes are swept as discs by the trace itself
//!    ([`swept`]). Ink they leave uncovered, opened by a 2 × 2 square so
//!    the pixel-thin rims at lines' edges go, is a blob (a pupil, a pool
//!    at a junction) and is drawn as a filled outline, grown a pixel into
//!    the ink so it meets the strokes without a seam. A piece of ink more
//!    than [`BLOB_SHARE`] of which no stroke covers is no line at all, and
//!    is drawn whole as an outline.
//!
//! [D124]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D124-a-stroke-may-taper-and-wave-as-after-effects-strokes-do.md

use std::collections::BTreeMap;

use crate::fit::{self, Curve, Fit, Point, Segment};
use crate::grid::Grid;
use crate::profile::{self, Profile};
use crate::skeleton::{self, Graph, NONE};

/// The most two lines may turn where they run on through a junction, in
/// degrees.
pub(crate) const CONTINUE: f64 = 60.0;
/// The share of the tolerance a centreline is fitted to: its error moves
/// both edges of a line at once, which the rims of thin lines show.
pub(crate) const CENTRE_TOLERANCE: f64 = 1.0 / 3.0;
/// The most two lines' widths may differ, as a factor, to run on through
/// a junction.
const WIDTH_RATIO: f64 = 2.0;
/// The coverage a dark fill's pixels are marked with: no line's.
pub(crate) const DARK: f32 = 2.0;
/// How many samples either side of an unread run its direction is read
/// over...
const STRAIGHT_REACH: usize = 3;
/// ...and the most it may turn from the chord across the run, in degrees,
/// for the run to be placed on the chord.
const STRAIGHT: f64 = 20.0;
/// The step along a normal or a tangent, in px.
const STEP: f64 = 0.25;
/// How far past a line's radius its normal is read, in px.
const REACH_PAST: f64 = 1.5;
/// The spread of the smoothing along a line, in px.
const SMOOTHING: f64 = 1.0;
/// A piece of ink with more than this share no stroke covers is a blob.
pub(crate) const BLOB_SHARE: f64 = 0.3;
/// A piece of ink more than this share of which is left in blobs is drawn
/// whole as an outline: a shape, not lines.
pub(crate) const WHOLE_SHARE: f64 = 0.1;
/// The share of a stroke's pixels past the ink that make it no line...
pub(crate) const SPILL_SHARE: f64 = 0.1;
/// ...when there are more than this many.
const LEAST_SPILL: usize = 2;
/// The fewest pixels a left-over blob has to be drawn.
const LEAST_BLOB: usize = 4;
/// The longest chord a swept stroke is flattened to, in px.
const SWEEP_STEP: f64 = 0.5;

/// A stroke of the ink: its centreline, and its width along it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    /// The centreline.
    pub curve: Curve,
    /// Whether it closes on itself.
    pub closed: bool,
    /// Its width, and its taper in px.
    pub profile: Profile,
    /// The piece of ink it lies on (a 4-connected label).
    pub piece: u32,
}

/// The ink as strokes and the blobs no stroke draws.
#[derive(Debug, Clone)]
pub(crate) struct Strokes {
    /// The strokes.
    pub lines: Vec<Line>,
    /// The ink drawn as filled outlines.
    pub blobs: Grid<bool>,
}

/// A point of a line: its pixel, where its middle is, and its width there
/// when that could be measured.
#[derive(Debug, Clone, Copy)]
struct Sample {
    pixel: [i32; 2],
    middle: Point,
    width: Option<f64>,
}

/// A chain of skeleton pixels drawn as one line.
#[derive(Debug, Clone)]
struct Chain {
    pixels: Vec<[i32; 2]>,
    closed: bool,
    /// Its first and last nodes, when they are ends of the ink (not
    /// junctions): those it carries on to the ink's tip.
    open_start: bool,
    open_end: bool,
    /// The junctions it meets: centre and radius.
    junctions: Vec<(Point, f64)>,
}

/// The ink's coverage of each pixel: the share of the way its colour lies
/// from the colour beyond the line to the ink's, where it is a mix of the
/// two; else 1 on the ink and 0 off it. The colour beyond is that of the
/// nearest pixel two or more from the ink, past any antialiased rim, which
/// the palette may have given a colour of its own. A dark fill's pixels
/// (the ink's colour, not ink) are [`DARK`], and pixels farther than one
/// from the ink are 0.
pub(crate) fn coverage(
    rgb: &Grid<[u8; 3]>,
    class: &Grid<u16>,
    ink: &Grid<bool>,
    colours: &[[u8; 3]],
    ink_class: u16,
) -> Grid<f32> {
    let ink_colour = colours[ink_class as usize];
    let near = |x: usize, y: usize| {
        (-1..=1)
            .any(|dy| (-1..=1).any(|dx| ink.get(x as isize + dx, y as isize + dy) == Some(true)))
    };
    let beyond = Grid::from_fn(ink.width, ink.height, |x, y| {
        let c = class.at(x, y);
        c != crate::quantize::TRANSPARENT && c != ink_class && !near(x, y)
    });
    let from = crate::distance::nearest(&beyond).index;
    Grid::from_fn(ink.width, ink.height, |x, y| {
        let i = ink.index(x, y);
        let is = ink.cells[i];
        if class.cells[i] == ink_class && !is {
            return DARK;
        }
        if !near(x, y) {
            return 0.0;
        }
        let read = match from.cells[i] {
            u32::MAX => None,
            f => crate::subpixel::share(
                rgb.cells[i],
                colours[class.cells[f as usize] as usize],
                ink_colour,
            ),
        };
        read.unwrap_or(f32::from(u8::from(is)))
    })
}

/// The ink's lines, traced from `ink` with its `cover`age (a share per
/// pixel, [`DARK`] on a dark fill), fitted by `fit`.
pub(crate) fn trace(ink: &Grid<bool>, cover: &Grid<f32>, fit: Fit) -> Strokes {
    let pieces = crate::regions::label(ink);
    let depth = crate::distance::nearest(&ink.map(|is| !is)).distance_squared;
    let graph = skeleton::graph_of(ink, &depth);
    let chains = chains(&graph, &depth);
    let mut lines = Vec::new();
    for chain in &chains {
        let samples = measure(chain, cover, &depth, fit.corner);
        let piece = pieces
            .label
            .at(chain.pixels[0][0] as usize, chain.pixels[0][1] as usize);
        lines.extend(fit_line(&samples, chain.closed, fit, piece, &depth));
    }
    let blobs = left_over(ink, cover, &pieces, &mut lines);
    Strokes { lines, blobs }
}

/// The chains of a pruned skeleton: edges joined through their nodes by
/// good continuation.
fn chains(graph: &Graph, depth: &Grid<f32>) -> Vec<Chain> {
    let degree = skeleton::degrees(graph);
    let centre = |n: u32| -> Point {
        let at = graph.nodes[n as usize].at;
        [f64::from(at[0]) + 0.5, f64::from(at[1]) + 0.5]
    };
    // Each edge end at each node: (edge, at its last pixel).
    let mut ends: Vec<Vec<(usize, bool)>> = vec![Vec::new(); graph.nodes.len()];
    for (i, e) in graph.edges.iter().enumerate() {
        if e.alive && e.from != NONE {
            ends[e.from as usize].push((i, false));
            ends[e.to as usize].push((i, true));
        }
    }
    let mut partner: BTreeMap<(usize, bool), (usize, bool)> = BTreeMap::new();
    for (n, list) in ends.iter().enumerate() {
        let node = &graph.nodes[n];
        match list.len() {
            2 => {
                partner.insert(list[0], list[1]);
                partner.insert(list[1], list[0]);
            }
            k if k >= 3 => {
                let j = centre(n as u32);
                let dirs: Vec<Point> = list
                    .iter()
                    .map(|&(e, at_end)| leaving(&graph.edges[e].pixels, at_end, j, node.radius))
                    .collect();
                let widths: Vec<f64> = list
                    .iter()
                    .map(|&(e, _)| edge_radius(&graph.edges[e].pixels, depth))
                    .collect();
                let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
                for a in 0..k {
                    for b in a + 1..k {
                        let cos = -(dirs[a][0] * dirs[b][0] + dirs[a][1] * dirs[b][1]);
                        let turn = libm::acos(cos.clamp(-1.0, 1.0)).to_degrees();
                        let ratio = widths[a].max(widths[b]) / widths[a].min(widths[b]).max(1e-9);
                        if turn <= CONTINUE && ratio <= WIDTH_RATIO {
                            pairs.push((turn, a, b));
                        }
                    }
                }
                pairs.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
                let mut taken = vec![false; k];
                for (_, a, b) in pairs {
                    if !taken[a] && !taken[b] {
                        taken[a] = true;
                        taken[b] = true;
                        partner.insert(list[a], list[b]);
                        partner.insert(list[b], list[a]);
                    }
                }
            }
            _ => {}
        }
    }
    let junctions: Vec<(Point, f64)> = (0..graph.nodes.len())
        .map(|n| (centre(n as u32), graph.nodes[n].radius))
        .collect();
    let node_at = |e: usize, at_end: bool| -> u32 {
        let edge = &graph.edges[e];
        if at_end { edge.to } else { edge.from }
    };
    let mut used = vec![false; graph.edges.len()];
    let mut out = Vec::new();
    // Walks from an edge end on through the partners.
    let walk = |start: (usize, bool), used: &mut Vec<bool>| -> Chain {
        let mut pixels: Vec<[i32; 2]> = Vec::new();
        let mut met: Vec<u32> = Vec::new();
        let (mut e, mut from_end) = start;
        let first_node = node_at(e, from_end);
        let mut closed = false;
        loop {
            used[e] = true;
            let edge = &graph.edges[e];
            let mut run = edge.pixels.clone();
            if from_end {
                run.reverse();
            }
            let skip = usize::from(pixels.last() == run.first());
            pixels.extend_from_slice(&run[skip..]);
            met.push(node_at(e, from_end));
            let far = (e, !from_end);
            met.push(node_at(far.0, far.1));
            match partner.get(&far) {
                Some(&(next, next_at_end)) if !used[next] => {
                    (e, from_end) = (next, next_at_end);
                }
                Some(&(next, next_at_end)) => {
                    closed = (next, next_at_end) == start;
                    break;
                }
                None => break,
            }
        }
        let last_node = met[met.len() - 1];
        if closed && pixels.len() > 1 && pixels.first() == pixels.last() {
            pixels.pop();
        }
        met.sort_unstable();
        met.dedup();
        Chain {
            pixels,
            closed,
            open_start: !closed && degree[first_node as usize] == 1,
            open_end: !closed && degree[last_node as usize] == 1,
            junctions: met
                .into_iter()
                .filter(|&n| degree[n as usize] >= 3)
                .map(|n| junctions[n as usize])
                .collect(),
        }
    };
    // Open chains first, from each end with no partner.
    for (n, list) in ends.iter().enumerate() {
        let _ = n;
        for &end in list {
            if !used[end.0] && !partner.contains_key(&end) {
                out.push(walk(end, &mut used));
            }
        }
    }
    // What is left closes on itself.
    for (i, edge) in graph.edges.iter().enumerate() {
        if !edge.alive || used[i] {
            continue;
        }
        if edge.from == NONE {
            used[i] = true;
            out.push(Chain {
                pixels: edge.pixels.clone(),
                closed: true,
                open_start: false,
                open_end: false,
                junctions: Vec::new(),
            });
            continue;
        }
        out.push(walk((i, false), &mut used));
    }
    // Lone nodes (dots) draw nothing here; their ink is left over.
    out.retain(|c| c.pixels.len() >= 2);
    out
}

/// The direction an edge leaves junction `j` (radius `r`) in, read past
/// the junction's disc, where its own line is.
fn leaving(pixels: &[[i32; 2]], at_end: bool, j: Point, r: f64) -> Point {
    let ordered: Vec<Point> = {
        let mut v: Vec<Point> = pixels.iter().map(|p| centre(*p)).collect();
        if at_end {
            v.reverse();
        }
        v
    };
    let far = r + (2.0 * r).max(4.0);
    let mut sum = [0.0, 0.0];
    let mut count = 0.0;
    for p in &ordered {
        let d = distance(*p, j);
        if d >= r && d <= far {
            sum = [sum[0] + p[0], sum[1] + p[1]];
            count += 1.0;
        }
    }
    let target = match count > 0.0 {
        true => [sum[0] / count, sum[1] / count],
        false => *ordered.last().expect("an edge has pixels"),
    };
    unit([target[0] - j[0], target[1] - j[1]])
}

/// The median radius of the ink along an edge.
fn edge_radius(pixels: &[[i32; 2]], depth: &Grid<f32>) -> f64 {
    let mut r: Vec<f64> = pixels
        .iter()
        .map(|p| f64::from(depth.at(p[0] as usize, p[1] as usize)).sqrt())
        .collect();
    r.sort_by(f64::total_cmp);
    r[r.len() / 2]
}

fn centre(p: [i32; 2]) -> Point {
    [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.5]
}

fn distance(a: Point, b: Point) -> f64 {
    libm::hypot(a[0] - b[0], a[1] - b[1])
}

fn unit(a: Point) -> Point {
    let l = libm::hypot(a[0], a[1]);
    match l > 0.0 {
        true => [a[0] / l, a[1] / l],
        false => [1.0, 0.0],
    }
}

/// The coverage at a point (bilinear between pixel centres), and whether a
/// dark fill's pixel is among the four read.
fn cover_at(cover: &Grid<f32>, p: Point) -> (f64, bool) {
    let (fx, fy) = (p[0] - 0.5, p[1] - 0.5);
    let (x0, y0) = (libm::floor(fx), libm::floor(fy));
    let (tx, ty) = (fx - x0, fy - y0);
    let mut sum = 0.0;
    let mut dark = false;
    for (dx, dy, w) in [
        (0, 0, (1.0 - tx) * (1.0 - ty)),
        (1, 0, tx * (1.0 - ty)),
        (0, 1, (1.0 - tx) * ty),
        (1, 1, tx * ty),
    ] {
        let c = cover.get(x0 as isize + dx, y0 as isize + dy).unwrap_or(0.0);
        if c >= DARK && w > 0.0 {
            dark = true;
        }
        sum += w * f64::from(c.min(1.0));
    }
    (sum, dark)
}

/// The width of the line across `p` along `normal`, and how far along the
/// normal its middle lies, or `None` when the reading is not the line's
/// alone.
fn across(cover: &Grid<f32>, p: Point, normal: Point, radius: f64) -> Option<(f64, f64)> {
    let reach = radius + REACH_PAST;
    let steps = (reach / STEP).ceil() as i32;
    let (c0, dark0) = cover_at(cover, p);
    if dark0 {
        return None;
    }
    let mut total = c0 * STEP;
    let mut moment = 0.0;
    for sign in [-1.0, 1.0] {
        let mut below = false;
        let mut previous = c0;
        let mut left = false;
        for k in 1..=steps {
            let u = sign * f64::from(k) * STEP;
            let (c, dark) = cover_at(cover, [p[0] + normal[0] * u, p[1] + normal[1] * u]);
            if dark {
                return None;
            }
            if below && c > previous + 0.02 {
                left = true;
                break;
            }
            if c < 0.5 {
                below = true;
            }
            if below && c < 0.02 {
                left = true;
                total += c * STEP;
                moment += c * u * STEP;
                break;
            }
            total += c * STEP;
            moment += c * u * STEP;
            previous = c;
        }
        if !(left || below) {
            return None;
        }
    }
    (total > 0.0).then(|| (total, moment / total))
}

/// The samples of a chain: each pixel's middle and width, with the ends
/// carried to the ink's tips.
fn measure(chain: &Chain, cover: &Grid<f32>, depth: &Grid<f32>, corner: f64) -> Vec<Sample> {
    let n = chain.pixels.len();
    // The corners: a reading across one crosses the line's other side.
    let mut ring = chain.pixels.clone();
    if chain.closed {
        ring.push(ring[0]);
    }
    let corners: Vec<(Point, f64)> = fit::corners_of(&ring, chain.closed, corner)
        .into_iter()
        .map(|i| {
            let p = chain.pixels[i];
            (
                centre(p),
                f64::from(depth.at(p[0] as usize, p[1] as usize)).sqrt(),
            )
        })
        .collect();
    let at = |i: isize| -> Point {
        let i = match chain.closed {
            true => i.rem_euclid(n as isize) as usize,
            false => i.clamp(0, n as isize - 1) as usize,
        };
        centre(chain.pixels[i])
    };
    let mut samples: Vec<Sample> = (0..n)
        .map(|i| {
            let p = at(i as isize);
            let t = unit([
                at(i as isize + 2)[0] - at(i as isize - 2)[0],
                at(i as isize + 2)[1] - at(i as isize - 2)[1],
            ]);
            let normal = [-t[1], t[0]];
            let pixel = chain.pixels[i];
            let radius = f64::from(depth.at(pixel[0] as usize, pixel[1] as usize)).sqrt();
            let near = chain
                .junctions
                .iter()
                .chain(&corners)
                .any(|(j, r)| distance(p, *j) < r + 1.0);
            let read = (!near).then(|| across(cover, p, normal, radius)).flatten();
            match read {
                Some((width, offset)) => Sample {
                    pixel,
                    middle: [p[0] + normal[0] * offset, p[1] + normal[1] * offset],
                    width: Some(width),
                },
                None => Sample {
                    pixel,
                    middle: p,
                    width: None,
                },
            }
        })
        .collect();
    between(&mut samples, chain.closed);
    if !chain.closed {
        if chain.open_end {
            samples.reverse();
            end(&mut samples, cover);
            samples.reverse();
        }
        if chain.open_start {
            end(&mut samples, cover);
        }
    }
    samples
}

/// Places the middle of each run of unread samples (in a junction's or a
/// corner's disc) on the straight line between the read samples either
/// side of it, by its place in the run: the skeleton there bends towards
/// the other line. A run at an open line's end stays on the skeleton,
/// which leads the line into its junction.
fn between(samples: &mut [Sample], closed: bool) {
    let n = samples.len();
    let read: Vec<usize> = (0..n).filter(|&i| samples[i].width.is_some()).collect();
    if read.len() < 2 {
        return;
    }
    let mut pairs: Vec<(usize, usize)> = read.windows(2).map(|w| (w[0], w[1])).collect();
    if closed {
        pairs.push((read[read.len() - 1], read[0] + n));
    }
    let middles: Vec<Point> = samples.iter().map(|s| s.middle).collect();
    let at = |i: usize| middles[i % n];
    for (a, b) in pairs {
        if b - a < 2 {
            continue;
        }
        let (pa, pb) = (at(a), at(b));
        // Only where the line runs straight through: the chord along the
        // read samples' own directions either side.
        let (before, after) = match closed {
            true => (at(a + n - STRAIGHT_REACH), at(b + STRAIGHT_REACH)),
            false => (
                at(a.saturating_sub(STRAIGHT_REACH)),
                at((b + STRAIGHT_REACH).min(n - 1)),
            ),
        };
        let chord = unit([pb[0] - pa[0], pb[1] - pa[1]]);
        let (u, v) = (
            unit([pa[0] - before[0], pa[1] - before[1]]),
            unit([after[0] - pb[0], after[1] - pb[1]]),
        );
        let straight = libm::cos(STRAIGHT.to_radians());
        if chord[0] * u[0] + chord[1] * u[1] < straight
            || chord[0] * v[0] + chord[1] * v[1] < straight
        {
            continue;
        }
        for k in a + 1..b {
            let t = (k - a) as f64 / (b - a) as f64;
            samples[k % n].middle = [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t];
        }
    }
}

/// Replaces the start of a line that is an end of the ink: the skeleton's
/// last pixels bend towards a corner of a blunt end or wander in a round
/// one, so those within half the line's width of its end, and those
/// unread, go, and the line is carried on along its own direction to
/// where the ink stops ([`tip`]).
fn end(samples: &mut Vec<Sample>, cover: &Grid<f32>) {
    let Some(width) = samples.iter().find_map(|s| s.width) else {
        return;
    };
    let first = samples[0].middle;
    let drop = samples
        .iter()
        .position(|s| s.width.is_some() && distance(s.middle, first) >= width / 2.0)
        .unwrap_or(0)
        .min(samples.len().saturating_sub(2));
    samples.drain(..drop);
    if let Some(tip) = tip(samples, cover, false) {
        samples.insert(0, tip);
    }
}

/// A point past a line's end, along its tangent, half its end's width
/// short of where the ink stops, so its round cap ends there; `None` when
/// the line already reaches that far.
fn tip(samples: &[Sample], cover: &Grid<f32>, at_end: bool) -> Option<Sample> {
    let n = samples.len();
    let get = |k: usize| {
        if at_end {
            samples[n - 1 - k]
        } else {
            samples[k]
        }
    };
    let end = get(0);
    let width = (0..n).map(get).find_map(|s| s.width)?;
    // The tangent over the last width or three pixels, whichever is more.
    let baseline = width.max(3.0);
    let back = (1..n)
        .map(get)
        .find(|s| distance(s.middle, end.middle) >= baseline)
        .unwrap_or_else(|| get(n - 1));
    let dir = unit([
        end.middle[0] - back.middle[0],
        end.middle[1] - back.middle[1],
    ]);
    let mut previous = cover_at(cover, end.middle).0;
    let mut reach = 0.0;
    let limit = width + 3.0;
    let mut u = STEP;
    while u <= limit {
        let (c, dark) = cover_at(
            cover,
            [end.middle[0] + dir[0] * u, end.middle[1] + dir[1] * u],
        );
        if dark || c < 0.5 {
            reach = match dark {
                true => u - STEP,
                false => u - STEP + STEP * (previous - 0.5) / (previous - c).max(1e-9),
            };
            break;
        }
        previous = c;
        reach = u;
        u += STEP;
    }
    let carry = reach - width / 2.0;
    (carry > STEP).then(|| {
        let middle = [
            end.middle[0] + dir[0] * carry,
            end.middle[1] + dir[1] * carry,
        ];
        Sample {
            pixel: [libm::floor(middle[0]) as i32, libm::floor(middle[1]) as i32],
            middle,
            width: Some(width),
        }
    })
}

/// A chain's samples fitted: its centreline, cut where its width dips.
fn fit_line(
    samples: &[Sample],
    closed: bool,
    fit: Fit,
    piece: u32,
    depth: &Grid<f32>,
) -> Vec<Line> {
    let radius = {
        let mut r: Vec<f64> = samples.iter().filter_map(|s| s.width).collect();
        r.sort_by(f64::total_cmp);
        r.get(r.len() / 2).map_or(1.0, |w| w / 2.0)
    };
    let centre_fit = Fit {
        tolerance: fit.tolerance * CENTRE_TOLERANCE,
        corner: fit.corner,
        corner_reach: fit.corner_reach.max(radius + 1.0),
    };
    let mut points: Vec<[i32; 2]> = samples.iter().map(|s| s.pixel).collect();
    let mut placed: Vec<Point> = samples.iter().map(|s| s.middle).collect();
    if closed {
        points.push(points[0]);
        placed.push(placed[0]);
    }
    let curve = fit::fit(&points, &placed, closed, centre_fit);
    let total = curve_length(&curve);
    // Each sample's distance along the line, scaled to the curve's length.
    let mut along = vec![0.0];
    for w in placed.windows(2) {
        along.push(along[along.len() - 1] + distance(w[0], w[1]));
    }
    let chain_length = *along.last().expect("a sample");
    let scale = if chain_length > 0.0 {
        total / chain_length
    } else {
        0.0
    };
    let mut widths: Vec<(f64, f64)> = samples
        .iter()
        .zip(&along)
        .filter_map(|(s, a)| s.width.map(|w| (a * scale, w)))
        .collect();
    if widths.is_empty() {
        // Nothing measured: the band the distance transform gives.
        let mut r: Vec<f64> = samples
            .iter()
            .map(|s| {
                f64::from(depth.at(s.pixel[0].max(0) as usize, s.pixel[1].max(0) as usize)).sqrt()
            })
            .collect();
        r.sort_by(f64::total_cmp);
        widths.push((0.0, (2.0 * r[r.len() / 2] - 0.5).max(1.0)));
    }
    let smoothed = smooth(&widths);
    let mut out = Vec::new();
    if closed && total > 0.0 {
        // A ring starts at its narrowest, where its two ends meet.
        let narrowest = smoothed
            .iter()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .expect("a width");
        let spread = smoothed.iter().map(|w| w.1).fold(0.0, f64::max) - narrowest.1;
        let (curve, smoothed) = match spread > fit.tolerance {
            true => {
                let cut = narrowest.0;
                let (a, b) = split(&curve, cut);
                let rotated = join(&b, &a);
                let turned: Vec<(f64, f64)> = smoothed
                    .iter()
                    .map(|&(s, w)| ((s - cut).rem_euclid(total), w))
                    .collect::<Vec<_>>();
                let mut turned = turned;
                turned.sort_by(|x, y| x.0.total_cmp(&y.0));
                (rotated, turned)
            }
            false => (curve, smoothed),
        };
        let profile = profile::fit(&smoothed, total);
        if profile.worst(&smoothed, total) <= fit.tolerance {
            out.push(Line {
                curve,
                closed: true,
                profile,
                piece,
            });
            return out;
        }
        cut(&curve, &smoothed, total, fit.tolerance, piece, &mut out);
        return out;
    }
    cut(&curve, &smoothed, total, fit.tolerance, piece, &mut out);
    out
}

/// Fits a taper to an open line, cutting it at its deepest dip while the
/// taper strays from the widths by more than `tolerance`.
fn cut(
    curve: &Curve,
    widths: &[(f64, f64)],
    length: f64,
    tolerance: f64,
    piece: u32,
    out: &mut Vec<Line>,
) {
    let profile = profile::fit(widths, length);
    let short = length < (2.0 * profile.width).max(6.0);
    if short || profile.worst(widths, length) <= tolerance {
        out.push(Line {
            curve: curve.clone(),
            closed: false,
            profile,
            piece,
        });
        return;
    }
    let values: Vec<f64> = widths.iter().map(|w| w.1).collect();
    let margin = widths
        .iter()
        .position(|w| w.0 >= profile.width.max(3.0))
        .unwrap_or(widths.len())
        .max(2);
    let Some(at) = profile::valley(&values, margin) else {
        out.push(Line {
            curve: curve.clone(),
            closed: false,
            profile,
            piece,
        });
        return;
    };
    let s = widths[at].0;
    let (a, b) = split(curve, s);
    let first: Vec<(f64, f64)> = widths.iter().filter(|w| w.0 <= s).copied().collect();
    let second: Vec<(f64, f64)> = widths
        .iter()
        .filter(|w| w.0 >= s)
        .map(|w| (w.0 - s, w.1))
        .collect();
    cut(&a, &first, s, tolerance, piece, out);
    cut(&b, &second, length - s, tolerance, piece, out);
}

/// The widths smoothed along the line by a Gaussian [`SMOOTHING`] px wide.
fn smooth(widths: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let spread = 2.0 * SMOOTHING * SMOOTHING;
    widths
        .iter()
        .map(|&(s, _)| {
            let (mut sum, mut weight) = (0.0, 0.0);
            for &(t, w) in widths {
                let d = t - s;
                if d.abs() <= 3.0 * SMOOTHING {
                    let k = libm::exp(-d * d / spread);
                    sum += k * w;
                    weight += k;
                }
            }
            (s, sum / weight)
        })
        .collect()
}

/// The point at `u` of a cubic from `p0`.
fn cubic_at(p0: Point, a: Point, b: Point, p: Point, u: f64) -> Point {
    let v = 1.0 - u;
    let (k0, k1, k2, k3) = (v * v * v, 3.0 * u * v * v, 3.0 * u * u * v, u * u * u);
    [
        p0[0] * k0 + a[0] * k1 + b[0] * k2 + p[0] * k3,
        p0[1] * k0 + a[1] * k1 + b[1] * k2 + p[1] * k3,
    ]
}

/// How finely a cubic is walked to measure it.
const CUBIC_STEPS: usize = 32;

/// The points a segment is walked through from `from`, with the distance
/// along it of each, `from` first.
fn walk_segment(from: Point, segment: Segment, steps: usize) -> Vec<(Point, f64)> {
    let mut out = vec![(from, 0.0)];
    let mut total = 0.0;
    let mut previous = from;
    for k in 1..=steps {
        let u = k as f64 / steps as f64;
        let p = match segment {
            Segment::Line(p) => [
                from[0] + (p[0] - from[0]) * u,
                from[1] + (p[1] - from[1]) * u,
            ],
            Segment::Cubic(a, b, p) => cubic_at(from, a, b, p, u),
        };
        total += distance(previous, p);
        out.push((p, total));
        previous = p;
    }
    out
}

/// A segment's length.
fn segment_length(from: Point, segment: Segment) -> f64 {
    match segment {
        Segment::Line(p) => distance(from, p),
        Segment::Cubic(..) => {
            walk_segment(from, segment, CUBIC_STEPS)
                .last()
                .expect("a walk has points")
                .1
        }
    }
}

/// A curve's length.
pub(crate) fn curve_length(curve: &Curve) -> f64 {
    let mut from = curve.start;
    let mut total = 0.0;
    for s in &curve.segments {
        total += segment_length(from, *s);
        from = s.end();
    }
    total
}

/// A cubic cut at `u` (de Casteljau): the two halves' handles and the
/// point between.
fn halve(p0: Point, a: Point, b: Point, p: Point, u: f64) -> (Segment, Point, Segment) {
    let lerp = |x: Point, y: Point| [x[0] + (y[0] - x[0]) * u, x[1] + (y[1] - x[1]) * u];
    let (ab, bc, cd) = (lerp(p0, a), lerp(a, b), lerp(b, p));
    let (abc, bcd) = (lerp(ab, bc), lerp(bc, cd));
    let mid = lerp(abc, bcd);
    (
        Segment::Cubic(ab, abc, mid),
        mid,
        Segment::Cubic(bcd, cd, p),
    )
}

/// A curve cut `at` px along it, into the part before and after.
pub(crate) fn split(curve: &Curve, at: f64) -> (Curve, Curve) {
    let mut from = curve.start;
    let mut done = 0.0;
    for (i, s) in curve.segments.iter().enumerate() {
        let length = segment_length(from, *s);
        if done + length >= at || i + 1 == curve.segments.len() {
            let want = (at - done).clamp(0.0, length);
            let (first, mid, second) = match *s {
                Segment::Line(p) => {
                    let u = if length > 0.0 { want / length } else { 0.0 };
                    let mid = [
                        from[0] + (p[0] - from[0]) * u,
                        from[1] + (p[1] - from[1]) * u,
                    ];
                    (Segment::Line(mid), mid, Segment::Line(p))
                }
                Segment::Cubic(a, b, p) => {
                    // The parameter at that distance, from a walk.
                    let walk = walk_segment(from, *s, CUBIC_STEPS);
                    let k = walk
                        .iter()
                        .position(|w| w.1 >= want)
                        .unwrap_or(CUBIC_STEPS)
                        .max(1);
                    let (d0, d1) = (walk[k - 1].1, walk[k].1);
                    let t = if d1 > d0 {
                        (want - d0) / (d1 - d0)
                    } else {
                        0.0
                    };
                    let u = ((k - 1) as f64 + t) / CUBIC_STEPS as f64;
                    halve(from, a, b, p, u)
                }
            };
            let mut before = curve.segments[..i].to_vec();
            before.push(first);
            let mut after = vec![second];
            after.extend_from_slice(&curve.segments[i + 1..]);
            return (
                Curve {
                    start: curve.start,
                    segments: before,
                },
                Curve {
                    start: mid,
                    segments: after,
                },
            );
        }
        done += length;
        from = s.end();
    }
    (
        curve.clone(),
        Curve {
            start: curve.start,
            segments: Vec::new(),
        },
    )
}

/// `a` followed by `b`, which starts where `a` ends.
fn join(a: &Curve, b: &Curve) -> Curve {
    let mut segments = a.segments.clone();
    segments.extend_from_slice(&b.segments);
    Curve {
        start: a.start,
        segments,
    }
}

/// The pixels whose centres a line covers, swept as discs along its
/// middle, each its width there across, on a grid `width` by `height`.
pub(crate) fn swept(line: &Line, mark: &mut impl FnMut(usize, usize)) {
    let total = curve_length(&line.curve);
    // The middle flattened to short chords, with each point's width.
    let mut points: Vec<(Point, f64)> = Vec::new();
    let mut from = line.curve.start;
    let mut done = 0.0;
    for s in &line.curve.segments {
        let length = segment_length(from, *s);
        let steps = ((length / SWEEP_STEP).ceil() as usize).max(1);
        for (k, (p, d)) in walk_segment(from, *s, steps).into_iter().enumerate() {
            if k == 0 && !points.is_empty() {
                continue;
            }
            points.push((p, done + d));
        }
        done += length;
        from = s.end();
    }
    if points.is_empty() {
        points.push((line.curve.start, 0.0));
    }
    if points.len() == 1 {
        points.push(points[0]);
    }
    for pair in points.windows(2) {
        let ((a, sa), (b, sb)) = (pair[0], pair[1]);
        let (ra, rb) = (
            line.profile.at(sa, total) / 2.0,
            line.profile.at(sb, total) / 2.0,
        );
        let r = ra.max(rb);
        let (x0, x1) = (
            libm::floor(a[0].min(b[0]) - r),
            libm::ceil(a[0].max(b[0]) + r),
        );
        let (y0, y1) = (
            libm::floor(a[1].min(b[1]) - r),
            libm::ceil(a[1].max(b[1]) + r),
        );
        let d = [b[0] - a[0], b[1] - a[1]];
        let dd = d[0] * d[0] + d[1] * d[1];
        let mut y = y0.max(0.0);
        while y <= y1 {
            let mut x = x0.max(0.0);
            while x <= x1 {
                let q = [x + 0.5, y + 0.5];
                let t = match dd > 0.0 {
                    true => (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / dd).clamp(0.0, 1.0),
                    false => 0.0,
                };
                let near = [a[0] + d[0] * t, a[1] + d[1] * t];
                let radius = ra + (rb - ra) * t;
                if distance(q, near) <= radius {
                    mark(x as usize, y as usize);
                }
                x += 1.0;
            }
            y += 1.0;
        }
    }
}

/// The ink no stroke explains, as blobs to draw as outlines; the strokes
/// of a piece of ink that is a blob as a whole are dropped.
fn left_over(
    ink: &Grid<bool>,
    cover: &Grid<f32>,
    pieces: &crate::regions::Regions,
    lines: &mut Vec<Line>,
) -> Grid<bool> {
    let (w, h) = (ink.width, ink.height);
    // A stroke drawing past the ink, more than a pixel out, and not into a
    // dark fill, is no line of it: a bridge across a gap the ink nearly
    // closes, a branch whose cap bulges from a thick line's edge.
    let inside = Grid::from_fn(w, h, |x, y| {
        (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
                ink.get(nx, ny) == Some(true) || cover.get(nx, ny).is_some_and(|c| c >= DARK)
            })
        })
    });
    lines.retain(|line| {
        let (mut all, mut out) = (0usize, 0usize);
        swept(line, &mut |x, y| {
            if x < w && y < h {
                all += 1;
                out += usize::from(!inside.at(x, y));
            }
        });
        !(out > LEAST_SPILL && out as f64 > SPILL_SHARE * all as f64)
    });
    let (mut kept, covered) = blobs_left(ink, lines);
    // How much of each piece no stroke draws: all of it, and its blobs.
    let mut area = vec![0usize; pieces.count];
    let mut bare = vec![0usize; pieces.count];
    let mut blob = vec![0usize; pieces.count];
    for (i, is) in ink.cells.iter().enumerate() {
        if *is {
            let p = pieces.label.cells[i] as usize;
            area[p] += 1;
            bare[p] += usize::from(!covered.cells[i]);
            blob[p] += usize::from(kept.cells[i]);
        }
    }
    let whole: Vec<bool> = (0..pieces.count)
        .map(|p| {
            let a = area[p] as f64;
            area[p] > 0 && (bare[p] as f64 > BLOB_SHARE * a || blob[p] as f64 > WHOLE_SHARE * a)
        })
        .collect();
    let before = lines.len();
    lines.retain(|l| !whole[l.piece as usize]);
    if lines.len() != before {
        kept = blobs_left(ink, lines).0;
    }
    // Grown a pixel into the ink, and whole pieces.
    Grid::from_fn(w, h, |x, y| {
        let i = ink.index(x, y);
        ink.cells[i]
            && (whole[pieces.label.cells[i] as usize]
                || (-1..=1).any(|dy| {
                    (-1..=1).any(|dx| kept.get(x as isize + dx, y as isize + dy) == Some(true))
                }))
    })
}

/// The blobs the lines leave, and the pixels they cover: the ink they
/// leave uncovered, opened by a 2 × 2 square, in pieces of at least
/// [`LEAST_BLOB`] pixels.
fn blobs_left(ink: &Grid<bool>, lines: &[Line]) -> (Grid<bool>, Grid<bool>) {
    let (w, h) = (ink.width, ink.height);
    let covered = sweep_all(lines, w, h);
    let rest = Grid::from_fn(w, h, |x, y| ink.at(x, y) && !covered.at(x, y));
    // Opened by a 2 × 2 square: rims a pixel thin, where a line's edge
    // lies a little past its stroke's, go; a wedge between lines meeting
    // at a sharp angle stays from where it is two pixels wide.
    let set = |g: &Grid<bool>, x: isize, y: isize| g.get(x, y) == Some(true);
    let eroded = Grid::from_fn(w, h, |x, y| {
        let (x, y) = (x as isize, y as isize);
        set(&rest, x, y) && set(&rest, x + 1, y) && set(&rest, x, y + 1) && set(&rest, x + 1, y + 1)
    });
    let opened = Grid::from_fn(w, h, |x, y| {
        let (x, y) = (x as isize, y as isize);
        set(&eroded, x, y)
            || set(&eroded, x - 1, y)
            || set(&eroded, x, y - 1)
            || set(&eroded, x - 1, y - 1)
    });
    let blobs = crate::regions::label(&opened);
    let mut size = vec![0usize; blobs.count];
    for (i, is) in opened.cells.iter().enumerate() {
        if *is {
            size[blobs.label.cells[i] as usize] += 1;
        }
    }
    let kept = Grid::from_fn(w, h, |x, y| {
        let i = opened.index(x, y);
        opened.cells[i] && size[blobs.label.cells[i] as usize] >= LEAST_BLOB
    });
    (kept, covered)
}

/// The pixels the lines cover, swept.
fn sweep_all(lines: &[Line], w: usize, h: usize) -> Grid<bool> {
    let mut covered = Grid::filled(w, h, false);
    for line in lines {
        swept(line, &mut |x, y| {
            if x < w && y < h {
                covered.cells[y * w + x] = true;
            }
        });
    }
    covered
}

#[cfg(test)]
#[path = "../tests/unit/strokes.rs"]
mod tests;
