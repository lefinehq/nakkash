//! Values of the JSON: numbers, whatever way an exporter wrote them, paths,
//! and properties, still or keyed.

use serde_json::{Map, Value as Json};

use super::model::{Key, Property, Raw, Track};
use crate::model::{Path, Vertex};

/// The largest number kept, either way: far past any place on a canvas, and
/// small enough that no sum or product of a few is infinite.
const LARGEST: f64 = 1e9;

/// The number `json` is. Exporters also write numbers as text and flags as
/// either.
pub(super) fn number(json: &Json) -> Option<f64> {
    let number = match json {
        Json::Number(number) => number.as_f64()?,
        Json::Bool(on) => f64::from(u8::from(*on)),
        Json::String(text) => text.trim().parse().ok()?,
        _ => return None,
    };
    number.is_finite().then(|| number.clamp(-LARGEST, LARGEST))
}

/// The numbers of `json`, one or a list of them; none when one is no number.
pub(super) fn numbers(json: &Json) -> Option<Vec<f64>> {
    match json {
        Json::Array(list) => list.iter().map(number).collect(),
        one => Some(vec![number(one)?]),
    }
}

/// The first two numbers of a list, 0 where it has none.
fn pair(json: Option<&Json>) -> [f64; 2] {
    let at = |i: usize| json.and_then(|j| j.get(i)).and_then(number).unwrap_or(0.0);
    [at(0), at(1)]
}

/// The path of `json`: its points and the handles of each, from the point.
/// `closed` says whether it closes where the file keeps that elsewhere.
pub(super) fn path(json: &Json, closed: Option<bool>) -> Option<Path> {
    // Keys hold it in a list of one.
    let json = match json {
        Json::Array(list) => list.first()?,
        other => other,
    };
    let points = json.get("v")?.as_array()?;
    let handle = |key: &str, i: usize| pair(json.get(key).and_then(|list| list.get(i)));
    Some(Path {
        closed: closed.unwrap_or_else(|| flag(json.get("c"))),
        vertices: points
            .iter()
            .enumerate()
            .map(|(i, point)| Vertex {
                point: pair(Some(point)),
                in_tangent: handle("i", i),
                out_tangent: handle("o", i),
            })
            .collect(),
    })
}

/// `path`, whose handles were read as offsets but are places of their own.
pub(super) fn from_places(mut path: Path) -> Path {
    for vertex in &mut path.vertices {
        let [x, y] = vertex.point;
        let offset = |[at_x, at_y]: [f64; 2]| [at_x - x, at_y - y];
        vertex.in_tangent = offset(vertex.in_tangent);
        vertex.out_tangent = offset(vertex.out_tangent);
    }
    path
}

/// Whether `json` is there and says yes.
pub(super) fn flag(json: Option<&Json>) -> bool {
    json.and_then(number).is_some_and(|number| number != 0.0)
}

/// What the values of a property are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Of {
    /// Numbers.
    Numbers,
    /// The channels of a colour from 0 to 255, as old files have them.
    Levels,
    /// A path, and whether it closes where the file keeps that elsewhere.
    Path(Option<bool>),
}

impl Of {
    /// The value `json` is.
    fn value(self, json: &Json) -> Option<Raw> {
        match self {
            Of::Numbers => numbers(json).map(Raw::Numbers),
            Of::Levels => {
                let levels = numbers(json)?;
                let shares = levels.into_iter().map(|level| level / 255.0);
                Some(Raw::Numbers(shares.collect()))
            }
            Of::Path(closed) => path(json, closed).map(Raw::Path),
        }
    }
}

/// The property of `object`, whose values are `of` a kind: its value and
/// its expression, or `None` when it has no value that reads.
pub(super) fn property(object: &Map<String, Json>, of: Of) -> Option<Property> {
    let value = object.get("k")?;
    let keyed = |list: &[Json]| {
        list.first()
            .and_then(Json::as_object)
            .is_some_and(|first| first.contains_key("t"))
    };
    let value = match value {
        Json::Array(list) if keyed(list) => match keys(list, of) {
            keys if keys.is_empty() => return None,
            keys => Track::Keys(keys),
        },
        still => Track::Still(of.value(still)?),
    };
    let expression = object
        .get("x")
        .and_then(Json::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned);
    Some(Property {
        value,
        expression,
        slot: None,
    })
}

/// The keys of `list`. A span ends at the value of its next key, or at the
/// one an old file keeps with the key it starts at.
fn keys(list: &[Json], of: Of) -> Vec<Key> {
    let mut keys: Vec<Key> = Vec::with_capacity(list.len());
    let mut ends: Option<Raw> = None;
    for json in list {
        let Some(frame) = json.get("t").and_then(number) else {
            continue;
        };
        let own = json.get("s").and_then(|json| of.value(json));
        let end = json.get("e").and_then(|json| of.value(json));
        let Some(value) = own.or(ends) else {
            ends = end;
            continue;
        };
        ends = end.or_else(|| Some(value.clone()));
        let handle = |key: &str| {
            json.get(key)
                .and_then(numbers)
                .filter(|handle| handle.iter().any(|n| *n != 0.0))
        };
        let bend = match (handle("to"), handle("ti")) {
            (None, None) => None,
            (out, into) => Some([out.unwrap_or_default(), into.unwrap_or_default()]),
        };
        keys.push(Key {
            frame,
            value,
            hold: flag(json.get("h")),
            ease: ease(json),
            bend,
        });
    }
    keys
}

/// The cubics of the key `json`, one for each dimension it gives.
fn ease(json: &Json) -> Vec<[f64; 4]> {
    let side = |side: &str, axis: &str| {
        json.get(side)
            .and_then(|side| side.get(axis))
            .and_then(numbers)
            .unwrap_or_default()
    };
    let parts = [
        side("o", "x"),
        side("o", "y"),
        side("i", "x"),
        side("i", "y"),
    ];
    let most = parts.iter().map(Vec::len).max().unwrap_or(0);
    if parts.iter().any(Vec::is_empty) {
        return Vec::new();
    }
    (0..most.min(4))
        .map(|dim| {
            let [x1, y1, x2, y2] = [0, 1, 2, 3].map(|part: usize| {
                let part = &parts[part];
                part.get(dim).or(part.last()).copied().unwrap_or(0.0)
            });
            // A share of the time lies within the span.
            [x1.clamp(0.0, 1.0), y1, x2.clamp(0.0, 1.0), y2]
        })
        .collect()
}

#[cfg(test)]
#[path = "../../tests/unit/lottie/value.rs"]
mod tests;
