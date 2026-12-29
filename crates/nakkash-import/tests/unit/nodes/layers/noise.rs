//! Unit tests for `src/nodes/layers/noise.rs`: what a noise of the file
//! becomes ([D465]).
//!
//! [D465]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D465-simplex-noise-and-what-it-is-for.md

use pretty_assertions::assert_eq;

use super::*;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, numbers, stacks};

fn noise(inputs: &str) -> Lowered {
    lowered(&format!("N = FastNoise {{ Inputs = {{ {inputs} }} }},"))
}

/// The numbers the noise has for `part` wherever it is drawn, `n`-th first.
fn part(made: &Lowered, part: &str) -> Vec<Vec<f64>> {
    let name = format!("{NOISE}-{part}");
    let layers = stacks(made)
        .into_iter()
        .flat_map(|(_, stack)| &stack.layers);
    layers.filter_map(|layer| numbers(layer, &name)).collect()
}

#[test]
fn cells_are_a_share_of_the_width_and_counted_from_the_foot() {
    let made = noise("XScale = Input { Value = 4 }, Angle = Input { Value = 30 },");
    assert_eq!(part(&made, "Width"), [[50.0]]);
    assert_eq!(part(&made, "Height"), [[50.0]]);
    assert_eq!(part(&made, "Center")[0][..2], [100.5, 49.5]);
    assert_eq!(part(&made, "Turn"), [[-30.0]]);
    assert_eq!(part(&made, "Detail"), [[2.0]]);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_rate_goes_a_tenth_of_a_cell_each_frame() {
    let made = noise("Seethe = Input { Value = 0.5 }, SeetheRate = Input { Value = 1 },");
    let name = format!("{NOISE}-Depth");
    let stacks = stacks(&made);
    let mut layers = stacks.iter().flat_map(|(_, stack)| &stack.layers);
    let depth = layers
        .find_map(|layer| {
            let mut groups = layer.properties.children.iter();
            groups.find_map(|child| found(child, &name))
        })
        .expect("a depth");
    let at = |time: f64| depth.value.value_at(time).numbers().unwrap()[0];
    assert!((at(0.0) - 0.5).abs() < 1e-9);
    assert!((at(1.0) - 1.5).abs() < 1e-6, "{}", at(1.0));
}

/// The property `name` in `child`.
fn found<'c>(child: &'c crate::model::Child, name: &str) -> Option<&'c crate::model::Property> {
    match child {
        crate::model::Child::Group(group) => {
            group.children.iter().find_map(|child| found(child, name))
        }
        crate::model::Child::Property(property) => {
            (property.match_name == name).then_some(property)
        }
    }
}

#[test]
fn two_colours_are_its_ends_and_a_third_is_named() {
    let gradient = |middle: &str| {
        format!(
            "Type = Input {{ Value = 1 }}, Gradient = Input {{ Value = Gradient {{ Colors = {{
                 [0] = {{ 1, 0, 0, 1 }}, {middle} [1] = {{ 0, 0, 1, 1 }} }} }} }},"
        )
    };
    let made = noise(&gradient(""));
    assert_eq!(part(&made, "Low"), [[1.0, 0.0, 0.0, 1.0]]);
    assert_eq!(part(&made, "High"), [[0.0, 0.0, 1.0, 1.0]]);
    assert_eq!(notes(&made), Vec::<String>::new());
    let made = noise(&gradient("[0.5] = { 0, 1, 0, 1 },"));
    assert_eq!(
        notes(&made),
        ["N: noise coloured by a gradient (by its two ends alone)"]
    );
}
