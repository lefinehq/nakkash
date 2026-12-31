//! Tools that put the channels of pictures together anew, and those that
//! make one's alpha from something else.
//!
//! These files keep colours multiplied by their alpha, and a tool may change
//! one without the other. The scene keeps them apart, so what is made here
//! is where the two agree again: a new alpha the colours are multiplied by
//! is the picture over black, cut to that alpha, whatever its own was.

use super::arithmetic::Sum;
use super::computed::Wants;
use super::effect::{affect, levels};
use super::place::{Move, Spot, number};
use super::{Lowering, Picture};
use crate::channel::{Channel, Kind};
use crate::model::{BlendMode, Color, Group, Property, Stream, Value as Kept};
use crate::nodes::graph::{Id, Source};

/// The effect that takes each channel from another, with how it counts
/// them: alpha, red, green, blue, all of one, and none.
const SHIFT: &str = "ADBE Shift Channels";
pub(super) const ALPHA: usize = 3;
/// The channels [`shift`] takes for an alpha as bright as what is red.
pub(super) const BY_RED: [f64; 4] = [2.0, 2.0, 3.0, 4.0];
const FULL: f64 = 9.0;
const OFF: f64 = 10.0;

/// Black, and nothing of it see-through.
pub(super) const BLACK: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// Where a channel comes from: of a picture, by its place in red, green,
/// blue and alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Taken {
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
        if let Some(sum) = Sum::numbered(self.fixed(id, "Operation", 0.0)) {
            return self.counted(id, sum);
        }
        let from = self.channels(id);
        let same = matches!(from, Some([r, g, b, Taken::Own(ALPHA)]) if [r, g, b] == own);
        if self
            .graph
            .input(id, "EffectMask")
            .is_some_and(|i| i.link.is_some())
        {
            if self.fixed(id, "MultiplyByMask", 0.0) != 0.0 {
                let picture = self.taken_from(id, from)?;
                return Some(self.masked_by(id, picture));
            }
            if !same {
                let new = self.taken_from(id, from)?;
                return Some(self.where_masked(id, new));
            }
            // Where it does nothing it does not matter where.
            self.seen(id, &["EffectMask", "ApplyMaskInverted"]);
        }
        self.taken_from(id, from)
    }

    /// What `sum` makes of the background and the foreground of `id`, where
    /// its mask is.
    fn counted(&mut self, id: Id, sum: Sum) -> Option<Picture> {
        let mut plain = self.number(id, "Blend", 1.0).still() == Some(1.0);
        for (at, side) in ["Red", "Green", "Blue", "Alpha"].iter().enumerate() {
            plain &= self.fixed(id, &format!("Process{side}"), 1.0) != 0.0
                && self.fixed(id, &format!("To{side}"), at as f64) == at as f64;
        }
        if !plain {
            return self.unlike(id);
        }
        let first = self.wired(id, "Background")?;
        // Without a foreground both are the background.
        let two = matches!(self.graph.source(id, "Foreground"), Source::Tool(_));
        let second = self.wired(id, if two { "Foreground" } else { "Background" })?;
        if matches!(sum, Sum::Blended(BlendMode::Divide)) {
            self.note(id, "a colour divided by nothing (white)");
        }
        let sum = self.summed(id, first, second, sum);
        let masked = matches!(self.graph.source(id, "EffectMask"), Source::Tool(_));
        if !masked {
            return Some(sum);
        }
        Some(match self.fixed(id, "MultiplyByMask", 0.0) != 0.0 {
            true => self.masked_by(id, sum),
            false => self.where_masked(id, sum),
        })
    }

    /// `new`, what `id` makes of the picture it takes, where its mask is, and
    /// that picture elsewhere.
    pub(super) fn where_masked(&mut self, id: Id, new: Picture) -> Picture {
        let Source::Tool(mask) = self.read(id, "EffectMask", Wants::Other) else {
            return new;
        };
        let inverted = self.fixed(id, "ApplyMaskInverted", 0.0) != 0.0;
        let size = new.size;
        let mut layers = self.cut_to(id, new, mask.tool, inverted).layers;
        if let Some(old) = self.passed(id) {
            let old = self.centred(id, old, size);
            layers.extend(self.cut_to(id, old, mask.tool, !inverted).layers);
        }
        Picture {
            size,
            layers,
            single: None,
        }
    }

    /// The picture whose channels `id` takes as `from` says.
    fn taken_from(&mut self, id: Id, from: Option<[Taken; 4]>) -> Option<Picture> {
        let own = [Taken::Own(0), Taken::Own(1), Taken::Own(2)];
        match from {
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
            Some([r, g, b, Taken::Other(ALPHA)])
                if [r, g, b] == [Taken::Other(0), Taken::Other(1), Taken::Other(2)] =>
            {
                self.seen(id, &["Matte"]);
                self.wired(id, "Foreground")
            }
            _ => self.unlike(id),
        }
    }

    /// Where `id` takes red, green, blue and alpha from; `None` where it
    /// does something else with them than take them.
    fn channels(&mut self, id: Id) -> Option<[Taken; 4]> {
        let two = matches!(self.graph.source(id, "Foreground"), Source::Tool(_));
        let plain = self.fixed(id, "Operation", 0.0) == 0.0
            && self.number(id, "Blend", 1.0).still() == Some(1.0);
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
    pub(super) fn on(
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
    pub(super) fn blackened(&mut self, id: Id, picture: Picture) -> Picture {
        let size = picture.size;
        self.on(id, picture.layers, size, BLACK)
    }

    /// `picture` in the middle of a frame of `size`, noted where it has
    /// another.
    pub(super) fn centred(&mut self, id: Id, picture: Picture, size: [f64; 2]) -> Picture {
        if picture.size == size {
            return picture;
        }
        self.note(id, "pictures of two sizes (one in the middle of the other)");
        self.moved(id, picture, &Move::to(Spot::middle()), size)
    }

    /// `picture` with each of its colours taken from another of its
    /// channels, or none.
    pub(super) fn picked(&mut self, id: Id, picture: Picture, from: [Taken; 3]) -> Picture {
        if from == [Taken::Own(0), Taken::Own(1), Taken::Own(2)] {
            return picture;
        }
        let mut picture = self.settled(id, picture);
        let [r, g, b] = from.map(|from| match from {
            // As much of a colour as there is alpha is all of it.
            Taken::Own(ALPHA) => FULL,
            Taken::Own(channel) => channel as f64 + 2.0,
            _ => OFF,
        });
        affect(&mut picture, shift([ITS_ALPHA, r, g, b]));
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

    /// The mask the tool `id` makes of a picture, as the alpha of one layer
    /// in the middle of a frame of `size`, and whether what it leaves out is
    /// meant; `None` where it makes none.
    pub(super) fn picture_mask(&mut self, id: Id, size: [f64; 2]) -> Option<(Picture, bool)> {
        if self.graph.tool(id).kind != "BitmapMask" {
            if !self.draws(id) {
                return None;
            }
            // What its colours add where it is see-through is not in its alpha.
            let alone = self.uses.get(&id).copied().unwrap_or_default() <= 1;
            let before = std::mem::replace(&mut self.masking, alone.then_some(id));
            let picture = self.picture(id);
            self.masking = before;
            let picture = self.whole(id, picture?, true);
            return Some((self.centred(id, picture, size), false));
        }
        let made = self.bitmap(id)?;
        let picture = self.picture(made.from)?;
        let picture = self.whole(id, picture, true);
        let picture = self.centred(id, picture, size);
        let picture = self.measured(id, picture, &made);
        let picture = self.faded(id, picture, &made.level, "Level");
        Some((picture, made.inverted))
    }

    /// The channel of the picture `mask` gives that `id` says its mask is, as
    /// the alpha of one layer; `None` where that is its alpha or it is a mask.
    pub(super) fn mask_channel(&mut self, id: Id, mask: Id, size: [f64; 2]) -> Option<Picture> {
        // Red, green, blue, alpha, hue and luminance, as the file counts them.
        let channel = match self.fixed(id, "MaskChannel", ALPHA as f64) as i64 {
            channel @ 0..=2 => channel as f64 + 2.0,
            5 => 5.0,
            3 => return None,
            _ => {
                self.note(
                    id,
                    "a mask that is neither a colour, an alpha nor a brightness (its alpha)",
                );
                return None;
            }
        };
        let mask = self.past_routers(mask);
        if self.is_mask(mask) || self.graph.tool(mask).off {
            return None;
        }
        let picture = self.picture(mask)?;
        let picture = self.whole(id, picture, true);
        let picture = self.centred(id, picture, size);
        let made = Bitmap {
            from: mask,
            channel,
            limits: None,
            inverted: false,
            level: Channel::Still(1.0),
        };
        let picture = self.measured(id, picture, &made);
        Some(self.whole(id, picture, true))
    }

    /// What the mask `id` is made of; `None` for one that is changed in a
    /// way nothing here does.
    fn bitmap(&mut self, id: Id) -> Option<Bitmap> {
        let channel = match self.choice(id, "Channel") {
            Some(channel) => CHANNELS
                .iter()
                .find(|(name, _)| *name == channel)
                .map(|(_, code)| *code)?,
            None if self.graph.input(id, "Channel").is_none() => ITS_ALPHA,
            None => return None,
        };
        let limits =
            [("Low", 0.0), ("High", 1.0)].map(|(name, usual)| self.number(id, name, usual));
        let is_limited = limits[0].still() != Some(0.0) || limits[1].still() != Some(1.0);
        if let (Some(low), Some(high)) = (limits[0].still(), limits[1].still())
            && high <= low
        {
            return None;
        }
        let inverted = self.fixed(id, "Invert", 0.0) != 0.0;
        let level = self.number(id, "Level", 1.0);
        let soft = self.number(id, "SoftEdge", 0.0).still() != Some(0.0);
        // Turning it inside out comes last here, so nothing may follow it.
        if soft || (inverted && level.still() != Some(1.0)) {
            return None;
        }
        // The size a mask is drawn at is that of its picture, and nothing is
        // before the first to be painted on.
        self.seen(
            id,
            &[
                "ClippingMode",
                "Filter",
                "MaskHeight",
                "MaskWidth",
                "PaintMode",
                "SoftEdge",
                "UseFrameFormatSettings",
            ],
        );
        match self.read(id, "Image", Wants::Other) {
            Source::Tool(port) => Some(Bitmap {
                from: port.tool,
                channel,
                limits: is_limited.then_some(limits),
                inverted,
                level,
            }),
            _ => None,
        }
    }

    /// `picture` with what lies between `low` and `high` of its alpha
    /// stretched to all of it, and its colours as they are ([D456]).
    ///
    /// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
    pub(super) fn hardened(&mut self, id: Id, picture: Picture, limits: [Channel; 2]) -> Picture {
        let mut picture = self.single(id, picture);
        let matte = self.twin(&picture);
        let made = Bitmap {
            from: id,
            channel: ITS_ALPHA,
            limits: Some(limits),
            inverted: false,
            level: Channel::Still(1.0),
        };
        let matte = self.measured(id, matte, &made);
        let matte = self.whole(id, matte, true);
        // Its colours at their whole strength, cut to that.
        affect(&mut picture, shift([FULL, 2.0, 3.0, 4.0]));
        self.matted_with(id, picture, matte, false)
    }

    /// `picture` with what `made` measures of it as its alpha: a channel of
    /// it over black, between its limits.
    fn measured(&mut self, id: Id, picture: Picture, made: &Bitmap) -> Picture {
        if made.channel == ITS_ALPHA && made.limits.is_none() {
            return picture;
        }
        // The levels change colours, so what is measured is one until the
        // end: a grey, and opaque.
        let mut picture = match made.channel == ITS_ALPHA {
            true => self.settled(id, picture),
            false => self.blackened(id, picture),
        };
        let [channel, opaque] = [made.channel, FULL];
        affect(&mut picture, shift([opaque, channel, channel, channel]));
        if let Some([low, high]) = &made.limits {
            let limits = [low, high].map(|limit| self.stream(&[limit], Kind::Numbers, number));
            affect(&mut picture, levels(limits));
        }
        const RED: f64 = 2.0;
        affect(&mut picture, shift([RED, FULL, FULL, FULL]));
        picture
    }
}

/// The effect that takes alpha, red, green and blue from the channels
/// `codes` number.
pub(super) fn shift(codes: [f64; 4]) -> Group {
    let parameters = codes.iter().enumerate().map(|(at, code)| {
        let value = Stream::Static(Kept::Number(*code));
        Property::new(format!("{SHIFT}-{:04}", at + 1), value).into()
    });
    Group::new(SHIFT, parameters.collect())
}

/// The channels a mask can be of, as [`SHIFT`] numbers them.
const CHANNELS: [(&str, f64); 5] = [
    ("Alpha", ITS_ALPHA),
    ("Red", 2.0),
    ("Green", 3.0),
    ("Blue", 4.0),
    ("Luminance", 5.0),
];
const ITS_ALPHA: f64 = 1.0;

/// A mask made of a picture.
struct Bitmap {
    from: Id,
    /// The channel it is of, as [`SHIFT`] numbers it.
    channel: f64,
    /// What of the channel is nothing, and what is all, where it says.
    limits: Option<[Channel; 2]>,
    /// It is turned inside out.
    inverted: bool,
    /// How much of it counts.
    level: Channel,
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/matte.rs"]
mod tests;
