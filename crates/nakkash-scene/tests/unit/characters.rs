//! Unit tests for `src/characters.rs`: how offsets wrap within their
//! groups or run anywhere, how a value is approached, and the names the
//! tables answer to. What the changes draw is tested with the animators
//! (`tests/unit/animate.rs`).

use super::*;
use nakkash_format::item::{ANIMATORS, CHAR_ALIGNS};
use rstest::rstest;

#[rstest]
// Capitals, small letters and digits come round within their own kind.
#[case::capital('A', 1, 'B')]
#[case::capital_wraps('Z', 1, 'A')]
#[case::capital_back('A', -1, 'Z')]
#[case::small_wraps('y', 3, 'b')]
#[case::digit('9', 2, '1')]
// The template's offset: a whole turn and more of the digits.
#[case::digit_many('5', 19, '4')]
// Symbols wrap within their run between letters and digits.
#[case::symbol('/', 1, '!')]
#[case::bracket('`', 1, '[')]
#[case::hiragana('\u{3096}', 1, '\u{3041}')]
#[case::hangul('\u{AC00}', -1, '\u{D7A3}')]
// A character in no group, such as a space, stays.
#[case::space(' ', 5, ' ')]
#[case::accented('é', 5, 'é')]
fn case_and_digits_wrap_within_their_group(#[case] from: char, #[case] by: i64, #[case] to: char) {
    assert_eq!(within_group(u32::from(from), by), Some(u32::from(to)));
}

#[test]
fn unicode_runs_anywhere_but_past_its_ends() {
    assert_eq!(anywhere(u32::from('Z'), 1), Some(u32::from('[')));
    assert_eq!(anywhere(u32::from(' '), 123), Some(155));
    assert_eq!(anywhere(5, -6), None);
    assert_eq!(anywhere(u32::from(char::MAX), 1), None);
}

#[rstest]
// Fully chosen, the value itself; half chosen, half way, rounded.
#[case::full(65, 155.0, 1.0, Some(155))]
#[case::half(65, 155.0, 0.5, Some(110))]
#[case::rounded(65, 66.0, 0.5, Some(66))]
// A negative choice moves away from it, and below 0 is no character.
#[case::negative(65, 155.0, -0.5, Some(20))]
#[case::below_zero(65, 155.0, -1.0, None)]
fn a_value_is_approached_by_the_choice(
    #[case] from: u32,
    #[case] to: f64,
    #[case] amount: f64,
    #[case] expected: Option<u32>,
) {
    assert_eq!(towards(from, to, amount), expected);
}

#[test]
fn groups_do_not_overlap() {
    for (i, a) in GROUPS.iter().enumerate() {
        for b in &GROUPS[i + 1..] {
            assert!(a.end() < b.start() || b.end() < a.start(), "{a:?} {b:?}");
        }
    }
}

#[test]
fn every_alignment_and_range_the_format_names_has_a_rule() {
    let names: Vec<&str> = ALIGNS.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, CHAR_ALIGNS);
    assert_eq!(room("center"), Some(0.5));
    assert_eq!(room("kerning"), None);
    let animator = &ANIMATORS[0];
    let ranges = animator
        .settings
        .iter()
        .find(|s| s.name == "char-range")
        .unwrap();
    let rules: Vec<&str> = RANGES.iter().map(|(name, _)| *name).collect();
    assert_eq!(rules, ranges.choices);
}
