//! The change model (design §4 P4, Plan B Task 13): what differs between a
//! base tree and a candidate tree, and what the rules make of it.
//!
//! - [`files`]: the files whose bytes differ, uncommitted edits included;
//! - [`cargo`]: whether a manifest's change is only to words about its
//!   package;
//! - [`items`]: the items, modules and opaque code whose tokens differ, on
//!   the platform the base record was drawn on.
//!
//! Each difference is judged on its own by the stages
//! [`ITEM_STAGE_NAMES`] and [`FILE_STAGE_NAMES`] name, in order, the first that speaks deciding it; the
//! run's [`Verdict`] is then the strongest finding: a plain full run, every
//! frame, the frames of some code, or nothing.
//!
//! 1. **Plain** (`[[plain]]`): the reuse machinery changed (ruling G3). An
//!    item of a plain file that `[[metric]]` names stays metric (ruling
//!    T7-b).
//! 2. **Resolved**: the lock, or a manifest of one package, when both
//!    trees were read with their closures
//!    ([`crates::Resolved`]), reaches the
//!    crates of the binary built from a package the trees resolve
//!    otherwise or the manifest declares, or depending on one, each whole;
//!    nothing when no package of the binary changed.
//! 3. **Global** (`[[global]]`, and what the model cannot see into): files
//!    and kinds of code every frame may depend on; a module's declaration;
//!    an item under a `cfg` the platform does not decide; a file no rule
//!    classifies, named so the rules can grow.
//! 4. **Fn bodies**: a changed function adds itself; a changed signature
//!    also adds its name.
//! 5. **Other items**: a changed, added or removed item of any other kind,
//!    a `const fn`'s body included, adds the names it declares (G9, G10).
//! 6. **Include targets**: a changed file an item includes changes that
//!    item.
//! 7. **Metric** (`[[metric]]`): a change to these alone redraws nothing.
//! 8. **Ignored**: test files, test code and `[[ignore]]`d files add
//!    nothing (but an include target is never ignored).

pub mod cargo;
pub mod files;
pub mod items;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use nakkash_engine::record::Platform;
use nakkash_format::{Diagnostic, Result};
use serde::{Deserialize, Serialize};

use self::cargo::{LOCK, MANIFEST, ManifestChange};
use self::files::FileChange;
use self::items::{ItemChange, ItemChangeKind, ItemChanges, ModuleChange, Presence, presence};
use crate::rules::{CodeKind, ItemPath, Match, RepoPath, Rules};
use crate::source::cfg::Known;
use crate::source::crates::{self, CrateKind, CrateRoot, Resolved};
use crate::source::{Ident, IncludeKind, ItemKey, ItemKind, Reason, SourceIndex};

/// One tree as the change model reads it: its top folder, the crates of
/// the binary's closure in it, and its source model.
#[derive(Debug, Clone)]
pub struct Side {
    /// The tree's top folder.
    pub root: std::path::PathBuf,
    /// The binary's crates in the tree.
    pub roots: Vec<CrateRoot>,
    /// Their items.
    pub index: SourceIndex,
    /// Every package of the binary's closure, as the lock resolves it;
    /// none when the tree was read without it.
    pub resolved: Option<Resolved>,
}

impl Side {
    /// The tree at `root`, with the crates `roots`.
    ///
    /// # Errors
    /// As [`crate::source::items::index`].
    pub fn read(root: &Path, roots: Vec<CrateRoot>) -> Result<Side> {
        let index = crate::source::items::index(root, &roots)?;
        Ok(Side {
            root: root.to_path_buf(),
            roots,
            index,
            resolved: None,
        })
    }

    /// The tree at `root`, with the crates of the binary's closure as
    /// `cargo metadata` names them.
    ///
    /// # Errors
    /// As [`crates::closure`] and [`Side::read`].
    pub fn of(root: &Path) -> Result<Side> {
        let closure = crates::read(root)?;
        Ok(Side {
            resolved: Some(closure.resolved),
            ..Side::read(root, closure.roots)?
        })
    }
}

/// Why a change makes a run plain or redraws every frame.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// A rule of `rules.toml` names it.
    Rule {
        /// The rule.
        rule: Match,
        /// What changed.
        at: String,
    },
    /// A file no rule classifies: not Rust of the binary, not ignored, no
    /// include target.
    Unclassified {
        /// The file.
        file: RepoPath,
    },
    /// Code the source model cannot see into.
    Unmodelled {
        /// Why it cannot.
        reason: Reason,
        /// What changed.
        at: String,
    },
    /// A module's declaration or its file's inner attributes: it may be
    /// compiled under another `cfg` or from another file.
    Module {
        /// The module.
        at: String,
    },
    /// A `use` of every name of a module, which binds names it does not
    /// spell.
    GlobImport {
        /// The import.
        at: String,
    },
    /// The compiled code (D106): the builds differ as a whole, or a change
    /// reaches where the program starts.
    Compiled {
        /// Why.
        reason: String,
    },
}

/// What one difference asks of the run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Finding {
    /// A plain full run.
    Plain(Cause),
    /// Every frame.
    Global(Cause),
    /// Nothing drawn: the measure alone changed.
    Metric {
        /// What changed.
        at: String,
    },
    /// The frames that run these functions (base keys), or any item naming
    /// these names, or any function of these modules.
    Code {
        /// Changed functions, by their base keys.
        fns: BTreeSet<ItemKey>,
        /// Names whose users may behave otherwise.
        names: BTreeSet<Ident>,
        /// Modules whose imports changed: any call in them, or in their
        /// children and the modules that import all of theirs, may now
        /// resolve to another method.
        modules: BTreeSet<ModuleScope>,
        /// The names the changed imports bind, which other imports may
        /// pass on.
        imports: BTreeSet<Ident>,
    },
    /// Nothing at all.
    Nothing,
}

/// The outcome of a change: what a selective run does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// A plain full run, with no reuse.
    Plain(Vec<Cause>),
    /// Every frame is redrawn.
    Global(Vec<Cause>),
    /// The frames that run `fns`, or any function that names `names`
    /// through the name closure, or any function in the scope of
    /// `modules`; `metric_only` when only the measure changed, which
    /// redraws nothing.
    Code {
        /// Changed functions, by their base keys.
        fns: BTreeSet<ItemKey>,
        /// Names whose users may behave otherwise.
        names: BTreeSet<Ident>,
        /// Modules whose imports changed.
        modules: BTreeSet<ModuleScope>,
        /// The names the changed imports bind.
        imports: BTreeSet<Ident>,
        /// Only items of `[[metric]]` changed.
        metric_only: bool,
    },
    /// Nothing that builds the binary changed.
    Nothing,
}

/// A module of a crate: the crate and the module's path from its root.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct ModuleScope {
    /// The crate.
    pub krate: String,
    /// The module's path.
    pub module: Vec<String>,
}

/// A change between two trees, judged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    /// What the run does.
    pub verdict: Verdict,
    /// The files whose bytes differ.
    pub files: Vec<FileChange>,
    /// What differs in the source models.
    pub items: ItemChanges,
}

impl Change {
    /// The change from the tree at `base` to the tree at `candidate`,
    /// judged by `rules` on `platform`, the base record's.
    ///
    /// # Errors
    /// As [`Side::of`] and [`files::changed`].
    pub fn between(
        base: &Path,
        candidate: &Path,
        rules: &Rules,
        platform: &Platform,
    ) -> Result<Change> {
        let (b, c) = (Side::of(base)?, Side::of(candidate)?);
        Change::of(&b, &c, rules, Known::of(platform))
    }

    /// The change from `base` to `candidate`, judged by `rules` on the
    /// platform `known` describes.
    ///
    /// # Errors
    /// As [`files::changed`]; an I/O diagnostic when a changed manifest
    /// cannot be read.
    pub fn of(base: &Side, candidate: &Side, rules: &Rules, known: Known) -> Result<Change> {
        let files = files::changed(&base.root, &candidate.root)?;
        let items = items::diff(&base.index, &candidate.index, known);
        let judge = Judge {
            base,
            candidate,
            rules,
            known,
            crates: crate_kinds(base, candidate),
        };
        let mut findings = Vec::new();
        for change in &items.items {
            findings.push(judge.item(change));
        }
        for entry in &items.unmodelled {
            let at = format!("{} in {}", entry.entry.key, entry.entry.file);
            let cause = Cause::Unmodelled {
                reason: entry.entry.reason,
                at,
            };
            findings.push(judge.in_file(&entry.entry.file, cause));
        }
        for module in &items.modules {
            findings.push(judge.module(module));
        }
        for file in &files {
            findings.extend(judge.includes(file, &items));
            findings.push(judge.file(file)?);
        }
        Ok(Change {
            verdict: verdict(findings),
            files,
            items,
        })
    }
}

/// The strongest of `findings`: plain, then global, then code, then metric
/// alone, then nothing.
pub fn verdict(findings: impl IntoIterator<Item = Finding>) -> Verdict {
    let (mut plain, mut global) = (Vec::new(), Vec::new());
    let (mut fns, mut names) = (BTreeSet::new(), BTreeSet::new());
    let (mut modules, mut imports) = (BTreeSet::new(), BTreeSet::new());
    let (mut code, mut metric) = (false, false);
    for finding in findings {
        match finding {
            Finding::Plain(cause) => plain.push(cause),
            Finding::Global(cause) => global.push(cause),
            Finding::Metric { .. } => metric = true,
            Finding::Code {
                fns: f,
                names: n,
                modules: m,
                imports: i,
            } => {
                code = true;
                fns.extend(f);
                names.extend(n);
                modules.extend(m);
                imports.extend(i);
            }
            Finding::Nothing => {}
        }
    }
    plain.sort();
    plain.dedup();
    global.sort();
    global.dedup();
    match (plain.is_empty(), global.is_empty(), code, metric) {
        (false, ..) => Verdict::Plain(plain),
        (true, false, ..) => Verdict::Global(global),
        (true, true, true, _) => Verdict::Code {
            fns,
            names,
            modules,
            imports,
            metric_only: false,
        },
        (true, true, false, true) => Verdict::Code {
            fns,
            names,
            modules,
            imports,
            metric_only: true,
        },
        (true, true, false, false) => Verdict::Nothing,
    }
}

/// What the crate an item is in runs as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct CrateUse {
    /// A procedural macro.
    proc_macro: bool,
    /// A build script, or code one runs while compiling.
    compile_time: bool,
}

/// What each crate of either tree runs as, by its name.
fn crate_kinds(base: &Side, candidate: &Side) -> BTreeMap<String, CrateUse> {
    let mut kinds: BTreeMap<String, CrateUse> = BTreeMap::new();
    for root in base.roots.iter().chain(&candidate.roots) {
        let entry = kinds.entry(root.krate.clone()).or_default();
        entry.proc_macro |= root.kind == CrateKind::ProcMacro;
        entry.compile_time |= root.compile_time && root.kind != CrateKind::ProcMacro;
    }
    kinds
}

/// The judge of single differences.
struct Judge<'a> {
    /// The base tree.
    base: &'a Side,
    /// The candidate tree.
    candidate: &'a Side,
    /// The rules.
    rules: &'a Rules,
    /// The platform's options.
    known: Known,
    /// What each crate runs as.
    crates: BTreeMap<String, CrateUse>,
}

/// One stage of judging an item: a finding, or none to pass it on.
type ItemStage = fn(&Judge<'_>, &ItemChange) -> Option<Finding>;

/// The stages an item's change passes, in order: the first finding
/// decides it.
pub const ITEM_STAGE_NAMES: &[&str] = &["plain", "global", "metric", "code"];

/// The stages, each with its name in [`ITEM_STAGE_NAMES`].
const ITEM_STAGES: &[(&str, ItemStage)] = &[
    ("plain", |judge, change| judge.plain_item(change)),
    ("global", |judge, change| judge.global_item(change)),
    ("metric", |judge, change| judge.metric_item(change)),
    ("code", |judge, change| judge.code_item(change)),
];

/// One stage of judging a file: a finding, or none to pass it on.
type FileStage = fn(&Judge<'_>, &FileChange) -> Result<Option<Finding>>;

/// The stages a file's change passes, in order: the first finding decides
/// it.
pub const FILE_STAGE_NAMES: &[&str] = &[
    "rust of the binary",
    "include target",
    "test file",
    "ignored",
    "harmless manifest",
    "plain",
    "resolved",
    "global",
    "unclassified",
];

/// The stages, each with its name in [`FILE_STAGE_NAMES`].
const FILE_STAGES: &[(&str, FileStage)] = &[
    ("rust of the binary", |judge, change| {
        judge.rust_file(change)
    }),
    ("include target", |judge, change| {
        judge.include_target(change)
    }),
    ("test file", |judge, change| judge.test_file(change)),
    ("ignored", |judge, change| judge.ignored_file(change)),
    ("harmless manifest", |judge, change| {
        judge.harmless_manifest(change)
    }),
    ("plain", |judge, change| judge.plain_file(change)),
    ("resolved", |judge, change| judge.resolved_file(change)),
    ("global", |judge, change| judge.global_file(change)),
    ("unclassified", |judge, change| judge.unclassified(change)),
];

/// Whether the rule's item `rule` names `path`: the same crate, module,
/// impl and trait, and name, an impl without a name naming every item of
/// it.
pub fn names_item(rule: &ItemPath, path: &ItemPath) -> bool {
    (&rule.krate, &rule.module, &rule.impl_of, &rule.trait_of)
        == (&path.krate, &path.module, &path.impl_of, &path.trait_of)
        && (rule.name.is_none() || rule.name == path.name)
}

/// Whether `rule` names the file `path` by its path, folder or extension.
pub fn names_file(rule: &Match, path: &RepoPath) -> bool {
    match rule {
        Match::File(file) => file == path,
        Match::Under(folder) => path.as_str().starts_with(&format!("{}/", folder.path())),
        Match::Extension(extension) => Path::new(path.as_str())
            .extension()
            .is_some_and(|found| found == extension.as_str()),
        Match::Item(_) | Match::Kind(_) => false,
    }
}

impl Judge<'_> {
    /// Judges a changed, added or removed item.
    fn item(&self, change: &ItemChange) -> Finding {
        (ITEM_STAGES.iter())
            .find_map(|(_, stage)| stage(self, change))
            .unwrap_or(Finding::Nothing)
    }

    /// Judges a changed file.
    fn file(&self, change: &FileChange) -> Result<Finding> {
        for (_, stage) in FILE_STAGES {
            if let Some(finding) = stage(self, change)? {
                return Ok(finding);
            }
        }
        Ok(Finding::Nothing)
    }

    /// Something in `file` that every frame may depend on: plain when a
    /// plain rule names the file, else `cause`.
    fn in_file(&self, file: &RepoPath, cause: Cause) -> Finding {
        match self.rules.plain.iter().find(|rule| names_file(rule, file)) {
            Some(rule) => Finding::Plain(Cause::Rule {
                rule: rule.clone(),
                at: file.to_string(),
            }),
            None => Finding::Global(cause),
        }
    }

    /// Whether `[[metric]]` names the item.
    fn is_metric(&self, change: &ItemChange) -> bool {
        (self.rules.metric.iter()).any(|metric| names_item(&metric.item, &change.key.path))
    }

    /// Whether the kind of code `kind` holds of the item.
    fn is_kind(&self, kind: CodeKind, change: &ItemChange) -> bool {
        let krate = self
            .crates
            .get(&change.key.path.krate)
            .copied()
            .unwrap_or_default();
        match kind {
            CodeKind::MacroRules => change.sides().any(|item| item.kind == ItemKind::MacroRules),
            CodeKind::ProcMacro => krate.proc_macro,
            CodeKind::BuildScript => krate.compile_time,
            CodeKind::PlatformCfg => change
                .sides()
                .any(|item| presence(item, self.known) == Presence::Unknown),
            CodeKind::Manifest => false,
        }
    }

    /// Whether `rule` names the item: by its path, its file, or its kind.
    fn names(&self, rule: &Match, change: &ItemChange) -> bool {
        match rule {
            Match::Item(path) => names_item(path, &change.key.path),
            Match::Kind(kind) => self.is_kind(*kind, change),
            _ => change.sides().any(|item| names_file(rule, &item.file)),
        }
    }

    /// A module whose declaration or inner attributes differ: every frame
    /// may depend on it, unless its visibility alone differs, which binds
    /// its name where it was not bound (a glob import, a path that now
    /// resolves) and so reaches the code that names it.
    fn module(&self, change: &ModuleChange) -> Finding {
        let module = &change.module;
        match change.kind.changes_code() {
            true => self.in_file(
                &module.file,
                Cause::Module {
                    at: format!("{} in {}", module.key, module.file),
                },
            ),
            false => Finding::Code {
                fns: BTreeSet::new(),
                names: (module.key.path.name.iter()).map(Ident::new).collect(),
                modules: BTreeSet::new(),
                imports: BTreeSet::new(),
            },
        }
    }

    /// Stage 1: the reuse machinery. A plain item rule always speaks; a
    /// plain file, folder or extension rule only for items `[[metric]]`
    /// does not name. A change of visibility alone changes no code, so no
    /// rule speaks for it.
    fn plain_item(&self, change: &ItemChange) -> Option<Finding> {
        change.kind.changes_code().then_some(())?;
        let metric = self.is_metric(change);
        let rule = (self.rules.plain.iter()).find(|rule| match rule {
            Match::Item(_) | Match::Kind(_) => self.names(rule, change),
            _ => !metric && self.names(rule, change),
        })?;
        Some(Finding::Plain(Cause::Rule {
            rule: rule.clone(),
            at: change.key.to_string(),
        }))
    }

    /// Stage 2: what every frame may depend on, by the rules, and a glob
    /// import, which binds names it does not spell, its visibility too. A
    /// change of visibility alone changes no code, so no rule speaks for
    /// it.
    fn global_item(&self, change: &ItemChange) -> Option<Finding> {
        let rule = (self.rules.global.iter())
            .filter(|_| change.kind.changes_code())
            .find(|rule| self.names(rule, change));
        if let Some(rule) = rule {
            return Some(Finding::Global(Cause::Rule {
                rule: rule.clone(),
                at: change.key.to_string(),
            }));
        }
        change
            .sides()
            .any(|item| !item.declares.globs.is_empty())
            .then(|| {
                Finding::Global(Cause::GlobImport {
                    at: change.key.to_string(),
                })
            })
    }

    /// Stage 6: the measure alone, which a change of visibility alone does
    /// not change.
    fn metric_item(&self, change: &ItemChange) -> Option<Finding> {
        (change.kind.changes_code() && self.is_metric(change)).then(|| Finding::Metric {
            at: change.key.to_string(),
        })
    }

    /// Stages 3 and 4: a function's body adds the function; its signature,
    /// a `const fn`'s body, and any other item's change, addition or
    /// removal add the names it declares. An item added to or removed from
    /// an impl or a trait also adds the names of its header, whose other
    /// items the base ran (a `lt` added to `impl PartialOrd for Depth`
    /// changes what `<` on a `Depth` runs). A `use` also adds its module:
    /// a method call there may now resolve to another trait's, a trait
    /// named nowhere else (`as _`, through a module alias or a renamed
    /// re-export, or from outside the tree).
    fn code_item(&self, change: &ItemChange) -> Option<Finding> {
        let kind = change.sides().next().map(|item| item.kind);
        let (body, names) = match (change.kind, kind) {
            (ItemChangeKind::Changed { signature: false }, Some(ItemKind::Fn)) => (true, false),
            (ItemChangeKind::Changed { .. }, Some(ItemKind::Fn | ItemKind::ConstFn)) => {
                (true, true)
            }
            (ItemChangeKind::Removed, Some(ItemKind::Fn | ItemKind::ConstFn)) => (true, true),
            _ => (false, true),
        };
        let fns = match (body, &change.base) {
            (true, Some(_)) => BTreeSet::from([change.key.clone()]),
            _ => BTreeSet::new(),
        };
        let mut names = match names {
            true => change.declared(),
            false => BTreeSet::new(),
        };
        if matches!(change.kind, ItemChangeKind::Added | ItemChangeKind::Removed) {
            names.extend(self.header_names(&change.key));
        }
        let (modules, imports) = match kind {
            Some(ItemKind::Use) => (
                BTreeSet::from([ModuleScope {
                    krate: change.key.path.krate.clone(),
                    module: change.key.path.module.clone(),
                }]),
                change.declared(),
            ),
            _ => (BTreeSet::new(), BTreeSet::new()),
        };
        Some(Finding::Code {
            fns,
            names,
            modules,
            imports,
        })
    }

    /// The names of the header of the impl or trait an item `key` is in,
    /// as either tree has it: an impl's self type and trait, a trait's
    /// name; none for an item of a module.
    fn header_names(&self, key: &ItemKey) -> BTreeSet<Ident> {
        let path = &key.path;
        let trait_name = || {
            (path.trait_of.iter())
                .map(|name| Ident::new(name.trim_start_matches('!')))
                .collect()
        };
        match (&path.impl_of, &key.header) {
            (Some(_), Some(_)) => {
                let header = ItemPath {
                    name: None,
                    ..path.clone()
                };
                let mut names: BTreeSet<Ident> = (self.base.index.items.iter())
                    .chain(&self.candidate.index.items)
                    .filter(|item| item.kind == ItemKind::Impl)
                    .filter(|item| item.key.path == header && item.key.header == key.header)
                    .flat_map(|item| item.declares.names.iter().cloned())
                    .collect();
                names.extend(trait_name());
                names
            }
            _ if path.name.is_some() => trait_name(),
            _ => BTreeSet::new(),
        }
    }

    /// Stage 5: the items that include `file`, as changed.
    fn includes(&self, file: &FileChange, items: &ItemChanges) -> Vec<Finding> {
        let already: BTreeSet<&ItemKey> = items.items.iter().map(|change| &change.key).collect();
        let mut findings = Vec::new();
        let mut seen = BTreeSet::new();
        let reads = (self.base.index.includes.iter())
            .chain(&self.candidate.index.includes)
            .filter(|include| include.file == file.path);
        for include in reads {
            if !seen.insert((&include.item, include.kind)) {
                continue;
            }
            if include.kind == IncludeKind::Rust {
                let cause = Cause::Unmodelled {
                    reason: Reason::IncludeRust,
                    at: format!("{} reads {}", include.item, file.path),
                };
                // Judged where it is read: the Rust becomes the including
                // item's, so a plain rule naming that item's file holds.
                let including = (self.base.index.unmodelled.iter())
                    .chain(&self.candidate.index.unmodelled)
                    .find(|entry| entry.key == include.item)
                    .map(|entry| &entry.file);
                findings.push(self.in_file(including.unwrap_or(&file.path), cause));
                continue;
            }
            if already.contains(&include.item) {
                continue;
            }
            let find = |side: &Side| {
                (side.index.items.iter())
                    .find(|item| item.key == include.item)
                    .filter(|item| presence(item, self.known) != Presence::Absent)
                    .cloned()
            };
            let (base, candidate) = (find(self.base), find(self.candidate));
            match base.is_some() || candidate.is_some() {
                true => findings.push(self.item(&ItemChange {
                    key: include.item.clone(),
                    kind: ItemChangeKind::Changed { signature: false },
                    base,
                    candidate,
                })),
                // Read by code the model cannot see into, or by an item no
                // tree compiles on this platform.
                false => {
                    let opaque = (self.base.index.unmodelled.iter())
                        .chain(&self.candidate.index.unmodelled)
                        .find(|entry| entry.key == include.item);
                    if let Some(entry) = opaque {
                        let cause = Cause::Unmodelled {
                            reason: entry.reason,
                            at: format!("{} reads {}", include.item, file.path),
                        };
                        findings.push(self.in_file(&entry.file, cause));
                    }
                }
            }
        }
        findings
    }

    /// Whether `path` is a file either tree's model read.
    fn indexed(&self, path: &RepoPath) -> bool {
        self.base.index.files.contains(path) || self.candidate.index.files.contains(path)
    }

    /// Whether an item of either tree includes `path`.
    fn included(&self, path: &RepoPath) -> bool {
        (self.base.index.includes.iter())
            .chain(&self.candidate.index.includes)
            .any(|include| &include.file == path)
    }

    /// A Rust file of the binary: its items judge it.
    fn rust_file(&self, change: &FileChange) -> Result<Option<Finding>> {
        Ok(self.indexed(&change.path).then_some(Finding::Nothing))
    }

    /// An include target: the items including it judge it (stage 5).
    fn include_target(&self, change: &FileChange) -> Result<Option<Finding>> {
        Ok(self.included(&change.path).then_some(Finding::Nothing))
    }

    /// A file of test code, which no binary is built from.
    fn test_file(&self, change: &FileChange) -> Result<Option<Finding>> {
        let test = self.base.index.test_files.contains(&change.path)
            || self.candidate.index.test_files.contains(&change.path);
        Ok(test.then_some(Finding::Nothing))
    }

    /// A file `[[ignore]]` names.
    fn ignored_file(&self, change: &FileChange) -> Result<Option<Finding>> {
        let ignored = (self.rules.ignore.iter()).any(|rule| names_file(rule, &change.path));
        Ok(ignored.then_some(Finding::Nothing))
    }

    /// A manifest whose only change is to words about its package.
    fn harmless_manifest(&self, change: &FileChange) -> Result<Option<Finding>> {
        Ok((self.manifest(change)? == Some(ManifestChange::Harmless)).then_some(Finding::Nothing))
    }

    /// The lock, or a manifest of one package, when both trees were read
    /// with their closures: what it reaches is the code of the binary's
    /// crates built from a package that the trees resolve otherwise, or
    /// that a changed manifest declares, or that depends on one, through
    /// any number of dependencies (a dependency's code runs inside its
    /// dependants', and a feature or a version changes it). The scope is
    /// each such crate whole; none when no package of the binary changed.
    fn resolved_file(&self, change: &FileChange) -> Result<Option<Finding>> {
        let (Some(base), Some(candidate)) = (&self.base.resolved, &self.candidate.resolved) else {
            return Ok(None);
        };
        let lock = Path::new(change.path.as_str()).file_name() == Some(std::ffi::OsStr::new(LOCK));
        let declared = match self.manifest(change)? {
            Some(_) => self.manifest_package(change)?,
            None => None,
        };
        if !lock && declared.is_none() {
            return Ok(None);
        }
        let mut seeds: BTreeSet<&str> = (base.changed(candidate).into_iter())
            .map(|key| key.name.as_str())
            .collect();
        seeds.extend(declared.as_deref());
        let reached: BTreeSet<String> = (base.dependants(&seeds).into_iter())
            .chain(candidate.dependants(&seeds))
            .collect();
        let modules: BTreeSet<ModuleScope> = (self.base.roots.iter())
            .chain(&self.candidate.roots)
            .filter(|root| reached.contains(&root.package))
            .map(|root| ModuleScope {
                krate: root.krate.clone(),
                module: Vec::new(),
            })
            .collect();
        Ok(Some(match modules.is_empty() {
            true => Finding::Nothing,
            false => Finding::Code {
                fns: BTreeSet::new(),
                names: BTreeSet::new(),
                modules,
                imports: BTreeSet::new(),
            },
        }))
    }

    /// The package a changed manifest declares, when each tree that has it
    /// reads it as one package's (no workspace's root), of one name.
    fn manifest_package(&self, change: &FileChange) -> Result<Option<String>> {
        // None when the tree lacks the file; then what it declares.
        let package = |side: &Side| -> Result<Option<Option<String>>> {
            let path = change.path.under(&side.root);
            match fs::read_to_string(&path) {
                Ok(text) => Ok(Some(cargo::package(&text))),
                Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
                Err(e) => Err(Diagnostic::io("read", &path, &e)),
            }
        };
        let (b, c) = (package(self.base)?, package(self.candidate)?);
        Ok(match (b, c) {
            (Some(Some(b)), Some(Some(c))) if b == c => Some(b),
            (Some(Some(one)), None) | (None, Some(Some(one))) => Some(one),
            _ => None,
        })
    }

    /// How a changed manifest differs; none for another file.
    fn manifest(&self, change: &FileChange) -> Result<Option<ManifestChange>> {
        if Path::new(change.path.as_str()).file_name() != Some(std::ffi::OsStr::new(MANIFEST)) {
            return Ok(None);
        }
        let text = |side: &Side| -> Result<Option<String>> {
            let path = change.path.under(&side.root);
            match fs::read_to_string(&path) {
                Ok(text) => Ok(Some(text)),
                Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
                Err(e) => Err(Diagnostic::io("read", &path, &e)),
            }
        };
        let (b, c) = (text(self.base)?, text(self.candidate)?);
        Ok(Some(cargo::diff(
            b.as_deref(),
            c.as_deref(),
            &self.rules.manifest,
        )))
    }

    /// Whether `rule` names a changed file: by its path, folder or
    /// extension, or as a manifest whose change builds other code.
    fn names_changed_file(&self, rule: &Match, change: &FileChange) -> Result<bool> {
        match rule {
            Match::Kind(CodeKind::Manifest) => {
                Ok(self.manifest(change)? == Some(ManifestChange::Built))
            }
            _ => Ok(names_file(rule, &change.path)),
        }
    }

    /// The first of `rules` that names a changed file.
    fn first(&self, rules: &[Match], change: &FileChange) -> Result<Option<Match>> {
        for rule in rules {
            if self.names_changed_file(rule, change)? {
                return Ok(Some(rule.clone()));
            }
        }
        Ok(None)
    }

    /// Stage 1 for files.
    fn plain_file(&self, change: &FileChange) -> Result<Option<Finding>> {
        Ok(self.first(&self.rules.plain, change)?.map(|rule| {
            Finding::Plain(Cause::Rule {
                rule,
                at: change.path.to_string(),
            })
        }))
    }

    /// Stage 2 for files.
    fn global_file(&self, change: &FileChange) -> Result<Option<Finding>> {
        Ok(self.first(&self.rules.global, change)?.map(|rule| {
            Finding::Global(Cause::Rule {
                rule,
                at: change.path.to_string(),
            })
        }))
    }

    /// Stage 2's last word: a file no rule classifies, named so the rules
    /// can grow.
    fn unclassified(&self, change: &FileChange) -> Result<Option<Finding>> {
        Ok(Some(Finding::Global(Cause::Unclassified {
            file: change.path.clone(),
        })))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/change/mod.rs"]
pub(crate) mod tests;
