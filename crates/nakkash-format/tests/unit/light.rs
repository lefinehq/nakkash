//! Unit tests for `src/light.rs` and `src/validate/light.rs`: lights and
//! the material of the layers they shade ([D159]).
//!
//! [D159]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D159-lights-are-layers-that-shade-3d-planes-px-by-px.md

use rstest::rstest;

use super::*;
use crate::{Content, Kind, LightContent, parse_document};

/// A scene whose layers are `layers`.
fn scene(layers: &str) -> String {
    format!(r#"{{"nakkash":1,"dur":"1s","layers":[{layers}]}}"#)
}

/// The content of the first layer of a scene of `layers`.
fn content(layers: &str) -> Content {
    let doc = parse_document(&scene(layers)).unwrap();
    doc.scene().root.layers[0].content.clone()
}

#[test]
fn every_kind_takes_colour_and_intensity_and_only_light_rows() {
    let light_only: Vec<&str> = light_only().collect();
    for kind in &LIGHT_KINDS {
        assert!(kind.takes("color") && kind.takes("intensity"), "{kind:?}");
        for name in kind.takes {
            let aim = Prop::AIM.iter().any(|p| p.name() == *name);
            assert!(light_only.contains(name) || aim, "{kind:?} takes `{name}`");
        }
        assert!(!kind.doc.is_empty());
    }
    // Every light-only name applies to some kind.
    for name in light_only {
        assert!(LIGHT_KINDS.iter().any(|k| k.takes(name)), "{name}");
    }
}

#[test]
fn names_are_unique_and_the_first_falloff_is_none() {
    let kinds: Vec<&str> = light_kind_names().collect();
    assert_eq!(kinds, ["ambient", "directional", "point", "spot"]);
    let falloffs: Vec<&str> = falloff_names().collect();
    assert_eq!(
        falloffs,
        ["none", "smooth", "inverse-square", "inverse", "square-law"]
    );
    assert_eq!(falloff("smooth").map(|f| f.name), Some("smooth"));
    assert!(light_kind("sun").is_none());
}

#[rstest]
#[case::ambient(
    r#"{"id":"fill","light":"ambient","intensity":0.35}"#,
    "ambient",
    "none",
    false
)]
#[case::directional_aimed(
    r#"{"id":"key","light":"directional","position":[400,-600],"z":-900,"target":[800,500]}"#,
    "directional",
    "none",
    true
)]
#[case::aimed_by_a_track(
    r#"{"id":"key","light":"spot","anim":{"target-z":[[0,0],[1,100]]}}"#,
    "spot",
    "none",
    true
)]
#[case::point_with_falloff(
    r#"{"id":"site","light":"point","falloff":"inverse-square","radius":600}"#,
    "point",
    "inverse-square",
    false
)]
fn a_light_is_read(
    #[case] layer: &str,
    #[case] kind: &str,
    #[case] falloff: &str,
    #[case] aim: bool,
) {
    let Content::Light(LightContent {
        kind: k,
        falloff: f,
        aim: a,
    }) = content(layer)
    else {
        panic!("a light");
    };
    assert_eq!((k.name, f.name, a), (kind, falloff, aim));
}

#[test]
fn a_light_is_always_3d_and_a_lit_layer_takes_its_material() {
    let doc = parse_document(&scene(
        r#"{"id":"key","light":"directional"},
           {"id":"slab","rect":"300x200","3d":true,"diffuse":0.8,"specular":0.5,"bands":3,
            "anim":{"rim":[[0,0],[1,0.6]]}}"#,
    ))
    .unwrap();
    let layers = &doc.scene().root.layers;
    assert!(layers[0].three_d);
    assert_eq!(
        layers[1].value(Prop::BANDS),
        Some(crate::Value::Number(3.0))
    );
}

#[rstest]
#[case::unknown_kind(r#"{"id":"k","light":"sun"}"#, Kind::UnknownName, "k.light")]
#[case::unknown_falloff(
    r#"{"id":"k","light":"point","falloff":"linear"}"#,
    Kind::UnknownName,
    "k.falloff"
)]
#[case::falloff_on_a_directional(
    r#"{"id":"k","light":"directional","falloff":"smooth"}"#,
    Kind::Invalid,
    "k.falloff"
)]
#[case::cone_on_a_point(r#"{"id":"k","light":"point","cone":30}"#, Kind::Invalid, "k.cone")]
#[case::target_on_a_point(
    r#"{"id":"k","light":"point","target":[0,0]}"#,
    Kind::Invalid,
    "k.target"
)]
#[case::radius_animated_on_ambient(
    r#"{"id":"k","light":"ambient","anim":{"radius":[[0,100],[1,200]]}}"#,
    Kind::Invalid,
    "k.anim.radius"
)]
#[case::zoom_on_a_light(r#"{"id":"k","light":"spot","zoom":900}"#, Kind::Invalid, "k.zoom")]
#[case::flat_light(r#"{"id":"k","light":"ambient","3d":false}"#, Kind::Conflict, "k.3d")]
#[case::material_on_a_light(
    r#"{"id":"k","light":"point","diffuse":0.5}"#,
    Kind::Invalid,
    "k.diffuse"
)]
#[case::light_row_on_a_plane(
    r#"{"id":"k","rect":"10x10","3d":true,"intensity":2}"#,
    Kind::Invalid,
    "k.intensity"
)]
#[case::material_on_a_flat_layer(
    r#"{"id":"k","rect":"10x10","specular":1}"#,
    Kind::Invalid,
    "k.specular"
)]
#[case::material_animated_on_a_flat_layer(
    r#"{"id":"k","rect":"10x10","anim":{"bands":[[0,0],[1,3]]}}"#,
    Kind::Invalid,
    "k.anim.bands"
)]
#[case::material_on_a_camera(r#"{"id":"k","camera":true,"rim":1}"#, Kind::Invalid, "k.rim")]
#[case::falloff_on_a_rect(
    r#"{"id":"k","rect":"10x10","falloff":"smooth"}"#,
    Kind::Conflict,
    "k.falloff"
)]
#[case::a_light_draws_nothing_to_finish(
    r#"{"id":"k","light":"ambient","finish":[{"shadow":12}]}"#,
    Kind::Conflict,
    "k.finish"
)]
fn a_misplaced_row_is_refused(#[case] layer: &str, #[case] kind: Kind, #[case] path: &str) {
    let error = parse_document(&scene(layer)).unwrap_err();
    assert_eq!(error.kind, kind, "{error}");
    assert_eq!(
        error.path.as_ref().map(ToString::to_string).as_deref(),
        Some(path),
        "{error}"
    );
    assert!(error.expected.is_some(), "{error}");
}

#[test]
fn a_refused_row_names_the_kinds_that_take_it() {
    let error = parse_document(&scene(r#"{"id":"k","light":"point","cone":30}"#)).unwrap_err();
    assert_eq!(error.expected.as_deref(), Some("`cone` on a `spot` light"));
    let error =
        parse_document(&scene(r#"{"id":"k","light":"ambient","target":[0,0]}"#)).unwrap_err();
    assert_eq!(
        error.expected.as_deref(),
        Some("`target` on a `directional` or `spot` light")
    );
}
