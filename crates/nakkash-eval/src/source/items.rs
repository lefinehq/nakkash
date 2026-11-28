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
//!   are part of that function: its digest and names cover them.
//! - **An impl or a trait** is recorded by its header, and each of its items
//!   as an item of its own, named by the impl's self type and trait.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Component, Path, PathBuf};

use nakkash_format::{Diagnostic, Kind, Place, Result};
use proc_macro2::{Span, TokenStream};
use quote::ToTokens;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Attribute, Expr, ExprLit, ImplItem, Lit, Meta, Token, TraitItem, Type};

use super::crates::CrateRoot;
use super::names::{self, Walked};
use super::{
    CfgKind, Ident, IncludeKind, Includes, Item, ItemKey, ItemKind, ItemPath, Reason, RepoPath,
    SourceIndex, Unmodelled,
};

/// `cfg` options that select no platform code, by sort; any other option,
/// a build script's included, may.
const CFG_OPTIONS: &[(&str, CfgKind)] = &[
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
const TEST_ATTRIBUTES: &[&str] = &["test", "bench"];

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
            ancestors: Vec::new(),
        }];
        while let Some(module) = pending.pop() {
            let children = indexer.file(module)?;
            pending.extend(children.into_iter().rev());
        }
    }
    Ok(indexer.index)
}

/// The index being made.
struct Indexer {
    /// The tree's top folder, with links resolved.
    tree: PathBuf,
    /// What was found so far.
    index: SourceIndex,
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
    /// The files of the modules it is in, to refuse a cycle.
    ancestors: Vec<PathBuf>,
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
}

/// What a module's or an item's attributes say.
#[derive(Debug, Default)]
struct Attrs {
    /// It is compiled only into tests.
    test: bool,
    /// The strongest `cfg` it is compiled under.
    cfg: Option<CfgKind>,
    /// Its `#[path]`.
    path: Option<String>,
    /// Its `#[cfg_attr(…, path = …)]`s, each with the sort of its `cfg`.
    cfg_paths: Vec<(String, CfgKind)>,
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
    /// A function's signature and attributes.
    signature: Option<TokenStream>,
    /// Its span.
    span: Span,
    /// The strongest `cfg` it is compiled under.
    cfg: Option<CfgKind>,
    /// What the impl or trait it is in names.
    inherited: &'a BTreeSet<Ident>,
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
                ..module
            };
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
        let none = BTreeSet::new();
        let found = |what, name: Option<&syn::Ident>, signature| Found {
            what,
            path: Indexer::path(module, None, None, name.map(unraw)),
            header: None,
            tokens: item.to_token_stream(),
            signature,
            span: item.span(),
            cfg,
            inherited: &none,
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
            syn::Item::Use(_) => found(Ok(ItemKind::Use), None, None),
            syn::Item::ExternCrate(e) => {
                let bound = e.rename.as_ref().map_or(&e.ident, |(_, name)| name);
                found(Ok(ItemKind::ExternCrate), Some(bound), None)
            }
            syn::Item::Macro(m) if m.mac.path.is_ident("macro_rules") => {
                found(Ok(ItemKind::MacroRules), m.ident.as_ref(), None)
            }
            syn::Item::Macro(m) => found(
                Err(Reason::ItemMacro),
                m.mac.path.segments.last().map(|s| &s.ident),
                None,
            ),
            syn::Item::Trait(t) => return self.declared_trait(module, t, cfg),
            syn::Item::Impl(i) => return self.declared_impl(module, i, cfg),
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
                signature: None,
                span: declared.span(),
                cfg,
                inherited: &none,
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
                    signature,
                    span: member.span(),
                    cfg: cfg.max(attrs.cfg),
                    inherited: &inherited,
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
                signature: None,
                span: declared.span(),
                cfg,
                inherited: &none,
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
                    signature,
                    span: member.span(),
                    cfg: cfg.max(attrs.cfg),
                    inherited: &inherited,
                },
            );
        }
        Ok(())
    }

    /// A `mod`: an inline one is walked now; a file is queued, or listed as
    /// a test file when the module is test code.
    fn module(
        &mut self,
        module: &Module,
        declared: &syn::ItemMod,
        attrs: &Attrs,
        children: &mut Vec<Module>,
    ) -> Result<()> {
        let name = unraw(&declared.ident);
        let cfg = module.cfg.max(attrs.cfg);
        let mut path = module.path.clone();
        path.push(name.clone());
        if let Some((_, items)) = &declared.content {
            if attrs.test {
                return Ok(());
            }
            let dir = match &attrs.path {
                Some(folder) => normal(&module.dir.join(folder)),
                None => module
                    .dir
                    .join(module.relative.as_deref().unwrap_or_default())
                    .join(&name),
            };
            let inline = Module {
                path,
                dir,
                relative: None,
                cfg,
                ..module.clone()
            };
            return self.items(&inline, items, children);
        }
        let files = self.module_files(module, &name, attrs, declared.span())?;
        for ModuleFile {
            file,
            dir,
            relative,
            condition,
        } in files
        {
            let lines = lines(declared.span());
            let repo = self.repo(&file);
            match (attrs.test, repo, file.exists()) {
                (true, Some(repo), true) => {
                    self.index.test_files.insert(repo);
                }
                (true, _, _) => {}
                (false, None, _) => self.opaque(module, declared, Reason::OutsideTree, cfg),
                (false, Some(_), false) => {
                    self.opaque(module, declared, Reason::MissingModule, cfg)
                }
                (false, Some(repo), true) => {
                    if module.ancestors.contains(&file) || module.file == file {
                        return Err(Diagnostic::new(
                            Kind::Invalid,
                            format!("the module `{name}` is the file `{repo}`, which it is in"),
                        )
                        .at(Place::other(format!("{}:{}", module.repo, lines.0)))
                        .expected("a module tree without a cycle"));
                    }
                    let mut ancestors = module.ancestors.clone();
                    ancestors.push(module.file.clone());
                    children.push(Module {
                        krate: module.krate.clone(),
                        path: path.clone(),
                        file,
                        repo,
                        dir,
                        relative,
                        cfg: cfg.max(condition),
                        ancestors,
                    });
                }
            }
        }
        Ok(())
    }

    /// The files `mod name;` in `module` may be, each with the folder its
    /// own modules resolve from, its relative name, and the `cfg` that
    /// selects it.
    fn module_files(
        &self,
        module: &Module,
        name: &str,
        attrs: &Attrs,
        span: Span,
    ) -> Result<Vec<ModuleFile>> {
        let at_path = |path: &str, condition| {
            let file = normal(&module.dir.join(path));
            let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
            ModuleFile {
                file,
                dir,
                relative: None,
                condition,
            }
        };
        let mut files: Vec<_> = (attrs.cfg_paths.iter())
            .map(|(path, condition)| at_path(path, Some(*condition)))
            .collect();
        if let Some(path) = &attrs.path {
            files.push(at_path(path, None));
            return Ok(files);
        }
        let base = module
            .dir
            .join(module.relative.as_deref().unwrap_or_default());
        let flat = base.join(format!("{name}.rs"));
        let nested = base.join(name).join("mod.rs");
        match (flat.exists(), nested.exists()) {
            (true, true) => {
                return Err(Diagnostic::new(
                    Kind::Conflict,
                    format!(
                        "the module `{name}` is both `{}` and `{}`",
                        self.shown(&flat),
                        self.shown(&nested)
                    ),
                )
                .at(Place::other(format!("{}:{}", module.repo, lines(span).0)))
                .expected("one file for each module"));
            }
            (false, true) => files.push(ModuleFile {
                file: nested,
                dir: base.join(name),
                relative: None,
                condition: None,
            }),
            _ => files.push(ModuleFile {
                file: flat,
                dir: base,
                relative: Some(name.to_owned()),
                condition: None,
            }),
        }
        Ok(files)
    }

    /// Records a `mod` whose file the model cannot read.
    fn opaque(
        &mut self,
        module: &Module,
        declared: &syn::ItemMod,
        reason: Reason,
        cfg: Option<CfgKind>,
    ) {
        let none = BTreeSet::new();
        self.record(
            module,
            Found {
                what: Err(reason),
                path: Indexer::path(module, None, None, Some(unraw(&declared.ident))),
                header: None,
                tokens: declared.to_token_stream(),
                signature: None,
                span: declared.span(),
                cfg,
                inherited: &none,
            },
        );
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
        for (reason, lines) in opaque {
            self.index.unmodelled.push(Unmodelled {
                key: key.clone(),
                reason,
                file: module.repo.clone(),
                lines,
                cfg: found.cfg,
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
                tokens: digest,
                signature: found.signature.map(|tokens| names::walk(tokens).digest),
                names,
            }),
            Err(reason) => self.index.unmodelled.push(Unmodelled {
                key,
                reason,
                file: module.repo.clone(),
                lines,
                cfg: found.cfg,
                tokens: digest,
                names,
            }),
        }
    }
}

/// A function's sort: `const fn` or not.
fn fn_kind(sig: &syn::Signature) -> ItemKind {
    match sig.constness {
        Some(_) => ItemKind::ConstFn,
        None => ItemKind::Fn,
    }
}

/// A function's signature with its attributes and visibility.
fn signature(attrs: &[Attribute], vis: &syn::Visibility, sig: &syn::Signature) -> TokenStream {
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
fn type_name(ty: &Type) -> String {
    match ty {
        Type::Path(path) if path.qself.is_none() => {
            path.path.segments.last().map(|s| unraw(&s.ident))
        }
        _ => None,
    }
    .unwrap_or_else(|| names::spell(ty.to_token_stream()))
}

/// An identifier without the `r#` of a raw one.
fn unraw(ident: &syn::Ident) -> String {
    Ident::new(ident.to_string()).as_str().to_owned()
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

/// The attributes of an item.
fn item_attrs(item: &syn::Item) -> &[Attribute] {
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
fn impl_item_attrs(item: &ImplItem) -> &[Attribute] {
    match item {
        ImplItem::Const(i) => &i.attrs,
        ImplItem::Fn(i) => &i.attrs,
        ImplItem::Type(i) => &i.attrs,
        ImplItem::Macro(i) => &i.attrs,
        _ => &[],
    }
}

/// The attributes of a trait's item.
fn trait_item_attrs(item: &TraitItem) -> &[Attribute] {
    match item {
        TraitItem::Const(i) => &i.attrs,
        TraitItem::Fn(i) => &i.attrs,
        TraitItem::Type(i) => &i.attrs,
        TraitItem::Macro(i) => &i.attrs,
        _ => &[],
    }
}

/// What `list` says of the code it is on.
fn attrs(list: &[Attribute]) -> Attrs {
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
                }
                Err(_) => found.cfg = Some(CfgKind::Platform),
            },
            ("cfg_attr", Meta::List(list)) => cfg_attr(&list.tokens, &mut found),
            ("path", Meta::NameValue(pair)) => found.path = string(&pair.value),
            _ => {}
        }
    }
    found
}

/// What `#[cfg_attr(predicate, attributes…)]` says: its predicate's sort,
/// and a `path` or `cfg` it sets.
fn cfg_attr(tokens: &TokenStream, found: &mut Attrs) {
    let parsed = syn::parse::Parser::parse2(
        Punctuated::<Meta, Token![,]>::parse_terminated,
        tokens.clone(),
    );
    let Ok(list) = parsed else {
        found.cfg = Some(CfgKind::Platform);
        return;
    };
    let mut list = list.into_iter();
    let condition = list
        .next()
        .and_then(|predicate| cfg_kind(&predicate))
        .unwrap_or(CfgKind::Other);
    found.cfg = found.cfg.max(Some(condition));
    for attribute in list {
        match &attribute {
            Meta::NameValue(pair) if pair.path.is_ident("path") => {
                found
                    .cfg_paths
                    .extend(string(&pair.value).map(|path| (path, condition)));
            }
            Meta::List(inner) if inner.path.is_ident("cfg") => {
                let kind = inner.parse_args::<Meta>().ok().and_then(|p| cfg_kind(&p));
                found.cfg = found.cfg.max(Some(kind.unwrap_or(CfgKind::Platform)));
            }
            Meta::List(inner) if inner.path.is_ident("cfg_attr") => cfg_attr(&inner.tokens, found),
            _ => {}
        }
    }
}

/// A string literal's value.
fn string(expr: &Expr) -> Option<String> {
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
fn nested(list: &syn::MetaList) -> Option<Vec<Meta>> {
    list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
        .ok()
        .map(|list| list.into_iter().collect())
}

/// Whether a `cfg` predicate holds only when compiling tests.
fn only_in_tests(predicate: &Meta) -> bool {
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
fn cfg_kind(predicate: &Meta) -> Option<CfgKind> {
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

#[cfg(test)]
#[path = "../../tests/unit/source/items.rs"]
mod tests;
