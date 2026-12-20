//! One change a reduction pass offers, and a set of them applied to a
//! scene, followed by the repair of what they leave dangling.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::pointer::{Pointer, Step};
use crate::refs::repair;
use crate::tree::tidy;

/// One change of a scene.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// Takes out what is at the place.
    Remove(Pointer),
    /// Puts a value at the place.
    Replace(Pointer, Value),
    /// Puts these values in place of the element of a list at the place.
    Splice(Pointer, Vec<Value>),
}

impl Edit {
    /// The place it changes.
    pub fn at(&self) -> &Pointer {
        match self {
            Edit::Remove(at) | Edit::Replace(at, _) | Edit::Splice(at, _) => at,
        }
    }

    /// Makes the change in `scene`; a place that is not there is left.
    fn apply(&self, scene: &mut Value) {
        match self {
            Edit::Remove(at) => {
                at.remove(scene);
            }
            Edit::Replace(at, value) => {
                at.replace(scene, value.clone());
            }
            Edit::Splice(at, values) => {
                let Some((list, Step::Index(index))) = at.split_last() else {
                    return;
                };
                if let Some(items) = list.get_mut(scene).and_then(Value::as_array_mut)
                    && *index < items.len()
                {
                    items.splice(*index..=*index, values.iter().cloned());
                }
            }
        }
    }
}

/// `base` with every edit of `edits` made but those `kept` names (by
/// index), from the greatest place down, then repaired and tidied.
pub fn apply_except(base: &Value, edits: &[Edit], kept: &BTreeSet<usize>) -> Value {
    let mut chosen: Vec<&Edit> = edits
        .iter()
        .enumerate()
        .filter(|(i, _)| !kept.contains(i))
        .map(|(_, edit)| edit)
        .collect();
    chosen.sort_by(|a, b| b.at().cmp(a.at()));
    let mut scene = base.clone();
    for edit in chosen {
        edit.apply(&mut scene);
    }
    repair(&mut scene);
    tidy(&mut scene);
    scene
}

#[cfg(test)]
#[path = "../../tests/unit/reduce/edit.rs"]
mod tests;
