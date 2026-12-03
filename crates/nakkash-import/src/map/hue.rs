//! The data a Hue/Saturation effect keeps for what it draws, in its
//! `Channel Range` parameter (`ADBE HUE SATURATION-0003`): 45 big-endian
//! `i32`s, 180 bytes.
//!
//! - the master hue in degrees, whole turns included (739 is two turns and
//!   19°), then the master saturation and lightness, -100 to 100;
//! - then the six colour ranges, reds, yellows, greens, cyans, blues and
//!   magentas, seven numbers each: the four hues in degrees that bound the
//!   range and its falloff (reds are 315, 345, 15 and 45), then the range's
//!   own hue, saturation and lightness.
//!
//! The `Master Hue`, `Master Saturation` and `Master Lightness` sliders
//! beside it only show the channel the panel's `Channel Control` picks, and
//! the projects After Effects saves leave them out: keying `Master Hue`
//! keys this data. The data is what the effect draws with, so it is what
//! the scene's `hue`, `saturation` and `lightness` come from.

use super::keys::Convert;
use super::rows::{Missing, Row, To, row};
use crate::model::Value;

/// The numbers the data holds.
const NUMBERS: usize = 3 + RANGES * RANGE;
/// The colour ranges after the master.
const RANGES: usize = 6;
/// The numbers of one colour range: four bounds, then hue, saturation and
/// lightness.
const RANGE: usize = 7;

/// The rows the master's three numbers are written through, in the data's
/// order: the hue in degrees, saturation and lightness in percent. They
/// carry the match names of the sliders that show them.
pub(super) const MASTER: [Row; 3] = [
    row(
        "ADBE HUE SATURATION-0004",
        To::Prop("hue"),
        Convert::Number,
        Missing::Absent,
    ),
    row(
        "ADBE HUE SATURATION-0005",
        To::Prop("saturation"),
        Convert::Percent,
        Missing::Absent,
    ),
    row(
        "ADBE HUE SATURATION-0006",
        To::Prop("lightness"),
        Convert::Percent,
        Missing::Absent,
    ),
];

/// What one `Channel Range` value holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Channels {
    /// The master hue in degrees, saturation and lightness in percent.
    pub master: [f64; 3],
    /// Whether any colour range turns its hue or moves its saturation or
    /// lightness, which only that range's colours take.
    pub ranges_change: bool,
}

/// What `data` holds, or `None` for data laid out otherwise: of another
/// length, or with a colour range bounded outside -360° to 720°.
pub(super) fn read(data: &[u8]) -> Option<Channels> {
    if data.len() != NUMBERS * 4 {
        return None;
    }
    let numbers: Vec<i32> = data
        .chunks_exact(4)
        .map(|b| i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    let ranges = numbers[3..].chunks_exact(RANGE);
    let bounded = ranges
        .clone()
        .all(|range| range[..4].iter().all(|hue| (-360..=720).contains(hue)));
    if !bounded {
        return None;
    }
    Some(Channels {
        master: [numbers[0], numbers[1], numbers[2]].map(f64::from),
        ranges_change: ranges.into_iter().any(|range| range[4..] != [0, 0, 0]),
    })
}

/// [`read`] of a value that holds data; `None` for any other value.
pub(super) fn read_value(value: &Value) -> Option<Channels> {
    match value {
        Value::Data(data) => read(data),
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/map/hue.rs"]
pub(super) mod tests;
