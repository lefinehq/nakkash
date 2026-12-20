//! A `use` line's key: what it imports, not where it stands.
//!
//! An item is keyed by its path, the header of the impl or trait it is in,
//! and how many items of that path and header come before it
//! ([`ItemKey`](crate::source::ItemKey)). A `use` has no name of its own,
//! so keyed by its place alone, removing one line would key every later
//! line of the module anew and judge each as changed, though none is. A
//! `use` is keyed instead by its tokens (its attributes, visibility and
//! tree, its doc comments left out): the same line is the same item
//! wherever it moves in its module, and the place counts only between
//! lines that are equal. A changed line is one line removed and another
//! added, each judged as a `use`.

use quote::ToTokens;

/// The key's header of the `use` line `item`: its tokens without doc
/// comments, as they print.
pub(super) fn header(item: &syn::ItemUse) -> String {
    let mut bare = item.clone();
    bare.attrs.retain(|attr| !attr.path().is_ident("doc"));
    bare.to_token_stream().to_string()
}

#[cfg(test)]
#[path = "../../../tests/unit/source/uses.rs"]
mod tests;
