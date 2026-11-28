//! The functions of the tree a binary was built from, as its coverage map
//! names them, and which of them a process executed.
//!
//! The table keeps the functions whose file lies under the build's top
//! folder (the workspace's crates and `vendor/`), by their path from it, so
//! two builds of one tree in different folders give the same files; the
//! toolchain's and the registry's code is left out. A function is named by
//! its symbol, which is the build's own: a profile is matched only against
//! the table of the binary that wrote it.

use std::collections::BTreeMap;
use std::path::{Component, Path};

use nakkash_format::{Diagnostic, Kind, Result};
use serde::{Deserialize, Deserializer, Serialize};

use super::export::Export;
use super::text::Counted;
use crate::rules::RepoPath;

/// A function's index in its [`FunctionTable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FnId(pub u32);

/// One function of the tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Function {
    /// Its symbol in the binary.
    pub name: String,
    /// The file it is declared in, from the tree's top folder.
    pub file: RepoPath,
    /// The first line of its regions.
    pub first_line: u32,
    /// The last line of its regions.
    pub last_line: u32,
}

/// The tree's functions of one binary, indexed by [`FnId`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FunctionTable {
    /// Every function, by its [`FnId`].
    functions: Vec<Function>,
    /// Each function's id by its symbol.
    #[serde(skip)]
    by_name: BTreeMap<String, FnId>,
}

/// The functions a process executed: each function with a non-zero
/// counter, by its id in ascending order, with the log2 bucket of its
/// highest counter (`b` holds counts from 2^(b-1) to 2^b - 1).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Executed(pub Vec<(FnId, u8)>);

impl Executed {
    /// The functions executed in either `self` or `other`, each with the
    /// higher of its buckets.
    pub fn union(&self, other: &Executed) -> Executed {
        let mut merged: BTreeMap<FnId, u8> = self.0.iter().copied().collect();
        for &(id, bucket) in &other.0 {
            let kept = merged.entry(id).or_insert(bucket);
            *kept = (*kept).max(bucket);
        }
        Executed(merged.into_iter().collect())
    }
}

/// The log2 bucket of `count`, from 1 for a count of 1 to 64.
fn bucket(count: u64) -> u8 {
    // At most 64, which fits.
    u8::try_from(u64::BITS - count.leading_zeros()).unwrap_or(u8::MAX)
}

/// `file`, a path the build named, from `root`; none when it is not under
/// it or does not name a file plainly.
fn under_root(file: &str, root: &Path) -> Option<RepoPath> {
    let relative = Path::new(file).strip_prefix(root).ok()?;
    let parts: Option<Vec<&str>> = relative
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    RepoPath::try_from(parts?.join("/")).ok()
}

impl FunctionTable {
    /// The functions of `export` whose file lies under `root`, the
    /// folder the binary was built in, with paths from it.
    ///
    /// # Errors
    /// An invalid diagnostic when one symbol names two functions in
    /// different places.
    pub fn from_export(export: &Export, root: &Path) -> Result<FunctionTable> {
        let mut table = FunctionTable {
            functions: Vec::new(),
            by_name: BTreeMap::new(),
        };
        for function in &export.functions {
            let Some(file) = under_root(&function.file, root) else {
                continue;
            };
            table.add(Function {
                name: function.name.clone(),
                file,
                first_line: function.first_line,
                last_line: function.last_line,
            })?;
        }
        Ok(table)
    }

    /// Adds `function`, once.
    fn add(&mut self, function: Function) -> Result<()> {
        if let Some(&id) = self.by_name.get(&function.name) {
            return match self.function(id) == Some(&function) {
                true => Ok(()),
                false => Err(Diagnostic::new(
                    Kind::Invalid,
                    format!("the symbol `{}` names two functions", function.name),
                )
                .expected("one function per symbol in a binary's coverage map")),
            };
        }
        let id = u32::try_from(self.functions.len())
            .map(FnId)
            .map_err(|_| Diagnostic::new(Kind::Invalid, "more functions than an id holds"))?;
        self.by_name.insert(function.name.clone(), id);
        self.functions.push(function);
        Ok(())
    }

    /// Every function, by id.
    pub fn functions(&self) -> &[Function] {
        &self.functions
    }

    /// The function `id`.
    pub fn function(&self, id: FnId) -> Option<&Function> {
        usize::try_from(id.0)
            .ok()
            .and_then(|i| self.functions.get(i))
    }

    /// The id of the function with the symbol `name`.
    pub fn id(&self, name: &str) -> Option<FnId> {
        self.by_name.get(name).copied()
    }

    /// The table's functions that `counted` says ran. Functions outside
    /// the table (the toolchain's, the registry's) are left out.
    pub fn executed(&self, counted: &[Counted]) -> Executed {
        let mut ran: Vec<(FnId, u8)> = counted
            .iter()
            .filter_map(|c| {
                let top = c.counters.iter().copied().max().filter(|&top| top > 0)?;
                Some((self.id(&c.name)?, bucket(top)))
            })
            .collect();
        ran.sort_unstable();
        ran.dedup_by_key(|(id, _)| *id);
        Executed(ran)
    }
}

impl<'de> Deserialize<'de> for FunctionTable {
    /// Reads the functions and indexes them by symbol again.
    fn deserialize<D: Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<FunctionTable, D::Error> {
        /// The table as it is written.
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Written {
            functions: Vec<Function>,
        }
        let written = Written::deserialize(deserializer)?;
        let mut table = FunctionTable {
            functions: Vec::with_capacity(written.functions.len()),
            by_name: BTreeMap::new(),
        };
        for function in written.functions {
            if table.by_name.contains_key(&function.name) {
                let twice = format!("the symbol `{}` is listed twice", function.name);
                return Err(serde::de::Error::custom(twice));
            }
            table.add(function).map_err(serde::de::Error::custom)?;
        }
        Ok(table)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/profile/table.rs"]
mod tests;
