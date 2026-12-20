//! What differs between two versions of a Cargo manifest, compared as TOML
//! values: a manifest whose only changes are to the keys `[manifest]
//! harmless` names (under `[package]` or `[workspace.package]`) builds the
//! same code; any other change may not ([`CodeKind::Manifest`]).
//!
//! A manifest of one package, not a workspace's root, is also read for
//! that package's name ([`package`]), so its change can be scoped to the
//! code built from that package and what depends on it.
//!
//! [`CodeKind::Manifest`]: crate::rules::CodeKind::Manifest

use serde::Deserialize;
use serde::de::IgnoredAny;
use toml::Table;

use crate::rules::{Manifest, PackageKey};

/// The file name of a Cargo manifest.
pub const MANIFEST: &str = "Cargo.toml";

/// The file name of a Cargo lock.
pub const LOCK: &str = "Cargo.lock";

/// What a manifest declares, as far as [`package`] reads it.
#[derive(Debug, Deserialize)]
struct Declares {
    /// Its package.
    package: Option<Named>,
    /// Its workspace, when it is a workspace's root.
    workspace: Option<IgnoredAny>,
}

/// A package's name.
#[derive(Debug, Deserialize)]
struct Named {
    /// The name.
    name: String,
}

/// The package the manifest `text` declares, when it declares one and is
/// no workspace's root: a root's tables (its profiles, patches, shared
/// dependencies) reach every package of the workspace.
pub fn package(text: &str) -> Option<String> {
    let declares: Declares = toml::from_str(text).ok()?;
    match (declares.package, declares.workspace) {
        (Some(package), None) => Some(package.name),
        _ => None,
    }
}

/// The tables a package's harmless keys are under, each a path of keys.
const PACKAGE_TABLES: &[&[&str]] = &[&["package"], &["workspace", "package"]];

/// How two versions of a manifest differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManifestChange {
    /// Only keys that describe the package changed: the same code is
    /// built.
    Harmless,
    /// Anything else changed, or a version does not read as TOML, or only
    /// one version exists.
    Built,
}

/// How `base` and `candidate`, the texts of one manifest in each tree (none
/// where the tree lacks it), differ.
pub fn diff(base: Option<&str>, candidate: Option<&str>, rules: &Manifest) -> ManifestChange {
    let read = |text: Option<&str>| {
        text.and_then(|text| toml::from_str::<Table>(text).ok())
            .map(|table| without(table, &rules.harmless))
    };
    match (read(base), read(candidate)) {
        (Some(b), Some(c)) if b == c => ManifestChange::Harmless,
        _ => ManifestChange::Built,
    }
}

/// `manifest` with the `harmless` keys of its package tables removed.
fn without(mut manifest: Table, harmless: &[PackageKey]) -> Table {
    for path in PACKAGE_TABLES {
        if let Some(table) = table_at(&mut manifest, path) {
            for key in harmless {
                table.remove(key.name());
            }
        }
    }
    manifest
}

/// The table at `path` in `table`, if there is one.
fn table_at<'a>(table: &'a mut Table, path: &[&str]) -> Option<&'a mut Table> {
    match path.split_first() {
        None => Some(table),
        Some((first, rest)) => match table.get_mut(*first) {
            Some(toml::Value::Table(inner)) => table_at(inner, rest),
            _ => None,
        },
    }
}

#[cfg(test)]
#[path = "../../tests/unit/change/cargo.rs"]
mod tests;
