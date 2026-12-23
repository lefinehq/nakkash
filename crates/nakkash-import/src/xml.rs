//! Hardened XML, for the formats written in it: no document type, so no
//! entity can expand, and a bound on how many nodes a file may make.

use nakkash_format::{Diagnostic, Kind, Result};
use roxmltree::{Document, Node, ParsingOptions};

/// The most nodes a document may hold: elements, texts and comments. A node
/// takes some 70 bytes, so the tree stays under 1 GiB.
const MAX_NODES: u32 = 12_000_000;

/// Reads `file`, UTF-8 XML, into its tree.
///
/// # Errors
/// An invalid diagnostic when it is not UTF-8 or not well formed, declares a
/// document type, or holds more than [`MAX_NODES`] nodes.
pub(crate) fn parse(file: &str) -> Result<Document<'_>> {
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: MAX_NODES,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(file, options).map_err(|e| {
        Diagnostic::new(Kind::Invalid, format!("the file's XML does not read: {e}"))
            .expected("well-formed XML without a document type")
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
    let mut rest = text.trim_start_matches('\u{FEFF}').trim_start();
    // The declaration and any comments before the root.
    for (open, close) in [("<?", "?>"), ("<!--", "-->")].iter().cycle().take(16) {
        if let Some((_, after)) = rest
            .strip_prefix(open)
            .and_then(|inner| inner.split_once(close))
        {
            rest = after.trim_start();
        }
    }
    rest.strip_prefix('<')
        .and_then(|rest| rest.strip_prefix(root))
        .is_some_and(|after| after.starts_with([' ', '\t', '\r', '\n', '>', '/']))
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

#[cfg(test)]
#[path = "../tests/unit/xml.rs"]
mod tests;
