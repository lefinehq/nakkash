//! The module scope of a changed import (design §4 P4, D98 rule 4): a
//! `use` decides what names and methods resolve to in its module, so a
//! changed, added or removed one may change any call there, through a
//! trait no name of the call spells (one imported `as _`, through a module
//! alias, as a renamed re-export, or from outside the tree).
//!
//! The scope is closed over the base's imports, as a fixed point:
//!
//! - **Re-exports**: an import naming a name a changed import binds may
//!   pass on what changed (`use crate::prelude::Mixer` when the prelude's
//!   `pub use two::Ext as Mixer` changed); its module joins, and the names
//!   it binds pass on in turn.
//! - **Globs**: a module that imports every name of a module in the scope
//!   (`use crate::fast::*`, `use super::*`) sees its imports; it joins. A
//!   glob path that does not start at `crate`, `self` or `super` is matched
//!   by its last segment, which over-approximates.
//! - **Children**: every module under one in the scope is in it.

use std::collections::BTreeSet;

use crate::change::ModuleScope;
use crate::source::{Ident, ItemKind, SourceIndex};

/// Whether a module of `krate` at `module` lies in `scope` (in one of its
/// modules or under one).
pub fn contains(scope: &BTreeSet<ModuleScope>, krate: &str, module: &[String]) -> bool {
    (scope.iter()).any(|s| s.krate == krate && module.starts_with(&s.module))
}

/// The modules `seeds` and the names `imports` (what the changed imports
/// bind) reach through the base `index`'s imports.
pub fn close(
    seeds: &BTreeSet<ModuleScope>,
    imports: &BTreeSet<Ident>,
    index: &SourceIndex,
) -> BTreeSet<ModuleScope> {
    let uses: Vec<_> = (index.items.iter())
        .filter(|item| item.kind == ItemKind::Use)
        .collect();
    let mut scope = seeds.clone();
    let mut names = imports.clone();
    loop {
        let mut grew = false;
        for item in &uses {
            let path = &item.key.path;
            let here = ModuleScope {
                krate: path.krate.clone(),
                module: path.module.clone(),
            };
            if scope.contains(&here) {
                continue;
            }
            let passes = item.names.iter().any(|name| names.contains(name));
            let globbed =
                (item.declares.globs.iter()).any(|glob| imports_all_of(&scope, &here, glob));
            if passes || globbed {
                names.extend(item.declares.names.iter().cloned());
                scope.insert(here);
                grew = true;
            }
        }
        if !grew {
            return scope;
        }
    }
}

/// Whether the glob `glob` of a `use` in module `here` imports every name
/// of a module in `scope` or under one.
fn imports_all_of(scope: &BTreeSet<ModuleScope>, here: &ModuleScope, glob: &[String]) -> bool {
    let resolved = |mut module: Vec<String>, rest: &[String]| {
        module.extend(rest.iter().cloned());
        contains(scope, &here.krate, &module)
    };
    match glob.split_first() {
        Some((first, rest)) if first == "crate" || first == "$crate" => resolved(Vec::new(), rest),
        Some((first, rest)) if first == "self" => resolved(here.module.clone(), rest),
        Some((first, _)) if first == "super" => {
            let ups = glob.iter().take_while(|s| *s == "super").count();
            let kept = here.module.len().saturating_sub(ups);
            resolved(here.module[..kept].to_vec(), &glob[ups..])
        }
        // Relative to the module, an extern crate or a name in scope: any
        // module of that last name.
        _ => (scope.iter()).any(|s| !s.module.is_empty() && s.module.last() == glob.last()),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/select/scopes.rs"]
mod tests;
