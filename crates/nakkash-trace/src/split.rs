//! Colours kept apart by their edge.
//!
//! The palette joins colours closer than the merge distance, as grain and
//! antialiasing would otherwise each be colours of their own. Two colours
//! drawn apart on purpose can be as close: black ink on a near-black fill
//! is 7.8 apart by CIEDE2000, whose lightness is coarsest at the dark end,
//! and a dark teal shading on a teal hoodie about as much. What tells them
//! from grain is where they lie: each is a shape, not a scatter of pixels,
//! and they meet at a crisp edge, not a slope.
//!
//! So each colour of the palette is tried for a split in two, by 2-means
//! in Lab over its pixels in the smoothed picture. The split holds when
//! - the halves are at least [`FLOOR`] apart (CIEDE2000);
//! - each half is coherent: at least [`COHERENT`] of its pixels lie in
//!   4-connected pieces of the minimum area or more, where grain makes
//!   pieces of a pixel or two;
//! - they meet at a crisp edge: across the cracks where the halves touch,
//!   the median step in the smoothed picture is at least [`CRISP`] of the
//!   distance between the halves' means, where a soft shading cut into
//!   bands steps by its slope, a small share of it. They touch along the
//!   minimum area's count of cracks or more, enough to judge the edge.
//!
//! A half that splits is tried again, so a colour can split more than
//! once, each split adding a colour, and never past the most colours. The
//! pairs split apart are returned, and later joins leave them apart.

use crate::colour::{Lab, delta_e_2000};
use crate::grid::Grid;
use crate::regions;

/// The least difference between the halves of a split, CIEDE2000.
pub const FLOOR: f64 = 4.0;
/// The least share of each half's pixels in pieces of the minimum area.
pub const COHERENT: f64 = 0.9;
/// The least median step across the edge, as a share of the halves'
/// distance.
pub const CRISP: f32 = 0.25;
/// Rounds of 2-means.
const ROUNDS: usize = 12;

/// Splits the palette's colours where the picture holds two apart, as the
/// module says: `class` and `palette` gain the new colours, and the pairs
/// split apart are returned.
pub(crate) fn split(
    class: &mut Grid<u16>,
    smoothed: &Grid<Lab>,
    palette: &mut Vec<Lab>,
    min_area: u32,
    most: Option<usize>,
) -> Vec<[u16; 2]> {
    let mut held = Vec::new();
    let mut next = 0usize;
    while next < palette.len() {
        if most.is_some_and(|m| palette.len() >= m) || palette.len() >= usize::from(u16::MAX - 1) {
            break;
        }
        let c = next as u16;
        match halves(class, smoothed, c, min_area) {
            Some((side, means)) => {
                let new = palette.len() as u16;
                for (cell, s) in class.cells.iter_mut().zip(&side.cells) {
                    if *cell == c && *s == 1 {
                        *cell = new;
                    }
                }
                palette[c as usize] = means[0];
                palette.push(means[1]);
                held.push([c, new]);
                // The colour is tried again, and the new one in its turn.
            }
            None => next += 1,
        }
    }
    held
}

/// The two halves of class `c`, as a mask (0, 1, or 2 for other
/// classes) and their means, when the split holds.
fn halves(
    class: &Grid<u16>,
    lab: &Grid<Lab>,
    c: u16,
    min_area: u32,
) -> Option<(Grid<u8>, [Lab; 2])> {
    let members: Vec<usize> = (0..class.cells.len())
        .filter(|&i| class.cells[i] == c)
        .collect();
    if members.len() < 2 * min_area as usize {
        return None;
    }
    let colour = |i: usize| lab.cells[i];
    let mean = |of: &mut dyn Iterator<Item = usize>| {
        let (mut s, mut n) = ([0.0f64; 3], 0u64);
        for i in of {
            let p = colour(i);
            s[0] += f64::from(p.l);
            s[1] += f64::from(p.a);
            s[2] += f64::from(p.b);
            n += 1;
        }
        let n = n.max(1) as f64;
        Lab {
            l: (s[0] / n) as f32,
            a: (s[1] / n) as f32,
            b: (s[2] / n) as f32,
        }
    };
    let centre = mean(&mut members.iter().copied());
    // Seeds: the pixel farthest from the mean, then the one farthest from
    // it, the first on a tie.
    let farthest = |from: Lab| {
        members
            .iter()
            .copied()
            .fold((members[0], -1.0f32), |best, i| {
                let d = colour(i).distance_squared(from);
                if d > best.1 { (i, d) } else { best }
            })
            .0
    };
    let one = colour(farthest(centre));
    let two = colour(farthest(one));
    let mut means = [one, two];
    let mut side = vec![0u8; members.len()];
    for _ in 0..ROUNDS {
        for (k, &i) in members.iter().enumerate() {
            let p = colour(i);
            side[k] = u8::from(p.distance_squared(means[1]) < p.distance_squared(means[0]));
        }
        let new = [0u8, 1].map(|s| {
            mean(
                &mut members
                    .iter()
                    .zip(&side)
                    .filter(|(_, t)| **t == s)
                    .map(|(i, _)| *i),
            )
        });
        if new == means {
            break;
        }
        means = new;
    }
    let apart = delta_e_2000(means[0], means[1]);
    if apart < FLOOR {
        return None;
    }
    let mut mask = Grid::filled(class.width, class.height, 2u8);
    for (k, &i) in members.iter().enumerate() {
        mask.cells[i] = side[k];
    }
    // Coherence.
    let pieces = regions::label(&mask);
    let mut area = vec![0u32; pieces.count];
    for l in &pieces.label.cells {
        area[*l as usize] += 1;
    }
    let mut whole = [0u64; 2];
    let mut held = [0u64; 2];
    for (i, l) in pieces.label.cells.iter().enumerate() {
        let s = mask.cells[i];
        if s < 2 {
            whole[s as usize] += 1;
            if area[*l as usize] >= min_area {
                held[s as usize] += 1;
            }
        }
    }
    let coherent = [0, 1].map(|s| held[s] as f64 / whole[s].max(1) as f64);
    // Crispness.
    let distance = libm::sqrtf(means[0].distance_squared(means[1]));
    let mut steps = Vec::new();
    let (w, h) = (class.width, class.height);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let s = mask.cells[i];
            if s == 2 {
                continue;
            }
            for j in [(x + 1 < w).then(|| i + 1), (y + 1 < h).then(|| i + w)]
                .into_iter()
                .flatten()
            {
                let t = mask.cells[j];
                if t < 2 && t != s {
                    steps.push(libm::sqrtf(lab.cells[i].distance_squared(lab.cells[j])) / distance);
                }
            }
        }
    }
    steps.sort_unstable_by(f32::total_cmp);
    let crisp = steps.get(steps.len() / 2).copied().unwrap_or(0.0);
    let holds = coherent.iter().all(|s| *s >= COHERENT)
        && crisp >= CRISP
        && steps.len() >= min_area as usize;
    holds.then_some((mask, means))
}
