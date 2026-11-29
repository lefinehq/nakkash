//! What an item's tokens say, read in one walk over them: their digest
//! without doc attributes, the identifiers they name, and the files their
//! `include_*!` invocations read.
//!
//! The walk is over tokens, not over the syntax tree, so it sees into every
//! macro invocation too: an identifier passed to a macro is named, and an
//! `include_str!` inside a `vec![…]` is found. Doc comments are `#[doc]`
//! attributes in the tokens (`///` and `//!` alike) and are skipped whole;
//! other comments are not tokens at all. Each token is hashed by its kind and
//! its text (a punctuation mark with its spacing, a group with its
//! delimiter), never by its position, so moving an item leaves its digest.
//!
//! Format strings name variables too (`format!("{width}")`), so the words
//! inside the braces of every string literal passed to a macro are names as
//! well. That over-approximates: a word that is no variable only adds a
//! name.

use std::collections::BTreeSet;

use nakkash_engine::record::Hex128;
use nakkash_hash::ContentHasher;
use proc_macro2::{Delimiter, Spacing, TokenStream, TokenTree};
use winnow::combinator::{alt, delimited, repeat};
use winnow::error::ModalResult;
use winnow::prelude::*;
use winnow::token::{any, one_of, take_till, take_while};

use super::{Ident, IncludeKind, TokenDigest};

/// The tag of the token digest: a new spelling of the digest is a new tag.
const TAG: &str = "nakkash-eval source tokens 1";

/// The macros that read a file while compiling, by name.
const INCLUDES: &[(&str, IncludeKind)] = &[
    ("include_str", IncludeKind::Str),
    ("include_bytes", IncludeKind::Bytes),
    ("include", IncludeKind::Rust),
];

/// Rust's strict and reserved keywords (edition 2024): words that name no
/// item, so they are no names. A raw identifier (`r#type`) is a name.
const KEYWORDS: &[&str] = &[
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// One `include_*!` invocation found in the tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// The macro.
    pub kind: IncludeKind,
    /// The file as the literal names it, relative to the file the
    /// invocation is in; none when it is not one string literal.
    pub file: Option<String>,
    /// The invocation's first and last line.
    pub lines: (u32, u32),
}

/// What a walk over some tokens found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walked {
    /// The digest of the tokens without doc attributes.
    pub digest: TokenDigest,
    /// The identifiers named.
    pub names: BTreeSet<Ident>,
    /// The `include_*!` invocations, in order.
    pub calls: Vec<Call>,
}

/// Walks `tokens`.
pub fn walk(tokens: TokenStream) -> Walked {
    let mut walker = Walker {
        hasher: ContentHasher::new(TAG),
        names: BTreeSet::new(),
        calls: Vec::new(),
    };
    walker.stream(tokens, false);
    Walked {
        digest: TokenDigest(Hex128(walker.hasher.finish())),
        names: walker.names,
        calls: walker.calls,
    }
}

/// The identifiers named in `tokens`, without hashing them.
pub fn named(tokens: TokenStream) -> BTreeSet<Ident> {
    walk(tokens).names
}

/// `tokens` spelled with one space between tokens, none after a mark
/// joined to the next: one spelling for one token sequence.
pub fn spell(tokens: TokenStream) -> String {
    let mut text = String::new();
    spell_into(tokens, &mut text);
    text.trim_end().to_owned()
}

/// Appends the spelling of `tokens` to `text`.
fn spell_into(tokens: TokenStream, text: &mut String) {
    for token in tokens {
        match token {
            TokenTree::Group(group) => {
                let (open, close) = delimiters(group.delimiter());
                text.push_str(open);
                text.push(' ');
                spell_into(group.stream(), text);
                text.push_str(close);
                text.push(' ');
            }
            TokenTree::Punct(punct) => {
                text.push(punct.as_char());
                if punct.spacing() == Spacing::Alone {
                    text.push(' ');
                }
            }
            TokenTree::Ident(ident) => {
                text.push_str(&ident.to_string());
                text.push(' ');
            }
            TokenTree::Literal(literal) => {
                text.push_str(&literal.to_string());
                text.push(' ');
            }
        }
    }
}

/// A group's opening and closing marks.
fn delimiters(delimiter: Delimiter) -> (&'static str, &'static str) {
    match delimiter {
        Delimiter::Parenthesis => ("(", ")"),
        Delimiter::Brace => ("{", "}"),
        Delimiter::Bracket => ("[", "]"),
        Delimiter::None => ("", ""),
    }
}

/// A group's delimiter in the digest.
fn delimiter_code(delimiter: Delimiter) -> u32 {
    match delimiter {
        Delimiter::Parenthesis => 0,
        Delimiter::Brace => 1,
        Delimiter::Bracket => 2,
        Delimiter::None => 3,
    }
}

/// The walk's state.
struct Walker {
    /// The digest so far.
    hasher: ContentHasher,
    /// The identifiers so far.
    names: BTreeSet<Ident>,
    /// The `include_*!` invocations so far.
    calls: Vec<Call>,
}

/// The digest's code for each kind of token.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Code {
    Ident = 0,
    Punct = 1,
    Literal = 2,
    Open = 3,
    Close = 4,
}

impl Walker {
    /// Walks `tokens`; `in_macro` when they are a macro's input.
    fn stream(&mut self, tokens: TokenStream, in_macro: bool) {
        let tokens: Vec<TokenTree> = tokens.into_iter().collect();
        let mut at = 0;
        while let Some(token) = tokens.get(at) {
            if let Some(length) = doc_attribute(&tokens[at..]) {
                at += length;
                continue;
            }
            let rest = &tokens[at + 1..];
            match token {
                TokenTree::Ident(ident) => {
                    let text = ident.to_string();
                    self.hasher.u32(Code::Ident as u32).bytes(text.as_bytes());
                    let raw = text.starts_with("r#");
                    if raw || !KEYWORDS.contains(&text.as_str()) {
                        self.names.insert(Ident::new(text));
                    }
                    self.call(ident, rest);
                }
                TokenTree::Punct(punct) => {
                    self.hasher
                        .u32(Code::Punct as u32)
                        .u32(u32::from(punct.as_char()))
                        .u32(u32::from(punct.spacing() == Spacing::Joint));
                }
                TokenTree::Literal(literal) => {
                    self.hasher
                        .u32(Code::Literal as u32)
                        .bytes(literal.to_string().as_bytes());
                    if in_macro {
                        self.placeholders(literal);
                    }
                }
                TokenTree::Group(group) => {
                    // A group after `name!` or `macro_rules! name` is a
                    // macro's input, and so is everything inside it.
                    let input = in_macro || macro_input(&tokens[..at]);
                    self.hasher
                        .u32(Code::Open as u32)
                        .u32(delimiter_code(group.delimiter()));
                    self.stream(group.stream(), input);
                    self.hasher.u32(Code::Close as u32);
                }
            }
            at += 1;
        }
    }

    /// Records `ident ! (…)` when `ident` names an include macro.
    fn call(&mut self, ident: &proc_macro2::Ident, rest: &[TokenTree]) {
        let [TokenTree::Punct(bang), TokenTree::Group(group), ..] = rest else {
            return;
        };
        let name = ident.to_string();
        let found = INCLUDES.iter().find(|(macro_name, _)| *macro_name == name);
        let (Some((_, kind)), '!') = (found, bang.as_char()) else {
            return;
        };
        let file = syn::parse2::<syn::LitStr>(group.stream())
            .ok()
            .map(|literal| literal.value());
        let line = |span: proc_macro2::Span, end: bool| {
            let at = if end { span.end() } else { span.start() };
            u32::try_from(at.line).unwrap_or(u32::MAX)
        };
        self.calls.push(Call {
            kind: *kind,
            file,
            lines: (line(ident.span(), false), line(group.span(), true)),
        });
    }

    /// Adds the words in the braces of a string literal as names.
    fn placeholders(&mut self, literal: &proc_macro2::Literal) {
        if let Ok(text) = syn::parse2::<syn::LitStr>(TokenTree::Literal(literal.clone()).into()) {
            let words = placeholder_words(&text.value());
            self.names.extend(words.into_iter().map(Ident::new));
        }
    }
}

/// The length of the doc attribute `tokens` start with (`# [doc …]` or
/// `# ! [doc …]`), if they start with one.
fn doc_attribute(tokens: &[TokenTree]) -> Option<usize> {
    let is_doc = |token: &TokenTree| match token {
        TokenTree::Group(group) if group.delimiter() == Delimiter::Bracket => {
            matches!(group.stream().into_iter().next(), Some(TokenTree::Ident(i)) if i == "doc")
        }
        _ => false,
    };
    let mark =
        |token: &TokenTree, c: char| matches!(token, TokenTree::Punct(p) if p.as_char() == c);
    match tokens {
        [hash, bang, group, ..] if mark(hash, '#') && mark(bang, '!') && is_doc(group) => Some(3),
        [hash, group, ..] if mark(hash, '#') && is_doc(group) => Some(2),
        _ => None,
    }
}

/// Whether a group after `before` is a macro's input: `before` ends with
/// `name !` or `macro_rules ! name`.
fn macro_input(before: &[TokenTree]) -> bool {
    let bang = |token: &TokenTree| matches!(token, TokenTree::Punct(p) if p.as_char() == '!');
    let ident = |token: &TokenTree| matches!(token, TokenTree::Ident(_));
    match before {
        [.., a, b, c] if ident(a) && bang(b) && ident(c) => true,
        [.., a, b] => ident(a) && bang(b),
        _ => false,
    }
}

/// The identifier-like words inside the braces of `text`, a format
/// string's placeholders (`{width}`, `{0:>width$}`); `{{` and `}}` are
/// literal braces.
pub fn placeholder_words(text: &str) -> Vec<String> {
    let pieces: Vec<Option<&str>> = repeat(0.., piece).parse(text).unwrap_or_default();
    pieces.into_iter().flatten().flat_map(words).collect()
}

/// One piece of a format string: the inside of a placeholder, or a
/// character or escaped brace outside one.
fn piece<'a>(input: &mut &'a str) -> ModalResult<Option<&'a str>> {
    alt((
        "{{".value(None),
        "}}".value(None),
        delimited('{', take_till(0.., '}'), '}').map(Some),
        any.value(None),
    ))
    .parse_next(input)
}

/// An identifier-like word, or one character that starts none.
fn word<'a>(input: &mut &'a str) -> ModalResult<Option<&'a str>> {
    let start = one_of(|c: char| c == '_' || c.is_alphabetic());
    let rest = take_while(0.., |c: char| c == '_' || c.is_alphanumeric());
    alt(((start, rest).take().map(Some), any.value(None))).parse_next(input)
}

/// The identifier-like words in `text`.
fn words(text: &str) -> Vec<String> {
    let found: Vec<Option<&str>> = repeat(0.., word).parse(text).unwrap_or_default();
    found.into_iter().flatten().map(str::to_owned).collect()
}

#[cfg(test)]
#[path = "../../tests/unit/source/names.rs"]
mod tests;
