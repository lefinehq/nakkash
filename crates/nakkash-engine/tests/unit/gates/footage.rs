//! Unit tests for `src/gates/footage.rs`, on the test clip of the video
//! crate: 32 by 16 px, ten frames at 10 a second.

use super::*;
use rstest::rstest;

const CLIP: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../nakkash-video/tests/fixtures/rgb.mov"
);

/// The lines the gates print of a scene 2 s long at 10 frames a second,
/// whose `layers` name the clip as `CLIP`, 200 by 200 px, with `more` keys
/// of the scene.
fn lines_with(layers: &str, more: &str) -> Vec<String> {
    let json = format!(
        r##"{{"nakkash":1,"size":"200x200","fps":10,"dur":"2s","bg":"#000000"{more},"layers":[{layers}]}}"##
    )
    .replace("CLIP", &CLIP.replace('\\', "/"));
    let session: Session = json.parse().expect("a scene");
    let report = session.gates().expect("the gates");
    report.violations.iter().map(ToString::to_string).collect()
}

fn lines(layers: &str) -> Vec<String> {
    lines_with(layers, "")
}

#[rstest]
#[case::longer_than_its_clip(r#""box":[32,16]"#, &["W no_frame v 10-19f 1s >0"])]
#[case::cut_to_its_clip(r#""box":[32,16],"span":"0-10f""#, &[])]
#[case::slowed_to_its_span(r#""box":[32,16],"stretch":2"#, &[])]
#[case::on_purpose(r#""box":[32,16],"check":{"no_frame":"intended"}"#, &[])]
#[case::never_seen(r#""box":[32,16],"opacity":0"#, &[])]
#[case::off_the_canvas(r#""box":[32,16],"at":"500 100""#, &[])]
fn a_layer_that_outlasts_its_clip_is_reported_where_it_is_empty(
    #[case] keys: &str,
    #[case] expected: &[&str],
) {
    assert_eq!(
        lines(&format!(r#"{{"id":"v","video":"CLIP",{keys}}}"#)),
        expected
    );
}

#[rstest]
#[case::its_own_size(r#""box":[32,16]"#, &[])]
#[case::twice(r#""box":[64,32]"#, &[])]
#[case::three_times(r#""box":[96,48]"#, &["W upscale v 0-9f 3x >2"])]
#[case::one_way_only(r#""box":[32,48]"#, &["W upscale v 0-9f 3x >2"])]
#[case::covering(r#""box":[48,48],"fit":"cover""#, &["W upscale v 0-9f 3x >2"])]
#[case::contained(r#""box":[48,48],"fit":"contain""#, &[])]
#[case::turned(r#""box":[96,48],"rotate":30"#, &["W upscale v 0-9f 3x >2"])]
#[case::on_purpose(r#""box":[96,48],"check":{"upscale":"intended"}"#, &[])]
fn a_clip_drawn_far_above_its_size_is_reported(#[case] keys: &str, #[case] expected: &[&str]) {
    assert_eq!(
        lines(&format!(
            r#"{{"id":"v","video":"CLIP","span":"0-10f",{keys}}}"#
        )),
        expected
    );
}

#[test]
fn a_push_in_warns_only_while_it_is_past_the_limit() {
    let found = lines(
        r#"{"id":"in","pivot":true,"at":"100 100","anim":{"scale":[["0f",1],["8f",3]]}},
           {"id":"v","video":"CLIP","box":[32,16],"parent":"in","span":"0-10f"}"#,
    );
    // Linear from 1 at 0f to 3 at 8f: past 2 from 5f on.
    assert_eq!(found, ["W upscale v 5-9f 3x >2"]);
}

#[test]
fn a_composition_around_a_clip_scales_it_too() {
    let found = lines_with(
        r#"{"id":"card","comp":"card","scale":3,"at":"100 100","span":"0-10f"}"#,
        r#","comps":{"card":{"size":"32x16","dur":"2s","layers":[{"id":"v","video":"CLIP","box":[32,16],"at":"16 8"}]}}"#,
    );
    assert_eq!(found, ["W upscale card/v 0-9f 3x >2"]);
}

#[test]
fn the_largest_stretch_is_the_larger_singular_value() {
    let turn = DMat2::from_angle(0.7);
    let m = turn * DMat2::from_diagonal(DVec2::new(3.0, 0.5)) * DMat2::from_angle(-1.2);
    assert!((largest_stretch(m) - 3.0).abs() < 1e-12);
}

#[test]
fn a_projection_stretches_more_what_is_nearer() {
    // A plane whose depth halves by x = 100.
    let plane = DMat3::from_cols_array(&[1.0, 0.0, -0.005, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
    let near = largest_stretch(slope(plane, DVec2::new(100.0, 0.0)));
    assert!((near - 4.0).abs() < 1e-9, "{near}");
    assert_eq!(slope(plane, DVec2::new(300.0, 0.0)), DMat2::ZERO);
}

/// Ten layers in a composition, each showing the clip three times its size
/// for one frame, the first `intended` of them on purpose.
fn flipbook(intended: usize) -> Vec<String> {
    let pictures: Vec<String> = (0..10)
        .map(|i| {
            let check = match i < intended {
                true => r#","check":{"upscale":"intended"}"#,
                false => "",
            };
            let to = i + 1;
            format!(
                r#"{{"id":"p{i}","video":"CLIP","box":[96,48],"at":"48 24","span":"{i}f-{to}f"{check}}}"#
            )
        })
        .collect();
    lines_with(
        r#"{"id":"book","comp":"book","at":"100 100"}"#,
        &format!(
            r#","comps":{{"book":{{"size":"96x48","dur":"2s","layers":[{}]}}}}"#,
            pictures.join(",")
        ),
    )
}

#[test]
fn many_layers_of_one_composition_are_told_once() {
    assert_eq!(flipbook(0), ["W upscale book 0-9f 3x >2"]);
    assert_eq!(flipbook(5), ["W upscale book 5-9f 3x >2"]);
    // Three are named one by one, and none when all are meant.
    assert_eq!(
        flipbook(7),
        [
            "W upscale book/p7 7-7f 3x >2",
            "W upscale book/p8 8-8f 3x >2",
            "W upscale book/p9 9-9f 3x >2",
        ]
    );
    assert!(flipbook(10).is_empty());
}
