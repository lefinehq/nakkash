//! What refers to what in a scene, from the format's tables, and the repair
//! that follows a removal, so a candidate stays a scene.
//!
//! Each [`Reference`] row names where a reference is written and what it
//! names; [`repair`] drops every reference whose referent is gone, the way
//! the format reads its absence, until none is left:
//!
//! - a layer's `parent` and `matte` name a layer of its own list: without
//!   it the layer keeps its own transform, or shows unmatted, so the key
//!   goes;
//! - a layer's `duck` names layers of its own list: without one of them
//!   the key goes, and the sound keeps its own level;
//! - a layer's `comp` names a composition: an instance of a composition
//!   that is gone draws nothing, so the layer goes;
//! - an item kind's `input` and `pivots` keys name layers of its layer's
//!   list, and its `outline` key one of its layer's masks: an effect that
//!   reads what is gone goes;
//! - an instance's `overrides` name its composition's slots (`$name`): an
//!   override of a slot that is gone goes.
//!
//! Removing a layer can strand the layers that named it, so the repair
//! runs to a fixed point.

use std::collections::BTreeSet;
use std::str::FromStr;

use nakkash_format::item::CORNER_SUFFIXES;
use nakkash_format::shorthand::{Duck, Matte};
use nakkash_format::{ItemKind, key};
use serde_json::{Map, Value};

use crate::pointer::Pointer;
use crate::tree::{NodeKind, under_layer};

/// Where a reference is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    /// A layer key naming a layer of its list by id.
    LayerKey(&'static str),
    /// A layer's `matte`, its shorthand naming a layer of its list.
    Matte,
    /// A layer's `duck`, its shorthand naming layers of its list.
    Duck,
    /// A layer's `comp`, naming a composition.
    Instance,
    /// An item kind's `input` key, naming a layer of its layer's list.
    Input,
    /// An item kind's `pivots` key: a pivot whose corners are layers of
    /// the list, or four layers of it.
    Pivots,
    /// An item kind's `outline` key, naming a mask of its layer by id.
    Outline,
    /// An instance's overrides, each naming a slot of its composition.
    Override,
}

/// What follows when a reference's referent is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repair {
    /// The key goes: the object reads its absence.
    DropKey,
    /// The item that holds it goes.
    DropItem,
    /// The layer that holds it goes.
    DropLayer,
}

/// One kind of reference: where it is written and how it is repaired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reference {
    /// Where.
    pub site: Site,
    /// What a dangling one becomes.
    pub repair: Repair,
}

/// Every kind of reference a scene holds.
pub const REFERENCES: [Reference; 8] = [
    Reference {
        site: Site::LayerKey(key::PARENT),
        repair: Repair::DropKey,
    },
    Reference {
        site: Site::Matte,
        repair: Repair::DropKey,
    },
    Reference {
        site: Site::Duck,
        repair: Repair::DropKey,
    },
    Reference {
        site: Site::Instance,
        repair: Repair::DropLayer,
    },
    Reference {
        site: Site::Input,
        repair: Repair::DropItem,
    },
    Reference {
        site: Site::Pivots,
        repair: Repair::DropItem,
    },
    Reference {
        site: Site::Outline,
        repair: Repair::DropItem,
    },
    Reference {
        site: Site::Override,
        repair: Repair::DropKey,
    },
];

/// What the referents of one list of layers are.
struct Scope<'s> {
    /// The ids of the list's layers.
    layers: BTreeSet<&'s str>,
    /// The ids of the scene's compositions.
    comps: BTreeSet<&'s str>,
}

/// One dangling reference: what to take out.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Dangling {
    /// The place to take out: the key, the item or the layer.
    pub at: Pointer,
}

/// Drops every reference of `scene` whose referent is gone, as [`REFERENCES`]
/// says, until none is left. Returns how many places it took out.
pub fn repair(scene: &mut Value) -> usize {
    let mut removed = 0;
    loop {
        let mut found = dangling(scene);
        if found.is_empty() {
            return removed;
        }
        // From the greatest place down, a container before what it holds
        // is never reached first, and indices below stay where they are.
        found.sort();
        found.dedup();
        let outer: Vec<Dangling> = found
            .iter()
            .filter(|d| !found.iter().any(|o| o.at != d.at && o.at.contains(&d.at)))
            .cloned()
            .collect();
        for d in outer.iter().rev() {
            d.at.remove(scene);
            removed += 1;
        }
    }
}

/// Every dangling reference of `scene`.
pub fn dangling(scene: &Value) -> Vec<Dangling> {
    let comps: BTreeSet<&str> = scene
        .get(key::COMPS)
        .and_then(Value::as_object)
        .map(|comps| comps.keys().map(String::as_str).collect())
        .unwrap_or_default();
    let lists: Vec<Pointer> = std::iter::once(Pointer::root().key(key::LAYERS))
        .chain(
            comps
                .iter()
                .map(|id| Pointer::root().key(key::COMPS).key(id).key(key::LAYERS)),
        )
        .collect();
    lists
        .iter()
        .filter_map(|list| {
            list.get(scene)
                .and_then(Value::as_array)
                .map(|layers| (list, layers))
        })
        .flat_map(|(list, layers)| {
            let scope = Scope {
                layers: layers
                    .iter()
                    .filter_map(|l| l.get(key::ID)?.as_str())
                    .collect(),
                comps: comps.clone(),
            };
            layers
                .iter()
                .enumerate()
                .flat_map(|(i, layer)| layer_dangling(scene, layer, &list.index(i), &scope))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The dangling references of one layer and its items.
/// The ids of the layers `layer`, at `at`, names: its parent and matte,
/// its items' inputs and pivots, as [`REFERENCES`] lists them.
pub fn layers_named(scene: &Value, layer: &Value, at: &Pointer) -> Vec<String> {
    REFERENCES
        .iter()
        .filter(|r| {
            matches!(
                r.site,
                Site::LayerKey(_) | Site::Matte | Site::Duck | Site::Input | Site::Pivots
            )
        })
        .flat_map(|r| sites(scene, layer, at, r.site))
        .flat_map(|(_, names)| names)
        .collect()
}

fn layer_dangling(scene: &Value, layer: &Value, at: &Pointer, scope: &Scope<'_>) -> Vec<Dangling> {
    REFERENCES
        .iter()
        .flat_map(|reference| {
            sites(scene, layer, at, reference.site)
                .into_iter()
                .filter(|(_, named)| {
                    !named
                        .iter()
                        .all(|n| resolves(scene, layer, scope, reference.site, n))
                })
                .map(|(holder, _)| Dangling { at: holder })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Every place `site` is written in `layer`: the place a repair takes out
/// (as its row says) and the names written there.
fn sites(scene: &Value, layer: &Value, at: &Pointer, site: Site) -> Vec<(Pointer, Vec<String>)> {
    let text = |key: &str| layer.get(key).and_then(Value::as_str).map(str::to_owned);
    match site {
        Site::LayerKey(name) => text(name)
            .map(|id| (at.key(name), vec![id]))
            .into_iter()
            .collect(),
        Site::Matte => text(key::MATTE)
            .and_then(|written| Matte::from_str(&written).ok())
            .map(|matte| (at.key(key::MATTE), vec![matte.layer]))
            .into_iter()
            .collect(),
        Site::Duck => text(key::DUCK)
            .and_then(|written| Duck::from_str(&written).ok())
            .map(|duck| (at.key(key::DUCK), duck.under))
            .into_iter()
            .collect(),
        Site::Instance => text(key::COMP)
            .map(|id| (at.clone(), vec![id]))
            .into_iter()
            .collect(),
        Site::Override => overrides(layer)
            .map(|names| {
                names
                    .into_iter()
                    .map(|(k, slot)| (at.key(key::OVERRIDES).key(&k), vec![slot]))
                    .collect()
            })
            .unwrap_or_default(),
        Site::Input | Site::Pivots | Site::Outline => items_of(layer, at)
            .into_iter()
            .filter_map(|(item_at, kind)| {
                let item = item_at.get(scene)?.as_object()?;
                let named = item_names(item, kind, site)?;
                Some((item_at, named))
            })
            .collect(),
    }
}

/// The overrides of an instance: each key, and the slot it names.
fn overrides(layer: &Value) -> Option<Vec<(String, String)>> {
    let map = layer.get(key::OVERRIDES)?.as_object()?;
    Some(
        map.keys()
            .filter_map(|k| k.strip_prefix('$').map(|slot| (k.clone(), slot.to_owned())))
            .collect(),
    )
}

/// The names an item writes at `site`, if its kind has such a key and the
/// item sets it.
fn item_names(item: &Map<String, Value>, kind: &ItemKind, site: Site) -> Option<Vec<String>> {
    let written = |key: Option<&str>| key.and_then(|k| item.get(k));
    match site {
        Site::Input => written(kind.input.map(|input| input.key))?
            .as_str()
            .map(|id| vec![id.to_owned()]),
        Site::Outline => written(kind.outline)?
            .as_str()
            .map(|id| vec![id.to_owned()]),
        Site::Pivots => match written(kind.pivots)? {
            Value::String(id) => Some(
                CORNER_SUFFIXES
                    .iter()
                    .map(|s| format!("{id}-{s}"))
                    .collect(),
            ),
            Value::Array(ids) => ids
                .iter()
                .map(|id| id.as_str().map(str::to_owned))
                .collect(),
            _ => None,
        },
        Site::LayerKey(_) | Site::Matte | Site::Duck | Site::Instance | Site::Override => None,
    }
}

/// Every item of `layer`, nested ones too, with its place and kind.
fn items_of(layer: &Value, at: &Pointer) -> Vec<(Pointer, &'static ItemKind)> {
    under_layer(layer, at)
        .into_iter()
        .filter_map(|node| match node.kind {
            NodeKind::Item(kind) => Some((node.at, kind)),
            _ => None,
        })
        .collect()
}

/// Whether `name`, written at `site` of `layer`, names something there.
fn resolves(scene: &Value, layer: &Value, scope: &Scope<'_>, site: Site, name: &str) -> bool {
    match site {
        Site::LayerKey(_) | Site::Matte | Site::Duck | Site::Input | Site::Pivots => {
            scope.layers.contains(name)
        }
        Site::Instance => scope.comps.contains(name),
        Site::Outline => mask_ids(layer).contains(name),
        Site::Override => layer
            .get(key::COMP)
            .and_then(Value::as_str)
            .and_then(|comp| {
                scene
                    .get(key::COMPS)?
                    .get(comp)?
                    .get(key::SLOTS)?
                    .as_object()
            })
            .is_some_and(|slots| slots.contains_key(name)),
    }
}

/// The ids of a layer's masks.
fn mask_ids(layer: &Value) -> BTreeSet<&str> {
    layer
        .get(key::MASK)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|mask| mask.get(key::ID)?.as_str())
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/refs.rs"]
mod tests;
