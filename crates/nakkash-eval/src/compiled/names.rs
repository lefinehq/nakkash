//! A symbol's name as two builds of the same code share it.
//!
//! A Rust symbol is mangled with its crate's disambiguator, which depends
//! on where the crate was built, so the base's and the candidate's builds,
//! and the coverage build, name the same function apart. Demangled without
//! hashes or disambiguators (the alternate form of `rustc-demangle`), they
//! name it alike: `<nakkash_raster::blur::Blur>::apply::<f32>`, a closure as
//! `…::{closure#0}`. Any other global symbol keeps its name, which the link
//! resolves. A local symbol whose name the compiler made up ([`Table`]'s
//! anonymous prefixes) has no name worth keeping: it is known by what it
//! holds. The base's and the candidate's atoms are compared by [`key`].
//!
//! A local symbol is resolved by the link within its own object: two
//! objects may each hold a copy of one function (a generic or an inline
//! function of another crate, made where it is used), and each object's
//! code runs its own. Its key is qualified by its object ([`local`],
//! [`unit()`]), so each copy is compared with the same object's copy in the
//! other build.

use winnow::Parser;
use winnow::combinator::{alt, not, repeat, terminated};
use winnow::token::{any, one_of, take_while};

use super::table::Table;
use nakkash_profile::symbol::without_instantiating;

/// What joins a local symbol's key to its object's name.
pub const IN: &str = " in ";

/// What a symbol's name says of it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Name {
    /// A name two builds share: the demangled Rust path, or the symbol.
    Stable(String),
    /// A name the compiler made up: what it names is known by its content.
    Anonymous,
}

/// The name a symbol written `raw` goes by, local or global as `local`
/// says, under the anonymous prefixes of `table`.
pub fn name(raw: &str, local: bool, table: &Table) -> Name {
    if let Ok(demangled) = rustc_demangle::try_demangle(raw) {
        return Name::Stable(format!("{demangled:#}"));
    }
    let made_up = table
        .anonymous
        .iter()
        .any(|prefix| raw.starts_with(prefix.as_str()));
    match local && (made_up || raw.is_empty()) {
        true => Name::Anonymous,
        false => Name::Stable(raw.to_owned()),
    }
}

/// The key a symbol written `raw` is compared under, between the base's
/// build and the candidate's: a v0 symbol without the crate that
/// instantiated it ([`without_instantiating`]), since which crate makes a
/// generic's copy moves with the crate graph while the copy stays the
/// same; any other symbol as it is.
pub fn key(raw: &str) -> String {
    without_instantiating(raw).unwrap_or_else(|_| raw.to_owned())
}

/// The key of a local symbol whose key is `key`, in the object `unit`
/// names.
pub fn local(key: &str, unit: &str) -> String {
    format!("{key}{IN}{unit}")
}

/// The name of an object, the same in every build of it: its file's or
/// archive member's name with the hashes Cargo and the compiler write in
/// it (a crate's `-0123456789abcdef`, a codegen unit's
/// `.0123456789abcdef-cgu`) written as `#`.
pub fn unit(name: &str) -> String {
    let hash = (
        one_of(['-', '.']),
        take_while(16, |c: char| c.is_ascii_hexdigit()),
    )
        .map(|(separator, _): (char, &str)| format!("{separator}#"));
    let mut pieces = repeat(
        0..,
        alt((
            terminated(hash, not(one_of(|c: char| c.is_ascii_hexdigit()))),
            any.map(String::from),
        )),
    );
    let mut input = name;
    let pieces: winnow::Result<Vec<String>> = pieces.parse_next(&mut input);
    pieces.map_or_else(|_| name.to_owned(), |pieces| pieces.concat())
}

/// A key without the object a local symbol's ([`local`]) names: what
/// code that points at it holds, the same in every object, since the
/// atom pointed at is compared under its own key.
pub fn stem(key: &str) -> &str {
    key.split_once(IN).map_or(key, |(stem, _)| stem)
}

/// The name a coverage table's function `symbol` goes by, as [`name`]
/// gives the compiled code's: the coverage build's symbols are Rust's,
/// mangled. A local symbol's key ([`local`]) goes by its symbol's.
pub fn function(symbol: &str) -> String {
    let symbol = stem(symbol);
    match rustc_demangle::try_demangle(symbol) {
        Ok(demangled) => format!("{demangled:#}"),
        Err(_) => symbol.to_owned(),
    }
}

#[cfg(test)]
#[path = "../../tests/unit/compiled/names.rs"]
mod tests;
