//! Tools that count two pictures together, channel by channel ([D456]).
//!
//! These files keep colours multiplied by their alpha and count that like
//! any other channel, so what comes of it may have more colour than alpha:
//! such a picture lies over what is below it as its alpha says and adds the
//! rest. The scene blends opaque colours by the same sums, so each picture
//! is laid over black, once as its colours and once as its alpha, and what
//! that gives is put together again.
//!
//! [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md

use super::effect::affect;
use super::matte::{ALPHA, BLACK, BY_RED, Taken, shift};
use super::{Lowering, Picture};
use crate::model::{BlendMode, Group, Property, Stream, Value as Kept};
use crate::nodes::graph::Id;

/// The effect that takes black out of colours their alpha multiplied.
const PART: &str = "ADBE Remove Color Matting";

/// What is done with each channel of two pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sum {
    /// The first with the second blended over it.
    Blended(BlendMode),
    /// What the second leaves of 1.
    Left,
}

impl Sum {
    /// The one the file numbers `number`; 0 takes the second as it is.
    pub(super) fn numbered(number: f64) -> Option<Sum> {
        const MODES: [BlendMode; 9] = [
            BlendMode::Add,
            BlendMode::Subtract,
            // Both, either, and one of the two, as chances.
            BlendMode::Multiply,
            BlendMode::Screen,
            BlendMode::Exclusion,
            BlendMode::Multiply,
            BlendMode::Divide,
            BlendMode::Lighten,
            BlendMode::Darken,
        ];
        match number as usize {
            10 => Some(Sum::Left),
            at @ 1..=9 => Some(Sum::Blended(MODES[at - 1])),
            _ => None,
        }
    }

    /// Whether there may be more of a colour than there is alpha.
    fn is_strong(self) -> bool {
        const STRONG: [Sum; 3] = [
            Sum::Left,
            Sum::Blended(BlendMode::Subtract),
            Sum::Blended(BlendMode::Exclusion),
        ];
        STRONG.contains(&self)
    }
}

impl Lowering<'_> {
    /// `sum` of the pictures `first` and `second` of `id`, alpha and all.
    pub(super) fn summed(&mut self, id: Id, first: Picture, second: Picture, sum: Sum) -> Picture {
        let size = first.size;
        let second = self.centred(id, second, size);
        let [first, second] = [first, second].map(|picture| self.single(id, picture));
        let alphas = [&first, &second].map(|picture| self.twin(picture));
        let alphas = alphas.map(|picture| self.picked(id, picture, [Taken::Own(ALPHA); 3]));
        let colors = self.blended(id, [first, second], sum);
        let alpha = self.blended(id, alphas, sum);
        match sum.is_strong() {
            true => self.rejoined(id, colors, alpha),
            false => self.parted(id, colors, alpha),
        }
    }

    /// The opaque `colors`, which may be more than the alpha that goes with
    /// them, with that: as much as `alpha`, opaque too, is bright.
    pub(super) fn rejoined(&mut self, id: Id, colors: Picture, alpha: Picture) -> Picture {
        let size = colors.size;
        let [spare, shade] = [&colors, &alpha].map(|picture| self.twin(picture));
        let own = self.parted(id, colors, alpha);
        // What is left over of each colour, as see-through as its strongest.
        let left = self.blended(id, [spare, shade], Sum::Blended(BlendMode::Subtract));
        let mut strongest = Vec::new();
        for channel in 0..ALPHA {
            let gray = self.twin(&left);
            let mut gray = self.picked(id, gray, [Taken::Own(channel); 3]);
            for layer in &mut gray.layers {
                layer.blend_mode = BlendMode::Lighten;
            }
            strongest.append(&mut gray.layers);
        }
        let strongest = Picture {
            size,
            layers: strongest,
            single: None,
        };
        let strongest = self.whole(id, strongest, true);
        let left = self.parted(id, left, strongest);
        self.strong(id, own, left)
    }

    /// `picture` as one layer that nothing else is done to.
    pub(super) fn single(&mut self, id: Id, picture: Picture) -> Picture {
        let picture = Picture {
            single: None,
            ..picture
        };
        self.whole(id, picture, true)
    }

    /// `picture` once more: its layers have numbers of their own, name each
    /// other by them, and are as blurred by their motion.
    pub(super) fn twin(&mut self, picture: &Picture) -> Picture {
        let mut twin = picture.clone();
        let old: Vec<u32> = twin.layers.iter().map(|layer| layer.id).collect();
        for layer in &mut twin.layers {
            layer.id = self.numbers.next();
        }
        let new: Vec<u32> = twin.layers.iter().map(|layer| layer.id).collect();
        for (was, is) in old.iter().zip(&new) {
            if let Some(blur) = self.blurs.get(was).copied() {
                self.blurs.insert(*is, blur);
            }
        }
        let renumbered = |id: &mut Option<u32>| {
            if let Some(at) = id.and_then(|id| old.iter().position(|&was| was == id)) {
                *id = Some(new[at]);
            }
        };
        for layer in &mut twin.layers {
            renumbered(&mut layer.matte_layer);
            renumbered(&mut layer.parent);
        }
        twin
    }

    /// `sum` of two pictures, each over black, as an opaque one.
    pub(super) fn blended(&mut self, id: Id, [first, second]: [Picture; 2], sum: Sum) -> Picture {
        let size = first.size;
        let second = self.blackened(id, second);
        let (below, mode) = match sum {
            Sum::Blended(mode) => (self.blackened(id, first), mode),
            Sum::Left => (self.white(id, size), BlendMode::Subtract),
        };
        let mut layers = second.layers;
        for layer in &mut layers {
            layer.blend_mode = mode;
        }
        layers.extend(below.layers);
        let both = Picture {
            size,
            layers,
            single: None,
        };
        self.whole(id, both, true)
    }

    /// The opaque `colors`, which an alpha as bright as `alpha` has already
    /// multiplied, with that alpha.
    pub(super) fn parted(&mut self, id: Id, colors: Picture, mut alpha: Picture) -> Picture {
        affect(&mut alpha, shift(BY_RED));
        let cut = self.matted_with(id, colors, alpha, false);
        let mut cut = self.whole(id, cut, false);
        let black = Stream::Static(Kept::Color(BLACK));
        let part = Property::new(format!("{PART}-0001"), black);
        affect(&mut cut, Group::new(PART, vec![part.into()]));
        cut
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/arithmetic.rs"]
mod tests;
