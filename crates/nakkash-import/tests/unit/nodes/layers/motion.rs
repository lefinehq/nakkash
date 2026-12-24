//! Unit tests for `src/nodes/layers/motion.rs`: which motions are blurred.

use pretty_assertions::assert_eq;

use super::*;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, stacks};

/// A spline from 0 to 1, and a blur of a whole frame in six moments.
const GROW: &str = "Grow = BezierSpline { KeyFrames = {
    [0] = { 0, Flags = { Linear = true } }, [10] = { 1 } } },";
const BLUR: &str = "MotionBlur = Input { Value = 1 }, Quality = Input { Value = 3 },
    ShutterAngle = Input { Value = 360 },";
const SIZED: &str = "Size = Input { SourceOp = \"Grow\", Source = \"Value\" },";

/// Every composition that is made, with its layers that are blurred.
fn blurred(made: &Lowered) -> Vec<(&str, MotionBlur, Vec<&str>)> {
    stacks(made)
        .into_iter()
        .map(|(name, stack)| {
            let layers = stack.layers.iter();
            let layers = layers.filter(|layer| layer.switches.motion_blur);
            let names = layers.map(|layer| layer.name.as_str()).collect();
            (name, stack.motion_blur, names)
        })
        .collect()
}

const SHUTTER: MotionBlur = MotionBlur {
    on: true,
    angle: 360.0,
    phase: -180.0,
    samples: 6,
};

#[test]
fn a_tool_that_moves_its_picture_blurs_it() {
    let made = lowered(&format!(
        "{GROW} A = Background {{ }},
         Zoom = Transform {{ Inputs = {{ {BLUR} {SIZED} Input = Input {{ SourceOp = \"A\" }} }} }},"
    ));
    assert_eq!(blurred(&made), [("Zoom", SHUTTER, vec!["A"])]);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn what_stands_still_has_no_blur() {
    let made = lowered(&format!(
        "A = Background {{ }}, Zoom = Transform {{ Inputs = {{ {BLUR}
             Size = Input {{ Value = 0.5 }}, Input = Input {{ SourceOp = \"A\" }} }} }},"
    ));
    assert_eq!(
        blurred(&made),
        [("Zoom", MotionBlur::default(), Vec::<&str>::new())]
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_blur_that_is_off_is_not_named() {
    let made = lowered(&format!(
        "{GROW} A = Background {{ }}, Zoom = Transform {{ Inputs = {{ {SIZED}
             MotionBlur = Input {{ Value = 0 }}, Quality = Input {{ Value = 3 }},
             Input = Input {{ SourceOp = \"A\" }} }} }},"
    ));
    assert_eq!(notes(&made), Vec::<String>::new());
    assert!(blurred(&made)[0].2.is_empty());
}

#[test]
fn a_motion_without_blur_stays_apart_from_one_with_it() {
    let zoom = |name: &str, blur: &str, input: &str| {
        format!(
            "{name} = Transform {{ Inputs = {{ {blur} {SIZED}
                 Input = Input {{ SourceOp = \"{input}\" }} }} }},"
        )
    };
    let made = lowered(&format!(
        "{GROW} A = Background {{ }}, {} {}",
        zoom("Inner", BLUR, "A"),
        zoom("Outer", "", "Inner")
    ));
    // The blurred one is a picture of its own, which the other moves.
    let expected = [
        ("Outer", SHUTTER, vec!["A"]),
        ("Outer", MotionBlur::default(), Vec::new()),
    ];
    assert_eq!(blurred(&made), expected);
    // Two with the same blur are one motion.
    let made = lowered(&format!(
        "{GROW} A = Background {{ }}, {} {}",
        zoom("Inner", BLUR, "A"),
        zoom("Outer", BLUR, "Inner")
    ));
    assert_eq!(blurred(&made), [("Outer", SHUTTER, vec!["A"])]);
}

#[test]
fn several_layers_are_blurred_as_the_picture_they_are() {
    let made = lowered(&format!(
        "{GROW} A = Background {{ }}, B = Background {{ }},
         Over = Merge {{ Inputs = {{ Background = Input {{ SourceOp = \"A\" }},
             Foreground = Input {{ SourceOp = \"B\" }} }} }},
         Zoom = Transform {{ Inputs = {{ {BLUR} {SIZED}
             Input = Input {{ SourceOp = \"Over\" }} }} }},"
    ));
    let expected = [
        ("Zoom", MotionBlur::default(), Vec::new()),
        ("Zoom", SHUTTER, vec!["Zoom"]),
    ];
    assert_eq!(blurred(&made), expected);
}

#[test]
fn a_mask_and_a_text_blur_what_moves_of_them() {
    let made = lowered(&format!(
        "{GROW} M = RectangleMask {{ Inputs = {{ {BLUR}
             Width = Input {{ SourceOp = \"Grow\", Source = \"Value\" }} }} }},
         A = Background {{ Inputs = {{
             EffectMask = Input {{ SourceOp = \"M\", Source = \"Mask\" }} }} }},"
    ));
    assert_eq!(blurred(&made), [("A", SHUTTER, vec!["A"])]);
    let made = lowered(&format!(
        "{GROW} T = TextPlus {{ Inputs = {{ {BLUR} StyledText = Input {{ Value = \"One\" }},
             CharacterSpacing = Input {{ SourceOp = \"Grow\", Source = \"Value\" }} }} }},"
    ));
    assert_eq!(blurred(&made), [("T", SHUTTER, vec!["T"])]);
}

#[test]
fn what_a_file_leaves_open_of_a_blur_is_named() {
    let made = lowered(&format!(
        "{GROW} A = Background {{ }}, Zoom = Transform {{ Inputs = {{ {SIZED}
             MotionBlur = Input {{ SourceOp = \"Grow\", Source = \"Value\" }},
             CenterBias = Input {{ Value = 0.5 }}, Input = Input {{ SourceOp = \"A\" }} }} }},"
    ));
    let half = MotionBlur {
        on: true,
        samples: 4,
        ..MotionBlur::default()
    };
    assert_eq!(blurred(&made), [("Zoom", half, vec!["A"])]);
    assert_eq!(
        notes(&made),
        [
            format!("composition: {ANGLE_GUESSED}"),
            "Zoom: motion blur that is switched on and off (on all along)".to_owned(),
            "Zoom: `CenterBias`".to_owned(),
        ]
    );
}
