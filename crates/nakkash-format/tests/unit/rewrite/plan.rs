//! Unit tests for `src/rewrite/plan.rs`.

use rstest::rstest;
use serde_json::{Value as Json, json};

use super::super::source::read;
use super::*;

/// The splices that make `text` read as `value`, sorted.
fn planned(text: &str, value: &Json) -> Vec<(String, String)> {
    let mut found = splices(text, &read(text).unwrap(), value);
    found.sort_by_key(|s| (s.range.start, s.range.end));
    found
        .into_iter()
        .map(|s| (text[s.range].to_owned(), s.with))
        .collect()
}

/// Each change is one splice of the bytes it changes, and nothing else.
#[rstest]
#[case::unchanged("{\"a\": [1, 2]}", json!({"a": [1, 2]}), &[])]
#[case::value("{\"a\": [1, 2]}", json!({"a": [1, 3]}), &[("2", "3")])]
#[case::item_inserted("[1, 2]", json!([1, 9, 2]), &[("", ", 9")])]
#[case::item_first("[1, 2]", json!([0, 1, 2]), &[("", "0, ")])]
#[case::item_deleted("[1, 2, 3]", json!([1, 3]), &[("2, ", "")])]
#[case::last_deleted("[1, 2, 3]", json!([1, 2]), &[(", 3", "")])]
#[case::two_last_deleted("[1, 2, 3]", json!([1]), &[(", 2, 3", "")])]
#[case::key_deleted_and_added("{\"a\":1,\"b\":2}", json!({"a":1,"c":3}), &[("", ",\"c\":3"), (",\"b\":2", "")])]
#[case::item_changed_in_place("[{\"a\":1},{\"b\":2}]", json!([{"a":1},{"b":3}]), &[("2", "3")])]
fn a_change_is_one_splice(#[case] text: &str, #[case] value: Json, #[case] want: &[(&str, &str)]) {
    let want: Vec<(String, String)> = want
        .iter()
        .map(|&(was, with)| (was.to_owned(), with.to_owned()))
        .collect();
    assert_eq!(planned(text, &value), want);
}

/// Splices are made in the order of the text, an insertion before the
/// deletion that starts where it is, and overlapping ones are refused.
#[test]
fn splices_apply_in_order_and_never_overlap() {
    let splice = |range: Range<usize>, with: &str| Splice {
        range,
        with: with.to_owned(),
    };
    let made = apply(
        "abcdef",
        vec![splice(4..6, "X"), splice(1..3, ""), splice(1..1, "Y")],
    );
    assert_eq!(made.as_deref(), Some("aYdX"));
    assert_eq!(
        apply("abcdef", vec![splice(1..4, ""), splice(3..5, "")]),
        None
    );
    assert_eq!(apply("abc", Vec::new()).as_deref(), Some("abc"));
}
