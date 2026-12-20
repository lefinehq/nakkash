//! Parts for a rig ([D141]): a traced figure split into named parts (head,
//! torso, upper and lower arms, hands, upper and lower legs, feet, and
//! accessories), each with a pivot at its joint, filled in under its
//! children's joints so it bends without holes, and bound to bones and
//! two-bone IK chains ([D127]) so it can be posed at once.
//!
//! The steps, each in its own module:
//!
//! 1. **The figure.** The picture is classed as a trace classes it
//!    ([D125]); the figure is every pixel but the background region
//!    touching the border, its holes filled.
//! 2. **Limbs and joints** (`find`). The figure's medial axis, pruned of
//!    the outline's bumps, is a tree. Its centre is the middle of its
//!    longest path. A leaf that leaves every limb found before it within
//!    half its distance from the centre is a limb of its own; the others
//!    (fingers, toes) belong to the limb they leave. The head reaches up,
//!    the legs are the two longest reaching down, the arms the two that
//!    leave the trunk highest of the rest; anything more is an accessory.
//!    Along each, the root joint is where the figure's half-width falls to
//!    a limb's, the end joint where its colour last changes (a cuff, a
//!    hem) or where it is narrowest, and the middle joint halfway.
//! 3. **Parts** (`parts`). The axis is cut at the joints; each pixel of
//!    the figure goes to the part of the axis pixel whose disc it lies
//!    deepest in.
//! 4. **Overlap.** A parent part is completed under each child's joint by
//!    the disc of the figure's half-width there: a disc centred on the
//!    pivot turns into itself, so the joint is covered at every angle. The
//!    disc takes the colour of the part's nearest own pixel that is not
//!    ink, under an ink rim when the part's outline is inked.
//! 5. **Arms over the body** (`over`, [D165]). When the axis finds fewer
//!    than two arms, the torso is segmented (by a local model given to
//!    [`rig_with`], else by its own ink regions) and a long group that
//!    meets the outline at a shoulder is split into an arm drawn above it;
//!    the torso is completed under it.
//! 6. **Outlines and bones.** Each part is outlined from the whole
//!    picture's classes, as a trace outlines a picture, and drawn in a
//!    layer bound to its bone; arms and legs are IK chains reaching for a
//!    target at the wrist or ankle.
//!
//! [D125]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D125-a-raster-picture-is-traced-into-shared-boundary-colour.md
//! [D127]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md
//! [D141]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D141-a-traced-figure-is-split-into-rig-parts-along-its-medial.md
//! [D165]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D164-an-arm-drawn-over-the-body-is-found-by-segmenting-the-torso.md

mod find;
mod over;
mod parts;

pub use over::{OVER_BYTES_PER_PIXEL, Prompt, SEEDS, Segment, Segmentation};

use nakkash_format::{Diagnostic, Kind, Result};
use nakkash_raster::Image;
use serde_json::{Value, json};

use crate::distance::nearest;
use crate::grid::Grid;
use crate::quantize::TRANSPARENT;
use crate::skeleton::NONE;
use crate::{
    BYTES_PER_PIXEL, Background, Classified, Options, Trace, background_of, classify, hex, outline,
    regions, within_budget,
};
use find::Limb;
use parts::{Cap, NO_PART};

/// The work a rig holds per pixel of the picture, past a trace's own: the
/// figure, its depth, the axis's discs and the parts.
pub const RIG_BYTES_PER_PIXEL: u64 = 64;

/// How a figure is split.
#[derive(Debug, Clone, PartialEq)]
pub struct RigOptions {
    /// How the picture and each part are traced.
    pub trace: Options,
    /// Whether each part is completed under its children's joints.
    pub caps: bool,
    /// Whether arms drawn over the body, which the outline does not show,
    /// are looked for by segmenting the torso ([D165]).
    ///
    /// [D165]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D164-an-arm-drawn-over-the-body-is-found-by-segmenting-the-torso.md
    pub over: bool,
}

impl Default for RigOptions {
    fn default() -> RigOptions {
        RigOptions {
            trace: Options::default(),
            caps: true,
            over: true,
        }
    }
}

/// What a part is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    /// The trunk, the root of the rig.
    Torso,
    /// The head.
    Head,
    /// An upper arm.
    UpperArm,
    /// A forearm.
    Forearm,
    /// A hand.
    Hand,
    /// A thigh.
    Thigh,
    /// A shin.
    Shin,
    /// A foot.
    Foot,
    /// Anything else that reaches out on its own: a tail, a held prop.
    Accessory,
}

/// One part of the rig.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// Its name and layer id: `torso`, `head`, `upper-arm-left`,
    /// `forearm-left`, `hand-left`, `thigh-left`, `shin-left`,
    /// `foot-left`, the same `-right`, `accessory-1` upwards. Left and
    /// right are as the picture shows them.
    pub name: String,
    /// What it is.
    pub kind: PartKind,
    /// The part it hangs from.
    pub parent: Option<usize>,
    /// Its joint with its parent, px of the picture; the torso's is its
    /// pelvis.
    pub pivot: [f64; 2],
    /// The end of its bone, px of the picture.
    pub tip: [f64; 2],
    /// The figure's half-width at the pivot, px.
    pub radius: f64,
    /// Its own pixels.
    pub area: u64,
    /// Pixels its caps added under its children's joints.
    pub completed: u64,
    /// The crop it was traced in: its top-left pixel in the picture.
    pub origin: [u32; 2],
    /// Its outlines, px of the crop.
    pub trace: Trace,
}

/// A figure split into parts.
#[derive(Debug, Clone, PartialEq)]
pub struct Rig {
    /// Width in px.
    pub width: u32,
    /// Height in px.
    pub height: u32,
    /// The scene's background.
    pub background: Option<[u8; 3]>,
    /// The parts, in the order they are drawn, bottom first.
    pub parts: Vec<Part>,
    /// The part of each pixel (an index into `parts`), or `u8::MAX`
    /// outside the figure, row by row.
    pub owner: Vec<u8>,
    /// Which segmentation looked for arms drawn over the body.
    pub segmentation: Segmentation,
}

/// Splits the figure of `image` into parts.
///
/// # Errors
/// An out-of-range diagnostic for a picture whose work would pass the
/// memory budget or options out of their ranges, and an invalid one for a
/// picture with no figure on its background.
pub fn rig(image: &Image, options: &RigOptions) -> Result<Rig> {
    rig_with(image, options, None)
}

/// Splits the figure of `image` into parts, as [`rig`] does, looking for
/// arms drawn over the body with `segment` (a local segmentation model)
/// where one is given, else with the torso's own ink regions ([D165]).
///
/// # Errors
/// As [`rig`], and the segmentation's diagnostic when it does not run.
///
/// [D165]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D164-an-arm-drawn-over-the-body-is-found-by-segmenting-the-torso.md
pub fn rig_with(
    image: &Image,
    options: &RigOptions,
    segment: Option<&mut dyn Segment>,
) -> Result<Rig> {
    crate::check(&options.trace)?;
    let (width, height) = (image.width() as usize, image.height() as usize);
    within_budget(
        width,
        height,
        BYTES_PER_PIXEL
            + RIG_BYTES_PER_PIXEL
            + if options.over {
                over::OVER_BYTES_PER_PIXEL
            } else {
                0
            },
        nakkash_raster::memory::budget(),
    )?;
    let whole = classify(image, &options.trace)?;
    let figure = figure_of(&whole);
    if !figure.cells.contains(&true) {
        return Err(
            Diagnostic::new(Kind::Invalid, "the picture has no figure on its background")
                .expected("a figure drawn on a plain background"),
        );
    }
    let depth = nearest(&figure.map(|f| !f)).distance_squared;
    let tree = find::tree_of(&figure, &depth);
    if tree.pixels.is_empty() {
        return Err(Diagnostic::new(
            Kind::Invalid,
            "the figure is too small to split",
        ));
    }
    let found = find::find(&tree, &whole.fills);
    let mut plan = plan(&tree, &found);
    let mut owner = parts::owners(&figure, &depth, &tree, &plan.label);
    let over = match options.over {
        true => over::over(
            image,
            &whole,
            &depth,
            centre_of(tree.pixels[found.centre as usize]),
            &mut owner,
            &mut plan.parts,
            segment,
        )?,
        false => over::Over {
            segmentation: Segmentation::Off,
            under: None,
        },
    };
    drop(depth);

    // The ink rim of a cap: the ink's typical line width.
    let rim = whole.ink_width / 3.0;
    let part_options = Options {
        background: Background::Keep,
        ..options.trace.clone()
    };
    let mut out = Vec::with_capacity(plan.parts.len());
    for (index, spec) in plan.parts.iter().enumerate() {
        let caps: Vec<Cap> = match options.caps {
            true => plan
                .parts
                .iter()
                .filter(|c| c.parent == Some(index))
                .map(|c| Cap {
                    centre: c.pivot,
                    radius: c.radius + 0.5,
                })
                .collect(),
            false => Vec::new(),
        };
        let area = owner.cells.iter().filter(|&&o| o == index as u8).count() as u64;
        let under = over.under.as_ref().filter(|_| index == 0 && options.caps);
        let crop = parts::crop(&whole, &figure, &owner, index as u8, &caps, under, rim);
        let (origin, trace, completed) = match crop {
            Some(c) => (
                [c.origin[0] as u32, c.origin[1] as u32],
                outline(&c.classified, &part_options),
                c.completed,
            ),
            None => ([0, 0], empty_trace(), 0),
        };
        out.push(Part {
            name: spec.name.clone(),
            kind: spec.kind,
            parent: spec.parent,
            pivot: spec.pivot,
            tip: spec.tip,
            radius: spec.radius,
            area,
            completed,
            origin,
            trace,
        });
    }
    // Drawn bottom first: each part above its parent.
    let order = draw_order(&out);
    let mut position = vec![0usize; out.len()];
    for (k, &i) in order.iter().enumerate() {
        position[i] = k;
    }
    let mut parts: Vec<Part> = order.iter().map(|&i| out[i].clone()).collect();
    for p in &mut parts {
        p.parent = p.parent.map(|q| position[q]);
    }
    let background = background_of(&whole.fills)
        .filter(|c| *c != TRANSPARENT)
        .map(|c| whole.colours[c as usize]);
    Ok(Rig {
        width: image.width(),
        height: image.height(),
        background,
        parts,
        owner: owner
            .cells
            .iter()
            .map(|&o| {
                if o == NO_PART {
                    NO_PART
                } else {
                    position[o as usize] as u8
                }
            })
            .collect(),
        segmentation: over.segmentation,
    })
}

/// A trace with nothing in it.
fn empty_trace() -> Trace {
    Trace {
        width: 1,
        height: 1,
        background: None,
        layers: Vec::new(),
        stats: crate::Stats::default(),
        trap: 0.0,
        ink_form: crate::InkForm::Strokes,
        ink_mask: vec![false; 1],
    }
}

/// The figure: every pixel but the background's regions touching the
/// border, and transparent ones; its holes are filled, as they are not
/// background touching the border.
fn figure_of(whole: &Classified) -> Grid<bool> {
    let background = background_of(&whole.fills);
    let class = Grid::from_fn(whole.fills.width, whole.fills.height, |x, y| {
        let c = whole.fills.at(x, y);
        !whole.ink_mask.at(x, y) && (Some(c) == background || c == TRANSPARENT)
    });
    let regions = regions::label(&class);
    let mut outside = vec![false; regions.count];
    let (w, h) = (class.width, class.height);
    for y in 0..h {
        for x in 0..w {
            if (x == 0 || y == 0 || x + 1 == w || y + 1 == h) && class.at(x, y) {
                outside[regions.label.at(x, y) as usize] = true;
            }
        }
    }
    regions.label.map(|l| !outside[l as usize])
}

/// A part as planned: what it is, where its joint is.
#[derive(Debug, Clone)]
struct Spec {
    name: String,
    kind: PartKind,
    parent: Option<usize>,
    pivot: [f64; 2],
    tip: [f64; 2],
    radius: f64,
}

/// The parts, and the part of each axis pixel.
struct Plan {
    parts: Vec<Spec>,
    label: Vec<u8>,
}

/// The middle of a pixel.
fn centre_of(p: [i32; 2]) -> [f64; 2] {
    [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.5]
}

/// Plans the parts from the limbs found, and labels the axis: each axis
/// pixel on a limb's path past a joint is that joint's part, every other
/// pixel takes the part of the pixel before it on its way from the centre.
fn plan(tree: &find::Tree, found: &find::Figure) -> Plan {
    let mut parts = vec![Spec {
        name: "torso".to_owned(),
        kind: PartKind::Torso,
        parent: None,
        pivot: centre_of(tree.pixels[found.centre as usize]),
        tip: centre_of(tree.pixels[found.centre as usize]),
        radius: tree.radius[found.centre as usize],
    }];
    let n = tree.pixels.len();
    let mut on_path: Vec<u8> = vec![NO_PART; n];
    // Sides by where each limb's root lies.
    // A limb's place across: halfway along it past its root.
    let across = |l: &find::Found| -> i32 {
        let s = (l.along[l.joints[0]] + l.along[l.along.len() - 1]) / 2.0;
        let i = l
            .along
            .iter()
            .position(|&a| a >= s)
            .unwrap_or(l.along.len() - 1);
        tree.pixels[l.path[i] as usize][0]
    };
    let side_of = |limb: &find::Found, kind: Limb| -> &'static str {
        let x = across(limb);
        let others = found.limbs.iter().filter(|l| l.limb == kind).map(across);
        match others.clone().count() {
            2 if others.clone().all(|o| x <= o) => "left",
            2 => "right",
            _ => {
                let c = tree.pixels[found.centre as usize][0];
                if x < c { "left" } else { "right" }
            }
        }
    };
    let mut accessories = 0;
    let mut hips: Vec<[f64; 2]> = Vec::new();
    let mut neck: Option<[f64; 2]> = None;
    let mut order: Vec<usize> = (0..found.limbs.len()).collect();
    // Legs, arms, head, then the rest; left first.
    order.sort_by_key(|&k| {
        let l = &found.limbs[k];
        let rank = match l.limb {
            Limb::Leg => 0,
            Limb::Arm => 1,
            Limb::Head => 2,
            Limb::Other => 3,
        };
        (rank, tree.pixels[l.path[l.joints[0]] as usize][0], k)
    });
    for k in order {
        let limb = &found.limbs[k];
        let at = |i: usize| centre_of(tree.pixels[limb.path[i] as usize]);
        let r = |i: usize| tree.radius[limb.path[i] as usize];
        let leaf = limb.path.len() - 1;
        let kinds: Vec<(PartKind, String)> = match limb.limb {
            Limb::Head => vec![(PartKind::Head, "head".to_owned())],
            Limb::Arm => {
                let s = side_of(limb, Limb::Arm);
                vec![
                    (PartKind::UpperArm, format!("upper-arm-{s}")),
                    (PartKind::Forearm, format!("forearm-{s}")),
                    (PartKind::Hand, format!("hand-{s}")),
                ]
            }
            Limb::Leg => {
                let s = side_of(limb, Limb::Leg);
                vec![
                    (PartKind::Thigh, format!("thigh-{s}")),
                    (PartKind::Shin, format!("shin-{s}")),
                    (PartKind::Foot, format!("foot-{s}")),
                ]
            }
            Limb::Other => {
                accessories += 1;
                vec![(PartKind::Accessory, format!("accessory-{accessories}"))]
            }
        };
        // The part the limb hangs from: the one its root's pixel has so far.
        let mut parent = match limb.limb {
            Limb::Other => None,
            _ => Some(0),
        };
        for (j, (kind, name)) in kinds.into_iter().enumerate() {
            let from = limb.joints[j];
            let to = limb.joints.get(j + 1).copied().unwrap_or(leaf);
            let index = parts.len();
            parts.push(Spec {
                name,
                kind,
                parent,
                pivot: at(from),
                tip: at(to.max(from)),
                radius: r(from),
            });
            for i in from..=leaf {
                on_path[limb.path[i] as usize] = index as u8;
            }
            parent = Some(index);
        }
        match limb.limb {
            Limb::Leg => hips.push(at(limb.joints[0])),
            Limb::Head => neck = Some(at(limb.joints[0])),
            _ => {}
        }
    }
    // The torso turns about its pelvis, between the hips, towards the neck.
    let pelvis = match hips.as_slice() {
        [a, b] => [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
        [a] => *a,
        _ => parts[0].pivot,
    };
    parts[0].pivot = pelvis;
    parts[0].tip = neck.unwrap_or([pelvis[0], pelvis[1] - 2.0 * parts[0].radius.max(1.0)]);

    // Every axis pixel, in order from the centre, takes its path's part or
    // the part before it.
    let mut ids: Vec<u32> = (0..n as u32)
        .filter(|&i| found.distance[i as usize].is_finite())
        .collect();
    ids.sort_by(|&a, &b| {
        found.distance[a as usize]
            .total_cmp(&found.distance[b as usize])
            .then(a.cmp(&b))
    });
    let mut label = vec![NO_PART; n];
    for i in ids {
        let prev = found.previous[i as usize];
        label[i as usize] = match (on_path[i as usize], prev) {
            (p, _) if p != NO_PART => p,
            (_, NONE) => 0,
            (_, q) => label[q as usize],
        };
    }
    // An accessory hangs from the part its root leaves.
    let accessory_parents: Vec<(usize, usize)> = found
        .limbs
        .iter()
        .filter(|l| l.limb == Limb::Other)
        .filter_map(|l| {
            let root = l.path[l.joints[0]] as usize;
            let index = label[root] as usize;
            let before = found.previous[root];
            let parent = if before == NONE {
                0
            } else {
                label[before as usize] as usize
            };
            (index != parent).then_some((index, parent))
        })
        .collect();
    for (index, parent) in accessory_parents {
        parts[index].parent = Some(parent);
    }
    for spec in parts.iter_mut() {
        if spec.kind == PartKind::Accessory && spec.parent.is_none() {
            spec.parent = Some(0);
        }
    }
    Plan { parts, label }
}

/// Parts in drawing order, bottom first: the torso, then each part after
/// its parent, legs before arms before the head before accessories, as
/// they were planned.
fn draw_order(parts: &[Part]) -> Vec<usize> {
    let mut order = Vec::with_capacity(parts.len());
    let mut placed = vec![false; parts.len()];
    while order.len() < parts.len() {
        let next = (0..parts.len())
            .find(|&i| !placed[i] && parts[i].parent.is_none_or(|p| placed[p]))
            .unwrap_or_else(|| (0..parts.len()).find(|&i| !placed[i]).expect("a part left"));
        placed[next] = true;
        order.push(next);
    }
    order
}

/// The angle of the way from `a` to `b`, degrees clockwise from the X
/// axis (Y down).
fn angle(a: [f64; 2], b: [f64; 2]) -> f64 {
    libm::atan2(b[1] - a[1], b[0] - a[0]).to_degrees()
}

/// A turn in (−180, 180].
fn wrapped(degrees: f64) -> f64 {
    let mut d = degrees % 360.0;
    if d <= -180.0 {
        d += 360.0;
    } else if d > 180.0 {
        d -= 360.0;
    }
    d
}

/// A number written to two places.
fn num(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

impl Rig {
    /// Whether part `i` is the upper bone of an IK chain: an upper arm or a
    /// thigh with a child.
    fn chain_upper(&self, i: usize) -> Option<usize> {
        matches!(self.parts[i].kind, PartKind::UpperArm | PartKind::Thigh)
            .then(|| self.parts.iter().position(|p| p.parent == Some(i)))
            .flatten()
    }

    /// The part whose bone is the lower one of a chain, and its upper's.
    fn chain_lower(&self, i: usize) -> Option<usize> {
        let p = self.parts[i].parent?;
        (self.chain_upper(p) == Some(i)).then_some(p)
    }

    /// The rest angle of part `i`'s bone, degrees.
    fn rest_angle(&self, i: usize) -> f64 {
        let p = &self.parts[i];
        angle(p.pivot, p.tip)
    }

    /// The scene: a bone for each part (`bone-<name>`), its arms and legs
    /// IK chains reaching for a target at each wrist and ankle
    /// (`target-<hand or foot>`), and each part's outlines in a layer
    /// bound to its bone, in drawing order.
    pub fn scene(&self) -> Value {
        let mut layers: Vec<Value> = Vec::new();
        // Bones, parents before children: in the parts' order.
        for (i, part) in self.parts.iter().enumerate() {
            let length =
                libm::hypot(part.tip[0] - part.pivot[0], part.tip[1] - part.pivot[1]).max(1.0);
            let mut bone =
                json!({ "id": format!("bone-{}", part.name), "bone": format!("{}", num(length)) });
            let theta = self.rest_angle(i);
            match part.parent {
                None => {
                    bone["position"] = json!([num(part.pivot[0]), num(part.pivot[1])]);
                    bone["rotate"] = json!(num(theta));
                }
                Some(q) => {
                    let parent = &self.parts[q];
                    let pt = self.rest_angle(q);
                    let (dx, dy) = (
                        part.pivot[0] - parent.pivot[0],
                        part.pivot[1] - parent.pivot[1],
                    );
                    let (c, s) = (libm::cos(pt.to_radians()), libm::sin(pt.to_radians()));
                    let local = match self.chain_lower(i) {
                        // A chain's lower bone sits on its upper bone's tip.
                        Some(_) => [
                            libm::hypot(
                                parent.tip[0] - parent.pivot[0],
                                parent.tip[1] - parent.pivot[1],
                            )
                            .max(1.0),
                            0.0,
                        ],
                        None => [dx * c + dy * s, -dx * s + dy * c],
                    };
                    bone["parent"] = json!(format!("bone-{}", parent.name));
                    bone["position"] = json!([num(local[0]), num(local[1])]);
                    let in_chain = self.chain_upper(i).is_some() || self.chain_lower(i).is_some();
                    if !in_chain {
                        bone["rotate"] = json!(num(wrapped(theta - pt)));
                    }
                    if let Some(upper) = self.chain_lower(i) {
                        let bend = wrapped(theta - self.rest_angle(upper));
                        let way = if bend >= 0.0 { "cw" } else { "ccw" };
                        let target = self
                            .parts
                            .iter()
                            .find(|c| c.parent == Some(i))
                            .map_or_else(|| part.name.clone(), |c| c.name.clone());
                        bone["ik"] = json!(format!("target-{target} {way}"));
                    }
                }
            }
            layers.push(bone);
        }
        // Targets at the chains' ends, on the canvas.
        for i in 0..self.parts.len() {
            if self.chain_lower(i).is_none() {
                continue;
            }
            let part = &self.parts[i];
            let name = self
                .parts
                .iter()
                .find(|c| c.parent == Some(i))
                .map_or_else(|| part.name.clone(), |c| c.name.clone());
            layers.push(json!({
                "id": format!("target-{name}"),
                "pivot": true,
                "position": [num(part.tip[0]), num(part.tip[1])],
            }));
        }
        // The parts, each turned back by its bone's rest angle; a part's
        // traced layers are items in it, the first on top.
        for (i, part) in self.parts.iter().enumerate() {
            let shapes: Vec<Value> = part
                .trace
                .layers
                .iter()
                .rev()
                .flat_map(|l| part.trace.shapes_of(l))
                .collect();
            let anchor = [
                part.pivot[0] - f64::from(part.origin[0]),
                part.pivot[1] - f64::from(part.origin[1]),
            ];
            layers.push(json!({
                "id": part.name,
                "parent": format!("bone-{}", part.name),
                "position": [0, 0],
                "anchor": [num(anchor[0]), num(anchor[1])],
                "rotate": num(-self.rest_angle(i)),
                "shapes": shapes,
            }));
        }
        json!({
            "nakkash": 1,
            "size": format!("{}x{}", self.width, self.height),
            "fps": 24,
            "dur": "1f",
            "bg": self.background.map_or_else(|| "#00000000".to_owned(), hex),
            "layers": layers,
        })
    }

    /// A summary: each part's name, parent, pivot, tip, radius, area and
    /// completed pixels.
    pub fn summary(&self) -> Value {
        json!(
            self.parts
                .iter()
                .map(|p| json!({
                    "name": p.name,
                    "parent": p.parent.map(|q| self.parts[q].name.clone()),
                    "pivot": [num(p.pivot[0]), num(p.pivot[1])],
                    "tip": [num(p.tip[0]), num(p.tip[1])],
                    "radius": num(p.radius),
                    "area": p.area,
                    "completed": p.completed,
                }))
                .collect::<Vec<_>>()
        )
    }
}

#[cfg(test)]
#[path = "../../tests/unit/rig.rs"]
mod tests;
