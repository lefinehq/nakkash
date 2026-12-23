//! Tools that put the channels of pictures together anew, and those that
//! make one's alpha from something else.
//!
//! These files keep colours multiplied by their alpha, and a tool may change
//! one without the other. The scene keeps them apart, so what is made here
//! is where the two agree again: a new alpha the colours are multiplied by
//! is the picture over black, cut to that alpha, whatever its own was.

use super::computed::Wants;
use super::effect::affect;
use super::place::{Move, Spot};
use super::{Lowering, Picture};
use crate::model::{BlendMode, Color, Group, Property, Stream, Value as Kept};
use crate::nodes::channel::Channel;
use crate::nodes::graph::{Id, Source};

/// The effect that takes each channel from another, with how it counts
/// them: alpha, red, green, blue, all of one, and none.
const SHIFT: &str = "ADBE Shift Channels";
const ALPHA: usize = 3;
const FULL: f64 = 9.0;
const OFF: f64 = 10.0;

/// Black, and nothing of it see-through.
const BLACK: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// Where a channel comes from: of a picture, by its place in red, green,
/// blue and alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Taken {
    /// The background.
    Own(usize),
    /// The foreground.
    Other(usize),
    None,
    All,
    /// The mask on the input `Matte`.
    Matte,
}

/// What a tool that controls a matte does, where a mask or a matte says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Control {
    /// Nothing but its garbage matte.
    Garbage,
    /// Makes all of it opaque.
    Fill,
    /// Takes it away, where its mask is.
    Clear,
    /// Cuts it to the alpha of its foreground, or to all but that.
    Copy { matte: Id, inverted: bool },
}

impl Lowering<'_> {
    /// The picture `id` makes of the channels of two others.
    pub(super) fn recombined(&mut self, id: Id) -> Option<Picture> {
        let own = [Taken::Own(0), Taken::Own(1), Taken::Own(2)];
        match self.channels(id) {
            Some([r, g, b, Taken::Own(ALPHA)]) if [r, g, b] == own => {
                // What it has of others is in channels that are not seen.
                self.seen(id, &["Foreground", "Matte"]);
                self.wired(id, "Background")
            }
            // Colours of one picture stay multiplied by its alpha, wherever
            // they go.
            Some([r, g, b, Taken::Own(ALPHA)])
                if [r, g, b]
                    .iter()
                    .all(|from| matches!(from, Taken::Own(_) | Taken::None)) =>
            {
                let picture = self.wired(id, "Background")?;
                Some(self.picked(id, picture, [r, g, b]))
            }
            Some([r, g, b, Taken::All]) => self.opaque(id, [r, g, b]),
            _ => self.unlike(id),
        }
    }

    /// Where `id` takes red, green, blue and alpha from; `None` where it
    /// does something else with them than take them.
    fn channels(&mut self, id: Id) -> Option<[Taken; 4]> {
        let two = matches!(self.graph.source(id, "Foreground"), Source::Tool(_));
        let plain = self.fixed(id, "Operation", 0.0) == 0.0
            && self.number(id, "Blend", 1.0).still() == Some(1.0)
            && self
                .graph
                .input(id, "EffectMask")
                .is_none_or(|i| i.link.is_none());
        if !plain {
            return None;
        }
        let mut from = [Taken::None; 4];
        for (at, side) in ["Red", "Green", "Blue", "Alpha"].iter().enumerate() {
            if self.fixed(id, &format!("Process{side}"), 1.0) == 0.0 {
                return None;
            }
            let code = self.fixed(id, &format!("To{side}"), at as f64);
            from[at] = match code as u32 {
                // Without a foreground both are the background.
                n @ 0..=3 if two => Taken::Other(n as usize),
                n @ 0..=3 => Taken::Own(n as usize),
                4 => Taken::Own(at),
                n @ 5..=8 => Taken::Own(n as usize - 5),
                15 => Taken::None,
                16 => Taken::All,
                30 => Taken::Matte,
                _ => return None,
            };
        }
        // The channels beside these four are not seen.
        let more: Vec<&str> = self
            .graph
            .tool(id)
            .inputs
            .iter()
            .map(|input| input.name.as_str())
            .filter(|name| name.starts_with("To") || *name == "EnableExtraChannels")
            .collect();
        self.seen(id, &more);
        Some(from)
    }

    /// The colours `from` of the pictures of `id`, all of it opaque: each
    /// picture over black, and the two added.
    fn opaque(&mut self, id: Id, from: [Taken; 3]) -> Option<Picture> {
        if from.contains(&Taken::Matte) {
            return self.unlike(id);
        }
        let takes = |own: bool| {
            from.iter().any(|from| match from {
                Taken::Own(_) => own,
                Taken::Other(_) => !own,
                _ => false,
            })
        };
        let mut pictures = Vec::new();
        for (name, own) in [("Background", true), ("Foreground", false)] {
            self.seen(id, &[name]);
            if !takes(own) {
                continue;
            }
            let Some(picture) = self.wired(id, name) else {
                continue;
            };
            let picks = from.map(|from| match from {
                Taken::Own(at) if own => Taken::Own(at),
                Taken::Other(at) if !own => Taken::Own(at),
                _ => Taken::None,
            });
            pictures.push(self.picked(id, picture, picks));
        }
        let size = match pictures.first() {
            Some(first) => first.size,
            None => self.size_of(id),
        };
        let [r, g, b] = from.map(|from| f64::from(u8::from(from == Taken::All)));
        let base = Color { r, g, b, a: 1.0 };
        let alone = pictures.len() == 1 && base == BLACK;
        let mut layers = Vec::new();
        for picture in pictures {
            let mut picture = self.centred(id, picture, size);
            if !alone {
                picture = self.settled(id, picture);
                picture.layers[0].blend_mode = BlendMode::Add;
            }
            picture.layers.append(&mut layers);
            layers = picture.layers;
        }
        Some(self.on(id, layers, size, base))
    }

    /// `layers` over `color` in a frame of `size`, as one picture.
    fn on(
        &mut self,
        id: Id,
        mut layers: Vec<crate::model::Layer>,
        size: [f64; 2],
        color: Color,
    ) -> Picture {
        let span = self.span();
        layers.append(&mut self.plain(id, size, color, span).layers);
        let all = Picture {
            size,
            layers,
            single: None,
        };
        self.whole(id, all, true)
    }

    /// `picture` over black, and nothing of it see-through.
    fn blackened(&mut self, id: Id, picture: Picture) -> Picture {
        let size = picture.size;
        self.on(id, picture.layers, size, BLACK)
    }

    /// `picture` in the middle of a frame of `size`, noted where it has
    /// another.
    fn centred(&mut self, id: Id, picture: Picture, size: [f64; 2]) -> Picture {
        if picture.size == size {
            return picture;
        }
        self.note(id, "pictures of two sizes (one in the middle of the other)");
        self.moved(id, picture, &Move::to(Spot::middle()), size)
    }

    /// `picture` with each of its colours taken from another of its
    /// channels, or none.
    fn picked(&mut self, id: Id, picture: Picture, from: [Taken; 3]) -> Picture {
        if from == [Taken::Own(0), Taken::Own(1), Taken::Own(2)] {
            return picture;
        }
        let mut picture = self.settled(id, picture);
        let parameter = |at: usize, code: f64| {
            let value = Stream::Static(Kept::Number(code));
            Property::new(format!("{SHIFT}-{at:04}"), value).into()
        };
        let mut parameters = vec![parameter(1, 1.0)];
        for (at, from) in from.into_iter().enumerate() {
            let code = match from {
                // As much of a colour as there is alpha is all of it.
                Taken::Own(ALPHA) => FULL,
                Taken::Own(channel) => channel as f64 + 2.0,
                _ => OFF,
            };
            parameters.push(parameter(at + 2, code));
        }
        affect(&mut picture, Group::new(SHIFT, parameters));
        picture
    }

    /// The picture of `id` with its colours multiplied by its alpha: what
    /// was just given another alpha is cut to it.
    pub(super) fn multiplied(&mut self, id: Id) -> Option<Picture> {
        let Source::Tool(port) = self.read(id, "Input", Wants::Other) else {
            return self.unlike(id);
        };
        let tool = self.past_routers(port.tool);
        let masked = self
            .graph
            .input(id, "EffectMask")
            .is_some_and(|input| input.link.is_some());
        let made = self.graph.tool(tool);
        if masked || made.off || made.kind != "ChannelBoolean" {
            return self.unlike(id);
        }
        let Some([r, g, b, alpha]) = self.channels(tool) else {
            return self.unlike(id);
        };
        let input = match alpha {
            // Opaque, so nothing changes.
            Taken::All => return self.passed(id),
            Taken::Matte => "Matte",
            Taken::Other(ALPHA) => "Foreground",
            _ => return self.unlike(id),
        };
        let Source::Tool(matte) = self.read(tool, input, Wants::Other) else {
            return self.unlike(id);
        };
        let picture = self.opaque(tool, [r, g, b])?;
        Some(self.cut_to(tool, picture, matte.tool, false))
    }

    /// The picture of `id` with its matte changed as the tool says.
    pub(super) fn controlled(&mut self, id: Id) -> Option<Picture> {
        let mask = match self.graph.source(id, "EffectMask") {
            Source::Tool(port) => Some(port.tool),
            _ => None,
        };
        let foreground = match self.graph.source(id, "Foreground") {
            Source::Tool(port) => Some(port.tool),
            _ => None,
        };
        let garbage = match self.graph.source(id, "Garbage.Matte") {
            Source::Tool(port) => Some(port.tool),
            _ => None,
        };
        let is_on =
            |lowering: &mut Self, name: &str, usual: f64| lowering.fixed(id, name, usual) != 0.0;
        let combined = self.fixed(id, "MatteCombine", 0.0);
        let operation = self.fixed(id, "CombineOp", 0.0);
        let inverted = is_on(self, "InvertMatte", 0.0);
        let multiplies = is_on(self, "PostMultiplyImage", 0.0);
        let control = match combined as u32 {
            0 if !inverted && mask.is_none() => Control::Garbage,
            // Both are the same thing upside down, and neither is an
            // operation on two mattes.
            5 | 6 if (combined == 6.0) != inverted => match multiplies {
                true => Control::Clear,
                false => return self.unlike(id),
            },
            5 | 6 if mask.is_none() => Control::Fill,
            4 if operation == 0.0 && multiplies && mask.is_none() => match foreground {
                Some(matte) => Control::Copy { matte, inverted },
                None => return self.unlike(id),
            },
            _ => return self.unlike(id),
        };
        let garbage_multiplies = is_on(self, "MultiplyGarbageMatte", 1.0);
        let garbage_mode = self.fixed(id, "GarbageMatteMode", 0.0);
        if garbage.is_some()
            && (control != Control::Garbage || !garbage_multiplies || garbage_mode != 0.0)
        {
            return self.unlike(id);
        }
        // How a blur it does not have would be made, and pages of its panel.
        self.seen(
            id,
            &["Filter", "Foreground", "Garbage.MaskNest", "Solid.MaskNest"],
        );
        if control == Control::Clear && mask.is_none() {
            self.seen(id, &["Background"]);
            return Some(Picture::empty(self.size_of(id)));
        }
        let picture = self.wired(id, "Background")?;
        Some(match control {
            Control::Garbage => match garbage {
                Some(garbage) => {
                    self.seen(id, &["Garbage.Matte"]);
                    let kept = is_on(self, "Garbage.MaskInverted", 0.0);
                    self.cut_to(id, picture, garbage, !kept)
                }
                None => picture,
            },
            Control::Fill => self.blackened(id, picture),
            Control::Clear => match mask {
                Some(mask) => {
                    self.seen(id, &["EffectMask"]);
                    let inverted = is_on(self, "ApplyMaskInverted", 0.0);
                    self.cut_to(id, picture, mask, !inverted)
                }
                None => picture,
            },
            Control::Copy { matte, inverted } => {
                let picture = self.blackened(id, picture);
                self.cut_to(id, picture, matte, inverted)
            }
        })
    }

    /// The alpha of the picture the tool `id` gives, as one layer in the
    /// middle of a frame of `size`, and whether what it leaves out is meant;
    /// `None` where it gives none.
    pub(super) fn picture_mask(&mut self, id: Id, size: [f64; 2]) -> Option<(Picture, bool)> {
        let (from, inverted, level) = match self.graph.tool(id).kind == "BitmapMask" {
            true => self.bitmap(id)?,
            false if self.draws(id) => (id, false, Channel::Still(1.0)),
            false => return None,
        };
        let picture = self.picture(from)?;
        let picture = self.whole(id, picture, true);
        let picture = self.centred(id, picture, size);
        Some((self.faded(id, picture, &level, "Level"), inverted))
    }

    /// The picture the mask `id` is the alpha of, whether it is turned
    /// inside out, and how much of it counts; `None` for one that is made
    /// of something else, or changed.
    fn bitmap(&mut self, id: Id) -> Option<(Id, bool, Channel)> {
        let alpha = match self.choice(id, "Channel") {
            Some(channel) => channel == "Alpha",
            None => self.graph.input(id, "Channel").is_none(),
        };
        let behind = self
            .graph
            .input(id, "EffectMask")
            .is_some_and(|input| input.link.is_some());
        let changed = [("SoftEdge", 0.0), ("Low", 0.0), ("High", 1.0)]
            .iter()
            .any(|(name, usual)| self.number(id, name, *usual).still() != Some(*usual));
        let inverted = self.fixed(id, "Invert", 0.0) != 0.0;
        let level = self.number(id, "Level", 1.0);
        if !alpha || behind || changed || (inverted && level.still() != Some(1.0)) {
            return None;
        }
        // The size a mask is drawn at is that of its picture, and nothing
        // is before it to be painted on.
        self.seen(
            id,
            &[
                "ClippingMode",
                "Filter",
                "MaskHeight",
                "MaskWidth",
                "PaintMode",
                "UseFrameFormatSettings",
            ],
        );
        match self.read(id, "Image", Wants::Other) {
            Source::Tool(port) => Some((port.tool, inverted, level)),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/matte.rs"]
mod tests;
