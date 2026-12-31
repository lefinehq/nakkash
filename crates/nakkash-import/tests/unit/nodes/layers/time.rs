//! Unit tests for `src/nodes/layers/time.rs`: pictures shown at another
//! time.

use pretty_assertions::assert_eq;
use rstest::rstest;

use crate::model::Value;
use crate::nodes::layers::tests::{composition_of, lowered, notes, stacks, top, value};
use crate::nodes::layers::{Allowance, lower};

/// The frames a second of the compositions of these tests.
const RATE: f64 = 10.0;

#[test]
fn a_stretched_picture_shows_the_frame_its_source_time_says() {
    let made = lowered(
        "A = Background { },
         Slow = TimeStretcher { Inputs = { Input = Input { SourceOp = \"A\" },
             SourceTime = Input { SourceOp = \"Keys\", Source = \"Value\" } } },
         Keys = BezierSpline { KeyFrames = { [0] = { 0, Flags = { Linear = true } }, [10] = { 5 } } },",
    );
    // The colour is one layer of a composition, which plays at half speed.
    assert_eq!(stacks(&made).len(), 2);
    let at = value(&top(&made)[0], "ADBE Time Remapping", 1.0);
    assert_eq!(at, Some(Value::Number(0.5)));
}

#[test]
fn a_stretch_that_states_no_time_is_named() {
    let made = lowered(
        "A = Background { },
         Slow = TimeStretcher { Inputs = { Input = Input { SourceOp = \"A\" } } },",
    );
    assert_eq!(
        notes(&made),
        ["Slow: `TimeStretcher` (its input goes through as it is)"]
    );
}

/// The seconds of its source a picture shows at `frame`, in frames, of a
/// composition of `frames` frames, whose keys are stretched by `inputs`.
fn stretched_at(frames: u32, inputs: &str, frame: f64) -> Option<f64> {
    let tools = format!(
        "A = Background {{ }},
         Out = KeyStretcher {{ Inputs = {{ {inputs} Keyframes = Input {{ SourceOp = \"A\" }} }} }},"
    );
    let made = lower(&composition_of(frames, &tools), &mut Allowance::default());
    match value(&top(&made)[0], "ADBE Time Remapping", frame / RATE) {
        Some(Value::Number(seconds)) => Some((seconds * RATE * 100.0).round() / 100.0),
        _ => None,
    }
}

/// What the tool below states, which the original was measured with.
const STATED: &str = "SourceEnd = Input { Value = 119 }, StretchStart = Input { Value = 30 }, \
                      StretchEnd = Input { Value = 90 },";

#[rstest]
// Before and after the stretch each frame is one of the source's.
#[case(240, STATED, &[(0.0, 0.0), (30.0, 30.0), (211.0, 90.0), (239.0, 118.0)])]
#[case(60, STATED, &[(30.0, 30.0), (31.0, 90.0), (59.0, 118.0)])]
// What it goes by where it states nothing.
#[case(60, "", &[(24.0, 24.0), (29.0, 54.0), (36.0, 96.0)])]
#[case(160, "SourceStart = Input { Value = 10 }, SourceEnd = Input { Value = 119 },
             StretchStart = Input { Value = 30 }, StretchEnd = Input { Value = 90 },",
       &[(0.0, 10.0), (20.0, 30.0), (131.0, 90.0), (159.0, 118.0)])]
fn stretched_keys_fill_the_length(
    #[case] frames: u32,
    #[case] inputs: &str,
    #[case] shows: &[(f64, f64)],
) {
    for (frame, source) in shows {
        assert_eq!(
            stretched_at(frames, inputs, *frame),
            Some(*source),
            "{frame}"
        );
    }
}

#[test]
fn keys_without_room_to_stretch_play_as_they_are() {
    assert_eq!(stretched_at(45, STATED, 44.0), None);
}
