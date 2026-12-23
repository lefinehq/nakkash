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
//! [D102]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D102-a-fix-line-applies-as-printed-and-clears-its-finding.md

use crate::rules::{EPSILON, Rule, axis_amount};
use kurbo::{Affine, Point, Rect, Vec2};
use nakkash_format::key::AT;
use nakkash_format::property::Prop;
use nakkash_format::shorthand::{Coord, Position};
use nakkash_format::{Address, Layer, fmt_num};
use nakkash_scene::{CompGraph, Node, SceneGraph};

/// One frame of a [`Sweep`]: where the layer is, what moves with it and
/// what does not.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Seen {
    /// Its own box on the canvas, before anything cuts it: what a move of
    /// its placement moves.
    pub bounds: Rect,
    /// The box its masks let it draw in ([`Visit::masked`]), which moves
    /// with it, or `None` when no mask limits it.
    ///
    /// [`Visit::masked`]: nakkash_scene::Visit::masked
    pub masked: Option<Rect>,
    /// The box the compositions around it and its matte let it draw in
    /// ([`Visit::clip`]), which stays where it is when the layer moves.
    ///
    /// [`Visit::clip`]: nakkash_scene::Visit::clip
    pub clip: Option<Rect>,
    /// Where its anchor is: what it scales about.
    pub anchor: Point,
}

impl Seen {
    /// The box that draws once the layer moves by `by`, before its masks
    /// cut it, as [`Visit::drawn`] measures it: `None` when its clip cuts
    /// all of it away.
    ///
    /// [`Visit::drawn`]: nakkash_scene::Visit::drawn
    fn whole(&self, by: Vec2) -> Option<Rect> {
        let moved = self.bounds + by;
        match self.clip {
            None => Some(moved),
            Some(clip) => cut(moved, [clip]),
        }
    }

    /// The part of it that can show once it moves by `by`, as
    /// [`crate::rules::shows`] measures it.
    fn shown(&self, by: Vec2) -> Option<Rect> {
        match self.masked {
            None => self.whole(by),
            Some(masked) => cut(self.bounds + by, self.clip.into_iter().chain([masked + by])),
        }
    }

    /// Its own box and its masks', with what cuts them, as they lie once the
    /// layer is scaled by `k` about its anchor.
    fn scaled(self, k: f64) -> Seen {
        let about = |r: Rect| {
            let a = self.anchor.to_vec2();
            Rect::from_points(
                ((r.origin().to_vec2() - a) * k + a).to_point(),
                ((Point::new(r.x1, r.y1).to_vec2() - a) * k + a).to_point(),
            )
        };
        Seen {
            bounds: about(self.bounds),
            masked: self.masked.map(about),
            ..self
        }
    }
}

/// `rect` cut to each of `limits`, or `None` when that leaves no area, as
/// the walk cuts a node's box.
fn cut(rect: Rect, limits: impl IntoIterator<Item = Rect>) -> Option<Rect> {
    let inside = limits
        .into_iter()
        .fold(rect, |rect, limit| rect.intersect(limit));
    (inside.width() > 0.0 && inside.height() > 0.0).then_some(inside)
}

/// What a layer covers on the canvas over the frames a fix must move: each
/// frame it was seen at, apart from one that repeats the frame before.
///
/// A fix moves the layer's own box on every frame by one amount, but not
/// what clips it, and a frame larger than an area on an axis bleeds there
/// by its own size, not by that of the others; so the move is worked out,
/// and checked, frame by frame, as the rule measures each.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sweep {
    /// The frames.
    pub frames: Vec<Seen>,
    /// Whether a box of it larger than an area is bleed on purpose, as a
    /// backdrop's is, rather than cut, as words are.
    pub bleeds: bool,
}

impl Sweep {
    /// The sweep of one frame.
    pub fn of(seen: Seen, bleeds: bool) -> Sweep {
        Sweep {
            frames: vec![seen],
            bleeds,
        }
    }

    /// Adds `other`'s frames.
    pub fn add(&mut self, other: Sweep) {
        for seen in other.frames {
            if self.frames.last() != Some(&seen) {
                self.frames.push(seen);
            }
        }
        self.bleeds &= other.bleeds;
    }

    /// The box its own boxes, cut by their masks, cover over the frames:
    /// what a scale must fit.
    fn bounds(&self) -> Option<Rect> {
        self.frames
            .iter()
            .filter_map(|seen| match seen.masked {
                None => Some(seen.bounds),
                Some(masked) => cut(seen.bounds, [masked]),
            })
            .reduce(|a, b| a.union(b))
    }

    /// The box its anchors cover over the frames.
    fn anchors(&self) -> Option<Rect> {
        self.frames
            .iter()
            .map(|seen| Rect::from_points(seen.anchor, seen.anchor))
            .reduce(|a, b| a.union(b))
    }

    /// The sweep once every frame is scaled by `k` about its own anchor.
    pub fn scaled(&self, k: f64) -> Sweep {
        Sweep {
            frames: self.frames.iter().map(|seen| seen.scaled(k)).collect(),
            bleeds: self.bleeds,
        }
    }

    /// Whether every frame, moved by `by` on the canvas, lies in `area` as
    /// the rule measures it ([`crate::rules::overshoot`]): still drawn, and
    /// on each axis inside the area or bleeding past it.
    fn lands(&self, by: Vec2, area: Rect) -> bool {
        self.frames.iter().all(|seen| {
            let (Some(whole), Some(shown)) = (seen.whole(by), seen.shown(by)) else {
                return false;
            };
            let lies = |span: (f64, f64), own: f64, area: (f64, f64)| {
                (self.bleeds && own > area.1 - area.0 + EPSILON)
                    || axis_amount(span, area, false).is_none()
            };
            lies((shown.x0, shown.x1), whole.width(), (area.x0, area.x1))
                && lies((shown.y0, shown.y1), whole.height(), (area.y0, area.y1))
        })
    }

    /// Whether every frame, moved by `by` on the canvas, stays wholly off
    /// `canvas`, where nothing of it is measured, or else lies in `area`
    /// ([`Sweep::lands`]): a frame a fix brings onto the canvas is measured
    /// there.
    fn stays_off_or_lands(&self, by: Vec2, canvas: Rect, area: Rect) -> bool {
        self.frames.iter().all(|seen| {
            let off = seen.whole(by).is_none_or(|b| {
                b.x1 <= canvas.x0 || b.y1 <= canvas.y0 || b.x0 >= canvas.x1 || b.y0 >= canvas.y1
            });
            off || Sweep {
                frames: vec![*seen],
                bleeds: self.bleeds,
            }
            .lands(by, area)
        })
    }

    /// The move on the canvas that brings every frame into `aim`, else into
    /// `area`, else nowhere, axis by axis.
    fn shift(&self, area: Rect, aim: Rect) -> Vec2 {
        let spans = |axis: usize| -> Vec<Span> {
            self.frames
                .iter()
                .filter_map(|seen| {
                    seen.shown(Vec2::ZERO)?;
                    let whole = seen.whole(Vec2::ZERO)?;
                    let clip = seen.clip.unwrap_or(Rect::new(
                        f64::NEG_INFINITY,
                        f64::NEG_INFINITY,
                        f64::INFINITY,
                        f64::INFINITY,
                    ));
                    let unclipped = match seen.masked {
                        None => seen.bounds,
                        Some(masked) => seen.bounds.intersect(masked),
                    };
                    Some(match axis {
                        0 => Span {
                            own: (unclipped.x0, unclipped.x1),
                            clip: (clip.x0, clip.x1),
                            size: whole.width(),
                        },
                        _ => Span {
                            own: (unclipped.y0, unclipped.y1),
                            clip: (clip.y0, clip.y1),
                            size: whole.height(),
                        },
                    })
                })
                .collect()
        };
        let (x, y) = (spans(0), spans(1));
        Vec2::new(
            axis_shift(&x, self.bleeds, (area.x0, area.x1), (aim.x0, aim.x1)),
            axis_shift(&y, self.bleeds, (area.y0, area.y1), (aim.y0, aim.y1)),
        )
    }
}

/// One frame of a sweep on one axis. All pairs are `(low edge, high edge)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Span {
    /// Its own span, which a move moves.
    pub own: (f64, f64),
    /// What clips it, which stays.
    pub clip: (f64, f64),
    /// The size it draws, before its masks cut it: what tells whether it
    /// bleeds past a target.
    pub size: f64,
}

/// One axis of [`Sweep::shift`]: the move that brings each frame of
/// `spans` into `aim` while keeping every frame inside `area`, else into
/// `area` alone, else `0`.
///
/// A frame's low edge after a move `d` is the larger of its own edge plus
/// `d` and its clip's edge, so it lies in a target when its own edge moves
/// there or its clip's edge is there already; the high edge likewise. A
/// frame that `bleeds` past the target by its own size asks nothing of that
/// target, though a frame larger than `aim` may still be constrained by
/// `area`. The moves every frame allows make one range; of it, the move
/// nearest to none is taken, in whole pixels where those stay in the range.
pub(crate) fn axis_shift(spans: &[Span], bleeds: bool, area: (f64, f64), aim: (f64, f64)) -> f64 {
    let range = |target: (f64, f64)| {
        let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
        for span in spans {
            if bleeds && span.size > target.1 - target.0 + EPSILON {
                continue;
            }
            if span.clip.0 < target.0 - EPSILON {
                lo = lo.max(target.0 - span.own.0);
            }
            if span.clip.1 > target.1 + EPSILON {
                hi = hi.min(target.1 - span.own.1);
            }
        }
        (lo <= hi + EPSILON).then_some((lo, hi))
    };
    let area_range = range(area);
    let both = area_range.zip(range(aim)).and_then(|((a0, a1), (b0, b1))| {
        let (lo, hi) = (a0.max(b0), a1.min(b1));
        (lo <= hi + EPSILON).then_some((lo, hi))
    });
    let Some((lo, hi)) = both.or(area_range) else {
        return 0.0;
    };
    let exact = if lo > EPSILON {
        lo
    } else if hi < -EPSILON {
        hi
    } else {
        return 0.0;
    };
    // Whole pixels read better, unless rounding leaves the range.
    let whole = exact.signum() * (exact.abs() - EPSILON).ceil();
    let inside = whole >= lo - EPSILON && whole <= hi + EPSILON;
    if inside { whole } else { exact }
}

/// The transform a layer's placement is read through, over the frames
/// seen so far: its parents' transform to the canvas, without its
/// translation. A parent that only moves keeps it; one that scales or
/// turns does not, nor a camera that sees the layer: through it, a move
/// of the layer's placement is not one move on the canvas, as its
/// perspective draws what is farther smaller and the layer may carry the
/// camera itself (cases `relation-fix-clears-10f24dff` and
/// `relation-fix-clears-92c51e8e`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Frame {
    /// No visible frame yet.
    Unseen,
    /// The same scale and turn at every visible frame.
    Steady(Affine),
    /// Its scale or turn changes, or a camera sees it, so no single edit
    /// moves every frame by the same amount.
    Turning,
}

impl Frame {
    /// The frame after also seeing the parents' transform `parent`, `None`
    /// when a camera sees the layer.
    pub fn and(self, parent: Option<Affine>) -> Frame {
        let Some(parent) = parent else {
            return Frame::Turning;
        };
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

/// The edit that brings `sweep` into `rule`'s aim, else into its area, and
/// leaves the frames `off` the canvas there or brings them in as well, for
/// the layer at `address`: the layer as the scene writes it, its node and
/// the composition it sits in. `None` when no one edit does, or nothing
/// needs to move.
pub(crate) fn hint(
    rule: &Rule,
    sweep: &Sweep,
    off: Option<&Sweep>,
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
    let k = scale.map_or(1.0, |s| s.factor);
    let (sweep, off) = (sweep.scaled(k), off.map(|off| off.scaled(k)));
    let Vec2 { x: dx, y: dy } = sweep.shift(area, aim);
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
    let canvas = graph.root.canvas();
    let lands = |by: Vec2, target: Rect| {
        sweep.lands(by, target)
            && off
                .as_ref()
                .is_none_or(|off| off.stays_off_or_lands(by, canvas, target))
    };
    // A fix must always clear `area`; prefer a move that clears `aim` as well.
    // A shape larger than `aim` but not larger than `area` bleeds `aim` while
    // still failing `area`, so checking `aim` alone is not sufficient.
    let moved = pairs()
        .find(|&pair| {
            let move_by = by(pair);
            lands(move_by, area) && lands(move_by, aim)
        })
        .or_else(|| pairs().find(|&pair| lands(by(pair), area)))?;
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
    fn to_fit(sweep: &Sweep, aim: Rect, layer: &Layer, node: &Node) -> Option<Scale> {
        let (Some(bounds), Some(anchors)) = (sweep.bounds(), sweep.anchors()) else {
            return None;
        };
        if sweep.bleeds {
            return None;
        }
        // Scaled by k, the sweep spans (1 - k) of its anchors' span and k of its own.
        let fit = |own: f64, anchors: f64, room: f64| match own <= room + EPSILON {
            true => Some(1.0),
            false => (anchors < room).then(|| (room - anchors) / (own - anchors)),
        };
        let k = fit(bounds.width(), anchors.width(), aim.width())?.min(fit(
            bounds.height(),
            anchors.height(),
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
