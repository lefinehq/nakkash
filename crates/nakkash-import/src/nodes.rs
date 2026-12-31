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

use nakkash_format::Result;
use serde_json::Value as Json;

use crate::bake::Layouts;
use crate::format::{EffectSpace, Format, Layered, Opened, TextSize};
use crate::report::Report;

mod chance;
mod decode;
mod formula;
mod graph;
mod layers;
mod model;
mod modifier;
mod several;
mod table;
mod texts;
mod tree;

use layers::{Allowance, lower};
pub use model::{
    Body, Clip, Composition, Frame, Group, Input, Key, Link, Output, PathPoint, Polyline,
    Published, Stop, Styled, Tool, Value,
};
pub(crate) use several::{Made, Part, layered, made};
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

/// Reads a composition whose tools are kept apart from it: `text` is the
/// composition without them and `tools` their table, or `None` where `text`
/// has them after all. It takes at most `left` values, which are counted off.
///
/// # Errors
/// As [`read`].
pub(crate) fn read_split(
    text: &[u8],
    tools: Option<&[u8]>,
    left: &mut usize,
) -> Result<Composition> {
    let mut file = table::parse_within(text, left)?;
    let named = |key: &table::Key, name: &str| matches!(key, table::Key::Name(n) if n == name);
    file.entries
        .retain(|(key, _)| !named(key, decode::COMPRESSED));
    if let Some(tools) = tools {
        let tools = table::Datum::Table(table::parse_within(tools, left)?);
        file.entries
            .push((table::Key::Name(decode::TOOLS.to_owned()), tools));
    }
    decode::composition(&file)
}

impl Opened for Composition {
    fn model(&self) -> Result<Json> {
        crate::format::json(self)
    }

    fn report(&self) -> Report {
        Composition::report(self)
    }

    fn layered(&self) -> Layered<'_> {
        self.measured(&Layouts::default())
    }

    fn measured(&self, layouts: &Layouts) -> Layered<'_> {
        let layers::Lowered {
            project,
            panel,
            notes,
            expressions,
            shown: _,
            texts,
        } = lower(self, &mut Allowance::measured(layouts));
        Layered {
            project: Cow::Owned(project),
            panel: Cow::Owned(panel),
            panels: Vec::new(),
            notes,
            expressions,
            stores_lines: false,
            text_size: TextSize::Line,
            embedded: Cow::Borrowed(&[]),
            effects: EffectSpace::Placed,
            texts,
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
