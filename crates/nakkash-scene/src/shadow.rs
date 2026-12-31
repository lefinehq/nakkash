//! What casts shadows on a canvas at one moment ([D488]): while one of its
//! lights casts them, each of its spheres and flat rects in space that
//! shows, whole as its box, whatever masks it.
//!
//! [D488]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D488-a-spot-light-casts-shadows.md

use glam::DMat4;
use nakkash_format::Value;
use nakkash_format::property::Prop;
use nakkash_format::value::ValueType;

use crate::graph::NodeContent;
use crate::state::{ContentState, NodeState};
use crate::{Light, Node};

/// Something that keeps light from what is behind it, at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caster {
    /// From its own space to its composition's.
    pub world: DMat4,
    /// What it is there.
    pub form: Form,
    /// How opaque it is.
    pub opacity: f64,
}

/// What a caster is in its own space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Form {
    /// A sphere round the origin.
    Sphere {
        /// Its radius, in px.
        radius: f64,
        /// The part of it there is: from where to where round its Y axis,
        /// in degrees.
        sweep: [f64; 2],
    },
    /// A flat box from the origin, right and down.
    Rect {
        /// How wide and how high it is, in px.
        size: [f64; 2],
        /// How round its corners are, in px.
        corner: f64,
    },
}

impl Caster {
    /// What `node` casts a shadow as; `None` when it casts none: it does not
    /// show, is not in space, is bent or is no sphere or rect.
    pub fn of(node: &NodeState) -> Option<Caster> {
        let world = node.space?;
        let number = |prop: Prop| node.number(prop);
        let form = match &node.content {
            ContentState::Sphere => Form::Sphere {
                radius: number(Prop::RADIUS),
                sweep: [Prop::SWEEP_START, Prop::SWEEP_END].map(number),
            },
            ContentState::Rect(rect)
                if number(Prop::EXTRUDE) <= 0.0 && number(Prop::ROLL) == 0.0 =>
            {
                Form::Rect {
                    size: [rect.width, rect.height],
                    corner: rect.radius,
                }
            }
            _ => return None,
        };
        let [.., alpha] = match &node.content {
            ContentState::Sphere => node.get(Prop::COLOR).as_color().expect("a colour property"),
            _ => node.fill,
        };
        let opacity = (number(Prop::OPACITY) * alpha).clamp(0.0, 1.0);
        (node.visible() && opacity > 0.0).then_some(Caster {
            world,
            form,
            opacity,
        })
    }

    /// Whether `node` may be one.
    pub(crate) fn may_be(node: &Node) -> bool {
        let solid = matches!(
            node.content,
            NodeContent::Sphere { .. } | NodeContent::Rect(_)
        );
        solid && node.three_d && !node.hidden
    }
}

/// What casts shadows of `nodes` in the light of `lights`: none, where none
/// of those casts any.
pub(crate) fn casters<'a>(
    lights: &[Light],
    nodes: impl IntoIterator<Item = &'a NodeState>,
) -> Vec<Caster> {
    match lights.iter().any(|light| light.shadow > 0.0) {
        true => nodes.into_iter().filter_map(Caster::of).collect(),
        false => Vec::new(),
    }
}

/// Whether `node` is a light that casts shadows at some time: its strength of
/// them rests or goes above 0.
pub(crate) fn may_cast(node: &Node) -> bool {
    let light = matches!(node.content, NodeContent::Light(_));
    light && !node.hidden && {
        let shadow = &node.tracks[Prop::SHADOW.index()];
        !shadow.is_constant() || shadow.sample(0.0, ValueType::Number) != Value::Number(0.0)
    }
}

/// Whether a light whose values are `values` casts shadows.
pub(crate) fn casts(values: &[Value]) -> bool {
    values[Prop::SHADOW.index()]
        .as_number()
        .is_some_and(|s| s > 0.0)
}

#[cfg(test)]
#[path = "../tests/unit/shadow.rs"]
mod tests;
