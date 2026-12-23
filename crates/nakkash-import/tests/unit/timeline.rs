//! Unit tests for `src/timeline.rs`: fades, levels and loops, whatever
//! format they come from.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

#[test]
fn a_level_in_decibels_is_never_below_silence() {
    let level = |gain: f64| match decibels(Stream::Static(Value::Number(gain))) {
        Stream::Static(Value::Vector2([left, _])) => left,
        other => panic!("{other:?}"),
    };
    assert_eq!(level(1.0), 0.0);
    assert_eq!(level(0.1), -20.0);
    assert_eq!(level(0.0), SILENCE);
    assert_eq!(level(1e-30), SILENCE);
}

#[rstest]
#[case::even(Curve::Even, 0.5)]
#[case::power(Curve::Power, std::f64::consts::FRAC_1_SQRT_2)]
#[case::late(Curve::Late, 1.0 - std::f64::consts::FRAC_1_SQRT_2)]
#[case::smooth(Curve::Smooth, 0.5)]
fn a_curve_goes_from_nothing_to_all(#[case] curve: Curve, #[case] half: f64) {
    let near = |share: f64, value: f64| assert!((curve.at(share) - value).abs() < 1e-12);
    near(0.0, 0.0);
    near(0.5, half);
    near(1.0, 1.0);
}

#[test]
fn a_clip_shows_for_as_long_as_its_fades() {
    let mut fades = Fades::default();
    let cut = Span {
        start: 2.0,
        end: 5.0,
    };
    assert_eq!(fades.span(cut), cut);
    fades.comes_in([1.5, 2.5], [0.0, 1.0], Curve::Even);
    fades.goes_out([4.0, 5.0], [0.0, 1.0], Curve::Even);
    assert_eq!(
        fades.span(cut),
        Span {
            start: 1.5,
            end: 5.0
        }
    );
    assert_eq!(fades.out.map(|fade| fade.shown), Some([1.0, 0.0]));
}

#[test]
fn what_shows_itself_through_others_closes_a_loop() {
    assert_eq!(
        loops(&[vec![1, 2], vec![2], vec![0], vec![3], vec![0]]),
        HashSet::from([(2, 0), (3, 3)])
    );
    // One long chain is no loop, and no recursion.
    let chain: Vec<Vec<usize>> = (1..=100_000)
        .map(|next| vec![next])
        .chain([vec![]])
        .collect();
    assert!(loops(&chain).is_empty());
}

#[test]
fn a_frame_no_composition_can_have_has_no_sides() {
    assert_eq!(sides([1920, 1080]), Some([1920, 1080]));
    assert_eq!(sides([0, 1080]), None);
    assert_eq!(sides([70_000, 1080]), None);
}

#[test]
fn a_shadow_is_an_effect_whose_opacity_is_a_level() {
    let Child::Property(opacity) = &shadow(
        Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        },
        100.0,
        135.0,
        7.0,
        40.0,
    )
    .children[1] else {
        panic!("a property");
    };
    assert_eq!(opacity.match_name, "ADBE Drop Shadow-0002");
    let Stream::Static(Value::Number(level)) = opacity.value else {
        panic!("a number");
    };
    assert!((level - 255.0).abs() < 1e-9);
}

#[test]
fn a_transition_joins_the_clips_whose_edges_are_in_it() {
    let clips = [[0.0, 2.0], [2.0, 4.0], [5.0, 6.0]].map(|[start, end]| Span { start, end });
    assert_eq!(joined(&clips, [1.5, 2.5]), (Some(0), Some(1)));
    assert_eq!(joined(&clips, [0.0, 1.0]), (None, Some(0)));
    assert_eq!(joined(&clips, [5.5, 6.0]), (Some(2), None));
    assert_eq!(joined(&clips, [4.2, 4.8]), (None, None));
}
