//! The text form of a merged profile, as the profile tool's `merge --text`
//! writes it (the pinned toolchain, 1.92): one record per function, sorted by
//! symbol, each followed by a blank line:
//!
//! ```text
//! _RNvCs2ekxOozOPXJ_3toy4main
//! # Func Hash:
//! 15344611245799637783
//! # Num Counters:
//! 2
//! # Counter Values:
//! 1
//! 0
//! ```
//!
//! Functions that never ran are listed too, with zero counters. A coverage
//! profile has no header lines; anything else, such as the bitmap bytes of
//! another coverage mode, is refused.

use nakkash_format::grammar::{Parsed, parse_at};
use nakkash_format::{Diagnostic, Result};
use winnow::ascii::dec_uint;
use winnow::combinator::{cut_err, eof, not, preceded, repeat, terminated};
use winnow::prelude::*;
use winnow::token::take_till;

/// One function's counters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counted {
    /// Its symbol, as the export names it.
    pub name: String,
    /// The hash of its control flow, as this build computed it.
    pub hash: u64,
    /// Its counters, in order.
    pub counters: Vec<u64>,
}

impl Counted {
    /// Whether any counter is non-zero: the function ran.
    pub fn ran(&self) -> bool {
        self.counters.iter().any(|&c| c > 0)
    }
}

/// The part of a record that did not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reason {
    /// The symbol line.
    Name,
    /// The function hash.
    Hash,
    /// The number of counters.
    Count,
    /// The counter values.
    Values,
    /// The blank line after a record.
    Blank,
}

impl Reason {
    /// What was expected there.
    fn expected(self) -> &'static str {
        match self {
            Reason::Name => "a function's symbol on a line of its own",
            Reason::Hash => "`# Func Hash:` and a decimal hash on the next line",
            Reason::Count => "`# Num Counters:` and a decimal count on the next line",
            Reason::Values => {
                "`# Counter Values:` and as many decimal counters as counted, one a line"
            }
            Reason::Blank => "a blank line after each function's counters",
        }
    }
}

/// A decimal number on a line of its own.
fn number_line<T: winnow::ascii::Uint>(input: &mut &str) -> Parsed<T, Reason> {
    terminated(dec_uint, '\n').parse_next(input)
}

/// One function's record.
fn record(input: &mut &str) -> Parsed<Counted, Reason> {
    let name = terminated(take_till(1.., '\n'), '\n')
        .verify(|name: &str| !name.starts_with('#'))
        .context(Reason::Name)
        .parse_next(input)?;
    let hash = preceded("# Func Hash:\n", number_line::<u64>)
        .context(Reason::Hash)
        .parse_next(input)?;
    // Each counter takes two bytes at least, so a count the rest cannot
    // hold is refused before anything is set aside for it.
    let room = input.len() / 2;
    let count = preceded("# Num Counters:\n", number_line::<usize>)
        .verify(|&count| count <= room)
        .context(Reason::Count)
        .parse_next(input)?;
    let counters = preceded("# Counter Values:\n", repeat(count, number_line::<u64>))
        .context(Reason::Values)
        .parse_next(input)?;
    '\n'.context(Reason::Blank).parse_next(input)?;
    Ok(Counted {
        name: name.to_owned(),
        hash,
        counters,
    })
}

/// Reads a text profile.
///
/// # Errors
/// A syntax diagnostic naming the line that does not read and what was
/// expected there.
pub fn parse(text: &str) -> Result<Vec<Counted>> {
    // Whatever text is left must be a whole record: a failure inside one is
    // final, so it names the line and the part that did not read.
    let grammar = terminated(repeat(0.., preceded(not(eof), cut_err(record))), eof);
    parse_at(text, grammar, |reason, offset| {
        let line = text.get(..offset).unwrap_or(text).matches('\n').count() + 1;
        let error = Diagnostic::syntax(format!("the text profile does not read at line {line}"));
        match reason {
            Some(reason) => error.expected(reason.expected()),
            None => error.expected("a function's record, or the end of the profile"),
        }
    })
}

#[cfg(test)]
#[path = "../../tests/unit/profile/text.rs"]
pub(crate) mod tests;
