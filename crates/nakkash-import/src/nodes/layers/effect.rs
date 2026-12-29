//! What is done to a whole picture: its colours, and how sharp it is.

use super::{Lowering, Picture, group_of};
use crate::channel::{Channel, Kind};
use crate::layered::groups;
use crate::model::{Child, Color, Group, Layer, Property, Stream, Value as Kept};
use crate::nodes::graph::Id;

use super::place::{Move, Spot, number};

/// The inputs that say how a tool shows its own controls, or that change
/// nothing where colours are kept apart from their alpha, as ours are.
const PANEL: [&str; 5] = [
    "ColorRanges",
    "CorrectionRange",
    "HistogramIgnoreTransparent",
    "Menu",
    "PreDividePostMultiply",
];

/// The model's streaks along a line, and how long they may be, in px.
const STREAK: &str = "ADBE Motion Blur";
/// The model's most and least of what lies near.
const MINIMAX: &str = "ADBE Minimax";
const LONGEST: f64 = 1000.0;
/// The size of a blur that is as wide as the picture.
pub(super) const WIDTH: f64 = 720.0;
/// How far a blur as wide as the picture spreads a point: the standard
/// deviation of its Gaussian, in widths of the picture ([D389]).
///
/// [D389]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D389-blurs-and-soft-edges-of-a-composition-of-nodes.md
const SPREAD: f64 = 0.435;
/// The standard deviation of a unit of the model's blurriness.
pub(super) const DEVIATION: f64 = 0.3;
/// That of a unit of a mask's feather ([D317]).
///
/// [D317]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D317-a-mask-feather-fades-over-its-whole-width.md
pub(super) const FEATHERED: f64 = 0.37;
/// The filters that are Gaussians, which these files' blurs are by default.
const GAUSSIANS: [&str; 2] = ["Fast Gaussian", "Gaussian"];

/// The model's blurriness, in px, for `size`: how wide a blur is in widths of
/// the picture, which is `width` px wide.
pub(super) fn softened(size: &Channel, width: f64) -> Channel {
    let scaled = size.scaled(width * SPREAD / DEVIATION, 0.0);
    // A size below 0 blurs nothing.
    match scaled {
        Channel::Still(size) => Channel::Still(size.max(0.0)),
        keyed => keyed,
    }
}

impl Lowering<'_> {
    /// The picture of `id` blurred.
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    pub(super) fn blurred(&mut self, id: Id) -> Option<Picture> {
        let picture = self.taken(id)?;
        // It blurs the whole frame, whatever part of it is computed.
        self.seen(id, &["ClippingMode"]);
        self.filtered(id);
        let across = self.number(id, "XBlurSize", 0.0);
        let down = match self.fixed(id, "LockXY", 1.0) != 0.0 {
            true => {
                self.seen(id, &["YBlurSize"]);
                across.clone()
            }
            false => self.number(id, "YBlurSize", 0.0),
        };
        self.unless(
            id,
            &[
                ("Red", 1.0),
                ("Green", 1.0),
                ("Blue", 1.0),
                ("Alpha", 1.0),
                ("Blend", 1.0),
            ],
        );
        let width = picture.size[0];
        let both = across == down;
        // It blurs along the rows and columns of the frame, so what it blurs
        // has not moved in it.
        let mut picture = self.whole(id, picture, true);
        for (size, along) in [(across, 1.0 + f64::from(u8::from(!both))), (down, 3.0)] {
            if size.still().is_some_and(|size| size <= 0.0) {
                continue;
            }
            picture = self.settled(id, picture);
            let blur = self.framed_blur(&size, width, along);
            affect(&mut picture, blur);
            if both {
                break;
            }
        }
        Some(self.masked_by(id, picture))
    }

    /// A blur of the size `size`, as a tool states it, of a frame `width` px
    /// wide: past the frame lies what is on its edge ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    pub(super) fn framed_blur(&mut self, size: &Channel, width: f64, along: f64) -> Group {
        let mut blur = self.blur(&softened(&size.scaled(1.0 / WIDTH, 0.0), width), along);
        let repeats = Stream::Static(number(&[1.0]));
        blur.children
            .push(Property::new(format!("{BLUR}-0003"), repeats).into());
        blur
    }

    /// The picture of `id` with a grain over it ([D404]).
    ///
    /// The strength is taken as the grain's standard deviation, its cells as
    /// one px each, and it is new at every frame: none of which the file or
    /// an original frame settles, so each is told.
    ///
    /// [D404]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D404-the-film-grain-of-a-composition-of-nodes.md
    pub(super) fn grained(&mut self, id: Id) -> Option<Picture> {
        // Its default is in no file, so without a strength nothing is known.
        if self.graph.input(id, STRENGTH).is_none() {
            return self.unlike(id);
        }
        let picture = self.taken(id)?;
        let strength = self.number(id, STRENGTH, 0.0);
        // One of its own for each colour, unless they share it.
        let alike = self.fixed(id, "Monochrome", 0.0) != 0.0;
        self.unless(id, &[("LogProcessing", 0.0), ("Blend", 1.0)]);
        if strength.still().is_some_and(|strength| strength <= 0.0) {
            return Some(picture);
        }
        self.note(id, GRAIN_GUESSED);
        let amount = self.stream(&[&strength], Kind::Numbers, |v| {
            number(&[v.first().copied().unwrap_or_default().clamp(0.0, 1.0)])
        });
        let still = |value: f64| Stream::Static(number(&[value]));
        let values = [
            ("Strength", amount),
            ("Colour", still(f64::from(u8::from(!alike)))),
            // As much in the dark and the light as between them.
            ("Shadows", still(1.0)),
            ("Highlights", still(1.0)),
            ("Rate", still(self.clock.rate)),
        ];
        let effect = Group::new(
            GRAIN,
            values
                .into_iter()
                .map(|(name, value)| Property::new(format!("{GRAIN}-{name}"), value).into())
                .collect(),
        );
        // Its cells are the frame's pixels, wherever what it lies on moved.
        let picture = self.whole(id, picture, true);
        let mut picture = self.settled(id, picture);
        affect(&mut picture, effect);
        Some(self.masked_by(id, picture))
    }

    /// The picture of `id` with each px the most, or below 0 the least, of
    /// those within `XAmount` of the width across and `YAmount` down
    /// ([D460]).
    ///
    /// [D460]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D460-a-prism-and-blocks-of-a-size.md
    pub(super) fn grown(&mut self, id: Id) -> Option<Picture> {
        let picture = self.taken(id)?;
        self.unless(
            id,
            &[("Red", 1.0), ("Green", 1.0), ("Blue", 1.0), ("Alpha", 1.0)],
        );
        let across = self.number(id, "XAmount", 0.0);
        let down = match self.fixed(id, "LockXY", 1.0) != 0.0 {
            true => {
                self.seen(id, &["YAmount"]);
                across.clone()
            }
            false => self.number(id, "YAmount", 0.0),
        };
        /// The filter that looks over a disc.
        const DISC: f64 = 3.0;
        let filter = self.fixed(id, "Filter", 0.0);
        let width = picture.size[0];
        let both = across == down;
        let round = filter == DISC && both;
        if filter != 0.0 && !round {
            self.note(id, "a filter that is neither a box nor a disc (as a box)");
        }
        // Its box lies along the rows and columns of the frame.
        let mut picture = self.whole(id, picture, true);
        for (far, along) in [(across, 1.0 + f64::from(u8::from(!both))), (down, 3.0)] {
            picture = self.spread(id, picture, &far.scaled(width, 0.0), along, round);
            if both {
                break;
            }
        }
        Some(self.masked_by(id, picture))
    }

    /// `picture` with its edges `far` px further out, or in where it is
    /// below 0: both ways, along the rows or down the columns, as `along`
    /// counts them, `round` at its corners.
    pub(super) fn spread(
        &mut self,
        id: Id,
        picture: Picture,
        far: &Channel,
        along: f64,
        round: bool,
    ) -> Picture {
        let all =
            |is: fn(f64) -> bool| far.keys().all(|(_, far)| is(far)) && far.still().is_none_or(is);
        let (grows, shrinks) = (all(|far| far >= 0.0), all(|far| far <= 0.0));
        if grows && shrinks {
            return picture;
        }
        if !grows && !shrinks {
            self.note(id, "an erosion that turns into a growth (the growth)");
        }
        let out = if grows || !shrinks { 1.0 } else { -1.0 };
        let far = self.stream(&[far], Kind::Numbers, |v| number(&[(v[0] * out).max(0.0)]));
        let still = |value: f64| Stream::Static(number(&[value]));
        let parts = [
            // The most, or the least; colours and alpha.
            ("0001", still(if out > 0.0 { 2.0 } else { 1.0 })),
            ("0002", far),
            ("0003", still(2.0)),
            ("0004", still(along)),
            ("0005", still(1.0)),
            ("Disc", still(f64::from(u8::from(round)))),
        ];
        let parts = parts.map(|(at, value)| Property::new(format!("{MINIMAX}-{at}"), value).into());
        let mut picture = self.settled(id, picture);
        affect(&mut picture, Group::new(MINIMAX, parts.to_vec()));
        picture
    }

    /// The picture of `id` streaked along a line: each px the mean of those
    /// up to `Length` of the width further along `Angle`, or half of that
    /// both ways ([D456]).
    ///
    /// [D456]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D456-texts-of-a-composition-of-nodes-stand-in-space.md
    pub(super) fn streaked(&mut self, id: Id) -> Option<Picture> {
        let way = self.fixed(id, "Type", 0.0);
        if way != 0.0 && way != 2.0 {
            return self.unlike(id);
        }
        self.unless(id, &[("Glow", 0.0)]);
        let picture = self.taken(id)?;
        let size = picture.size;
        let far = self.number(id, "Length", 0.0);
        let angle = self.fixed(id, "Angle", 0.0);
        if far.still() == Some(0.0) {
            return Some(picture);
        }
        let mut picture = self.single(id, picture);
        let long = self.stream(&[&far.scaled(size[0], 0.0)], Kind::Numbers, |v| {
            number(&[v[0].clamp(0.0, LONGEST)])
        });
        if far.keys().any(|(_, far)| far * size[0] > LONGEST)
            || far.still().is_some_and(|far| far * size[0] > LONGEST)
        {
            self.note(id, format!("a streak longer than {LONGEST} px (as long)"));
        }
        // The model counts from up, clockwise.
        let along = Stream::Static(number(&[90.0 - angle]));
        let parts = [("0001", along), ("0002", long)];
        let parts = parts.map(|(at, value)| Property::new(format!("{STREAK}-{at}"), value).into());
        affect(&mut picture, Group::new(STREAK, parts.to_vec()));
        if way == 0.0 {
            // The mean of what is ahead alone is that about its middle.
            let (up, right) = libm::sincos(angle.to_radians());
            let middle = Spot::Sides(
                far.scaled(-right / 2.0, 0.5),
                far.scaled(-up / 2.0 * size[0] / size[1], 0.5),
            );
            picture = self.moved(id, picture, &Move::to(middle), size);
        }
        Some(self.masked_by(id, picture))
    }

    /// Notes the filter `id` softens with where it is no Gaussian.
    pub(super) fn filtered(&mut self, id: Id) {
        self.seen(id, &["Passes"]);
        if let Some(filter) = self.choice(id, "Filter")
            && !GAUSSIANS.contains(&filter.as_ref())
        {
            self.note(id, format!("the filter `{filter}` (as a Gaussian)"));
        }
    }

    /// A blur by `blurriness`, along rows and columns, rows or columns, as
    /// the model numbers them.
    pub(super) fn blur(&mut self, blurriness: &Channel, along: f64) -> Group {
        let amount = self.stream(&[blurriness], Kind::Numbers, |v| {
            number(&[v.first().copied().unwrap_or_default().max(0.0)])
        });
        let along = Stream::Static(number(&[along]));
        Group::new(
            BLUR,
            [("0001", amount), ("0002", along)]
                .into_iter()
                .map(|(parameter, value)| {
                    Property::new(format!("{BLUR}-{parameter}"), value).into()
                })
                .collect(),
        )
    }

    /// The picture of `id` with its colours and its alpha as many times as
    /// strong as it says, each at most 1.
    pub(super) fn gained(&mut self, id: Id) -> Option<Picture> {
        const NAMES: [&str; 4] = ["GainRed", "GainGreen", "GainBlue", "GainAlpha"];
        let locked = self.fixed(id, "LockRGB", 0.0) != 0.0;
        let gains = NAMES.map(|name| match locked && name != "GainAlpha" {
            true => self.number(id, NAMES[0], 1.0),
            false => self.number(id, name, 1.0),
        });
        let [red, ..] = &gains;
        let alike = gains.iter().all(|gain| gain == red);
        let strong = red.keys().any(|(_, gain)| gain > 1.0) || red.still() > Some(1.0);
        if !alike || strong {
            return self.gained_apart(id, gains);
        }
        // Which colours are dark, middling and light changes nothing where
        // all are treated alike.
        self.seen(id, &["ColorRanges", "Input"]);
        let picture = self.taken(id)?;
        let picture = self.whole(id, picture, false);
        let picture = self.faded(id, picture, red, "GainAlpha");
        Some(self.masked_by(id, picture))
    }

    /// The picture of `id` with its colours times the input `names[0]` plus
    /// `names[1]`.
    pub(super) fn levelled(&mut self, id: Id, names: [&str; 2]) -> Option<Picture> {
        let picture = self.taken(id)?;
        self.seen(id, &PANEL);
        self.unless(id, &[("Red", 1.0), ("Green", 1.0), ("Blue", 1.0)]);
        let picture = match names[0] == "Gain" {
            true => picture,
            false => self.wheeled(id, picture),
        };
        let gain = self.number(id, names[0], 1.0);
        let more = self.number(id, names[1], 0.0);
        let toned = names[0] == "Gain" && self.is_toned(id);
        // With its alpha it is as much more see-through.
        let through = names[0] == "Gain"
            && self.fixed(id, "Alpha", 0.0) != 0.0
            && !toned
            && more.still() == Some(0.0)
            && gain.keys().all(|(_, gain)| gain <= 1.0)
            && gain.still().is_none_or(|gain| gain <= 1.0);
        if through {
            let picture = self.whole(id, picture, false);
            let picture = self.faded(id, picture, &gain, names[0]);
            return Some(self.masked_by(id, picture));
        }
        let with_alpha = names[0] == "Gain" && self.fixed(id, "Alpha", 0.0) != 0.0;
        if with_alpha && gain.still() == Some(1.0) && more.still() == Some(0.0) {
            let limits =
                [("Low", 0.0), ("High", 1.0)].map(|(name, usual)| self.number(id, name, usual));
            let rises = matches!((limits[0].still(), limits[1].still()), (Some(low), Some(high)) if low < high);
            if rises && self.only_limits(id) {
                let picture = self.hardened(id, picture, limits);
                return Some(self.masked_by(id, picture));
            }
        }
        self.unless(id, &[("Alpha", 0.0)]);
        if toned {
            return Some(self.toned(id, picture));
        }
        if gain.still() == Some(1.0) && more.still() == Some(0.0) {
            return Some(picture);
        }
        let mut picture = self.settled(id, picture);
        let within = |channel: &Channel| match channel.still() {
            Some(value) => (0.0..=1.0).contains(&value),
            None => channel
                .keys()
                .all(|(_, value)| (0.0..=1.0).contains(&value)),
        };
        // Black becomes what is added, white that and the gain: where both
        // stay between them, that is what the levels state.
        let states = within(&more)
            && within(&gain)
            && match (gain.still(), more.still()) {
                (Some(gain), Some(more)) => gain + more <= 1.0,
                (_, Some(more)) => more == 0.0,
                _ => false,
            };
        let both = [&gain, &more];
        // The model's numbers for black and white, in and out.
        let levels = match states || gain.still().is_some_and(|gain| gain <= 0.0) {
            true => [
                (
                    "0007",
                    self.stream(&both, Kind::Bent, |v| number(&[v[1].clamp(0.0, 1.0)])),
                ),
                (
                    "0008",
                    match more.still() == Some(0.0) {
                        true => self.stream(&[&gain], Kind::Numbers, |v| number(&[v[0].max(0.0)])),
                        false => {
                            self.stream(&both, Kind::Bent, |v| number(&[(v[0] + v[1]).max(0.0)]))
                        }
                    },
                ),
            ],
            // Else what becomes black and what becomes white.
            false => {
                let at = |level: f64, gain: f64, more: f64| {
                    number(&[(level - more) / gain.max(SMALLEST)])
                };
                [
                    (
                        "0004",
                        self.stream(&both, Kind::Bent, |v| at(0.0, v[0], v[1])),
                    ),
                    (
                        "0005",
                        self.stream(&both, Kind::Bent, |v| at(1.0, v[0], v[1])),
                    ),
                ]
            }
        };
        affect(&mut picture, level(levels.into()));
        Some(self.masked_by(id, picture))
    }

    /// Whether a `BrightnessContrast` does more than a gain and a brightness.
    fn is_toned(&mut self, id: Id) -> bool {
        !self.only_limits(id) || !self.rest(id, &[("Low", 0.0), ("High", 1.0)])
    }

    /// Whether what a `BrightnessContrast` does beside its gain and its
    /// brightness is to say what is black and what is white, at the most.
    fn only_limits(&mut self, id: Id) -> bool {
        const OTHERS: [(&str, f64); 4] = [
            ("Lift", 0.0),
            ("Gamma", 1.0),
            ("Contrast", 0.0),
            ("Saturation", 1.0),
        ];
        self.rest(id, &OTHERS)
    }

    /// Whether each of the inputs `names` stays at the value beside it.
    pub(super) fn rest(&mut self, id: Id, names: &[(&str, f64)]) -> bool {
        names
            .iter()
            .all(|(name, usual)| self.number(id, name, *usual).still() == Some(*usual))
    }

    /// The picture of a `BrightnessContrast` that does more: its colours go
    /// through a gain, a lift, a gamma, a contrast about the middle, a
    /// brightness and a saturation, in this order, and last what `Low` and
    /// `High` say is black and white ([D455]).
    ///
    /// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
    fn toned(&mut self, id: Id, picture: Picture) -> Picture {
        let mut picture = self.settled(id, picture);
        let channel =
            |lowering: &mut Self, name: &str, usual: f64| lowering.number(id, name, usual);
        let gain = channel(self, "Gain", 1.0);
        let lift = channel(self, "Lift", 0.0);
        let gamma = channel(self, "Gamma", 1.0);
        let contrast = channel(self, "Contrast", 0.0);
        let more = channel(self, "Brightness", 0.0);
        let saturation = channel(self, "Saturation", 1.0);
        let low = channel(self, "Low", 0.0);
        let high = channel(self, "High", 1.0);
        let rests = |channel: &Channel, usual: f64| channel.still() == Some(usual);

        let mut effects = Vec::new();
        if !(rests(&gain, 1.0) && rests(&lift, 0.0) && rests(&gamma, 1.0)) {
            // `lift + (1 - lift) * gain * x`, and then its root.
            let line = |v: &[f64]| [(1.0 - v[1]) * v[0], v[1]];
            let mut levels = self.line(&[&gain, &lift], line);
            if !rests(&gamma, 1.0) {
                let gamma =
                    self.stream(&[&gamma], Kind::Numbers, |v| number(&[v[0].max(SMALLEST)]));
                // The model takes the root before it sets the levels out.
                if levels.iter().any(|(parameter, _)| *parameter == "0008") {
                    effects.push(level(levels));
                    levels = Vec::new();
                }
                levels.push(("0006", gamma));
            }
            effects.push(level(levels));
        }
        if !(rests(&contrast, 0.0) && rests(&more, 0.0)) {
            // About the middle, `contrast` more or less than it is.
            let line = |v: &[f64]| {
                let steep = (1.0 + v[0]).max(0.0);
                [steep, 0.5 - 0.5 * steep + v[1]]
            };
            let levels = self.line(&[&contrast, &more], line);
            effects.push(level(levels));
        }
        if !rests(&saturation, 1.0) {
            const TINT: &str = "ADBE Tint";
            let grey = |level: f64| {
                Stream::Static(Kept::Color(Color {
                    r: level,
                    g: level,
                    b: level,
                    a: 1.0,
                }))
            };
            // As far from its own grey as it was, times the saturation.
            let amount = self.stream(&[&saturation], Kind::Numbers, |v| {
                number(&[(100.0 * (1.0 - v[0])).max(LEAST_TINT)])
            });
            let parameters = [("0001", grey(0.0)), ("0002", grey(1.0)), ("0003", amount)];
            let parameters = parameters.map(|(parameter, value)| {
                Property::new(format!("{TINT}-{parameter}"), value).into()
            });
            effects.push(Group::new(TINT, parameters.into()));
        }
        if !(rests(&low, 0.0) && rests(&high, 1.0)) {
            let levels = [&low, &high].map(|side| self.stream(&[side], Kind::Numbers, number));
            effects.push(self::levels(levels));
        }
        for effect in effects {
            affect(&mut picture, effect);
        }
        self.masked_by(id, picture)
    }

    /// The levels that make `a * x + b` of `x`, where `line` gives both from
    /// the numbers of `channels`.
    fn line(
        &mut self,
        channels: &[&Channel],
        line: impl Fn(&[f64]) -> [f64; 2],
    ) -> Vec<(&'static str, Stream)> {
        let still: Option<Vec<f64>> = channels.iter().map(|channel| channel.still()).collect();
        let stays = still.is_some_and(|still| {
            let [a, b] = line(&still);
            b >= 0.0 && a + b <= 1.0
        });
        let mut stream = |of: &dyn Fn([f64; 2]) -> f64| {
            self.stream(channels, Kind::Bent, |v| number(&[of(line(v))]))
        };
        // Where black and white stay between them the levels say what they
        // become, else what becomes them.
        match stays {
            true => vec![
                ("0007", stream(&|[_, b]| b)),
                ("0008", stream(&|[a, b]| a + b)),
            ],
            false => vec![
                ("0004", stream(&|[a, b]| -b / a.max(SMALLEST))),
                ("0005", stream(&|[a, b]| (1.0 - b) / a.max(SMALLEST))),
            ],
        }
    }

    /// `picture` as one layer that blends with nothing below it, so that an
    /// effect on it is one on the whole picture.
    pub(super) fn settled(&mut self, id: Id, picture: Picture) -> Picture {
        let picture = self.whole(id, picture, false);
        let blended = picture
            .layers
            .first()
            .is_some_and(|layer| layer.blend_mode != crate::model::BlendMode::Normal);
        match blended {
            true => self.whole(
                id,
                Picture {
                    single: None,
                    ..picture
                },
                false,
            ),
            false => picture,
        }
    }
}

/// The effect that sets the levels `parameters` of all three colours.
fn level(parameters: Vec<(&str, Stream)>) -> Group {
    let parameters = parameters
        .into_iter()
        .map(|(parameter, value)| Property::new(format!("{LEVELS}-{parameter}"), value).into());
    Group::new(LEVELS, parameters.collect())
}

/// The effect that makes `low` black and `high` white.
pub(super) fn levels([low, high]: [Stream; 2]) -> Group {
    level(vec![("0004", low), ("0005", high)])
}

/// The effect that makes every colour black.
pub(super) fn blackness() -> Group {
    level(vec![("0008", Stream::Static(Kept::Number(0.0)))])
}

/// The effect that makes every colour `color`.
pub(super) fn filled(color: Color) -> Group {
    let color = Stream::Static(Kept::Color(color));
    Group::new(
        "ADBE Fill",
        vec![Property::new("ADBE Fill-0002", color).into()],
    )
}

/// Puts `effect` after those the first layer of `picture` has.
pub(super) fn affect(picture: &mut Picture, effect: Group) {
    if let Some(layer) = picture.layers.first_mut() {
        group_of(layer, groups::EFFECTS)
            .children
            .push(effect.into());
    }
}

/// The effects that show at one place what the picture holds at others.
const SPREADING: [&str; 7] = [
    BLUR,
    STREAK,
    MINIMAX,
    super::glitch::PRISM,
    super::glitch::MOSAIC,
    super::glitch::SLIP,
    super::displace::MAP_MOVE,
];

/// Whether an effect moves or spreads what `layer` draws: a mask put on it
/// now would cut that before it moves, not where it shows.
pub(super) fn is_spread(layer: &Layer) -> bool {
    let spreads = |effect: &Child| matches!(effect, Child::Group(effect) if SPREADING.contains(&effect.match_name.as_str()));
    layer.properties.children.iter().any(|child| {
        matches!(child, Child::Group(group) if group.match_name == groups::EFFECTS
            && group.children.iter().any(spreads))
    })
}

/// The match name of the effect that sets black and white.
const LEVELS: &str = "ADBE Pro Levels2";
/// The match name of the effect that grains, and of the tool.
const GRAIN: &str = "FilmGrain";
/// The input that says how strong a grain is.
const STRENGTH: &str = "MasterStrength";
/// What of a grain is a choice of ours.
const GRAIN_GUESSED: &str = "how strong and how fine its grain is, which no original confirms (its \
                             strength as a standard deviation, a cell of 1 px, new at every frame)";
/// The match name of the effect that blurs.
const BLUR: &str = "ADBE Gaussian Blur 2";
/// The least a tint may replace of the colours, per cent: what is below
/// nothing moves them away from their grey.
const LEAST_TINT: f64 = -300.0;
/// The least gain that is divided by.
const SMALLEST: f64 = 1e-3;

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/effect.rs"]
mod tests;
