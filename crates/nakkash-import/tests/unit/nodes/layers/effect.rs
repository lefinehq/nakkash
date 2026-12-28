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

/// What the effects of the first layer make of `x`, the three channels of a
/// colour, at `time`: its levels and its tints, one after the other.
fn coloured(made: &Lowered, x: [f64; 3], time: f64) -> [f64; 3] {
    let mut x = x;
    for effect in effects(&top(made)[0]) {
        let number = |parameter: &str, usual: f64| {
            let name = format!("{}-{parameter}", effect.match_name);
            let mut found = effect.properties();
            let found = found.find(|property| property.match_name == name);
            match found.map(|property| property.value.value_at(time)) {
                Some(Value::Number(n)) => n,
                _ => usual,
            }
        };
        x = match effect.match_name.as_str() {
            LEVELS => {
                let (black, white) = (number("0004", 0.0), number("0005", 1.0));
                let (low, high) = (number("0007", 0.0), number("0008", 1.0));
                let gamma = number("0006", 1.0);
                x.map(|x| {
                    let x = ((x - black) / (white - black)).clamp(0.0, 1.0);
                    x.powf(1.0 / gamma) * (high - low) + low
                })
            }
            "ADBE Tint" => {
                let grey = 0.299 * x[0] + 0.587 * x[1] + 0.114 * x[2];
                let amount = number("0003", 100.0) / 100.0;
                x.map(|x| (x + (grey - x) * amount).clamp(0.0, 1.0))
            }
            other => panic!("{other}"),
        };
    }
    x
}

/// The effects of `layer`, the first first.
fn effects(layer: &Layer) -> Vec<&Group> {
    let of = |name: &'static str| move |child: &'_ Child| matches!(child, Child::Group(group) if group.match_name == name);
    let all = layer.properties.children.iter();
    all.filter(|child| of(groups::EFFECTS)(child))
        .flat_map(|child| match child {
            Child::Group(group) => group.children.as_slice(),
            Child::Property(_) => &[],
        })
        .filter_map(|child| match child {
            Child::Group(group) => Some(group),
            Child::Property(_) => None,
        })
        .collect()
}

/// What the effects of the first layer make of the grey `x` at `time`.
fn made_of(made: &Lowered, x: f64, time: f64) -> f64 {
    coloured(made, [x; 3], time)[0]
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
        "Gain = Input { Value = 2 }, Blue = Input { Value = 0 }",
    );
    assert_eq!(notes(&made), ["Fix: `Blue`"]);
}

#[rstest]
#[case::a_lift("Lift = Input { Value = 0.2 }", 0.36)]
#[case::a_gamma("Gamma = Input { Value = 2 }", 0.2_f64.sqrt())]
#[case::more_contrast("Contrast = Input { Value = 0.5 }", 0.05)]
#[case::less_contrast("Contrast = Input { Value = -0.5 }", 0.35)]
#[case::what_is_black("Low = Input { Value = 0.1 }", 0.1 / 0.9)]
#[case::what_is_white("High = Input { Value = 0.5 }", 0.4)]
// Twice 0.2, its lift, its root, and then about the middle and up.
#[case::one_after_the_other(
    "Gain = Input { Value = 2 }, Lift = Input { Value = 0.1 }, Gamma = Input { Value = 2 },
     Contrast = Input { Value = 0.5 }, Brightness = Input { Value = -0.1 }",
    (0.46_f64.sqrt() - 0.5) * 1.5 + 0.4
)]
fn the_tone_goes_through_its_numbers_in_their_order(#[case] inputs: &str, #[case] expected: f64) {
    let made = corrected("BrightnessContrast", inputs);
    let at = made_of(&made, 0.2, 0.0);
    assert!((at - expected).abs() < 1e-9, "{at}");
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[rstest]
#[case::none_is_grey(0.0, [0.299; 3])]
#[case::more_is_further_from_it(1.5, [1.0, 0.0, 0.0])]
#[case::less_is_nearer(0.5, [0.6495, 0.1495, 0.1495])]
fn a_saturation_is_how_far_from_its_grey(#[case] by: f64, #[case] expected: [f64; 3]) {
    let made = corrected(
        "BrightnessContrast",
        &format!("Saturation = Input {{ Value = {by} }}"),
    );
    let at = coloured(&made, [1.0, 0.0, 0.0], 0.0);
    let off = at.iter().zip(expected).map(|(at, to)| (at - to).abs());
    assert!(off.fold(0.0, f64::max) < 1e-9, "{at:?}");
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

#[test]
fn a_gain_of_the_alpha_too_makes_the_picture_see_through() {
    let made = corrected(
        "BrightnessContrast",
        "Alpha = Input { Value = 1 }, Gain = Input { Value = 0.25 }",
    );
    assert_eq!(
        value(&top(&made)[0], "ADBE Opacity", 0.0),
        Some(Value::Number(0.25))
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn limits_of_the_alpha_harden_it_and_leave_the_colours() {
    let made = corrected(
        "BrightnessContrast",
        "Alpha = Input { Value = 1 }, High = Input { Value = 0.01 }",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    let layers = top(&made);
    let [matte, picture] = layers else {
        panic!("a matte and a picture");
    };
    assert_eq!(picture.matte_layer, Some(matte.id));
    // The matte is measured, the picture only made opaque.
    let kinds = |layer| {
        effects(layer)
            .iter()
            .map(|e| e.match_name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(kinds(picture).len(), 1);
    assert_eq!(kinds(matte)[1], LEVELS);
}
