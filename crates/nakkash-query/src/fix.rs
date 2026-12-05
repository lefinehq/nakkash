//! Fix hints for the layout rules: the one edit that brings every frame a
//! layer shows into a rule's aim.
//!
//! A fix is an edit line that applies as printed and clears the finding it
//! is printed on ([D102]). It moves the layer in the key that places it,
//! `at` or `position`, in that key's own coordinates, and it is given only
//! when one such edit moves every visible frame by the same amount on the
//! canvas: when the transform of the layer's parents keeps its scale and
//! turn, whatever its translation does. Text larger than the aim is scaled
//! to fit as well, in the same line, since moving cannot bring it in.
//!
//! [D102]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d102-a-fix-line-applies-as-printed-and-clears-its-finding

use crate::rules::{EPSILON, Rule, axis_amount, shift};
use kurbo::{Affine, Point, Rect, Vec2};
use nakkash_format::key::AT;
use nakkash_format::property::Prop;
use nakkash_format::shorthand::{Coord, Position};
use nakkash_format::{Address, Layer, fmt_num};
use nakkash_scene::{CompGraph, Node, SceneGraph};

/// What a layer covers on the canvas over the frames a fix must move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Sweep {
    /// The box it covers over the frames.
    pub bounds: Rect,
    /// The box its anchor covers over the frames: what it scales about.
    pub anchors: Rect,
    /// Its widest and its tallest box at any one of the frames, before its
    /// masks cut it: what tells a backdrop from a prop ([`Sweep::bleeds`]).
    pub largest: Vec2,
    /// Whether a box of it larger than an area is bleed on purpose, as a
    /// backdrop's is, rather than cut, as words are.
    pub bleeds: bool,
}

impl Sweep {
    /// The sweep of one frame: the box `bounds` that can show, of the box
    /// `whole` that draws before masks cut it, with its anchor at `anchor`.
    pub fn of(bounds: Rect, whole: Rect, anchor: Point, bleeds: bool) -> Sweep {
        Sweep {
            bounds,
            anchors: Rect::from_points(anchor, anchor),
            largest: Vec2::new(whole.width(), whole.height()),
            bleeds,
        }
    }

    /// The sweep after also covering `other`.
    pub fn and(self, other: Sweep) -> Sweep {
        Sweep {
            bounds: self.bounds.union(other.bounds),
            anchors: self.anchors.union(other.anchors),
            largest: Vec2::new(
                self.largest.x.max(other.largest.x),
                self.largest.y.max(other.largest.y),
            ),
            bleeds: self.bleeds && other.bleeds,
        }
    }

    /// A box that holds the sweep once every frame is scaled by `k` about
    /// its own anchor: each frame's edges move towards its anchor, so the
    /// edges of the whole lie between those of the boxes and those of the
    /// anchors, `k` of the way from the anchors.
    pub fn scaled(self, k: f64) -> Sweep {
        let between = |a: f64, b: f64| (1.0 - k) * a + k * b;
        Sweep {
            bounds: Rect::new(
                between(self.anchors.x0, self.bounds.x0),
                between(self.anchors.y0, self.bounds.y0),
                between(self.anchors.x1, self.bounds.x1),
                between(self.anchors.y1, self.bounds.y1),
            ),
            largest: self.largest * k,
            ..self
        }
    }

    /// Whether the sweep, moved by `by` on the canvas, lies in `area`: on
    /// each axis inside it, or bleeding past it on both sides.
    fn lands(&self, by: Vec2, area: Rect) -> bool {
        let moved = self.bounds + by;
        let lies = |moved: (f64, f64), largest: f64, area: (f64, f64)| {
            (self.bleeds && largest > area.1 - area.0 + EPSILON)
                || axis_amount(moved, area, false).is_none()
        };
        lies((moved.x0, moved.x1), self.largest.x, (area.x0, area.x1))
            && lies((moved.y0, moved.y1), self.largest.y, (area.y0, area.y1))
    }
}

/// The transform a layer's placement is read through, over the frames
/// seen so far: its parents' transform to the canvas, without its
/// translation. A parent that only moves keeps it; one that scales or
/// turns does not.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Frame {
    /// No visible frame yet.
    Unseen,
    /// The same scale and turn at every visible frame.
    Steady(Affine),
    /// Its scale or turn changes, so no single edit moves every frame by
    /// the same amount.
    Turning,
}

impl Frame {
    /// The frame after also seeing the parents' transform `parent`.
    pub fn and(self, parent: Affine) -> Frame {
        let [a, b, c, d, _, _] = parent.as_coeffs();
        let linear = Affine::new([a, b, c, d, 0.0, 0.0]);
        match self {
            Frame::Unseen => Frame::Steady(linear),
            Frame::Steady(seen) if same(seen, linear) => self,
            Frame::Steady(_) | Frame::Turning => Frame::Turning,
        }
    }
}

/// Whether two transforms agree up to float noise.
fn same(a: Affine, b: Affine) -> bool {
    a.as_coeffs()
        .iter()
        .zip(b.as_coeffs())
        .all(|(x, y)| (x - y).abs() < EPSILON)
}

/// The edit that brings `sweep` into `rule`'s aim, else into its area, for
/// the layer at `address`: the layer as the scene writes it, its node and
/// the composition it sits in. `None` when no one edit does, or nothing
/// needs to move.
pub(crate) fn hint(
    rule: &Rule,
    sweep: Sweep,
    frame: Frame,
    address: &Address,
    (layer, (node, comp)): (&Layer, (&Node, &CompGraph)),
    graph: &SceneGraph,
) -> Option<String> {
    let Frame::Steady(linear) = frame else {
        return None;
    };
    let (area, aim) = (rule.areas)(graph);
    let scale = Scale::to_fit(sweep, aim, layer, node);
    let sweep = sweep.scaled(scale.map_or(1.0, |s| s.factor));
    let Vec2 { x: dx, y: dy } = shift(sweep.bounds, area, aim);
    let wanted = linear.inverse() * Point::new(dx, dy);
    if !(wanted.x.is_finite() && wanted.y.is_finite()) {
        return None;
    }
    // Moving the placement cannot shift an axis that does not follow it; a
    // turned parent mixes the axes, so then both must follow.
    let (follows_x, follows_y) = node.follows_at;
    let [_, b, c, ..] = linear.as_coeffs();
    if (b.abs() > EPSILON || c.abs() > EPSILON) && !(follows_x && follows_y) {
        return None;
    }
    let placement = Placement::of(layer, node, comp);
    let moves = [(wanted.x, follows_x), (wanted.y, follows_y)];
    let choices = moves
        .iter()
        .zip(placement.resolved())
        .map(|(&(delta, follows), from)| choices(from, delta, follows))
        .collect::<Vec<_>>();
    // The edit as printed moves the layer by its printed numbers: the
    // first choice that lands in the aim, else the first in the area.
    let by = |coords: [Option<f64>; 2]| {
        let [x, y] = [0, 1].map(|i| coords[i].map_or(0.0, |c| c - placement.resolved()[i]));
        linear * Point::new(x, y) - Point::ORIGIN
    };
    let pairs = || {
        choices[0]
            .iter()
            .flat_map(|&x| choices[1].iter().map(move |&y| [x, y]))
    };
    let moved = [aim, area]
        .into_iter()
        .find_map(|target| pairs().find(|&pair| sweep.lands(by(pair), target)))?;
    let mut keys = Vec::new();
    if moved.iter().any(Option::is_some) {
        keys.push(placement.edit(moved));
    }
    if let Some(scale) = scale {
        keys.push(format!("{}={}", Prop::SCALE.name(), fmt_num(scale.written)));
    }
    (!keys.is_empty()).then(|| format!("{address} {}", keys.join(" ")))
}

/// The numbers an axis of the placement may be printed as after moving
/// `delta` from `from`: `None` keeps it as written. Printed numbers have
/// two decimals, so a moved axis may be rounded to the nearest, down or
/// up, whichever lands; an axis that does not follow the placement stays.
fn choices(from: f64, delta: f64, follows: bool) -> Vec<Option<f64>> {
    if !follows || delta.abs() < EPSILON {
        return vec![None];
    }
    let to = from + delta;
    let mut printed = vec![
        Some(hundredths(to, f64::round)),
        Some(hundredths(to, f64::floor)),
        Some(hundredths(to, f64::ceil)),
    ];
    printed.dedup();
    printed
}

/// `v` to two decimals by `round`, as numbers are printed.
fn hundredths(v: f64, round: fn(f64) -> f64) -> f64 {
    round(v * 100.0) / 100.0
}

/// The key that places a layer, and where it puts the layer's anchor in
/// its parent's coordinates.
enum Placement {
    /// `at`, resolved in its parent's box or its composition's canvas,
    /// `extent` across.
    At {
        /// As written.
        at: Position,
        /// The width and height its keywords resolve in.
        extent: (f64, f64),
    },
    /// `position`: an exact point in the parent's own coordinates.
    Position([f64; 2]),
}

impl Placement {
    /// How `layer`, drawn as `node` in `comp`, is placed: by the
    /// `position` it writes, else by its `at`.
    fn of(layer: &Layer, node: &Node, comp: &CompGraph) -> Placement {
        if let Some(point) = layer.value(Prop::POSITION).and_then(|v| v.as_point()) {
            return Placement::Position(point);
        }
        // `at` keywords resolve in the parent's box, or on the canvas of the
        // composition the layer sits in.
        let extent = node.parent.map_or((comp.width, comp.height), |p| {
            let parent = comp.nodes[p].bounds;
            (parent.width(), parent.height())
        });
        Placement::At {
            at: layer.at,
            extent,
        }
    }

    /// Its coordinate on each axis, in px of the parent's coordinates, from
    /// the origin its key measures from.
    fn resolved(&self) -> [f64; 2] {
        match self {
            Placement::At { at, extent } => [at.x.resolve(extent.0), at.y.resolve(extent.1)],
            Placement::Position(point) => *point,
        }
    }

    /// The `key=value` that puts the layer at `moved`, axis by axis; an
    /// axis that does not move keeps what it wrote, so `center` stays
    /// `center`.
    fn edit(&self, moved: [Option<f64>; 2]) -> String {
        match self {
            Placement::At { at, .. } => {
                let coord = |c: Coord, to: Option<f64>| to.map_or(c, Coord::Px);
                let (x, y) = (coord(at.x, moved[0]), coord(at.y, moved[1]));
                format!("{AT}=\"{x} {y}\"")
            }
            Placement::Position([x, y]) => {
                let (x, y) = (moved[0].unwrap_or(*x), moved[1].unwrap_or(*y));
                format!("{}=[{},{}]", Prop::POSITION.name(), fmt_num(x), fmt_num(y))
            }
        }
    }
}

/// The resting scale a fix writes so that a sweep of words fits the aim.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Scale {
    /// The value written, both axes alike.
    written: f64,
    /// How much smaller that makes the layer.
    factor: f64,
}

impl Scale {
    /// The scale that fits `sweep` into `aim`, scaled about its anchors,
    /// for a layer that does not bleed and is larger than the aim; `None`
    /// when it fits already, or when its scale is animated, differs between
    /// its axes or cannot bring it in.
    fn to_fit(sweep: Sweep, aim: Rect, layer: &Layer, node: &Node) -> Option<Scale> {
        if sweep.bleeds {
            return None;
        }
        // Scaled by k, the sweep spans (1 - k) of its anchors' span and k of its own.
        let fit = |own: f64, anchors: f64, room: f64| match own <= room + EPSILON {
            true => Some(1.0),
            false => (anchors < room).then(|| (room - anchors) / (own - anchors)),
        };
        let k = fit(sweep.bounds.width(), sweep.anchors.width(), aim.width())?.min(fit(
            sweep.bounds.height(),
            sweep.anchors.height(),
            aim.height(),
        )?);
        // The resting scale is what draws only when nothing animates it.
        let animated = layer.anim.iter().any(|t| t.target.prop == Prop::SCALE);
        if k >= 1.0 || animated || !node.tracks[Prop::SCALE.index()].is_constant() {
            return None;
        }
        let [x, y] = layer
            .value(Prop::SCALE)
            .and_then(|v| v.as_point())
            .unwrap_or([1.0, 1.0]);
        if (x - y).abs() > EPSILON {
            return None;
        }
        // Rounded down, so the printed scale is no larger than the fit.
        let written = x.signum() * hundredths(x.abs() * k, f64::floor);
        (written != 0.0).then(|| Scale {
            written,
            factor: written / x,
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/fix.rs"]
mod tests;
