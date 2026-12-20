//! Optical kerning: the space between two characters set from their shapes
//! instead of the font's kerning pairs ([D176], [D216]).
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
//! toward a share ([`OO_SHARE`]) of the face's own optical gap between `oo`
//! and `OO`, linearly interpolated by the pair's mean inked height; a face
//! without either uses whichever reference it has or [`TARGET`].
//!
//! A glyph that draws no ink, such as a space, has no profile and keeps the
//! font's own advance; one with neither ink nor advance or absent from the
//! face is also left unkerned. The constants were fitted to the line widths
//! that projects store for optically kerned text
//! (`docs/design/aep-evidence.md`, `OK1`).
//!
//! [D176]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D176-optical-kerning-from-glyph-profiles.md
//! [D216]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D216-optical-kerning-soft-minimum-and-text-layout-refinements.md

use std::collections::HashMap;

use skrifa::instance::Size;
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider;
use skrifa::{FontRef, GlyphId, MetadataProvider};

use crate::font::Face;

/// How many bands a glyph's profiles are measured in.
const BANDS: usize = 32;

/// The largest gap one band counts, in ems: deeper space, as inside a `C`,
/// reads no wider.
const CAP: f64 = 0.2;

/// Soft-minimum temperature for band aggregation, in ems.
const SOFTNESS: f64 = 0.03;

/// The optical gap a pair is moved toward when the face has neither `o` nor
/// `O`, in ems.
const TARGET: f64 = 0.12;

/// How far a pair moves from its optical gap toward its target.
const PULL: f64 = 0.5;

/// The share of the face's `oo` / `OO` gap a pair is moved toward.
const OO_SHARE: f64 = 0.9;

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
    /// Target gap interpolated by the pair's mean inked height between `oo`
    /// and `OO`, falling back to whichever reference exists or [`TARGET`].
    fn for_pair(self, a: &Profile, b: &Profile) -> f64 {
        let height = 0.5 * (a.top + b.top);
        match (self.lower, self.upper) {
            (Some((lo_h, lo_t)), Some((hi_h, hi_t))) => {
                let span = hi_h - lo_h;
                if span.abs() <= 1e-6 {
                    0.5 * (lo_t + hi_t)
                } else {
                    let t = ((height - lo_h) / span).clamp(0.0, 1.0);
                    lo_t + t * (hi_t - lo_t)
                }
            }
            (Some((_, t)), None) | (None, Some((_, t))) => t,
            (None, None) => TARGET,
        }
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
    /// of `face`, changes, in ems: negative to set them closer; 0 when either
    /// has no ink, overlaps in no inked band, or is not in the face.
    pub(crate) fn kern(&mut self, index: usize, face: &Face, first: char, second: char) -> f64 {
        let targets = self.targets(index, face);
        match (
            self.profile(index, face, first),
            self.profile(index, face, second),
        ) {
            (Some(a), Some(b)) => {
                let target = targets.for_pair(&a, &b);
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
        let mut sample = |c| {
            let p = self.profile(index, face, c)?;
            let gap = pair(&p, &p)?;
            Some((p.top, OO_SHARE * gap))
        };
        let targets = FaceTargets {
            lower: sample('o'),
            upper: sample('O'),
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
