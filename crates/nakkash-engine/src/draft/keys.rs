//! Sampled motion as few keys: straight spans, and spans eased by one
//! cubic bézier, whose handles a draft stores as they are found here.
//!
//! A layer's motion on the canvas is its own tracks, its parents', springs
//! and paths together, so no single track holds it. It is sampled at every
//! frame, and [`fit`] finds the fewest spans that pass every sample within
//! a tolerance, trying to end them where the scene has keys.

/// A handle of a key: how far it reaches from the key, in frames, and how
/// much value it adds there. Both 0 on a straight span.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Handle {
    /// Frames from the key, negative before it.
    pub(crate) frames: f64,
    /// Value from the key's.
    pub(crate) value: f64,
}

impl Handle {
    /// Whether the span on its side is straight.
    pub(crate) fn is_straight(self) -> bool {
        self == Handle::default()
    }
}

/// One channel of a key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Point {
    /// The value at the key.
    pub(crate) value: f64,
    /// The handle towards the key before it.
    pub(crate) into: Handle,
    /// The handle towards the key after it.
    pub(crate) out: Handle,
}

/// A key: every channel at one frame.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Key {
    /// The frame, counted from the first sample.
    pub(crate) frame: usize,
    /// One point per channel.
    pub(crate) points: Vec<Point>,
}

/// A channel to fit: one value a frame, and how far a fitted value may lie
/// from it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Channel {
    /// The samples, one a frame.
    pub(crate) values: Vec<f64>,
    /// The largest error allowed at any sample.
    pub(crate) tolerance: f64,
}

/// The two handles of a span: leaving its first key, arriving at its last.
type Span = (Handle, Handle);

/// The keys `channels`, all as long, move by, or none when no channel
/// moves by more than its tolerance. The channels share the frames of
/// their keys. Spans end at `hints`, frames the scene has keys at, before
/// they are cut anywhere else.
pub(crate) fn fit(channels: &[Channel], hints: &[usize]) -> Vec<Key> {
    let frames = channels.iter().map(|c| c.values.len()).min().unwrap_or(0);
    if frames < 2 || channels.iter().all(Channel::rests) {
        return Vec::new();
    }
    let last = frames - 1;
    let mut spans = Vec::new();
    match spans_of(channels, 0, last) {
        Some(span) => spans.push((0, last, span)),
        None => {
            let mut cuts: Vec<usize> = hints.iter().copied().filter(|&h| h < last).collect();
            cuts.extend([0, last]);
            cuts.sort_unstable();
            cuts.dedup();
            for pair in cuts.windows(2) {
                cut(channels, pair[0], pair[1], &mut spans);
            }
            merge(channels, &mut spans);
        }
    }
    keys_of(channels, &spans)
}

/// Fits the frames from `from` to `to` in two spans that meet where they
/// move fastest, if those fit: what starts and ends slowly turns there.
/// Else cuts where a straight line is furthest off until each piece fits.
fn cut(channels: &[Channel], from: usize, to: usize, spans: &mut Vec<(usize, usize, Vec<Span>)>) {
    if let Some(span) = spans_of(channels, from, to) {
        spans.push((from, to, span));
        return;
    }
    let step = |f: usize| {
        channels
            .iter()
            .map(|c| (c.values[f + 1] - c.values[f]).abs() / c.tolerance)
            .sum::<f64>()
    };
    let fastest = (from..to)
        .max_by(|&a, &b| step(a).total_cmp(&step(b)))
        .expect("a span has frames");
    for at in [fastest, fastest + 1] {
        if at > from
            && at < to
            && let Some(first) = spans_of(channels, from, at)
            && let Some(second) = spans_of(channels, at, to)
        {
            spans.extend([(from, at, first), (at, to, second)]);
            return;
        }
    }
    let worst = (from + 1..to)
        .max_by(|&a, &b| off(channels, from, to, a).total_cmp(&off(channels, from, to, b)))
        .expect("two neighbouring frames always fit");
    cut(channels, from, worst, spans);
    cut(channels, worst, to, spans);
}

/// How far a straight line from `from` to `to` is from the sample at
/// `frame`, in tolerances, on the channel where it is furthest.
fn off(channels: &[Channel], from: usize, to: usize, frame: usize) -> f64 {
    channels
        .iter()
        .map(|c| (c.straight(from, to, frame) - c.values[frame]).abs() / c.tolerance)
        .fold(0.0, f64::max)
}

/// Joins neighbouring spans that one span fits, until none do.
fn merge(channels: &[Channel], spans: &mut Vec<(usize, usize, Vec<Span>)>) {
    let mut i = 0;
    while i + 1 < spans.len() {
        match spans_of(channels, spans[i].0, spans[i + 1].1) {
            Some(joined) => {
                spans[i] = (spans[i].0, spans[i + 1].1, joined);
                spans.remove(i + 1);
                i = i.saturating_sub(1);
            }
            None => i += 1,
        }
    }
}

/// The spans' ends as keys, each with the handles on its two sides.
fn keys_of(channels: &[Channel], spans: &[(usize, usize, Vec<Span>)]) -> Vec<Key> {
    let frames = spans.iter().map(|s| s.0).chain(spans.last().map(|s| s.1));
    frames
        .enumerate()
        .map(|(i, frame)| Key {
            frame,
            points: (0..channels.len())
                .map(|c| Point {
                    value: channels[c].values[frame],
                    into: i
                        .checked_sub(1)
                        .map_or(Handle::default(), |b| spans[b].2[c].1),
                    out: spans.get(i).map_or(Handle::default(), |s| s.2[c].0),
                })
                .collect(),
        })
        .collect()
}

/// The handles that take every channel from `from` to `to` in one span, if
/// some do.
fn spans_of(channels: &[Channel], from: usize, to: usize) -> Option<Vec<Span>> {
    channels.iter().map(|c| c.span(from, to)).collect()
}

/// The fewest frames a curved span is tried over: over fewer, its four
/// numbers would pass any samples and say nothing.
const CURVED: usize = 5;

/// The most samples the search for handles looks at; the span found is
/// held against every one.
const LOOKED_AT: usize = 24;

/// Where the search for the handles' reaches starts, as shares of the span.
const REACHES: [f64; 7] = [0.02, 0.16, 0.33, 0.5, 0.67, 0.84, 1.0];

impl Channel {
    /// Whether no sample is further from the first than the tolerance.
    fn rests(&self) -> bool {
        let first = self.values.first().copied().unwrap_or_default();
        self.values
            .iter()
            .all(|v| (v - first).abs() <= self.tolerance)
    }

    /// The straight line from `from` to `to` at `frame`.
    fn straight(&self, from: usize, to: usize, frame: usize) -> f64 {
        let share = (frame - from) as f64 / (to - from) as f64;
        self.values[from] + (self.values[to] - self.values[from]) * share
    }

    /// The handles of one span from `from` to `to` that passes every sample
    /// within the tolerance: none for a straight one, else the best cubic
    /// bézier's, or `None` when neither passes.
    fn span(&self, from: usize, to: usize) -> Option<Span> {
        let passes = |at: &dyn Fn(usize) -> f64| {
            (from + 1..to).all(|f| (at(f) - self.values[f]).abs() <= self.tolerance)
        };
        if passes(&|frame| self.straight(from, to, frame)) {
            return Some(Span::default());
        }
        if to - from < CURVED {
            return None;
        }
        let curve = self.curve(from, to);
        let length = (to - from) as f64;
        passes(&|frame| curve.at((frame - from) as f64 / length)).then_some({
            (
                Handle {
                    frames: curve.reach.0 * length,
                    value: curve.rise.0 - curve.ends.0,
                },
                Handle {
                    frames: (curve.reach.1 - 1.0) * length,
                    value: curve.rise.1 - curve.ends.1,
                },
            )
        })
    }

    /// The cubic bézier through the samples at `from` and `to` that lies
    /// closest to those between. For given reaches the best rises are a
    /// linear least-squares fit, so only the two reaches are searched: from
    /// a grid, then in halving steps.
    fn curve(&self, from: usize, to: usize) -> Cubic {
        let length = to - from;
        let looked_at = LOOKED_AT.min(length - 1);
        let samples: Vec<(f64, f64)> = (1..=looked_at)
            .map(|i| {
                let frame = from + (i * length / (looked_at + 1)).max(1);
                ((frame - from) as f64 / length as f64, self.values[frame])
            })
            .collect();
        let ends = (self.values[from], self.values[to]);
        let mut best = (f64::INFINITY, Cubic::through(ends, (0.33, 0.67), &samples));
        let look = |reach: (f64, f64), best: &mut (f64, Cubic)| {
            let cubic = Cubic::through(ends, reach, &samples);
            let error: f64 = samples
                .iter()
                .map(|&(p, v)| (cubic.at(p) - v).powi(2))
                .sum();
            let better = error < best.0;
            if better {
                *best = (error, cubic);
            }
            better
        };
        for x1 in REACHES {
            for x2 in REACHES {
                look((x1, 1.0 - x2), &mut best);
            }
        }
        let mut step = 0.08;
        while step > 2e-4 {
            let (x1, x2) = best.1.reach;
            let around = [(step, 0.0), (-step, 0.0), (0.0, step), (0.0, -step)];
            let diagonal = [(step, step), (-step, -step), (step, -step), (-step, step)];
            let mut moved = false;
            for (dx, dy) in around.into_iter().chain(diagonal) {
                let reach = ((x1 + dx).clamp(0.0, 1.0), (x2 + dy).clamp(0.0, 1.0));
                moved |= look(reach, &mut best);
            }
            if !moved {
                step /= 2.0;
            }
        }
        best.1
    }
}

/// A cubic bézier over a span of time from 0 to 1.
#[derive(Debug, Clone, Copy)]
struct Cubic {
    /// The values at its ends.
    ends: (f64, f64),
    /// The times of its two inner points.
    reach: (f64, f64),
    /// Their values.
    rise: (f64, f64),
}

impl Cubic {
    /// The curve between `ends` with its inner points at the times `reach`
    /// whose values lie closest to `samples`, by least squares.
    fn through(ends: (f64, f64), reach: (f64, f64), samples: &[(f64, f64)]) -> Cubic {
        let (mut aa, mut ab, mut bb, mut ay, mut by) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for &(p, value) in samples {
            let t = solve(reach, p);
            let u = 1.0 - t;
            let (a, b) = (3.0 * u * u * t, 3.0 * u * t * t);
            let rest = value - u * u * u * ends.0 - t * t * t * ends.1;
            aa += a * a;
            ab += a * b;
            bb += b * b;
            ay += a * rest;
            by += b * rest;
        }
        let determinant = aa * bb - ab * ab;
        let rise = match determinant.abs() > 1e-12 {
            true => (
                (ay * bb - by * ab) / determinant,
                (by * aa - ay * ab) / determinant,
            ),
            false => ends,
        };
        Cubic { ends, reach, rise }
    }

    /// The value at `p` of the span's time.
    fn at(&self, p: f64) -> f64 {
        let t = solve(self.reach, p);
        let u = 1.0 - t;
        u * u * u * self.ends.0
            + 3.0 * u * u * t * self.rise.0
            + 3.0 * u * t * t * self.rise.1
            + t * t * t * self.ends.1
    }
}

/// The parameter at which a cubic whose inner points stand at the times
/// `reach`, each from 0 to 1, comes to the time `p`.
fn solve(reach: (f64, f64), p: f64) -> f64 {
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    // Time never runs backwards, so halving finds it, to about 1e-9.
    for _ in 0..30 {
        let t = (low + high) / 2.0;
        let u = 1.0 - t;
        let time = 3.0 * u * u * t * reach.0 + 3.0 * u * t * t * reach.1 + t * t * t;
        match time < p {
            true => low = t,
            false => high = t,
        }
    }
    (low + high) / 2.0
}

#[cfg(test)]
#[path = "../../tests/unit/draft/keys.rs"]
mod tests;
