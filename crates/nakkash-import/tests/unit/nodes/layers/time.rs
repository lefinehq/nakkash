//! Unit tests for `src/nodes/layers/time.rs`: pictures shown at another
//! time.

use pretty_assertions::assert_eq;

use crate::model::Value;
use crate::nodes::layers::tests::{lowered, notes, stacks, top, value};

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
