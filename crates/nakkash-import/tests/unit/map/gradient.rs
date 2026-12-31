//! Unit tests for `src/map/gradient.rs`: a gradient's colour and alpha
//! stops as the scene's stops, and gradient paints imported.

use pretty_assertions::assert_eq;
use serde_json::{Value as Json, json};

use super::*;
use crate::map::{Options, import};
use crate::model::{
    AlphaStop, Child, ColorStop, Ease, Interpolation, Keyframe, LayerKind, Stream, Value,
};
use crate::test_support::build::{comp, group, layer, number, point, project, property};

/// Colour stops at `(offset, midpoint, [r, g, b])` and alpha stops at
/// `(offset, midpoint, alpha)`.
fn gradient(colors: &[(f64, f64, [f64; 3])], alphas: &[(f64, f64, f64)]) -> GradientStops {
    GradientStops {
        colors: colors
            .iter()
            .map(|&(offset, midpoint, [r, g, b])| ColorStop {
                offset,
                midpoint,
                color: [r, g, b, 1.0],
            })
            .collect(),
        alphas: alphas
            .iter()
            .map(|&(offset, midpoint, alpha)| AlphaStop {
                offset,
                midpoint,
                alpha,
            })
            .collect(),
    }
}

/// A stop of the scene.
fn stop(offset: f64, color: [f64; 3], opacity: f64) -> Stop {
    Stop {
        offset,
        color,
        opacity,
    }
}

#[test]
fn colour_and_alpha_stops_meet_at_every_offset_either_has() {
    // Miter_Limit's gradient stroke: blue to black, alpha 0.5 to 0.25.
    let stops = stops(&gradient(
        &[(0.0, 0.5, [0.0, 0.0, 1.0]), (1.0, 0.5, [0.0, 0.0, 0.0])],
        &[(0.0, 0.5, 0.5), (0.5, 0.5, 1.0), (1.0, 0.5, 0.25)],
    ));
    assert_eq!(
        stops,
        [
            stop(0.0, [0.0, 0.0, 1.0], 0.5),
            stop(0.5, [0.0, 0.0, 0.5], 1.0),
            stop(1.0, [0.0, 0.0, 0.0], 0.25),
        ]
    );
}

#[test]
fn the_ends_carry_on_past_the_first_and_last_stops() {
    let stops = stops(&gradient(
        &[(0.25, 0.5, [1.0, 0.0, 0.0]), (0.75, 0.5, [0.0, 1.0, 0.0])],
        &[(0.0, 0.5, 1.0), (1.0, 0.5, 1.0)],
    ));
    assert_eq!(
        stops,
        [
            stop(0.0, [1.0, 0.0, 0.0], 1.0),
            stop(0.25, [1.0, 0.0, 0.0], 1.0),
            stop(0.75, [0.0, 1.0, 0.0], 1.0),
            stop(1.0, [0.0, 1.0, 0.0], 1.0),
        ]
    );
}

#[test]
fn two_stops_at_one_offset_step_there() {
    let stops = stops(&gradient(
        &[
            (0.0, 0.5, [1.0, 0.0, 0.0]),
            (0.5, 0.5, [1.0, 0.0, 0.0]),
            (0.5, 0.5, [0.0, 0.0, 1.0]),
            (1.0, 0.5, [0.0, 0.0, 1.0]),
        ],
        &[(0.0, 0.5, 1.0), (1.0, 0.5, 1.0)],
    ));
    let offsets: Vec<f64> = stops.iter().map(|s| s.offset).collect();
    assert_eq!(offsets, [0.0, 0.5, 0.5, 1.0]);
    assert_eq!(stops[1].color, [1.0, 0.0, 0.0]);
    assert_eq!(stops[2].color, [0.0, 0.0, 1.0]);
}

#[test]
fn a_midpoint_off_halfway_is_followed_in_steps_through_its_half() {
    let stops = stops(&gradient(
        &[(0.0, 0.25, [0.0, 0.0, 0.0]), (1.0, 0.5, [1.0, 1.0, 1.0])],
        &[(0.0, 0.5, 1.0), (1.0, 0.5, 1.0)],
    ));
    assert_eq!(stops.len(), CURVE_STEPS + 1);
    // Turned round, it mixes the same.
    let back = super::stops(&gradient(
        &[(0.0, 0.75, [1.0, 1.0, 1.0]), (1.0, 0.5, [0.0, 0.0, 0.0])],
        &[(0.0, 0.5, 1.0), (1.0, 0.5, 1.0)],
    ));
    for (one, other) in stops.iter().zip(back.iter().rev()) {
        assert!((one.offset + other.offset - 1.0).abs() < 1e-12);
        assert!((one.color[0] - other.color[0]).abs() < 1e-12);
    }
    // Each step mixes further than the one before.
    assert!(stops.windows(2).all(|w| w[1].color[0] > w[0].color[0]));
}

/// A shape layer whose root holds a rectangle and `paint`, imported plain;
/// the paint's scene item and the unsupported findings.
fn imported(paint: crate::model::Group) -> (Json, Vec<String>) {
    let mut shape = layer(1, "Shape", vec![]);
    shape.kind = LayerKind::Shape;
    shape.properties.children = vec![Child::Group(group(
        "ADBE Root Vectors Group",
        vec![
            Child::Group(group("ADBE Vector Shape - Rect", vec![])),
            Child::Group(paint),
        ],
    ))];
    let options = Options {
        plain: true,
        ..Options::default()
    };
    let import = import(
        &project(vec![(2, "Main", comp(vec![shape], 2.0))]),
        &options,
    )
    .expect("it imports");
    let unsupported = import
        .mapping
        .unsupported
        .iter()
        .map(|f| f.what.clone())
        .collect();
    (import.json["layers"][0]["shapes"][1].clone(), unsupported)
}

/// The gradient colours property holding `stream`.
fn colors(stream: Stream) -> Child {
    Child::Property(property("ADBE Vector Grad Colors", stream))
}

/// Green to lime, as the pill of issue #301.
fn pill() -> Value {
    Value::Gradient(Box::new(gradient(
        &[(0.0, 0.5, [0.0, 0.4, 0.2]), (1.0, 0.5, [0.6, 1.0, 0.0])],
        &[(0.0, 0.5, 1.0), (1.0, 0.5, 1.0)],
    )))
}

#[test]
fn a_gradient_fill_becomes_a_gradient_fill_of_stops() {
    let (fill, unsupported) = imported(group(
        "ADBE Vector Graphic - G-Fill",
        vec![
            Child::Property(property("ADBE Vector Grad Type", number(2.0))),
            Child::Property(property("ADBE Vector Grad Start Pt", point(-75.0, 0.0))),
            Child::Property(property("ADBE Vector Grad End Pt", point(75.0, 0.0))),
            Child::Property(property("ADBE Vector Grad HiLite Length", number(50.0))),
            colors(Stream::Static(pill())),
        ],
    ));
    assert_eq!(unsupported, Vec::<String>::new());
    assert_eq!(
        fill,
        json!({
            "gradient-fill": [
                {"stop": [0, 0.4, 0.2, 1], "offset": 0},
                {"stop": [0.6, 1, 0, 1], "offset": 1},
            ],
            "type": "radial",
            "start": [-75, 0],
            "end": [75, 0],
            "highlight": 0.5,
        })
    );
}

#[test]
fn a_gradient_stroke_becomes_a_gradient_stroke_with_its_line() {
    let (stroke, unsupported) = imported(group(
        "ADBE Vector Graphic - G-Stroke",
        vec![
            Child::Property(property("ADBE Vector Stroke Width", number(45.0))),
            colors(Stream::Static(pill())),
        ],
    ));
    assert_eq!(unsupported, Vec::<String>::new());
    assert_eq!(stroke["gradient-stroke"].as_array().map(Vec::len), Some(2));
    assert_eq!(stroke["width"], 45);
    assert_eq!(stroke.get("type"), None, "linear is the default");
}

#[test]
fn keyed_gradient_colours_key_each_stop() {
    let key = |time: f64, value: Value| Keyframe {
        time,
        value,
        in_interpolation: Interpolation::Linear,
        out_interpolation: Interpolation::Linear,
        in_ease: vec![Ease {
            speed: 0.0,
            influence: 1.0 / 6.0,
        }],
        out_ease: vec![Ease {
            speed: 0.0,
            influence: 1.0 / 6.0,
        }],
        spatial: None,
        continuous: false,
        auto_bezier: false,
        roving: false,
        progress: Vec::new(),
    };
    let red = Value::Gradient(Box::new(gradient(
        &[(0.0, 0.5, [1.0, 0.0, 0.0]), (1.0, 0.5, [0.6, 1.0, 0.0])],
        &[(0.0, 0.5, 1.0), (1.0, 0.5, 1.0)],
    )));
    let (fill, unsupported) = imported(group(
        "ADBE Vector Graphic - G-Fill",
        vec![colors(Stream::Animated(vec![
            key(0.0, pill()),
            key(1.0, red),
        ]))],
    ));
    assert_eq!(unsupported, Vec::<String>::new());
    let stops = &fill["gradient-fill"];
    assert_eq!(stops[0]["stop"], json!([0, 0.4, 0.2, 1]));
    assert_eq!(stops[0]["anim"]["color"][1]["v"], json!([1, 0, 0, 1]));
    assert_eq!(stops[1].get("anim"), None, "the second stop holds still");
}

#[test]
fn colours_the_reader_kept_opaque_are_reported() {
    let (_, unsupported) = imported(group(
        "ADBE Vector Graphic - G-Fill",
        vec![colors(Stream::Static(Value::Opaque {
            reason: crate::model::Reason::Gradient,
        }))],
    ));
    assert_eq!(
        unsupported,
        ["gradient colours laid out other than the import reads (drawn as nothing)"]
    );
}

/// Red to blue over 69 px with a midpoint of 20 %, as the original draws it
/// in 8 bits (D452).
#[test]
fn a_midpoint_mixes_as_the_original_does() {
    let drawn = [
        (7.0, 182.0),
        (13.0, 133.0),
        (19.0, 93.0),
        (28.0, 50.0),
        (40.0, 17.0),
        (52.0, 3.0),
    ];
    for (x, red) in drawn {
        let mixed = (1.0 - super::curve(x / 69.0, 0.137 / 0.69)) * 255.0;
        assert!((mixed - red).abs() < 1.0, "{x} px: {mixed} for {red}");
    }
}
