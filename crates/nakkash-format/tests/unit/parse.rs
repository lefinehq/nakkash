//! Unit tests for `src/parse.rs`: JSON, the document's shape and its keys.

use super::*;
use crate::Kind;
use crate::doc::{AnimDoc, LayerDoc, LayersDoc, PresetDoc, PresetsDoc};
use crate::preset::Start;
use crate::shorthand::{Behaviour, Font, Position, RectShape};
use crate::units::{Color, Size, Time};
use crate::value::ValueType;
use serde_json::json;

/// The error of `json`.
fn err(json: &str) -> Diagnostic {
    parse_document(json).unwrap_err()
}

/// A scene that also has `kv` at the top level.
fn scene(kv: &str) -> String {
    format!(r#"{{"nakkash":1,"dur":"1s","layers":[],{kv}}}"#)
}

/// A scene with one rect layer that also has `kv`.
fn layer(kv: &str) -> String {
    format!(r#"{{"nakkash":1,"dur":"1s","layers":[{{"id":"a","rect":"1x1",{kv}}}]}}"#)
}

/// Asserts that `json` fails with `kind` at `path`, expecting `form`.
#[track_caller]
fn assert_fails(json: &str, kind: Kind, path: Option<&str>, form: &str) {
    let e = err(json);
    assert_eq!(
        (e.kind, e.path_text().as_deref(), e.expected.as_deref()),
        (kind, path, Some(form)),
        "{json}"
    );
}

#[test]
fn raw_keeps_the_original_value() {
    let d = parse_document(r#"{"layers":[],"dur":"1s","nakkash":1}"#).unwrap();
    assert_eq!(d.raw()["dur"], "1s");
}

#[test]
fn from_value_keeps_the_value_and_rejects_an_invalid_one() {
    let raw = json!({"nakkash": 1, "dur": "1s", "layers": [{"id": "a", "rect": "1x1"}]});
    let d = Document::from_value(raw.clone()).unwrap();
    assert_eq!(d.scene().root.layers[0].id, "a");
    assert_eq!(d.into_raw(), raw);
    let e = Document::from_value(json!({"nakkash": 1, "layers": []})).unwrap_err();
    assert_eq!(e.kind, Kind::Missing);
}

#[test]
fn layer_errors_sit_under_the_layer_path() {
    let second = |kv: &str| {
        let json = format!(
            r#"{{"nakkash":1,"dur":"1s","layers":[{{"id":"a","rect":"1x1"}},{{"id":"b","rect":"1x1",{kv}}}]}}"#
        );
        err(&json).path_text().unwrap()
    };
    // One from serde's structure, one from a validation rule, one from a
    // rule that places its own path. An id two layers share cannot name
    // either, so the second is named by its index.
    for (kv, prefix) in [
        (r#""text":5"#, "b."),
        (r#""fill":"red""#, "b."),
        (r#""id":"a""#, "layers[1]."),
    ] {
        let path = second(kv);
        assert!(path.starts_with(prefix), "{kv}: {path}");
    }
}

#[test]
fn text_that_is_not_json_is_a_syntax_error() {
    assert_fails("nope", Kind::Syntax, None, SceneDoc::FORM);
    // JSON that is not an object gets the same form.
    assert_fails("[]", Kind::WrongType, None, SceneDoc::FORM);
}

#[test]
fn missing_keys_show_the_key_written() {
    for (json, path, form) in [
        (r#"{"nakkash":1,"layers":[]}"#, None, r#"e.g. "dur":"5s""#),
        (r#"{"dur":"1s","layers":[]}"#, None, r#"e.g. "nakkash":1"#),
        (r#"{"nakkash":1,"dur":"1s"}"#, None, r#"e.g. "layers":[]"#),
        (
            r#"{"nakkash":1,"dur":"1s","layers":[{"rect":"1x1"}]}"#,
            Some("layers[0]"),
            r#"e.g. "id":"title""#,
        ),
    ] {
        assert_fails(json, Kind::Missing, path, form);
    }
}

#[test]
fn null_is_never_a_left_out_key() {
    for (json, path, form) in [
        (scene(r#""size":null"#), "size", Size::FORM),
        (scene(r#""bg":null"#), "bg", Color::FORM),
        (scene(r#""fps":null"#), "fps", "a number"),
        (scene(r#""presets":null"#), "presets", PresetsDoc::FORM),
        (
            r#"{"nakkash":1,"dur":null,"layers":[]}"#.to_owned(),
            "dur",
            Time::FORM,
        ),
        (layer(r#""in":null"#), "a.in", Behaviour::FORM),
        (layer(r#""anim":null"#), "a.anim", AnimDoc::FORM),
        (
            r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","text":null}]}"#.to_owned(),
            "a.text",
            "a string",
        ),
    ] {
        assert_fails(&json, Kind::WrongType, Some(path), form);
    }
}

#[test]
fn unknown_keys_list_the_allowed_keys() {
    assert_fails(
        &scene(r#""colour":"x""#),
        Kind::UnknownName,
        Some("colour"),
        &one_of(&SCENE_KEYS),
    );
    let layer_keys: Vec<&str> = crate::layer_keys().collect();
    assert_fails(
        &layer(r#""x":1"#),
        Kind::UnknownName,
        Some("a.x"),
        &one_of(&layer_keys),
    );
}

#[test]
fn wrong_types_name_the_accepted_form() {
    for (json, path, form) in [
        (
            r#"{"nakkash":1,"dur":5,"layers":[]}"#.to_owned(),
            "dur",
            Time::FORM,
        ),
        (scene(r#""size":3"#), "size", Size::FORM),
        (scene(r#""bg":0"#), "bg", Color::FORM),
        (scene(r#""fps":"x""#), "fps", "a number"),
        (scene(r#""fps":true"#), "fps", "a number"),
        (
            r#"{"nakkash":"1","dur":"1s","layers":[]}"#.to_owned(),
            "nakkash",
            "a number",
        ),
        (
            r#"{"nakkash":1,"dur":"1s","layers":{}}"#.to_owned(),
            "layers",
            LayersDoc::FORM,
        ),
        (
            r#"{"nakkash":1,"dur":"1s","layers":[1]}"#.to_owned(),
            "layers[0]",
            LayerDoc::FORM,
        ),
        (
            r#"{"nakkash":1,"dur":"1s","layers":[{"id":3,"rect":"1x1"}]}"#.to_owned(),
            "layers[0].id",
            "a string",
        ),
        (
            r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","text":3}]}"#.to_owned(),
            "a.text",
            "a string",
        ),
        (
            r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":1}]}"#.to_owned(),
            "a.rect",
            RectShape::FORM,
        ),
        (
            r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","text":"x","font":1}]}"#.to_owned(),
            "a.font",
            Font::FORM,
        ),
        (layer(r#""fill":1"#), "a.fill", ValueType::Color.form()),
        (layer(r#""at":1"#), "a.at", Position::FORM),
        (layer(r#""in":true"#), "a.in", Behaviour::FORM),
        (scene(r#""presets":[]"#), "presets", PresetsDoc::FORM),
        (scene(r#""presets":{"a":3}"#), "presets.a", PresetDoc::FORM),
        (layer(r#""anim":[]"#), "a.anim", AnimDoc::FORM),
    ] {
        assert_fails(&json, Kind::WrongType, Some(path), form);
    }
    // A string of the wrong shape is a syntax error, not a type error.
    assert_eq!(
        err(r#"{"nakkash":1,"dur":"5","layers":[]}"#).kind,
        Kind::Syntax
    );
}

#[test]
fn scene_keys_match_the_scene_document() {
    // Every listed key is accepted: whatever else is wrong, it is not unknown.
    for key in SCENE_KEYS {
        let e = scene_from_value(&json!({ key: null })).unwrap_err();
        assert_ne!(e.kind, Kind::UnknownName, "{key}: {e}");
    }
    // An unlisted key is rejected, and the accepted keys are the list.
    let e = scene_from_value(&json!({ "colour": null })).unwrap_err();
    assert_eq!(e.kind, Kind::UnknownName);
    assert_eq!(e.expected.as_deref(), Some(one_of(&SCENE_KEYS).as_str()));
}

#[test]
fn layer_keys_match_the_layer_document() {
    let scene = |layer| json!({"nakkash": 1, "dur": "1s", "layers": [layer]});
    for key in LAYER_KEYS {
        let e = scene_from_value(&scene(json!({ key: null }))).unwrap_err();
        assert_ne!(e.kind, Kind::UnknownName, "{key}: {e}");
    }
    // A property name holds the property's resting value.
    for key in crate::property::property_names() {
        let e = scene_from_value(&scene(json!({ key: null }))).unwrap_err();
        assert_ne!(e.kind, Kind::UnknownName, "{key}: {e}");
    }
    let e = scene_from_value(&scene(json!({ "colour": null }))).unwrap_err();
    assert_eq!(e.kind, Kind::UnknownName);
    let keys: Vec<&str> = crate::layer_keys().collect();
    assert_eq!(e.expected.as_deref(), Some(one_of(&keys).as_str()));
}

/// The accepted form of an unknown key among `keys`, as
/// `Diagnostic::unknown` lists names.
fn one_of(keys: &[&str]) -> String {
    format!("one of {}", keys.join(", "))
}

#[test]
fn a_value_that_reads_like_a_form_stays_a_value() {
    assert_fails(
        &scene(r#""fps":"a, expected b""#),
        Kind::WrongType,
        Some("fps"),
        "a number",
    );
    assert_fails(
        &scene(r#""presets":{"a":{"x":"l, expected q"}}"#),
        Kind::Invalid,
        Some("presets.a.x"),
        Start::form(),
    );
}

#[test]
fn every_serde_shape_maps_to_its_kind() {
    let invalid_value = err(&scene(r#""presets":{"a":{"x":"left"}}"#));
    assert_eq!(invalid_value.kind, Kind::Invalid);
    let short_key = err(&layer(r#""anim":{"x":[[0]]}"#));
    assert_eq!(short_key.kind, Kind::Invalid);
    assert_eq!(short_key.path_text().as_deref(), Some("a.anim.x[0]"));
}

mod never_panics {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn parse_document_any_text(s in ".{0,200}") {
            let _ = parse_document(&s);
        }

        #[test]
        fn parse_document_scene_shaped_text(
            dur in "[0-9.a-z]{0,4}",
            fps in "[-0-9.\"a-z]{0,4}",
            id in "[ -~]{0,6}",
            kv in "[ -~]{0,30}",
        ) {
            let json = format!(
                r#"{{"nakkash":1,"dur":"{dur}","fps":{fps},"layers":[{{"id":"{id}",{kv}}}]}}"#
            );
            let _ = parse_document(&json);
        }
    }
}

#[test]
fn documents_are_objects_not_arrays_of_field_values() {
    // Serde's derived structs would read their fields, in order, from an array.
    let e = scene_from_value(&json!([1, null, null, "1s", null, {}, []])).unwrap_err();
    assert_eq!(e.kind, Kind::WrongType);
    let e =
        scene_from_value(&json!({"nakkash": 1, "dur": "1s", "layers": [["a", "hi"]]})).unwrap_err();
    assert_eq!(
        (e.kind, e.path_text().as_deref(), e.expected.as_deref()),
        (Kind::WrongType, Some("layers[0]"), Some(LayerDoc::FORM))
    );
}

/// Each scene of the compatibility corpus, as `(name, JSON text)`.
fn corpus() -> Vec<(String, String)> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/compat/v1");
    let mut scenes: Vec<_> = std::fs::read_dir(root)
        .expect("the corpus")
        .map(|entry| entry.expect("a corpus entry").path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .map(|path| {
            let text = std::fs::read_to_string(&path).expect("a corpus scene");
            (path.display().to_string(), text)
        })
        .collect();
    scenes.sort();
    assert!(!scenes.is_empty());
    scenes
}

/// `scene` with its version key renamed to `to`, in the same place.
fn with_version_key(scene: &Value, to: &str) -> Value {
    let Value::Object(map) = scene else {
        panic!("a scene object")
    };
    let renamed = map.iter().map(|(k, v)| {
        let k = if k == key::NAKKASH { to } else { k };
        (k.to_owned(), v.clone())
    });
    Value::Object(renamed.collect())
}

#[test]
fn the_old_version_key_reads_every_corpus_scene_as_the_new_one_does() {
    for (name, text) in corpus() {
        let new = parse_document(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(new.deprecations(), [], "{name}");
        let old = Document::from_value(with_version_key(new.raw(), key::MOTION))
            .unwrap_or_else(|e| panic!("{name} under `motion`: {e}"));
        assert_eq!(old.scene(), new.scene(), "{name}");
        assert_eq!(
            old.deprecations(),
            [crate::Deprecation {
                old: key::MOTION,
                new: key::NAKKASH
            }],
            "{name}"
        );
    }
}

#[test]
fn the_deprecation_note_names_both_keys_and_the_decision() {
    let doc = parse_document(r#"{"motion":1,"dur":"1s","layers":[]}"#).unwrap();
    let note = doc.deprecations()[0].to_string();
    assert_eq!(
        note,
        "`motion` is the old name of the scene key `nakkash`, from before the project was renamed; write `nakkash` instead (D73)"
    );
}

#[test]
fn a_scene_may_not_write_the_version_under_both_names() {
    let e = err(r#"{"nakkash":1,"motion":1,"dur":"1s","layers":[]}"#);
    assert_eq!(
        (e.kind, e.path_text().as_deref(), e.expected.as_deref()),
        (Kind::Conflict, Some("motion"), Some("only `nakkash`"))
    );
}

#[test]
fn a_missing_version_asks_for_the_new_name() {
    let e = err(r#"{"dur":"1s","layers":[]}"#);
    assert_eq!(e.message, "missing `nakkash`");
    assert_eq!(e.expected.as_deref(), Some(r#"e.g. "nakkash":1"#));
}

/// The scene a test of required keys starts from: every key a scene and
/// a composition require, and nothing else.
fn least() -> serde_json::Value {
    json!({"nakkash": 1, "dur": "1s", "layers": [{"id": "i", "comp": "c"}],
           "comps": {"c": {"size": "10x10", "dur": "1s", "layers": []}}})
}

#[test]
fn a_scene_of_only_the_required_keys_reads() {
    Document::from_value(least()).unwrap();
}

#[test]
fn every_required_key_is_refused_when_left_out() {
    for key in SCENE_REQUIRED {
        let mut scene = least();
        scene.as_object_mut().unwrap().remove(key);
        let e = Document::from_value(scene).unwrap_err();
        assert_eq!(
            (e.kind, e.message),
            (Kind::Missing, format!("missing `{key}`")),
            "{key}"
        );
    }
    for key in COMP_REQUIRED {
        let mut scene = least();
        scene["comps"]["c"].as_object_mut().unwrap().remove(key);
        let e = Document::from_value(scene).unwrap_err();
        assert_eq!(
            (e.kind, e.message),
            (Kind::Missing, format!("missing `{key}`")),
            "{key}"
        );
    }
}

#[test]
fn every_other_scene_and_composition_key_may_be_left_out() {
    let optional = |keys: &[&str], required: &[&str]| -> Vec<String> {
        keys.iter()
            .filter(|k| !required.contains(k))
            .map(|k| (*k).to_owned())
            .collect()
    };
    assert!(optional(&SCENE_KEYS, &SCENE_REQUIRED).contains(&"size".to_owned()));
    assert!(optional(&COMP_KEYS, &COMP_REQUIRED).contains(&"bg".to_owned()));
    assert!(SCENE_REQUIRED.iter().all(|k| SCENE_KEYS.contains(k)));
    assert!(COMP_REQUIRED.iter().all(|k| COMP_KEYS.contains(k)));
}
