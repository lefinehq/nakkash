//! Unit tests for `src/repeated.rs`.

use super::*;
use pretty_assertions::assert_eq;
use rstest::rstest;

#[rstest]
#[case::none(r#"{"a":1,"b":{"a":2},"layers":[{"id":"t","x":1},{"id":"u","x":1}]}"#, &[])]
#[case::at_the_top(r#"{"fps":25,"fps":30}"#, &["fps is written 2 times, and only the last one counts"])]
#[case::in_a_layer(
    r##"{"layers":[{"id":"t","fill":"#FFF","fill":"#0F0","fill":"#00F"}]}"##,
    &["layers[t].fill is written 3 times, and only the last one counts"]
)]
#[case::in_an_entry_with_no_id(
    r#"{"comps":{"card":{"layers":[{"id":"t","fx":[{"blur":1},{"glow":1,"glow":2}]}]}}}"#,
    &["comps.card.layers[t].fx[1].glow is written 2 times, and only the last one counts"]
)]
#[case::an_id_written_after_the_key(
    r#"{"layers":[{"x":1,"x":null,"y":true,"id":"late"}]}"#,
    &["layers[late].x is written 2 times, and only the last one counts"]
)]
#[case::not_json(r#"{"a":1,"a":"#, &[])]
fn a_key_written_twice_is_told_where_it_is(#[case] json: &str, #[case] expected: &[&str]) {
    let told: Vec<String> = repeated_keys(json)
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(told, expected);
}
