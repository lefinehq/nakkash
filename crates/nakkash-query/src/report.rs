//! The result of `check`, printed compactly because an agent reads it instead of frames.

use nakkash_format::{Address, fmt_num};
use rustc_hash::FxHashMap;
use std::fmt;

/// How serious a violation is, printed as its first letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
pub enum Severity {
    /// Something is broken and should be fixed. Makes the CLI exit with 1.
    #[strum(serialize = "E")]
    Error,
    /// Something is probably unintended but the scene still works.
    #[strum(serialize = "W")]
    Warning,
    /// A number a scene was measured at, told without a verdict: nothing
    /// is broken, and whether it suits the scene is its maker's to say
    /// ([`Report::told`]).
    #[strum(serialize = "M")]
    Measured,
}

/// The identity of a rule, printed as its short name, such as `offscreen`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    strum::Display,
    strum::EnumString,
    strum::EnumIter,
    strum::VariantNames,
)]
#[strum(serialize_all = "snake_case")]
pub enum Code {
    /// A visible node leaves the canvas.
    Offscreen,
    /// A visible node leaves the title-safe area.
    Unsafe,
    /// A layer moves farther in one frame than the eye follows smoothly.
    Judder,
    /// One step of a move is many times longer than those around it
    /// ([D535]).
    ///
    /// [D535]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D535-a-hitch-in-a-move-is-measured.md
    Jump,
    /// A text layer is readable for less time than it takes to read.
    TextHold,
    /// A move runs at one speed from start to end instead of easing.
    Easing,
    /// More layers move on their own at once than the eye can follow.
    Crowd,
    /// A text layer's glyphs stand out too little from what is drawn
    /// behind them.
    Contrast,
    /// A quarter or more of the frame flashes more often than is safe.
    Flash,
    /// Two readable text layers' glyphs run into each other.
    Overlap,
    /// A video layer shows at a time its clip has no frame for, so it draws
    /// nothing there ([D428]).
    ///
    /// [D428]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D428-a-video-layer-with-nothing-to-draw-is-reported.md
    NoFrame,
    /// A layer that draws and that no frame shows ([D531]).
    ///
    /// [D531]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D531-a-layer-no-frame-shows-is-reported.md
    Unseen,
    /// A picture or a clip is drawn far above its own size, so it is soft
    /// ([D429]).
    ///
    /// [D429]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D429-a-picture-drawn-far-above-its-own-size-is-reported.md
    Upscale,
    /// A sound is still going where what plays it ends ([D534]).
    ///
    /// [D534]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D534-check-hears-the-sound.md
    SoundCut,
    /// The mix goes so far above full scale that it is distorted ([D534]).
    ///
    /// [D534]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D534-check-hears-the-sound.md
    Overload,
    /// An audio layer's file does not read, so it plays nothing ([D534]).
    ///
    /// [D534]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D534-check-hears-the-sound.md
    NoSound,
    /// The picture does not change at all for too long ([D432]).
    ///
    /// [D432]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D432-a-picture-that-stands-still-and-text-too-small-are.md
    Still,
    /// Every text on screen is too small to read on a phone ([D432]).
    ///
    /// [D432]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D432-a-picture-that-stands-still-and-text-too-small-are.md
    SmallText,
    /// A corner pin's corners make no quad its layer's box can be laid
    /// onto, so the layer draws nothing ([D89]).
    ///
    /// [D89]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D089-a-corner-pin-lays-its-layer-plane-through-a-homography.md
    Pin,
}

impl Code {
    /// Whether what this rule finds is broken in any scene, whatever its
    /// maker meant: a layer that draws or plays nothing where it should or
    /// that no frame shows, a sound cut short or distorted, or flashing that
    /// is not safe to watch. Every other rule measures a choice, such as
    /// where a layer stands or how fast it moves.
    pub fn broken(self) -> bool {
        matches!(
            self,
            Code::Pin
                | Code::NoFrame
                | Code::Unseen
                | Code::Flash
                | Code::SoundCut
                | Code::Overload
                | Code::NoSound
        )
    }
}

/// What a finding measured, as the report prints it after the frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Measure {
    /// How far a node leaves an area, in whole px: `+12px`.
    Overshoot(f64),
    /// A value above the most a rule allows: `24px/f >11`.
    Above {
        /// The worst value measured.
        value: f64,
        /// The most the rule allows.
        limit: f64,
        /// What both are counted in.
        unit: Unit,
    },
    /// Why a corner pin's corners make no quad, at the run's first frame:
    /// `crossed: top-right–bottom-right meets bottom-left–top-left`.
    Pin(nakkash_scene::pin::Fault),
    /// Why no frame shows a layer: `opacity 0 at every frame`.
    Unseen(Unseen),
    /// Why an audio layer plays nothing: `its file cannot be read`.
    NoSound(NoSound),
    /// A value below the least a rule allows: `0.4s <1.3`.
    Below {
        /// The worst value measured.
        value: f64,
        /// The least the rule allows.
        limit: f64,
        /// What both are counted in.
        unit: Unit,
    },
}

/// Why no frame shows a layer, its times in frames of its composition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Unseen {
    /// Its span starts once its composition has ended.
    After {
        /// The frame its span starts at.
        starts: f64,
        /// The frame its composition ends at.
        end: f64,
    },
    /// Its span ends before its composition starts.
    Before {
        /// The frame its span ends at.
        ends: f64,
    },
    /// Its opacity is 0 whenever it would show.
    Clear,
    /// It lies wholly off the canvas whenever it would show.
    Off,
    /// The picture is the same without it, whenever it would show.
    Covered,
}

impl fmt::Display for Unseen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Unseen::After { starts, end } => write!(
                f,
                "starts at {}f, the end is at {}f",
                fmt_num(starts),
                fmt_num(end)
            ),
            Unseen::Before { ends } => write!(f, "ends at {}f, before the start", fmt_num(ends)),
            Unseen::Clear => f.write_str("opacity 0 at every frame"),
            Unseen::Off => f.write_str("off the canvas at every frame"),
            Unseen::Covered => f.write_str("the picture is the same without it"),
        }
    }
}

/// Why an audio layer plays nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
pub enum NoSound {
    /// Its file is not there or cannot be opened.
    #[strum(serialize = "its file cannot be read")]
    Missing,
    /// Its file is in no format there is a decoder for, or is damaged.
    #[strum(serialize = "its file is in no format nakkash decodes")]
    Unread,
}

/// The unit of a [`Measure`], printed right after its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
pub enum Unit {
    /// Pixels of the canvas per frame.
    #[strum(serialize = "px/f")]
    PxPerFrame,
    /// Pixels of the canvas.
    #[strum(serialize = "px")]
    Px,
    /// Seconds.
    #[strum(serialize = "s")]
    Seconds,
    /// A plain number: a ratio or a count.
    #[strum(serialize = "")]
    Number,
    /// A contrast ratio, against 1: `2.1:1`.
    #[strum(serialize = ":1")]
    Ratio,
    /// Times a size: `3x`.
    #[strum(serialize = "x")]
    Times,
    /// Times a second.
    #[strum(serialize = "/s")]
    PerSecond,
    /// A level, in dB of full scale.
    #[strum(serialize = "dB")]
    Decibels,
}

impl fmt::Display for Measure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Measure::Overshoot(px) => write!(f, "+{}px", fmt_num(px)),
            Measure::Above { value, limit, unit } => {
                write!(f, "{}{unit} >{}", fmt_num(value), fmt_num(limit))
            }
            Measure::Below { value, limit, unit } => {
                write!(f, "{}{unit} <{}", fmt_num(value), fmt_num(limit))
            }
            Measure::Pin(fault) => write!(f, "{fault}"),
            Measure::Unseen(why) => write!(f, "{why}"),
            Measure::NoSound(why) => write!(f, "{why}"),
        }
    }
}

/// One problem found on a node, merged over a run of consecutive frames.
#[derive(Debug, Clone, PartialEq)]
pub struct Violation {
    /// How serious the problem is.
    pub severity: Severity,
    /// The rule that found it.
    pub code: Code,
    /// The layer the problem is on, at any depth: `card/title`.
    pub address: Address,
    /// The first frame of the run.
    pub first_frame: u32,
    /// The last frame of the run, inclusive.
    pub last_frame: u32,
    /// The worst the run gets, against the rule's limit.
    pub measure: Measure,
    /// An edit that clears it, such as `card at="center 880"`.
    pub fix: Option<String>,
    /// The other layer, for a rule that measures two: the one `address` is
    /// drawn over.
    pub with: Option<Address>,
    /// Other layers that found the same: the same rule over the same
    /// frames, measured the same and drawn in the same box, such as the
    /// shading and shadow copies of a layer ([D132]). Their one finding is
    /// told once, on the first in scene order.
    ///
    /// [D132]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D132-check-measures-what-can-show-tells-copies-once-and-skips.md
    pub copies: Vec<Address>,
}

impl Violation {
    /// Whether what it found is broken in any scene ([`Code::broken`]). A
    /// layer see-through or off the canvas throughout is not: a maker sets
    /// it so, as for a layer of controls or a spare one parked aside. Nor is
    /// what the rule itself only measured.
    pub fn broken(&self) -> bool {
        self.code.broken()
            && self.severity != Severity::Measured
            && !matches!(self.measure, Measure::Unseen(Unseen::Clear | Unseen::Off))
    }
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} {} {}-{}f {}",
            self.severity, self.code, self.address, self.first_frame, self.last_frame, self.measure
        )?;
        if let Some(with) = &self.with {
            write!(f, " over {with}")?;
        }
        if !self.copies.is_empty() {
            let copies: Vec<String> = self.copies.iter().map(ToString::to_string).collect();
            write!(f, " (the same on {})", copies.join(", "))?;
        }
        if let Some(fix) = &self.fix {
            // An edit that brings a measured number within its reference
            // mends nothing, so it is not called a fix.
            let name = match self.severity {
                Severity::Measured => "edit",
                Severity::Error | Severity::Warning => "fix",
            };
            write!(f, "; {name}: {fix}")?;
        }
        Ok(())
    }
}

/// Everything `check` found in a scene.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// The problems, in scene order.
    pub violations: Vec<Violation>,
    /// How many (rule, node) pairs ran and found nothing.
    pub passed: usize,
}

impl Measure {
    /// Whether this is no worse than `other`, a measure of the same rule:
    /// no farther out, no higher above its limit or no lower below it.
    fn no_worse_than(self, other: Measure) -> bool {
        match (self, other) {
            (Measure::Overshoot(now), Measure::Overshoot(then)) => now <= then,
            (Measure::Above { value: now, .. }, Measure::Above { value: then, .. }) => now <= then,
            (Measure::Below { value: now, .. }, Measure::Below { value: then, .. }) => now >= then,
            // A pin that made no quad then is as bad as one that makes none now.
            (Measure::Pin(_), Measure::Pin(_)) => true,
            // Nor is a layer less unseen for one reason than for another.
            (Measure::Unseen(_), Measure::Unseen(_)) => true,
            (Measure::NoSound(_), Measure::NoSound(_)) => true,
            _ => false,
        }
    }
}

/// The worst measures of one kind of violation in a base report, one per
/// form of [`Measure`]: what [`Report::since`] compares a violation with.
#[derive(Default)]
struct Worst {
    /// The farthest overshoot.
    overshoot: Option<f64>,
    /// The highest value above a limit.
    above: Option<f64>,
    /// The lowest value below a limit.
    below: Option<f64>,
    /// A corner pin that made no quad, if one did.
    pin: Option<nakkash_scene::pin::Fault>,
    /// Why no frame showed the layer, if none did.
    unseen: Option<Unseen>,
    /// Why the layer played nothing, if it did not.
    no_sound: Option<NoSound>,
}

impl Worst {
    /// Counts `measure` in. A value that is not a number is kept only while
    /// nothing else is: no measure is ever no worse than it, as no
    /// comparison with it holds, while any other value it sits beside
    /// decides alone.
    fn add(&mut self, measure: Measure) {
        let keep = |slot: &mut Option<f64>, value: f64, worse: fn(f64, f64) -> bool| {
            *slot = Some(match *slot {
                None => value,
                Some(then) if then.is_nan() || worse(value, then) => value,
                Some(then) => then,
            });
        };
        match measure {
            Measure::Overshoot(v) => keep(&mut self.overshoot, v, |a, b| a > b),
            Measure::Above { value, .. } => keep(&mut self.above, value, |a, b| a > b),
            Measure::Below { value, .. } => keep(&mut self.below, value, |a, b| a < b),
            Measure::Pin(fault) => self.pin = self.pin.or(Some(fault)),
            Measure::Unseen(why) => self.unseen = self.unseen.or(Some(why)),
            Measure::NoSound(why) => self.no_sound = self.no_sound.or(Some(why)),
        }
    }

    /// Whether some measure counted in is as bad as `measure` or worse,
    /// as [`Measure::no_worse_than`] compares one with one.
    fn covers(&self, measure: Measure) -> bool {
        let base = match measure {
            Measure::Overshoot(_) => self.overshoot.map(Measure::Overshoot),
            Measure::Above { limit, unit, .. } => {
                self.above
                    .map(|value| Measure::Above { value, limit, unit })
            }
            Measure::Below { limit, unit, .. } => {
                self.below
                    .map(|value| Measure::Below { value, limit, unit })
            }
            Measure::Pin(_) => self.pin.map(Measure::Pin),
            Measure::Unseen(_) => self.unseen.map(Measure::Unseen),
            Measure::NoSound(_) => self.no_sound.map(Measure::NoSound),
        };
        base.is_some_and(|base| measure.no_worse_than(base))
    }
}

impl Report {
    /// Drops the violations `base`, the report of an earlier version of the
    /// scene, already has, and returns how many it dropped. A violation is
    /// known when `base` has one by the same rule on the same layer (and the
    /// same other layer, for a rule that measures two) that is
    /// measured as bad or worse, whatever its frames: an edit may move a
    /// problem in time without making it worse.
    ///
    /// It takes time in proportion to the two reports' lengths: `base` is
    /// read once into its [`Known`] index.
    pub fn since(&mut self, base: &Report) -> usize {
        let known = base.known();
        let before = self.violations.len();
        self.violations.retain(|v| !known.knows(v));
        before - self.violations.len()
    }

    /// Whether this report, an earlier version's, already has `v`: one by
    /// the same rule on the same layer (and the same other layer, for a
    /// rule that measures two) measured as bad or worse, whatever its
    /// frames. What [`Report::since`] leaves out. It reads the whole
    /// report; to ask about many violations, read it once with
    /// [`Report::known`].
    pub fn knows(&self, v: &Violation) -> bool {
        self.violations.iter().any(|b| {
            b.code == v.code
                && b.address == v.address
                && b.with == v.with
                && v.measure.no_worse_than(b.measure)
        })
    }

    /// This report read once into the worst measure of each rule, layer
    /// and other layer, which is all a violation is compared with: what
    /// [`Report::knows`] answers, in constant time a question.
    pub fn known(&self) -> Known<'_> {
        // Sized for every violation, so it is never hashed twice.
        let mut worst: FxHashMap<(Code, &Address, Option<&Address>), Worst> =
            FxHashMap::with_capacity_and_hasher(self.violations.len(), Default::default());
        for b in &self.violations {
            worst
                .entry((b.code, &b.address, b.with.as_ref()))
                .or_default()
                .add(b.measure);
        }
        Known { worst }
    }

    /// This report as a scene checked for itself is told: what is broken
    /// ([`Violation::broken`]) keeps its severity, and every other finding is
    /// [`Severity::Measured`]. A scene compared with the master or the
    /// template it was made from keeps the severities, since what it is
    /// compared with says what was meant.
    #[must_use]
    pub fn told(mut self) -> Report {
        for v in &mut self.violations {
            if !v.broken() {
                v.severity = Severity::Measured;
            }
        }
        self
    }

    /// How many findings each rule has, for the rules that have any.
    pub fn counts(&self) -> Vec<(Code, usize)> {
        <Code as strum::IntoEnumIterator>::iter()
            .map(|code| {
                let found = self.violations.iter().filter(|v| v.code == code);
                (code, found.count())
            })
            .filter(|&(_, n)| n > 0)
            .collect()
    }

    /// Whether any violation is an error (warnings do not count).
    pub fn has_errors(&self) -> bool {
        self.violations
            .iter()
            .any(|v| v.severity == Severity::Error)
    }

    /// Adds `other`'s violations after this report's, and its passes.
    pub fn join(&mut self, other: Report) {
        self.violations.extend(other.violations);
        self.passed += other.passed;
    }
}

/// A report's violations by rule, layer and other layer, each with its
/// worst measure: [`Report::known`].
pub struct Known<'a> {
    /// The worst measures of each rule, layer and other layer.
    worst: FxHashMap<(Code, &'a Address, Option<&'a Address>), Worst>,
}

impl Known<'_> {
    /// Whether the report has `v`, as [`Report::knows`] says.
    pub fn knows(&self, v: &Violation) -> bool {
        self.worst
            .get(&(v.code, &v.address, v.with.as_ref()))
            .is_some_and(|w| w.covers(v.measure))
    }
}

impl fmt::Display for Report {
    /// One line per violation, then `OK {passed}`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for v in &self.violations {
            writeln!(f, "{v}")?;
        }
        write!(f, "OK {}", self.passed)
    }
}

#[cfg(test)]
#[path = "../tests/unit/report.rs"]
mod tests;
