//! Where an object is and how it mixes: its transform, its opacity, its
//! blend mode and its shadow. The file measures px with y up and turns
//! against the clock; the model has y down and turns with it.

use std::f64::consts::PI;

use super::{Lowering, Stage, group_of};
use crate::channel::{Channel, Kind as Moves};
use crate::layered::groups;
use crate::model::{BlendMode, Child, Color, Layer, Property, Stream, Value};
use crate::motn::model::Node;
use crate::timeline;

/// The parameters of every object.
const POSITION: [u64; 3] = [1, 100, 101];
const SCALE: [u64; 3] = [1, 100, 105];
const ANCHOR: [u64; 3] = [1, 100, 107];
const TURN: [u64; 3] = [1, 100, 109];
const OPACITY: [u64; 3] = [1, 200, 202];
const BLEND: [u64; 3] = [1, 200, 203];
const SHADOW: [u64; 2] = [1, 208];

/// Whether a group is cut to a size of its own, and that size.
const CUT: [u64; 2] = [2, 301];
const CUT_SIZE: [[u64; 2]; 2] = [[2, 302], [2, 303]];

/// `path` and the parameter `id` under it.
pub(super) fn under(path: &[u64], id: u64) -> Vec<u64> {
    path.iter().copied().chain([id]).collect()
}

/// Where the origin of an object is in the space of its layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Own {
    /// At the layer's own.
    Origin,
    /// In the middle of the picture it shows, of this size.
    Middle([f64; 2]),
}

/// How an object is moved.
pub(super) struct Moved {
    pub(super) children: Vec<Child>,
    /// It is where it would be without.
    pub(super) is_rest: bool,
    /// It is, or hangs from something, out of the frame's plane.
    pub(super) deep: bool,
}

/// Whether the group `node` states a blend mode, which makes it a picture by
/// itself, and something in it has one that must not reach past that. A
/// group that states none lets it through.
pub(super) fn is_apart(node: &Node) -> bool {
    fn mixes(node: &Node) -> bool {
        node.children.iter().any(|inner| {
            let mode = inner.param(&BLEND).map(|param| {
                let mode = param.value.as_ref().and_then(|track| track.fixed());
                mode.or(param.default).unwrap_or(0.0)
            });
            match mode {
                Some(mode) => mode != 0.0,
                None => mixes(inner),
            }
        })
    }
    node.param(&BLEND).is_some() && mixes(node)
}

impl<'p> Lowering<'p> {
    /// The three sides of the parameter `path` of `node`.
    fn sides(&mut self, node: &'p Node, path: &[u64; 3], usual: f64) -> [Channel; 3] {
        [1, 2, 3].map(|side| self.number(node, &under(path, side), usual))
    }

    /// The transform of `node` on `stage`, whose layer has its origin at
    /// `own`.
    pub(super) fn transform(&mut self, node: &'p Node, stage: &Stage, own: Own) -> Moved {
        let at = self.sides(node, &POSITION, 0.0);
        let scale = self.sides(node, &SCALE, 1.0);
        let turn = self.sides(node, &TURN, 0.0);
        let anchor = self.sides(node, &ANCHOR, 0.0);
        let still = |channels: &[Channel], value: f64| {
            channels.iter().all(|side| side.still() == Some(value))
        };
        let flat = still(&turn[..2], 0.0) && still(&at[2..], 0.0) && still(&anchor[2..], 0.0);
        let deep = stage.deep || !flat;
        if !flat {
            self.note_file("depth: how far off it is seen from, which the file leaves to the application (the usual view)");
        }
        // What only shows the object again moves it by itself.
        let (at, scale, turn, anchor) = match stage.bare {
            true => (level(0.0), level(1.0), level(0.0), level(0.0)),
            false => (at, scale, turn, anchor),
        };
        let [home_x, home_y] = stage.home;
        let aligned = match stage.bare {
            true => None,
            false => self.aligned(node),
        };
        let follows = [1, 2].iter().any(|side| {
            self.measured
                .contains_key(&(node.place, under(&POSITION, *side)))
        });
        let is_rest = aligned.is_none()
            && !follows
            && still(&at, 0.0)
            && still(&scale, 1.0)
            && still(&turn, 0.0)
            && still(&anchor, 0.0);
        let (unit, middle) = match own {
            Own::Origin => ([1.0; 2], 0.0),
            Own::Middle(size) => (size, 0.5),
        };
        let anchor = [
            anchor[0].scaled(1.0 / unit[0], middle),
            anchor[1].scaled(-1.0 / unit[1], middle),
            anchor[2].scaled(-1.0 / unit[1], 0.0),
        ];
        let anchor = self.stream(&[&anchor[0], &anchor[1], &anchor[2]], Moves::Along, vector);
        let mut children: Vec<Child> = vec![Property::new("ADBE Anchor Point", anchor).into()];
        let at = [
            at[0].scaled(1.0, home_x),
            at[1].scaled(-1.0, home_y),
            at[2].scaled(-1.0, 0.0),
        ];
        let mut position = self.position(&at, deep);
        if let Some(whole) = position.first_mut()
            && !stage.bare
        {
            let parts = [
                (under(&POSITION, 1), [1.0, home_x]),
                (under(&POSITION, 2), [-1.0, home_y]),
            ];
            let mut joined = whole.clone();
            if self.measure(node, &parts, &mut joined) || aligned.is_some() {
                if let Child::Property(property) = &mut joined {
                    property.expression = aligned.or(property.expression.take());
                    property.separated = false;
                    property.hidden = false;
                }
                // The sides are worked out together.
                position = vec![joined];
            } else {
                *whole = self.marked(node, &POSITION, joined);
            }
        }
        children.extend(position);
        if !still(&scale, 1.0) {
            let scale = self.stream(&[&scale[0], &scale[1], &scale[2]], Moves::Numbers, vector);
            children.push(self.marked(node, &SCALE, Property::new("ADBE Scale", scale)));
        }
        // Seen from behind and upside down, a turn about the x axis stays
        // what it is and the others go the other way.
        let axes = [
            ("ADBE Rotate X", 1.0),
            ("ADBE Rotate Y", -1.0),
            ("ADBE Rotate Z", -1.0),
        ];
        let turns = turn.iter().filter(|side| side.still() != Some(0.0)).count();
        if turns > 1 {
            self.note(
                node,
                "the order it is turned about its axes in, which the file does not state (x, y, z)",
            );
        }
        for (side, (name, sense)) in turn.iter().zip(axes) {
            if side.still() != Some(0.0) {
                let degrees = side.scaled(sense * 180.0 / PI, 0.0);
                let degrees = self.stream(&[&degrees], Moves::Numbers, number);
                children.push(Property::new(name, degrees).into());
            }
        }
        Moved {
            children,
            is_rest,
            deep,
        }
    }

    /// The position `at`, in px of the stage; each side keeps its own keys.
    fn position(&mut self, at: &[Channel; 3], deep: bool) -> Vec<Child> {
        let still = [at[0].still(), at[1].still(), at[2].still()];
        if let [Some(x), Some(y), Some(z)] = still {
            return vec![timeline::property(
                "ADBE Position",
                Value::Vector3([x, y, z]),
            )];
        }
        let mut whole = Property::new(
            "ADBE Position",
            Stream::Static(Value::Vector3([
                at[0].at(0.0),
                at[1].at(0.0),
                at[2].at(0.0),
            ])),
        );
        whole.separated = true;
        whole.hidden = true;
        let mut made: Vec<Child> = vec![whole.into()];
        let names = ["ADBE Position_0", "ADBE Position_1", "ADBE Position_2"];
        for (side, name) in at.iter().zip(names).take(if deep { 3 } else { 2 }) {
            let side = self.stream(&[side], Moves::Numbers, number);
            made.push(Property::new(name, side).into());
        }
        made
    }

    /// How much of `node` shows over time.
    pub(super) fn opacity(&mut self, node: &'p Node) -> Channel {
        self.number(node, &OPACITY, 1.0)
    }

    /// The size the group `node` is cut to, when it is.
    pub(super) fn cut(&mut self, node: &'p Node) -> Option<[f64; 2]> {
        if self.fixed(node, &CUT, 0.0) == 0.0 {
            return None;
        }
        let sides = CUT_SIZE.map(|path| self.fixed(node, &path, 0.0));
        sides.iter().all(|side| *side >= 1.0).then_some(sides)
    }

    /// Whether something is done to the group `node`, as visible as
    /// `opacity` says, that takes all of it at once.
    pub(super) fn is_whole(&mut self, node: &'p Node, opacity: &Channel) -> bool {
        opacity.still() != Some(1.0)
            || node.param(&BLEND).is_some()
            || self.is_on(node, &SHADOW)
            || node.masks.iter().any(|mask| mask.enabled)
            || self.cut(node).is_some()
    }

    /// `layer`, which draws `node`, moved, cut and mixed as that is.
    pub(super) fn finished(
        &mut self,
        node: &'p Node,
        mut layer: Layer,
        stage: &Stage,
        own: Own,
    ) -> Layer {
        let moved = self.transform(node, stage, own);
        layer.switches.three_d = moved.deep;
        let own_opacity = self.opacity(node);
        let own_blend = self.blend(node);
        let (opacity, blend) = match stage.bare {
            true => (Channel::Still(1.0), BlendMode::Normal),
            false => (own_opacity, own_blend),
        };
        let transform = group_of(&mut layer, groups::TRANSFORM);
        transform.children = moved.children;
        let is_set = !stage.bare && self.slots.sets(&(node.place, OPACITY.to_vec()));
        if opacity.still() != Some(1.0) || is_set {
            let shown = self.stream(&[&opacity], Moves::Numbers, number);
            let shown = timeline::shown_at(shown);
            transform.children.push(match is_set {
                true => self.marked(node, &OPACITY, shown),
                false => shown,
            });
        }
        layer.blend_mode = blend;
        let masks = self.masks(node, own);
        if !masks.is_empty() {
            group_of(&mut layer, groups::MASKS).children = masks;
        }
        if let Some(shadow) = self.shadow(node) {
            group_of(&mut layer, groups::EFFECTS).children.push(shadow);
        }
        layer
    }

    /// The blend mode of `node`.
    fn blend(&mut self, node: &'p Node) -> BlendMode {
        if node.param(&BLEND).is_none() {
            return BlendMode::Normal;
        }
        let code = self.fixed(node, &BLEND, 0.0);
        timeline::blend(|own, _| f64::from(own) == code).unwrap_or_else(|| {
            self.note(node, format!("the blend mode {code} (drawn as normal)"));
            BlendMode::Normal
        })
    }

    /// The shadow `node` casts, when it does.
    fn shadow(&mut self, node: &'p Node) -> Option<Child> {
        if !self.is_on(node, &SHADOW) {
            return None;
        }
        let [opacity, distance, blur, angle] =
            [(211, 0.75), (212, 5.0), (213, 5.0), (214, 1.75 * PI)]
                .map(|(id, usual)| self.fixed(node, &under(&SHADOW, id), usual));
        let black = Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        let color = self.color(node, &under(&SHADOW, 210), black);
        Some(self.cast(color, opacity, angle, distance, blur))
    }

    /// The shadow in `color` as far as `opacity` shows it, `distance` px
    /// away at `angle` against the clock from the right.
    pub(super) fn cast(
        &mut self,
        color: Color,
        opacity: f64,
        angle: f64,
        distance: f64,
        blur: f64,
    ) -> Child {
        self.note_file("how soft a shadow is, whose blur has no stated unit (taken as px)");
        let from_top = (90.0 - angle.to_degrees()).rem_euclid(360.0);
        timeline::shadow(color, opacity * 100.0, from_top, distance, blur).into()
    }

    /// The colour of the parameter of `node` that `path` leads to, when only
    /// one can be used.
    pub(super) fn color(&mut self, node: &'p Node, path: &[u64], usual: Color) -> Color {
        let [r, g, b] = [(1, usual.r), (2, usual.g), (3, usual.b)]
            .map(|(id, usual)| self.fixed(node, &under(path, id), usual).clamp(0.0, 1.0));
        Color { r, g, b, a: 1.0 }
    }
}

/// Three sides that stay at `value`.
fn level(value: f64) -> [Channel; 3] {
    [const { Channel::Still(0.0) }; 3].map(|_| Channel::Still(value))
}

/// The number of one channel.
pub(super) fn number(v: &[f64]) -> Value {
    Value::Number(v[0])
}

/// The point of three channels.
fn vector(v: &[f64]) -> Value {
    Value::Vector3([v[0], v[1], v[2]])
}
