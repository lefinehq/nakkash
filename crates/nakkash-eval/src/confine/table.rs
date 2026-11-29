//! What a candidate may write inside a region, as data compiled into the
//! evaluator ([`TABLE`], `crates/nakkash-eval/confine.toml`): the kinds of
//! item a region may hold, the identifiers it may not name, and the only
//! macros and attributes it may use. A pinned evaluator carries the table,
//! so a candidate cannot change it.

use std::collections::BTreeMap;
use std::str::FromStr;

use nakkash_format::{Diagnostic, Kind, Place, Result};
use proc_macro2::{TokenStream, TokenTree};
use serde::{Deserialize, Serialize};

/// The table's text, compiled in.
pub const TABLE: &str = include_str!("../../confine.toml");

/// The table's file, as diagnostics name it.
const FILE: &str = "crates/nakkash-eval/confine.toml";

/// What a region may hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    /// The kinds of item a region may hold.
    pub kinds: Vec<RegionKind>,
    /// Identifiers no region may hold anywhere in its tokens.
    pub refused: Vec<Word>,
    /// Words no macro's arguments may hold: they would write items.
    pub in_macros: Vec<Word>,
    /// The only attributes a region may carry.
    pub attributes: Vec<SimplePath>,
    /// Methods and functions no region may call, by their last segment:
    /// they take or turn into an address.
    pub methods: Vec<Word>,
    /// The methods a region may call beyond those the base region calls:
    /// pure ones of the standard library.
    pub pure: Vec<Word>,
    /// Name prefixes of pure methods (`saturating_`).
    pub prefixes: Vec<Word>,
    /// Methods of [`Table::pure`] a region may call only with this many
    /// arguments: with another count they are another type's.
    pub arities: BTreeMap<Word, usize>,
    /// The methods and functions, by a path's last segment, that call the
    /// callable they take last and never hand it back.
    pub callers: Vec<Word>,
    /// The prelude's unit values a region may write as a value.
    pub units: Vec<Word>,
    /// The only lint tools whose lints `allow` and `expect` may name.
    pub lints: Vec<Word>,
    /// The largest array length or repeat count a region may write.
    pub length_cap: u64,
    /// Names of the language and its prelude a region may use alone, or as
    /// the head of a two-segment path.
    pub prelude: Vec<Word>,
    /// The roots of the standard paths.
    pub roots: Vec<Word>,
    /// The paths under a root a region may name, each with what follows it.
    pub standard: Vec<SimplePath>,
    /// The only macros a region may invoke, with the form their arguments
    /// are read in.
    pub macros: BTreeMap<SimplePath, MacroForm>,
}

/// The form a macro's arguments are read in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacroForm {
    /// Expressions separated by commas, a format string's included.
    Arguments,
    /// Those, or `value; count`.
    List,
    /// An expression, a pattern and an optional `if` guard.
    Pattern,
}

/// The sorts of item a region's text may hold, as the table names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionKind {
    /// A function or method.
    Fn,
    /// A `const fn`, which may run while compiling.
    ConstFn,
    /// An `async fn`.
    AsyncFn,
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
    /// A trait.
    Trait,
    /// A trait alias.
    TraitAlias,
    /// An impl.
    Impl,
    /// A `use` line.
    Use,
    /// A module.
    Mod,
    /// A macro invoked where items go, `macro_rules!` included.
    Macro,
    /// An `extern crate`.
    ExternCrate,
    /// An `extern` block.
    Foreign,
    /// Syntax the parser keeps as tokens only.
    Other,
}

impl RegionKind {
    /// How a refusal names an item of this kind.
    pub fn named(self) -> &'static str {
        match self {
            RegionKind::Fn => "a fn",
            RegionKind::ConstFn => "a const fn",
            RegionKind::AsyncFn => "an async fn",
            RegionKind::Const => "a const",
            RegionKind::Static => "a static",
            RegionKind::Struct => "a struct",
            RegionKind::Enum => "an enum",
            RegionKind::Union => "a union",
            RegionKind::Type => "a type alias",
            RegionKind::Trait => "a trait",
            RegionKind::TraitAlias => "a trait alias",
            RegionKind::Impl => "an impl",
            RegionKind::Use => "a use line",
            RegionKind::Mod => "a module",
            RegionKind::Macro => "an item macro",
            RegionKind::ExternCrate => "an extern crate",
            RegionKind::Foreign => "an extern block",
            RegionKind::Other => "syntax the parser keeps as tokens",
        }
    }
}

/// One identifier, a keyword or not, as one token spells it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Word(String);

impl Word {
    /// The identifier.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The one form a [`Word`] takes.
const WORD: &str = "one identifier or keyword, such as `static`";

impl TryFrom<String> for Word {
    type Error = Diagnostic;

    fn try_from(text: String) -> Result<Word> {
        let refuse = || {
            Diagnostic::new(Kind::Invalid, format!("`{text}` is not one identifier")).expected(WORD)
        };
        let tokens = TokenStream::from_str(&text).map_err(|_| refuse())?;
        let mut tokens = tokens.into_iter();
        match (tokens.next(), tokens.next()) {
            (Some(TokenTree::Ident(ident)), None) if ident == text => Ok(Word(text)),
            _ => Err(refuse()),
        }
    }
}

impl From<Word> for String {
    fn from(word: Word) -> String {
        word.0
    }
}

/// A path of identifiers joined by `::`, with no leading `::` and no
/// generic arguments, such as `rustfmt::skip`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SimplePath(Vec<String>);

/// The one form a [`SimplePath`] takes.
const SIMPLE_PATH: &str = "identifiers joined by `::`, such as `assert` or `rustfmt::skip`";

impl SimplePath {
    /// The path's identifiers, as `path`'s segments spell them; none when
    /// it has a leading `::` or generic arguments.
    pub fn of(path: &syn::Path) -> Option<SimplePath> {
        if path.leading_colon.is_some() {
            return None;
        }
        (path.segments.iter())
            .map(|segment| match segment.arguments {
                syn::PathArguments::None => Some(segment.ident.to_string()),
                _ => None,
            })
            .collect::<Option<Vec<String>>>()
            .map(SimplePath)
    }
}

impl SimplePath {
    /// The path's identifiers.
    pub fn segments(&self) -> &[String] {
        &self.0
    }

    /// The identifier of a path of one segment.
    pub fn single(&self) -> Option<&str> {
        match self.0.as_slice() {
            [one] => Some(one),
            _ => None,
        }
    }
}

impl std::fmt::Display for SimplePath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.join("::"))
    }
}

impl TryFrom<String> for SimplePath {
    type Error = Diagnostic;

    fn try_from(text: String) -> Result<SimplePath> {
        let refuse = || {
            Diagnostic::new(Kind::Invalid, format!("`{text}` is not a simple path"))
                .expected(SIMPLE_PATH)
        };
        let path: syn::Path = syn::parse_str(&text).map_err(|_| refuse())?;
        SimplePath::of(&path).ok_or_else(refuse)
    }
}

impl From<SimplePath> for String {
    fn from(path: SimplePath) -> String {
        path.0.join("::")
    }
}

impl Table {
    /// The table this evaluator was built with.
    ///
    /// # Errors
    /// As [`Table::parse`]; a test keeps the compiled table readable.
    pub fn compiled() -> Result<Table> {
        Table::parse(TABLE)
    }

    /// Reads a table from the text of a table file.
    ///
    /// # Errors
    /// An invalid diagnostic at `confine.toml` when the text is not a table
    /// of this form: a key it does not know or lacks, an item kind it does
    /// not know, or an entry that is not one identifier or a simple path.
    pub fn parse(text: &str) -> Result<Table> {
        toml::from_str(text).map_err(|e| {
            Diagnostic::new(Kind::Invalid, e.message().to_owned())
                .at(Place::other(FILE))
                .expected("a table as `crates/nakkash-eval/confine.toml` writes it")
        })
    }

    /// Whether `word` is a name no region may hold.
    pub fn refuses(&self, word: &str) -> bool {
        self.refused.iter().any(|refused| refused.as_str() == word)
    }

    /// The form of the macro at `path`, when the table lets a region invoke
    /// it.
    pub fn macro_form(&self, path: &SimplePath) -> Option<MacroForm> {
        self.macros.get(path).copied()
    }

    /// Whether `words` holds `word`.
    pub fn holds(words: &[Word], word: &str) -> bool {
        words.iter().any(|w| w.as_str() == word)
    }

    /// Why a region may not call the method `name` with `arguments`
    /// arguments when the base region does not call it, if it may not:
    /// it is not in [`Table::pure`] and has none of [`Table::prefixes`],
    /// or [`Table::arities`] gives it another count.
    pub fn refuses_method(&self, name: &str, arguments: usize) -> Option<String> {
        let prefixed = (self.prefixes.iter())
            .any(|prefix| name.len() > prefix.as_str().len() && name.starts_with(prefix.as_str()));
        if !Table::holds(&self.pure, name) && !prefixed {
            return Some(format!(
                "the region calls the method `{name}`, which the base region does not call and the table does not list as pure"
            ));
        }
        let arity = (self.arities.iter()).find(|(word, _)| word.as_str() == name);
        match arity {
            Some((_, count)) if *count != arguments => Some(format!(
                "the region calls `{name}` with {arguments} argument(s); the base region does not call it, and the table's pure `{name}` takes {count}"
            )),
            _ => None,
        }
    }

    /// Whether `word` may not appear in a macro's arguments.
    pub fn refuses_in_macros(&self, word: &str) -> bool {
        self.in_macros
            .iter()
            .any(|refused| refused.as_str() == word)
    }
}
