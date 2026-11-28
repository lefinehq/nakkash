//! Unit tests for `src/first.rs`.

use rstest::rstest;

use super::*;
use crate::set::{FontQuery, FontSet};

#[rstest]
#[case::regular("InterVariable")]
#[case::bold("InterVariable-Bold")]
fn inters_first_baseline_is_its_d_in_whole_thousandths(#[case] name: &str) {
    let set = FontSet::builtin();
    let face = set.find(&FontQuery::PostScript(name.into())).unwrap();
    // Inter's `d` reaches 1490 of 2048 units, 0.72754 em; its ascent is 0.969.
    let BelowTop::D(d) = below_top(face) else {
        panic!("Inter has a `d`: {:?}", below_top(face));
    };
    assert!((d - 0.728).abs() < 1e-12, "{d}");
}

#[test]
fn a_face_without_a_d_sits_its_line_ascent_down() {
    let with_d = fixture(crate::test_support::FIXTURE.to_vec());
    assert!(matches!(below_top(&with_d), BelowTop::D(_)));
    let without_d = fixture(crate::test_support::without('d'));
    assert_eq!(below_top(&without_d), BelowTop::Ascent);
}

#[rstest]
#[case::latin(0.7, 0.9, true)]
#[case::short_but_an_ascender(0.28, 0.9, true)]
#[case::a_symbols_d(0.09, 0.9, false)]
#[case::just_too_short(0.26, 0.9, false)]
#[case::flat(0.0, 0.9, false)]
#[case::below_the_baseline(-0.5, 0.9, false)]
#[case::broken(f64::NAN, 0.9, false)]
#[case::too_tall(5.0, 0.9, false)]
#[case::no_ascent_to_hold_it_to(0.7, f64::NAN, true)]
#[case::a_zero_ascent(0.7, 0.0, true)]
fn a_d_is_an_ascender_when_it_is_tall_enough(
    #[case] d: f64,
    #[case] ascent: f64,
    #[case] taken: bool,
) {
    assert_eq!(is_ascender(d, ascent), taken);
}

/// The only face of `bytes`, a copy of the fixture font.
fn fixture(bytes: Vec<u8>) -> Face {
    let mut set = FontSet::new();
    set.add_bytes(bytes, "fixture.ttf")
        .expect("the fixture is a font");
    set.faces()[0].clone()
}
