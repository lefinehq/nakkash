//! Unit tests for `src/nodes/layers/crop.rs`: windows on a picture.

use pretty_assertions::assert_eq;
use rstest::rstest;

use crate::layered::groups;
use crate::model::{Child, Layer, Value};
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, stacks, top, value};

/// A colour of 200x100 px, `A`, and `T`, a tool of `kind` that takes it.
fn windowed(kind: &str, inputs: &str) -> Lowered {
    lowered(&format!(
        "A = Background {{ }},
         T = {kind} {{ Inputs = {{ Input = Input {{ SourceOp = \"A\" }}, {inputs} }} }},
         Slide = BezierSpline {{ KeyFrames = {{ [0] = {{ 0, Flags = {{ Linear = true }} }}, [10] = {{ 100 }} }} }},"
    ))
}

fn numbers(layer: &Layer, match_name: &str, time: f64) -> Vec<f64> {
    value(layer, match_name, time)
        .unwrap_or_else(|| panic!("no {match_name}"))
        .numbers()
        .expect("numbers")
}

/// The size of the composition `name`.
fn size(made: &Lowered, name: &str) -> [u16; 2] {
    let all = stacks(made);
    let (_, stack) = all.iter().find(|(n, _)| *n == name).expect("a composition");
    [stack.width, stack.height]
}

#[test]
fn a_crop_counts_from_the_bottom_left() {
    let made = windowed(
        "Crop",
        "XSize = Input { Value = 50 }, YSize = Input { Value = 40 },
         XOffset = Input { Value = 20 }, YOffset = Input { Value = 10 },
         KeepCentered = Input { Value = 1 }, ResetSize = Input { },",
    );
    let all = stacks(&made);
    // The window is a composition, and what shows it is one as large.
    assert_eq!(size(&made, "T"), [50, 40]);
    // The middle of the picture, 100, 50 from its bottom left, is 80, 40
    // from the window's: 0 from its top.
    let layer = &all[0].1.layers[0];
    assert_eq!(numbers(layer, "ADBE Position", 0.0), [80.0, 0.0, 0.0]);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_crop_may_reach_past_its_picture_and_move() {
    let made = windowed(
        "Crop",
        "XSize = Input { Value = 400 }, YSize = Input { Value = 200 },
         XOffset = Input { SourceOp = \"Slide\", Source = \"Value\" },
         YOffset = Input { Value = -50 },",
    );
    let layer = &stacks(&made)[0].1.layers[0];
    // From 100 of 400 to 0, over ten frames.
    let x = |time| numbers(layer, "ADBE Position_0", time)[0];
    assert_eq!([x(0.0), x(0.5), x(1.0)], [100.0, 50.0, 0.0]);
    assert_eq!(numbers(layer, "ADBE Position_1", 0.0), [100.0]);
}

#[test]
fn a_crop_moves_all_layers_of_its_picture() {
    let made = lowered(
        "A = Background { }, B = Background { },
         Both = Merge { Inputs = { Background = Input { SourceOp = \"A\" },
             Foreground = Input { SourceOp = \"B\" }, Size = Input { Value = 0.5 } } },
         T = Crop { Inputs = { Input = Input { SourceOp = \"Both\" }, XSize = Input { Value = 100 },
             YSize = Input { Value = 100 }, XOffset = Input { Value = 100 } } },",
    );
    let layers = &stacks(&made)[0].1.layers;
    let [above, below, null] = layers.as_slice() else {
        panic!("two layers and a null");
    };
    assert!(null.switches.null);
    assert_eq!([above.parent, below.parent], [Some(null.id); 2]);
    // What was in the middle of its frame stays there, not in the window's.
    assert_eq!(numbers(below, "ADBE Position", 0.0), [100.0, 50.0, 0.0]);
    // The middle of a frame of 200x100 lies on the left side of the window.
    assert_eq!(numbers(null, "ADBE Anchor Point", 0.0), [100.0, 50.0, 0.0]);
    assert_eq!(numbers(null, "ADBE Position", 0.0), [0.0, 50.0, 0.0]);
    assert_eq!(size(&made, "T"), [100, 100]);
}

#[test]
fn a_crop_that_cuts_nothing_is_its_picture() {
    let made = windowed(
        "Crop",
        "XSize = Input { Value = 200 }, YSize = Input { Value = 100 }",
    );
    assert_eq!(stacks(&made).len(), 1);
    assert_eq!(top(&made)[0].name, "A");
}

#[test]
fn a_crop_without_a_size_is_named() {
    let made = windowed("Crop", "XSize = Input { Value = 50 }");
    assert_eq!(size(&made, "T"), [50, 100]);
    assert_eq!(
        notes(&made),
        ["T: a size of a window the file does not state (its input's)"]
    );
}

#[test]
fn a_tool_without_a_picture_has_nothing_more_to_name() {
    let made = lowered(
        "R = Renderer3D { },
         T = Crop { Inputs = { Input = Input { SourceOp = \"R\" }, XSize = Input { Value = 50 },
             ClippingMode = Input { Value = FuID { \"None\" } } } },",
    );
    assert_eq!(notes(&made), ["R: `Renderer3D` (drawn as nothing)"]);
}

/// The corners of the first mask of `layer` at `time`.
fn corners(layer: &Layer, time: f64) -> Vec<[f64; 2]> {
    let masks = layer.properties.children.iter().find_map(|c| match c {
        Child::Group(group) if group.match_name == groups::MASKS => Some(group),
        _ => None,
    });
    let Some(Child::Group(atom)) = masks.expect("masks").children.first() else {
        panic!("a mask");
    };
    let shape = atom.properties().next().expect("an outline");
    match shape.value.value_at(time) {
        Value::Path(path) => path.vertices.iter().map(|v| v.point).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_domain_that_is_set_keeps_what_is_in_it() {
    let made = windowed(
        "SetDomain",
        "Mode = Input { Value = FuID { \"Set\" } }, Left = Input { Value = 0.25 },
         Top = Input { Value = 0.75 },",
    );
    // In fractions of the picture with y down.
    assert_eq!(
        corners(&top(&made)[0], 0.0),
        [[0.25, 0.25], [1.0, 0.25], [1.0, 1.0], [0.25, 1.0]]
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[rstest]
#[case::nothing_stated("", 1, &[])]
#[case::past_the_picture("Mode = Input { Value = FuID { \"Set\" } }, Left = Input { Value = -0.1 }", 1, &[])]
#[case::empty("Mode = Input { Value = FuID { \"Set\" } }, Right = Input { Value = 0 }, Top = Input { Value = 0 }", 0, &[])]
#[case::adjusted("Left = Input { Value = 0.1 }", 1, &["T: `SetDomain` (its input goes through as it is)"])]
fn a_domain_of_another_kind(#[case] inputs: &str, #[case] layers: usize, #[case] named: &[&str]) {
    let made = windowed("SetDomain", inputs);
    assert_eq!(top(&made).len(), layers);
    assert_eq!(notes(&made), named);
}

#[test]
fn an_empty_foreground_covers_nothing() {
    let made = lowered(
        "A = Background { }, B = Background { },
         None = SetDomain { Inputs = { Input = Input { SourceOp = \"B\" },
             Mode = Input { Value = FuID { \"Set\" } }, Right = Input { Value = 0 } } },
         Over = Merge { Inputs = { Background = Input { SourceOp = \"A\" },
             Foreground = Input { SourceOp = \"None\" }, Blend = Input { Value = 0.5 } } },",
    );
    let names: Vec<&str> = top(&made).iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["A"]);
}
