//! Pictures shown at another time than the composition's.

use super::{Lowering, Picture};
use crate::model::{Property, Stream};
use crate::nodes::channel::{Channel, Kind};
use crate::nodes::graph::Id;

use super::place::number;

impl Lowering<'_> {
    /// The picture of `id` at the frame its source time says.
    pub(super) fn retimed(&mut self, id: Id) -> Option<Picture> {
        let picture = self.passed(id)?;
        if self.graph.input(id, "SourceTime").is_none() {
            self.note(id, "`TimeStretcher` (its input goes through as it is)");
            return Some(picture);
        }
        let source = self.number(id, "SourceTime", self.clock.start);
        // Frames of the file to seconds of the composition it is made into.
        let seconds: Channel =
            source.scaled(1.0 / self.clock.rate, -self.clock.start / self.clock.rate);
        let remap = match seconds.still() {
            Some(at) => Stream::Static(number(&[at])),
            None => self.stream(&[&seconds], Kind::Numbers, number),
        };
        let whole = Picture {
            single: None,
            ..picture
        };
        let mut picture = self.whole(id, whole, true);
        picture.layers[0]
            .properties
            .children
            .push(Property::new("ADBE Time Remapping", remap).into());
        Some(picture)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/time.rs"]
mod tests;
