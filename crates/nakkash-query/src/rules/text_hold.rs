//! `text_hold`: a text layer stays readable for less time than reading it
//! takes, at the speed its script is read at (20 characters a second in
//! Latin letters, [`nakkash_text::reading_time`]) and never under 0.5 s,
//! after streaming subtitle guidelines, with a shorter floor for kinetic
//! type.

use super::{Craft, Finding, Reads, Sample, judder_limit};
use crate::report::{Code, Measure, Severity, Unit};
use nakkash_format::{Address, Layer};
use nakkash_scene::{CompGraph, Node, SceneGraph};

/// The shortest time any text should stay readable, in seconds: a short
/// word read at a glance. Subtitles keep 5/6 s; kinetic type holds a word
/// about 0.6 s.
const SHORTEST: f64 = 0.5;

/// At least this opaque, text counts as readable.
const READABLE_OPACITY: f64 = 0.9;

/// A text layer should stay readable long enough to read.
pub(super) const TEXT_HOLD: Craft = Craft {
    code: Code::TextHold,
    severity: Severity::Warning,
    reads: Reads::Stretch { holds, judge },
    lasting: 0.0,
    // Tenths of a second, rounded away from the limit so the gap shows.
    measure: |f| Measure::Below {
        value: (f.value * 10.0 + super::EPSILON).floor() / 10.0,
        limit: (f.limit * 10.0 - super::EPSILON).ceil() / 10.0,
        unit: Unit::Seconds,
    },
    fix,
};

/// Readable: a shown text, nearly opaque, not moving faster than the eye
/// follows.
pub(crate) fn holds(now: &Sample, before: Option<&Sample>, graph: &SceneGraph) -> bool {
    let still = before
        .filter(|b| b.shown)
        .is_none_or(|b| now.moved_from(b) <= judder_limit(graph));
    may_hold(now) && still
}

/// The part of [`holds`] its own frame decides: a shown text, nearly
/// opaque. Whether it holds then depends on the frame before.
pub(crate) fn may_hold(now: &Sample) -> bool {
    now.reading.is_some() && now.shown && now.opacity >= READABLE_OPACITY
}

/// Too short for its words.
fn judge(frames: u32, first: &Sample, graph: &SceneGraph) -> Option<Finding> {
    let limit = first.reading?.max(SHORTEST);
    let value = f64::from(frames) / graph.root.fps;
    (value < limit - super::EPSILON).then_some(Finding { value, limit })
}

/// Which span would hold it long enough depends on what follows it, so no
/// single edit is offered.
fn fix(_: &Address, _: Option<&Layer>, _: &Node, _: &CompGraph) -> Option<String> {
    None
}

#[cfg(test)]
#[path = "../../tests/unit/rules/text_hold.rs"]
mod tests;
