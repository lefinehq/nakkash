//! Unit tests for `src/prism.rs`.

use super::*;
use ParamValue::{Number, Point as At};

/// A white square of 10 px in the middle of 60 by 40 px.
fn square() -> Pixels {
    let mut pixels = Pixels::transparent(60, 40);
    for (i, pixel) in pixels.data_mut().iter_mut().enumerate() {
        if (25..35).contains(&(i % 60)) && (15..25).contains(&(i / 60)) {
            *pixel = [1.0; 4];
        }
    }
    pixels
}

fn drawn(distance: f32, strength: f32, softness: f32) -> Pixels {
    let mut pixels = square();
    let values = [
        Number(distance),
        Number(strength),
        At([0.0, 20.0]),
        Number(softness),
    ];
    prism(&mut pixels, &values, &Space::default());
    pixels
}

#[test]
fn every_colour_weighs_one_in_all_and_blue_is_nearest() {
    let weights = weights();
    for c in 0..3 {
        let sum: f32 = weights.iter().map(|w| w[c]).sum();
        assert!((sum - 1.0).abs() < 1e-5, "{c}: {sum}");
    }
    assert!(weights[0][2] > 0.0);
    assert_eq!([weights[0][0], weights[0][1]], [0.0, 0.0]);
}

#[test]
fn it_changes_nothing_at_rest() {
    assert!(drawn(0.0, 1.0, 0.0).same_bits(&square()));
    assert!(drawn(30.0, 0.0, 0.0).same_bits(&square()));
}

#[test]
fn colours_fringe_away_from_the_centre() {
    let pixels = drawn(30.0, 1.0, 0.0);
    // Past the edge farther from the centre lies light of its own, as
    // opaque as its strongest colour.
    let [r, g, b, a] = pixels.get(37, 20);
    assert!(a > 0.0 && a == r.max(g).max(b), "{:?}", [r, g, b, a]);
    // Before the nearer edge nothing is read.
    assert_eq!(pixels.get(20, 20), [0.0; 4]);
    // Inside, what a colour lost leaves the layer as opaque as it was.
    assert_eq!(pixels.get(26, 20)[3], 1.0);
}

#[test]
fn softness_blurs_colours_and_keeps_the_layer_opaque() {
    let pixels = drawn(0.0, 0.0, 1.5);
    let [r, _, _, a] = pixels.get(25, 20);
    assert!(r < 0.8 && a == 1.0, "{r} {a}");
    assert!(pixels.get(24, 20)[3] > 0.0);
}
