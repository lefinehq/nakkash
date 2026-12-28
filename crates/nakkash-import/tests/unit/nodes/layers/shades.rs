//! Unit tests for `src/nodes/layers/shades.rs`: what a text draws of its
//! letters.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, top, value};

/// A text that hangs from its bottom, 200 px of a picture 200 px wide large,
/// with `inputs`.
fn text(inputs: &str) -> Lowered {
    lowered(&format!(
        "T = TextPlus {{ Inputs = {{ StyledText = Input {{ Value = \"Hello\" }},
             VerticalTopCenterBottom = Input {{ Value = 1 }}, Size = Input {{ Value = 1 }},
             {inputs} }} }},"
    ))
}

fn is(name: &str, value: f64) -> String {
    format!("{name} = Input {{ Value = {value} }}, ")
}

/// The numbers `match_name` of `layer` has.
fn numbers(layer: &Layer, match_name: &str) -> Option<Vec<f64>> {
    Some(value(layer, match_name, 0.0)?.numbers()?.to_vec())
}

/// The fill and the outline of the letters of `layer`, and how wide that is.
fn paints(layer: &Layer) -> (Option<Color>, Option<Color>, f64) {
    let Some(Kept::Text(document)) = value(layer, "ADBE Text Document", 0.0) else {
        panic!("a text");
    };
    let style = &document.characters[0].style;
    (style.fill, style.stroke, style.stroke_width)
}

const RED: Color = Color {
    r: 1.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

#[test]
fn an_outline_is_drawn_behind_the_letters() {
    let made = text(&(is("Enabled2", 1.0) + &is("Thickness2", 0.1)));
    assert_eq!(notes(&made), Vec::<String>::new());
    let layers = top(&made);
    assert_eq!(layers.len(), 2);
    assert!(paints(&layers[0]).0.is_some() && paints(&layers[0]).1.is_none());
    // Red, as wide as a tenth of the size, with rounded corners.
    assert_eq!(paints(&layers[1]), (None, Some(RED), 20.0));
    assert_eq!(numbers(&layers[1], own_text::JOIN), Some(vec![1.0]));
}

#[test]
fn the_number_in_front_says_which_is() {
    let made = text(&(is("Enabled2", 1.0) + &is("PriorityBack2", 9.0)));
    assert!(paints(&top(&made)[0]).0.is_none());
}

#[test]
fn a_shadow_is_soft_and_lies_aside() {
    let made = text(&is("Enabled3", 1.0));
    let layers = top(&made);
    let shadow = layers.last().expect("a shadow");
    assert_eq!(made.expressions.len(), 0);
    assert_eq!(layers.len(), 2);
    assert!(value(shadow, "ADBE Gaussian Blur 2-0001", 0.0).is_some());
}

#[rstest]
#[case::the_text(0.0)]
#[case::characters(3.0)]
fn a_box_is_as_large_as_its_file_says(#[case] level: f64) {
    let inputs = [
        is("Enabled4", 1.0),
        is("Level4", level),
        is("ExtendHorizontal4", 0.2),
        is("ExtendVertical4", 0.1),
        is("Round4", 0.05),
    ];
    let made = text(&inputs.concat());
    assert_eq!(notes(&made), Vec::<String>::new());
    let layers = top(&made);
    let boxed = &layers[1];
    assert_eq!(paints(boxed).0, None);
    assert_eq!(numbers(boxed, own_text::AROUND), Some(vec![level]));
    assert_eq!(numbers(boxed, own_text::PAD), Some(vec![40.0, 20.0]));
    assert_eq!(numbers(boxed, own_text::ROUND), Some(vec![10.0]));
    assert_eq!(
        value(boxed, own_text::FILL, 0.0),
        Some(Kept::Color(Color {
            r: 0.0,
            b: 1.0,
            ..RED
        }))
    );
}

#[test]
fn an_edge_is_a_box_that_is_not_filled() {
    let inputs = [
        is("Enabled2", 1.0),
        is("ElementShape2", 3.0),
        is("Thickness2", 0.05),
    ];
    let made = text(&inputs.concat());
    let edge = &top(&made)[1];
    assert_eq!(value(edge, own_text::FILL, 0.0), None);
    assert_eq!(value(edge, own_text::EDGE, 0.0), Some(Kept::Color(RED)));
    assert_eq!(numbers(edge, own_text::EDGE_WIDTH), Some(vec![10.0]));
}

#[test]
fn a_gradient_runs_up_each_letter_unless_it_is_turned() {
    let gradient = "ShadingGradient1 = Input { Value = Gradient { Colors = {
         [0] = { 1, 0, 0, 1 }, [1] = { 0, 0, 1, 1 } } } }, ";
    let made = text(&(is("Type1", 2.0) + gradient));
    assert_eq!(notes(&made), Vec::<String>::new());
    let layer = &top(&made)[0];
    let of = |name: &str| numbers(layer, name).map(|n| n[0]);
    assert_eq!(of(own_text::GRADIENT_ANGLE), Some(270.0));
    assert_eq!(of(own_text::GRADIENT_AROUND), Some(3.0));
    assert_eq!(of(own_text::GRADIENT_SCALE), Some(1.0));
    let Some(Kept::Gradient(stops)) = value(layer, own_text::GRADIENT, 0.0) else {
        panic!("a gradient");
    };
    assert_eq!(stops.colors.len(), 2);

    let turned = is("ShadingMappingAngle1", 90.0)
        + &is("ShadingMappingLevel1", 2.0)
        + &is("ShadingMappingSize1", 0.5);
    let made = text(&(is("Type1", 2.0) + gradient + &turned));
    let layer = &top(&made)[0];
    let of = |name: &str| numbers(layer, name).map(|n| n[0]);
    assert_eq!(of(own_text::GRADIENT_ANGLE), Some(180.0));
    assert_eq!(of(own_text::GRADIENT_AROUND), Some(1.0));
    assert_eq!(of(own_text::GRADIENT_SCALE), Some(0.5));
}

#[test]
fn a_glow_without_an_end_is_named() {
    let made = text(&(is("SoftnessX1", 2.0) + &is("SoftnessY1", 2.0) + &is("SoftnessGlow1", 1.0)));
    assert_eq!(
        notes(&made),
        ["T: a glow of soft letters without an end (almost)"]
    );
}

#[rstest]
#[case::the_text(0.0, 100.0)]
#[case::words(2.0, 100.0)]
fn a_box_around_letters_moves_by_widths_of_the_picture(#[case] level: f64, #[case] right: f64) {
    let inputs = [
        is("Enabled4", 1.0),
        is("Level4", level),
        "Offset4 = Input { Value = { 0.5, 0 } }, ".to_owned(),
    ];
    let made = text(&inputs.concat());
    // By half a width of the picture, whatever the size of the text.
    let places: Vec<f64> = top(&made)
        .iter()
        .filter_map(|layer| Some(numbers(layer, "ADBE Position")?[0]))
        .collect();
    assert!(places.contains(&(100.0 + right)), "{places:?}");
}

#[test]
fn a_box_around_each_letter_moves_by_sizes_of_the_text() {
    let inputs = is("Enabled4", 1.0) + "Offset4 = Input { Value = { 0.5, 0 } }, ";
    let made = text(&(is("Size", 0.5) + &inputs));
    let layers = top(&made);
    let at = numbers(&layers[1], "ADBE Anchor Point").expect("a place");
    assert_eq!(at[0], -0.5 * at_size(&layers[1]));
}

/// The size of the text of `layer`, whose line is 0.8 of it.
fn at_size(layer: &Layer) -> f64 {
    let Some(Kept::Text(document)) = value(layer, "ADBE Text Document", 0.0) else {
        panic!("a text");
    };
    document.characters[0].style.size / LINE_OF
}

const LINE_OF: f64 = 0.8;

/// Black letters over a box.
const BLACK: &str = "Red1 = Input { Value = 0 }, Green1 = Input { Value = 0 },
     Blue1 = Input { Value = 0 }, Enabled4 = Input { Value = 1 }, ";

#[test]
fn a_see_through_element_hides_those_behind_it() {
    let made = text(&(BLACK.to_owned() + &is("Alpha1", 0.0)));
    assert_eq!(notes(&made), Vec::<String>::new());
    let layers = top(&made);
    // The letters, clear; and the box, less where they are.
    assert_eq!(layers.len(), 2);
    assert!(layers[1].source.is_some());
    assert_eq!(numbers(&layers[0], "ADBE Opacity"), Some(vec![0.0]));
    assert!(
        layers
            .iter()
            .all(|layer| layer.blend_mode == crate::model::BlendMode::Normal)
    );
}

#[test]
fn a_colour_adds_where_it_is_see_through_over_another() {
    let made = text(&(is("Enabled4", 1.0) + &is("Alpha1", 0.5)));
    let modes: Vec<_> = top(&made).iter().map(|layer| layer.blend_mode).collect();
    let [add, normal] = [
        crate::model::BlendMode::Add,
        crate::model::BlendMode::Normal,
    ];
    assert_eq!(modes, [add, normal]);
}

#[test]
fn a_see_through_gradient_on_letters_adds_its_colours() {
    let gradient = "ShadingGradient1 = Input { Value = Gradient { Colors = {
         [0] = { 1, 0, 0, 0 }, [1] = { 0, 0, 1, 1 } } } }, ";
    let made = text(&(is("Type1", 2.0) + gradient));
    let modes: Vec<_> = top(&made).iter().map(|layer| layer.blend_mode).collect();
    assert_eq!(modes.len(), 2);
    assert_eq!(modes[0], crate::model::BlendMode::Add);
}

#[test]
fn outside_alone_the_edge_of_a_box_is_its_outer_half() {
    let made = text(
        &(is("Enabled2", 1.0)
            + &is("ElementShape2", 3.0)
            + &is("Thickness2", 0.2)
            + &is("OutsideOnly2", 1.0)),
    );
    let edge = &top(&made)[1];
    assert!(edge.matte_layer.is_none());
    // Of 40 px the outer 20, whose middle is 10 px past the box.
    assert_eq!(numbers(edge, own_text::EDGE_WIDTH), Some(vec![20.0]));
    assert_eq!(numbers(edge, own_text::PAD), Some(vec![10.0, 10.0]));
    assert_eq!(numbers(edge, own_text::ROUND), Some(vec![10.0]));
}

#[test]
fn a_gradient_shows_the_elements_behind_it_where_it_is_see_through() {
    let gradient = "ShadingGradient1 = Input { Value = Gradient { Colors = {
         [0] = { 1, 0, 0, 0 }, [1] = { 0, 0, 1, 1 } } } }, ";
    let made = text(&(is("Type1", 2.0) + gradient + &is("Enabled4", 1.0)));
    let mattes = made
        .project
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            crate::model::ItemKind::Composition(stack) => Some(&stack.layers),
            _ => None,
        })
        .flatten()
        .filter(|layer| layer.matte_layer.is_some());
    assert_eq!(mattes.count(), 0);
}

#[test]
fn soft_letters_glow_as_much_as_they_are_added_to_themselves() {
    let layers = |glow: f64| {
        let soft = is("Softness1", 1.0) + &is("SoftnessX1", 5.0) + &is("SoftnessY1", 5.0);
        let made = text(&(soft + &is("SoftnessGlow1", glow)));
        assert_eq!(notes(&made), Vec::<String>::new());
        let all = crate::nodes::layers::tests::stacks(&made);
        let added = all.iter().flat_map(|(_, stack)| &stack.layers);
        added
            .filter(|layer| layer.blend_mode == BlendMode::Add)
            .count()
    };
    // Twice as strong is once more over itself, for the colours and for the
    // alpha; four times as strong is that again.
    assert_eq!([layers(0.0), layers(0.5), layers(0.75)], [0, 2, 4]);
}

#[test]
fn letters_mixed_with_soft_ones_are_both_there() {
    let soft = is("Softness1", 1.0) + &is("SoftnessX1", 5.0) + &is("SoftnessY1", 5.0);
    let made = text(&(soft + &is("SoftnessBlend1", 0.25)));
    assert_eq!(notes(&made), Vec::<String>::new());
    let all = crate::nodes::layers::tests::stacks(&made);
    let opacities: Vec<f64> = all
        .iter()
        .flat_map(|(_, stack)| &stack.layers)
        .filter_map(|layer| {
            value(layer, "ADBE Opacity", 0.0)?
                .numbers()?
                .first()
                .copied()
        })
        .collect();
    assert!(
        opacities.contains(&0.25) && opacities.contains(&0.75),
        "{opacities:?}"
    );
}
