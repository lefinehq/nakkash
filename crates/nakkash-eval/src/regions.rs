//! `nakkash-eval regions` (Plan C Task 2): the lines of listed items in a
//! base tree, the only lines a search's candidate may change.
//!
//! A spec lists each region's item as the rules' item matchers do (ruling
//! T7-a): its crate, modules, inherent impl and name. Each is resolved
//! through the source model, never by reading paths by hand, and must be
//! one function or const of the binary's code, compiled on every platform:
//!
//! - found exactly once, outside test code and every `cfg`;
//! - of a kind the [confine table](crate::confine::table) lists (no
//!   `macro_rules!`, no `const fn`);
//! - alone on its lines, so the lines are the item;
//! - its text passing every check [`confine`](crate::confine) holds a
//!   candidate's to ([`text::check`]): no `unsafe` (ruling G7), no refused
//!   name, no item inside a body. A base the checks refuse could not be its
//!   own candidate.
//!
//! A region spans whole lines, from the item's first attribute that is no
//! doc comment (or its first keyword) to its closing brace, the last line's
//! line feed included. Its doc comments stay outside, with the bytes before
//! and after. One region per file (ruling C-G1): its bytes before and after
//! are then each one exact run.
//!
//! The regions file is `nakkash.Regions.1`, with the tree's commit and each
//! region's file, lines and content hash.

use std::fs;
use std::path::{Path, PathBuf};

use nakkash_engine::record::Hex128;
use nakkash_format::{Diagnostic, Kind, Place, Result};
use proc_macro2::LineColumn;
use serde::{Deserialize, Serialize};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

use crate::confine::table::{RegionKind, Table};
use crate::confine::text::{self, Read, Within};
use crate::rules::{ItemPath, RepoPath};
use crate::source::crates::CrateRoot;
use crate::source::{Item, ItemKey, ItemKind, SourceIndex};
use crate::trees::Tree;

/// The tag of a region's content hash.
const HASH: &str = "nakkash-eval region 1";

/// The source model's item kinds as a region names them; the others are
/// never regions.
const KINDS: &[(ItemKind, RegionKind)] = &[
    (ItemKind::Fn, RegionKind::Fn),
    (ItemKind::ConstFn, RegionKind::ConstFn),
    (ItemKind::Const, RegionKind::Const),
    (ItemKind::Static, RegionKind::Static),
    (ItemKind::Struct, RegionKind::Struct),
    (ItemKind::Enum, RegionKind::Enum),
    (ItemKind::Union, RegionKind::Union),
    (ItemKind::Type, RegionKind::Type),
    (ItemKind::Trait, RegionKind::Trait),
    (ItemKind::Impl, RegionKind::Impl),
    (ItemKind::Use, RegionKind::Use),
    (ItemKind::MacroRules, RegionKind::Macro),
    (ItemKind::ExternCrate, RegionKind::ExternCrate),
];

/// The spec `regions` reads: the items to name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    /// The regions, each an item.
    pub region: Vec<RegionSpec>,
}

/// One region of a spec: its id and its item, as the rules' item matchers
/// name items (ruling T7-a), without `trait`: a region is a free item or
/// an inherent impl's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionSpec {
    /// Its id, which a confine verdict names it by.
    pub id: String,
    /// The crate, as Rust names it (`nakkash_raster`).
    #[serde(rename = "crate")]
    pub krate: String,
    /// The modules from the crate's root.
    pub module: Vec<String>,
    /// The inherent impl's self type, for a method or an associated const.
    #[serde(rename = "impl", default, skip_serializing_if = "Option::is_none")]
    pub impl_of: Option<String>,
    /// The item's name.
    pub name: String,
}

impl RegionSpec {
    /// The item's path, as the source model keys it.
    pub fn path(&self) -> ItemPath {
        ItemPath {
            krate: self.krate.clone(),
            module: self.module.clone(),
            impl_of: self.impl_of.clone(),
            trait_of: None,
            name: Some(self.name.clone()),
        }
    }
}

/// The form of a regions file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RegionsSchema {
    /// The form this module writes.
    #[default]
    #[serde(rename = "nakkash.Regions.1")]
    V1,
}

/// The regions of a base tree (`nakkash.Regions.1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Regions {
    /// The file's form.
    pub schema: RegionsSchema,
    /// The tree they are of.
    pub tree: Identity,
    /// The regions, in the spec's order.
    pub regions: Vec<Region>,
}

/// The tree regions are of: a clean checkout at this commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    /// The commit checked out.
    pub commit: String,
}

/// One region: an item's whole lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    /// Its id, as the spec names it.
    pub id: String,
    /// Its item.
    pub item: ItemPath,
    /// The item's kind.
    pub kind: RegionKind,
    /// The file it is in.
    pub file: RepoPath,
    /// Its first and last line, from 1.
    pub lines: [u32; 2],
    /// The content hash of its bytes.
    pub hash: Hex128,
}

impl Region {
    /// Its item as a spec names it.
    pub fn spec(&self) -> RegionSpec {
        RegionSpec {
            id: self.id.clone(),
            krate: self.item.krate.clone(),
            module: self.item.module.clone(),
            impl_of: self.item.impl_of.clone(),
            name: self.item.name.clone().unwrap_or_default(),
        }
    }
}

/// A region found in a tree, with what checking a candidate needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    /// The region.
    pub region: Region,
    /// Its item's key in the tree's index.
    pub key: ItemKey,
    /// Where it stands: among a module's items or an impl's.
    pub within: Within,
    /// The file's bytes.
    pub file: Vec<u8>,
    /// Its bytes' range in the file.
    pub bytes: std::ops::Range<usize>,
    /// Its text, read and checked.
    pub read: Read,
}

/// What `nakkash-eval regions` reads.
#[derive(Debug, Clone)]
pub struct RegionsArgs {
    /// The base tree: a clean checkout.
    pub tree: PathBuf,
    /// The spec.
    pub spec: PathBuf,
    /// Where the regions file goes.
    pub out: PathBuf,
}

/// An invalid diagnostic at `place`.
fn refused(place: impl Into<String>, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Kind::Invalid, message).at(Place::other(place.into()))
}

/// The content hash of a region's bytes.
pub fn hash(bytes: &[u8]) -> Hex128 {
    Hex128(nakkash_hash::content_hash(HASH, bytes))
}

/// Runs `nakkash-eval regions`: reads the spec, names the regions of the
/// tree, whose crates are the binary's closure, and writes them.
///
/// # Errors
/// As [`read_spec`], [`clean`] and [`find`]; an I/O diagnostic when the
/// regions file cannot be written.
pub fn regions(args: &RegionsArgs) -> Result<Regions> {
    let spec = read_spec(&args.spec)?;
    let tree = clean(&args.tree)?;
    let roots = crate::source::crates::closure(tree.root())?;
    let regions = find(&tree, &roots, &spec, &Table::compiled()?)?;
    let mut text = serde_json::to_string_pretty(&regions)
        .map_err(|e| Diagnostic::new(Kind::Invalid, e.to_string()))?;
    text.push('\n');
    fs::write(&args.out, text).map_err(|e| Diagnostic::io("write", &args.out, &e))?;
    Ok(regions)
}

/// The spec at `path`.
///
/// # Errors
/// An I/O diagnostic when it cannot be read; an invalid one when it is not
/// a spec: a key it does not know or lacks, no region, or an id named
/// twice.
pub fn read_spec(path: &Path) -> Result<Spec> {
    let text = fs::read_to_string(path).map_err(|e| Diagnostic::io("read", path, &e))?;
    let spec: Spec = toml::from_str(&text).map_err(|e| {
        refused(path.display().to_string(), e.message().to_owned())
            .expected("`[[region]]` tables of `id`, `crate`, `module`, `impl` and `name`")
    })?;
    if spec.region.is_empty() {
        return Err(
            refused(path.display().to_string(), "the spec names no region")
                .expected("at least one `[[region]]`"),
        );
    }
    for (at, region) in spec.region.iter().enumerate() {
        if spec.region[..at].iter().any(|r| r.id == region.id) {
            return Err(refused(
                path.display().to_string(),
                format!("the region id `{}` is named twice", region.id),
            )
            .expected("each region id once"));
        }
    }
    Ok(spec)
}

/// The tree at `root`, which must be a clean checkout.
///
/// # Errors
/// As [`Tree::candidate`]; an invalid diagnostic when it has changes.
pub fn clean(root: &Path) -> Result<Tree> {
    let tree = Tree::candidate(root)?;
    match tree.changes() {
        None => Ok(tree),
        Some(changes) => Err(refused(
            tree.root().display().to_string(),
            format!("the base tree has changes {changes} from its commit"),
        )
        .expected("a clean checkout, whose regions are its commit's")),
    }
}

/// The regions `spec` names in `tree`, whose crates are `roots`, held to
/// `table`.
///
/// # Errors
/// As [`crate::source::items::index`] and [`locate`]; an invalid
/// diagnostic when two regions are in one file.
pub fn find(tree: &Tree, roots: &[CrateRoot], spec: &Spec, table: &Table) -> Result<Regions> {
    let index = crate::source::items::index(tree.root(), roots)?;
    if let Some(item) = crate::confine::shadowed_macro(tree.root(), &index, table)? {
        return Err(refused(
            format!("{}:{}", item.file, item.lines.0),
            format!(
                "`{}` binds the name of a macro a region may invoke, so the name may not be the standard library's",
                item.key
            ),
        )
        .expected("a tree that leaves the allowed macros' names to the standard library"));
    }
    let mut regions: Vec<Region> = Vec::with_capacity(spec.region.len());
    for one in &spec.region {
        let located = locate(tree.root(), &index, one, table)?;
        if let Some(other) = regions.iter().find(|r| r.file == located.region.file) {
            return Err(refused(
                located.region.file.as_str(),
                format!(
                    "the regions `{}` and `{}` are in one file",
                    other.id, located.region.id
                ),
            )
            .expected("one region per file"));
        }
        regions.push(located.region);
    }
    Ok(Regions {
        schema: RegionsSchema::V1,
        tree: Identity {
            commit: tree.commit().to_owned(),
        },
        regions,
    })
}

/// The region `spec` names in the tree at `root`, whose index is `index`.
///
/// # Errors
/// An invalid diagnostic, at the item's file and line where it has one,
/// when the item is not found or found more than once, is under a `cfg`,
/// is of a kind `table` does not list, shares its lines with other code,
/// or its text fails [`text::check`]; an I/O one when its file cannot be
/// read; a syntax one when it does not read as Rust.
pub fn locate(
    root: &Path,
    index: &SourceIndex,
    spec: &RegionSpec,
    table: &Table,
) -> Result<Located> {
    let path = spec.path();
    let found: Vec<&Item> = (index.items.iter())
        .filter(|item| item.key.path == path)
        .collect();
    let item = match found.as_slice() {
        [] => {
            return Err(refused(
                path.to_string(),
                format!(
                    "the region `{}` names no item of the binary's code",
                    spec.id
                ),
            )
            .expected("an item compiled into the binary, outside test code"));
        }
        [item] => *item,
        [first, ..] => {
            return Err(refused(
                format!("{}:{}", first.file, first.lines.0),
                format!(
                    "the region `{}` names {} items, `{path}`",
                    spec.id,
                    found.len()
                ),
            )
            .expected("an item its path names once"));
        }
    };
    let at = format!("{}:{}", item.file, item.lines.0);
    let kind = (KINDS.iter())
        .find(|(of, _)| *of == item.kind)
        .map(|(_, kind)| *kind)
        .unwrap_or(RegionKind::Other);
    if !table.kinds.contains(&kind) {
        return Err(refused(
            at,
            format!(
                "the region `{}` is {}, which is not a kind of item a region may be",
                spec.id,
                kind.named()
            ),
        )
        .expected("a fn or a const"));
    }
    if item.cfg.is_some() || !item.conditions.is_empty() || !item.attr_conditions.is_empty() {
        return Err(refused(
            at,
            format!(
                "the region `{}` is compiled under a `cfg`, so not on every platform",
                spec.id
            ),
        )
        .expected("an item compiled on every platform"));
    }
    let full = item.file.under(root);
    let file = fs::read(&full).map_err(|e| Diagnostic::io("read", &full, &e))?;
    let source = std::str::from_utf8(&file)
        .map_err(|_| refused(item.file.as_str(), "the file is not UTF-8"))?;
    let parsed = syn::parse_file(source).map_err(|e| {
        Diagnostic::new(Kind::Syntax, format!("the file does not read as Rust: {e}"))
            .at(Place::other(item.file.as_str()))
    })?;
    let mut finder = Finder {
        name: &spec.name,
        lines: item.lines,
        found: None,
    };
    finder.visit_file(&parsed);
    let Some(span) = finder.found else {
        return Err(refused(
            at,
            format!("the region `{}` is not a fn or const of its file", spec.id),
        )
        .expected("a fn or a const of a module or an inherent impl"));
    };
    let bytes = lines_of(source, span)
        .map_err(|message| refused(at.clone(), format!("the region `{}`: {message}", spec.id)))?;
    let lines = [
        u32::try_from(span.start.line).unwrap_or(u32::MAX),
        u32::try_from(span.end.line).unwrap_or(u32::MAX),
    ];
    let text_of = &source[bytes.clone()];
    let read = text::check(text_of, span.within, &spec.name, table, None).map_err(|refusal| {
        let line = lines[0] + refusal.line.unwrap_or(1) - 1;
        refused(
            format!("{}:{line}", item.file),
            format!("the base's region `{}`: {}", spec.id, refusal.reason),
        )
        .expected("a region whose base text a candidate could hold")
    })?;
    Ok(Located {
        region: Region {
            id: spec.id.clone(),
            item: path,
            kind,
            file: item.file.clone(),
            lines,
            hash: hash(text_of.as_bytes()),
        },
        key: item.key.clone(),
        within: span.within,
        bytes,
        file,
        read,
    })
}

/// Where an item's region is: its first token that is no doc comment, its
/// last, and what it stands in.
#[derive(Debug, Clone, Copy)]
struct Spot {
    /// The first token that is no doc comment.
    start: LineColumn,
    /// The end of its last token.
    end: LineColumn,
    /// Where it stands.
    within: Within,
}

/// The byte range of the whole lines `spot` spans in `source`, its last
/// line's line feed included.
///
/// # Errors
/// Why when other code shares its first or last line, or its last line
/// has no line feed.
fn lines_of(source: &str, spot: Spot) -> std::result::Result<std::ops::Range<usize>, String> {
    let starts: Vec<usize> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let line = |n: usize| -> &str {
        let from = starts[n - 1];
        let to = starts.get(n).copied().unwrap_or(source.len());
        &source[from..to]
    };
    let before: String = line(spot.start.line)
        .chars()
        .take(spot.start.column)
        .collect();
    let after: String = line(spot.end.line).chars().skip(spot.end.column).collect();
    if !before.trim().is_empty() || !after.trim().is_empty() {
        return Err("the item shares its first or last line with other code".to_owned());
    }
    match starts.get(spot.end.line) {
        Some(end) => Ok(starts[spot.start.line - 1]..*end),
        None => Err("the item's last line has no line end".to_owned()),
    }
}

/// Finds the fn or const named `name` whose attributes and doc comments
/// span `lines`, as the source model recorded it.
struct Finder<'a> {
    /// Its name.
    name: &'a str,
    /// Its lines, doc comments included.
    lines: (u32, u32),
    /// Where it is, once found.
    found: Option<Spot>,
}

impl Finder<'_> {
    /// Records the item spanning `whole` named `ident`, whose tokens
    /// without doc comments span `bare`, when it is the one.
    fn offer(
        &mut self,
        ident: &syn::Ident,
        whole: proc_macro2::Span,
        bare: proc_macro2::Span,
        within: Within,
    ) {
        let lines = (whole.start().line, whole.end().line);
        let wanted = (self.lines.0 as usize, self.lines.1 as usize);
        if self.found.is_none() && ident == self.name && lines == wanted {
            self.found = Some(Spot {
                start: bare.start(),
                end: bare.end(),
                within,
            });
        }
    }
}

/// `attrs` without doc comments.
fn bare(attrs: &[syn::Attribute]) -> Vec<syn::Attribute> {
    (attrs.iter())
        .filter(|attr| !attr.path().is_ident("doc"))
        .cloned()
        .collect()
}

impl<'ast> Visit<'ast> for Finder<'_> {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        let mut stripped = node.clone();
        stripped.attrs = bare(&node.attrs);
        self.offer(
            &node.sig.ident,
            node.span(),
            stripped.span(),
            Within::Module,
        );
        visit::visit_item_fn(self, node);
    }

    fn visit_item_const(&mut self, node: &'ast syn::ItemConst) {
        let mut stripped = node.clone();
        stripped.attrs = bare(&node.attrs);
        self.offer(&node.ident, node.span(), stripped.span(), Within::Module);
        visit::visit_item_const(self, node);
    }

    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        let mut stripped = node.clone();
        stripped.attrs = bare(&node.attrs);
        self.offer(&node.sig.ident, node.span(), stripped.span(), Within::Impl);
        visit::visit_impl_item_fn(self, node);
    }

    fn visit_impl_item_const(&mut self, node: &'ast syn::ImplItemConst) {
        let mut stripped = node.clone();
        stripped.attrs = bare(&node.attrs);
        self.offer(&node.ident, node.span(), stripped.span(), Within::Impl);
        visit::visit_impl_item_const(self, node);
    }
}

#[cfg(test)]
#[path = "../tests/unit/regions.rs"]
pub(crate) mod tests;
