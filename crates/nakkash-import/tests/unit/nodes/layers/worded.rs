//! Unit tests for `src/nodes/layers/worded.rs`: tools of shapes on a text.

use pretty_assertions::assert_eq;
use rstest::rstest;

use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, stacks, top, value};

/// The tool `kind`, which states `inputs`, on a text, in a picture.
fn on_a_text(kind: &str, inputs: &str) -> Lowered {
    lowered(&format!(
        "T = sText {{ Inputs = {{ StyledText = Input {{ Value = \"Hi\" }}, Font = Input {{ Value = \"Open Sans\" }} }} }},
         B = sRectangle {{ }},
         S = {kind} {{ Inputs = {{ {inputs} }} }},
         Draw = sRender {{ Inputs = {{ Input = Input {{ SourceOp = \"S\" }} }} }},"
    ))
}

#[rstest]
#[case::grown(
    "sExpand",
    "Input = Input { SourceOp = \"T\" }, Amount = Input { Value = 0.02 }"
)]
#[case::lined(
    "sOutline",
    "Input = Input { SourceOp = \"T\" }, Thickness = Input { Value = 0.002 }"
)]
#[case::cut(
    "sBoolean",
    "Input1 = Input { SourceOp = \"T\" }, Input2 = Input { SourceOp = \"B\" }"
)]
#[case::copied(
    "sDuplicate",
    "Input = Input { SourceOp = \"T\" }, Copies = Input { Value = 2 }"
)]
#[case::chosen(
    "Switch",
    "Source = Input { Value = 1 }, Input0 = Input { SourceOp = \"B\" }, Input1 = Input { SourceOp = \"T\" }"
)]
fn a_text_takes_what_a_shape_takes(#[case] kind: &str, #[case] inputs: &str) {
    let made = on_a_text(kind, inputs);
    assert_eq!(notes(&made), Vec::<String>::new());
    assert!(!top(&made).is_empty());
}

/// A text among shapes stands off the middle, by widths of the picture both
/// ways.
#[test]
fn a_text_among_shapes_is_placed_from_the_middle() {
    let at = |centre: &str| {
        let made = lowered(&format!(
            "T = sText {{ Inputs = {{ StyledText = Input {{ Value = \"Hi\" }}, {centre} }} }},
             Draw = sRender {{ Inputs = {{ Input = Input {{ SourceOp = \"T\" }} }} }},"
        ));
        assert_eq!(notes(&made), Vec::<String>::new());
        let place = value(&top(&made)[0], "ADBE Position", 0.0).expect("a place");
        place.numbers().expect("numbers")[..2].to_vec()
    };
    let (middle, moved) = (at(""), at("Center = Input { Value = { 0.1, 0.05 } }"));
    assert_eq!(moved, [middle[0] + 20.0, middle[1] - 10.0]);
}

#[test]
fn what_is_cut_out_of_a_text_is_as_sharp_when_it_is_enlarged() {
    let made = on_a_text(
        "sTransform",
        "Input = Input { SourceOp = \"C\" }, XSize = Input { Value = 5 } } },
         C = sBoolean { Inputs = {
             Input1 = Input { SourceOp = \"T\" }, Input2 = Input { SourceOp = \"B\" }",
    );
    let shown = stacks(&made)
        .into_iter()
        .flat_map(|(_, stack)| &stack.layers)
        .filter(|layer| layer.source.is_some() && layer.kind == crate::model::LayerKind::Av)
        .map(|layer| layer.switches.continuous)
        .collect::<Vec<_>>();
    // All but the one that shows the picture of them, which is its own size.
    assert!(
        shown.iter().filter(|sharp| **sharp).count() > 1,
        "{shown:?}"
    );
}
