//! An instance flattened into the list it sits in: its composition's layers
//! moved into the instance's list under a pivot that carries the
//! instance's transform, so a reduction can take out the composition and
//! keep only the layers it needs.
//!
//! The pivot keeps the instance's id, its parent, its `at`, the properties
//! of the layer registry it sets and their tracks; its anchor is the
//! instance's, which rests at the centre of the composition's box, so a
//! layer at the composition's `(x, y)` lands where the instance drew it.
//! The composition's layers take ids prefixed by the instance's, and so do
//! the layers their `parent`, `matte`, and items' `input` and `pivots`
//! name; a layer with no parent takes the pivot.
//!
//! What the instance did as a whole is not kept: its composition's canvas
//! no longer clips, its background and time are the list's, and its
//! effects, masks and blend mode go. The predicate decides whether the bug
//! survives that; a composition with slots is left, as its layers read
//! values the list does not have.

use std::collections::BTreeSet;
use std::str::FromStr;

use nakkash_format::property::{LAYER, Prop};
use nakkash_format::shorthand::Matte;
use nakkash_format::{Document, key};
use serde_json::{Map, Value};

use super::edit::Edit;
use crate::pointer::Pointer;
use crate::tree::{NodeKind, under_layer};

/// The keys of an instance its pivot keeps besides the registry's
/// properties: what places it and what it is.
const PIVOT_KEEPS: [&str; 4] = [key::ID, key::PARENT, key::AT, key::ANIM];

/// The flattening of every instance of `scene` whose composition has no
/// slots, as one splice each. `document` is `scene` read.
pub fn flattenings(scene: &Value, document: &Document) -> Vec<Edit> {
    let comps = scene.get(key::COMPS).and_then(Value::as_object);
    let lists = std::iter::once(Pointer::root().key(key::LAYERS)).chain(
        comps
            .into_iter()
            .flat_map(|comps| comps.keys())
            .map(|id| Pointer::root().key(key::COMPS).key(id).key(key::LAYERS)),
    );
    lists
        .filter_map(|list| Some((list.get(scene)?.as_array()?.clone(), list)))
        .flat_map(|(layers, list)| {
            let ids: BTreeSet<String> = layers
                .iter()
                .filter_map(|l| l.get(key::ID)?.as_str().map(str::to_owned))
                .collect();
            layers
                .iter()
                .enumerate()
                .filter_map(|(i, layer)| {
                    let values = flatten(scene, document, layer, &ids)?;
                    Some(Edit::Splice(list.index(i), values))
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The layers an instance flattens to, its composition's then its pivot;
/// none for a layer that is not an instance, or whose composition has
/// slots or is not there.
fn flatten(
    scene: &Value,
    document: &Document,
    layer: &Value,
    ids: &BTreeSet<String>,
) -> Option<Vec<Value>> {
    let instance = layer.as_object()?;
    let comp_id = instance.get(key::COMP)?.as_str()?;
    let comp = scene.get(key::COMPS)?.get(comp_id)?;
    if comp.get(key::SLOTS).is_some() {
        return None;
    }
    let size = document.scene().comp(comp_id)?.size;
    let pivot_id = instance.get(key::ID)?.as_str()?;
    let prefix = |id: &str| unique(&format!("{pivot_id}-{id}"), ids);
    let mut inner: Vec<Value> = comp.get(key::LAYERS)?.as_array()?.clone();
    for child in &mut inner {
        rename(child, &prefix, pivot_id);
    }
    inner.push(Value::Object(pivot(instance, size)));
    Some(inner)
}

/// The pivot an instance becomes.
fn pivot(instance: &Map<String, Value>, size: nakkash_format::units::Size) -> Map<String, Value> {
    let registry = |key: &str| LAYER.prop(key).is_some();
    let mut out: Map<String, Value> = instance
        .iter()
        .filter(|(k, _)| PIVOT_KEEPS.contains(&k.as_str()) || registry(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if let Some(Value::Object(tracks)) = out.get_mut(key::ANIM) {
        tracks.retain(|name, _| registry(name));
    }
    out.entry(Prop::ANCHOR.name()).or_insert_with(|| {
        Value::from(vec![
            f64::from(size.width) / 2.0,
            f64::from(size.height) / 2.0,
        ])
    });
    out.insert(key::PIVOT.to_owned(), Value::Bool(true));
    out
}

/// Renames a composition's layer and what it names into the instance's
/// list: its id, parent (the pivot when it has none), matte and its items'
/// layer references.
fn rename(layer: &mut Value, prefix: &impl Fn(&str) -> String, pivot: &str) {
    let snapshot = layer.clone();
    let Some(obj) = layer.as_object_mut() else {
        return;
    };
    if let Some(Value::String(id)) = obj.get_mut(key::ID) {
        *id = prefix(id);
    }
    let parent = match obj.get(key::PARENT).and_then(Value::as_str) {
        Some(parent) => prefix(parent),
        None => pivot.to_owned(),
    };
    obj.insert(key::PARENT.to_owned(), Value::from(parent));
    if let Some(matte) = obj
        .get(key::MATTE)
        .and_then(Value::as_str)
        .and_then(|m| Matte::from_str(m).ok())
    {
        obj.insert(
            key::MATTE.to_owned(),
            Value::from(format!("{} {}", prefix(&matte.layer), matte.mode.name())),
        );
    }
    for node in under_layer(&snapshot, &Pointer::root()) {
        let NodeKind::Item(kind) = node.kind else {
            continue;
        };
        let Some(item) = node.at.get_mut(layer).and_then(Value::as_object_mut) else {
            continue;
        };
        if let Some(Value::String(id)) = kind.input.and_then(|input| item.get_mut(input.key)) {
            *id = prefix(id);
        }
        match kind.pivots.and_then(|key| item.get_mut(key)) {
            Some(Value::String(id)) => *id = prefix(id),
            Some(Value::Array(ids)) => ids.iter_mut().for_each(|id| {
                if let Value::String(id) = id {
                    *id = prefix(id);
                }
            }),
            _ => {}
        }
    }
}

/// `id`, or `id` with the first number after it that no layer of the list
/// takes.
fn unique(id: &str, ids: &BTreeSet<String>) -> String {
    match ids.contains(id) {
        false => id.to_owned(),
        true => (2..)
            .map(|n| format!("{id}-{n}"))
            .find(|candidate| !ids.contains(candidate))
            .unwrap_or_else(|| id.to_owned()),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/reduce/flatten.rs"]
mod tests;
