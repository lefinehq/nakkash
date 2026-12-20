//! `nakkash-eval confine` (Plan C Task 3): refuses a candidate tree that
//! changes anything outside its regions, before it is built.
//!
//! The checks, in order, the first that fails refusing the candidate:
//!
//! 1. **The base.** The base tree is the regions' tree: a clean checkout at
//!    their commit, where each region still resolves to the same item,
//!    file, lines and content hash ([`regions::locate`] again, so a regions
//!    file cannot widen a region). The candidate is a checkout at the same
//!    commit.
//! 2. **Files.** Every file that differs ([`files::changed`]: every file
//!    git does not ignore, untracked ones included) is a region's file, and
//!    is in both trees.
//! 3. **Bytes around the region.** In each region file, the candidate's
//!    bytes start with the base's bytes before the region and end with the
//!    base's bytes after it, exactly ([`around`]).
//! 4. **The region's text** ([`text::check`]): it lexes and parses on its
//!    own as items of the table's kinds, holds no item inside a body, no
//!    refused name, no macro or attribute the table does not list, no lint
//!    lifted but a tool's, no length but a small literal, no generic
//!    helper, and its own item under its name; every path it names is a
//!    local, a helper, the prelude's, an allowed standard path or one the
//!    base region names; every method it calls is the base region's or a
//!    pure one of the table; no function or closure is a value, only
//!    called, and nothing whose type could be a function's is cast to an
//!    integer. Its own item keeps its visibility and
//!    signature, so its callers' code means what it meant; a helper is
//!    private and takes a name the base never spells, so it shadows
//!    nothing.
//! 5. **The change model.** [`Change::of`] judges the trees, on no
//!    platform (an item under a platform `cfg` stays global): the verdict
//!    must be code, not the measure alone, and every item it changed must
//!    be a region's own item or a helper the region added.
//!
//! The verdict is `nakkash.Confined.1`. Only an I/O failure is the
//! evaluator's; everything else refuses the candidate.

pub mod table;
pub mod text;
mod walk;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use nakkash_format::{Diagnostic, Kind, Result};
use serde::{Deserialize, Serialize};

use self::table::Table;
use crate::change::files::{self, FileKind};
use crate::change::items::ItemChangeKind;
use crate::change::{Change, Side, Verdict};
use crate::regions::{self, Located, Regions};
use crate::rules::{RepoPath, Rules};
use crate::source::cfg::Known;
use crate::source::crates::CrateRoot;
use crate::source::{Item, ItemKind, SourceIndex};
use crate::trees::Tree;

/// The platform confine judges on: none that [`Known`] lists, so no
/// platform `cfg` is decided.
const NO_PLATFORM: &str = "none";

/// The form of a confine verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ConfinedSchema {
    /// The form this module writes.
    #[default]
    #[serde(rename = "nakkash.Confined.1")]
    V1,
}

/// A confine verdict (`nakkash.Confined.1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confined {
    /// The verdict's form.
    pub schema: ConfinedSchema,
    /// Whether the candidate kept to its regions.
    pub verdict: Outcome,
}

/// Whether a candidate kept to its regions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Outcome {
    /// It changed only region code.
    Confined {
        /// The ids of the regions it changed.
        changed: Vec<String>,
    },
    /// It did not.
    Refused(Refused),
}

/// Why a candidate is refused, and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refused {
    /// Why, for people.
    pub reason: String,
    /// The file it is about, from the tree's top folder, when one is.
    pub path: Option<RepoPath>,
    /// The line of that file, from 1, when one is.
    pub line: Option<u32>,
}

/// What stops the checks: a refusal of the candidate, or the evaluator's
/// own failure (only I/O).
enum Stop {
    /// The candidate is refused.
    Refused(Refused),
    /// The evaluator failed.
    Failed(Diagnostic),
}

impl From<Diagnostic> for Stop {
    /// An I/O diagnostic is the evaluator's failure; any other refuses the
    /// input it names.
    fn from(diagnostic: Diagnostic) -> Stop {
        match diagnostic.kind {
            Kind::Io => Stop::Failed(diagnostic),
            _ => Stop::Refused(Refused {
                reason: diagnostic.to_string(),
                path: None,
                line: None,
            }),
        }
    }
}

/// A refusal about `path` at `line`.
fn refuse<T>(reason: impl Into<String>, path: Option<&RepoPath>, line: Option<u32>) -> Checked<T> {
    Err(Stop::Refused(Refused {
        reason: reason.into(),
        path: path.cloned(),
        line,
    }))
}

/// A check's outcome.
type Checked<T> = std::result::Result<T, Stop>;

/// What `nakkash-eval confine` reads.
#[derive(Debug, Clone)]
pub struct ConfineArgs {
    /// The base tree: a clean checkout at the regions' commit.
    pub base: PathBuf,
    /// The candidate tree.
    pub candidate: PathBuf,
    /// The regions file, as `nakkash-eval regions` wrote it.
    pub regions: PathBuf,
}

/// Runs `nakkash-eval confine`: the trees' crates are the binary's closure
/// as `cargo metadata` names them, judged by the compiled rules and table.
///
/// # Errors
/// An I/O diagnostic when a file cannot be read; a refusal is a verdict.
pub fn confine(args: &ConfineArgs) -> Result<Confined> {
    let regions = match read_regions(&args.regions) {
        Ok(regions) => regions,
        Err(e) if e.kind == Kind::Io => return Err(e),
        Err(e) => return verdict(Err(Stop::from(e))),
    };
    let rules = Rules::compiled()?;
    let table = Table::compiled()?;
    let roots = |root: &Path| crate::source::crates::closure(root);
    judge(
        &args.base,
        &args.candidate,
        &regions,
        &table,
        &rules,
        &roots,
    )
}

/// The regions file at `path`.
///
/// # Errors
/// An I/O diagnostic when it cannot be read; an invalid one when it is not
/// `nakkash.Regions.1`.
pub fn read_regions(path: &Path) -> Result<Regions> {
    let text = std::fs::read(path).map_err(|e| Diagnostic::io("read", path, &e))?;
    serde_json::from_slice(&text).map_err(|e| {
        Diagnostic::invalid_file(path, e.to_string())
            .expected("a regions file as `nakkash-eval regions` writes it")
    })
}

/// The verdict of `checked`.
///
/// # Errors
/// The evaluator's own failure.
fn verdict(checked: Checked<Vec<String>>) -> Result<Confined> {
    let verdict = match checked {
        Ok(changed) => Outcome::Confined { changed },
        Err(Stop::Refused(refused)) => Outcome::Refused(refused),
        Err(Stop::Failed(diagnostic)) => return Err(diagnostic),
    };
    Ok(Confined {
        schema: ConfinedSchema::V1,
        verdict,
    })
}

/// Judges the candidate tree at `candidate` against the base tree at
/// `base` and `regions`, by `table` and `rules`; `roots` names a tree's
/// crates.
///
/// # Errors
/// An I/O diagnostic when a file cannot be read; a refusal is a verdict.
pub fn judge(
    base: &Path,
    candidate: &Path,
    regions: &Regions,
    table: &Table,
    rules: &Rules,
    roots: &dyn Fn(&Path) -> Result<Vec<CrateRoot>>,
) -> Result<Confined> {
    verdict(checks(base, candidate, regions, table, rules, roots))
}

/// The checks of the module's list, in order.
fn checks(
    base: &Path,
    candidate: &Path,
    regions: &Regions,
    table: &Table,
    rules: &Rules,
    roots: &dyn Fn(&Path) -> Result<Vec<CrateRoot>>,
) -> Checked<Vec<String>> {
    let (b, located) = the_base(base, regions, table, roots)?;
    let c_tree = Tree::candidate(candidate)?;
    if c_tree.commit() != regions.tree.commit {
        return refuse(
            format!(
                "the candidate tree is at commit {}, not the base's {}",
                c_tree.commit(),
                regions.tree.commit
            ),
            None,
            None,
        );
    }
    let mut changed = Vec::new();
    for file in files::changed(b.root.as_path(), c_tree.root())? {
        let Some(region) = located.iter().find(|l| l.region.file == file.path) else {
            let verb = match file.kind {
                FileKind::Added => "adds",
                FileKind::Removed => "removes",
                FileKind::Modified => "changes",
            };
            let line = match file.kind {
                FileKind::Modified => first_difference(&b.root, c_tree.root(), &file.path)?,
                _ => None,
            };
            return refuse(
                format!(
                    "the candidate {verb} `{}`, which is no region's file",
                    file.path
                ),
                Some(&file.path),
                line,
            );
        };
        if file.kind != FileKind::Modified {
            return refuse(
                format!(
                    "the candidate {} the region `{}`'s file",
                    match file.kind {
                        FileKind::Added => "adds",
                        _ => "removes",
                    },
                    region.region.id
                ),
                Some(&file.path),
                None,
            );
        }
        let full = file.path.under(c_tree.root());
        let bytes = std::fs::read(&full).map_err(|e| Diagnostic::io("read", &full, &e))?;
        held(region, &bytes, &b.index, table)?;
        changed.push(region.region.id.clone());
    }
    let c = Side::read(c_tree.root(), roots(c_tree.root())?)?;
    let change = Change::of(&b, &c, rules, Known::named(NO_PLATFORM))?;
    the_change(&change, &located)?;
    Ok(changed)
}

/// Check 1: the base tree and the regions in it.
fn the_base(
    base: &Path,
    regions: &Regions,
    table: &Table,
    roots: &dyn Fn(&Path) -> Result<Vec<CrateRoot>>,
) -> Checked<(Side, Vec<Located>)> {
    let tree = regions::clean(base)?;
    if tree.commit() != regions.tree.commit {
        return refuse(
            format!(
                "the base tree is at commit {}, not the regions' {}",
                tree.commit(),
                regions.tree.commit
            ),
            None,
            None,
        );
    }
    let side = Side::read(tree.root(), roots(tree.root())?)?;
    if let Some(item) = shadowed_macro(tree.root(), &side.index, table)? {
        return refuse(
            format!(
                "the base's `{}` binds the name of a macro a region may invoke, so the name may not be the standard library's",
                item.key
            ),
            Some(&item.file),
            Some(item.lines.0),
        );
    }
    let mut located: Vec<Located> = Vec::with_capacity(regions.regions.len());
    for region in &regions.regions {
        let found = regions::locate(tree.root(), &side.index, &region.spec(), table)?;
        if found.region != *region {
            return refuse(
                format!(
                    "the region `{}` is no longer lines {}–{} of `{}` with its hash in the base tree",
                    region.id, region.lines[0], region.lines[1], region.file
                ),
                Some(&region.file),
                Some(region.lines[0]),
            );
        }
        if located.iter().any(|l| l.region.file == region.file) {
            return refuse(
                format!("the region `{}` shares its file with another", region.id),
                Some(&region.file),
                None,
            );
        }
        located.push(found);
    }
    Ok((side, located))
}

/// The line of the first byte that differs between the file `path` of two
/// trees, when both are there.
fn first_difference(base: &Path, candidate: &Path, path: &RepoPath) -> Checked<Option<u32>> {
    let read = |root: &Path| {
        let full = path.under(root);
        std::fs::read(&full).map_err(|e| Diagnostic::io("read", &full, &e))
    };
    let (b, c) = (read(base)?, read(candidate)?);
    let at = (b.iter().zip(&c))
        .position(|(x, y)| x != y)
        .unwrap_or(b.len().min(c.len()));
    Ok(Some(line_at(&c, at)))
}

/// The line, from 1, of the byte at `at` in `bytes`.
fn line_at(bytes: &[u8], at: usize) -> u32 {
    let before = &bytes[..at.min(bytes.len())];
    let lines = before.iter().filter(|b| **b == b'\n').count() + 1;
    u32::try_from(lines).unwrap_or(u32::MAX)
}

/// Check 3: the candidate's region text, when `candidate` starts with the
/// base's bytes before the region (`base[..region.start]`) and ends with
/// the base's bytes after it (`base[region.end..]`), exactly.
///
/// # Errors
/// A refusal at the line of the first byte that differs before the region,
/// or the last that differs after it.
pub fn around<'a>(
    base: &[u8],
    region: std::ops::Range<usize>,
    candidate: &'a [u8],
) -> std::result::Result<&'a [u8], (String, u32)> {
    let (before, after) = (&base[..region.start], &base[region.end..]);
    if !candidate.starts_with(before) {
        let at = (before.iter().zip(candidate))
            .position(|(x, y)| x != y)
            .unwrap_or(before.len().min(candidate.len()));
        return Err((
            "the candidate changes its region's file before the region".to_owned(),
            line_at(candidate, at),
        ));
    }
    let rest = &candidate[before.len()..];
    if !rest.ends_with(after) {
        let differs = (after.iter().rev().zip(candidate.iter().rev()))
            .position(|(x, y)| x != y)
            .unwrap_or(after.len().min(candidate.len()));
        let at = candidate.len().saturating_sub(differs + 1);
        return Err((
            "the candidate changes its region's file after the region".to_owned(),
            line_at(candidate, at),
        ));
    }
    Ok(&rest[..rest.len() - after.len()])
}

/// Checks 3 and 4 for one region file whose candidate bytes are
/// `candidate`; `index` is the base's.
fn held(region: &Located, candidate: &[u8], index: &SourceIndex, table: &Table) -> Checked<()> {
    let file = Some(&region.region.file);
    let first = region.region.lines[0];
    let text = match around(&region.file, region.bytes.clone(), candidate) {
        Ok(text) => text,
        Err((reason, line)) => return refuse(reason, file, Some(line)),
    };
    let Ok(text) = std::str::from_utf8(text) else {
        return refuse("the candidate's region is not UTF-8", file, Some(first));
    };
    let name = region.region.item.name.as_deref().unwrap_or_default();
    let vocabulary = text::Vocabulary {
        base: region.read.reaches.clone(),
        bound: bound_in(index, &region.region.item),
    };
    let read = match text::check(text, region.within, name, table, Some(&vocabulary)) {
        Ok(read) => read,
        Err(refusal) => {
            let line = refusal.line.map(|line| first + line - 1);
            return refuse(refusal.reason, file, line.or(Some(first)));
        }
    };
    if read.own.signature != region.read.own.signature {
        return refuse(
            format!(
                "the region changes what callers see of `{name}`: `{}` was `{}`",
                read.own.signature, region.read.own.signature
            ),
            file,
            Some(first + read.own.line - 1),
        );
    }
    let spelled = spelled(index);
    if let Some(helper) = read
        .helpers
        .iter()
        .find(|h| spelled.contains(h.name.as_str()))
    {
        return refuse(
            format!(
                "the helper `{}` takes a name the base already spells, so it could shadow what that name meant",
                helper.name
            ),
            file,
            Some(first + helper.line - 1),
        );
    }
    Ok(())
}

/// The crates whose macros the table's macros are: a `use` that binds an
/// allowed macro's name from one of them still names the standard one.
pub const STANDARD: &[&str] = &["std", "core", "alloc"];

/// An item of `index`, the tree at `root`'s, that binds the name of a
/// macro the table lets a region invoke, so that name may not be the
/// standard library's: a `macro_rules!` of that name, or a `use` that
/// binds it from outside [`STANDARD`]. The first one, if any.
///
/// # Errors
/// An I/O diagnostic when a `use` line's file cannot be read; a syntax one
/// when its lines do not read as one `use`.
pub fn shadowed_macro<'a>(
    root: &Path,
    index: &'a SourceIndex,
    table: &Table,
) -> Result<Option<&'a Item>> {
    let allowed: BTreeSet<&str> = (table.macros.keys())
        .filter_map(|path| path.single())
        .collect();
    for item in &index.items {
        let binds = (item.declares.names.iter().map(|n| n.as_str()))
            .chain(item.key.path.name.as_deref())
            .any(|name| allowed.contains(name));
        let shadows = match (item.kind, binds) {
            (ItemKind::MacroRules, true) => true,
            (ItemKind::Use, true) => {
                let full = item.file.under(root);
                let text = std::fs::read_to_string(&full)
                    .map_err(|e| Diagnostic::io("read", &full, &e))?;
                let lines: String = (text.split_inclusive('\n'))
                    .skip(item.lines.0 as usize - 1)
                    .take((item.lines.1 - item.lines.0 + 1) as usize)
                    .collect();
                let used: syn::ItemUse = syn::parse_str(&lines).map_err(|e| {
                    Diagnostic::new(
                        Kind::Syntax,
                        format!("the lines do not read as one `use`: {e}"),
                    )
                    .at(nakkash_format::Place::other(format!(
                        "{}:{}",
                        item.file, item.lines.0
                    )))
                })?;
                let mut bound = Vec::new();
                bindings(&used.tree, None, &mut bound);
                bound.iter().any(|(first, name)| {
                    allowed.contains(name.as_str())
                        && !first
                            .as_deref()
                            .is_some_and(|first| STANDARD.contains(&first))
                })
            }
            _ => false,
        };
        if shadows {
            return Ok(Some(item));
        }
    }
    Ok(None)
}

/// Every name `tree` binds, with the first segment of its path (none for a
/// name bound at the path's start), into `bound`; a glob binds `*`.
fn bindings(tree: &syn::UseTree, first: Option<&str>, bound: &mut Vec<(Option<String>, String)>) {
    let root = |ident: &syn::Ident| first.map(str::to_owned).or_else(|| Some(ident.to_string()));
    match tree {
        syn::UseTree::Path(path) => {
            let first = root(&path.ident);
            bindings(&path.tree, first.as_deref(), bound);
        }
        syn::UseTree::Name(name) => {
            let bound_name = match name.ident == "self" {
                true => first.unwrap_or_default().to_owned(),
                false => name.ident.to_string(),
            };
            bound.push((first.map(str::to_owned), bound_name));
        }
        syn::UseTree::Rename(rename) => {
            bound.push((root(&rename.ident), rename.rename.to_string()));
        }
        syn::UseTree::Glob(_) => bound.push((first.map(str::to_owned), "*".to_owned())),
        syn::UseTree::Group(group) => {
            for tree in &group.items {
                bindings(tree, first, bound);
            }
        }
    }
}

/// The names the base's code may bind in the module of `item`: those its
/// items and imports declare, or, when it imports with `*`, every name the
/// base declares.
fn bound_in(index: &SourceIndex, item: &crate::rules::ItemPath) -> BTreeSet<String> {
    let module: Vec<&Item> = (index.items.iter())
        .filter(|i| {
            i.key.path.krate == item.krate
                && i.key.path.module == item.module
                && i.key.path.impl_of.is_none()
                && i.key.path.trait_of.is_none()
        })
        .collect();
    let all = module.iter().any(|i| !i.declares.globs.is_empty());
    let from: Vec<&Item> = match all {
        true => index.items.iter().collect(),
        false => module,
    };
    (from.iter())
        .flat_map(|i| i.declares.names.iter().map(|n| n.as_str().to_owned()))
        .collect()
}

/// Every identifier the base's code spells or declares.
fn spelled(index: &SourceIndex) -> BTreeSet<&str> {
    let items = index.items.iter().flat_map(|item| {
        (item.names.iter())
            .chain(&item.declares.names)
            .chain(&item.declares.fields)
    });
    let opaque = index.unmodelled.iter().flat_map(|entry| entry.names.iter());
    items.chain(opaque).map(|ident| ident.as_str()).collect()
}

/// Check 5: the change model's verdict, and the items it changed.
fn the_change(change: &Change, located: &[Located]) -> Checked<()> {
    match &change.verdict {
        Verdict::Nothing => return refuse("the change reaches no code", None, None),
        Verdict::Plain(causes) => {
            return refuse(
                format!("the change makes the run plain: {}", causes_text(causes)),
                None,
                None,
            );
        }
        Verdict::Global(causes) => {
            return refuse(
                format!("the change reaches every frame: {}", causes_text(causes)),
                None,
                None,
            );
        }
        Verdict::Code {
            metric_only: true, ..
        } => return refuse("the change reaches only the measure", None, None),
        Verdict::Code { .. } => {}
    }
    if let Some(entry) = change.items.unmodelled.first() {
        return refuse(
            format!(
                "the change reaches code the evaluator cannot see into, `{}`",
                entry.entry.key
            ),
            Some(&entry.entry.file),
            Some(entry.entry.lines.0),
        );
    }
    if let Some(module) = change.items.modules.first() {
        return refuse(
            format!("the change reaches the module `{}`", module.module.key),
            Some(&module.module.file),
            Some(module.module.lines.0),
        );
    }
    for item in &change.items.items {
        let ours = located.iter().any(|l| match item.kind {
            ItemChangeKind::Changed { .. } | ItemChangeKind::Visibility => item.key == l.key,
            ItemChangeKind::Added => item.candidate.as_ref().is_some_and(|c| {
                c.file == l.region.file
                    && c.key.path.krate == l.region.item.krate
                    && c.key.path.module == l.region.item.module
                    && c.key.path.impl_of == l.region.item.impl_of
                    && c.key.path.trait_of.is_none()
                    && c.key.header == l.key.header
            }),
            ItemChangeKind::Removed => false,
        });
        if !ours {
            let side = item.candidate.as_ref().or(item.base.as_ref());
            return refuse(
                format!("the change reaches `{}`, which is no region's", item.key),
                side.map(|i| &i.file),
                side.map(|i| i.lines.0),
            );
        }
    }
    Ok(())
}

/// `causes` as one line.
fn causes_text(causes: &[crate::change::Cause]) -> String {
    (causes.iter())
        .map(|cause| serde_json::to_string(cause).unwrap_or_default())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
#[path = "../../tests/unit/confine/mod.rs"]
mod tests;
