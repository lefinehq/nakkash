//! Unit tests for `src/nodes/layers/letters.rs`: what of a text's letters
//! moves.

use pretty_assertions::assert_eq;

use super::*;
use crate::model::Layer;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, top, value};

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
    assert_eq!(value(&top(&made)[0], "ADBE Text Fill Color", 0.0), None);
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
    assert_eq!(notes(&made), [""; 0]);
}

#[test]
fn a_text_turns_against_the_clock_about_its_centre() {
    let made = text("AngleZ = Input { Value = 90 }", &[]);
    assert_eq!(numbers(&top(&made)[0], "ADBE Rotate Z", 0.0), [-90.0]);
    assert_eq!(notes(&made), [""; 0]);
}

#[test]
fn a_text_that_tips_over_is_as_high_as_it_is_seen() {
    let made = text(&keyed("AngleX", "Tip"), &[("Tip", 0.0, 60.0)]);
    let layer = &top(&made)[0];
    let at = |time: f64| numbers(layer, "ADBE Scale", time);
    assert_eq!([at(0.0), at(1.0)], [[1.0, 1.0, 1.0], [1.0, 0.5, 1.0]]);
    assert_eq!(
        notes(&made),
        ["T: how deep a text looks that turns about `AngleX` or `AngleY` (flat)"]
    );
}

#[test]
fn letters_turn_each_about_itself() {
    let made = text(&keyed("CharacterAngleY", "Turn"), &[("Turn", -90.0, 0.0)]);
    let layer = &top(&made)[0];
    let at = |time: f64| numbers(layer, "ADBE Text Rotation Y", time);
    assert_eq!([at(0.0), at(1.0)], [[-90.0], [0.0]]);
    assert_eq!(notes(&made), [""; 0]);
}
