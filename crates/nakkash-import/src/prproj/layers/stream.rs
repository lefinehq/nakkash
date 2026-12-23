//! Parameters as the layered model's streams: keys from a clip's source
//! clock onto its composition's, eases per dimension, and points from
//! fractions of the frame to the units the model keeps each in, with the
//! speed along their path.

use kurbo::{CubicBez, ParamCurveArclen, Point};

use crate::model::{Ease, Interpolation, Keyframe, Reason, Span, Spatial, Stream, Value};
use crate::prproj::model::{Key, Mode, Stream as Param, Value as Stored};

/// Where a clip's source time falls on the composition the clip is in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Clock {
    /// When the clip starts, in the composition's seconds.
    pub(super) start: f64,
    /// The second of its source it starts at.
    pub(super) in_point: f64,
    /// How fast its source plays.
    pub(super) speed: f64,
    /// The layer the keys go on plays backwards.
    pub(super) backwards: bool,
}

impl Clock {
    /// The composition's time at `source` seconds.
    fn at(self, source: f64) -> f64 {
        self.start + (source - self.in_point) / self.speed
    }

    /// `keys` in the order of the layer's own time. A layer that plays
    /// backwards keeps its keys in that order, so each one's sides swap and
    /// its speeds, per second of that time, change sign.
    fn ordered(self, mut keys: Vec<Keyframe>) -> Vec<Keyframe> {
        if self.backwards {
            keys.reverse();
            for key in &mut keys {
                std::mem::swap(&mut key.in_ease, &mut key.out_ease);
                std::mem::swap(&mut key.in_interpolation, &mut key.out_interpolation);
                for ease in key.in_ease.iter_mut().chain(&mut key.out_ease) {
                    ease.speed = -ease.speed;
                }
                if let Some(spatial) = &mut key.spatial {
                    std::mem::swap(&mut spatial.in_tangent, &mut spatial.out_tangent);
                    // A speed along a path has no sign.
                    for ease in key.in_ease.iter_mut().chain(&mut key.out_ease) {
                        ease.speed = -ease.speed;
                    }
                }
            }
        }
        keys
    }
}

/// How a key's side of a segment moves. A straight side next to a curved
/// one stores the ease that makes it straight, so both sides go by their
/// eases there, and only a segment straight at both ends is a line.
fn sides(keys: &[Key], i: usize) -> (Interpolation, Interpolation) {
    let side = |own: Mode, other: Option<Mode>| match (own, other) {
        (Mode::Linear, None | Some(Mode::Linear)) => Interpolation::Linear,
        _ => Interpolation::Bezier,
    };
    let mode = |i: usize| keys.get(i).map(|key| key.mode);
    let own = keys[i].mode;
    let before = i.checked_sub(1).and_then(mode);
    let into = match own {
        Mode::Hold => Interpolation::Linear,
        own => side(own, before.filter(|mode| *mode != Mode::Hold)),
    };
    let out = match own {
        Mode::Hold => Interpolation::Hold,
        own => side(own, mode(i + 1).filter(|mode| *mode != Mode::Hold)),
    };
    (into, out)
}

/// The key at `i`, its `value` in the model's units, each of `dims`
/// dimensions easing at the stored speeds times `factor`.
fn keyframe(
    keys: &[Key],
    i: usize,
    value: Value,
    dims: usize,
    factor: f64,
    clock: Clock,
) -> Keyframe {
    let key = &keys[i];
    let (in_interpolation, out_interpolation) = sides(keys, i);
    let ease = |[speed, influence]: [f64; 2]| {
        vec![
            Ease {
                // Speeds are per second of the source.
                speed: speed * factor * clock.speed,
                influence,
            };
            dims
        ]
    };
    Keyframe {
        time: clock.at(key.time),
        value,
        in_interpolation,
        out_interpolation,
        in_ease: ease(key.arrive),
        out_ease: ease(key.leave),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
    }
}

/// A stored value as the layered model keeps an effect's: a switch as 0 or
/// 1, a menu's choice counted from 1.
fn plain(value: &Stored) -> Value {
    match value {
        Stored::Number(n) => Value::Number(*n),
        Stored::Switch(on) => Value::Number(f64::from(u8::from(*on))),
        Stored::Choice(choice) => Value::Number(choice.saturating_add(1) as f64),
        Stored::Point(point) => Value::Vector2(*point),
        Stored::Color(color) => Value::Color(*color),
        Stored::Path(path) => Value::Path(path.clone()),
        Stored::Text(_) | Stored::Style(_) | Stored::Data(_) => Value::Opaque {
            reason: Reason::Valueless,
        },
    }
}

/// The number a stored value holds, times `factor`.
fn scalar(value: &Stored, factor: f64) -> Option<f64> {
    match value {
        Stored::Number(n) => Some(n * factor),
        _ => None,
    }
}

/// `param` as a stream of numbers times `factor`; `None` when it holds
/// something else.
pub(super) fn numbers(param: &Param, factor: f64, clock: Clock) -> Option<Stream> {
    Some(match param {
        Param::Still(value) => Stream::Static(Value::Number(scalar(value, factor)?)),
        Param::Keyed(keys) => {
            let made = (0..keys.len())
                .map(|i| {
                    let value = Value::Number(scalar(&keys[i].value, factor)?);
                    Some(keyframe(keys, i, value, 1, factor, clock))
                })
                .collect::<Option<Vec<_>>>()?;
            Stream::Animated(clock.ordered(made))
        }
    })
}

/// The quietest level written, in decibels: silence.
const SILENCE: f64 = -192.0;

/// `stream`, of factors of a sound, as the decibels of its two channels.
pub(super) fn decibels(stream: Stream) -> Stream {
    let level = |gain: f64| match gain > 0.0 {
        true => (20.0 * gain.log10()).max(SILENCE),
        false => SILENCE,
    };
    twice(stream, level)
}

/// `stream`, of numbers, as one of the same number twice.
pub(super) fn doubled(stream: Stream) -> Stream {
    twice(stream, |n| n)
}

/// `stream`, of numbers, as one of what `made` makes of each, twice.
fn twice(stream: Stream, made: impl Fn(f64) -> f64) -> Stream {
    let twice = |value: Value| match value {
        Value::Number(n) => Value::Vector2([made(n); 2]),
        other => other,
    };
    match stream {
        Stream::Static(value) => Stream::Static(twice(value)),
        Stream::Animated(keys) => Stream::Animated(
            keys.into_iter()
                .map(|key| Keyframe {
                    value: twice(key.value),
                    in_ease: key.in_ease.repeat(2),
                    out_ease: key.out_ease.repeat(2),
                    ..key
                })
                .collect(),
        ),
    }
}

/// A mask's outline over time, in fractions of the layer.
pub(super) fn outline(param: &Param, clock: Clock) -> Option<Stream> {
    let path = |value: &Stored| match value {
        Stored::Path(path) => Some(Value::Path(path.clone())),
        _ => None,
    };
    valued(param, clock, path)
}

/// A text over time: each of its keys holds until the next.
pub(super) fn text(param: &Param, clock: Clock) -> Option<Stream> {
    let text = |value: &Stored| match value {
        Stored::Text(text) => Some(Value::Text(Box::new(text.document.clone()))),
        _ => None,
    };
    valued(param, clock, text)
}

/// `param` as a stream of what `value` makes of its values.
fn valued(param: &Param, clock: Clock, value: impl Fn(&Stored) -> Option<Value>) -> Option<Stream> {
    Some(match param {
        Param::Still(still) => Stream::Static(value(still)?),
        Param::Keyed(keys) => {
            let made = (0..keys.len())
                .map(|i| Some(keyframe(keys, i, value(&keys[i].value)?, 1, 1.0, clock)))
                .collect::<Option<Vec<_>>>()?;
            Stream::Animated(clock.ordered(made))
        }
    })
}

/// An effect's parameter as the layered model keeps it: points in fractions
/// of the effect's space, `space` in px, at speeds in its heights a second.
pub(super) fn effect(param: &Param, space: [f64; 2], clock: Clock) -> Stream {
    if let Some(Stored::Point(_)) = param.first()
        && let Some(points) = points(param, space, [1.0, 1.0], space[1].max(1.0), clock, 2)
    {
        return points;
    }
    match param {
        Param::Still(value) => Stream::Static(plain(value)),
        Param::Keyed(keys) => {
            let made = (0..keys.len())
                .map(|i| keyframe(keys, i, plain(&keys[i].value), 1, 1.0, clock))
                .collect();
            Stream::Animated(clock.ordered(made))
        }
    }
}

/// `param`, points in fractions of a frame of `frame` px, as a stream of
/// points in fractions times `unit`, vectors of `dims` numbers, whose
/// speeds along the path are px a second over `per`; `None` when it holds
/// something else.
///
/// The file keeps a speed in fractions of the frame, which on a frame that
/// is not square is no speed along a path in px. So each segment's speeds
/// are scaled by how much longer its path is in px: the share of the way
/// covered in a time is what the file states.
pub(super) fn points(
    param: &Param,
    frame: [f64; 2],
    unit: [f64; 2],
    per: f64,
    clock: Clock,
    dims: usize,
) -> Option<Stream> {
    let vector = |[x, y]: [f64; 2]| match dims {
        2 => Value::Vector2([x * unit[0], y * unit[1]]),
        _ => Value::Vector3([x * unit[0], y * unit[1], 0.0]),
    };
    let point = |value: &Stored| match value {
        Stored::Point(point) => Some(*point),
        _ => None,
    };
    let keys = match param {
        Param::Still(value) => return Some(Stream::Static(vector(point(value)?))),
        Param::Keyed(keys) => keys,
    };
    let at = keys
        .iter()
        .map(|key| point(&key.value))
        .collect::<Option<Vec<_>>>()?;
    let handle = |i: usize, side: usize| keys[i].handles.map_or([0.0; 2], |h| h[side]);
    // The px a speed of 1 covers a second on the segment from `i`.
    let stretch: Vec<f64> = (0..keys.len().saturating_sub(1))
        .map(|i| {
            let length = |scale: [f64; 2]| {
                path_length(at[i], handle(i, 1), handle(i + 1, 0), at[i + 1], scale)
            };
            let fractions = length([1.0, 1.0]);
            match fractions > 0.0 {
                true => length(frame) / fractions,
                false => frame[1],
            }
        })
        .collect();
    let made = (0..keys.len())
        .map(|i| {
            let mut key = keyframe(keys, i, vector(at[i]), 1, 1.0, clock);
            let before = i.checked_sub(1).and_then(|i| stretch.get(i));
            let after = stretch.get(i);
            let factor = |side: Option<&f64>| side.copied().unwrap_or(0.0) / per;
            key.in_ease[0].speed *= factor(before);
            key.out_ease[0].speed *= factor(after);
            let tangent = |side: usize, other: Option<usize>| {
                let h = handle(i, side);
                let bends = other.is_some_and(|other| {
                    !along(h, at[i], at[other], frame)
                        || !along(handle(other, 1 - side), at[other], at[i], frame)
                });
                let h = if bends { h } else { [0.0; 2] };
                let mut tangent = vec![h[0] * unit[0], h[1] * unit[1]];
                tangent.resize(dims, 0.0);
                tangent
            };
            key.spatial = Some(Spatial {
                in_tangent: tangent(0, i.checked_sub(1)),
                out_tangent: tangent(1, (i + 1 < keys.len()).then_some(i + 1)),
                continuous: false,
                auto_bezier: false,
            });
            key
        })
        .collect();
    Some(Stream::Animated(clock.ordered(made)))
}

/// The length of the path from `a` to `b` with the handles leaving `a` and
/// arriving at `b`, every point scaled by `scale`.
fn path_length(
    a: [f64; 2],
    leave: [f64; 2],
    arrive: [f64; 2],
    b: [f64; 2],
    scale: [f64; 2],
) -> f64 {
    let point =
        |p: [f64; 2], h: [f64; 2]| Point::new((p[0] + h[0]) * scale[0], (p[1] + h[1]) * scale[1]);
    let none = [0.0; 2];
    let curve = CubicBez::new(
        point(a, none),
        point(a, leave),
        point(b, arrive),
        point(b, none),
    );
    let size = (curve.p3 - curve.p0).hypot()
        + (curve.p1 - curve.p0).hypot()
        + (curve.p2 - curve.p3).hypot();
    curve.arclen((size * 1e-6).max(1e-12))
}

/// Whether `handle`, from `a`, lies on the line towards `b` and does not
/// leave the span between them, within a thousandth of a px, so it bends
/// nothing.
fn along(handle: [f64; 2], a: [f64; 2], b: [f64; 2], frame: [f64; 2]) -> bool {
    let h = [handle[0] * frame[0], handle[1] * frame[1]];
    let d = [(b[0] - a[0]) * frame[0], (b[1] - a[1]) * frame[1]];
    let length = d[0].hypot(d[1]);
    if length == 0.0 {
        return h[0].hypot(h[1]) < 1e-3;
    }
    let off = (h[0] * d[1] - h[1] * d[0]).abs() / length;
    let forward = (h[0] * d[0] + h[1] * d[1]) / length;
    off < 1e-3 && (-1e-3..=length + 1e-3).contains(&forward)
}

/// A scale from its two parameters, times `factor`, the width's beside the
/// height's. Where they are not keyed at the same times
/// in the same ways, one stream of both is keyed at every frame, at `rate`
/// frames a second, straight between, as long as `frames` are left.
pub(super) fn scale(
    width: &Param,
    height: &Param,
    factor: f64,
    clock: Clock,
    rate: f64,
    frames: &mut usize,
) -> Option<Stream> {
    let vector = |w: f64, h: f64| Value::Vector3([w, h, 1.0]);
    match (width, height) {
        (Param::Still(w), Param::Still(h)) => Some(Stream::Static(vector(
            scalar(w, factor)?,
            scalar(h, factor)?,
        ))),
        (Param::Keyed(w), Param::Keyed(h))
            if w.len() == h.len()
                && w.iter()
                    .zip(h)
                    .all(|(w, h)| w.time == h.time && w.mode == h.mode) =>
        {
            let made = (0..w.len())
                .map(|i| {
                    let value = vector(scalar(&w[i].value, factor)?, scalar(&h[i].value, factor)?);
                    let mut key = keyframe(w, i, value, 3, factor, clock);
                    let tall = keyframe(h, i, Value::Number(0.0), 1, factor, clock);
                    key.in_ease[1] = tall.in_ease[0];
                    key.out_ease[1] = tall.out_ease[0];
                    for side in [&mut key.in_ease[2], &mut key.out_ease[2]] {
                        side.speed = 0.0;
                    }
                    Some(key)
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Stream::Animated(clock.ordered(made)))
        }
        _ => {
            let (w, h) = (
                numbers(width, factor, clock)?,
                numbers(height, factor, clock)?,
            );
            let times: Vec<f64> = [&w, &h]
                .into_iter()
                .filter_map(|stream| match stream {
                    Stream::Animated(keys) => Some(keys.iter().map(|key| key.time)),
                    Stream::Static(_) => None,
                })
                .flatten()
                .collect();
            let first = times.iter().copied().reduce(f64::min)?;
            let last = times.iter().copied().reduce(f64::max)?;
            let at = |stream: &Stream, time: f64| match stream.value_at(time) {
                Value::Number(n) => n,
                _ => 1.0,
            };
            let made = every_frame(first, last, rate, frames)
                .into_iter()
                .map(|time| straight(time, vector(at(&w, time), at(&h, time))))
                .collect();
            Some(Stream::Animated(clock.ordered(made)))
        }
    }
}

/// `a` times `b`, both of numbers, at every frame of `span` where either
/// may change, at `rate` frames a second, as long as `frames` are left.
pub(super) fn product(a: &Stream, b: &Stream, span: Span, rate: f64, frames: &mut usize) -> Stream {
    let at = |stream: &Stream, time: f64| match stream.value_at(time) {
        Value::Number(n) => n,
        _ => 1.0,
    };
    let times = [a, b].into_iter().filter_map(|stream| match stream {
        Stream::Animated(keys) => Some([keys.first()?.time, keys.last()?.time]),
        Stream::Static(_) => None,
    });
    let changes = times.fold([f64::INFINITY, f64::NEG_INFINITY], |[from, to], [a, b]| {
        [from.min(a), to.max(b)]
    });
    let [from, to] = changes.map(|time| time.clamp(span.start, span.end));
    let keys = every_frame(from, to, rate, frames)
        .into_iter()
        .map(|time| straight(time, Value::Number(at(a, time) * at(b, time))))
        .collect();
    Stream::Animated(keys)
}

/// A key of `value` at `time`, straight on both sides.
pub(super) fn straight(time: f64, value: Value) -> Keyframe {
    let dims = match value {
        Value::Vector2(_) => 2,
        Value::Vector3(_) => 3,
        _ => 1,
    };
    Keyframe {
        time,
        value,
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: vec![STILL; dims],
        out_ease: vec![STILL; dims],
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
    }
}

/// An ease that reaches nowhere.
const STILL: Ease = Ease {
    speed: 0.0,
    influence: 0.0,
};

/// `first`, the frames after it up to `last` at `rate` a second, and `last`:
/// no more than `left`, which they are taken off.
pub(super) fn every_frame(first: f64, last: f64, rate: f64, left: &mut usize) -> Vec<f64> {
    let frames = ((last - first) * rate).ceil().clamp(1.0, 1e9);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to a whole number a `u32` holds"
    )]
    let count = (frames as usize).min(*left).max(1);
    *left = left.saturating_sub(count);
    let step = (last - first) / count as f64;
    let mut times: Vec<f64> = (0..=count).map(|i| first + step * i as f64).collect();
    times.dedup();
    times
}

#[cfg(test)]
#[path = "../../../tests/unit/prproj/layers/stream.rs"]
mod tests;
