//! The evaluator's rules (`rules.toml`, design §4 P4): what makes a run a
//! plain full run, what redraws every frame, what redraws nothing, what no
//! binary is built from, the run conditions a coverage record is taken
//! under, and what mutation runs edit.
//!
//! The file is compiled in ([`RULES`]), so a pinned evaluator carries its
//! rules and a candidate tree cannot change them. It is read with serde,
//! every table refusing keys it does not know. Each matcher is one variant
//! of a typed enum ([`Match`]), a table with one key, so there is no
//! pattern syntax to parse.

use std::fmt;
use std::num::NonZero;
use std::path::{Component, Path};

use nakkash_format::{Diagnostic, Kind, Place, Result};
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

/// The rules this evaluator was built with: `rules.toml` beside its
/// manifest.
pub const RULES: &str = include_str!("../rules.toml");

/// The name a rules file's diagnostics are placed at.
const FILE: &str = "rules.toml";

/// Every rule, in the order a change is judged by them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    /// What makes a run a plain full run: the reuse machinery itself
    /// (ruling G3), never trusted to judge its own change.
    pub plain: Vec<Match>,
    /// What every frame may depend on: a change here redraws every frame.
    pub global: Vec<Match>,
    /// Items that compute or print the measure from drawn pixels: a change
    /// to these alone redraws nothing.
    pub metric: Vec<Metric>,
    /// What no binary is built from: a change here adds nothing.
    pub ignore: Vec<Match>,
    /// What a change to a Cargo manifest may touch and redraw nothing.
    pub manifest: Manifest,
    /// The run conditions a coverage record is taken under, each once.
    pub condition: Vec<Condition>,
    /// What mutation runs edit, and how.
    pub mutate: Mutate,
}

/// One matcher: a table with one key, naming files, folders, an item or a
/// kind of code.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Match {
    /// A file, by its path from the tree's top folder.
    File(RepoPath),
    /// Every file under a folder, written with a trailing `/`.
    Under(Folder),
    /// Every file with an extension, written without its dot.
    Extension(Extension),
    /// A Rust item, or every item of an impl.
    Item(ItemPath),
    /// A kind of code, wherever it is.
    Kind(CodeKind),
}

/// One item of the measure: `{ item = { … } }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metric {
    /// The item.
    pub item: ItemPath,
}

/// A path from a tree's top folder to a file: relative, `/`-separated,
/// with no `.` or `..` part.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RepoPath(String);

/// The one form a [`RepoPath`] takes.
const REPO_PATH: &str =
    "a path from the tree's top folder, such as `crates/nakkash-hash/src/lib.rs`";

impl RepoPath {
    /// The path as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The path below `root`.
    pub fn under(&self, root: &Path) -> std::path::PathBuf {
        root.join(&self.0)
    }
}

impl TryFrom<String> for RepoPath {
    type Error = Diagnostic;

    fn try_from(text: String) -> Result<RepoPath> {
        let normal = Path::new(&text)
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        let plain = !text.is_empty() && !text.ends_with('/') && !text.contains('\\');
        match normal && plain && !text.contains("//") {
            true => Ok(RepoPath(text)),
            false => Err(Diagnostic::new(
                Kind::Invalid,
                format!("`{text}` is not a path from the tree's top folder"),
            )
            .expected(REPO_PATH)),
        }
    }
}

impl From<RepoPath> for String {
    fn from(path: RepoPath) -> String {
        path.0
    }
}

impl fmt::Display for RepoPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A folder from a tree's top folder, written with a trailing `/`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Folder(RepoPath);

impl Folder {
    /// The folder's path, without its trailing `/`.
    pub fn path(&self) -> &RepoPath {
        &self.0
    }
}

impl TryFrom<String> for Folder {
    type Error = Diagnostic;

    fn try_from(text: String) -> Result<Folder> {
        let refuse = || {
            Diagnostic::new(
                Kind::Invalid,
                format!("`{text}` is not a folder from the tree's top folder"),
            )
            .expected("a folder from the tree's top folder with a trailing `/`, such as `docs/`")
        };
        let inner = text.strip_suffix('/').ok_or_else(refuse)?;
        RepoPath::try_from(inner.to_owned())
            .map(Folder)
            .map_err(|_| refuse())
    }
}

impl From<Folder> for String {
    fn from(folder: Folder) -> String {
        format!("{}/", folder.0)
    }
}

/// A file extension, written without its dot, such as `md`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Extension(String);

impl Extension {
    /// The extension, without its dot.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Extension {
    type Error = Diagnostic;

    fn try_from(text: String) -> Result<Extension> {
        match !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric()) {
            true => Ok(Extension(text)),
            false => Err(Diagnostic::new(
                Kind::Invalid,
                format!("`{text}` is not a file extension"),
            )
            .expected("letters and digits without a dot, such as `md`")),
        }
    }
}

impl From<Extension> for String {
    fn from(extension: Extension) -> String {
        extension.0
    }
}

/// A Rust item by where it is declared: its crate, its module path, and
/// its name, the self type of an inherent or trait impl, or both (a method
/// of that impl). An impl without a name stands for every item in it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "RawItemPath", into = "RawItemPath")]
pub struct ItemPath {
    /// The crate, as Rust names it, such as `nakkash_engine`.
    pub krate: String,
    /// The modules from the crate's root, outermost first.
    pub module: Vec<String>,
    /// The self type of the impl the item is in, or that is the item.
    pub impl_of: Option<String>,
    /// With `impl_of`, the trait that impl implements.
    pub trait_of: Option<String>,
    /// The item's name; none for a whole impl.
    pub name: Option<String>,
}

/// An [`ItemPath`] as `rules.toml` writes it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawItemPath {
    #[serde(rename = "crate")]
    krate: String,
    module: Vec<String>,
    #[serde(rename = "impl", default, skip_serializing_if = "Option::is_none")]
    impl_of: Option<String>,
    #[serde(rename = "trait", default, skip_serializing_if = "Option::is_none")]
    trait_of: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

/// The one form an [`ItemPath`] takes.
const ITEM_PATH: &str = "`{ crate = \"nakkash_engine\", module = [\"diff\"], name = \"content\" }`, with `impl = \"Type\"` for an impl's items and `trait = \"Trait\"` beside it for a trait impl";

/// Whether `text` is one Rust identifier.
fn is_ident(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

impl TryFrom<RawItemPath> for ItemPath {
    type Error = Diagnostic;

    fn try_from(raw: RawItemPath) -> Result<ItemPath> {
        let names = [
            Some(&raw.krate),
            raw.impl_of.as_ref(),
            raw.trait_of.as_ref(),
            raw.name.as_ref(),
        ];
        let bad = (raw.module.iter().map(Some).chain(names))
            .flatten()
            .find(|name| !is_ident(name));
        let refuse = |message: String| Diagnostic::new(Kind::Invalid, message).expected(ITEM_PATH);
        if let Some(name) = bad {
            return Err(refuse(format!("`{name}` is not a Rust identifier")));
        }
        match (&raw.impl_of, &raw.trait_of, &raw.name) {
            (None, _, None) => Err(refuse(format!(
                "the item in `{}` names neither an item nor an impl",
                raw.krate
            ))),
            (None, Some(name), _) => Err(refuse(format!(
                "the trait `{name}` is named without the impl's self type"
            ))),
            _ => Ok(ItemPath {
                krate: raw.krate,
                module: raw.module,
                impl_of: raw.impl_of,
                trait_of: raw.trait_of,
                name: raw.name,
            }),
        }
    }
}

impl From<ItemPath> for RawItemPath {
    fn from(item: ItemPath) -> RawItemPath {
        RawItemPath {
            krate: item.krate,
            module: item.module,
            impl_of: item.impl_of,
            trait_of: item.trait_of,
            name: item.name,
        }
    }
}

impl fmt::Display for ItemPath {
    /// `crate::module::impl Type for Trait::name`, as far as it is named.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.krate)?;
        for module in &self.module {
            write!(f, "::{module}")?;
        }
        if let Some(of) = &self.impl_of {
            write!(f, "::impl {of}")?;
        }
        if let Some(name) = &self.trait_of {
            write!(f, " for {name}")?;
        }
        if let Some(name) = &self.name {
            write!(f, "::{name}")?;
        }
        Ok(())
    }
}

/// A kind of code that may reach every frame, wherever it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeKind {
    /// A `macro_rules!` definition: what it expands to is not an item of
    /// its own.
    MacroRules,
    /// A procedural macro crate.
    ProcMacro,
    /// A build script, `build.rs`.
    BuildScript,
    /// An item under a `cfg` of the platform: what is compiled differs by
    /// machine.
    PlatformCfg,
    /// A Cargo manifest, `Cargo.toml`, anywhere: any change but to its
    /// harmless package keys ([`Rules::manifest`]).
    Manifest,
}

/// The keys of a manifest's `[package]` or `[workspace.package]` whose
/// change leaves every frame as it was; a change to any other part of a
/// manifest may change the code built ([`CodeKind::Manifest`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// The package keys that are words about the package, not what is
    /// built.
    pub harmless: Vec<PackageKey>,
}

/// A key of a manifest's `[package]` or `[workspace.package]` that only
/// describes the package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PackageKey {
    /// `description`.
    Description,
    /// `readme`.
    Readme,
    /// `keywords`.
    Keywords,
    /// `categories`.
    Categories,
    /// `repository`.
    Repository,
    /// `homepage`.
    Homepage,
    /// `documentation`.
    Documentation,
    /// `authors`.
    Authors,
    /// `license`.
    License,
    /// `license-file`.
    LicenseFile,
}

impl PackageKey {
    /// The key as a manifest writes it.
    pub fn name(self) -> &'static str {
        match self {
            PackageKey::Description => "description",
            PackageKey::Readme => "readme",
            PackageKey::Keywords => "keywords",
            PackageKey::Categories => "categories",
            PackageKey::Repository => "repository",
            PackageKey::Homepage => "homepage",
            PackageKey::Documentation => "documentation",
            PackageKey::Authors => "authors",
            PackageKey::License => "license",
            PackageKey::LicenseFile => "license-file",
        }
    }

    /// The variable cargo hands the key's value to the compiler in, if
    /// any: code reading it would be built from the key, so a test keeps
    /// the tree's code from naming it.
    pub fn compiler_variable(self) -> Option<&'static str> {
        match self {
            PackageKey::Description => Some("CARGO_PKG_DESCRIPTION"),
            PackageKey::Readme => Some("CARGO_PKG_README"),
            PackageKey::Repository => Some("CARGO_PKG_REPOSITORY"),
            PackageKey::Homepage => Some("CARGO_PKG_HOMEPAGE"),
            PackageKey::Authors => Some("CARGO_PKG_AUTHORS"),
            PackageKey::License => Some("CARGO_PKG_LICENSE"),
            PackageKey::LicenseFile => Some("CARGO_PKG_LICENSE_FILE"),
            PackageKey::Keywords | PackageKey::Categories | PackageKey::Documentation => None,
        }
    }
}

/// One run condition: the threads and the memory budget a frame is drawn
/// with while its coverage is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    /// How many threads draw.
    pub threads: Threads,
    /// The memory budget.
    pub mem_mib: MemMib,
}

impl Condition {
    /// The thread count of this condition on a machine whose production
    /// count is `production`.
    pub fn thread_count(self, production: NonZero<usize>) -> NonZero<usize> {
        match self.threads {
            Threads::One => NonZero::<usize>::MIN,
            Threads::Production => production,
        }
    }
}

impl fmt::Display for Condition {
    /// `one/default`, `production/512`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let threads = match self.threads {
            Threads::One => "one",
            Threads::Production => "production",
        };
        match self.mem_mib {
            MemMib::Default => write!(f, "{threads}/default"),
            MemMib::Mib(mib) => write!(f, "{threads}/{mib}"),
        }
    }
}

/// The threads of a run condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Threads {
    /// One thread.
    One,
    /// The machine's production count (ruling G12).
    Production,
}

/// The memory budget of a run condition: the binary's default, or a cap in
/// MiB (`--mem-mib`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MemMib {
    /// The binary's default budget: `"default"`.
    Default,
    /// A cap of this many MiB: a positive whole number.
    Mib(NonZero<u64>),
}

impl Serialize for MemMib {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        match self {
            MemMib::Default => serializer.serialize_str("default"),
            MemMib::Mib(mib) => serializer.serialize_u64(mib.get()),
        }
    }
}

impl<'de> Deserialize<'de> for MemMib {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<MemMib, D::Error> {
        deserializer.deserialize_any(MemMibVisitor)
    }
}

/// Reads a [`MemMib`]: `"default"` or a positive whole number.
struct MemMibVisitor;

impl Visitor<'_> for MemMibVisitor {
    type Value = MemMib;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("\"default\" or a positive whole number of MiB")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> std::result::Result<MemMib, E> {
        match text {
            "default" => Ok(MemMib::Default),
            _ => Err(E::invalid_value(de::Unexpected::Str(text), &self)),
        }
    }

    fn visit_u64<E: de::Error>(self, mib: u64) -> std::result::Result<MemMib, E> {
        NonZero::new(mib)
            .map(MemMib::Mib)
            .ok_or_else(|| E::invalid_value(de::Unexpected::Unsigned(mib), &self))
    }

    fn visit_i64<E: de::Error>(self, mib: i64) -> std::result::Result<MemMib, E> {
        u64::try_from(mib)
            .map_err(|_| E::invalid_value(de::Unexpected::Signed(mib), &self))
            .and_then(|mib| self.visit_u64(mib))
    }
}

/// What mutation runs edit, and how.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mutate {
    /// The crates mutations are made in, by package name.
    pub crates: Vec<String>,
    /// The operators mutations are made with.
    pub operators: Vec<Operator>,
}

/// A mutation operator (Plan B Task 15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Operator {
    /// An integer ± 1, a float × (1 + 2⁻²⁰).
    Literal,
    /// `<` ↔ `<=`, `>` ↔ `>=`, `==` ↔ `!=`.
    Compare,
    /// `+` ↔ `-`, `*` ↔ `/`.
    Arith,
    /// Two adjacent arguments swapped.
    SwapArgs,
    /// An expression statement or assignment deleted.
    DeleteStmt,
    /// A new inherent method named after a trait method called on the type.
    Shadow,
    /// A literal inside a `const fn`, `const` or `static`.
    ConstEval,
    /// One element of a `const` or `static` array.
    Table,
    /// A trait method the impl took from the trait, defined in the impl:
    /// `lt` of a `PartialOrd`, `fold` of an `Iterator`.
    Override,
    /// A trait import moved to another trait of the same name in the crate.
    Import,
    /// A shadowing method as [`Operator::Shadow`] writes it, written by a
    /// `macro_rules!` inside a method's body.
    MacroImpl,
}

impl Rules {
    /// The rules this evaluator was built with.
    ///
    /// # Errors
    /// As [`Rules::parse`]; a test keeps the compiled rules readable.
    pub fn compiled() -> Result<Rules> {
        Rules::parse(RULES)
    }

    /// Reads rules from the text of a rules file.
    ///
    /// # Errors
    /// An invalid diagnostic at `rules.toml` when the text is not rules of
    /// this form: a key it does not know or lacks, a matcher of another
    /// form or with more than one key, a value of another form, no run
    /// condition, or one named twice.
    pub fn parse(text: &str) -> Result<Rules> {
        let rules: Rules = toml::from_str(text).map_err(|e| {
            Diagnostic::new(Kind::Invalid, e.message().to_owned())
                .at(Place::other(position(FILE, text, e.span())))
                .expected("rules as `crates/nakkash-eval/rules.toml` writes them")
        })?;
        let mut seen = Vec::with_capacity(rules.condition.len());
        for condition in &rules.condition {
            if seen.contains(condition) {
                return Err(Diagnostic::new(
                    Kind::Invalid,
                    format!("the run condition `{condition}` is named twice"),
                )
                .at(Place::other(FILE))
                .expected("each run condition once"));
            }
            seen.push(*condition);
        }
        match seen.is_empty() {
            true => Err(Diagnostic::new(Kind::Invalid, "no run condition is named")
                .at(Place::other(FILE))
                .expected("at least one `[[condition]]`")),
            false => Ok(rules),
        }
    }
}

/// `file:line:column` of the start of `span` in `text`, or `file` alone
/// without a span.
fn position(file: &str, text: &str, span: Option<std::ops::Range<usize>>) -> String {
    let Some(span) = span else {
        return file.to_owned();
    };
    let before = text.get(..span.start).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let column = before
        .rfind('\n')
        .map_or(before.len(), |at| before.len() - at - 1)
        + 1;
    format!("{file}:{line}:{column}")
}

#[cfg(test)]
#[path = "../tests/unit/rules.rs"]
mod tests;
