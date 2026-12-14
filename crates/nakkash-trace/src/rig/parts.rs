//! Which part each pixel of the figure is, and the hidden overlap each
//! part is given at its children's joints ([D141]).
//!
//! [D141]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D141-a-traced-figure-is-split-into-rig-parts-along-its-medial.md

use crate::Classified;
use crate::distance::{deepest_disc, nearest};
use crate::grid::Grid;
use crate::quantize::TRANSPARENT;
use crate::regions;

use super::find::Tree;

/// No part.
pub(crate) const NO_PART: u8 = u8::MAX;

/// Each pixel of the figure goes to the part of the axis pixel whose disc
/// it lies deepest in (the power diagram of the axis's discs); then each
/// part keeps its largest piece, and its other pieces go to the part
/// they share most boundary with.
pub(crate) fn owners(
    figure: &Grid<bool>,
    depth: &Grid<f32>,
    tree: &Tree,
    label: &[u8],
) -> Grid<u8> {
    let mut discs: Grid<Option<f32>> = Grid::filled(figure.width, figure.height, None);
    let mut part_at: Grid<u8> = Grid::filled(figure.width, figure.height, NO_PART);
    for (i, p) in tree.pixels.iter().enumerate() {
        if label[i] == NO_PART {
            continue;
        }
        let at = discs.index(p[0] as usize, p[1] as usize);
        discs.cells[at] = Some(depth.cells[at]);
        part_at.cells[at] = label[i];
    }
    let deepest = deepest_disc(&discs);
    drop(discs);
    let mut owner = Grid::from_fn(figure.width, figure.height, |x, y| {
        let at = y * figure.width + x;
        match (figure.cells[at], deepest.cells[at]) {
            (true, from) if from != u32::MAX => part_at.cells[from as usize],
            _ => NO_PART,
        }
    });
    drop(deepest);
    keep_largest_pieces(&mut owner);
    owner
}

/// Each part keeps its largest 4-connected piece; a smaller piece goes to
/// the part it shares most boundary with, the lowest on a tie.
fn keep_largest_pieces(owner: &mut Grid<u8>) {
    let regions = regions::label(owner);
    let mut part = vec![NO_PART; regions.count];
    let mut area = vec![0u64; regions.count];
    for (l, o) in regions.label.cells.iter().zip(&owner.cells) {
        part[*l as usize] = *o;
        area[*l as usize] += 1;
    }
    let mut largest = [u32::MAX; 256];
    for (r, &p) in part.iter().enumerate() {
        if p == NO_PART {
            continue;
        }
        let best = &mut largest[p as usize];
        if *best == u32::MAX || area[r] > area[*best as usize] {
            *best = r as u32;
        }
    }
    // Boundary shared by each stray piece with each part.
    let mut shared: Vec<[u64; 256]> = Vec::new();
    let mut slot = vec![u32::MAX; regions.count];
    for (r, &p) in part.iter().enumerate() {
        if p != NO_PART && largest[p as usize] != r as u32 {
            slot[r] = shared.len() as u32;
            shared.push([0; 256]);
        }
    }
    if shared.is_empty() {
        return;
    }
    let (w, h) = (owner.width, owner.height);
    for y in 0..h {
        for x in 0..w {
            let a = regions.label.at(x, y) as usize;
            for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                if nx >= w || ny >= h {
                    continue;
                }
                let b = regions.label.at(nx, ny) as usize;
                if a == b {
                    continue;
                }
                if slot[a] != u32::MAX && part[b] != NO_PART {
                    shared[slot[a] as usize][part[b] as usize] += 1;
                }
                if slot[b] != u32::MAX && part[a] != NO_PART {
                    shared[slot[b] as usize][part[a] as usize] += 1;
                }
            }
        }
    }
    let mut to = part.clone();
    for (r, &s) in slot.iter().enumerate() {
        if s == u32::MAX {
            continue;
        }
        let counts = &shared[s as usize];
        let best = (0..256usize)
            .filter(|&q| q as u8 != part[r] && counts[q] > 0)
            .max_by(|&x, &y| counts[x].cmp(&counts[y]).then(y.cmp(&x)));
        if let Some(q) = best {
            to[r] = q as u8;
        }
    }
    for (o, l) in owner.cells.iter_mut().zip(&regions.label.cells) {
        *o = to[*l as usize];
    }
}

/// A joint a part is completed at: a disc on the axis.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cap {
    /// Its centre, px.
    pub centre: [f64; 2],
    /// Its radius, px.
    pub radius: f64,
}

/// A part's pixels as a picture of their own, classed as the whole was:
/// its own pixels as they are, and where a cap reaches past them, the
/// colour of its nearest own pixel that is not ink, under an ink rim
/// `rim` px wide where the part's outline is inked.
pub(crate) struct Crop {
    /// The crop's top-left pixel in the picture.
    pub origin: [usize; 2],
    /// The crop, classed.
    pub classified: Classified,
    /// Pixels the caps added.
    pub completed: u64,
}

/// Cuts part `part` out of the whole, completed at its `caps` and over
/// `under`, the pixels a part drawn over it took ([D165]), with no rim.
///
/// [D165]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D164-an-arm-drawn-over-the-body-is-found-by-segmenting-the-torso.md
pub(crate) fn crop(
    whole: &Classified,
    figure: &Grid<bool>,
    owner: &Grid<u8>,
    part: u8,
    caps: &[Cap],
    under: Option<&Grid<bool>>,
    rim: f64,
) -> Option<Crop> {
    let (w, h) = (owner.width, owner.height);
    // Which pixels the caps add: inside a disc, inside the figure, not own.
    let in_cap = |x: usize, y: usize| -> Option<&Cap> {
        let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
        caps.iter()
            .find(|c| libm::hypot(px - c.centre[0], py - c.centre[1]) <= c.radius)
    };
    let mut bounds: Option<[usize; 4]> = None;
    let mut grow = |x: usize, y: usize| {
        let b = bounds.get_or_insert([x, y, x, y]);
        b[0] = b[0].min(x);
        b[1] = b[1].min(y);
        b[2] = b[2].max(x);
        b[3] = b[3].max(y);
    };
    let beneath = |x: usize, y: usize| under.is_some_and(|u| u.at(x, y));
    for y in 0..h {
        for x in 0..w {
            if owner.at(x, y) == part || beneath(x, y) {
                grow(x, y);
            }
        }
    }
    for c in caps {
        let (x0, y0) = (
            (c.centre[0] - c.radius).floor().max(0.0) as usize,
            (c.centre[1] - c.radius).floor().max(0.0) as usize,
        );
        let (x1, y1) = (
            ((c.centre[0] + c.radius).ceil() as usize).min(w - 1),
            ((c.centre[1] + c.radius).ceil() as usize).min(h - 1),
        );
        for y in y0..=y1 {
            for x in x0..=x1 {
                if figure.at(x, y) && in_cap(x, y).is_some() {
                    grow(x, y);
                }
            }
        }
    }
    let b = bounds?;
    const MARGIN: usize = 2;
    let (x0, y0) = (b[0].saturating_sub(MARGIN), b[1].saturating_sub(MARGIN));
    let (x1, y1) = ((b[2] + MARGIN).min(w - 1), (b[3] + MARGIN).min(h - 1));
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let own = Grid::from_fn(cw, ch, |x, y| owner.at(x0 + x, y0 + y) == part);
    // The nearest own pixel that is not ink, for the colour a cap extends.
    let source = Grid::from_fn(cw, ch, |x, y| {
        own.at(x, y) && !whole.ink_mask.at(x0 + x, y0 + y)
    });
    let from = nearest(&source).index;
    // Whether the part's outline is inked: most of its pixels beside the
    // outside are ink.
    let (mut edge, mut inked) = (0u64, 0u64);
    for y in 0..ch {
        for x in 0..cw {
            if !own.at(x, y) {
                continue;
            }
            let (gx, gy) = ((x0 + x) as isize, (y0 + y) as isize);
            let outside = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|(dx, dy)| figure.get(gx + dx, gy + dy) != Some(true));
            if outside {
                edge += 1;
                inked += u64::from(whole.ink_mask.at(x0 + x, y0 + y));
            }
        }
    }
    let rimmed = whole.ink_class.is_some() && rim > 0.0 && inked * 2 > edge;
    let ink = whole.ink_class.unwrap_or(TRANSPARENT);
    let mut class = Grid::filled(cw, ch, TRANSPARENT);
    let mut fills = Grid::filled(cw, ch, TRANSPARENT);
    let mut ink_mask = Grid::filled(cw, ch, false);
    let mut rgb = Grid::from_fn(cw, ch, |x, y| whole.rgb.at(x0 + x, y0 + y));
    let mut completed = 0;
    for y in 0..ch {
        for x in 0..cw {
            let (gx, gy) = (x0 + x, y0 + y);
            let at = class.index(x, y);
            if own.cells[at] {
                class.cells[at] = whole.class.at(gx, gy);
                fills.cells[at] = whole.fills.at(gx, gy);
                ink_mask.cells[at] = whole.ink_mask.at(gx, gy);
                continue;
            }
            if !figure.at(gx, gy) {
                continue;
            }
            let below = beneath(gx, gy);
            let cap = in_cap(gx, gy);
            if cap.is_none() && !below {
                continue;
            }
            let f = from.cells[at];
            if f == u32::MAX {
                continue;
            }
            let fill = fills_of(whole, x0, y0, cw, f);
            if fill == TRANSPARENT {
                continue;
            }
            let on_rim = match (below, cap) {
                (false, Some(cap)) => {
                    let d = libm::hypot(
                        gx as f64 + 0.5 - cap.centre[0],
                        gy as f64 + 0.5 - cap.centre[1],
                    );
                    rimmed && d >= cap.radius - rim
                }
                _ => false,
            };
            class.cells[at] = if on_rim { ink } else { fill };
            fills.cells[at] = fill;
            ink_mask.cells[at] = on_rim;
            let c = whole.colours[class.cells[at] as usize];
            rgb.cells[at] = c;
            completed += 1;
        }
    }
    Some(Crop {
        origin: [x0, y0],
        classified: Classified {
            rgb,
            class,
            fills,
            ink_mask,
            colours: whole.colours.clone(),
            ink_class: whole.ink_class,
            ink_width: whole.ink_width,
            bytes: whole.bytes,
        },
        completed,
    })
}

/// The fill of the whole at a crop's cell index.
fn fills_of(whole: &Classified, x0: usize, y0: usize, cw: usize, index: u32) -> u16 {
    let (x, y) = (index as usize % cw, index as usize / cw);
    whole.fills.at(x0 + x, y0 + y)
}
