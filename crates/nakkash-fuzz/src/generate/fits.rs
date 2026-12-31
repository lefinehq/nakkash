//! Whether a key fits the layer drawn so far, by the format's tables and
//! the rows of [`forms`](super::forms): the layer property rows only a 3D
//! layer, a camera, a layer that plays content or one that rides an
//! outline may set (`Prop::DEPTH`, `Prop::CAMERA`, `Prop::PLAYED`,
//! `Prop::ALONG_PROGRESS`), the rows of lights by their kind and the
//! material of the 3D layers they shade (`Prop::LIGHT`, `Prop::MATERIAL`,
//! D159), a sphere's colour and radius (`Prop::SPHERE`, D160), a solid's
//! rows on a 3D `rect` or `shapes` layer (`Prop::SOLID`, D161), the keys only some
//! contents take (`ONLY_ON`), and a row's own needs, keys apart and
//! contents it is not drawn on.

use nakkash_format::light::LightKind;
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
    let light = light_kind(layer, content);
    // A sphere is always 3D, and its surface has a colour and a radius
    // (D160).
    let sphere = content == key::SPHERE;
    let deep =
        camera || sphere || light.is_some() || layer.get(key::THREE_D) == Some(&Value::Bool(true));
    let depth = deep || !Prop::DEPTH.contains(&prop);
    let takes = |kind: &LightKind| kind.takes(prop.name());
    let aims = camera || light.is_some_and(takes) || !Prop::CAMERA.contains(&prop);
    // A light takes the light rows of its kind, and no other layer any.
    let lights = match light {
        Some(kind) => !(Prop::LIGHT.contains(&prop) || Prop::AIM.contains(&prop)) || takes(kind),
        None => !Prop::LIGHT.contains(&prop) || (sphere && Prop::SPHERE.contains(&prop)),
    };
    // Lights shade the 3D layers that draw.
    let shaded = !Prop::MATERIAL.contains(&prop) || (deep && !camera && light.is_none());
    let plays = Prop::PLAYED
        .iter()
        .find(|(played, _)| *played == prop)
        .is_none_or(|(_, contents)| contents.contains(&content));
    // `along-progress` places a layer on the outline it rides (D158).
    let rides = prop != Prop::ALONG_PROGRESS || layer.contains_key(key::ALONG);
    // A solid is a 3D `rect`, `shapes` or `text` layer that rests `extrude`, with no
    // mask, finish or collapse (D161).
    let solid = !Prop::SOLID.contains(&prop)
        || (layer.get(key::THREE_D) == Some(&Value::Bool(true))
            && [key::RECT, key::SHAPES, key::TEXT].contains(&content)
            && (prop == Prop::EXTRUDE || layer.contains_key(Prop::EXTRUDE.name()))
            && ![key::MASK, key::FINISH, key::COLLAPSE]
                .iter()
                .any(|k| layer.contains_key(*k))
            && !sets(layer, &[Prop::ROLL]));
    // `roll` winds the box of a 3D layer that is no solid and is drawn
    // whole (D462).
    let rolled = prop != Prop::ROLL
        || (layer.get(key::THREE_D) == Some(&Value::Bool(true))
            && [key::RECT, key::IMAGE, key::VIDEO, key::COMP].contains(&content)
            && !layer.contains_key(key::COLLAPSE)
            && !sets(layer, &Prop::SOLID));
    // Only a sphere is swept (D489).
    let swept = sphere || !Prop::SWEEP.contains(&prop);
    depth && aims && swept && plays && rides && lights && shaded && solid && rolled
}

/// Whether the layer written as `layer` sets or animates one of `props`.
fn sets(layer: &Map<String, Value>, props: &[Prop]) -> bool {
    let anim = layer.get(key::ANIM).and_then(Value::as_object);
    props.iter().any(|prop| {
        layer.contains_key(prop.name()) || anim.is_some_and(|a| a.contains_key(prop.name()))
    })
}

/// The kind of light a layer of `content` written as `layer` is, if it is
/// a light.
fn light_kind(layer: &Map<String, Value>, content: &str) -> Option<&'static LightKind> {
    (content == key::LIGHT)
        .then(|| layer.get(key::LIGHT)?.as_str())
        .flatten()
        .and_then(nakkash_format::light::light_kind)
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
    // `falloff` only on a light whose kind fades.
    let fades =
        of.key != key::FALLOFF || light_kind(layer, content).is_some_and(|k| k.takes(of.key));
    // A solid's walls follow its drawing: no mask, finish or collapse.
    let unsolid =
        ![key::MASK, key::FINISH, key::COLLAPSE].contains(&of.key) || !sets(layer, &Prop::SOLID);
    // A rolled layer is drawn whole.
    let whole = of.key != key::COLLAPSE || !sets(layer, &[Prop::ROLL]);
    only && needs
        && fades
        && unsolid
        && whole
        && !of.not_on.contains(&content)
        && apart(of.key, layer)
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
