//! Regions: the 4-connected runs of one class, and the two clean-ups made
//! on them before anything is outlined.
//!
//! - **Fringes** ([`dissolve_fringes`]): the antialiased rim between two
//!   colours is pixels of a third colour, a mix of the two, which the
//!   palette may hold (a grey between black ink and white paper). A region
//!   nowhere more than [`FRINGE_REACH`] px from its edge, whose colour lies
//!   between those of two of its neighbours, is such a rim: each of its
//!   pixels goes to whichever neighbour it is closer to in colour, which
//!   puts the edge where the coverage crosses one half.
//! - **Specks** ([`despeckle`]): a region under the minimum area joins the
//!   neighbour closest to it in colour, smallest regions first. A region
//!   at least [`keep_floor`] px whose colour is `keep` ΔE or more from
//!   every neighbour's is kept however small: a pin, an eye's highlight.
//!   Colours are compared by CIEDE2000 with lightness weighed by
//!   [`LIGHTNESS_WEIGHT`], the formula's textile factor: grain and
//!   shading differ in lightness, a pin in hue and chroma. A region whose
//!   colour is a mix of two of its neighbours' is never distinct: it is a
//!   soft edge too wide to be a fringe.

use std::collections::BTreeMap;

use crate::colour::{Lab, delta_e_2000_weighted};
use crate::distance::nearest;
use crate::grid::Grid;
use crate::quantize::TRANSPARENT;

/// How far from its edge a region may reach and still be a fringe, in px:
/// regions about three pixels wide or less.
pub(crate) const FRINGE_REACH: f32 = 1.0;
/// How far, in sRGB levels, a fringe's colour may lie from the line
/// between its two neighbours' colours.
const FRINGE_MIX: f32 = 14.0;
/// Where along that line it must lie: not at either end.
const FRINGE_ENDS: f32 = 0.08;
/// CIEDE2000's `kL` for specks: lightness differences count half.
pub(crate) const LIGHTNESS_WEIGHT: f64 = 2.0;
/// The ΔE a transparent neighbour counts as, from any colour.
const TRANSPARENT_DELTA: f64 = 100.0;

/// The smallest region kept for its colour alone: an eighth of the
/// minimum area, and never under 3 px.
pub(crate) fn keep_floor(min_area: u32) -> u32 {
    (min_area / 8).max(3)
}

/// Each pixel's region, numbered from 0 in the order their first pixels
/// come, row by row.
#[derive(Debug, Clone)]
pub(crate) struct Regions {
    /// The region of each pixel.
    pub label: Grid<u32>,
    /// How many regions there are.
    pub count: usize,
}

/// The 4-connected regions of equal class.
pub(crate) fn label<T: Copy + PartialEq>(class: &Grid<T>) -> Regions {
    let mut label = Grid::filled(class.width, class.height, u32::MAX);
    let mut count = 0u32;
    let mut stack = Vec::new();
    for start in 0..class.cells.len() {
        if label.cells[start] != u32::MAX {
            continue;
        }
        let own = class.cells[start];
        label.cells[start] = count;
        stack.push(start);
        while let Some(at) = stack.pop() {
            let (x, y) = (at % class.width, at / class.width);
            let mut visit = |n: usize| {
                if label.cells[n] == u32::MAX && class.cells[n] == own {
                    label.cells[n] = count;
                    stack.push(n);
                }
            };
            if x > 0 {
                visit(at - 1);
            }
            if x + 1 < class.width {
                visit(at + 1);
            }
            if y > 0 {
                visit(at - class.width);
            }
            if y + 1 < class.height {
                visit(at + class.width);
            }
        }
        count += 1;
    }
    Regions {
        label,
        count: count as usize,
    }
}

/// Every pair of regions that touch side by side, with how many pixel
/// sides they share, each pair once, lower region first, in order.
pub(crate) fn adjacency(regions: &Regions) -> Vec<(u32, u32, u32)> {
    let label = &regions.label;
    let mut pairs: Vec<u64> = Vec::new();
    for y in 0..label.height {
        for x in 0..label.width {
            let here = label.at(x, y);
            let mut note = |there: u32| {
                if there != here {
                    let (a, b) = (here.min(there), here.max(there));
                    pairs.push((u64::from(a) << 32) | u64::from(b));
                }
            };
            if x + 1 < label.width {
                note(label.at(x + 1, y));
            }
            if y + 1 < label.height {
                note(label.at(x, y + 1));
            }
        }
    }
    pairs.sort_unstable();
    let mut out: Vec<(u32, u32, u32)> = Vec::new();
    for key in pairs {
        let (a, b) = ((key >> 32) as u32, key as u32);
        match out.last_mut() {
            Some(last) if last.0 == a && last.1 == b => last.2 += 1,
            _ => out.push((a, b, 1)),
        }
    }
    out
}

/// The neighbours of each region with the sides they share.
fn neighbours(regions: &Regions, pairs: &[(u32, u32, u32)]) -> Vec<Vec<(u32, u32)>> {
    let mut out = vec![Vec::new(); regions.count];
    for &(a, b, n) in pairs {
        out[a as usize].push((b, n));
        out[b as usize].push((a, n));
    }
    out
}

/// The class each region is of.
fn classes(regions: &Regions, class: &Grid<u16>) -> Vec<u16> {
    let mut out = vec![TRANSPARENT; regions.count];
    for (l, c) in regions.label.cells.iter().zip(&class.cells) {
        out[*l as usize] = *c;
    }
    out
}

/// Where `p` falls along the line from `a` to `b` (0 at `a`, 1 at `b`),
/// and how far from the line it lies.
fn along(p: [f32; 3], a: [f32; 3], b: [f32; 3]) -> (f32, f32) {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let length = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    if length <= f32::EPSILON {
        return (0.0, libm::sqrtf(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]));
    }
    let t = (v[0] * d[0] + v[1] * d[1] + v[2] * d[2]) / length;
    let off = [v[0] - t * d[0], v[1] - t * d[1], v[2] - t * d[2]];
    (
        t,
        libm::sqrtf(off[0] * off[0] + off[1] * off[1] + off[2] * off[2]),
    )
}

/// The two of the `sides`' colours `own` is a mix of: within
/// [`FRINGE_MIX`] levels of the line between them and not at either end,
/// the pair it lies nearest the line of, the first such pair on a tie.
fn mix_of(own: [f32; 3], sides: &[u16], colours: &[[u8; 3]]) -> Option<[u16; 2]> {
    let level = |c: u16| colours[c as usize].map(f32::from);
    let mut best: Option<(f32, [u16; 2])> = None;
    for (i, &a) in sides.iter().enumerate() {
        for &b in &sides[i + 1..] {
            let (t, off) = along(own, level(a), level(b));
            let inside = off <= FRINGE_MIX && t > FRINGE_ENDS && t < 1.0 - FRINGE_ENDS;
            if inside && best.is_none_or(|(o, _)| off < o) {
                best = Some((off, [a, b]));
            }
        }
    }
    best.map(|(_, pair)| pair)
}

/// Dissolves fringes, as the module says. `rgb` is the picture's colour
/// and `colours` each class's in sRGB.
pub(crate) fn dissolve_fringes(class: &mut Grid<u16>, rgb: &Grid<[u8; 3]>, colours: &[[u8; 3]]) {
    let regions = label(class);
    let region_class = classes(&regions, class);
    // How far each pixel is from its region's edge.
    let edge = Grid::from_fn(class.width, class.height, |x, y| {
        let here = regions.label.at(x, y);
        let (x, y) = (x as isize, y as isize);
        [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
            .iter()
            .any(|&(nx, ny)| regions.label.get(nx, ny).is_some_and(|l| l != here))
    });
    let reach = nearest(&edge).distance_squared;
    let mut deepest = vec![0.0f32; regions.count];
    let mut sum = vec![[0.0f64; 3]; regions.count];
    let mut area = vec![0u32; regions.count];
    for (i, l) in regions.label.cells.iter().enumerate() {
        let l = *l as usize;
        deepest[l] = deepest[l].max(reach.cells[i]);
        area[l] += 1;
        for (s, c) in sum[l].iter_mut().zip(rgb.cells[i]) {
            *s += f64::from(c);
        }
    }
    let thin: Vec<bool> = (0..regions.count)
        .map(|r| region_class[r] != TRANSPARENT && deepest[r] <= FRINGE_REACH * FRINGE_REACH)
        .collect();
    let pairs = adjacency(&regions);
    let around = neighbours(&regions, &pairs);
    let mean = |r: usize| {
        let n = f64::from(area[r].max(1));
        sum[r].map(|s| (s / n) as f32)
    };
    // The classes of a region's neighbours that pass `side`.
    let sides_of = |r: usize, side: &dyn Fn(usize) -> bool| {
        let mut sides: Vec<u16> = around[r]
            .iter()
            .filter(|(n, _)| side(*n as usize))
            .map(|(n, _)| region_class[*n as usize])
            .filter(|c| *c != TRANSPARENT)
            .collect();
        sides.sort_unstable();
        sides.dedup();
        sides
    };
    // First the fringes between regions that are not thin. Then, as a
    // line two pixels wide is thin too, the thin regions left are tried
    // against every neighbour that is not a fringe: the rim of a thin
    // line is a fringe of the line and what it lies on. A fringe's pixels
    // go to the two colours it is a mix of.
    let mut into: Vec<Option<Vec<u16>>> = (0..regions.count)
        .map(|r| {
            let pair = mix_of(mean(r), &sides_of(r, &|n| !thin[n]), colours);
            pair.filter(|_| thin[r]).map(Vec::from)
        })
        .collect();
    let first: Vec<bool> = into.iter().map(Option::is_some).collect();
    // Mixes left among the thin regions: never what another mix is of.
    let mixed: Vec<bool> = (0..regions.count)
        .map(|r| {
            thin[r]
                && !first[r]
                && mix_of(mean(r), &sides_of(r, &|n| !first[n] && n != r), colours).is_some()
        })
        .collect();
    for r in 0..regions.count {
        if mixed[r] {
            let sides = sides_of(r, &|n| !first[n] && !mixed[n]);
            into[r] = mix_of(mean(r), &sides, colours).map(Vec::from);
        }
    }
    for (i, l) in regions.label.cells.iter().enumerate() {
        let Some(sides) = &into[*l as usize] else {
            continue;
        };
        let own = rgb.cells[i].map(f32::from);
        let closest = sides
            .iter()
            .min_by(|a, b| {
                let d = |c: u16| {
                    let level = colours[c as usize].map(f32::from);
                    (0..3)
                        .map(|k| (own[k] - level[k]) * (own[k] - level[k]))
                        .sum::<f32>()
                };
                d(**a).total_cmp(&d(**b)).then(a.cmp(b))
            })
            .copied();
        if let Some(c) = closest {
            class.cells[i] = c;
        }
    }
}

/// Disjoint sets of regions: each region's parent, a root its own.
struct Sets {
    parent: Vec<u32>,
}

impl Sets {
    fn root(&mut self, mut r: u32) -> u32 {
        while self.parent[r as usize] != r {
            let up = self.parent[self.parent[r as usize] as usize];
            self.parent[r as usize] = up;
            r = up;
        }
        r
    }
}

/// What [`despeckle`] does to small regions.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Despeckle {
    /// Regions under this many pixels join a neighbour.
    pub min_area: u32,
    /// Unless at least [`keep_floor`] px and this ΔE from every neighbour.
    pub keep: f64,
}

/// Joins specks into their neighbours, as the module says; `palette` is
/// each class's colour, and `colours` the same in sRGB.
pub(crate) fn despeckle(
    class: &mut Grid<u16>,
    palette: &[Lab],
    colours: &[[u8; 3]],
    rule: Despeckle,
) {
    let regions = label(class);
    let region_class = classes(&regions, class);
    let mut area = vec![0u32; regions.count];
    for l in &regions.label.cells {
        area[*l as usize] += 1;
    }
    let pairs = adjacency(&regions);
    let mut around = neighbours(&regions, &pairs);
    let mut sets = Sets {
        parent: (0..regions.count as u32).collect(),
    };
    let floor = keep_floor(rule.min_area);
    let mut order: Vec<u32> = (0..regions.count as u32).collect();
    order.sort_by_key(|&r| (area[r as usize], r));
    let delta = |a: u16, b: u16| match a == TRANSPARENT || b == TRANSPARENT {
        true => TRANSPARENT_DELTA,
        false => delta_e_2000_weighted(palette[a as usize], palette[b as usize], LIGHTNESS_WEIGHT),
    };
    for r in order {
        if sets.root(r) != r || area[r as usize] >= rule.min_area {
            continue;
        }
        // The neighbours as they are now, each root once with its sides.
        let mut sides: BTreeMap<u32, u32> = BTreeMap::new();
        for &(n, shared) in &around[r as usize] {
            let n = sets.root(n);
            if n != r {
                *sides.entry(n).or_default() += shared;
            }
        }
        let own = region_class[r as usize];
        let best = sides
            .iter()
            .map(|(&n, &shared)| (n, shared, delta(own, region_class[n as usize])))
            .min_by(|a, b| a.2.total_cmp(&b.2).then(b.1.cmp(&a.1)).then(a.0.cmp(&b.0)));
        let Some((into, _, distance)) = best else {
            continue;
        };
        if area[r as usize] >= floor && distance >= rule.keep {
            // Distinct, unless only a mix of two neighbours: a soft edge.
            let mut around_classes: Vec<u16> = sides
                .keys()
                .map(|n| region_class[*n as usize])
                .filter(|c| *c != TRANSPARENT)
                .collect();
            around_classes.sort_unstable();
            around_classes.dedup();
            if own == TRANSPARENT
                || mix_of(
                    colours[own as usize].map(f32::from),
                    &around_classes,
                    colours,
                )
                .is_none()
            {
                continue;
            }
        }
        sets.parent[r as usize] = into;
        area[into as usize] += area[r as usize];
        let mut moved = std::mem::take(&mut around[r as usize]);
        let target = &mut around[into as usize];
        if moved.len() > target.len() {
            std::mem::swap(&mut moved, target);
        }
        target.extend(moved);
    }
    for (c, l) in class.cells.iter_mut().zip(&regions.label.cells) {
        *c = region_class[sets.root(*l) as usize];
    }
}

#[cfg(test)]
#[path = "../tests/unit/regions.rs"]
mod tests;
