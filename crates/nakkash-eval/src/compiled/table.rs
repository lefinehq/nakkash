//! The comparison's table (`compiled.toml`): how both trees are built,
//! which symbols start the program, which names the compiler makes up, the
//! global rules the comparison decides instead, and what each section is.
//!
//! The file is compiled in ([`TABLE`]) and read with serde, every table
//! refusing keys it does not know.

use nakkash_format::{Diagnostic, Kind, Place, Result};
use serde::{Deserialize, Serialize};

use crate::change::Cause;
use crate::rules::Match;

/// The table this evaluator was built with: `compiled.toml` beside its
/// manifest.
pub const TABLE: &str = include_str!("../../compiled.toml");

/// The name the table's diagnostics are placed at.
const FILE: &str = "compiled.toml";

/// The whole table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    /// How both trees are built.
    pub recipe: Recipe,
    /// What the flag build changes of the recipe (D109).
    pub flags: Flags,
    /// The symbols the loader starts the program at.
    pub entries: Vec<String>,
    /// The prefixes of the names the compiler makes up for a local symbol.
    pub anonymous: Vec<String>,
    /// How far short of its target a place-relative relocation's addend
    /// may fall, in bytes.
    pub relative_reach: u64,
    /// What the comparison decides that the rules would redraw every frame
    /// for.
    pub sees: Sees,
    /// The sections the kind of their contents does not class rightly.
    pub sections: Sections,
}

/// The build both trees are compiled by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    /// The package of the binary.
    pub package: String,
    /// The binary.
    pub bin: String,
    /// The profile, whose meaning-bearing settings the build keeps.
    pub profile: String,
    /// The settings changed for the build (`--config`), each one that
    /// changes no behaviour.
    pub config: Vec<String>,
    /// The flags every crate is compiled with.
    pub rustflags: Vec<String>,
    /// The flags the binary's own crate is compiled with.
    pub rustc: Vec<String>,
    /// The variables that name the build, given one value in every
    /// compilation.
    pub same_env: Vec<String>,
}

/// What the flag build (D109) changes of [`Recipe`]: the trees built
/// optimised as they ship, with a flag in every block of every function
/// and a table of where each flag lies, so a coverage run knows which
/// atoms of this very build a frame ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flags {
    /// The settings changed for the build (`--config`), in place of the
    /// recipe's.
    pub config: Vec<String>,
    /// The flags every crate is compiled with, after the recipe's.
    pub rustflags: Vec<String>,
    /// The runtime's symbols that a library linked on its own may leave
    /// undefined, since only the binary defines them.
    pub undefined: Vec<String>,
}

/// What the comparison of the compiled code decides in place of a rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sees {
    /// The global rules whose effects are all compiled into the code.
    pub global: Vec<Match>,
    /// The findings of the source model whose effects are.
    pub causes: Vec<CauseKind>,
}

/// A kind of [`Cause`] the source model finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CauseKind {
    /// [`Cause::Unmodelled`].
    Unmodelled,
    /// [`Cause::Module`].
    Module,
    /// [`Cause::GlobImport`].
    GlobImport,
}

/// What a section holds, as the comparison reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    /// Machine code.
    Code,
    /// Data the code reads.
    Data,
    /// A table the loader or the runtime reads by itself: what it points
    /// at runs without the program's code calling it.
    Root,
    /// How to unwind through the code: made from it, read only while a
    /// panic unwinds.
    Unwind,
    /// Read by no running code.
    Skip,
}

/// The sections the kind of their contents does not class rightly, by
/// class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sections {
    /// Read by the loader or the runtime.
    pub root: Vec<SectionName>,
    /// Unwind tables.
    pub unwind: Vec<SectionName>,
    /// Read by no running code.
    pub skip: Vec<SectionName>,
}

/// A section, by its exact name or a prefix of it: a table with one key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionName {
    /// The section's exact name.
    Name(String),
    /// A prefix of the section's name.
    Prefix(String),
}

impl SectionName {
    /// Whether this names the section `name`.
    fn names(&self, name: &str) -> bool {
        match self {
            SectionName::Name(exact) => exact == name,
            SectionName::Prefix(prefix) => name.starts_with(prefix.as_str()),
        }
    }
}

impl Table {
    /// The table compiled into this evaluator.
    ///
    /// # Errors
    /// An invalid diagnostic at `compiled.toml` when it does not read.
    pub fn compiled() -> Result<Table> {
        Table::read(TABLE)
    }

    /// The table `text` holds.
    ///
    /// # Errors
    /// As [`Table::compiled`].
    pub fn read(text: &str) -> Result<Table> {
        let invalid = |message: String| {
            Diagnostic::new(Kind::Invalid, message)
                .at(Place::other(FILE))
                .expected("the comparison's table, as `compiled.toml` documents it")
        };
        toml::from_str(text).map_err(|e| invalid(e.to_string()))
    }

    /// The class of the section `name`, whose kind of contents the object
    /// reader calls `kind`: the class whose list names it, or the kind's.
    pub fn class(&self, name: &str, kind: object::SectionKind) -> Class {
        let lists = [
            (Class::Root, &self.sections.root),
            (Class::Unwind, &self.sections.unwind),
            (Class::Skip, &self.sections.skip),
        ];
        let named = lists
            .into_iter()
            .find(|(_, list)| list.iter().any(|at| at.names(name)));
        named.map_or_else(|| Class::of(kind), |(class, _)| class)
    }

    /// Whether `cause`, a finding of the source model, has all its effects
    /// in the compiled code.
    pub fn sees(&self, cause: &Cause) -> bool {
        match cause {
            Cause::Rule { rule, .. } => self.sees.global.contains(rule),
            Cause::Unmodelled { .. } => self.sees.causes.contains(&CauseKind::Unmodelled),
            Cause::Module { .. } => self.sees.causes.contains(&CauseKind::Module),
            Cause::GlobImport { .. } => self.sees.causes.contains(&CauseKind::GlobImport),
            Cause::Unclassified { .. } | Cause::Compiled { .. } => false,
        }
    }
}

impl Class {
    /// The class of a section by the kind of its contents alone: code,
    /// data, debug information skipped, and anything else a root, since
    /// the comparison cannot tell what reads it.
    pub fn of(kind: object::SectionKind) -> Class {
        use object::SectionKind as K;
        match kind {
            K::Text => Class::Code,
            K::Data
            | K::ReadOnlyData
            | K::ReadOnlyDataWithRel
            | K::ReadOnlyString
            | K::UninitializedData
            | K::Tls
            | K::UninitializedTls
            | K::TlsVariables => Class::Data,
            K::Debug | K::DebugString => Class::Skip,
            _ => Class::Root,
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/compiled/table.rs"]
mod tests;
