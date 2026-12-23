//! Unit tests for `src/template/bind.rs`: a control is bound where its
//! value tells what it drives, and nowhere else.

use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;
use crate::format::Opened;
use crate::prproj::test_support::{File, PAINTS, Settings, TEXT, corners, spelled};

fn control(id: &str, kind: ControlKind, value: Json) -> Control {
    Control {
        id: id.into(),
        kind,
        name: id.into(),
        value,
        min: None,
        max: None,
    }
}

fn text(id: &str, words: &str) -> Control {
    let value = json!({"strDB": [{"localeString": "en_US", "str": words}]});
    control(id, ControlKind::Text, value)
}

/// The project of a graphic of texts of `words` over a shape for each of
/// `fills`, a colour as `0xRRGGBB`.
fn graphic(words: &[&str], fills: &[u32]) -> Project {
    let mut file = File::default();
    let mut components = Vec::new();
    for words in words {
        let source = file.blob(1, &spelled(&TEXT.replace("Big small", words)));
        components.push(file.component("EX.ADBE Text", &[source]));
    }
    for fill in fills {
        let outline = file.blob(1, &corners(&[[0.0, 0.0], [9.0, 0.0], [9.0, 9.0]], true));
        let paints = PAINTS.replace("\"mFillColor\":255", &format!("\"mFillColor\":{fill}"));
        let paints = file.blob(2, &spelled(&paints));
        components.push(file.component("EX.ADBE Shape", &[outline, paints]));
    }
    let source = file.graphic([200, 100]);
    let clip = file.clip(
        "Graphic",
        source,
        [0.0, 2.0],
        Settings {
            components,
            ..Settings::default()
        },
    );
    file.main(&[clip]);
    file.read().layered().project.into_owned()
}

/// The ids of the controls of `panel` bound in `project`, with the last
/// step of what each drives.
fn bound(project: &Project, panel: &[Control]) -> Vec<(String, String)> {
    bind(project, panel)
        .into_iter()
        .map(|control| {
            let last = control.targets[0].path.last().expect("a property");
            (control.id, last.match_name.clone())
        })
        .collect()
}

fn pairs(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(id, name)| ((*id).into(), (*name).into()))
        .collect()
}

#[test]
fn a_text_and_a_colour_are_found_by_their_value() {
    let project = graphic(&["Your Name", "Your Title"], &[0x00_00FF, 0x20_4080]);
    let panel = [
        text("title", "Your Title"),
        control(
            "accent",
            ControlKind::Color,
            json!([32.0 / 255.0, 64.0 / 255.0, 0.5, 1]),
        ),
        text("other", "Not there"),
        control("size", ControlKind::Slider, json!(100)),
    ];
    assert_eq!(
        bound(&project, &panel),
        pairs(&[
            ("title", "ADBE Text Document"),
            ("accent", "ADBE Vector Fill Color")
        ])
    );
}

#[test]
fn a_value_in_more_places_than_controls_says_nothing() {
    let project = graphic(&["Name", "Name"], &[]);
    assert!(bind(&project, &[text("one", "Name")]).is_empty());
    let both = bind(&project, &[text("one", "Name"), text("two", "Name")]);
    let layers: Vec<u32> = both.iter().map(|c| c.targets[0].layer).collect();
    assert_eq!(layers.len(), 2);
    assert_ne!(layers[0], layers[1]);
}

#[test]
fn a_colour_a_texts_characters_have_too_says_nothing() {
    // The text's first word is red, as the shape is.
    let project = graphic(&["Big small"], &[0xFF_0000]);
    let red = control("red", ControlKind::Color, json!([1, 0, 0, 1]));
    assert!(bind(&project, &[red]).is_empty());
}

#[test]
fn a_break_is_a_break_however_it_is_written() {
    let project = graphic(&["One\\r\\ntwo"], &[]);
    assert_eq!(bind(&project, &[text("t", "One\rtwo")]).len(), 1);
}
