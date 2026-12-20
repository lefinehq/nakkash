use nakkash_format::key;
use serde_json::{Map, Value, json};

use super::{apart, key as fits_key, moved, property};
use crate::generate::forms::{LAYER, row};

fn layer(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

#[test]
fn depth_rows_need_a_3d_layer_or_a_camera() {
    let flat = layer(json!({"rect": "4x4"}));
    let deep = layer(json!({"rect": "4x4", "3d": true}));
    assert!(!property("z", &flat, key::RECT));
    assert!(property("z", &deep, key::RECT));
    assert!(property("orient", &flat, key::CAMERA));
    assert!(property("position", &flat, key::RECT));
}

#[test]
fn camera_rows_need_a_camera_and_played_rows_a_layer_that_plays() {
    let any = Map::new();
    assert!(!property("zoom", &any, key::RECT));
    assert!(property("zoom", &any, key::CAMERA));
    assert!(property("remap", &any, key::COMP));
    assert!(!property("remap", &any, key::TEXT));
    assert!(property("volume", &any, key::COMP));
    assert!(!property("volume", &any, key::PIVOT));
}

#[test]
fn keys_apart_are_apart_either_way_and_through_components() {
    let at = layer(json!({"at": "center 4"}));
    let position = layer(json!({"position": [1, 2]}));
    assert!(!apart("position", &at));
    assert!(!apart("x", &at));
    assert!(!fits_key(
        row(&LAYER, key::AT).unwrap(),
        &position,
        key::RECT
    ));
    assert!(apart("rotate", &at));
}

#[test]
fn a_row_needs_its_keys_and_keeps_off_its_contents() {
    let adjust = row(&LAYER, key::ADJUST).unwrap();
    assert!(!fits_key(adjust, &Map::new(), key::RECT));
    assert!(fits_key(adjust, &layer(json!({"fx": []})), key::RECT));
    let finish = row(&LAYER, key::FINISH).unwrap();
    assert!(!fits_key(finish, &Map::new(), key::PIVOT));
    assert!(fits_key(finish, &Map::new(), key::RECT));
    // `ONLY_ON`: a fill only on a text or a rect.
    let fill = row(&LAYER, key::FILL).unwrap();
    assert!(!fits_key(fill, &Map::new(), key::SHAPES));
}

#[test]
fn an_entrance_s_properties_are_read_through_the_format() {
    let props = moved(&layer(
        json!({"in": "fade-up 40px 12f", "out": "not a preset"}),
    ));
    let names: Vec<&str> = props.iter().map(|p| p.name()).collect();
    assert!(names.contains(&"opacity"), "{names:?}");
    assert!(moved(&Map::new()).is_empty());
}
