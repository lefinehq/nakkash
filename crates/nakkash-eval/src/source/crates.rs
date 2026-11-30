//! The crates the `nakkash` binary is built from that live in the tree:
//! the workspace's and those under `vendor/`, read from
//! `cargo metadata --format-version 1 --locked`.
//!
//! The closure starts at the package with the binary target `nakkash` and
//! follows every normal and build dependency the lock resolves, for every
//! platform (so it over-approximates); development dependencies build no
//! binary. A crate is used at run time when the binary links it, and at
//! compile time when its code runs while compiling: a procedural macro, a
//! build script, or anything either depends on. A crate may be both.
//!
//! Every package of the closure, the tree's and others, is kept as the
//! lock resolves it ([`Resolved`]): its version, source, features and
//! dependencies, so two trees' closures can be compared package by
//! package.
//!
//! The metadata is read with serde. Every object it is read through refuses
//! keys it does not know: the toolchain is pinned, so its keys are fixed.
//! The values the closure does not use are skipped unread
//! ([`IgnoredAny`]), so their open schemas are not this module's.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use nakkash_format::{Diagnostic, Kind, Place, Result};
use serde::Deserialize;
use serde::Serialize;
use serde::de::IgnoredAny;

use super::RepoPath;

/// The binary whose closure is taken.
pub const BINARY: &str = "nakkash";

/// One crate root of the binary's closure.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct CrateRoot {
    /// The file its module tree starts at.
    pub root: RepoPath,
    /// The crate's name as Rust names it, such as `nakkash_engine`.
    pub krate: String,
    /// The package it belongs to, as Cargo names it.
    pub package: String,
    /// What sort of crate it is.
    pub kind: CrateKind,
    /// Whether the binary links it.
    pub runtime: bool,
    /// Whether its code runs while the binary is compiled.
    pub compile_time: bool,
}

/// The sorts of crate root in a closure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CrateKind {
    /// A library.
    Lib,
    /// The binary itself.
    Bin,
    /// A procedural macro library.
    ProcMacro,
    /// A build script.
    BuildScript,
}

/// Where a crate's code runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Uses {
    /// The binary links it.
    runtime: bool,
    /// It runs while compiling.
    compile_time: bool,
}

impl Uses {
    /// Both uses.
    fn or(self, other: Uses) -> Uses {
        Uses {
            runtime: self.runtime || other.runtime,
            compile_time: self.compile_time || other.compile_time,
        }
    }
}

/// Compile time only.
const COMPILE_TIME: Uses = Uses {
    runtime: false,
    compile_time: true,
};

/// What `cargo metadata --format-version 1` prints.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    packages: Vec<Package>,
    resolve: Option<Resolve>,
    version: u32,
    #[serde(default, rename = "build_directory")]
    _build_directory: IgnoredAny,
    #[serde(default, rename = "metadata")]
    _metadata: IgnoredAny,
    #[serde(default, rename = "target_directory")]
    _target_directory: IgnoredAny,
    #[serde(default, rename = "workspace_default_members")]
    _workspace_default_members: IgnoredAny,
    #[serde(default, rename = "workspace_members")]
    _workspace_members: IgnoredAny,
    #[serde(default, rename = "workspace_root")]
    _workspace_root: IgnoredAny,
}

/// One package.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    id: String,
    name: String,
    targets: Vec<Target>,
    #[serde(default, rename = "authors")]
    _authors: IgnoredAny,
    #[serde(default, rename = "categories")]
    _categories: IgnoredAny,
    #[serde(default, rename = "default_run")]
    _default_run: IgnoredAny,
    #[serde(default, rename = "dependencies")]
    _dependencies: IgnoredAny,
    #[serde(default, rename = "description")]
    _description: IgnoredAny,
    #[serde(default, rename = "documentation")]
    _documentation: IgnoredAny,
    #[serde(default, rename = "edition")]
    _edition: IgnoredAny,
    #[serde(default, rename = "features")]
    _features: IgnoredAny,
    #[serde(default, rename = "hints")]
    _hints: IgnoredAny,
    #[serde(default, rename = "homepage")]
    _homepage: IgnoredAny,
    #[serde(default, rename = "keywords")]
    _keywords: IgnoredAny,
    #[serde(default, rename = "license")]
    _license: IgnoredAny,
    #[serde(default, rename = "license_file")]
    _license_file: IgnoredAny,
    #[serde(default, rename = "links")]
    _links: IgnoredAny,
    #[serde(default, rename = "manifest_path")]
    _manifest_path: IgnoredAny,
    #[serde(default, rename = "metadata")]
    _metadata: IgnoredAny,
    #[serde(default, rename = "publish")]
    _publish: IgnoredAny,
    #[serde(default, rename = "readme")]
    _readme: IgnoredAny,
    #[serde(default, rename = "repository")]
    _repository: IgnoredAny,
    #[serde(default, rename = "rust_version")]
    _rust_version: IgnoredAny,
    source: Option<String>,
    version: String,
}

/// One target of a package.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    name: String,
    kind: Vec<TargetKind>,
    src_path: PathBuf,
    #[serde(default, rename = "crate_types")]
    _crate_types: IgnoredAny,
    #[serde(default, rename = "doc")]
    _doc: IgnoredAny,
    #[serde(default, rename = "doctest")]
    _doctest: IgnoredAny,
    #[serde(default, rename = "edition")]
    _edition: IgnoredAny,
    #[serde(default, rename = "required-features")]
    _required_features: IgnoredAny,
    #[serde(default, rename = "test")]
    _test: IgnoredAny,
}

/// The sorts of target Cargo builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum TargetKind {
    Lib,
    Rlib,
    Dylib,
    Cdylib,
    Staticlib,
    ProcMacro,
    Bin,
    Example,
    Test,
    Bench,
    CustomBuild,
}

impl TargetKind {
    /// The crate root a target of this sort is in a closure: a library, a
    /// build script, the binary when it is the one, or none.
    fn root(self) -> Option<CrateKind> {
        match self {
            TargetKind::Lib
            | TargetKind::Rlib
            | TargetKind::Dylib
            | TargetKind::Cdylib
            | TargetKind::Staticlib => Some(CrateKind::Lib),
            TargetKind::ProcMacro => Some(CrateKind::ProcMacro),
            TargetKind::Bin => Some(CrateKind::Bin),
            TargetKind::CustomBuild => Some(CrateKind::BuildScript),
            TargetKind::Example | TargetKind::Test | TargetKind::Bench => None,
        }
    }
}

/// The resolved dependency graph.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Resolve {
    nodes: Vec<Node>,
    #[serde(default, rename = "root")]
    _root: IgnoredAny,
}

/// One package's resolved dependencies.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Node {
    id: String,
    deps: Vec<Dep>,
    features: Vec<String>,
    #[serde(default, rename = "dependencies")]
    _dependencies: IgnoredAny,
}

/// One resolved dependency.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Dep {
    pkg: String,
    dep_kinds: Vec<DepKinds>,
    #[serde(default, rename = "name")]
    _name: IgnoredAny,
}

/// How a dependency is depended on.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DepKinds {
    /// Normal when absent.
    kind: Option<DepKind>,
    #[serde(default, rename = "target")]
    _target: IgnoredAny,
}

/// A dependency that is not a normal one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum DepKind {
    Dev,
    Build,
}

/// A package as the lock names it, the same in every tree: a package of
/// the tree has no source, so its folder is no part of it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct PackageKey {
    /// Its name, as Cargo names it.
    pub name: String,
    /// Its version.
    pub version: String,
    /// Where it comes from (a registry, a git commit); none in the tree.
    pub source: Option<String>,
}

/// One package as the lock resolves it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Resolution {
    /// The features it is built with.
    pub features: BTreeSet<String>,
    /// What it depends on to be built and to run: its normal and build
    /// dependencies, not its development ones.
    pub deps: BTreeSet<PackageKey>,
}

/// Every package of the binary's closure, as the lock resolves it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Resolved {
    /// Each package, by key.
    pub packages: BTreeMap<PackageKey, Resolution>,
}

impl Resolved {
    /// The packages either closure has that the other resolves otherwise
    /// or lacks: another version, source, features or dependencies.
    pub fn changed<'a>(&'a self, other: &'a Resolved) -> BTreeSet<&'a PackageKey> {
        let differs = |one: &'a Resolved, two: &'a Resolved| {
            (one.packages.iter())
                .filter(move |(key, resolution)| two.packages.get(*key) != Some(*resolution))
                .map(|(key, _)| key)
        };
        differs(self, other).chain(differs(other, self)).collect()
    }

    /// The names of the packages of this closure that are, or depend on,
    /// a package `seeds` names, through any number of dependencies.
    pub fn dependants(&self, seeds: &BTreeSet<&str>) -> BTreeSet<String> {
        let mut found: BTreeSet<&PackageKey> = (self.packages.keys())
            .filter(|key| seeds.contains(key.name.as_str()))
            .collect();
        loop {
            let more: Vec<&PackageKey> = (self.packages.iter())
                .filter(|(key, resolution)| {
                    !found.contains(key) && resolution.deps.iter().any(|dep| found.contains(dep))
                })
                .map(|(key, _)| key)
                .collect();
            if more.is_empty() {
                return found.into_iter().map(|key| key.name.clone()).collect();
            }
            found.extend(more);
        }
    }
}

/// The binary's closure: its crates in the tree, and every package it is
/// built from, resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closure {
    /// Its crates in the tree, sorted by their root files.
    pub roots: Vec<CrateRoot>,
    /// Every package of it.
    pub resolved: Resolved,
}

/// The crates the `nakkash` binary is built from that live in the tree
/// whose top folder is `tree`, sorted by their root files.
///
/// # Errors
/// As [`read`].
pub fn closure(tree: &Path) -> Result<Vec<CrateRoot>> {
    read(tree).map(|closure| closure.roots)
}

/// The closure of the `nakkash` binary in the tree whose top folder is
/// `tree`.
///
/// # Errors
/// An I/O diagnostic when `cargo` cannot be run or `tree` resolved; an
/// invalid one at `tree` when `cargo metadata` fails (its message holds
/// Cargo's); and as [`from_metadata`].
pub fn read(tree: &Path) -> Result<Closure> {
    let tree = tree
        .canonicalize()
        .map_err(|e| Diagnostic::io("resolve", tree, &e))?;
    let output = Command::new("cargo")
        .args(["metadata", "--format-version", "1", "--locked"])
        .current_dir(&tree)
        .output()
        .map_err(|e| Diagnostic::io("run cargo metadata in", &tree, &e))?;
    match output.status.success() {
        true => from_metadata(&output.stdout, &tree),
        false => Err(Diagnostic::new(
            Kind::Invalid,
            format!(
                "cargo metadata failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        )
        .at(Place::other(tree.display().to_string()))
        .expected("a tree whose `Cargo.lock` resolves its manifests as they are")),
    }
}

/// The closure from the JSON `cargo metadata --format-version 1` printed
/// for the tree whose top folder is `tree` (with links resolved).
///
/// # Errors
/// An invalid diagnostic at `cargo metadata` when the JSON is not that
/// output: a key it does not know or a value of another form, another
/// format version, no resolved graph, or no package with the binary
/// target `nakkash`.
pub fn from_metadata(json: &[u8], tree: &Path) -> Result<Closure> {
    let refuse = |message: String| {
        Diagnostic::new(Kind::Invalid, message)
            .at(Place::other("cargo metadata"))
            .expected("the output of `cargo metadata --format-version 1 --locked` of the pinned toolchain, with the binary `nakkash`")
    };
    let metadata: Metadata = serde_json::from_slice(json).map_err(|e| refuse(e.to_string()))?;
    if metadata.version != 1 {
        return Err(refuse(format!("format version {}", metadata.version)));
    }
    let resolve = metadata
        .resolve
        .ok_or_else(|| refuse("no resolved dependency graph".to_owned()))?;
    let binary = |package: &&Package| {
        (package.targets.iter()).any(|t| t.name == BINARY && t.kind.contains(&TargetKind::Bin))
    };
    let start = (metadata.packages.iter().find(binary))
        .ok_or_else(|| refuse(format!("no package has the binary target `{BINARY}`")))?;
    let uses = reach(&start.id, &metadata.packages, &resolve.nodes);
    let mut roots = BTreeSet::new();
    for package in &metadata.packages {
        let Some(&used) = uses.get(package.id.as_str()) else {
            continue;
        };
        for target in &package.targets {
            let Some(kind) = target_root(target, package.id == start.id) else {
                continue;
            };
            let Some(root) = in_tree(&target.src_path, tree) else {
                continue;
            };
            let used = match kind {
                CrateKind::BuildScript => COMPILE_TIME,
                _ => used,
            };
            roots.insert(CrateRoot {
                root,
                krate: target.name.replace('-', "_"),
                package: package.name.clone(),
                kind,
                runtime: used.runtime,
                compile_time: used.compile_time,
            });
        }
    }
    Ok(Closure {
        roots: roots.into_iter().collect(),
        resolved: resolved(&metadata.packages, &resolve.nodes, &uses),
    })
}

/// The packages `uses` reaches, each as `nodes` resolve it.
fn resolved(packages: &[Package], nodes: &[Node], uses: &BTreeMap<&str, Uses>) -> Resolved {
    let keys: BTreeMap<&str, PackageKey> = (packages.iter())
        .map(|package| {
            let key = PackageKey {
                name: package.name.clone(),
                version: package.version.clone(),
                source: package.source.clone(),
            };
            (package.id.as_str(), key)
        })
        .collect();
    let built = |dep: &Dep| (dep.dep_kinds.iter()).any(|kinds| kinds.kind != Some(DepKind::Dev));
    let packages = (nodes.iter())
        .filter(|node| uses.contains_key(node.id.as_str()))
        .filter_map(|node| {
            let resolution = Resolution {
                features: node.features.iter().cloned().collect(),
                deps: (node.deps.iter())
                    .filter(|dep| built(dep))
                    .filter_map(|dep| keys.get(dep.pkg.as_str()).cloned())
                    .collect(),
            };
            Some((keys.get(node.id.as_str())?.clone(), resolution))
        })
        .collect();
    Resolved { packages }
}

/// The crate root `target` is, of the starting package when `start`:
/// a library or build script of any package; of the starting package also
/// the binary, but none of its other binaries.
fn target_root(target: &Target, start: bool) -> Option<CrateKind> {
    let kind = target.kind.iter().find_map(|kind| kind.root())?;
    match kind {
        CrateKind::Bin => (start && target.name == BINARY).then_some(kind),
        _ => Some(kind),
    }
}

/// Where each package reached from `start` runs.
fn reach<'a>(
    start: &'a str,
    packages: &'a [Package],
    nodes: &'a [Node],
) -> BTreeMap<&'a str, Uses> {
    let deps: BTreeMap<&str, &[Dep]> = nodes
        .iter()
        .map(|node| (node.id.as_str(), node.deps.as_slice()))
        .collect();
    let proc_macros: BTreeSet<&str> = (packages.iter())
        .filter(|p| {
            p.targets
                .iter()
                .any(|t| t.kind.contains(&TargetKind::ProcMacro))
        })
        .map(|p| p.id.as_str())
        .collect();
    let mut uses = BTreeMap::from([(
        start,
        Uses {
            runtime: true,
            compile_time: false,
        },
    )]);
    let mut work = vec![start];
    while let Some(id) = work.pop() {
        let from = uses.get(id).copied().unwrap_or_default();
        for dep in deps.get(id).copied().unwrap_or_default() {
            let to = dep.pkg.as_str();
            let mut reached = Uses::default();
            for kinds in &dep.dep_kinds {
                reached = reached.or(match kinds.kind {
                    None if proc_macros.contains(to) => COMPILE_TIME,
                    None => from,
                    Some(DepKind::Build) => COMPILE_TIME,
                    Some(DepKind::Dev) => Uses::default(),
                });
            }
            let before = uses.get(to).copied();
            let after = before.unwrap_or_default().or(reached);
            if reached != Uses::default() && before != Some(after) {
                uses.insert(to, after);
                work.push(to);
            }
        }
    }
    uses
}

/// `path` from the top folder `tree`, when it lies in the tree.
fn in_tree(path: &Path, tree: &Path) -> Option<RepoPath> {
    let path = path.canonicalize().ok()?;
    let parts: Option<Vec<&str>> = (path.strip_prefix(tree).ok()?.components())
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    RepoPath::try_from(parts?.join("/")).ok()
}

#[cfg(test)]
#[path = "../../tests/unit/source/crates.rs"]
mod tests;
