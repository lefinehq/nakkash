//! Exact Euclidean distance transforms over a grid, by the lower envelope
//! of parabolas (Felzenszwalb and Huttenlocher, 2012): two passes of one
//! dimension each, exact, in time linear in the cells.
//!
//! The same envelope gives the union of discs that the ink rule needs
//! ([`covered_by_discs`]): with a disc's centre weighted by minus its
//! squared radius, the envelope is below zero exactly inside some disc.

use crate::grid::Grid;

/// The nearest feature to every cell: the squared distance between cell
/// centres, and the feature's index, or infinity and `u32::MAX` where the
/// grid has no feature.
#[derive(Debug, Clone)]
pub(crate) struct Nearest {
    /// Squared distance to the nearest feature, in cells.
    pub distance_squared: Grid<f32>,
    /// The index of that feature.
    pub index: Grid<u32>,
}

/// The lower envelope of the parabolas `(p − q)² + f[q]` over the `q`
/// where `f` is finite: `out[p]` is its value at `p` and `from[p]` the `q`
/// that gives it (the first such `q` on a tie). Infinite everywhere, with
/// `from` at `usize::MAX`, when no `f` is finite.
struct Envelope {
    /// Centres of the parabolas on the envelope.
    centres: Vec<usize>,
    /// Where each starts to be the lowest.
    starts: Vec<f64>,
}

impl Envelope {
    fn new(length: usize) -> Envelope {
        Envelope {
            centres: Vec::with_capacity(length),
            starts: Vec::with_capacity(length + 1),
        }
    }

    fn run(&mut self, f: &[f64], out: &mut [f64], from: &mut [usize]) {
        self.centres.clear();
        self.starts.clear();
        for (q, &fq) in f.iter().enumerate() {
            if !fq.is_finite() {
                continue;
            }
            let qf = q as f64;
            loop {
                let Some(&v) = self.centres.last() else {
                    self.centres.push(q);
                    self.starts.push(f64::NEG_INFINITY);
                    break;
                };
                let vf = v as f64;
                let s = ((fq + qf * qf) - (f[v] + vf * vf)) / (2.0 * qf - 2.0 * vf);
                if s <= *self.starts.last().unwrap_or(&f64::NEG_INFINITY) {
                    self.centres.pop();
                    self.starts.pop();
                    continue;
                }
                self.centres.push(q);
                self.starts.push(s);
                break;
            }
        }
        if self.centres.is_empty() {
            out.fill(f64::INFINITY);
            from.fill(usize::MAX);
            return;
        }
        let mut k = 0;
        for p in 0..out.len() {
            let pf = p as f64;
            while k + 1 < self.centres.len() && self.starts[k + 1] < pf {
                k += 1;
            }
            let v = self.centres[k];
            let d = pf - v as f64;
            out[p] = d * d + f[v];
            from[p] = v;
        }
    }
}

/// The two-pass transform of a weight per cell (infinite where there is
/// no centre): the lowest `|p − q|² + weight(q)` at every cell `p`, and the
/// index of the `q` that gives it.
fn transform(weight: &Grid<f64>) -> (Grid<f64>, Grid<u32>) {
    let (width, height) = (weight.width, weight.height);
    let longest = width.max(height);
    let mut envelope = Envelope::new(longest);
    let mut f = vec![0.0; longest];
    let mut out = vec![0.0; longest];
    let mut from = vec![0usize; longest];
    // Columns first: the lowest over each column, and the row it is at.
    let mut column = Grid::filled(width, height, f64::INFINITY);
    let mut row_of = Grid::filled(width, height, u32::MAX);
    for x in 0..width {
        for (y, cell) in f[..height].iter_mut().enumerate() {
            *cell = weight.at(x, y);
        }
        envelope.run(&f[..height], &mut out[..height], &mut from[..height]);
        for y in 0..height {
            let at = column.index(x, y);
            column.cells[at] = out[y];
            row_of.cells[at] = u32::try_from(from[y]).unwrap_or(u32::MAX);
        }
    }
    // Then rows, over the columns' lowest values.
    let mut value = Grid::filled(width, height, f64::INFINITY);
    let mut index = Grid::filled(width, height, u32::MAX);
    for y in 0..height {
        for (x, cell) in f[..width].iter_mut().enumerate() {
            *cell = column.at(x, y);
        }
        envelope.run(&f[..width], &mut out[..width], &mut from[..width]);
        for x in 0..width {
            let at = value.index(x, y);
            value.cells[at] = out[x];
            if from[x] != usize::MAX {
                let row = row_of.at(from[x], y) as usize;
                index.cells[at] = (row * width + from[x]) as u32;
            }
        }
    }
    (value, index)
}

/// The nearest cell where `feature` holds, for every cell.
pub(crate) fn nearest(feature: &Grid<bool>) -> Nearest {
    let weight = feature.map(|is| if is { 0.0 } else { f64::INFINITY });
    let (value, index) = transform(&weight);
    Nearest {
        distance_squared: value.map(|v| v as f32),
        index,
    }
}

/// For every cell, the disc it lies deepest in: the centre whose power
/// distance, the squared distance less the disc's squared radius, is
/// least, given the squared radius of the disc centred on each cell
/// (`None` for no disc there); `u32::MAX` where there is no disc. A cell
/// inside one disc only goes to it; between two discs, the boundary is a
/// straight line, nearer the smaller disc ([`crate::rig`]).
pub(crate) fn deepest_disc(radius_squared: &Grid<Option<f32>>) -> Grid<u32> {
    let weight = radius_squared.map(|r| r.map_or(f64::INFINITY, |r| -f64::from(r)));
    transform(&weight).1
}

/// Which cells lie strictly inside some disc, given the squared radius of
/// the disc centred on each cell (`None` for no disc there).
pub(crate) fn covered_by_discs(radius_squared: &Grid<Option<f32>>) -> Grid<bool> {
    let weight = radius_squared.map(|r| r.map_or(f64::INFINITY, |r| -f64::from(r)));
    let (value, _) = transform(&weight);
    value.map(|v| v < 0.0)
}

#[cfg(test)]
#[path = "../tests/unit/distance.rs"]
mod tests;
