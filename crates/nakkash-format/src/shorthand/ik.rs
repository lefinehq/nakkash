//! The `ik` shorthand, `"hand-goal ccw pole elbow-goal stretch"`: a
//! two-bone chain that reaches for a layer ([D127]).
//!
//! [D127]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D127-bones-and-two-bone-ik-are-solved-before-layers-are-placed.md

use std::str::FromStr;

use crate::grammar::{Parsed, blank0, blank1, parse_whole, word};
use crate::{Diagnostic, Result};
use winnow::combinator::{delimited, opt, preceded};
use winnow::prelude::*;

use crate::doc::Form;

pub(crate) const EXPECTED: &str = "`<target layer> [cw|ccw] [pole <layer>] [stretch]`, e.g. `hand-goal ccw` or `foot-goal pole knee-goal stretch`";

/// The word before the layer whose side the joint bends to.
pub const POLE: &str = "pole";

/// The word that lets a chain stretch to a target past its reach.
pub const STRETCH: &str = "stretch";

/// Which way the joint between a chain's two bones bends: the way the
/// lower bone turns from the upper, in the upper bone's parent's space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Bend {
    /// The lower bone turns clockwise from the upper.
    #[default]
    Clockwise,
    /// The lower bone turns anticlockwise from the upper.
    Anticlockwise,
}

/// Every bend by the name scene files write.
pub const BENDS: [(&str, Bend); 2] = [("cw", Bend::Clockwise), ("ccw", Bend::Anticlockwise)];

impl Bend {
    /// The name scene files write.
    pub fn name(self) -> &'static str {
        BENDS
            .iter()
            .find(|(_, bend)| *bend == self)
            .map_or("cw", |(name, _)| name)
    }

    /// The sign of the lower bone's turn from the upper: 1 clockwise, -1
    /// anticlockwise.
    pub fn sign(self) -> f64 {
        match self {
            Bend::Clockwise => 1.0,
            Bend::Anticlockwise => -1.0,
        }
    }
}

/// A two-bone chain's reach, written on its lower bone, whose parent is the
/// upper bone: the two turn so that the lower bone's tip lands on the
/// target layer's anchor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ik {
    /// The layer of the same list whose anchor the chain reaches for.
    pub target: String,
    /// Which way the joint bends when no pole decides it; `cw` when not
    /// written.
    pub bend: Bend,
    /// The layer of the same list whose anchor the joint bends towards, if
    /// any.
    pub pole: Option<String>,
    /// Past its reach, the chain stretches along its length to the target
    /// rather than pointing at it.
    pub stretch: bool,
}

impl FromStr for Ik {
    type Err = Diagnostic;

    /// Parses `<target> [cw|ccw] [pole <layer>] [stretch]`.
    fn from_str(text: &str) -> Result<Ik> {
        let (target, bend, pole, stretch) = parse_whole(text, ik, "ik", EXPECTED)?;
        Ok(Ik {
            target: target.to_owned(),
            bend: bend.unwrap_or_default(),
            pole: pole.map(str::to_owned),
            stretch: stretch.is_some(),
        })
    }
}

impl Form for Ik {
    const FORM: &str = EXPECTED;
}

type Words<'s> = (&'s str, Option<Bend>, Option<&'s str>, Option<&'s str>);

fn ik<'s>(input: &mut &'s str) -> Parsed<Words<'s>> {
    delimited(
        blank0,
        (
            word,
            opt(preceded(blank1, bend)),
            opt(preceded((blank1, POLE, blank1), word)),
            opt(preceded(blank1, STRETCH)),
        ),
        blank0,
    )
    .parse_next(input)
}

fn bend(input: &mut &str) -> Parsed<Bend> {
    word.verify_map(|name: &str| {
        BENDS
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, bend)| *bend)
    })
    .parse_next(input)
}

#[cfg(test)]
#[path = "../../tests/unit/shorthand/ik.rs"]
mod tests;
