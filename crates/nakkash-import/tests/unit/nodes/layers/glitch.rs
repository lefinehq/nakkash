//! Unit tests for `src/nodes/layers/glitch.rs`: thrown colours, blocks,
//! copies and rows that slip.

use pretty_assertions::assert_eq;

use super::*;
use crate::model::{Child, Layer};
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, top};

/// A picture through a tool of `kind` with `inputs`.
fn through(kind: &str, inputs: &str) -> Lowered {
    lowered(&format!(
        "A = Background {{ }},
         Fix = {kind} {{ Inputs = {{ Input = Input {{ SourceOp = \"A\" }}, {inputs} }} }},"
    ))
}

fn is(name: &str, value: f64) -> String {
    format!("{name} = Input {{ Value = {value} }}, ")
}

/// What the parameter `part` of the effect `name` of `layer` is.
fn part(layer: &Layer, name: &str, part: &str) -> Option<f64> {
    let effects = layer
        .properties
        .children
        .iter()
        .find_map(|child| match child {
            Child::Group(group) if group.match_name == "ADBE Effect Parade" => Some(group),
            _ => None,
        })?;
    let effect = effects.children.iter().find_map(|child| match child {
        Child::Group(group) if group.match_name == name => Some(group),
        _ => None,
    })?;
    let whole = format!("{name}-{part}");
    let mut all = effect.properties();
    let found = all.find(|property| property.match_name == whole)?;
    Some(found.value.value_at(0.0).numbers()?[0])
}

#[test]
fn a_television_counts_its_rows_from_the_lowest() {
    let inputs = [
        is("ScanLines", 0.0),
        is("Horizontal", 0.1),
        is("Vertical", 0.25),
        is("Skew", 0.05),
        is("Amplitude", 2.0),
        is("Offset", 0.5),
    ];
    let made = through("TV", &inputs.concat());
    assert_eq!(notes(&made), Vec::<String>::new());
    let layer = &top(&made)[0];
    let [across, drop, skew, tall, waves, phase] =
        ["Across", "Drop", "Skew", "Amplitude", "Waves", "Phase"]
            .map(|name| part(layer, SLIP, name).unwrap_or_else(|| panic!("{name}")));
    // Of a picture 200 by 100 px.
    assert_eq!([across, drop, skew, tall], [20.0, 25.0, 20.0, 4.0]);
    // Eight waves down it where the file says nothing.
    assert_eq!([waves, phase], [8.0, 8.5]);
}

#[test]
fn the_lines_of_a_television_are_named() {
    let made = through("TV", "");
    assert_eq!(
        notes(&made),
        ["Fix: the scan lines of a television (left out)"]
    );
}

#[test]
fn one_copy_is_the_picture_and_more_lie_over_it() {
    assert_eq!(top(&through("Fuse.Duplicate", &is("Copies", 1.0))).len(), 1);
    let made = through("Fuse.Duplicate", &(is("Copies", 3.0) + &is("XSize", 0.5)));
    assert_eq!(notes(&made), Vec::<String>::new());
    let layers = top(&made);
    assert_eq!(layers.len(), 3);
    let wide = |layer: &Layer| {
        let mut all = layer.properties.properties();
        let scale = all.find(|property| property.match_name == "ADBE Scale");
        scale.map_or(1.0, |scale| {
            scale.value.value_at(0.0).numbers().expect("numbers")[0]
        })
    };
    let mut sizes: Vec<f64> = layers.iter().map(wide).collect();
    sizes.sort_by(f64::total_cmp);
    assert_eq!(sizes, [0.25, 0.5, 1.0]);
}
