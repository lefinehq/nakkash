//! Values drawn by a property's type and range, as a scene writes them: a
//! number, a point `[x, y]`, a colour `#RRGGBB`, path data, three angles.
//!
//! Most draws fall inside the range. A side the range leaves open is drawn
//! at a scale from a tenth to a few hundred away from the rest, on either
//! side, so a scale is as often 0.4 as 40 and a turn as often 3° as 300°.
//! About one draw in four is an edge the code may treat apart: an end of
//! the range, zero, the rest, or a hair inside an end. Nothing is drawn
//! outside the range: validation refuses such a value, so it would test
//! the validation and never reach the engine.

use nakkash_format::ValueType;
use nakkash_format::property::{PropertySpec, Rest};
use serde_json::Value;

use super::rng::Rng;

/// How often a draw is an edge.
const EDGE: f64 = 0.25;

/// The widest step from the rest on an open side: ten to this power.
const OPEN_DECADES: f64 = 2.6;

/// A hair inside an end.
const HAIR: f64 = 0.01;

/// A value of `spec`'s type and range; `extent` is the canvas, which paths
/// and places are drawn over.
pub fn value(rng: &mut Rng, spec: &PropertySpec, extent: (f64, f64)) -> Value {
    match spec.ty {
        ValueType::Number => number(rng, spec),
        ValueType::Point => point(rng, spec, extent),
        ValueType::Color => colour(rng),
        ValueType::Path => Value::from(path(rng, extent)),
        ValueType::Orientation => Value::from(vec![angle(rng), angle(rng), angle(rng)]),
    }
}

/// A number of `spec`'s range, or an edge of it, as JSON.
pub fn number(rng: &mut Rng, spec: &PropertySpec) -> Value {
    json(draw(rng, spec))
}

/// A number of `spec`'s range, or an edge of it.
pub fn draw(rng: &mut Rng, spec: &PropertySpec) -> f64 {
    let (lo, hi) = spec.range.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
    let rest = match &spec.rest {
        Rest::Value(nakkash_format::Value::Number(n)) => *n,
        Rest::Value(nakkash_format::Value::Point([x, _])) => *x,
        _ => 0.0,
    }
    .clamp(lo, hi);
    let n = match rng.chance(EDGE) {
        true => {
            let edges = [lo, hi, 0.0, rest, lo + HAIR, hi - HAIR];
            let finite: Vec<f64> = edges.into_iter().filter(|e| e.is_finite()).collect();
            *rng.pick(&finite).unwrap_or(&rest)
        }
        false => match (lo.is_finite(), hi.is_finite()) {
            (true, true) => lo + (hi - lo) * rng.unit(),
            (true, false) => lo + away(rng),
            (false, true) => hi - away(rng),
            (false, false) => match rng.chance(0.5) {
                true => rest + away(rng),
                false => rest - away(rng),
            },
        },
    };
    rounded(n).clamp(lo, hi)
}

/// A distance from a tenth to a few hundred, even in its logarithm.
fn away(rng: &mut Rng) -> f64 {
    10_f64.powf(-1.0 + (OPEN_DECADES + 1.0) * rng.unit())
}

/// A point: a place on the canvas when the property is a place, else
/// each component a number of the range.
fn point(rng: &mut Rng, spec: &PropertySpec, (w, h): (f64, f64)) -> Value {
    match spec.spatial {
        true => Value::from(vec![
            json(round2(w * rng.unit())),
            json(round2(h * rng.unit())),
        ]),
        false => Value::from(vec![number(rng, spec), number(rng, spec)]),
    }
}

/// A colour: one of the cube's eight corners, or any.
pub fn colour(rng: &mut Rng) -> Value {
    const CORNERS: [&str; 8] = [
        "#000000", "#FFFFFF", "#FF0000", "#00FF00", "#0000FF", "#FFFF00", "#00FFFF", "#FF00FF",
    ];
    match rng.chance(EDGE) {
        true => Value::from(*rng.pick(&CORNERS).unwrap_or(&CORNERS[0])),
        false => {
            let mut channel = || rng.int(0, 255);
            Value::from(format!(
                "#{:02X}{:02X}{:02X}",
                channel(),
                channel(),
                channel()
            ))
        }
    }
}

/// A closed polygon of three to six corners over the canvas, as path data.
pub fn path(rng: &mut Rng, extent: (f64, f64)) -> String {
    let corners = rng.int(3, 6);
    polygon(rng, extent, corners)
}

/// A closed polygon of `corners` corners over the canvas, as path data:
/// the keys of one track share their count, as the format requires.
pub fn polygon(rng: &mut Rng, (w, h): (f64, f64), corners: i64) -> String {
    let points: Vec<String> = (0..corners)
        .map(|_| {
            let x = nakkash_format::fmt_num(round2(w * rng.unit()));
            let y = nakkash_format::fmt_num(round2(h * rng.unit()));
            format!("{x},{y}")
        })
        .collect();
    format!("M{} Z", points.join(" L"))
}

/// An angle in degrees, from -180 to 180.
fn angle(rng: &mut Rng) -> Value {
    json(rounded(360.0 * rng.unit() - 180.0))
}

/// `n` as a person writes it: whole above 2, else to two decimals.
fn rounded(n: f64) -> f64 {
    match n.abs() > 2.0 {
        true => n.round(),
        false => round2(n),
    }
}

/// `n` to two decimals.
fn round2(n: f64) -> f64 {
    (n * 100.0).round() / 100.0
}

/// `n` as JSON: an integer when whole, so the scene reads as written.
pub fn json(n: f64) -> Value {
    match n.fract() == 0.0 && n.abs() < 1e15 {
        true => Value::from(n as i64),
        false => serde_json::Number::from_f64(n).map_or(Value::from(0), Value::Number),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/generate/values.rs"]
mod tests;
