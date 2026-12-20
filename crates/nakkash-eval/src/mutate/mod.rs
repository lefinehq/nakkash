//! Mutations (design §9.2, Plan B Tasks 15 and 21): mechanical edits of the
//! crates `[mutate]` names, made by the operators of [`operators`], to test
//! that the selection never calls a frame unaffected that a change reaches.
//!
//! [`generate`] walks each file of those crates, offers every site to every
//! operator the rules list, and draws mutations stratified over operators ×
//! crates: each stratum shuffled by a seeded generator, then taken in turn,
//! so a small count still spans every operator and crate. A mutation is a
//! list of byte-range edits of one file, from `proc-macro2` spans.
//!
//! [`harness`] runs `nakkash-eval mutate`: each mutation built, selected
//! and drawn, against the base record ([`cover_set`], [`lab`],
//! [`results`]).

pub mod cover_set;
pub mod harness;
pub mod lab;
pub mod operators;
pub mod results;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use nakkash_format::{Diagnostic, Kind, Place, Result};
use serde::{Deserialize, Serialize};
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, Meta};

use self::operators::{Context, Node, Operator, Site, Traits};
use crate::rules::{Operator as Id, RepoPath, Rules};
use crate::source::crates::{CrateKind, CrateRoot};
use crate::source::{ItemKind, SourceIndex};

/// One edit of a file: the bytes `byte_range` of its text become `text`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    /// The file, from the tree's top folder.
    pub file: RepoPath,
    /// The bytes replaced.
    pub byte_range: std::ops::Range<usize>,
    /// What replaces them.
    pub text: String,
}

/// One mutation: an operator's edits at one site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mutation {
    /// Its operator.
    pub operator: Id,
    /// The package it edits.
    pub package: String,
    /// The line of its first edit.
    pub line: u32,
    /// Its edits, all in one file.
    pub edits: Vec<Edit>,
}

/// `text` with `edits` made, each range read in the original text.
///
/// # Errors
/// An invalid diagnostic when two edits overlap or one lies past the text
/// or splits a character.
pub fn apply(text: &str, edits: &[Edit]) -> Result<String> {
    let mut sorted: Vec<&Edit> = edits.iter().collect();
    sorted.sort_by_key(|edit| (edit.byte_range.start, edit.byte_range.end));
    let refuse = |edit: &Edit| {
        Diagnostic::new(
            Kind::Invalid,
            format!(
                "the edit of bytes {:?} does not fit the text",
                edit.byte_range
            ),
        )
        .at(Place::other(edit.file.to_string()))
        .expected("edits of the file's own text, none overlapping")
    };
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for edit in sorted {
        let before = text
            .get(at..edit.byte_range.start)
            .ok_or_else(|| refuse(edit))?;
        text.get(edit.byte_range.clone())
            .ok_or_else(|| refuse(edit))?;
        out.push_str(before);
        out.push_str(&edit.text);
        at = edit.byte_range.end;
    }
    out.push_str(text.get(at..).unwrap_or_default());
    Ok(out)
}

/// A small seeded generator (SplitMix64): the same seed, the same draw.
pub(crate) struct Draw(pub(crate) u64);

impl Draw {
    /// The next number.
    pub(crate) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// `items` in an order drawn from this generator.
    pub(crate) fn shuffle<T>(&mut self, items: &mut [T]) {
        for at in (1..items.len()).rev() {
            let other = usize::try_from(self.next() % (at as u64 + 1)).unwrap_or(0);
            items.swap(at, other);
        }
    }
}

/// Up to `count` mutations of the crates `rules` names in the tree at
/// `tree`, whose crates are `roots` and model `index`, drawn with `seed`,
/// stratified over operators × crates.
///
/// # Errors
/// An I/O diagnostic when a file cannot be read; a syntax one when it does
/// not read as Rust.
pub fn generate(
    tree: &Path,
    roots: &[CrateRoot],
    index: &SourceIndex,
    rules: &Rules,
    seed: u64,
    count: usize,
) -> Result<Vec<Mutation>> {
    let packages: BTreeSet<&str> = rules.mutate.crates.iter().map(String::as_str).collect();
    let krates: BTreeMap<&str, &str> = (roots.iter())
        .filter(|root| matches!(root.kind, CrateKind::Lib | CrateKind::Bin))
        .filter(|root| packages.contains(root.package.as_str()))
        .map(|root| (root.krate.as_str(), root.package.as_str()))
        .collect();
    let files: BTreeMap<&RepoPath, (&str, &str)> = (index.items.iter())
        .filter_map(|item| {
            let krate = item.key.path.krate.as_str();
            Some((&item.file, (krate, *krates.get(krate)?)))
        })
        .collect();
    let mut traits: BTreeMap<&str, Vec<Vec<String>>> = BTreeMap::new();
    for item in (index.items.iter()).filter(|item| item.kind == ItemKind::Trait) {
        let path = &item.key.path;
        let named = path.module.iter().chain(&path.name).cloned().collect();
        traits.entry(path.krate.as_str()).or_default().push(named);
    }
    let operators: Vec<&Operator> = (rules.mutate.operators.iter())
        .filter_map(|id| operators::operator(*id))
        .collect();
    let mut strata: BTreeMap<(Id, &str), Vec<Mutation>> = BTreeMap::new();
    for (file, (krate, package)) in files {
        let traits = traits.get(krate).map_or(&[][..], Vec::as_slice);
        for mutation in mutations_of(tree, file, package, &operators, traits)? {
            strata
                .entry((mutation.operator, package))
                .or_default()
                .push(mutation);
        }
    }
    let mut draw = Draw(seed);
    for stratum in strata.values_mut() {
        draw.shuffle(stratum);
        stratum.reverse();
    }
    let total: usize = strata.values().map(Vec::len).sum();
    let mut drawn = Vec::with_capacity(count.min(total));
    while drawn.len() < count {
        let before = drawn.len();
        for stratum in strata.values_mut() {
            if drawn.len() < count {
                drawn.extend(stratum.pop());
            }
        }
        if drawn.len() == before {
            break;
        }
    }
    Ok(drawn)
}

/// Every mutation `operators` make in `file` of `package`.
///
/// # Errors
/// As [`generate`].
pub fn mutations_of(
    tree: &Path,
    file: &RepoPath,
    package: &str,
    operators: &[&Operator],
    traits: &Traits,
) -> Result<Vec<Mutation>> {
    let path = file.under(tree);
    let text = fs::read_to_string(&path).map_err(|e| Diagnostic::io("read", &path, &e))?;
    let mutations = mutations_in(&text, file, package, operators, traits);
    proc_macro2::extra::invalidate_current_thread_spans();
    mutations
}

/// Every mutation `operators` make in `text`, the text of `file`.
///
/// # Errors
/// A syntax diagnostic when `text` does not read as Rust.
pub fn mutations_in(
    text: &str,
    file: &RepoPath,
    package: &str,
    operators: &[&Operator],
    traits: &Traits,
) -> Result<Vec<Mutation>> {
    let parsed = syn::parse_file(text).map_err(|e| {
        let at = e.span().start();
        Diagnostic::new(Kind::Syntax, format!("the file does not read as Rust: {e}"))
            .at(Place::other(format!(
                "{file}:{}:{}",
                at.line,
                at.column + 1
            )))
            .expected("Rust the compiler reads")
    })?;
    let mut walker = Walker {
        context: Context::default(),
        traits,
        sites: Vec::new(),
    };
    walker.visit_file(&parsed);
    let line_of = |byte: usize| {
        let before = text.get(..byte).unwrap_or(text);
        u32::try_from(before.matches('\n').count() + 1).unwrap_or(u32::MAX)
    };
    let mut mutations = Vec::new();
    for site in &walker.sites {
        for operator in operators {
            if !(operator.applies)(site) {
                continue;
            }
            let edits: Vec<Edit> = ((operator.rewrite)(site, text).into_iter())
                .map(|(byte_range, text)| Edit {
                    file: file.clone(),
                    byte_range,
                    text,
                })
                .collect();
            if let Some(first) = edits.first() {
                mutations.push(Mutation {
                    operator: operator.id,
                    package: package.to_owned(),
                    line: line_of(first.byte_range.start),
                    edits,
                });
            }
        }
    }
    Ok(mutations)
}

/// Whether `attrs` make their item test code or unsafe to touch: `#[test]`,
/// `#[bench]`, or a `cfg` naming `test`.
fn test_code(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let path = attr.path();
        path.is_ident("test")
            || path.is_ident("bench")
            || (path.is_ident("cfg")
                && matches!(&attr.meta, Meta::List(list) if list.tokens.to_string().contains("test")))
    })
}

/// Collects every site with its context, outside `unsafe`, test code,
/// types (an array's length and a generic argument included), patterns,
/// attributes and macro inputs.
struct Walker<'a> {
    /// The context of what is being walked.
    context: Context,
    /// The traits of the crate.
    traits: &'a Traits,
    /// The sites found.
    sites: Vec<Site<'a>>,
}

impl Walker<'_> {
    /// Walks `inner` with `context`, then restores the current one.
    fn within(&mut self, context: Context, inner: impl FnOnce(&mut Self)) {
        let saved = self.context;
        self.context = context;
        inner(self);
        self.context = saved;
    }
}

impl<'a> Visit<'a> for Walker<'a> {
    fn visit_item(&mut self, item: &'a syn::Item) {
        if !test_code(operators_attrs(item)) {
            visit::visit_item(self, item);
        }
    }

    fn visit_item_fn(&mut self, f: &'a syn::ItemFn) {
        if f.sig.unsafety.is_some() {
            return;
        }
        let context = Context {
            constant: f.sig.constness.is_some(),
            element: false,
        };
        self.within(context, |walker| walker.visit_block(&f.block));
    }

    fn visit_impl_item_fn(&mut self, f: &'a syn::ImplItemFn) {
        if f.sig.unsafety.is_some() || test_code(&f.attrs) {
            return;
        }
        let context = Context {
            constant: f.sig.constness.is_some(),
            element: false,
        };
        self.within(context, |walker| walker.visit_block(&f.block));
    }

    fn visit_trait_item_fn(&mut self, f: &'a syn::TraitItemFn) {
        if f.sig.unsafety.is_some() || test_code(&f.attrs) {
            return;
        }
        let context = Context {
            constant: f.sig.constness.is_some(),
            element: false,
        };
        if let Some(block) = &f.default {
            self.within(context, |walker| walker.visit_block(block));
        }
    }

    fn visit_item_impl(&mut self, item: &'a syn::ItemImpl) {
        if item.unsafety.is_some() || test_code(&item.attrs) {
            return;
        }
        if item.trait_.is_some() {
            self.sites.push(Site {
                node: Node::TraitImpl(item),
                context: self.context,
                traits: self.traits,
            });
        }
        for member in &item.items {
            self.visit_impl_item(member);
        }
    }

    fn visit_item_use(&mut self, item: &'a syn::ItemUse) {
        self.sites.push(Site {
            node: Node::Use(item),
            context: self.context,
            traits: self.traits,
        });
    }

    fn visit_item_const(&mut self, item: &'a syn::ItemConst) {
        self.constant_value(&item.expr);
    }

    fn visit_item_static(&mut self, item: &'a syn::ItemStatic) {
        self.constant_value(&item.expr);
    }

    fn visit_impl_item_const(&mut self, item: &'a syn::ImplItemConst) {
        self.constant_value(&item.expr);
    }

    fn visit_item_enum(&mut self, _: &'a syn::ItemEnum) {}

    fn visit_item_foreign_mod(&mut self, _: &'a syn::ItemForeignMod) {}

    fn visit_expr_unsafe(&mut self, _: &'a syn::ExprUnsafe) {}

    fn visit_type(&mut self, _: &'a syn::Type) {}

    fn visit_pat(&mut self, _: &'a syn::Pat) {}

    fn visit_attribute(&mut self, _: &'a Attribute) {}

    fn visit_macro(&mut self, _: &'a syn::Macro) {}

    fn visit_generic_argument(&mut self, _: &'a syn::GenericArgument) {}

    fn visit_expr_repeat(&mut self, repeat: &'a syn::ExprRepeat) {
        // The length is part of the type.
        self.visit_expr(&repeat.expr);
    }

    fn visit_stmt(&mut self, stmt: &'a syn::Stmt) {
        if let syn::Stmt::Item(item) = stmt {
            self.visit_item(item);
            return;
        }
        self.sites.push(Site {
            node: Node::Stmt(stmt),
            context: self.context,
            traits: self.traits,
        });
        visit::visit_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        self.sites.push(Site {
            node: Node::Expr(expr),
            context: self.context,
            traits: self.traits,
        });
        let context = Context {
            element: false,
            ..self.context
        };
        self.within(context, |walker| visit::visit_expr(walker, expr));
    }
}

impl<'a> Walker<'a> {
    /// Walks a `const`'s or `static`'s value: code evaluated while
    /// compiling, whose array elements are a table's.
    fn constant_value(&mut self, expr: &'a Expr) {
        let constant = Context {
            constant: true,
            element: false,
        };
        self.within(constant, |walker| match expr {
            Expr::Array(array) => {
                walker.sites.push(Site {
                    node: Node::Expr(expr),
                    context: constant,
                    traits: walker.traits,
                });
                for element in &array.elems {
                    let context = Context {
                        constant: true,
                        element: true,
                    };
                    walker.within(context, |walker| walker.visit_expr(element));
                }
            }
            _ => walker.visit_expr(expr),
        });
    }
}

/// The attributes of an item, for the test-code check.
fn operators_attrs(item: &syn::Item) -> &[Attribute] {
    match item {
        syn::Item::Const(i) => &i.attrs,
        syn::Item::Fn(i) => &i.attrs,
        syn::Item::Impl(i) => &i.attrs,
        syn::Item::Mod(i) => &i.attrs,
        syn::Item::Static(i) => &i.attrs,
        syn::Item::Trait(i) => &i.attrs,
        _ => &[],
    }
}

#[cfg(test)]
#[path = "../../tests/unit/mutate/mod.rs"]
mod tests;
