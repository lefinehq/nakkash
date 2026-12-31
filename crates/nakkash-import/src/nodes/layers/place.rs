//! Putting pictures over one another and moving them: merges, transforms,
//! dissolves and new sizes. Points of the file are fractions of the picture
//! with y up; the model's are px with y down, and it turns clockwise where
//! the file turns the other way.

use std::borrow::Cow;

use kurbo::{CubicBez, ParamCurve, ParamCurveArclen};

use super::arithmetic::Sum;
use super::computed::{CLOSE, Computed, Wants};
use super::matte::{ALPHA, Taken};
use super::{Lowering, Picture, STRETCHES, Single, transform_of};
use crate::channel::{Channel, Kind, frames, straight};
use crate::layered::groups;
use crate::model::{
    BlendMode, Child, Color, Layer, LayerKind, Property, Spatial, Stream, Value as Kept,
};
use crate::nodes::graph::{Id, Source};
use crate::nodes::model::{Polyline, Value};

/// How closely an arc's length is measured, as a share of how far the path
/// reaches.
const ARC: f64 = 1e-9;
/// How far a key on a path may lie from one of its points and still be at
/// it, as a share of the path's length.
const ON_POINT: f64 = 1e-3;
/// How far from the line between its ends a path may bend and still be
/// straight, as a share of how far it reaches.
const STRAIGHT: f64 = 1e-9;
/// The most layers looked for in a merge that does not state their order.
const MOST_LAYERS: u32 = 64;

/// A point over time, in fractions of the picture with y up.
#[derive(Debug, Clone)]
pub(super) enum Spot<'c> {
    /// Its two sides.
    Sides(Channel, Channel),
    /// On a path, as far along as the channel says, 0 to 1 of its length.
    Path(Cow<'c, Polyline>, Channel),
}

impl Spot<'_> {
    /// The middle, at all times.
    pub(super) fn middle() -> Self {
        Spot::Sides(Channel::Still(0.5), Channel::Still(0.5))
    }
}

/// How a picture is moved: about `pivot`, to `spot`, both in fractions.
pub(super) struct Move<'c> {
    pub(super) pivot: [Channel; 2],
    pub(super) spot: Spot<'c>,
    pub(super) size: [Channel; 2],
    /// Counter-clockwise, in degrees.
    pub(super) turn: Channel,
}

impl<'c> Move<'c> {
    /// Moved to `spot` by its middle, and nothing else.
    pub(super) fn to(spot: Spot<'c>) -> Move<'c> {
        Move {
            pivot: [Channel::Still(0.5), Channel::Still(0.5)],
            spot,
            size: [Channel::Still(1.0), Channel::Still(1.0)],
            turn: Channel::Still(0.0),
        }
    }

    /// Whether it changes over time.
    fn moves(&self) -> bool {
        let spot = match &self.spot {
            Spot::Sides(x, y) => [x, y],
            Spot::Path(_, along) => [along, along],
        };
        let mut all = self.pivot.iter().chain(&self.size).chain(spot);
        all.any(|channel| channel.still().is_none()) || self.turn.still().is_none()
    }

    /// Whether it leaves a picture in the middle of another as it is.
    fn is_rest(&self) -> bool {
        let still = |channel: &Channel, value: f64| channel.still() == Some(value);
        let middle = match &self.spot {
            Spot::Sides(x, y) => still(x, 0.5) && still(y, 0.5),
            Spot::Path(..) => false,
        };
        middle && self.size.iter().all(|s| still(s, 1.0)) && still(&self.turn, 0.0)
    }
}

/// The blend mode an apply mode is, where one blends the same way.
fn blend(mode: &str) -> Option<BlendMode> {
    Some(match mode {
        "Normal" => BlendMode::Normal,
        "Screen" => BlendMode::Screen,
        "Dissolve" => BlendMode::Dissolve,
        "Darken" => BlendMode::Darken,
        "Multiply" => BlendMode::Multiply,
        "ColorBurn" | "Color Burn" => BlendMode::ColorBurn,
        "LinearBurn" | "Linear Burn" => BlendMode::LinearBurn,
        "DarkerColor" => BlendMode::DarkerColor,
        "LighterColor" => BlendMode::LighterColor,
        "Lighten" => BlendMode::Lighten,
        "ColorDodge" | "Color Dodge" => BlendMode::ColorDodge,
        "LinearDodge" | "Linear Dodge" => BlendMode::LinearDodge,
        "Overlay" => BlendMode::Overlay,
        "SoftLight" | "Soft Light" => BlendMode::SoftLight,
        "HardLight" | "Hard Light" => BlendMode::HardLight,
        "VividLight" | "Vivid Light" => BlendMode::VividLight,
        "LinearLight" | "Linear Light" => BlendMode::LinearLight,
        "PinLight" | "Pin Light" => BlendMode::PinLight,
        "Difference" => BlendMode::Difference,
        "Exclusion" => BlendMode::Exclusion,
        "Hue" => BlendMode::Hue,
        "Saturation" => BlendMode::Saturation,
        "Color" => BlendMode::Color,
        "Luminosity" => BlendMode::Luminosity,
        _ => return None,
    })
}

/// What a mode that changes nothing by one colour lays its foreground on:
/// it goes by the colours multiplied by their alpha.
fn ground(mode: BlendMode) -> Option<Color> {
    let gray = |v: f64| Color {
        r: v,
        g: v,
        b: v,
        a: 1.0,
    };
    match mode {
        BlendMode::ColorDodge | BlendMode::Difference => Some(gray(0.0)),
        BlendMode::ColorBurn => Some(gray(1.0)),
        _ => None,
    }
}

impl<'c> Lowering<'c> {
    /// The foreground of `id` over its background, whose size the picture
    /// keeps.
    pub(super) fn merge(&mut self, id: Id) -> Option<Picture> {
        let below = self.wired(id, "Background");
        let above = self.wired(id, "Foreground");
        let Some(above) = above.filter(|above| !above.layers.is_empty()) else {
            // How it would be put over says nothing without it.
            self.asked.remove(&id);
            return below;
        };
        let to = below.as_ref().map_or(above.size, |below| below.size);
        let mode = self.choice(id, "ApplyMode").unwrap_or("Normal".into());
        let opacity = self.number(id, "Blend", 1.0);
        self.unless(
            id,
            &[("Gain", 1.0), ("BurnIn", 0.0), ("SubtractiveAdditive", 1.0)],
        );
        let moved = self.movement(id, false, to);
        match self.choice(id, "Operator").as_deref() {
            None | Some("Over") => {}
            // One is cut to where the other is, or to where it is not.
            Some(
                operator @ ("Mask" | "Stencil" | "In" | "Held Out" | "Atop" | "XOr" | "Under"
                | "Disjoint"),
            ) => {
                let below = below?;
                let whole = Channel::Still(1.0);
                let above = self.laid(id, above, &moved, to, &whole);
                return Some(self.operated(id, operator, [above, below], &opacity));
            }
            Some(operator) => self.note(
                id,
                format!("the operator `{operator}` (put over its background)"),
            ),
        }
        let is_normal = matches!(blend(&mode), Some(BlendMode::Normal));
        let plain = moved.is_rest()
            && above.size == to
            && opacity.still() == Some(1.0)
            && !self.slots.sets(&(id, "Blend".to_owned()))
            && self.graph.input(id, "EffectMask").is_none();
        // What adds to the picture below lies straight over it.
        if is_normal && plain && above.adds() {
            let mut above = above;
            let below = below.into_iter().flat_map(|below| below.layers);
            above.layers.extend(below);
            return Some(above);
        }
        if above.is_thinned() {
            if is_normal {
                // What each of the two is done is done to their sum.
                let size = above.size;
                let [added, own] = [0, 1].map(|at| {
                    let mut layer = above.layers[at].clone();
                    layer.blend_mode = BlendMode::Normal;
                    let one = Picture {
                        size,
                        layers: vec![layer],
                        single: None,
                    };
                    self.laid(id, one, &moved, to, &opacity)
                });
                let mut both = self.strong(id, own, added);
                both.size = to;
                both.layers
                    .extend(below.into_iter().flat_map(|below| below.layers));
                return Some(both);
            }
            self.note(
                id,
                "a colour of an alpha below 1 that is blended (nothing of what is below it shows through)",
            );
        }
        let mode = blend(&mode).unwrap_or_else(|| {
            self.note(id, format!("the apply mode `{mode}` (put over as Normal)"));
            BlendMode::Normal
        });
        if mode != BlendMode::Normal
            && let Some(below) = below
        {
            let filled = self.fills(id, "Background", 0);
            let plain = self.twin(&above);
            let plain = self.laid(id, plain, &moved, to, &opacity);
            let above = match ground(mode) {
                None => self.twin(&plain),
                Some(ground) => {
                    let above = self.whole(id, above, false);
                    let above = self.beyond(id, above, &moved, to);
                    let above = self.moved(id, above, &moved, to);
                    let above = self.on(id, above.layers, to, ground);
                    self.laid(id, above, &Move::to(Spot::middle()), to, &opacity)
                }
            };
            return Some(self.blended_over(id, below, [above, plain], mode, filled));
        }
        let mut above = self.laid(id, above, &moved, to, &opacity);
        let Some(below) = below else {
            return Some(above);
        };
        let single = above.single.filter(|_| below.layers.is_empty());
        above.layers.extend(below.layers);
        Some(Picture {
            size: to,
            layers: above.layers,
            single,
        })
    }

    /// `above` over `below` by the apply mode `mode`, which counts what is
    /// below as over black: where that is see-through too, the alpha is what
    /// the two have as they are ([D469]). `above` is on the ground its mode
    /// has, and `plain` is it without.
    ///
    /// [D469]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D469-an-apply-mode-counts-what-is-below-as-over-black.md
    fn blended_over(
        &mut self,
        id: Id,
        below: Picture,
        [mut above, plain]: [Picture; 2],
        mode: BlendMode,
        filled: bool,
    ) -> Picture {
        let size = below.size;
        above.layers[0].blend_mode = mode;
        // These follow the usual sum where what is below is see-through.
        const USUAL: [BlendMode; 5] = [
            BlendMode::Screen,
            BlendMode::Exclusion,
            BlendMode::LinearBurn,
            BlendMode::DarkerColor,
            BlendMode::LighterColor,
        ];
        const BY_HUE: [BlendMode; 4] = [
            BlendMode::Hue,
            BlendMode::Saturation,
            BlendMode::Color,
            BlendMode::Luminosity,
        ];
        if BY_HUE.contains(&mode) {
            self.note(
                id,
                "an apply mode of hues (by another measure of how bright one is)",
            );
        }
        let alike = USUAL.contains(&mode);
        if filled || alike {
            above.layers.extend(below.layers);
            return Picture {
                size,
                layers: above.layers,
                single: None,
            };
        }
        let below = self.single(id, below);
        let own = self.twin(&below);
        above.layers.extend(below.layers);
        let colors = self.blackened(
            id,
            Picture {
                size,
                layers: above.layers,
                single: None,
            },
        );
        let alphas = [own, plain].map(|picture| self.single(id, picture));
        let alphas = alphas.map(|picture| self.picked(id, picture, [Taken::Own(ALPHA); 3]));
        let alpha = self.blended(id, alphas, Sum::Blended(BlendMode::Screen));
        match mode {
            // It may make more of a colour than there is alpha.
            BlendMode::ColorDodge => self.rejoined(id, colors, alpha),
            _ => self.parted(id, colors, alpha),
        }
    }

    /// Whether what the input `name` of `id` takes is opaque all over, as
    /// far as its tools say.
    fn fills(&mut self, id: Id, name: &str, deep: usize) -> bool {
        const DEEPEST: usize = 32;
        let Source::Tool(port) = self.graph.source(id, name) else {
            return false;
        };
        let id = self.past_routers(port.tool);
        let kind = self.graph.tool(id).kind.clone();
        if deep >= DEEPEST || self.graph.tool(id).off {
            return false;
        }
        match kind.as_str() {
            "Background" => {
                let plain = self.graph.input(id, "EffectMask").is_none();
                let corners = ["TopLeft", "TopRight", "BottomLeft", "BottomRight"];
                let kind = self.choice(id, "Type");
                plain
                    && match kind.as_deref() {
                        Some("Gradient") => {
                            self.stops_of(id).iter().all(|stop| stop.color[3] >= 1.0)
                        }
                        None | Some("Solid") => {
                            self.number(id, "TopLeftAlpha", 1.0).still() == Some(1.0)
                        }
                        Some(_) => corners.iter().all(|corner| {
                            self.number(id, &format!("{corner}Alpha"), 1.0).still() == Some(1.0)
                        }),
                    }
            }
            "Merge" => {
                let over = self.choice(id, "Operator").is_none_or(|how| how == "Over");
                over && self.fills(id, "Background", deep + 1)
            }
            "MultiMerge" => self.fills(id, "Background", deep + 1),
            _ => false,
        }
    }

    /// `picture` as one layer, moved, masked and faded as the merge `id` does
    /// it to its foreground, on a picture of the size `to`.
    fn laid(
        &mut self,
        id: Id,
        picture: Picture,
        moved: &Move<'_>,
        to: [f64; 2],
        opacity: &Channel,
    ) -> Picture {
        let picture = self.whole(id, picture, false);
        let picture = self.beyond(id, picture, moved, to);
        let picture = self.moved(id, picture, moved, to);
        let mut picture = self.masked_by(id, picture);
        if picture.single.is_none() {
            // What it is matted by would fade and blend in its place.
            picture = self.whole(id, picture, false);
        }
        self.faded(id, picture, opacity, "Blend")
    }

    /// What the merge `id` makes of `above` and `below` by `operator`, in a
    /// mix of `share` of it with what is below ([D456]).
    ///
    /// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
    fn operated(
        &mut self,
        id: Id,
        operator: &str,
        [above, below]: [Picture; 2],
        share: &Channel,
    ) -> Picture {
        let [above, below] = [above, below].map(|picture| self.single(id, picture));
        let before = (share.still() != Some(1.0)).then(|| self.twin(&below));
        let made = match operator {
            "Mask" => self.matted_with(id, below, above, false),
            "Stencil" => self.matted_with(id, below, above, true),
            "In" => self.matted_with(id, above, below, false),
            "Held Out" => self.matted_with(id, above, below, true),
            "Under" => {
                let mut layers = below.layers;
                layers.extend(above.layers);
                Picture {
                    size: below.size,
                    layers,
                    single: None,
                }
            }
            // Each in what the other leaves see-through, so both whole where
            // there is room for them.
            "Disjoint" => {
                let size = below.size;
                let mut layers = above.layers;
                if let Some(above) = layers.first_mut() {
                    above.blend_mode = BlendMode::AlphaAdd;
                }
                layers.extend(below.layers);
                let both = Picture {
                    size,
                    layers,
                    single: None,
                };
                self.settled(id, both)
            }
            // Each where the other is or is not, added.
            _ => {
                let (own, other) = (self.twin(&above), self.twin(&below));
                let above = self.matted_with(id, above, other, operator == "XOr");
                let below = self.matted_with(id, below, own, true);
                let [above, below] = [above, below].map(|picture| self.single(id, picture));
                self.added_to(id, below, above)
            }
        };
        let Some(before) = before else {
            return made;
        };
        let made = self.single(id, made);
        let made = self.faded(id, made, share, "Blend");
        let before = self.faded(id, before, &share.scaled(-1.0, 1.0), "Blend");
        self.added_to(id, before, made)
    }

    /// `more`, one layer, added to `below`, colours and alpha alike.
    fn added_to(&mut self, id: Id, below: Picture, more: Picture) -> Picture {
        self.summed(id, below, more, Sum::Blended(BlendMode::Add))
    }

    /// Two pictures that together are one of colours that keep their whole
    /// strength where they are see-through ([D455]): `own` lies over what is
    /// below as its alpha says, and `added` is added to that.
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    pub(super) fn strong(&mut self, id: Id, own: Picture, added: Picture) -> Picture {
        let size = own.size;
        let [mut added, own] = [added, own].map(|picture| self.settled(id, picture));
        if let Some(layer) = added.layers.first_mut() {
            layer.blend_mode = BlendMode::Add;
        }
        added.layers.extend(own.layers);
        Picture {
            size,
            layers: added.layers,
            single: None,
        }
    }

    /// The layers of `id` over its background, in the order it states them:
    /// the first lies lowest. Each is shown while its switch is on.
    pub(super) fn stacked(&mut self, id: Id) -> Option<Picture> {
        let mut picture = self.wired(id, "Background");
        let filled = self.fills(id, "Background", 0);
        for number in self.order(id) {
            let input = format!("Layer{number}.Foreground");
            let switch = format!("LayerEnabled{number}");
            let on = self.number(id, &switch, 1.0);
            self.seen(id, &[&input, &format!("LayerName{number}")]);
            if on.still() == Some(0.0) {
                continue;
            }
            let Some(above) = self.wired(id, &input) else {
                continue;
            };
            if above.layers.is_empty() {
                continue;
            }
            let to = picture.as_ref().map_or(above.size, |below| below.size);
            let above = self.whole(id, above, false);
            let above = self.moved(id, above, &Move::to(Spot::middle()), to);
            let names = ["ApplyMode", "Blend"].map(|name| format!("Layer{number}.{name}"));
            let mode = self.choice(id, &names[0]).unwrap_or("Normal".into());
            let mode = blend(&mode).unwrap_or_else(|| {
                self.note(id, format!("the apply mode `{mode}` (put over as Normal)"));
                BlendMode::Normal
            });
            let share = self.number(id, &names[1], 1.0);
            if mode != BlendMode::Normal
                && let Some(below) = picture.take()
            {
                let [above, plain] = [ground(mode), None].map(|ground| {
                    let above = self.twin(&above);
                    let above = match ground {
                        Some(ground) => self.on(id, above.layers, to, ground),
                        None => above,
                    };
                    let above = self.faded(id, above, &share, &names[1]);
                    let above = self.whole(id, above, false);
                    self.faded(id, above, &on, &switch)
                });
                picture = Some(self.blended_over(id, below, [above, plain], mode, filled));
                continue;
            }
            let above = self.faded(id, above, &share, &names[1]);
            let mut above = match on.still() {
                Some(_) => above,
                None => {
                    if !on.is_switch() {
                        self.note(id, format!("`{switch}` between on and off (faded)"));
                    }
                    self.faded(id, above, &on, &switch)
                }
            };
            let single = above.single.filter(|_| picture.is_none());
            above
                .layers
                .extend(picture.into_iter().flat_map(|below| below.layers));
            picture = Some(Picture {
                size: to,
                layers: above.layers,
                single,
            });
        }
        picture
    }

    /// The numbers of the layers of `id`, the lowest first: as its order
    /// says, else as they count.
    fn order(&mut self, id: Id) -> Vec<u32> {
        let has = |lowering: &Self, number: u32| {
            let name = format!("Layer{number}.Foreground");
            lowering.graph.input(id, &name).is_some()
        };
        let stated = match self.read(id, "LayerOrder", Wants::Other) {
            Source::Value(Value::Point(order)) => order.clone(),
            _ => Vec::new(),
        };
        let mut order: Vec<u32> = Vec::new();
        for number in stated {
            let number = number as u32;
            if has(self, number) && !order.contains(&number) {
                order.push(number);
            }
        }
        if order.is_empty() {
            order = (1..=MOST_LAYERS).filter(|n| has(self, *n)).collect();
        }
        order
    }

    /// The picture `id` moves within its own frame.
    pub(super) fn transform(&mut self, id: Id) -> Option<Picture> {
        let picture = self.taken(id)?;
        let moved = self.movement(id, true, picture.size);
        if moved.is_rest() {
            self.seen(id, &["Edges"]);
            self.shutter(id);
            // Moved nowhere it is still cut to its mask, where it says so.
            return Some(match self.fixed(id, "MultiplyByMask", 0.0) != 0.0 {
                true => self.masked_by(id, picture),
                false => picture,
            });
        }
        let to = picture.size;
        let mut picture = self.whole(id, picture, false);
        picture = self.beyond(id, picture, &moved, to);
        picture = self.moved(id, picture, &moved, to);
        Some(self.masked_by(id, picture))
    }

    /// The picture of `id`, a plugin that moves one, moved by the sliders it
    /// states: how far from the middle, how large, how turned.
    pub(super) fn slid(&mut self, id: Id) -> Option<Picture> {
        let picture = self.taken(id)?;
        let to = picture.size;
        self.seen(id, &["Source"]);
        self.unless(
            id,
            &[
                ("pitch", 0.0),
                ("yaw", 0.0),
                ("cropL", 0.0),
                ("cropR", 0.0),
                ("cropT", 0.0),
                ("cropB", 0.0),
                ("motionBlur", 0.0),
                ("blend", 0.0),
            ],
        );
        let [x, y] = ["posX", "posY"].map(|name| self.number(id, name, 0.0).scaled(1.0, 0.5));
        let zoom = self.number(id, "zoom", 1.0);
        let size = [("scaleX", "flipH"), ("scaleY", "flipV")].map(|(name, flip)| {
            let side = self.number(id, name, 1.0);
            let flipped = match self.fixed(id, flip, 0.0) != 0.0 {
                true => -1.0,
                false => 1.0,
            };
            match (zoom.still(), side.still()) {
                (Some(zoom), _) => side.scaled(zoom * flipped, 0.0),
                (None, Some(side)) => zoom.scaled(side * flipped, 0.0),
                (None, None) => Channel::each_frame(self.clock, CLOSE / 1e3, |frame| {
                    zoom.at(frame) * side.at(frame) * flipped
                }),
            }
        });
        let moved = Move {
            size,
            turn: self.number(id, "rotate", 0.0),
            ..Move::to(Spot::Sides(x, y))
        };
        let picture = self.whole(id, picture, false);
        let picture = self.moved(id, picture, &moved, to);
        Some(self.masked_by(id, picture))
    }

    /// The foreground of `id` faded in over its background by its mix.
    pub(super) fn dissolve(&mut self, id: Id) -> Option<Picture> {
        let below = self.wired(id, "Background");
        let above = self.wired(id, "Foreground");
        let mix = self.number(id, "Mix", 0.5);
        if let Some(operation) = self.choice(id, "Operation")
            && operation != "DFTDissolve"
        {
            self.note(id, format!("the transition `{operation}` (dissolved)"));
        }
        let below = match (below, &above) {
            (Some(below), None) => {
                let below = self.whole(id, below, false);
                return Some(self.faded(id, below, &mix.scaled(-1.0, 1.0), ""));
            }
            (below, _) => below,
        };
        let above = self.whole(id, above?, false);
        let to = below.as_ref().map_or(above.size, |below| below.size);
        let rest = Move::to(Spot::middle());
        let above = self.moved(id, above, &rest, to);
        let above = self.masked_by(id, above);
        let above = self.whole(id, above, false);
        let above = self.faded(id, above, &mix, "Mix");
        let mut layers = above.layers;
        layers.extend(below.into_iter().flat_map(|below| below.layers));
        Some(Picture {
            size: to,
            layers,
            single: None,
        })
    }

    /// The one of the pictures wired to `id` that its number names, another
    /// where the number moves on ([D491]).
    ///
    /// [D491]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D491-a-switch-shows-the-picture-its-number-names.md
    pub(super) fn switched_to(&mut self, id: Id) -> Option<Picture> {
        let mut all: Option<Picture> = None;
        for (name, shown) in self.switched(id) {
            let Some(picture) = self.wired(id, &name) else {
                continue;
            };
            if shown.still() == Some(1.0) {
                return Some(picture);
            }
            let size = all.as_ref().map_or(picture.size, |all| all.size);
            let picture = self.whole(id, picture, false);
            let picture = self.centred(id, picture, size);
            let mut layers = self.faded(id, picture, &shown, "Source").layers;
            layers.extend(all.into_iter().flat_map(|all| all.layers));
            all = Some(Picture {
                size,
                layers,
                single: None,
            });
        }
        all
    }

    /// The picture of `id` made another size, all of it stretched to it.
    pub(super) fn resize(&mut self, id: Id) -> Option<Picture> {
        let picture = self.taken(id)?;
        let [width, height] = picture.size;
        let to = match self.graph.tool(id).kind.as_str() {
            "Scale" => {
                let across = self.fixed(id, "XSize", 1.0);
                let down = match self.fixed(id, "LockXY", 1.0) != 0.0 {
                    true => across,
                    false => self.fixed(id, "YSize", 1.0),
                };
                [width * across, height * down]
            }
            _ => [
                self.fixed(id, "Width", width),
                self.fixed(id, "Height", height),
            ],
        }
        .map(|side| side.round().clamp(1.0, super::LARGEST));
        if to == picture.size {
            return Some(picture);
        }
        let stretch = Move {
            pivot: [Channel::Still(0.5), Channel::Still(0.5)],
            spot: Spot::middle(),
            size: [
                Channel::Still(to[0] / width),
                Channel::Still(to[1] / height),
            ],
            turn: Channel::Still(0.0),
        };
        let picture = self.whole(id, picture, false);
        Some(self.moved(id, picture, &stretch, to))
    }

    /// How `id` moves its picture. A transform turns and sizes about its
    /// pivot and then shifts the picture by how far its centre is from the
    /// middle; a merge does both about the middle of its foreground. The
    /// picture it is moved in is of the size `size`.
    fn movement(&mut self, id: Id, pivots: bool, size: [f64; 2]) -> Move<'c> {
        let spot = self.spot(id, "Center", [0.5, 0.5]);
        let pivot = match pivots {
            true => {
                let spot = self.spot(id, "Pivot", [0.5, 0.5]);
                self.sides_of(spot, size)
            }
            false => [Channel::Still(0.5), Channel::Still(0.5)],
        };
        let mut size = match pivots && self.fixed(id, "UseSizeAndAspect", 1.0) == 0.0 {
            // Its height is what the file states of it, or else what was the
            // size of both ([D476]).
            //
            // [D476]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D476-two-sizes-and-what-lies-past-the-edge.md
            true => {
                let high = match self.graph.input(id, "YSize").is_some() {
                    true => {
                        self.seen(id, &["Size"]);
                        "YSize"
                    }
                    false => "Size",
                };
                [self.number(id, "XSize", 1.0), self.number(id, high, 1.0)]
            }
            false => {
                self.unless(id, &[("Aspect", 1.0)]);
                let size = self.number(id, "Size", 1.0);
                [size.clone(), size]
            }
        };
        for (side, flip) in size.iter_mut().zip(["FlipHoriz", "FlipVert"]) {
            if self.fixed(id, flip, 0.0) != 0.0 {
                *side = side.scaled(-1.0, 0.0);
            }
        }
        Move {
            pivot,
            spot,
            size,
            turn: self.number(id, "Angle", 0.0),
        }
    }

    /// The point the input `name` of `id` gives over time.
    pub(super) fn spot(&mut self, id: Id, name: &str, usual: [f64; 2]) -> Spot<'c> {
        let still = |[x, y]: [f64; 2]| Spot::Sides(Channel::Still(x), Channel::Still(y));
        let port = match self.read(id, name, Wants::Point) {
            Source::Computed(Computed::Point([x, y])) => return Spot::Sides(x, y),
            Source::Value(Value::Point(point)) => {
                return match point.as_slice() {
                    [x, y, ..] if x.is_finite() && y.is_finite() => still([*x, *y]),
                    _ => still(usual),
                };
            }
            Source::Tool(port) => port,
            _ => return still(usual),
        };
        let kind = self.graph.tool(port.tool).kind.as_str();
        match kind {
            "XYPath" => {
                let x = self.number(port.tool, "X", usual[0]);
                let y = self.number(port.tool, "Y", usual[1]);
                self.unless(port.tool, &[("Angle", 0.0), ("Size", 1.0)]);
                Spot::Sides(x, y)
            }
            // A published point stands for its own.
            "PublishPoint" => {
                if !self.enter(port.tool) {
                    return still(usual);
                }
                let spot = self.spot(port.tool, "Value", usual);
                self.leave(port.tool);
                spot
            }
            // So far from a point, in widths of the picture, against the clock.
            "Vector" => {
                let origin = self.spot(port.tool, "Origin", [0.5, 0.5]);
                let size = self.frame;
                let [x, y] = self.sides_of(origin, size);
                let far = self.number(port.tool, "Distance", 0.0);
                let angle = self.number(port.tool, "Angle", 0.0);
                let wide = self.fixed(port.tool, "ImageAspect", size[0] / size[1]);
                self.on_ray([x, y], &far, &angle, wide)
            }
            "PolyPath" | "Path" => match self.read(port.tool, "PolyLine", Wants::Other) {
                Source::Value(Value::Polyline(line)) if !line.points.is_empty() => {
                    let line = self.moved_path(port.tool, line);
                    Spot::Path(line, self.number(port.tool, "Displacement", 0.0))
                }
                _ => {
                    self.note(id, format!("a path on `{name}` that moves (left out)"));
                    still(usual)
                }
            },
            _ if STRETCHES.contains(&kind) => {
                if !self.enter(port.tool) {
                    return still(usual);
                }
                let spot = self.spot(port.tool, "Keyframes", usual);
                self.leave(port.tool);
                match spot {
                    Spot::Sides(x, y) => {
                        let [x, y] = [x, y].map(|side| self.stretched_number(port.tool, &side));
                        Spot::Sides(x, y)
                    }
                    Spot::Path(line, along) => {
                        Spot::Path(line, self.stretched_number(port.tool, &along))
                    }
                }
            }
            _ => {
                self.modifier(id, name, kind);
                still(usual)
            }
        }
    }

    /// The point `far` widths of a picture from `from` at `angle` degrees,
    /// where the picture is `wide` times as wide as it is high.
    fn on_ray(
        &mut self,
        from: [Channel; 2],
        far: &Channel,
        angle: &Channel,
        wide: f64,
    ) -> Spot<'c> {
        let clock = self.clock;
        let side = |from: &Channel, by: f64, turn: fn(f64) -> f64| match angle.still() {
            Some(angle) if from.still().is_some() => {
                let part = turn(angle.to_radians()) * by;
                far.scaled(part, from.still().unwrap_or_default())
            }
            _ => Channel::each_frame(clock, CLOSE / 1e3, |frame| {
                from.at(frame) + far.at(frame) * turn(angle.at(frame).to_radians()) * by
            }),
        };
        let [x, y] = from;
        Spot::Sides(side(&x, 1.0, libm::cos), side(&y, wide, libm::sin))
    }

    /// `line`, the path of the tool `id`, about the point the tool states.
    fn moved_path(&mut self, id: Id, line: &'c Polyline) -> Cow<'c, Polyline> {
        self.unless(id, &[("Size", 1.0), ("Angle", 0.0)]);
        let middle = self.spot(id, "Center", [0.5, 0.5]);
        let Spot::Sides(Channel::Still(x), Channel::Still(y)) = middle else {
            self.note(id, "a path that moves as a whole (it stays)");
            return Cow::Borrowed(line);
        };
        if [x, y] == [0.5, 0.5] {
            return Cow::Borrowed(line);
        }
        let mut line = line.clone();
        for point in &mut line.points {
            point.at = [point.at[0] + x - 0.5, point.at[1] + y - 0.5];
        }
        Cow::Owned(line)
    }

    /// The two sides of `spot` in a picture of `size`, for what moves its
    /// sides apart. Between two points it goes straight, so each side does
    /// as far along; any other path is followed at every frame.
    pub(super) fn sides_of(&mut self, spot: Spot<'_>, size: [f64; 2]) -> [Channel; 2] {
        let (line, along) = match spot {
            Spot::Sides(x, y) => return [x, y],
            Spot::Path(line, along) => (line, along),
        };
        let path = Track::new(&line, size, [0.0; 2]);
        let at = |part: f64| {
            let [x, y] = path.at(part);
            [x / size[0], 1.0 - y / size[1]]
        };
        if let Some(part) = along.still() {
            return at(part).map(Channel::Still);
        }
        let within = along.keys().all(|(_, part)| (0.0..=1.0).contains(&part));
        if within && along.is_between_keys() && path.is_straight() {
            let (from, to) = (at(0.0), at(1.0));
            return [0, 1].map(|side| along.scaled(to[side] - from[side], from[side]));
        }
        let ends = || along.keys().map(|(frame, _)| frame);
        let first = ends()
            .fold(f64::INFINITY, f64::min)
            .max(self.clock.start - 1.0);
        let last = ends()
            .fold(f64::NEG_INFINITY, f64::max)
            .min(self.clock.end + 1.0);
        let (first, last) = (first.floor(), last.ceil());
        let count = (last - first).max(0.0) as usize + 1;
        if last <= first || count > self.budget.0 {
            return at(along.at(self.clock.start)).map(Channel::Still);
        }
        self.budget.0 -= count;
        let points: Vec<[f64; 2]> = (0..count).map(|i| at(along.at(first + i as f64))).collect();
        [0, 1].map(|side| {
            let values: Vec<f64> = points.iter().map(|point| point[side]).collect();
            Channel::sampled(first, &values, CLOSE / size[side]).0
        })
    }

    /// `picture` moved by `by` onto a frame of the size `to`: as its one
    /// layer, or all of its layers by a null they hang from.
    pub(super) fn moved(
        &mut self,
        id: Id,
        mut picture: Picture,
        by: &Move<'_>,
        to: [f64; 2],
    ) -> Picture {
        let blur = self.shutter(id);
        let from = picture.size;
        if by.is_rest() && from == to {
            return picture;
        }
        let moves = by.moves();
        if moves {
            picture = self.unblurred(id, picture, blur);
        }
        picture.size = to;
        let free = picture.single.filter(|single| single.free);
        // The pivot in the px of what moves: the layer's own space, or the
        // frame the null's children are placed in.
        let (origin, unit) = match free {
            Some(single) => (single.origin, single.unit),
            None => ([0.0; 2], None),
        };
        let unit = unit.unwrap_or([1.0; 2]);
        let anchor = [
            by.pivot[0].scaled(from[0] / unit[0], -origin[0] / unit[0]),
            by.pivot[1].scaled(-from[1] / unit[1], (from[1] - origin[1]) / unit[1]),
        ];
        let depth = Channel::Still(0.0);
        let anchor = self.stream(&[&anchor[0], &anchor[1], &depth], Kind::Along, vector);
        let whole = Channel::Still(1.0);
        let scale = self.stream(&[&by.size[0], &by.size[1], &whole], Kind::Numbers, vector);
        let turn = by.turn.scaled(-1.0, 0.0);
        let turn = self.stream(&[&turn], Kind::Numbers, number);
        let mut children = vec![Property::new("ADBE Anchor Point", anchor).into()];
        children.extend(self.positions(id, by, to));
        children.push(self.driven(id, "Size", "ADBE Scale", scale));
        children.push(self.driven(id, "Angle", "ADBE Rotate Z", turn));
        if let Some(single) = free {
            let transform = transform_of(&mut picture.layers[0]);
            // An opacity it already has stays.
            transform.children.splice(0..0, children);
            picture.single = Some(Single {
                free: false,
                ..single
            });
            if let Some(blur) = blur.filter(|_| moves) {
                self.blur_motion(&mut picture.layers, blur);
            }
            return picture;
        }
        let name = self.graph.tool(id).name.clone();
        let mut null = self.layer(&name, LayerKind::Av, self.span());
        null.switches.null = true;
        transform_of(&mut null).children = children;
        for layer in &mut picture.layers {
            // Of one layer and its nulls this is the last.
            if layer.parent.is_none() {
                layer.parent = Some(null.id);
                pinned(layer, from);
            }
        }
        picture.layers.push(null);
        if let Some(blur) = blur.filter(|_| moves) {
            self.blur_motion(&mut picture.layers, blur);
        }
        picture
    }

    /// The position that puts the pivot `pivot` where `spot` moves it, in
    /// the px of a frame of the size `to`.
    pub(super) fn positions(&mut self, id: Id, by: &Move<'_>, to: [f64; 2]) -> Vec<Child> {
        let Move { pivot, spot, .. } = by;
        // How far the pivot is from the middle, which the centre states.
        let aside = [&pivot[0], &pivot[1]].map(Channel::still);
        match spot {
            Spot::Sides(x, y) => {
                let side = |lowering: &mut Self, spot: &Channel, pivot: &Channel, axis: usize| {
                    let px = |at: f64| match axis {
                        0 => at * to[0],
                        _ => (1.0 - at) * to[1],
                    };
                    match (pivot.still(), axis) {
                        (Some(pivot), 0) => {
                            let spot = spot.scaled(to[0], (pivot - 0.5) * to[0]);
                            (Some(spot), None)
                        }
                        (Some(pivot), _) => {
                            let spot = spot.scaled(-to[1], (1.5 - pivot) * to[1]);
                            (Some(spot), None)
                        }
                        (None, _) => {
                            let both = lowering.stream(&[spot, pivot], Kind::Bent, |v| {
                                Kept::Number(px(v[0] + v[1] - 0.5))
                            });
                            (None, Some(both))
                        }
                    }
                };
                let x = side(self, x, &pivot[0], 0);
                let y = side(self, y, &pivot[1], 1);
                if let ((Some(x), _), (Some(y), _)) = (&x, &y)
                    && let (Some(x), Some(y)) = (x.still(), y.still())
                {
                    let at = Stream::Static(Kept::Vector3([x, y, 0.0]));
                    return vec![self.driven(id, "Center", "ADBE Position", at)];
                }
                // Each side keeps its own keys.
                let mut whole = Property::new(
                    "ADBE Position",
                    Stream::Static(Kept::Vector3([to[0] / 2.0, to[1] / 2.0, 0.0])),
                );
                whole.separated = true;
                whole.hidden = true;
                let mut made: Vec<Child> = vec![whole.into()];
                for (name, (channel, sampled)) in [("ADBE Position_0", x), ("ADBE Position_1", y)] {
                    let value = match (channel, sampled) {
                        (Some(channel), _) => self.stream(&[&channel], Kind::Numbers, number),
                        (None, Some(stream)) => stream,
                        (None, None) => continue,
                    };
                    made.push(Property::new(name, value).into());
                }
                made
            }
            Spot::Path(line, along) => {
                let [x, y] = aside.map(|side| side.unwrap_or(0.5) - 0.5);
                let shift = [x * to[0], -y * to[1]];
                let value = self.along(line, along, to, shift);
                vec![Property::new("ADBE Position", value).into()]
            }
        }
    }

    /// The position on `line` as far along as `along` says, in px of a
    /// frame of the size `to`, moved by `shift`.
    fn along(&mut self, line: &Polyline, along: &Channel, to: [f64; 2], shift: [f64; 2]) -> Stream {
        let clock = self.clock;
        let path = Track::new(line, to, shift);
        let at = |part: f64| {
            let point = path.at(part);
            Kept::Vector3([point[0], point[1], 0.0])
        };
        if let Some(part) = along.still() {
            return Stream::Static(at(part));
        }
        // The file keys how far along the picture is at the points of the
        // path, so each key is at the next point, and the model has the
        // same: points joined by curves, at a speed along them.
        let speeds = path.even().map(|length| {
            let px = along.scaled(length, 0.0);
            self.stream(&[&px], Kind::Numbers, number)
        });
        if let Some(Stream::Animated(keys)) = &speeds
            && let Some(points) = path.points_at(along)
            && keys.len() == points.len()
        {
            let keys = keys
                .iter()
                .zip(points)
                .map(|(key, point)| {
                    let mut key = key.clone();
                    let [here, into, out] = path.handles(point);
                    key.value = Kept::Vector3([here[0], here[1], 0.0]);
                    key.spatial = Some(Spatial {
                        in_tangent: vec![into[0], into[1], 0.0],
                        out_tangent: vec![out[0], out[1], 0.0],
                        continuous: false,
                        auto_bezier: false,
                    });
                    key
                })
                .collect();
            return Stream::Animated(keys);
        }
        let (Some((first, _)), Some((last, _))) = (along.keys().next(), along.keys().last()) else {
            return Stream::Static(at(along.at(clock.start)));
        };
        let first = first.max(clock.start - 1.0);
        let last = last.min(clock.end + 1.0);
        if last <= first {
            return Stream::Static(at(along.at(clock.start)));
        }
        let keys = frames(first, last, &mut self.budget)
            .into_iter()
            .map(|frame| straight(clock.seconds(frame), at(along.at(frame))))
            .collect();
        Stream::Animated(keys)
    }

    /// `picture`, one layer whose colour has the alpha `alpha`, which the
    /// input `name` of `id` gives. The application takes such a colour as it
    /// is, not less for its alpha, so what the alpha does not cover of it is
    /// added to what is below ([D455]). That is nothing where it is `black`.
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    pub(super) fn thinned(
        &mut self,
        id: Id,
        picture: Picture,
        alpha: &Channel,
        name: &str,
        black: bool,
    ) -> Picture {
        if alpha.still() == Some(1.0) || black {
            return self.faded(id, picture, alpha, name);
        }
        let picture = self.whole(id, picture, false);
        let mut picture = self.faded(id, picture, alpha, name);
        let Some(layer) = picture.layers.first() else {
            return picture;
        };
        let mut added = Layer {
            id: self.numbers.next(),
            blend_mode: BlendMode::Add,
            ..layer.clone()
        };
        let rest = alpha.scaled(-1.0, 1.0);
        let rest = self.stream(&[&rest], Kind::Numbers, |v| {
            Kept::Number(v.first().copied().unwrap_or_default().clamp(0.0, 1.0))
        });
        if let Some(Child::Property(opacity)) = transform_of(&mut added).children.last_mut() {
            opacity.value = rest;
        }
        picture.layers.insert(0, added);
        picture.single = None;
        picture
    }

    /// `picture`, one layer, as opaque as `opacity` says, which the input
    /// `name` of `id` gives.
    pub(super) fn faded(
        &mut self,
        id: Id,
        picture: Picture,
        opacity: &Channel,
        name: &str,
    ) -> Picture {
        const OPACITY: &str = "ADBE Opacity";
        if opacity.still() == Some(1.0) && !self.slots.sets(&(id, name.to_owned())) {
            return picture;
        }
        let has = |child: &Child| matches!(child, Child::Property(p) if p.match_name == OPACITY);
        let faded = picture.layers.first().is_some_and(|layer| {
            layer.properties.children.iter().any(|child| {
                matches!(child, Child::Group(g) if g.match_name == groups::TRANSFORM
                    && g.children.iter().any(has))
            })
        });
        let blended = picture
            .layers
            .first()
            .is_some_and(|layer| layer.blend_mode != BlendMode::Normal);
        // A layer fades once and blends once: the second time it is one of
        // a composition.
        let mut picture = match faded || blended {
            true => {
                let size = picture.size;
                let whole = Picture {
                    single: None,
                    ..picture
                };
                let made = self.whole(id, whole, false);
                Picture { size, ..made }
            }
            false => picture,
        };
        let value = self.stream(&[opacity], Kind::Numbers, number);
        let value = self.driven(id, name, OPACITY, value);
        if let Some(layer) = picture.layers.first_mut() {
            transform_of(layer).children.push(value);
        }
        picture
    }
}

/// States the position of `layer` where it has none: it is in the middle of
/// its frame, of the size `frame`, and would follow that of another.
fn pinned(layer: &mut Layer, frame: [f64; 2]) {
    const POSITION: &str = "ADBE Position";
    let transform = transform_of(layer);
    let has = |child: &Child| matches!(child, Child::Property(p) if p.match_name == POSITION);
    if !transform.children.iter().any(has) {
        let middle = Kept::Vector3([frame[0] / 2.0, frame[1] / 2.0, 0.0]);
        let position = Property::new(POSITION, Stream::Static(middle));
        transform.children.insert(0, position.into());
    }
}

/// The one number of a channel.
pub(super) fn number(v: &[f64]) -> Kept {
    Kept::Number(v.first().copied().unwrap_or_default())
}

/// The three numbers of three channels.
pub(super) fn vector(v: &[f64]) -> Kept {
    let at = |i: usize| v.get(i).copied().unwrap_or_default();
    Kept::Vector3([at(0), at(1), at(2)])
}

/// A path in px, with how long it is up to each of its points.
///
/// How far along it something is counts in shares of the picture, those of
/// its width and of its height alike ([D455]), so not in px unless the
/// picture is square.
///
/// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
struct Track {
    /// The curves, `reach` times as small, so that how closely they are
    /// measured does not hang on their size.
    curves: Vec<CubicBez>,
    /// How far the path goes from the corner of the picture, in px.
    reach: f64,
    /// The same curves in shares of the picture, as small as their own reach.
    shares: Vec<CubicBez>,
    /// The length of those up to each point; the first is 0.
    lengths: Vec<f64>,
}

/// How far the model may be from where the file has something on a path, in
/// px, for the path to stay one.
const OFF: f64 = 0.5;
/// How far from the corner of the picture a path may go, in px.
const FARTHEST: f64 = 1e9;

impl Track {
    fn new(line: &Polyline, to: [f64; 2], shift: [f64; 2]) -> Track {
        // The points are measured from the middle.
        let near = |px: f64| match px.is_finite() {
            true => px.clamp(-FARTHEST, FARTHEST),
            false => 0.0,
        };
        let px = |[x, y]: [f64; 2]| {
            kurbo::Point::new(
                near((x + 0.5) * to[0] + shift[0]),
                near((0.5 - y) * to[1] + shift[1]),
            )
        };
        let ends = |i: usize, j: usize| {
            let (a, b) = (&line.points[i], &line.points[j]);
            let add = |p: [f64; 2], h: [f64; 2]| [p[0] + h[0], p[1] + h[1]];
            CubicBez::new(
                px(a.at),
                px(add(a.at, a.right)),
                px(add(b.at, b.left)),
                px(b.at),
            )
        };
        let count = line.points.len();
        let mut curves: Vec<CubicBez> = (1..count).map(|i| ends(i - 1, i)).collect();
        if line.closed && count > 1 {
            curves.push(ends(count - 1, 0));
        }
        if curves.is_empty() {
            let only = px(line.points.first().map(|p| p.at).unwrap_or_default());
            curves.push(CubicBez::new(only, only, only, only));
        }
        let reach = curves
            .iter()
            .flat_map(|curve| [curve.p0, curve.p1, curve.p2, curve.p3])
            .fold(1.0, |reach: f64, point| {
                reach.max(point.x.abs()).max(point.y.abs())
            });
        let share = kurbo::Affine::scale_non_uniform(1.0 / to[0].max(1.0), 1.0 / to[1].max(1.0));
        let mut shares: Vec<CubicBez> = curves.iter().map(|curve| share * *curve).collect();
        let far = shares
            .iter()
            .flat_map(|curve| [curve.p0, curve.p1, curve.p2, curve.p3])
            .fold(1.0, |far: f64, point| {
                far.max(point.x.abs()).max(point.y.abs())
            });
        let mut lengths = vec![0.0];
        let mut total = 0.0;
        for (curve, share) in curves.iter_mut().zip(&mut shares) {
            *curve = kurbo::Affine::scale(1.0 / reach) * *curve;
            *share = kurbo::Affine::scale(1.0 / far) * *share;
            total += share.arclen(ARC);
            lengths.push(total);
        }
        Track {
            curves,
            reach,
            shares,
            lengths,
        }
    }

    /// How long the path is, in shares.
    fn length(&self) -> f64 {
        self.lengths.last().copied().unwrap_or_default()
    }

    /// How long the path is in px, where each part of it is as much of that
    /// as it is of its length in shares, within [`OFF`] px; `None` where it
    /// is not, so that going along it evenly is not the same in both.
    fn even(&self) -> Option<f64> {
        /// How many places of each curve are compared.
        const PLACES: u32 = 8;
        let px: Vec<f64> = self.curves.iter().map(|curve| curve.arclen(ARC)).collect();
        let (whole, length) = (px.iter().sum::<f64>(), self.length());
        let mut before = 0.0;
        for (i, (curve, px)) in self.curves.iter().zip(&px).enumerate() {
            for place in 1..=PLACES {
                let part = f64::from(place) / f64::from(PLACES);
                let shares = self.lengths[i] + (self.lengths[i + 1] - self.lengths[i]) * part;
                let along = before + px * part;
                if (along * length - shares * whole).abs() * self.reach > OFF * length {
                    return None;
                }
                let here = curve.eval(curve.inv_arclen(px * part, ARC));
                let there = self.at(shares / length.max(f64::MIN_POSITIVE));
                let off = (here.x * self.reach - there[0]).hypot(here.y * self.reach - there[1]);
                if off > OFF {
                    return None;
                }
            }
            before += px;
        }
        Some(whole * self.reach)
    }

    /// Whether it goes straight from its first point to its last.
    fn is_straight(&self) -> bool {
        let [curve] = self.curves.as_slice() else {
            return false;
        };
        let way = curve.p3 - curve.p0;
        [curve.p1, curve.p2].iter().all(|handle| {
            let to = *handle - curve.p0;
            to.cross(way).abs() <= STRAIGHT
                && (0.0..=way.hypot2() + STRAIGHT).contains(&to.dot(way))
        })
    }

    /// The point `part` of the way along.
    fn at(&self, part: f64) -> [f64; 2] {
        let length = part.clamp(0.0, 1.0) * self.length();
        let i = self
            .lengths
            .partition_point(|l| *l <= length)
            .saturating_sub(1)
            .min(self.curves.len() - 1);
        let curve = self.curves[i];
        let rest = length - self.lengths[i];
        let whole = self.lengths[i + 1] - self.lengths[i];
        let t = match rest <= 0.0 || whole <= 0.0 {
            true => 0.0,
            false if rest >= whole => 1.0,
            false => self.shares[i].inv_arclen(rest, ARC),
        };
        let point = curve.eval(t);
        [point.x * self.reach, point.y * self.reach]
    }

    /// The points of the path the keys of `along` are at, one after
    /// another; `None` where one is at none.
    fn points_at(&self, along: &Channel) -> Option<Vec<usize>> {
        let whole = self.length();
        if whole <= 0.0 {
            return None;
        }
        let near = |i: usize, part: f64| (self.lengths[i] / whole - part).abs() < ON_POINT;
        let mut points: Vec<usize> = Vec::new();
        for (_, part) in along.keys() {
            let next = match points.last() {
                None => (0..self.lengths.len()).find(|i| near(*i, part))?,
                // It stays, or goes on to the next point.
                Some(&last) if near(last, part) => last,
                Some(&last) if last + 1 < self.lengths.len() && near(last + 1, part) => last + 1,
                Some(_) => return None,
            };
            points.push(next);
        }
        Some(points)
    }

    /// A point of the path with its handles, as offsets from it.
    fn handles(&self, i: usize) -> [[f64; 2]; 3] {
        let before = i.checked_sub(1).and_then(|i| self.curves.get(i));
        let after = self.curves.get(i);
        let here = after
            .map(|curve| curve.p0)
            .or(before.map(|curve| curve.p3))
            .unwrap_or_default();
        let offset = |point: Option<kurbo::Point>| {
            let point = point.unwrap_or(here);
            [point.x - here.x, point.y - here.y].map(|side| side * self.reach)
        };
        [
            [here.x * self.reach, here.y * self.reach],
            offset(before.map(|curve| curve.p2)),
            offset(after.map(|curve| curve.p1)),
        ]
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/place.rs"]
mod tests;
