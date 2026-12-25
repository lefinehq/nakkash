//! Shapes: rectangles, circles and outlines drawn by hand, with their fill
//! and the line along their edge, as the contents of a shape layer.

use super::place::{Own, number, under};
use super::{Lowering, Stage, group_of};
use crate::channel::{Channel, Kind as Moves};
use crate::layered::groups;
use crate::model::{
    AlphaStop, Child, Color, ColorStop, GradientStops, Group, Layer, LayerKind, MaskSettings, Path,
    Property, Stream, Value, Vertex,
};
use crate::motn::model::Node;
use crate::outline::{Outline, corner, ellipse, in_px, rounded};

/// The parameter that holds a shape.
const SHAPE: [u64; 2] = [2, 353];
/// What sort of shape it is, and the codes of those the reader knows.
const SORT: [u64; 3] = [2, 353, 100];
const LINEAR: f64 = 0.0;
const BEZIER: f64 = 1.0;
const CIRCLE: f64 = 4.0;
const RECTANGLE: f64 = 5.0;

const POINTS: [u64; 3] = [2, 353, 117];
const CLOSED: [u64; 3] = [2, 353, 116];
const SIZE: [u64; 3] = [2, 353, 160];
const ROUNDNESS: [u64; 3] = [2, 353, 144];
const FEATHER: [u64; 3] = [2, 353, 102];
const FILL: [u64; 3] = [2, 353, 113];
const LINE: [u64; 3] = [2, 353, 108];

/// Under a fill: what it is filled with, the gradient, the colour, and how
/// much it covers.
const GRADIENT: u64 = 104;
const FILL_COLOR: u64 = 111;
const FILLED_WITH: u64 = 114;
const FILL_OPACITY: u64 = 141;

/// Under an outline: its width and colour, its joints and ends, the size of
/// an arrowhead, and which part of it is drawn.
const WIDTH: u64 = 105;
const COLOR: u64 = 107;
const JOINT: u64 = 112;
const ENDS: [u64; 2] = [119, 134];
const FIRST: u64 = 126;
const LAST: u64 = 127;
const HEAD: [u64; 2] = [132, 133];
const LINE_OPACITY: u64 = 142;

/// The ends of a line by the application's numbers: 0 is cut flat, 2 round,
/// and these.
const SQUARE: f64 = 1.0;
const ARROW: f64 = 3.0;
/// The colour of what states none.
const WHITE: [f64; 3] = [1.0; 3];
/// The most points of an outline that are drawn.
const MAX_POINTS: usize = 10_000;

/// What makes an outline of the numbers at one time.
type Drawn = Box<dyn Fn(&[f64]) -> Outline>;

/// The edge of a shape: numbers over time and the points they make, about
/// the object's origin with y up.
pub(super) struct Edge {
    pub(super) channels: Vec<Channel>,
    pub(super) moves: Moves,
    pub(super) make: Drawn,
    pub(super) closed: bool,
    /// The sides of the rectangle or the circle it is, and how round its
    /// corners are.
    sides: Option<([Channel; 2], Option<Channel>)>,
    /// It is a circle, whose radii the file states.
    is_round: bool,
}

impl<'p> Lowering<'p> {
    /// The shape layer `node` is.
    pub(super) fn shape(&mut self, node: &'p Node, stage: Stage) -> Option<Layer> {
        let edge = self.edge(node)?;
        let layer = self.layer(&node.name, LayerKind::Shape, &stage);
        let mut layer = self.finished(node, layer, &stage, Own::Origin);
        let feather = self.fixed(node, &FEATHER, 0.0);
        let filled = self.is_on(node, &FILL) || node.param(&FILL).is_none();
        let lined = self.is_on(node, &LINE);
        let is_cut =
            layer.properties.children.iter().any(
                |child| matches!(child, Child::Group(group) if group.match_name == groups::MASKS),
            );
        let is_soft = feather != 0.0 && filled && !lined && !is_cut;
        if feather != 0.0 && !is_soft {
            self.note(
                node,
                "a soft edge of a shape that has an outline or a mask as well (left hard)",
            );
        }
        let mut contents = Vec::new();
        if is_soft {
            // What fills the shape goes on past its edge, and a mask as soft
            // as the edge cuts it.
            contents.push(self.reach(&edge, feather.abs()).into());
            let mask = self.softened(&edge, feather);
            group_of(&mut layer, groups::MASKS).children = vec![mask];
        } else {
            let trimmed = lined
                && [(FIRST, 0.0), (LAST, 1.0)].into_iter().any(|(id, usual)| {
                    let part = self.number(node, &under(&LINE, id), usual);
                    part.still() != Some(usual)
                });
            let mut drawn = self.drawn(&edge, trimmed);
            if let Some(size) = drawn.children.first_mut()
                && edge.sides.is_some()
                && !trimmed
            {
                let factor = if edge.is_round { 2.0 } else { 1.0 };
                let parts = [1, 2].map(|side| (under(&SIZE, side), [factor, 0.0]));
                self.measure(node, &parts, size);
            }
            contents.push(drawn.into());
        }
        let mut heads = Vec::new();
        if lined {
            heads = self.line(node, &edge, &mut contents);
        }
        if filled {
            contents.push(self.fill(node).into());
        }
        let mut drawn = vec![shape_group(&node.name, contents)];
        drawn.splice(0..0, heads);
        layer
            .properties
            .children
            .push(Group::new(groups::VECTORS, drawn).into());
        Some(layer)
    }

    /// The edge of the shape, or the mask, `node`.
    pub(super) fn edge(&mut self, node: &'p Node) -> Option<Edge> {
        if node.param(&SHAPE).is_none() {
            self.note(node, "a shape the file does not describe (left out)");
            return None;
        }
        let sort = self.fixed(node, &SORT, BEZIER);
        if sort == RECTANGLE || sort == CIRCLE {
            if node.param(&SIZE).is_none() {
                self.note(
                    node,
                    "a shape whose size the file does not state (left out)",
                );
                return None;
            }
            let [a, b] = [1, 2].map(|id| self.number(node, &under(&SIZE, id), 0.0));
            if sort == CIRCLE {
                self.param(node, &ROUNDNESS);
                let sides = [a.scaled(2.0, 0.0), b.scaled(2.0, 0.0)];
                return Some(Edge {
                    channels: sides.to_vec(),
                    moves: Moves::Straight,
                    make: Box::new(|v| ellipse(v[0], v[1])),
                    closed: true,
                    sides: Some((sides, None)),
                    is_round: true,
                });
            }
            let round = self.number(node, &ROUNDNESS, 0.0);
            if round.still() != Some(0.0) {
                self.note_file(
                    "how round a corner is, which has no stated unit (its radius in px)",
                );
            }
            let still = a.still().is_some() && b.still().is_some();
            return Some(Edge {
                channels: vec![a.clone(), b.clone(), round.clone()],
                moves: match round.still() == Some(0.0) || still {
                    true => Moves::Straight,
                    false => Moves::Bent,
                },
                make: Box::new(|v| rounded(v[0], v[1], v[2].min(v[0].min(v[1]) / 2.0))),
                closed: true,
                sides: Some(([a, b], Some(round))),
                is_round: false,
            });
        }
        let outline = self
            .param(node, &POINTS)
            .and_then(|points| points.outline.as_ref());
        // One without points draws nothing there either.
        let outline = outline.filter(|outline| outline.points.len() > 1)?;
        if outline.points.len() > MAX_POINTS {
            self.note(
                node,
                format!("an outline of more than {MAX_POINTS} points (left out)"),
            );
            return None;
        }
        if sort != BEZIER && sort != LINEAR {
            self.note(
                node,
                format!("a curve of the sort {sort} (drawn straight from point to point)"),
            );
        }
        let offset = node.timing.map_or(0.0, |timing| timing.offset);
        let mut channels = Vec::with_capacity(outline.points.len() * 6);
        for point in &outline.points {
            for track in point.at.iter().chain(&point.into).chain(&point.out) {
                channels.push(self.track(node, "Vertex", track, offset));
            }
        }
        let curved = sort == BEZIER;
        let closed = outline.closed || self.fixed(node, &CLOSED, 0.0) != 0.0;
        Some(Edge {
            channels,
            moves: Moves::Straight,
            make: Box::new(move |v| {
                v.as_chunks::<6>()
                    .0
                    .iter()
                    .map(|[x, y, into_x, into_y, out_x, out_y]| match curved {
                        true => Vertex {
                            point: [*x, *y],
                            in_tangent: [*into_x, *into_y],
                            out_tangent: [*out_x, *out_y],
                        },
                        false => corner([*x, *y]),
                    })
                    .collect()
            }),
            closed,
            sides: None,
            is_round: false,
        })
    }

    /// `edge` as an outline: the rectangle or the circle it is, or a path,
    /// which alone can be drawn in part.
    fn drawn(&mut self, edge: &Edge, as_path: bool) -> Group {
        if let (Some(([w, h], round)), false) = (&edge.sides, as_path) {
            let (name, short) = match round {
                Some(_) => ("ADBE Vector Shape - Rect", "Rect"),
                None => ("ADBE Vector Shape - Ellipse", "Ellipse"),
            };
            let size = self.sides_of(w, h);
            let mut group = Group::new(
                name,
                vec![Property::new(format!("ADBE Vector {short} Size"), size).into()],
            );
            if let Some(round) = round.as_ref().filter(|round| round.still() != Some(0.0)) {
                let round = self.stream(&[round], Moves::Numbers, number);
                group
                    .children
                    .push(Property::new("ADBE Vector Rect Roundness", round).into());
            }
            return group;
        }
        let path = self.path_of(edge, |outline, closed| in_px(outline, closed, [1.0; 2]));
        path_group(path)
    }

    /// The path of `edge` over time, as `put` puts its points.
    pub(super) fn path_of(&mut self, edge: &Edge, put: impl Fn(Outline, bool) -> Path) -> Stream {
        let channels: Vec<&Channel> = edge.channels.iter().collect();
        self.stream(&channels, edge.moves, |v| {
            Value::Path(put((edge.make)(v), edge.closed))
        })
    }

    /// A rectangle that covers `edge` and `more` px around it.
    fn reach(&mut self, edge: &Edge, more: f64) -> Group {
        let size = match &edge.sides {
            Some(([w, h], _)) => {
                let [w, h] = [w, h].map(|side| side.scaled(1.0, 2.0 * more));
                self.sides_of(&w, &h)
            }
            None => {
                let far = edge
                    .channels
                    .as_chunks::<6>()
                    .0
                    .iter()
                    .flat_map(|[x, y, ..]| {
                        [x, y].map(|side| {
                            let keys = side.keys().map(|(_, value)| value.abs());
                            keys.fold(side.at(0.0).abs(), f64::max)
                        })
                    });
                let side = 2.0 * (far.fold(0.0, f64::max) + more);
                Stream::Static(Value::Vector2([side; 2]))
            }
        };
        box_of(size)
    }

    /// Two sides as one size.
    pub(super) fn sides_of(&mut self, w: &Channel, h: &Channel) -> Stream {
        self.stream(&[w, h], Moves::Numbers, |v| Value::Vector2([v[0], v[1]]))
    }

    /// The mask along `edge` that is as soft as `feather` says: outwards
    /// from the edge, or inwards where it is below 0.
    fn softened(&mut self, edge: &Edge, feather: f64) -> Child {
        let path = self.path_of(edge, |outline, _| in_px(outline, true, [1.0; 2]));
        self.soft_mask(path, feather, false, 1)
    }

    /// A mask of `path`, as soft as `feather` says.
    pub(super) fn soft_mask(
        &mut self,
        path: Stream,
        feather: f64,
        inverted: bool,
        id: u32,
    ) -> Child {
        let mut children: Vec<Child> = vec![Property::new("ADBE Mask Shape", path).into()];
        if feather != 0.0 {
            self.note_file("how a soft edge falls off, which the file does not state (from the edge as far as its px say)");
            children.push(crate::timeline::property(
                "ADBE Mask Feather",
                Value::Vector2([feather.abs(); 2]),
            ));
            children.push(crate::timeline::property(
                "ADBE Mask Offset",
                Value::Number(feather / 2.0),
            ));
        }
        let mut atom = Group::new("ADBE Mask Atom", children);
        atom.mask = Some(MaskSettings {
            inverted,
            motion_blur: 0,
            linear_falloff: false,
            mode: 1,
            id,
        });
        atom.into()
    }

    /// What fills `node`.
    fn fill(&mut self, node: &'p Node) -> Group {
        let opacity = self.number(node, &under(&FILL, FILL_OPACITY), 1.0);
        let opacity = opacity.scaled(100.0, 0.0);
        let opacity = self.stream(&[&opacity], Moves::Numbers, number);
        let with = self.fixed(node, &under(&FILL, FILLED_WITH), 0.0);
        if with == 1.0
            && let Some(mut gradient) = self.gradient(node)
        {
            gradient
                .children
                .push(Property::new("ADBE Vector Fill Opacity", opacity).into());
            return gradient;
        }
        if with != 0.0 && with != 1.0 {
            self.note(
                node,
                "a picture that fills a shape (filled with its colour)",
            );
        }
        let path = under(&FILL, FILL_COLOR);
        let color = self.paint(node, &path, WHITE);
        let color = self.marked(node, &path, Property::new("ADBE Vector Fill Color", color));
        Group::new(
            "ADBE Vector Graphic - Fill",
            vec![
                color,
                Property::new("ADBE Vector Fill Opacity", opacity).into(),
            ],
        )
    }

    /// The colour of `node` that `path` leads to, over time.
    pub(super) fn paint(&mut self, node: &'p Node, path: &[u64], usual: [f64; 3]) -> Stream {
        let color =
            [1, 2, 3].map(|part| self.number(node, &under(path, part as u64), usual[part - 1]));
        self.stream(&[&color[0], &color[1], &color[2]], Moves::Straight, |v| {
            Value::Color(Color {
                r: v[0].clamp(0.0, 1.0),
                g: v[1].clamp(0.0, 1.0),
                b: v[2].clamp(0.0, 1.0),
                a: 1.0,
            })
        })
    }

    /// The gradient that fills `node`, when the file describes one.
    fn gradient(&mut self, node: &'p Node) -> Option<Group> {
        let path = under(&FILL, GRADIENT);
        let gradient = node.param(&path)?;
        let stops = |id: u64| -> Vec<u64> {
            let list = gradient.at(&[id]);
            let stops = list.into_iter().flat_map(|list| &list.params);
            stops.map(|stop| stop.id).collect()
        };
        let mut colors = Vec::new();
        for id in stops(1) {
            let at = under(&under(&path, 1), id);
            let [offset, midpoint] = [(1, 0.0), (2, 0.5)]
                .map(|(part, usual)| self.fixed(node, &under(&at, part), usual));
            let color = under(&at, 3);
            let [r, g, b] =
                [1, 2, 3].map(|part| self.fixed(node, &under(&color, part), 1.0).clamp(0.0, 1.0));
            self.mixed(node, &under(&at, 100));
            colors.push(ColorStop {
                offset: offset.clamp(0.0, 1.0),
                midpoint: midpoint.clamp(0.0, 1.0),
                color: [r, g, b, 1.0],
            });
        }
        let mut alphas = Vec::new();
        for id in stops(2) {
            let at = under(&under(&path, 2), id);
            let [offset, midpoint, alpha] = [(1, 0.0), (2, 0.5), (3, 1.0)]
                .map(|(part, usual)| self.fixed(node, &under(&at, part), usual));
            self.mixed(node, &under(&at, 100));
            alphas.push(AlphaStop {
                offset: offset.clamp(0.0, 1.0),
                midpoint: midpoint.clamp(0.0, 1.0),
                alpha: alpha.clamp(0.0, 1.0),
            });
        }
        if colors.is_empty() {
            self.note(
                node,
                "a gradient whose colours the file does not state (filled with one)",
            );
            return None;
        }
        // The file keeps them in the order they were made.
        colors.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        alphas.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        let [start, end] = [4, 5].map(|id| {
            let at = under(&path, id);
            if gradient.at(&[id]).is_none() {
                self.note(node, "where a gradient runs, which the file does not state");
            }
            let [x, y] = [1, 2].map(|side| self.number(node, &under(&at, side), 0.0));
            let y = y.scaled(-1.0, 0.0);
            self.stream(&[&x, &y], Moves::Numbers, |v| Value::Vector2([v[0], v[1]]))
        });
        Some(Group::new(
            "ADBE Vector Graphic - G-Fill",
            vec![
                Property::new("ADBE Vector Grad Type", Stream::Static(Value::Number(1.0))).into(),
                Property::new("ADBE Vector Grad Start Pt", start).into(),
                Property::new("ADBE Vector Grad End Pt", end).into(),
                Property::new(
                    "ADBE Vector Grad Colors",
                    Stream::Static(Value::Gradient(Box::new(GradientStops { colors, alphas }))),
                )
                .into(),
            ],
        ))
    }

    /// Asks how two stops of a gradient mix. 2, which every file at hand
    /// has, is taken as evenly.
    fn mixed(&mut self, node: &'p Node, path: &[u64]) {
        let code = self.fixed(node, path, 2.0);
        if code != 2.0 {
            self.note(
                node,
                format!("stops of a gradient that mix by the code {code} (evenly)"),
            );
        }
    }

    /// Adds the line along the `edge` of `node` to `contents`, and gives
    /// the arrowheads at its ends.
    fn line(&mut self, node: &'p Node, edge: &Edge, contents: &mut Vec<Child>) -> Vec<Child> {
        let at = |id: u64| under(&LINE, id);
        let width = self.number(node, &at(WIDTH), 2.0);
        let [first, last] =
            [(FIRST, 0.0), (LAST, 1.0)].map(|(id, usual)| self.number(node, &at(id), usual));
        if first.still() != Some(0.0) || last.still() != Some(1.0) {
            let mut trim = Vec::new();
            for (name, part) in [("Start", &first), ("End", &last)] {
                let part = part.scaled(100.0, 0.0);
                let part = self.stream(&[&part], Moves::Numbers, number);
                trim.push(Property::new(format!("ADBE Vector Trim {name}"), part).into());
            }
            contents.push(Group::new("ADBE Vector Filter - Trim", trim).into());
        }
        let color = self.paint(node, &at(COLOR), WHITE);
        let opacity = self.number(node, &at(LINE_OPACITY), 1.0).scaled(100.0, 0.0);
        let opacity = self.stream(&[&opacity], Moves::Numbers, number);
        let joint = self.fixed(node, &at(JOINT), 1.0).clamp(0.0, 2.0) + 1.0;
        let wide = self.stream(&[&width], Moves::Numbers, number);
        let ends = ENDS.map(|id| self.fixed(node, &at(id), SQUARE));
        let cap = match edge.closed {
            true => 1.0,
            false => self.cap(node, ends),
        };
        contents.push(
            Group::new(
                "ADBE Vector Graphic - Stroke",
                vec![
                    self.marked(
                        node,
                        &at(COLOR),
                        Property::new("ADBE Vector Stroke Color", color.clone()),
                    ),
                    Property::new("ADBE Vector Stroke Opacity", opacity.clone()).into(),
                    self.marked(
                        node,
                        &at(WIDTH),
                        Property::new("ADBE Vector Stroke Width", wide),
                    ),
                    crate::timeline::property("ADBE Vector Stroke Line Cap", Value::Number(cap)),
                    crate::timeline::property("ADBE Vector Stroke Line Join", Value::Number(joint)),
                ],
            )
            .into(),
        );
        if edge.closed {
            return Vec::new();
        }
        let [long, broad] = HEAD.map(|id| self.fixed(node, &at(id), 3.0));
        let mut heads = Vec::new();
        for is_last in [false, true] {
            if ends[usize::from(is_last)] != ARROW {
                continue;
            }
            self.note_file(
                "how large an arrowhead is (as many widths of its line as the file says)",
            );
            let mut channels: Vec<&Channel> = edge.channels.iter().collect();
            channels.push(&width);
            let path = self.stream(&channels, Moves::Bent, |v| {
                let (width, points) = v.split_last().unwrap_or((&0.0, &[]));
                let outline = (edge.make)(points);
                let head = head(&outline, is_last, long * width, broad * width);
                Value::Path(in_px(head, true, [1.0; 2]))
            });
            let paint = Group::new(
                "ADBE Vector Graphic - Fill",
                vec![
                    Property::new("ADBE Vector Fill Color", color.clone()).into(),
                    Property::new("ADBE Vector Fill Opacity", opacity.clone()).into(),
                ],
            );
            heads.push(shape_group(
                "Arrowhead",
                vec![path_group(path).into(), paint.into()],
            ));
        }
        heads
    }

    /// The cap of a line whose ends have the codes `ends`: an outline of the
    /// model has one for both.
    fn cap(&mut self, node: &'p Node, ends: [f64; 2]) -> f64 {
        let mut caps = ends.into_iter().filter(|end| *end != ARROW);
        let Some(first) = caps.next() else {
            // An arrowhead goes on where the line is cut.
            return 1.0;
        };
        if caps.next().is_some_and(|other| other != first) {
            self.note(node, "a line whose ends differ (both as the first)");
        }
        match first {
            0.0 => 1.0,
            SQUARE => 3.0,
            2.0 => 2.0,
            other => {
                self.note(
                    node,
                    format!("how a line ends, by the code {other} (cut flat)"),
                );
                1.0
            }
        }
    }
}

/// The arrowhead on the last, or the first, point of `outline`, going on the
/// way the line does there.
fn head(outline: &[Vertex], is_last: bool, long: f64, broad: f64) -> Outline {
    let mut points = outline.iter();
    let ends = match is_last {
        true => (points.next_back(), points.next_back()),
        false => (points.next(), points.next()),
    };
    let (Some(end), Some(before)) = ends else {
        return Vec::new();
    };
    let handle = match is_last {
        true => end.in_tangent,
        false => end.out_tangent,
    };
    let [x, y] = match handle {
        [0.0, 0.0] => [
            end.point[0] - before.point[0],
            end.point[1] - before.point[1],
        ],
        [x, y] => [-x, -y],
    };
    let length = x.hypot(y);
    if length == 0.0 {
        return Vec::new();
    }
    let [x, y] = [x / length, y / length];
    let [px, py] = end.point;
    let half = broad / 2.0;
    [
        [px - y * half, py + x * half],
        [px + x * long, py + y * long],
        [px + y * half, py - x * half],
    ]
    .map(corner)
    .into()
}

/// `contents`, the first on top, as one group called `name`.
pub(super) fn shape_group(name: &str, contents: Vec<Child>) -> Child {
    let mut group = Group::new(
        "ADBE Vector Group",
        vec![Group::new("ADBE Vectors Group", contents).into()],
    );
    group.name = Some(name.to_owned());
    group.into()
}

/// A rectangle of `size`.
pub(super) fn box_of(size: Stream) -> Group {
    Group::new(
        "ADBE Vector Shape - Rect",
        vec![Property::new("ADBE Vector Rect Size", size).into()],
    )
}

/// A group that holds the outline `path`.
fn path_group(path: Stream) -> Group {
    Group::new(
        "ADBE Vector Shape - Group",
        vec![Property::new("ADBE Vector Shape", path).into()],
    )
}
