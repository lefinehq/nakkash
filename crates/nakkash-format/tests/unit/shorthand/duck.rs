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
#[case::a_setting_twice("voice hold 0s hold 1s", Kind::Syntax)]
#[case::no_setting("voice 12dB fade 1s", Kind::Syntax)]
#[case::a_setting_without_its_value("voice 12dB hold", Kind::Syntax)]
#[case::a_time_that_is_none("voice 12dB hold 1", Kind::Syntax)]
#[case::above_full_scale("voice above 3dB", Kind::OutOfRange)]
fn what_is_no_duck_is_refused(#[case] text: &str, #[case] kind: Kind) {
    assert_eq!(text.parse::<Duck>().expect_err("no duck").kind, kind);
}

#[rstest]
#[case::a_voice("voice", "-40dB 0.2s 1s 0.6s")]
#[case::a_drum("kick 6dB above -24dB attack 0s hold 0s release 4f", "-24dB 0s 0s 4f")]
#[case::in_any_order("kick release 0.1s hold 0.05s", "-40dB 0.2s 0.05s 0.1s")]
#[case::called_as_a_setting_is("hold release attack 2f", "-40dB 2f 1s 0.6s")]
fn a_duck_may_say_when_and_how_fast(#[case] text: &str, #[case] expected: &str) {
    let duck: Duck = text.parse().expect("a duck");
    let said = format!(
        "{}dB {} {} {}",
        duck.above, duck.attack, duck.hold, duck.release
    );
    assert_eq!(said, expected);
}

#[test]
fn a_word_before_a_level_is_a_layer() {
    let duck: Duck = "voice hold 12dB".parse().expect("a duck");
    assert_eq!((duck.under.len(), duck.by), (2, 12.0));
}

proptest! {
    #[test]
    fn parsing_never_panics(text in "\\PC*") {
        let _ = text.parse::<Duck>();
    }
}
