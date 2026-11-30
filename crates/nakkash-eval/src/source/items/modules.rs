//! Modules: inline ones walked, files found as the compiler finds them,
//! and each module's declaration recorded.

use std::collections::BTreeSet;
use std::path::Path;

use nakkash_format::{Diagnostic, Kind, Place, Result};
use proc_macro2::{Span, TokenStream};
use quote::ToTokens;
use syn::spanned::Spanned;

use super::super::cfg::Cfg;
use super::super::names;
use super::super::{CfgKind, Declares, ItemPath, ModuleDecl, Reason, TokenDigest};
use super::attrs::Attrs;
use super::declares::unraw;
use super::{Declared, Found, Indexer, Module, ModuleFile, lines, normal};

/// The header that tells a module's key from an item's of the same path.
pub(super) const MODULE_HEADER: &str = "mod";

impl Indexer {
    /// A `mod`: an inline one is walked now; a file is queued, or listed as
    /// a test file when the module is test code.
    pub(super) fn module(
        &mut self,
        module: &Module,
        declared: &syn::ItemMod,
        attrs: &Attrs,
        children: &mut Vec<Module>,
    ) -> Result<()> {
        let name = unraw(&declared.ident);
        let cfg = module.cfg.max(attrs.cfg);
        let conditions = [module.conditions.as_slice(), &attrs.conditions].concat();
        let attr_conditions = [module.attr_conditions.as_slice(), &attrs.attr_conditions].concat();
        let mut path = module.path.clone();
        path.push(name.clone());
        // The declaration without the module's items: its attributes (an
        // inline module's inner ones too), visibility and name; and the
        // same with its visibility made private.
        let head = |vis: &syn::Visibility| {
            let mut head = TokenStream::new();
            for attr in &declared.attrs {
                attr.to_tokens(&mut head);
            }
            vis.to_tokens(&mut head);
            declared.mod_token.to_tokens(&mut head);
            declared.ident.to_tokens(&mut head);
            names::walk(head).digest
        };
        let decl = Declared {
            digest: head(&declared.vis),
            bare: head(&syn::Visibility::Inherited),
            file: module.repo.clone(),
            lines: lines(declared.span()),
        };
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
                conditions,
                attr_conditions,
                declared: decl,
                ..module.clone()
            };
            let inner = names::walk(TokenStream::new()).digest;
            self.declare(&inline, inner);
            return self.items(&inline, items, children);
        }
        let files = self.module_files(module, &name, attrs, declared.span())?;
        for ModuleFile {
            file,
            dir,
            relative,
            condition,
            chosen,
        } in files
        {
            let lines = lines(declared.span());
            let repo = self.repo(&file);
            match (attrs.test, repo, file.exists()) {
                (true, Some(repo), true) => {
                    self.index.test_files.insert(repo);
                }
                (true, _, _) => {}
                (false, None, _) => self.opaque(
                    module,
                    declared,
                    Reason::OutsideTree,
                    cfg,
                    conditions.iter().cloned().chain(chosen).collect(),
                ),
                (false, Some(_), false) => self.opaque(
                    module,
                    declared,
                    Reason::MissingModule,
                    cfg,
                    conditions.iter().cloned().chain(chosen).collect(),
                ),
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
                        conditions: conditions.iter().cloned().chain(chosen).collect(),
                        attr_conditions: attr_conditions.clone(),
                        declared: decl.clone(),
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
    pub(super) fn module_files(
        &self,
        module: &Module,
        name: &str,
        attrs: &Attrs,
        span: Span,
    ) -> Result<Vec<ModuleFile>> {
        let at_path = |path: &str, condition, chosen| {
            let file = normal(&module.dir.join(path));
            let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
            ModuleFile {
                file,
                dir,
                relative: None,
                condition,
                chosen,
            }
        };
        let mut files: Vec<_> = (attrs.cfg_paths.iter())
            .map(|(path, condition, chosen)| at_path(path, Some(*condition), Some(chosen.clone())))
            .collect();
        // The module's own file is its file when no `cfg_attr` path holds.
        let otherwise = (!attrs.cfg_paths.is_empty()).then(|| {
            let chosen = attrs.cfg_paths.iter().map(|(_, _, chosen)| chosen.clone());
            Cfg::Not(Box::new(Cfg::Any(chosen.collect())))
        });
        if let Some(path) = &attrs.path {
            files.push(at_path(path, None, otherwise));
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
                chosen: otherwise,
            }),
            _ => files.push(ModuleFile {
                file: flat,
                dir: base,
                relative: Some(name.to_owned()),
                condition: None,
                chosen: otherwise,
            }),
        }
        Ok(files)
    }

    /// Records a `mod` whose file the model cannot read.
    pub(super) fn opaque(
        &mut self,
        module: &Module,
        declared: &syn::ItemMod,
        reason: Reason,
        cfg: Option<CfgKind>,
        conditions: Vec<Cfg>,
    ) {
        let none = BTreeSet::new();
        self.record(
            module,
            Found {
                what: Err(reason),
                path: Indexer::path(module, None, None, Some(unraw(&declared.ident))),
                header: None,
                tokens: declared.to_token_stream(),
                bare: super::visibility::bare(declared),
                signature: None,
                span: declared.span(),
                cfg,
                conditions,
                attr_conditions: module.attr_conditions.clone(),
                declares: Declares::default(),
                inherited: &none,
                nested: Vec::new(),
            },
        );
    }

    /// Records `module`'s declaration, with the digest of its file's inner
    /// attributes.
    pub(super) fn declare(&mut self, module: &Module, inner: TokenDigest) {
        let (parent, name) = match module.path.split_last() {
            Some((name, parent)) => (parent.to_vec(), Some(name.clone())),
            None => (Vec::new(), None),
        };
        let path = ItemPath {
            krate: module.krate.clone(),
            module: parent,
            impl_of: None,
            trait_of: None,
            name,
        };
        let key = self.key(path, Some(MODULE_HEADER.to_owned()));
        self.index.modules.push(ModuleDecl {
            key,
            file: module.declared.file.clone(),
            lines: module.declared.lines,
            cfg: module.cfg,
            conditions: module.conditions.clone(),
            declared: module.declared.digest,
            bare: module.declared.bare,
            inner,
        });
    }
}
