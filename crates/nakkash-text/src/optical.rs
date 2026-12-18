//! Optical kerning: the space between two characters set from their shapes
//! instead of the font's kerning pairs ([D176]).
//!
//! Each glyph is read as two profiles, the white space between its advance
//! box and its ink on the left and on the right, in [`BANDS`] horizontal
//! bands from the baseline to the face's capital height. The gap of a pair
//! in one band is the first glyph's right space plus the second's left
//! space, capped at [`CAP`]; a band where either glyph has no ink takes the
//! pair's widest gap, so an open side (the arm of a `T`, the bowl under a
//! `P`) reads as open. The pair's optical gap is the mean over the bands,
//! and the pair moves part of the way ([`PULL`]) from it toward a share
//! ([`OO_SHARE`]) of the face's own optical gap between two `o`s, the
//! spacing its designer gave two round sides; a face without an `o` is moved
//! toward [`TARGET`].
//!
//! A glyph that draws no ink but advances, such as a space, is white across
//! its advance, so each of its bands is capped and a pair beside a space
//! closes as far as one with the deepest open side. A glyph with neither ink
//! nor advance is not kerned. The constants were fitted to the line widths
//! that projects store for optically kerned text
//! (`docs/design/aep-evidence.md`, `OK1`).
//!
//! [D176]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D176-optical-kerning-from-glyph-profiles.md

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

/// The optical gap a pair is moved toward when the face has no `o`, in ems.
const TARGET: f64 = 0.12;

/// How far a pair moves from its optical gap toward its target.
const PULL: f64 = 0.4;

/// The share of the face's `oo` gap a pair is moved toward.
const OO_SHARE: f64 = 0.9;

/// How many straight pieces a curve is measured as.
const CURVE_PIECES: u16 = 8;

/// The capital height assumed when a face states none, in ems.
const CAP_HEIGHT: f64 = 0.7;

/// A glyph's white space on each side, in ems, per band from the baseline
/// up; `None` where it has no ink.
#[derive(Debug, Clone)]
struct Profile {
    left: [Option<f64>; BANDS],
    right: [Option<f64>; BANDS],
}

/// The profiles of the glyphs measured so far, per face and character.
#[derive(Debug, Default)]
pub(crate) struct Profiles {
    glyphs: HashMap<(usize, char), Option<Profile>>,
    /// The optical gap each face's pairs are moved toward, in ems.
    targets: HashMap<usize, f64>,
}

impl Profiles {
    /// How much the space between `first` and `second`, both in face `index`
    /// of `face`, changes, in ems: negative to set them closer; 0 when either
    /// has neither ink nor advance or is not in the face.
    pub(crate) fn kern(&mut self, index: usize, face: &Face, first: char, second: char) -> f64 {
        let target = self.target(index, face);
        match (
            self.profile(index, face, first),
            self.profile(index, face, second),
        ) {
            (Some(a), Some(b)) => pair(&a, &b).map_or(0.0, |gap| PULL * (target - gap)),
            _ => 0.0,
        }
    }

    /// The optical gap pairs of face `index` are moved toward: its `oo` gap,
    /// else [`TARGET`].
    fn target(&mut self, index: usize, face: &Face) -> f64 {
        if let Some(&target) = self.targets.get(&index) {
            return target;
        }
        let target = self
            .profile(index, face, 'o')
            .and_then(|o| pair(&o, &o))
            .map_or(TARGET, |oo| OO_SHARE * oo);
        self.targets.insert(index, target);
        target
    }

    /// The profile of `c` in face `index`, measured once.
    fn profile(&mut self, index: usize, face: &Face, c: char) -> Option<Profile> {
        self.glyphs
            .entry((index, c))
            .or_insert_with(|| measure(face, c))
            .clone()
    }
}

/// The optical gap between `a` and `b`, in ems; `None` when no band has ink
/// on both sides.
fn pair(a: &Profile, b: &Profile) -> Option<f64> {
    let gaps: Vec<Option<f64>> = (0..BANDS)
        .map(|i| Some((a.right[i]? + b.left[i]?).min(CAP)))
        .collect();
    let widest = gaps.iter().flatten().copied().reduce(f64::max)?;
    let sum: f64 = gaps.iter().map(|g| g.unwrap_or(widest)).sum();
    Some(sum / BANDS as f64)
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
    };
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
        }
    }
    if profile.left.iter().all(Option::is_none) {
        // A glyph without ink, such as a space, is white across its advance.
        if advance <= 0.0 {
            return None;
        }
        let white = Some(advance / em);
        profile.left = [white; BANDS];
        profile.right = [white; BANDS];
    }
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
