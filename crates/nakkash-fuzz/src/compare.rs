//! How far one frame is from another, seen through a [`View`]: the same
//! pixels, the same pixels moved, or a frame twice the size averaged over
//! 2 × 2 blocks ([D103]). A relation's rule reads the [`Distance`].
//!
//! [D103]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D103-bugs-are-shrunk-to-minimal-scenes-by-delta-debugging-and.md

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
    measure(ours, theirs, view, level, false)
}

/// As [`distance`], comparing premultiplied RGB alongside alpha (`[r·a/255,
/// g·a/255, b·a/255, a]`): identical to [`distance`] for opaque (`a = 255`)
/// and fully transparent (`a = 0`) pixels, while preventing `r / a`
/// unpremultiplication on faint pixels (`0 < a < 255`) from amplifying a
/// half-level 8-bit premultiplied rounding difference by `255 / a` ([D364]).
///
/// [D364]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D364-quality-compares-premultiplied-channels-and-skips-alpha-cuts.md
pub fn distance_premultiplied(ours: &Image, theirs: &Image, view: View, level: u8) -> Distance {
    measure(ours, theirs, view, level, true)
}

fn measure(ours: &Image, theirs: &Image, view: View, level: u8, premultiplied: bool) -> Distance {
    let Some(pairs) = pairs(ours, theirs, view, premultiplied) else {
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

/// One straight RGBA8 pixel premultiplied by its alpha, rounded to nearest.
#[inline]
fn premul([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    let scale = |c: u8| ((u16::from(c) * u16::from(a) + 127) / 255) as u8;
    [scale(r), scale(g), scale(b), a]
}

/// The channel pairs `view` compares, or none when the sizes do not line
/// up.
fn pairs<'a>(
    ours: &'a Image,
    theirs: &'a Image,
    view: View,
    premultiplied: bool,
) -> Option<Box<dyn Iterator<Item = (u8, u8)> + 'a>> {
    let (w, h) = (ours.width(), ours.height());
    let px = move |p: [u8; 4]| if premultiplied { premul(p) } else { p };
    match view {
        View::Same => {
            let fits = theirs.width() == w && theirs.height() == h;
            fits.then(move || -> Box<dyn Iterator<Item = (u8, u8)>> {
                if !premultiplied {
                    return Box::new(
                        ours.pixels()
                            .iter()
                            .copied()
                            .zip(theirs.pixels().iter().copied()),
                    );
                }
                Box::new(
                    ours.pixels()
                        .chunks_exact(4)
                        .zip(theirs.pixels().chunks_exact(4))
                        .flat_map(|(a, b)| {
                            let a = premul([a[0], a[1], a[2], a[3]]);
                            let b = premul([b[0], b[1], b[2], b[3]]);
                            a.into_iter().zip(b)
                        }),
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
                            Some((px(ours.pixel(x, y)?), px(theirs.pixel(tx, ty)?)))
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
                        let ours = px(ours.pixel(x, y).unwrap_or_default());
                        let block = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| {
                            px(theirs.pixel(2 * x + i, 2 * y + j).unwrap_or_default())
                        });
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
