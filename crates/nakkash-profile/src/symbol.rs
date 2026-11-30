//! The crate a function's symbol defines it in, read from the symbol's v0
//! mangling ([RFC 2603]), the scheme every symbol of the build's profiles
//! is written in: each begins `_R`.
//!
//! A symbol is a path, and the crate that defines the function is the
//! crate root that path starts from: through a nested path (`N`) and
//! generic arguments (`I`) to the path they extend, through an inherent or
//! a trait impl (`M`, `X`) to the impl's own path, and through a trait's
//! item for a type (`Y`) to the trait's path. The crate that instantiated
//! a generic, the optional path after the symbol's own, is where the copy
//! was made, not where its code is, so it is read and left. Types, consts
//! and generic arguments are read whole by the grammar, so what follows
//! them is found where the grammar puts it; a back reference is followed
//! only backward, and the reader stops past a depth and a count of
//! productions, so no symbol reads for long. A symbol of another form, or
//! whose defining crate's name is not a plain identifier, is refused,
//! never guessed at.
//!
//! [RFC 2603]: https://rust-lang.github.io/rfcs/2603-rust-symbol-name-mangling-v0.html

use std::cell::Cell;

use nakkash_format::grammar::{Failure, Parsed, parse_at};
use nakkash_format::{Diagnostic, Kind, Result};
use winnow::combinator::opt;
use winnow::error::{ErrMode, FromExternalError};
use winnow::prelude::*;
use winnow::token::{any, literal, one_of, take, take_while};

/// The crate a symbol's function is defined in.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Crate {
    /// Its name as Rust names it, such as `nakkash_engine`.
    pub name: String,
    /// What tells two crates of one name apart; 0 when the symbol gives
    /// none.
    pub disambiguator: u64,
}

/// Why a symbol does not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reason {
    /// It does not begin `_R`.
    Prefix,
    /// It names a mangling version other than the first.
    Version,
    /// A byte that begins nothing the grammar allows there.
    Tag,
    /// A number that does not read, or does not fit 64 bits.
    Number,
    /// An identifier longer than the rest of the symbol.
    Identifier,
    /// A back reference that does not point back.
    BackRef,
    /// Nested or referred back past what the reader follows.
    Budget,
    /// Bytes after the symbol that are not a vendor's suffix.
    Suffix,
}

impl Reason {
    /// What was expected there.
    fn expected(self) -> &'static str {
        match self {
            Reason::Prefix => "a Rust symbol in the v0 mangling, which begins `_R`",
            Reason::Version => "the first version of the v0 mangling, which names no version",
            Reason::Tag => "a path, type, const or generic argument of the v0 grammar",
            Reason::Number => "a decimal or base-62 number of the v0 grammar that fits 64 bits",
            Reason::Identifier => "an identifier no longer than the rest of the symbol",
            Reason::BackRef => "a back reference to a position before its own",
            Reason::Budget => "a symbol nested at most 500 deep, read in at most 100,000 steps",
            Reason::Suffix => "the end of the symbol, or a vendor's suffix beginning `.` or `$`",
        }
    }
}

/// The deepest the reader nests.
const DEPTH: u32 = 500;

/// The most productions the reader reads in one symbol, back references
/// followed included.
const STEPS: u32 = 100_000;

/// A crate root, as the symbol spells it.
#[derive(Debug, Clone, Copy)]
struct Root<'s> {
    /// Its name's bytes.
    name: &'s [u8],
    /// Whether the name is in Punycode.
    punycode: bool,
    /// Its disambiguator.
    disambiguator: u64,
}

/// What a result of the grammar is.
type Read<T> = Parsed<T, Reason>;

/// Fails here for `why`, finally.
fn refuse<T>(input: &&[u8], why: Reason) -> Read<T> {
    Err(ErrMode::Cut(Failure::from_external_error(input, why)))
}

/// Whether `input` begins with `byte`, which is then read.
fn eat(input: &mut &[u8], byte: u8) -> Read<bool> {
    Ok(opt(one_of(byte)).parse_next(input)?.is_some())
}

/// The next byte, unread; none at the end.
fn peek(input: &&[u8]) -> Option<u8> {
    input.first().copied()
}

/// A base-62 number: `_` is 0, digits then `_` their value plus one.
fn base62(input: &mut &[u8]) -> Read<u64> {
    let digits = take_while(0.., |b: u8| b.is_ascii_alphanumeric()).parse_next(input)?;
    literal(b"_").context(Reason::Number).parse_next(input)?;
    if digits.is_empty() {
        return Ok(0);
    }
    let mut value: u64 = 0;
    for &digit in digits {
        let unit = match digit {
            b'0'..=b'9' => digit - b'0',
            b'a'..=b'z' => digit - b'a' + 10,
            _ => digit - b'A' + 36,
        };
        value = match value
            .checked_mul(62)
            .and_then(|v| v.checked_add(u64::from(unit)))
        {
            Some(value) => value,
            None => return refuse(input, Reason::Number),
        };
    }
    match value.checked_add(1) {
        Some(value) => Ok(value),
        None => refuse(input, Reason::Number),
    }
}

/// A decimal number: `0` alone, so `00` is two of them, or digits from 1
/// to 9 and any after.
fn decimal(input: &mut &[u8]) -> Read<u64> {
    if eat(input, b'0')? {
        return Ok(0);
    }
    let digits = take_while(1.., |b: u8| b.is_ascii_digit())
        .context(Reason::Number)
        .parse_next(input)?;
    let mut value: u64 = 0;
    for &digit in digits {
        value = match value
            .checked_mul(10)
            .and_then(|v| v.checked_add(u64::from(digit - b'0')))
        {
            Some(value) => value,
            None => return refuse(input, Reason::Number),
        };
    }
    Ok(value)
}

/// An optional disambiguator, `s` and a base-62 number: that number plus
/// one; 0 when there is none.
fn disambiguator(input: &mut &[u8]) -> Read<u64> {
    if !eat(input, b's')? {
        return Ok(0);
    }
    match base62(input)?.checked_add(1) {
        Some(value) => Ok(value),
        None => refuse(input, Reason::Number),
    }
}

/// An identifier without its disambiguator: `u` when in Punycode, its
/// length, a `_` when its bytes begin with a digit or `_`, and its bytes.
fn undisambiguated<'s>(input: &mut &'s [u8]) -> Read<(&'s [u8], bool)> {
    let punycode = eat(input, b'u')?;
    let length = decimal(input)?;
    eat(input, b'_')?;
    let Ok(length) = usize::try_from(length) else {
        return refuse(input, Reason::Identifier);
    };
    let bytes = take(length).context(Reason::Identifier).parse_next(input)?;
    Ok((bytes, punycode))
}

/// An identifier: its disambiguator and its bytes.
fn identifier<'s>(input: &mut &'s [u8]) -> Read<(u64, &'s [u8], bool)> {
    let disambiguator = disambiguator(input)?;
    let (bytes, punycode) = undisambiguated(input)?;
    Ok((disambiguator, bytes, punycode))
}

/// A lifetime: `L` and its base-62 index.
fn lifetime(input: &mut &[u8]) -> Read<()> {
    literal(b"L").context(Reason::Tag).parse_next(input)?;
    base62(input).map(drop)
}

/// An optional binder: `G` and the count of lifetimes it binds.
fn binder(input: &mut &[u8]) -> Read<()> {
    if eat(input, b'G')? {
        base62(input)?;
    }
    Ok(())
}

/// A const's data: an optional `n`, hex digits, `_`.
fn const_data(input: &mut &[u8]) -> Read<()> {
    eat(input, b'n')?;
    take_while(0.., |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f')).parse_next(input)?;
    literal(b"_").context(Reason::Tag).parse_next(input)?;
    Ok(())
}

/// The basic types, one letter each.
const BASIC: &[u8] = b"abcdefhijlmnopstuvxyz";

/// The basic types a const's data may follow.
const CONST_TYPES: &[u8] = b"abchijlmnostxy";

/// The tags a path begins with.
const PATHS: &[u8] = b"CMXYNI";

/// One symbol's reader: the symbol after `_R`, which back references
/// count from, and what has been read of the budget.
struct Reader<'s> {
    /// The symbol after `_R`.
    body: &'s [u8],
    /// How deep the reader is.
    depth: Cell<u32>,
    /// How many productions it has read.
    steps: Cell<u32>,
}

impl<'s> Reader<'s> {
    /// Reads `item` one level deeper, within the budget.
    fn nested<T>(
        &self,
        input: &mut &'s [u8],
        item: impl FnOnce(&Self, &mut &'s [u8]) -> Read<T>,
    ) -> Read<T> {
        let (depth, steps) = (self.depth.get() + 1, self.steps.get() + 1);
        if depth > DEPTH || steps > STEPS {
            return refuse(input, Reason::Budget);
        }
        self.depth.set(depth);
        self.steps.set(steps);
        let read = item(self, input);
        self.depth.set(depth - 1);
        read
    }

    /// The symbol from the back reference after a `B` read at `input`'s
    /// position plus one.
    fn backref(&self, input: &mut &'s [u8]) -> Read<&'s [u8]> {
        let at = self.body.len() - input.len() - 1;
        let target = base62(input)?;
        match usize::try_from(target).ok().filter(|&t| t < at) {
            Some(target) => Ok(&self.body[target..]),
            None => refuse(input, Reason::BackRef),
        }
    }

    /// Reads `item` where the back reference after a `B` points.
    fn referred<T>(
        &self,
        input: &mut &'s [u8],
        item: impl FnOnce(&Self, &mut &'s [u8]) -> Read<T>,
    ) -> Read<T> {
        let mut target = self.backref(input)?;
        // A failure there is placed here: the input stays where it is.
        item(self, &mut target)
    }

    /// A path, and the crate root it starts from.
    fn path(&self, input: &mut &'s [u8]) -> Read<Root<'s>> {
        self.nested(input, |reader, input| match any.parse_next(input)? {
            b'C' => {
                let (disambiguator, name, punycode) = identifier(input)?;
                Ok(Root {
                    name,
                    punycode,
                    disambiguator,
                })
            }
            b'N' => {
                one_of(|b: u8| b.is_ascii_alphabetic())
                    .context(Reason::Tag)
                    .parse_next(input)?;
                let root = reader.path(input)?;
                identifier(input)?;
                Ok(root)
            }
            b'I' => {
                let root = reader.path(input)?;
                reader.until_end(input, Self::generic_arg)?;
                Ok(root)
            }
            b'M' => {
                disambiguator(input)?;
                let root = reader.path(input)?;
                reader.ty(input)?;
                Ok(root)
            }
            b'X' => {
                disambiguator(input)?;
                let root = reader.path(input)?;
                reader.ty(input)?;
                reader.path(input)?;
                Ok(root)
            }
            b'Y' => {
                reader.ty(input)?;
                reader.path(input)
            }
            b'B' => reader.referred(input, Self::path),
            _ => refuse(input, Reason::Tag),
        })
    }

    /// Items until an `E`, which is read.
    fn until_end<T>(
        &self,
        input: &mut &'s [u8],
        item: impl Fn(&Self, &mut &'s [u8]) -> Read<T>,
    ) -> Read<()> {
        while !eat(input, b'E')? {
            item(self, input)?;
        }
        Ok(())
    }

    /// A generic argument: a lifetime, a type, or `K` and a const.
    fn generic_arg(&self, input: &mut &'s [u8]) -> Read<()> {
        match peek(input) {
            Some(b'L') => lifetime(input),
            Some(b'K') => {
                any.parse_next(input)?;
                self.konst(input)
            }
            _ => self.ty(input),
        }
    }

    /// A type.
    fn ty(&self, input: &mut &'s [u8]) -> Read<()> {
        self.nested(input, |reader, input| match peek(input) {
            Some(tag) if PATHS.contains(&tag) => reader.path(input).map(drop),
            Some(_) => match any.parse_next(input)? {
                tag if BASIC.contains(&tag) => Ok(()),
                b'A' => {
                    reader.ty(input)?;
                    reader.konst(input)
                }
                b'S' | b'P' | b'O' => reader.ty(input),
                b'T' => reader.until_end(input, Self::ty),
                b'R' | b'Q' => {
                    if peek(input) == Some(b'L') {
                        lifetime(input)?;
                    }
                    reader.ty(input)
                }
                b'F' => reader.fn_sig(input),
                b'D' => {
                    binder(input)?;
                    reader.until_end(input, Self::dyn_trait)?;
                    lifetime(input)
                }
                b'B' => reader.referred(input, Self::ty),
                _ => refuse(input, Reason::Tag),
            },
            None => refuse(input, Reason::Tag),
        })
    }

    /// A function pointer's signature: its binder, `U` when unsafe, `K`
    /// and its ABI, its arguments to an `E`, and its return type.
    fn fn_sig(&self, input: &mut &'s [u8]) -> Read<()> {
        binder(input)?;
        eat(input, b'U')?;
        if eat(input, b'K')? && !eat(input, b'C')? {
            undisambiguated(input)?;
        }
        self.until_end(input, Self::ty)?;
        self.ty(input)
    }

    /// A trait of a trait object, with its associated types' bindings.
    fn dyn_trait(&self, input: &mut &'s [u8]) -> Read<()> {
        self.path(input)?;
        while eat(input, b'p')? {
            undisambiguated(input)?;
            self.ty(input)?;
        }
        Ok(())
    }

    /// A const: a placeholder, a basic type and its data, a string, a
    /// reference to a const, an array, tuple or value of a type of
    /// consts, or a back reference.
    fn konst(&self, input: &mut &'s [u8]) -> Read<()> {
        self.nested(input, |reader, input| match any.parse_next(input)? {
            b'p' => Ok(()),
            b'e' => const_data(input),
            tag if CONST_TYPES.contains(&tag) => const_data(input),
            b'R' | b'Q' => reader.konst(input),
            b'A' | b'T' => reader.until_end(input, Self::konst),
            b'V' => {
                reader.path(input)?;
                match any.parse_next(input)? {
                    b'U' => Ok(()),
                    b'T' => reader.until_end(input, Self::konst),
                    b'S' => reader.until_end(input, |reader, input| {
                        identifier(input)?;
                        reader.konst(input)
                    }),
                    _ => refuse(input, Reason::Tag),
                }
            }
            b'B' => reader.referred(input, Self::konst),
            _ => refuse(input, Reason::Tag),
        })
    }

    /// The whole symbol after `_R`: its path's crate root, after its
    /// optional instantiating crate and vendor's suffix are read.
    fn symbol(&self, input: &mut &'s [u8]) -> Read<Root<'s>> {
        if peek(input).is_some_and(|b| b.is_ascii_digit()) {
            return refuse(input, Reason::Version);
        }
        let root = self.path(input)?;
        if peek(input).is_some_and(|b| b != b'.' && b != b'$') {
            self.path(input)?;
        }
        match peek(input) {
            None => Ok(root),
            Some(b'.' | b'$') => {
                take_while(0.., |_| true).parse_next(input)?;
                Ok(root)
            }
            Some(_) => refuse(input, Reason::Suffix),
        }
    }
}

/// The crate `symbol`, a v0 symbol, defines its function in.
///
/// # Errors
/// A syntax diagnostic naming the byte that does not read and what was
/// expected there, when `symbol` is not a whole v0 symbol, nests or refers
/// back past the reader's budget, or its defining crate's name is in
/// Punycode or is not an identifier.
pub fn crate_of<'s>(symbol: &'s str) -> Result<Crate> {
    let bytes = symbol.as_bytes();
    let reader = Reader {
        body: bytes.get(2..).unwrap_or_default(),
        depth: Cell::new(0),
        steps: Cell::new(0),
    };
    // After `_R` the input is the reader's body, which back references
    // count from.
    let grammar = |input: &mut &'s [u8]| -> Read<Root<'s>> {
        literal(b"_R").context(Reason::Prefix).parse_next(input)?;
        reader.symbol(input)
    };
    let root = parse_at(bytes, grammar, |reason, offset| {
        let error = Diagnostic::syntax(format!(
            "the symbol `{symbol}` does not read at byte {offset}"
        ));
        error.expected(reason.unwrap_or(Reason::Tag).expected())
    })?;
    let name = std::str::from_utf8(root.name).ok().filter(|name| {
        let mut chars = name.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    });
    match (name, root.punycode) {
        (Some(name), false) => Ok(Crate {
            name: name.to_owned(),
            disambiguator: root.disambiguator,
        }),
        _ => Err(Diagnostic::new(
            Kind::Syntax,
            format!(
                "the symbol `{symbol}` names its crate in a form no crate of a build is named in"
            ),
        )
        .expected("a crate named by a plain ASCII identifier")),
    }
}

/// `symbol`, a v0 symbol, without the crate that instantiated it: the
/// same generic instantiated with the same arguments by two crates, or by
/// one crate in one build and another in the next, is one function. A
/// vendor's suffix stays. Leading underscores a platform adds before `_R`
/// are kept.
///
/// # Errors
/// As [`crate_of`].
pub fn without_instantiating<'s>(symbol: &'s str) -> Result<String> {
    let lead = symbol.len() - symbol.trim_start_matches('_').len();
    let start = lead.saturating_sub(1);
    let bytes = &symbol.as_bytes()[start..];
    let reader = Reader {
        body: bytes.get(2..).unwrap_or_default(),
        depth: Cell::new(0),
        steps: Cell::new(0),
    };
    // Where the instantiating crate's path begins and ends, from the end.
    let span = Cell::new((0usize, 0usize));
    let grammar = |input: &mut &'s [u8]| -> Read<()> {
        literal(b"_R").context(Reason::Prefix).parse_next(input)?;
        if peek(input).is_some_and(|b| b.is_ascii_digit()) {
            return refuse(input, Reason::Version);
        }
        reader.path(input)?;
        let after_own = input.len();
        if peek(input).is_some_and(|b| b != b'.' && b != b'$') {
            reader.path(input)?;
        }
        span.set((after_own, input.len()));
        take_while(0.., |_| true).parse_next(input)?;
        Ok(())
    };
    parse_at(bytes, grammar, |reason, offset| {
        Diagnostic::syntax(format!(
            "the symbol `{symbol}` does not read at byte {offset}"
        ))
        .expected(reason.unwrap_or(Reason::Tag).expected())
    })?;
    let (own_end, crate_end) = span.get();
    let total = bytes.len();
    let own = &symbol[..start + total - own_end];
    let suffix = &symbol[start + total - crate_end..];
    Ok(format!("{own}{suffix}"))
}

#[cfg(test)]
#[path = "../tests/unit/symbol.rs"]
pub(crate) mod tests;
