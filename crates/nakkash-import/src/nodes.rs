//! `.comp` and `.setting` files ([D360]): a composition of nodes, written as
//! one table of text. A `.comp` is a whole composition, a `.setting` some of
//! its tools, such as a title made to be reused. [`read`] reads either into
//! a [`Composition`] of tools, inputs, links, splines, groups and macros.
//!
//! The text is in the syntax of a scripting language and is read as data
//! only: nothing in it is run, and an expression stays the text it is.
//!
//! [D360]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D360-node-compositions-are-read-as-data.md

use std::borrow::Cow;
use std::collections::BTreeMap;

use nakkash_format::Result;
use serde_json::Value as Json;

use crate::format::{Format, Layered, Opened};
use crate::report::Report;

mod decode;
mod model;
mod table;
mod tree;

pub use model::{
    Body, Clip, Composition, Frame, Group, Input, Key, Link, Output, PathPoint, Polyline,
    Published, Stop, Styled, Tool, Value,
};
pub use table::{MAX_BYTES, MAX_DEPTH, MAX_VALUES};

/// How many bytes tell a composition by its first words, past a comment.
const HEAD: usize = 4096;

/// The `.comp` format: a whole composition.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Comp;

impl Format for Comp {
    fn extension(&self) -> &'static str {
        ".comp"
    }

    fn recognises(&self, file: &[u8]) -> bool {
        matches!(head(file).as_slice(), [name, open, ..]
            if name == decode::COMPOSITION && open == "{")
    }

    fn open(&self, file: &[u8]) -> Result<Box<dyn Opened>> {
        Ok(Box::new(read(file)?))
    }
}

/// The `.setting` format: tools without a composition around them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Setting;

impl Format for Setting {
    fn extension(&self) -> &'static str {
        ".setting"
    }

    fn recognises(&self, file: &[u8]) -> bool {
        matches!(head(file).as_slice(), [open, name, equals]
            if open == "{" && name == decode::TOOLS && equals == "=")
    }

    fn open(&self, file: &[u8]) -> Result<Box<dyn Opened>> {
        Ok(Box::new(read(file)?))
    }
}

/// The first three words of `file`, which tell both formats.
fn head(file: &[u8]) -> Vec<String> {
    let mut words = table::first_words(file.get(..HEAD).unwrap_or(file), 4);
    if words.first().is_some_and(|word| word == "return") {
        words.remove(0);
    }
    words.truncate(3);
    words
}

/// Reads a `.comp` or a `.setting`.
///
/// # Errors
/// An invalid diagnostic, with the line, when the text is damaged or cut
/// short, or passes [`MAX_BYTES`], [`MAX_VALUES`] or [`MAX_DEPTH`]; a
/// missing one when it holds no tools.
pub fn read(file: &[u8]) -> Result<Composition> {
    decode::composition(&table::parse(file)?)
}

impl Opened for Composition {
    fn model(&self) -> Result<Json> {
        crate::format::json(self)
    }

    fn report(&self) -> Report {
        Composition::report(self)
    }

    fn layered(&self) -> Layered<'_> {
        Layered {
            project: Cow::Owned(crate::model::Project {
                version: crate::model::Version { major: 0, minor: 0 },
                bits_per_channel: None,
                items: Vec::new(),
                effects: BTreeMap::new(),
                expression_engine: crate::model::ExpressionEngine::JavaScript,
                skipped: BTreeMap::new(),
            }),
            panel: Cow::Borrowed(&[]),
            notes: Vec::new(),
            stores_lines: false,
        }
    }
}

impl Composition {
    /// What the composition holds, counted: its tools by kind, the inputs
    /// it publishes and those an expression computes, and what the reader
    /// passed over.
    pub fn report(&self) -> Report {
        let mut report = Report {
            skipped: self.skipped.clone(),
            ..Report::default()
        };
        let mut count = |name: &str, more: usize| {
            if more > 0 {
                *report.items.entry(name.to_owned()).or_default() += more;
            }
        };
        for tool in self.all_tools() {
            count("tool", 1);
            let computed = tool.inputs.iter().filter(|i| i.expression.is_some());
            count("expression", computed.count());
            if let Body::Group(group) = &tool.body {
                count("published input", group.published.len());
            }
            *report.effects.entry(tool.kind.clone()).or_default() += 1;
            let unread = tool
                .inputs
                .iter()
                .filter(|input| matches!(input.value, Some(Value::Other(_))))
                .count();
            if unread > 0 {
                *report.opaque.entry("value".to_owned()).or_default() += unread;
            }
        }
        report
    }
}

#[cfg(test)]
#[path = "../tests/unit/nodes.rs"]
mod tests;
