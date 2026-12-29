//! Unit tests for `src/nodes/layers/displace.rs`: pictures moved by the
//! levels of another ([D466]).
//!
//! [D466]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D466-a-map-may-move-from-any-level-and-draw-nearer.md

use pretty_assertions::assert_eq;

use super::*;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, numbers, stacks};

fn moved(inputs: &str) -> Lowered {
    lowered(&format!(
        "A = Background {{ }}, B = Background {{ }}, D = Displace {{ Inputs = {{
             Input = Input {{ SourceOp = \"A\" }}, Foreground = Input {{ SourceOp = \"B\" }},
             {inputs} }} }},"
    ))
}

fn part(made: &Lowered, part: &str) -> Option<Vec<f64>> {
    let name = format!("{MAP_MOVE}-{part}");
    let layers = stacks(made)
        .into_iter()
        .flat_map(|(_, stack)| &stack.layers);
    layers.into_iter().find_map(|layer| numbers(layer, &name))
}

#[test]
fn a_move_both_ways_goes_by_half_the_width_and_counts_up() {
    let made = moved(
        "Type = Input { Value = 1 }, XRefraction = Input { Value = 0.1 },
         YRefraction = Input { Value = 0.2 }, XOffset = Input { Value = -0.5 },",
    );
    assert_eq!(part(&made, "Across"), Some(vec![10.0]));
    assert_eq!(part(&made, "Down"), Some(vec![-20.0]));
    assert_eq!(part(&made, "AcrossRest"), Some(vec![0.5]));
    assert_eq!(part(&made, "AcrossFrom"), Some(vec![0.0]));
    assert_eq!(part(&made, "DownFrom"), Some(vec![1.0]));
    // Past the frame lies its edge.
    assert_eq!(part(&made, "Edges"), Some(vec![2.0]));
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_draw_towards_a_point_goes_by_the_light_of_the_map() {
    let made = moved("RefractionStrength = Input { Value = 0.5 },");
    let zoom = part(&made, "Zoom").expect("a zoom")[0];
    assert!((zoom - 0.5 * NEARER).abs() < 1e-9, "{zoom}");
    assert_eq!(
        part(&made, "Center").map(|c| c[..2].to_vec()),
        Some(vec![100.0, 50.0])
    );
    assert_eq!(part(&made, "ZoomFrom"), Some(vec![LUMA]));
}

#[test]
fn a_map_that_is_missing_moves_nothing() {
    let made = lowered(
        "A = Background { }, D = Displace { Inputs = { Input = Input { SourceOp = \"A\" } } },",
    );
    assert_eq!(part(&made, "Zoom"), None);
}
