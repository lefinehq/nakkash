//! Every item of the crates a binary is built from: each crate's module
//! tree walked from its root as the compiler walks it, each item recorded
//! with its lines, its `cfg`, its token digest and its names.
//!
//! - **Module files** are found as the compiler finds them: `mod x;` is
//!   `x.rs` or `x/mod.rs` beside a root or `mod.rs` file, and under a folder
//!   named after any other file; `#[path]` is relative to the declaring
//!   file's folder, or, inside an inline module, to that module's folder; a
//!   file loaded by `#[path]` owns its folder as a `mod.rs` file does. A
//!   `#[cfg_attr(…, path = …)]` is followed too, with every other file the
//!   module may be, under its `cfg`.
//! - **Test code** is left out: a module or item under a `cfg` that holds
//!   only with `test`, and a `#[test]` or `#[bench]` function. The files of
//!   modules left out are listed in [`SourceIndex::test_files`].
//! - **Items inside a function body** (nested functions, closures, items)
//!   are part of that function: its digest and names cover them. One that
//!   acts outside the body (an `impl`, an exported macro or symbol) is
//!   also recorded as code the model cannot see into
//!   ([`Reason::NestedItem`]).
//! - **A `use` line** is keyed by what it imports (`uses`), so removing
//!   one changes the key of no other.
//! - **A visibility** is left out of a second digest of each item
//!   (`visibility`), so a change to it alone tells itself apart.
//! - **An impl or a trait** is recorded by its header, and each of its items
//!   as an item of its own, named by the impl's self type and trait.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Component, Path, PathBuf};

use nakkash_format::{Diagnostic, Kind, Place, Result};
use proc_macro2::{Span, TokenStream};
use quote::ToTokens;
use syn::spanned::Spanned;
use syn::{ImplItem, TraitItem};

use super::cfg::Cfg;
use super::crates::CrateRoot;
use super::names::{self, Walked};
use super::{
    CfgKind, Declares, Ident, IncludeKind, Includes, Item, ItemKey, ItemKind, ItemPath, Reason,
    RepoPath, SourceIndex, TokenDigest, Unmodelled,
};

mod attrs;
mod declares;
mod modules;
mod nested;
mod uses;
mod visibility;

use attrs::{attrs, impl_item_attrs, item_attrs, trait_item_attrs};
use declares::{declares, fn_kind, signature, type_name, type_names, unraw};
use nested::{Nested, binary_wide, holds, outward};
use syn::visit::Visit;

/// Every item of the crates `roots` of the tree whose top folder is `tree`.
///
/// # Errors
/// An I/O diagnostic when `tree` or a module's file cannot be read; a
/// syntax one, at the file's line and column, when a file does not read as
/// Rust; a conflict when a module is both `x.rs` and `x/mod.rs`; an invalid
/// one when a module's file includes itself.
pub fn index(tree: &Path, roots: &[CrateRoot]) -> Result<SourceIndex> {
    let tree = tree
        .canonicalize()
        .map_err(|e| Diagnostic::io("resolve", tree, &e))?;
    let mut indexer = Indexer {
        tree,
        index: SourceIndex::default(),
        counts: HashMap::new(),
        writes_impl: BTreeSet::new(),
        calls: Vec::new(),
    };
    for root in roots {
        let file = root.root.under(&indexer.tree);
        let mut pending = vec![Module {
            krate: root.krate.clone(),
            path: Vec::new(),
            dir: file.parent().map(Path::to_path_buf).unwrap_or_default(),
            relative: None,
            repo: root.root.clone(),
            file,
            cfg: None,
            conditions: Vec::new(),
            attr_conditions: Vec::new(),
            declared: Declared {
                digest: names::walk(TokenStream::new()).digest,
                bare: names::walk(TokenStream::new()).digest,
                file: root.root.clone(),
                lines: (1, 1),
            },
            ancestors: Vec::new(),
        }];
        while let Some(module) = pending.pop() {
            let children = indexer.file(module)?;
            pending.extend(children.into_iter().rev());
        }
    }
    // A macro call inside a body stands when a macro of the tree of its
    // name writes an `impl`, wherever that macro is defined.
    let Indexer {
        mut index,
        writes_impl,
        calls,
        ..
    } = indexer;
    index.unmodelled.extend(
        (calls.into_iter())
            .filter(|(name, _)| writes_impl.contains(name))
            .map(|(_, entry)| entry),
    );
    Ok(index)
}

/// The index being made.
struct Indexer {
    /// The tree's top folder, with links resolved.
    tree: PathBuf,
    /// What was found so far.
    index: SourceIndex,
    /// The `macro_rules!` of the tree, at any depth, whose definition
    /// writes an `impl`.
    writes_impl: BTreeSet<Ident>,
    /// The macro calls inside bodies that stand only if a macro of their
    /// name writes an `impl`, with that name.
    calls: Vec<(Ident, Unmodelled)>,
    /// How many items have each path and header so far.
    counts: HashMap<(ItemPath, Option<String>), u32>,
}

/// A module being walked.
#[derive(Debug, Clone)]
struct Module {
    /// The crate's name.
    krate: String,
    /// The modules from the crate's root.
    path: Vec<String>,
    /// The file it is written in.
    file: PathBuf,
    /// That file from the tree's top folder.
    repo: RepoPath,
    /// The folder its `mod` declarations resolve from (the compiler's
    /// module directory).
    dir: PathBuf,
    /// For a file that is no root or `mod.rs`, its name: its modules'
    /// files are under a folder of that name.
    relative: Option<String>,
    /// The strongest `cfg` it is compiled under.
    cfg: Option<CfgKind>,
    /// The `cfg` predicates it is compiled under.
    conditions: Vec<Cfg>,
    /// The predicates of the `cfg_attr`s on it and the modules it is in.
    attr_conditions: Vec<Cfg>,
    /// Its declaration: `mod name;` with its attributes.
    declared: Declared,
    /// The files of the modules it is in, to refuse a cycle.
    ancestors: Vec<PathBuf>,
}

/// A module's declaration, as a [`ModuleDecl`](super::ModuleDecl) records it.
#[derive(Debug, Clone)]
struct Declared {
    /// The digest of `mod name` with its attributes.
    digest: TokenDigest,
    /// The same, its visibility made private.
    bare: TokenDigest,
    /// The file it is written in.
    file: RepoPath,
    /// Its lines.
    lines: (u32, u32),
}

/// A file a `mod` may be.
#[derive(Debug)]
struct ModuleFile {
    /// The file.
    file: PathBuf,
    /// The folder its own `mod` declarations resolve from.
    dir: PathBuf,
    /// Its name, when it is no `mod.rs` file and no `#[path]` named it.
    relative: Option<String>,
    /// The sort of the `cfg_attr` that selects it, if one does.
    condition: Option<CfgKind>,
    /// The predicate under which it is the module's file, when it is one
    /// of several.
    chosen: Option<Cfg>,
}

/// A thing to record: an item, or code the model cannot see into.
struct Found<'a> {
    /// An item's sort, or why it cannot be seen into.
    what: std::result::Result<ItemKind, Reason>,
    /// Its path.
    path: ItemPath,
    /// The header of the impl it is in or is.
    header: Option<String>,
    /// Its tokens.
    tokens: TokenStream,
    /// Its tokens with every visibility made private.
    bare: TokenStream,
    /// A function's signature and attributes.
    signature: Option<TokenStream>,
    /// Its span.
    span: Span,
    /// The strongest `cfg` it is compiled under.
    cfg: Option<CfgKind>,
    /// The `cfg` predicates it is compiled under.
    conditions: Vec<Cfg>,
    /// The `cfg_attr` predicates that choose its attributes.
    attr_conditions: Vec<Cfg>,
    /// The names it declares.
    declares: Declares,
    /// What the impl or trait it is in names.
    inherited: &'a BTreeSet<Ident>,
    /// What its bodies hold that acts outside them, and itself when it
    /// reaches every frame without a name.
    nested: Vec<Nested>,
}

impl Indexer {
    /// Reads and walks one module's file; returns the modules it declares
    /// in other files.
    fn file(&mut self, module: Module) -> Result<Vec<Module>> {
        let text = fs::read_to_string(&module.file)
            .map_err(|e| Diagnostic::io("read", &module.file, &e))?;
        self.index.files.insert(module.repo.clone());
        let parsed = syn::parse_file(&text).map_err(|e| {
            let at = e.span().start();
            Diagnostic::new(Kind::Syntax, format!("the file does not read as Rust: {e}"))
                .at(Place::other(format!(
                    "{}:{}:{}",
                    module.repo,
                    at.line,
                    at.column + 1
                )))
                .expected("Rust the compiler reads")
        })?;
        let attrs = attrs(&parsed.attrs);
        let mut children = Vec::new();
        if !attrs.test {
            let module = Module {
                cfg: module.cfg.max(attrs.cfg),
                conditions: [module.conditions.as_slice(), &attrs.conditions].concat(),
                attr_conditions: [module.attr_conditions.as_slice(), &attrs.attr_conditions]
                    .concat(),
                ..module
            };
            let mut inner = TokenStream::new();
            for attr in &parsed.attrs {
                attr.to_tokens(&mut inner);
            }
            let inner = names::walk(inner).digest;
            self.declare(&module, inner);
            self.items(&module, &parsed.items, &mut children)?;
        }
        drop(parsed);
        // The spans of this file are no longer needed: free their lines.
        proc_macro2::extra::invalidate_current_thread_spans();
        Ok(children)
    }

    /// Walks the items of `module`.
    fn items(
        &mut self,
        module: &Module,
        items: &[syn::Item],
        children: &mut Vec<Module>,
    ) -> Result<()> {
        items
            .iter()
            .try_for_each(|item| self.item(module, item, children))
    }

    /// The path of an item of `module`.
    fn path(
        module: &Module,
        impl_of: Option<String>,
        trait_of: Option<String>,
        name: Option<String>,
    ) -> ItemPath {
        ItemPath {
            krate: module.krate.clone(),
            module: module.path.clone(),
            impl_of,
            trait_of,
            name,
        }
    }

    /// Walks one item of `module`.
    fn item(
        &mut self,
        module: &Module,
        item: &syn::Item,
        children: &mut Vec<Module>,
    ) -> Result<()> {
        let attrs = attrs(item_attrs(item));
        if let syn::Item::Mod(declared) = item {
            return self.module(module, declared, &attrs, children);
        }
        if attrs.test {
            return Ok(());
        }
        let cfg = module.cfg.max(attrs.cfg);
        let conditions = [module.conditions.as_slice(), &attrs.conditions].concat();
        let attr_conditions = [module.attr_conditions.as_slice(), &attrs.attr_conditions].concat();
        let none = BTreeSet::new();
        let found = |what, name: Option<&syn::Ident>, signature| Found {
            what,
            path: Indexer::path(module, None, None, name.map(unraw)),
            header: None,
            tokens: item.to_token_stream(),
            bare: visibility::bare(item),
            signature,
            span: item.span(),
            cfg,
            conditions: conditions.clone(),
            attr_conditions: attr_conditions.clone(),
            declares: declares(item),
            inherited: &none,
            nested: (outward(|outward| outward.visit_item(item)).into_iter())
                .chain(binary_wide(item))
                .collect(),
        };
        let found = match item {
            syn::Item::Fn(f) => found(
                Ok(fn_kind(&f.sig)),
                Some(&f.sig.ident),
                Some(signature(&f.attrs, &f.vis, &f.sig)),
            ),
            syn::Item::Const(c) => found(Ok(ItemKind::Const), Some(&c.ident), None),
            syn::Item::Static(s) => found(Ok(ItemKind::Static), Some(&s.ident), None),
            syn::Item::Struct(s) => found(Ok(ItemKind::Struct), Some(&s.ident), None),
            syn::Item::Enum(e) => found(Ok(ItemKind::Enum), Some(&e.ident), None),
            syn::Item::Union(u) => found(Ok(ItemKind::Union), Some(&u.ident), None),
            syn::Item::Type(t) => found(Ok(ItemKind::Type), Some(&t.ident), None),
            syn::Item::Use(u) => Found {
                header: Some(uses::header(u)),
                ..found(Ok(ItemKind::Use), None, None)
            },
            syn::Item::ExternCrate(e) => {
                let bound = e.rename.as_ref().map_or(&e.ident, |(_, name)| name);
                found(Ok(ItemKind::ExternCrate), Some(bound), None)
            }
            syn::Item::Macro(m) if m.mac.path.is_ident("macro_rules") => {
                if let Some(name) = m.ident.as_ref().filter(|_| holds(&m.mac.tokens, &["impl"])) {
                    self.writes_impl.insert(Ident::new(unraw(name)));
                }
                found(Ok(ItemKind::MacroRules), m.ident.as_ref(), None)
            }
            syn::Item::Macro(m) => found(
                Err(Reason::ItemMacro),
                m.mac.path.segments.last().map(|s| &s.ident),
                None,
            ),
            syn::Item::Trait(t) => {
                return self.declared_trait(module, t, cfg, (conditions, attr_conditions));
            }
            syn::Item::Impl(i) => {
                return self.declared_impl(module, i, cfg, (conditions, attr_conditions));
            }
            syn::Item::ForeignMod(_) => found(Err(Reason::ForeignItems), None, None),
            _ => found(Err(Reason::OtherSyntax), None, None),
        };
        self.record(module, found);
        Ok(())
    }

    /// A trait: its header, then each of its items, named by the trait.
    fn declared_trait(
        &mut self,
        module: &Module,
        declared: &syn::ItemTrait,
        cfg: Option<CfgKind>,
        (conditions, attr_conditions): (Vec<Cfg>, Vec<Cfg>),
    ) -> Result<()> {
        let name = unraw(&declared.ident);
        let header = syn::ItemTrait {
            items: Vec::new(),
            ..declared.clone()
        };
        let tokens = header.to_token_stream();
        let inherited = names::named(tokens.clone());
        let none = BTreeSet::new();
        self.record(
            module,
            Found {
                what: Ok(ItemKind::Trait),
                path: Indexer::path(module, None, None, Some(name.clone())),
                header: None,
                tokens,
                bare: visibility::bare(&header),
                signature: None,
                span: declared.span(),
                cfg,
                conditions: conditions.clone(),
                attr_conditions: attr_conditions.clone(),
                declares: Declares::named(&declared.ident),
                inherited: &none,
                nested: Vec::new(),
            },
        );
        for member in &declared.items {
            let attrs = attrs(trait_item_attrs(member));
            if attrs.test {
                continue;
            }
            let (what, ident, signature) = match member {
                TraitItem::Fn(f) => (
                    Ok(fn_kind(&f.sig)),
                    Some(&f.sig.ident),
                    Some(signature(&f.attrs, &syn::Visibility::Inherited, &f.sig)),
                ),
                TraitItem::Const(c) => (Ok(ItemKind::Const), Some(&c.ident), None),
                TraitItem::Type(t) => (Ok(ItemKind::Type), Some(&t.ident), None),
                TraitItem::Macro(m) => (
                    Err(Reason::ItemMacro),
                    m.mac.path.segments.last().map(|s| &s.ident),
                    None,
                ),
                _ => (Err(Reason::OtherSyntax), None, None),
            };
            self.record(
                module,
                Found {
                    what,
                    path: Indexer::path(module, None, Some(name.clone()), ident.map(unraw)),
                    header: None,
                    tokens: member.to_token_stream(),
                    bare: visibility::bare(member),
                    signature,
                    span: member.span(),
                    cfg: cfg.max(attrs.cfg),
                    conditions: [conditions.as_slice(), &attrs.conditions].concat(),
                    attr_conditions: [attr_conditions.as_slice(), &attrs.attr_conditions].concat(),
                    declares: ident.map(Declares::named).unwrap_or_default(),
                    inherited: &inherited,
                    nested: outward(|outward| outward.visit_trait_item(member)),
                },
            );
        }
        Ok(())
    }

    /// An impl: its header, then each of its items, named by the impl's
    /// self type and trait.
    fn declared_impl(
        &mut self,
        module: &Module,
        declared: &syn::ItemImpl,
        cfg: Option<CfgKind>,
        (conditions, attr_conditions): (Vec<Cfg>, Vec<Cfg>),
    ) -> Result<()> {
        let mut spelled = TokenStream::new();
        declared.defaultness.to_tokens(&mut spelled);
        declared.unsafety.to_tokens(&mut spelled);
        declared.impl_token.to_tokens(&mut spelled);
        declared.generics.to_tokens(&mut spelled);
        if let Some((bang, path, for_token)) = &declared.trait_ {
            bang.to_tokens(&mut spelled);
            path.to_tokens(&mut spelled);
            for_token.to_tokens(&mut spelled);
        }
        declared.self_ty.to_tokens(&mut spelled);
        declared.generics.where_clause.to_tokens(&mut spelled);
        let header = Some(names::spell(spelled));
        let impl_of = Some(type_name(&declared.self_ty));
        let trait_of = declared.trait_.as_ref().map(|(bang, path, _)| {
            let name = path
                .segments
                .last()
                .map_or_else(|| names::spell(path.to_token_stream()), |s| unraw(&s.ident));
            match bang {
                Some(_) => format!("!{name}"),
                None => name,
            }
        });
        // The impl's own parameters name no type of the tree.
        let own: BTreeSet<Ident> = (declared.generics.params.iter())
            .filter_map(|param| match param {
                syn::GenericParam::Type(t) => Some(&t.ident),
                syn::GenericParam::Const(c) => Some(&c.ident),
                syn::GenericParam::Lifetime(_) => None,
            })
            .map(|ident| Ident::new(unraw(ident)))
            .collect();
        let head = syn::ItemImpl {
            items: Vec::new(),
            ..declared.clone()
        };
        let tokens = head.to_token_stream();
        let inherited = names::named(tokens.clone());
        let none = BTreeSet::new();
        self.record(
            module,
            Found {
                what: Ok(ItemKind::Impl),
                path: Indexer::path(module, impl_of.clone(), trait_of.clone(), None),
                header: header.clone(),
                tokens,
                bare: visibility::bare(&head),
                signature: None,
                span: declared.span(),
                cfg,
                conditions: conditions.clone(),
                attr_conditions: attr_conditions.clone(),
                declares: Declares {
                    names: (type_names(&declared.self_ty).into_iter())
                        .filter(|name| !own.contains(name))
                        .chain(
                            (trait_of.iter()).map(|name| Ident::new(name.trim_start_matches('!'))),
                        )
                        .collect(),
                    ..Declares::default()
                },
                inherited: &none,
                nested: Vec::new(),
            },
        );
        for member in &declared.items {
            let attrs = attrs(impl_item_attrs(member));
            if attrs.test {
                continue;
            }
            let (what, ident, signature) = match member {
                ImplItem::Fn(f) => (
                    Ok(fn_kind(&f.sig)),
                    Some(&f.sig.ident),
                    Some(signature(&f.attrs, &f.vis, &f.sig)),
                ),
                ImplItem::Const(c) => (Ok(ItemKind::Const), Some(&c.ident), None),
                ImplItem::Type(t) => (Ok(ItemKind::Type), Some(&t.ident), None),
                ImplItem::Macro(m) => (
                    Err(Reason::ItemMacro),
                    m.mac.path.segments.last().map(|s| &s.ident),
                    None,
                ),
                _ => (Err(Reason::OtherSyntax), None, None),
            };
            self.record(
                module,
                Found {
                    what,
                    path: Indexer::path(
                        module,
                        impl_of.clone(),
                        trait_of.clone(),
                        ident.map(unraw),
                    ),
                    header: header.clone(),
                    tokens: member.to_token_stream(),
                    bare: visibility::bare(member),
                    signature,
                    span: member.span(),
                    cfg: cfg.max(attrs.cfg),
                    conditions: [conditions.as_slice(), &attrs.conditions].concat(),
                    attr_conditions: [attr_conditions.as_slice(), &attrs.attr_conditions].concat(),
                    declares: ident.map(Declares::named).unwrap_or_default(),
                    inherited: &inherited,
                    nested: outward(|outward| outward.visit_impl_item(member)),
                },
            );
        }
        Ok(())
    }

    /// `file` from the tree's top folder, when it lies in the tree.
    fn repo(&self, file: &Path) -> Option<RepoPath> {
        let parts: Option<Vec<&str>> = (file.strip_prefix(&self.tree).ok()?.components())
            .map(|part| match part {
                Component::Normal(name) => name.to_str(),
                _ => None,
            })
            .collect();
        RepoPath::try_from(parts?.join("/")).ok()
    }

    /// `file` as a diagnostic shows it: from the tree's top folder when it
    /// lies in the tree.
    fn shown(&self, file: &Path) -> String {
        self.repo(file)
            .map_or_else(|| file.display().to_string(), |repo| repo.to_string())
    }

    /// The key of the next item with `path` and `header`.
    fn key(&mut self, path: ItemPath, header: Option<String>) -> ItemKey {
        let count = self
            .counts
            .entry((path.clone(), header.clone()))
            .or_insert(0);
        let nth = *count;
        *count += 1;
        ItemKey { path, header, nth }
    }

    /// Records `found` in `module`, with the files it includes.
    fn record(&mut self, module: &Module, found: Found<'_>) {
        let key = self.key(found.path, found.header);
        let Walked {
            digest,
            mut names,
            calls,
        } = names::walk(found.tokens);
        let bare = names::walk(found.bare).digest;
        names.extend(found.inherited.iter().cloned());
        let mut opaque = Vec::new();
        for call in &calls {
            let file = call.file.as_ref().map(|file| {
                let base = module.file.parent().unwrap_or(Path::new(""));
                normal(&base.join(file))
            });
            let repo = file.as_deref().and_then(|file| self.repo(file));
            let reason = match (&file, &repo) {
                (None, _) => Some(Reason::ComputedInclude),
                (Some(_), None) => Some(Reason::OutsideTree),
                (Some(_), Some(_)) => {
                    (call.kind == IncludeKind::Rust).then_some(Reason::IncludeRust)
                }
            };
            if let (Some(file), Some(repo)) = (&file, repo) {
                self.index.includes.push(Includes {
                    item: key.clone(),
                    file: repo,
                    kind: call.kind,
                });
                if call.kind == IncludeKind::Rust {
                    // Its identifiers are names of the item that reads it.
                    let lexed = fs::read_to_string(file)
                        .ok()
                        .and_then(|text| text.parse::<TokenStream>().ok());
                    names.extend(lexed.map(names::named).unwrap_or_default());
                }
            }
            opaque.extend(reason.map(|reason| (reason, call.lines)));
        }
        let lines = lines(found.span);
        for nested in found.nested {
            let walked = names::walk(nested.tokens);
            let entry = Unmodelled {
                key: key.clone(),
                reason: nested.reason,
                file: module.repo.clone(),
                lines: self::lines(nested.span),
                cfg: found.cfg,
                conditions: found.conditions.clone(),
                tokens: walked.digest,
                names: walked.names,
            };
            self.writes_impl.extend(nested.defines);
            match nested.calls {
                Some(name) => self.calls.push((name, entry)),
                None => self.index.unmodelled.push(entry),
            }
        }
        for (reason, lines) in opaque {
            self.index.unmodelled.push(Unmodelled {
                key: key.clone(),
                reason,
                file: module.repo.clone(),
                lines,
                cfg: found.cfg,
                conditions: found.conditions.clone(),
                tokens: digest,
                names: names.clone(),
            });
        }
        match found.what {
            Ok(kind) => self.index.items.push(Item {
                key,
                kind,
                file: module.repo.clone(),
                lines,
                cfg: found.cfg,
                conditions: found.conditions,
                attr_conditions: found.attr_conditions,
                tokens: digest,
                bare,
                signature: found.signature.map(|tokens| names::walk(tokens).digest),
                names,
                declares: found.declares,
            }),
            Err(reason) => self.index.unmodelled.push(Unmodelled {
                key,
                reason,
                file: module.repo.clone(),
                lines,
                cfg: found.cfg,
                conditions: found.conditions,
                tokens: digest,
                names,
            }),
        }
    }
}

/// An item's first and last line.
fn lines(span: Span) -> (u32, u32) {
    let line = |line: usize| u32::try_from(line).unwrap_or(u32::MAX);
    (line(span.start().line), line(span.end().line))
}

/// `path` with `.` and `..` resolved by its words alone, as the compiler
/// joins a module's or an include's path.
fn normal(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
#[path = "../../../tests/unit/source/items.rs"]
mod tests;
