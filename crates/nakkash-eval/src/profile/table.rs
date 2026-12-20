//! The functions of the tree a binary was built from, as its coverage map
//! names them, and which of them a process executed.
//!
//! Every file the coverage map names must come from one of three places
//! ([`Roots`]): the tree the binary was built from, the toolchain, or
//! cargo's home (the registry and git checkouts of dependencies). A file
//! anywhere else means the binary was built in another folder than the
//! tree it is judged by, and the table is refused rather than lose the
//! tree's functions. The table keeps the tree's functions (the workspace's
//! crates and `vendor/`) by their path from its top folder, so two builds
//! of one tree in different folders give the same files.
//!
//! A function is named by its symbol, which is the build's own. The
//! symbols a run of the binary counts are a property of the binary: every
//! function compiled into it, which is fewer than its coverage map names
//! (a function never compiled, such as a generic never instantiated, is
//! mapped but has no counters). The table pins that set by its hash
//! ([`CountedSet`]), taken from a run of the binary that does no work, and
//! a profile is read only when it counts exactly that set: an empty
//! profile, or one of another binary, is refused, never read as "ran
//! nothing".
//!
//! Every symbol that run counts must be one the coverage map names, with
//! one exception. A macOS build's coverage map leaves out some
//! instantiations of other crates' generics whose counters the binary still
//! has (72 of 141,599 counted symbols in one build, all of registry crates;
//! none on Linux). A counted symbol the map does not name is read for its
//! crate ([`nakkash_profile::symbol`]): one of a crate of the tree (the workspace's
//! and `vendor/`, by name) or of no crate that can be read refuses the
//! table, and one of another crate is kept out of it and counted
//! ([`Unmapped`]), since only the tree's functions are ever in a table. A
//! profile that counts no function of the tree is refused as well.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Component, Path, PathBuf};

use nakkash_engine::record::Hex128;
use nakkash_format::{Diagnostic, Kind, Result};
use nakkash_hash::ContentHasher;
use nakkash_profile::export::Export;
use nakkash_profile::symbol;
use nakkash_profile::text::Counted;
use serde::de::{self, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::rules::RepoPath;

/// The file a flag coverage's entries name (D109): none of the tree, so no
/// source span selects them; their names are the flag build's atoms'.
pub const FLAG_FILE: &str = "<flag build>";

/// The tag of a flag table's counted set.
const FLAGGED: &str = "nakkash.eval.flagged";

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

/// The set of functions a run of the binary counts, by its size and the
/// hash of each one's symbol and control-flow hash, so two builds whose
/// symbols agree but whose code differs give two sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountedSet {
    /// How many functions.
    pub count: u64,
    /// The hash of each function's symbol and control-flow hash, sorted
    /// by symbol.
    pub hash: Hex128,
}

/// The symbols a run of the binary counts that its coverage map does not
/// name, every one of a crate outside the tree: how many, and how many of
/// each crate.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unmapped {
    /// How many symbols.
    pub count: u64,
    /// How many of them each crate defines, by its name.
    pub crates: BTreeMap<String, u64>,
}

impl Unmapped {
    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.count == 0 && self.crates.is_empty()
    }

    /// Counts `krate`'s symbol.
    fn add(&mut self, krate: String) {
        self.count += 1;
        *self.crates.entry(krate).or_default() += 1;
    }
}

impl fmt::Display for Unmapped {
    /// The count and each crate's, most first: `72 (objc2 32, zerovec 15)`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut crates: Vec<(&String, &u64)> = self.crates.iter().collect();
        crates.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        let each: Vec<String> = crates
            .iter()
            .map(|(name, n)| format!("{name} {n}"))
            .collect();
        write!(f, "{} ({})", self.count, each.join(", "))
    }
}

/// What a profile that is not the binary's is expected to be.
const THE_BINARYS: &str = "a profile written by the binary the coverage map was exported from";

/// The tag of a [`CountedSet`]'s hash.
const COUNTED: &str = "nakkash.eval.counted.2";

/// What a coverage map's files must lie in, with the hint for a tree
/// reached through a link.
pub const BUILT_IN_THE_TREE: &str = "a binary built from the tree it is judged by, in that folder; a build that named the tree through a link is read when the tree is given as that link";

impl CountedSet {
    /// The set `counted` names.
    ///
    /// # Errors
    /// An invalid diagnostic when a symbol is counted twice.
    pub fn of(counted: &[Counted]) -> Result<CountedSet> {
        let mut names: Vec<(&str, u64)> =
            counted.iter().map(|c| (c.name.as_str(), c.hash)).collect();
        names.sort_unstable();
        if let Some(pair) = names.windows(2).find(|pair| pair[0].0 == pair[1].0) {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!("the profile counts `{}` twice", pair[0].0),
            )
            .expected("each function's counters once"));
        }
        let mut hasher = ContentHasher::new(COUNTED);
        hasher.u64(names.len() as u64);
        for (name, hash) in &names {
            hasher.bytes(name.as_bytes()).u64(*hash);
        }
        Ok(CountedSet {
            count: names.len() as u64,
            hash: Hex128(hasher.finish()),
        })
    }
}

/// Where the files of a binary's coverage map may lie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    /// The tree the binary was built from, with links resolved.
    pub tree: PathBuf,
    /// The same tree as it was given, which a build may have named through
    /// a link.
    pub given: PathBuf,
    /// The toolchain's folders: its sysroot, and the folder its own
    /// sources are named under in the binary (`/rustc`).
    pub toolchain: Vec<PathBuf>,
    /// Cargo's home, which holds the dependencies' sources.
    pub cargo_home: PathBuf,
}

/// Where a file of a coverage map lies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// In the tree, by its path from the top folder.
    Tree(RepoPath),
    /// In the toolchain.
    Toolchain,
    /// In cargo's home: a dependency.
    CargoHome,
}

impl Roots {
    /// Where `file` lies; none when it lies in none of the roots.
    pub fn origin(&self, file: &str) -> Option<Origin> {
        let path = Path::new(file);
        let relative = [&self.tree, &self.given]
            .into_iter()
            .find_map(|tree| path.strip_prefix(tree).ok());
        if let Some(relative) = relative {
            return repo_path(relative).map(Origin::Tree);
        }
        if self.toolchain.iter().any(|root| path.starts_with(root)) {
            return Some(Origin::Toolchain);
        }
        path.starts_with(&self.cargo_home)
            .then_some(Origin::CargoHome)
    }
}

/// `relative` as a path from the tree's top folder; none when it does not
/// name a file plainly.
fn repo_path(relative: &Path) -> Option<RepoPath> {
    let parts: Option<Vec<&str>> = relative
        .components()
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    RepoPath::try_from(parts?.join("/")).ok()
}

/// The tree's functions of one binary, indexed by [`FnId`], and the set of
/// symbols a run of it counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FunctionTable {
    /// Every function, by its [`FnId`].
    functions: Vec<Function>,
    /// The symbols a run of the binary counts.
    counted: CountedSet,
    /// The symbols it counts of crates outside the tree that its coverage
    /// map does not name; written only when there are some, so a table
    /// without them reads as one written before they were kept.
    #[serde(skip_serializing_if = "Unmapped::is_empty")]
    unmapped: Unmapped,
    /// Each function's id by its symbol.
    #[serde(skip)]
    by_name: BTreeMap<String, FnId>,
}

/// The functions a process executed: each function with a non-zero
/// counter, by its id in strictly ascending order, with the log2 bucket of
/// its highest counter (`b` holds counts from 2^(b-1) to 2^b - 1).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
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

    /// Whether every id is one of a table of `functions` functions.
    ///
    /// # Errors
    /// An invalid diagnostic naming the first id past the table.
    pub fn check(&self, functions: usize) -> Result<()> {
        match self
            .0
            .iter()
            .find(|(id, _)| usize::try_from(id.0).map_or(true, |id| id >= functions))
        {
            None => Ok(()),
            Some((id, _)) => Err(Diagnostic::new(
                Kind::Invalid,
                format!("the function {} is not in the table of {functions}", id.0),
            )
            .expected("functions of the coverage record's table")),
        }
    }
}

impl<'de> Deserialize<'de> for Executed {
    /// Reads the pairs, refusing ids out of order or twice, or a bucket
    /// past 64.
    fn deserialize<D: Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Executed, D::Error> {
        /// Checks each pair as it reads it.
        struct Ordered;
        impl<'de> Visitor<'de> for Ordered {
            type Value = Executed;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("[function id, bucket] pairs in strictly ascending order of id, buckets 1 to 64")
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Executed, A::Error> {
                let mut pairs: Vec<(FnId, u8)> = Vec::new();
                while let Some((id, bucket)) = seq.next_element::<(FnId, u8)>()? {
                    let after = pairs.last().is_none_or(|&(last, _)| last < id);
                    if !after || !(1..=64).contains(&bucket) {
                        return Err(de::Error::invalid_value(
                            de::Unexpected::Unsigned(u64::from(id.0)),
                            &self,
                        ));
                    }
                    pairs.push((id, bucket));
                }
                Ok(Executed(pairs))
            }
        }
        deserializer.deserialize_seq(Ordered)
    }
}

/// The log2 bucket of `count`, from 1 for a count of 1 to 64.
fn bucket(count: u64) -> u8 {
    // At most 64, which fits.
    u8::try_from(u64::BITS - count.leading_zeros()).unwrap_or(u8::MAX)
}

impl FunctionTable {
    /// The functions of `export` that lie in the tree of `roots`, with
    /// paths from it, pinned to the symbols `counted`, the profile of a run
    /// of the same binary, counts. `crates` names the tree's crates as Rust
    /// names them (`nakkash_engine`): a counted symbol of one of them must
    /// be one the export maps.
    ///
    /// # Errors
    /// An invalid diagnostic when a file of the export lies in none of the
    /// roots (the binary was built in another folder), when one symbol
    /// names two functions in different places, or when `counted` counts a
    /// symbol the export does not map whose crate is one of `crates` or
    /// cannot be read, one symbol twice, none, or no function of the tree.
    pub fn from_export(
        export: &Export,
        roots: &Roots,
        counted: &[Counted],
        crates: &BTreeSet<String>,
    ) -> Result<FunctionTable> {
        if counted.is_empty() {
            return Err(
                Diagnostic::new(Kind::Invalid, "the binary's profile counts no function")
                    .expected("a profile written by a binary built with coverage counters"),
            );
        }
        let mut table = FunctionTable {
            functions: Vec::new(),
            counted: CountedSet::of(counted)?,
            unmapped: Unmapped::default(),
            by_name: BTreeMap::new(),
        };
        let mut mapped = BTreeSet::new();
        for function in &export.functions {
            mapped.insert(function.name.as_str());
            match roots.origin(&function.file) {
                Some(Origin::Tree(file)) => table.add(Function {
                    name: function.name.clone(),
                    file,
                    first_line: function.first_line,
                    last_line: function.last_line,
                })?,
                Some(Origin::Toolchain | Origin::CargoHome) => {}
                None => {
                    let tree = match roots.given == roots.tree {
                        true => roots.tree.display().to_string(),
                        false => format!(
                            "{} (given as {})",
                            roots.tree.display(),
                            roots.given.display()
                        ),
                    };
                    return Err(Diagnostic::new(
                        Kind::Invalid,
                        format!(
                            "the binary was built in another folder: its coverage map names `{}`, which lies in neither the tree {tree}, the toolchain nor cargo's home",
                            function.file,
                        ),
                    )
                    .expected(BUILT_IN_THE_TREE));
                }
            }
        }
        for unnamed in counted.iter().filter(|c| !mapped.contains(c.name.as_str())) {
            let krate = symbol::crate_of(&unnamed.name).map_err(|e| {
                Diagnostic::new(
                    Kind::Invalid,
                    format!(
                        "the profile counts `{}`, which the binary's coverage map does not name, of no crate that can be read ({})",
                        unnamed.name, e.message
                    ),
                )
                .expected(THE_BINARYS)
            })?;
            if crates.contains(&krate.name) {
                return Err(Diagnostic::new(
                    Kind::Invalid,
                    format!(
                        "the profile counts `{}`, a function of the tree's crate `{}`, which the binary's coverage map does not name",
                        unnamed.name, krate.name
                    ),
                )
                .expected(THE_BINARYS));
            }
            table.unmapped.add(krate.name);
        }
        if !counted.iter().any(|c| table.by_name.contains_key(&c.name)) {
            return Err(Diagnostic::new(
                Kind::Invalid,
                "the binary's profile counts no function of the tree",
            )
            .expected("a profile written by a binary built from the tree with coverage counters"));
        }
        Ok(table)
    }

    /// The table of a flag coverage (D109): one entry per name of the flag
    /// build's atoms that hold flags, in their order, each at
    /// [`FLAG_FILE`], since an atom of optimised code is no one source
    /// function. Its counted set is the names' count and hash.
    ///
    /// # Errors
    /// An invalid diagnostic for a name given twice, or none.
    pub fn of_flags(names: &[String]) -> Result<FunctionTable> {
        let file = RepoPath::try_from(FLAG_FILE.to_owned())?;
        let mut hasher = ContentHasher::new(FLAGGED);
        hasher.u64(names.len() as u64);
        for name in names {
            hasher.bytes(name.as_bytes());
        }
        let mut table = FunctionTable {
            functions: Vec::new(),
            counted: CountedSet {
                count: names.len() as u64,
                hash: Hex128(hasher.finish()),
            },
            unmapped: Unmapped::default(),
            by_name: BTreeMap::new(),
        };
        for name in names {
            if table.by_name.contains_key(name) {
                return Err(Diagnostic::new(
                    Kind::Invalid,
                    format!("the flag table names `{name}` twice"),
                )
                .expected("each flagged atom's name once"));
            }
            table.add(Function {
                name: name.clone(),
                file: file.clone(),
                first_line: 0,
                last_line: 0,
            })?;
        }
        match table.functions.is_empty() {
            true => Err(
                Diagnostic::new(Kind::Invalid, "the flag table names no atom")
                    .expected("a flag build's table"),
            ),
            false => Ok(table),
        }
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

    /// The symbols a run of the binary counts.
    pub fn counted(&self) -> CountedSet {
        self.counted
    }

    /// The symbols a run of the binary counts of crates outside the tree
    /// that its coverage map does not name.
    pub fn unmapped(&self) -> &Unmapped {
        &self.unmapped
    }

    /// The table's functions that `counted`, a profile of the binary, says
    /// ran. Functions outside the tree (the toolchain's, the registry's)
    /// are left out.
    ///
    /// # Errors
    /// An invalid diagnostic when `counted` does not count exactly the
    /// symbols a run of the binary counts: an empty profile, or one of
    /// another binary.
    pub fn executed(&self, counted: &[Counted]) -> Result<Executed> {
        let found = CountedSet::of(counted)?;
        if found != self.counted {
            return Err(Diagnostic::new(
                Kind::Invalid,
                format!(
                    "the profile counts {} functions ({}), not the {} ({}) a run of the binary counts",
                    found.count, found.hash, self.counted.count, self.counted.hash
                ),
            )
            .expected("a whole profile written by the binary the table was taken from"));
        }
        let mut ran: Vec<(FnId, u8)> = counted
            .iter()
            .filter_map(|c| {
                let top = c.counters.iter().copied().max().filter(|&top| top > 0)?;
                Some((self.id(&c.name)?, bucket(top)))
            })
            .collect();
        ran.sort_unstable();
        Ok(Executed(ran))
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
            counted: CountedSet,
            #[serde(default)]
            unmapped: Unmapped,
        }
        let written = Written::deserialize(deserializer)?;
        let each = (written.unmapped.crates.values()).try_fold(0u64, |sum, &n| sum.checked_add(n));
        if each != Some(written.unmapped.count) {
            return Err(serde::de::Error::custom(
                "the unmapped symbols' count is not the sum of their crates' counts",
            ));
        }
        let mut table = FunctionTable {
            functions: Vec::with_capacity(written.functions.len().min(1 << 16)),
            counted: written.counted,
            unmapped: written.unmapped,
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
pub(crate) mod tests;
