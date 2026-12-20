//! Arms drawn over the body ([D165]): the parts a figure's outline does not
//! show, found by segmenting the torso.
//!
//! An arm that lies across the body leaves no branch on the figure's
//! medial axis, so [D141]'s limbs never see it and it stays in the torso.
//! Its outline is still drawn: an inked edge, or a colour edge, between it
//! and the body. So, when the axis finds fewer than two arms:
//!
//! 1. **Seeds.** The torso part is cut into its colour regions, ink apart
//!    (4-connected pixels of one fill, not ink). The largest is the body;
//!    every other region big enough to hold a disc wider than the ink
//!    gives a prompt: a point at its deepest pixel, and the body's deepest
//!    pixel as a point off it.
//! 2. **Segments.** A [`Segment`] (a local segmentation model, `segment.video`
//!    in the model lock) answers each prompt with a mask; without one, each
//!    prompt's mask is its own region (`ink regions`). A mask holding the
//!    body's point, or most of the body, is dropped.
//! 3. **Groups.** Masks that overlap or lie within the ink's width of each
//!    other (across an ink line: a sleeve and its glove) are one group; the
//!    ink beside a group is its outline and joins it, as the arm is drawn
//!    above the body.
//! 4. **Arms.** A group is an arm when its own medial axis is long for its
//!    width, one end of its longest path meets the figure's outline above
//!    the pelvis (the shoulder) and the other lies inside the figure (the
//!    hand on the body), or meets it too well below the first (an arm
//!    hanging down the side); a band across the body (a belt) is not. Its side is the side of the shoulder, and it is
//!    taken only for a side the axis left without an arm.
//! 5. **Joints and parts.** The shoulder is the axis end at the outline; the
//!    wrist and the elbow are placed along the group's axis as [D141]
//!    places them, and its pixels go to upper arm, forearm and hand by the
//!    power diagram of its own axis's discs. The torso is completed under
//!    the arm with its own nearest colour, so the arm can swing away.
//!
//! [D141]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D141-a-traced-figure-is-split-into-rig-parts-along-its-medial.md
//! [D165]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D164-an-arm-drawn-over-the-body-is-found-by-segmenting-the-torso.md

use nakkash_format::{Diagnostic, Kind, Result};
use nakkash_raster::Image;

use crate::Classified;
use crate::distance::nearest;
use crate::grid::Grid;
use crate::regions;
use crate::skeleton::NONE;

use super::find::{self, Found, Limb, Tree};
use super::parts::{self, NO_PART};
use super::{PartKind, Spec, centre_of};

/// The least length of an arm's axis, in its median half-widths.
pub(crate) const ELONGATION: f64 = 4.0;

/// The most regions of the torso prompted, the largest: a model's masks
/// are held together, a byte a pixel each.
pub const SEEDS: usize = 32;

/// The work looking for arms over the body holds per pixel of the picture,
/// past a rig's own: the torso's regions and their depths, which seed holds
/// each pixel and the nearest one, and a model's [`SEEDS`] masks.
pub const OVER_BYTES_PER_PIXEL: u64 = 24 + SEEDS as u64;

/// The least drop, as a share of its axis's length, of an arm whose two
/// ends both meet the outline: hanging down the side, not across.
pub(crate) const HANGING: f64 = 0.5;

/// A prompt for a segmentation: a point on the thing, points off it, px of
/// the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Prompt {
    /// A point on the thing.
    pub include: [f64; 2],
    /// Points not on it.
    pub exclude: Vec<[f64; 2]>,
}

/// What finds the extent of a thing in a picture from a point on it: a
/// local segmentation model, given to [`super::rig_with`].
pub trait Segment {
    /// What it is, for the output: the model and its weights.
    fn name(&self) -> String;

    /// One mask per prompt, each `width × height` of the picture row by
    /// row, `true` on the thing.
    ///
    /// # Errors
    /// The model's diagnostic when it does not run.
    fn masks(&mut self, image: &Image, prompts: &[Prompt]) -> Result<Vec<Vec<bool>>>;
}

/// Which segmentation looked for arms over the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segmentation {
    /// None: the caller turned it off.
    Off,
    /// None: the outline showed both arms.
    NotNeeded,
    /// The torso's own colour regions, ink apart: no model.
    InkRegions,
    /// A segmentation model, by name.
    Model(String),
}

impl Segmentation {
    /// A line for the output.
    pub fn label(&self) -> String {
        match self {
            Segmentation::Off => "off".to_owned(),
            Segmentation::NotNeeded => "not needed (both arms on the outline)".to_owned(),
            Segmentation::InkRegions => "ink regions (no model)".to_owned(),
            Segmentation::Model(name) => format!("model {name}"),
        }
    }
}

/// What looking for arms over the body gave.
pub(crate) struct Over {
    /// Which segmentation ran.
    pub segmentation: Segmentation,
    /// The torso's pixels the arms took, to be completed under them.
    pub under: Option<Grid<bool>>,
}

/// One region of the torso.
struct Region {
    area: u64,
    deepest: usize,
    depth: f32,
}

/// One arm found over the body, before it is placed.
struct Arm {
    side: &'static str,
    length: f64,
    origin: [usize; 2],
    shape: Grid<bool>,
    depth: Grid<f32>,
    tree: Tree,
    limb: Found,
}

/// Looks for arms drawn over the torso (part 0) when `plan` has fewer
/// than two, adds their parts to `plan` and gives them their pixels in
/// `owner`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn over(
    image: &Image,
    whole: &Classified,
    figure_depth: &Grid<f32>,
    centre: [f64; 2],
    owner: &mut Grid<u8>,
    parts: &mut Vec<Spec>,
    segment: Option<&mut dyn Segment>,
) -> Result<Over> {
    let missing: Vec<&'static str> = ["left", "right"]
        .into_iter()
        .filter(|s| !parts.iter().any(|p| p.name == format!("upper-arm-{s}")))
        .collect();
    let named = |segment: &Option<&mut dyn Segment>| match segment {
        Some(s) => Segmentation::Model(s.name()),
        None => Segmentation::InkRegions,
    };
    if missing.is_empty() {
        return Ok(Over {
            segmentation: Segmentation::NotNeeded,
            under: None,
        });
    }
    let segmentation = named(&segment);
    let (w, h) = (owner.width, owner.height);
    let torso = owner.map(|o| o == 0);
    // 1. The torso's regions, ink apart, and their deepest pixels.
    let class = Grid::from_fn(w, h, |x, y| {
        match torso.at(x, y) && !whole.ink_mask.at(x, y) {
            true => u32::from(whole.fills.at(x, y)),
            false => u32::MAX,
        }
    });
    let labels = regions::label(&class);
    let border = Grid::from_fn(w, h, |x, y| {
        let l = labels.label.at(x, y);
        class.at(x, y) == u32::MAX
            || [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|(dx, dy)| labels.label.get(x as isize + dx, y as isize + dy) != Some(l))
    });
    let inner = nearest(&border).distance_squared;
    drop(border);
    let mut found: Vec<Option<Region>> = (0..labels.count).map(|_| None).collect();
    for (i, (&l, &c)) in labels.label.cells.iter().zip(&class.cells).enumerate() {
        if c == u32::MAX {
            continue;
        }
        let d = inner.cells[i];
        let r = found[l as usize].get_or_insert(Region {
            area: 0,
            deepest: i,
            depth: d,
        });
        r.area += 1;
        if d > r.depth {
            r.depth = d;
            r.deepest = i;
        }
    }
    drop(inner);
    let Some(body) = (0..labels.count)
        .filter_map(|l| found[l].as_ref().map(|r| (l, r.area)))
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(l, _)| l)
    else {
        return Ok(Over {
            segmentation,
            under: None,
        });
    };
    let at = |i: usize| centre_of([(i % w) as i32, (i / w) as i32]);
    let body_point = at(found[body].as_ref().expect("the body").deepest);
    // A seed holds a disc wider than an ink line.
    let line = line_of(whole);
    let least = (line as f32).powi(2);
    let mut seeds: Vec<usize> = (0..labels.count)
        .filter(|&l| l != body)
        .filter(|&l| found[l].as_ref().is_some_and(|r| r.depth >= least))
        .collect();
    // The largest first, at most `SEEDS` of them.
    seeds.sort_by_key(|&l| {
        (
            std::cmp::Reverse(found[l].as_ref().map_or(0, |r| r.area)),
            l,
        )
    });
    seeds.truncate(SEEDS);
    if seeds.is_empty() {
        return Ok(Over {
            segmentation,
            under: None,
        });
    }
    // 2. A mask for each seed, folded at once into which seed holds each
    // pixel (the lowest), and 3. groups: masks that overlap are one.
    let body_area = found[body].as_ref().expect("the body").area;
    let mut which = Grid::filled(w, h, u32::MAX);
    let mut group: Vec<u32> = (0..seeds.len() as u32).collect();
    fn root(group: &mut [u32], mut i: u32) -> u32 {
        while group[i as usize] != i {
            group[i as usize] = group[group[i as usize] as usize];
            i = group[i as usize];
        }
        i
    }
    let join = |group: &mut Vec<u32>, a: u32, b: u32| {
        let (ra, rb) = (root(group, a), root(group, b));
        if ra != rb {
            let (lo, hi) = (ra.min(rb), ra.max(rb));
            group[hi as usize] = lo;
        }
    };
    match segment {
        None => {
            let mut seed_of = vec![u32::MAX; labels.count];
            for (k, &l) in seeds.iter().enumerate() {
                seed_of[l] = k as u32;
            }
            for (cell, &l) in which.cells.iter_mut().zip(&labels.label.cells) {
                *cell = seed_of[l as usize];
            }
        }
        Some(model) => {
            let prompts: Vec<Prompt> = seeds
                .iter()
                .map(|&l| Prompt {
                    include: at(found[l].as_ref().expect("a seed").deepest),
                    exclude: vec![body_point],
                })
                .collect();
            let given = model.masks(image, &prompts)?;
            if given.len() != prompts.len() || given.iter().any(|m| m.len() != w * h) {
                return Err(Diagnostic::new(
                    Kind::Invalid,
                    format!(
                        "the segmentation `{}` gave {} masks for {} prompts",
                        model.name(),
                        given.len(),
                        prompts.len()
                    ),
                )
                .expected("one mask the picture's size per prompt"));
            }
            let body_at = (body_point[1] as usize) * w + body_point[0] as usize;
            for (k, mask) in given.into_iter().enumerate() {
                // A mask holding the body's point or most of the body is
                // the body, not a part over it.
                let on_body = mask
                    .iter()
                    .zip(&labels.label.cells)
                    .filter(|(on, l)| **on && **l == body as u32)
                    .count() as u64;
                if mask[body_at] || on_body * 2 > body_area {
                    continue;
                }
                for (i, on) in mask.into_iter().enumerate() {
                    if on && torso.cells[i] {
                        match which.cells[i] {
                            u32::MAX => which.cells[i] = k as u32,
                            other => join(&mut group, other, k as u32),
                        }
                    }
                }
            }
        }
    }
    drop(class);
    let reach = 0.5 * line + 1.5;
    let reach_squared = (reach * reach) as f32;
    let near = nearest(&which.map(|k| k != u32::MAX));
    let owner_of = |i: usize| -> Option<u32> {
        (near.distance_squared.cells[i] <= reach_squared && near.index.cells[i] != u32::MAX)
            .then(|| which.cells[near.index.cells[i] as usize])
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let Some(a) = owner_of(i) else { continue };
            for j in [(x + 1 < w).then(|| i + 1), (y + 1 < h).then(|| i + w)]
                .into_iter()
                .flatten()
            {
                if let Some(b) = owner_of(j)
                    && a != b
                {
                    join(&mut group, a, b);
                }
            }
        }
    }
    let roots: Vec<u32> = (0..seeds.len() as u32)
        .map(|k| root(&mut group, k))
        .collect();
    let mut groups = roots.clone();
    groups.sort_unstable();
    groups.dedup();
    // 4. Each group's shape, and whether it is an arm.
    // A region stops at its ink, so its outline is the ink a line wide
    // beside it; a model's mask holds its outline already.
    let ink_reach = match segmentation {
        Segmentation::Model(_) => 0.0,
        _ => line + 1.5,
    };
    let ink_reach_squared = (ink_reach * ink_reach) as f32;
    let mut arms: Vec<Arm> = Vec::new();
    for &g in &groups {
        let member = |i: usize| -> bool {
            let k = which.cells[i];
            if k != u32::MAX {
                return roots[k as usize] == g;
            }
            whole.ink_mask.cells[i]
                && near.distance_squared.cells[i] <= ink_reach_squared
                && near.index.cells[i] != u32::MAX
                && roots[which.cells[near.index.cells[i] as usize] as usize] == g
        };
        if let Some(arm) = arm_of(
            &torso,
            member,
            whole,
            figure_depth,
            centre,
            parts[0].pivot,
            &missing,
        ) {
            match arms.iter().position(|a| a.side == arm.side) {
                Some(k) if arms[k].length >= arm.length => {}
                Some(k) => arms[k] = arm,
                None => arms.push(arm),
            }
        }
    }
    drop(near);
    drop(which);
    if arms.is_empty() {
        return Ok(Over {
            segmentation,
            under: None,
        });
    }
    // 5. Joints and parts.
    let mut under = Grid::filled(w, h, false);
    arms.sort_by_key(|a| a.side);
    for arm in &arms {
        place(arm, owner, parts, &mut under);
    }
    Ok(Over {
        segmentation,
        under: Some(under),
    })
}

/// The ink's typical line width, px: a third of the widest band taken as
/// ink ([D125]).
///
/// [D125]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D125-a-raster-picture-is-traced-into-shared-boundary-colour.md
fn line_of(whole: &Classified) -> f64 {
    (whole.ink_width / 3.0).max(1.0)
}

/// The arm a group of masks is, if it is one: its shape (the pixels
/// `member` holds, within the torso), cropped.
fn arm_of(
    torso: &Grid<bool>,
    member: impl Fn(usize) -> bool,
    whole: &Classified,
    figure_depth: &Grid<f32>,
    centre: [f64; 2],
    pelvis: [f64; 2],
    missing: &[&'static str],
) -> Option<Arm> {
    let (w, h) = (torso.width, torso.height);
    let mut bounds: Option<[usize; 4]> = None;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if torso.cells[i] && member(i) {
                let b = bounds.get_or_insert([x, y, x, y]);
                b[0] = b[0].min(x);
                b[1] = b[1].min(y);
                b[2] = b[2].max(x);
                b[3] = b[3].max(y);
            }
        }
    }
    let b = bounds?;
    const MARGIN: usize = 2;
    let (x0, y0) = (b[0].saturating_sub(MARGIN), b[1].saturating_sub(MARGIN));
    let (x1, y1) = ((b[2] + MARGIN).min(w - 1), (b[3] + MARGIN).min(h - 1));
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let shape = Grid::from_fn(cw, ch, |x, y| {
        let i = (y0 + y) * w + x0 + x;
        torso.cells[i] && member(i)
    });
    let depth = nearest(&shape.map(|s| !s)).distance_squared;
    let tree = find::tree_of(&shape, &depth);
    if tree.pixels.len() < 2 {
        return None;
    }
    // The longest path of its axis.
    let deepest = (0..tree.pixels.len())
        .max_by(|&a, &b| tree.radius[a].total_cmp(&tree.radius[b]).then(b.cmp(&a)))?
        as u32;
    let (from_deepest, _) = find::walk(&tree, deepest);
    let a = find::farthest(&from_deepest);
    let (from_a, back_a) = find::walk(&tree, a);
    let z = find::farthest(&from_a);
    let length = from_a[z as usize];
    let path = find::path_to(&back_a, z);
    let mut radii: Vec<f64> = path.iter().map(|&p| tree.radius[p as usize]).collect();
    radii.sort_by(f64::total_cmp);
    let median = radii[radii.len() / 2].max(0.5);
    if length < ELONGATION * median {
        return None;
    }
    // Which end meets the figure's outline: the shoulder.
    let global = |p: u32| -> [usize; 2] {
        let q = tree.pixels[p as usize];
        [x0 + q[0] as usize, y0 + q[1] as usize]
    };
    let reach = line_of(whole) + 1.5;
    let gap = |p: u32| -> f64 {
        let [x, y] = global(p);
        f64::from(figure_depth.at(x, y)).sqrt() - tree.radius[p as usize]
    };
    let (ga, gz) = (gap(a), gap(z));
    let (shoulder, hand) = match (ga <= reach, gz <= reach) {
        (true, false) => (a, z),
        (false, true) => (z, a),
        // Both ends on the outline: an arm hanging down the side, its
        // shoulder the higher end, or a band across the body (a belt).
        (true, true) => {
            let (top, bottom) = match global(a)[1] <= global(z)[1] {
                true => (a, z),
                false => (z, a),
            };
            if (global(bottom)[1] - global(top)[1]) as f64 >= HANGING * length {
                (top, bottom)
            } else {
                return None;
            }
        }
        (false, false) => return None,
    };
    let s = centre_of({
        let [x, y] = global(shoulder);
        [x as i32, y as i32]
    });
    if s[1] >= pelvis[1] {
        return None;
    }
    let side = if s[0] < centre[0] { "left" } else { "right" };
    if !missing.contains(&side) {
        return None;
    }
    let (along, back) = find::walk(&tree, shoulder);
    let path = find::path_to(&back, hand);
    let along_path: Vec<f64> = path.iter().map(|&p| along[p as usize]).collect();
    let mut limb = Found {
        limb: Limb::Arm,
        path,
        along: along_path,
        joints: Vec::new(),
    };
    let fills = Grid::from_fn(cw, ch, |x, y| whole.fills.at(x0 + x, y0 + y));
    limb.joints = find::three_from(&tree, &limb, 0, &fills);
    Some(Arm {
        side,
        length,
        origin: [x0, y0],
        shape,
        depth,
        tree,
        limb,
    })
}

/// Adds `arm`'s three parts to `parts` and gives them its pixels.
fn place(arm: &Arm, owner: &mut Grid<u8>, parts: &mut Vec<Spec>, under: &mut Grid<bool>) {
    let tree = &arm.tree;
    let limb = &arm.limb;
    let [x0, y0] = arm.origin;
    let at = |i: usize| {
        let p = tree.pixels[limb.path[i] as usize];
        centre_of([p[0] + x0 as i32, p[1] + y0 as i32])
    };
    let leaf = limb.path.len() - 1;
    let base = parts.len();
    let names = [
        (PartKind::UpperArm, "upper-arm"),
        (PartKind::Forearm, "forearm"),
        (PartKind::Hand, "hand"),
    ];
    let mut on_path = vec![NO_PART; tree.pixels.len()];
    for (j, (kind, name)) in names.into_iter().enumerate() {
        let from = limb.joints[j];
        let to = limb.joints.get(j + 1).copied().unwrap_or(leaf);
        parts.push(Spec {
            name: format!("{name}-{}", arm.side),
            kind,
            parent: Some(if j == 0 { 0 } else { base + j - 1 }),
            pivot: at(from),
            tip: at(to.max(from)),
            radius: tree.radius[limb.path[from] as usize],
        });
        for i in from..=leaf {
            on_path[limb.path[i] as usize] = j as u8;
        }
    }
    // Every axis pixel off the path takes the part of the pixel before it
    // on its way from the shoulder.
    let (distance, previous) = find::walk(tree, limb.path[0]);
    let mut ids: Vec<u32> = (0..tree.pixels.len() as u32)
        .filter(|&i| distance[i as usize].is_finite())
        .collect();
    ids.sort_by(|&a, &b| {
        distance[a as usize]
            .total_cmp(&distance[b as usize])
            .then(a.cmp(&b))
    });
    let mut label = vec![NO_PART; tree.pixels.len()];
    for i in ids {
        label[i as usize] = match (on_path[i as usize], previous[i as usize]) {
            (p, _) if p != NO_PART => p,
            (_, NONE) => 0,
            (_, q) => label[q as usize],
        };
    }
    let local = parts::owners(&arm.shape, &arm.depth, tree, &label);
    for y in 0..arm.shape.height {
        for x in 0..arm.shape.width {
            if !arm.shape.at(x, y) {
                continue;
            }
            let l = match local.at(x, y) {
                NO_PART => 0,
                l => l,
            };
            let at = owner.index(x0 + x, y0 + y);
            owner.cells[at] = (base + l as usize) as u8;
            under.cells[at] = true;
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/rig_over.rs"]
mod tests;
