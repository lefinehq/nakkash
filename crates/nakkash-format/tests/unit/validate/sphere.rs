//! Unit tests for `src/validate/sphere.rs`: a sphere's radius, its rows
//! and the keys it refuses ([D160]).
//!
//! [D160]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D160-a-sphere-is-a-3d-layer-drawn-exactly-per-px.md

use crate::property::Prop;
use crate::{Content, Kind, Layer, Value, parse_document};

/// The scene of one layer, `{"id":"a",<layer>}`, read.
fn scene(layer: &str) -> crate::Result<crate::Document> {
    parse_document(&format!(
        r#"{{"nakkash":1,"dur":"1s","layers":[{{"id":"a",{layer}}}]}}"#
    ))
}

fn layer(layer: &str) -> Layer {
    scene(layer).unwrap().scene().root.layers[0].clone()
}

/// The error of a layer that does not read: its kind, where it points and
/// its message.
fn refused(layer: &str) -> (Kind, String, String) {
    let error = scene(layer).unwrap_err();
    (
        error.kind,
        error.path_text().unwrap_or_default(),
        error.message.clone(),
    )
}

#[test]
fn a_sphere_is_3d_and_rests_its_radius_row_at_its_sphere() {
    let sphere = layer(r##""sphere":120,"color":"#3A3EA6","rim":0.7,"bands":3"##);
    assert_eq!(sphere.content, Content::Sphere);
    assert!(sphere.three_d);
    assert_eq!(sphere.value(Prop::RADIUS), Some(Value::Number(120.0)));
    assert_eq!(
        sphere.value(Prop::COLOR).and_then(|c| c.as_color()),
        Some([
            0x3A as f64 / 255.0,
            0x3E as f64 / 255.0,
            0xA6 as f64 / 255.0,
            1.0
        ])
    );
}

#[test]
fn a_sphere_animates_its_radius_and_colour() {
    let sphere = layer(
        r##""sphere":40,"anim":{"radius":"40 -> 60 @0-1s","color":"#FFFFFF -> #FF0000 @0-1s"}"##,
    );
    let animated: Vec<Prop> = sphere.anim.iter().map(|t| t.target.prop).collect();
    assert_eq!(animated, [Prop::RADIUS, Prop::COLOR]);
}

#[test]
fn a_sphere_refuses_what_it_has_no_plane_or_light_for() {
    let cases = [
        (r#""sphere":0"#, Kind::Invalid, "a.sphere"),
        (r#""sphere":40,"radius":50"#, Kind::Conflict, "a.radius"),
        (r#""sphere":40,"3d":false"#, Kind::Conflict, "a.3d"),
        (
            r#""sphere":40,"mask":[{"mask":"M0,0 L10,0 L10,10 Z"}]"#,
            Kind::Invalid,
            "a.mask",
        ),
        (
            r##""sphere":40,"finish":[{"overlay":"#00FFFF"}]"##,
            Kind::Invalid,
            "a.finish",
        ),
        (r#""sphere":40,"intensity":2"#, Kind::Invalid, "a.intensity"),
        (r#""sphere":40,"rect":"10x10""#, Kind::Conflict, ""),
    ];
    for (layer, kind, at) in cases {
        let (got, path, message) = refused(layer);
        assert_eq!(got, kind, "{layer}: {message}");
        if !at.is_empty() {
            assert!(path.ends_with(at), "{layer}: at {path}, {message}");
        }
    }
}

#[test]
fn only_a_sphere_or_a_light_takes_colour_and_radius() {
    let (kind, path, _) = refused(r##""rect":"10x10","3d":true,"color":"#FF0000""##);
    assert_eq!(kind, Kind::Invalid);
    assert!(path.ends_with("a.color"), "{path}");
}

#[test]
fn only_a_sphere_is_swept() {
    let read = |layer: &str| {
        crate::parse_document(&format!(r#"{{"nakkash":1,"dur":"5s","layers":[{layer}]}}"#))
            .map(|_| ())
    };
    read(r#"{"id":"a","sphere":40,"sweep-start":180,"anim":{"sweep-end":"360 -> 200 @0-1s"}}"#)
        .unwrap();
    let still = read(r#"{"id":"a","rect":"4x4","3d":true,"sweep-start":180}"#).unwrap_err();
    assert_eq!(still.kind, crate::Kind::Invalid);
    assert!(
        still.message.contains("`a` is no sphere"),
        "{}",
        still.message
    );
    let moves = r#"{"id":"a","rect":"4x4","3d":true,"anim":{"sweep-end":"0 -> 9 @0-1s"}}"#;
    assert!(read(moves).is_err());
}
