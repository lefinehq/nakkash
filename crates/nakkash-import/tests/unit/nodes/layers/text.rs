//! Unit tests for `src/nodes/layers/text.rs`: words, their looks and where
//! their lines stand.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, top, value};

/// A text with `inputs`, and `more` tools.
fn text(inputs: &str, more: &str) -> Lowered {
    lowered(&format!(
        "{more} T = TextPlus {{ Inputs = {{ {inputs} }} }},"
    ))
}

fn document(made: &Lowered, time: f64) -> TextDocument {
    match value(&top(made)[0], "ADBE Text Document", time) {
        Some(Kept::Text(document)) => *document,
        other => panic!("a text: {other:?}"),
    }
}

#[test]
fn a_text_stays_text() {
    let made = text(
        "StyledText = Input { Value = \"Hello\" }, Font = Input { Value = \"Open Sans\" },
         Style = Input { Value = \"Extra Bold\" }, Size = Input { Value = 0.1 },
         Red1 = Input { Value = 0.5 }, Center = Input { Value = { 0.25, 0.75 } }",
        "",
    );
    let made_of = document(&made, 0.0);
    assert_eq!(made_of.text, "Hello");
    let style = &made_of.characters[0].style;
    assert_eq!(
        (style.font.as_str(), style.size),
        ("OpenSans-ExtraBold", 16.0)
    );
    let fill = style.fill.expect("a colour");
    assert_eq!([fill.r, fill.g, fill.b], [0.5, 1.0, 1.0]);
    assert_eq!(
        made_of.paragraphs[0].style.justification,
        Justification::Center
    );
    let layer = &top(&made)[0];
    assert_eq!(
        value(layer, "ADBE Position", 0.0),
        Some(Kept::Vector3([50.0, 25.0, 0.0]))
    );
    // On the foot of its one line, less half of what its font says.
    assert_eq!(
        value(layer, "ADBE Anchor Point", 0.0),
        Some(Kept::Vector3([0.0, 0.0, 0.0]))
    );
    assert_eq!(made_of.frame, TextFrame::Hung { by: 0.5 });
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[rstest]
#[case::its_left(-1, 0, Justification::Left, 8.0, 0.5)]
// The foot of its last line, whatever the font.
#[case::its_right_bottom(1, 1, Justification::Right, 16.0, 0.0)]
#[case::its_top(0, -1, Justification::Center, 0.0, 1.0)]
fn a_text_hangs_from_the_side_it_says(
    #[case] across: i8,
    #[case] up: i8,
    #[case] justification: Justification,
    #[case] anchor: f64,
    #[case] by: f64,
) {
    let made = text(
        &format!(
            "StyledText = Input {{ Value = \"One\\nTwo\" }}, Size = Input {{ Value = 0.1 }},
             HorizontalLeftCenterRight = Input {{ Value = {across} }},
             VerticalTopCenterBottom = Input {{ Value = {up} }}"
        ),
        "",
    );
    assert_eq!(
        document(&made, 0.0).paragraphs[0].style.justification,
        justification
    );
    let Some(Kept::Vector3([_, y, _])) = value(&top(&made)[0], "ADBE Anchor Point", 0.0) else {
        panic!("an anchor");
    };
    assert!((y - anchor).abs() < 1e-9, "{y}");
    assert_eq!(document(&made, 0.0).frame, TextFrame::Hung { by });
}

#[test]
fn a_line_is_four_fifths_of_the_size_and_letters_spread_by_a_share_of_it() {
    let made = text(
        "StyledText = Input { Value = \"One\\nTwo\" }, Size = Input { Value = 0.1 },
         LineSpacing = Input { Value = 1.5 }, LineSpacingClone = Input { Value = 1.5 },
         CharacterSpacing = Input { Value = 1.2 }, CharacterSpacingClone = Input { Value = 1.2 },
         VerticalTopCenterBottom = Input { Value = 1 }",
        "",
    );
    let style = &document(&made, 0.0).characters[0].style;
    // In a picture 200 px wide a line is 0.8 * 0.1 * 200 px high, the next
    // stands 1.5 of them lower, and 0.2 * 0.1 * 200 px part two letters.
    assert_eq!((style.size, style.leading), (16.0, 24.0));
    assert!((style.tracking * style.size / 1000.0 - 4.0).abs() < 1e-9);
    assert_eq!(notes(&made), [""; 0]);
}

#[test]
fn a_keyed_size_scales_the_letters() {
    let made = text(
        "StyledText = Input { Value = \"Hello\" }, Size = Input { SourceOp = \"Grow\", Source = \"Value\" }",
        "Grow = BezierSpline { KeyFrames = { [0] = { 0.1, Flags = { Linear = true } }, [10] = { 0.2 } } },",
    );
    assert_eq!(document(&made, 0.0).characters[0].style.size, 16.0);
    let scale = value(&top(&made)[0], "ADBE Scale", 1.0).and_then(|scale| scale.numbers());
    assert_eq!(scale, Some(vec![2.0, 2.0, 1.0]));
}

#[test]
fn keyed_words_hold_until_the_next() {
    let made = text(
        "StyledText = Input { SourceOp = \"Words\", Source = \"Value\" }",
        "Words = BezierSpline { KeyFrames = {
             [0] = { 0, Value = StyledText { Value = \"One\" } },
             [10] = { 1, Value = StyledText { Value = \"Two\" } } } },",
    );
    assert_eq!(document(&made, 0.9).text, "One");
    assert_eq!(document(&made, 1.0).text, "Two");
}

#[test]
fn a_modifier_on_the_words_gives_the_words_alone() {
    let made = text(
        "StyledText = Input { SourceOp = \"Follow\", Source = \"StyledText\" }",
        "Follow = StyledTextFollower { Inputs = { Text = Input { Value = \"Hello\" } } },",
    );
    assert_eq!(document(&made, 0.0).text, "Hello");
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn what_of_a_text_is_not_drawn_is_named() {
    let made = text(
        "StyledText = Input { Value = \"Hello\" }, LayoutWidth = Input { Value = 1.2 }",
        "",
    );
    assert_eq!(notes(&made), ["T: `LayoutWidth` of a `TextPlus`"]);
}

#[test]
fn a_text_without_words_is_no_layer() {
    let made = text("Size = Input { Value = 0.1 }", "");
    assert_eq!(top(&made).len(), 0);
    assert_eq!(notes(&made), ["T: a text without words (left out)"]);
}

#[test]
fn an_expression_may_count() {
    let made = text(
        "StyledText = Input { Value = \"\", Expression = \"Text(floor(time/5) .. '%')\" }",
        "",
    );
    let at = |frame: f64| document(&made, frame / 10.0).text;
    assert_eq!(
        [at(0.0), at(4.0), at(5.0), at(19.0)],
        ["0%", "0%", "1%", "3%"]
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn an_expression_may_take_the_words_of_another_text() {
    let made = text(
        "StyledText = Input { Expression = \"Words.StyledText\" }",
        "Words = TextPlus { Inputs = { StyledText = Input { Value = \"Both\" } } },
         Hold = Saver { Inputs = { Input = Input { SourceOp = \"T\" } } },",
    );
    assert_eq!(document(&made, 0.0).text, "Both");
}

#[test]
fn a_text_that_changes_its_font_is_one_for_each() {
    let made = text(
        "StyledText = Input { Value = \"Hello\" }, Center = Input { Value = { 0.25, 0.5 } },
         Font = Input { SourceOp = \"Family\", Source = \"Value\" },
         Style = Input { SourceOp = \"Cut\", Source = \"Value\" }",
        "Family = BezierSpline { KeyFrames = {
             [0] = { 0, Value = Text { Value = \"Roboto\" } },
             [4] = { 1, Value = Text { Value = \"Open Sans\" } },
             [6] = { 2, Value = Text { Value = \"Open Sans\" } } } },
         Cut = BezierSpline { KeyFrames = {
             [0] = { 0, Value = Text { Value = \"Regular\" } },
             [4] = { 1, Value = Text { Value = \"Bold\" } } } },",
    );
    let set: Vec<(String, f64, f64)> = made
        .project
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            crate::model::ItemKind::Composition(stack) => Some(&stack.layers),
            _ => None,
        })
        .flatten()
        .filter(|layer| layer.kind == LayerKind::Text)
        .map(|layer| {
            let Some(Kept::Text(document)) = value(layer, "ADBE Text Document", 0.0) else {
                panic!("a text");
            };
            let font = document.characters[0].style.font.clone();
            (font, layer.in_point, layer.out_point)
        })
        .collect();
    let end = top(&made)[0].out_point;
    assert_eq!(
        set,
        [
            ("Roboto-Regular".to_owned(), 0.0, 0.4),
            ("OpenSans-Bold".to_owned(), 0.4, end)
        ]
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_layout_that_grows_scales_the_text() {
    let made = text(
        "StyledText = Input { Value = \"Hello\" }, Size = Input { Value = 0.1 },
         LayoutSize = Input { SourceOp = \"Grows\", Source = \"Value\" }",
        "Grows = BezierSpline { KeyFrames = { [0] = { 0.5, Flags = { Linear = true } },
             [10] = { 1, Flags = { Linear = true } } } },",
    );
    let scale = |frame: f64| {
        let scale = value(&top(&made)[0], "ADBE Scale", frame / 10.0).expect("a scale");
        scale.numbers().expect("numbers")[0]
    };
    let grown = scale(10.0) / scale(0.0);
    assert!((grown - 2.0).abs() < 1e-6, "{grown}");
}
