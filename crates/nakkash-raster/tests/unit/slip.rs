//! Unit tests for `src/slip.rs`: rows that slide and come in again.

use super::*;

/// 4 px by 2, each px as red as its place in the list.
fn grid() -> Pixels {
    let mut pixels = Pixels::transparent(4, 2);
    for (at, pixel) in pixels.data_mut().iter_mut().enumerate() {
        *pixel = [at as f32 / 8.0, 0.0, 0.0, 1.0];
    }
    pixels
}

fn slid(values: [f32; 6]) -> Vec<f32> {
    let mut pixels = grid();
    row_slip(
        &mut pixels,
        &values.map(ParamValue::Number),
        &Space::default(),
    );
    pixels.data().iter().map(|pixel| pixel[0] * 8.0).collect()
}

#[test]
fn what_leaves_at_the_right_comes_in_at_the_left() {
    let moved = slid([1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    assert_eq!(moved, [3.0, 0.0, 1.0, 2.0, 7.0, 4.0, 5.0, 6.0]);
}

#[test]
fn what_drops_out_comes_in_at_the_top() {
    let moved = slid([0.0, 1.0, 0.0, 0.0, 1.0, 0.0]);
    assert_eq!(moved, [4.0, 5.0, 6.0, 7.0, 0.0, 1.0, 2.0, 3.0]);
}

#[test]
fn a_skew_slides_the_lowest_row_and_leaves_the_middle() {
    let moved = slid([0.0, 0.0, 2.0, 0.0, 1.0, 0.0]);
    assert_eq!(moved, [0.0, 1.0, 2.0, 3.0, 7.0, 4.0, 5.0, 6.0]);
}

#[test]
fn at_rest_every_px_stays() {
    let moved = slid([0.0, 0.0, 0.0, 0.0, 5.0, 0.3]);
    assert_eq!(moved, [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
}
