//! Unit tests for `src/fix.rs`. The fixes of whole scenes, applied through
//! the edit path, are tested with the check in `check.rs`.

use super::*;
use pretty_assertions::assert_eq;
use rstest::rstest;

/// A frame of a layer at `bounds`, with nothing to cut it, anchored at
/// its middle.
fn seen(bounds: Rect) -> Seen {
    Seen {
        bounds,
        masked: None,
        clip: None,
        anchor: bounds.center(),
    }
}

/// A sweep of words over the frames `frames`.
fn words(frames: &[Rect]) -> Sweep {
    Sweep {
        frames: frames.iter().map(|&b| seen(b)).collect(),
        bleeds: false,
    }
}

/// A sweep of a shape, which may bleed, over the frames `frames`.
fn shape(frames: &[Rect]) -> Sweep {
    Sweep {
        bleeds: true,
        ..words(frames)
    }
}

const AREA: Rect = Rect::new(0.0, 0.0, 1000.0, 500.0);
const AIM: Rect = Rect::new(50.0, 25.0, 950.0, 475.0);

#[test]
fn a_sweep_keeps_each_frame_once_in_a_row() {
    let a = Rect::new(0.0, 0.0, 100.0, 10.0);
    let b = Rect::new(80.0, 0.0, 130.0, 40.0);
    let mut sweep = words(&[a]);
    for next in [a, b, b, a] {
        sweep.add(words(&[next]));
    }
    assert_eq!(sweep, words(&[a, b, a]));
}

#[test]
fn a_sweep_bleeds_only_when_every_frame_may() {
    let r = Rect::new(0.0, 0.0, 1.0, 1.0);
    let mut both = shape(&[r]);
    both.add(shape(&[r]));
    assert!(both.bleeds);
    both.add(words(&[r]));
    assert!(!both.bleeds);
}

#[rstest]
// About its anchor, a frame shrinks towards it; its clip stays.
#[case::about_its_anchor(Point::new(100.0, 50.0), 0.5, Rect::new(100.0, 25.0, 200.0, 75.0))]
#[case::unscaled(Point::new(0.0, 50.0), 1.0, Rect::new(100.0, 0.0, 300.0, 100.0))]
fn a_scaled_frame_shrinks_about_its_anchor(
    #[case] anchor: Point,
    #[case] k: f64,
    #[case] expected: Rect,
) {
    let clip = Some(Rect::new(0.0, 0.0, 10.0, 10.0));
    let frame = Seen {
        bounds: Rect::new(100.0, 0.0, 300.0, 100.0),
        masked: None,
        clip,
        anchor,
    };
    let sweep = Sweep {
        frames: vec![frame],
        bleeds: false,
    }
    .scaled(k);
    assert_eq!(sweep.frames[0].bounds, expected);
    assert_eq!(sweep.frames[0].clip, clip);
}

#[rstest]
#[case::inside(Vec2::ZERO, true)]
#[case::moved_out(Vec2::new(60.0, 0.0), false)]
#[case::moved_in(Vec2::new(-10.0, 0.0), true)]
fn a_sweep_lands_when_both_axes_lie_inside(#[case] by: Vec2, #[case] lands: bool) {
    let sweep = words(&[Rect::new(50.0, 50.0, 960.0, 100.0)]);
    assert_eq!(sweep.lands(by, Rect::new(0.0, 0.0, 1000.0, 500.0)), lands);
}

#[test]
fn a_bleeding_sweep_lands_past_both_sides_but_words_do_not() {
    let wide = Rect::new(-50.0, 0.0, 1050.0, 100.0);
    assert!(shape(&[wide]).lands(Vec2::ZERO, AREA));
    assert!(!words(&[wide]).lands(Vec2::ZERO, AREA));
}

#[test]
fn frames_that_fit_one_by_one_but_not_together_do_not_land() {
    // Each frame is 600 wide, inside a 1000 area; together they sweep 1100,
    // which no move brings in, even for a shape that may bleed.
    let sweep = shape(&[
        Rect::new(-50.0, 0.0, 550.0, 100.0),
        Rect::new(450.0, 0.0, 1050.0, 100.0),
    ]);
    assert!(!sweep.lands(Vec2::ZERO, AREA));
    assert_eq!(sweep.shift(AREA, AIM).x, 0.0);
}

#[test]
fn a_frame_bleeds_by_its_own_size_not_by_the_others() {
    // A long line that bleeds past both sides, then a dot past the right
    // edge: the dot must come in, though the line is wider than the area
    // (case `relation-fix-clears-067dca43`).
    let sweep = shape(&[
        Rect::new(-100.0, 100.0, 1200.0, 102.0),
        Rect::new(1010.0, 100.0, 1012.0, 102.0),
    ]);
    assert!(!sweep.lands(Vec2::ZERO, AREA));
    let by = sweep.shift(AREA, AIM);
    assert_eq!(by, Vec2::new(-62.0, 0.0));
    assert!(sweep.lands(by, AIM));
}

/// A frame of a layer whose composition's canvas, at `clip`, cuts it.
fn clipped(bounds: Rect, clip: Rect) -> Sweep {
    Sweep {
        frames: vec![Seen {
            clip: Some(clip),
            ..seen(bounds)
        }],
        bleeds: true,
    }
}

#[test]
fn a_clip_stays_while_the_layer_moves() {
    // 200 px wide, its left 100 cut by a canvas edge at -50: what shows is
    // 50 px, but moving it in shows more of it, so it moves by its own box
    // (case `relation-fix-clears-9416e8a5`).
    let sweep = clipped(
        Rect::new(-150.0, 100.0, 50.0, 200.0),
        Rect::new(-50.0, -50.0, 2000.0, 1000.0),
    );
    let by = sweep.shift(AREA, AIM);
    assert_eq!(by, Vec2::new(200.0, 0.0));
    assert!(sweep.lands(by, AIM));
    // Moved by what shows alone, the rest comes in past the edge.
    assert!(!sweep.lands(Vec2::new(100.0, 0.0), AIM));
}

#[test]
fn a_clip_inside_the_aim_keeps_that_side_in() {
    // The canvas edge at 100 already keeps the left side in, whatever the
    // move; only the right side, 30 past the aim, must come in.
    let sweep = clipped(
        Rect::new(-500.0, 100.0, 980.0, 200.0),
        Rect::new(100.0, 0.0, 2000.0, 500.0),
    );
    assert_eq!(sweep.shift(AREA, AIM), Vec2::new(-30.0, 0.0));
    assert!(sweep.lands(Vec2::new(-30.0, 0.0), AIM));
}

#[test]
fn a_layer_moved_out_of_its_clip_does_not_land() {
    let sweep = clipped(
        Rect::new(100.0, 100.0, 200.0, 200.0),
        Rect::new(0.0, 0.0, 300.0, 300.0),
    );
    assert!(!sweep.lands(Vec2::new(500.0, 0.0), AREA));
}

#[rstest]
// Moved 50 right, a frame wholly left of the canvas comes 10 px onto it
// across its edge, which is measured there; moved 20, it stays off.
#[case::brought_across_the_edge(Vec2::new(50.0, 0.0), false)]
#[case::left_off(Vec2::new(20.0, 0.0), true)]
fn a_frame_off_the_canvas_stays_off_or_lands(#[case] by: Vec2, #[case] ok: bool) {
    let off = words(&[Rect::new(-140.0, 100.0, -40.0, 200.0)]);
    assert_eq!(off.stays_off_or_lands(by, AREA, AIM), ok);
}

const AXIS_AREA: (f64, f64) = (0.0, 1000.0);
const AXIS_AIM: (f64, f64) = (50.0, 950.0);

/// One unclipped frame over `own`.
fn span(own: (f64, f64)) -> Span {
    Span {
        own,
        clip: (f64::NEG_INFINITY, f64::INFINITY),
        size: own.1 - own.0,
    }
}

#[rstest]
#[case::inside_the_aim_does_not_move((100.0, 200.0), 0.0)]
#[case::past_the_high_edge_is_clamped_into_the_aim((900.0, 1030.0), -80.0)]
#[case::past_the_low_edge_is_clamped_into_the_aim((-10.0, 90.0), 60.0)]
#[case::too_big_for_the_aim_is_clamped_into_the_area((30.0, 1010.0), -10.0)]
#[case::too_big_for_the_area_does_not_move((-100.0, 1100.0), 0.0)]
#[case::whole_pixels((900.0, 950.5), -1.0)]
fn a_sweep_moves(#[case] own: (f64, f64), #[case] expected: f64) {
    assert_eq!(
        axis_shift(&[span(own)], false, AXIS_AREA, AXIS_AIM),
        expected
    );
}

#[test]
fn exact_pixels_when_rounding_would_leave_the_target() {
    // 899.8 wide in a 900 aim: rounding 0.6 up to 1 would push the
    // other edge out, so the exact move is kept.
    let s = axis_shift(&[span((49.4, 949.2))], false, AXIS_AREA, AXIS_AIM);
    assert!((s - 0.6).abs() < 1e-9, "{s}");
}

#[test]
fn every_frame_moves_by_one_amount() {
    // One frame 80 past the aim's high edge, another 50 inside its low
    // edge: no move brings both into the aim, so they move into the area,
    // by the least that brings the first in.
    let spans = [span((900.0, 1030.0)), span((100.0, 200.0))];
    assert_eq!(axis_shift(&spans, false, AXIS_AREA, AXIS_AIM), -30.0);
    // With room for both, the aim takes them.
    let spans = [span((900.0, 1030.0)), span((200.0, 300.0))];
    assert_eq!(axis_shift(&spans, false, AXIS_AREA, AXIS_AIM), -80.0);
}

#[rstest]
#[case::area_size_past_high_edge((100.0, 1100.0), -100.0)]
#[case::between_aim_and_area_past_high_edge((100.0, 1060.0), -60.0)]
#[case::between_aim_and_area_past_low_edge((-40.0, 920.0), 40.0)]
#[case::between_aim_and_area_already_inside((20.0, 980.0), 0.0)]
#[case::larger_than_area_bleeds_both((-50.0, 1050.0), 0.0)]
fn a_bleeding_span_between_aim_and_area_still_moves_into_area(
    #[case] own: (f64, f64),
    #[case] expected: f64,
) {
    assert_eq!(
        axis_shift(&[span(own)], true, AXIS_AREA, AXIS_AIM),
        expected
    );
}

#[test]
fn a_bleeding_frame_between_aim_and_area_intersects_with_frames_that_fit_aim() {
    // Both frames fit: -60 keeps the 960 px frame in area (40..1000) and the
    // 100 px frame in aim (140..240).
    let spans = [span((100.0, 1060.0)), span((200.0, 300.0))];
    assert_eq!(axis_shift(&spans, true, AXIS_AREA, AXIS_AIM), -60.0);
    // Frame 2 cannot reach aim (50..950) without pushing frame 1 past area's
    // high edge (1000), so the shift falls back to area alone (-60).
    let spans = [span((100.0, 1060.0)), span((100.0, 120.0))];
    assert_eq!(axis_shift(&spans, true, AXIS_AREA, AXIS_AIM), -60.0);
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
    assert_eq!(seen.and(Some(parent)), expected);
}

#[test]
fn a_frame_seen_through_a_camera_turns() {
    assert_eq!(Frame::Steady(Affine::IDENTITY).and(None), Frame::Turning);
    assert_eq!(Frame::Unseen.and(None), Frame::Turning);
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
