//! What a candidate may write inside a region: the [table] of what a
//! region may hold, compiled in, and the checks a region's [text] is held
//! to. `regions` holds the base's region text to them.

pub mod table;
pub mod text;

use std::collections::BTreeSet;
use std::path::Path;

use nakkash_format::{Diagnostic, Kind, Result};

use self::table::Table;
use crate::source::{Item, ItemKind, SourceIndex};

/// The crates whose macros the table's macros are: a `use` that binds an
/// allowed macro's name from one of them still names the standard one.
pub const STANDARD: &[&str] = &["std", "core", "alloc"];

/// An item of `index`, the tree at `root`'s, that binds the name of a
/// macro the table lets a region invoke, so that name may not be the
/// standard library's: a `macro_rules!` of that name, or a `use` that
/// binds it from outside [`STANDARD`]. The first one, if any.
///
/// # Errors
/// An I/O diagnostic when a `use` line's file cannot be read; a syntax one
/// when its lines do not read as one `use`.
pub fn shadowed_macro<'a>(
    root: &Path,
    index: &'a SourceIndex,
    table: &Table,
) -> Result<Option<&'a Item>> {
    let allowed: BTreeSet<&str> = (table.macros.iter())
        .filter_map(|path| path.single())
        .collect();
    for item in &index.items {
        let binds = (item.declares.names.iter().map(|n| n.as_str()))
            .chain(item.key.path.name.as_deref())
            .any(|name| allowed.contains(name));
        let shadows = match (item.kind, binds) {
            (ItemKind::MacroRules, true) => true,
            (ItemKind::Use, true) => {
                let full = item.file.under(root);
                let text = std::fs::read_to_string(&full)
                    .map_err(|e| Diagnostic::io("read", &full, &e))?;
                let lines: String = (text.split_inclusive('\n'))
                    .skip(item.lines.0 as usize - 1)
                    .take((item.lines.1 - item.lines.0 + 1) as usize)
                    .collect();
                let used: syn::ItemUse = syn::parse_str(&lines).map_err(|e| {
                    Diagnostic::new(
                        Kind::Syntax,
                        format!("the lines do not read as one `use`: {e}"),
                    )
                    .at(nakkash_format::Place::other(format!(
                        "{}:{}",
                        item.file, item.lines.0
                    )))
                })?;
                let mut bound = Vec::new();
                bindings(&used.tree, None, &mut bound);
                bound.iter().any(|(first, name)| {
                    allowed.contains(name.as_str())
                        && !first
                            .as_deref()
                            .is_some_and(|first| STANDARD.contains(&first))
                })
            }
            _ => false,
        };
        if shadows {
            return Ok(Some(item));
        }
    }
    Ok(None)
}

/// Every name `tree` binds, with the first segment of its path (none for a
/// name bound at the path's start), into `bound`; a glob binds `*`.
fn bindings(tree: &syn::UseTree, first: Option<&str>, bound: &mut Vec<(Option<String>, String)>) {
    let root = |ident: &syn::Ident| first.map(str::to_owned).or_else(|| Some(ident.to_string()));
    match tree {
        syn::UseTree::Path(path) => {
            let first = root(&path.ident);
            bindings(&path.tree, first.as_deref(), bound);
        }
        syn::UseTree::Name(name) => {
            let bound_name = match name.ident == "self" {
                true => first.unwrap_or_default().to_owned(),
                false => name.ident.to_string(),
            };
            bound.push((first.map(str::to_owned), bound_name));
        }
        syn::UseTree::Rename(rename) => {
            bound.push((root(&rename.ident), rename.rename.to_string()));
        }
        syn::UseTree::Glob(_) => bound.push((first.map(str::to_owned), "*".to_owned())),
        syn::UseTree::Group(group) => {
            for tree in &group.items {
                bindings(tree, first, bound);
            }
        }
    }
}
