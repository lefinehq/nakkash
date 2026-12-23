//! Unit tests for `src/fcpxml/layers/place.rs`: where a clip's picture sits
//! in a frame of 200 by 100 px, and how it mixes.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::super::tests::{composition, keyed, layers, made, one, stream, whats};
use super::*;
use crate::fcpxml::test_support::File;
use crate::layered::groups;

fn still(layer: &Layer, path: &[&str]) -> Value {
    match stream(layer, path) {
        Some(Stream::Static(value)) => value.clone(),
        other => panic!("{path:?} is {other:?}"),
    }
}

fn transform(layer: &Layer, name: &str) -> Value {
    still(layer, &[groups::TRANSFORM, name])
}

/// The scale of the clip `of` with `inside`.
fn scale(of: &str, inside: &str) -> Value {
    let (layers, _) = layers(&format!(
        "<asset-clip ref=\"{of}\" offset=\"0s\" duration=\"1s\">{inside}</asset-clip>"
    ));
    transform(&layers[0], "ADBE Scale")
}

#[test]
fn a_transform_is_per_cent_of_the_height_from_the_middle() {
    let (layer, notes) = one(
        "<adjust-transform position=\"10 20\" anchor=\"-50 25\" scale=\"2 0.5\" rotation=\"30\"/>",
    );
    assert_eq!(
        transform(&layer, "ADBE Position"),
        Value::Vector3([110.0, 30.0, 0.0])
    );
    assert_eq!(
        transform(&layer, "ADBE Anchor Point"),
        Value::Vector3([0.25, 0.25, 0.0])
    );
    assert_eq!(
        transform(&layer, "ADBE Scale"),
        Value::Vector3([2.0, 0.5, 1.0])
    );
    assert_eq!(transform(&layer, "ADBE Rotate Z"), Value::Number(-30.0));
    assert!(notes.is_empty(), "{notes:?}");
}

/// `still` is 400 by 400 px and `b` 100 by 50.
#[rstest]
#[case::fit("still", "", 0.25)]
#[case::fill("still", "<adjust-conform type=\"fill\"/>", 0.5)]
#[case::small_ones_grow("b", "", 2.0)]
#[case::with_a_scale_of_its_own("b", "<adjust-transform scale=\"0.5 0.5\"/>", 1.0)]
#[case::none(
    "b",
    "<adjust-conform type=\"none\"/><adjust-transform scale=\"3 3\"/>",
    3.0
)]
fn a_picture_is_fitted_before_it_is_scaled(
    #[case] of: &str,
    #[case] inside: &str,
    #[case] by: f64,
) {
    assert_eq!(scale(of, inside), Value::Vector3([by, by, 1.0]));
}

/// The clip's clock is at 2 s when it begins, at 1 s.
#[test]
fn keys_are_on_the_clip_s_clock() {
    let (layer, notes) = one(
        "<adjust-transform><param name=\"rotation\"><keyframeAnimation>\
           <keyframe time=\"2s\" value=\"0\" curve=\"linear\"/>\
           <keyframe time=\"3s\" value=\"90\" curve=\"linear\"/>\
         </keyframeAnimation></param></adjust-transform>",
    );
    assert_eq!(
        keyed(stream(&layer, &[groups::TRANSFORM, "ADBE Rotate Z"])),
        [[1.0, -0.0], [2.0, -90.0]]
    );
    assert!(
        notes.is_empty(),
        "straight keys are as the file has them: {notes:?}"
    );
}

#[test]
fn a_curve_of_our_choice_is_said_once() {
    let eased = "<adjust-transform><param name=\"rotation\"><keyframeAnimation>\
         <keyframe time=\"0s\" value=\"0\"/><keyframe time=\"1s\" value=\"90\"/>\
         </keyframeAnimation></param></adjust-transform>";
    let (_, notes) = layers(&format!(
        "<asset-clip ref=\"b\" offset=\"0s\" duration=\"1s\">{eased}</asset-clip>\
         <asset-clip ref=\"b\" offset=\"1s\" duration=\"1s\">{eased}</asset-clip>"
    ));
    assert_eq!(whats(&notes), [GUESSED]);
}

#[test]
fn a_trim_masks_what_it_cuts() {
    let (layers, _) = layers(
        "<asset-clip ref=\"still\" offset=\"0s\" duration=\"1s\">\
         <adjust-crop mode=\"trim\"><trim-rect left=\"10\" top=\"20\" right=\"30\"/></adjust-crop></asset-clip>",
    );
    let Value::Path(outline) = still(
        &layers[0],
        &["ADBE Mask Parade", "ADBE Mask Atom", "ADBE Mask Shape"],
    ) else {
        panic!("a path");
    };
    let corners: Vec<_> = outline.vertices.iter().map(|vertex| vertex.point).collect();
    assert_eq!(corners, [[0.1, 0.2], [0.7, 0.2], [0.7, 1.0], [0.1, 1.0]]);
}

/// Of a picture of 200 by 100 px, the right half fills the frame's height
/// twice over; what does not fit is cut by the frame.
#[test]
fn what_a_crop_leaves_fills_the_frame() {
    let file = File::of(
        "<asset-clip name=\"cropped\" ref=\"a\" offset=\"0s\" duration=\"1s\" srcEnable=\"video\">\
         <adjust-crop mode=\"crop\"><crop-rect left=\"100\"/></adjust-crop></asset-clip>",
    );
    let (project, _) = made(&file);
    let inner = composition(&project, "cropped");
    assert_eq!((inner.width, inner.height), (200, 100));
    let layer = &inner.layers[0];
    assert_eq!(
        transform(layer, "ADBE Anchor Point"),
        Value::Vector3([0.75, 0.5, 0.0])
    );
    assert_eq!(
        transform(layer, "ADBE Scale"),
        Value::Vector3([2.0, 2.0, 1.0])
    );
}

#[test]
fn a_pan_goes_from_its_first_rect_to_its_second() {
    let file = File::of(
        "<gap offset=\"0s\" duration=\"1s\"/>\
         <asset-clip name=\"panned\" ref=\"a\" offset=\"1s\" duration=\"2s\" srcEnable=\"video\">\
         <adjust-crop mode=\"pan\"><pan-rect left=\"100\" bottom=\"50\"/><pan-rect right=\"100\" bottom=\"50\"/>\
         </adjust-crop></asset-clip>",
    );
    let (project, notes) = made(&file);
    let layer = &composition(&project, "panned").layers[0];
    assert_eq!(
        keyed(stream(layer, &[groups::TRANSFORM, "ADBE Anchor Point"])),
        [[1.0, 0.75], [3.0, 0.25]]
    );
    assert_eq!(whats(&notes), [PANNED]);
}

#[test]
fn corners_are_pulled_from_where_they_are() {
    let (layer, _) = one("<adjust-corners topLeft=\"10 -20\" botRight=\"5 0\"/>");
    let corner = |i: usize| {
        let name = format!("{CORNERS}-{i:04}");
        still(&layer, &["ADBE Effect Parade", CORNERS, name.as_str()])
    };
    assert_eq!(corner(1), Value::Vector2([0.05, 0.2]));
    assert_eq!(corner(2), Value::Vector2([1.0, 0.0]));
    assert_eq!(corner(4), Value::Vector2([1.025, 1.0]));
}

#[rstest]
#[case::number_and_name("4 (Multiply)", BlendMode::Multiply)]
#[case::number("10", BlendMode::Screen)]
#[case::name("multiply", BlendMode::Multiply)]
#[case::number_in_another_language("9 (Aufhellen)", BlendMode::Lighten)]
fn a_blend_mode_reads_by_number_or_name(#[case] mode: &str, #[case] blend: BlendMode) {
    let (layer, notes) = one(&format!("<adjust-blend amount=\"0.5\" mode=\"{mode}\"/>"));
    assert_eq!((layer.blend_mode, notes.len()), (blend, 0));
    assert_eq!(transform(&layer, "ADBE Opacity"), Value::Number(0.5));
}

#[test]
fn an_unknown_blend_mode_is_named() {
    let (_, notes) = one("<adjust-blend mode=\"99 (Odd)\"/>");
    assert_eq!(
        whats(&notes),
        ["the blend mode `99 (Odd)` (drawn as normal)"]
    );
}

/// From 1 s to 3 s, in over half a second and out over one.
#[test]
fn an_opacity_fades_in_and_out() {
    let (layer, notes) = one("<adjust-blend amount=\"0.5\"><param name=\"amount\">\
           <fadeIn type=\"linear\" duration=\"0.5s\"/><fadeOut type=\"linear\" duration=\"1s\"/>\
         </param></adjust-blend>");
    assert_eq!(
        keyed(stream(&layer, &[groups::TRANSFORM, "ADBE Opacity"])),
        [[1.0, 0.0], [1.5, 0.5], [2.0, 0.5], [3.0, 0.0]]
    );
    assert!(notes.is_empty(), "{notes:?}");
    let (_, notes) = one(
        "<adjust-blend><param name=\"amount\"><fadeIn type=\"easeIn\" duration=\"1s\"/></param></adjust-blend>",
    );
    assert_eq!(whats(&notes), [FADED]);
}
