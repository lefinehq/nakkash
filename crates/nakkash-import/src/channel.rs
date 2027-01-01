//! One number over time, from a value or from keys joined by curves, and the
//! layered model's streams from several of them, for the formats that key
//! each number by itself. A segment between two keys is a cubic through their
//! handles, which is what the model's eases state, so keys carry over exactly
//! wherever the numbers of a value are keyed together; elsewhere the value is
//! keyed at every frame.

use nakkash_expr::fit::{Key as Fitted, fit};

use crate::model::{Ease, Interpolation, Keyframe, Stream, Value};
use crate::nodes::Key;

/// The most keys the repeats of a spline may make.
const MAX_REPEATED: usize = 100_000;
/// How long before a repeat starts over its last key is, in frames.
const SEAM: f64 = 1e-3;
/// How many parts a curve within a frame is cut into where it has to be.
const PARTS: f64 = 256.0;
/// The most frames fitted at once: the work grows with their square.
const STRETCH: usize = 1000;
/// Handles shorter than this share of their segment count as none.
const SHORTEST: f64 = 1e-6;

/// Where the composition's frames fall in the model's seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Clock {
    /// The frame at time 0.
    pub(crate) start: f64,
    /// Frames a second.
    pub(crate) rate: f64,
    /// The frame after the last.
    pub(crate) end: f64,
    /// How many times a frame what is computed is looked at: more than once
    /// where moments between two frames are shown ([D477]).
    ///
    /// [D477]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D477-what-is-computed-is-looked-at-between-frames.md
    pub(crate) looks: u8,
}

impl Clock {
    pub(crate) fn seconds(self, frame: f64) -> f64 {
        (frame - self.start) / self.rate
    }
}

/// How a segment moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Hold,
    Line,
    Curve,
}

/// A key of a [`Channel`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct Knot {
    frame: f64,
    value: f64,
    /// The handles, each a frame and a value, as offsets from the key.
    left: [f64; 2],
    right: [f64; 2],
    /// How the segment after it moves.
    leaves: Side,
}

/// One number over time.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Channel {
    /// The same at all times.
    Still(f64),
    /// Keys, in order.
    Keyed(Knots),
}

/// The keys of a channel; never none.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Knots(Vec<Knot>);

/// What the repeat flags of a spline ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Repeats {
    before: bool,
    after: bool,
    /// Each repeat goes on from where the last ended.
    onwards: bool,
}

/// Whether the handles between `key` and `next` lie on the line between
/// them, or are not stated.
///
/// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
fn straight_to(key: &Key, next: &Key) -> bool {
    /// How far off the line a handle may be, as a share of the way.
    const OFF: f64 = 1e-4;
    let [long, way] = [next.frame - key.frame, next.number - key.number];
    let on = |handle: Option<[f64; 2]>| {
        handle.is_none_or(|[frame, value]| {
            let at = key.number + way * (frame - key.frame) / long;
            (value - at).abs() <= OFF * way.abs().max(f64::MIN_POSITIVE)
        })
    };
    long <= 0.0 || (on(key.right) && on(next.left))
}

impl Channel {
    /// The channel `keys` make over the frames of `clock`, and what of
    /// their flags it does not follow. `None` without a key.
    pub(crate) fn of(keys: &[Key], clock: Clock) -> Option<(Channel, Vec<&str>)> {
        let mut knots: Vec<Knot> = Vec::with_capacity(keys.len());
        for (i, key) in keys.iter().enumerate() {
            let next = keys.get(i + 1);
            let handle = |handle: Option<[f64; 2]>| {
                handle.map(|[frame, value]| [frame - key.frame, value - key.number])
            };
            // Without a handle the segment starts out straight.
            let third = |other: &Key| {
                [
                    (other.frame - key.frame) / 3.0,
                    (other.number - key.number) / 3.0,
                ]
            };
            let left = handle(key.left)
                .or_else(|| Some(third(keys.get(i.checked_sub(1)?)?)))
                .unwrap_or_default();
            let right = handle(key.right)
                .or_else(|| Some(third(next?)))
                .unwrap_or_default();
            knots.push(Knot {
                frame: key.frame,
                value: key.number,
                left,
                right,
                leaves: match next {
                    Some(next) if next.steps_in => Side::Hold,
                    // A key marked straight whose handles are bent leaves by
                    // its handles ([D455]).
                    Some(next) if key.linear && straight_to(key, next) => Side::Line,
                    None if key.linear => Side::Line,
                    _ => Side::Curve,
                },
            });
        }
        let has = |flag: &str| keys.iter().any(|key| key.flags.iter().any(|f| f == flag));
        let repeats = Repeats {
            before: has("PreLoop"),
            after: has("Loop"),
            onwards: has("LoopRel"),
        };
        let mut passed: Vec<&str> = keys
            .iter()
            .flat_map(|key| &key.flags)
            .map(String::as_str)
            .filter(|flag| !["Loop", "PreLoop", "LoopRel"].contains(flag))
            .collect();
        passed.sort_unstable();
        passed.dedup();
        let knots = repeated(reached(knots), repeats, clock);
        let still = knots.iter().all(|knot| {
            Some(knot.value) == knots.first().map(|first| first.value)
                && (knot.left[1] == 0.0 && knot.right[1] == 0.0 || knots.len() == 1)
        });
        let first = knots.first()?.value;
        Some((
            match still {
                true => Channel::Still(first),
                false => Channel::Keyed(Knots(knots)),
            },
            passed,
        ))
    }

    /// The channel that has `values` at the frames from `start` on, in as
    /// few keys as come as close to them as `close`, a share of how far
    /// they go, or of 1 where they go less far; and how far it is from any
    /// of them at most.
    pub(crate) fn sampled(start: f64, values: &[f64], close: f64) -> (Channel, f64) {
        Channel::looked_at(start, 1, values, close)
    }

    /// As [`Channel::sampled`], with `looks` of the values to a frame.
    pub(crate) fn looked_at(start: f64, looks: u8, values: &[f64], close: f64) -> (Channel, f64) {
        let Some(first) = values.first().copied() else {
            return (Channel::Still(0.0), 0.0);
        };
        if values.iter().all(|value| *value == first) {
            return (Channel::Still(first), 0.0);
        }
        let (low, high) = values.iter().fold((first, first), |(low, high), value| {
            (low.min(*value), high.max(*value))
        });
        let close = close * (high - low).max(1.0);
        let frames: Vec<f64> = (0..values.len())
            .map(|i| start + i as f64 / f64::from(looks))
            .collect();
        let mut keys: Vec<Fitted> = Vec::new();
        let (mut error, mut shift) = (0.0_f64, 0.0_f64);
        // Each stretch starts at the frame the one before it ends at.
        for from in (0..values.len().saturating_sub(1)).step_by(STRETCH) {
            let to = (from + STRETCH).min(values.len() - 1);
            let part = fit(&frames[from..=to], &values[from..=to], close);
            error = error.max(part.max_error);
            let mut part = part.keys.into_iter();
            if let Some(end) = keys.last_mut()
                && let Some(first) = part.next()
            {
                // Both ends are near the value there, and now at it.
                let value = values[from];
                shift = shift.max((end.value - value).abs());
                shift = shift.max((first.value - value).abs());
                *end = Fitted {
                    value,
                    slope_in: end.slope_in,
                    ..first
                };
            }
            keys.extend(part);
        }
        if looks > 1 {
            bend(&mut keys, start, f64::from(looks), values);
        }
        let knots = (0..keys.len())
            .map(|i| {
                let (key, next) = (&keys[i], keys.get(i + 1));
                let third = |other: Option<f64>| other.map_or(0.0, |at| (at - key.time) / 3.0);
                let before = third(i.checked_sub(1).map(|i| keys[i].time));
                let after = third(next.map(|next| next.time));
                Knot {
                    frame: key.time,
                    value: key.value,
                    left: [before, key.slope_in * before],
                    right: [after, key.slope_out * after],
                    leaves: match key.hold {
                        true => Side::Hold,
                        false => Side::Curve,
                    },
                }
            })
            .collect();
        (Channel::Keyed(Knots(knots)), error + shift)
    }

    /// The channel that goes straight from each of `points`, a frame and
    /// its value there, to the next.
    pub(crate) fn through(points: &[(f64, f64)]) -> Channel {
        let still = |value: f64| points.iter().all(|(_, other)| *other == value);
        match points.first() {
            Some((_, value)) if !still(*value) => {}
            first => return Channel::Still(first.map_or(0.0, |(_, value)| *value)),
        }
        let knots = points.iter().map(|(frame, value)| Knot {
            frame: *frame,
            value: *value,
            left: [0.0; 2],
            right: [0.0; 2],
            leaves: Side::Line,
        });
        Channel::Keyed(Knots(knots.collect()))
    }

    /// The channel that is what `value` says at each frame of `clock`, in as
    /// few keys as come within `close` of it at each.
    pub(crate) fn each_frame(clock: Clock, close: f64, value: impl Fn(f64) -> f64) -> Channel {
        let values = Channel::values(clock, value);
        let (low, high) = values
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
                (low.min(*value), high.max(*value))
            });
        let close = close / (high - low).max(1.0);
        Channel::looked_at(clock.start, clock.looks, &values, close).0
    }

    /// What `value` says at each frame of `clock`.
    fn values(clock: Clock, value: impl Fn(f64) -> f64) -> Vec<f64> {
        let looks = f64::from(clock.looks);
        let count = ((clock.end - clock.start).max(0.0).ceil() * looks) as usize + 1;
        (0..count)
            .map(|i| value(clock.start + i as f64 / looks))
            .collect()
    }

    /// Its value at each frame of `clock` at the frame `time` has there, in
    /// as few keys as come within `close` of it as [`Channel::sampled`] has
    /// that.
    pub(crate) fn shown_at(&self, time: &Channel, clock: Clock, close: f64) -> Channel {
        if self.still().is_some() {
            return self.clone();
        }
        let values = Channel::values(clock, |frame| self.at(time.at(frame)));
        Channel::looked_at(clock.start, clock.looks, &values, close).0
    }

    /// Its value when it has one at all times.
    pub(crate) fn still(&self) -> Option<f64> {
        match self {
            Channel::Still(value) => Some(*value),
            Channel::Keyed(_) => None,
        }
    }

    /// The channel times `factor`, plus `more`.
    pub(crate) fn scaled(&self, factor: f64, more: f64) -> Channel {
        match self {
            Channel::Still(value) => Channel::Still(value * factor + more),
            Channel::Keyed(Knots(knots)) => Channel::Keyed(Knots(
                knots
                    .iter()
                    .map(|knot| Knot {
                        value: knot.value * factor + more,
                        left: [knot.left[0], knot.left[1] * factor],
                        right: [knot.right[0], knot.right[1] * factor],
                        ..*knot
                    })
                    .collect(),
            )),
        }
    }

    /// Its value at `frame`.
    pub(crate) fn at(&self, frame: f64) -> f64 {
        let knots = match self {
            Channel::Still(value) => return *value,
            Channel::Keyed(Knots(knots)) => knots,
        };
        let after = knots.partition_point(|knot| knot.frame <= frame);
        let from = after.checked_sub(1).and_then(|i| knots.get(i));
        match (from, knots.get(after)) {
            (Some(from), Some(to)) => between(from, to, frame),
            (Some(knot), None) | (None, Some(knot)) => knot.value,
            (None, None) => 0.0,
        }
    }

    /// Whether it is 0 or 1 at all times, as a switch is.
    pub(crate) fn is_switch(&self) -> bool {
        let known = |value: f64| value == 0.0 || value == 1.0;
        if let Channel::Still(value) = self {
            return known(*value);
        }
        let knots = self.knots();
        let stays = |pair: &[Knot]| {
            let flat =
                pair[0].value == pair[1].value && pair[0].right[1] == 0.0 && pair[1].left[1] == 0.0;
            pair[0].leaves == Side::Hold || flat
        };
        knots.iter().all(|knot| known(knot.value)) && knots.windows(2).all(stays)
    }

    /// Whether it stays between the values of its keys.
    pub(crate) fn is_between_keys(&self) -> bool {
        let within = |a: f64, b: f64, by: f64| {
            let (low, high) = (a.min(b), a.max(b));
            (low - SHORTEST..=high + SHORTEST).contains(&by)
        };
        self.knots().windows(2).all(|pair| {
            let (from, to) = (&pair[0], &pair[1]);
            from.leaves != Side::Curve
                || within(from.value, to.value, from.value + from.right[1])
                    && within(from.value, to.value, to.value + to.left[1])
        })
    }

    fn knots(&self) -> &[Knot] {
        match self {
            Channel::Still(_) => &[],
            Channel::Keyed(Knots(knots)) => knots,
        }
    }

    /// The frames of its keys and its values there.
    pub(crate) fn keys(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.knots().iter().map(|knot| (knot.frame, knot.value))
    }
}

/// The value at `frame` between two keys.
fn between(from: &Knot, to: &Knot, frame: f64) -> f64 {
    let length = to.frame - from.frame;
    let part = (frame - from.frame) / length;
    match from.leaves {
        Side::Hold => from.value,
        Side::Line => from.value + (to.value - from.value) * part,
        Side::Curve => {
            let x1 = from.right[0] / length;
            let x2 = 1.0 + to.left[0] / length;
            let cubic = |a: f64, b: f64, c: f64, d: f64, t: f64| {
                let u = 1.0 - t;
                u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
            };
            let (mut low, mut high) = (0.0, 1.0);
            for _ in 0..60 {
                let middle = f64::midpoint(low, high);
                match cubic(0.0, x1, x2, 1.0, middle) < part {
                    true => low = middle,
                    false => high = middle,
                }
            }
            cubic(
                from.value,
                from.value + from.right[1],
                to.value + to.left[1],
                to.value,
                f64::midpoint(low, high),
            )
        }
    }
}

/// `knots` with a key at every frame where a handle reaches past the other
/// key of its segment, or at every part of a frame for one that is no longer
/// than one, as those of a curve from 0 to 1 are. The original follows such a curve; an ease of the
/// model has its handles between its keys ([D455]).
///
/// [D455]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D455-what-the-originals-own-frames-of-a-drp-settle.md
fn reached(knots: Vec<Knot>) -> Vec<Knot> {
    let past = |from: &Knot, to: &Knot| {
        let length = to.frame - from.frame;
        let inside = -SHORTEST * length..=length * (1.0 + SHORTEST);
        from.leaves == Side::Curve
            && length > 0.0
            && !(inside.contains(&from.right[0]) && inside.contains(&-to.left[0]))
    };
    let mut made: Vec<Knot> = Vec::with_capacity(knots.len());
    for (i, knot) in knots.iter().enumerate() {
        let Some(to) = knots.get(i + 1).filter(|to| past(knot, to)) else {
            made.push(*knot);
            continue;
        };
        made.push(Knot {
            leaves: Side::Line,
            ..*knot
        });
        let length = to.frame - knot.frame;
        let (first, step) = match length <= 1.0 {
            true => (knot.frame + length / PARTS, length / PARTS),
            false => (knot.frame.floor() + 1.0, 1.0),
        };
        let count = ((to.frame - first) / step - SHORTEST)
            .ceil()
            .clamp(0.0, MAX_REPEATED as f64) as usize;
        made.extend(
            (0..count)
                .map(|i| first + i as f64 * step)
                .map(|frame| Knot {
                    frame,
                    value: between(knot, to, frame),
                    left: [0.0; 2],
                    right: [0.0; 2],
                    leaves: Side::Line,
                }),
        );
    }
    made
}

/// `knots` repeated over the frames of `clock`, as `repeats` asks.
fn repeated(knots: Vec<Knot>, repeats: Repeats, clock: Clock) -> Vec<Knot> {
    let (Some(first), Some(last)) = (knots.first().copied(), knots.last().copied()) else {
        return knots;
    };
    let length = last.frame - first.frame;
    if !(repeats.before || repeats.after) || length <= SEAM {
        return knots;
    }
    let rise = match repeats.onwards {
        true => last.value - first.value,
        false => 0.0,
    };
    let count = |frames: f64| {
        let whole = (frames / length).ceil().max(0.0);
        // As many as may be, whatever a crafted file asks for.
        whole.min((MAX_REPEATED / knots.len()) as f64) as i64
    };
    let after = match repeats.after {
        true => count(clock.end - last.frame),
        false => 0,
    };
    let before = match repeats.before {
        true => count(first.frame - clock.start),
        false => 0,
    };
    let mut made: Vec<Knot> = Vec::new();
    for turn in -before..=after {
        let shifted = knots.iter().map(|knot| Knot {
            frame: knot.frame + length * turn as f64,
            value: knot.value + rise * turn as f64,
            ..*knot
        });
        for (i, knot) in shifted.enumerate() {
            match made.last_mut() {
                // Where a repeat starts over, the key it starts with takes
                // the frame, and the one before it ends just ahead.
                Some(end) if i == 0 && end.value == knot.value => {
                    end.right = knot.right;
                    end.leaves = knot.leaves;
                }
                Some(end) if i == 0 => {
                    end.frame -= SEAM;
                    end.leaves = Side::Hold;
                    made.push(knot);
                }
                _ => made.push(knot),
            }
        }
    }
    made
}

/// How many more frames may be keyed one by one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Budget(pub(crate) usize);

/// What the numbers of a value are to its keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The value is the channels' numbers, one a dimension, each easing by
    /// itself.
    Numbers,
    /// The value is a point that goes along the line from one key to the
    /// next, at one ease.
    Along,
    /// The value is made of the channels, and between two keys goes
    /// straight from one to the other as the channels do, at one ease whose
    /// speed the model has no unit for: a colour, or an outline whose points
    /// move with its width.
    Straight,
    /// The value is made of the channels in some other way.
    Bent,
}

/// How a channel gets from one key to the next, both ways from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Progress {
    /// It stays where it is.
    Still,
    /// Through the handles `(x1, y1)` and `(x2, y2)`, time first.
    Eased([f64; 4]),
    /// It leaves its value and comes back to it.
    Returns,
}

/// Evenly from one key to the next.
const EVEN: [f64; 4] = [1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0];

/// How close two eases are to count as one.
const ALIKE: f64 = 1e-6;

/// How `knots` gets from the key at `i` to the next.
fn progress(knots: &[Knot], i: usize) -> Progress {
    let (from, to) = (&knots[i], &knots[i + 1]);
    let (length, rise) = (to.frame - from.frame, to.value - from.value);
    match (from.leaves, rise == 0.0) {
        (Side::Hold | Side::Line, true) => Progress::Still,
        (Side::Hold | Side::Line, false) => Progress::Eased(EVEN),
        (Side::Curve, true) => match from.right[1] == 0.0 && to.left[1] == 0.0 {
            true => Progress::Still,
            false => Progress::Returns,
        },
        (Side::Curve, false) => Progress::Eased([
            from.right[0] / length,
            from.right[1] / rise,
            1.0 + to.left[0] / length,
            1.0 + to.left[1] / rise,
        ]),
    }
}

/// The one ease all of `moving` take from the key at `i` to the next, when
/// they do.
fn shared(moving: &[&[Knot]], i: usize) -> Option<[f64; 4]> {
    let mut found: Option<[f64; 4]> = None;
    for knots in moving {
        match (progress(knots, i), found) {
            (Progress::Still, _) => {}
            (Progress::Returns, _) => return None,
            (Progress::Eased(ease), None) => found = Some(ease),
            (Progress::Eased(ease), Some(other)) => {
                let alike = ease.iter().zip(other).all(|(a, b)| (a - b).abs() < ALIKE);
                if !alike {
                    return None;
                }
            }
        }
    }
    Some(found.unwrap_or(EVEN))
}

/// Whether `ease` runs evenly.
fn is_even([x1, y1, x2, y2]: [f64; 4]) -> bool {
    (x1 - y1).abs() < ALIKE && (x2 - y2).abs() < ALIKE
}

/// The stream of what `make` makes of `channels`' values at a time.
pub(crate) fn stream(
    channels: &[&Channel],
    kind: Kind,
    clock: Clock,
    budget: &mut Budget,
    make: impl Fn(&[f64]) -> Value,
) -> Stream {
    let at = |frame: f64| -> Vec<f64> { channels.iter().map(|c| c.at(frame)).collect() };
    let moving: Vec<&[Knot]> = channels
        .iter()
        .map(|channel| channel.knots())
        .filter(|knots| !knots.is_empty())
        .collect();
    let Some(lead) = moving.first() else {
        return Stream::Static(make(&at(clock.start)));
    };
    if let [only] = lead {
        return Stream::Static(make(&at(only.frame)));
    }
    let at_once = moving.iter().all(|knots| {
        knots.len() == lead.len()
            && knots.iter().zip(*lead).all(|(a, b)| {
                (a.frame - b.frame).abs() < 1e-9
                    && (a.leaves == Side::Hold) == (b.leaves == Side::Hold)
            })
    });
    let exact =
        at_once && lead.len() >= 2 && (0..lead.len() - 1).all(|i| carries(&moving, i, kind));
    if exact {
        let keys = (0..lead.len())
            .map(|i| {
                let value = make(&at(lead[i].frame));
                keyframe(channels, &moving, kind, i, value, clock)
            })
            .collect();
        return Stream::Animated(keys);
    }
    let first = moving.iter().filter_map(|k| k.first()).map(|k| k.frame);
    let last = moving.iter().filter_map(|k| k.last()).map(|k| k.frame);
    let first = first.fold(f64::INFINITY, f64::min).max(clock.start - 1.0);
    let last = last.fold(f64::NEG_INFINITY, f64::max).min(clock.end + 1.0);
    if last <= first {
        return Stream::Static(make(&at(clock.start)));
    }
    // As often as what moves is looked at.
    let looks = f64::from(clock.looks);
    let keys = frames(first * looks, last * looks, budget)
        .into_iter()
        .map(|look| look / looks)
        .map(|frame| straight(clock.seconds(frame), make(&at(frame))))
        .collect();
    Stream::Animated(keys)
}

/// Whether an ease states how the value gets from the key at `i` to the
/// next.
fn carries(moving: &[&[Knot]], i: usize, kind: Kind) -> bool {
    if moving.iter().all(|knots| knots[i].leaves == Side::Hold) {
        return true;
    }
    // A handle straight up has no speed an ease could state.
    let stated = |time: f64, value: f64| value == 0.0 || time.abs() > SHORTEST;
    match kind {
        Kind::Bent => false,
        Kind::Numbers => moving.iter().all(|knots| {
            let (from, to) = (&knots[i], &knots[i + 1]);
            let length = to.frame - from.frame;
            from.leaves == Side::Line
                || stated(from.right[0] / length, from.right[1])
                    && stated(to.left[0] / length, to.left[1])
        }),
        Kind::Along => shared(moving, i)
            .is_some_and(|[x1, y1, x2, y2]| stated(x1, y1) && stated(1.0 - x2, 1.0 - y2)),
        Kind::Straight => shared(moving, i).is_some_and(|ease| {
            is_even(ease) || ease[1].abs() < ALIKE && (1.0 - ease[3]).abs() < ALIKE
        }),
    }
}

/// The ease of a side that is still.
const LEVEL: Ease = Ease {
    speed: 0.0,
    influence: 1.0 / 3.0,
};

/// One side of a key: how it interpolates and its eases.
type Eased = (Interpolation, Vec<Ease>);

/// How each of `channels` leaves the key at `from`, or arrives at the one
/// after it.
fn each(channels: &[&Channel], from: usize, leaving: bool, rate: f64) -> Eased {
    let mut curves = false;
    let eases = channels
        .iter()
        .map(|channel| {
            let (Some(a), Some(b)) = (channel.knots().get(from), channel.knots().get(from + 1))
            else {
                return LEVEL;
            };
            let length = b.frame - a.frame;
            if a.leaves != Side::Curve {
                return Ease {
                    speed: (b.value - a.value) / length * rate,
                    ..LEVEL
                };
            }
            curves = true;
            let handle = match leaving {
                true => a.right,
                false => [-b.left[0], -b.left[1]],
            };
            Ease {
                speed: match handle[1] == 0.0 {
                    true => 0.0,
                    false => handle[1] / handle[0] * rate,
                },
                influence: (handle[0] / length).clamp(0.0, 1.0),
            }
        })
        .collect();
    let interpolation = match curves {
        true => Interpolation::Bezier,
        false => Interpolation::Linear,
    };
    (interpolation, eases)
}

/// How a value with one ease leaves the key at `from`, or arrives at the
/// one after it.
fn together(moving: &[&[Knot]], from: usize, leaving: bool, rate: f64) -> Eased {
    let ease = shared(moving, from).unwrap_or(EVEN);
    if is_even(ease) {
        return (Interpolation::Linear, vec![LEVEL]);
    }
    let [x1, y1, x2, y2] = ease;
    let (across, up) = match leaving {
        true => (x1, y1),
        false => (1.0 - x2, 1.0 - y2),
    };
    let way = moving
        .iter()
        .map(|knots| (knots[from + 1].value - knots[from].value).powi(2))
        .sum::<f64>()
        .sqrt();
    let seconds = moving.first().map_or(1.0, |knots| {
        (knots[from + 1].frame - knots[from].frame) / rate
    });
    let ease = Ease {
        speed: match up.abs() < ALIKE {
            true => 0.0,
            false => up / across * way / seconds,
        },
        influence: across.clamp(0.0, 1.0),
    };
    (Interpolation::Bezier, vec![ease])
}

/// The ease of a point from the key at `i` to the next, as the share of the
/// way it states ([`Keyframe::progress`]), when it leads the point past an
/// end of its line: a speed along a line never does ([D436]), and the
/// numbers of a point are splines here, which may.
///
/// [D436]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D436-an-imported-point-does-not-leave-its-path.md
fn passing(moving: &[&[Knot]], i: usize) -> Vec<[f64; 4]> {
    if i + 1 >= moving[0].len() || moving[0][i].leaves == Side::Hold {
        return Vec::new();
    }
    let within = |share: f64| (-ALIKE..=1.0 + ALIKE).contains(&share);
    match shared(moving, i) {
        Some(ease) if !within(ease[1]) || !within(ease[3]) => vec![ease],
        _ => Vec::new(),
    }
}

/// The key at `i` of a value of `channels`, of which `moving` have keys, at
/// the same frames.
fn keyframe(
    channels: &[&Channel],
    moving: &[&[Knot]],
    kind: Kind,
    i: usize,
    value: Value,
    clock: Clock,
) -> Keyframe {
    let lead = moving[0];
    let side = |from: Option<usize>, leaving: bool| -> Eased {
        let Some(from) = from.filter(|from| from + 1 < lead.len()) else {
            return (Interpolation::Linear, vec![LEVEL]);
        };
        if lead[from].leaves == Side::Hold {
            let interpolation = match leaving {
                true => Interpolation::Hold,
                false => Interpolation::Linear,
            };
            return (interpolation, vec![LEVEL]);
        }
        match kind {
            Kind::Numbers => each(channels, from, leaving, clock.rate),
            _ => together(moving, from, leaving, clock.rate),
        }
    };
    let (in_interpolation, in_ease) = side(i.checked_sub(1), false);
    let (out_interpolation, out_ease) = side(Some(i), true);
    let progress = match kind {
        Kind::Along => passing(moving, i),
        _ => Vec::new(),
    };
    Keyframe {
        time: clock.seconds(lead[i].frame),
        value,
        in_interpolation,
        out_interpolation,
        in_ease,
        out_ease,
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress,
    }
}

/// A key of `value` at `time`, straight on both sides.
pub(crate) fn straight(time: f64, value: Value) -> Keyframe {
    Keyframe {
        time,
        value,
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: Vec::new(),
        out_ease: Vec::new(),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    }
}

/// `first`, every whole frame after it and `last`, as many as `budget`
/// still allows, further apart where that is too few.
pub(crate) fn frames(first: f64, last: f64, budget: &mut Budget) -> Vec<f64> {
    let whole = (last - first).ceil().clamp(1.0, 1e9);
    let allowed = whole.min(budget.0.max(1) as f64);
    budget.0 = budget.0.saturating_sub(allowed as usize);
    let step = (whole / allowed).max(1.0);
    let mut frames = vec![first];
    let mut next = first.floor() + step;
    while next < last {
        frames.push(next);
        next += step;
    }
    frames.push(last);
    frames
}

/// Bends the spans between two of `values`, `looks` of them to a frame from
/// `start` on, that lie side by side: there is nothing between those to fit
/// a curve to, and what moves fast is not on a straight line there. Each
/// leaves and arrives as fast as the values go on both sides, and never
/// passes them.
fn bend(keys: &mut [Fitted], start: f64, looks: f64, values: &[f64]) {
    let speed = |at: usize| {
        let step = |from: usize| (values[from + 1] - values[from]) * looks;
        if at == 0 || at + 1 >= values.len() {
            return step(at.min(values.len().saturating_sub(2)));
        }
        let (before, after) = (step(at - 1), step(at));
        match before * after > 0.0 {
            true => 2.0 * before * after / (before + after),
            false => 0.0,
        }
    };
    let place = |key: &Fitted| ((key.time - start) * looks).round().max(0.0) as usize;
    for i in 1..keys.len() {
        let (from, to) = (place(&keys[i - 1]), place(&keys[i]));
        if to == from + 1 && !keys[i - 1].hold && to < values.len() {
            keys[i - 1].slope_out = speed(from);
            keys[i].slope_in = speed(to);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/channel.rs"]
mod tests;
