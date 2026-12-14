//! Unit tests for `src/shorthand/bone.rs`.

use super::*;
use rstest::rstest;

#[test]
fn a_bone_is_a_length_with_an_optional_limit() {
    assert_eq!(
        "180".parse::<Bone>().unwrap(),
        Bone {
            length: 180.0,
            limit: None
        }
    );
    assert_eq!(
        " 180  limit -10 150 ".parse::<Bone>().unwrap(),
        Bone {
            length: 180.0,
            limit: Some(Limit {
                min: -10.0,
                max: 150.0
            })
        }
    );
}

#[rstest]
#[case("", Kind::Syntax)]
#[case("long", Kind::Syntax)]
#[case("180 limit", Kind::Syntax)]
#[case("180 limit 10", Kind::Syntax)]
#[case("180 limit 10 20 30", Kind::Syntax)]
#[case("180 -10 150", Kind::Syntax)]
#[case("0", Kind::OutOfRange)]
#[case("-5", Kind::OutOfRange)]
#[case("180 limit 150 -10", Kind::OutOfRange)]
#[case("180 limit -180 180", Kind::OutOfRange)]
fn a_bad_bone_says_what_it_takes(#[case] text: &str, #[case] kind: Kind) {
    let e = text.parse::<Bone>().unwrap_err();
    assert_eq!(e.kind, kind, "{text:?}");
    assert!(e.expected.is_some(), "{text:?}");
}

#[rstest]
#[case(45.0, 45.0)]
#[case(-90.0, -10.0)]
#[case(170.0, 150.0)]
// A turn a whole turn past the window is read in it.
#[case(400.0, 40.0)]
#[case(-320.0, 40.0)]
// Behind the window, it holds at the nearer end.
#[case(-100.0, -10.0)]
#[case(-160.0, 150.0)]
fn a_limit_holds_a_turn_at_its_nearer_end(#[case] turn: f64, #[case] held: f64) {
    let limit = Limit {
        min: -10.0,
        max: 150.0,
    };
    assert!(
        (limit.clamp(turn) - held).abs() < 1e-9,
        "{turn} -> {}",
        limit.clamp(turn)
    );
}

mod never_panics {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn bone_any_string(s in ".*") {
            let _ = s.parse::<Bone>();
        }

        #[test]
        fn bone_short_printable_ascii(s in "[ -~]{0,40}") {
            let _ = s.parse::<Bone>();
        }
    }
}
