//! The text a value is written over, read as strict JSON with the byte
//! range of every value, key and entry ([D105]).
//!
//! The reading is `jsonc-parser`'s, with every extension it knows turned
//! off, so the text it accepts is the JSON the scene reader accepts. This
//! module adds what the writer asks of that tree: whether a value as
//! written is a given JSON value, the entries of a container, and the
//! whitespace that starts a line.
//!
//! [D105]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d105-an-edit-writes-over-the-text-it-read

use std::ops::Range;

use jsonc_parser::ast::Value as Node;
use jsonc_parser::common::Ranged;
use jsonc_parser::{CollectOptions, CommentCollectionStrategy, ParseOptions, parse_to_ast};
use serde_json::{Number, Value as Json};

use crate::{Diagnostic, Result};

/// The JSON grammar and nothing more: no comments, trailing commas, bare
/// words, single quotes or other numbers.
const STRICT: ParseOptions = ParseOptions {
    allow_comments: false,
    allow_loose_object_property_names: false,
    allow_trailing_commas: false,
    allow_missing_commas: false,
    allow_single_quoted_strings: false,
    allow_hexadecimal_numbers: false,
    allow_unary_plus_numbers: false,
    allow_bare_decimal_point_numbers: false,
    allow_non_finite_numbers: false,
    allow_extended_string_escapes: false,
};

/// The value `text` holds, with its ranges.
///
/// # Errors
/// A syntax diagnostic for text that is not one JSON value.
pub(super) fn read(text: &str) -> Result<Node<'_>> {
    let collect = CollectOptions {
        comments: CommentCollectionStrategy::Off,
        tokens: false,
    };
    let expected = r#"the JSON text the value was read from, e.g. {"nakkash":1,"layers":[]}"#;
    parse_to_ast(text, &collect, &STRICT)
        .map_err(|e| Diagnostic::syntax(format!("invalid JSON: {e}")).expected(expected))?
        .value
        .ok_or_else(|| Diagnostic::syntax("no JSON value in the text").expected(expected))
}

/// Whether `node`, as written, reads as `value`: the same type and the
/// same contents, every object's keys in the same order. Numbers compare
/// as the scene reader reads them, so `1.50` is `1.5`, but `1.0` is not `1`.
pub(super) fn same(node: &Node<'_>, value: &Json) -> bool {
    match (node, value) {
        (Node::StringLit(lit), Json::String(s)) => lit.value == s.as_str(),
        (Node::NumberLit(lit), Json::Number(n)) => {
            serde_json::from_str::<Number>(lit.value).is_ok_and(|read| read == *n)
        }
        (Node::BooleanLit(lit), Json::Bool(b)) => lit.value == *b,
        (Node::NullKeyword(_), Json::Null) => true,
        (Node::Object(object), Json::Object(map)) => {
            object.properties.len() == map.len()
                && object
                    .properties
                    .iter()
                    .zip(map)
                    .all(|(prop, (key, value))| {
                        prop.name.as_str() == key && same(&prop.value, value)
                    })
        }
        (Node::Array(array), Json::Array(items)) => {
            array.elements.len() == items.len()
                && array
                    .elements
                    .iter()
                    .zip(items)
                    .all(|(node, value)| same(node, value))
        }
        _ => false,
    }
}

/// One entry of a container as written: a property of an object, from its
/// key to the end of its value, or an item of a list.
#[derive(Debug)]
pub(super) struct Entry<'n, 'a> {
    /// The bytes of the entry, without the separators around it.
    pub(super) span: Range<usize>,
    /// The property's key; `None` for an item of a list.
    pub(super) key: Option<&'n str>,
    /// The bytes between the key and the value, the colon with them; an
    /// empty range for an item of a list.
    pub(super) colon: Range<usize>,
    /// The value as written.
    pub(super) value: &'n Node<'a>,
}

/// The entries of `node` in the order written; none for a value that is
/// not an object or a list.
pub(super) fn entries<'n, 'a>(node: &'n Node<'a>) -> Vec<Entry<'n, 'a>> {
    match node {
        Node::Object(object) => object
            .properties
            .iter()
            .map(|prop| Entry {
                span: prop.start()..prop.end(),
                key: Some(prop.name.as_str()),
                colon: prop.name.end()..prop.value.start(),
                value: &prop.value,
            })
            .collect(),
        Node::Array(array) => array
            .elements
            .iter()
            .map(|item| Entry {
                span: item.start()..item.end(),
                key: None,
                colon: item.start()..item.start(),
                value: item,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether `node` is an object or a list.
pub(super) fn is_container(node: &Node<'_>) -> bool {
    matches!(node, Node::Object(_) | Node::Array(_))
}

/// The bytes of `node`.
pub(super) fn span(node: &Node<'_>) -> Range<usize> {
    node.start()..node.end()
}

/// The spaces and tabs that start the line `at` is on.
pub(super) fn line_indent(text: &str, at: usize) -> &str {
    let start = line_start(text, at);
    let line = &text[start..at];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// The text before `at` on its line, when it is only spaces and tabs: the
/// indent of an entry that starts its own line. `None` when something else
/// comes first on the line.
pub(super) fn indent_before(text: &str, at: usize) -> Option<&str> {
    let before = &text[line_start(text, at)..at];
    before
        .chars()
        .all(|c| c == ' ' || c == '\t')
        .then_some(before)
}

/// The byte index where the line `at` is on starts.
fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |newline| newline + 1)
}

#[cfg(test)]
#[path = "../../tests/unit/rewrite/source.rs"]
mod tests;
