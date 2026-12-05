//! Unit tests for `src/fix.rs`. The fixes of whole scenes, applied through
//! the edit path, are tested with the check in `check.rs`.

use super::*;
use pretty_assertions::assert_eq;
use rstest::rstest;

/// A sweep of words over `bounds` whose anchor covers `anchors`.
fn words(bounds: Rect, anchors: Rect) -> Sweep {
    Sweep {
        bounds,
        anchors,
        largest: Vec2::new(bounds.width(), bounds.height()),
        bleeds: false,
    }
}

#[test]
fn a_sweep_grows_by_each_frame_and_keeps_its_largest_box() {
    let first = Sweep::of(
        Rect::new(0.0, 0.0, 100.0, 10.0),
        Rect::new(0.0, 0.0, 100.0, 10.0),
        Point::new(50.0, 5.0),
        false,
    );
    let next = Sweep::of(
        Rect::new(80.0, 0.0, 130.0, 40.0),
        Rect::new(80.0, 0.0, 130.0, 40.0),
        Point::new(90.0, 20.0),
        false,
    );
    assert_eq!(
        first.and(next),
        Sweep {
            bounds: Rect::new(0.0, 0.0, 130.0, 40.0),
            anchors: Rect::new(50.0, 5.0, 90.0, 20.0),
            largest: Vec2::new(100.0, 40.0),
            bleeds: false,
        }
    );
}

#[test]
fn a_sweep_bleeds_only_when_every_frame_may() {
    let shape = Sweep::of(Rect::ZERO, Rect::ZERO, Point::ZERO, true);
    let text = Sweep::of(Rect::ZERO, Rect::ZERO, Point::ZERO, false);
    assert!(shape.and(shape).bleeds);
    assert!(!shape.and(text).bleeds);
}

#[rstest]
// About one anchor, the box shrinks towards it.
#[case::about_one_anchor(
    Rect::new(100.0, 0.0, 300.0, 100.0),
    Rect::new(100.0, 50.0, 100.0, 50.0),
    0.5,
    Rect::new(100.0, 25.0, 200.0, 75.0)
)]
// Anchors spread over 100 px keep that spread: 0.5 of 300 plus 0.5 of 100.
#[case::about_moving_anchors(
    Rect::new(0.0, 0.0, 300.0, 100.0),
    Rect::new(0.0, 50.0, 100.0, 50.0),
    0.5,
    Rect::new(0.0, 25.0, 200.0, 75.0)
)]
#[case::unscaled(
    Rect::new(0.0, 0.0, 300.0, 100.0),
    Rect::new(0.0, 50.0, 100.0, 50.0),
    1.0,
    Rect::new(0.0, 0.0, 300.0, 100.0)
)]
fn a_scaled_sweep_holds_every_frame_scaled_about_its_anchor(
    #[case] bounds: Rect,
    #[case] anchors: Rect,
    #[case] k: f64,
    #[case] expected: Rect,
) {
    let scaled = words(bounds, anchors).scaled(k);
    assert_eq!(scaled.bounds, expected);
    assert_eq!(
        scaled.largest,
        Vec2::new(bounds.width(), bounds.height()) * k
    );
}

#[rstest]
#[case::inside(Vec2::ZERO, true)]
#[case::moved_out(Vec2::new(60.0, 0.0), false)]
#[case::moved_in(Vec2::new(-10.0, 0.0), true)]
fn a_sweep_lands_when_both_axes_lie_inside(#[case] by: Vec2, #[case] lands: bool) {
    let sweep = words(Rect::new(50.0, 50.0, 960.0, 100.0), Rect::ZERO);
    assert_eq!(sweep.lands(by, Rect::new(0.0, 0.0, 1000.0, 500.0)), lands);
}

#[test]
fn a_bleeding_sweep_lands_past_both_sides_but_words_do_not() {
    let wide = Rect::new(-50.0, 0.0, 1050.0, 100.0);
    let area = Rect::new(0.0, 0.0, 1000.0, 500.0);
    let shape = Sweep {
        bleeds: true,
        ..words(wide, Rect::ZERO)
    };
    assert!(shape.lands(Vec2::ZERO, area));
    assert!(!words(wide, Rect::ZERO).lands(Vec2::ZERO, area));
}

#[test]
fn a_sweep_wider_than_any_one_frame_is_measured_as_a_whole() {
    // Each frame is 600 wide, inside a 1000 area; together they sweep 1100,
    // which no move brings in, even for a shape that may bleed.
    let shape = Sweep {
        bleeds: true,
        largest: Vec2::new(600.0, 100.0),
        ..words(Rect::new(-50.0, 0.0, 1050.0, 100.0), Rect::ZERO)
    };
    assert!(!shape.lands(Vec2::ZERO, Rect::new(0.0, 0.0, 1000.0, 500.0)));
}

#[rstest]
#[case::the_first_is_steady(
    Frame::Unseen,
    Affine::translate((5.0, 5.0)),
    Frame::Steady(Affine::IDENTITY)
)]
// A parent that only moves keeps its scale and turn.
#[case::a_move_stays_steady(
    Frame::Steady(Affine::scale(2.0)),
    Affine::translate((40.0, 0.0)) * Affine::scale(2.0),
    Frame::Steady(Affine::scale(2.0))
)]
#[case::a_scale_turns(Frame::Steady(Affine::IDENTITY), Affine::scale(1.1), Frame::Turning)]
#[case::a_turn_turns(Frame::Steady(Affine::IDENTITY), Affine::rotate(0.1), Frame::Turning)]
#[case::turning_stays_turning(Frame::Turning, Affine::IDENTITY, Frame::Turning)]
fn a_frame_keeps_only_the_scale_and_turn(
    #[case] seen: Frame,
    #[case] parent: Affine,
    #[case] expected: Frame,
) {
    assert_eq!(seen.and(parent), expected);
}

#[rstest]
#[case::no_move(100.0, 0.0, true, vec![None])]
#[case::an_axis_that_does_not_follow(100.0, 30.0, false, vec![None])]
#[case::whole(100.0, 30.0, true, vec![Some(130.0)])]
#[case::rounded_then_down_then_up(
    340.0,
    -33.333_333,
    true,
    vec![Some(306.67), Some(306.66), Some(306.67)]
)]
fn a_moved_axis_may_print_rounded_either_way(
    #[case] from: f64,
    #[case] delta: f64,
    #[case] follows: bool,
    #[case] expected: Vec<Option<f64>>,
) {
    let mut expected = expected;
    expected.dedup();
    assert_eq!(choices(from, delta, follows), expected);
}

#[test]
fn hundredths_round_as_asked() {
    assert_eq!(hundredths(0.98026, f64::floor), 0.98);
    assert_eq!(hundredths(0.98026, f64::ceil), 0.99);
    assert_eq!(hundredths(306.666, f64::round), 306.67);
}

/// `at` as written: `x` and `y` each a number or `center`.
fn at(x: Coord, y: Coord) -> Placement {
    Placement::At {
        at: Position { x, y },
        extent: (1920.0, 1080.0),
    }
}

#[rstest]
#[case::at_keeps_center_on_an_axis_that_stays(
    at(Coord::Center, Coord::Px(1000.0)),
    [None, Some(926.0)],
    r#"at="center 926""#
)]
#[case::at_resolves_center_on_an_axis_that_moves(
    at(Coord::Center, Coord::Center),
    [Some(795.0), None],
    r#"at="795 center""#
)]
#[case::position_writes_both_numbers(
    Placement::Position([320.0, 600.0]),
    [Some(155.0), None],
    "position=[155,600]"
)]
#[case::position_with_decimals(
    Placement::Position([320.0, 600.5]),
    [None, Some(306.66)],
    "position=[320,306.66]"
)]
fn a_placement_is_edited_in_its_own_key(
    #[case] placement: Placement,
    #[case] moved: [Option<f64>; 2],
    #[case] edit: &str,
) {
    assert_eq!(placement.edit(moved), edit);
}

#[rstest]
#[case::at_resolves_center_in_its_extent(at(Coord::Center, Coord::Px(40.0)), [960.0, 40.0])]
#[case::position_is_its_point(Placement::Position([320.0, 600.0]), [320.0, 600.0])]
fn a_placement_resolves_in_its_parents_coordinates(
    #[case] placement: Placement,
    #[case] expected: [f64; 2],
) {
    assert_eq!(placement.resolved(), expected);
}
