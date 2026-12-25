//! The levels the editing tool draws by itself, as the levels of the
//! layered model that change a colour the same way ([D386]).
//!
//! [D386]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D386-effects-within-masks-levels-and-curves-of-an-editing-project.md

use super::Lowering;
use super::stream::{self, Clock};
use crate::model::{Child, Group, Property};
use crate::prproj::model::{Component, Param, Stream as Shown, Value as Stored};

/// Levels of all channels and of each: black and white in, black and white
/// out, gamma, for all, red, green and blue in turn.
pub(super) const LEVELS: &str = "ADBE Levels";

/// The effect [`LEVELS`] becomes, and the first of its parameters for all
/// channels, red, green and blue.
const CHANNELS: &str = "ADBE Pro Levels2";
const FIRST: [u32; 4] = [4, 11, 18, 25];

/// One of the five controls of a channel.
struct Level {
    /// How far after the channel's first it is in [`CHANNELS`].
    place: u32,
    /// What it changes nothing at, and the scale it is on.
    rest: f64,
    scale: f64,
}

/// The controls in the order [`LEVELS`] keeps them.
const CONTROLS: [Level; 5] = [
    level(0, 0.0, 255.0),
    level(1, 255.0, 255.0),
    level(3, 0.0, 255.0),
    level(4, 255.0, 255.0),
    level(2, 100.0, 100.0),
];

const fn level(place: u32, rest: f64, scale: f64) -> Level {
    Level { place, rest, scale }
}

impl Lowering<'_> {
    /// `component`, a [`LEVELS`], as levels of 0 to 1. What rests is left
    /// out.
    pub(super) fn levels(&mut self, component: &Component, clock: Clock, at: &str) -> Group {
        let mut children = Vec::new();
        let mut channels = [false; FIRST.len()];
        let moves = |param: &Param, rest: f64| param.value != Shown::Still(Stored::Number(rest));
        for (channel, first) in FIRST.into_iter().enumerate() {
            for (control, Level { place, rest, scale }) in (0_u32..).zip(&CONTROLS) {
                // They are numbered from 1.
                let id = 5 * channel as u32 + control + 1;
                let Some(param) = component.param(id).filter(|param| moves(param, *rest)) else {
                    continue;
                };
                let Some(value) = stream::numbers(&param.value, 1.0 / scale, clock) else {
                    self.note(
                        at,
                        format!("a level kept as something else, {id} (left out)"),
                    );
                    continue;
                };
                channels[channel] = true;
                let name = format!("{CHANNELS}-{:04}", first + place);
                children.push(Child::Property(Property::new(name, value)));
            }
        }
        if component.enabled && channels[0] && channels[1..].contains(&true) {
            self.note(
                at,
                "levels of all channels and of single ones at once, in an order the file does \
                 not state (the single ones first)",
            );
        }
        Group {
            name: component.name.clone(),
            enabled: component.enabled,
            ..Group::new(CHANNELS, children)
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/prproj/layers/colour.rs"]
mod tests;
