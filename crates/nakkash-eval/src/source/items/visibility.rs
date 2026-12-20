//! Who may name an item, kept apart from what it does.
//!
//! A visibility (`pub`, `pub(crate)`, `pub(in path)`) on an item, a field
//! or an item of an impl decides only which code may name it: the code the
//! compiler makes of the item is the same under any. Each item is recorded
//! with a second digest of its tokens with every visibility in them made
//! private ([`bare`]), so a change of visibility alone tells itself apart
//! from a change of code. A newly visible name may still be bound where it
//! was not (a glob import, a path that now resolves), so such a change
//! still reaches the code that names what the item declares.

use proc_macro2::TokenStream;
use quote::ToTokens;
use syn::visit_mut::{self, VisitMut};

/// A node of the syntax tree an item is recorded from.
pub(super) trait Node: Clone + ToTokens {
    /// Walks the node with `visitor`.
    fn walk(&mut self, visitor: &mut Private);
}

/// Makes every visibility it walks private.
pub(super) struct Private;

impl VisitMut for Private {
    fn visit_visibility_mut(&mut self, visibility: &mut syn::Visibility) {
        *visibility = syn::Visibility::Inherited;
    }
}

/// Implements [`Node`] for each node and the visitor method that walks it.
macro_rules! nodes {
    ($($node:ty => $walk:ident),* $(,)?) => {
        $(impl Node for $node {
            fn walk(&mut self, visitor: &mut Private) {
                visit_mut::$walk(visitor, self);
            }
        })*
    };
}

nodes! {
    syn::Item => visit_item_mut,
    syn::ImplItem => visit_impl_item_mut,
    syn::TraitItem => visit_trait_item_mut,
    syn::ItemImpl => visit_item_impl_mut,
    syn::ItemTrait => visit_item_trait_mut,
    syn::ItemMod => visit_item_mod_mut,
}

/// The tokens of `node` with every visibility in them made private.
pub(super) fn bare<N: Node>(node: &N) -> TokenStream {
    let mut bare = node.clone();
    bare.walk(&mut Private);
    bare.to_token_stream()
}

#[cfg(test)]
#[path = "../../../tests/unit/source/visibility.rs"]
mod tests;
