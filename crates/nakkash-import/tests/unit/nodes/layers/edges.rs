//! Unit tests for `src/nodes/layers/edges.rs`: what is shown past the edges
//! of a picture that moves.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, top, value};

/// A colour moved by a transform with `inputs`.
fn moved(inputs: &str) -> Lowered {
    lowered(&format!(
        "Go = BezierSpline {{ KeyFrames = {{
             [0] = {{ 0, Flags = {{ Linear = true }} }}, [10] = {{ 1 }} }} }},
         Way = PolyPath {{ Inputs = {{
             Displacement = Input {{ SourceOp = \"Go\", Source = \"Value\" }},
             PolyLine = Input {{ Value = Polyline {{ Points = {{
                 {{ X = 0, Y = 0 }}, {{ X = -2, Y = 0 }} }} }} }} }} }},
         A = Background {{ }},
         Whip = Transform {{ Inputs = {{ {inputs}, Input = Input {{ SourceOp = \"A\" }} }} }},"
    ))
}

/// How far the first layer is tiled across and down, in percent, and whether
/// every other tile is mirrored.
fn tiled(made: &Lowered) -> Option<[f64; 3]> {
    let number = |name: &str| {
        let value = value(&top(made)[0], &format!("{TILE}-{name}"), 0.0)?;
        Some(value.numbers()?[0].round())
    };
    Some([number("0004")?, number("0005")?, number("0006")?])
}

const ALONG: &str = "Center = Input { SourceOp = \"Way\", Source = \"Position\" }";

#[rstest]
// Two widths to the left, the frame shows up to the picture's fifth half.
#[case::mirrored(ALONG, 3, Some([502.0, 100.0, 1.0]))]
#[case::repeated(ALONG, 1, Some([502.0, 100.0, 0.0]))]
#[case::empty(ALONG, 0, None)]
#[case::half_as_large("Size = Input { Value = 0.5 }", 1, Some([202.0, 202.0, 0.0]))]
// 200 by 100 px on its side: half as many across, twice as many down.
#[case::turned("Angle = Input { Value = 90 }", 1, Some([100.0, 202.0, 0.0]))]
#[case::larger_than_the_frame("Size = Input { Value = 2 }", 1, None)]
fn a_picture_goes_on_as_far_as_the_frame_shows(
    #[case] motion: &str,
    #[case] edges: u8,
    #[case] expected: Option<[f64; 3]>,
) {
    let made = moved(&format!("Edges = Input {{ Value = {edges} }}, {motion}"));
    assert_eq!(tiled(&made), expected);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[rstest]
#[case::drawn_out(
    "Edges = Input { Value = 2 }, Size = Input { Value = 0.5 }",
    "Whip: the pixels of its edges drawn out past them (the picture again, mirrored)"
)]
#[case::too_far(
    "Edges = Input { Value = 1 }, Size = Input { Value = 0.01 }",
    "Whip: filling past the edges further than 25 pictures (left empty)"
)]
fn what_is_left_empty_is_named(#[case] inputs: &str, #[case] expected: &str) {
    assert_eq!(notes(&moved(inputs)), [expected]);
}

#[test]
fn a_shape_goes_on_by_its_frame() {
    let made = lowered(
        "S = sEllipse { }, R = sRender { Inputs = { Input = Input { SourceOp = \"S\" } } },
         Whip = Transform { Inputs = { Edges = Input { Value = 1 },
             Size = Input { Value = 0.5 }, Input = Input { SourceOp = \"R\" } } },",
    );
    assert!(top(&made)[0].source.is_some());
    assert_eq!(tiled(&made), Some([202.0, 202.0, 0.0]));
}
