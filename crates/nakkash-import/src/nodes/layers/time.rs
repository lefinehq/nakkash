//! Pictures shown at another time than the composition's.

use super::{LONGEST, Lowering, Picture};
use crate::channel::{Channel, Kind};
use crate::model::{Property, Stream};
use crate::nodes::graph::Id;

use super::place::number;

/// Where a tool that stretches keys starts to and where it stops, and where
/// what it takes ends, for one that states none of them.
const STRETCH: [f64; 3] = [24.0, 96.0, 120.0];
/// How far a stretched number may be from what it is at any frame, as a
/// share of how far it goes: a tenth of a px of a point.
const STRETCHED: f64 = 1e-5;

impl Lowering<'_> {
    /// The picture of `id` at the frame its source time says.
    pub(super) fn retimed(&mut self, id: Id) -> Option<Picture> {
        if self.graph.input(id, "SourceTime").is_none() {
            self.note(id, "`TimeStretcher` (its input goes through as it is)");
            return self.taken(id);
        }
        let source = self.number(id, "SourceTime", self.clock.start);
        let picture = self.over(&[&source], |lowering| lowering.taken(id))?;
        Some(self.shown_at(id, picture, &source))
    }

    /// The picture of `id`, a tool that stretches keys, with each frame at
    /// the one of the picture it takes that it shows.
    pub(super) fn stretched(&mut self, id: Id) -> Option<Picture> {
        let source = self.stretch(id);
        let picture = self.over(&[&source], |lowering| lowering.taken(id))?;
        Some(self.restretched(id, picture))
    }

    /// What `lower` makes of what is shown at the frames `sources` say: for
    /// as long as they go, which may be past the end of the composition.
    pub(super) fn over<T>(
        &mut self,
        sources: &[&Channel],
        lower: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let before = self.clock;
        let shown = sources.iter().flat_map(|source| {
            let still = source.still().into_iter();
            still.chain(source.keys().map(|(_, shown)| shown))
        });
        let last = shown.fold(f64::NEG_INFINITY, f64::max).floor() + 1.0;
        let longest = before.end.max(before.start + LONGEST);
        self.clock.end = before.end.max(last.min(longest));
        let lowered = lower(self);
        self.clock = before;
        lowered
    }

    /// `picture`, which `id`, a tool that stretches keys, takes, as it gives
    /// it.
    pub(super) fn restretched(&mut self, id: Id, picture: Picture) -> Picture {
        let source = self.stretch(id);
        let rests = source.keys().all(|(frame, shown)| frame == shown);
        match rests && source.still().is_none() {
            true => picture,
            false => self.shown_at(id, picture, &source),
        }
    }

    /// `number`, which the tool `id` that stretches keys takes, as it gives it.
    pub(super) fn stretched_number(&mut self, id: Id, number: &Channel) -> Channel {
        let source = self.stretch(id);
        number.shown_at(&source, self.clock, STRETCHED)
    }

    /// The frame of what it takes that `id`, a tool that stretches keys,
    /// gives at each frame. What it takes goes from its `SourceStart` to its
    /// `SourceEnd`, which is where the composition ends, a frame after its
    /// last. The part before `StretchStart` and the one after `StretchEnd`
    /// keep their speed, one at the start of the composition and one at its
    /// end, and the part between fills what is left between them. In a
    /// composition without room for the two it goes on as it starts ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    pub(super) fn stretch(&mut self, id: Id) -> Channel {
        let (first, last) = (self.clock.start, self.ends);
        let ends = self.fixed(id, "SourceEnd", STRETCH[2]);
        let starts = self.fixed(id, "SourceStart", 0.0);
        let from = self.fixed(id, "StretchStart", STRETCH[0]);
        let to = self.fixed(id, "StretchEnd", STRETCH[1]);
        let (head, tail) = (first + from - starts, last - (ends - to));
        let mut points = vec![(first, starts), (head, from), (tail, to), (last, ends)];
        if tail <= head || to <= from {
            points = vec![(first, starts), (last, starts + last - first)];
        }
        points.dedup_by(|next, point| next.0 <= point.0);
        for (_, shown) in &mut points {
            *shown += first;
        }
        Channel::through(&points)
    }

    /// `picture`, which `id` takes, at the frame `source` has at each.
    pub(super) fn shown_at(&mut self, id: Id, picture: Picture, source: &Channel) -> Picture {
        // Frames of the file to seconds of the composition it is made into.
        let seconds: Channel =
            source.scaled(1.0 / self.clock.rate, -self.clock.start / self.clock.rate);
        let remap = match seconds.still() {
            Some(at) => Stream::Static(number(&[at])),
            None => self.stream(&[&seconds], Kind::Numbers, number),
        };
        let size = picture.size;
        let name = self.graph.tool(id).name.clone();
        let item = self.over(&[source], |lowering| lowering.item(&name, picture));
        let mut picture = self.showing(id, item, size);
        picture.layers[0]
            .properties
            .children
            .push(Property::new("ADBE Time Remapping", remap).into());
        picture
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/time.rs"]
mod tests;
