//! Hardened XML, for the formats written in it: no document type but one
//! that only names itself, so no entity can expand and no other file is
//! read, and a bound on how many nodes a file may make.

use nakkash_format::{Diagnostic, Kind, Result};
use roxmltree::{Document, Node, ParsingOptions};

/// The most nodes a document may hold: elements, texts and comments. A node
/// takes some 70 bytes, so the tree stays under 1 GiB.
const MAX_NODES: u32 = 12_000_000;

/// Reads `file`, UTF-8 XML, into its tree.
///
/// # Errors
/// An invalid diagnostic when it is not UTF-8 or not well formed, has a
/// document type that declares anything, or holds more than [`MAX_NODES`]
/// nodes.
pub(crate) fn parse(file: &str) -> Result<Document<'_>> {
    // The one place a document type may stand is after the prologue, so one
    // that declares nothing there is all that is let through. The parser
    // reads no file it names.
    let named = document_type(prologue(file)).is_some_and(|(declares, _)| !declares);
    let options = ParsingOptions {
        allow_dtd: named,
        nodes_limit: MAX_NODES,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(file, options).map_err(|e| {
        Diagnostic::new(Kind::Invalid, format!("the file's XML does not read: {e}"))
            .expected("well-formed XML without a document type that declares anything")
    })
}

/// `file` as text.
///
/// # Errors
/// An invalid diagnostic when it is not UTF-8.
pub(crate) fn text(file: &[u8]) -> Result<&str> {
    std::str::from_utf8(file).map_err(|e| {
        Diagnostic::new(
            Kind::Invalid,
            format!(
                "the file's XML is not UTF-8 text from byte {}",
                e.valid_up_to()
            ),
        )
        .expected("a project saved as UTF-8 XML")
    })
}

/// Whether `head`, the first bytes of a file, is XML whose root element is
/// `root`. A prologue longer than `head` is no such file.
pub(crate) fn starts(head: &[u8], root: &str) -> bool {
    // A file cut inside a character still starts as it does.
    let text = String::from_utf8_lossy(head);
    let rest = prologue(&text);
    let rest = document_type(rest).map_or(rest, |(_, after)| prologue(after));
    rest.strip_prefix('<')
        .and_then(|rest| rest.strip_prefix(root))
        .is_some_and(|after| after.starts_with([' ', '\t', '\r', '\n', '>', '/']))
}

/// `text` after its declaration and the comments that follow.
fn prologue(text: &str) -> &str {
    let mut rest = text.trim_start_matches('\u{FEFF}').trim_start();
    for (open, close) in [("<?", "?>"), ("<!--", "-->")].iter().cycle().take(16) {
        if let Some((_, after)) = rest
            .strip_prefix(open)
            .and_then(|inner| inner.split_once(close))
        {
            rest = after.trim_start();
        }
    }
    rest
}

/// Whether the document type `text` starts with declares anything of its
/// own, and what comes after it.
fn document_type(text: &str) -> Option<(bool, &str)> {
    let kind = text.strip_prefix("<!DOCTYPE")?;
    let mut quote = None;
    let mut depth = 0_usize;
    let mut declares = false;
    for (at, c) in kind.char_indices() {
        match (quote, c) {
            (Some(open), _) if c == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '[') => {
                depth += 1;
                declares = true;
            }
            (None, ']') => depth = depth.saturating_sub(1),
            (None, '>') if depth == 0 => return Some((declares, &kind[at + 1..])),
            (None, _) => {}
        }
    }
    None
}

/// Reaching into a tree by element name.
pub(crate) trait Reach<'a, 'd: 'a>: Sized {
    /// The first child element called `name`.
    fn child(self, name: &str) -> Option<Node<'a, 'd>>;

    /// The element down `path`, each step a child of the one before.
    fn down(self, path: &[&str]) -> Option<Node<'a, 'd>>;

    /// The child elements called `name`, in order.
    fn all(self, name: &'a str) -> impl Iterator<Item = Node<'a, 'd>>;

    /// The trimmed text of the child element called `name`, unless empty.
    fn text_of(self, name: &str) -> Option<&'a str>;
}

impl<'a, 'd: 'a> Reach<'a, 'd> for Node<'a, 'd> {
    fn child(self, name: &str) -> Option<Node<'a, 'd>> {
        self.children().find(|c| c.has_tag_name(name))
    }

    fn down(self, path: &[&str]) -> Option<Node<'a, 'd>> {
        path.iter().try_fold(self, |node, name| node.child(name))
    }

    fn all(self, name: &'a str) -> impl Iterator<Item = Node<'a, 'd>> {
        self.children().filter(move |c| c.has_tag_name(name))
    }

    fn text_of(self, name: &str) -> Option<&'a str> {
        let text = self.child(name)?.text()?.trim();
        (!text.is_empty()).then_some(text)
    }
}

/// The path of a file from its address: a `file:` address without what is
/// before its path, its escapes undone; any other as it is.
pub(crate) fn path(address: &str) -> String {
    let Some(rest) = address.strip_prefix("file:") else {
        return address.to_owned();
    };
    let path = match rest.strip_prefix("//") {
        // What comes before the path is the machine's name.
        Some(rest) => rest.find('/').map_or(rest, |at| &rest[at..]),
        None => rest,
    };
    let bytes = path.as_bytes();
    let mut plain = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let escaped = bytes
            .get(at + 1..at + 3)
            .filter(|_| byte == b'%')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        plain.push(escaped.unwrap_or(byte));
        at += if escaped.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&plain).into_owned()
}

#[cfg(test)]
#[path = "../tests/unit/xml.rs"]
mod tests;
