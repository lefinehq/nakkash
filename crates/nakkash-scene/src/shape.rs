//! Shape items resolved into what a renderer draws: each paint with the
//! outlines it covers, back to front.
//!
//! Within a group the first item is on top. A paint draws every outline
//! listed before it in its group, those inside earlier groups included,
//! through those groups' transforms. It strokes and fills in its own group's
//! space and takes the opacity of every group around it.
//!
//! A modifier changes the outlines listed before it the same way, in place:
//! every paint that draws them draws them changed, wherever it sits. Inner
//! groups' modifiers act before those of the groups around them. A merge
//! replaces them by one outline of its own, so the paints before it draw
//! nothing of them.
//!
//! A repeater draws everything listed before it in its group again, as
//! copies: as if those items were replaced by one group per copy, each
//! under the copy's transform and opacity. So the paints before it draw
//! each copy faded by the copy's opacity, and the modifiers and paints after
//! it reach the outlines of every copy. A staggered repeater's copies are
//! those items as they were at each copy's own moment, so the walk keeps
//! the compiled items beside their values, to sample them again.

use kurbo::{Affine, BezPath, Point, Rect, Shape, Vec2};
use nakkash_format::item::{Role, props};
use nakkash_format::property::{GROUP, Prop, slant};

use crate::evaluate::{Moment, items_at, local_transform};
use crate::graph::ItemNode;
use crate::state::ItemState;
use crate::{bloat, expand, merge, puppet, repeater, round, trim, twist, wiggle_paths, zigzag};

/// The share of a quarter circle's radius at which a cubic's handles sit so
/// that it follows the arc: `4/3 (√2 − 1)`.
pub const KAPPA: f64 = 0.552_284_749_830_793_4;

/// One paint and the outlines it covers.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeDraw {
    /// The fill or stroke, with a gradient's stops as its items.
    pub paint: ItemState,
    /// Every outline it covers, as one path in the paint's group space, so a
    /// fill rule counts across them.
    pub outline: BezPath,
    /// From the paint's group space to the layer's own coordinates.
    pub transform: Affine,
    /// The product of the opacities of the groups around the paint.
    pub opacity: f64,
}

impl ShapeDraw {
    /// The box the draw covers in the layer's own coordinates: the outline,
    /// widened by half a stroke's width.
    pub fn bounds(&self) -> Rect {
        let outline = self.outline.bounding_box();
        let reach = [props::STROKE_WIDTH, props::GRADIENT_STROKE_WIDTH]
            .into_iter()
            .find(|width| std::ptr::eq(self.paint.kind.registry, width.registry()))
            .map_or(0.0, |width| self.paint.number(width) / 2.0);
        self.transform
            .transform_rect_bbox(outline.inflate(reach, reach))
    }
}

/// Draws the outline of one geometry item.
type Draw = fn(&ItemState) -> BezPath;

/// What each geometry kind draws, by name; every geometry kind has a row.
const OUTLINES: [(&str, Draw); 4] = [
    ("rect", rect),
    ("ellipse", ellipse),
    ("star", star),
    ("path", path),
];

/// What a modifier reaches in the walk.
pub(crate) struct Reach<'a> {
    /// The outlines listed before it, each as its index in `outlines` and
    /// its transform into the modifier's group space. A modifier that
    /// replaces them leaves the new ones here.
    pub(crate) above: &'a mut Vec<(usize, Affine)>,
    /// Every outline of the layer so far, each in the space of the group it
    /// sits in. A modifier may add outlines.
    pub(crate) outlines: &'a mut Vec<BezPath>,
    /// The layer's local time, in seconds.
    pub(crate) time: f64,
}

/// Changes the outlines a modifier reaches.
type Modify = fn(&ItemState, Reach<'_>);

/// What each modifier kind does, by name; every modifier kind has a row.
const MODIFIERS: [(&str, Modify); 9] = [
    ("trim", trim_outlines),
    ("merge", merge::apply),
    ("round-corners", round_outlines),
    ("expand", expand_outlines),
    ("puppet", puppet_outlines),
    ("zigzag", zigzag_outlines),
    ("twist", twist_outlines),
    ("wiggle-paths", wiggle_paths_outlines),
    ("bloat", bloat_outlines),
];

/// Cuts the outlines a trim reaches, each in its own space.
fn trim_outlines(item: &ItemState, reach: Reach<'_>) {
    let at: Vec<usize> = reach.above.iter().map(|&(at, _)| at).collect();
    trim::apply(item, &at, reach.outlines);
}

/// Rounds the corners of the outlines round corners reach, each in its own
/// space.
fn round_outlines(item: &ItemState, reach: Reach<'_>) {
    let at: Vec<usize> = reach.above.iter().map(|&(at, _)| at).collect();
    round::apply(item, &at, reach.outlines);
}

/// Moves the outlines an expansion reaches out, each in its own space.
fn expand_outlines(item: &ItemState, reach: Reach<'_>) {
    let at: Vec<usize> = reach.above.iter().map(|&(at, _)| at).collect();
    expand::apply(item, &at, reach.outlines);
}

/// Bends the outlines a puppet reaches over one mesh in its group's space
/// ([D130]).
///
/// [D130]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D130-a-puppet-bends-vector-outlines-over-a-mesh-before-they-are.md
fn puppet_outlines(item: &ItemState, reach: Reach<'_>) {
    puppet::apply(item, reach.above, reach.outlines);
}

/// Turns the outlines a zigzag reaches into alternating ridges and valleys,
/// each in its own space.
fn zigzag_outlines(item: &ItemState, reach: Reach<'_>) {
    let at: Vec<usize> = reach.above.iter().map(|&(at, _)| at).collect();
    zigzag::apply(item, &at, reach.outlines);
}

/// Twists the outlines a twist modifier reaches about its centre.
fn twist_outlines(item: &ItemState, reach: Reach<'_>) {
    let at: Vec<usize> = reach.above.iter().map(|&(at, _)| at).collect();
    twist::apply(item, &at, reach.outlines);
}

/// Wiggles the outlines a wiggle-paths modifier reaches at the layer's time.
fn wiggle_paths_outlines(item: &ItemState, reach: Reach<'_>) {
    let at: Vec<usize> = reach.above.iter().map(|&(at, _)| at).collect();
    wiggle_paths::apply(item, &at, reach.time, reach.outlines);
}

/// Swells the sides of the outlines a bloat reaches, each in its own space.
fn bloat_outlines(item: &ItemState, reach: Reach<'_>) {
    let at: Vec<usize> = reach.above.iter().map(|&(at, _)| at).collect();
    bloat::apply(item, &at, reach.outlines);
}

/// The outline a geometry item draws, in its group's space; `None` for
/// any other item.
///
/// # Panics
/// If a geometry kind has no row in the outline table, which a test rules out.
pub fn outline(item: &ItemState) -> Option<BezPath> {
    if item.kind.role != Role::Geometry {
        return None;
    }
    let (_, draw) = OUTLINES
        .iter()
        .find(|(name, _)| *name == item.kind.name)
        .expect("every geometry kind has an outline");
    Some(draw(item))
}

/// Every draw of `items` at the moment `local` of their layer's own clock,
/// back to front.
pub(crate) fn draws(items: &[ItemNode], local: Moment, fps: f64) -> Vec<ShapeDraw> {
    let mut walk = Walk::default();
    let seen = Seen {
        items: &items_at(items, local),
        nodes: items,
        moment: local,
        fps,
    };
    walk.group(seen, Affine::IDENTITY, 1.0);
    // Paints draw the outlines as every modifier left them, so they are
    // built only once the walk is done.
    let mut draws: Vec<ShapeDraw> = walk
        .paints
        .into_iter()
        .filter_map(|paint| {
            let mut outline = BezPath::new();
            for &(at, into) in &paint.covers {
                outline.extend(into * &walk.outlines[at]);
            }
            (!outline.elements().is_empty()).then_some(ShapeDraw {
                paint: paint.paint,
                outline,
                transform: paint.transform,
                opacity: paint.opacity,
            })
        })
        .collect();
    draws.reverse();
    draws
}

/// The outlines and paints of a layer's items, gathered in one walk.
#[derive(Default)]
struct Walk {
    /// Every outline, each in the space of the group it sits in.
    outlines: Vec<BezPath>,
    /// Every paint, top first.
    paints: Vec<Paint>,
}

/// One group's items as the walk sees them: their values at `moment`,
/// beside the compiled items they were sampled from, one for one, so a
/// staggered repeater can sample them again at its copies' moments.
#[derive(Clone, Copy)]
struct Seen<'a> {
    /// The items' values at `moment`.
    items: &'a [ItemState],
    /// The compiled items, in the same order.
    nodes: &'a [ItemNode],
    /// When the values are of, on the layer's own clock.
    moment: Moment,
    /// Composition frame rate, for converting `moment` to seconds.
    fps: f64,
}

impl<'a> Seen<'a> {
    /// The first `at` items.
    fn before(self, at: usize) -> Seen<'a> {
        Seen {
            items: &self.items[..at],
            nodes: &self.nodes[..at],
            moment: self.moment,
            fps: self.fps,
        }
    }
}

/// A paint and the outlines it covers.
struct Paint {
    /// The fill or stroke, with a gradient's stops as its items.
    paint: ItemState,
    /// Each outline it covers and the transform from that outline's space
    /// into the paint's.
    covers: Vec<(usize, Affine)>,
    /// From the paint's group space to the layer's.
    transform: Affine,
    /// The product of the opacities of the groups around the paint.
    opacity: f64,
}

impl Walk {
    /// Walks one group's items in order and returns the outlines they hold,
    /// with each one's transform into the group's space: `transform` takes
    /// the group's space to the layer's and `opacity` is the groups' product.
    fn group(&mut self, seen: Seen<'_>, transform: Affine, opacity: f64) -> Vec<(usize, Affine)> {
        debug_assert_eq!(seen.items.len(), seen.nodes.len());
        let group_start = self.paints.len();
        let items = seen.items;
        // The last repeater copies everything before it, earlier repeaters
        // and their copies included.
        let (mut above, from) = match items.iter().rposition(|i| i.kind.role == Role::Repeater) {
            Some(at) => (
                self.repeat(&items[at], seen.before(at), transform, opacity),
                at + 1,
            ),
            None => (Vec::new(), 0),
        };
        for (item, node) in items[from..].iter().zip(&seen.nodes[from..]) {
            match item.kind.role {
                Role::Geometry => {
                    above.push((self.outlines.len(), Affine::IDENTITY));
                    self.outlines.push(outline(item).expect("a geometry item"));
                }
                Role::Group => {
                    let (own, own_opacity) = group_transform(item);
                    let inner = Seen {
                        items: &item.items,
                        nodes: &node.items,
                        moment: seen.moment,
                        fps: seen.fps,
                    };
                    let inner = self.group(inner, transform * own, opacity * own_opacity);
                    above.extend(inner.into_iter().map(|(at, into)| (at, own * into)));
                }
                Role::Modifier => {
                    let (_, modify) = MODIFIERS
                        .iter()
                        .find(|(name, _)| *name == item.kind.name)
                        .expect("every modifier kind has a row");
                    modify(
                        item,
                        Reach {
                            above: &mut above,
                            outlines: &mut self.outlines,
                            time: seen.moment.frame / seen.fps,
                        },
                    );
                }
                // A paint keeps its own items, a gradient's stops.
                Role::Paint if !above.is_empty() => {
                    let paint = Paint {
                        paint: item.clone(),
                        covers: above.clone(),
                        transform,
                        opacity,
                    };
                    if item.setting("composite") == "above" {
                        self.paints.insert(group_start, paint);
                    } else {
                        self.paints.push(paint);
                    }
                }
                Role::Paint
                | Role::Repeater
                | Role::Effect
                | Role::Animator
                | Role::Selector
                | Role::Gradient
                | Role::Mask
                | Role::Stop
                | Role::Pin
                | Role::Under
                | Role::Over
                | Role::Clock => {}
            }
        }
        above
    }

    /// Walks the items before the repeater `item` once for each of its
    /// copies, top first, each copy as a group of its own, and returns the
    /// outlines of every copy in the order of the copies. A copy with a
    /// delay walks them sampled again that many frames earlier; one without
    /// walks them as they are.
    fn repeat(
        &mut self,
        item: &ItemState,
        seen: Seen<'_>,
        transform: Affine,
        opacity: f64,
    ) -> Vec<(usize, Affine)> {
        let mut copies: Vec<(usize, Vec<(usize, Affine)>)> = repeater::copies(item)
            .into_iter()
            .map(|copy| {
                let (transform, opacity) = (transform * copy.transform, opacity * copy.opacity);
                let inner = match copy.delay {
                    0.0 => self.group(seen, transform, opacity),
                    delay => {
                        let moment = seen.moment.map(|frame| frame - delay);
                        let items = items_at(seen.nodes, moment);
                        let earlier = Seen {
                            items: &items,
                            moment,
                            ..seen
                        };
                        self.group(earlier, transform, opacity)
                    }
                };
                let outlines = inner
                    .into_iter()
                    .map(|(at, into)| (at, copy.transform * into))
                    .collect();
                (copy.index, outlines)
            })
            .collect();
        copies.sort_by_key(|&(index, _)| index);
        copies
            .into_iter()
            .flat_map(|(_, outlines)| outlines)
            .collect()
    }
}

/// A group's transform into the space around it, and its opacity. Its rows
/// begin with a layer's transform rows, so the layer's transform reads them;
/// its skew slants it after its scale and before its turn.
pub(crate) fn group_transform(group: &ItemState) -> (Affine, f64) {
    debug_assert!(std::ptr::eq(group.kind.registry, &GROUP));
    let opacity = group.values[Prop::OPACITY.index()]
        .as_number()
        .expect("a number property");
    let skew = group.number(props::GROUP_SKEW);
    if skew == 0.0 {
        return (local_transform(&group.values), opacity);
    }
    let point = |prop: Prop| {
        let [x, y] = group.values[prop.index()]
            .as_point()
            .expect("a point property");
        Vec2::new(x, y)
    };
    let scale = point(Prop::SCALE);
    let turn = group.values[Prop::ROTATE.index()]
        .as_number()
        .expect("a number property");
    let transform = Affine::translate(point(Prop::POSITION))
        * Affine::rotate(turn.to_radians())
        * slant(skew, group.number(props::GROUP_SKEW_AXIS))
        * Affine::scale_non_uniform(scale.x, scale.y)
        * Affine::translate(-point(Prop::ANCHOR));
    (transform, opacity)
}

/// A rectangle about its centre, from the top of its right edge clockwise,
/// or the other way round for `counterclockwise`,
/// with corners rounded by `round`, capped at half the shorter side.
fn rect(item: &ItemState) -> BezPath {
    let [w, h] = item.point(props::RECT_SIZE);
    let [cx, cy] = item.point(props::RECT_POSITION);
    let r = item.number(props::RECT_ROUND).min(w / 2.0).min(h / 2.0);
    let (x0, y0, x1, y1) = (cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0);
    let mut path = BezPath::new();
    path.move_to((x1, y0 + r));
    // Each side, then the corner after it: the corner's point and the
    // directions from it back along the side and on along the next.
    let corners = [
        ((x1, y1), Vec2::new(0.0, -1.0), Vec2::new(-1.0, 0.0)),
        ((x0, y1), Vec2::new(1.0, 0.0), Vec2::new(0.0, -1.0)),
        ((x0, y0), Vec2::new(0.0, 1.0), Vec2::new(1.0, 0.0)),
        ((x1, y0), Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0)),
    ];
    for (corner, back, on) in corners {
        let corner = Point::from(corner);
        let (enter, leave) = (corner + back * r, corner + on * r);
        path.line_to(enter);
        if r > 0.0 {
            let k = r * (1.0 - KAPPA);
            path.curve_to(corner + back * k, corner + on * k, leave);
        }
    }
    path.close_path();
    run(item, path)
}

/// `clockwise`, or the same outline from the same point the other way round
/// where `item` asks for it.
fn run(item: &ItemState, clockwise: BezPath) -> BezPath {
    match item.setting("direction") {
        "counterclockwise" => clockwise.reverse_subpaths(),
        _ => clockwise,
    }
}

/// An ellipse about its centre: four quarter arcs from the top, clockwise or
/// the other way round for `counterclockwise`.
fn ellipse(item: &ItemState) -> BezPath {
    let [w, h] = item.point(props::ELLIPSE_SIZE);
    let [cx, cy] = item.point(props::ELLIPSE_POSITION);
    let (rx, ry) = (w / 2.0, h / 2.0);
    let c = Point::new(cx, cy);
    // The four extremes in order, each with the direction of travel through it.
    let at = [
        (Vec2::new(0.0, -ry), Vec2::new(rx, 0.0)),
        (Vec2::new(rx, 0.0), Vec2::new(0.0, ry)),
        (Vec2::new(0.0, ry), Vec2::new(-rx, 0.0)),
        (Vec2::new(-rx, 0.0), Vec2::new(0.0, -ry)),
    ];
    let mut path = BezPath::new();
    path.move_to(c + at[0].0);
    for i in 0..4 {
        let (from, from_dir) = at[i];
        let (to, to_dir) = at[(i + 1) % 4];
        path.curve_to(c + from + from_dir * KAPPA, c + to - to_dir * KAPPA, c + to);
    }
    path.close_path();
    run(item, path)
}

/// A star or a regular polygon about its centre: its corners on two circles,
/// or on one for a polygon, at equal angles from the first point, straight
/// up from the centre when `rotate` is 0, and on clockwise, or the other
/// way round for `counterclockwise`. A star's points alternate with its
/// inner corners. `points` counts by its whole part.
///
/// A corner's handles run along the circle it is on, both ways, each as
/// long as its roundness times `κ / 2` of the way straight to the next
/// point of that circle, `2 r sin(π / n)` for `n` points ([D452]). A corner
/// of roundness 0 is sharp, and the sides between sharp corners are straight
/// lines.
///
/// [D452]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D452-what-the-originals-own-frames-of-small-projects-settle.md
fn star(item: &ItemState) -> BezPath {
    let [cx, cy] = item.point(props::STAR_POSITION);
    let c = Point::new(cx, cy);
    let n = item.number(props::STAR_POINTS).floor().max(0.0);
    let turn = match item.setting("direction") {
        "counterclockwise" => -1.0,
        _ => 1.0,
    };
    let outer = (
        item.number(props::STAR_OUTER_RADIUS),
        item.number(props::STAR_OUTER_ROUNDNESS),
    );
    // A corner and its radius and roundness, in order around the shape.
    let corners: Vec<(f64, f64)> = match item.setting("type") {
        "polygon" => vec![outer; n as usize],
        _ => {
            let inner = (
                item.number(props::STAR_INNER_RADIUS),
                item.number(props::STAR_INNER_ROUNDNESS),
            );
            [outer, inner].repeat(n as usize)
        }
    };
    let mut path = BezPath::new();
    if corners.is_empty() {
        return path;
    }
    let step = std::f64::consts::TAU / corners.len() as f64 * turn;
    let first = (item.number(props::STAR_ROTATE) - 90.0).to_radians();
    // Each corner's point and its handle forward along the outline.
    let at: Vec<(Point, Vec2)> = corners
        .iter()
        .enumerate()
        .map(|(i, &(radius, roundness))| {
            let angle = first + step * i as f64;
            let out = Vec2::from_angle(angle);
            let along = Vec2::new(-out.y, out.x) * turn;
            let apart = 2.0 * radius * (std::f64::consts::PI / n).sin();
            let reach = apart * KAPPA / 2.0 * roundness;
            (c + out * radius, along * reach)
        })
        .collect();
    path.move_to(at[0].0);
    for (i, &(from, leaving)) in at.iter().enumerate() {
        let (to, arriving) = at[(i + 1) % at.len()];
        match leaving == Vec2::ZERO && arriving == Vec2::ZERO {
            true => path.line_to(to),
            false => path.curve_to(from + leaving, to - arriving, to),
        }
    }
    path.close_path();
    path
}

/// A free path's outline, as [`bezier`] draws it.
fn path(item: &ItemState) -> BezPath {
    let outline = bezier(item.path(props::PATH_PATH));
    match item.setting("direction") {
        "reversed" => outline.reverse_subpaths(),
        _ => outline,
    }
}

/// A scene path as an outline: each vertex to the next through its leaving
/// handle and the next one's arriving handle, and back to the first when
/// closed.
pub fn bezier(shape: &nakkash_format::Path) -> BezPath {
    let vertices: Vec<_> = shape.vertices().collect();
    let mut out = BezPath::new();
    let Some(first) = vertices.first() else {
        return out;
    };
    let p = |v: [f64; 2]| Point::new(v[0], v[1]);
    let plus = |a: [f64; 2], b: [f64; 2]| Point::new(a[0] + b[0], a[1] + b[1]);
    out.move_to(p(first.point));
    let closing = shape.closed().then_some(first);
    for (from, to) in vertices.iter().zip(vertices.iter().skip(1).chain(closing)) {
        out.curve_to(
            plus(from.point, from.leaving),
            plus(to.point, to.arriving),
            p(to.point),
        );
    }
    if shape.closed() {
        out.close_path();
    }
    out
}

#[cfg(test)]
#[path = "../tests/unit/shape.rs"]
mod tests;
