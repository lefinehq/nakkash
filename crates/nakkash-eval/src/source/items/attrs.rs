//! What attributes say of the code they are on: `cfg`, `cfg_attr`,
//! `#[path]`, and whether it is test code.

use proc_macro2::TokenStream;
use syn::punctuated::Punctuated;
use syn::{Attribute, Expr, ExprLit, ImplItem, Lit, Meta, Token, TraitItem};

use super::super::CfgKind;
use super::super::cfg::{self, Cfg};

/// `cfg` options that select no platform code, by sort; any other option,
/// a build script's included, may.
pub(super) const CFG_OPTIONS: &[(&str, CfgKind)] = &[
    ("feature", CfgKind::Feature),
    ("clippy", CfgKind::Other),
    ("debug_assertions", CfgKind::Other),
    ("doc", CfgKind::Other),
    ("docsrs", CfgKind::Other),
    ("doctest", CfgKind::Other),
    ("miri", CfgKind::Other),
    ("overflow_checks", CfgKind::Other),
    ("panic", CfgKind::Other),
    ("proc_macro", CfgKind::Other),
    ("test", CfgKind::Other),
    ("ub_checks", CfgKind::Other),
];

/// Attributes that make a function a test's, compiled only into tests.
pub(super) const TEST_ATTRIBUTES: &[&str] = &["test", "bench"];

/// What a module's or an item's attributes say.
#[derive(Debug, Default)]
pub(super) struct Attrs {
    /// It is compiled only into tests.
    pub(super) test: bool,
    /// The strongest `cfg` it is compiled under.
    pub(super) cfg: Option<CfgKind>,
    /// Its `cfg` predicates, `cfg_attr(p, cfg(q))` as `any(not(p), q)`.
    pub(super) conditions: Vec<Cfg>,
    /// The predicates of its `cfg_attr`s, which choose its attributes.
    pub(super) attr_conditions: Vec<Cfg>,
    /// Its `#[path]`.
    pub(super) path: Option<String>,
    /// Its `#[cfg_attr(…, path = …)]`s, each with the sort and the
    /// predicate of its `cfg`.
    pub(super) cfg_paths: Vec<(String, CfgKind, Cfg)>,
}

/// The attributes of an item.
pub(super) fn item_attrs(item: &syn::Item) -> &[Attribute] {
    match item {
        syn::Item::Const(i) => &i.attrs,
        syn::Item::Enum(i) => &i.attrs,
        syn::Item::ExternCrate(i) => &i.attrs,
        syn::Item::Fn(i) => &i.attrs,
        syn::Item::ForeignMod(i) => &i.attrs,
        syn::Item::Impl(i) => &i.attrs,
        syn::Item::Macro(i) => &i.attrs,
        syn::Item::Mod(i) => &i.attrs,
        syn::Item::Static(i) => &i.attrs,
        syn::Item::Struct(i) => &i.attrs,
        syn::Item::Trait(i) => &i.attrs,
        syn::Item::TraitAlias(i) => &i.attrs,
        syn::Item::Type(i) => &i.attrs,
        syn::Item::Union(i) => &i.attrs,
        syn::Item::Use(i) => &i.attrs,
        _ => &[],
    }
}

/// The attributes of an impl's item.
pub(super) fn impl_item_attrs(item: &ImplItem) -> &[Attribute] {
    match item {
        ImplItem::Const(i) => &i.attrs,
        ImplItem::Fn(i) => &i.attrs,
        ImplItem::Type(i) => &i.attrs,
        ImplItem::Macro(i) => &i.attrs,
        _ => &[],
    }
}

/// The attributes of a trait's item.
pub(super) fn trait_item_attrs(item: &TraitItem) -> &[Attribute] {
    match item {
        TraitItem::Const(i) => &i.attrs,
        TraitItem::Fn(i) => &i.attrs,
        TraitItem::Type(i) => &i.attrs,
        TraitItem::Macro(i) => &i.attrs,
        _ => &[],
    }
}

/// What `list` says of the code it is on.
pub(super) fn attrs(list: &[Attribute]) -> Attrs {
    let mut found = Attrs::default();
    for attr in list {
        let Some(name) = attr.path().get_ident().map(ToString::to_string) else {
            continue;
        };
        match (name.as_str(), &attr.meta) {
            (name, Meta::Path(_)) if TEST_ATTRIBUTES.contains(&name) => found.test = true,
            ("cfg", _) => match attr.parse_args::<Meta>() {
                Ok(predicate) => {
                    found.test |= only_in_tests(&predicate);
                    found.cfg = found.cfg.max(cfg_kind(&predicate));
                    found.conditions.push(cfg::predicate(&predicate));
                }
                Err(_) => {
                    found.cfg = Some(CfgKind::Platform);
                    found.conditions.push(Cfg::Unreadable);
                }
            },
            ("cfg_attr", Meta::List(list)) => cfg_attr(&list.tokens, &mut found, &[]),
            ("path", Meta::NameValue(pair)) => found.path = string(&pair.value),
            _ => {}
        }
    }
    found
}

/// What `#[cfg_attr(predicate, attributes…)]` says, inside the
/// `cfg_attr`s whose predicates are `outer`: its predicate's sort, which
/// chooses its attributes, and a `path` or `cfg` it sets.
pub(super) fn cfg_attr(tokens: &TokenStream, found: &mut Attrs, outer: &[Cfg]) {
    let parsed = syn::parse::Parser::parse2(
        Punctuated::<Meta, Token![,]>::parse_terminated,
        tokens.clone(),
    );
    let Ok(list) = parsed else {
        found.cfg = Some(CfgKind::Platform);
        found.attr_conditions.push(Cfg::Unreadable);
        found.conditions.push(Cfg::Unreadable);
        return;
    };
    let mut list = list.into_iter();
    let first = list.next();
    let condition = first.as_ref().and_then(cfg_kind).unwrap_or(CfgKind::Other);
    let mut guard = outer.to_vec();
    guard.push(first.as_ref().map_or(Cfg::Unreadable, cfg::predicate));
    let holds = Cfg::All(guard.clone());
    found.cfg = found.cfg.max(Some(condition));
    found.attr_conditions.push(holds.clone());
    for attribute in list {
        match &attribute {
            Meta::NameValue(pair) if pair.path.is_ident("path") => {
                found
                    .cfg_paths
                    .extend(string(&pair.value).map(|path| (path, condition, holds.clone())));
            }
            Meta::List(inner) if inner.path.is_ident("cfg") => {
                let predicate = inner.parse_args::<Meta>().ok();
                let kind = predicate.as_ref().and_then(cfg_kind);
                found.cfg = found.cfg.max(Some(kind.unwrap_or(CfgKind::Platform)));
                let set = predicate.as_ref().map_or(Cfg::Unreadable, cfg::predicate);
                // Compiled when the `cfg_attr` does not hold, or its `cfg`
                // does.
                let unless = Cfg::Not(Box::new(holds.clone()));
                found.conditions.push(Cfg::Any(vec![unless, set]));
            }
            Meta::List(inner) if inner.path.is_ident("cfg_attr") => {
                cfg_attr(&inner.tokens, found, &guard);
            }
            _ => {}
        }
    }
}

/// A string literal's value.
pub(super) fn string(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Lit(ExprLit {
            lit: Lit::Str(text),
            ..
        }) => Some(text.value()),
        _ => None,
    }
}

/// The predicates inside `all(…)`, `any(…)` or `not(…)`; none when they
/// do not read.
pub(super) fn nested(list: &syn::MetaList) -> Option<Vec<Meta>> {
    list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
        .ok()
        .map(|list| list.into_iter().collect())
}

/// Whether a `cfg` predicate holds only when compiling tests.
pub(super) fn only_in_tests(predicate: &Meta) -> bool {
    match predicate {
        Meta::Path(path) => path.is_ident("test"),
        Meta::List(list) if list.path.is_ident("all") => {
            nested(list).is_some_and(|all| all.iter().any(only_in_tests))
        }
        Meta::List(list) if list.path.is_ident("any") => {
            nested(list).is_some_and(|any| !any.is_empty() && any.iter().all(only_in_tests))
        }
        _ => false,
    }
}

/// The strongest sort of option a `cfg` predicate names; none when it names
/// none (`all()`).
pub(super) fn cfg_kind(predicate: &Meta) -> Option<CfgKind> {
    let option = |path: &syn::Path| {
        let name = path
            .get_ident()
            .map(ToString::to_string)
            .unwrap_or_default();
        (CFG_OPTIONS.iter())
            .find(|(option, _)| *option == name)
            .map_or(CfgKind::Platform, |(_, kind)| *kind)
    };
    match predicate {
        Meta::List(list) if ["all", "any", "not"].iter().any(|c| list.path.is_ident(c)) => {
            match nested(list) {
                Some(all) => all.iter().filter_map(cfg_kind).max(),
                None => Some(CfgKind::Platform),
            }
        }
        Meta::List(list) => Some(option(&list.path)),
        Meta::Path(path) => Some(option(path)),
        Meta::NameValue(pair) => Some(option(&pair.path)),
    }
}
