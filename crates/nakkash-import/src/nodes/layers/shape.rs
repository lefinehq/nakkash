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
use crate::layered::{own_merge, own_offset, own_text};
use crate::model::{Child, Color, Group, Path, Property, Stream, Value as Kept, Vertex};
use crate::nodes::graph::{Id, Source};
use crate::nodes::model::{Polyline, Value};
use crate::outline::{Outline, around_words, corner, ellipse, in_px, rounded, written};

/// The most corners an outline may have.
const MAX_CORNERS: f64 = 1000.0;
/// The most inputs of a merge of shapes that are followed.
pub(super) const MAX_INPUTS: usize = 256;
/// The most copies of a shape.
const MAX_COPIES: f64 = 10_000.0;
/// The text among the shapes.
pub(super) const TEXT: &str = "sText";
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
        if self.needs_pictures(id) {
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

    /// The tools whose shapes `id` takes.
    fn taken_by(&self, id: Id) -> Vec<Id> {
        std::iter::once("Input".to_owned())
            .chain((0..=MAX_INPUTS).map(|i| format!("Input{i}")))
            .filter_map(|name| match self.graph.source(id, &name) {
                Source::Tool(port) => Some(port.tool),
                _ => None,
            })
            .collect()
    }

    /// Whether `is` holds for one of the tools behind `id`.
    fn behind(&self, id: Id, is: &dyn Fn(&Self, Id) -> bool) -> bool {
        self.behind_by(id, is, 0)
    }

    fn behind_by(&self, id: Id, is: &dyn Fn(&Self, Id) -> bool, deep: usize) -> bool {
        deep < MOST_DEEP
            && self
                .taken_by(id)
                .into_iter()
                .any(|of| is(self, of) || self.behind_by(of, is, deep + 1))
    }

    /// Whether what `id` draws of shapes takes a picture of each: a text is
    /// among them, or the line around one is joined or cut, which is an area
    /// and no outline here.
    fn needs_pictures(&self, id: Id) -> bool {
        let kind = |of: Id| (self.graph.tool(of).kind.as_str(), self.graph.tool(of).off);
        let is = |at: &Self, of: Id| {
            kind(of).0 == TEXT
                || kind(of) == ("sBoolean", false)
                    && at.behind(of, &|_, line| kind(line) == ("sOutline", false))
        };
        is(self, id) || self.behind(id, &is)
    }

    /// Whether `id` draws a part of the outline of what a text among its
    /// shapes is no more than a box of: then the box is a shape as well,
    /// once it is known how large the text is ([D485]).
    ///
    /// [D485]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D485-the-box-of-a-text-is-a-shape-where-its-outline-is-drawn.md
    fn traces_boxes(&mut self, id: Id) -> bool {
        let tool = self.graph.tool(id);
        if tool.kind != "sOutline" || tool.off || self.trim(id).is_none() {
            return false;
        }
        let mut texts = Vec::new();
        let mut left = self.taken_by(id);
        while let Some(of) = left.pop() {
            match self.graph.tool(of).kind.as_str() {
                TEXT => texts.push(of),
                // The line of a line is no outline.
                "sOutline" => return false,
                _ => left.extend(self.taken_by(of)),
            }
            if left.len() + texts.len() > MAX_INPUTS {
                return false;
            }
        }
        // Each is asked for, so that all are measured at once.
        texts.dedup();
        texts.retain(|text| !self.graph.tool(*text).off);
        let known: Vec<bool> = texts
            .into_iter()
            .map(|text| self.sole_box(text).is_some())
            .collect();
        !known.is_empty() && known.into_iter().all(|known| known)
    }

    /// The left, top, right and foot of the box that is all the text `id`
    /// draws, in px of its picture, and how round its corners are; `None`
    /// where it draws more or its size is not known yet.
    fn sole_box(&mut self, id: Id) -> Option<([f64; 4], f64)> {
        let round = self.box_alone(id)?;
        let of = (self.sizes.part, id.number());
        match self.sizes.layouts.text(of, true) {
            Some(Ok(edges)) => Some((edges, round)),
            Some(Err(_)) => None,
            None => {
                self.formulas.unmeasured.insert((id, true));
                None
            }
        }
    }

    /// The box that is all the text `id` draws, as a shape.
    fn boxed(&mut self, id: Id, width: f64) -> Option<Child> {
        let ([left, top, right, foot], round) = self.sole_box(id)?;
        let size = self.size(id);
        let sides = [right - left, foot - top];
        let corner = Channel::Still((2.0 * round / sides[0].min(sides[1])).min(1.0));
        let [w, h] = sides.map(|side| Channel::Still(side / width));
        let x = Channel::Still((left + right - size[0]) / 2.0 / width);
        let y = Channel::Still((size[1] - top - foot) / 2.0 / width);
        // From its upper left corner, clockwise ([D485]).
        let outline = self.outline(&[&w, &h, &corner], Kind::Straight, true, width, |v| {
            around_words(v[0], v[1], v[2] * v[0].min(v[1]) / 2.0)
        });
        let drawn = Drawn {
            outline,
            trimmed: None,
            solid: true,
        };
        Some(self.painted(id, drawn, [&x, &y], "Angle", width))
    }

    /// The shapes `id` draws where a text is among them: each a picture, so
    /// that the text stays one ([D456]).
    ///
    /// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
    fn with_texts(&mut self, id: Id, size: [f64; 2]) -> Picture {
        // Shapes stay outlines until the renderer draws them ([D479]).
        //
        // [D479]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D479-shapes-stay-outlines-until-they-are-drawn.md
        let before = std::mem::replace(&mut self.outlined, true);
        let picture = self.pictured_on(id, "Input", size);
        self.outlined = before;
        let picture = picture.unwrap_or(Picture::empty(size));
        self.masked_by(id, picture)
    }

    /// The shape on the input `name` of `id` as a picture of `size`.
    fn pictured_on(&mut self, id: Id, name: &str, size: [f64; 2]) -> Option<Picture> {
        let Source::Tool(port) = self.read(id, name, Wants::Other) else {
            return None;
        };
        let id = port.tool;
        let tool = self.graph.tool(id);
        if !self.needs_pictures(id) || self.traces_boxes(id) {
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
            ("sExpand", false) => self
                .pictured_on(id, "Input", size)
                .map(|picture| self.grown_words(id, picture)),
            ("sOutline", false) => self
                .pictured_on(id, "Input", size)
                .map(|picture| self.lined_words(id, picture)),
            ("sDuplicate", false) => self
                .pictured_on(id, "Input", size)
                .map(|picture| self.repeated_words(id, picture)),
            ("sBoolean", false) => {
                let look = std::mem::take(&mut self.look);
                let inputs = ["Input1", "Input2"].map(|name| self.pictured_on(id, name, size));
                self.look = look;
                self.combined_words(id, inputs, size)
            }
            ("Switch", false) => {
                let mut shown = Vec::new();
                for (name, share) in self.switched(id) {
                    if let Some(picture) = self.pictured_on(id, &name, size) {
                        let picture = self.single(id, picture);
                        shown.push(self.faded(id, picture, &share, "Source"));
                    }
                }
                Some(stacked(size, shown))
            }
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
    pub(super) fn shape_on(&mut self, id: Id, name: &str, width: f64) -> Option<Child> {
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
    pub(super) fn shape(&mut self, id: Id, width: f64) -> Option<Child> {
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
            ("sJitter", false) => self.strewn(id, width),
            ("sBoolean", false) => Some(self.combined(id, width)),
            ("Switch", false) => Some(self.one_of(id, width)),
            (TEXT, false) => self.boxed(id, width),
            ("sOutline" | "sExpand" | "sChangeStyle", false) => {
                let before = self.look.clone();
                match tool.kind.as_str() {
                    // The one nearest to the picture has the last word.
                    "sOutline" => {
                        self.look.outline = self.look.outline.or(Some(id));
                        // What grows the line does not grow its shape.
                        let after = std::mem::take(&mut self.look.grown);
                        self.look.widened.extend(after);
                    }
                    "sChangeStyle" => self.look.color = self.look.color.or(Some(id)),
                    _ => self.look.grown.push(id),
                }
                let shape = self.shape_on(id, "Input", width);
                self.look = before;
                shape
            }
            ("sPolygon" | "sBSpline", false) => self.polygon(id, width),
            ("sRectangle" | "sEllipse" | "sNGon" | "sStar", false) => {
                Some(self.primitive(id, width))
            }
            (
                "sRectangle" | "sEllipse" | "sNGon" | "sStar" | "sPolygon" | "sBSpline" | TEXT,
                true,
            ) => None,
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

    /// The shape wired to `id` that the number of the switch says, as large
    /// as it is while it does and as nothing else.
    fn one_of(&mut self, id: Id, width: f64) -> Child {
        let mut shapes = Vec::new();
        for (name, shown) in self.switched(id) {
            let Some(shape) = self.shape_on(id, &name, width) else {
                continue;
            };
            let shown = shown.scaled(100.0, 0.0);
            let size = self.stream(&[&shown, &shown], Kind::Numbers, vector);
            let transform = vec![Property::new("ADBE Vector Scale", size).into()];
            shapes.push(self.grouped(id, vec![shape], transform));
        }
        self.grouped(id, shapes, Vec::new())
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
        self.which_way(id);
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
        // A part of its outline counts from where that starts, which the
        // points of its shapes have a say in.
        let traced = look.traced || look.outline.is_some_and(|line| self.trim(line).is_some());
        self.look.bare = true;
        self.look.traced = traced;
        for name in ["Input1", "Input2"] {
            if let Source::Tool(port) = self.graph.source(id, name) {
                self.seen(port.tool, &["Red", "Green", "Blue", "Alpha"]);
            }
        }
        let shapes = ["Input1", "Input2"].map(|name| {
            let shape = self.shape_on(id, name, width)?;
            // Several outlines are one area, not one after another.
            Some(match outlines(&shape) > 1 {
                true => {
                    let whole = vec![still("ADBE Vector Merge Type", 2.0)];
                    let whole = Group::new("ADBE Vector Filter - Merge", whole).into();
                    self.grouped(id, vec![shape, whole], Vec::new())
                }
                false => shape,
            })
        });
        self.look = look;
        let mut contents: Vec<Child> = shapes.into_iter().flatten().collect();
        let mut how = vec![still("ADBE Vector Merge Type", mode)];
        // Where its outline starts ([D484]).
        //
        // [D484]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D484-a-merge-may-start-its-outlines-at-their-foot.md
        if traced {
            how.push(still(own_merge::START, 2.0));
        }
        contents.push(Group::new("ADBE Vector Filter - Merge", how).into());
        let goes = Goes {
            out: if traced { -1.0 } else { 1.0 },
            open: false,
        };
        self.finished(id, &mut contents, None, true, goes, width);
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
        let in_part = trimmed.is_some()
            || self.look.traced
            || line.is_some_and(|line| self.trim(line).is_some());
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
        let kind = match size.still().is_some() || lines.still() {
            true => Kind::Straight,
            false => Kind::Bent,
        };
        let mut channels = lines.channels();
        channels.push(size);
        let value = self.stream(&channels, kind, |v| {
            let (size, numbers) = v.split_last().unwrap_or((&1.0, &[]));
            let vertices = lines.between(numbers, *size);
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
        // An outline grows to the left of the way it runs.
        let out = if runs_back(&outline) { -1.0 } else { 1.0 };
        let open = starts_as(&outline).is_some_and(|path| !path.closed);
        let mut contents: Vec<Child> = vec![outline.into()];
        let goes = Goes { out, open };
        self.finished(id, &mut contents, trimmed, solid, goes, width);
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

    /// Does to the outline that ends `contents`, of `id`, what the tools
    /// after it do, and paints it: grown, drawn in part and as a line or an
    /// area.
    fn finished(
        &mut self,
        id: Id,
        contents: &mut Vec<Child>,
        trimmed: Option<[Channel; 2]>,
        solid: bool,
        goes: Goes,
        width: f64,
    ) {
        let look = self.look.clone();
        // One that is outlined is a line, and all of it or a part.
        let line = look.outline.unwrap_or(id);
        let solid = solid && look.outline.is_none();
        let trimmed = match look.outline {
            Some(line) => self.trim(line),
            None => trimmed,
        };
        let caps = self.fixed(line, "CapStyle", 1.0);
        // Each side goes out by half of what it says: a filled one by its
        // border first, whose corners it says the shape of ([D478]).
        //
        // [D478]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D478-a-filled-shape-has-a-border-too.md
        let mut grows: Vec<(Id, &str, f64)> = Vec::new();
        if solid && self.number(id, "BorderWidth", 0.0).still() != Some(0.0) {
            let join = match self.fixed(id, "JoinStyle", 1.0) {
                join if join < 1.0 => 3.0,
                join if join < 2.0 => 2.0,
                _ => 1.0,
            };
            grows.push((id, "BorderWidth", join));
        } else if solid {
            self.seen(id, &["JoinStyle"]);
        }
        let grown = look.grown.into_iter().rev();
        grows.extend(grown.map(|grown| (grown, "Amount", 2.0)));
        for (grown, name, join) in grows {
            // An area grows however its outline runs; a line has no area.
            let (out, loops) = if goes.open {
                (goes.out, 1.0)
            } else {
                (1.0, 2.0)
            };
            let amount = self.number(grown, name, 0.0).scaled(out * width / 2.0, 0.0);
            let amount = self.stream(&[&amount], Kind::Numbers, number);
            contents.push(
                Group::new(
                    "ADBE Vector Filter - Offset",
                    vec![
                        Property::new("ADBE Vector Offset Amount", amount).into(),
                        still("ADBE Vector Offset Line Join", join),
                        still(own_offset::LOOPS, loops),
                    ],
                )
                .into(),
            );
            // What is grown is an area, whose outline starts anew.
            if trimmed.is_some() || look.traced {
                let how = vec![
                    still("ADBE Vector Merge Type", 2.0),
                    still(own_merge::START, 2.0),
                ];
                contents.push(Group::new("ADBE Vector Filter - Merge", how).into());
            }
        }
        if let Some([position, length]) = trimmed {
            let least = match solid || caps != 1.0 {
                true => 0.0,
                false => SLIVER,
            };
            // Round a closed outline what goes past its end goes on at its
            // start; a line has an end there ([D484]).
            let within = |v: f64| v.clamp(0.0, 1.0);
            if goes.open && position.still() != Some(0.0) {
                let start = self.stream(&[&position, &length], Kind::Bent, |v| {
                    number(&[within(v[0].min(v[0] + v[1])) * 100.0])
                });
                let end = self.stream(&[&position, &length], Kind::Bent, |v| {
                    number(&[within(v[0].max(v[0] + v[1])) * 100.0])
                });
                let trim = vec![
                    Property::new("ADBE Vector Trim Start", start).into(),
                    Property::new("ADBE Vector Trim End", end).into(),
                ];
                contents.push(Group::new("ADBE Vector Filter - Trim", trim).into());
                if !look.bare {
                    contents.push(self.paint(id, solid, caps, width).into());
                }
                return;
            }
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
        let mut wide = self.number(line, thick, usual);
        for grown in self.look.widened.clone() {
            let more = self.number(grown, "Amount", 0.0);
            let clock = self.clock;
            wide = match (wide.still(), more.still()) {
                (Some(wide), Some(more)) => Channel::Still((wide + more).max(0.0)),
                _ => Channel::each_frame(clock, 1e-6, |at| (wide.at(at) + more.at(at)).max(0.0)),
            };
        }
        let wide = wide.scaled(width, 0.0);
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
    pub(super) fn grouped(&self, id: Id, contents: Vec<Child>, transform: Vec<Child>) -> Child {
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
    pub(super) color: Option<Id>,
    /// The one that draws the line around it in its place.
    outline: Option<Id>,
    /// Those that grow or shrink it, the last applied first.
    grown: Vec<Id>,
    /// Those that do so to the line around it.
    widened: Vec<Id>,
    /// Another paints its outline.
    bare: bool,
    /// Another draws a part of its outline.
    traced: bool,
}

/// Which way an outline goes.
#[derive(Debug, Clone, Copy)]
struct Goes {
    /// 1 where what grows it goes to its left, −1 to its right.
    out: f64,
    /// Its ends are apart.
    open: bool,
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
    /// The points whose places inputs of their own give, in fractions of the
    /// picture with y up ([D483]).
    ///
    /// [D483]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D483-points-an-input-places-and-an-expression-that-computes-one.md
    pins: Vec<(usize, [Channel; 2])>,
}

impl Lines<'_> {
    /// Whether its last point joins the first.
    pub(super) fn closed(&self) -> bool {
        self.shapes.first().is_some_and(|(_, line)| line.closed)
    }

    /// Whether it stays as it is.
    pub(super) fn still(&self) -> bool {
        self.channels().iter().all(|of| of.still().is_some())
    }

    /// What [`Self::between`] takes a number of each from.
    pub(super) fn channels(&self) -> Vec<&Channel> {
        let pins = self.pins.iter().flat_map(|(_, sides)| sides);
        std::iter::once(&self.at).chain(pins).collect()
    }

    /// Its points where its channels are at `numbers`, `size` times as large.
    pub(super) fn between(&self, numbers: &[f64], size: f64) -> Outline {
        let (at, pins) = match numbers {
            [at, pins @ ..] => (*at, pins),
            [] => return Vec::new(),
        };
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
        let mut points: Outline = from
            .points
            .iter()
            .zip(&to.points)
            .map(|(a, b)| Vertex {
                point: mix(a.at, b.at),
                in_tangent: mix(a.left, b.left),
                out_tangent: mix(a.right, b.right),
            })
            .collect();
        for ((which, _), at) in self.pins.iter().zip(pins.chunks_exact(2)) {
            if let Some(vertex) = points.get_mut(*which) {
                vertex.point = [(at[0] - 0.5) * size, (at[1] - 0.5) * size];
            }
        }
        points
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
                    pins: self.pins(id, line),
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
                pins: self.pins(id, line),
            });
        }
        let (at, _) = Channel::of(keys, self.clock)?;
        let pins = self.pins(id, line);
        Some(Lines { at, shapes, pins })
    }

    /// The points of `line`, which `id` draws, that inputs of `id` place.
    fn pins(&mut self, id: Id, line: &Polyline) -> Vec<(usize, [Channel; 2])> {
        let mut pins = Vec::new();
        for (which, name) in &line.published {
            let Some(point) = line.points.get(*which) else {
                continue;
            };
            if self.graph.input(id, name).is_none() {
                continue;
            }
            let own = point.at.map(|side| side + 0.5);
            let spot = self.spot(id, name, own);
            let sides = self.sides_of(spot, self.frame);
            pins.push((*which, sides));
        }
        pins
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

/// How many outlines `shape` leaves, two for any more than one.
fn outlines(shape: &Child) -> usize {
    let Child::Group(group) = shape else {
        return 0;
    };
    let holds = |name: &str| {
        let mut children = group.children.iter();
        children.any(|child| matches!(child, Child::Group(g) if g.match_name == name))
    };
    match group.match_name.as_str() {
        _ if holds("ADBE Vector Filter - Merge") => 1,
        _ if holds("ADBE Vector Filter - Repeater") => 2,
        name if name.starts_with("ADBE Vector Shape - ") => 1,
        _ => group.children.iter().map(outlines).sum::<usize>().min(2),
    }
}

/// A group that holds the outline `value`.
fn path(value: Stream) -> Group {
    Group::new(
        "ADBE Vector Shape - Group",
        vec![Property::new("ADBE Vector Shape", value).into()],
    )
}

/// The path of `outline` as it starts, where it is one drawn by its points.
fn starts_as(outline: &Group) -> Option<&Path> {
    outline.children.iter().find_map(|child| match child {
        Child::Property(property) => match &property.value {
            Stream::Static(Kept::Path(path)) => Some(path),
            Stream::Animated(keys) => keys.iter().find_map(|key| match &key.value {
                Kept::Path(path) => Some(path),
                _ => None,
            }),
            _ => None,
        },
        Child::Group(_) => None,
    })
}

/// Whether the path of `outline`, as it starts, runs against the clock.
fn runs_back(outline: &Group) -> bool {
    let Some(path) = starts_as(outline) else {
        return false;
    };
    // Its corners and what bends it between them.
    let points: Vec<[f64; 2]> = path
        .vertices
        .iter()
        .flat_map(|vertex| {
            [vertex.in_tangent, [0.0; 2], vertex.out_tangent]
                .map(|by| [vertex.point[0] + by[0], vertex.point[1] + by[1]])
        })
        .collect();
    let around = points.iter().zip(points.iter().cycle().skip(1));
    around.map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f64>() < 0.0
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
