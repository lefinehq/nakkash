//! Unit tests for `src/repeater.rs`: where each copy stands, how it fades,
//! the order copies draw in and what the items after a repeater reach.

use super::*;
use crate::{ContentState, ShapeDraw, compile, evaluate};
use kurbo::{Point, Rect, Shape};
use nakkash_format::parse_document;
use nakkash_text::{FontSet, Typesetter};
use rstest::rstest;

/// The frame-0 draws of a scene whose one layer holds `shapes`, back to
/// front.
fn draws(shapes: &str) -> Vec<ShapeDraw> {
    draws_at(shapes, 0.0)
}

/// The draws at `frame` of a scene whose one layer holds `shapes`, back to
/// front.
fn draws_at(shapes: &str, frame: f64) -> Vec<ShapeDraw> {
    let json = format!(
        r#"{{"nakkash":1,"dur":"2s","fps":10,"layers":[{{"id":"a","shapes":[{shapes}]}}]}}"#
    );
    let doc = parse_document(&json).unwrap();
    let graph = compile(doc.scene(), &mut Typesetter::new(FontSet::builtin())).unwrap();
    match evaluate(&graph, frame).nodes.swap_remove(0).content {
        ContentState::Shapes(draws) => draws,
        other => panic!("not shapes: {other:?}"),
    }
}

/// The draws of a layer `{square, fill, repeater}` whose repeater holds
/// `copies` and the keys `rest`.
fn square(copies: f64, rest: &str) -> Vec<ShapeDraw> {
    draws(&format!(
        r##"{{"rect":[10,10]}},{{"fill":"#FFFFFF"}},{{"repeater":{copies}{rest}}}"##
    ))
}

/// Where a draw's outline lands in the layer: the middle of its box.
fn centre(draw: &ShapeDraw) -> Point {
    draw.transform
        .transform_rect_bbox(draw.outline.bounding_box())
        .center()
}

fn near(a: Point, b: Point) {
    assert!((a - b).hypot() < 1e-6, "{a:?} vs {b:?}");
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} vs {b}");
}

#[test]
fn copies_stand_a_position_apart_and_the_first_stays_in_place() {
    let d = square(3.0, r#","position":[20,5]"#);
    assert_eq!(d.len(), 3);
    // Back to front: with `below`, the first copy is drawn last, on top.
    near(centre(&d[2]), Point::new(0.0, 0.0));
    near(centre(&d[1]), Point::new(20.0, 5.0));
    near(centre(&d[0]), Point::new(40.0, 10.0));
}

#[test]
fn above_draws_each_copy_over_the_one_before() {
    let d = square(3.0, r#","position":[20,0],"composite":"above""#);
    near(centre(&d[0]), Point::new(0.0, 0.0));
    near(centre(&d[2]), Point::new(40.0, 0.0));
}

#[test]
fn the_default_steps_a_hundred_px_to_the_right() {
    let d = square(3.0, "");
    near(centre(&d[0]), Point::new(200.0, 0.0));
}

#[test]
fn turns_add_up_about_the_anchor_without_turning_the_moves() {
    // Copies turned 90° a step about (0, 50), moved 10 px right a step.
    let d = square(3.0, r#","position":[10,0],"anchor":[0,50],"rotate":90"#);
    near(centre(&d[2]), Point::new(0.0, 0.0));
    // (0, 0) turned 90° clockwise about (0, 50) is (50, 50), then moved.
    near(centre(&d[1]), Point::new(60.0, 50.0));
    near(centre(&d[0]), Point::new(20.0, 100.0));
}

#[test]
fn scale_is_a_power_of_the_step_about_the_anchor() {
    let d = square(3.0, r#","position":[0,0],"anchor":[100,0],"scale":[2,0.5]"#);
    let size = |draw: &ShapeDraw| {
        let r = draw
            .transform
            .transform_rect_bbox(draw.outline.bounding_box());
        (r.width(), r.height())
    };
    assert_eq!(size(&d[2]), (10.0, 10.0));
    assert_eq!(size(&d[1]), (20.0, 5.0));
    assert_eq!(size(&d[0]), (40.0, 2.5));
    // The anchor stays where it is: (0, 0) moves away from it.
    near(centre(&d[0]), Point::new(100.0 - 4.0 * 100.0, 0.0));
}

#[test]
fn a_negative_scale_mirrors_every_other_copy() {
    close(power(-0.5, 0.0), 1.0);
    close(power(-0.5, 1.0), -0.5);
    close(power(-0.5, 2.0), 0.25);
    close(power(2.0, 0.5), 2f64.sqrt());
}

#[test]
fn opacity_steps_a_copies_th_of_the_way_from_start_to_end() {
    let d = square(3.0, r#","start-opacity":1,"end-opacity":0.4"#);
    close(d[2].opacity, 1.0);
    close(d[1].opacity, 0.8);
    close(d[0].opacity, 0.6);
}

#[test]
fn a_fractional_count_draws_one_more_copy_faded_by_the_fraction() {
    let d = square(2.25, r#","position":[10,0]"#);
    assert_eq!(d.len(), 3);
    near(centre(&d[0]), Point::new(20.0, 0.0));
    close(d[0].opacity, 0.25);
    close(d[1].opacity, 1.0);
}

#[test]
fn no_copies_draw_nothing() {
    assert!(square(0.0, "").is_empty());
    assert!(square(0.5, "").len() == 1);
}

#[test]
fn an_offset_moves_every_copy_along_fractional_and_negative_alike() {
    let d = square(3.0, r#","offset":-1.5,"position":[10,0]"#);
    near(centre(&d[2]), Point::new(-15.0, 0.0));
    near(centre(&d[0]), Point::new(5.0, 0.0));
    // The offset does not change the fade.
    close(d[2].opacity, 1.0);
}

#[test]
fn a_paint_after_the_repeater_draws_every_copy_once_unfaded() {
    let d = draws(
        r##"{"rect":[10,10]},{"repeater":3,"position":[20,0],"end-opacity":0},{"fill":"#FFFFFF"}"##,
    );
    assert_eq!(d.len(), 1);
    close(d[0].opacity, 1.0);
    assert_eq!(
        d[0].outline.bounding_box(),
        Rect::new(-5.0, -5.0, 45.0, 5.0)
    );
}

#[test]
fn a_trim_after_the_repeater_cuts_every_copy() {
    let d = draws(
        r##"{"path":"M0,0 L100,0"},{"stroke":"#FFFFFF"},{"repeater":2,"position":[0,10]},{"trim":0.5}"##,
    );
    assert_eq!(d.len(), 2);
    for draw in &d {
        let b = draw.outline.bounding_box();
        close(b.x0, 0.0);
        assert!((b.x1 - 50.0).abs() < 1e-9, "{b:?}");
    }
}

#[test]
fn a_second_repeater_copies_the_first_ones_copies() {
    let d = square(
        3.0,
        r#","position":[10,0]},{"repeater":2,"position":[0,10]"#,
    );
    assert_eq!(d.len(), 6);
    let mut at: Vec<(i64, i64)> = d
        .iter()
        .map(|draw| {
            let c = centre(draw);
            (c.x.round() as i64, c.y.round() as i64)
        })
        .collect();
    at.sort_unstable();
    assert_eq!(at, [(0, 0), (0, 10), (10, 0), (10, 10), (20, 0), (20, 10)]);
}

#[test]
fn copies_carry_their_group_and_the_groups_inside() {
    let d = draws(
        r##"{"group":[{"rect":[10,10]},{"fill":"#FFFFFF"}],"position":[0,30]},{"repeater":2,"position":[20,0],"scale":2}"##,
    );
    near(centre(&d[1]), Point::new(0.0, 30.0));
    // The second copy is scaled about the anchor, its group's move with it.
    near(centre(&d[0]), Point::new(20.0, 60.0));
}

// Staggers: each copy shows what is above the repeater its delay earlier.

#[rstest]
#[case::first("first", [0.0, 2.0, 4.0, 6.0, 8.0])]
#[case::last("last", [8.0, 6.0, 4.0, 2.0, 0.0])]
#[case::center("center", [4.0, 2.0, 0.0, 2.0, 4.0])]
#[case::edges("edges", [0.0, 2.0, 4.0, 2.0, 0.0])]
fn each_order_delays_each_copy_by_its_turns_of_stagger(
    #[case] order: &str,
    #[case] expected: [f64; 5],
) {
    assert_eq!(delays(order, 0.0, 2.0, 5), expected);
}

#[test]
fn the_two_middle_copies_of_an_even_count_go_together_half_a_turn_in() {
    assert_eq!(delays("center", 0.0, 4.0, 4), [6.0, 2.0, 2.0, 6.0]);
}

#[test]
fn a_random_order_is_a_shuffle_of_the_turns_the_seed_picks() {
    let mut shuffled = delays("random", 5.0, 1.5, 9);
    assert_eq!(shuffled, delays("random", 5.0, 1.5, 9));
    assert_ne!(shuffled, delays("random", 6.0, 1.5, 9));
    assert_ne!(shuffled, delays("first", 5.0, 1.5, 9));
    shuffled.sort_by(f64::total_cmp);
    assert_eq!(shuffled, delays("first", 0.0, 1.5, 9));
}

#[test]
fn a_negative_stagger_runs_each_copy_ahead() {
    assert_eq!(delays("first", 0.0, -3.0, 3), [0.0, -3.0, -6.0]);
}

#[test]
fn without_a_stagger_every_delay_is_exactly_zero() {
    for stagger in [0.0, -0.0] {
        let none = delays("random", 7.0, stagger, 4);
        assert!(none.iter().all(|d| d.to_bits() == 0), "{none:?}");
    }
    assert!(delays("first", 0.0, 2.0, 0).is_empty());
}

/// The x of each copy at `frame`, in copy order, of a square sliding from
/// x 0 to 100 over frames 0 to 10 under a repeater of three copies a row
/// apart, with the keys `rest`. Each copy is found by its row, so the
/// order its copies draw in does not matter.
fn sliding(frame: f64, rest: &str) -> Vec<f64> {
    let d = draws_at(
        &format!(
            r##"{{"rect":[10,10],"anim":{{"position":"0,0 -> 100,0 @0-10f"}}}},{{"fill":"#FFFFFF"}},{{"repeater":3,"position":[0,20]{rest}}}"##
        ),
        frame,
    );
    let mut copies: Vec<Point> = d.iter().map(centre).collect();
    copies.sort_by(|a, b| a.y.total_cmp(&b.y));
    for (k, at) in copies.iter().enumerate() {
        close(at.y, 20.0 * k as f64);
    }
    copies.into_iter().map(|at| at.x).collect()
}

/// `got` is `expected` within 1e-5 px: a spatial track walks its path by
/// length, which lands a few millionths off a straight line.
fn all_close(got: &[f64], expected: &[f64]) {
    assert_eq!(got.len(), expected.len(), "{got:?} vs {expected:?}");
    for (g, e) in got.iter().zip(expected) {
        assert!((g - e).abs() < 1e-5, "{got:?} vs {expected:?}");
    }
}

#[test]
fn each_copy_shows_what_is_above_it_its_delay_earlier() {
    all_close(&sliding(5.0, r#","stagger":2"#), &[50.0, 30.0, 10.0]);
    // Fractional staggers and frames read between keys, as any moment does.
    all_close(&sliding(5.5, r#","stagger":1.25"#), &[55.0, 42.5, 30.0]);
    // Every copy at every frame is the unstaggered square at its moment.
    for frame in [0.0, 2.0, 3.5, 7.0, 9.0, 12.0, 15.0] {
        let now = sliding(frame, r#","stagger":3"#);
        for (k, x) in now.iter().enumerate() {
            let earlier = sliding(frame - 3.0 * k as f64, "")[0];
            assert!((x - earlier).abs() < 1e-9, "copy {k} at {frame}");
        }
    }
}

#[test]
fn a_copy_before_the_first_key_holds_it() {
    all_close(&sliding(0.0, r#","stagger":4"#), &[0.0, 0.0, 0.0]);
    // The third copy's moment, frame -2, lies before the layer starts.
    all_close(&sliding(6.0, r#","stagger":4"#), &[60.0, 20.0, 0.0]);
}

#[test]
fn a_copy_after_the_last_key_holds_it() {
    all_close(&sliding(8.0, r#","stagger":-4"#), &[80.0, 100.0, 100.0]);
    all_close(&sliding(19.0, r#","stagger":-4"#), &[100.0, 100.0, 100.0]);
    // Waiting copies end where the content ends, each its turn later.
    all_close(&sliding(14.0, r#","stagger":3"#), &[100.0, 100.0, 80.0]);
}

#[test]
fn the_order_picks_which_copy_goes_first() {
    all_close(
        &sliding(5.0, r#","stagger":2,"order":"last""#),
        &[10.0, 30.0, 50.0],
    );
    all_close(
        &sliding(5.0, r#","stagger":2,"order":"center""#),
        &[30.0, 50.0, 30.0],
    );
    // A shuffle delays the copies by a permutation of the turns.
    let mut random = sliding(5.0, r#","stagger":2,"order":"random","seed":11"#);
    random.sort_by(f64::total_cmp);
    all_close(&random, &[10.0, 30.0, 50.0]);
}

#[test]
fn the_repeaters_own_keys_are_read_at_the_present_moment() {
    // The step grows from 20 to 40 px down over frames 0 to 10; at frame 5
    // every copy stands a 30 px step apart while its square waits.
    let d = draws_at(
        r##"{"rect":[10,10],"anim":{"position":"0,0 -> 100,0 @0-10f"}},{"fill":"#FFFFFF"},{"repeater":3,"stagger":2,"anim":{"position":"0,20 -> 0,40 @0-10f"}}"##,
        5.0,
    );
    let mut at: Vec<Point> = d.iter().map(centre).collect();
    at.sort_by(|a, b| a.y.total_cmp(&b.y));
    // Both tracks are spatial, so each lands within a hair of its line.
    all_close(
        &at.iter().flat_map(|p| [p.x, p.y]).collect::<Vec<f64>>(),
        &[50.0, 0.0, 30.0, 30.0, 10.0, 60.0],
    );
}

#[test]
fn the_items_after_the_repeater_are_read_at_the_present_moment() {
    // One fill after the repeater draws both copies at its own opacity now.
    let d = draws_at(
        r##"{"rect":[10,10],"anim":{"position":"0,0 -> 100,0 @0-10f"}},{"repeater":2,"position":[0,0],"stagger":5},{"fill":"#FFFFFF","anim":{"opacity":"0 -> 1 @0-10f"}}"##,
        6.0,
    );
    assert_eq!(d.len(), 1);
    close(d[0].paint.number(props::FILL_OPACITY), 0.6);
    // The copies stand at 60 and 10.
    let b = d[0].outline.bounding_box();
    all_close(&[b.x0, b.y0, b.x1, b.y1], &[5.0, -5.0, 65.0, 5.0]);
}

#[test]
fn the_staggers_of_nested_repeaters_add_up() {
    // The inner repeater's copies wait 1 frame each, a row apart; the
    // outer one's 3 frames each, 200 px across, and it sees the inner
    // repeater, keys and all, at its own copies' moments.
    let d = draws_at(
        r##"{"rect":[10,10],"anim":{"position":"0,0 -> 100,0 @0-10f"}},{"fill":"#FFFFFF"},{"repeater":2,"position":[0,20],"stagger":1},{"repeater":2,"position":[200,0],"stagger":3}"##,
        5.0,
    );
    let mut at: Vec<(i64, i64)> = d
        .iter()
        .map(|draw| {
            let c = centre(draw);
            (c.x.round() as i64, c.y.round() as i64)
        })
        .collect();
    at.sort_unstable();
    assert_eq!(at, [(40, 20), (50, 0), (210, 20), (220, 0)]);
}

#[test]
fn a_stagger_of_zero_draws_exactly_what_no_stagger_draws() {
    let shapes = |rest: &str| {
        format!(
            r##"{{"group":[{{"rect":[10,10],"anim":{{"position":"0,0 -> 100,0 @0-10f"}}}},{{"fill":"#FFFFFF"}}]}},{{"repeater":4,"position":[0,20],"rotate":10{rest}}}"##
        )
    };
    for frame in [0.0, 3.0, 7.5] {
        assert_eq!(
            draws_at(&shapes(r#","stagger":0,"order":"random","seed":3"#), frame),
            draws_at(&shapes(""), frame),
        );
    }
}
