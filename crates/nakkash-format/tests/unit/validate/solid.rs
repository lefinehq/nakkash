//! The rules of solids (D161).

use crate::property::Prop;
use crate::solid::BEVEL_SHAPES;
use crate::{Kind, Layer, Value, parse_document};

fn scene(layer: &str) -> crate::Result<crate::Document> {
    parse_document(&format!(
        r#"{{"nakkash":1,"dur":"1s","layers":[{{"id":"a",{layer}}}]}}"#
    ))
}

fn layer(layer: &str) -> Layer {
    scene(layer).unwrap().scene().root.layers[0].clone()
}

fn refused(layer: &str) -> (Kind, String, String) {
    let error = scene(layer).unwrap_err();
    (
        error.kind,
        error.path_text().unwrap_or_default(),
        error.message.clone(),
    )
}

#[test]
fn a_3d_rect_or_shapes_layer_is_extruded_with_a_bevel_and_sides() {
    let slab = layer(
        r##""rect":"300x120 r24","3d":true,"extrude":60,"bevel":6,"bevel-shape":"flat","side":"#1A1D58""##,
    );
    assert_eq!(slab.value(Prop::EXTRUDE), Some(Value::Number(60.0)));
    assert_eq!(slab.value(Prop::BEVEL), Some(Value::Number(6.0)));
    assert!(slab.value(Prop::SIDE).is_some());
    assert_eq!(slab.bevel_shape.name, "flat");
    let shapes = layer(
        r##""shapes":[{"ellipse":[80,80]},{"fill":"#FF0000"}],"3d":true,"anim":{"extrude":"0 -> 40 @0-1s"}"##,
    );
    assert_eq!(shapes.bevel_shape, &BEVEL_SHAPES[0]);
    assert_eq!(shapes.anim[0].target.prop, Prop::EXTRUDE);
}

#[test]
fn a_layer_with_no_solid_row_is_a_plane_with_the_first_bevel_shape() {
    let plane = layer(r#""rect":"10x10","3d":true"#);
    assert_eq!(plane.value(Prop::EXTRUDE), None);
    assert_eq!(plane.bevel_shape.name, "round");
}

#[test]
fn a_solid_refuses_what_it_has_no_outline_or_depth_for() {
    let cases = [
        (r#""text":"Hi","extrude":10"#, Kind::Invalid, "a.extrude"),
        (r#""sphere":40,"extrude":10"#, Kind::Invalid, "a.extrude"),
        (r#""rect":"10x10","extrude":10"#, Kind::Invalid, "a.extrude"),
        (
            r#""rect":"10x10","anim":{"bevel":"0 -> 2 @0-1s"}"#,
            Kind::Invalid,
            "anim.bevel",
        ),
        (
            r#""rect":"10x10","3d":true,"bevel":2"#,
            Kind::Conflict,
            "a.bevel",
        ),
        (
            r#""rect":"10x10","3d":true,"extrude":4,"bevel-shape":"flat""#,
            Kind::Conflict,
            "a.bevel-shape",
        ),
        (
            r#""rect":"10x10","3d":true,"bevel-shape":"flat""#,
            Kind::Conflict,
            "a.bevel-shape",
        ),
        (
            r#""rect":"10x10","3d":true,"extrude":4,"bevel":1,"bevel-shape":"ogee""#,
            Kind::UnknownName,
            "a.bevel-shape",
        ),
        (
            r#""rect":"10x10","3d":true,"extrude":4,"mask":[{"mask":"M0,0 L10,0 L10,10 Z"}]"#,
            Kind::Invalid,
            "a.mask",
        ),
        (
            r##""rect":"10x10","3d":true,"extrude":4,"finish":[{"overlay":"#00FFFF"}]"##,
            Kind::Invalid,
            "a.finish",
        ),
        (
            r#""rect":"10x10","3d":true,"extrude":-1"#,
            Kind::OutOfRange,
            "a.extrude",
        ),
        (
            r#""shapes":[],"3d":true,"extrude":4,"collapse":true"#,
            Kind::Invalid,
            "a.collapse",
        ),
    ];
    for (layer, kind, at) in cases {
        let (got, path, message) = refused(layer);
        assert_eq!(got, kind, "{layer}: {message}");
        assert!(path.ends_with(at), "{layer}: at {path}, {message}");
    }
}

#[test]
fn letters_are_a_solid_with_a_bevel_outward_and_one_behind() {
    let word = layer(
        r#""text":"Hi","3d":true,"extrude":40,"bevel-out":4,"bevel-depth":6,"bevel-back":3,"bevel-shape":"flat""#,
    );
    assert_eq!(word.value(Prop::BEVEL_OUT), Some(Value::Number(4.0)));
    assert_eq!(word.value(Prop::BEVEL_DEPTH), Some(Value::Number(6.0)));
    assert_eq!(word.value(Prop::BEVEL_BACK), Some(Value::Number(3.0)));
}
