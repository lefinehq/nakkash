//! Unit tests for `src/nodes/layers/shine.rs`: glows, keys and tints.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::nodes::layers::tests::{lowered, notes, stacks};

/// A tint is as light as grey: its parts weighed as light are 0 together.
#[test]
fn a_tone_adds_no_light() {
    for angle in [0.0, 0.25, 0.5, 0.588_220_778, -0.155] {
        let tone = Lowering::tone(angle);
        let light: f64 = tone.iter().zip(LUMA).map(|(part, luma)| part * luma).sum();
        assert!(light.abs() < 1e-12, "{angle}: {light}");
    }
    let red = Lowering::tone(0.0);
    assert!((red[0] - 0.701).abs() < 1e-9 && (red[1] + 0.299).abs() < 1e-9);
}

/// A shadow is of its own colour, black as usual, and there is none of a
/// light at a distance ([D492]).
///
/// [D492]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D492-what-a-shadow-and-a-disjoint-merge-show.md
#[rstest]
#[case::black("", 1, 0)]
#[case::red("Red = Input { Value = 0.8 }, Alpha = Input { Value = 0.5 }", 1, 1)]
#[case::of_a_light_at_a_distance("LightDistance = Input { Value = 0.5 }", 0, 0)]
fn a_shadow_has_a_colour_of_its_own(
    #[case] inputs: &str,
    #[case] shadows: usize,
    #[case] red: usize,
) {
    let made = lowered(&format!(
        "A = Background {{ }}, S = Shadow {{ Inputs = {{ Input = Input {{ SourceOp = \"A\" }},
             ShadowOffset = Input {{ Value = {{ 0.55, 0.45 }} }}, {inputs} }} }},"
    ));
    assert_eq!(notes(&made), Vec::<String>::new());
    let all = stacks(&made);
    let layers = || all.iter().flat_map(|(_, stack)| &stack.layers);
    let with = |name: &str, wanted: &dyn Fn(&Kept) -> bool| {
        let has = |layer: &&crate::model::Layer| {
            let mut properties = layer.properties.properties();
            properties.any(|p| p.match_name == name && wanted(&p.value.value_at(0.0)))
        };
        layers().filter(has).count()
    };
    // Its place, 10 px right of and below the middle of the picture.
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let aside = |place: &Kept| {
        let at = place.numbers();
        at.is_some_and(|at| near(at[0], 110.0) && near(at[1], 55.0))
    };
    assert_eq!(with("ADBE Position", &aside), shadows);
    let is_red =
        |color: &Kept| matches!(color, Kept::Color(c) if [c.r, c.g, c.b] == [0.8, 0.0, 0.0]);
    assert_eq!(with("ADBE Fill-0002", &is_red), red);
}

/// What a coloured shadow adds to the picture below it lies straight over
/// that picture, not in a composition of its own ([D492]).
///
/// [D492]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D492-what-a-shadow-and-a-disjoint-merge-show.md
#[test]
fn what_a_shadow_adds_lies_over_what_is_below() {
    let made = lowered(
        "A = Background { }, B = Background { },
         S = Shadow { Inputs = { Input = Input { SourceOp = \"A\" }, Red = Input { Value = 0.8 },
             Alpha = Input { Value = 0.5 } } },
         M = Merge { Inputs = { Background = Input { SourceOp = \"B\" },
             Foreground = Input { SourceOp = \"S\" } } },",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    let all = stacks(&made);
    let adding: Vec<usize> = all
        .iter()
        .filter(|(_, stack)| {
            let mut layers = stack.layers.iter();
            layers.any(|layer| layer.blend_mode == crate::model::BlendMode::Add)
        })
        .map(|(_, stack)| stack.layers.len())
        .collect();
    // The picture, what its shadow adds, the shadow, and the other picture.
    assert_eq!(adding, [4]);
}
