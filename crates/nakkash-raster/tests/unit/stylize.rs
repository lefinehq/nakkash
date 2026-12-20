use vello_cpu::kurbo::{Affine, Rect};

use super::{cartoon, spotlight, timecode, vignette};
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
    ];
    vignette(&mut wide, &wide_vals, &wide_space);
    assert!((wide.get(0, 25)[0] - 0.25).abs() < 0.02);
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
