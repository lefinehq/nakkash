//! Unit tests for `src/solid.rs`: the box a solid fills, where it shows
//! and how it is ordered against planes, spheres and other solids
//! ([D161]).
//!
//! [D161]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D161-a-3d-layer-may-be-extruded-into-a-lit-solid.md

use super::*;
use crate::space::View;

fn view() -> View {
    View::default_for(1000.0, 600.0)
}

fn at(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(DVec3::new(x, y, z))
}

fn square(size: f64) -> Rect {
    Rect::new(0.0, 0.0, size, size)
}

/// A flat square's corners in the camera's space, placed by `world`.
fn plane(world: DMat4, size: f64) -> [DVec3; 4] {
    view().corners(world, square(size))
}

#[test]
fn a_slab_is_its_front_pushed_back_along_the_layer_z() {
    let view = view();
    let slab = Slab::of(&view, at(400.0, 200.0, 100.0), square(100.0), 60.0);
    for k in 0..4 {
        let step = slab.corners[k + 4] - slab.corners[k];
        assert!(
            (step - DVec3::new(0.0, 0.0, 60.0)).length() < 1e-9,
            "{step:?}"
        );
    }
    let front = view.depth(at(400.0, 200.0, 100.0), kurbo::Point::new(50.0, 50.0));
    assert!((slab.depth() - (front + 30.0)).abs() < 1e-9);
    // Turned a quarter about X, its depth runs down the canvas.
    let turned = at(400.0, 200.0, 100.0) * DMat4::from_rotation_x(-std::f64::consts::FRAC_PI_2);
    let slab = Slab::of(&view, turned, square(100.0), 60.0);
    let step = slab.corners[4] - slab.corners[0];
    assert!(
        step.z.abs() < 1e-9 && (step.length() - 60.0).abs() < 1e-9,
        "{step:?}"
    );
}

#[test]
fn the_footprint_holds_the_front_and_the_back() {
    let view = view();
    let world = at(450.0, 250.0, 0.0);
    let front = space::bbox(&space::outline(view.plane(world), square(100.0))).unwrap();
    let both = Slab::footprint(&view, world, square(100.0), 300.0).unwrap();
    assert!(both.contains(front.origin()) && both.area() >= front.area());
    // The back is farther, so smaller, and the box still holds the front.
    assert_eq!(both, front.union(both));
}

#[test]
fn a_slab_standing_on_a_plane_or_in_front_of_one_is_ordered() {
    let view = view();
    let slab = Slab::of(&view, at(400.0, 200.0, 100.0), square(100.0), 60.0);
    // A backdrop far behind, larger than the slab.
    let backdrop = plane(at(0.0, 0.0, 500.0), 1000.0);
    assert_eq!(plane_order(&slab, &backdrop), Some(Ordering::Greater));
    // A card in front of the slab.
    let card = plane(at(420.0, 220.0, 0.0), 40.0);
    assert_eq!(plane_order(&slab, &card), Some(Ordering::Less));
    // A plane touching the slab's back cap, behind it.
    let behind = plane(at(300.0, 100.0, 160.0), 400.0);
    assert_eq!(plane_order(&slab, &behind), Some(Ordering::Greater));
    // A plane through the slab is left to the px.
    let through = plane(at(300.0, 100.0, 130.0), 400.0);
    assert_eq!(plane_order(&slab, &through), None);
}

#[test]
fn a_plane_beside_a_slab_is_parted_by_its_wall() {
    let view = view();
    let slab = Slab::of(&view, at(400.0, 200.0, 100.0), square(100.0), 60.0);
    // A floor under the slab, running from in front of it to behind it:
    // its plane is the slab's bottom face's, so the slab lies on it.
    let floor = at(300.0, 300.0, 0.0) * DMat4::from_rotation_x(std::f64::consts::FRAC_PI_2);
    let floor = view.corners(floor, Rect::new(0.0, -400.0, 400.0, 0.0));
    let order = plane_order(&slab, &floor);
    assert!(order.is_some(), "{floor:?}");
}

#[test]
fn stacked_slabs_and_a_ball_beside_are_ordered_and_meeting_ones_are_not() {
    let view = view();
    let lower = Slab::of(&view, at(400.0, 200.0, 100.0), square(100.0), 60.0);
    let upper = Slab::of(&view, at(400.0, 200.0, 160.0), square(100.0), 60.0);
    assert_eq!(slab_order(&lower, &upper), Some(Ordering::Greater));
    assert_eq!(slab_order(&upper, &lower), Some(Ordering::Less));
    let into = Slab::of(&view, at(450.0, 250.0, 130.0), square(100.0), 60.0);
    assert_eq!(slab_order(&lower, &into), None);
    let near = Ball::of(&view, at(450.0, 250.0, 0.0), 30.0);
    assert_eq!(ball_order(&lower, &near), Some(Ordering::Less));
    let inside = Ball::of(&view, at(450.0, 250.0, 130.0), 30.0);
    assert_eq!(ball_order(&lower, &inside), None);
}
