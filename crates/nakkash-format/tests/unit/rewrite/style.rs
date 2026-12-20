//! Unit tests for `src/rewrite/style.rs`.

use rstest::rstest;
use serde_json::json;

use super::super::source::read;
use super::*;

/// The layout of `text`.
fn layout(text: &str) -> Layout {
    Layout::of(text, &read(text).unwrap())
}

/// Each layout is read from the first of each part in the text.
#[rstest]
#[case::canonical(
    "{\"nakkash\":1,\n\"layers\":[\n{\"id\":\"a\"},\n{\"id\":\"b\"}\n]}\n",
    "\n",
    "",
    ":",
    ","
)]
#[case::indent_2("{\n  \"a\": [\n    1\n  ]\n}", "\n", "  ", ": ", ",")]
#[case::indent_4_inline_lists("{\n    \"a\": [1, 2]\n}", "\n", "    ", ": ", ", ")]
#[case::tabs_crlf("{\r\n\t\"a\": 1\r\n}", "\r\n", "\t", ": ", ",")]
#[case::minified("{\"a\":[1,2]}", "\n", "", ":", ",")]
#[case::nested_indent("[\n[\n    1\n]\n]", "\n", "    ", ":", ",")]
#[case::spaced_colon("{ \"a\" : 1 }", "\n", "", " : ", ",")]
fn a_layout_is_read_from_the_text(
    #[case] text: &str,
    #[case] newline: &str,
    #[case] unit: &str,
    #[case] colon: &str,
    #[case] comma: &str,
) {
    let read = layout(text);
    assert_eq!(read.newline, newline);
    assert_eq!(read.unit, unit);
    assert_eq!(read.colon, colon);
    assert_eq!(read.comma, comma);
    assert_eq!(read.indents(), !unit.is_empty());
}

/// A value is written on one line with the layout's colon and comma, or
/// with each entry on a line of its own, in the layout's line ending and
/// indent, from the indent it starts at.
#[rstest]
#[case::one_line(
    "{\n    \"a\": [1, 2]\n}",
    false,
    "",
    "{\"b\": [true, null], \"c\": {}}"
)]
#[case::minified("{\"a\":[1,2]}", false, "", "{\"b\":[true,null],\"c\":{}}")]
#[case::lines(
    "{\n  \"a\": 1\n}",
    true,
    "  ",
    "{\n    \"b\": [\n      true,\n      null\n    ],\n    \"c\": {}\n  }"
)]
#[case::crlf_tabs(
    "{\r\n\t\"a\": 1\r\n}",
    true,
    "",
    "{\r\n\t\"b\": [\r\n\t\ttrue,\r\n\t\tnull\r\n\t],\r\n\t\"c\": {}\r\n}"
)]
fn a_value_is_written_in_the_layout(
    #[case] text: &str,
    #[case] lines: bool,
    #[case] indent: &str,
    #[case] want: &str,
) {
    let value = json!({"b": [true, null], "c": {}});
    assert_eq!(layout(text).write(&value, lines, indent), want);
}

/// Strings and numbers are written as the canonical writer writes them.
#[test]
fn scalars_are_written_as_json() {
    let read = layout("{}");
    assert_eq!(read.write(&json!("a\"é"), true, "  "), "\"a\\\"é\"");
    assert_eq!(read.write(&json!(0.1), false, ""), "0.1");
    assert_eq!(read.write(&json!([]), true, ""), "[]");
}
