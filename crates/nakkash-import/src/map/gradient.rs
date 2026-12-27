//! A gradient's colours become the `stop` items of its paint: the project
//! keeps colour stops and alpha stops apart, each pair of neighbours mixing
//! along a curve that passes half and half at their midpoint; the scene's
//! stops each hold a colour and an opacity and mix straight between. So the
//! stops are laid at every offset where either kind has one, and where a
//! midpoint is not halfway, at [`CURVE_STEPS`] steps along its span, which
//! follow the curve.
//!
//! The original mixes colour and opacity each on its own ([D447]), so a
//! gradient whose stops are not equally opaque says `mix: straight`.
//!
//! [D447]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D447-a-gradient-may-mix-colour-and-opacity-apart.md

use serde_json::{Map, Value as Json, json};

use super::Walk;
use super::items::{Out, Place, Sink};
use super::keys::{Convert, Written, track};
use super::report::Fate;
use crate::model::{Color, GradientStops, Keyframe, Property, Stream, Value};
use nakkash_format::item::{ItemKind, STOPS};

/// How many straight steps follow a span whose midpoint is not halfway: laid
/// where the curve bends, they stay within a level of 255 of it.
pub(super) const CURVE_STEPS: usize = 12;

/// How near a midpoint may come to an end of its span: the original keeps it
/// within 5 % and 95 %, and the curve through it is undefined at the ends.
const FURTHEST: f64 = 0.99;

/// One stop of the scene: where it lies, its colour and its opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Stop {
    /// Where it lies, 0 to 1.
    pub offset: f64,
    /// Its colour, red, green and blue.
    pub color: [f64; 3],
    /// Its opacity.
    pub opacity: f64,
}

/// One kind of the project's stops: where each lies, how it mixes with the
/// next, and its value.
struct Ramp<const N: usize> {
    /// Each stop's offset, midpoint and value, in the order of offsets.
    stops: Vec<(f64, f64, [f64; N])>,
}

impl<const N: usize> Ramp<N> {
    fn new(mut stops: Vec<(f64, f64, [f64; N])>) -> Self {
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ramp { stops }
    }

    /// The value just before `offset` and just after it, which differ only
    /// where two stops share the offset.
    fn at(&self, offset: f64) -> ([f64; N], [f64; N]) {
        (
            self.side(offset, |stop| stop < offset),
            self.side(offset, |stop| stop <= offset),
        )
    }

    /// The value at `offset` mixed from the last stop whose offset `left`
    /// takes to the next; before every stop, the first stop's. Without
    /// stops, every value is 1.
    fn side(&self, offset: f64, left: impl Fn(f64) -> bool) -> [f64; N] {
        let Some(from) = self.stops.iter().rposition(|stop| left(stop.0)) else {
            return self.stops.first().map_or([1.0; N], |stop| stop.2);
        };
        let a = self.stops[from];
        let Some(&b) = self.stops.get(from + 1) else {
            return a.2;
        };
        let span = b.0 - a.0;
        let t = match span > 0.0 {
            true => ((offset - a.0) / span).clamp(0.0, 1.0),
            false => 1.0,
        };
        let w = curve(t, a.1);
        std::array::from_fn(|i| a.2[i] + (b.2[i] - a.2[i]) * w)
    }

    /// The offsets where its value turns: its stops, and the steps along
    /// each span whose midpoint is not halfway.
    fn turns(&self) -> Vec<f64> {
        let mut turns: Vec<f64> = self.stops.iter().map(|stop| stop.0).collect();
        for pair in self.stops.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a.1 != 0.5 && b.0 > a.0 {
                let step = |k: usize| bend(k as f64 / CURVE_STEPS as f64, a.1);
                turns.extend((1..CURVE_STEPS).map(|k| a.0 + (b.0 - a.0) * step(k)));
            }
        }
        turns
    }
}

/// How far a span has mixed `t` of the way along it, whose midpoint is
/// `midpoint` ([D452]): a power that passes a half at the midpoint, counted
/// from the end the midpoint is further from. So the mix sets off or arrives
/// at the rate of the longer side, and a gradient turned round mixes the
/// same.
///
/// [D452]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D452-what-the-originals-own-frames-of-small-projects-settle.md
fn curve(t: f64, midpoint: f64) -> f64 {
    match midpoint {
        m if m < 0.5 => 1.0 - (1.0 - t).powf(power(1.0 - m)),
        m if m > 0.5 => t.powf(power(m)),
        _ => t,
    }
}

/// The power that takes `long`, the longer side of a midpoint, to a half.
fn power(long: f64) -> f64 {
    0.5f64.ln() / long.min(FURTHEST).ln()
}

/// Where the step `s` of the way through a span lies along it: closer
/// together where [`curve`] bends more, so that straight steps leave it
/// everywhere by as little.
fn bend(s: f64, midpoint: f64) -> f64 {
    match midpoint {
        m if m < 0.5 => 1.0 - (1.0 - s).powf(2.0 / power(1.0 - m)),
        m => s.powf(2.0 / power(m)),
    }
}

/// The colours and the alphas of `gradient`.
fn ramps(gradient: &GradientStops) -> (Ramp<3>, Ramp<1>) {
    let colors = gradient
        .colors
        .iter()
        .map(|s| (s.offset, s.midpoint, [s.color[0], s.color[1], s.color[2]]));
    let alphas = gradient
        .alphas
        .iter()
        .map(|s| (s.offset, s.midpoint, [s.alpha]));
    (Ramp::new(colors.collect()), Ramp::new(alphas.collect()))
}

/// The scene's stops for the project's `gradient`, in order of offset:
/// one at every offset where its colour or alpha turns, two where either
/// steps at an offset that two of its stops share.
pub(super) fn stops(gradient: &GradientStops) -> Vec<Stop> {
    let (colors, alphas) = ramps(gradient);
    let mut offsets: Vec<f64> = colors
        .turns()
        .into_iter()
        .chain(alphas.turns())
        .map(|offset| offset.clamp(0.0, 1.0))
        .collect();
    offsets.sort_by(f64::total_cmp);
    offsets.dedup();
    offsets
        .into_iter()
        .flat_map(|offset| {
            let (color_before, color_after) = colors.at(offset);
            let ([alpha_before], [alpha_after]) = alphas.at(offset);
            let before = Stop {
                offset,
                color: color_before,
                opacity: alpha_before,
            };
            let after = Stop {
                offset,
                color: color_after,
                opacity: alpha_after,
            };
            match before == after {
                true => vec![before],
                false => vec![before, after],
            }
        })
        .collect()
}

/// The stops of each key at the same offsets: each key's own when every
/// key has as many, so offsets move as the stops do; otherwise every key's
/// at every offset any key has a stop at.
fn matched(keys: &[Vec<Stop>], gradients: &[&GradientStops]) -> Vec<Vec<Stop>> {
    let count = keys.first().map_or(0, Vec::len);
    if keys.iter().all(|stops| stops.len() == count) {
        return keys.to_vec();
    }
    let mut offsets: Vec<f64> = keys.iter().flatten().map(|stop| stop.offset).collect();
    offsets.sort_by(f64::total_cmp);
    offsets.dedup();
    gradients
        .iter()
        .map(|gradient| {
            let (colors, alphas) = ramps(gradient);
            offsets
                .iter()
                .map(|&offset| Stop {
                    offset,
                    color: colors.at(offset).1,
                    opacity: alphas.at(offset).1[0],
                })
                .collect()
        })
        .collect()
}

/// The kind of a gradient stop.
fn stop_kind() -> &'static ItemKind {
    &STOPS[0]
}

impl Walk<'_> {
    /// Writes a gradient's colours, `property`, as the `stop` items of its
    /// paint, under the paint's kind key in `out`. Keyed colours key each
    /// stop's offset, colour and opacity at the same times.
    pub(super) fn put_stops(
        &mut self,
        name: &str,
        property: &Property,
        sink: Sink,
        out: &mut Out,
        place: &Place<'_>,
    ) {
        let gradient = |value: &Value| match value {
            Value::Gradient(stops) => Some(stops.as_ref().clone()),
            _ => None,
        };
        let (keys, gradients): (Option<&[Keyframe]>, Vec<GradientStops>) = match &property.value {
            Stream::Static(value) => (None, gradient(value).into_iter().collect()),
            Stream::Animated(keys) => (
                Some(keys),
                keys.iter()
                    .map(|key| gradient(&key.value))
                    .collect::<Option<_>>()
                    .unwrap_or_default(),
            ),
        };
        let per_key: Vec<Vec<Stop>> = gradients.iter().map(stops).collect();
        if per_key.is_empty() || per_key.iter().any(Vec::is_empty) {
            self.mapping.count(name, Fate::Unsupported);
            return self.mapping.unsupported(
                &place.at,
                "gradient colours laid out other than the import reads (drawn as nothing)",
            );
        }
        let refs: Vec<&GradientStops> = gradients.iter().collect();
        let per_key = matched(&per_key, &refs);
        let fades = |stops: &Vec<Stop>| stops.windows(2).any(|s| s[0].opacity != s[1].opacity);
        if per_key.iter().any(fades) {
            out.keys.insert("mix".into(), json!("straight"));
        }
        let count = per_key[0].len();
        let stop_sink = Sink {
            registry: stop_kind().registry,
            kind: Some(stop_kind()),
        };
        let items: Vec<Json> = (0..count)
            .map(|i| {
                let at = |f: fn(&Stop) -> Value| -> Vec<Value> {
                    per_key.iter().map(|stops| f(&stops[i])).collect()
                };
                let mut stop = Out::default();
                let rows: [(&str, Convert, Vec<Value>); 3] = [
                    (
                        "color",
                        Convert::Color,
                        at(|s| {
                            Value::Color(Color {
                                r: s.color[0],
                                g: s.color[1],
                                b: s.color[2],
                                a: 1.0,
                            })
                        }),
                    ),
                    ("offset", Convert::Number, at(|s| Value::Number(s.offset))),
                    ("opacity", Convert::Number, at(|s| Value::Number(s.opacity))),
                ];
                for (target, convert, values) in rows {
                    let json: Vec<Json> = values
                        .iter()
                        .map(|value| convert.value(value).unwrap_or(Json::Null))
                        .collect();
                    let still = json.windows(2).all(|pair| pair[0] == pair[1]);
                    let written = match (keys, still) {
                        (Some(keys), false) => track(keys, &json, convert, false, place.clock)
                            .unwrap_or_else(|| Written::Value(json[0].clone())),
                        _ => Written::Value(json[0].clone()),
                    };
                    super::items::insert(&mut stop, stop_sink, target, None, written, None);
                }
                let mut keys = Map::new();
                keys.insert(
                    stop_kind().name.into(),
                    stop.keys.remove("color").unwrap_or(Json::Null),
                );
                // A stop at its rest says so by leaving the key out.
                if stop.keys.get("opacity").and_then(Json::as_f64) == Some(1.0) {
                    stop.keys.remove("opacity");
                }
                keys.extend(stop.finish());
                Json::Object(keys)
            })
            .collect();
        let key = sink.kind.map_or("stops", |kind| kind.name);
        out.keys.insert(key.into(), Json::Array(items));
        self.mapping.count(name, Fate::Mapped);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/map/gradient.rs"]
mod tests;
