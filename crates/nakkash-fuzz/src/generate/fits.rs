//! Whether a key fits the layer drawn so far, by the format's tables and
//! the rows of [`forms`](super::forms): the layer property rows only a 3D
//! layer, a camera, a layer that plays content or one that rides an
//! outline may set (`Prop::DEPTH`, `Prop::CAMERA`, `Prop::PLAYED`,
//! `Prop::ALONG_PROGRESS`), the keys only some
//! contents take (`ONLY_ON`), and a row's own needs, keys apart and
//! contents it is not drawn on.

use nakkash_format::preset::{PresetSpec, builtin_presets};
use nakkash_format::property::Prop;
use nakkash_format::shorthand::Behaviour;
use nakkash_format::{ONLY_ON, key};
use serde_json::{Map, Value};

use super::forms::{LAYER, Row, row};

/// Whether the layer property or component `name` may be set or animated
/// on a layer of `content` written as `layer`; a name no layer row has
/// fits, for the validation to judge.
pub fn property(name: &str, layer: &Map<String, Value>, content: &str) -> bool {
    let Some(prop) = Prop::named(name).or_else(|| component(name)) else {
        return true;
    };
    let camera = content == key::CAMERA;
    let deep = camera || layer.get(key::THREE_D) == Some(&Value::Bool(true));
    let depth = deep || !Prop::DEPTH.contains(&prop);
    let aims = camera || !Prop::CAMERA.contains(&prop);
    let plays = Prop::PLAYED
        .iter()
        .find(|(played, _)| *played == prop)
        .is_none_or(|(_, contents)| contents.contains(&content));
    // `along-progress` places a layer on the outline it rides (D158).
    let rides = prop != Prop::ALONG_PROGRESS || layer.contains_key(key::ALONG);
    depth && aims && plays && rides
}

/// Whether the item row `name` of `registry` may be set or animated on the
/// layer written as `layer`: a text animator's `z` moves its parts in depth,
/// which only a 3D layer has ([D114]), as a layer's own depth rows.
///
/// [D114]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D114-a-text-animator-moves-parts-in-depth-under-the-camera.md
pub fn item_property(
    registry: &'static nakkash_format::property::Registry,
    name: &str,
    layer: &Map<String, Value>,
) -> bool {
    let depth = std::ptr::eq(registry, &nakkash_format::item::ANIMATOR)
        && name == nakkash_format::item::props::ANIMATOR_Z.name();
    !depth || layer.get(key::THREE_D) == Some(&Value::Bool(true))
}

/// The layer property `name` is, or is a component of.
pub fn prop_of(name: &str) -> Option<Prop> {
    Prop::named(name).or_else(|| component(name))
}

/// The layer property whose component is `name`, such as `x`.
#[expect(
    clippy::manual_contains,
    reason = "`contains` takes a `&&'static str`, and `name` is borrowed"
)]
fn component(name: &str) -> Option<Prop> {
    Prop::all().find(|prop| prop.spec().components.iter().any(|c| *c == name))
}

/// Whether the preset `spec` moves only properties that fit the layer, and
/// none that the layer's entrance or exit already moves.
pub fn preset(spec: &PresetSpec, layer: &Map<String, Value>, content: &str) -> bool {
    let moved = moved(layer);
    spec.props.iter().all(|(target, _)| {
        property(target.prop.name(), layer, content) && !moved.contains(&target.prop)
    })
}

/// The properties the layer's entrance and exit move, read through the
/// format's own grammar of them.
pub fn moved(layer: &Map<String, Value>) -> Vec<Prop> {
    [key::IN, key::OUT]
        .iter()
        .filter_map(|key| layer.get(*key)?.as_str()?.parse::<Behaviour>().ok())
        .filter_map(|behaviour| {
            builtin_presets()
                .iter()
                .find(|(name, _)| *name == behaviour.preset)
        })
        .flat_map(|(_, spec)| spec.props.iter().map(|(target, _)| target.prop))
        .collect()
}

/// Whether the row `of` fits a layer of `content` written as `layer`.
pub fn key(of: &Row, layer: &Map<String, Value>, content: &str) -> bool {
    let only = ONLY_ON
        .iter()
        .find(|only| only.key == of.key)
        .is_none_or(|only| only.contents.contains(&content));
    let needs = of.needs.iter().all(|need| layer.contains_key(*need));
    only && needs && !of.not_on.contains(&content) && apart(of.key, layer)
}

/// Whether no key of `layer` is kept apart from `name`, or from the
/// property `name` is a component of, either way round.
pub fn apart(name: &str, layer: &Map<String, Value>) -> bool {
    let name: &str = match component(name) {
        Some(prop) => prop.name(),
        None => name,
    };
    #[expect(
        clippy::manual_contains,
        reason = "`contains` takes a `&&'static str`, and `b` is borrowed"
    )]
    let keeps =
        |a: &str, b: &str| row(&LAYER, a).is_some_and(|row| row.apart.iter().any(|k| *k == b));
    layer
        .keys()
        .all(|written| !keeps(written, name) && !keeps(name, written))
}

#[cfg(test)]
#[path = "../../tests/unit/generate/fits.rs"]
mod tests;
