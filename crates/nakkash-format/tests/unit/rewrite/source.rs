//! Unit tests for `src/rewrite/source.rs`.

use rstest::rstest;
use serde_json::{Value as Json, json};

use super::*;

/// A value as written reads as the JSON value of the same contents, keys
/// in the same order, numbers as the scene reader reads them.
#[rstest]
#[case::string(r#""aé""#, json!("aé"), true)]
#[case::number_spelled_long("1.50", json!(1.5), true)]
#[case::exponent("1e2", json!(100.0), true)]
#[case::float_is_not_integer("1.0", json!(1), false)]
#[case::integer("-7", json!(-7), true)]
#[case::bool("true", json!(true), true)]
#[case::null("null", Json::Null, true)]
#[case::type_differs("null", json!(false), false)]
#[case::object("{\"a\": [1, {\"b\": 2}]}", json!({"a": [1, {"b": 2}]}), true)]
#[case::key_order("{\"a\": 1, \"b\": 2}", json!({"b": 2, "a": 1}), false)]
#[case::longer_list("[1, 2]", json!([1, 2, 3]), false)]
fn a_value_as_written_is_the_same_value(
    #[case] text: &str,
    #[case] value: Json,
    #[case] equal: bool,
) {
    assert_eq!(same(&read(text).unwrap(), &value), equal);
}

/// Entries are spans of the text: a property from its key to the end of
/// its value, with the colon between; an item alone.
#[test]
fn entries_are_spans_of_the_text() {
    let text = "{ \"a\" : [1, 22], \"b\":3 }";
    let root = read(text).unwrap();
    let props = entries(&root);
    let spans: Vec<&str> = props.iter().map(|e| &text[e.span.clone()]).collect();
    assert_eq!(spans, ["\"a\" : [1, 22]", "\"b\":3"]);
    assert_eq!(&text[props[0].colon.clone()], " : ");
    assert_eq!(props[1].key, Some("b"));
    let items = entries(props[0].value);
    let spans: Vec<&str> = items.iter().map(|e| &text[e.span.clone()]).collect();
    assert_eq!(spans, ["1", "22"]);
    assert!(items.iter().all(|e| e.key.is_none() && e.colon.is_empty()));
    assert!(entries(items[0].value).is_empty());
    assert!(is_container(&root) && !is_container(items[0].value));
    assert_eq!(span(&root), 0..text.len());
}

/// The indent of a line is its leading spaces and tabs; an entry starts
/// its own line only when nothing else comes before it.
#[rstest]
#[case::first_line("{\"a\":1}", 0, "", Some(""))]
#[case::after_a_bracket("{\"a\":1}", 1, "", None)]
#[case::indented("{\n  \"a\": 1\n}", 4, "  ", Some("  "))]
#[case::tabs("{\r\n\t\t\"a\": 1\r\n}", 5, "\t\t", Some("\t\t"))]
#[case::after_a_key("{\n  \"a\": 1\n}", 9, "  ", None)]
fn a_line_starts_with_its_indent(
    #[case] text: &str,
    #[case] at: usize,
    #[case] indent: &str,
    #[case] alone: Option<&str>,
) {
    assert_eq!(line_indent(text, at), indent);
    assert_eq!(indent_before(text, at), alone);
}

/// The reading is strict JSON, as the scene reader's is.
#[rstest]
#[case::empty("")]
#[case::comment("{} // note")]
#[case::block_comment("/* note */ {}")]
#[case::trailing_comma("[1,]")]
#[case::single_quotes("['a']")]
#[case::hexadecimal("0x10")]
#[case::bare_word("{a: 1}")]
#[case::non_finite("NaN")]
fn only_json_reads(#[case] text: &str) {
    let error = read(text).unwrap_err();
    assert_eq!(error.kind, crate::Kind::Syntax);
    assert!(error.expected.is_some());
}
