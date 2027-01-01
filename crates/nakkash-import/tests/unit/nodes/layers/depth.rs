//! Unit tests for `src/nodes/layers/depth.rs`: how a text stands in space.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::nodes::layers::tests::{lowered, notes, stacks};

/// The matrix of `angles` about X, Y and Z: with `file`, about X first.
fn matrix(angles: [f64; 3], file: bool) -> [[f64; 3]; 3] {
    let [(sx, cx), (sy, cy), (sz, cz)] = angles.map(|angle| angle.to_radians().sin_cos());
    let x = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
    let y = [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]];
    let z = [[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]];
    let times = |a: [[f64; 3]; 3], b: [[f64; 3]; 3]| {
        [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum::<f64>()))
    };
    match file {
        true => times(z, times(y, x)),
        false => times(x, times(y, z)),
    }
}

#[rstest]
#[case([0.0, 0.0, 0.0])]
#[case([40.0, 0.0, 13.0])]
#[case([-13.0, 31.3, -13.0])]
#[case([100.0, -60.0, 170.0])]
fn a_layer_is_turned_as_the_file_turns_a_text(#[case] angles: [f64; 3]) {
    let (file, layer) = (matrix(angles, true), matrix(stood(angles), false));
    let near = file.iter().flatten().zip(layer.iter().flatten());
    let furthest = near.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert_eq!(furthest < 1e-12, true, "{file:?} and {layer:?}");
}

#[test]
fn a_plane_turns_about_its_pivot_before_an_eye() {
    let made = lowered(
        "A = Background { },
         T = DVE { Inputs = { Input = Input { SourceOp = \"A\" }, XRotation = Input { Value = 30 },
             ZRotation = Input { Value = 10 }, XPivot = Input { Value = 0.25 },
             ZPivot = Input { Value = -0.1 }, Perspective = Input { Value = 2 },
             ZMove = Input { Value = 1.5 } } },
         Out = Saver { Inputs = { Input = Input { SourceOp = \"T\" } } },",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    let all = stacks(&made);
    let (_, stack) = all
        .iter()
        .find(|(_, stack)| stack.layers.iter().any(|l| l.kind == LayerKind::Camera))
        .expect("a camera");
    let at = |layer: usize, name: &str| {
        crate::nodes::layers::tests::value(&stack.layers[layer], name, 0.0)
    };
    // Three quarters across its picture, and a tenth of its 200 px of width
    // behind it, in shares of its 100 px of height.
    assert_eq!(
        at(0, "ADBE Anchor Point"),
        Some(Kept::Vector3([0.75, 0.5, 0.2]))
    );
    assert_eq!(at(0, "ADBE Rotate X"), Some(Kept::Number(30.0)));
    assert_eq!(at(0, "ADBE Rotate Z"), Some(Kept::Number(-10.0)));
    assert_eq!(at(1, "ADBE Camera Zoom"), Some(Kept::Number(400.0)));
    assert_eq!(at(1, "ADBE Position_2"), Some(Kept::Number(-600.0)));
    // In the scene it is px again.
    let depths = crate::nodes::layers::tests::anchor_depths(&made);
    assert_eq!(depths, [20.0]);
}
