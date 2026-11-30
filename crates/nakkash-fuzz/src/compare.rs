//! How far one frame is from another, seen through a [`View`]: the same
//! pixels, the same pixels moved, or a frame twice the size averaged over
//! 2 × 2 blocks ([D103]). A relation's rule reads the [`Distance`].
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and-found-by-scenes-generated-from-the-formats-tables-and-judged-by-metamorphic-relations

use nakkash_engine::Image;
use serde::{Deserialize, Serialize};

/// How the other frame's pixels line up with ours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum View {
    /// Pixel for pixel.
    Same,
    /// Ours at `(x, y)` is theirs at `(x + dx, y + dy)`; a band `margin` px
    /// wide inside each edge of ours is not compared, as what moves in from
    /// past the canvas differs.
    Shift {
        /// Across, in px.
        dx: i32,
        /// Down, in px.
        dy: i32,
        /// The band left out, in px.
        margin: u32,
    },
    /// Theirs is twice our size, and each of our pixels is the mean of its
    /// 2 × 2 block, rounded.
    Half,
}

/// The distance between two frames over the channels compared.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Distance {
    /// The largest channel difference, in 8-bit levels.
    pub largest: u8,
    /// The mean channel difference.
    pub mean: f64,
    /// The share of channels that differ by more than the level asked.
    pub past: f64,
    /// How many channels were compared.
    pub channels: usize,
}

impl Distance {
    /// The farther of two distances, channel counts added: what a rule
    /// reads over several frames.
    pub fn worst(self, other: Distance) -> Distance {
        let channels = self.channels + other.channels;
        let weigh = |a: f64, b: f64| match channels {
            0 => 0.0,
            n => (a * self.channels as f64 + b * other.channels as f64) / n as f64,
        };
        Distance {
            largest: self.largest.max(other.largest),
            mean: weigh(self.mean, other.mean),
            past: weigh(self.past, other.past),
            channels,
        }
    }
}

impl Distance {
    /// Each measure the larger of two cases': the farthest any case came,
    /// as a tolerance is set from.
    pub fn worst_of(self, other: Distance) -> Distance {
        Distance {
            largest: self.largest.max(other.largest),
            mean: self.mean.max(other.mean),
            past: self.past.max(other.past),
            channels: self.channels.max(other.channels),
        }
    }
}

/// How far `theirs` is from `ours` through `view`, counting channels past
/// `level`. Frames whose sizes do not line up through the view are as far
/// as they can be.
pub fn distance(ours: &Image, theirs: &Image, view: View, level: u8) -> Distance {
    let Some(pairs) = pairs(ours, theirs, view) else {
        return Distance {
            largest: 255,
            mean: 255.0,
            past: 1.0,
            channels: 0,
        };
    };
    let (mut sum, mut largest, mut past, mut channels) = (0_u64, 0_u8, 0_usize, 0_usize);
    for (a, b) in pairs {
        let d = a.abs_diff(b);
        sum += u64::from(d);
        largest = largest.max(d);
        past += usize::from(d > level);
        channels += 1;
    }
    match channels {
        0 => Distance::default(),
        n => Distance {
            largest,
            mean: sum as f64 / n as f64,
            past: past as f64 / n as f64,
            channels: n,
        },
    }
}

/// The channel pairs `view` compares, or none when the sizes do not line
/// up.
fn pairs<'a>(
    ours: &'a Image,
    theirs: &'a Image,
    view: View,
) -> Option<Box<dyn Iterator<Item = (u8, u8)> + 'a>> {
    let (w, h) = (ours.width(), ours.height());
    match view {
        View::Same => {
            let fits = theirs.width() == w && theirs.height() == h;
            fits.then(|| -> Box<dyn Iterator<Item = (u8, u8)>> {
                Box::new(
                    ours.pixels()
                        .iter()
                        .copied()
                        .zip(theirs.pixels().iter().copied()),
                )
            })
        }
        View::Shift { dx, dy, margin } => {
            let fits = theirs.width() == w && theirs.height() == h;
            let (x0, y0) = (margin, margin);
            let (x1, y1) = (w.saturating_sub(margin), h.saturating_sub(margin));
            fits.then(move || -> Box<dyn Iterator<Item = (u8, u8)>> {
                Box::new((y0..y1).flat_map(move |y| {
                    (x0..x1)
                        .filter_map(move |x| {
                            let (tx, ty) = (x.checked_add_signed(dx)?, y.checked_add_signed(dy)?);
                            Some((ours.pixel(x, y)?, theirs.pixel(tx, ty)?))
                        })
                        .flat_map(|(a, b)| a.into_iter().zip(b))
                }))
            })
        }
        View::Half => {
            let fits = theirs.width() == 2 * w && theirs.height() == 2 * h;
            fits.then(move || -> Box<dyn Iterator<Item = (u8, u8)>> {
                Box::new((0..h).flat_map(move |y| {
                    (0..w).flat_map(move |x| {
                        let ours = ours.pixel(x, y).unwrap_or_default();
                        let block = [(0, 0), (1, 0), (0, 1), (1, 1)]
                            .map(|(i, j)| theirs.pixel(2 * x + i, 2 * y + j).unwrap_or_default());
                        (0..4).map(move |c| {
                            let sum: u32 = block.iter().map(|p| u32::from(p[c])).sum();
                            (ours[c], u8::try_from((sum + 2) / 4).unwrap_or(u8::MAX))
                        })
                    })
                }))
            })
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/compare.rs"]
mod tests;
