//! Unit tests for `src/sphere.rs`: where a sphere shows and how it is
//! ordered against planes and other spheres ([D160]).
//!
//! [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md

use super::*;
use crate::ContentState;
use crate::space::View;
use glam::DMat4;
use nakkash_format::property::Prop;

fn view() -> View {
    View::default_for(1000.0, 600.0)
}

fn ball_at(x: f64, y: f64, z: f64, r: f64) -> Ball {
    Ball {
        centre: DVec3::new(x, y, z),
        radius: r,
    }
}

#[test]
fn on_the_axis_the_footprint_is_the_projected_circle() {
    let view = view();
    let (z, r) = (800.0, 300.0);
    let ball = ball_at(0.0, 0.0, z, r);
    let shown = r * view.zoom / (z * z - r * r).sqrt();
    let rect = ball.footprint(&view).unwrap();
    assert!((rect.width() / 2.0 - shown).abs() < 1e-9, "{rect:?}");
    assert!((rect.height() / 2.0 - shown).abs() < 1e-9);
    assert!((rect.center().x - 500.0).abs() < 1e-9);
}

#[test]
fn off_the_axis_the_footprint_is_wider_than_the_circle_and_lies_off_centre() {
    let view = view();
    let ball = ball_at(600.0, 0.0, 800.0, 200.0);
    let rect = ball.footprint(&view).unwrap();
    // The outline is an ellipse stretched away from the axis.
    assert!(rect.width() > rect.height() + 1.0, "{rect:?}");
    // Each side of the box is where a ray touches the ball.
    let ray = |x: f64| DVec3::new((x - 500.0) / view.zoom, 0.0, 1.0);
    for x in [rect.x0, rect.x1] {
        let d = ray(x).normalize();
        let along = ball.centre.dot(d);
        let miss = (ball.centre - d * along).length();
        assert!((miss - ball.radius).abs() < 1e-6, "{x}: {miss}");
    }
}

#[test]
fn a_ball_behind_or_round_the_camera_shows_nowhere_and_one_cut_by_its_plane_everywhere() {
    let view = view();
    assert_eq!(ball_at(0.0, 0.0, -500.0, 100.0).footprint(&view), None);
    assert_eq!(ball_at(0.0, 0.0, 10.0, 100.0).footprint(&view), None);
    let cut = ball_at(300.0, 0.0, 50.0, 100.0).footprint(&view).unwrap();
    assert!(cut.width() > 1e8);
}

#[test]
fn a_ball_wholly_on_one_side_of_a_plane_is_ordered_and_one_it_cuts_is_not() {
    // A plane facing the camera at depth 500.
    let plane = [
        (-100.0, -100.0),
        (100.0, -100.0),
        (100.0, 100.0),
        (-100.0, 100.0),
    ]
    .map(|(x, y)| DVec3::new(x, y, 500.0));
    let front = ball_at(0.0, 0.0, 300.0, 100.0);
    let behind = ball_at(0.0, 0.0, 700.0, 100.0);
    let through = ball_at(0.0, 0.0, 450.0, 100.0);
    assert_eq!(plane_order(&plane, &front), Some(Ordering::Less));
    assert_eq!(plane_order(&plane, &behind), Some(Ordering::Greater));
    assert_eq!(plane_order(&plane, &through), None);
}

#[test]
fn two_balls_apart_are_ordered_by_power_and_two_that_meet_are_not() {
    // The farther centre, but the larger ball: its near side is nearer.
    let big = ball_at(0.0, 0.0, 1000.0, 600.0);
    let small = ball_at(800.0, 0.0, 600.0, 50.0);
    assert!(big.power() < small.power());
    assert_eq!(ball_order(&big, &small), Some(Ordering::Greater));
    assert_eq!(ball_order(&small, &big), Some(Ordering::Less));
    let touching = ball_at(0.0, 0.0, 1500.0, 100.0);
    assert_eq!(ball_order(&big, &touching), None);
}

#[test]
fn a_ball_takes_the_longest_axis_of_its_stretch() {
    let world = DMat4::from_scale(DVec3::new(1.0, 2.0, 0.5));
    let view = View {
        matrix: DMat4::IDENTITY,
        ..view()
    };
    let ball = Ball::of(&view, world, 10.0);
    assert_eq!(ball.radius, 20.0);
}

#[test]
fn a_sphere_layer_is_3d_and_its_box_follows_its_radius() {
    let json = r#"{"nakkash":1,"size":"200x100","dur":"2s","layers":[
        {"id":"ball","sphere":30,"at":"100 50","anim":{"radius":"30 -> 50 @0-2s linear"}}]}"#;
    let graph = crate::compile(
        nakkash_format::parse_document(json).unwrap().scene(),
        &mut nakkash_text::Typesetter::new(nakkash_text::FontSet::builtin()),
    )
    .unwrap();
    let state = crate::evaluate(&graph, 30.0);
    let node = &state.nodes[0];
    assert_eq!(node.content, ContentState::Sphere);
    assert!(node.space.is_some(), "a sphere is 3D");
    let r = node.number(Prop::RADIUS);
    assert!(r > 30.0 && r < 50.0, "{r}");
    assert_eq!(node.local_bounds, kurbo::Rect::new(-r, -r, r, r));
}
