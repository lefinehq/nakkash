//! Unit tests for `src/rules/mod.rs`.

use super::*;
use rstest::rstest;

const AREA: (f64, f64) = (0.0, 1000.0);

#[test]
fn each_rule_has_its_own_code_and_is_suppressed_only_by_an_earlier_rule() {
    for (i, rule) in RULES.iter().enumerate() {
        assert!(
            RULES[..i].iter().all(|earlier| earlier.code != rule.code),
            "{}",
            rule.code
        );
        if let Some(by) = rule.suppressed_by {
            assert!(
                RULES[..i].iter().any(|earlier| earlier.code == by),
                "{} is suppressed by {by}, which must run before it",
                rule.code
            );
        }
    }
}

#[rstest]
#[case::inside((100.0, 200.0), false, None)]
#[case::past_the_high_side((900.0, 1030.0), false, Some(30.0))]
#[case::past_the_low_side((-10.0, 90.0), false, Some(10.0))]
// Larger than the area: bleed for a shape, cut for words, by its farther side.
#[case::a_larger_shape_bleeds((-20.0, 1050.0), true, None)]
#[case::larger_words_are_cut((-20.0, 1050.0), false, Some(50.0))]
// A shape that fits is measured like anything else.
#[case::a_shape_that_fits_is_measured((900.0, 1030.0), true, Some(30.0))]
fn an_axis_is_measured_unless_it_bleeds(
    #[case] span: (f64, f64),
    #[case] bleeds: bool,
    #[case] expected: Option<f64>,
) {
    assert_eq!(axis_amount(span, AREA, bleeds), expected);
}
