//! Unit tests for `src/roll.rs`.

use super::*;

/// A picture of 200 by 100 px, its left half red and its right half green,
/// rolled all the way round and seen straight on from `far` px away.
fn rolled(turn: f64, far: f64) -> RollDraw {
    let identity = |z: f64| {
        [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, z, 1.0],
        ]
    };
    let mut from_camera = identity(-far);
    from_camera[3][0] = 100.0;
    from_camera[3][1] = 50.0;
    let mut to_camera = identity(far);
    to_camera[3][0] = -100.0;
    to_camera[3][1] = -50.0;
    RollDraw {
        from_camera,
        to_camera,
        zoom: far,
        centre: [100.0, 50.0],
        from_parent: Affine::IDENTITY,
        bounds: Rect::new(0.0, 0.0, 200.0, 100.0),
        turn,
        near: 0.0,
    }
}

fn picture() -> Pixels {
    Pixels::made(200, 100, |i| match i % 200 < 100 {
        true => [1.0, 0.0, 0.0, 1.0],
        false => [0.0, 1.0, 0.0, 1.0],
    })
}

fn drawn(roll: &RollDraw) -> Pixels {
    roll.draw(
        &picture(),
        Affine::IDENTITY,
        Affine::IDENTITY,
        None,
        (200, 100),
    )
}

#[test]
fn its_middle_stays_where_it_was_and_its_sides_go_round() {
    let round = std::f64::consts::TAU;
    let pixels = drawn(&rolled(round, 1000.0));
    // Its radius is 200 / 2π: 31.8 px either side of the middle.
    assert_eq!(pixels.get(90, 50), [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(pixels.get(110, 50), [0.0, 1.0, 0.0, 1.0]);
    assert_eq!(pixels.get(60, 50), [0.0; 4]);
    assert_eq!(pixels.get(140, 50), [0.0; 4]);
}

#[test]
fn a_slight_roll_is_close_to_flat() {
    let pixels = drawn(&rolled(0.01, 1000.0));
    for x in [5, 50, 150, 195] {
        assert_eq!(pixels.get(x, 50), picture().get(x, 50), "{x}");
    }
}

#[test]
fn it_is_as_dense_as_its_nearest_side_is_large() {
    let near = rolled(std::f64::consts::TAU, 1000.0).density(200, 100);
    assert!(near.is_some_and(|d| (d - 1.0).abs() < 1e-9), "{near:?}");
}
