//! Bones and two-bone IK ([D127]): the order a composition's chains are
//! solved in, the closed-form solver that turns a chain's two bones to its
//! target, and the bake that samples the turns it gives at every frame, as
//! keys for a file format that has no IK of its own.
//!
//! The solver runs in step 3, between sampling a composition's tracks and
//! placing its nodes: it overwrites the bones' `rotate` (and, stretching,
//! the upper bone's `scale`) with what it solves, so everything after it,
//! transforms, checks and motion blur, reads a posed rig as if it were
//! keyed.
//!
//! [D127]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md

use kurbo::{Point, Vec2};
use nakkash_format::Layer;
use nakkash_format::shorthand::{Bend, Limit};

use crate::{Chain, SceneGraph};

/// One chain at one moment, in the space of its upper bone's parent (the
/// composition's when it has none), with what the solver needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    /// The upper bone's joint: its `position`.
    pub root: Point,
    /// From the upper bone's anchor to the lower bone's joint (its
    /// `position`), in the upper bone's own px.
    pub joint: Vec2,
    /// The lower bone's length.
    pub length: f64,
    /// Where the tip should land: the target's anchor.
    pub target: Point,
    /// Where the joint bends towards, if a pole says.
    pub pole: Option<Point>,
    /// Which way the joint bends when no pole decides it, or the pole lies
    /// on the line from the root to the target.
    pub bend: Bend,
    /// Past its reach, the chain stretches to the target.
    pub stretch: bool,
    /// The turns the upper bone may take, if bounded.
    pub upper_limit: Option<Limit>,
    /// The turns the lower bone may take, if bounded.
    pub lower_limit: Option<Limit>,
}

/// What the solver gives a chain: the bones' `rotate`, in degrees, and the
/// factor the upper bone's `scale-x` stretches by (1 unless it stretches).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// The upper bone's turn in its parent, in degrees, in `(-180, 180]`
    /// or inside its limit.
    pub upper: f64,
    /// The lower bone's turn in the upper bone, in degrees, in
    /// `(-180, 180]` or inside its limit.
    pub lower: f64,
    /// The upper bone's `scale-x`, which carries the lower bone with it.
    pub stretch: f64,
}

/// Solves `reach` in closed form: the law of cosines gives the joint's
/// bend, the side comes from the pole or the bend, the lower bone's limit
/// holds the bend, and the upper bone then aims the chain as bent at the
/// target, held by its own limit.
///
/// It is the same arithmetic in the same order at every call, through
/// `libm`, so a pose is the same bits on every machine and at every
/// thread count. Out of reach, the chain straightens and points at the
/// target, or with `stretch` lengthens along the upper bone until it lands
/// on it; inside its shortest reach it folds as far as it can. A chain of
/// no length, or a target on its root, keeps a turn of 0 where the
/// direction is undefined.
pub fn solve(reach: &Reach) -> Pose {
    let aim = reach.target - reach.root;
    let distance = libm::hypot(aim.x, aim.y);
    let first = libm::hypot(reach.joint.x, reach.joint.y);
    let second = reach.length;
    let offset = libm::atan2(reach.joint.y, reach.joint.x);
    let longest = first + second;
    let stretch = match reach.stretch && longest > 0.0 && distance > longest {
        true => distance / longest,
        false => 1.0,
    };
    // How far the lower bone turns from straight, from 0 (straight) to π.
    let fold = match (stretch > 1.0, first * second > 0.0) {
        // Stretched, or no joint to bend: straight.
        (true, _) | (_, false) => 0.0,
        (false, true) => {
            let cos =
                (distance * distance - first * first - second * second) / (2.0 * first * second);
            libm::acos(cos.clamp(-1.0, 1.0))
        }
    };
    // A lower bone turning clockwise from the upper puts the joint
    // anticlockwise of the line to the target, so a pole on the clockwise
    // side asks for an anticlockwise bend.
    let side = reach
        .pole
        .map(|pole| aim.cross(pole - reach.root))
        .filter(|cross| *cross != 0.0)
        .map_or(reach.bend.sign(), |cross| -cross.signum());
    let lower = held(degrees(offset + side * fold), reach.lower_limit);
    // The chain as bent, from the root to the tip, in the upper bone's
    // frame before it turns; stretching scales it along the upper bone.
    let turn = lower.to_radians();
    let bent = Vec2::new(
        (reach.joint.x + second * libm::cos(turn)) * stretch,
        reach.joint.y + second * libm::sin(turn),
    );
    let upper = match (distance > 0.0, bent.x != 0.0 || bent.y != 0.0) {
        (true, true) => libm::atan2(aim.y, aim.x) - libm::atan2(bent.y, bent.x),
        _ => 0.0,
    };
    Pose {
        upper: held(degrees(upper), reach.upper_limit),
        lower,
        stretch,
    }
}

/// `radians` in degrees, in `(-180, 180]`.
fn degrees(radians: f64) -> f64 {
    wrap(radians.to_degrees())
}

/// `turn`, in degrees, a whole number of turns away in `(-180, 180]`.
fn wrap(turn: f64) -> f64 {
    let wrapped = turn - 360.0 * libm::floor((turn + 180.0) / 360.0);
    match wrapped == -180.0 {
        true => 180.0,
        false => wrapped,
    }
}

/// `turn` held inside `limit`, if any.
fn held(turn: f64, limit: Option<Limit>) -> f64 {
    limit.map_or(turn, |limit| limit.clamp(turn))
}

/// The chains of a layer list, which validation has checked, in the order
/// they are solved: each after the chains that turn a bone its target, its
/// pole or its upper bone moves with, and otherwise in list order.
pub(crate) fn chains(layers: &[Layer]) -> Vec<Chain> {
    let index = |id: &str| layers.iter().position(|layer| layer.id == id);
    let found: Vec<Chain> = layers
        .iter()
        .enumerate()
        .filter_map(|(lower, layer)| {
            let ik = layer.ik.as_ref()?;
            Some(Chain {
                upper: index(layer.parent.as_deref()?)?,
                lower,
                target: index(&ik.target)?,
                pole: ik.pole.as_deref().and_then(index),
                bend: ik.bend,
                stretch: ik.stretch,
            })
        })
        .collect();
    let parents: Vec<Option<usize>> = layers
        .iter()
        .map(|layer| layer.parent.as_deref().and_then(index))
        .collect();
    let ancestry =
        |start: usize| std::iter::successors(Some(start), |&k| parents[k]).take(layers.len());
    let turned_by = |k: usize| found.iter().position(|c| c.upper == k || c.lower == k);
    // The chains each chain reads the bones of.
    let needs: Vec<Vec<usize>> = found
        .iter()
        .enumerate()
        .map(|(own, chain)| {
            let starts = [Some(chain.target), chain.pole, parents[chain.upper]];
            starts
                .into_iter()
                .flatten()
                .flat_map(ancestry)
                .filter_map(turned_by)
                .filter(|&k| k != own)
                .collect()
        })
        .collect();
    // Kahn's order, the lowest ready chain first, so the order is the
    // list's wherever the chains do not depend on each other.
    let mut solved = vec![false; found.len()];
    let mut order = Vec::with_capacity(found.len());
    while let Some(next) =
        (0..found.len()).find(|&k| !solved[k] && needs[k].iter().all(|&n| solved[n]))
    {
        solved[next] = true;
        order.push(found[next]);
    }
    order
}

/// A bone's turn and stretch at every frame of a composition, as an
/// exporter writes them as keys ([D127]).
///
/// [D127]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md
#[derive(Debug, Clone, PartialEq)]
pub struct BakedBone {
    /// The bone's node in its composition.
    pub node: usize,
    /// Its `rotate` at each frame, unwound: each frame's turn is the one,
    /// a whole number of turns from what the solver gives, nearest the
    /// frame before, so keys in a row never spin the long way round.
    pub rotate: Vec<f64>,
    /// Its `scale` at each frame.
    pub scale: Vec<[f64; 2]>,
}

/// Every bone a chain turns in the root (`comp` `None`) or the composition
/// at `comp` of `graph`, at each of its frames from 0, in the order of its
/// chains, the upper bone of each first. Each frame is evaluated as a
/// render evaluates it, so the keys draw the same pose at the frames.
///
/// # Panics
/// If `comp` is not a composition of `graph`.
pub fn bake(graph: &SceneGraph, comp: Option<usize>) -> Vec<BakedBone> {
    let canvas = comp.map_or(&graph.root, |index| &graph.comps[index]);
    let frames = libm::ceil(canvas.duration_frames).max(0.0);
    let mut bones: Vec<BakedBone> = canvas
        .chains
        .iter()
        .flat_map(|chain| [chain.upper, chain.lower])
        .map(|node| BakedBone {
            node,
            rotate: Vec::new(),
            scale: Vec::new(),
        })
        .collect();
    let rotate = nakkash_format::property::Prop::ROTATE.index();
    let scale = nakkash_format::property::Prop::SCALE.index();
    let mut frame = 0.0;
    while frame < frames {
        let values = crate::evaluate::posed_values(canvas, crate::Moment::at(frame));
        for bone in &mut bones {
            let turn = values[bone.node][rotate]
                .as_number()
                .expect("rotate is a number");
            let turn = match bone.rotate.last() {
                None => turn,
                Some(&before) => before + wrap(turn - before),
            };
            bone.rotate.push(turn);
            bone.scale.push(
                values[bone.node][scale]
                    .as_point()
                    .expect("scale is a point"),
            );
        }
        frame += 1.0;
    }
    bones
}

#[cfg(test)]
#[path = "../tests/unit/rig.rs"]
mod tests;
