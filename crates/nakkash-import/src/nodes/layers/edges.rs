//! What a tool that moves a picture shows past its edges ([D409]): nothing,
//! or the picture again.
//!
//! [D409]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D409-past-its-edges-a-moved-picture-goes-on.md

use super::effect::affect;
use super::place::{Move, number};
use super::{Lowering, Picture};
use crate::model::{Group, Property, Stream, Value as Kept};
use crate::nodes::graph::Id;

/// The effect that tiles a layer.
const TILE: &str = "ADBE Tile";
/// The most pictures laid side by side.
const MOST: f64 = 25.0;
/// The parts of a frame a motion is looked at.
const STEP: f64 = 0.5;
/// The most moments a motion is looked at.
const MOMENTS: usize = 20_000;
/// How much further than it was found to reach it is filled, as a share of
/// the picture: what lies between two moments.
const SPARE: f64 = 0.02;

impl Lowering<'_> {
    /// `picture`, which `id` moves by `by` in a frame of the size `to`, gone
    /// on past its edges as far as the frame shows them, as the tool says.
    pub(super) fn beyond(
        &mut self,
        id: Id,
        picture: Picture,
        by: &Move<'_>,
        to: [f64; 2],
    ) -> Picture {
        // The picture again, its edge drawn out ([D476]), or it mirrored.
        //
        // [D476]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D476-two-sizes-and-what-lies-past-the-edge.md
        let mirrors = match self.fixed(id, "Edges", 0.0) {
            0.0 => return picture,
            1.0 => 0.0,
            2.0 => 2.0,
            3.0 => 1.0,
            _ => {
                self.note(
                    id,
                    "filling past the edges in a way that is not known (left empty)",
                );
                return picture;
            }
        };
        let reach = self.reach(by, picture.size, to);
        if reach.iter().all(|reach| *reach <= 1.0) {
            return picture;
        }
        if reach.iter().any(|reach| *reach > MOST) {
            self.note(
                id,
                format!("filling past the edges further than {MOST} pictures (left empty)"),
            );
        }
        let size = picture.size;
        // It is the frame that is repeated, not what is drawn in it.
        let framed = picture
            .single
            .is_some_and(|single| single.free && single.unit == Some(size));
        let picture = match framed {
            true => picture,
            false => Picture {
                single: None,
                ..picture
            },
        };
        let picture = self.whole(id, picture, true);
        let mut picture = self.settled(id, picture);
        let [across, down] = reach.map(|reach| reach.clamp(1.0, MOST) * 100.0);
        let still = |name: &str, value: Kept| {
            Property::new(format!("{TILE}-{name}"), Stream::Static(value)).into()
        };
        let count = |value: f64| number(&[value]);
        let tile = Group::new(
            TILE,
            vec![
                still("0001", Kept::Vector2(size.map(|side| side / 2.0))),
                still("0002", count(100.0)),
                still("0003", count(100.0)),
                still("0004", count(across)),
                still("0005", count(down)),
                still("0006", count(mirrors)),
                still("0007", count(0.0)),
                still("0008", count(0.0)),
            ],
        );
        affect(&mut picture, tile);
        picture
    }

    /// How many pictures of the size `size` about the middle of one that
    /// `by` moves a frame of the size `to` ever shows, across and down.
    fn reach(&mut self, by: &Move<'_>, size: [f64; 2], to: [f64; 2]) -> [f64; 2] {
        let spot = self.sides_of(by.spot.clone(), to);
        let clock = self.clock;
        let count = ((clock.end - clock.start) / STEP).ceil().max(0.0) as usize + 1;
        let step = STEP * (count as f64 / MOMENTS as f64).max(1.0);
        let mut reach = [1.0_f64; 2];
        for i in 0..count.min(MOMENTS) {
            let frame = clock.start + i as f64 * step;
            let at = |channels: &[crate::channel::Channel; 2]| {
                [channels[0].at(frame), channels[1].at(frame)]
            };
            let (pivot, spot, scale) = (at(&by.pivot), at(&spot), at(&by.size));
            // Of nothing there is no more.
            if scale.iter().any(|scale| scale.abs() < f64::EPSILON) {
                continue;
            }
            let (sin, cos) = by.turn.at(frame).to_radians().sin_cos();
            for corner in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
                // From where the pivot is put, turned and sized back.
                let [x, y] =
                    [0, 1].map(|side| (corner[side] - spot[side] - pivot[side] + 0.5) * to[side]);
                let back = [(x * cos + y * sin), (y * cos - x * sin)];
                for side in 0..2 {
                    let from_middle = pivot[side] - 0.5 + back[side] / scale[side] / size[side];
                    reach[side] = reach[side].max(from_middle.abs() * 2.0);
                }
            }
        }
        reach.map(|reach| match reach > 1.0 + 1e-9 {
            true => reach + SPARE,
            false => 1.0,
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/edges.rs"]
mod tests;
