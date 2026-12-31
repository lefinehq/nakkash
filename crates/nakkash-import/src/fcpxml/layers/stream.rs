//! Values over time as the layered model's streams: keys from a clip's
//! clock onto its composition's, with eases of our own where the file has
//! only a word for one ([D357]).
//!
//! [D357]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D357-a-fcpxml-imports-as-its-timelines.md

use crate::fcpxml::model::{Key, KeyEase, Stream as Stated};
use crate::model::{Ease, Interpolation, Keyframe, Spatial, Stream, Value};
use crate::timeline::path_length;

/// How far an ease reaches into its segment: a third, so the value moves as
/// a cubic in time does from the speeds at both ends.
const REACH: f64 = 1.0 / 3.0;

/// Where a clip's clock falls on the time of the composition it is in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Clock {
    /// When the clip begins, in the composition's seconds.
    pub(super) at: f64,
    /// What its clock shows then.
    pub(super) shows: f64,
}

impl Clock {
    /// The composition's time when the clock shows `time`.
    fn when(self, time: f64) -> f64 {
        self.at + (time - self.shows)
    }
}

/// Whether the file states less of how `stream` moves than it draws: an ease
/// by its name alone, or a path that bends.
pub(super) fn is_guessed<T>(stream: &Stated<T>) -> bool {
    match stream {
        Stated::Still(_) => false,
        Stated::Keyed(keys) => {
            keys.len() > 1
                && keys
                    .iter()
                    .any(|key| !matches!(key.ease, KeyEase::Linear | KeyEase::Hold))
                || keys.len() > 2 && keys.iter().any(|key| key.bends)
        }
    }
}

/// The speeds of a value into and out of the key at `i`, where it covers
/// `covered[i]` of its units from the key `i` to the next.
fn speeds<T>(keys: &[Key<T>], covered: &[f64], i: usize) -> [f64; 2] {
    let along = |i: Option<usize>| {
        let i = i.filter(|i| *i + 1 < keys.len())?;
        let time = keys[i + 1].time - keys[i].time;
        (time > 0.0).then(|| covered[i] / time)
    };
    let (before, after) = (along(i.checked_sub(1)), along(Some(i)));
    let even = [before.unwrap_or(0.0), after.unwrap_or(0.0)];
    match keys[i].ease {
        KeyEase::Linear | KeyEase::Hold => even,
        KeyEase::In => [0.0, even[1]],
        KeyEase::Out => [even[0], 0.0],
        KeyEase::Both => [0.0; 2],
        KeyEase::Smooth => {
            // Through a key between two others, the way the two lie; still
            // at the first and the last, and where it turns back.
            let through = match (before, after) {
                (Some(before), Some(after)) if before * after > 0.0 => {
                    let [first, last] = [keys[i - 1].time, keys[i + 1].time];
                    let slope = (covered[i - 1] + covered[i]) / (last - first);
                    // No steeper than keeps the value between its keys.
                    let most = 3.0 * before.abs().min(after.abs());
                    slope.clamp(-most, most)
                }
                _ => 0.0,
            };
            [through; 2]
        }
    }
}

/// How the segments on both sides of the key at `i` move.
fn sides<T>(keys: &[Key<T>], i: usize) -> [Interpolation; 2] {
    let even = |i: usize, into: bool| match keys[i].ease {
        KeyEase::Linear | KeyEase::Hold => true,
        KeyEase::In => !into,
        KeyEase::Out => into,
        KeyEase::Both | KeyEase::Smooth => false,
    };
    // A segment that is even at both its ends is a line.
    let segment = |i: usize| match keys[i].ease {
        KeyEase::Hold => Interpolation::Hold,
        _ if even(i, false) && even(i + 1, true) => Interpolation::Linear,
        _ => Interpolation::Bezier,
    };
    let into = match i.checked_sub(1).map(segment) {
        None | Some(Interpolation::Hold) => Interpolation::Linear,
        Some(side) => side,
    };
    let out = match i + 1 < keys.len() {
        true => segment(i),
        false => Interpolation::Linear,
    };
    [into, out]
}

/// The key at `i` of `keys`, with `value`, moving at the speeds of each of
/// `covered`'s dimensions.
fn keyframe<T>(
    keys: &[Key<T>],
    i: usize,
    value: Value,
    covered: &[Vec<f64>],
    clock: Clock,
) -> Keyframe {
    let [in_interpolation, out_interpolation] = sides(keys, i);
    let speeds: Vec<[f64; 2]> = covered.iter().map(|one| speeds(keys, one, i)).collect();
    let ease = |side: usize| {
        speeds
            .iter()
            .map(|speed| Ease {
                speed: speed[side],
                influence: REACH,
            })
            .collect()
    };
    Keyframe {
        time: clock.when(keys[i].time),
        value,
        in_interpolation,
        out_interpolation,
        in_ease: ease(0),
        out_ease: ease(1),
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    }
}

/// How far a value goes from each key to the next.
fn steps(values: &[f64]) -> Vec<f64> {
    values.windows(2).map(|pair| pair[1] - pair[0]).collect()
}

/// `stream` as numbers, each what `made` makes of one.
pub(super) fn numbers(stream: &Stated<f64>, clock: Clock, made: impl Fn(f64) -> f64) -> Stream {
    let keys = match stream {
        Stated::Still(value) => return Stream::Static(Value::Number(made(*value))),
        Stated::Keyed(keys) => keys,
    };
    let values: Vec<f64> = keys.iter().map(|key| made(key.value)).collect();
    let covered = [steps(&values)];
    Stream::Animated(
        (0..keys.len())
            .map(|i| keyframe(keys, i, Value::Number(values[i]), &covered, clock))
            .collect(),
    )
}

/// `stream` as scales, times `factor`.
pub(super) fn scales(stream: &Stated<[f64; 2]>, clock: Clock, factor: f64) -> Stream {
    let made = |[x, y]: [f64; 2]| Value::Vector3([x * factor, y * factor, 1.0]);
    let keys = match stream {
        Stated::Still(value) => return Stream::Static(made(*value)),
        Stated::Keyed(keys) => keys,
    };
    let side = |i: usize| {
        let values: Vec<f64> = keys.iter().map(|key| key.value[i] * factor).collect();
        steps(&values)
    };
    let covered = [side(0), side(1), vec![0.0; keys.len().saturating_sub(1)]];
    Stream::Animated(
        (0..keys.len())
            .map(|i| keyframe(keys, i, made(keys[i].value), &covered, clock))
            .collect(),
    )
}

/// `stream` as points, each what `made` makes of one, whose speeds are along
/// the path between them in px, over `per`, where a point's 1 is `unit` px.
pub(super) fn points(
    stream: &Stated<[f64; 2]>,
    clock: Clock,
    unit: [f64; 2],
    per: f64,
    made: impl Fn([f64; 2]) -> [f64; 2],
) -> Stream {
    let vector = |[x, y]: [f64; 2]| Value::Vector3([x, y, 0.0]);
    let keys = match stream {
        Stated::Still(value) => return Stream::Static(vector(made(*value))),
        Stated::Keyed(keys) => keys,
    };
    let at: Vec<[f64; 2]> = keys.iter().map(|key| made(key.value)).collect();
    // A path that bends through a key leaves it the way its neighbours lie,
    // as far as a third of the way to each would be.
    let handle = |i: usize| match (i.checked_sub(1).map(|i| at[i]), at.get(i + 1)) {
        (Some(a), Some(b)) if keys[i].bends => [(b[0] - a[0]) / 6.0, (b[1] - a[1]) / 6.0],
        _ => [0.0; 2],
    };
    let back = |[x, y]: [f64; 2]| [-x, -y];
    let covered = [(0..keys.len().saturating_sub(1))
        .map(|i| path_length(at[i], handle(i), back(handle(i + 1)), at[i + 1], unit) / per)
        .collect::<Vec<f64>>()];
    Stream::Animated(
        (0..keys.len())
            .map(|i| {
                let [x, y] = handle(i);
                Keyframe {
                    spatial: Some(Spatial {
                        in_tangent: vec![-x, -y, 0.0],
                        out_tangent: vec![x, y, 0.0],
                        continuous: false,
                        auto_bezier: false,
                    }),
                    ..keyframe(keys, i, vector(at[i]), &covered, clock)
                }
            })
            .collect(),
    )
}

#[cfg(test)]
#[path = "../../../tests/unit/fcpxml/layers/stream.rs"]
mod tests;
