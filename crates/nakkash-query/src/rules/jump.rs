//! `jump`: in the middle of a move, one step many times longer than the
//! ones before and after it, as two keys that do not meet leave ([D535]).
//! `judder` passes it, since one fast step is over before the eye follows
//! it; this one is seen as a hitch.
//!
//! [D535]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D535-a-hitch-in-a-move-is-measured.md

use super::{Craft, Finding, Measured, Reads, Sample, judder_limit, px};
use crate::report::{Code, Measure, Severity, Unit};
use nakkash_format::{Address, Layer};
use nakkash_scene::{CompGraph, Node, SceneGraph};

/// The most a step may be longer than both its neighbours, in times.
const MOST: f64 = 6.0;

/// The least both neighbours move, in px of a canvas whose short side is
/// 1080 px: a layer at rest on one side arrives, leaves or is held, and does not hitch.
const MOVING: f64 = 0.1;

/// A step should not be many times longer than the two around it.
pub(super) const JUMP: Craft = Craft {
    code: Code::Jump,
    severity: Severity::Warning,
    reads: Reads::Trio { length, judge },
    lasting: 0.0,
    // One decimal, rounded towards the limit it is above.
    measure: |f| Measure::Above {
        value: (f.value * 10.0).floor() / 10.0,
        limit: f.limit,
        unit: Unit::Times,
    },
    fix,
};

/// How far it moves on its own: what moves it is measured on its own layer.
fn length(before: &Sample, now: &Sample) -> f64 {
    match now.moves_from(before) {
        true => now.moved_from(before),
        false => 0.0,
    }
}

fn judge([before, step, after]: [f64; 3], graph: &SceneGraph) -> Measured {
    if before.min(after) < MOVING * px(graph) {
        return Measured::Skipped;
    }
    let value = step / before.max(after);
    match step > judder_limit(graph) && value >= MOST + 0.1 {
        true => Measured::Found(Finding { value, limit: MOST }),
        false => Measured::Passed,
    }
}

/// Which of the keys around it is wrong is its maker's to say.
fn fix(_: &Address, _: Option<&Layer>, _: &Node, _: &CompGraph) -> Option<String> {
    None
}

#[cfg(test)]
#[path = "../../tests/unit/rules/jump.rs"]
mod tests;
