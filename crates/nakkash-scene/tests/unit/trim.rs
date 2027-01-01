//! Unit tests for `src/trim.rs`: cut lengths and ends, the stretch rules and
//! which outlines a trim reaches.

use super::*;
use crate::{ContentState, ShapeDraw, compile, evaluate};
use nakkash_format::parse_document;
use nakkash_text::{FontSet, Typesetter};

/// The frame-0 draws of a scene whose one layer holds `shapes`.
fn draws(shapes: &str) -> Vec<ShapeDraw> {
    let json = format!(
        r#"{{"nakkash":1,"dur":"1s","fps":10,"layers":[{{"id":"a","shapes":[{shapes}]}}]}}"#
    );
    let doc = parse_document(&json).unwrap();
    let graph = compile(doc.scene(), &mut Typesetter::new(FontSet::builtin())).unwrap();
    match evaluate(&graph, 0.0).nodes.swap_remove(0).content {
        ContentState::Shapes(draws) => draws,
        other => panic!("not shapes: {other:?}"),
    }
}

fn length(path: &BezPath) -> f64 {
    path.segments().map(|s| s.arclen(ARC_ACCURACY)).sum()
}

fn pieces(path: &BezPath) -> usize {
    path.elements()
        .iter()
        .filter(|e| matches!(e, PathEl::MoveTo(_)))
        .count()
}

fn closed(path: &BezPath) -> bool {
    path.elements()
        .iter()
        .any(|e| matches!(e, PathEl::ClosePath))
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-4, "{a} vs {b}");
}

const LINE: &str = r#"{"path":"M0,0 L100,0"}"#;
const STROKE: &str = r##"{"stroke":"#FFFFFF","width":2}"##;

fn one(shapes: &str) -> BezPath {
    let mut all = draws(shapes);
    assert_eq!(all.len(), 1, "{all:?}");
    all.remove(0).outline
}

#[test]
fn a_line_cut_in_half_keeps_its_first_half() {
    let path = one(&format!(r#"{LINE},{{"trim":0.5}},{STROKE}"#));
    near(length(&path), 50.0);
    let segs: Vec<_> = path.segments().collect();
    assert_eq!(segs[0].start(), Point::new(0.0, 0.0));
    near(segs[segs.len() - 1].end().x, 50.0);
}

#[test]
fn a_cut_rectangle_is_open_and_as_long_as_its_share() {
    let path = one(&format!(r#"{{"rect":[100,40]}},{{"trim":0.25}},{STROKE}"#));
    near(length(&path), 70.0);
    assert!(!closed(&path));
}

#[test]
fn a_cut_circle_follows_its_arc() {
    let path = one(&format!(
        r#"{{"ellipse":[100,100]}},{{"trim":0.5}},{STROKE}"#
    ));
    let whole = one(&format!(r#"{{"ellipse":[100,100]}},{STROKE}"#));
    near(length(&path), length(&whole) / 2.0);
    // The four quarter cubics follow the arc to within 0.03%.
    assert!((length(&path) / (std::f64::consts::PI * 50.0) - 1.0).abs() < 3e-4);
    let end = path.segments().last().unwrap().end();
    near(end.x, 0.0);
    near(end.y, 50.0);
}

#[test]
fn a_cut_star_follows_its_corners_in_its_direction() {
    let square = r#"{"star":4,"type":"polygon","outer-radius":50}"#;
    let path = one(&format!(r#"{square},{{"trim":0.25}},{STROKE}"#));
    let whole = one(&format!(r#"{square},{STROKE}"#));
    near(length(&whole), 4.0 * 50.0 * std::f64::consts::SQRT_2);
    near(length(&path), length(&whole) / 4.0);
    // From the top corner to the next one clockwise, or the other way round.
    let end = path.segments().last().unwrap().end();
    near(end.x, 50.0);
    near(end.y, 0.0);
    let back = one(&format!(
        r#"{{"star":4,"type":"polygon","outer-radius":50,"direction":"counterclockwise"}},{{"trim":0.25}},{STROKE}"#
    ));
    let end = back.segments().last().unwrap().end();
    near(end.x, -50.0);
    near(end.y, 0.0);
}

#[test]
fn a_cut_rectangle_and_ellipse_start_the_other_way_round() {
    for (shape, ahead, back) in [
        (r#"{"rect":[100,100]"#, (50.0, 50.0), (-50.0, -50.0)),
        (r#"{"rect":[100,100],"round":50"#, (0.0, 50.0), (0.0, -50.0)),
        (r#"{"ellipse":[100,100]"#, (50.0, 0.0), (-50.0, 0.0)),
    ] {
        let end = |rest: &str| {
            let path = one(&format!(r#"{shape}{rest}}},{{"trim":0.25}},{STROKE}"#));
            path.segments().last().unwrap().end()
        };
        near(end("").x, ahead.0);
        near(end("").y, ahead.1);
        let counter = end(r#","direction":"counterclockwise""#);
        near(counter.x, back.0);
        near(counter.y, back.1);
    }
}

#[test]
fn start_after_end_runs_backwards() {
    let a = one(&format!(r#"{LINE},{{"trim":0.25,"start":0.75}},{STROKE}"#));
    let b = one(&format!(r#"{LINE},{{"trim":0.75,"start":0.25}},{STROKE}"#));
    near(length(&a), 50.0);
    near(length(&b), 50.0);
    let a_segs: Vec<_> = a.segments().collect();
    let b_segs: Vec<_> = b.segments().collect();
    assert_eq!(a_segs.len(), 1);
    assert_eq!(b_segs.len(), 1);
    assert_eq!(a_segs[0], b_segs[0].reverse());
    near(a_segs[0].start().x, 75.0);
    near(a_segs[0].end().x, 25.0);
}

#[test]
fn an_offset_wraps_a_closed_outline_into_one_piece() {
    let path = one(&format!(
        r#"{{"rect":[100,40]}},{{"trim":0.5,"offset":270}},{STROKE}"#
    ));
    near(length(&path), 140.0);
    assert_eq!(pieces(&path), 1);
}

#[test]
fn an_offset_wraps_an_open_outline_into_two_pieces() {
    let path = one(&format!(r#"{LINE},{{"trim":0.5,"offset":270}},{STROKE}"#));
    near(length(&path), 50.0);
    assert_eq!(pieces(&path), 2);
}

#[test]
fn an_offset_of_whole_turns_changes_nothing() {
    let a = one(&format!(r#"{LINE},{{"trim":0.5,"offset":-720}},{STROKE}"#));
    let b = one(&format!(r#"{LINE},{{"trim":0.5}},{STROKE}"#));
    assert_eq!(a, b);
}

#[test]
fn an_empty_stretch_draws_nothing() {
    let all = draws(&format!(r#"{LINE},{{"trim":0.3,"start":0.3}},{STROKE}"#));
    assert!(all.is_empty(), "{all:?}");
}

#[test]
fn a_whole_stretch_keeps_the_outline_closed() {
    let path = one(&format!(
        r#"{{"rect":[100,40]}},{{"trim":1,"offset":90}},{STROKE}"#
    ));
    assert!(closed(&path));
    near(length(&path), 280.0);
}

#[test]
fn a_paint_before_the_trim_draws_the_cut_outline() {
    let path = one(&format!(r#"{LINE},{STROKE},{{"trim":0.5}}"#));
    near(length(&path), 50.0);
}

#[test]
fn an_outer_trim_cuts_an_inner_group_and_its_paints() {
    let all = draws(&format!(
        r#"{{"group":[{LINE},{STROKE}],"scale":[2,2]}},{STROKE},{{"trim":0.5}}"#
    ));
    assert_eq!(all.len(), 2);
    // Back to front: the outer stroke draws the cut line through the
    // group's scale, the inner one in the group's own space.
    near(length(&all[0].outline), 100.0);
    near(length(&all[1].outline), 50.0);
}

#[test]
fn an_inner_trim_cuts_before_an_outer_one() {
    let path = one(&format!(
        r#"{{"group":[{LINE},{{"trim":0.5}}]}},{{"trim":0.5}},{STROKE}"#
    ));
    near(length(&path), 25.0);
}

#[test]
fn joined_spreads_one_stretch_over_the_outlines_in_order() {
    let two = r#"{"path":"M0,0 L100,0"},{"path":"M0,10 L100,10"}"#;
    let joined = one(&format!(
        r#"{two},{{"trim":0.75,"mode":"joined"}},{STROKE}"#
    ));
    near(length(&joined), 150.0);
    assert_eq!(pieces(&joined), 2);
    let each = one(&format!(r#"{two},{{"trim":0.75}},{STROKE}"#));
    near(length(&each), 150.0);
    near(each.segments().next().unwrap().end().x, 75.0);
    near(joined.segments().next().unwrap().end().x, 100.0);
}

#[test]
fn joined_wraps_across_outlines_as_separate_pieces() {
    let two = r#"{"path":"M0,0 L100,0"},{"path":"M0,10 L100,10"}"#;
    let path = one(&format!(
        r#"{two},{{"trim":0.5,"offset":270,"mode":"joined"}},{STROKE}"#
    ));
    near(length(&path), 100.0);
    assert_eq!(pieces(&path), 2);
}

#[test]
fn chained_trim_after_reversed_trim_reads_from_start() {
    // rect([100, 100]) runs clockwise from (50, -50):
    // 0.00=(50,-50), 0.25=(50,50), 0.50=(-50,50), 0.75=(-50,-50).
    // Trim 1 (start 0.85, end 0, offset 180) wraps from 0.50 through 0.00 to
    // 0.35 backwards: 0.35 -> 0.25 -> 0.00 -> 0.75 -> 0.50.
    // Trim 2 (0..0.44) keeps the first 0.44 * 0.85 = 0.374 backwards from 0.35,
    // ending at 0.35 - 0.374 = 0.976 (on the top edge at x = 40.4).
    let path = one(&format!(
        r#"{{"rect":[100,100]}},{{"trim":0,"start":0.85,"offset":180}},{{"trim":0.44}},{STROKE}"#
    ));
    let segs: Vec<_> = path.segments().collect();
    assert!(!closed(&path));
    near(length(&path), 0.44 * 0.85 * 400.0);
    near(segs[0].start().x, 10.0);
    near(segs[0].start().y, 50.0);
    near(segs.last().unwrap().end().x, 40.4);
    near(segs.last().unwrap().end().y, -50.0);
}

#[test]
fn whole_reversed_trim_with_offset_rotates_and_reverses_closed_outline() {
    let offset = 181.0;
    let from = offset / 360.0;
    // Perimeter = 400; at `from ≈ 0.502778`, point is on the left edge going up.
    let expected_start = Point::new(-50.0, 50.0 - (from - 0.5) * 400.0);

    let full = one(&format!(
        r#"{{"rect":[100,100]}},{{"trim":0,"start":1,"offset":{offset}}},{STROKE}"#
    ));
    assert!(closed(&full));
    near(length(&full), 400.0);
    let first = full.segments().next().unwrap();
    near(first.start().x, expected_start.x);
    near(first.start().y, expected_start.y);
    // Going backwards from the left edge heads downward toward (-50, 50).
    assert!(first.end().y > first.start().y);

    let chained = one(&format!(
        r#"{{"rect":[100,100]}},{{"trim":0,"start":1,"offset":{offset}}},{{"trim":0.44}},{STROKE}"#
    ));
    let near_whole = one(&format!(
        r#"{{"rect":[100,100]}},{{"trim":0,"start":0.999999,"offset":{offset}}},{{"trim":0.44}},{STROKE}"#
    ));
    let c_segs: Vec<_> = chained.segments().collect();
    let n_segs: Vec<_> = near_whole.segments().collect();
    near(length(&chained), 0.44 * 400.0);
    assert!((c_segs[0].start().x - n_segs[0].start().x).abs() < 1e-3);
    assert!((c_segs[0].start().y - n_segs[0].start().y).abs() < 1e-3);
    assert!((c_segs.last().unwrap().end().x - n_segs.last().unwrap().end().x).abs() < 1e-3);
    assert!((c_segs.last().unwrap().end().y - n_segs.last().unwrap().end().y).abs() < 1e-3);
}

#[test]
fn whole_forward_trim_with_offset_rotates_closed_outline_and_stays_closed() {
    let full = one(&format!(
        r#"{{"rect":[100,100]}},{{"trim":1,"offset":90}},{STROKE}"#
    ));
    assert!(closed(&full));
    near(length(&full), 400.0);
    let first = full.segments().next().unwrap();
    near(first.start().x, 50.0);
    near(first.start().y, 50.0);
    // Forward from bottom-right heads left toward (-50, 50).
    assert!(first.end().x < first.start().x);

    let quarter = one(&format!(
        r#"{{"rect":[100,100]}},{{"trim":1,"offset":90}},{{"trim":0.25}},{STROKE}"#
    ));
    near(length(&quarter), 100.0);
    let q_segs: Vec<_> = quarter.segments().collect();
    near(q_segs[0].start().x, 50.0);
    near(q_segs[0].start().y, 50.0);
    near(q_segs.last().unwrap().end().x, -50.0);
    near(q_segs.last().unwrap().end().y, 50.0);
}

#[test]
fn whole_reversed_trim_reverses_open_and_multi_subpath_outlines() {
    // Open single line: reversed and stays open.
    let line = one(&format!(r#"{LINE},{{"trim":0,"start":1}},{STROKE}"#));
    assert!(!closed(&line));
    near(line.segments().next().unwrap().start().x, 100.0);
    near(line.segments().last().unwrap().end().x, 0.0);

    // Implicit-close triangle: stays closed, starts at closing vertex (0, 0),
    // runs (0,0) -> (100,100) -> (100,0) -> (0,0).
    let tri = one(&format!(
        r#"{{"path":"M0,0 L100,0 L100,100 Z"}},{{"trim":0,"start":1}},{STROKE}"#
    ));
    assert!(closed(&tri));
    let segs: Vec<_> = tri.segments().collect();
    assert_eq!(segs.len(), 3);
    near(segs[0].start().x, 0.0);
    near(segs[0].start().y, 0.0);
    near(segs[0].end().x, 100.0);
    near(segs[0].end().y, 100.0);
    near(segs[1].end().x, 100.0);
    near(segs[1].end().y, 0.0);
    near(segs[2].end().x, 0.0);
    near(segs[2].end().y, 0.0);

    // Single path with two open subpaths: both subpath order and segment directions reverse.
    let mut multi = BezPath::new();
    multi.move_to((0.0, 0.0));
    multi.line_to((100.0, 0.0));
    multi.move_to((0.0, 10.0));
    multi.line_to((100.0, 10.0));
    let rev = reverse_outline(&multi);
    let segs: Vec<_> = rev.segments().collect();
    assert_eq!(segs.len(), 2);
    near(segs[0].start().x, 100.0);
    near(segs[0].start().y, 10.0);
    near(segs[0].end().x, 0.0);
    near(segs[0].end().y, 10.0);
    near(segs[1].start().x, 100.0);
    near(segs[1].start().y, 0.0);
    near(segs[1].end().x, 0.0);
    near(segs[1].end().y, 0.0);

    // Two separate outlines in joined mode: each outline reverses in its own slot.
    let two = one(&format!(
        r#"{{"path":"M0,0 L100,0"}},{{"path":"M0,10 L100,10"}},{{"trim":0,"start":1,"mode":"joined"}},{STROKE}"#
    ));
    let segs: Vec<_> = two.segments().collect();
    assert_eq!(segs.len(), 2);
    near(segs[0].start().x, 100.0);
    near(segs[0].start().y, 0.0);
    near(segs[0].end().x, 0.0);
    near(segs[0].end().y, 0.0);
    near(segs[1].start().x, 100.0);
    near(segs[1].start().y, 10.0);
    near(segs[1].end().x, 0.0);
    near(segs[1].end().y, 10.0);

    // Whole forward trim with offset on an open line does not split it.
    let open = one(&format!(r#"{LINE},{{"trim":1,"offset":90}},{STROKE}"#));
    assert_eq!(pieces(&open), 1);
    near(open.segments().next().unwrap().start().x, 0.0);
    near(open.segments().last().unwrap().end().x, 100.0);
}

#[test]
fn reversed_wrapped_open_outline_reverses_subpath_order() {
    let path = one(&format!(
        r#"{LINE},{{"trim":0,"start":0.5,"offset":270}},{STROKE}"#
    ));
    near(length(&path), 50.0);
    assert_eq!(pieces(&path), 2);
    let segs: Vec<_> = path.segments().collect();
    near(segs[0].start().x, 25.0);
    near(segs[0].end().x, 0.0);
    near(segs[1].start().x, 100.0);
    near(segs[1].end().x, 75.0);

    let first_half = one(&format!(
        r#"{LINE},{{"trim":0,"start":0.5,"offset":270}},{{"trim":0.5,"mode":"joined"}},{STROKE}"#
    ));
    assert_eq!(pieces(&first_half), 1);
    near(first_half.segments().next().unwrap().start().x, 25.0);
    near(first_half.segments().last().unwrap().end().x, 0.0);
}

#[test]
fn reversed_wrapped_closed_outline_stays_one_continuous_piece() {
    // rect([100, 40]) perimeter = 280; from = 0.75, width = 0.5 -> wraps to 0.25.
    let path = one(&format!(
        r#"{{"rect":[100,40]}},{{"trim":0,"start":0.5,"offset":270}},{STROKE}"#
    ));
    near(length(&path), 140.0);
    assert_eq!(pieces(&path), 1);
    assert!(!closed(&path));
    // Starts at 0.25 * 280 = 70 (on bottom edge at (20, 20)), runs backwards
    // through 0.0 (50, -20) to 0.75 * 280 = 210 (on top edge at (-20, -20)).
    let segs: Vec<_> = path.segments().collect();
    near(segs[0].start().x, 20.0);
    near(segs[0].start().y, 20.0);
    near(segs.last().unwrap().end().x, -20.0);
    near(segs.last().unwrap().end().y, -20.0);
}

#[test]
fn reversed_trim_on_cubic_curve_reverses_arc() {
    let whole = one(&format!(r#"{{"ellipse":[100,100]}},{STROKE}"#));
    let path = one(&format!(
        r#"{{"ellipse":[100,100]}},{{"trim":0,"start":0.5}},{STROKE}"#
    ));
    near(length(&path), length(&whole) / 2.0);
    let segs: Vec<_> = path.segments().collect();
    near(segs[0].start().x, 0.0);
    near(segs[0].start().y, 50.0);
    near(segs.last().unwrap().end().x, 0.0);
    near(segs.last().unwrap().end().y, -50.0);
}

#[test]
fn joined_reversed_trim_reverses_each_outline() {
    let two = r#"{"path":"M0,0 L100,0"},{"path":"M0,10 L100,10"}"#;
    let joined = one(&format!(
        r#"{two},{{"trim":0.25,"start":0.75,"mode":"joined"}},{STROKE}"#
    ));
    near(length(&joined), 100.0);
    assert_eq!(pieces(&joined), 2);
    let segs: Vec<_> = joined.segments().collect();
    // Line 1 is [0..100], line 2 is [100..200]; [0.25..0.75] of 200 is [50..150].
    // Each outline keeps its own slot, reversed in place.
    near(segs[0].start().x, 100.0);
    near(segs[0].start().y, 0.0);
    near(segs[0].end().x, 50.0);
    near(segs[0].end().y, 0.0);
    near(segs[1].start().x, 50.0);
    near(segs[1].start().y, 10.0);
    near(segs[1].end().x, 0.0);
    near(segs[1].end().y, 10.0);

    // An empty sibling before a closed rect in joined mode still keeps the rect closed and rotated.
    let mixed = one(&format!(
        r#"{{"path":""}},{{"rect":[100,100]}},{{"trim":0,"start":1,"offset":90,"mode":"joined"}},{STROKE}"#
    ));
    assert!(closed(&mixed));
    near(length(&mixed), 400.0);
    near(mixed.segments().next().unwrap().start().x, 50.0);
    near(mixed.segments().next().unwrap().start().y, 50.0);
}

#[test]
fn tiny_negative_offset_wraps_cleanly_to_zero() {
    assert_eq!(wrap_unit(-1e-17), 0.0);
    assert_eq!(wrap_unit(-2.0), 0.0);
    assert_eq!(wrap_unit(f64::NAN), 0.0);
}
