//! Means of a layer along lines: the layer read once along a line, one
//! px apart, and the running sums of what was read, and of it times where,
//! give the mean over any stretch of the line, flat or fading, in the same
//! time whatever the stretch's length.
//!
//! The blurs that streak along lines share this: the radial blurs along
//! rays and rings ([`crate::radial`]), the directional blur along parallel
//! lines ([`crate::directional`]). Each lays its lines one px apart across
//! the grid, sorts the pixels by the two lines either side of each, and
//! mixes the two lines' means by how near the pixel lies to each, so what
//! is read between them is read as a bilinear sample is.

use vello_cpu::kurbo::Point;

use crate::blur::Edges;
use crate::pixels::{Pixel, Pixels};

/// Which way the stretch a pixel takes its mean over lies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stretch {
    /// From the pixel back by this much: towards the centre (a zoom) or
    /// clockwise (a spin) when positive, so what is drawn streaks out
    /// from the centre or counterclockwise; the other way when negative.
    Behind(f64),
    /// This much in all, half of it either side of the pixel.
    Across(f64),
}

/// How the pixels of a stretch weigh in its mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fade {
    /// All alike.
    Flat,
    /// From all at the pixel to none at the stretch's far ends, straight.
    Linear,
}

/// Samples of the layer along one line, one px apart, with their running
/// sums.
///
/// Sample `k` stands for the cell from `first + k - 0.5` to
/// `first + k + 0.5` of the line's coordinate, in which the layer is taken
/// as that sample all through: beyond the samples it is transparent. A
/// ring repeats every `period` of its coordinate, its samples lying within
/// one period from where it starts.
#[derive(Debug, Default)]
pub(crate) struct Line {
    /// The coordinate of the first sample.
    first: f64,
    /// The samples.
    samples: Vec<Pixel>,
    /// The sum of the samples before each, and of them all at the end.
    sums: Vec<[f64; 4]>,
    /// The sum of each sample before each times its coordinate, and of
    /// them all at the end.
    moments: Vec<[f64; 4]>,
    /// For a ring, how far along it its samples repeat.
    period: Option<f64>,
}

impl Line {
    /// Fills the line with `count` samples from `first` on, sample `k`
    /// read at `at(first + k)`, and repeating every `period`, if set.
    pub(crate) fn read(
        &mut self,
        first: f64,
        count: usize,
        period: Option<f64>,
        at: impl Fn(f64) -> Pixel,
    ) {
        self.first = first;
        self.period = period;
        self.samples.clear();
        self.samples
            .extend((0..count).map(|k| at(first + k as f64)));
        self.sums.clear();
        self.moments.clear();
        let (mut sum, mut moment) = ([0.0f64; 4], [0.0f64; 4]);
        for (k, sample) in self.samples.iter().enumerate() {
            self.sums.push(sum);
            self.moments.push(moment);
            let u = first + k as f64;
            for c in 0..4 {
                sum[c] += f64::from(sample[c]);
                moment[c] += f64::from(sample[c]) * u;
            }
        }
        self.sums.push(sum);
        self.moments.push(moment);
    }

    /// The integrals of the layer, and of it times the coordinate, from
    /// where the samples start (or where the period holding `u` starts)
    /// to `u`.
    pub(crate) fn integrals(&self, u: f64) -> ([f64; 4], [f64; 4]) {
        let start = self.first - 0.5;
        let Some(period) = self.period else {
            return self.within(u - start);
        };
        // A whole period holds `sum` and `moment` about its own start;
        // period q holds the same, shifted by q periods.
        let q = ((u - start) / period).floor();
        let (local, local_moment) = self.within(u - start - q * period);
        let (sum, moment) = (
            self.sums[self.samples.len()],
            self.moments[self.samples.len()],
        );
        let shift = q * period;
        let mut out = ([0.0; 4], [0.0; 4]);
        for c in 0..4 {
            out.0[c] = q * sum[c] + local[c];
            out.1[c] = q * moment[c]
                + period * sum[c] * q * (q - 1.0) / 2.0
                + local_moment[c]
                + shift * local[c];
        }
        out
    }

    /// The integrals from the start of the samples to `offset` past it.
    pub(crate) fn within(&self, offset: f64) -> ([f64; 4], [f64; 4]) {
        let n = self.samples.len();
        if offset <= 0.0 || n == 0 {
            return ([0.0; 4], [0.0; 4]);
        }
        let k = offset.floor() as usize;
        if k >= n {
            return (self.sums[n], self.moments[n]);
        }
        // Part of cell k, from its start to `offset`.
        let (part, low) = (offset - k as f64, self.first + k as f64 - 0.5);
        let high = low + part;
        let (mut sum, mut moment) = (self.sums[k], self.moments[k]);
        for c in 0..4 {
            let x = f64::from(self.samples[k][c]);
            sum[c] += x * part;
            moment[c] += x * (high * high - low * low) / 2.0;
        }
        (sum, moment)
    }

    /// The layer at `u`, between the two samples either side.
    pub(crate) fn at(&self, u: f64) -> [f64; 4] {
        let n = self.samples.len();
        let mut offset = u - self.first;
        if let Some(period) = self.period {
            offset = (offset + 0.5).rem_euclid(period) - 0.5;
        }
        let k = offset.floor();
        let t = offset - k;
        let get = |k: f64| -> [f64; 4] {
            match k >= 0.0 && (k as usize) < n {
                true => self.samples[k as usize].map(f64::from),
                false => [0.0; 4],
            }
        };
        let (a, b) = (get(k), get(k + 1.0));
        std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t)
    }

    /// The weighted sum of the layer from `near` to `far` and the sum of
    /// the weights: all alike, or falling straight from 1 at `near` to 0
    /// at `far`.
    pub(crate) fn stretch(&self, near: f64, far: f64, fade: Fade) -> ([f64; 4], f64) {
        let length = (far - near).abs();
        let (low, high) = (near.min(far), near.max(far));
        let ((sum_low, moment_low), (sum_high, moment_high)) =
            (self.integrals(low), self.integrals(high));
        let sum: [f64; 4] = std::array::from_fn(|c| sum_high[c] - sum_low[c]);
        match fade {
            Fade::Flat => (sum, length),
            Fade::Linear => {
                // w(u) = (u - far) / (near - far), straight in u.
                let span = near - far;
                let out =
                    std::array::from_fn(|c| (moment_high[c] - moment_low[c] - far * sum[c]) / span);
                (out, length / 2.0)
            }
        }
    }

    /// The mean of the layer over the stretches from `near` to each of
    /// `fars`, by `fade`: the layer at `near` itself when they have no
    /// length.
    pub(crate) fn mean(&self, near: f64, fars: &[f64], fade: Fade) -> [f64; 4] {
        let (mut sum, mut weight) = ([0.0; 4], 0.0);
        for &far in fars {
            if (far - near).abs() < 1e-6 {
                continue;
            }
            let (s, w) = self.stretch(near, far, fade);
            for c in 0..4 {
                sum[c] += s[c];
            }
            weight += w;
        }
        // Below a hundredth of a px the stretch is the point itself.
        if weight < 1e-2 {
            return self.at(near);
        }
        sum.map(|s| s / weight)
    }
}

/// The grid's pixels in the order of their buckets, `keys[i]` for pixel
/// `i`, each below `buckets`: every pixel index, those of bucket 0 first,
/// and where each bucket starts in it.
pub(crate) fn sorted(keys: &[u32], buckets: usize) -> (Vec<u32>, Vec<usize>) {
    let mut starts = vec![0usize; buckets + 1];
    for &k in keys {
        starts[k as usize + 1] += 1;
    }
    for b in 0..buckets {
        starts[b + 1] += starts[b];
    }
    let mut next = starts.clone();
    let mut order = vec![0u32; keys.len()];
    for (i, &k) in keys.iter().enumerate() {
        order[next[k as usize]] = i as u32;
        next[k as usize] += 1;
    }
    (order, starts)
}

/// Two neighbouring lines, `j` and `j + 1`, read as they are needed and
/// read once each while the lines are visited in order.
pub(crate) struct Pair {
    /// Line `j`, and which line it holds.
    this: (Line, Option<usize>),
    /// Line `j + 1`, and which line it holds.
    next: (Line, Option<usize>),
}

impl Pair {
    pub(crate) fn new() -> Pair {
        Pair {
            this: (Line::default(), None),
            next: (Line::default(), None),
        }
    }

    /// Lines `j` and `j + 1`, read by `read` unless already held.
    pub(crate) fn at(&mut self, j: usize, read: impl Fn(&mut Line, usize)) -> (&Line, &Line) {
        if self.next.1 == Some(j) {
            std::mem::swap(&mut self.this, &mut self.next);
        }
        if self.this.1 != Some(j) {
            read(&mut self.this.0, j);
            self.this.1 = Some(j);
        }
        if self.next.1 != Some(j + 1) {
            read(&mut self.next.0, j + 1);
            self.next.1 = Some(j + 1);
        }
        (&self.this.0, &self.next.0)
    }
}

/// `pixels` at the point (`x`, `y`), bilinearly, with nothing or the edge
/// pixels beyond the grid.
pub(crate) fn sample(pixels: &Pixels, edges: Edges, x: f64, y: f64) -> Pixel {
    match edges {
        Edges::Transparent => pixels.sample(x, y),
        Edges::Repeat | Edges::Mirror => pixels.sample_repeating(x, y),
    }
}

/// The centre of pixel `i` of a grid `width` wide.
pub(crate) fn centre_of(i: usize, width: usize) -> Point {
    Point::new((i % width) as f64 + 0.5, (i / width) as f64 + 0.5)
}

/// The far ends of the stretch of a line from `near`, `extent` long in
/// the line's own coordinate.
pub(crate) fn ends(near: f64, stretch: Stretch, extent: f64, fars: &mut Vec<f64>) {
    fars.clear();
    match stretch {
        Stretch::Behind(_) => fars.push(near - extent),
        Stretch::Across(_) => {
            fars.push(near - extent / 2.0);
            fars.push(near + extent / 2.0);
        }
    }
}
