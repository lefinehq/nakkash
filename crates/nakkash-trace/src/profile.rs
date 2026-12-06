//! A line's width along its length, fitted by a stroke's taper ([D124]).
//!
//! A taper draws `W · min(start(s), end(L − s))`: from each end a ramp
//! from a share of the width to the full width, eased, and the full width
//! between, so it rises, holds and falls once. [`fit`] finds the width,
//! the two ramps' lengths (in px), end widths and eases that come closest
//! to the measured widths by least squares, by a search over each
//! parameter in turn with its step halved when no step improves (a
//! pattern search: no gradient, no randomness, the same steps every time).
//! The model is the engine's own ([`nakkash_raster::taper::Taper::share`]),
//! so what is fitted is what is drawn.
//!
//! A profile that dips and rises again in its middle is two lines in one,
//! which a single taper cannot draw: [`valley`] finds the deepest dip, and
//! the line is cut there into pieces that each rise and fall once.
//!
//! [D124]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D124-a-stroke-may-taper-and-wave-as-after-effects-strokes-do.md

use nakkash_raster::taper::{Taper, TaperEnd, TaperUnits};

/// The most rounds of halving the steps.
const HALVINGS: usize = 10;
/// The most improving steps at one step size.
const STEPS_PER_SIZE: usize = 24;
/// The eases tried first at each end.
const EASES: [f64; 9] = [-1.0, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75, 1.0];
/// A ramp narrowing its end by less than this many px is no ramp.
const LEAST_NARROWING: f64 = 0.15;
/// A dip must be at least this many px below both its sides' peaks to
/// cut a line at...
const LEAST_DIP: f64 = 0.4;
/// ...and this share of the lower peak.
const LEAST_DIP_SHARE: f64 = 0.15;

/// A width profile: a stroke's width and its taper, lengths in px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Profile {
    /// The full width, in px.
    pub width: f64,
    /// The taper, its lengths in px.
    pub taper: Taper,
}

impl Profile {
    /// A constant width.
    pub fn constant(width: f64) -> Profile {
        Profile {
            width,
            taper: Taper {
                units: TaperUnits::Px,
                ..Taper::default()
            },
        }
    }

    /// The width `along` a line `length` long, in px.
    pub fn at(&self, along: f64, length: f64) -> f64 {
        self.width * self.taper.share(along, length)
    }

    /// The largest difference from `samples` (`along`, width) on a line
    /// `length` long.
    pub fn worst(&self, samples: &[(f64, f64)], length: f64) -> f64 {
        samples
            .iter()
            .map(|&(s, w)| (self.at(s, length) - w).abs())
            .fold(0.0, f64::max)
    }
}

/// The parameters searched, in order.
#[derive(Debug, Clone, Copy)]
struct Params([f64; 7]);

impl Params {
    fn profile(&self) -> Profile {
        let [width, sl, sw, se, el, ew, ee] = self.0;
        Profile {
            width,
            taper: Taper {
                start: TaperEnd {
                    length: sl,
                    width: sw,
                    ease: se,
                },
                end: TaperEnd {
                    length: el,
                    width: ew,
                    ease: ee,
                },
                units: TaperUnits::Px,
                ..Taper::default()
            },
        }
    }
}

/// The sum of squared differences from `samples`.
fn error(params: &Params, samples: &[(f64, f64)], length: f64) -> f64 {
    let profile = params.profile();
    samples
        .iter()
        .map(|&(s, w)| {
            let d = profile.at(s, length) - w;
            d * d
        })
        .sum()
}

/// Each parameter's range, on a line `length` long.
fn ranges(length: f64, widest: f64) -> [(f64, f64); 7] {
    [
        (0.0, 2.0 * widest),
        (0.0, length),
        (0.0, 1.0),
        (-1.0, 1.0),
        (0.0, length),
        (0.0, 1.0),
        (-1.0, 1.0),
    ]
}

/// The taper closest to `samples`, (`along`, width) pairs in px in order
/// along a line `length` long, by least squares.
pub(crate) fn fit(samples: &[(f64, f64)], length: f64) -> Profile {
    let widest = {
        // The widest but for the few widest: one stray reading does not set it.
        let mut w: Vec<f64> = samples.iter().map(|s| s.1).collect();
        w.sort_by(f64::total_cmp);
        w.get(w.len().saturating_sub(1).min(w.len() * 9 / 10))
            .copied()
            .unwrap_or(0.0)
    };
    if samples.len() < 3 || length <= 0.0 || widest <= 0.0 {
        let mean = samples.iter().map(|s| s.1).sum::<f64>() / samples.len().max(1) as f64;
        return Profile::constant(mean.max(widest * 0.5));
    }
    // A start: the widest, and each ramp to where the width first comes
    // within 5 % of it.
    let first = samples
        .iter()
        .position(|s| s.1 >= 0.95 * widest)
        .expect("the widest is a sample");
    let last = samples
        .iter()
        .rposition(|s| s.1 >= 0.95 * widest)
        .expect("the widest is a sample");
    let mut params = Params([
        widest,
        samples[first].0,
        samples[0].1 / widest,
        0.0,
        length - samples[last].0,
        samples[samples.len() - 1].1 / widest,
        0.0,
    ]);
    // Each end's ease from a few, the rest held.
    for k in [3, 6] {
        let mut best = (error(&params, samples, length), params.0[k]);
        for ease in EASES {
            let mut trial = params;
            trial.0[k] = ease;
            let e = error(&trial, samples, length);
            if e < best.0 {
                best = (e, ease);
            }
        }
        params.0[k] = best.1;
    }
    let range = ranges(length, widest);
    let mut step = [
        0.25 * widest,
        0.25 * length,
        0.25,
        0.5,
        0.25 * length,
        0.25,
        0.5,
    ];
    let mut best = error(&params, samples, length);
    for _ in 0..HALVINGS {
        for _ in 0..STEPS_PER_SIZE {
            let mut improved = false;
            for k in 0..7 {
                for sign in [1.0, -1.0] {
                    let mut trial = params;
                    trial.0[k] = (trial.0[k] + sign * step[k]).clamp(range[k].0, range[k].1);
                    let e = error(&trial, samples, length);
                    if e < best {
                        best = e;
                        params = trial;
                        improved = true;
                    }
                }
            }
            if !improved {
                break;
            }
        }
        for s in &mut step {
            *s *= 0.5;
        }
    }
    tidy(params.profile())
}

/// A ramp that narrows its end by too little to see is no ramp, and one
/// of no length narrows nothing.
fn tidy(mut profile: Profile) -> Profile {
    for end in [&mut profile.taper.start, &mut profile.taper.end] {
        let narrowing = (1.0 - end.width) * profile.width;
        if narrowing < LEAST_NARROWING || end.length < 0.5 {
            *end = TaperEnd::default();
        }
    }
    profile
}

/// The index of the deepest dip in `widths` that is a cut between two
/// lines: a point lower than the highest points on both its sides by
/// [`LEAST_DIP`] px and [`LEAST_DIP_SHARE`] of the lower of them, with at
/// least `margin` samples on each side. `None` when there is none.
pub(crate) fn valley(widths: &[f64], margin: usize) -> Option<usize> {
    let n = widths.len();
    if n < 2 * margin + 1 {
        return None;
    }
    let mut left = vec![0.0f64; n];
    let mut right = vec![0.0f64; n];
    for i in 0..n {
        left[i] = if i == 0 {
            widths[0]
        } else {
            left[i - 1].max(widths[i])
        };
    }
    for i in (0..n).rev() {
        right[i] = if i + 1 == n {
            widths[i]
        } else {
            right[i + 1].max(widths[i])
        };
    }
    let mut best: Option<(f64, usize)> = None;
    for i in margin..n - margin {
        let peak = left[i].min(right[i]);
        let dip = peak - widths[i];
        let local = widths[i] <= widths[i - 1] && widths[i] <= widths[i + 1];
        if local
            && dip >= LEAST_DIP
            && dip >= LEAST_DIP_SHARE * peak
            && best.is_none_or(|(d, _)| dip > d)
        {
            best = Some((dip, i));
        }
    }
    best.map(|(_, i)| i)
}

#[cfg(test)]
#[path = "../tests/unit/profile.rs"]
mod tests;
