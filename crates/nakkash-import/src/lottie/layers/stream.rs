//! Properties as the streams of the layered project: frames as seconds of
//! the composition, values in its units, and each ease as the format keeps
//! it, a share of the way over a share of the time.

use crate::lottie::model::{Key, Property, Raw, Track};
use crate::model::{Color, Interpolation, Keyframe, Spatial, Stream, Value};

/// The seconds of a composition its frames are at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Clock {
    /// The frame its time starts at.
    pub first: f64,
    /// Frames a second.
    pub rate: f64,
}

impl Clock {
    /// The second of `frame`.
    pub(super) fn at(self, frame: f64) -> f64 {
        (frame - self.first) / self.rate
    }
}

/// The `i`th number of `raw`, or `missing`.
pub(super) fn part(raw: &Raw, i: usize, missing: f64) -> f64 {
    match raw {
        Raw::Numbers(numbers) => numbers.get(i).copied().unwrap_or(missing),
        Raw::Path(_) => missing,
    }
}

/// A number, times `factor`.
pub(super) fn number(factor: f64) -> impl Fn(&Raw) -> Value {
    move |raw| Value::Number(part(raw, 0, 0.0) * factor)
}

/// Two numbers, each times its factor.
pub(super) fn point([x, y]: [f64; 2]) -> impl Fn(&Raw) -> Value {
    move |raw| Value::Vector2([part(raw, 0, 0.0) * x, part(raw, 1, 0.0) * y])
}

/// Three numbers, each times its factor, the last `rest` where the file has
/// two.
pub(super) fn space([x, y, z]: [f64; 3], rest: f64) -> impl Fn(&Raw) -> Value {
    move |raw| {
        Value::Vector3([
            part(raw, 0, 0.0) * x,
            part(raw, 1, 0.0) * y,
            part(raw, 2, rest) * z,
        ])
    }
}

/// A colour, opaque: the player gives a paint its opacity apart.
pub(super) fn color(raw: &Raw) -> Value {
    let [r, g, b] = [0, 1, 2].map(|i| part(raw, i, 0.0).clamp(0.0, 1.0));
    Value::Color(Color { r, g, b, a: 1.0 })
}

/// The stream of `property` with each value as `convert` makes it, its keys
/// at the seconds `clock` gives. `bends` scales the handles of a path a
/// point moves along; none for what moves along no path.
pub(super) fn stream(
    property: &Property,
    clock: Clock,
    convert: impl Fn(&Raw) -> Value,
    bends: Option<[f64; 3]>,
) -> Stream {
    let keys = match &property.value {
        Track::Still(raw) => return Stream::Static(convert(raw)),
        Track::Keys(keys) => keys,
    };
    let scaled = |handle: &[f64]| -> Vec<f64> {
        let factors = bends.unwrap_or([1.0; 3]);
        handle.iter().zip(factors).map(|(n, k)| n * k).collect()
    };
    let curved = bends.is_some() && keys.iter().any(|key| key.bend.is_some());
    let mut arriving: Option<Vec<f64>> = None;
    let made = keys
        .iter()
        .enumerate()
        .map(|(i, key)| {
            let bend = bent(key, keys.get(i + 1));
            let into = arriving.take().unwrap_or_default();
            let out = bend.map(|[out, _]| scaled(out)).unwrap_or_default();
            arriving = bend.map(|[_, into]| scaled(into));
            let side = match (key.hold, key.ease.is_empty()) {
                (true, _) => Interpolation::Hold,
                (false, true) => Interpolation::Linear,
                (false, false) => Interpolation::Bezier,
            };
            Keyframe {
                time: clock.at(key.frame),
                value: convert(&key.value),
                in_interpolation: Interpolation::Linear,
                out_interpolation: side,
                in_ease: Vec::new(),
                out_ease: Vec::new(),
                spatial: curved.then_some(Spatial {
                    in_tangent: into,
                    out_tangent: out,
                    continuous: false,
                    auto_bezier: false,
                }),
                continuous: false,
                auto_bezier: false,
                roving: false,
                progress: key.ease.clone(),
            }
        })
        .collect();
    Stream::Animated(made)
}

/// The handles of the path from `key` to `next`; none where they lie on the
/// line between the two, along which the player moves straight.
fn bent<'k>(key: &'k Key, next: Option<&Key>) -> Option<[&'k [f64]; 2]> {
    let [out, into] = key.bend.as_ref()?;
    let next = next?;
    let at = |raw: &Raw| [0, 1, 2].map(|i| part(raw, i, 0.0));
    let (from, to) = (at(&key.value), at(&next.value));
    let of = |handle: &[f64]| [0, 1, 2].map(|i| handle.get(i).copied().unwrap_or(0.0));
    let along: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
    let straight = [of(out), of(into)].iter().all(|handle| {
        let cross = [
            handle[1] * along[2] - handle[2] * along[1],
            handle[2] * along[0] - handle[0] * along[2],
            handle[0] * along[1] - handle[1] * along[0],
        ];
        cross.iter().all(|n| n.abs() < STRAIGHT)
    });
    let still = along.iter().all(|n| *n == 0.0);
    (!straight || still).then_some([out.as_slice(), into.as_slice()])
}

/// How far from zero the product of a handle and the way between two keys
/// may be for the handle to lie on it.
const STRAIGHT: f64 = 1e-3;
