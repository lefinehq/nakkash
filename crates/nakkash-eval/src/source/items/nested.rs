//! Items inside a body that act outside it: an `impl` (inherent or of a
//! trait) adds methods to its type wherever the type is used, a
//! `#[macro_export] macro_rules!` is a macro of the crate's root, and a
//! `#[no_mangle]` or `#[export_name]` item is a symbol of the binary. The
//! body's digest covers them, but the frames they reach are not the
//! frames that run the body, so each is recorded as code the model cannot
//! see into ([`Reason::NestedItem`](super::super::Reason::NestedItem)).
//!
//! Any other nested item (a function, a type, a `const`) is seen only by
//! the body it is in, and stays part of it.

use proc_macro2::{Span, TokenStream};
use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Meta};

use super::attrs::{item_attrs, nested};

/// The attributes that make an item a symbol of the binary.
const EXPORTED: &[&str] = &["no_mangle", "export_name"];

/// The attribute that makes a `macro_rules!` a macro of the crate's root.
const MACRO_EXPORT: &str = "macro_export";

/// The items inside the bodies of what it visits that act outside them,
/// each with its span and tokens.
#[derive(Default)]
pub(super) struct Outward {
    /// How many bodies deep the visit is.
    depth: usize,
    /// What it found.
    pub(super) found: Vec<(Span, TokenStream)>,
}

impl<'a> Visit<'a> for Outward {
    fn visit_block(&mut self, block: &'a syn::Block) {
        self.depth += 1;
        visit::visit_block(self, block);
        self.depth -= 1;
    }

    fn visit_item(&mut self, item: &'a syn::Item) {
        if self.depth > 0 && acts_outside(item) {
            self.found.push((item.span(), item.to_token_stream()));
        }
        visit::visit_item(self, item);
    }
}

/// The items inside the bodies `visit` walks that act outside them.
pub(super) fn outward(visit: impl FnOnce(&mut Outward)) -> Vec<(Span, TokenStream)> {
    let mut outward = Outward::default();
    visit(&mut outward);
    outward.found
}

/// Whether a nested item acts outside the body it is in.
fn acts_outside(item: &syn::Item) -> bool {
    match item {
        syn::Item::Impl(_) => true,
        syn::Item::Macro(m) if m.mac.path.is_ident("macro_rules") => m
            .attrs
            .iter()
            .any(|attr| attr.path().is_ident(MACRO_EXPORT)),
        _ => item_attrs(item).iter().any(exported),
    }
}

/// Whether an attribute makes its item a symbol of the binary, written
/// alone or inside `unsafe(…)`.
fn exported(attr: &Attribute) -> bool {
    let named = |path: &syn::Path| EXPORTED.iter().any(|name| path.is_ident(name));
    match &attr.meta {
        Meta::List(list) if list.path.is_ident("unsafe") => {
            nested(list).is_some_and(|inner| inner.iter().any(|meta| named(meta.path())))
        }
        meta => named(meta.path()),
    }
}
