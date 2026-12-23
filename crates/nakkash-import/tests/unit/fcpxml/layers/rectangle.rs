//! Unit tests for `src/fcpxml/layers/rectangle.rs`: a rectangle drawn from
//! the values the file states, and what of it is noted.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::super::tests::{made, whats};
use super::*;
use crate::fcpxml::test_support::File;
use crate::map::{Import, Options, import};

/// A project of 200 by 100 px with a rectangle over its right half and from
/// a fifth to three fifths up, with `values` in place of its own.
fn drawn(values: &[(&str, &str)]) -> (Import, Vec<String>) {
    let own = [
        (RIGHT_TOP, "1 0.6"),
        (LEFT_BOTTOM, "0.5 0.2"),
        (FILL, "1 0 0"),
        (OPACITY, "0.4"),
        (ROUNDNESS, "0"),
        (BUILDS[0], "0"),
        (BUILDS[1], "0"),
    ];
    let params: String = own
        .iter()
        .map(|(key, value)| {
            let other = values.iter().find(|(changed, _)| changed == key);
            let value = other.map_or(value, |(_, value)| value);
            format!("<param name=\"x\" key=\"{key}\" value=\"{value}\"/>")
        })
        .collect();
    let spine = format!(
        "<video ref=\"custom\" name=\"Box\" offset=\"0s\" start=\"3600s\" \
         duration=\"1s\">{params}</video>"
    );
    let (project, notes) = made(&File::of(&spine));
    let options = Options {
        plain: true,
        ..Options::default()
    };
    let import = import(&project, &options).expect("imports");
    (
        import,
        whats(&notes).into_iter().map(String::from).collect(),
    )
}

#[test]
fn a_rectangle_is_drawn_between_its_corners() {
    let (import, notes) = drawn(&[]);
    assert_eq!(notes, Vec::<String>::new());
    let scene = import.json.to_string();
    let comps = import.json["comps"].as_object().expect("compositions");
    let layer = comps
        .values()
        .flat_map(|comp| comp["layers"].as_array().into_iter().flatten())
        .find(|layer| layer.get("rect").is_some())
        .unwrap_or_else(|| panic!("a rectangle in {scene}"));
    assert_eq!(layer["position"], serde_json::json!([150, 60]));
    assert_eq!(layer["scale"], serde_json::json!([0.5, 0.4]));
    assert_eq!(layer["opacity"], serde_json::json!(0.4));
}

#[rstest]
#[case::round(ROUNDNESS, "0.04", "how round the corners")]
#[case::moving(BUILDS[0], "1", "how a rectangle comes in")]
fn what_the_file_does_not_say_is_noted(
    #[case] key: &str,
    #[case] value: &str,
    #[case] expected: &str,
) {
    let (_, notes) = drawn(&[(key, value)]);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with(expected), "{notes:?}");
}

#[test]
fn a_rectangle_without_a_corner_is_no_rectangle() {
    let (_, notes) = drawn(&[(RIGHT_TOP, "?")]);
    assert_eq!(
        notes,
        ["the generator `Custom`, which is not in the file (drawn as nothing)"]
    );
}
