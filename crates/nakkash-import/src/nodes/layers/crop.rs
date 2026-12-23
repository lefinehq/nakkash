//! Windows on a picture: one cut to a new frame, and one that keeps only
//! what lies in a part of its own.

use super::mask::{ADD, atom};
use super::place::{Move, Spot};
use super::{LARGEST, Lowering, Picture};
use crate::model::{Path, Property, Value as Kept, Vertex};
use crate::nodes::channel::{Channel, Kind};
use crate::nodes::graph::{Id, Source};

impl Lowering<'_> {
    /// The window `id` cuts out of its picture, as a composition of the
    /// window's size. Its corner is counted in px from the bottom left of
    /// the picture, and it may reach past it.
    pub(super) fn cropped(&mut self, id: Id) -> Option<Picture> {
        let picture = self.passed(id)?;
        // The panel kept the window in the middle while it was sized; where
        // that put it is in the offsets.
        self.seen(id, &["AutoCrop", "KeepCentered", "ResetOffset"]);
        let [width, height] = picture.size;
        let sides = [("XSize", width), ("YSize", height)];
        if sides
            .iter()
            .any(|(name, _)| self.graph.input(id, name).is_none())
        {
            self.note(
                id,
                "a size of a window the file does not state (its input's)",
            );
        }
        let to = sides.map(|(name, usual)| {
            let side = self.fixed(id, name, usual);
            side.round().clamp(1.0, LARGEST)
        });
        let [across, up] = ["XOffset", "YOffset"].map(|name| self.number(id, name, 0.0));
        let whole = [&across, &up].iter().all(|by| by.still() == Some(0.0));
        if whole && to == picture.size {
            return Some(picture);
        }
        // Where the picture's middle is in the window.
        let spot = Spot::Sides(
            across.scaled(-1.0 / to[0], width / 2.0 / to[0]),
            up.scaled(-1.0 / to[1], height / 2.0 / to[1]),
        );
        let picture = self.moved(id, picture, &Move::to(spot), to);
        let name = self.graph.tool(id).name.clone();
        let item = self.item(&name, picture);
        Some(self.showing(id, item, to))
    }

    /// The picture of `id` where its domain is, and nothing around it.
    pub(super) fn bounded(&mut self, id: Id) -> Option<Picture> {
        // The sides of the domain in fractions of the picture, y up, and
        // where they are when the file leaves them out.
        const SIDES: [(&str, f64); 4] =
            [("Left", 0.0), ("Right", 1.0), ("Bottom", 0.0), ("Top", 1.0)];
        let sets = self.choice(id, "Mode").as_deref() == Some("Set");
        let moves = SIDES
            .iter()
            .any(|(name, _)| self.graph.input(id, name).is_some());
        let other = matches!(self.graph.source(id, "Foreground"), Source::Tool(_));
        if other || (moves && !sets) {
            return self.unlike(id);
        }
        if !moves {
            return self.passed(id);
        }
        let sides = SIDES.map(|(name, usual)| self.number(id, name, usual));
        let still = |at: usize| sides[at].still();
        let none = |low: usize, high: usize| match (still(low), still(high)) {
            (Some(low), Some(high)) => high <= low,
            _ => false,
        };
        if none(0, 1) || none(2, 3) {
            self.seen(id, &["Input"]);
            return Some(Picture::empty(self.size_of(id)));
        }
        let picture = self.passed(id)?;
        let past = |at: usize, low: bool| match still(at) {
            Some(side) if low => side <= 0.0,
            Some(side) => side >= 1.0,
            None => false,
        };
        if past(0, true) && past(1, false) && past(2, true) && past(3, false) {
            return Some(picture);
        }
        let [width, height] = picture.size;
        Some(self.outlined(id, picture, |lowering, single| {
            let unit = single.unit.unwrap_or([1.0; 2]);
            let into = |x: f64, y: f64| Vertex {
                point: [
                    (x * width - single.origin[0]) / unit[0],
                    ((1.0 - y) * height - single.origin[1]) / unit[1],
                ],
                in_tangent: [0.0; 2],
                out_tangent: [0.0; 2],
            };
            let all: [&Channel; 4] = std::array::from_fn(|at| &sides[at]);
            let outline = lowering.stream(&all, Kind::Straight, |v| {
                let (left, right) = (v[0], v[1].max(v[0]));
                let (bottom, top) = (v[2], v[3].max(v[2]));
                Kept::Path(Path {
                    closed: true,
                    vertices: vec![
                        into(left, top),
                        into(right, top),
                        into(right, bottom),
                        into(left, bottom),
                    ],
                })
            });
            let outline = Property::new("ADBE Mask Shape", outline);
            vec![atom(0, ADD, false, outline).into()]
        }))
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/crop.rs"]
mod tests;
