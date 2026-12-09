//! Unit tests for `src/extract.rs`.

use super::*;

/// `extract`'s values: the range and softness in 8-bit levels, the
/// channel's choice and whether it is inverted.
fn values(
    black: f32,
    white: f32,
    softness: [f32; 2],
    channel: u8,
    inverted: bool,
) -> Vec<ParamValue> {
    vec![
        ParamValue::Number(black),
        ParamValue::Number(white),
        ParamValue::Number(softness[0]),
        ParamValue::Number(softness[1]),
        ParamValue::Choice(channel),
        ParamValue::Choice(u8::from(inverted)),
    ]
}

fn plan(black: f32, white: f32, softness: [f32; 2], inverted: bool) -> Extract {
    extract_plan(
        &values(black, white, softness, 0, inverted),
        &Space::default(),
    )
}

/// What stays of an 8-bit level `level`.
fn kept(plan: &Extract, level: f32) -> f32 {
    plan.kept(level / 255.0)
}

#[test]
fn a_level_is_kept_when_it_rounds_to_a_step_of_the_range() {
    let band = plan(39.0, 119.0, [0.0; 2], false);
    for (level, want) in [
        (38.4, 0.0),
        (38.5, 1.0),
        (39.0, 1.0),
        (119.0, 1.0),
        (119.49, 1.0),
        (119.5, 0.0),
    ] {
        assert_eq!(kept(&band, level), want, "level {level}");
    }
}

#[test]
fn neighbouring_bands_split_every_level_with_no_gap_or_overlap() {
    let bands = [
        (0.0, 38.0),
        (39.0, 119.0),
        (120.0, 179.0),
        (180.0, 216.0),
        (217.0, 234.0),
        (235.0, 255.0),
    ]
    .map(|(black, white)| plan(black, white, [0.0; 2], false));
    for step in 0..=2550 {
        let level = step as f32 / 10.0;
        let total: f32 = bands.iter().map(|band| kept(band, level)).sum();
        assert_eq!(total, 1.0, "level {level}");
    }
}

#[test]
fn a_black_point_of_1_leaves_pure_black_out() {
    let band = plan(1.0, 38.0, [0.0; 2], false);
    assert_eq!(kept(&band, 0.0), 0.0);
    assert_eq!(kept(&band, 1.0), 1.0);
}

#[test]
fn softness_ramps_the_alpha_down_beyond_each_end() {
    let band = plan(100.0, 150.0, [20.0, 40.0], false);
    // The low end is at 99.5, so 10 levels below it is half of 20.
    assert!((kept(&band, 89.5) - 0.5).abs() < 1e-5);
    assert!(kept(&band, 79.5) < 1e-5);
    // The high end is at 150.5: 10 levels above it is a quarter of 40.
    assert!((kept(&band, 160.5) - 0.75).abs() < 1e-5);
    assert_eq!(kept(&band, 200.0), 0.0);
    assert_eq!(kept(&band, 120.0), 1.0);
}

#[test]
fn inverting_cuts_the_range_out_and_keeps_the_rest() {
    let band = plan(100.0, 150.0, [20.0, 0.0], true);
    assert_eq!(kept(&band, 120.0), 0.0);
    assert_eq!(kept(&band, 200.0), 1.0);
    assert!((kept(&band, 89.5) - 0.5).abs() < 1e-5);
}

#[test]
fn the_channel_chooses_the_level_read_off_the_straight_colour() {
    // Half-transparent orange: straight red 1, green 0.5, blue 0.
    let pixel = [0.5, 0.25, 0.0, 0.5];
    // Keep levels from 160 up: the red (255) and the luma (151) differ.
    let run = |channel: u8| {
        let mut pixels = Pixels::from_data(1, 1, vec![pixel]);
        extract(
            &mut pixels,
            &values(160.0, 255.0, [0.0; 2], channel, false),
            &Space::default(),
        );
        pixels.data()[0]
    };
    assert_eq!(run(0), [0.0; 4], "luminance 151 is below 160");
    assert_eq!(run(1), pixel, "red 1 is kept");
    assert_eq!(run(2), [0.0; 4], "green 0.5 is not");
    assert_eq!(run(3), [0.0; 4], "blue 0 is not");
    // Alpha 0.5 reads as 127.5: below the range.
    assert_eq!(run(4), [0.0; 4]);
}

#[test]
fn a_soft_edge_scales_the_premultiplied_pixel() {
    let mut pixels = Pixels::from_data(1, 1, vec![[0.2, 0.2, 0.2, 1.0]]);
    // A black point of 60.5 puts the low end at 60: grey 51 lies 9 levels
    // below it, half of a softness of 18.
    extract(
        &mut pixels,
        &values(60.5, 255.0, [18.0, 0.0], 0, false),
        &Space::default(),
    );
    let [r, .., a] = pixels.data()[0];
    assert!(
        (a - 0.5).abs() < 1e-4 && (r - 0.1).abs() < 1e-4,
        "{:?}",
        pixels.data()[0]
    );
}

#[test]
fn the_defaults_keep_every_level() {
    let all = extract_plan(
        &[
            ParamValue::Number(0.0),
            ParamValue::Number(255.0),
            ParamValue::Number(0.0),
            ParamValue::Number(0.0),
            ParamValue::Choice(0),
            ParamValue::Choice(0),
        ],
        &Space::default(),
    );
    for level in [0.0, 0.5, 1.0] {
        assert_eq!(all.kept(level), 1.0);
    }
}
