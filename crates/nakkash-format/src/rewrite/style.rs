//! The layout of a text, read from the text itself, and new values
//! written in it ([D105]): the line ending, the indent of one level, and
//! what goes between a key and its value and between two entries on one
//! line. A value is written either on one line or, in an indented text,
//! with each entry on a line of its own, as the text's own values are.
//!
//! [D105]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D105-an-edit-writes-over-the-text-it-read.md

use std::io;

use jsonc_parser::ast::Value as Node;
use jsonc_parser::common::Ranged;
use serde::Serialize;
use serde_json::Value as Json;
use serde_json::ser::Formatter;

use super::source::{entries, indent_before, line_indent};

/// How a text is laid out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Layout {
    /// The line ending: `"\r\n"` when the text has one, else `"\n"`.
    pub(super) newline: &'static str,
    /// The indent of one level: how much further than the line it opens on
    /// the first container whose entries are on lines of their own indents
    /// them. Empty when no container does, as in a minified text or the
    /// canonical form's one layer per line.
    pub(super) unit: String,
    /// What the first key is followed by, up to its value: `":"` or `": "`.
    pub(super) colon: String,
    /// What the first two entries on one line are separated by, the comma
    /// with it: `","` or `", "`.
    pub(super) comma: String,
}

impl Layout {
    /// The layout of `text`, whose value is `root`.
    pub(super) fn of(text: &str, root: &Node<'_>) -> Layout {
        let mut found = Found::default();
        found.visit(text, root);
        Layout {
            newline: if text.contains("\r\n") { "\r\n" } else { "\n" },
            unit: found.unit.unwrap_or_default().to_owned(),
            colon: found.colon.unwrap_or(":").to_owned(),
            comma: found.comma.unwrap_or(",").to_owned(),
        }
    }

    /// Whether the text indents its levels, so a new container may take
    /// lines of its own.
    pub(super) fn indents(&self) -> bool {
        !self.unit.is_empty()
    }

    /// `value` written in this layout: on one line, or with every entry on
    /// a line of its own when `lines` is set, the entries `indent` and one
    /// level further in, the closing bracket at `indent`.
    pub(super) fn write(&self, value: &Json, lines: bool, indent: &str) -> String {
        let mut out = Vec::new();
        let styled = Styled {
            layout: self,
            lines,
            indent,
            depth: 0,
            has_value: false,
        };
        let mut serializer = serde_json::Serializer::with_formatter(&mut out, styled);
        value
            .serialize(&mut serializer)
            .expect("JSON values always write");
        String::from_utf8(out).expect("JSON text is UTF-8")
    }
}

/// The parts of a layout found so far, each the first of its kind in the
/// order written.
#[derive(Debug, Default)]
struct Found<'t> {
    unit: Option<&'t str>,
    colon: Option<&'t str>,
    comma: Option<&'t str>,
}

impl<'t> Found<'t> {
    /// Looks for each part not found yet in `node` and the values inside it.
    fn visit(&mut self, text: &'t str, node: &Node<'_>) {
        if self.unit.is_some() && self.colon.is_some() && self.comma.is_some() {
            return;
        }
        let entries = entries(node);
        if let Node::Object(object) = node
            && let Some(prop) = object.properties.first()
        {
            self.colon
                .get_or_insert(&text[prop.name.end()..prop.value.start()]);
        }
        if let Some(first) = entries.first() {
            let opened = &text[node.start() + 1..first.span.start];
            if self.unit.is_none() && opened.contains('\n') {
                let line = line_indent(text, node.start());
                self.unit = indent_before(text, first.span.start)
                    .and_then(|child| child.strip_prefix(line))
                    .filter(|unit| !unit.is_empty());
            }
        }
        if self.comma.is_none() {
            self.comma = entries
                .windows(2)
                .map(|pair| &text[pair[0].span.end..pair[1].span.start])
                .find(|between| !between.contains('\n'));
        }
        for entry in &entries {
            self.visit(text, entry.value);
        }
    }
}

/// A formatter that writes JSON in a [`Layout`]: as `serde_json`'s pretty
/// formatter does when `lines` is set, with the layout's line ending,
/// indent and colon, and on one line with its colon and comma otherwise.
struct Styled<'l> {
    /// The layout written in.
    layout: &'l Layout,
    /// Whether each entry takes a line of its own.
    lines: bool,
    /// The indent the value starts at.
    indent: &'l str,
    /// How many containers deep the writer is.
    depth: usize,
    /// Whether the container being written has an entry yet.
    has_value: bool,
}

impl Styled<'_> {
    /// Starts a new line at the current depth.
    fn line<W: ?Sized + io::Write>(&self, writer: &mut W) -> io::Result<()> {
        writer.write_all(self.layout.newline.as_bytes())?;
        writer.write_all(self.indent.as_bytes())?;
        for _ in 0..self.depth {
            writer.write_all(self.layout.unit.as_bytes())?;
        }
        Ok(())
    }

    /// Opens a container.
    fn open<W: ?Sized + io::Write>(&mut self, writer: &mut W, bracket: &[u8]) -> io::Result<()> {
        self.depth += 1;
        self.has_value = false;
        writer.write_all(bracket)
    }

    /// Closes a container, on a line of its own when it has entries on lines.
    fn close<W: ?Sized + io::Write>(&mut self, writer: &mut W, bracket: &[u8]) -> io::Result<()> {
        self.depth -= 1;
        if self.lines && self.has_value {
            self.line(writer)?;
        }
        writer.write_all(bracket)
    }

    /// Writes what goes before an entry: the comma after the one before,
    /// and a new line when entries take lines.
    fn entry<W: ?Sized + io::Write>(&self, writer: &mut W, first: bool) -> io::Result<()> {
        match (self.lines, first) {
            (true, first) => {
                if !first {
                    writer.write_all(b",")?;
                }
                self.line(writer)
            }
            (false, true) => Ok(()),
            (false, false) => writer.write_all(self.layout.comma.as_bytes()),
        }
    }
}

impl Formatter for Styled<'_> {
    fn begin_array<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.open(writer, b"[")
    }

    fn end_array<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.close(writer, b"]")
    }

    fn begin_array_value<W: ?Sized + io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        self.entry(writer, first)
    }

    fn end_array_value<W: ?Sized + io::Write>(&mut self, _writer: &mut W) -> io::Result<()> {
        self.has_value = true;
        Ok(())
    }

    fn begin_object<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.open(writer, b"{")
    }

    fn end_object<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        self.close(writer, b"}")
    }

    fn begin_object_key<W: ?Sized + io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> io::Result<()> {
        self.entry(writer, first)
    }

    fn begin_object_value<W: ?Sized + io::Write>(&mut self, writer: &mut W) -> io::Result<()> {
        writer.write_all(self.layout.colon.as_bytes())
    }

    fn end_object_value<W: ?Sized + io::Write>(&mut self, _writer: &mut W) -> io::Result<()> {
        self.has_value = true;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/rewrite/style.rs"]
mod tests;
