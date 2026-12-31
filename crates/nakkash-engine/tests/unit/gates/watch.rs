//! Unit tests for `src/gates/watch.rs`.

use crate::session::Session;
use rstest::rstest;

/// The lines both rules print of a scene of `size` and `dur` at 10 frames
/// a second, whose layers are `layers`.
fn lines(size: &str, dur: &str, layers: &str) -> Vec<String> {
    let json = format!(
        r##"{{"nakkash":1,"size":"{size}","fps":10,"dur":"{dur}","bg":"#FFFFFF","layers":[{layers}]}}"##
    );
    let session: Session = json.parse().expect("a scene");
    let report = super::super::pass(&session).expect("the gates").watch;
    report.violations.iter().map(ToString::to_string).collect()
}

/// A box that moves until `end`, in seconds, then stands.
fn moving_until(end: f64) -> String {
    format!(
        r##"{{"id":"box","rect":"40x40","fill":"#C0392B","at":"40 100","anim":{{"x":[["0s",40],["{end}s",400]]}}}}"##
    )
}

#[rstest]
#[case::moving_throughout("12s", 12.0, &[])]
#[case::a_closing_card("12s", 10.6, &[])]
#[case::stopped("12s", 9.0, &["W still scene 90-119f 3s >1.5"])]
#[case::a_short_card("9s", 2.0, &[])]
#[case::never_moving("12s", 0.0, &[])]
fn a_film_that_stands_still_is_reported(
    #[case] dur: &str,
    #[case] end: f64,
    #[case] expected: &[&str],
) {
    let layer = match end {
        0.0 => r##"{"id":"box","rect":"40x40","fill":"#C0392B","at":"40 100"}"##.to_owned(),
        end => moving_until(end),
    };
    assert_eq!(lines("480x270", dur, &layer), expected);
}

/// A black text of `size` px with `keys` after it.
fn text(id: &str, size: u32, keys: &str) -> String {
    format!(
        r##"{{"id":"{id}","text":"Read me","font":"Inter Variable {size} 500","fill":"#000000","at":"center center"{keys}}}"##
    )
}

#[rstest]
#[case::large(text("a", 32, ""), &[])]
#[case::small(text("a", 20, ""), &["W small_text a 0-29f 20px <32"])]
#[case::small_for_a_second(text("a", 20, r#","span":"0-10f""#), &[])]
#[case::beside_a_large_one([text("a", 20, ""), text("b", 60, "")].join(","), &[])]
#[case::drawn_larger(text("a", 20, r#","scale":2"#), &[])]
#[case::drawn_smaller(text("a", 60, r#","scale":0.25"#), &["W small_text a 0-29f 15px <32"])]
#[case::faint(text("a", 20, r#","opacity":0.5"#), &[])]
#[case::the_larger_is_named([text("a", 12, ""), text("b", 20, "")].join(","), &["W small_text b 0-29f 20px <32"])]
fn text_that_is_all_too_small_is_reported(#[case] layers: String, #[case] expected: &[&str]) {
    let expected: Vec<String> = expected.iter().map(ToString::to_string).collect();
    assert_eq!(lines("1920x1080", "3s", &layers), expected);
}

#[test]
fn small_text_may_be_meant() {
    let layer = text("a", 20, r#","check":{"small_text":"intended"}"#);
    let json = format!(
        r##"{{"nakkash":1,"size":"1080p","fps":10,"dur":"3s","bg":"#FFFFFF","layers":[{layer}]}}"##
    );
    let session: Session = json.parse().expect("a scene");
    let found = session.gates().expect("the gates").violations;
    assert!(found.is_empty(), "{found:?}");
}
