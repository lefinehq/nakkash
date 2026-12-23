//! What is done to a whole picture's colours.

use super::{Lowering, Picture, group_of};
use crate::layered::groups;
use crate::model::{Group, Property};
use crate::nodes::channel::{Channel, Kind};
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

impl Lowering<'_> {
    /// The picture of `id` with its colours times the input `names[0]` plus
    /// `names[1]`.
    pub(super) fn levelled(&mut self, id: Id, names: [&str; 2]) -> Option<Picture> {
        let picture = self.passed(id)?;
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
        let effect = Group::new(
            LEVELS,
            levels
                .into_iter()
                .map(|(parameter, value)| {
                    Property::new(format!("{LEVELS}-{parameter}"), value).into()
                })
                .collect(),
        );
        affect(&mut picture, effect);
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

/// Puts `effect` after those the first layer of `picture` has.
pub(super) fn affect(picture: &mut Picture, effect: Group) {
    if let Some(layer) = picture.layers.first_mut() {
        group_of(layer, groups::EFFECTS)
            .children
            .push(effect.into());
    }
}

/// The match name of the effect that sets black and white.
const LEVELS: &str = "ADBE Pro Levels2";
/// The least gain that is divided by.
const SMALLEST: f64 = 1e-3;

#[cfg(test)]
#[path = "../../../tests/unit/nodes/layers/effect.rs"]
mod tests;
