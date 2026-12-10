//! How a track goes on past its keys ([D149]): it holds its end values, or
//! plays its keys again, lap after lap, in a way one row of [`REPEATS`]
//! says. A lap is as long as the keys span, from the first key to the last.
//!
//! A row maps a share of the way through a lap, and which lap it is, to a
//! share of the way through the keys and how many times the keys' change
//! (last value less first) is added to the value there. Laps after the
//! keys count up from 1, laps before them down from -1, so one function
//! serves both sides.
//!
//! ```text
//! "rotate":{"keys":[[0,0],["4s",360]],"repeat":"continue"}
//! "y":"rest -> rest-12 -> rest @0-2s in-out-sine repeat ping-pong"
//! ```
//!
//! [D149]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D149-a-track-may-repeat-its-keys-lap-after-lap.md

use std::fmt;

use crate::{Diagnostic, Result};

/// One way a track goes on past its keys.
pub struct RepeatSpec {
    /// The name scenes write.
    pub name: &'static str,
    /// What it does.
    pub doc: &'static str,
    /// From a share of the way through lap `lap` (1, 2, … after the keys;
    /// -1, -2, … before them), the share of the way through the keys to
    /// read, and how many times the keys' change to add to the value read.
    pub lap: fn(share: f64, lap: i64) -> (f64, f64),
    /// Whether the value runs on from one lap into the next without a jump
    /// wherever the keys do: a moment of a shutter may then cross into the
    /// next lap. A row that starts its keys over jumps back unless its
    /// keys end where they start.
    pub joins: bool,
    /// Whether it adds the keys' change lap after lap, which needs a value
    /// that adds: a number or a point.
    pub adds: bool,
}

impl fmt::Debug for RepeatSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

impl PartialEq for RepeatSpec {
    fn eq(&self, other: &RepeatSpec) -> bool {
        self.name == other.name
    }
}

/// Every way a track goes on past its keys; the first, `hold`, is what a
/// track does unless it says otherwise.
pub static REPEATS: [RepeatSpec; 4] = [
    RepeatSpec {
        name: "hold",
        doc: "holds the end value: the last key's after the keys, the first key's before them",
        lap: |_, lap| (if lap > 0 { 1.0 } else { 0.0 }, 0.0),
        joins: true,
        adds: false,
    },
    RepeatSpec {
        name: "cycle",
        doc: "plays the keys again from the first, lap after lap",
        lap: |share, _| (share, 0.0),
        joins: false,
        adds: false,
    },
    RepeatSpec {
        name: "ping-pong",
        doc: "plays the keys backwards, then forwards again, lap after lap",
        lap: |share, lap| match lap.rem_euclid(2) {
            1 => (1.0 - share, 0.0),
            _ => (share, 0.0),
        },
        joins: true,
        adds: false,
    },
    RepeatSpec {
        name: "continue",
        doc: "plays the keys again from where the last lap ended, adding their change each lap, \
              so a turn or a move goes on",
        #[expect(clippy::cast_precision_loss, reason = "lap counts are small")]
        lap: |share, lap| (share, lap as f64),
        joins: true,
        adds: true,
    },
];

impl RepeatSpec {
    /// The row called `name`.
    ///
    /// # Errors
    /// An unknown-name diagnostic listing every row.
    pub fn named(name: &str) -> Result<&'static RepeatSpec> {
        REPEATS
            .iter()
            .find(|spec| spec.name == name)
            .ok_or_else(|| Diagnostic::unknown("repeat", name, REPEATS.iter().map(|s| s.name)))
    }

    /// `hold`, what a track does past its keys unless it says otherwise.
    pub fn hold() -> &'static RepeatSpec {
        &REPEATS[0]
    }
}

/// How a track goes on after its keys and before them, and for how many
/// laps; past them it holds where the last lap ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Repeat {
    /// After the last key.
    pub after: &'static RepeatSpec,
    /// Before the first key.
    pub before: &'static RepeatSpec,
    /// How many laps each way; every lap when `None`.
    pub count: Option<u32>,
}

impl Repeat {
    /// `after` past the last key for ever, holding before the first.
    pub fn after(after: &'static RepeatSpec) -> Repeat {
        Repeat {
            after,
            before: RepeatSpec::hold(),
            count: None,
        }
    }

    /// Where `frame` falls on a track whose keys run from `first` to
    /// `last` (`first < last`): `None` within the keys, else the frame of
    /// the keys to read, how many times the keys' change to add, and the
    /// lap (1, 2, … after; -1, -2, … before). A lap after the keys runs
    /// from just past its start to its end, so the end of each lap is its
    /// own; a lap before them from its start to just before its end.
    pub fn lap(&self, frame: f64, first: f64, last: f64) -> Option<Lap> {
        let period = last - first;
        let u = (frame - first) / period;
        let (lap, share) = if u > 1.0 {
            // The lap is the one `u` ends, so the end of lap k is `k + 1`.
            let lap = u.ceil() - 1.0;
            (lap, u - lap)
        } else if u < 0.0 {
            let lap = u.floor();
            (lap, u - lap)
        } else {
            return None;
        };
        #[expect(
            clippy::cast_possible_truncation,
            reason = "laps of any film fit in 64 bits"
        )]
        let lap = lap as i64;
        Some(self.at_lap(lap, share, first, last))
    }

    /// Lap `lap` (1, 2, … after the keys; -1, -2, … before them) at `share`
    /// of the way through it, on keys from `first` to `last`, as
    /// [`Repeat::lap`] gives it: a lap past `count` holds where the last
    /// counted lap ends.
    pub fn at_lap(&self, lap: i64, share: f64, first: f64, last: f64) -> Lap {
        let spec = match lap > 0 {
            true => self.after,
            false => self.before,
        };
        let (mut lap, mut share) = (lap, share);
        if let Some(count) = self.count.map(i64::from) {
            if lap > count {
                (lap, share) = (count, 1.0);
            } else if lap < -count {
                (lap, share) = (-count, 0.0);
            }
        }
        let (at, laps) = (spec.lap)(share, lap);
        Lap {
            frame: first + at * (last - first),
            laps,
            lap,
            joins: spec.joins,
        }
    }
}

/// Where a frame past a track's keys reads them ([`Repeat::lap`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lap {
    /// The frame of the keys to read.
    pub frame: f64,
    /// How many times the keys' change to add to the value read there.
    pub laps: f64,
    /// Which lap: 1, 2, … after the keys; -1, -2, … before them.
    pub lap: i64,
    /// Whether the value runs on into the next lap without a jump.
    pub joins: bool,
}

#[cfg(test)]
#[path = "../tests/unit/repeat.rs"]
mod tests;
