//! Unit tests for `src/validate/finish.rs` and the `finish` list of a
//! layer ([D99]): read through the item registry as `fx` and `mask` are,
//! and refused on a layer that draws nothing of its own.
//!
//! [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md

use crate::item::{Role, props};
use crate::{Diagnostic, Item, Kind, Value, parse_document};

/// The scene of one layer, `{"id":"a",<layer>}`, read.
fn scene(layer: &str) -> crate::Result<crate::Document> {
    parse_document(&format!(
        r#"{{"nakkash":1,"dur":"1s","layers":[{{"id":"a",{layer}}}]}}"#
    ))
}

/// The finish of the one rect layer of a scene whose `finish` holds `items`.
fn finish(items: &str) -> crate::Result<Vec<Item>> {
    scene(&format!(r#""rect":"100x100","finish":[{items}]"#))
        .map(|doc| doc.scene().root.layers[0].finish.clone())
}

/// The error of a finish that does not read, with where it points.
fn refused(items: &str) -> (Kind, String) {
    let error = finish(items).unwrap_err();
    (error.kind, error.path_text().unwrap_or_default())
}

#[test]
fn an_overlay_holds_its_colour_and_rests_at_full_opacity_by_normal() {
    let finish = finish(r##"{"overlay":"#00FFFF"}"##).unwrap();
    let overlay = &finish[0];
    assert_eq!(overlay.kind.name, "overlay");
    assert_eq!(overlay.kind.role, Role::Over);
    assert_eq!(
        overlay.values,
        [(props::OVERLAY_COLOR, Value::Color([0.0, 1.0, 1.0, 1.0]))]
    );
    assert_eq!(overlay.rest(props::OVERLAY_OPACITY), Value::Number(1.0));
    assert_eq!(overlay.setting("mode"), "normal");
}

#[test]
fn a_shadow_holds_its_distance_and_rests_at_the_originals_defaults() {
    let finish = finish(r#"{"shadow":12,"size":24}"#).unwrap();
    let shadow = &finish[0];
    assert_eq!(shadow.kind.role, Role::Under);
    assert_eq!(
        shadow.values,
        [
            (props::SHADOW_DISTANCE, Value::Number(12.0)),
            (props::SHADOW_SIZE, Value::Number(24.0)),
        ]
    );
    let rests = [
        (props::SHADOW_COLOR, Value::Color([0.0, 0.0, 0.0, 1.0])),
        (props::SHADOW_OPACITY, Value::Number(0.75)),
        (props::SHADOW_DIRECTION, Value::Number(150.0)),
        (props::SHADOW_SPREAD, Value::Number(0.0)),
        (props::SHADOW_NOISE, Value::Number(0.0)),
    ];
    for (prop, rest) in rests {
        assert_eq!(shadow.rest(prop), rest, "{}", prop.name());
    }
    assert_eq!(
        (shadow.setting("mode"), shadow.setting("knockout")),
        ("multiply", "on")
    );
}

#[test]
fn every_key_and_setting_reads_in_the_designs_example() {
    let finish = finish(
        r##"{"overlay":"#ffffff","opacity":0.5,"mode":"screen","id":"tint"},
            {"shadow":5,"direction":-30,"size":15,"color":"#000","opacity":0.45,"spread":0.2,
             "noise":0.02,"mode":"normal","knockout":"off","hidden":true}"##,
    )
    .unwrap();
    let (overlay, shadow) = (&finish[0], &finish[1]);
    assert_eq!(overlay.id.as_deref(), Some("tint"));
    assert_eq!(overlay.rest(props::OVERLAY_OPACITY), Value::Number(0.5));
    assert_eq!(overlay.setting("mode"), "screen");
    assert!(shadow.hidden);
    assert_eq!(shadow.rest(props::SHADOW_DIRECTION), Value::Number(-30.0));
    assert_eq!(shadow.rest(props::SHADOW_SPREAD), Value::Number(0.2));
    assert_eq!(shadow.rest(props::SHADOW_NOISE), Value::Number(0.02));
    assert_eq!(
        (shadow.setting("mode"), shadow.setting("knockout")),
        ("normal", "off")
    );
}

#[test]
fn a_finish_keys_its_properties_as_any_item_does() {
    let finish =
        finish(r#"{"shadow":5,"anim":{"distance":"0 -> 30 @0-10f","opacity":"0 -> 1 @0-5f"}}"#)
            .unwrap();
    let props: Vec<_> = finish[0].anim.iter().map(|t| t.target.prop).collect();
    assert_eq!(props, [props::SHADOW_DISTANCE, props::SHADOW_OPACITY]);
}

#[test]
fn values_out_of_their_range_are_refused_where_they_are_written() {
    let cases = [
        (
            r##"{"overlay":"#fff","opacity":1.5}"##,
            "a.finish[0].opacity",
        ),
        (r#"{"shadow":-1}"#, "a.finish[0].shadow"),
        (r#"{"shadow":5,"size":4001}"#, "a.finish[0].size"),
        (r#"{"shadow":5,"spread":2}"#, "a.finish[0].spread"),
        (r#"{"shadow":5,"noise":-0.1}"#, "a.finish[0].noise"),
        (
            r#"{"shadow":5,"anim":{"opacity":"0 -> 2 @0-5f"}}"#,
            "a.finish[0].anim.opacity",
        ),
    ];
    for (items, at) in cases {
        let (kind, path) = refused(items);
        assert_eq!(kind, Kind::OutOfRange, "{items}");
        assert!(path.starts_with(at), "{items}: {path}");
    }
}

#[test]
fn unknown_kinds_keys_and_choices_are_refused_with_what_is_known() {
    let kind = finish(r#"{"glow":10}"#).unwrap_err();
    assert_eq!(kind.path_text().as_deref(), Some("a.finish[0]"));
    assert_eq!(kind.kind, Kind::Missing, "{kind}");
    let expected = kind.expected.as_deref().unwrap_or_default();
    assert!(
        expected.contains("overlay") && expected.contains("shadow"),
        "{expected}"
    );
    // A key of another kind is not a key of this one.
    assert_eq!(
        refused(r##"{"overlay":"#fff","knockout":"off"}"##),
        (Kind::UnknownName, "a.finish[0].knockout".to_owned())
    );
    assert_eq!(
        refused(r#"{"shadow":5,"blur":3}"#),
        (Kind::UnknownName, "a.finish[0].blur".to_owned())
    );
    assert_eq!(
        refused(r#"{"shadow":5,"mode":"glow"}"#).1,
        "a.finish[0].mode"
    );
    assert_eq!(
        refused(r#"{"shadow":5,"knockout":"maybe"}"#).1,
        "a.finish[0].knockout"
    );
    // An effect is not a finish, nor a finish an effect.
    assert!(finish(r#"{"drop-shadow":5}"#).is_err());
    assert!(scene(r#""rect":"10x10","fx":[{"shadow":5}]"#).is_err());
}

#[test]
fn the_finishes_of_a_layer_have_their_own_ids() {
    assert_eq!(
        refused(r#"{"shadow":5,"id":"lift"},{"shadow":9,"id":"lift"}"#).1,
        "a.finish[1].id"
    );
    // An effect and a finish are different lists, so they may share an id.
    let doc = scene(
        r##""rect":"10x10","fx":[{"fill":"#fff","id":"x"}],"finish":[{"shadow":5,"id":"x"}]"##,
    );
    assert!(doc.is_ok(), "{doc:?}");
}

/// A layer with an empty `finish` is the layer without one: nothing a
/// scene draws or means changes.
#[test]
fn an_empty_finish_is_no_finish() {
    let without = scene(r#""rect":"10x10""#).unwrap();
    let empty = scene(r#""rect":"10x10","finish":[]"#).unwrap();
    assert_eq!(empty.scene(), without.scene());
    assert!(without.scene().root.layers[0].finish.is_empty());
}

/// A finish lands where its layer draws: a layer that draws nothing of its
/// own has nowhere for it to land.
#[test]
fn a_layer_that_draws_nothing_of_its_own_takes_no_finish() {
    let shadow = r#""finish":[{"shadow":5}]"#;
    let cases = [
        format!(r##""rect":"10x10","adjust":true,"fx":[{{"fill":"#fff"}}],{shadow}"##),
        format!(r##""fx":[{{"fill":"#fff"}}],{shadow}"##),
        format!(r#""pivot":true,{shadow}"#),
        format!(r#""camera":true,{shadow}"#),
        format!(r#""audio":"tick.wav",{shadow}"#),
    ];
    for layer in cases {
        let error: Diagnostic = scene(&layer).unwrap_err();
        assert_eq!(error.kind, Kind::Conflict, "{layer}: {error}");
        assert_eq!(error.path_text().as_deref(), Some("a.finish"), "{layer}");
        assert!(error.expected.is_some(), "{layer}");
    }
    // An empty list asks for nothing, so it is allowed anywhere.
    assert!(scene(r##""fx":[{"fill":"#fff"}],"finish":[]"##).is_ok());
}

#[test]
fn every_layer_that_draws_takes_a_finish() {
    let shadow = r#""finish":[{"shadow":5}]"#;
    for content in [
        r#""rect":"10x10""#,
        r#""text":"Hi""#,
        r##""shapes":[{"rect":[10,10]},{"fill":"#fff"}]"##,
        r#""image":null,"box":[10,10]"#,
        r#""video":null,"box":[10,10]"#,
    ] {
        let doc = scene(&format!("{content},{shadow}"));
        assert!(doc.is_ok(), "{content}: {doc:?}");
    }
}

#[test]
fn a_finish_track_hears_only_a_layer_that_plays() {
    let json = r#"{"nakkash":1,"dur":"1s","layers":[
        {"id":"box","rect":"10x10"},
        {"id":"a","rect":"10x10","finish":[{"shadow":5,"anim":{"opacity":"0 -> 1 @level box"}}]}]}"#;
    let error = parse_document(json).unwrap_err();
    assert_eq!(error.kind, Kind::Conflict, "{error}");
    assert!(
        error
            .path_text()
            .is_some_and(|p| p.starts_with("a.finish[0].anim.opacity")),
        "{error}"
    );
}
