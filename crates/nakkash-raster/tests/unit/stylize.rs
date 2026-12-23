use vello_cpu::kurbo::{Affine, Rect};

use rstest::rstest;

use super::{cartoon, frame_band, spotlight, timecode, vignette};
use crate::effect::{ParamValue, Space};
use crate::pixels::Pixels;
use crate::style::Color;

fn solid(w: u16, h: u16, rgba: [f32; 4]) -> Pixels {
    let mut p = Pixels::transparent(w, h);
    p.data_mut().fill(rgba);
    p
}

#[test]
fn spotlight_lights_the_cone_target_brighter_than_outside() {
    let mut pixels = solid(64, 64, [0.8, 0.8, 0.8, 1.0]);
    let space = Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        ..Space::default()
    };
    let values = [
        ParamValue::Point([32.0, 0.0]),
        ParamValue::Point([32.0, 32.0]),
        ParamValue::Number(50.0),
        ParamValue::Number(20.0),
        ParamValue::Number(0.25),
        ParamValue::Color(Color::WHITE),
        ParamValue::Number(1.0),
        ParamValue::Choice(0), // light-shadow
    ];
    spotlight(&mut pixels, &values, &space);
    assert!(pixels.get(32, 32)[0] > pixels.get(2, 60)[0]);
    // Outside the cone, light-shadow keeps the base layer colour intact rather than zeroing it.
    assert!((pixels.get(2, 60)[0] - 0.8).abs() < 0.05);
}

#[test]
fn vignette_darkens_corners_more_than_center() {
    let mut pixels = solid(64, 64, [0.8, 0.8, 0.8, 1.0]);
    let space = Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        ..Space::default()
    };
    let values = [
        ParamValue::Number(1.0),
        ParamValue::Number(60.0),
        ParamValue::Point([32.0, 32.0]),
        ParamValue::Number(0.0),
        ParamValue::Number(0.5),
        ParamValue::Number(0.0),
        ParamValue::Number(0.5),
        ParamValue::Choice(0),
    ];
    vignette(&mut pixels, &values, &space);
    assert!(pixels.get(32, 32)[0] > pixels.get(0, 0)[0] + 0.05);
    // Horizontal angle of view of 90° places focal length at half-width (cos = 1/sqrt(2), cos^4 = 0.25 at left/right edge mid-height).
    let mut wide = solid(100, 50, [1.0, 1.0, 1.0, 1.0]);
    let wide_space = Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(0.0, 0.0, 100.0, 50.0)),
        ..Space::default()
    };
    let wide_vals = [
        ParamValue::Number(1.0),
        ParamValue::Number(90.0),
        ParamValue::Point([50.0, 25.0]),
        ParamValue::Number(0.0),
        ParamValue::Number(0.5),
        ParamValue::Number(0.0),
        ParamValue::Number(0.5),
        ParamValue::Choice(0),
    ];
    vignette(&mut wide, &wide_vals, &wide_space);
    assert!((wide.get(0, 25)[0] - 0.25).abs() < 0.02);
}

/// The level a white layer of `size` keeps under a vignette by its box, at
/// `at` in shares of the box.
fn framed(size: (u16, u16), values: [f32; 4], at: [f64; 2]) -> f32 {
    let [amount, midpoint, roundness, feather] = values;
    let mut pixels = solid(size.0, size.1, [0.5, 0.5, 0.5, 1.0]);
    // Away from the origin, so the box's middle is what counts.
    let space = Space {
        transform: Affine::translate((-300.0, 40.0)),
        bounds: Some(Rect::new(
            300.0,
            -40.0,
            300.0 + f64::from(size.0),
            f64::from(size.1) - 40.0,
        )),
        ..Space::default()
    };
    vignette(
        &mut pixels,
        &[
            ParamValue::Number(amount),
            ParamValue::Number(45.0),
            ParamValue::Point([0.0, 0.0]),
            ParamValue::Number(0.0),
            ParamValue::Number(midpoint),
            ParamValue::Number(roundness),
            ParamValue::Number(feather),
            ParamValue::Choice(1),
        ],
        &space,
    );
    let place = |share: f64, side: u16| i64::from(((share * f64::from(side)) as u16).min(side - 1));
    pixels.get(place(at[0], size.0), place(at[1], size.1))[0] / 0.5
}

/// Where the light starts to fall and where it has, against the bands
/// fitted one by one to renders of the original on an even grey (in shares
/// of the box, whose corner is `1/sqrt(2)` from its middle), each published
/// to within 0.04 of the form they share.
#[rstest]
#[case(0.5, 0.5, [0.339, 0.704])]
#[case(0.2, 0.5, [0.267, 0.540])]
#[case(0.8, 0.5, [0.399, 0.892])]
#[case(0.5, 1.0, [0.166, 0.929])]
#[case(0.8, 0.0, [0.608, 0.619])]
fn a_framed_vignettes_band_lies_where_it_was_measured(
    #[case] midpoint: f32,
    #[case] feather: f32,
    #[case] measured: [f32; 2],
) {
    let band = frame_band(midpoint, feather).map(|share| share * std::f32::consts::FRAC_1_SQRT_2);
    for (here, there) in band.iter().zip(measured) {
        assert!((here - there).abs() < 0.04, "{band:?} is not {measured:?}");
    }
}

#[test]
fn a_framed_vignette_follows_its_layers_box() {
    let wide = (400, 200);
    let plain = [0.444, 0.5, 0.0, 0.5];
    // The middle is untouched, and a corner keeps what the amount leaves.
    assert_eq!(framed(wide, plain, [0.5, 0.5]), 1.0);
    assert!((framed(wide, plain, [0.0, 0.0]) - 0.556).abs() < 5e-3);
    assert!((framed(wide, plain, [1.0, 1.0]) - 0.556).abs() < 5e-3);
    // An ellipse: the sides fall alike. A circle: the far sides fall more.
    // The box: every side falls as the corners do.
    let sides = |roundness| {
        let values = [0.8, 0.2, roundness, 0.5];
        (
            framed(wide, values, [0.0, 0.5]),
            framed(wide, values, [0.5, 0.0]),
        )
    };
    let (left, top) = sides(0.0);
    assert!((left - top).abs() < 0.02, "{left} {top}");
    let (left, top) = sides(1.0);
    assert!(left < top - 0.2, "{left} {top}");
    let (left, top) = sides(-1.0);
    assert!(
        (left - 0.2).abs() < 0.02 && (top - 0.2).abs() < 0.02,
        "{left} {top}"
    );
    // No feather is a hard edge, and below 0 it brightens.
    let hard = [1.0, 0.0, 0.0, 0.0];
    assert_eq!(framed(wide, hard, [0.5, 0.5]), 1.0);
    assert_eq!(framed(wide, hard, [0.0, 0.0]), 0.0);
    assert!((framed(wide, [-0.3, 0.5, 0.0, 0.5], [0.0, 0.0]) - 1.3).abs() < 5e-3);
    // None changes nothing.
    assert_eq!(framed(wide, [0.0, 0.5, 0.0, 0.5], [0.0, 0.0]), 1.0);
}

#[test]
fn cartoon_detects_high_contrast_edge() {
    let mut pixels = solid(32, 32, [0.1, 0.1, 0.1, 1.0]);
    for y in 0..32u16 {
        for x in 16..32u16 {
            pixels.data_mut()[usize::from(y) * 32 + usize::from(x)] = [0.9, 0.9, 0.9, 1.0];
        }
    }
    let space = Space {
        transform: Affine::IDENTITY,
        bounds: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
        ..Space::default()
    };
    let values = [
        ParamValue::Number(2.0),
        ParamValue::Number(10.0),
        ParamValue::Number(6.0),
        ParamValue::Number(0.7),
        ParamValue::Number(1.2),
        ParamValue::Number(2.0),
        ParamValue::Number(0.5),
        ParamValue::Number(1.0),
        ParamValue::Number(1.0),
        ParamValue::Number(0.0),
        ParamValue::Number(1.0),
        ParamValue::Choice(2), // edges only
    ];
    cartoon(&mut pixels, &values, &space);
    assert!(pixels.get(16, 16)[3] > 0.2);
    assert!(pixels.get(2, 16)[3] < 0.05);
}

#[test]
fn timecode_draws_distinct_digits_over_time() {
    let draw = |t: f64| {
        let mut pixels = solid(128, 64, [0.0, 0.0, 0.0, 0.0]);
        let space = Space {
            transform: Affine::IDENTITY,
            bounds: Some(Rect::new(0.0, 0.0, 128.0, 64.0)),
            time: t,
            ..Space::default()
        };
        let values = [
            ParamValue::Number(30.0),
            ParamValue::Number(0.0),
            ParamValue::Point([64.0, 32.0]),
            ParamValue::Number(14.0),
            ParamValue::Color(Color::WHITE),
            ParamValue::Color(Color::BLACK),
            ParamValue::Number(1.0),
            ParamValue::Choice(0), // smpte
            ParamValue::Choice(0), // layer
            ParamValue::Choice(0), // drop-frame off
            ParamValue::Choice(1), // show-box off
            ParamValue::Choice(1), // composite off
        ];
        timecode(&mut pixels, &values, &space);
        pixels
    };
    let f0 = draw(0.0);
    let f1 = draw(1.5);
    assert!(f0.data().iter().any(|p| p[3] > 0.5));
    assert_ne!(f0, f1);
}
