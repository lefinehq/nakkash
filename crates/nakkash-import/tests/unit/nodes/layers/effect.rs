//! Unit tests for `src/nodes/layers/effect.rs`: colours times a gain plus a
//! brightness, as levels.

use pretty_assertions::assert_eq;
use rstest::rstest;

use crate::model::Value;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, top, value};

fn corrected(kind: &str, inputs: &str) -> Lowered {
    lowered(&format!(
        "A = Background {{ }},
         Fix = {kind} {{ Inputs = {{ Input = Input {{ SourceOp = \"A\" }}, {inputs} }} }},
         Fade = BezierSpline {{ KeyFrames = {{ [0] = {{ 1, Flags = {{ Linear = true }} }}, [10] = {{ 0.5 }} }} }},"
    ))
}

/// What the levels of the first layer make of `x` at `time`.
fn made_of(made: &Lowered, x: f64, time: f64) -> f64 {
    let number = |parameter: &str, usual: f64| match value(
        &top(made)[0],
        &format!("ADBE Pro Levels2-{parameter}"),
        time,
    ) {
        Some(Value::Number(n)) => n,
        _ => usual,
    };
    let (black, white) = (number("0004", 0.0), number("0005", 1.0));
    let (low, high) = (number("0007", 0.0), number("0008", 1.0));
    ((x - black) / (white - black)).clamp(0.0, 1.0) * (high - low) + low
}

#[rstest]
#[case::darker("Gain = Input { Value = 0.5 }", 0.4)]
#[case::brighter("Gain = Input { Value = 1.1 }", 0.88)]
#[case::raised("Brightness = Input { Value = 0.1 }", 0.9)]
#[case::lowered("Brightness = Input { Value = -0.3 }", 0.5)]
#[case::both(
    "Gain = Input { Value = 0.5 }, Brightness = Input { Value = 0.25 }",
    0.65
)]
#[case::none_left("Gain = Input { Value = 0 }", 0.0)]
fn a_gain_multiplies_and_a_brightness_adds(#[case] inputs: &str, #[case] expected: f64) {
    let made = corrected("BrightnessContrast", inputs);
    assert!((made_of(&made, 0.8, 0.0) - expected).abs() < 1e-9);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_keyed_gain_keeps_its_keys() {
    let made = corrected(
        "ColorCorrector",
        "MasterRGBGain = Input { SourceOp = \"Fade\", Source = \"Value\" }, Menu = Input { Value = 1 }",
    );
    assert!((made_of(&made, 0.8, 0.5) - 0.6).abs() < 1e-9);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn what_it_does_besides_is_named() {
    let made = corrected(
        "BrightnessContrast",
        "Gamma = Input { Value = 2 }, Blue = Input { Value = 0 }",
    );
    assert_eq!(
        notes(&made),
        ["Fix: `Blue`", "Fix: `Gamma` of a `BrightnessContrast`"]
    );
}
