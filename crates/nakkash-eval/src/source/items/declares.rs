//! What an item declares and how it is named: its sort, signature,
//! the names it binds and the fields it holds.

use std::collections::BTreeSet;

use proc_macro2::TokenStream;
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Attribute, Type};

use super::super::names;
use super::super::{Declares, Ident, ItemKind};

/// A function's sort: `const fn` or not.
pub(super) fn fn_kind(sig: &syn::Signature) -> ItemKind {
    match sig.constness {
        Some(_) => ItemKind::ConstFn,
        None => ItemKind::Fn,
    }
}

/// A function's signature with its attributes and visibility.
pub(super) fn signature(
    attrs: &[Attribute],
    vis: &syn::Visibility,
    sig: &syn::Signature,
) -> TokenStream {
    let mut tokens = TokenStream::new();
    for attr in attrs {
        attr.to_tokens(&mut tokens);
    }
    vis.to_tokens(&mut tokens);
    sig.to_tokens(&mut tokens);
    tokens
}

/// An impl's self type as the rules name it: the last segment of a path
/// type without its generics (`Window` for `Window<'a>`); any other type
/// spelled from its tokens, which no rule names.
pub(super) fn type_name(ty: &Type) -> String {
    match ty {
        Type::Path(path) if path.qself.is_none() => {
            path.path.segments.last().map(|s| unraw(&s.ident))
        }
        _ => None,
    }
    .unwrap_or_else(|| names::spell(ty.to_token_stream()))
}

/// The names an impl's self type is used by: the last segment of every
/// path in it (`X` for `&crate::X`, `Depth` and `Vec` for `Vec<Depth>`).
pub(super) fn type_names(ty: &Type) -> BTreeSet<Ident> {
    /// Collects the last segment of every path it visits.
    struct Last(BTreeSet<Ident>);
    impl<'a> Visit<'a> for Last {
        fn visit_path(&mut self, path: &'a syn::Path) {
            self.0
                .extend(path.segments.last().map(|s| Ident::new(unraw(&s.ident))));
            visit::visit_path(self, path);
        }
    }
    let mut last = Last(BTreeSet::new());
    last.visit_type(ty);
    last.0
}

/// An identifier without the `r#` of a raw one.
pub(super) fn unraw(ident: &syn::Ident) -> String {
    Ident::new(ident.to_string()).as_str().to_owned()
}

/// The names `item` declares (`use` bindings, an enum's variants) and the
/// fields it holds.
pub(super) fn declares(item: &syn::Item) -> Declares {
    let fields = |fields: &syn::Fields| -> BTreeSet<Ident> {
        (fields.iter())
            .filter_map(|field| field.ident.as_ref().map(unraw))
            .map(Ident::new)
            .collect()
    };
    match item {
        syn::Item::Struct(s) => Declares {
            fields: fields(&s.fields),
            ..Declares::named(&s.ident)
        },
        syn::Item::Union(u) => Declares {
            fields: (u.fields.named.iter())
                .filter_map(|field| field.ident.as_ref().map(unraw))
                .map(Ident::new)
                .collect(),
            ..Declares::named(&u.ident)
        },
        syn::Item::Enum(e) => {
            let mut declares = Declares::named(&e.ident);
            for variant in &e.variants {
                declares.names.insert(Ident::new(unraw(&variant.ident)));
                declares.fields.extend(fields(&variant.fields));
            }
            declares
        }
        syn::Item::Use(u) => {
            let mut declares = Declares::default();
            bindings(&u.tree, &mut Vec::new(), &mut declares);
            declares
        }
        syn::Item::Fn(f) => Declares::named(&f.sig.ident),
        syn::Item::Const(c) => Declares::named(&c.ident),
        syn::Item::Static(s) => Declares::named(&s.ident),
        syn::Item::Type(t) => Declares::named(&t.ident),
        syn::Item::ExternCrate(e) => {
            Declares::named(e.rename.as_ref().map_or(&e.ident, |(_, name)| name))
        }
        syn::Item::Macro(m) => m.ident.as_ref().map(Declares::named).unwrap_or_default(),
        _ => Declares::default(),
    }
}

/// Adds the names `tree` binds to `declares`; `prefix` is the path before
/// it, whose last segment `self` in a group binds.
pub(super) fn bindings(tree: &syn::UseTree, prefix: &mut Vec<String>, declares: &mut Declares) {
    match tree {
        syn::UseTree::Path(path) => {
            prefix.push(unraw(&path.ident));
            bindings(&path.tree, prefix, declares);
            prefix.pop();
        }
        syn::UseTree::Name(name) if name.ident == "self" => {
            declares.names.extend(prefix.last().map(Ident::new));
        }
        syn::UseTree::Name(name) => {
            declares.names.insert(Ident::new(unraw(&name.ident)));
        }
        // Both names: the original one is how a trait imported `as _` or
        // under another name is known where it is declared and implemented.
        syn::UseTree::Rename(rename) => {
            declares.names.insert(Ident::new(unraw(&rename.ident)));
            if rename.rename != "_" {
                declares.names.insert(Ident::new(unraw(&rename.rename)));
            }
        }
        syn::UseTree::Glob(_) => {
            declares.globs.insert(prefix.clone());
        }
        syn::UseTree::Group(group) => {
            for tree in &group.items {
                bindings(tree, prefix, declares);
            }
        }
    }
}
