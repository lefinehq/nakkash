//! Unit tests for `src/expand.rs`: which way outlines move, how parted
//! sides join, how crossing sides are cut, open outlines and copies.

use super::*;
use crate::{ContentState, ShapeDraw, compile, evaluate};
use kurbo::{Rect, Shape};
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

/// The one outline a scene's shapes draw.
fn one(shapes: &str) -> BezPath {
    let mut all = draws(shapes);
    assert_eq!(all.len(), 1, "{all:?}");
    all.remove(0).outline
}

/// As [`one`], where nothing may be left to draw.
fn one_or_none(shapes: &str) -> Option<BezPath> {
    let mut all = draws(shapes);
    all.pop().map(|draw| draw.outline)
}

const FILL: &str = r##"{"fill":"#FFFFFF"}"##;

fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} vs {b}");
}

fn same_box(a: Rect, b: Rect, by: f64) {
    for (x, y) in [(a.x0, b.x0), (a.y0, b.y0), (a.x1, b.x1), (a.y1, b.y1)] {
        near(x, y, by);
    }
}

fn subpaths(path: &BezPath) -> usize {
    path.elements()
        .iter()
        .filter(|e| matches!(e, PathEl::MoveTo(_)))
        .count()
}

#[test]
fn a_rectangle_grows_on_every_side_with_square_corners() {
    let path = one(&format!(r#"{{"rect":[100,50]}},{{"expand":10}},{FILL}"#));
    same_box(
        path.bounding_box(),
        Rect::new(-60.0, -35.0, 60.0, 35.0),
        1e-9,
    );
    near(path.area().abs(), 120.0 * 70.0, 1e-6);
}

#[test]
fn a_negative_amount_shrinks() {
    let path = one(&format!(r#"{{"rect":[100,50]}},{{"expand":-10}},{FILL}"#));
    same_box(
        path.bounding_box(),
        Rect::new(-40.0, -15.0, 40.0, 15.0),
        1e-9,
    );
    near(path.area().abs(), 80.0 * 30.0, 1e-6);
}

#[test]
fn an_outline_running_counterclockwise_moves_the_other_way() {
    let path = one(&format!(
        r#"{{"path":"M0,0 L0,50 L100,50 L100,0 Z"}},{{"expand":10}},{FILL}"#
    ));
    same_box(path.bounding_box(), Rect::new(10.0, 10.0, 90.0, 40.0), 1e-9);
}

#[test]
fn a_rounded_rectangle_grows_its_rounding_with_it() {
    let grown = one(&format!(
        r#"{{"rect":[100,50],"round":10}},{{"expand":10}},{FILL}"#
    ));
    let drawn = one(&format!(r#"{{"rect":[120,70],"round":20}},{FILL}"#));
    // Quarter circles drawn as cubics bulge out by up to 0.03% of their
    // radius, and the moved ones by the same distance, not 0.03% of theirs.
    near(grown.area(), drawn.area(), 0.5);
    same_box(grown.bounding_box(), drawn.bounding_box(), 1e-3);
}

#[test]
fn an_ellipse_grows_into_the_ellipse_around_it() {
    let grown = one(&format!(
        r#"{{"ellipse":[100,100]}},{{"expand":20}},{FILL}"#
    ));
    let drawn = one(&format!(r#"{{"ellipse":[140,140]}},{FILL}"#));
    // Cubic quarter circles bulge as above: 0.03% of 50 px around 440 px.
    near(grown.area(), drawn.area(), 6.0);
    same_box(grown.bounding_box(), drawn.bounding_box(), 1e-2);
}

#[test]
fn a_round_join_rounds_the_corners_by_the_amount() {
    let path = one(&format!(
        r#"{{"rect":[100,50]}},{{"expand":10,"join":"round"}},{FILL}"#
    ));
    // The arcs bulge as cubic quarter circles do.
    near(
        path.area(),
        120.0 * 70.0 - (4.0 - std::f64::consts::PI) * 100.0,
        0.5,
    );
}

#[test]
fn a_bevel_join_cuts_the_corners() {
    let path = one(&format!(
        r#"{{"rect":[100,50]}},{{"expand":10,"join":"bevel"}},{FILL}"#
    ));
    // Each corner loses half of a 10 by 10 square.
    near(path.area(), 120.0 * 70.0 - 4.0 * 50.0, 1e-6);
}

#[test]
fn a_miter_past_its_limit_is_bevelled() {
    // A sharp spike: the miter at its tip reaches far past 2 amounts.
    let spike = r#"{"path":"M0,0 L100,10 L0,20 Z"}"#;
    let mitred = one(&format!(r#"{spike},{{"expand":5,"miter":100}},{FILL}"#));
    let cut = one(&format!(r#"{spike},{{"expand":5,"miter":2}},{FILL}"#));
    assert!(
        mitred.bounding_box().x1 > 150.0,
        "{:?}",
        mitred.bounding_box()
    );
    assert!(cut.bounding_box().x1 < 106.0, "{:?}", cut.bounding_box());
}

#[test]
fn sides_that_cross_in_a_corner_are_cut_where_they_cross() {
    // An L whose inner corner the moved sides cross in.
    let l = r#"{"path":"M0,0 L100,0 L100,40 L40,40 L40,100 L0,100 Z"}"#;
    let path = one(&format!("{l},{{\"expand\":10}},{FILL}"));
    // The grown L: 120 by 120 less the 60 by 60 notch, through a corner
    // with no loop left over.
    near(path.area(), 120.0 * 120.0 - 60.0 * 60.0, 1e-6);
}

#[test]
fn an_open_line_becomes_one_closed_outline_around_it() {
    let path = one(&format!(
        r#"{{"path":"M0,0 L100,0"}},{{"expand":5}},{FILL}"#
    ));
    assert_eq!(subpaths(&path), 1);
    assert!(matches!(path.elements().last(), Some(PathEl::ClosePath)));
    // The ends are reversals, which no miter reaches, so they are bevelled
    // straight across: a 100 by 10 box.
    near(path.area().abs(), 1000.0, 1e-6);
    same_box(path.bounding_box(), Rect::new(0.0, -5.0, 100.0, 5.0), 1e-9);
}

#[test]
fn copies_move_one_amount_further_each() {
    let path = one(&format!(
        r#"{{"rect":[100,100]}},{{"expand":10,"copies":3}},{FILL}"#
    ));
    assert_eq!(subpaths(&path), 3);
    same_box(
        path.bounding_box(),
        Rect::new(-80.0, -80.0, 80.0, 80.0),
        1e-9,
    );
    let shifted = one(&format!(
        r#"{{"rect":[100,100]}},{{"expand":10,"copies":2,"copy-offset":-1}},{FILL}"#
    ));
    // Copies at 0 and 1 amounts: the outline itself and one grown.
    same_box(
        shifted.bounding_box(),
        Rect::new(-60.0, -60.0, 60.0, 60.0),
        1e-9,
    );
    assert_eq!(subpaths(&shifted), 2);
}

#[test]
fn no_copies_leave_nothing() {
    let all = draws(&format!(
        r#"{{"rect":[100,100]}},{{"expand":10,"copies":0}},{FILL}"#
    ));
    assert!(all.is_empty(), "{all:?}");
}

#[test]
fn an_expansion_reaches_into_the_groups_above_it_in_their_space() {
    // The rectangle is in a group scaled by 2; it grows by 10 in its own
    // space, 20 in the layer's.
    let path = draws(&format!(
        r#"{{"group":[{{"rect":[100,50]}},{FILL}],"scale":[2,2]}},{{"expand":10}}"#
    ))
    .remove(0);
    same_box(
        path.transform
            .transform_rect_bbox(path.outline.bounding_box()),
        Rect::new(-120.0, -70.0, 120.0, 70.0),
        1e-9,
    );
}

#[test]
fn a_zero_amount_leaves_the_outline_as_it_is() {
    let rect = r#"{"rect":[100,50],"round":10}"#;
    assert_eq!(
        one(&format!(r#"{rect},{{"expand":0}},{FILL}"#)),
        one(&format!("{rect},{FILL}"))
    );
}

#[test]
fn a_mask_grows_outward_by_the_same_distance_whichever_way_it_runs() {
    let circle = kurbo::Circle::new((100.0, 100.0), 50.0).to_path(1e-4);
    let mut reversed = BezPath::new();
    for seg in circle.segments().collect::<Vec<_>>().iter().rev() {
        let seg = seg.reverse();
        if reversed.elements().is_empty() {
            reversed.move_to(seg.start());
        }
        reversed.push(seg.as_path_el());
    }
    reversed.close_path();
    for path in [&circle, &reversed] {
        let grown = grow_outward(path, 30.0);
        same_box(
            grown.bounding_box(),
            Rect::new(20.0, 20.0, 180.0, 180.0),
            0.05,
        );
        // Every point lies 80 px from the centre: a circle, not a box, so
        // the corners of its box stay uncovered.
        for t in 0..32 {
            let p = grown
                .segments()
                .nth(t % grown.segments().count())
                .unwrap()
                .eval(0.5);
            near((p - kurbo::Point::new(100.0, 100.0)).hypot(), 80.0, 0.05);
        }
        assert_eq!(grown.winding((25.0, 25.0).into()), 0);
        assert_ne!(grown.winding((100.0, 22.0).into()), 0);
    }
    // A rectangle's corners are rounded about them.
    let rect = Rect::new(0.0, 0.0, 100.0, 40.0).to_path(1e-4);
    let grown = grow_outward(&rect, 10.0);
    same_box(
        grown.bounding_box(),
        Rect::new(-10.0, -10.0, 110.0, 50.0),
        1e-6,
    );
    assert_eq!(grown.winding((-9.0, -9.0).into()), 0);
    assert_ne!(grown.winding((-6.0, -6.0).into()), 0);
    // No growth leaves it as it is.
    assert_eq!(grow_outward(&rect, 0.0), rect);
    assert_eq!(grow_outward(&rect, -5.0), rect);
}

/// A star of nine narrow tips, as wide as `outer`, counter-clockwise.
fn star(outer: f64, inner: f64) -> String {
    let at = |k: usize| {
        let r = if k.is_multiple_of(2) { outer } else { inner };
        let turn = -std::f64::consts::PI * k as f64 / 9.0;
        format!("{},{}", r * turn.sin(), -r * turn.cos())
    };
    let points: Vec<String> = (0..18).map(at).collect();
    format!(r#"{{"path":"M{} Z"}}"#, points.join(" L"))
}

#[test]
fn a_star_shrunk_with_cut_loops_leaves_only_what_is_that_far_inside() {
    let star = star(200.0, 100.0);
    let shrunk = one(&format!(
        r#"{star},{{"expand":-48,"join":"miter","loops":"cut"}},{FILL}"#
    ));
    let whole = one(&format!("{star},{FILL}"));
    // Nothing is outside the star or nearer to its sides than 48.
    for at in shrunk.elements().iter().filter_map(PathEl::end_point) {
        assert!(whole.winding(at) != 0, "{at:?}");
        let away = whole
            .segments()
            .map(|side| kurbo::ParamCurveNearest::nearest(&side, at, 1e-9).distance_sq)
            .fold(f64::INFINITY, f64::min)
            .sqrt();
        // A corner that turns in is as sharp as before, so further off.
        assert!(away > 48.0 - 1e-2, "{at:?}: {away}");
    }
    assert_eq!(subpaths(&shrunk), 1);
    assert!(shrunk.area().abs() > 1_000.0, "{}", shrunk.area());
}

#[test]
fn an_outline_too_narrow_for_the_amount_leaves_nothing_where_loops_are_cut() {
    for way in ["M0,0 L100,0 L100,20 L0,20 Z", "M0,0 L0,20 L100,20 L100,0 Z"] {
        let path = one_or_none(&format!(
            r#"{{"path":"{way}"}},{{"expand":-15,"loops":"cut"}},{FILL}"#
        ));
        assert!(path.is_none_or(|p| p.area().abs() < 1e-9), "{way}");
    }
}

#[test]
fn a_hole_narrows_where_its_outline_grows_with_cut_loops() {
    let ring = r#"{"rect":[100,100]},{"rect":[20,20]},{"merge":"subtract"}"#;
    let grown = one(&format!(
        r#"{ring},{{"expand":5,"join":"miter","loops":"cut"}},{FILL}"#
    ));
    near(grown.area().abs(), 110.0 * 110.0 - 100.0, 1e-3);
    let closed = one(&format!(
        r#"{ring},{{"expand":15,"join":"miter","loops":"cut"}},{FILL}"#
    ));
    near(closed.area().abs(), 130.0 * 130.0, 1e-3);
}
