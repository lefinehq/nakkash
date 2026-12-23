//! Shapes: the tools that draw outlines, and those that join and move them,
//! as the contents of a shape layer. A shape measures both axes in widths
//! of the picture, from its middle, with y up.

use super::computed::Wants;
use super::place::{Spot, number};
use super::{Lowering, Picture};
use crate::model::{Child, Color, Group, Path, Property, Stream, Value as Kept, Vertex};
use crate::nodes::channel::{Channel, Kind};
use crate::nodes::graph::{Id, Source};
use crate::nodes::model::{Polyline, Value};

/// The handle of a quarter circle drawn as one cubic, as a share of its
/// radius.
const ROUND: f64 = 0.552_284_749_8;
/// The most corners an outline may have.
const MAX_CORNERS: f64 = 1000.0;
/// The most inputs of a merge of shapes that are followed.
const MAX_INPUTS: usize = 256;
/// How much of an outline is drawn, in percent, where a file draws none of
/// it but its caps: the dot they make has no counterpart at no length.
const SLIVER: f64 = 0.01;

/// The points of an outline, in widths of the picture with y up.
type Outline = Vec<Vertex>;

impl Lowering<'_> {
    /// The picture `id` draws of the shapes wired to it.
    pub(super) fn shapes(&mut self, id: Id) -> Picture {
        let size = self.size(id);
        let span = self.drawn_span(id);
        let contents = self.shape_on(id, "Input", size[0]);
        let picture = self.drawn(id, size, span, contents.into_iter().collect());
        self.masked_by(id, picture)
    }

    /// The shape on the input `name` of `id`, in a picture `width` wide.
    fn shape_on(&mut self, id: Id, name: &str, width: f64) -> Option<Child> {
        match self.read(id, name, Wants::Other) {
            Source::Tool(port) => self.shape(port.tool, width),
            Source::Missing(link) => {
                let what = format!("the shape `{}`, which the file does not hold", link.tool);
                self.note(id, what);
                None
            }
            _ => None,
        }
    }

    /// The shape `id` gives. One that several tools use is drawn for each.
    fn shape(&mut self, id: Id, width: f64) -> Option<Child> {
        if !self.enter(id) {
            return None;
        }
        self.layers = self.layers.saturating_sub(1);
        let tool = self.graph.tool(id);
        let shape = match (tool.kind.as_str(), tool.off) {
            ("sMerge", false) => Some(self.joined(id, width)),
            ("sTransform", false) => self.turned(id, width),
            ("sPolygon", false) => self.polygon(id, width),
            ("sRectangle" | "sEllipse" | "sNGon" | "sStar", false) => {
                Some(self.primitive(id, width))
            }
            ("sRectangle" | "sEllipse" | "sNGon" | "sStar" | "sPolygon", true) => None,
            (kind, off) => {
                let input = match self.graph.input(id, "Input").is_some() {
                    true => "Input",
                    false => "Input1",
                };
                let through = self.shape_on(id, input, width);
                // It is noted whole or draws nothing itself.
                self.asked.remove(&id);
                if !off && kind != "PipeRouter" {
                    let done = match through.is_some() {
                        true => "its input goes through as it is",
                        false => "drawn as nothing",
                    };
                    self.note(id, format!("`{kind}` ({done})"));
                }
                through
            }
        };
        self.leave(id);
        shape
    }

    /// The shapes wired to `id`, that of the last input on top.
    fn joined(&mut self, id: Id, width: f64) -> Child {
        let shapes = (1..=MAX_INPUTS)
            .rev()
            .filter_map(|i| self.shape_on(id, &format!("Input{i}"), width))
            .collect();
        self.grouped(id, shapes, Vec::new())
    }

    /// The shape wired to `id`, sized and turned about its pivot and moved.
    fn turned(&mut self, id: Id, width: f64) -> Option<Child> {
        let shape = self.shape_on(id, "Input", width)?;
        let [across, up] = ["XPivot", "YPivot"].map(|name| self.fixed(id, name, 0.0));
        let x = self.number(id, "XOffset", 0.0).scaled(1.0, across);
        let y = self.number(id, "YOffset", 0.0).scaled(1.0, up);
        let size = ["XSize", "YSize"].map(|name| self.number(id, name, 1.0).scaled(100.0, 0.0));
        let turn = self.number(id, "ZRotation", 0.0);
        let size = self.stream(&[&size[0], &size[1]], Kind::Numbers, vector);
        let transform = vec![
            Property::new(
                "ADBE Vector Anchor",
                Stream::Static(Kept::Vector2([across * width, -up * width])),
            )
            .into(),
            self.at([&x, &y], width),
            Property::new("ADBE Vector Scale", size).into(),
            self.angle(id, "ZRotation", &turn),
        ];
        Some(self.grouped(id, vec![shape], transform))
    }

    /// A rectangle, an ellipse or an outline with corners.
    fn primitive(&mut self, id: Id, width: f64) -> Child {
        let [w, h] = ["Width", "Height"].map(|name| self.number(id, name, 0.5));
        let trimmed = self.trim(id);
        let outline = match self.graph.tool(id).kind.as_str() {
            "sRectangle" => {
                let corner = self.number(id, "CornerRadius", 0.0);
                self.rectangle([&w, &h], &corner, width, trimmed.is_some())
            }
            "sEllipse" => self.oval([&w, &h], width, trimmed.is_some()),
            "sNGon" => {
                let corners = self.corners(id, "Sides");
                self.outline(&[&w, &h], Kind::Straight, true, width, |v| {
                    around(corners, 1.0, v[0], v[1])
                })
            }
            _ => {
                let depth = self.number(id, "Depth", 0.5);
                let corners = self.corners(id, "Points") * 2;
                // An inner corner is as far out as its depth and the size
                // together say.
                let kind = match depth.still().is_some() || both_still(&w, &h) {
                    true => Kind::Straight,
                    false => Kind::Bent,
                };
                self.outline(&[&w, &h, &depth], kind, true, width, |v| {
                    around(corners, v[2], v[0], v[1])
                })
            }
        };
        let [x, y] = ["Translate.X", "Translate.Y"].map(|name| self.number(id, name, 0.0));
        self.painted(id, outline, trimmed, [&x, &y], "Angle", width)
    }

    /// An ellipse, as one or, where only a part of it is drawn, as a path.
    pub(super) fn oval(&mut self, [w, h]: [&Channel; 2], width: f64, trimmed: bool) -> Group {
        match trimmed {
            true => self.outline(&[w, h], Kind::Straight, true, width, |v| {
                ellipse(v[0], v[1])
            }),
            false => sized(
                "ADBE Vector Shape - Ellipse",
                "Ellipse",
                self.sides(w, h, width),
            ),
        }
    }

    /// How many corners `id` has.
    fn corners(&mut self, id: Id, name: &str) -> usize {
        self.fixed(id, name, 6.0).round().clamp(1.0, MAX_CORNERS) as usize
    }

    /// A rectangle whose corners are rounded by the share `corner` of the
    /// most they can be.
    pub(super) fn rectangle(
        &mut self,
        [w, h]: [&Channel; 2],
        corner: &Channel,
        width: f64,
        trimmed: bool,
    ) -> Group {
        let most = |v: &[f64]| v[0].min(v[1]) / 2.0;
        let square = corner.still() == Some(0.0);
        if trimmed || !(square || both_still(w, h)) {
            let kind = match square {
                true => Kind::Straight,
                false => Kind::Bent,
            };
            return self.outline(&[w, h, corner], kind, true, width, |v| {
                rounded(v[0], v[1], v[2].clamp(0.0, 1.0) * most(v))
            });
        }
        let mut group = sized("ADBE Vector Shape - Rect", "Rect", self.sides(w, h, width));
        if let (false, Some(w), Some(h)) = (square, w.still(), h.still()) {
            let radius = corner.scaled(most(&[w, h]) * width, 0.0);
            let radius = self.stream(&[&radius], Kind::Numbers, number);
            group
                .children
                .push(Property::new("ADBE Vector Rect Roundness", radius).into());
        }
        group
    }

    /// Two sides in widths of the picture as one size in px.
    fn sides(&mut self, w: &Channel, h: &Channel, width: f64) -> Stream {
        let [w, h] = [w, h].map(|side| side.scaled(width, 0.0));
        self.stream(&[&w, &h], Kind::Numbers, vector)
    }

    /// The outline drawn by hand on `id`.
    fn polygon(&mut self, id: Id, width: f64) -> Option<Child> {
        let Some(lines) = self.lines(id, "Polyline") else {
            self.note(id, "an outline that is not in the file (left out)");
            return None;
        };
        let size = self.number(id, "Size", 1.0);
        let trimmed = self.trim(id);
        let outline = self.drawn_by_hand(&lines, &size, [width; 2]);
        let center = match self.spot(id, "Center", [0.0, 0.0]) {
            Spot::Sides(x, y) => [x, y],
            Spot::Path(..) => {
                self.note(id, "a path on `Center` (it stays in the middle)");
                [Channel::Still(0.0), Channel::Still(0.0)]
            }
        };
        let center = [&center[0], &center[1]];
        Some(self.painted(id, outline, trimmed, center, "ZRotation", width))
    }

    /// The path of `lines` sized by `size`, in px from the middle, each
    /// axis `scale` px long.
    pub(super) fn drawn_by_hand(
        &mut self,
        lines: &Lines<'_>,
        size: &Channel,
        scale: [f64; 2],
    ) -> Group {
        let kind = match size.still().is_some() || lines.at.still().is_some() {
            true => Kind::Straight,
            false => Kind::Bent,
        };
        let value = self.stream(&[&lines.at, size], kind, |v| {
            let vertices = lines.between(v[0], v[1]);
            Kept::Path(in_px(vertices, lines.closed(), scale))
        });
        path(value)
    }

    /// An outline that `make` draws from `channels`.
    fn outline(
        &mut self,
        channels: &[&Channel],
        kind: Kind,
        closed: bool,
        width: f64,
        make: impl Fn(&[f64]) -> Outline,
    ) -> Group {
        let value = self.stream(channels, kind, |v| {
            Kept::Path(in_px(make(v), closed, [width; 2]))
        });
        path(value)
    }

    /// `outline` with the paints of `id`, moved to `center` and turned by
    /// its input `turn`.
    pub(super) fn painted(
        &mut self,
        id: Id,
        outline: Group,
        trimmed: Option<[Channel; 2]>,
        center: [&Channel; 2],
        turn: &str,
        width: f64,
    ) -> Child {
        let solid = self.fixed(id, "Solid", 1.0) != 0.0;
        let caps = self.fixed(id, "CapStyle", 1.0);
        let mut contents: Vec<Child> = vec![outline.into()];
        if let Some([position, length]) = trimmed {
            let least = match solid || caps == 0.0 {
                true => 0.0,
                false => SLIVER,
            };
            let end = length.scaled(100.0 - least, least);
            let offset = position.scaled(360.0, 0.0);
            let end = self.stream(&[&end], Kind::Numbers, number);
            let offset = self.stream(&[&offset], Kind::Numbers, number);
            contents.push(
                Group::new(
                    "ADBE Vector Filter - Trim",
                    vec![
                        Property::new("ADBE Vector Trim End", end).into(),
                        Property::new("ADBE Vector Trim Offset", offset).into(),
                    ],
                )
                .into(),
            );
        }
        contents.push(self.paint(id, solid, caps, width).into());
        let angle = self.number(id, turn, 0.0);
        let opacity = self.number(id, "Opacity", 1.0);
        let shown = opacity.scaled(100.0, 0.0);
        let shown = self.stream(&[&shown], Kind::Numbers, number);
        let transform = vec![
            self.at(center, width),
            self.angle(id, turn, &angle),
            self.driven(id, "Opacity", "ADBE Vector Group Opacity", shown),
        ];
        self.grouped(id, contents, transform)
    }

    /// What fills or outlines the shape `id`.
    fn paint(&mut self, id: Id, solid: bool, caps: f64, width: f64) -> Group {
        let color = ["Red", "Green", "Blue"].map(|name| self.number(id, name, 1.0));
        let color = self.stream(&[&color[0], &color[1], &color[2]], Kind::Straight, |v| {
            Kept::Color(Color {
                r: v[0].clamp(0.0, 1.0),
                g: v[1].clamp(0.0, 1.0),
                b: v[2].clamp(0.0, 1.0),
                a: 1.0,
            })
        });
        let alpha = self.number(id, "Alpha", 1.0).scaled(100.0, 0.0);
        let alpha = self.stream(&[&alpha], Kind::Numbers, number);
        if solid {
            self.unless(id, &[("BorderWidth", 0.0)]);
            let rule = match self.fixed(id, "FillMethod", 0.0) == 0.0 {
                true => 1.0,
                false => 2.0,
            };
            return Group::new(
                "ADBE Vector Graphic - Fill",
                vec![
                    self.colored(id, "Red", "ADBE Vector Fill Color", color),
                    self.driven(id, "Alpha", "ADBE Vector Fill Opacity", alpha),
                    still("ADBE Vector Fill Rule", rule),
                ],
            );
        }
        let line = self.number(id, "BorderWidth", 0.0).scaled(width, 0.0);
        let line = self.stream(&[&line], Kind::Numbers, number);
        // The file counts bevel, round, miter and butt, round, square.
        let join = match self.fixed(id, "JoinStyle", 1.0) {
            0.0 => 3.0,
            1.0 => 2.0,
            _ => 1.0,
        };
        let miter = self.fixed(id, "MiterLimit", 10.0);
        Group::new(
            "ADBE Vector Graphic - Stroke",
            vec![
                self.colored(id, "Red", "ADBE Vector Stroke Color", color),
                self.driven(id, "Alpha", "ADBE Vector Stroke Opacity", alpha),
                self.driven(id, "BorderWidth", "ADBE Vector Stroke Width", line),
                still("ADBE Vector Stroke Line Cap", caps.clamp(0.0, 2.0) + 1.0),
                still("ADBE Vector Stroke Line Join", join),
                still("ADBE Vector Stroke Miter Limit", miter),
            ],
        )
    }

    /// Where the drawn part of the outline `id` starts and how long it is,
    /// each a share of the whole, when it is not all of it.
    pub(super) fn trim(&mut self, id: Id) -> Option<[Channel; 2]> {
        let position = self.number(id, "WritePosition", 0.0);
        let length = self.number(id, "WriteLength", 1.0);
        let whole = length.still() == Some(1.0);
        (!whole || position.still() != Some(0.0)).then_some([position, length])
    }

    /// A position from the middle, in widths of the picture.
    fn at(&mut self, [x, y]: [&Channel; 2], width: f64) -> Child {
        let (x, y) = (x.scaled(width, 0.0), y.scaled(-width, 0.0));
        let at = self.stream(&[&x, &y], Kind::Along, vector);
        Property::new("ADBE Vector Position", at).into()
    }

    /// The angle `turn`, which the input `name` of `id` gives.
    fn angle(&mut self, id: Id, name: &str, turn: &Channel) -> Child {
        let turn = turn.scaled(-1.0, 0.0);
        let turn = self.stream(&[&turn], Kind::Numbers, number);
        self.driven(id, name, "ADBE Vector Rotation", turn)
    }

    /// `contents`, the first on top, as one group named for `id`.
    fn grouped(&self, id: Id, contents: Vec<Child>, transform: Vec<Child>) -> Child {
        let mut group = Group::new(
            "ADBE Vector Group",
            vec![
                Group::new("ADBE Vectors Group", contents).into(),
                Group::new("ADBE Vector Transform Group", transform).into(),
            ],
        );
        group.name = Some(self.graph.tool(id).name.clone());
        group.into()
    }
}

/// An outline drawn by hand, over time: how far through its shapes it is,
/// by their numbers.
pub(super) struct Lines<'c> {
    /// The number it is at.
    pub(super) at: Channel,
    /// Its shapes by number, in order, each with as many points as the
    /// others; never none.
    pub(super) shapes: Vec<(f64, &'c Polyline)>,
}

impl Lines<'_> {
    /// Whether its last point joins the first.
    pub(super) fn closed(&self) -> bool {
        self.shapes.first().is_some_and(|(_, line)| line.closed)
    }

    /// Its points at the number `at`, `size` times as large.
    pub(super) fn between(&self, at: f64, size: f64) -> Outline {
        let after = self.shapes.partition_point(|(number, _)| *number <= at);
        let to = self.shapes.get(after).or(self.shapes.last());
        let from = after.checked_sub(1).and_then(|i| self.shapes.get(i)).or(to);
        let (Some((a, from)), Some((b, to))) = (from, to) else {
            return Vec::new();
        };
        let part = match b > a {
            true => ((at - a) / (b - a)).clamp(0.0, 1.0),
            false => 0.0,
        };
        let mix = |a: [f64; 2], b: [f64; 2]| [0, 1].map(|i| (a[i] + (b[i] - a[i]) * part) * size);
        from.points
            .iter()
            .zip(&to.points)
            .map(|(a, b)| Vertex {
                point: mix(a.at, b.at),
                in_tangent: mix(a.left, b.left),
                out_tangent: mix(a.right, b.right),
            })
            .collect()
    }
}

impl<'c> Lowering<'c> {
    /// The outline on the input `name` of `id`, still or keyed.
    pub(super) fn lines(&mut self, id: Id, name: &str) -> Option<Lines<'c>> {
        let keys = match self.read(id, name, Wants::Other) {
            Source::Value(Value::Polyline(line)) if !line.points.is_empty() => {
                return Some(Lines {
                    at: Channel::Still(0.0),
                    shapes: vec![(0.0, line)],
                });
            }
            Source::Keys(keys) => keys,
            _ => return None,
        };
        let mut shapes: Vec<(f64, &Polyline)> = keys
            .iter()
            .filter_map(|key| match &key.value {
                Some(Value::Polyline(line)) if !line.points.is_empty() => Some((key.number, line)),
                _ => None,
            })
            .collect();
        shapes.sort_by(|a, b| a.0.total_cmp(&b.0));
        shapes.dedup_by(|a, b| a.0 == b.0);
        let (first, line) = *shapes.first()?;
        let alike = shapes.iter().all(|(_, other)| {
            (other.points.len(), other.closed) == (line.points.len(), line.closed)
        });
        if !alike {
            self.note(
                id,
                format!("points that come and go on `{name}` (its first are kept)"),
            );
            return Some(Lines {
                at: Channel::Still(first),
                shapes: vec![(first, line)],
            });
        }
        let (at, _) = Channel::of(keys, self.clock)?;
        Some(Lines { at, shapes })
    }
}

/// Whether neither side moves.
fn both_still(w: &Channel, h: &Channel) -> bool {
    w.still().is_some() && h.still().is_some()
}

/// `vertices`, from the middle with y up, in px with y down.
fn in_px(mut vertices: Outline, closed: bool, [across, up]: [f64; 2]) -> Path {
    let px = |[x, y]: [f64; 2]| [x * across, -y * up];
    for vertex in &mut vertices {
        *vertex = Vertex {
            point: px(vertex.point),
            in_tangent: px(vertex.in_tangent),
            out_tangent: px(vertex.out_tangent),
        };
    }
    Path { closed, vertices }
}

/// A corner without handles.
fn corner(point: [f64; 2]) -> Vertex {
    Vertex {
        point,
        in_tangent: [0.0; 2],
        out_tangent: [0.0; 2],
    }
}

/// An ellipse from its right end, counter-clockwise.
pub(super) fn ellipse(width: f64, height: f64) -> Outline {
    let (x, y) = (width / 2.0, height / 2.0);
    [
        ([x, 0.0], [0.0, y]),
        ([0.0, y], [-x, 0.0]),
        ([-x, 0.0], [0.0, -y]),
        ([0.0, -y], [x, 0.0]),
    ]
    .map(|(point, along)| Vertex {
        point,
        in_tangent: along.map(|side| -side * ROUND),
        out_tangent: along.map(|side| side * ROUND),
    })
    .into()
}

/// A rectangle from the right end of its top, counter-clockwise, its
/// corners round by `radius`.
pub(super) fn rounded(width: f64, height: f64, radius: f64) -> Outline {
    let (x, y) = (width / 2.0, height / 2.0);
    if radius <= 0.0 {
        return [[x, y], [-x, y], [-x, -y], [x, -y]].map(corner).into();
    }
    let (r, k) = (radius, radius * ROUND);
    let starts = |point: [f64; 2], in_tangent: [f64; 2]| Vertex {
        in_tangent,
        ..corner(point)
    };
    let ends = |point: [f64; 2], out_tangent: [f64; 2]| Vertex {
        out_tangent,
        ..corner(point)
    };
    vec![
        starts([x - r, y], [k, 0.0]),
        ends([r - x, y], [-k, 0.0]),
        starts([-x, y - r], [0.0, k]),
        ends([-x, r - y], [0.0, -k]),
        starts([r - x, -y], [-k, 0.0]),
        ends([x - r, -y], [k, 0.0]),
        starts([x, r - y], [0.0, -k]),
        ends([x, y - r], [0.0, k]),
    ]
}

/// `count` corners around an ellipse from its right end, counter-clockwise,
/// every second one `depth` times as far out.
fn around(count: usize, depth: f64, width: f64, height: f64) -> Outline {
    (0..count)
        .map(|i| {
            let far = match i % 2 == 0 {
                true => 0.5,
                false => depth / 2.0,
            };
            let turn = std::f64::consts::TAU * i as f64 / count as f64;
            corner([turn.cos() * width * far, turn.sin() * height * far])
        })
        .collect()
}

/// A group that holds the outline `value`.
fn path(value: Stream) -> Group {
    Group::new(
        "ADBE Vector Shape - Group",
        vec![Property::new("ADBE Vector Shape", value).into()],
    )
}

/// The shape `match_name` of the size `value`.
fn sized(match_name: &str, short: &str, value: Stream) -> Group {
    Group::new(
        match_name,
        vec![Property::new(format!("ADBE Vector {short} Size"), value).into()],
    )
}

/// A setting that does not move.
fn still(match_name: &str, value: f64) -> Child {
    Property::new(match_name, Stream::Static(Kept::Number(value))).into()
}

/// The two numbers of two channels.
fn vector(v: &[f64]) -> Kept {
    Kept::Vector2([v[0], v[1]])
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/shape.rs"]
mod tests;
