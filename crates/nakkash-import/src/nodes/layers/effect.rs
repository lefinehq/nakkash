//! What is done to a whole picture: its colours, and how sharp it is.

use super::{Lowering, Picture, group_of};
use crate::channel::{Channel, Kind};
use crate::layered::groups;
use crate::model::{Child, Group, Layer, Property, Stream};
use crate::nodes::graph::Id;

use super::place::number;

/// The inputs that say how a tool shows its own controls, or that change
/// nothing where colours are kept apart from their alpha, as ours are.
const PANEL: [&str; 5] = [
    "ColorRanges",
    "CorrectionRange",
    "HistogramIgnoreTransparent",
    "Menu",
    "PreDividePostMultiply",
];

/// The size of a blur that is as wide as the picture.
const WIDTH: f64 = 720.0;
/// How far a blur as wide as the picture spreads a point: the standard
/// deviation of its Gaussian, in widths of the picture ([D389]).
///
/// [D389]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D389-blurs-and-soft-edges-of-a-composition-of-nodes.md
const SPREAD: f64 = 0.435;
/// The standard deviation of a unit of the model's blurriness and of a mask's
/// feather.
const DEVIATION: f64 = 0.3;
/// The filters that are Gaussians, which these files' blurs are by default.
const GAUSSIANS: [&str; 2] = ["Fast Gaussian", "Gaussian"];

/// The model's blurriness, and a mask's feather, in px, for `size`: how wide
/// a blur is in widths of the picture, which is `width` px wide.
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
    pub(super) fn blurred(&mut self, id: Id) -> Option<Picture> {
        let picture = self.taken(id)?;
        // Past the frame lies nothing, whatever part of it is computed.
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
            let blur = self.blur(&softened(&size.scaled(1.0 / WIDTH, 0.0), width), along);
            affect(&mut picture, blur);
            if both {
                break;
            }
        }
        Some(self.masked_by(id, picture))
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

    /// The picture of `id` with its colours times the input `names[0]` plus
    /// `names[1]`.
    pub(super) fn levelled(&mut self, id: Id, names: [&str; 2]) -> Option<Picture> {
        let picture = self.taken(id)?;
        self.seen(id, &PANEL);
        self.unless(
            id,
            &[("Red", 1.0), ("Green", 1.0), ("Blue", 1.0), ("Alpha", 0.0)],
        );
        let gain = self.number(id, names[0], 1.0);
        let more = self.number(id, names[1], 0.0);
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
        affect(&mut picture, level(levels));
        Some(self.masked_by(id, picture))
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
fn level(parameters: [(&str, Stream); 2]) -> Group {
    let parameters = parameters
        .into_iter()
        .map(|(parameter, value)| Property::new(format!("{LEVELS}-{parameter}"), value).into());
    Group::new(LEVELS, parameters.collect())
}

/// The effect that makes `low` black and `high` white.
pub(super) fn levels([low, high]: [Stream; 2]) -> Group {
    level([("0004", low), ("0005", high)])
}

/// Puts `effect` after those the first layer of `picture` has.
pub(super) fn affect(picture: &mut Picture, effect: Group) {
    if let Some(layer) = picture.layers.first_mut() {
        group_of(layer, groups::EFFECTS)
            .children
            .push(effect.into());
    }
}

/// Whether an effect blurs `layer`: a mask put on it now would cut what is
/// blurred, not the blur.
pub(super) fn is_blurred(layer: &Layer) -> bool {
    layer.properties.children.iter().any(|child| {
        matches!(child, Child::Group(group) if group.match_name == groups::EFFECTS
        && group.children.iter().any(
            |effect| matches!(effect, Child::Group(effect) if effect.match_name == BLUR),
        ))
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
/// The least gain that is divided by.
const SMALLEST: f64 = 1e-3;

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/effect.rs"]
mod tests;
