//! Unit tests for `src/shorthand/ik.rs`.

use super::*;
use rstest::rstest;

#[test]
fn an_ik_names_its_target_and_defaults_the_rest() {
    assert_eq!(
        "goal".parse::<Ik>().unwrap(),
        Ik {
            target: "goal".into(),
            bend: Bend::Clockwise,
            pole: None,
            stretch: false
        }
    );
}

#[test]
fn an_ik_may_bend_aim_at_a_pole_and_stretch() {
    assert_eq!(
        " goal  ccw pole knee stretch ".parse::<Ik>().unwrap(),
        Ik {
            target: "goal".into(),
            bend: Bend::Anticlockwise,
            pole: Some("knee".into()),
            stretch: true
        }
    );
    assert_eq!(
        "goal stretch".parse::<Ik>().unwrap(),
        Ik {
            target: "goal".into(),
            bend: Bend::Clockwise,
            pole: None,
            stretch: true
        }
    );
    // The target is the first word, whatever it is called.
    assert_eq!("pole".parse::<Ik>().unwrap().target, "pole");
}

#[rstest]
#[case("")]
#[case("goal left")]
#[case("goal pole")]
#[case("goal stretch ccw")]
#[case("goal pole knee cw")]
#[case("goal stretchy")]
fn a_bad_ik_says_what_it_takes(#[case] text: &str) {
    let e = text.parse::<Ik>().unwrap_err();
    assert_eq!(
        (e.kind, e.expected.as_deref()),
        (crate::Kind::Syntax, Some(EXPECTED)),
        "{text:?}"
    );
}

#[test]
fn every_bend_has_its_name_and_sign() {
    for (name, bend) in BENDS {
        assert_eq!(bend.name(), name);
    }
    assert_eq!(Bend::Clockwise.sign(), 1.0);
    assert_eq!(Bend::Anticlockwise.sign(), -1.0);
}

mod never_panics {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn ik_any_string(s in ".*") {
            let _ = s.parse::<Ik>();
        }

        #[test]
        fn ik_short_printable_ascii(s in "[ -~]{0,40}") {
            let _ = s.parse::<Ik>();
        }
    }
}
