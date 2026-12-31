//! Unit tests for `src/lottie/value.rs`.

use pretty_assertions::assert_eq;
use rstest::rstest;
use serde_json::json;

use super::*;

/// The property of `json`, whose values are numbers.
fn read(json: Json) -> Option<Property> {
    property(json.as_object().expect("an object"), Of::Numbers)
}

/// The keys of `json`.
fn keyed(json: Json) -> Vec<Key> {
    match read(json).expect("a property").value {
        Track::Keys(keys) => keys,
        Track::Still(_) => panic!("not keyed"),
    }
}

#[rstest]
#[case(json!(3), Some(3.0))]
#[case(json!("4.5"), Some(4.5))]
#[case(json!(true), Some(1.0))]
#[case(json!(1e300), Some(1e9))]
#[case(json!("x"), None)]
#[case(json!(null), None)]
fn a_number_reads_however_it_is_written(#[case] json: Json, #[case] read: Option<f64>) {
    assert_eq!(number(&json), read);
}

#[test]
fn a_still_value_is_one_number_or_a_list() {
    let still = |json| read(json).map(|property| property.value);
    let numbers = |list: &[f64]| Some(Track::Still(Raw::Numbers(list.to_vec())));
    assert_eq!(still(json!({"a": 0, "k": 7})), numbers(&[7.0]));
    assert_eq!(still(json!({"k": [1, 2]})), numbers(&[1.0, 2.0]));
    assert_eq!(still(json!({"a": 1})), None);
}

#[test]
fn a_span_ends_at_the_next_key_or_at_the_end_an_old_file_keeps() {
    let keys = keyed(json!({"k": [
        {"t": 0, "s": [1], "e": [2], "o": {"x": 0.3, "y": 0}, "i": {"x": 0.7, "y": 1}},
        {"t": 10, "s": [5], "h": 1, "e": [8]},
        {"t": 20},
    ]}));
    let values: Vec<_> = keys.iter().map(|key| key.value.clone()).collect();
    let expected = [1.0, 5.0, 8.0].map(|n| Raw::Numbers(vec![n]));
    assert_eq!(values, expected);
    assert_eq!(keys[0].ease, [[0.3, 0.0, 0.7, 1.0]]);
    assert!(keys[1].hold);
}

#[test]
fn an_ease_is_one_for_each_dimension_within_the_time_of_its_span() {
    let keys = keyed(json!({"k": [
        {"t": 0, "s": [0, 0], "o": {"x": [0.2, 1.5], "y": [0, 0]}, "i": {"x": [0.5], "y": [1, 2]}},
        {"t": 9, "s": [1, 1]},
    ]}));
    assert_eq!(keys[0].ease, [[0.2, 0.0, 0.5, 1.0], [1.0, 0.0, 0.5, 2.0]]);
}

#[test]
fn a_path_takes_missing_handles_as_none_and_closes_where_told() {
    let square = json!({"v": [[0, 0], [4, 0]], "i": [[1, 1]], "o": [], "c": true});
    let read = path(&json!([square]), None).expect("a path");
    assert!(read.closed);
    assert_eq!(read.vertices[0].in_tangent, [1.0, 1.0]);
    assert_eq!(read.vertices[1].out_tangent, [0.0, 0.0]);
    assert!(!path(&square, Some(false)).expect("a path").closed);
}
