//! Unit tests for `src/nodes/layers/effect.rs`: colours times a gain plus a
//! brightness, as levels, and blurs.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::model::Value;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, stacks, top, value};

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

/// How far each blur of the first layer spreads and along what, at `time`.
fn blurs(made: &Lowered, time: f64) -> Vec<(f64, f64)> {
    let effects = top(made)[0]
        .properties
        .children
        .iter()
        .filter_map(|child| match child {
            Child::Group(group) if group.match_name == groups::EFFECTS => Some(&group.children),
            _ => None,
        });
    let number = |effect: &Group, parameter: &str| {
        let property = effect
            .properties()
            .find(|property| property.match_name == format!("{BLUR}-{parameter}"));
        match property.map(|property| property.value.value_at(time)) {
            Some(Value::Number(n)) => n,
            other => panic!("a number: {other:?}"),
        }
    };
    effects
        .flatten()
        .map(|effect| match effect {
            Child::Group(effect) => (
                // Its standard deviation, in thousandths of the 200 px.
                (number(effect, "0001") * DEVIATION / 200.0 * 1e6).round() / 1e3,
                number(effect, "0002"),
            ),
            Child::Property(_) => panic!("an effect"),
        })
        .collect()
}

fn blurred(inputs: &str) -> Lowered {
    lowered(&format!(
        "A = Background {{ }},
         Soft = Blur {{ Inputs = {{ Input = Input {{ SourceOp = \"A\" }}, {inputs} }} }},
         Grow = BezierSpline {{ KeyFrames = {{ [0] = {{ 0, Flags = {{ Linear = true }} }}, [10] = {{ 72 }} }} }},"
    ))
}

#[rstest]
#[case::both_ways("XBlurSize = Input { Value = 72 }", &[(43.5, 1.0)])]
#[case::locked(
    "XBlurSize = Input { Value = 72 }, YBlurSize = Input { Value = 9 }",
    &[(43.5, 1.0)]
)]
#[case::each_its_own(
    "LockXY = Input { Value = 0 }, XBlurSize = Input { Value = 72 }, YBlurSize = Input { Value = 36 }",
    &[(43.5, 2.0), (21.75, 3.0)]
)]
#[case::rows_alone(
    "LockXY = Input { Value = 0 }, XBlurSize = Input { Value = 72 }",
    &[(43.5, 2.0)]
)]
#[case::none("XBlurSize = Input { Value = 0 }", &[])]
#[case::below_none("XBlurSize = Input { Value = -1 }", &[])]
#[case::growing("XBlurSize = Input { SourceOp = \"Grow\" }", &[(21.75, 1.0)])]
fn a_blur_of_720_is_as_wide_as_the_picture(#[case] inputs: &str, #[case] expected: &[(f64, f64)]) {
    let made = blurred(inputs);
    assert_eq!(blurs(&made, 0.5), expected);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_filter_that_is_no_gaussian_and_a_channel_left_out_are_named() {
    let made = blurred(
        "XBlurSize = Input { Value = 1 }, Filter = Input { Value = FuID { \"Box\" } },
         Red = Input { Value = 0 }",
    );
    assert_eq!(
        notes(&made),
        ["Soft: the filter `Box` (as a Gaussian)", "Soft: `Red`"]
    );
}

#[test]
fn what_has_moved_is_blurred_where_it_stands() {
    let made = lowered(
        "A = Background { },
         Turn = Transform { Inputs = { Input = Input { SourceOp = \"A\" }, Angle = Input { Value = 30 } } },
         Soft = Blur { Inputs = { Input = Input { SourceOp = \"Turn\" }, XBlurSize = Input { Value = 72 } } },",
    );
    // The turn is inside, the blur on what it gives.
    assert_eq!(blurs(&made, 0.0), [(43.5, 1.0)]);
    assert_eq!(value(&top(&made)[0], "ADBE Rotate Z", 0.0), None);
    assert_eq!(stacks(&made).len(), 2);
}

#[test]
fn a_mask_cuts_the_blur_not_what_is_blurred() {
    let made = lowered(
        "A = Background { },
         M = RectangleMask { },
         Soft = Blur { Inputs = { Input = Input { SourceOp = \"A\" }, XBlurSize = Input { Value = 72 } } },
         Over = Merge { Inputs = { Background = Input { SourceOp = \"A\" },
             Foreground = Input { SourceOp = \"Soft\" }, EffectMask = Input { SourceOp = \"M\" } } },",
    );
    assert_eq!(blurs(&made, 0.0), []);
    assert_eq!(notes(&made), Vec::<String>::new());
}

fn grained(inputs: &str) -> Lowered {
    lowered(&format!(
        "A = Background {{ }},
         Dust = FilmGrain {{ Inputs = {{ Input = Input {{ SourceOp = \"A\" }}, {inputs} }} }},
         Grow = BezierSpline {{ KeyFrames = {{ [0] = {{ 0, Flags = {{ Linear = true }} }}, [10] = {{ 0.1 }} }} }},"
    ))
}

/// The grain on the first layer at `time`: its strength, how coloured it is,
/// and how often it changes.
fn grain(made: &Lowered, time: f64) -> Option<[f64; 3]> {
    let effect = top(made)[0]
        .properties
        .children
        .iter()
        .find_map(|child| match child {
            Child::Group(group) if group.match_name == groups::EFFECTS => {
                group.children.iter().find_map(|effect| match effect {
                    Child::Group(effect) if effect.match_name == GRAIN => Some(effect),
                    _ => None,
                })
            }
            _ => None,
        })?;
    Some(["Strength", "Colour", "Rate"].map(|name| {
        let property = effect
            .properties()
            .find(|property| property.match_name == format!("{GRAIN}-{name}"));
        match property.map(|property| property.value.value_at(time)) {
            Some(Value::Number(n)) => n,
            other => panic!("a number: {other:?}"),
        }
    }))
}

#[rstest]
#[case::of_one_colour(
    "MasterStrength = Input { Value = 0.0045 }, Monochrome = Input { Value = 1 }, LogProcessing = Input { Value = 0 }",
    [0.0045, 0.0]
)]
#[case::of_each_colour(
    "MasterStrength = Input { Value = 0.02 }, LogProcessing = Input { Value = 0 }",
    [0.02, 1.0]
)]
#[case::growing(
    "MasterStrength = Input { SourceOp = \"Grow\" }, LogProcessing = Input { Value = 0 }",
    [0.05, 1.0]
)]
fn a_film_grain_is_a_grain_and_what_is_assumed_is_told(
    #[case] inputs: &str,
    #[case] expected: [f64; 2],
) {
    let [strength, colour] = expected;
    let made = grained(inputs);
    let [amount, chroma, rate] = grain(&made, 0.5).expect("a grain");
    assert!((amount - strength).abs() < 1e-9, "{amount}");
    assert_eq!(chroma, colour);
    assert_eq!(rate, 10.0);
    assert_eq!(notes(&made), [format!("Dust: {GRAIN_GUESSED}")]);
}

#[test]
fn a_grain_of_no_strength_draws_none() {
    let made = grained("MasterStrength = Input { Value = 0 }, LogProcessing = Input { Value = 0 }");
    assert_eq!(grain(&made, 0.0), None);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_grain_whose_strength_the_file_does_not_state_is_left_out() {
    let made = grained("Monochrome = Input { Value = 1 }");
    assert_eq!(grain(&made, 0.0), None);
    assert_eq!(
        notes(&made),
        ["Dust: `FilmGrain` (its input goes through as it is)"]
    );
}

#[test]
fn what_else_shapes_a_grain_is_named() {
    let made = grained(
        "MasterStrength = Input { Value = 0.1 }, LogProcessing = Input { Value = 1 },
         Complexity = Input { Value = 3 }",
    );
    let notes = notes(&made);
    assert!(
        notes.contains(&"Dust: `LogProcessing`".to_owned()),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|note| note.starts_with("Dust: `Complexity`")),
        "{notes:?}"
    );
}
