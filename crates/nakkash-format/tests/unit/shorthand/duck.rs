//! Unit tests for `src/shorthand/duck.rs`.

use super::*;
use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

#[rstest]
#[case::one_sound("voice", &["voice"], 10.0)]
#[case::several(" line-1  line-2 ", &["line-1", "line-2"], 10.0)]
#[case::how_far("voice 12dB", &["voice"], 12.0)]
#[case::in_between("line-1 line-2 4.5dB", &["line-1", "line-2"], 4.5)]
fn a_duck_names_the_sounds_and_how_far(
    #[case] text: &str,
    #[case] under: &[&str],
    #[case] by: f64,
) {
    let duck: Duck = text.parse().expect("a duck");
    assert_eq!(
        (duck.under, duck.by),
        (under.iter().map(ToString::to_string).collect(), by)
    );
}

#[rstest]
#[case::nothing("", Kind::Syntax)]
#[case::only_a_level("12dB", Kind::Syntax)]
#[case::no_unit("voice 12", Kind::Syntax)]
#[case::no_number("voice 1.2.3dB", Kind::Syntax)]
#[case::up("voice -12dB", Kind::OutOfRange)]
#[case::not_at_all("voice 0dB", Kind::OutOfRange)]
#[case::past_silence("voice 61dB", Kind::OutOfRange)]
#[case::one_twice("voice voice", Kind::Invalid)]
fn what_is_no_duck_is_refused(#[case] text: &str, #[case] kind: Kind) {
    assert_eq!(text.parse::<Duck>().expect_err("no duck").kind, kind);
}

proptest! {
    #[test]
    fn parsing_never_panics(text in "\\PC*") {
        let _ = text.parse::<Duck>();
    }
}
