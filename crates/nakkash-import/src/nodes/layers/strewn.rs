//! Shapes that each stray from their place by chance ([D467]).
//!
//! [D467]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D467-what-a-composition-draws-by-chance-is-known.md

use super::Lowering;
use super::computed::Wants;
use crate::model::{Child, Property, Stream, Value as Kept};
use crate::nodes::chance::Twister;
use crate::nodes::graph::{Id, Source};

/// The most shapes that are drawn one by one.
const MOST: usize = 400;
/// How far apart the seeds of two shapes that follow each other are.
const APART: usize = 23_567;

/// A move in widths of the picture, y up: sized and turned about the middle,
/// then shifted.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Step {
    to: [f64; 2],
    size: [f64; 2],
    /// In degrees, against the clock.
    turn: f64,
}

impl Step {
    const NONE: Step = Step {
        to: [0.0; 2],
        size: [1.0; 2],
        turn: 0.0,
    };

    fn moves(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let (sin, cos) = self.turn.to_radians().sin_cos();
        let (x, y) = (x * self.size[0], y * self.size[1]);
        [
            x * cos - y * sin + self.to[0],
            x * sin + y * cos + self.to[1],
        ]
    }

    /// As the transform of a group in a picture `width` wide, sized and
    /// turned about `about`.
    fn transform(&self, about: [f64; 2], width: f64) -> Vec<Child> {
        let still = |name: &str, value: Kept| Property::new(name, Stream::Static(value)).into();
        let px = |[x, y]: [f64; 2]| Kept::Vector2([x * width, -y * width]);
        let to = [0, 1].map(|axis| about[axis] + self.to[axis]);
        vec![
            still("ADBE Vector Anchor", px(about)),
            still("ADBE Vector Position", px(to)),
            still(
                "ADBE Vector Scale",
                Kept::Vector2(self.size.map(|size| size * 100.0)),
            ),
            still("ADBE Vector Rotation", Kept::Number(-self.turn)),
        ]
    }
}

/// One shape of several, and what is done to it, the first step first.
#[derive(Debug, Clone)]
struct Piece {
    leaf: Id,
    steps: Vec<Step>,
    number: usize,
}

/// The ranges what a shape strays by is drawn from, in the order the draws
/// are made.
struct Ranges([[f64; 2]; Ranges::NAMES.len()]);

impl Ranges {
    /// Each input's name and what it is by default.
    const NAMES: [(&'static str, f64); 5] = [
        ("SizeX", 1.0),
        ("SizeY", 1.0),
        ("Rotate", 0.0),
        ("OffsetX", 0.0),
        ("OffsetY", 0.0),
    ];

    /// What the shape numbered `number` strays by, from the seed `seed`.
    fn of(&self, seed: f64, number: usize) -> Step {
        let first = seed.ceil().max(0.0) as u32;
        let mut chance = Twister::new(first.wrapping_add((APART * number) as u32));
        let [wide, high, turn, across, up] = self.0.map(|[least, most]| {
            let drawn = chance.draw();
            least + (most - least) * drawn
        });
        Step {
            to: [across, up],
            size: [wide, high],
            turn,
        }
    }
}

impl Lowering<'_> {
    /// The shapes wired to `id`, each sized, turned and moved about its own
    /// place by chance: a number of its own starts each one's.
    pub(super) fn strewn(&mut self, id: Id, width: f64) -> Option<Child> {
        if self
            .choice(id, "JitterMode")
            .is_some_and(|mode| mode != "Fixed")
        {
            self.note(id, "shapes that stray anew at each frame (as at the first)");
        }
        let points = ["OffsetX", "OffsetY"];
        for name in points {
            for end in ["Min", "Max"] {
                self.unless(id, &[(&format!("Point.{name}.{end}"), 0.0)]);
            }
        }
        let on = self.fixed(id, "ShapeJitter", 1.0) != 0.0;
        let ranges = Ranges::NAMES.map(|(name, usual)| {
            ["Min", "Max"].map(|end| self.fixed(id, &format!("Shape.{name}.{end}"), usual))
        });
        let ranges = Ranges(ranges);
        let seed = self.fixed(id, "RandomSeed", 0.0);
        let mut number = 0;
        let pieces = match self.read(id, "Input", Wants::Other) {
            Source::Tool(port) => self.pieces(port.tool, &mut number),
            _ => None,
        };
        let Some(pieces) = pieces else {
            self.note(id, "`sJitter` of shapes joined to each other (as they are)");
            return self.shape_on(id, "Input", width);
        };
        let mut shapes = Vec::new();
        for piece in pieces {
            let Some(mut shape) = self.shape(piece.leaf, width) else {
                continue;
            };
            let sides = ["Translate.X", "Translate.Y"].map(|name| {
                match self.graph.input(piece.leaf, name).is_some() {
                    true => self.fixed(piece.leaf, name, 0.0),
                    false => 0.0,
                }
            });
            let mut place = sides;
            for step in &piece.steps {
                shape = self.grouped(piece.leaf, vec![shape], step.transform([0.0; 2], width));
                place = step.moves(place);
            }
            let by = match on {
                true => ranges.of(seed, piece.number),
                false => Step::NONE,
            };
            shapes.push(self.grouped(id, vec![shape], by.transform(place, width)));
        }
        Some(self.grouped(id, shapes, Vec::new()))
    }

    /// The single shapes `id` gives, numbered on from `number` as they are
    /// drawn. `None` for shapes that are not simply copied and moved, and for
    /// too many.
    fn pieces(&mut self, id: Id, number: &mut usize) -> Option<Vec<Piece>> {
        let tool = self.graph.tool(id);
        let kind = tool.kind.as_str();
        let leaf = [
            "sRectangle",
            "sEllipse",
            "sNGon",
            "sStar",
            "sPolygon",
            "sBSpline",
        ];
        if leaf.contains(&kind) && !tool.off {
            let piece = Piece {
                leaf: id,
                steps: Vec::new(),
                number: *number,
            };
            *number += 1;
            return Some(vec![piece]);
        }
        if !["sDuplicate", "sTransform", "PipeRouter"].contains(&kind) || !self.enter(id) {
            return None;
        }
        let found = self.copied_pieces(id, tool.off || kind == "PipeRouter", number);
        self.leave(id);
        found
    }

    fn copied_pieces(&mut self, id: Id, passes: bool, number: &mut usize) -> Option<Vec<Piece>> {
        let Source::Tool(port) = self.read(id, "Input", Wants::Other) else {
            return Some(Vec::new());
        };
        let from = port.tool;
        if passes {
            return self.pieces(from, number);
        }
        let step = Step {
            to: ["XOffset", "YOffset"].map(|name| self.fixed(id, name, 0.0)),
            size: ["XSize", "YSize"].map(|name| self.fixed(id, name, 1.0)),
            turn: self.fixed(id, "ZRotation", 0.0),
        };
        if self.graph.tool(id).kind == "sTransform" {
            let pivot = ["XPivot", "YPivot"].map(|name| self.fixed(id, name, 0.0));
            let mut found = self.pieces(from, number)?;
            let back = Step {
                to: pivot.map(|side| -side),
                ..Step::NONE
            };
            let step = Step {
                to: [0, 1].map(|axis| step.to[axis] + pivot[axis]),
                ..step
            };
            for piece in &mut found {
                piece.steps.extend([back, step]);
            }
            return Some(found);
        }
        self.unless(id, &[("TimeOffset", 0.0)]);
        self.which_way(id);
        let copies = self.fixed(id, "Copies", 1.0).round().max(0.0) as usize;
        let mut found = Vec::new();
        for copy in 0..=copies {
            let own = self.pieces(from, number)?;
            let times = copy as f64;
            let by = Step {
                to: step.to.map(|side| side * times),
                size: step.size.map(|side| side.powi(copy as i32)),
                turn: step.turn * times,
            };
            found.extend(own.into_iter().map(|mut piece| {
                piece.steps.push(by);
                piece
            }));
            if found.len() > MOST {
                return None;
            }
        }
        Some(found)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/strewn.rs"]
mod tests;
