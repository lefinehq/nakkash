//! Pictures moved by the levels of another ([D466]).
//!
//! [D466]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D466-a-map-may-move-from-any-level-and-draw-nearer.md

use super::effect::affect;
use super::glitch::parameters;
use super::place::{number, vector};
use super::{Lowering, Picture};
use crate::channel::{Channel, Kind};
use crate::model::{Group, Stream, Value as Kept};
use crate::nodes::graph::Id;

/// The model's move by a map.
pub(super) const MAP_MOVE: &str = "MapMove";
/// How much nearer to the centre a pixel is read where the map is white and
/// the refraction is 1.
const NEARER: f64 = 0.512;
/// How strong the refraction is where the file states nothing.
const REFRACTION: f64 = 0.1;
/// The channels of a map: its alpha, and its luma, which every number above
/// means too.
const ALPHA: f64 = 3.0;
const LUMA: f64 = 4.0;

impl Lowering<'_> {
    /// The picture of `id` with each pixel read from where the levels of
    /// another picture point: nearer to a centre, or so far across and up.
    pub(super) fn displaced(&mut self, id: Id) -> Option<Picture> {
        let picture = self.wired(id, "Input")?;
        let Some(map) = self.wired(id, "Foreground") else {
            return Some(picture);
        };
        let across = self.fixed(id, "Type", 0.0) != 0.0;
        self.unless(id, &[("LightPower", 0.0), ("Spread", 0.0)]);
        self.seen(id, &["LightAngle", "LightChannel"]);
        let size = picture.size;
        let still = |n: f64| Stream::Static(Kept::Number(n));
        let mut parts;
        let channels;
        if across {
            self.seen(id, &["Center", "Channel", "Offset", "RefractionStrength"]);
            let from = [("XChannel", 0.0), ("YChannel", 1.0)]
                .map(|(name, usual)| self.fixed(id, name, usual).clamp(0.0, LUMA));
            // Both ways it goes by the width, and the file counts up.
            let [x, y] = [("XRefraction", 1.0), ("YRefraction", -1.0)].map(|(name, way)| {
                let far = self.number(id, name, 0.0).scaled(way * size[0] / 2.0, 0.0);
                self.stream(&[&far], Kind::Numbers, number)
            });
            let [x_rest, y_rest] = ["XOffset", "YOffset"].map(|name| {
                let rest = self.number(id, name, 0.0).scaled(-1.0, 0.0);
                self.stream(&[&rest], Kind::Numbers, number)
            });
            parts = vec![
                ("Across", x),
                ("Down", y),
                ("AcrossRest", x_rest),
                ("DownRest", y_rest),
                ("AcrossFrom", still(from[0])),
                ("DownFrom", still(from[1])),
            ];
            channels = from.to_vec();
        } else {
            let others = [
                "XChannel",
                "XOffset",
                "XRefraction",
                "YChannel",
                "YOffset",
                "YRefraction",
            ];
            self.seen(id, &others);
            self.unless(id, &[("Offset", 0.0)]);
            let from = self.fixed(id, "Channel", LUMA).clamp(0.0, LUMA);
            let strength = self.number(id, "RefractionStrength", REFRACTION);
            let zoom = self.stream(&[&strength.scaled(NEARER, 0.0)], Kind::Numbers, number);
            let centre = self.spot(id, "Center", [0.5, 0.5]);
            let [x, y] = self.sides_of(centre, size);
            let [x, y] = [x.scaled(size[0], 0.0), y.scaled(-size[1], size[1])];
            let none = Channel::Still(0.0);
            parts = vec![
                ("Across", still(0.0)),
                ("Down", still(0.0)),
                ("Zoom", zoom),
                ("Center", self.stream(&[&x, &y, &none], Kind::Along, vector)),
                ("ZoomFrom", still(from)),
            ];
            channels = vec![from];
        }
        // Past the frame lies what is on its edge.
        parts.push(("Edges", still(2.0)));
        // Its colours count as they are over black, where it is see-through.
        let map = match channels.iter().all(|channel| *channel == ALPHA) {
            true => self.settled(id, map),
            false => {
                if channels.contains(&ALPHA) {
                    self.note(
                        id,
                        "a move by the alpha and a colour of one picture (as opaque)",
                    );
                }
                self.blackened(id, map)
            }
        };
        let Some(mut map) = self.single(id, map).layers.pop() else {
            return Some(picture);
        };
        // A map is no picture of its own.
        map.switches.enabled = false;
        parts.push(("Map", Stream::Static(Kept::Layer(map.id))));
        // Its place in the frame decides where it goes, so nothing of it may
        // move later without the map.
        let mut picture = self.single(id, picture);
        affect(
            &mut picture,
            Group::new(MAP_MOVE, parameters(MAP_MOVE, parts)),
        );
        picture.layers.insert(1.min(picture.layers.len()), map);
        picture.single = None;
        let picture = self.whole(id, picture, true);
        Some(self.masked_by(id, picture))
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/displace.rs"]
mod tests;
