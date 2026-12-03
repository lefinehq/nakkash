//! The compiled code (D106): a build's machine code and data, cut into
//! atoms and digested, so the base's and the candidate's can be compared
//! symbol by symbol, and what changed mapped to the frames that ran it.
//!
//! - [`table`]: how both trees are built and how sections are read
//!   (`compiled.toml`, compiled in);
//! - [`recipe`]: the build itself, and [`wrapper`], the compiler wrapper it
//!   runs every compilation through;
//! - [`link`]: the link line the build prints, read for its inputs and its
//!   flags;
//! - [`read`]: the inputs' objects, cut into atoms;
//! - [`names`]: a symbol's name as two builds share it;
//! - [`digest`]: each atom's digest, from its bytes and what it points at;
//! - [`diff`]: the atoms of the base that differ in the candidate, and the
//!   functions of the coverage that reach them;
//! - [`flags`]: the flag build's coverage (D109): each flag's atom, and what
//!   a change between two flag builds reaches.
//!
//! **Why it is exact.** Both trees are compiled by one recipe that keeps
//! every setting that gives code its meaning (debug assertions, overflow
//! checks, the panic strategy, features, the target) and turns off what
//! moves code without changing it (optimisation, so nothing is inlined but
//! `#[inline(always)]`; codegen units; debug information). A frame's
//! process runs the base's code from `main` on; until it first runs code
//! that differs in the candidate, the two processes do the same thing, as
//! an atom whose digest is equal holds the same instructions pointing at
//! the same names and the same data. So a frame can draw otherwise only if
//! it runs a changed atom, or reads a changed atom of data through code
//! that points at it; since a pointer to data is part of the digest of the
//! code that holds it, a changed literal or table changes that code too.
//! The binaries that draw are other builds of the same trees: a faithful
//! compilation of code that behaves alike behaves alike, whatever it was
//! optimised by. A changed atom whose function the coverage names selects
//! the frames that ran it: a frame that enters its code entered that
//! function, and the coverage counts a function wherever its code ran,
//! inlined or not. A changed atom the coverage does not name (another
//! crate's generic, a derived impl, a drop, a constant) is reached only
//! through what points at it, so the frames that ran the nearest named
//! functions pointing at it, transitively, are selected; an atom that
//! nothing points at runs only if a root of the program does (its entry,
//! or a table the loader or runtime reads), and reaching one redraws every
//! frame. The toolchain, the link's flags and the roots must be the same,
//! and nothing may be unreadable, or every frame is redrawn.

pub mod diff;
pub mod digest;
pub mod flags;
pub mod link;
pub mod names;
pub mod read;
pub mod recipe;
pub mod table;
pub mod wrapper;

use std::fs;
use std::path::Path;

use nakkash_engine::record::Hex128;
use nakkash_format::{Diagnostic, Kind, Place, Result};
use serde::{Deserialize, Serialize};

pub use self::table::{Class, Table};
use crate::trees::Tree;

/// The form of a compiled file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CompiledSchema {
    /// The form this module writes.
    #[default]
    #[serde(rename = "nakkash.Compiled.1")]
    V1,
}

/// The tree a build was compiled from: its commit and the hash of its
/// changes from it, none when clean.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// The commit.
    pub commit: String,
    /// The hash of the tree's changes, none when clean.
    pub changes: Option<Hex128>,
}

/// One atom: a piece of a section from one symbol to the next.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Atom {
    /// Its symbols' stable names; none when the compiler made them all up.
    pub names: Vec<String>,
    /// What its section holds.
    pub class: Class,
    /// Its digest.
    pub digest: Hex128,
    /// The atoms it points at, by index.
    pub refs: Vec<u32>,
}

/// A build of a tree by the recipe, digested (`nakkash.Compiled.1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Compiled {
    /// The file's form.
    pub schema: CompiledSchema,
    /// The tree it was compiled from.
    pub source: Source,
    /// The toolchain, as `rustc -vV` names it.
    pub toolchain: String,
    /// The hash of the recipe's table.
    pub recipe: Hex128,
    /// The link's flags, its inputs left out and its folders named
    /// alike.
    pub link: Vec<String>,
    /// What could not be read, each with its place.
    pub unreadable: Vec<String>,
    /// Every atom of every input of the link.
    pub atoms: Vec<Atom>,
    /// The content hash of the linked binary ([`binary_hash`]), when the
    /// build copied it out (`compile --binary`). A flag build reports no
    /// commit of its own (the wrapper gives every compilation one value
    /// for the variables that name the build), so this is what ties a
    /// flag build's binary to the tree it was compiled from (D109).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary: Option<Hex128>,
}

/// The tag a linked binary's content hash is taken under.
const BINARY: &str = "nakkash.compiled.binary";

/// The bytes a binary is read in at a time while it is hashed.
const CHUNK: usize = 1 << 20;

/// The content hash of the binary at `path`, read a chunk at a time: what
/// a compiled file keeps of the binary its build linked
/// ([`Compiled::binary`]).
///
/// # Errors
/// An I/O diagnostic when the file cannot be read.
pub fn binary_hash(path: &Path) -> Result<Hex128> {
    use std::io::Read;
    let mut file = fs::File::open(path).map_err(|e| Diagnostic::io("open", path, &e))?;
    let mut hasher = nakkash_hash::ContentHasher::new(BINARY);
    let mut chunk = vec![0u8; CHUNK];
    loop {
        let read = file
            .read(&mut chunk)
            .map_err(|e| Diagnostic::io("read", path, &e))?;
        if read == 0 {
            return Ok(Hex128(hasher.finish()));
        }
        hasher.bytes(&chunk[..read]);
    }
}

/// The accepted form of a compiled file.
const EXPECTED: &str =
    "a compiled file written by `nakkash-eval compile`, `nakkash.Compiled.1` compressed with LZ4";

impl Compiled {
    /// Writes the build as the file at `path`, whole.
    ///
    /// # Errors
    /// An I/O diagnostic when it cannot be written.
    pub fn write(&self, path: &Path) -> Result<()> {
        let json = serde_json::to_vec(self).map_err(|e| {
            Diagnostic::new(Kind::Invalid, format!("cannot write it: {e}"))
                .at(Place::other(path.display().to_string()))
        })?;
        crate::cover::store::write_whole(path, &lz4_flex::compress_prepend_size(&json))
    }

    /// The build in the file at `path`.
    ///
    /// # Errors
    /// An I/O diagnostic when it cannot be read; an invalid one when it is
    /// not a compiled file.
    pub fn read(path: &Path) -> Result<Compiled> {
        let bytes = fs::read(path).map_err(|e| Diagnostic::io("read", path, &e))?;
        let invalid = |message: String| {
            Diagnostic::new(Kind::Invalid, message)
                .at(Place::other(path.display().to_string()))
                .expected(EXPECTED)
        };
        let json =
            lz4_flex::decompress_size_prepended(&bytes).map_err(|e| invalid(e.to_string()))?;
        serde_json::from_slice(&json).map_err(|e| invalid(e.to_string()))
    }

    /// Whether this build was compiled from `tree` as it is.
    ///
    /// # Errors
    /// An invalid diagnostic at the tree's top folder when it names another
    /// commit or other changes.
    pub fn of_tree(&self, tree: &Tree) -> Result<()> {
        let build = nakkash_engine::record::Build {
            commit: Some(self.source.commit.clone()),
            tree: self.source.changes,
            profile: String::new(),
        };
        tree.binary_matches(&build)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/compiled/mod.rs"]
mod tests;
