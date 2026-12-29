//! Unit tests for `src/simplex.rs`: the lattice, its layers and its colours.

use super::*;
use crate::Color;

const PLACES: [[f64; 3]; 4] = [
    [0.1, 0.2, 0.0],
    [3.7, -2.4, 0.5],
    [-41.3, 17.9, 6.25],
    [300.2, -511.6, 1.1],
];

fn close(found: f64, wanted: f64) {
    assert!((found - wanted).abs() < 2e-6, "{found} for {wanted}");
}

#[test]
fn one_layer_is_the_noise_of_the_published_lattice() {
    let wanted = [0.080_944, -0.080_942, 0.040_412, 0.123_535];
    for (place, wanted) in PLACES.into_iter().zip(wanted) {
        close(layer(place), wanted);
        close(layers(place, 1.0, false), wanted);
    }
}

#[test]
fn a_fraction_of_the_detail_weighs_the_last_layer() {
    let wanted = [0.028_242, -0.202_479, 0.031_990, 0.121_360];
    for (place, wanted) in PLACES.into_iter().zip(wanted) {
        close(layers(place, 2.36, false), wanted);
    }
}

#[test]
fn folded_layers_go_up_on_both_sides_of_the_middle() {
    let wanted = [0.333_059, 0.428_119, 0.173_980, 0.284_647];
    for (place, wanted) in PLACES.into_iter().zip(wanted) {
        close(layers(place, 3.0, true), wanted);
    }
}

/// A solid 4 px by 3 with the noise on it, and its values from `change`.
fn drawn(change: impl Fn(&mut Vec<ParamValue>)) -> Vec<[f32; 4]> {
    let mut pixels = Pixels::transparent(4, 3);
    pixels.data_mut().fill([0.0, 0.0, 0.0, 1.0]);
    let mut values: Vec<ParamValue> = [10.0, 10.0].map(ParamValue::Number).to_vec();
    values.push(ParamValue::Point([1.5, 1.5]));
    values.extend([0.0, 0.0, 1.0, 1.0, 0.0].map(ParamValue::Number));
    values.push(ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0)));
    values.push(ParamValue::Color(Color::rgba(1.0, 1.0, 1.0, 1.0)));
    values.extend([ParamValue::Choice(0), ParamValue::Choice(0)]);
    change(&mut values);
    simplex_noise(&mut pixels, &values, &Space::default());
    pixels.data().to_vec()
}

#[test]
fn a_cell_is_counted_right_and_up_from_the_centre() {
    let levels = drawn(|_| {});
    for (at, pixel) in levels.iter().enumerate() {
        let (column, row) = (at % 4, at / 4);
        let place = [(column as f64 - 1.0) / 10.0, (1.0 - row as f64) / 10.0, 0.0];
        close(f64::from(pixel[0]), 0.5 + layer(place));
    }
}

#[test]
fn a_quarter_turn_with_the_clock_brings_up_to_the_right() {
    let (plain, turned) = (drawn(|_| {}), drawn(|v| v[3] = ParamValue::Number(90.0)));
    // One px above the centre now lies one px to its right.
    assert!((plain[1][0] - turned[4 + 2][0]).abs() < 1e-6);
}

#[test]
fn no_detail_is_the_middle_of_the_two_colours() {
    let levels = drawn(|v| v[5] = ParamValue::Number(0.0));
    assert!(levels.iter().all(|pixel| *pixel == [0.5, 0.5, 0.5, 1.0]));
}

#[test]
fn a_clear_colour_leaves_the_other_as_bright_as_it_is() {
    let clear = drawn(|v| v[8] = ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 0.0)));
    for [r, _, _, a] in clear {
        assert!((r - a).abs() < 1e-6 && a > 0.3 && a < 0.7, "{r} at {a}");
    }
}
