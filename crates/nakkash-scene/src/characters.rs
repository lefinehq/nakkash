//! Characters a text animator changes: which character each glyph shows
//! under the animators' `char-value` and `char-offset`, and where its glyph
//! sits in the room the laid-out one took.
//!
//! A part's characters keep their places in the layout. Each animator that
//! changes them, in order, takes the character so far: `char-value` moves
//! it towards a code point by how much the part is chosen, as a colour
//! blends, so a negative choice leaves it as it is, and
//! `char-offset` moves it along by a number of code points, scaled by the
//! choice and rounded, wrapping within its group under `case-and-digits`
//! ([`GROUPS`]). The glyph the run's font draws for the result then sits
//! at the start, the middle or the end of the old glyph's advance, or takes
//! its own advance and moves the rest of its line along (`char-align`).

use std::ops::RangeInclusive;

use nakkash_format::item::props;

use crate::state::ItemState;

/// The groups `case-and-digits` keeps a character in: an offset that runs
/// past a group's end comes round to its start. A character in no group,
/// such as a space, does not move.
pub const GROUPS: [RangeInclusive<u32>; 11] = [
    // Capitals, small letters and digits.
    0x41..=0x5A,
    0x61..=0x7A,
    0x30..=0x39,
    // The runs of ASCII symbols between them.
    0x21..=0x2F,
    0x3A..=0x40,
    0x5B..=0x60,
    0x7B..=0x7E,
    // Hebrew letters, hiragana, katakana and Hangul syllables.
    0x05D0..=0x05EA,
    0x3041..=0x3096,
    0x30A1..=0x30FA,
    0xAC00..=0xD7A3,
];

/// Moves a code point by a whole number of code points: `None` where the
/// result is no character.
type Step = fn(u32, i64) -> Option<u32>;

/// How each `char-range` moves a code point ([`Step`]).
const RANGES: [(&str, Step); 2] = [("case-and-digits", within_group), ("unicode", anywhere)];

/// How far into the room the old glyph took a changed glyph sits, by
/// `char-align`, as a fraction of the room it leaves; `None` gives it a
/// room of its own advance instead.
pub const ALIGNS: [(&str, Option<f64>); 4] = [
    ("left", Some(0.0)),
    ("center", Some(0.5)),
    ("right", Some(1.0)),
    ("kerning", None),
];

/// The character a glyph shows so far, as the animators before have
/// changed it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Changed {
    /// The code point it shows, or `None` for one that is no character.
    pub code: Option<u32>,
    /// The `char-align` of the last animator that changed it.
    pub align: &'static str,
}

/// The character `source` shows after the animator `item`, which chooses it
/// by `amount`, has changed what `so_far` holds: its value, then its
/// offset, each only where the animator sets or animates it (`value`,
/// `offset`). `None` when the animator changes neither.
pub(crate) fn change(
    item: &ItemState,
    (value, offset): (bool, bool),
    amount: f64,
    so_far: Option<Changed>,
    source: char,
) -> Option<Changed> {
    if !(value || offset) {
        return so_far;
    }
    let mut code = so_far.map_or(Some(u32::from(source)), |c| c.code);
    if value {
        code = code.and_then(|from| {
            let to = item.number(props::ANIMATOR_CHAR_VALUE);
            towards(from, to, amount.clamp(0.0, 1.0))
        });
    }
    if offset {
        let by = rounded(item.number(props::ANIMATOR_CHAR_OFFSET) * amount);
        let range = item.setting("char-range");
        let (_, step) = RANGES
            .iter()
            .find(|(name, _)| *name == range)
            .expect("every character range moves code points");
        code = code.and_then(|from| step(from, by));
    }
    Some(Changed {
        code,
        align: item.setting("char-align"),
    })
}

/// The code point `amount` of the way from `from` to `to`, rounded.
fn towards(from: u32, to: f64, amount: f64) -> Option<u32> {
    let from_f = f64::from(from);
    let code = rounded(from_f + (to - from_f) * amount);
    u32::try_from(code).ok()
}

/// `x` rounded half away from zero, as a whole number of code points.
fn rounded(x: f64) -> i64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "offsets stay far inside i64"
    )]
    let r = x.round() as i64;
    r
}

/// `code` moved by `by` within its [`GROUPS`] entry, round from end to
/// start; unmoved outside every group.
fn within_group(code: u32, by: i64) -> Option<u32> {
    let Some(group) = GROUPS.iter().find(|g| g.contains(&code)) else {
        return Some(code);
    };
    let len = i64::from(group.end() - group.start() + 1);
    let at = i64::from(code - group.start());
    u32::try_from(at + by.rem_euclid(len)).ok().map(|at| {
        // `at + by mod len` is below `2 len`, so one wrap brings it home.
        let len = u32::try_from(len).expect("a group fits a u32");
        group.start() + at % len
    })
}

/// `code` moved by `by`, anywhere: `None` below 0 or past the last code point.
fn anywhere(code: u32, by: i64) -> Option<u32> {
    u32::try_from(i64::from(code) + by)
        .ok()
        .filter(|&c| c <= u32::from(char::MAX))
}

/// The fraction of the room `align` places a changed glyph at, or `None`
/// for a room of its own ([`ALIGNS`]).
pub(crate) fn room(align: &str) -> Option<f64> {
    ALIGNS
        .iter()
        .find(|(name, _)| *name == align)
        .expect("every character alignment has its room")
        .1
}

#[cfg(test)]
#[path = "../tests/unit/characters.rs"]
mod tests;
