//! Shapes: the tools that draw outlines, and those that join and move them,
//! as the contents of a shape layer. A shape measures both axes in widths
//! of the picture, from its middle, with y up.
//!
//! [D400]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D400-copies-of-shapes-and-texts-that-are-counted.md

use super::computed::Wants;
use super::fill::clamped;
use super::place::{Move, Spot, number};
use super::text::stacked;
use super::{Lowering, Picture};
use crate::channel::{Channel, Kind};
use crate::layered::own_text;
use crate::model::{Child, Color, Group, Property, Stream, Value as Kept, Vertex};
use crate::nodes::graph::{Id, Source};
use crate::nodes::model::{Polyline, Value};
use crate::outline::{Outline, corner, ellipse, in_px, rounded, written};

/// The most corners an outline may have.
const MAX_CORNERS: f64 = 1000.0;
/// The most inputs of a merge of shapes that are followed.
const MAX_INPUTS: usize = 256;
/// The most copies of a shape.
const MAX_COPIES: f64 = 10_000.0;
/// The text among the shapes.
const TEXT: &str = "sText";
/// How many tools on a text is looked for among the shapes.
const MOST_DEEP: usize = 32;
/// The most cells a grid draws of a text, each a picture.
const MOST_PICTURES: f64 = 400.0;
/// How much of an outline is drawn, in percent, where a file draws none of
/// it but its round caps: the dot they make has no counterpart at no length.
/// Square caps make none.
const SLIVER: f64 = 0.01;

impl Lowering<'_> {
    /// The picture `id` draws of the shapes wired to it.
    pub(super) fn shapes(&mut self, id: Id) -> Picture {
        let size = self.size(id);
        self.seen(id, &["GlobalOut"]);
        if self.holds_text(id, 0) {
            return self.with_texts(id, size);
        }
        let span = self.drawn_span(id);
        let alone = self.sole_shape(id);
        let before = std::mem::replace(&mut self.thin, alone);
        let contents = self.shape_on(id, "Input", size[0]);
        self.thin = before;
        let picture = self.drawn(id, size, span, contents.into_iter().collect());
        let picture = self.masked_by(id, picture);
        let Some(shape) = alone else {
            return picture;
        };
        let alpha = self.number(shape, "Alpha", 1.0);
        let black = self.is_black(shape);
        self.thinned(id, picture, &alpha, "Alpha", black)
    }

    /// The picture `id` takes with the lines painted on it, each as wide as
    /// its brush and as much of it drawn as is written ([D456]).
    ///
    /// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
    pub(super) fn brushed(&mut self, id: Id) -> Option<Picture> {
        let below = self.taken(id)?;
        let size = below.size;
        let line = match self.read(id, "Paint", Wants::Other) {
            Source::Tool(port) if self.graph.tool(port.tool).kind == "PolylineStroke" => port.tool,
            _ => return self.unlike(id),
        };
        let Some(lines) = self.lines(line, "Polyline") else {
            return Some(below);
        };
        // Neither changes the line.
        self.seen(line, &["Angle", "Size"]);
        let outline = self.drawn_by_hand(&lines, &Channel::Still(1.0), size);
        let square = self.choice(line, "BrushShape").as_deref() == Some("RectBrush");
        let brush = if square { "RectBrush" } else { "CircleBrush" };
        self.unless(line, &[(&format!("{brush}.Softness"), 0.0)]);
        if square {
            self.note(
                line,
                "a brush with corners, an upright square at each point (a line with corners)",
            );
        }
        let wide = self.number(line, &format!("{brush}.Size"), 0.01);
        let wide = self.stream(&[&wide.scaled(size[0], 0.0)], Kind::Numbers, number);
        let color = ["Red", "Green", "Blue"]
            .map(|part| self.number(line, &format!("PaintApplyColor.{part}"), 1.0));
        let color = self.stream(&color.each_ref(), Kind::Straight, |v| {
            Kept::Color(clamped(Color {
                r: v[0],
                g: v[1],
                b: v[2],
                a: 1.0,
            }))
        });
        let alpha = self.number(line, "PaintApplyColor.Alpha", 1.0);
        let written = [
            ("ADBE Vector Trim Start", "WriteOnStart", 0.0),
            ("ADBE Vector Trim End", "WriteOnEnd", 1.0),
        ]
        .map(|(property, name, usual)| {
            let part = self.number(line, name, usual).scaled(100.0, 0.0);
            Property::new(property, self.stream(&[&part], Kind::Numbers, number)).into()
        });
        let ends = if square { 3.0 } else { 2.0 };
        let stroke = Group::new(
            "ADBE Vector Graphic - Stroke",
            vec![
                Property::new("ADBE Vector Stroke Color", color).into(),
                Property::new("ADBE Vector Stroke Width", wide).into(),
                still("ADBE Vector Stroke Line Cap", ends),
                still(
                    "ADBE Vector Stroke Line Join",
                    if square { 1.0 } else { 2.0 },
                ),
            ],
        );
        let trim = Group::new("ADBE Vector Filter - Trim", written.to_vec());
        let center = self.spot(line, "Center", [0.5, 0.5]);
        let [x, y] = self.sides_of(center, size);
        // From the middle, the height counted in widths.
        let high = size[1] / size[0];
        let at = [x.scaled(1.0, -0.5), y.scaled(high, -high / 2.0)];
        let at = self.at([&at[0], &at[1]], size[0]);
        let contents = vec![outline.into(), trim.into(), stroke.into()];
        let contents = self.grouped(line, contents, vec![at]);
        let span = self.drawn_span(id);
        let drawn = self.drawn(id, size, span, vec![contents]);
        let drawn = self.thinned(line, drawn, &alpha, "PaintApplyColor.Alpha", false);
        let mut layers = drawn.layers;
        layers.extend(below.layers);
        let both = Picture {
            size,
            layers,
            single: None,
        };
        Some(self.masked_by(id, both))
    }

    /// Whether a text is among the shapes `id` takes, `deep` tools on.
    fn holds_text(&mut self, id: Id, deep: usize) -> bool {
        if deep >= MOST_DEEP {
            return false;
        }
        let names = std::iter::once("Input".to_owned())
            .chain((1..=MAX_INPUTS).map(|i| format!("Input{i}")))
            .filter(|name| self.graph.input(id, name).is_some())
            .collect::<Vec<_>>();
        names.iter().any(|name| match self.graph.source(id, name) {
            Source::Tool(port) => {
                self.graph.tool(port.tool).kind == TEXT || self.holds_text(port.tool, deep + 1)
            }
            _ => false,
        })
    }

    /// The shapes `id` draws where a text is among them: each a picture, so
    /// that the text stays one ([D456]).
    ///
    /// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
    fn with_texts(&mut self, id: Id, size: [f64; 2]) -> Picture {
        let picture = self.pictured_on(id, "Input", size).unwrap_or(Picture {
            size,
            layers: Vec::new(),
            single: None,
        });
        self.masked_by(id, picture)
    }

    /// The shape on the input `name` of `id` as a picture of `size`.
    fn pictured_on(&mut self, id: Id, name: &str, size: [f64; 2]) -> Option<Picture> {
        let Source::Tool(port) = self.read(id, name, Wants::Other) else {
            return None;
        };
        let id = port.tool;
        let tool = self.graph.tool(id);
        if tool.kind != TEXT && !self.holds_text(id, 0) {
            let span = self.drawn_span(id);
            let shape = self.shape(id, size[0])?;
            return Some(self.drawn(id, size, span, vec![shape]));
        }
        if !self.enter(id) {
            return None;
        }
        self.layers = self.layers.saturating_sub(1);
        let picture = match (tool.kind.as_str(), tool.off) {
            (TEXT, true) => None,
            (TEXT, false) => self.words(id).map(|picture| {
                let picture = self.centred(id, picture, size);
                let Some(style) = self.look.color else {
                    return picture;
                };
                self.unless(
                    style,
                    &[("Red", 1.0), ("Green", 1.0), ("Blue", 1.0), ("Alpha", 1.0)],
                );
                let opacity = self.number(style, "Opacity", 1.0);
                let picture = self.whole(id, picture, true);
                self.faded(id, picture, &opacity, "Opacity")
            }),
            ("sMerge", false) => {
                let names = (1..=MAX_INPUTS).map(|i| format!("Input{i}"));
                let shapes = names
                    .filter_map(|name| self.pictured_on(id, &name, size))
                    .collect();
                Some(stacked(size, shapes))
            }
            ("sTransform", false) => self.pictured_on(id, "Input", size).map(|picture| {
                let by = self.shape_move(id, size);
                self.moved(id, picture, &by, size)
            }),
            ("sGrid", false) => self
                .pictured_on(id, "Input", size)
                .map(|picture| self.pictured_cells(id, &picture)),
            ("sChangeStyle", false) => {
                // The one nearest to the picture has the last word, on each
                // text and shape alone.
                let before = self.look.clone();
                self.look.color = self.look.color.or(Some(id));
                let picture = self.pictured_on(id, "Input", size);
                self.look = before;
                picture
            }
            (kind, off) => {
                let input = match self.graph.input(id, "Input").is_some() {
                    true => "Input",
                    false => "Input1",
                };
                let through = self.pictured_on(id, input, size);
                self.asked.remove(&id);
                if !off && kind != "PipeRouter" {
                    self.note(
                        id,
                        format!("`{kind}` of a text (its input goes through as it is)"),
                    );
                }
                through
            }
        };
        self.leave(id);
        picture
    }

    /// How an `sTransform` moves a picture of `size`: its own numbers are in
    /// widths from the middle.
    fn shape_move<'m>(&mut self, id: Id, size: [f64; 2]) -> Move<'m> {
        let tall = size[0] / size[1];
        let [across, up] = ["XPivot", "YPivot"].map(|name| self.fixed(id, name, 0.0));
        let pivot = [0.5 + across, 0.5 + up * tall];
        Move {
            pivot: pivot.map(Channel::Still),
            spot: Spot::Sides(
                self.number(id, "XOffset", 0.0).scaled(1.0, pivot[0]),
                self.number(id, "YOffset", 0.0).scaled(tall, pivot[1]),
            ),
            size: ["XSize", "YSize"].map(|name| self.number(id, name, 1.0)),
            turn: self.number(id, "ZRotation", 0.0),
        }
    }

    /// `picture` in the cells of the grid `id`, about where it is.
    fn pictured_cells(&mut self, id: Id, picture: &Picture) -> Picture {
        let size = picture.size;
        let [wide, high] =
            ["CellsX", "CellsY"].map(|name| self.fixed(id, name, 3.0).round().max(1.0));
        if wide * high > MOST_PICTURES {
            self.note(
                id,
                format!("more than {MOST_PICTURES} cells of a text (it is drawn once)"),
            );
            return self.twin(picture);
        }
        let [x, y] = ["XOffset", "YOffset"].map(|name| self.number(id, name, 0.0));
        let mut cells = Vec::new();
        for up in 0..high as u32 {
            for across in 0..wide as u32 {
                let [right, down] = [(across, wide), (up, high)]
                    .map(|(at, count)| f64::from(at) - (count - 1.0) / 2.0);
                let tall = size[0] / size[1];
                let by = Move::to(Spot::Sides(
                    x.scaled(right, 0.5),
                    y.scaled(down * tall, 0.5),
                ));
                let cell = self.twin(picture);
                self.layers = self.layers.saturating_sub(1);
                cells.push(self.moved(id, cell, &by, size));
            }
        }
        stacked(size, cells)
    }

    /// The shape that is all that `id` draws, past the tools that move it.
    fn sole_shape(&mut self, id: Id) -> Option<Id> {
        let mut at = id;
        for _ in 0..MAX_INPUTS {
            let Source::Tool(port) = self.read(at, "Input", Wants::Other) else {
                return None;
            };
            at = port.tool;
            let tool = self.graph.tool(at);
            match (tool.kind.as_str(), tool.off) {
                ("sTransform", false) | ("PipeRouter", _) => {}
                ("sRectangle" | "sEllipse" | "sNGon" | "sStar" | "sPolygon", false) => {
                    return Some(at);
                }
                _ => return None,
            }
        }
        None
    }

    /// Whether the shape `id` is black all along.
    fn is_black(&mut self, id: Id) -> bool {
        ["Red", "Green", "Blue"]
            .iter()
            .all(|name| self.number(id, name, 1.0).still() == Some(0.0))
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
            ("sDuplicate", false) => self.repeated(id, width),
            ("sGrid", false) => self.in_cells(id, width),
            ("sBoolean", false) => Some(self.combined(id, width)),
            ("sOutline" | "sExpand" | "sChangeStyle", false) => {
                let before = self.look.clone();
                match tool.kind.as_str() {
                    // The one nearest to the picture has the last word.
                    "sOutline" => self.look.outline = self.look.outline.or(Some(id)),
                    "sChangeStyle" => self.look.color = self.look.color.or(Some(id)),
                    _ => self.look.grown.push(id),
                }
                let shape = self.shape_on(id, "Input", width);
                self.look = before;
                shape
            }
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

    /// The shape wired to `id` with its copies, each a step further along
    /// than the one before ([D400]).
    fn repeated(&mut self, id: Id, width: f64) -> Option<Child> {
        let shape = self.shape_on(id, "Input", width)?;
        // The shape itself is not among those the file counts.
        let copies = self.number(id, "Copies", 1.0);
        let [x, y] = ["XOffset", "YOffset"].map(|name| self.number(id, name, 0.0));
        let size = ["XSize", "YSize"].map(|name| self.number(id, name, 1.0).scaled(100.0, 0.0));
        let turn = self.number(id, "ZRotation", 0.0);
        let moves = [&x, &y].iter().any(|side| side.still() != Some(0.0));
        let turns = turn.still() != Some(0.0);
        let grows = size.iter().any(|side| side.still() != Some(100.0));
        if moves && (turns || grows) {
            self.note(
                id,
                "copies that move and turn or grow (each by its number of steps, from the first)",
            );
        }
        let (x, y) = (x.scaled(width, 0.0), y.scaled(-width, 0.0));
        let steps = vec![
            Property::new(
                "ADBE Vector Repeater Position",
                self.stream(&[&x, &y], Kind::Straight, vector),
            )
            .into(),
            Property::new(
                "ADBE Vector Repeater Scale",
                self.stream(&[&size[0], &size[1]], Kind::Numbers, vector),
            )
            .into(),
            Property::new(
                "ADBE Vector Repeater Rotation",
                self.stream(&[&turn.scaled(-1.0, 0.0)], Kind::Numbers, number),
            )
            .into(),
        ];
        let copies = self.stream(&[&copies], Kind::Numbers, |v| {
            let copies = v.first().copied().unwrap_or_default();
            number(&[copies.round().clamp(0.0, MAX_COPIES) + 1.0])
        });
        let mut repeater = Group::new(
            "ADBE Vector Filter - Repeater",
            vec![
                Property::new("ADBE Vector Repeater Copies", copies).into(),
                Group::new("ADBE Vector Repeater Transform", steps).into(),
            ],
        );
        // Each copy is as the shape was so many frames before the last one.
        let later = self.fixed(id, "TimeOffset", 0.0);
        if later > 0.0 {
            self.note(id, "copies that are ahead of their shape (all as it is)");
        } else if later < 0.0 {
            repeater.children.push(still(own_text::STAGGER, -later));
        }
        Some(self.grouped(id, vec![shape, repeater.into()], Vec::new()))
    }

    /// The two shapes wired to `id` as one outline that it paints itself:
    /// where either is, both are, the first alone or one of the two is
    /// ([D456]).
    ///
    /// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
    fn combined(&mut self, id: Id, width: f64) -> Child {
        let mode = match self.choice(id, "Operation").as_deref() {
            Some("Union") => 2.0,
            Some("Subtract") => 3.0,
            // The file leaves out what is as usual.
            None | Some("Intersection") => 4.0,
            Some(_) => 5.0,
        };
        let look = std::mem::take(&mut self.look);
        self.look.bare = true;
        for name in ["Input1", "Input2"] {
            if let Source::Tool(port) = self.graph.source(id, name) {
                self.seen(port.tool, &["Red", "Green", "Blue", "Alpha"]);
            }
        }
        let shapes = ["Input1", "Input2"].map(|name| self.shape_on(id, name, width));
        self.look = look;
        let mut contents: Vec<Child> = shapes.into_iter().flatten().collect();
        let how = vec![still("ADBE Vector Merge Type", mode)];
        contents.push(Group::new("ADBE Vector Filter - Merge", how).into());
        if !self.look.bare {
            contents.push(self.paint(id, true, 0.0, width).into());
        }
        self.grouped(id, contents, Vec::new())
    }

    /// The shape wired to `id` in cells side by side, as many across and up
    /// as it says, about where the shape is.
    fn in_cells(&mut self, id: Id, width: f64) -> Option<Child> {
        let mut shape = self.shape_on(id, "Input", width)?;
        for (cells, step, axis) in [("CellsX", "XOffset", 0), ("CellsY", "YOffset", 1)] {
            // Its three by three are in no file that has them so.
            let cells = self.fixed(id, cells, 3.0).round().clamp(1.0, MAX_COPIES);
            let step = self.number(id, step, 0.0);
            let on = |by: f64| {
                let mut on = [Channel::Still(0.0), Channel::Still(0.0)];
                on[axis] = step.scaled(by, 0.0);
                on
            };
            let to = on(width);
            let to = self.stream(&to.each_ref(), Kind::Straight, vector);
            let step = Property::new("ADBE Vector Repeater Position", to).into();
            let repeater = Group::new(
                "ADBE Vector Filter - Repeater",
                vec![
                    still("ADBE Vector Repeater Copies", cells),
                    Group::new("ADBE Vector Repeater Transform", vec![step]).into(),
                ],
            );
            // The middle of all of them stays where the shape was.
            let back = on(-(cells - 1.0) / 2.0 * [1.0, -1.0][axis]);
            let back = self.at(back.each_ref(), width);
            shape = self.grouped(id, vec![shape, repeater.into()], vec![back]);
        }
        Some(shape)
    }

    /// A rectangle, an ellipse or an outline with corners.
    fn primitive(&mut self, id: Id, width: f64) -> Child {
        let [w, h] = ["Width", "Height"].map(|name| self.number(id, name, 0.5));
        let trimmed = self.trim(id);
        // A line around it may be written in its place.
        let line = self.look.outline;
        let in_part = trimmed.is_some() || line.is_some_and(|line| self.trim(line).is_some());
        let outline = match self.graph.tool(id).kind.as_str() {
            "sRectangle" => {
                let corner = self.number(id, "CornerRadius", 0.0);
                self.rectangle([&w, &h], &corner, width, in_part)
            }
            "sEllipse" => self.oval([&w, &h], width, in_part),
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
        let solid = self.fixed(id, "Solid", 1.0) != 0.0;
        let [x, y] = ["Translate.X", "Translate.Y"].map(|name| self.number(id, name, 0.0));
        self.painted(
            id,
            Drawn {
                outline,
                trimmed,
                solid,
            },
            [&x, &y],
            "Angle",
            width,
        )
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
                let radius = v[2].clamp(0.0, 1.0) * most(v);
                match trimmed {
                    true => written(v[0], v[1], radius),
                    false => rounded(v[0], v[1], radius),
                }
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
        let solid = self.fixed(id, "Solid", 1.0) != 0.0;
        Some(self.painted(
            id,
            Drawn {
                outline,
                trimmed,
                solid,
            },
            center,
            "ZRotation",
            width,
        ))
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

    /// `drawn` with the paints of `id`, moved to `center` and turned by its
    /// input `turn`.
    pub(super) fn painted(
        &mut self,
        id: Id,
        drawn: Drawn,
        center: [&Channel; 2],
        turn: &str,
        width: f64,
    ) -> Child {
        let Drawn {
            outline,
            trimmed,
            solid,
        } = drawn;
        let look = self.look.clone();
        // One that is outlined is a line, and all of it or a part.
        let line = look.outline.unwrap_or(id);
        let solid = solid && look.outline.is_none();
        let trimmed = match look.outline {
            Some(line) => self.trim(line),
            None => trimmed,
        };
        let caps = self.fixed(line, "CapStyle", 1.0);
        let mut contents: Vec<Child> = vec![outline.into()];
        // Each side goes out by half of what it says.
        for grown in look.grown.into_iter().rev() {
            let amount = self.number(grown, "Amount", 0.0).scaled(width / 2.0, 0.0);
            let amount = self.stream(&[&amount], Kind::Numbers, number);
            contents.push(
                Group::new(
                    "ADBE Vector Filter - Offset",
                    vec![
                        Property::new("ADBE Vector Offset Amount", amount).into(),
                        still("ADBE Vector Offset Line Join", 2.0),
                    ],
                )
                .into(),
            );
        }
        if let Some([position, length]) = trimmed {
            let least = match solid || caps != 1.0 {
                true => 0.0,
                false => SLIVER,
            };
            let offset = position.scaled(360.0, 0.0);
            // Less than nothing of it is nothing.
            let end = match length.keys().any(|(_, length)| length < 0.0) {
                true => self.stream(&[&length], Kind::Bent, |v| {
                    number(&[v[0].max(0.0) * (100.0 - least) + least])
                }),
                false => {
                    let end = length.scaled(100.0 - least, least);
                    self.stream(&[&end], Kind::Numbers, number)
                }
            };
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
        if !look.bare {
            contents.push(self.paint(id, solid, caps, width).into());
        }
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
        let line = self.look.outline;
        let id = match self.look.color {
            Some(color) => {
                self.seen(id, &["Red", "Green", "Blue", "Alpha"]);
                color
            }
            None => id,
        };
        let color = ["Red", "Green", "Blue"].map(|name| self.number(id, name, 1.0));
        let black = self.is_black(id);
        let color = self.stream(&[&color[0], &color[1], &color[2]], Kind::Straight, |v| {
            Kept::Color(Color {
                r: v[0].clamp(0.0, 1.0),
                g: v[1].clamp(0.0, 1.0),
                b: v[2].clamp(0.0, 1.0),
                a: 1.0,
            })
        });
        let alpha = match (self.thin == Some(id), self.look.color) {
            (true, _) => Channel::Still(1.0),
            // Its shape has an alpha and an opacity of its own.
            (false, Some(color)) => {
                let opacity = self.fixed(color, "Opacity", 1.0);
                self.number(id, "Alpha", 1.0).scaled(opacity, 0.0)
            }
            (false, None) => self.number(id, "Alpha", 1.0),
        };
        if alpha.still() != Some(1.0) && !black {
            self.note(
                id,
                "how much of its colour stays where its alpha is below 1 (as much as the alpha)",
            );
        }
        let alpha = alpha.scaled(100.0, 0.0);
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
        let (line, thick, usual) = match line {
            Some(line) => (line, "Thickness", 0.01),
            None => (id, "BorderWidth", 0.0),
        };
        let wide = self.number(line, thick, usual).scaled(width, 0.0);
        let wide = self.stream(&[&wide], Kind::Numbers, number);
        // The file counts bevel, round, miter and butt, round, square.
        // A mask that says nothing has corners, a shape round ones.
        let usual = match self.graph.tool(line).kind.as_str() {
            "RectangleMask" => 2.0,
            _ => 1.0,
        };
        let join = match self.fixed(line, "JoinStyle", usual) {
            0.0 => 3.0,
            1.0 => 2.0,
            _ => 1.0,
        };
        let miter = self.fixed(line, "MiterLimit", 10.0);
        Group::new(
            "ADBE Vector Graphic - Stroke",
            vec![
                self.colored(id, "Red", "ADBE Vector Stroke Color", color),
                self.driven(id, "Alpha", "ADBE Vector Stroke Opacity", alpha),
                self.driven(line, thick, "ADBE Vector Stroke Width", wide),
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

/// What the tools after a shape make of how it looks.
#[derive(Debug, Clone, Default)]
pub(super) struct Look {
    /// The one that gives its colour.
    color: Option<Id>,
    /// The one that draws the line around it in its place.
    outline: Option<Id>,
    /// Those that grow or shrink it, the last applied first.
    grown: Vec<Id>,
    /// Another paints its outline.
    bare: bool,
}

/// An outline, and how it is drawn.
pub(super) struct Drawn {
    pub(super) outline: Group,
    /// Where the drawn part of it starts and how long that is, when it is
    /// not all of it.
    pub(super) trimmed: Option<[Channel; 2]>,
    /// It is filled, not a line.
    pub(super) solid: bool,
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
