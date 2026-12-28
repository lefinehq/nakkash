//! Unit tests for `src/nodes/layers/arithmetic.rs`: pictures that are counted
//! together channel by channel.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, stacks};

/// Two pictures counted together with `inputs`.
fn counted(inputs: &str) -> Lowered {
    lowered(&format!(
        "A = Background {{ }}, B = Background {{ }}, M = RectangleMask {{ }},
         T = ChannelBoolean {{ Inputs = {{ Background = Input {{ SourceOp = \"A\" }},
             Foreground = Input {{ SourceOp = \"B\" }}, {inputs} }} }},
         Out = Saver {{ Inputs = {{ Input = Input {{ SourceOp = \"T\" }} }} }},"
    ))
}

/// The modes other than the usual one that layers of `made` are blended by.
fn modes(made: &Lowered) -> Vec<BlendMode> {
    let mut modes: Vec<BlendMode> = Vec::new();
    for (_, stack) in stacks(made) {
        let blended = stack.layers.iter().map(|layer| layer.blend_mode);
        for mode in blended.filter(|mode| *mode != BlendMode::Normal) {
            if !modes.contains(&mode) {
                modes.push(mode);
            }
        }
    }
    modes
}

#[rstest]
#[case::add(1, &[BlendMode::Add])]
#[case::multiply(3, &[BlendMode::Multiply])]
#[case::either(4, &[BlendMode::Screen])]
#[case::divide(7, &[BlendMode::Divide])]
#[case::larger(8, &[BlendMode::Lighten])]
#[case::smaller(9, &[BlendMode::Darken])]
fn the_channels_are_counted_as_the_scene_blends(
    #[case] operation: u32,
    #[case] expected: &[BlendMode],
) {
    let made = counted(&format!("Operation = Input {{ Value = {operation} }}"));
    assert_eq!(modes(&made), expected);
    let named: &[&str] = match operation {
        7 => &["T: a colour divided by nothing (white)"],
        _ => &[],
    };
    assert_eq!(notes(&made), named);
}

#[rstest]
#[case::less(2)]
#[case::one_of_the_two(5)]
#[case::the_rest_of_one(10)]
fn more_colour_than_alpha_is_added(#[case] operation: u32) {
    let made = counted(&format!("Operation = Input {{ Value = {operation} }}"));
    // What is left of each colour, and the strongest of that for its alpha.
    let modes = modes(&made);
    let has = |mode: BlendMode| modes.contains(&mode);
    assert!(has(BlendMode::Subtract) && has(BlendMode::Lighten) && has(BlendMode::Add));
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn channels_that_are_not_all_counted_are_named() {
    let made = counted("Operation = Input { Value = 1 }, ProcessRed = Input { Value = 0 }");
    assert_eq!(
        notes(&made),
        ["T: `ChannelBoolean` (its input goes through as it is)"]
    );
}

#[test]
fn a_mask_shows_what_was_counted_where_it_is() {
    let mask = "EffectMask = Input { SourceOp = \"M\" }, Operation = Input { Value = 1 },";
    let shown = |inputs: &str| {
        let made = counted(&format!("{mask} {inputs}"));
        assert_eq!(notes(&made), Vec::<String>::new());
        let all = stacks(&made);
        all.last().expect("a composition").1.layers.len()
    };
    // The background is there as well, but not where all is cut to the mask.
    assert_eq!(
        [shown(""), shown("MultiplyByMask = Input { Value = 1 }")],
        [2, 1]
    );
}
