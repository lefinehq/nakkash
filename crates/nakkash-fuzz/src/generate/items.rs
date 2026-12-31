//! Items drawn from the format's item tables: a list of the kinds its key
//! holds, ordered and counted by [`ROLES`], each item with its primary
//! value, some of its properties and settings, the layer it reads, and now
//! and then a track.
//!
//! A shape group's list reads as a person writes one: outlines, then what
//! changes them, then the paints that draw them, then a repeater; a group
//! nests a list of its own. A kind that reads a sound is not drawn, since
//! no scene of the generator has one; a kind that reads another layer is
//! drawn only where a layer before it can be named.

use nakkash_format::item::{ItemKind, Primary, Reads, Role};
use serde_json::{Map, Value, json};

use super::draw::Place;
use super::rng::Rng;
use super::{fits, tracks, values};
use crate::tree::ITEM_LISTS;

/// The roles in the order a list holds them, with how many items of each
/// a list draws, from and to.
pub const ROLES: [(Role, i64, i64); 15] = [
    (Role::Group, 0, 1),
    (Role::Geometry, 1, 3),
    (Role::Modifier, 0, 1),
    (Role::Paint, 1, 2),
    (Role::Repeater, 0, 1),
    (Role::Effect, 1, 3),
    (Role::Clock, 0, 1),
    (Role::Mask, 1, 2),
    (Role::Under, 0, 1),
    (Role::Over, 0, 1),
    (Role::Animator, 1, 2),
    (Role::Selector, 1, 2),
    (Role::Gradient, 0, 0),
    (Role::Stop, 2, 3),
    (Role::Pin, 1, 3),
];

/// How deep groups nest.
pub const DEPTH: usize = 2;

/// How often an item writes each of its properties and settings.
const SET: f64 = 0.25;

/// How often an item animates.
const ANIMATED: f64 = 0.2;

/// The items of the list `key` holds, or none when no kind of it can be
/// drawn at `place`.
pub fn list(rng: &mut Rng, key: &str, place: &Place) -> Option<Vec<Value>> {
    let (_, kinds) = ITEM_LISTS.iter().find(|(list, _)| *list == key)?;
    let items = of(rng, kinds, place);
    (!items.is_empty()).then_some(items)
}

/// Items of `kinds`, by [`ROLES`]; at least one when any kind can be drawn.
pub fn of(rng: &mut Rng, kinds: &'static [ItemKind], place: &Place) -> Vec<Value> {
    let usable: Vec<&'static ItemKind> = kinds.iter().filter(|k| usable(k, place)).collect();
    let mut items = Vec::new();
    for (role, from, to) in ROLES {
        let of_role: Vec<&'static ItemKind> =
            usable.iter().copied().filter(|k| k.role == role).collect();
        if of_role.is_empty() {
            continue;
        }
        for _ in 0..rng.int(from, to) {
            if let Some(kind) = rng.pick(&of_role) {
                items.push(item(rng, kind, place));
            }
        }
    }
    if items.is_empty()
        && let Some(kind) = rng.pick(&usable)
    {
        items.push(item(rng, kind, place));
    }
    items
}

/// Whether `kind` can be drawn at `place`.
pub fn usable(kind: &ItemKind, place: &Place) -> bool {
    let reads = match kind.input {
        Some(input) => input.reads != Reads::Sound && !place.earlier.is_empty(),
        None => true,
    };
    let nests = matches!(kind.primary, Primary::Items(_)) && kind.role == Role::Group;
    reads && (!nests || place.depth < DEPTH)
}

/// One item of `kind`.
pub fn item(rng: &mut Rng, kind: &'static ItemKind, place: &Place) -> Value {
    let mut item = Map::new();
    let primary = match kind.primary {
        Primary::Items(kinds) => {
            let inner = Place {
                depth: place.depth + 1,
                ..place.clone()
            };
            Value::from(of(rng, kinds, &inner))
        }
        Primary::Property(name) => kind
            .registry
            .rows
            .iter()
            .find(|spec| spec.name == name)
            .map_or(Value::Null, |spec| values::value(rng, spec, place.extent)),
        Primary::Setting(name) => kind
            .settings
            .iter()
            .find(|s| s.name == name)
            .and_then(|s| rng.pick(s.choices))
            .map_or(Value::Null, |choice| json!(choice)),
    };
    item.insert(kind.name.to_owned(), primary);
    let is_primary = |name: &str| match kind.primary {
        Primary::Property(p) | Primary::Setting(p) => p == name,
        Primary::Items(_) => false,
    };
    let fits = |name: &str| fits::item_property(kind.registry, name, place.layer);
    for spec in kind
        .registry
        .rows
        .iter()
        .filter(|s| !is_primary(s.name) && fits(s.name))
    {
        if rng.chance(SET) {
            item.insert(spec.name.to_owned(), values::value(rng, spec, place.extent));
        }
    }
    for setting in kind.settings.iter().filter(|s| !is_primary(s.name)) {
        if let Some(choice) = rng.pick(setting.choices).filter(|_| rng.chance(SET)) {
            item.insert(setting.name.to_owned(), json!(choice));
        }
    }
    if let Some(input) = kind.input
        && let Some(id) = rng.pick(place.earlier)
    {
        item.insert(input.key.to_owned(), json!(id));
    }
    if rng.chance(ANIMATED)
        && let Some(anim) = tracks::anim(rng, kind.registry, place)
    {
        item.insert(nakkash_format::key::ANIM.to_owned(), Value::Object(anim));
    }
    Value::Object(item)
}

#[cfg(test)]
#[path = "../../tests/unit/generate/items.rs"]
mod tests;
