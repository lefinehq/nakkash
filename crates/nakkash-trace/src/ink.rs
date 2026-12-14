//! Ink and dark fills told apart by width.
//!
//! A drawing's darkest colour is two things at once: its lines, and the
//! dark areas it fills (a black hoodie). Told apart by brightness alone,
//! a dark-grey fill near the threshold breaks into speckle and lines drawn
//! inside a black fill vanish. Width tells them apart: every pixel of the
//! ink's colour inside a disc of that colour wider than the ink width is
//! a dark fill (an opening by a disc, from a distance transform); the rest
//! is ink, but for the slivers a disc cannot reach in a fill's sharp
//! corners, which lie near the fill all over.
//!
//! A band's width is read from `d`, the distance from its middle pixel to
//! the nearest pixel outside it, as `2d − ½`: a band of `w` pixels has
//! `d = ⌈w / 2⌉`, so this is half a pixel over for an odd `w` and half
//! under for an even one. Unless given, the widest line is three times
//! the colour's typical line, the median band width over the ridge of the
//! distance transform, and never under [`LEAST_WIDTH`].

use crate::colour::Lab;
use crate::distance::{covered_by_discs, nearest};
use crate::grid::Grid;
use crate::quantize::TRANSPARENT;
use crate::{INK_CHROMA, INK_LIGHTNESS, Ink};

/// The widest ink line, as a multiple of the typical one.
const WIDTH_FACTOR: f64 = 3.0;
/// The least widest ink line, in px: nothing narrower is a fill.
const LEAST_WIDTH: f64 = 6.0;
/// A wide piece no wider than this many times the widest line is a
/// line's bulge, and ink.
const BULGE_FACTOR: f64 = 1.5;
/// The widest ink line when the colour has no ridge to measure, in px.
const FALLBACK_WIDTH: f64 = 8.0;
/// The most squared distance from a faint line's pixels to its region's
/// edge pixels: a band at most four pixels wide.
const FAINT_DEPTH: f32 = 1.0;

/// The class that is ink, if any.
pub(crate) fn choose(palette: &[Lab], ink: Ink) -> Option<u16> {
    match ink {
        Ink::Off => None,
        Ink::Colour(rgb) => (!palette.is_empty())
            .then(|| crate::quantize::nearest(palette, Lab::from_srgb(rgb)) as u16),
        Ink::Auto => palette
            .iter()
            .enumerate()
            .filter(|(_, c)| c.l <= INK_LIGHTNESS && c.chroma() <= INK_CHROMA)
            .min_by(|(i, a), (j, b)| a.l.total_cmp(&b.l).then(i.cmp(j)))
            .map(|(i, _)| i as u16),
    }
}

/// The ink, and the widest line it was taken to have.
#[derive(Debug, Clone)]
pub(crate) struct Split {
    /// Which pixels are ink.
    pub ink: Grid<bool>,
    /// The widest dark band taken as ink, in px.
    pub width: f64,
}

/// Splits the pixels of class `ink` into ink and dark fill by `width`, or
/// by the width measured.
pub(crate) fn split(class: &Grid<u16>, ink: u16, width: Option<f64>) -> Split {
    let mask = class.map(|c| c == ink);
    // Squared distance from each pixel of the colour to the nearest other.
    let depth = nearest(&mask.map(|is| !is)).distance_squared;
    let width = width.unwrap_or_else(|| typical(&mask, &depth));
    // Centres of discs wider than a line: a band `2d − ½` px wide.
    let reach = (width + 0.5) / 2.0;
    let discs = Grid::from_fn(class.width, class.height, |x, y| {
        let d2 = depth.at(x, y);
        (mask.at(x, y) && f64::from(d2.sqrt()) > reach).then_some(d2)
    });
    let mut wide = covered_by_discs(&discs);
    // A piece of the wide that is nowhere wider than twice a line is a
    // line's own bulge (a corner, a blunt end, where a disc grows past
    // the width), not a fill: it stays ink.
    let pieces = crate::regions::label(&wide);
    let mut deepest = vec![0.0f32; pieces.count];
    for (i, l) in pieces.label.cells.iter().enumerate() {
        if wide.cells[i] {
            let d = &mut deepest[*l as usize];
            *d = d.max(depth.cells[i]);
        }
    }
    for (i, l) in pieces.label.cells.iter().enumerate() {
        if wide.cells[i] && f64::from(band(deepest[*l as usize])) <= BULGE_FACTOR * width {
            wide.cells[i] = false;
        }
    }
    let ink = Grid::from_fn(class.width, class.height, |x, y| {
        mask.at(x, y) && !wide.at(x, y)
    });
    Split {
        ink: without_slivers(ink, &wide, reach),
        width,
    }
}

/// The ink without the slivers a disc leaves in a dark fill's sharp
/// corners: a piece of ink that lies within `reach` of the dark fill all
/// over is part of it. A line leaving the fill reaches farther, and stays
/// ink whole.
fn without_slivers(mut ink: Grid<bool>, wide: &Grid<bool>, reach: f64) -> Grid<bool> {
    if !wide.cells.contains(&true) {
        return ink;
    }
    let near = nearest(wide).distance_squared;
    let pieces = crate::regions::label(&ink);
    let mut farthest = vec![0.0f32; pieces.count];
    for (i, piece) in pieces.label.cells.iter().enumerate() {
        if ink.cells[i] {
            let f = &mut farthest[*piece as usize];
            *f = f.max(near.cells[i]);
        }
    }
    let reach_squared = (reach * reach) as f32;
    for (i, piece) in pieces.label.cells.iter().enumerate() {
        if ink.cells[i] && farthest[*piece as usize] <= reach_squared {
            ink.cells[i] = false;
        }
    }
    ink
}

/// The width of a band whose middle is `squared` (squared distance) from
/// the nearest pixel outside it.
fn band(squared: f32) -> f32 {
    2.0 * squared.sqrt() - 0.5
}

/// The widest ink line for a colour: [`WIDTH_FACTOR`] times its median
/// line width, at least [`LEAST_WIDTH`].
fn typical(mask: &Grid<bool>, depth: &Grid<f32>) -> f64 {
    let mut widths: Vec<f32> = Vec::new();
    for y in 0..mask.height {
        for x in 0..mask.width {
            if !mask.at(x, y) {
                continue;
            }
            let here = depth.at(x, y);
            let (xi, yi) = (x as isize, y as isize);
            let ridge = (-1..=1).all(|dy| {
                (-1..=1).all(|dx| {
                    depth
                        .get(xi + dx, yi + dy)
                        .is_none_or(|d| !d.is_finite() || d <= here)
                })
            });
            if ridge && here.is_finite() {
                widths.push(band(here));
            }
        }
    }
    if widths.is_empty() {
        return FALLBACK_WIDTH;
    }
    widths.sort_by(f32::total_cmp);
    let median = f64::from(widths[widths.len() / 2]);
    (WIDTH_FACTOR * median).max(LEAST_WIDTH)
}

/// The least share of a band's border in the ink's colour that puts it
/// inside a dark fill.
pub(crate) const IN_INK: f64 = 0.9;

/// The ink a picture draws too faintly for the palette to call it ink: a
/// line a pixel or two wide whose antialiasing left no pixel of the ink's
/// colour, so its pixels took a grey of their own. A pixel is such ink
/// when its region (of one class) is nowhere more than a pixel from its
/// edge (a band at most four pixels wide) and its colour lies on the
/// way from the colour beyond it (the nearest pixel two or more from any
/// such band or the ink) to the ink's, at least halfway: the line covers
/// at least half of it. A band [`IN_INK`] or more of whose border is the
/// ink's colour is none: it lies in a dark fill, a light line drawn on it.
/// A faint line beside an ink line shares only a side with it.
pub(crate) fn faint(
    class: &Grid<u16>,
    rgb: &Grid<[u8; 3]>,
    colours: &[[u8; 3]],
    ink_class: u16,
    ink: &Grid<bool>,
) -> Grid<bool> {
    let regions = crate::regions::label(class);
    let label = &regions.label;
    let mut region_class = vec![TRANSPARENT; regions.count];
    for (l, c) in label.cells.iter().zip(&class.cells) {
        region_class[*l as usize] = *c;
    }
    let edge = Grid::from_fn(class.width, class.height, |x, y| {
        let own = label.at(x, y);
        let (x, y) = (x as isize, y as isize);
        [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
            .iter()
            .any(|&(nx, ny)| label.get(nx, ny).is_some_and(|l| l != own))
    });
    let inward = nearest(&edge).distance_squared;
    let mut deepest = vec![0.0f32; regions.count];
    for (l, d) in label.cells.iter().zip(&inward.cells) {
        let k = &mut deepest[*l as usize];
        *k = k.max(*d);
    }
    // How much of each region's border is the ink's colour, and all of it.
    let mut border = vec![[0u32; 2]; regions.count];
    for (a, b, sides) in crate::regions::adjacency(&regions) {
        for (one, other) in [(a, b), (b, a)] {
            let entry = &mut border[one as usize];
            entry[1] += sides;
            if region_class[other as usize] == ink_class {
                entry[0] += sides;
            }
        }
    }
    let in_ink = |r: usize| f64::from(border[r][0]) >= IN_INK * f64::from(border[r][1]);
    let thin = Grid::from_fn(class.width, class.height, |x, y| {
        let c = class.at(x, y);
        let r = label.at(x, y) as usize;
        c != TRANSPARENT && c != ink_class && deepest[r] <= FAINT_DEPTH && !in_ink(r)
    });
    let near = |x: usize, y: usize| {
        (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
                ink.get(nx, ny) == Some(true) || thin.get(nx, ny) == Some(true)
            })
        })
    };
    let beyond = Grid::from_fn(class.width, class.height, |x, y| {
        let c = class.at(x, y);
        c != TRANSPARENT && c != ink_class && !near(x, y)
    });
    let from = nearest(&beyond).index;
    let ink_colour = colours[ink_class as usize];
    Grid::from_fn(class.width, class.height, |x, y| {
        let i = class.index(x, y);
        thin.cells[i]
            && from.cells[i] != u32::MAX
            && crate::subpixel::share(
                rgb.cells[i],
                colours[class.cells[from.cells[i] as usize] as usize],
                ink_colour,
            )
            .is_some_and(|t| t >= 0.5)
    })
}

/// The fill classes with the ink lifted out: each ink pixel takes the
/// class of the nearest pixel that is not ink, so the fills meet under the
/// ink's middle. Transparent stays transparent.
pub(crate) fn under(class: &Grid<u16>, ink: &Grid<bool>) -> Grid<u16> {
    if !ink.cells.contains(&true) {
        return class.clone();
    }
    let from = nearest(&ink.map(|is| !is)).index;
    Grid::from_fn(class.width, class.height, |x, y| {
        let at = class.index(x, y);
        match ink.cells[at] {
            false => class.cells[at],
            true => match from.cells[at] {
                u32::MAX => TRANSPARENT,
                source => class.cells[source as usize],
            },
        }
    })
}

#[cfg(test)]
#[path = "../tests/unit/ink.rs"]
mod tests;
