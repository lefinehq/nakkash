//! Unit tests for `src/prproj/layers/colour.rs`: levels in their units and
//! places, and a picture in greys.

use pretty_assertions::assert_eq;

use crate::format::Note;
use crate::prproj::test_support::{File, Settings};

/// The scene's effects of a clip with the effect `match_name`, whose
/// parameters all go by their place, and the notes.
fn drawn(match_name: &str, values: &[&str]) -> (serde_json::Value, Vec<Note>) {
    let mut file = File::default();
    let params: Vec<u32> = values
        .iter()
        .map(|value| {
            let value = format!("0,{value},0,0,0,0,0,0");
            let body = format!(
                "<ParameterID>-1</ParameterID><ParameterControlType>2</ParameterControlType>\
                 <StartKeyframe>{value}</StartKeyframe>"
            );
            file.add("VideoComponentParam", body)
        })
        .collect();
    let effect = file.component(match_name, &params);
    let source = file.media("a.mov", [200, 100], 10.0);
    let clip = file.clip(
        "a",
        source,
        [0.0, 1.0],
        Settings {
            components: vec![effect],
            ..Settings::default()
        },
    );
    file.main(&[clip]);
    let (project, notes) = crate::prproj::layers::layered(&file.read());
    let options = crate::map::Options {
        plain: true,
        comp: Some("Main".into()),
        ..crate::map::Options::default()
    };
    let import = crate::map::import(&project, &options).expect("imports");
    (import.json["layers"][0]["fx"].clone(), notes)
}

/// The twenty levels at rest, with `changes` by place.
fn levels(changes: &[(usize, &'static str)]) -> Vec<&'static str> {
    let mut values = ["0", "255", "0", "255", "100"].repeat(4);
    for (place, value) in changes {
        values[*place] = value;
    }
    values
}

#[test]
fn levels_are_of_0_to_1_and_a_gamma_of_100_is_1() {
    let changes = [(0, "51"), (1, "204"), (2, "25.5"), (3, "229.5"), (4, "150")];
    let (fx, notes) = drawn("EX.ADBE Levels", &levels(&changes));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(
        fx,
        serde_json::json!([{
            "levels": 1.5, "input-black": 0.2, "input-white": 0.8,
            "output-black": 0.1, "output-white": 0.9
        }])
    );
}

#[test]
fn a_channel_has_levels_of_its_own() {
    let (fx, notes) = drawn("EX.ADBE Levels", &levels(&[(14, "200")]));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(fx[0], serde_json::json!({"levels": 2, "channel": "green"}));
}

#[test]
fn levels_of_all_channels_and_of_one_note_their_order() {
    let (_, notes) = drawn("EX.ADBE Levels", &levels(&[(0, "10"), (5, "10")]));
    assert_eq!(notes.len(), 1, "{notes:?}");
}

#[test]
fn a_picture_in_greys_is_a_tint_from_black_to_white() {
    let (fx, notes) = drawn("EX.ADBE Black &amp; White", &[]);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(fx, serde_json::json!([{"tint": 1}]));
}

#[test]
fn a_parameter_without_a_number_beside_one_with_is_passed_over() {
    let mut file = File::default();
    let body = "<ParameterID>-1</ParameterID><ParameterControlType>2</ParameterControlType>\
                <StartKeyframe>0,7,0,0,0,0,0,0</StartKeyframe>";
    let params = [file.add("VideoComponentParam", body), file.still(3, 2, "5")];
    let effect = file.component("EX.ADBE Noise", &params);
    let source = file.media("a.mov", [200, 100], 10.0);
    let settings = Settings {
        components: vec![effect],
        ..Settings::default()
    };
    let clip = file.clip("a", source, [0.0, 1.0], settings);
    file.main(&[clip]);
    let project = file.read();
    let component = &project.sequences[0].video[0].clips[0].components[0];
    let ids: Vec<u32> = component.params.iter().map(|param| param.id).collect();
    assert_eq!(ids, [3]);
}
