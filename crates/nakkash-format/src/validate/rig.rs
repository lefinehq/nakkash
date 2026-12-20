//! The rules of bones and their `ik` across a layer list ([D127]): a chain
//! is a bone and its parent bone, its target and pole are layers of the same
//! list that do not move with it, the solver is the only writer of the
//! bones' turn and scale, a stretching chain stays straight, and chains do
//! not reach for each other in a circle.
//!
//! [D127]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md

use kurbo::Rect;

use super::Context;
use crate::parse::key::{ALONG, ANIM, IK, IN, OUT, PARENT, THREE_D};
use crate::preset::lookup;
use crate::property::Prop;
use crate::shorthand::{Bone, Ik, POLE, STRETCH};
use crate::{Content, Diagnostic, Kind, Layer, Place, Result};

/// The properties the solver writes on both bones of a chain.
const SOLVED: [Prop; 2] = [Prop::ROTATE, Prop::SCALE];

/// The properties that place a stretching chain's joint: the lower bone's
/// position and the upper bone's anchor.
const JOINT: [Prop; 2] = [Prop::POSITION, Prop::ANCHOR];

/// One chain of the list, by index: the bone that writes `ik`, its parent
/// bone, and what it reaches for.
struct Chain<'a> {
    lower: usize,
    upper: usize,
    ik: &'a Ik,
}

/// Checks every bone and `ik` of `layers`, whose parents and ids are
/// already known to be sound.
///
/// # Errors
/// The first rule a bone or chain breaks, at the key that breaks it.
pub(super) fn chains(layers: &[Layer], context: &Context) -> Result<()> {
    for layer in layers {
        if matches!(layer.content, Content::Bone(_)) && layer.three_d {
            return Err(Diagnostic::new(
                Kind::Conflict,
                "a bone turns in its parent's plane, so it is never 3D",
            )
            .at(THREE_D)
            .under(Place::of_layer(&layer.id))
            .expected(format!(
                "no `{THREE_D}` on a bone; a 3D pivot carries 3D layers"
            )));
        }
    }
    let index = |id: &str| layers.iter().position(|layer| layer.id == id);
    let mut found: Vec<Chain> = Vec::new();
    for (lower, layer) in layers.iter().enumerate() {
        let Some(ik) = &layer.ik else {
            continue;
        };
        let place = |d: Diagnostic| d.under(Place::of_layer(&layer.id));
        let upper = layer
            .parent
            .as_deref()
            .and_then(index)
            .filter(|&p| matches!(layers[p].content, Content::Bone(_)))
            .ok_or_else(|| {
                place(
                    Diagnostic::new(
                        Kind::Conflict,
                        format!(
                            "`{IK}` turns a bone and its parent bone, and `{}` has no parent bone",
                            layer.id
                        ),
                    )
                    .at(IK)
                    .expected(format!(r#"`{IK}` on a bone whose "{PARENT}" is a bone"#)),
                )
            })?;
        let chain = Chain { lower, upper, ik };
        reached(layers, &chain, &ik.target, "target").map_err(|e| place(e.at(IK)))?;
        if let Some(pole) = &ik.pole {
            reached(layers, &chain, pole, POLE).map_err(|e| place(e.at(IK)))?;
        }
        if let Some(other) = found.iter().find(|c| {
            [c.lower, c.upper]
                .iter()
                .any(|b| *b == lower || *b == upper)
        }) {
            return Err(place(
                Diagnostic::new(
                    Kind::Conflict,
                    format!(
                        "`{}` already turns a bone of this chain",
                        layers[other.lower].id
                    ),
                )
                .at(IK)
                .expected(format!("each bone in one `{IK}` chain at most")),
            ));
        }
        for bone in [upper, lower] {
            solver_writes_alone(&layers[bone], &layer.id, context)?;
        }
        if ik.stretch {
            stays_straight(layers, &chain, context)?;
        }
        found.push(chain);
    }
    solve_order(layers, &found)?;
    camera_off_chains(layers, &found)?;
    rides_off_chains(layers, &found)
}

/// No layer that rides an outline moves with a bone a chain turns, nor
/// does the outline's layer ([D158]): rides are placed before any chain
/// is solved, so that a chain may reach for a layer that rides.
///
/// [D158]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md
fn rides_off_chains(layers: &[Layer], chains: &[Chain]) -> Result<()> {
    let turned = |k: usize| chains.iter().any(|c| c.upper == k || c.lower == k);
    for (i, layer) in layers.iter().enumerate() {
        let Some(along) = &layer.along else {
            continue;
        };
        // Validation has checked that the outline's layer is in the list.
        let ridden = layers.iter().position(|l| l.id == along.layer);
        let placed = ancestry(layers, i)
            .skip(1)
            .chain(ridden.into_iter().flat_map(|r| ancestry(layers, r)));
        if let Some(bone) = placed.into_iter().find(|&k| turned(k)) {
            return Err(Diagnostic::new(
                Kind::Conflict,
                format!(
                    "`{}` rides `{}/{}`, whose place depends on `{}`, which `{IK}` turns, and a \
                     ride is placed before any chain is solved",
                    layer.id, along.layer, along.item, layers[bone].id
                ),
            )
            .at(ALONG)
            .under(Place::of_layer(&layer.id))
            .expected("an outline whose layer, and a rider whose parents, no chain turns"));
        }
    }
    Ok(())
}

/// No camera moves with a bone a chain turns: the camera is placed first,
/// to know where every layer is seen from, before any chain is solved.
fn camera_off_chains(layers: &[Layer], chains: &[Chain]) -> Result<()> {
    for (i, layer) in layers.iter().enumerate() {
        if !matches!(layer.content, Content::Camera(_)) {
            continue;
        }
        if let Some(bone) =
            ancestry(layers, i).find(|&k| chains.iter().any(|c| c.upper == k || c.lower == k))
        {
            return Err(Diagnostic::new(
                Kind::Conflict,
                format!(
                    "the camera `{}` moves with `{}`, which `{IK}` turns, and a camera is placed \
                     before any chain is solved",
                    layer.id, layers[bone].id
                ),
            )
            .at(PARENT)
            .under(Place::of_layer(&layer.id))
            .expected("a camera parented to a layer no chain turns, such as a pivot"));
        }
    }
    Ok(())
}

/// The layer `id`, which a chain reaches for as its `what`, is in the list
/// and does not move with the chain.
fn reached(layers: &[Layer], chain: &Chain, id: &str, what: &str) -> Result<()> {
    let Some(at) = layers.iter().position(|layer| layer.id == id) else {
        return Err(Diagnostic::unknown(
            "layer id",
            id,
            layers.iter().map(|l| l.id.as_str()),
        ));
    };
    match ancestry(layers, at).any(|k| k == chain.upper) {
        true => Err(Diagnostic::new(
            Kind::Invalid,
            format!(
                "the {what} `{id}` moves with the chain it turns, so the chain would chase itself"
            ),
        )
        .expected(format!(
            "a {what} that is not `{}`, `{}` or a layer under them",
            layers[chain.upper].id, layers[chain.lower].id
        ))),
        false => Ok(()),
    }
}

/// Layer `i` and each of its parents in turn, up to the top of the list.
fn ancestry(layers: &[Layer], i: usize) -> impl Iterator<Item = usize> + '_ {
    std::iter::successors(Some(i), move |&k| {
        let parent = layers[k].parent.as_deref()?;
        layers.iter().position(|layer| layer.id == parent)
    })
    .take(layers.len())
}

/// The bone `layer` of the chain on `by` neither sets nor animates what the
/// solver writes on it.
fn solver_writes_alone(layer: &Layer, by: &str, context: &Context) -> Result<()> {
    match writer(layer, &SOLVED, context) {
        None => Ok(()),
        Some(written) => Err(written
            .diagnostic(format!(
                "the `{IK}` on `{by}` turns and stretches `{}`, so `{}` would have two writers",
                layer.id, written.name
            ))
            .expected(format!(
                "no `rotate` or `scale` on `{}`; turn or scale its parent instead",
                layer.id
            ))
            .under(Place::of_layer(&layer.id))),
    }
}

/// A stretching chain lays its lower joint on its upper bone's axis and
/// may straighten, so stretching along the upper bone never skews the
/// lower.
fn stays_straight(layers: &[Layer], chain: &Chain, context: &Context) -> Result<()> {
    let (upper, lower) = (&layers[chain.upper], &layers[chain.lower]);
    let place = |d: Diagnostic| d.under(Place::of_layer(&lower.id));
    let expected = format!(
        "the lower bone resting on `{}`'s axis, e.g. \"at\":\"<length> 0\"",
        upper.id
    );
    if let Content::Bone(Bone {
        limit: Some(limit), ..
    }) = lower.content
        && !limit.holds(0.0)
    {
        return Err(place(
            Diagnostic::new(
                Kind::Conflict,
                format!(
                    "`{STRETCH}` straightens `{}`, which its limit keeps bent",
                    lower.id
                ),
            )
            .at(IK)
            .expected("a limit that holds 0, or no `stretch`"),
        ));
    }
    for (bone, prop) in [(lower, JOINT[0]), (upper, JOINT[1])] {
        if let Some(written) = writer(bone, &[prop], context).filter(|w| w.animates) {
            return Err(written
                .diagnostic(format!(
                    "`{STRETCH}` on `{}` needs its joint held still, and `{}` moves `{}`",
                    lower.id, bone.id, written.name
                ))
                .expected(expected)
                .under(Place::of_layer(&bone.id)));
        }
    }
    // Bones have empty boxes, so `at` resolves in a box at the origin.
    let rest = |layer: &Layer, prop: Prop| {
        layer
            .rest(prop, Rect::ZERO, Rect::ZERO)
            .as_point()
            .expect("a point property")
    };
    let ([_, joint], [_, anchor]) = (rest(lower, Prop::POSITION), rest(upper, Prop::ANCHOR));
    match joint == anchor {
        true => Ok(()),
        false => Err(place(
            Diagnostic::new(
                Kind::Conflict,
                format!(
                    "`{STRETCH}` stretches `{}` along its length, and `{}` rests off that axis",
                    upper.id, lower.id
                ),
            )
            .at(IK)
            .expected(expected),
        )),
    }
}

/// Where a layer writes one of a set of properties.
struct Written {
    /// The property's or track's name, or the preset key.
    name: String,
    /// The key it is under, if any.
    under: Option<&'static str>,
    /// It changes over time, not only rests.
    animates: bool,
}

impl Written {
    fn diagnostic(&self, message: String) -> Diagnostic {
        let conflict = Diagnostic::new(Kind::Conflict, message);
        match self.under {
            Some(key @ (IN | OUT)) => conflict.at(key),
            Some(under) => conflict.at(self.name.as_str()).under(under),
            None => conflict.at(self.name.as_str()),
        }
    }
}

/// The first place `layer` sets or animates one of `props`: a resting
/// value, an `anim` track, or its `in` or `out` preset.
fn writer(layer: &Layer, props: &[Prop], context: &Context) -> Option<Written> {
    let rests = layer
        .values
        .iter()
        .find(|(prop, _)| props.contains(prop))
        .map(|(prop, _)| Written {
            name: prop.name().to_owned(),
            under: None,
            animates: false,
        });
    let tracks = || {
        layer
            .anim
            .iter()
            .find(|track| props.contains(&track.target.prop))
            .map(|track| Written {
                name: track.target.name().to_owned(),
                under: Some(ANIM),
                animates: true,
            })
    };
    let presets = || {
        [(IN, &layer.enter), (OUT, &layer.exit)]
            .into_iter()
            .find_map(|(key, behaviour)| {
                let spec = lookup(context.shared.presets, &behaviour.as_ref()?.preset)?;
                spec.props
                    .iter()
                    .find(|(target, _)| props.contains(&target.prop))
                    .map(|(target, _)| Written {
                        name: target.name().to_owned(),
                        under: Some(key),
                        animates: true,
                    })
            })
    };
    rests.or_else(tracks).or_else(presets)
}

/// The chains can be solved one after another: none reaches, through its
/// target, its pole or its upper bone's parents, for a bone that a chain
/// solved after it turns, in a circle.
fn solve_order(layers: &[Layer], chains: &[Chain]) -> Result<()> {
    // `needs[k]` lists the chains whose bones chain `k` reads.
    let turned_by = |k: usize| chains.iter().position(|c| c.upper == k || c.lower == k);
    let needs: Vec<Vec<usize>> = chains
        .iter()
        .map(|chain| {
            let mut reads: Vec<usize> = Vec::new();
            let starts = [Some(chain.ik.target.as_str()), chain.ik.pole.as_deref()]
                .into_iter()
                .flatten()
                .filter_map(|id| layers.iter().position(|l| l.id == id))
                .chain(
                    layers[chain.upper]
                        .parent
                        .as_deref()
                        .and_then(|id| layers.iter().position(|l| l.id == id)),
                );
            for start in starts {
                reads.extend(ancestry(layers, start).filter_map(turned_by));
            }
            reads
        })
        .collect();
    // Depth-first search for a circle; each chain is finished once.
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        Open,
        Done,
    }
    fn visit(k: usize, needs: &[Vec<usize>], marks: &mut [Mark]) -> Option<usize> {
        match marks[k] {
            Mark::Done => return None,
            Mark::Open => return Some(k),
            Mark::New => {}
        }
        marks[k] = Mark::Open;
        for &n in &needs[k] {
            if let Some(circle) = visit(n, needs, marks) {
                return Some(circle);
            }
        }
        marks[k] = Mark::Done;
        None
    }
    let mut marks = vec![Mark::New; chains.len()];
    for k in 0..chains.len() {
        if let Some(circle) = visit(k, &needs, &mut marks) {
            let lower = &layers[chains[circle].lower].id;
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!("`{IK}` on `{lower}` reaches, through other chains, for a bone it turns"),
            )
            .at(IK)
            .under(Place::of_layer(lower))
            .expected("chains whose targets and poles never move with a chain that reaches back"));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/validate/rig.rs"]
mod tests;
