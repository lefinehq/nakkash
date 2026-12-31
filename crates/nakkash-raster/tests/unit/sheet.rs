//! Unit tests for `src/sheet.rs`: a drawing on a sheet in space.

use super::*;

const BOUNDS: Rect = Rect::new(0.0, 0.0, 200.0, 100.0);

fn stand() -> Stand {
    Stand {
        relief: 0.0,
        lift: 0.0,
        twist: 0.0,
        scale: 1.0,
        distance: 400.0,
        zoom: 400.0,
        cells: [10, 4],
    }
}

fn near(a: &[f64], b: &[f64]) {
    for (a, b) in a.iter().zip(b) {
        assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    }
}

#[test]
fn a_flat_sheet_as_far_as_the_lens_is_long_lies_as_the_layer_does() {
    let net = stand().net(BOUNDS, Affine::IDENTITY, |_, _| 0.0);
    assert_eq!(net.corners.len(), 11 * 5);
    assert_eq!(net.triangles.len(), 10 * 4 * 2);
    for corner in &net.corners {
        near(&corner.seen, &corner.reads);
        near(&corner.normal, &[0.0, 0.0, 1.0]);
    }
}

#[test]
fn a_map_pushes_the_sheet_and_tilts_what_faces_the_light() {
    let pushed = Stand {
        relief: 100.0,
        ..stand()
    };
    // Brighter to the right: 100 px up over 200 across.
    let net = pushed.net(BOUNDS, Affine::IDENTITY, |across, _| across);
    let last = net.corners.last().expect("a corner");
    near(&last.at, &[100.0, 50.0, 100.0]);
    let slope = 1.25_f64.sqrt();
    near(&last.normal, &[-0.5 / slope, 0.0, 1.0 / slope]);
    // It looks larger there: 400 px of lens over 300 px away.
    near(&last.seen, &[100.0 + 400.0 / 3.0, 50.0 - 200.0 / 3.0]);
}

#[test]
fn a_twist_turns_the_ends_about_the_middle_of_the_box_it_fills() {
    let twisted = Stand {
        lift: 30.0,
        twist: 180.0_f64.to_radians(),
        ..stand()
    };
    let net = twisted.net(BOUNDS, Affine::IDENTITY, |_, _| 0.0);
    // The foot of the left end, a quarter turn back; of the right one, on.
    near(&net.corners[0].at, &[-100.0, 0.0, 80.0]);
    near(&net.corners[10].at, &[100.0, 0.0, -20.0]);
}

#[test]
fn a_cell_that_comes_to_the_camera_is_not_drawn() {
    let mut net = stand().net(BOUNDS, Affine::IDENTITY, |_, _| 0.0);
    let whole = Tiles::new(&net, 200, 100);
    assert_eq!(whole.at(2, 98).len(), 2);
    net.corners[0].near = 0.0;
    assert_eq!(Tiles::new(&net, 200, 100).at(2, 98), [0_u32; 0]);
}

#[test]
fn a_point_is_as_much_of_each_corner_as_it_is_near() {
    let seen = [[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]];
    assert_eq!(shares(seen, [0.5, 1.0]), Some([0.25, 0.25, 0.5]));
    assert_eq!(shares(seen, [3.0, 3.0]), None);
}

#[test]
fn the_light_falls_by_the_angle_and_shines_by_half_of_it() {
    let light = Light {
        towards: [0.0, 0.0, 1.0],
        color: [1.0; 3],
        ambient: 0.0,
        diffuse: 0.5,
        specular: 0.25,
        shininess: 50.0,
    };
    let own = [0.8, 0.4, 0.0, 1.0];
    let eye = [0.0, 0.0, 400.0];
    let head_on = light.on(own, [0.0; 3], [0.0, 0.0, 1.0], eye);
    assert_eq!(head_on, [0.65, 0.45, 0.25, 1.0]);
    // The back is lit as the front is.
    assert_eq!(light.on(own, [0.0; 3], [0.0, 0.0, -1.0], eye), head_on);
    let aside = light.on(own, [0.0; 3], [1.0, 0.0, 0.0], eye);
    assert_eq!(aside, [0.0, 0.0, 0.0, 1.0]);
}
