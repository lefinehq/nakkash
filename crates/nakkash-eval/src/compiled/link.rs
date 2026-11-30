//! The link line a build prints (`--print link-args`), read with winnow:
//! the files the linker reads, and its flags.
//!
//! The line is the linker's command as the toolchain shows a process: any
//! environment it sets or clears first (`env -u NAME`, `NAME="value"`),
//! then the program and each argument quoted with Rust's escapes. The
//! inputs are the arguments naming an object, an archive or an rlib; the
//! flags are the rest, with the folders that differ between two builds
//! (the tree, the target folder, the system's temporary folder) named
//! alike, the output named alike, and the hashes cargo and the compiler
//! put in file names taken out, so two builds of trees that link alike
//! have equal flags.

use std::path::{Path, PathBuf};

use nakkash_format::grammar::{Parsed, parse_all};
use nakkash_format::{Diagnostic, Kind, Result};
use winnow::combinator::{alt, delimited, not, opt, peek, preceded, repeat, separated, terminated};
use winnow::prelude::*;
use winnow::token::{any, none_of, one_of, take_while};

/// One token of the line.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    /// A word without quotes: `env`, `-u` and the names it clears.
    Bare(String),
    /// A variable set for the program: `NAME="value"`.
    Set,
    /// A quoted string: the program, or an argument.
    Quoted(String),
}

/// The link line, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The linker program.
    pub program: String,
    /// Its arguments, in order.
    pub args: Vec<String>,
}

/// The extensions of the files a linker reads as code.
const INPUTS: &[&str] = &["o", "rlib", "a"];

/// One escaped character of a quoted string.
fn escape(input: &mut &str) -> Parsed<char> {
    preceded(
        '\\',
        alt((
            one_of(['\\', '"', '\'']),
            'n'.value('\n'),
            't'.value('\t'),
            'r'.value('\r'),
            '0'.value('\0'),
            delimited(
                "u{",
                take_while(1..=6, |c: char| c.is_ascii_hexdigit()),
                '}',
            )
            .verify_map(|hex: &str| u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)),
            preceded('x', take_while(2, |c: char| c.is_ascii_hexdigit()))
                .verify_map(|hex: &str| u8::from_str_radix(hex, 16).ok().map(char::from)),
        )),
    )
    .parse_next(input)
}

/// A quoted string, its escapes read.
fn quoted(input: &mut &str) -> Parsed<String> {
    delimited('"', repeat(0.., alt((escape, none_of(['"', '\\'])))), '"').parse_next(input)
}

/// One token.
fn token(input: &mut &str) -> Parsed<Token> {
    alt((
        quoted.map(Token::Quoted),
        (
            take_while(1.., |c: char| c.is_ascii_alphanumeric() || c == '_'),
            '=',
            quoted,
        )
            .value(Token::Set),
        take_while(1.., |c: char| c != ' ' && c != '"' && c != '\n')
            .map(|word: &str| Token::Bare(word.to_owned())),
    ))
    .parse_next(input)
}

/// The whole line: tokens separated by one space, and a line end maybe.
fn line(input: &mut &str) -> Parsed<Vec<Token>> {
    terminated(separated(1.., token, ' '), opt('\n')).parse_next(input)
}

impl Link {
    /// The link line `text`.
    ///
    /// # Errors
    /// An invalid diagnostic when it does not read as a link line, or names
    /// no program.
    pub fn read(text: &str) -> Result<Link> {
        let refuse = |message: &str| {
            Diagnostic::new(Kind::Invalid, message.to_owned())
                .expected("the link line `--print link-args` writes: the environment, then the quoted program and arguments")
        };
        let tokens = parse_all(text, line, |_: Option<std::convert::Infallible>| {
            refuse("the link line does not read")
        })?;
        let mut quoted = tokens.into_iter().filter_map(|token| match token {
            Token::Quoted(text) => Some(text),
            Token::Bare(_) | Token::Set => None,
        });
        let program = quoted
            .next()
            .ok_or_else(|| refuse("the link line names no program"))?;
        Ok(Link {
            program,
            args: quoted.collect(),
        })
    }

    /// The files the linker reads as code: every argument that is a path to
    /// an object, an archive or an rlib.
    pub fn inputs(&self) -> Vec<PathBuf> {
        (self.args.iter())
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .filter(|path| {
                (path.extension().and_then(|e| e.to_str())).is_some_and(|e| INPUTS.contains(&e))
            })
            .collect()
    }

    /// The flags: every argument but the inputs, the output named
    /// `<out>`, each of `folders` (a folder and what to call it) named
    /// alike, and file names' hashes taken out.
    pub fn flags(&self, folders: &[(&Path, &str)]) -> Vec<String> {
        let inputs = self.inputs();
        let mut flags = Vec::new();
        let mut output = false;
        for arg in &self.args {
            if inputs.iter().any(|input| input.as_os_str() == arg.as_str()) {
                continue;
            }
            if output {
                flags.push("<out>".to_owned());
                output = false;
                continue;
            }
            output = arg == "-o";
            let mut named = arg.clone();
            for (folder, label) in folders {
                named = named.replace(&*folder.to_string_lossy(), label);
            }
            flags.push(unhashed(&named));
        }
        flags
    }
}

/// `text` with every hash cargo or the compiler writes into a file name
/// (`-` and sixteen hexadecimal digits, or `rustc` and six letters or
/// digits for a temporary folder) written as `-<hash>`.
pub fn unhashed(text: &str) -> String {
    let hash = ('-', take_while(16, |c: char| c.is_ascii_hexdigit())).value("-<hash>".to_owned());
    let temporary = ("rustc", take_while(6, |c: char| c.is_ascii_alphanumeric()))
        .value("rustc<hash>".to_owned());
    let mut pieces = repeat(
        0..,
        alt((
            terminated(hash, not(one_of(|c: char| c.is_ascii_hexdigit()))),
            terminated(temporary, peek(one_of(['/', '\\']))),
            any.map(String::from),
        )),
    );
    let mut input = text;
    let pieces: Parsed<Vec<String>> = pieces.parse_next(&mut input);
    pieces.map_or_else(|_| text.to_owned(), |pieces| pieces.concat())
}

#[cfg(test)]
#[path = "../../tests/unit/compiled/link.rs"]
mod tests;
