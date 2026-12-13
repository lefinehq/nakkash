//! Unit tests for `src/validate/ride.rs`: a layer that rides an outline
//! ([D158]).
//!
//! [D158]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D158-a-layer-may-ride-an-outline-by-arc-length.md

use rstest::rstest;

use crate::property::Prop;
use crate::shorthand::Along;
use crate::value::Value;
use crate::{Kind, parse_document};

/// A scene whose layers are `layers`.
fn scene(layers: &str) -> String {
    format!(r#"{{"nakkash":1,"dur":"1s","layers":[{layers}]}}"#)
}

/// An orbit (a ring in a group, a fill, and a mask) and a satellite whose
/// other keys are `rider`.
fn orbit(rider: &str) -> String {
    scene(&format!(
        r##"{{"id":"orbit","shapes":[{{"group":[{{"ellipse":[200,200],"id":"ring"}},{{"fill":"#FFFFFF","id":"paint"}}]}}],
             "mask":[{{"mask":"M0,0 L10,0","id":"cut"}}]}},
           {{"id":"sat","rect":"10x10"{rider}}}"##
    ))
}

#[rstest]
#[case::a_shape_item_in_a_group(r#","along":"orbit/ring""#, "ring")]
#[case::a_mask(r#","along":"orbit/cut""#, "cut")]
fn a_ride_is_read(#[case] rider: &str, #[case] item: &str) {
    let doc = parse_document(&orbit(rider)).unwrap();
    let sat = &doc.scene().root.layers[1];
    assert_eq!(
        sat.along,
        Some(Along {
            layer: "orbit".into(),
            item: item.into()
        })
    );
}

#[test]
fn a_rider_rests_on_its_outline() {
    let doc = parse_document(&orbit(r#","along":"orbit/ring","3d":true"#)).unwrap();
    let sat = &doc.scene().root.layers[1];
    let (extent, own) = (
        kurbo::Rect::new(0.0, 0.0, 1920.0, 1080.0),
        kurbo::Rect::ZERO,
    );
    assert_eq!(
        sat.rest(Prop::POSITION, extent, own),
        Value::Point([0.0, 0.0])
    );
    assert_eq!(sat.rest(Prop::Z, extent, own), Value::Number(0.0));
    assert_eq!(
        sat.rest(Prop::ALONG_PROGRESS, extent, own),
        Value::Number(0.0)
    );
    // A written offset is kept.
    let doc = parse_document(&orbit(r#","along":"orbit/ring","position":[0,-12]"#)).unwrap();
    let sat = &doc.scene().root.layers[1];
    assert_eq!(
        sat.rest(Prop::POSITION, extent, own),
        Value::Point([0.0, -12.0])
    );
}

#[rstest]
#[case::not_a_ride(r#","along":"orbit""#, Kind::Syntax, "sat.along")]
#[case::unknown_layer(r#","along":"moon/ring""#, Kind::UnknownName, "sat.along")]
#[case::unknown_item(r#","along":"orbit/halo""#, Kind::UnknownName, "sat.along")]
#[case::a_paint(r#","along":"orbit/paint""#, Kind::Invalid, "sat.along")]
#[case::with_at(
    r#","along":"orbit/ring","at":"center center""#,
    Kind::Conflict,
    "sat.at"
)]
#[case::progress_without_ride(r#","along-progress":0.5"#, Kind::Invalid, "sat.along-progress")]
#[case::progress_keys_without_ride(
    r#","anim":{"along-progress":"0 -> 1 @0-1s"}"#,
    Kind::Invalid,
    "sat.anim.along-progress"
)]
fn a_ride_the_layer_cannot_take_is_refused(
    #[case] rider: &str,
    #[case] kind: Kind,
    #[case] path: &str,
) {
    let error = parse_document(&orbit(rider)).unwrap_err();
    assert_eq!(error.kind, kind);
    assert_eq!(
        error.path.as_ref().map(ToString::to_string).as_deref(),
        Some(path)
    );
    assert!(error.expected.is_some());
}

#[test]
fn an_unknown_outline_lists_the_outlines_of_the_layer() {
    let error = parse_document(&orbit(r#","along":"orbit/halo""#)).unwrap_err();
    let expected = error.expected.unwrap();
    assert!(
        expected.contains("ring") && expected.contains("cut"),
        "{expected}"
    );
    assert!(!expected.contains("paint"), "{expected}");
}

#[rstest]
#[case::its_own_mask(
    r#"{"id":"a","rect":"10x10","mask":[{"mask":"M0,0 L9,0","id":"m"}],"along":"a/m"}"#
)]
#[case::its_child(
    r#"{"id":"a","rect":"10x10","along":"b/p"},{"id":"b","parent":"a","shapes":[{"path":"M0,0 L9,0","id":"p"}]}"#
)]
#[case::each_other(
    r#"{"id":"a","shapes":[{"path":"M0,0 L9,0","id":"p"}],"along":"b/q"},{"id":"b","shapes":[{"path":"M0,0 L9,0","id":"q"}],"along":"a/p"}"#
)]
fn a_ride_that_leads_back_to_its_layer_is_refused(#[case] layers: &str) {
    let error = parse_document(&scene(layers)).unwrap_err();
    assert_eq!(error.kind, Kind::Invalid);
    assert_eq!(
        error.path.as_ref().map(ToString::to_string).as_deref(),
        Some("a.along")
    );
    assert!(error.expected.is_some());
}

#[test]
fn a_ride_through_layers_that_never_lead_back_is_kept() {
    // A rider riding a rider, under a parent that rides too.
    let layers = r#"{"id":"road","shapes":[{"path":"M0,0 L100,0","id":"p"}]},
        {"id":"car","shapes":[{"path":"M0,0 L0,20","id":"aerial"}],"along":"road/p"},
        {"id":"rig","pivot":true,"along":"road/p"},
        {"id":"flag","rect":"4x4","parent":"rig","along":"car/aerial"}"#;
    parse_document(&scene(layers)).unwrap();
}

#[rstest]
#[case::the_rider_hangs_from_a_bone(
    r#"{"id":"track","shapes":[{"path":"M0,0 L9,0","id":"p"}]},{"id":"hand","rect":"4x4","parent":"lower","along":"track/p"}"#
)]
#[case::the_outline_hangs_from_a_bone(
    r#"{"id":"track","parent":"lower","shapes":[{"path":"M0,0 L9,0","id":"p"}]},{"id":"hand","rect":"4x4","along":"track/p"}"#
)]
fn a_ride_placed_by_a_turned_bone_is_refused(#[case] extra: &str) {
    let layers = format!(
        r#"{{"id":"upper","bone":"100","at":"200 200"}},
           {{"id":"lower","bone":"80","parent":"upper","at":"100 0","ik":"goal"}},
           {{"id":"goal","pivot":true,"at":"300 260"}},{extra}"#
    );
    let error = parse_document(&scene(&layers)).unwrap_err();
    assert_eq!(error.kind, Kind::Conflict);
    assert_eq!(
        error.path.as_ref().map(ToString::to_string).as_deref(),
        Some("hand.along")
    );
    assert!(error.expected.is_some());
}

#[test]
fn a_chain_may_reach_for_a_layer_that_rides() {
    let layers = r#"{"id":"track","shapes":[{"path":"M0,0 L90,0","id":"p"}]},
        {"id":"upper","bone":"100","at":"200 200"},
        {"id":"lower","bone":"80","parent":"upper","at":"100 0","ik":"goal"},
        {"id":"goal","pivot":true,"along":"track/p"}"#;
    parse_document(&scene(layers)).unwrap();
}
