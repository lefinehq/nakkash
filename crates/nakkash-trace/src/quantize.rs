//! The palette: the few flat colours a picture is drawn in, found by
//! k-means in Lab from seeds chosen far apart, then joined while two are
//! closer than a ΔE.
//!
//! - **Bins.** Colours are counted in bins one Lab unit wide, so the work
//!   grows with the colours a picture has, not its pixels.
//! - **Seeds far apart.** The first seed is the most common colour; each
//!   next is the colour farthest (CIEDE2000) from every seed so far,
//!   among colours with at least a floor of pixels, until none is a merge
//!   distance away. A small but distinct colour (a pin on a jacket) gets a
//!   seed of its own however few pixels it has, which a seeding drawn at
//!   random by count would miss; noise, under the floor, gets none.
//! - **K-means** then moves the seeds to the means of what they hold, in
//!   Lab, each bin weighed by its pixels.
//! - **Joining.** The two closest colours are joined while closer than the
//!   merge ΔE, and then until there are no more than asked for.

use crate::colour::{Lab, delta_e_2000};
use crate::grid::Grid;

/// The class of a transparent pixel, which no colour stands for.
pub(crate) const TRANSPARENT: u16 = u16::MAX;

/// The most seeds the palette starts from.
const MOST_SEEDS: usize = 64;
/// The most rounds of k-means.
const ROUNDS: usize = 24;
/// A seeding bin's side, in Lab units.
const SEED_BIN: f32 = 4.0;

/// A bin of colours and how many pixels fall in it.
#[derive(Debug, Clone, Copy)]
struct Bin {
    colour: Lab,
    count: u64,
}

/// The pixels' colours counted into bins `side` Lab units wide, each bin
/// at the mean of what it holds, in a fixed order.
fn bins(colours: impl Iterator<Item = (Lab, u64)>, side: f32) -> Vec<Bin> {
    let key = |c: Lab| {
        let l = (c.l / side).round().clamp(0.0, 1023.0) as u64;
        let a = (c.a / side).round().clamp(-511.0, 511.0) as i64 + 512;
        let b = (c.b / side).round().clamp(-511.0, 511.0) as i64 + 512;
        (l << 20) | ((a as u64) << 10) | b as u64
    };
    let mut keyed: Vec<(u64, Lab, u64)> = colours.map(|(c, n)| (key(c), c, n)).collect();
    keyed.sort_by_key(|entry| entry.0);
    let mut out: Vec<Bin> = Vec::new();
    let mut last = None;
    let mut sum = [0.0f64; 3];
    for (k, c, n) in keyed {
        if last != Some(k) {
            if let Some(bin) = out.last_mut() {
                finish(bin, sum);
            }
            out.push(Bin {
                colour: c,
                count: 0,
            });
            sum = [0.0; 3];
            last = Some(k);
        }
        let bin = out.last_mut().expect("a bin was pushed");
        bin.count += n;
        sum[0] += f64::from(c.l) * n as f64;
        sum[1] += f64::from(c.a) * n as f64;
        sum[2] += f64::from(c.b) * n as f64;
    }
    if let Some(bin) = out.last_mut() {
        finish(bin, sum);
    }
    out
}

/// Sets a bin's colour to the mean of the sums of what it holds.
fn finish(bin: &mut Bin, sum: [f64; 3]) {
    let n = bin.count.max(1) as f64;
    bin.colour = Lab {
        l: (sum[0] / n) as f32,
        a: (sum[1] / n) as f32,
        b: (sum[2] / n) as f32,
    };
}

/// The palette of the opaque pixels of `lab`: colours at least `merge`
/// (CIEDE2000) apart, at most `most` of them when given, seeded only from
/// colours with `floor` pixels or more.
pub(crate) fn palette(
    lab: &Grid<Lab>,
    opaque: &Grid<bool>,
    merge: f64,
    most: Option<usize>,
    floor: u64,
) -> Vec<Lab> {
    let pixels = lab
        .cells
        .iter()
        .zip(&opaque.cells)
        .filter(|(_, is)| **is)
        .map(|(c, _)| (*c, 1u64));
    let fine = bins(pixels, 1.0);
    if fine.is_empty() {
        return Vec::new();
    }
    let coarse = bins(fine.iter().map(|b| (b.colour, b.count)), SEED_BIN);
    let seeds = seeds(&coarse, merge, floor);
    let clusters = k_means(&fine, seeds);
    join(clusters, merge, most)
}

/// Seeds far apart, as the module says.
fn seeds(coarse: &[Bin], merge: f64, floor: u64) -> Vec<Lab> {
    let mut candidates: Vec<&Bin> = coarse.iter().filter(|b| b.count >= floor).collect();
    if candidates.is_empty() {
        candidates = coarse.iter().collect();
    }
    let first = candidates
        .iter()
        .enumerate()
        .max_by(|(i, a), (j, b)| a.count.cmp(&b.count).then(j.cmp(i)))
        .map(|(i, _)| i)
        .expect("there is a candidate");
    let mut seeds = vec![candidates[first].colour];
    let mut far: Vec<f64> = candidates
        .iter()
        .map(|b| delta_e_2000(b.colour, seeds[0]))
        .collect();
    while seeds.len() < MOST_SEEDS {
        let (best, distance) = far
            .iter()
            .enumerate()
            .max_by(|(i, a), (j, b)| {
                a.total_cmp(b)
                    .then(candidates[*i].count.cmp(&candidates[*j].count))
                    .then(j.cmp(i))
            })
            .map(|(i, d)| (i, *d))
            .expect("there is a candidate");
        if distance < merge {
            break;
        }
        let seed = candidates[best].colour;
        seeds.push(seed);
        for (d, bin) in far.iter_mut().zip(&candidates) {
            *d = d.min(delta_e_2000(bin.colour, seed));
        }
    }
    seeds
}

/// A colour of the palette and how many pixels it stands for.
#[derive(Debug, Clone, Copy)]
struct Cluster {
    colour: Lab,
    count: u64,
}

/// The index of the colour in `centres` nearest to `colour` in Lab, the
/// first on a tie.
pub(crate) fn nearest(centres: &[Lab], colour: Lab) -> usize {
    let mut best = (0, f32::INFINITY);
    for (i, c) in centres.iter().enumerate() {
        let d = c.distance_squared(colour);
        if d < best.1 {
            best = (i, d);
        }
    }
    best.0
}

/// K-means over the bins from `seeds`, each bin weighed by its pixels;
/// clusters left empty are dropped.
fn k_means(fine: &[Bin], seeds: Vec<Lab>) -> Vec<Cluster> {
    let mut centres = seeds;
    let mut owner = vec![usize::MAX; fine.len()];
    for _ in 0..ROUNDS {
        let mut changed = false;
        let mut sums = vec![([0.0f64; 3], 0u64); centres.len()];
        for (bin, owned) in fine.iter().zip(owner.iter_mut()) {
            let k = nearest(&centres, bin.colour);
            changed |= *owned != k;
            *owned = k;
            let (sum, count) = &mut sums[k];
            let n = bin.count as f64;
            sum[0] += f64::from(bin.colour.l) * n;
            sum[1] += f64::from(bin.colour.a) * n;
            sum[2] += f64::from(bin.colour.b) * n;
            *count += bin.count;
        }
        for (centre, (sum, count)) in centres.iter_mut().zip(&sums) {
            if *count > 0 {
                let n = *count as f64;
                *centre = Lab {
                    l: (sum[0] / n) as f32,
                    a: (sum[1] / n) as f32,
                    b: (sum[2] / n) as f32,
                };
            }
        }
        if !changed {
            break;
        }
    }
    let mut counts = vec![0u64; centres.len()];
    for (bin, owned) in fine.iter().zip(&owner) {
        counts[*owned] += bin.count;
    }
    centres
        .into_iter()
        .zip(counts)
        .filter(|(_, count)| *count > 0)
        .map(|(colour, count)| Cluster { colour, count })
        .collect()
}

/// Joins the two closest clusters while closer than `merge`, and then
/// while more than `most`; a join sits at the mean of the two, weighed by
/// their pixels.
fn join(mut clusters: Vec<Cluster>, merge: f64, most: Option<usize>) -> Vec<Lab> {
    loop {
        let mut closest: Option<(usize, usize, f64)> = None;
        for i in 0..clusters.len() {
            for j in i + 1..clusters.len() {
                let d = delta_e_2000(clusters[i].colour, clusters[j].colour);
                if closest.is_none_or(|(_, _, best)| d < best) {
                    closest = Some((i, j, d));
                }
            }
        }
        let Some((i, j, d)) = closest else { break };
        let over = most.is_some_and(|most| clusters.len() > most.max(1));
        if d >= merge && !over {
            break;
        }
        let (a, b) = (clusters[i], clusters[j]);
        let (wa, wb) = (a.count as f32, b.count as f32);
        let total = (wa + wb).max(1.0);
        clusters[i] = Cluster {
            colour: Lab {
                l: (a.colour.l * wa + b.colour.l * wb) / total,
                a: (a.colour.a * wa + b.colour.a * wb) / total,
                b: (a.colour.b * wa + b.colour.b * wb) / total,
            },
            count: a.count + b.count,
        };
        clusters.remove(j);
    }
    clusters.into_iter().map(|c| c.colour).collect()
}

/// The class of every pixel: the index of the palette colour nearest to
/// it in Lab, or [`TRANSPARENT`].
pub(crate) fn assign(lab: &Grid<Lab>, opaque: &Grid<bool>, palette: &[Lab]) -> Grid<u16> {
    Grid::from_fn(lab.width, lab.height, |x, y| match opaque.at(x, y) {
        true => nearest(palette, lab.at(x, y)) as u16,
        false => TRANSPARENT,
    })
}

#[cfg(test)]
#[path = "../tests/unit/quantize.rs"]
mod tests;
