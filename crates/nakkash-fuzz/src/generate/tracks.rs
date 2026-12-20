//! Tracks drawn from a registry: a few of its properties, or one of their
//! components, each keyed two to four times over the frames, now and then
//! with a curve named from the format's curve tables.

use nakkash_format::ValueType;
use nakkash_format::property::{PropertySpec, Registry};
use serde_json::{Map, Value, json};

use super::draw::{Place, curve_names};
use super::rng::Rng;
use super::{fits, values};

/// How often a key names a curve.
const CURVED: f64 = 0.4;

/// How often a track keys one component rather than the whole value.
const COMPONENT: f64 = 0.2;

/// Tracks of one to three of `registry`'s properties, each animated
/// whole or by one component, or none when none fits the layer at
/// `place`. The layer registry's rows are held to what the layer is
/// ([`fits::property`]).
pub fn anim(
    rng: &mut Rng,
    registry: &'static Registry,
    place: &Place,
) -> Option<Map<String, Value>> {
    let layer = std::ptr::eq(registry, &nakkash_format::property::LAYER);
    let moved = fits::moved(place.layer);
    let free = |spec: &PropertySpec| {
        let prop = nakkash_format::property::Prop::named(spec.name);
        fits::property(spec.name, place.layer, place.content)
            && prop.is_none_or(|prop| !moved.contains(&prop))
    };
    let mut rows: Vec<&PropertySpec> = registry
        .rows
        .iter()
        .filter(|spec| {
            if layer {
                free(spec)
            } else {
                fits::item_property(registry, spec.name, place.layer)
            }
        })
        .collect();
    let mut anim = Map::new();
    for _ in 0..rng.int(1, 3) {
        if rows.is_empty() {
            break;
        }
        let spec = rows.swap_remove(rng.below(rows.len()));
        let (name, track) = track(rng, spec, place);
        anim.insert(name, track);
    }
    (!anim.is_empty()).then_some(anim)
}

/// A track of `spec`, or of one of its components, and the key it is
/// written under.
fn track(rng: &mut Rng, spec: &PropertySpec, place: &Place) -> (String, Value) {
    let component = rng.pick(spec.components).filter(|_| rng.chance(COMPONENT));
    let mut frames: Vec<i64> = (0..rng.int(2, 4))
        .map(|_| rng.int(0, place.frames))
        .collect();
    frames.sort_unstable();
    frames.dedup();
    let corners = rng.int(3, 6);
    let keys: Vec<Value> = frames
        .into_iter()
        .map(|frame| {
            let value = match (component, spec.ty) {
                (Some(_), _) => values::number(rng, spec),
                (None, ValueType::Path) => Value::from(values::polygon(rng, place.extent, corners)),
                (None, _) => values::value(rng, spec, place.extent),
            };
            match rng.chance(CURVED) {
                true => json!([frame, value, curve(rng)]),
                false => json!([frame, value]),
            }
        })
        .collect();
    let name = component.copied().unwrap_or(spec.name);
    (name.to_owned(), Value::from(keys))
}

/// A curve's name: a named curve, or a shape of a family.
pub fn curve(rng: &mut Rng) -> String {
    let names = curve_names();
    rng.pick(&names)
        .cloned()
        .unwrap_or_else(|| "linear".to_owned())
}

#[cfg(test)]
#[path = "../../tests/unit/generate/tracks.rs"]
mod tests;
