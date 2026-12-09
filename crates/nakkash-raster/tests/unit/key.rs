//! Unit tests for `src/key.rs`.

use super::*;
use crate::style::Color;

/// A key on `color`, measured by `matching` (0 rgb, 1 hue, 2 chroma).
fn values(
    color: [f32; 3],
    tolerance: f32,
    softness: f32,
    matching: u8,
    keep: bool,
) -> [ParamValue; 5] {
    let [r, g, b] = color;
    [
        ParamValue::Color(Color::rgba(r, g, b, 1.0)),
        ParamValue::Number(tolerance),
        ParamValue::Number(softness),
        ParamValue::Choice(matching),
        ParamValue::Choice(u8::from(keep)),
    ]
}

fn plan(color: [f32; 3], tolerance: f32, softness: f32, matching: u8, keep: bool) -> ColorKey {
    color_key_plan(
        &values(color, tolerance, softness, matching, keep),
        &Space::default(),
    )
}

fn close(got: f32, want: f32) {
    assert!((got - want).abs() < 1e-5, "{got} is not {want}");
}

const BLACK: [f32; 3] = [0.0; 3];

#[test]
fn the_plan_reads_its_values_in_order() {
    let key = plan([0.2, 0.4, 0.6], 0.05, 0.3, 2, true);
    assert_eq!(key.color, [0.2, 0.4, 0.6]);
    assert_eq!([key.tolerance, key.softness], [0.05, 0.3]);
    assert_eq!(key.matching, Match::Chroma);
    assert!(key.keep);
}

#[test]
fn rgb_distance_runs_from_0_at_the_key_to_1_from_black_to_white() {
    let key = plan(BLACK, 0.0, 0.1, 0, false);
    close(key.distance(BLACK), 0.0);
    close(key.distance([1.0; 3]), 1.0);
    // A grey is as far as its level.
    close(key.distance([0.3; 3]), 0.3);
    close(key.distance([1.0, 0.0, 0.0]), 1.0 / 3f32.sqrt());
}

#[test]
fn hue_distance_is_the_turn_between_hues_over_half_a_turn() {
    let key = plan([1.0, 0.0, 0.0], 0.0, 0.1, 1, false);
    close(key.distance([0.5, 0.0, 0.0]), 0.0);
    close(key.distance([0.0, 1.0, 1.0]), 1.0);
    close(key.distance([0.0, 1.0, 0.0]), 2.0 / 3.0);
    // Magenta is a sixth of a turn the other way round from red.
    close(key.distance([1.0, 0.0, 1.0]), 1.0 / 3.0);
    // A grey counts as red.
    close(key.distance([0.4; 3]), 0.0);
}

#[test]
fn chroma_distance_leaves_lightness_out_and_spans_blue_to_yellow() {
    let key = plan([0.0, 0.0, 1.0], 0.0, 0.1, 2, false);
    close(key.distance([0.0, 0.0, 1.0]), 0.0);
    close(key.distance([1.0, 1.0, 0.0]), 1.0);
    let grey = plan([0.2; 3], 0.0, 0.1, 2, false);
    close(grey.distance([0.9; 3]), 0.0);
    // A darker red has half the chroma: half as far from grey as red is.
    let red = plan([1.0, 0.0, 0.0], 0.0, 0.1, 2, false);
    close(red.distance([0.5, 0.0, 0.0]), red.distance([0.0; 3]) / 2.0);
}

#[test]
fn a_colour_within_tolerance_goes_and_fades_back_in_as_a_square() {
    // A softness of 0.1 reaches 0.26 past the tolerance.
    let key = plan(BLACK, 0.1, 0.1, 0, false);
    let reach = SOFTNESS_REACH * 0.1;
    close(key.kept(0.05), 0.0);
    close(key.kept(0.1), 0.0);
    close(key.kept(0.1 + reach / 2.0), 0.25);
    close(key.kept(0.1 + reach), 1.0);
    close(key.kept(0.9), 1.0);
}

#[test]
fn no_softness_is_a_hard_edge_at_the_tolerance() {
    let key = plan(BLACK, 0.25, 0.0, 0, false);
    close(key.kept(0.25), 0.0);
    close(key.kept(0.250_01), 1.0);
}

#[test]
fn keeping_keeps_only_what_keying_out_takes() {
    let out = plan(BLACK, 0.1, 0.2, 0, false);
    let keep = plan(BLACK, 0.1, 0.2, 0, true);
    for d in [0.0, 0.15, 0.2, 0.25, 0.6] {
        close(out.kept(d) + keep.kept(d), 1.0);
    }
}

#[test]
fn the_effect_scales_each_pixel_by_what_stays_of_its_straight_colour() {
    // Black, tolerance 0 and softness 0.1, the effect's defaults on black:
    // a grey of 0.13, half the reach, keeps a quarter, read through its
    // alpha.
    let mut pixels = Pixels::from_data(
        3,
        1,
        vec![
            [0.0, 0.0, 0.0, 1.0],
            [0.065, 0.065, 0.065, 0.5],
            [0.8, 0.8, 0.8, 1.0],
        ],
    );
    color_key(
        &mut pixels,
        &values(BLACK, 0.0, 0.1, 0, false),
        &Space::default(),
    );
    assert_eq!(pixels.data()[0], [0.0; 4]);
    let half = pixels.data()[1];
    for (got, want) in half.iter().zip([0.01625, 0.01625, 0.01625, 0.125]) {
        close(*got, want);
    }
    assert_eq!(pixels.data()[2], [0.8, 0.8, 0.8, 1.0]);
}

#[test]
fn transparent_pixels_stay_as_they_are() {
    let mut pixels = Pixels::transparent(2, 1);
    color_key(
        &mut pixels,
        &values(BLACK, 0.5, 0.1, 0, true),
        &Space::default(),
    );
    assert_eq!(pixels.data(), [[0.0; 4]; 2]);
}
