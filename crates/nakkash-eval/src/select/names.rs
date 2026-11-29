//! The name closure (design §4 P4 rule 3, widened by G9 and G10): from the
//! names a change makes suspect, every item of the base that may behave
//! otherwise, as a fixed point.
//!
//! A name marks every item whose tokens name it. A marked item that others
//! use by name passes its own names on: a type, a `const` or `static`, a
//! `const fn` (which may run while compiling), a trait, a `use` (by the
//! names it binds), a `macro_rules!`, and code the model cannot see into
//! (by every name it holds). So a changed field reaches the functions
//! that name any type holding it, however deep. Derived impls have no
//! coverage of their own: they are part of their type, which reaches the
//! code that names it. A function is a leaf: its change reaches only the
//! frames that run it. An impl's header passes nothing on: its items name
//! its self type already. Matching tokens over-approximates name
//! resolution, so the closure only adds.

use std::collections::{BTreeSet, HashMap};

use serde::Serialize;

use crate::source::{Ident, Item, ItemKind, SourceIndex};

/// What the closure reached: items and opaque entries of the index, by
/// their place in it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Reached {
    /// Indices into [`SourceIndex::items`].
    pub items: BTreeSet<usize>,
    /// Indices into [`SourceIndex::unmodelled`].
    pub unmodelled: BTreeSet<usize>,
    /// Every name the closure followed.
    pub names: BTreeSet<Ident>,
}

/// How a marked item of each kind passes names on: `true` when it passes
/// the names it declares.
const PASSES_ON: &[(ItemKind, bool)] = &[
    (ItemKind::Fn, false),
    (ItemKind::Impl, false),
    (ItemKind::ConstFn, true),
    (ItemKind::Const, true),
    (ItemKind::Static, true),
    (ItemKind::Struct, true),
    (ItemKind::Enum, true),
    (ItemKind::Union, true),
    (ItemKind::Type, true),
    (ItemKind::Trait, true),
    (ItemKind::Use, true),
    (ItemKind::MacroRules, true),
    (ItemKind::ExternCrate, true),
];

/// Whether a marked `item` passes its declared names on.
fn passes_on(item: &Item) -> bool {
    (PASSES_ON.iter())
        .find(|(kind, _)| *kind == item.kind)
        .is_none_or(|(_, passes)| *passes)
}

/// Every item of `index` that `names` reach, closed under the names marked
/// items pass on.
pub fn close(names: &BTreeSet<Ident>, index: &SourceIndex) -> Reached {
    let mut items_by: HashMap<&Ident, Vec<usize>> = HashMap::new();
    for (at, item) in index.items.iter().enumerate() {
        for name in &item.names {
            items_by.entry(name).or_default().push(at);
        }
    }
    let mut opaque_by: HashMap<&Ident, Vec<usize>> = HashMap::new();
    for (at, entry) in index.unmodelled.iter().enumerate() {
        for name in &entry.names {
            opaque_by.entry(name).or_default().push(at);
        }
    }
    let mut reached = Reached {
        names: names.clone(),
        ..Reached::default()
    };
    let mut pending: Vec<Ident> = names.iter().cloned().collect();
    while let Some(name) = pending.pop() {
        let mut found = Vec::new();
        for &at in items_by.get(&name).into_iter().flatten() {
            let item = &index.items[at];
            if reached.items.insert(at) && passes_on(item) {
                found.extend(item.declares.names.iter().cloned());
            }
        }
        for &at in opaque_by.get(&name).into_iter().flatten() {
            if reached.unmodelled.insert(at) {
                found.extend(index.unmodelled[at].names.iter().cloned());
            }
        }
        for name in found {
            if reached.names.insert(name.clone()) {
                pending.push(name);
            }
        }
    }
    reached
}

#[cfg(test)]
#[path = "../../tests/unit/select/names.rs"]
mod tests;
