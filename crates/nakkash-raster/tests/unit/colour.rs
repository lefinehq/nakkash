//! Unit tests for `src/colour.rs`.

use vello_cpu::kurbo::Affine;

use super::*;
use crate::effect::Effect;
use crate::style::Color;

/// One pixel of straight `rgba`, premultiplied.
fn one(rgba: [f32; 4]) -> Pixels {
    let mut pixels = Pixels::transparent(1, 1);
    let a = rgba[3];
    pixels.data_mut()[0] = [rgba[0] * a, rgba[1] * a, rgba[2] * a, a];
    pixels
}

/// The straight colour of `rgba` after `change` with `values`.
fn after(
    change: fn(&mut Pixels, &[ParamValue], &Space),
    values: &[ParamValue],
    rgba: [f32; 4],
) -> [f32; 4] {
    let mut pixels = one(rgba);
    change(
        &mut pixels,
        values,
        &Space {
            transform: Affine::IDENTITY,
            bounds: None,
            frame: None,
            input: None,
            time: 0.0,
            sound: None,
            outline: None,
            totals: Vec::new(),
            original: None,
        },
    );
    straight(pixels.data()[0])
}

fn close(got: [f32; 4], want: [f32; 4]) {
    assert!(
        got.iter().zip(&want).all(|(g, w)| (g - w).abs() < 2e-3),
        "{got:?} is not {want:?}"
    );
}

use ParamValue::{Choice, Number};

fn color(r: f32, g: f32, b: f32) -> ParamValue {
    ParamValue::Color(Color::rgba(r, g, b, 1.0))
}

#[test]
fn tint_maps_luma_between_black_and_white() {
    let red_to_blue = [color(1.0, 0.0, 0.0), color(0.0, 0.0, 1.0), Number(1.0)];
    close(
        after(tint, &red_to_blue, [1.0, 1.0, 1.0, 1.0]),
        [0.0, 0.0, 1.0, 1.0],
    );
    close(
        after(tint, &red_to_blue, [0.0, 0.0, 0.0, 0.5]),
        [1.0, 0.0, 0.0, 0.5],
    );
    let half = [color(0.0, 0.0, 0.0), color(1.0, 1.0, 1.0), Number(0.5)];
    // Green's luma is 0.587; half of the way from green to that grey.
    close(
        after(tint, &half, [0.0, 1.0, 0.0, 1.0]),
        [0.2935, 0.7935, 0.2935, 1.0],
    );
}

/// Shadows red, midtones green, highlights blue, nothing of the original.
fn red_green_blue(blend: f32) -> [ParamValue; 4] {
    [
        color(1.0, 0.0, 0.0),
        color(0.0, 1.0, 0.0),
        color(0.0, 0.0, 1.0),
        Number(blend),
    ]
}

#[test]
fn tritone_picks_shadows_midtones_and_highlights_at_their_lumas() {
    let values = red_green_blue(0.0);
    close(
        after(tritone, &values, [0.0, 0.0, 0.0, 1.0]),
        [1.0, 0.0, 0.0, 1.0],
    );
    close(
        after(tritone, &values, [0.5, 0.5, 0.5, 0.25]),
        [0.0, 1.0, 0.0, 0.25],
    );
    close(
        after(tritone, &values, [1.0, 1.0, 1.0, 1.0]),
        [0.0, 0.0, 1.0, 1.0],
    );
}

#[test]
fn colourising_keeps_the_lightness_whatever_the_colour() {
    let colorize = [
        Number(0.0),
        Number(0.0),
        Number(0.0),
        Number(120.0),
        Number(0.5),
        Number(0.0),
        Choice(1),
    ];
    // Blue and yellow are far apart in luma and share a lightness of a half.
    for colour in [[0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 0.0, 1.0]] {
        close(
            after(hue_saturation, &colorize, colour),
            [0.25, 0.75, 0.25, 1.0],
        );
    }
}

#[test]
fn tritone_mixes_the_two_stops_either_side_of_a_luma() {
    let values = red_green_blue(0.0);
    // A quarter grey lies halfway from shadows to midtones.
    close(
        after(tritone, &values, [0.25, 0.25, 0.25, 1.0]),
        [0.5, 0.5, 0.0, 1.0],
    );
    // Three-quarter grey lies halfway from midtones to highlights.
    close(
        after(tritone, &values, [0.75, 0.75, 0.75, 1.0]),
        [0.0, 0.5, 0.5, 1.0],
    );
    // Pure green reads by its luma, 0.587: 0.174 of the way past midtones.
    close(
        after(tritone, &values, [0.0, 1.0, 0.0, 1.0]),
        [0.0, 0.826, 0.174, 1.0],
    );
}

#[test]
fn tritone_keeps_its_blend_of_the_original() {
    // Black toned red, with three quarters of black kept.
    close(
        after(tritone, &red_green_blue(0.75), [0.0, 0.0, 0.0, 1.0]),
        [0.25, 0.0, 0.0, 1.0],
    );
    // All of the original kept changes nothing.
    close(
        after(tritone, &red_green_blue(1.0), [0.2, 0.6, 0.9, 0.5]),
        [0.2, 0.6, 0.9, 0.5],
    );
}

#[test]
fn tritone_at_one_colour_floods_the_layer_and_keeps_its_alpha() {
    // The template's use: every stop white turns the layer to a white matte.
    let white = [
        color(1.0, 1.0, 1.0),
        color(1.0, 1.0, 1.0),
        color(1.0, 1.0, 1.0),
        Number(0.0),
    ];
    close(
        after(tritone, &white, [0.1, 0.3, 0.7, 0.4]),
        [1.0, 1.0, 1.0, 0.4],
    );
    assert_eq!(after(tritone, &white, [0.0; 4]), [0.0; 4]);
}

#[test]
fn tritone_plan_reads_its_values_in_order() {
    let values = red_green_blue(0.3);
    let plan = tritone_plan(
        &values,
        &Space {
            transform: Affine::IDENTITY,
            bounds: None,
            frame: None,
            input: None,
            time: 0.0,
            sound: None,
            outline: None,
            totals: Vec::new(),
            original: None,
        },
    );
    assert_eq!(
        plan,
        Tritone {
            shadows: [1.0, 0.0, 0.0],
            midtones: [0.0, 1.0, 0.0],
            highlights: [0.0, 0.0, 1.0],
            blend: 0.3,
        }
    );
    // Lumas beyond the ends pick the ends.
    assert_eq!(plan.pick(-0.5), [1.0, 0.0, 0.0]);
    assert_eq!(plan.pick(1.5), [0.0, 0.0, 1.0]);
}

#[test]
fn transparent_pixels_stay_transparent() {
    let values = [color(1.0, 0.0, 0.0), color(1.0, 1.0, 1.0), Number(1.0)];
    assert_eq!(after(tint, &values, [0.0; 4]), [0.0; 4]);
}

#[test]
fn hue_saturation_turns_hues_and_moves_saturation_and_lightness() {
    let adjust = |hue: f32, saturation: f32, lightness: f32| {
        [
            Number(hue),
            Number(saturation),
            Number(lightness),
            Number(0.0),
            Number(0.25),
            Number(0.0),
            Choice(0),
        ]
    };
    close(
        after(
            hue_saturation,
            &adjust(120.0, 0.0, 0.0),
            [1.0, 0.0, 0.0, 1.0],
        ),
        [0.0, 1.0, 0.0, 1.0],
    );
    close(
        after(
            hue_saturation,
            &adjust(0.0, -1.0, 0.0),
            [1.0, 0.0, 0.0, 1.0],
        ),
        [0.5, 0.5, 0.5, 1.0],
    );
    close(
        after(hue_saturation, &adjust(0.0, 0.0, 1.0), [0.2, 0.4, 0.6, 1.0]),
        [1.0, 1.0, 1.0, 1.0],
    );
    close(
        after(
            hue_saturation,
            &adjust(0.0, 0.0, -0.5),
            [0.2, 0.4, 0.6, 1.0],
        ),
        [0.1, 0.2, 0.3, 1.0],
    );
    let colorize = [
        Number(0.0),
        Number(0.0),
        Number(0.0),
        Number(240.0),
        Number(1.0),
        Number(0.0),
        Choice(1),
    ];
    // White's lightness is 1, so any hue at full lightness is white; grey at
    // half is the pure hue.
    close(
        after(hue_saturation, &colorize, [1.0, 1.0, 1.0, 1.0]),
        [1.0, 1.0, 1.0, 1.0],
    );
    close(
        after(hue_saturation, &colorize, [0.5, 0.5, 0.5, 1.0]),
        [0.0, 0.0, 1.0, 1.0],
    );
}

#[test]
fn colourising_lighter_keeps_the_saturation() {
    let colorize = [
        Number(0.0),
        Number(0.0),
        Number(0.0),
        Number(240.0),
        Number(0.5),
        Number(0.25),
        Choice(1),
    ];
    // Black's lightness goes a quarter of the way to white, 0.25, where a
    // saturation of a half spans 0.125 to 0.375.
    close(
        after(hue_saturation, &colorize, [0.0, 0.0, 0.0, 1.0]),
        [0.125, 0.125, 0.375, 1.0],
    );
}

#[test]
fn exposure_scales_light_by_stops() {
    let gamma_space = [Number(1.0), Number(0.0), Number(1.0), Choice(1)];
    close(
        after(exposure, &gamma_space, [0.25, 0.5, 0.75, 1.0]),
        [0.5, 1.0, 1.0, 1.0],
    );
    // In linear light, one stop doubles the light, not the encoded level.
    let linear = [Number(1.0), Number(0.0), Number(1.0), Choice(0)];
    let doubled = encode(decode(0.5) * 2.0);
    close(
        after(exposure, &linear, [0.5, 0.5, 0.5, 1.0]),
        [doubled, doubled, doubled, 1.0],
    );
    assert!((doubled - 0.686).abs() < 1e-3);
    let nothing = [Number(0.0), Number(0.0), Number(1.0), Choice(0)];
    close(
        after(exposure, &nothing, [0.3, 0.6, 0.9, 1.0]),
        [0.3, 0.6, 0.9, 1.0],
    );
}

#[test]
fn levels_map_between_ranges_on_their_channel() {
    let values = |channel: u8| {
        [
            Number(0.2),
            Number(0.6),
            Number(1.0),
            Number(0.0),
            Number(1.0),
            Choice(channel),
        ]
    };
    close(
        after(levels, &values(0), [0.4, 0.1, 0.8, 1.0]),
        [0.5, 0.0, 1.0, 1.0],
    );
    close(
        after(levels, &values(1), [0.4, 0.1, 0.8, 1.0]),
        [0.5, 0.1, 0.8, 1.0],
    );
    let gamma = [
        Number(0.0),
        Number(1.0),
        Number(2.0),
        Number(0.0),
        Number(1.0),
        Choice(0),
    ];
    close(
        after(levels, &gamma, [0.25, 0.25, 0.25, 1.0]),
        [0.5, 0.5, 0.5, 1.0],
    );
}

#[test]
fn invert_inverts_its_channel_and_keeps_its_blend() {
    close(
        after(invert, &[Number(0.0), Choice(0)], [0.2, 0.4, 1.0, 1.0]),
        [0.8, 0.6, 0.0, 1.0],
    );
    close(
        after(invert, &[Number(0.5), Choice(3)], [0.2, 0.4, 1.0, 1.0]),
        [0.2, 0.4, 0.5, 1.0],
    );
    close(
        after(invert, &[Number(0.0), Choice(4)], [0.2, 0.4, 1.0, 0.25]),
        [0.2, 0.4, 1.0, 0.75],
    );
}

fn curve(points: &[[f32; 2]]) -> ParamValue {
    ParamValue::Curve(Curve::new(points).unwrap())
}

#[test]
fn curves_run_each_channels_curve_then_rgb() {
    let straight = curve(&[]);
    let lift_red = [
        straight,
        curve(&[[0.0, 0.2], [1.0, 1.0]]),
        straight,
        straight,
        straight,
    ];
    close(
        after(curves, &lift_red, [0.0, 0.0, 0.0, 1.0]),
        [51.0 / 255.0, 0.0, 0.0, 1.0],
    );
    // Red lifted to 0.2, then rgb halves every level.
    let then_halve = [
        curve(&[[0.0, 0.0], [1.0, 0.5]]),
        lift_red[1],
        straight,
        straight,
        straight,
    ];
    close(
        after(curves, &then_halve, [0.0, 0.0, 1.0, 1.0]),
        [26.0 / 255.0, 0.0, 128.0 / 255.0, 1.0],
    );
    let identity = [straight; 5];
    close(
        after(curves, &identity, [0.3, 0.6, 0.9, 0.5]),
        [0.3, 0.6, 0.9, 0.5],
    );
}

#[test]
fn curves_are_flat_beyond_their_ends() {
    let middle = curve(&[[0.25, 0.1], [0.75, 0.8]]);
    let straight = curve(&[]);
    let values = [middle, straight, straight, straight, straight];
    let low = 26.0 / 255.0;
    let high = 204.0 / 255.0;
    close(
        after(curves, &values, [0.0, 0.2, 1.0, 1.0]),
        [low, low, high, 1.0],
    );
}

#[test]
fn black_white_turns_each_hue_as_light_as_its_share() {
    let defaults: Vec<ParamValue> = [0.4, 0.6, 0.4, 0.6, 0.2, 0.8, 0.0]
        .map(Number)
        .into_iter()
        .chain([color(0.88, 0.83, 0.7)])
        .collect();
    let grey = |rgba| after(black_white, &defaults, rgba);
    close(grey([1.0, 1.0, 1.0, 1.0]), [1.0, 1.0, 1.0, 1.0]);
    close(grey([1.0, 0.0, 0.0, 1.0]), [0.4, 0.4, 0.4, 1.0]);
    close(grey([1.0, 1.0, 0.0, 1.0]), [0.6, 0.6, 0.6, 1.0]);
    close(grey([1.0, 0.0, 1.0, 0.5]), [0.8, 0.8, 0.8, 0.5]);
    // Orange: its lowest is 0, red over yellow 0.5 at 0.4, yellow 0.5 at 0.6.
    close(grey([1.0, 0.5, 0.0, 1.0]), [0.5, 0.5, 0.5, 1.0]);
    let mut tinted = defaults.clone();
    tinted[6] = Number(1.0);
    tinted[7] = color(0.0, 0.0, 1.0);
    // Mid grey tinted pure blue is the pure hue at half lightness.
    close(
        after(black_white, &tinted, [0.5, 0.5, 0.5, 1.0]),
        [0.0, 0.0, 1.0, 1.0],
    );
}

/// What the straight grey level `x` becomes by `brightness-contrast` with
/// `brightness`, `contrast` and `legacy` (0 off, 1 on).
fn brightness_contrast_of(brightness: f32, contrast: f32, legacy: u8, x: f32) -> f32 {
    let values = [Number(brightness), Number(contrast), Choice(legacy)];
    after(brightness_contrast, &values, [x, x, x, 1.0])[0]
}

/// The original's 8-bit levels for grey ramps through the curves, measured
/// by EffectCraft (`crates/effects/src/color_fx/tests.rs`,
/// `brightness_contrast_modern_matches_ae_ramp_samples` and
/// `negative_brightness_and_contrast_invert_the_positive_curves`):
/// brightness and contrast as the original's sliders, the input level and
/// what the original drew.
const MEASURED_LEVELS: [(f32, f32, u8, u8); 19] = [
    (0.0, 100.0, 64, 40),
    (0.0, 100.0, 128, 129),
    (0.0, 100.0, 192, 217),
    (0.0, 50.0, 64, 53),
    (0.0, 50.0, 192, 205),
    (0.0, -50.0, 64, 77),
    (100.0, 0.0, 128, 209),
    (50.0, 0.0, 128, 171),
    (106.0, -18.0, 128, 214),
    (-40.0, 0.0, 64, 50),
    (-40.0, 0.0, 128, 99),
    (-40.0, 0.0, 191, 155),
    (-40.0, 0.0, 234, 207),
    (0.0, -50.0, 21, 28),
    (0.0, -50.0, 64, 76),
    (0.0, -50.0, 191, 179),
    (0.0, -50.0, 234, 227),
    (40.0, 0.0, 128, 162),
    (0.0, 50.0, 64, 52),
];

#[test]
fn brightness_contrast_curves_draw_the_measured_levels_within_one_step() {
    let mut worst = 0.0f32;
    let mut sum = 0.0;
    for (brightness, contrast, input, measured) in MEASURED_LEVELS {
        let x = f32::from(input) / 255.0;
        let level = brightness_contrast_of(brightness / 100.0, contrast / 100.0, 0, x) * 255.0;
        let off = (level - f32::from(measured)).abs();
        assert!(
            (level.round() - f32::from(measured)).abs() <= 1.0,
            "brightness {brightness} contrast {contrast} at {input}: {level} for {measured}"
        );
        worst = worst.max(off);
        sum += off;
    }
    // The fit: at most 1.14 of a step off, 0.54 on average.
    assert!(worst < 1.15, "{worst}");
    assert!(sum / 19.0 < 0.55, "{}", sum / 19.0);
}

#[test]
fn darkening_curves_invert_the_brightening_ones() {
    for brightness in [0.1, 0.4, 1.0, 1.5] {
        for i in 0..=20 {
            let x = i as f32 / 20.0;
            let up = brightness_contrast_of(brightness, 0.0, 0, x);
            let back = brightness_contrast_of(-brightness, 0.0, 0, up);
            // Within a quarter of an 8-bit step: at brightness 1.5, 0.95
            // brightens to within two f32 steps of 1, and the way back
            // cannot recover what the float does not hold (8.5e-4 off).
            assert!((back - x).abs() < 1e-3, "{brightness} at {x}: {back}");
        }
    }
}

#[test]
fn brightness_contrast_curves_keep_black_white_and_their_order() {
    for brightness in [-1.5, -0.7, 0.0, 0.3, 1.5] {
        for contrast in [-1.0, -0.5, 0.0, 0.6, 1.0] {
            assert_eq!(brightness_contrast_of(brightness, contrast, 0, 0.0), 0.0);
            assert!((brightness_contrast_of(brightness, contrast, 0, 1.0) - 1.0).abs() < 1e-6);
            let mut last = 0.0;
            for i in 1..=100 {
                let level = brightness_contrast_of(brightness, contrast, 0, i as f32 / 100.0);
                assert!(level >= last, "{brightness} {contrast} at {i}");
                last = level;
            }
        }
    }
}

#[test]
fn contrast_below_a_half_draws_as_a_half() {
    for x in [0.1, 0.3, 0.8] {
        assert_eq!(
            brightness_contrast_of(0.2, -1.0, 0, x),
            brightness_contrast_of(0.2, -0.5, 0, x)
        );
    }
}

#[test]
fn brightness_contrast_at_rest_changes_nothing() {
    for x in [0.0, 0.13, 0.5, 0.77, 1.0] {
        // The curves leave the level exactly; the line moves it to mid grey
        // and back, which may round it by a bit.
        assert_eq!(brightness_contrast_of(0.0, 0.0, 0, x), x);
        assert!((brightness_contrast_of(0.0, 0.0, 1, x) - x).abs() < 1e-7);
    }
}

#[test]
fn legacy_brightness_contrast_is_a_line_about_mid_grey_clipped_at_the_end() {
    // Brightness adds its share of the full range.
    assert!((brightness_contrast_of(0.5, 0.0, 1, 0.2) - 0.7).abs() < 1e-6);
    // Contrast 0.5 doubles the distance from mid grey, -0.5 halves it.
    assert!((brightness_contrast_of(0.0, 0.5, 1, 0.6) - 0.7).abs() < 1e-6);
    assert!((brightness_contrast_of(0.0, -0.5, 1, 0.9) - 0.7).abs() < 1e-6);
    // Nothing is clipped between the two: 0.9 + 0.5 is 0.9 from grey,
    // halved.
    assert!((brightness_contrast_of(0.5, -0.5, 1, 0.9) - 0.95).abs() < 1e-6);
    // Contrast 1 is a threshold at mid grey, -1 flat grey.
    assert_eq!(brightness_contrast_of(0.0, 1.0, 1, 0.5), 1.0);
    assert_eq!(brightness_contrast_of(0.0, 1.0, 1, 0.49), 0.0);
    assert_eq!(brightness_contrast_of(0.1, 1.0, 1, 0.41), 1.0);
    assert_eq!(brightness_contrast_of(0.3, -1.0, 1, 0.9), 0.5);
    // The result is clipped.
    assert_eq!(brightness_contrast_of(1.0, 0.0, 1, 0.3), 1.0);
}

#[test]
fn posterize_cuts_each_channel_into_bands_of_equal_width() {
    let two = Posterize { levels: 2.0 };
    assert_eq!(two.level(0.0), 0.0);
    assert_eq!(two.level(0.49), 0.0);
    assert_eq!(two.level(0.5), 1.0);
    assert_eq!(two.level(1.0), 1.0);
    // Three bands: below a third black, to two thirds mid grey, then white.
    let three = Posterize { levels: 3.0 };
    assert_eq!(three.level(0.3), 0.0);
    assert_eq!(three.level(0.34), 0.5);
    assert_eq!(three.level(0.66), 0.5);
    assert_eq!(three.level(0.67), 1.0);
    // Levels past the ends are held at them first.
    assert_eq!(three.level(-0.2), 0.0);
    assert_eq!(three.level(1.5), 1.0);
}

#[test]
fn posterize_at_every_level_count_keeps_black_and_white_and_never_falls() {
    for levels in 2..=255 {
        let plan = Posterize {
            levels: levels as f32,
        };
        assert_eq!(plan.level(0.0), 0.0, "{levels}");
        assert_eq!(plan.level(1.0), 1.0, "{levels}");
        let out: Vec<f32> = (0..=255).map(|k| plan.level(k as f32 / 255.0)).collect();
        assert!(out.windows(2).all(|w| w[1] >= w[0]), "{levels}");
        // Exactly `levels` levels come out of all 256 8-bit levels.
        let mut distinct = out.clone();
        distinct.dedup();
        assert_eq!(distinct.len(), levels.min(256), "{levels}");
    }
}

#[test]
fn posterize_at_255_levels_moves_no_8_bit_level_by_more_than_one_step() {
    let plan = Posterize { levels: 255.0 };
    for k in 0..=255 {
        let level = k as f32 / 255.0;
        let moved = (plan.level(level) - level).abs() * 255.0;
        assert!(moved <= 1.01, "{k}: {moved}");
    }
}

#[test]
fn posterize_works_on_straight_colour_and_keeps_alpha() {
    // Half-covered mid-red at 4 levels: the straight 0.6 falls in the
    // third band, two thirds, and alpha stays a half.
    close(
        after(posterize, &[Number(4.0)], [0.6, 0.1, 0.9, 0.5]),
        [2.0 / 3.0, 0.0, 1.0, 0.5],
    );
    close(
        after(posterize, &[Number(4.0)], [0.0, 0.0, 0.0, 0.0]),
        [0.0, 0.0, 0.0, 0.0],
    );
}

#[test]
fn posterize_plan_rounds_and_holds_its_levels() {
    let space = Space::default();
    assert_eq!(posterize_plan(&[Number(6.6)], &space).levels, 7.0);
    assert_eq!(posterize_plan(&[Number(1.0)], &space).levels, 2.0);
    assert_eq!(posterize_plan(&[Number(400.0)], &space).levels, 255.0);
    let effect = Effect::new("posterize", &[]).unwrap();
    assert_eq!(effect.values()[0], Number(7.0));
}

#[test]
fn photo_filter_tints_in_linear_light_and_preserves_lab_lightness() {
    use crate::Color as PixelColor;
    // Density 0 leaves any pixel unchanged.
    let warm = ParamValue::Color(PixelColor::rgba(236.0 / 255.0, 138.0 / 255.0, 0.0, 1.0));
    close(
        after(
            photo_filter,
            &[Number(0.0), warm, Choice(0)],
            [0.4, 0.5, 0.6, 0.5],
        ),
        [0.4, 0.5, 0.6, 0.5],
    );
    // With preserve-luminosity off, warm filter darkens blue and green while keeping alpha.
    let darkened = after(
        photo_filter,
        &[Number(0.5), warm, Choice(1)],
        [0.5, 0.5, 0.5, 0.8],
    );
    assert!(darkened[0] > darkened[1] && darkened[1] > darkened[2]);
    assert!(darkened[0] < 0.5);
    assert!((darkened[3] - 0.8).abs() < 1e-6);

    // With preserve-luminosity on, red rises above original 0.5 to compensate blue drop.
    let preserved = after(
        photo_filter,
        &[Number(0.5), warm, Choice(0)],
        [0.5, 0.5, 0.5, 0.8],
    );
    assert!(preserved[0] > 0.5 && preserved[2] < 0.5);
    assert!((preserved[3] - 0.8).abs() < 1e-6);
}

#[test]
fn broadcast_colors_leaves_neutral_unchanged_and_clamps_saturated_yellow() {
    // Neutral grey is always broadcast-safe.
    assert_eq!(
        after(
            broadcast_colors,
            &[Number(110.0), Choice(0), Choice(0)],
            [0.5, 0.5, 0.5, 1.0],
        ),
        [0.5, 0.5, 0.5, 1.0],
    );
    // Pure yellow exceeds 110 IRE: reduce-luminance lowers it, reduce-saturation raises blue.
    let yellow = [1.0, 1.0, 0.0, 1.0];
    let lum = after(
        broadcast_colors,
        &[Number(110.0), Choice(0), Choice(0)],
        yellow,
    );
    let sat = after(
        broadcast_colors,
        &[Number(110.0), Choice(0), Choice(1)],
        yellow,
    );
    assert!(lum[0] < 0.95 && lum[1] < 0.95);
    assert!(sat[2] > 0.1);
    // key-out-unsafe zeroes yellow alpha while keeping neutral grey.
    let keyed = after(
        broadcast_colors,
        &[Number(110.0), Choice(0), Choice(2)],
        yellow,
    );
    assert_eq!(keyed[3], 0.0);
}

#[test]
fn toner_maps_duotone_tritone_pentone_and_solid() {
    use ParamValue::{Choice, Color as PColor, Number};
    let s = PColor(Color::rgba(0.0, 0.0, 0.0, 1.0));
    let d = PColor(Color::rgba(0.2, 0.0, 0.0, 1.0));
    let m = PColor(Color::rgba(0.0, 0.5, 0.0, 1.0));
    let b = PColor(Color::rgba(0.0, 0.0, 0.8, 1.0));
    let h = PColor(Color::rgba(1.0, 1.0, 1.0, 1.0));
    // Mid grey (luma 0.5) hits midtones in tritone (0) and pentone (2) and solid (3).
    let mid = [0.5, 0.5, 0.5, 1.0];
    let tri = after(toner, &[s, d, m, b, h, Number(0.0), Choice(0)], mid);
    assert!((tri[1] - 0.5).abs() < 1e-3 && tri[0] < 1e-3);
    // Quarter grey (luma 0.25) hits darktones in pentone (2).
    let qtr = [0.25, 0.25, 0.25, 1.0];
    let pen = after(toner, &[s, d, m, b, h, Number(0.0), Choice(2)], qtr);
    assert!((pen[0] - 0.2).abs() < 1e-3 && pen[1] < 1e-3);
    // Solid (3) returns midtones regardless of input luminance.
    let sol = after(
        toner,
        &[s, d, m, b, h, Number(0.0), Choice(3)],
        [1.0, 1.0, 1.0, 1.0],
    );
    assert!((sol[1] - 0.5).abs() < 1e-3);
}
