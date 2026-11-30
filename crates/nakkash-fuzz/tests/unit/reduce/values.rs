use pretty_assertions::assert_eq;
use rstest::rstest;
use serde_json::{Value, json};

use super::ladder;

#[rstest]
#[case::decimal(json!(12.37), vec![json!(0), json!(1), json!(12), json!(12.4)])]
#[case::whole(json!(40), vec![json!(0), json!(1)])]
#[case::one(json!(1), vec![json!(0)])]
#[case::zero(json!(0), vec![])]
#[case::negative(json!(-3.5), vec![json!(0), json!(1), json!(-4)])]
#[case::small(json!(0.25), vec![json!(0), json!(1), json!(0.3)])]
#[case::flag(json!(true), vec![json!(false)])]
#[case::off(json!(false), vec![])]
#[case::colour(json!("#3A4470"), vec![json!("#000000"), json!("#FFFFFF")])]
#[case::black(json!("#000000"), vec![json!("#FFFFFF")])]
#[case::point(json!([12.5, -3.2]), vec![json!([0, 0]), json!([13, -3])])]
#[case::origin(json!([0, 0]), vec![json!([0, 0])])]
#[case::shorthand(json!("0.4s"), vec![])]
#[case::object(json!({"a": 1}), vec![])]
fn steps_down(#[case] value: Value, #[case] expected: Vec<Value>) {
    // The origin's rounding is itself, so nothing but an equal point is
    // offered, and equal values are filtered out.
    let expected: Vec<Value> = expected.into_iter().filter(|v| v != &value).collect();
    assert_eq!(ladder("x", &value), expected);
}

#[test]
fn words_step_to_their_first_character() {
    assert_eq!(ladder("text", &json!("Every frame")), vec![json!("E")]);
    assert_eq!(ladder("text", &json!("E")), Vec::<Value>::new());
    assert_eq!(ladder("font", &json!("Every frame")), Vec::<Value>::new());
}

#[test]
fn every_step_is_simpler() {
    for n in [123.456, -0.001, 1e9, 7.0, 0.5, 99.95] {
        for step in ladder("x", &json!(n)) {
            let s = step.as_f64().unwrap();
            assert!(
                step.to_string().len() <= json!(n).to_string().len(),
                "{n} -> {step}"
            );
            assert_ne!(s, n);
        }
    }
}
