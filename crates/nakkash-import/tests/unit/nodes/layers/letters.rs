//! Unit tests for `src/nodes/layers/letters.rs`: what of a text's letters
//! moves.

use pretty_assertions::assert_eq;

use super::*;
use crate::model::{Layer, LayerKind};
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, stacks, top, value};

/// A text that hangs from its bottom, with `inputs`, and splines that go
/// straight from the first of two values to the second over ten frames.
fn text(inputs: &str, splines: &[(&str, f64, f64)]) -> Lowered {
    let splines: String = splines
        .iter()
        .map(|(name, from, to)| {
            format!(
                "{name} = BezierSpline {{ KeyFrames = {{
                     [0] = {{ {from}, Flags = {{ Linear = true }} }}, [10] = {{ {to} }} }} }},"
            )
        })
        .collect();
    lowered(&format!(
        "{splines} T = TextPlus {{ Inputs = {{ StyledText = Input {{ Value = \"Hello\" }},
             VerticalTopCenterBottom = Input {{ Value = 1 }}, {inputs} }} }},"
    ))
}

/// An input `name` wired to the spline `to`.
fn keyed(name: &str, to: &str) -> String {
    format!("{name} = Input {{ SourceOp = \"{to}\", Source = \"Value\" }},")
}

fn numbers(layer: &Layer, match_name: &str, time: f64) -> Vec<f64> {
    let value = value(layer, match_name, time).expect("a value");
    let numbers = value.numbers().expect("numbers");
    // Past what a double keeps of a cosine.
    numbers
        .iter()
        .map(|n| (n * 1e6).round() / 1e6 + 0.0)
        .collect()
}

#[test]
fn letters_that_move_apart_do_so_by_an_animator() {
    let made = text(
        &format!(
            "Size = Input {{ Value = 0.1 }}, {}",
            keyed("CharacterSpacing", "Apart")
        ),
        &[("Apart", 0.5, 1.0)],
    );
    let layer = &top(&made)[0];
    // Half of 0.1 of a picture 200 px wide closer, then as usual.
    let at = |time: f64| numbers(layer, "ADBE Text Tracking Amount", time);
    assert_eq!([at(0.0), at(0.5), at(1.0)], [[-10.0], [-5.0], [0.0]]);
    let Some(Kept::Text(document)) = value(layer, "ADBE Text Document", 0.0) else {
        panic!("a text");
    };
    assert_eq!(document.characters[0].style.tracking, 0.0);
    assert_eq!(notes(&made), [""; 0]);
}

#[test]
fn a_colour_that_moves_starts_as_its_first() {
    let made = text(
        &format!("{} Blue1 = Input {{ Value = 0.5 }}", keyed("Red1", "Fade")),
        &[("Fade", 0.0, 1.0)],
    );
    let layer = &top(&made)[0];
    let at = |time: f64| match value(layer, "ADBE Text Fill Color", time) {
        Some(Kept::Color(color)) => [color.r, color.g, color.b],
        other => panic!("a colour: {other:?}"),
    };
    assert_eq!([at(0.0), at(1.0)], [[0.0, 1.0, 0.5], [1.0, 1.0, 0.5]]);
    let Some(Kept::Text(document)) = value(layer, "ADBE Text Document", 0.0) else {
        panic!("a text");
    };
    let fill = document.characters[0].style.fill.expect("a colour");
    assert_eq!([fill.r, fill.g, fill.b], [0.0, 1.0, 0.5]);
    assert_eq!(notes(&made), [""; 0]);
}

#[test]
fn letters_that_are_not_drawn_have_no_colour_that_moves() {
    let made = text(
        &format!("{} Enabled1 = Input {{ Value = 0 }}", keyed("Red1", "Fade")),
        &[("Fade", 0.0, 1.0)],
    );
    assert_eq!(top(&made).len(), 0);
    assert_eq!(notes(&made), [""; 0]);
}

#[test]
fn what_is_not_written_is_hidden() {
    let made = text(
        &format!("{} Start = Input {{ Value = 0.25 }}", keyed("End", "Write")),
        &[("Write", 0.0, 1.0)],
    );
    let layer = &top(&made)[0];
    // From the first letter to the start, and from the end to the last.
    assert_eq!(numbers(layer, "ADBE Text Percent End", 0.0), [25.0]);
    let from = |time: f64| numbers(layer, "ADBE Text Percent Start", time);
    assert_eq!([from(0.0), from(0.5), from(1.0)], [[0.0], [50.0], [100.0]]);
    assert_eq!(numbers(layer, "ADBE Text Opacity", 0.0), [0.0]);
    // A letter comes as soon as any of it is written: the range goes by
    // their middles, and starts half a letter later.
    assert_eq!(numbers(layer, "ADBE Text Selector Smoothness", 0.0), [0.0]);
    let later = numbers(layer, "ADBE Text Percent Offset", 0.0)[0] / 100.0;
    let letters = 0.5 / later;
    assert!((letters - letters.round()).abs() < 1e-3, "{letters}");
    assert_eq!(notes(&made), [""; 0]);
}

#[test]
fn a_text_turns_against_the_clock_about_its_centre() {
    let made = text("AngleZ = Input { Value = 90 }", &[]);
    assert_eq!(numbers(&top(&made)[0], "ADBE Rotate Z", 0.0), [-90.0]);
    assert_eq!(notes(&made), [""; 0]);
}

/// The layers of the composition in which `T` stands in space.
fn in_space(made: &Lowered) -> Vec<Layer> {
    let all = stacks(made);
    let deep = all.iter().find(|(_, stack)| {
        let mut layers = stack.layers.iter();
        layers.any(|layer| layer.kind == LayerKind::Camera)
    });
    deep.expect("a camera").1.layers.clone()
}

#[test]
fn a_text_that_tips_over_stands_in_space() {
    let made = text(&keyed("AngleX", "Tip"), &[("Tip", 0.0, 60.0)]);
    let layers = in_space(&made);
    assert!(layers[0].switches.three_d);
    let at = |time: f64| numbers(&layers[0], "ADBE Rotate X", time);
    assert_eq!([at(0.0), at(1.0)], [[0.0], [-60.0]]);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn letters_turn_each_about_itself() {
    let made = text(&keyed("CharacterAngleY", "Turn"), &[("Turn", -90.0, 0.0)]);
    let layers = in_space(&made);
    let at = |time: f64| numbers(&layers[0], "ADBE Text Rotation Y", time);
    assert_eq!([at(0.0), at(1.0)], [[-90.0], [0.0]]);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn the_eye_comes_nearer_as_a_text_does() {
    let made = text(
        &format!(
            "Perspective = Input {{ Value = 2 }}, {}",
            keyed("CenterZ", "Near")
        ),
        &[("Near", -0.25, 0.0)],
    );
    let layers = in_space(&made);
    // Half of a picture 200 px wide away, and half of that at the start.
    let depth = |time: f64| {
        let Some(Child::Group(at)) = layers[1].properties.children.first() else {
            panic!("a transform");
        };
        let depth = at.properties().find(|p| p.match_name == "ADBE Position_2");
        depth.expect("a depth").value.value_at(time)
    };
    assert_eq!(
        [depth(0.0), depth(1.0)],
        [Kept::Number(-50.0), Kept::Number(-100.0)]
    );
}

/// A text whose words come through a follower with `inputs`.
fn followed(inputs: &str, own: &str) -> Lowered {
    lowered(&format!(
        "Up = BezierSpline {{ KeyFrames = {{ [0] = {{ 0, Flags = {{ Linear = true }} }}, [10] = {{ 1 }} }} }},
         F = StyledTextFollower {{ Inputs = {{ Text = Input {{ Value = \"Hello\" }}, {inputs} }} }},
         T = TextPlus {{ Inputs = {{ StyledText = Input {{ SourceOp = \"F\", Source = \"StyledText\" }},
             VerticalTopCenterBottom = Input {{ Value = 1 }}, Size = Input {{ Value = 1 }}, {own} }} }},"
    ))
}

#[test]
fn letters_take_turns_at_what_a_follower_does() {
    let inputs = format!(
        "Delay = Input {{ Value = 2 }}, Order = Input {{ Value = 1 }}, {}",
        keyed("Opacity1", "Up")
    );
    // What the follower states takes the place of what the text does.
    let made = followed(&inputs, "Opacity1 = Input { Value = 0.5 }");
    assert_eq!(notes(&made), Vec::<String>::new());
    let layer = &top(&made)[0];
    assert_eq!(numbers(layer, "ADBE Text Opacity", 0.5), [50.0]);
    assert_eq!(numbers(layer, own_text::STAGGER, 0.0), [2.0]);
    assert_eq!(numbers(layer, own_text::TURNS, 0.0), [1.0]);
    assert_eq!(value(layer, "ADBE Opacity", 0.0), None);
}

#[test]
fn letters_that_take_turns_by_chance_do_so_as_everywhere() {
    for order in [4.0, 5.0] {
        let made = followed(
            &format!(
                "Delay = Input {{ Value = 2 }}, Order = Input {{ Value = {order} }},
                 RandomSeed = Input {{ Value = 7 }}, {}",
                keyed("Opacity1", "Up")
            ),
            "",
        );
        assert_eq!(notes(&made), Vec::<String>::new());
        assert_eq!(numbers(&top(&made)[0], own_text::TURNS, 0.0), [order]);
    }
}

#[test]
fn letters_stand_about_their_feet() {
    let made = text(
        "CharacterSizeX = Input { Value = 1.5 }, CharacterShearX = Input { Value = -1 },
         CharacterAngleZ = Input { Value = 30 }",
        &[],
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    let layer = &top(&made)[0];
    assert_eq!(
        numbers(layer, "ADBE Text Scale 3D", 0.0),
        [150.0, 100.0, 100.0]
    );
    // Its tops lean right, and it turns the other way than the scene does.
    assert_eq!(numbers(layer, "ADBE Text Skew", 0.0), [45.0]);
    assert_eq!(numbers(layer, "ADBE Text Rotation", 0.0), [-30.0]);
}

/// How an element turns by itself comes before it is moved aside; its letter,
/// its word and its line take it round with them ([D482]).
///
/// [D482]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D482-an-element-moves-aside-the-way-its-letters-stand.md
#[test]
fn an_element_is_moved_aside_the_way_its_letters_stand() {
    let anchor = |inputs: &str| {
        let made = text(&format!("Size = Input {{ Value = 0.1 }}, {inputs}"), &[]);
        assert_eq!(notes(&made), Vec::<String>::new());
        numbers(&top(&made)[0], "ADBE Anchor Point", 0.0)
    };
    let rest = anchor("");
    let aside = |turn: &str| {
        let moved = anchor(&format!(
            "Offset1 = Input {{ Value = {{ 0.5, 0 }} }}, {turn}"
        ));
        [0, 1].map(|side| ((rest[side] - moved[side]) * 1e6).round() / 1e6 + 0.0)
    };
    let [right, down] = aside("");
    assert!(right > 0.0 && down == 0.0, "{right} {down}");
    assert_eq!(aside("AngleZ1 = Input { Value = 90 }"), [right, 0.0]);
    for part in ["Character", "Word", "Line"] {
        let turned = aside(&format!("{part}AngleZ = Input {{ Value = 90 }}"));
        assert_eq!(turned, [0.0, -right], "{part}");
    }
}

/// The space after the last letter is not of its word or its line.
#[test]
fn words_and_lines_stand_about_the_middle_of_their_letters() {
    for part in ["Word", "Line"] {
        let made = text(
            &format!(
                "Size = Input {{ Value = 0.1 }}, CharacterSpacing = Input {{ Value = 0.5 }},
                 {part}AngleZ = Input {{ Value = 14 }},"
            ),
            &[],
        );
        assert_eq!(notes(&made), Vec::<String>::new());
        // Each of them is 10 px closer to the next.
        let anchor = numbers(&top(&made)[0], "ADBE Text Anchor Point 3D", 0.0);
        assert_eq!(anchor, [5.0, 0.0, 0.0], "{part}");
    }
}

#[test]
fn a_pivot_is_widths_of_the_picture_from_the_middle_of_the_foot() {
    for part in ["Character", "Word", "Line"] {
        let made = text(
            &format!(
                "{part}AngleZ = Input {{ Value = 30 }},
                 {part}Pivot = Input {{ Value = {{ 0.25, 0.5 }} }}"
            ),
            &[],
        );
        assert_eq!(notes(&made), Vec::<String>::new());
        let anchor = numbers(&top(&made)[0], "ADBE Text Anchor Point 3D", 0.0);
        let width = 200.0;
        assert_eq!(anchor, [0.25 * width, -0.5 * width, 0.0], "{part}");
    }
}
