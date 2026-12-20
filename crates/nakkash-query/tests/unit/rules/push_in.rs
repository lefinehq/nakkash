//! Unit tests for `src/rules/push_in.rs`. Push-ins of whole scenes are
//! tested with the check in `check.rs`.

use super::*;
use nakkash_scene::{Track, evaluate, walk};
use pretty_assertions::assert_eq;
use rstest::rstest;

#[rstest]
// Laid out smaller than 1, a pivot is still measured at its full size.
#[case::starts_below_1(PropertyTrack::Whole(Track::constant(Value::Point([0.8, 0.8]))), [1.0, 1.0])]
#[case::starts_at_1(PropertyTrack::Whole(Track::constant(Value::Point([1.0, 1.0]))), [1.0, 1.0])]
#[case::starts_above_1(
    PropertyTrack::Whole(Track::constant(Value::Point([1.02, 1.02]))),
    [1.02, 1.02]
)]
#[case::axis_by_axis(
    PropertyTrack::Split(vec![
        Track::constant(Value::Number(0.5)),
        Track::constant(Value::Number(1.5)),
    ]),
    [1.0, 1.5]
)]
fn a_pivot_is_laid_out_at_its_first_key_or_1(
    #[case] track: PropertyTrack,
    #[case] expected: [f64; 2],
) {
    assert_eq!(laid_out_scale(&track), Some(expected));
}

#[test]
fn the_canvases_follow_the_walk_in_and_out_of_compositions() {
    // `card` shows the 400x200 composition centred at 850 500: its canvas
    // runs 650..1050 by 400..600; `after` is back on the scene's canvas.
    let scene = nakkash_format::parse_document(
        r#"{"nakkash":1,"size":"1000x1000","dur":"1s",
        "comps":{"card":{"size":"400x200","dur":"1s","layers":[{"id":"title","rect":"10x10"}]}},
        "layers":[{"id":"card","comp":"card","position":[850,500]},{"id":"after","rect":"10x10"}]}"#,
    )
    .unwrap()
    .scene()
    .clone();
    let mut fonts = nakkash_text::Typesetter::new(nakkash_text::FontSet::builtin());
    let graph = nakkash_scene::compile(&scene, &mut fonts).unwrap();
    let state = evaluate(&graph, 0.0);
    let mut canvases = Canvases::new();
    let mut seen = Vec::new();
    for visit in walk(&graph, &state) {
        canvases.enter(&visit, &graph);
        seen.push((visit.address().to_string(), canvases.at(visit.depth())));
    }
    let card = Some(Rect::new(650.0, 400.0, 1050.0, 600.0));
    assert_eq!(
        seen,
        [
            ("card".into(), Some(None)),
            ("card/title".into(), Some(card)),
            ("after".into(), Some(None)),
        ]
    );
    assert_eq!(canvases.at(1), None);
}
