//! Optical kerning: the space between two characters set from their shapes
//! instead of the font's kerning pairs ([D176], [D216], [D525]).
//!
//! Each glyph is read as two profiles, the white space between its advance
//! box and its ink on the left and on the right, in [`BANDS`] horizontal
//! bands from the baseline to the face's capital height, together with its
//! highest inked band. The gap of a pair in one band is the first glyph's
//! right space plus the second's left space, capped at [`CAP`]. Only bands
//! where both glyphs have ink contribute; the pair's optical gap is the
//! shifted Log-Sum-Exp soft minimum ([`SOFTNESS`]) over those overlapping
//! bands, so tight horizontal encroachments dominate without ignoring near
//! neighbors. The pair then moves part of the way ([`PULL`]) from that gap
//! toward a target interpolated between [`LOWER_SHARE`] of the face's `oo`
//! gap and [`UPPER_SHARE`] of its `OO` gap: uppercase characters (and tall
//! numerals) take the upper tier, lowercase x-height glyphs take the lower
//! tier, lowercase ascenders blend at [`ASCENDER_BLEND`], and punctuation
//! inherits its partner's tier (falling back to height interpolation when
//! neither character has a tier, or whichever reference exists / [`TARGET`]).
//! Below [`DISPLAY_SIZE`] px, the target receives a small clearance lift
//! proportional to `1 / size`.
//!
//! A glyph that draws no ink, such as a space, has no profile and keeps the
//! font's own advance; one with neither ink nor advance or absent from the
//! face is also left unkerned. The constants were fitted to the line widths
//! and per-pair adjustments that projects store for optically kerned text
//! (`docs/design/aep-evidence.md`, `OK1`).
//!
//! [D176]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D176-optical-kerning-from-glyph-profiles.md
//! [D216]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D216-optical-kerning-soft-minimum-and-text-layout-refinements.md
//! [D525]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D525-optical-kerning-overhang-cap-case-targets-and-small-size-lift.md

use std::collections::HashMap;

use skrifa::instance::Size;
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider;
use skrifa::{FontRef, GlyphId, MetadataProvider};

use crate::font::Face;

/// How many bands a glyph's profiles are measured in.
const BANDS: usize = 32;

/// The largest gap one band counts, in ems: deeper space, as inside a `C`,
/// reads no wider, while open overhangs like `AT` and `LY` remain unclipped.
const CAP: f64 = 0.4;

/// Soft-minimum temperature for band aggregation, in ems.
const SOFTNESS: f64 = 0.025;

/// The optical gap a pair is moved toward when the face has neither `o` nor
/// `O`, in ems.
const TARGET: f64 = 0.12;

/// How far a pair moves from its optical gap toward its target.
const PULL: f64 = 0.5;

/// The share of the face's `oo` gap used as the lower-case target.
const LOWER_SHARE: f64 = 0.88;

/// The share of the face's `OO` gap used as the capital target.
const UPPER_SHARE: f64 = 0.94;

/// Target tier assigned to lowercase characters with ascenders above the
/// midpoint between `o` and `O` heights.
const ASCENDER_BLEND: f64 = 0.35;

/// Display font size in pixels at and above which no small-size lift applies.
const DISPLAY_SIZE: f64 = 72.0;

/// Lower clamp for the small-size optical clearance lift, in pixels.
const MIN_OPTICAL_SIZE: f64 = 6.0;

/// Optical clearance lift coefficient in pixels relative to [`DISPLAY_SIZE`].
const SMALL_SIZE_LIFT: f64 = 1.0;

/// How many straight pieces a curve is measured as.
const CURVE_PIECES: u16 = 8;

/// The capital height assumed when a face states none, in ems.
const CAP_HEIGHT: f64 = 0.7;

/// A glyph's white space on each side, in ems, per band from the baseline
/// up, with its highest inked band as a fraction of capital height.
#[derive(Debug, Clone)]
struct Profile {
    left: [Option<f64>; BANDS],
    right: [Option<f64>; BANDS],
    top: f64,
}

/// Optical target gaps for a face at lower-case and capital heights, in ems.
#[derive(Debug, Clone, Copy, Default)]
struct FaceTargets {
    lower: Option<(f64, f64)>,
    upper: Option<(f64, f64)>,
}

impl FaceTargets {
    /// Target gap interpolated between the face's `oo` and `OO` targets by
    /// character tier (with punctuation inheriting its partner's tier and
    /// small text gaining a clearance lift below [`DISPLAY_SIZE`] px),
    /// falling back to height interpolation or [`TARGET`].
    fn for_pair(self, first: char, a: &Profile, second: char, b: &Profile, size: f64) -> f64 {
        let base = match (self.lower, self.upper) {
            (Some((lo_h, lo_t)), Some((hi_h, hi_t))) => {
                let t = match (
                    char_tier(first, a, lo_h, hi_h),
                    char_tier(second, b, lo_h, hi_h),
                ) {
                    (Some(t1), Some(t2)) => 0.5 * (t1 + t2),
                    (Some(t1), None) => t1,
                    (None, Some(t2)) => t2,
                    (None, None) => {
                        let span = hi_h - lo_h;
                        if span.abs() <= 1e-6 {
                            0.5
                        } else {
                            ((0.5 * (a.top + b.top) - lo_h) / span).clamp(0.0, 1.0)
                        }
                    }
                };
                lo_t + t * (hi_t - lo_t)
            }
            (Some((_, t)), None) | (None, Some((_, t))) => t,
            (None, None) => TARGET,
        };
        base + small_size_lift(size)
    }
}

/// Maps a character to its interpolation tier in `[0, 1]` between lower-case
/// (`oo`) and capital (`OO`) rhythm, or `None` for uncased punctuation/symbols
/// so they inherit their neighbour's tier.
fn char_tier(c: char, profile: &Profile, lo_h: f64, hi_h: f64) -> Option<f64> {
    let mid = 0.5 * (lo_h + hi_h);
    if c.is_uppercase() {
        Some(1.0)
    } else if c.is_lowercase() {
        Some(if profile.top > mid {
            ASCENDER_BLEND
        } else {
            0.0
        })
    } else if c.is_numeric() {
        Some(if profile.top > mid { 1.0 } else { 0.0 })
    } else if c.is_alphabetic() {
        let span = hi_h - lo_h;
        Some(if span.abs() <= 1e-6 {
            0.5
        } else {
            ((profile.top - lo_h) / span).clamp(0.0, 1.0)
        })
    } else {
        None
    }
}

/// Extra optical target clearance, in ems, for text set smaller than
/// [`DISPLAY_SIZE`] px.
fn small_size_lift(size: f64) -> f64 {
    if size >= DISPLAY_SIZE || !size.is_finite() {
        0.0
    } else {
        (SMALL_SIZE_LIFT / size.max(MIN_OPTICAL_SIZE) - SMALL_SIZE_LIFT / DISPLAY_SIZE).max(0.0)
    }
}

/// The profiles of the glyphs measured so far, per face and character.
#[derive(Debug, Default)]
pub(crate) struct Profiles {
    glyphs: HashMap<(usize, char), Option<Profile>>,
    /// The height-matched optical target gaps per face, in ems.
    targets: HashMap<usize, FaceTargets>,
}

impl Profiles {
    /// How much the space between `first` and `second`, both in face `index`
    /// of `face` at font size `size` px, changes, in ems: negative to set them
    /// closer; 0 when either has no ink, overlaps in no inked band, or is not
    /// in the face.
    pub(crate) fn kern(
        &mut self,
        index: usize,
        face: &Face,
        first: char,
        second: char,
        size: f64,
    ) -> f64 {
        let targets = self.targets(index, face);
        match (
            self.profile(index, face, first),
            self.profile(index, face, second),
        ) {
            (Some(a), Some(b)) => {
                let target = targets.for_pair(first, &a, second, &b, size);
                pair(&a, &b).map_or(0.0, |gap| PULL * (target - gap))
            }
            _ => 0.0,
        }
    }

    /// The lower-case and capital target gaps of face `index`, measured once.
    fn targets(&mut self, index: usize, face: &Face) -> FaceTargets {
        if let Some(&targets) = self.targets.get(&index) {
            return targets;
        }
        let mut sample = |c, share| {
            let p = self.profile(index, face, c)?;
            let gap = pair(&p, &p)?;
            Some((p.top, share * gap))
        };
        let targets = FaceTargets {
            lower: sample('o', LOWER_SHARE),
            upper: sample('O', UPPER_SHARE),
        };
        self.targets.insert(index, targets);
        targets
    }

    /// The profile of `c` in face `index`, measured once.
    fn profile(&mut self, index: usize, face: &Face, c: char) -> Option<Profile> {
        self.glyphs
            .entry((index, c))
            .or_insert_with(|| measure(face, c))
            .clone()
    }
}

/// The optical gap between `a` and `b`, in ems: the shifted Log-Sum-Exp soft
/// minimum over bands where both glyphs have ink; `None` when no band has ink
/// on both sides.
fn pair(a: &Profile, b: &Profile) -> Option<f64> {
    let mut gaps = [0.0_f64; BANDS];
    let mut count = 0usize;
    let mut min_gap = f64::INFINITY;
    for band in 0..BANDS {
        let (Some(right), Some(left)) = (a.right[band], b.left[band]) else {
            continue;
        };
        let gap = (right + left).min(CAP);
        gaps[count] = gap;
        count += 1;
        min_gap = min_gap.min(gap);
    }
    if count == 0 {
        return None;
    }
    let sum: f64 = gaps[..count]
        .iter()
        .map(|&gap| ((min_gap - gap) / SOFTNESS).exp())
        .sum();
    Some(min_gap - SOFTNESS * (sum / count as f64).ln())
}

/// The profile of `c` in `face`; `None` when the face does not have it or
/// it draws nothing between the baseline and the capital height.
fn measure(face: &Face, c: char) -> Option<Profile> {
    let font = FontRef::from_index(face.data.data.data(), face.data.index).ok()?;
    let location = font.axes().location(face.variations.iter().copied());
    let id: GlyphId = font.charmap().map(c)?;
    let em = f64::from(font.head().ok()?.units_per_em());
    let advance = font
        .glyph_metrics(Size::unscaled(), &location)
        .advance_width(id)
        .map(f64::from)?;
    let cap = font
        .os2()
        .ok()
        .and_then(|o| o.s_cap_height())
        .filter(|&h| h > 0)
        .map_or(CAP_HEIGHT * em, f64::from);
    let mut pen = Pieces::default();
    let glyph = font.outline_glyphs().get(id)?;
    glyph
        .draw(
            DrawSettings::unhinted(Size::unscaled(), &location),
            &mut pen,
        )
        .ok()?;
    let mut profile = Profile {
        left: [None; BANDS],
        right: [None; BANDS],
        top: 0.0,
    };
    let mut highest = 0usize;
    for band in 0..BANDS {
        let y = cap * (band as f64 + 0.5) / BANDS as f64;
        let crossings = pen
            .pieces
            .iter()
            .filter(|&&((_, y0), (_, y1))| (y0 <= y && y < y1) || (y1 <= y && y < y0))
            .map(|&((x0, y0), (x1, y1))| x0 + (y - y0) * (x1 - x0) / (y1 - y0));
        let (min, max) = crossings.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
            (lo.min(x), hi.max(x))
        });
        if min <= max {
            profile.left[band] = Some(min / em);
            profile.right[band] = Some((advance - max) / em);
            highest = band + 1;
        }
    }
    if highest == 0 {
        // Non-inked glyphs such as spaces keep their font advance.
        return None;
    }
    profile.top = highest as f64 / BANDS as f64;
    Some(profile)
}

/// A pen that keeps an outline as straight pieces, curves flattened.
#[derive(Default)]
struct Pieces {
    pieces: Vec<((f64, f64), (f64, f64))>,
    at: (f64, f64),
    start: (f64, f64),
}

impl Pieces {
    fn to(&mut self, to: (f64, f64)) {
        self.pieces.push((self.at, to));
        self.at = to;
    }

    fn curve(&mut self, point: impl Fn(f64) -> (f64, f64)) {
        for i in 1..=CURVE_PIECES {
            self.to(point(f64::from(i) / f64::from(CURVE_PIECES)));
        }
    }
}

impl OutlinePen for Pieces {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = (f64::from(x), f64::from(y));
        self.start = self.at;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.to((f64::from(x), f64::from(y)));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let (p0, p1, p2) = (
            self.at,
            (f64::from(cx0), f64::from(cy0)),
            (f64::from(x), f64::from(y)),
        );
        self.curve(|t| {
            let u = 1.0 - t;
            (
                u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0,
                u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1,
            )
        });
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let p0 = self.at;
        let (p1, p2, p3) = (
            (f64::from(cx0), f64::from(cy0)),
            (f64::from(cx1), f64::from(cy1)),
            (f64::from(x), f64::from(y)),
        );
        self.curve(|t| {
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            (
                a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
                a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
            )
        });
    }

    fn close(&mut self) {
        if self.at != self.start {
            self.to(self.start);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/optical.rs"]
mod tests;
