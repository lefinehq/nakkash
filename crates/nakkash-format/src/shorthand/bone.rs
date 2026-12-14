//! The `bone` shorthand, `"180 limit -10 150"`: a bone's length, and the
//! turns an `ik` may give it ([D127]).
//!
//! [D127]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md

use std::str::FromStr;

use crate::grammar::{Parsed, blank0, blank1, number, parse_whole};
use crate::{Diagnostic, Kind, Result, fmt_num};
use winnow::combinator::{delimited, opt, preceded, separated_pair};
use winnow::prelude::*;

use crate::doc::Form;

pub(crate) const EXPECTED: &str =
    "`<length> [limit <min> <max>]` in px and degrees, e.g. `180` or `180 limit -10 150`";

/// The word that starts a bone's limit.
pub const LIMIT: &str = "limit";

/// A bone: an invisible layer that runs from its anchor along its own X
/// axis for `length` px. Other layers move with it as with a pivot; an `ik`
/// on it, or on a bone it carries, turns it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bone {
    /// How far its tip is from its anchor, in its own px; above zero.
    pub length: f64,
    /// The turns an `ik` may give it, if it is bounded.
    pub limit: Option<Limit>,
}

/// The `rotate` an `ik` may give a bone, in degrees, from `min` to `max`.
/// It bounds what the solver gives the bone, not what a scene keys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limit {
    /// The least turn, in degrees.
    pub min: f64,
    /// The greatest turn, in degrees; at least `min`, and less than a
    /// whole turn past it.
    pub max: f64,
}

impl Limit {
    /// `turn`, or the same direction a whole number of turns away, in the
    /// whole turn centred on the limit, then held inside it.
    pub fn clamp(self, turn: f64) -> f64 {
        let centre = f64::midpoint(self.min, self.max);
        let near = centre + (turn - centre + 180.0).rem_euclid(360.0) - 180.0;
        near.clamp(self.min, self.max)
    }

    /// Whether `turn` is inside the limit as written, without turning it
    /// round.
    pub fn holds(self, turn: f64) -> bool {
        (self.min..=self.max).contains(&turn)
    }
}

impl FromStr for Bone {
    type Err = Diagnostic;

    /// Parses `<length> [limit <min> <max>]`.
    fn from_str(text: &str) -> Result<Bone> {
        let (length, limit) = parse_whole(text, bone, "bone", EXPECTED)?;
        if length <= 0.0 {
            return Err(Diagnostic::new(
                Kind::OutOfRange,
                format!(
                    "a bone is `{}` px long, and must be longer than 0",
                    fmt_num(length)
                ),
            )
            .expected(EXPECTED));
        }
        let limit = match limit {
            None => None,
            Some((min, max)) if min > max => {
                return Err(Diagnostic::new(
                    Kind::OutOfRange,
                    format!(
                        "the limit's least turn `{}` is above its greatest `{}`",
                        fmt_num(min),
                        fmt_num(max)
                    ),
                )
                .expected("`limit <min> <max>` with min at most max, e.g. `limit -10 150`"));
            }
            Some((min, max)) if max - min >= 360.0 => {
                return Err(Diagnostic::new(
                    Kind::OutOfRange,
                    format!(
                        "the limit `{}` to `{}` spans a whole turn or more, which bounds nothing",
                        fmt_num(min),
                        fmt_num(max)
                    ),
                )
                .expected("less than 360 degrees between min and max, or no `limit`"));
            }
            Some((min, max)) => Some(Limit { min, max }),
        };
        Ok(Bone { length, limit })
    }
}

impl Form for Bone {
    const FORM: &str = EXPECTED;
}

fn bone(input: &mut &str) -> Parsed<(f64, Option<(f64, f64)>)> {
    delimited(
        blank0,
        (
            number,
            opt(preceded(
                (blank1, LIMIT, blank1),
                separated_pair(number, blank1, number),
            )),
        ),
        blank0,
    )
    .parse_next(input)
}

#[cfg(test)]
#[path = "../../tests/unit/shorthand/bone.rs"]
mod tests;
