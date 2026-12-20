//! Code inside a body that acts outside it, and items the linker or the
//! runtime reaches without a name.
//!
//! - **Inside a body**, an `impl` (inherent or of a trait) adds methods to
//!   its type wherever the type is used; a `macro_rules!` may write one
//!   (and `#[macro_export]` makes it a macro of the crate's root); an item
//!   with a [`LINKED`] attribute is a symbol or a section of the binary. A
//!   macro call may expand to any of these: one whose input holds a
//!   [`WRITES`] word, and one of a macro of the tree whose definition
//!   writes an `impl`. The body's digest covers them, but the frames they
//!   reach are not the frames that run the body, so each is recorded as
//!   code the model cannot see into
//!   ([`Reason::NestedItem`]). Any other
//!   nested item (a function, a type, a `const`) is seen only by the body
//!   it is in, and stays part of it.
//! - **At a module's level**, an item with a [`BINARY_WIDE`] attribute
//!   reaches every frame without being named (an allocator, a static kept
//!   in a section the runtime reads), and is recorded the same way
//!   ([`Reason::LinkedItem`]).
//!
//! A macro of another crate whose expansion writes an `impl` with no such
//! word in its input is not seen.

use proc_macro2::{Span, TokenStream, TokenTree};
use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Meta};

use super::super::{Ident, Reason};
use super::attrs::{item_attrs, nested};
use super::declares::unraw;

/// The attributes that make an item a symbol or a section of the binary.
const LINKED: &[&str] = &[
    "no_mangle",
    "export_name",
    "link_section",
    "used",
    "global_allocator",
];

/// The attributes that make an item reach every frame from a module's
/// level.
const BINARY_WIDE: &[&str] = &["link_section", "used", "global_allocator"];

/// The words a macro's input may hold when its expansion acts outside the
/// body: an `impl`, a `macro_rules!`, and the [`LINKED`] attributes and
/// `macro_export`.
const WRITES: &[&str] = &[
    "impl",
    "macro_rules",
    "macro_export",
    "no_mangle",
    "export_name",
    "link_section",
    "used",
    "global_allocator",
];

/// One entry the model cannot see into.
pub(super) struct Nested {
    /// Why.
    pub(super) reason: Reason,
    /// Its span.
    pub(super) span: Span,
    /// Its tokens.
    pub(super) tokens: TokenStream,
    /// For a call of a macro whose input holds no [`WRITES`] word, the
    /// macro's name: the entry stands only if a macro of the tree of that
    /// name writes an `impl`.
    pub(super) calls: Option<Ident>,
    /// For a `macro_rules!` that writes an `impl`, its name.
    pub(super) defines: Option<Ident>,
}

/// Collects what the bodies of what it visits hold that acts outside them.
#[derive(Default)]
pub(super) struct Outward {
    /// How many bodies deep the visit is.
    depth: usize,
    /// What it found.
    found: Vec<Nested>,
}

impl Outward {
    /// Records `tokens` at `span`.
    fn push(
        &mut self,
        span: Span,
        tokens: TokenStream,
        calls: Option<Ident>,
        defines: Option<Ident>,
    ) {
        self.found.push(Nested {
            reason: Reason::NestedItem,
            span,
            tokens,
            calls,
            defines,
        });
    }
}

impl<'a> Visit<'a> for Outward {
    fn visit_block(&mut self, block: &'a syn::Block) {
        self.depth += 1;
        visit::visit_block(self, block);
        self.depth -= 1;
    }

    fn visit_item(&mut self, item: &'a syn::Item) {
        if self.depth > 0 {
            let defines = match item {
                syn::Item::Macro(m) if m.mac.path.is_ident("macro_rules") => Some(
                    (m.ident.as_ref())
                        .filter(|_| holds(&m.mac.tokens, &["impl"]))
                        .map(|name| Ident::new(unraw(name))),
                ),
                _ => None,
            };
            let acts = matches!(item, syn::Item::Impl(_))
                || defines.is_some()
                || item_attrs(item).iter().any(|attr| attribute(attr, LINKED));
            if acts {
                self.push(item.span(), item.to_token_stream(), None, defines.flatten());
            }
        }
        visit::visit_item(self, item);
    }

    fn visit_macro(&mut self, mac: &'a syn::Macro) {
        if self.depth == 0 || mac.path.is_ident("macro_rules") {
            return;
        }
        let calls = match holds(&mac.tokens, WRITES) {
            true => None,
            false => mac
                .path
                .segments
                .last()
                .map(|s| Ident::new(unraw(&s.ident))),
        };
        self.push(mac.span(), mac.to_token_stream(), calls, None);
    }
}

/// What the bodies `visit` walks hold that acts outside them.
pub(super) fn outward(visit: impl FnOnce(&mut Outward)) -> Vec<Nested> {
    let mut outward = Outward::default();
    visit(&mut outward);
    outward.found
}

/// A module-level item with a [`BINARY_WIDE`] attribute, as an entry.
pub(super) fn binary_wide(item: &syn::Item) -> Option<Nested> {
    (item_attrs(item)
        .iter()
        .any(|attr| attribute(attr, BINARY_WIDE)))
    .then(|| Nested {
        reason: Reason::LinkedItem,
        span: item.span(),
        tokens: item.to_token_stream(),
        calls: None,
        defines: None,
    })
}

/// Whether `tokens` hold an identifier in `words`, at any depth.
pub(super) fn holds(tokens: &TokenStream, words: &[&str]) -> bool {
    tokens.clone().into_iter().any(|tree| match tree {
        TokenTree::Ident(ident) => words.iter().any(|word| ident == word),
        TokenTree::Group(group) => holds(&group.stream(), words),
        _ => false,
    })
}

/// Whether an attribute is one of `names`, written alone or inside
/// `unsafe(…)`.
fn attribute(attr: &Attribute, names: &[&str]) -> bool {
    let named = |path: &syn::Path| names.iter().any(|name| path.is_ident(name));
    match &attr.meta {
        Meta::List(list) if list.path.is_ident("unsafe") => {
            nested(list).is_some_and(|inner| inner.iter().any(|meta| named(meta.path())))
        }
        meta => named(meta.path()),
    }
}
