//! The source model (design §4 P4): every item of the code the `nakkash`
//! binary is built from, with the lines it spans and the names it uses, so a
//! change between two trees can be judged item by item.
//!
//! - [`crates`]: the crates of the binary's dependency closure that live in
//!   the tree, read from `cargo metadata`;
//! - [`items`]: the items of each crate, found by walking its module tree as
//!   the compiler does;
//! - [`names`]: what an item's tokens say: their digest without doc
//!   comments, the identifiers they name, and the files they include;
//! - [`cfg`](mod@cfg): the `cfg` predicates items are compiled under, and what they
//!   say on the platform a record was drawn on.
//!
//! The model is conservative. Whatever it cannot see into, such as a macro
//! invoked where items go or Rust read with `include!`, is listed in
//! [`SourceIndex::unmodelled`] with its reason, never dropped, so a change to
//! it can redraw every frame.

use std::collections::BTreeSet;
use std::fmt;

use nakkash_engine::record::Hex128;
use serde::{Deserialize, Serialize};

pub use self::cfg::Cfg;
pub use crate::rules::{ItemPath, RepoPath};

pub mod cfg;
pub mod crates;
pub mod items;
pub mod names;

/// Every item of the crates indexed, and what the model could not see into.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SourceIndex {
    /// The items, crate by crate, module by module, in source order.
    pub items: Vec<Item>,
    /// The files that `include_str!`, `include_bytes!` and `include!` read,
    /// with the item that reads each.
    pub includes: Vec<Includes>,
    /// What the model could not see into, with why.
    pub unmodelled: Vec<Unmodelled>,
    /// Every module read, the crate roots included, with its declaration.
    pub modules: Vec<ModuleDecl>,
    /// Every Rust file of a module tree that was read, including one whose
    /// own `#![cfg(test)]` leaves its items out.
    pub files: BTreeSet<RepoPath>,
    /// The files of modules left out as test code (`#[cfg(test)] mod x;`),
    /// which are not read.
    pub test_files: BTreeSet<RepoPath>,
}

/// Names one item of an index: its path, the header of the impl it is in,
/// and which of the items with that path and header it is, in source order.
///
/// Two items share a path where the rules' paths cannot tell them apart:
/// two `impl` blocks of one type, `use` lines (which have no name of their
/// own), or one function defined once per platform under `cfg`. The header
/// and the count tell them apart, so a key names one item.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct ItemKey {
    /// The item's path, in the fields the rules match.
    pub path: ItemPath,
    /// For an impl and the items in it, the impl's header as its tokens
    /// spell it, such as `impl < T > From < T > for Wrapper < T >`.
    pub header: Option<String>,
    /// How many items with the same path and header come before it.
    pub nth: u32,
}

impl fmt::Display for ItemKey {
    /// The path, then the header and the count where they tell it apart.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.path)?;
        if let Some(header) = &self.header {
            write!(f, " in `{header}`")?;
        }
        match self.nth {
            0 => Ok(()),
            nth => write!(f, " (#{})", nth + 1),
        }
    }
}

/// One item of a crate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    /// Which item it is.
    pub key: ItemKey,
    /// What sort of item it is.
    pub kind: ItemKind,
    /// The file it is written in.
    pub file: RepoPath,
    /// Its first and last line, its attributes and doc comments included.
    pub lines: (u32, u32),
    /// The strongest `cfg` it is compiled under, its modules', impl's or
    /// trait's included; none when it is compiled in every build.
    pub cfg: Option<CfgKind>,
    /// The `cfg` predicates it is compiled under, its modules', impl's or
    /// trait's included: it is compiled when all of them hold.
    pub conditions: Vec<Cfg>,
    /// The predicates of the `cfg_attr`s on it and around it, which choose
    /// its attributes.
    pub attr_conditions: Vec<Cfg>,
    /// The digest of its tokens without doc attributes. An impl's or a
    /// trait's covers its header and attributes; its items are items of
    /// their own.
    pub tokens: TokenDigest,
    /// The digest of its tokens as [`Item::tokens`], with every visibility
    /// in them made private: equal on both sides of a change of who may
    /// name it alone.
    pub bare: TokenDigest,
    /// For a function, the digest of its signature and attributes without
    /// doc attributes, so a change to its body alone can be told apart.
    pub signature: Option<TokenDigest>,
    /// Every identifier in its signature, body and attributes, and in the
    /// format strings of the macros it invokes. An item of an impl or a
    /// trait also names what that impl's or trait's header names, since its
    /// `Self` is that type.
    pub names: BTreeSet<Ident>,
    /// The names it declares, and the fields it holds.
    pub declares: Declares,
}

/// The names an item declares, which code naming them may depend on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Declares {
    /// Its own name; an enum's variants; the names a `use` binds; an
    /// impl's self type and trait.
    pub names: BTreeSet<Ident>,
    /// The named fields of a struct, a union or an enum's variants.
    pub fields: BTreeSet<Ident>,
    /// The modules a `use` imports every name of (`*`), which binds names
    /// it does not spell: each by its path as written (`["crate", "fast"]`,
    /// `["super"]`).
    pub globs: BTreeSet<Vec<String>>,
}

impl Declares {
    /// An item's own name, alone.
    pub fn named(ident: &syn::Ident) -> Declares {
        Declares {
            names: BTreeSet::from([Ident::new(ident.to_string())]),
            ..Declares::default()
        }
    }
}

/// A module's declaration: `mod name;` with its attributes, and the inner
/// attributes of its file. A module whose declaration changes may be
/// compiled under another `cfg` or from another file, which no item of it
/// shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModuleDecl {
    /// The module: its parent's path and its own name (none for a crate's
    /// root), told apart from items by the header `mod`.
    pub key: ItemKey,
    /// The file it is declared in; a crate root's own file.
    pub file: RepoPath,
    /// Its declaration's lines.
    pub lines: (u32, u32),
    /// The strongest `cfg` it is compiled under.
    pub cfg: Option<CfgKind>,
    /// The `cfg` predicates it is compiled under.
    pub conditions: Vec<Cfg>,
    /// The digest of its declaration without doc attributes.
    pub declared: TokenDigest,
    /// The digest of its declaration as [`ModuleDecl::declared`], its
    /// visibility made private.
    pub bare: TokenDigest,
    /// The digest of its file's inner attributes without doc attributes.
    pub inner: TokenDigest,
}

/// The sorts of item the model records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// A function or method, with or without a body.
    Fn,
    /// A `const fn`, which may run while compiling.
    ConstFn,
    /// A `const`, or an associated one.
    Const,
    /// A `static`.
    Static,
    /// A `struct`.
    Struct,
    /// An `enum`.
    Enum,
    /// A `union`.
    Union,
    /// A type alias, or an associated type.
    Type,
    /// A trait's header; its items are items of their own.
    Trait,
    /// An impl's header; its items are items of their own.
    Impl,
    /// A `use` line.
    Use,
    /// A `macro_rules!` definition.
    MacroRules,
    /// An `extern crate`.
    ExternCrate,
}

/// What sort of `cfg` an item is compiled under, weakest first: a `cfg` of
/// several sorts is the strongest of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CfgKind {
    /// Only options of the build that are not the machine's, such as
    /// `debug_assertions`.
    Other,
    /// A Cargo feature.
    Feature,
    /// Any other option, which may select code by platform: `target_os`,
    /// `unix`, or one a build script sets.
    Platform,
}

/// The digest of an item's tokens: [`nakkash_hash`]'s content hash of each
/// token's kind and text, so it is the same in every run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct TokenDigest(pub Hex128);

/// One identifier as written, without the `r#` of a raw one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Ident(String);

impl Ident {
    /// The identifier as a [`proc_macro2::Ident`] prints it, without `r#`.
    pub fn new(text: impl Into<String>) -> Ident {
        let text = text.into();
        match text.strip_prefix("r#") {
            Some(raw) => Ident(raw.to_owned()),
            None => Ident(text),
        }
    }

    /// The identifier.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Ident {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A file an item reads while it is compiled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Includes {
    /// The item that reads it: an [`Item`]'s key, or an
    /// [`Unmodelled`]'s.
    pub item: ItemKey,
    /// The file.
    pub file: RepoPath,
    /// The macro that reads it.
    pub kind: IncludeKind,
}

/// The macros that read a file while compiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IncludeKind {
    /// `include_str!`: the file's text.
    Str,
    /// `include_bytes!`: the file's bytes.
    Bytes,
    /// `include!`: the file's Rust.
    Rust,
}

/// Code the model cannot see into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unmodelled {
    /// Its own key where it stands for items (a macro invoked where items
    /// go, a module's file), else the key of the item it is in.
    pub key: ItemKey,
    /// Why the model cannot see into it.
    pub reason: Reason,
    /// The file it is written in.
    pub file: RepoPath,
    /// Its first and last line.
    pub lines: (u32, u32),
    /// The strongest `cfg` it is compiled under.
    pub cfg: Option<CfgKind>,
    /// The `cfg` predicates it is compiled under.
    pub conditions: Vec<Cfg>,
    /// The digest of its tokens without doc attributes (of the item it is
    /// in, when it is inside one).
    pub tokens: TokenDigest,
    /// The identifiers its tokens name.
    pub names: BTreeSet<Ident>,
}

/// Why the model cannot see into some code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// A macro invoked where items go: the items it expands to are unknown.
    ItemMacro,
    /// `include!`: Rust read from another file, whose items and names are
    /// not the model's (its identifiers are added to the item's names).
    IncludeRust,
    /// An include whose file is not a string literal, such as
    /// `include_str!(concat!(…))`.
    ComputedInclude,
    /// A module's or an include's file outside the tree.
    OutsideTree,
    /// A `mod` whose file does not exist, such as one generated while
    /// building.
    MissingModule,
    /// An `extern` block: functions and statics defined elsewhere.
    ForeignItems,
    /// Syntax the parser keeps as tokens only, or an item of a sort the
    /// model does not know.
    OtherSyntax,
    /// An item inside a body that acts outside it: an `impl`, a
    /// `macro_rules!`, an item with a linker attribute (`#[no_mangle]`,
    /// `#[export_name]`, `#[link_section]`, `#[used]`,
    /// `#[global_allocator]`), or a macro call that may expand to one. The frames it reaches
    /// are not those that run the body.
    NestedItem,
    /// An item the linker or the runtime reaches without a name: a
    /// `#[used]` or `#[link_section]` static, a `#[global_allocator]`.
    LinkedItem,
}

#[cfg(test)]
#[path = "../../tests/unit/source/mod.rs"]
pub(crate) mod tests;
