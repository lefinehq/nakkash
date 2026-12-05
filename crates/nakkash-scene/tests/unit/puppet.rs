//! Unit tests for `src/puppet.rs` ([D130]): the mesh, the solver, how the
//! outlines are carried, and a puppet in a scene.
//!
//! [D130]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d130-a-puppet-bends-vector-outlines-over-a-mesh-before-they-are-drawn

use super::*;
use crate::{ContentState, SceneGraph, ShapeDraw, evaluate};

fn graph(json: &str) -> SceneGraph {
    crate::compile(
        nakkash_format::parse_document(json).unwrap().scene(),
        &mut nakkash_text::Typesetter::new(nakkash_text::FontSet::builtin()),
    )
    .unwrap()
}

/// The draws of the first layer of a scene of one `shapes` layer, at `frame`.
fn draws(shapes: &str, frame: f64) -> Vec<ShapeDraw> {
    let graph = graph(&format!(
        r#"{{"nakkash":1,"size":"800x800","dur":"1s","fps":10,"layers":[
          {{"id":"arm","at":"200 400","shapes":{shapes}}}]}}"#
    ));
    match &evaluate(&graph, frame).nodes[0].content {
        ContentState::Shapes(draws) => draws.clone(),
        other => panic!("{other:?}"),
    }
}

/// An arm 300 px long and 40 px wide from the origin along X, with a
/// puppet of `pins` and a fill and a stroke.
fn arm(pins: &str) -> String {
    format!(
        r##"[{{"rect":[300,40],"position":[150,0]}},{{"puppet":[{pins}],"spacing":10}},
            {{"stroke":"#000000","width":6}},{{"fill":"#FF8800"}}]"##
    )
}

fn area(path: &BezPath) -> f64 {
    path.area().abs()
}

#[test]
fn pins_at_rest_leave_the_outlines_as_they_are() {
    let plain = draws(
        r##"[{"rect":[300,40],"position":[150,0]},{"fill":"#FF8800"}]"##,
        0.0,
    );
    let pinned = draws(&arm(r#"{"pin":[10,0]},{"pin":[290,0],"holds":"all"}"#), 0.0);
    assert_eq!(pinned[0].outline, plain[0].outline);
    assert_eq!(pinned[1].outline, plain[0].outline);
}

#[test]
fn pins_moved_alike_carry_the_outlines_alike() {
    let moved = draws(
        &arm(r#"{"pin":[10,0],"move":[30,20]},{"pin":[290,0],"move":[30,20]}"#),
        0.0,
    );
    let bounds = moved[1].outline.bounding_box();
    // The arm runs from (0, -20) to (300, 20), moved by (30, 20).
    let want = kurbo::Rect::new(30.0, 0.0, 330.0, 40.0);
    for (got, want) in [
        (bounds.x0, want.x0),
        (bounds.y0, want.y0),
        (bounds.x1, want.x1),
        (bounds.y1, want.y1),
    ] {
        assert!((got - want).abs() < 1e-3, "{bounds:?}");
    }
}

#[test]
fn a_bent_arm_keeps_its_area_and_its_strokes_stay_outlines() {
    // The hand swings 50 degrees up about the shoulder pin, keeping its
    // distance; a third pin at the elbow holds still.
    let (sin, cos) = (50f64.to_radians().sin(), 50f64.to_radians().cos());
    let hand = Point::new(10.0 + 280.0 * cos, -280.0 * sin);
    let bent = draws(
        &arm(&format!(
            r#"{{"pin":[10,0]}},{{"pin":[290,0],"move":[{},{}]}}"#,
            hand.x - 290.0,
            hand.y
        )),
        0.0,
    );
    // Back to front: the fill, then the stroke listed above it.
    let (fill, stroke) = (&bent[0], &bent[1]);
    let rest = 300.0 * 40.0;
    assert!(
        (area(&fill.outline) - rest).abs() / rest < 0.1,
        "{}",
        area(&fill.outline)
    );
    // The stroke is still a stroke of its own width over a path of many
    // pieces: the bend is in the outline, not in the pixels.
    assert_eq!(stroke.paint.kind.name, "stroke");
    assert!(stroke.outline.elements().len() > 60);
    // The hand end has swung up.
    let top = fill.outline.bounding_box();
    assert!(top.y0 < -200.0, "{top:?}");
}

#[test]
fn a_pin_lands_where_it_is_moved_and_the_mesh_stays_smooth() {
    let path = kurbo::Rect::new(0.0, -20.0, 300.0, 20.0).to_path(0.1);
    let mesh = Mesh::over(&[&path], 10.0, 3.0).unwrap();
    let pins = [
        pin((10.0, 0.0), (10.0, 0.0)),
        pin((290.0, 0.0), (250.0, -120.0)),
    ];
    let bent = mesh.bend(&pins, &[]);
    let hand = mesh.carry(Point::new(290.0, 0.0), &bent);
    assert!((hand - Point::new(250.0, -120.0)).hypot() < 0.5, "{hand:?}");
    let shoulder = mesh.carry(Point::new(10.0, 0.0), &bent);
    assert!(
        (shoulder - Point::new(10.0, 0.0)).hypot() < 0.5,
        "{shoulder:?}"
    );
    // No edge stretches or shrinks by more than half.
    for (a, b) in mesh.edges() {
        let (rest, now) = (
            (mesh.rest[a] - mesh.rest[b]).hypot(),
            (bent[a] - bent[b]).hypot(),
        );
        assert!((now / rest - 1.0).abs() < 0.5, "{a}-{b}: {rest} -> {now}");
    }
}

#[test]
fn an_arm_turned_at_its_elbow_keeps_its_forearm_straight() {
    // The hand swings 70 degrees about the elbow, which holds still.
    let path = kurbo::Rect::new(0.0, -32.0, 440.0, 32.0).to_path(0.1);
    let mesh = Mesh::over(&[&path], 10.0, 6.0).unwrap();
    let swing = |length: f64| {
        let angle = 70f64.to_radians();
        Point::new(220.0 + length * angle.cos(), length * angle.sin())
    };
    let pins = [
        pin((20.0, 0.0), (20.0, 0.0)),
        pin((220.0, 0.0), (220.0, 0.0)),
        pin((420.0, 0.0), swing(200.0).into()),
    ];
    let bent = mesh.bend(&pins, &[]);
    // The bend is rounded about the elbow; past it, the forearm runs
    // on at about the hand's angle: a mesh bends as rubber does, not as a hinge.
    let (a, b) = (
        mesh.carry(Point::new(340.0, 0.0), &bent),
        mesh.carry(Point::new(400.0, 0.0), &bent),
    );
    let angle = libm::atan2(b.y - a.y, b.x - a.x).to_degrees();
    assert!((angle - 70.0).abs() < 15.0, "{angle}");
    assert!((b - swing(180.0)).hypot() < 6.0, "{b:?}");
    // The upper arm stays near where it was, bowing a little with the
    // turn it carries.
    let upper = mesh.carry(Point::new(120.0, 0.0), &bent);
    assert!((upper - Point::new(120.0, 0.0)).hypot() < 25.0, "{upper:?}");
}

/// How far an arm bends at x = 75, between its shoulder and its elbow:
/// the turn between its pieces either side, with the elbow pin raised.
fn upper_arm_bend(starch: &[Starch]) -> f64 {
    let path = kurbo::Rect::new(0.0, -20.0, 300.0, 20.0).to_path(0.1);
    let mesh = Mesh::over(&[&path], 10.0, 3.0).unwrap();
    let pins = [
        pin((10.0, 0.0), (10.0, 0.0)),
        pin((150.0, 0.0), (140.0, -70.0)),
        pin((290.0, 0.0), (230.0, -190.0)),
    ];
    let bent = mesh.bend(&pins, starch);
    let at = |x: f64| mesh.carry(Point::new(x, 0.0), &bent);
    let (a, b) = (at(45.0) - at(75.0), at(105.0) - at(75.0));
    std::f64::consts::PI - libm::atan2(a.cross(b).abs(), a.dot(b))
}

#[test]
fn starch_keeps_its_area_straighter() {
    let plain = upper_arm_bend(&[]);
    let starched = upper_arm_bend(&[Starch {
        at: Point::new(75.0, 0.0),
        amount: 1.0,
        extent: 60.0,
    }]);
    assert!(plain > 0.02, "{plain}");
    assert!(starched < plain * 0.6, "{starched} vs {plain}");
}

#[test]
fn a_pin_that_holds_its_turn_turns_the_mesh_around_it() {
    let path = kurbo::Rect::new(-50.0, -50.0, 50.0, 50.0).to_path(0.1);
    let mesh = Mesh::over(&[&path], 10.0, 0.0).unwrap();
    let mut turned = pin((0.0, 0.0), (0.0, 0.0));
    let angle = 60f64.to_radians();
    turned.turn = [angle.cos(), angle.sin(), -angle.sin(), angle.cos()];
    turned.turns = true;
    turned.bend = true;
    let bent = mesh.bend(&[turned], &[]);
    // Next to the pin, the mesh turns most of the way; further out, less:
    // a turn reaches out through the mesh over the rounds.
    let near = mesh.carry(Point::new(10.0, 0.0), &bent) - mesh.carry(Point::ORIGIN, &bent);
    let turn = libm::atan2(near.y, near.x).to_degrees();
    assert!(turn > 40.0 && turn <= 61.0, "{near:?}");
    let corner = mesh.carry(Point::new(50.0, 0.0), &bent);
    let swung = libm::atan2(corner.y, corner.x).to_degrees();
    assert!(swung > 10.0, "{corner:?}");
}

#[test]
fn a_bend_is_the_same_bits_every_time() {
    let path = kurbo::Rect::new(0.0, -20.0, 300.0, 20.0).to_path(0.1);
    let mesh = Mesh::over(&[&path], 10.0, 3.0).unwrap();
    let pins = [
        pin((10.0, 0.0), (10.0, 0.0)),
        pin((290.0, 0.0), (250.0, -120.0)),
    ];
    let a = mesh.carry(Point::new(200.0, 20.0), &mesh.bend(&pins, &[]));
    let b = mesh.carry(Point::new(200.0, 20.0), &mesh.bend(&pins, &[]));
    assert_eq!(a, b);
    assert_eq!((a.x.to_bits(), a.y.to_bits()), (X_BITS, Y_BITS), "{a:?}");
}

/// The bits of one carried point, pinned: the solver runs on `libm`, so
/// they hold on every platform; a change of arithmetic shows here.
const X_BITS: u64 = 4_640_617_775_477_276_336;
const Y_BITS: u64 = 13_857_551_522_685_917_592;

#[test]
fn a_wide_mesh_takes_wider_triangles() {
    let path = kurbo::Rect::new(0.0, 0.0, 5000.0, 5000.0).to_path(0.1);
    let mesh = Mesh::over(&[&path], 1.0, 0.0).unwrap();
    assert!(mesh.points() <= MOST_POINTS, "{}", mesh.points());
    assert!(mesh.spacing >= 25.0);
}

#[test]
fn an_open_line_is_meshed_along_its_expansion() {
    let mut line = BezPath::new();
    line.move_to((0.0, 0.0));
    line.curve_to((100.0, -80.0), (200.0, 80.0), (300.0, 0.0));
    let mesh = Mesh::over(&[&line], 10.0, 8.0).unwrap();
    // Every point of the line lies in a triangle of the mesh or next to one.
    for t in 0..=20 {
        let p = PathSeg::Cubic(kurbo::CubicBez::new(
            (0.0, 0.0),
            (100.0, -80.0),
            (200.0, 80.0),
            (300.0, 0.0),
        ))
        .eval(f64::from(t) / 20.0);
        let (_, weights) = mesh.locate(p).unwrap();
        assert!(weights.iter().all(|w| *w > -0.6), "{p:?} {weights:?}");
    }
}

#[test]
fn a_pin_off_the_mesh_holds_its_nearest_point() {
    let path = kurbo::Rect::new(0.0, -20.0, 300.0, 20.0).to_path(0.1);
    let mesh = Mesh::over(&[&path], 10.0, 3.0).unwrap();
    let pins = [
        pin((-200.0, 300.0), (-200.0, 300.0)),
        pin((290.0, 0.0), (290.0, -40.0)),
    ];
    let bent = mesh.bend(&pins, &[]);
    assert!(bent.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
}

#[test]
fn the_banded_solve_matches_the_system() {
    // A path graph's Laplacian with a pull to rest.
    let n = 6;
    let mut m = Banded::new(n, 2);
    for k in 0..n {
        m.add(k, k, 0.5);
    }
    for k in 0..n - 1 {
        m.add(k, k, 1.0);
        m.add(k + 1, k + 1, 1.0);
        m.add(k, k + 1, -1.0);
    }
    let dense = |i: usize, j: usize| match i.abs_diff(j) {
        0 => m.at(i.min(j), i.max(j)),
        1 | 2 => m.at(i.min(j), i.max(j)),
        _ => 0.0,
    };
    let rows: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| dense(i, j)).collect())
        .collect();
    let b: Vec<f64> = (0..n).map(|k| k as f64 - 2.0).collect();
    let factor = m.factor().unwrap();
    let mut x = b.clone();
    factor.solve(&mut x);
    for (row, want) in rows.iter().zip(&b) {
        let got: f64 = row.iter().zip(&x).map(|(a, x)| a * x).sum();
        assert!((got - want).abs() < 1e-12, "{got} vs {want}");
    }
}

/// A pin that holds its position, at `at` moved to `to`.
fn pin(at: (f64, f64), to: (f64, f64)) -> Pin {
    Pin {
        at: Point::new(at.0, at.1),
        to: Point::new(to.0, to.1),
        turn: [1.0, 0.0, 0.0, 1.0],
        turns: false,
        position: true,
        bend: false,
    }
}
