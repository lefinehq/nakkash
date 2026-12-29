//! The rules of rolled layers (D462).

use rstest::rstest;

use crate::property::Prop;
use crate::{Kind, Value, parse_document};

fn scene(layer: &str) -> crate::Result<crate::Document> {
    parse_document(&format!(
        r#"{{"nakkash":1,"dur":"1s","layers":[{{"id":"a",{layer}}}]}}"#
    ))
}

#[test]
fn a_3d_box_is_rolled_and_may_turn_as_it_is() {
    let made = scene(r#""rect":"80x20","3d":true,"roll":180,"anim":{"roll":"0 -> 180 @0-1s"}"#);
    let layer = made.unwrap().scene().root.layers[0].clone();
    assert_eq!(layer.value(Prop::ROLL), Some(Value::Number(180.0)));
}

#[rstest]
#[case::flat(r#""rect":"80x20","roll":90"#, Kind::Invalid, "a.roll")]
#[case::no_box(r#""text":"Hi","3d":true,"roll":90"#, Kind::Invalid, "a.roll")]
#[case::by_its_keys(
    r#""rect":"8x2","anim":{"roll":"0 -> 9 @0-1s"}"#,
    Kind::Invalid,
    "anim.roll"
)]
#[case::a_solid(
    r#""rect":"8x2","3d":true,"extrude":4,"roll":90"#,
    Kind::Invalid,
    "a.roll"
)]
#[case::too_far(r#""rect":"8x2","3d":true,"roll":400"#, Kind::OutOfRange, "a.roll")]
fn what_cannot_be_rolled_is_refused(#[case] layer: &str, #[case] kind: Kind, #[case] at: &str) {
    let error = scene(layer).unwrap_err();
    let path = error.path_text().unwrap_or_default();
    assert_eq!(error.kind, kind, "{}", error.message);
    assert!(path.ends_with(at), "at {path}, {}", error.message);
}
