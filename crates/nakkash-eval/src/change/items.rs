//! What differs between the source models of two trees, on one platform:
//! items, matched by their [`ItemKey`] and compared by their token digests;
//! module declarations; and code the model cannot see into.
//!
//! An item whose `cfg` is false on the platform is not compiled there, so
//! it is in neither model ([`Presence::Absent`]). One whose `cfg` cannot be
//! told on the platform, under a `cfg` of the platform's sort, is
//! [`Presence::Unknown`]: a change to it is judged as one to every frame.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::source::cfg::{Known, Truth};
use crate::source::{
    CfgKind, Ident, Item, ItemKey, ModuleDecl, Reason, SourceIndex, TokenDigest, Unmodelled,
};

/// Whether an item is compiled on a platform, as its `cfg`s say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    /// It is not compiled there.
    Absent,
    /// It is compiled there, with attributes the platform decides.
    Compiled,
    /// It is under a `cfg` of the platform's sort that the platform does
    /// not decide.
    Unknown,
}

/// Whether `item` is compiled on the platform `known` describes.
pub fn presence(item: &Item, known: Known) -> Presence {
    let compiled = known.all(&item.conditions);
    let attributes = (item.attr_conditions.iter()).all(|cfg| known.eval(cfg) != Truth::Unknown);
    match (compiled, attributes, item.cfg) {
        (Truth::False, ..) => Presence::Absent,
        (_, _, Some(CfgKind::Platform)) if compiled == Truth::Unknown || !attributes => {
            Presence::Unknown
        }
        _ => Presence::Compiled,
    }
}

/// How an item differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemChangeKind {
    /// Both trees have it, with other tokens; `signature` when a
    /// function's signature or attributes differ too.
    Changed {
        /// A function's signature or attributes differ.
        signature: bool,
    },
    /// Both trees have it, its tokens differing in visibility alone: who
    /// may name it, not what the compiler makes of it.
    Visibility,
    /// Only the candidate has it.
    Added,
    /// Only the base has it.
    Removed,
}

impl ItemChangeKind {
    /// Whether the change may change what the compiler makes of the item:
    /// any but one of visibility alone.
    pub fn changes_code(self) -> bool {
        self != ItemChangeKind::Visibility
    }
}

/// One item that differs, as each tree has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemChange {
    /// Which item.
    pub key: ItemKey,
    /// How it differs.
    pub kind: ItemChangeKind,
    /// The base's item.
    pub base: Option<Item>,
    /// The candidate's item.
    pub candidate: Option<Item>,
}

impl ItemChange {
    /// The item as either tree has it, the base's first.
    pub fn sides(&self) -> impl Iterator<Item = &Item> {
        self.base.iter().chain(&self.candidate)
    }

    /// The names either side declares, fields included.
    pub fn declared(&self) -> BTreeSet<Ident> {
        (self.sides())
            .flat_map(|item| item.declares.names.iter().chain(&item.declares.fields))
            .cloned()
            .collect()
    }
}

/// One entry the model cannot see into that differs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnmodelledChange {
    /// The entry, as the tree that has it (the base's when both do) says.
    pub entry: Unmodelled,
    /// How it differs.
    pub kind: ItemChangeKind,
}

/// One module whose declaration or inner attributes differ, or that only
/// one tree has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModuleChange {
    /// The module, as the tree that has it (the base's when both do) says.
    pub module: ModuleDecl,
    /// How it differs.
    pub kind: ItemChangeKind,
}

/// What differs between two source models on one platform.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ItemChanges {
    /// Items, by key.
    pub items: Vec<ItemChange>,
    /// Code the model cannot see into.
    pub unmodelled: Vec<UnmodelledChange>,
    /// Modules that differ in their declaration or inner attributes.
    /// One only one tree has is listed only when [`ItemChanges::items`]
    /// would not show it: its items are listed there as added or removed.
    pub modules: Vec<ModuleChange>,
}

/// What differs between `base` and `candidate` on the platform `known`
/// describes.
pub fn diff(base: &SourceIndex, candidate: &SourceIndex, known: Known) -> ItemChanges {
    let items = |index: &SourceIndex| -> BTreeMap<ItemKey, Item> {
        (index.items.iter())
            .filter(|item| presence(item, known) != Presence::Absent)
            .map(|item| (item.key.clone(), item.clone()))
            .collect()
    };
    let (b, c) = (items(base), items(candidate));
    let mut changes = ItemChanges::default();
    for key in b.keys().chain(c.keys()).collect::<BTreeSet<_>>() {
        let (before, after) = (b.get(key), c.get(key));
        let kind = match (before, after) {
            (Some(x), Some(y)) if x.tokens == y.tokens => None,
            (Some(x), Some(y)) if x.bare == y.bare => Some(ItemChangeKind::Visibility),
            (Some(x), Some(y)) => Some(ItemChangeKind::Changed {
                signature: x.signature != y.signature,
            }),
            (Some(_), None) => Some(ItemChangeKind::Removed),
            (None, Some(_)) => Some(ItemChangeKind::Added),
            (None, None) => None,
        };
        changes.items.extend(kind.map(|kind| ItemChange {
            key: key.clone(),
            kind,
            base: before.cloned(),
            candidate: after.cloned(),
        }));
    }
    changes.unmodelled = unmodelled(base, candidate, known);
    changes.modules = modules(base, candidate, known);
    changes
}

/// The entries the model cannot see into that differ: by key and reason,
/// compared by digest and `cfg`, each side's compiled ones only.
fn unmodelled(base: &SourceIndex, candidate: &SourceIndex, known: Known) -> Vec<UnmodelledChange> {
    let (b, c) = (entries(base, known), entries(candidate, known));
    let same = |x: &Unmodelled, y: &Unmodelled| (x.tokens, x.cfg) == (y.tokens, y.cfg);
    (b.keys()
        .chain(c.keys())
        .collect::<BTreeSet<_>>()
        .into_iter())
    .filter_map(|key| match (b.get(key).copied(), c.get(key).copied()) {
        (Some(x), Some(y)) if same(x, y) => None,
        (Some(x), Some(_)) => Some((x.clone(), ItemChangeKind::Changed { signature: false })),
        (Some(x), None) => Some((x.clone(), ItemChangeKind::Removed)),
        (None, Some(y)) => Some((y.clone(), ItemChangeKind::Added)),
        (None, None) => None,
    })
    .map(|(entry, kind)| UnmodelledChange { entry, kind })
    .collect()
}

/// The compiled entries of `index` the model cannot see into, by key,
/// reason and count among those with both.
fn entries(index: &SourceIndex, known: Known) -> BTreeMap<(&ItemKey, Reason, usize), &Unmodelled> {
    let mut seen: BTreeMap<(&ItemKey, Reason), usize> = BTreeMap::new();
    (index.unmodelled.iter())
        .filter(|entry| known.all(&entry.conditions) != Truth::False)
        .map(|entry| {
            let count = seen.entry((&entry.key, entry.reason)).or_insert(0);
            *count += 1;
            ((&entry.key, entry.reason, *count), entry)
        })
        .collect()
}

/// The modules whose declaration or inner attributes differ, each side's
/// compiled ones only. A module only one side has shows in its items.
fn modules(base: &SourceIndex, candidate: &SourceIndex, known: Known) -> Vec<ModuleChange> {
    let modules = |index: &SourceIndex| -> BTreeMap<ItemKey, ModuleDecl> {
        (index.modules.iter())
            .filter(|module| known.all(&module.conditions) != Truth::False)
            .map(|module| (module.key.clone(), module.clone()))
            .collect()
    };
    let digests =
        |module: &ModuleDecl| -> (TokenDigest, TokenDigest) { (module.declared, module.inner) };
    let bare = |module: &ModuleDecl| -> (TokenDigest, TokenDigest) { (module.bare, module.inner) };
    let (b, c) = (modules(base), modules(candidate));
    (b.iter())
        .filter_map(|(key, before)| {
            let after = c.get(key)?;
            let kind = match (
                digests(before) == digests(after),
                bare(before) == bare(after),
            ) {
                (true, _) => None,
                (false, true) => Some(ItemChangeKind::Visibility),
                (false, false) => Some(ItemChangeKind::Changed { signature: false }),
            }?;
            Some(ModuleChange {
                module: before.clone(),
                kind,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "../../tests/unit/change/items.rs"]
mod tests;
