//! Planted defects ([D59] calibration): one scene per check rule, each with
//! one defect a motion designer would fix, trips its rule and no other.
//!
//! [D59]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D059-craft-lint-measures-motion-from-the-scene-and-reports.md

use std::collections::BTreeSet;
use std::str::FromStr;

use nakkash_engine::Session;
use rstest::rstest;

/// The rules `layers`, in a 2 s 1080p scene on black, trip: the scene's
/// rules and the pixel gates, as `nakkash check` runs them.
fn tripped(layers: &str) -> BTreeSet<String> {
    let json = format!(
        r##"{{"nakkash":1,"size":"1080p","fps":30,"dur":"2s","bg":"#000000","layers":[{layers}]}}"##
    );
    let session = Session::from_str(&json).expect("scene");
    let mut report = session.check().expect("check");
    report.join(session.gates().expect("gates"));
    report
        .violations
        .iter()
        .map(|v| v.code.to_string())
        .collect()
}

/// `n` cards, one above another, sliding right together with an ease, no
/// faster than 10 px a frame.
fn sliding(n: usize) -> String {
    (0..n)
        .map(|i| {
            format!(
                r##"{{"id":"card{i}","rect":"100x100","fill":"#FFFFFF","at":"400 {}","anim":{{"x":"400 -> 500 @0-30f out-cubic"}}}}"##,
                200 + i * 150
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// A full-frame white rect, on and off every 3 frames for a second.
fn blinking() -> String {
    let keys: Vec<String> = (0..10)
        .map(|k| format!(r#"["{}f",{},"hold"]"#, k * 3, k % 2))
        .collect();
    format!(
        r##"{{"id":"strobe","rect":"1920x1080","fill":"#FFFFFF","at":"center center","anim":{{"opacity":[{}]}}}}"##,
        keys.join(",")
    )
}

/// The video crate's test clip, 32 by 16 px and 1 s long, with `keys`.
fn clip(keys: &str) -> String {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../nakkash-video/tests/fixtures/rgb.mov"
    )
    .replace('\\', "/");
    format!(r#"{{"id":"clip","video":"{file}","at":"center center",{keys}}}"#)
}

#[rstest]
#[case::offscreen(
    r##"{"id":"card","rect":"300x100","fill":"#FFFFFF","at":"center 1100"}"##,
    "offscreen"
)]
#[case::unsafe_area(
    r##"{"id":"card","rect":"300x100","fill":"#FFFFFF","at":"center 1010"}"##,
    "unsafe"
)]
#[case::judder(
    r##"{"id":"card","rect":"100x100","fill":"#FFFFFF","at":"200 center","anim":{"x":"200 -> 1700 @0-10f out-cubic"}}"##,
    "judder"
)]
#[case::jump(
    r##"{"id":"card","rect":"100x100","fill":"#FFFFFF","at":"300 center","anim":{"x":[[0,300],[30,360],[31,430],[59,486]]}}"##,
    "jump"
)]
#[case::easing(
    r##"{"id":"card","rect":"100x100","fill":"#FFFFFF","at":"300 center","anim":{"x":"300 -> 900 @0-60f"}}"##,
    "easing"
)]
#[case::text_hold(
    r##"{"id":"title","text":"Launch Week","font":"Inter Variable 96 700","fill":"#FFFFFF","at":"center center","span":"0s-0.3s"}"##,
    "text_hold"
)]
#[case::crowd(&sliding(5), "crowd")]
#[case::contrast(
    r##"{"id":"title","text":"Launch Week","font":"Inter Variable 96 700","fill":"#262626","at":"center center"}"##,
    "contrast"
)]
#[case::flash(&blinking(), "flash")]
#[case::no_frame(&clip(r#""box":[64,32]"#), "no_frame")]
#[case::unseen_past_the_end(
    r##"{"id":"card","rect":"300x100","fill":"#FFFFFF","at":"center center","span":"90s-91s"}"##,
    "unseen"
)]
#[case::unseen_under_a_card(
    r##"{"id":"title","text":"Launch Week","font":"Inter Variable 96 700","fill":"#FFFFFF","at":"center center"},
        {"id":"card","rect":"900x300","fill":"#FFFFFF","at":"center center"}"##,
    "unseen"
)]
#[case::upscale(&clip(r#""box":[96,48],"span":"0s-1s""#), "upscale")]
fn each_planted_defect_trips_its_rule_and_no_other(#[case] layers: &str, #[case] rule: &str) {
    assert_eq!(tripped(layers), BTreeSet::from([rule.to_string()]));
}

/// What the 2 s scene of `layers` on black says as `nakkash check` tells
/// it: what is broken, and no measurements.
fn broken(layers: &str) -> Vec<String> {
    let json = format!(
        r##"{{"nakkash":1,"size":"1080p","fps":30,"dur":"2s","bg":"#000000","layers":[{layers}]}}"##
    );
    let session = Session::from_str(&json).expect("scene");
    let report = session.full_check().expect("check").told();
    (report.violations.iter())
        .filter(|v| v.severity != nakkash_engine::Severity::Measured)
        .map(ToString::to_string)
        .collect()
}

/// Scenes close to what is broken, each made so on purpose somewhere: a
/// rule that says one of these is broken is wrong ([D493]).
///
/// [D493]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D493-check-says-what-is-broken-and-measures-the-rest.md
#[rstest]
#[case::a_backdrop_past_every_edge(
    r##"{"id":"ground","rect":"2200x1300","fill":"#336699","at":"center center"}"##
)]
#[case::a_layer_hidden_after_the_end(
    r##"{"id":"old","rect":"300x100","fill":"#FFFFFF","at":"center center","span":"90s-91s","hidden":true}"##
)]
#[case::a_layer_of_controls(
    r##"{"id":"controls","rect":"100x100","fill":"#FF0000","at":"center center","opacity":0}"##
)]
#[case::a_spare_layer_beside_the_canvas(
    r##"{"id":"spare","rect":"100x100","fill":"#FF0000","at":"-400 center"}"##
)]
#[case::a_shape_under_another(
    r##"{"id":"under","rect":"300x100","fill":"#FF0000","at":"center center"},
        {"id":"over","rect":"900x300","fill":"#FFFFFF","at":"center center"}"##
)]
#[case::words_covered_for_a_while(
    r##"{"id":"title","text":"Launch Week","font":"Inter Variable 96 700","fill":"#FFFFFF","at":"center center"},
        {"id":"card","rect":"900x300","fill":"#FFFFFF","at":"center center","span":"0s-1.5s"}"##
)]
#[case::words_as_dark_as_a_shadow(
    r##"{"id":"title","text":"Launch Week","font":"Inter Variable 96 700","fill":"#141414","at":"center center"}"##
)]
#[case::three_flashes_in_a_second(
    r##"{"id":"strobe","rect":"1920x1080","fill":"#FFFFFF","at":"center center","anim":{"opacity":[[0,0,"hold"],[5,1,"hold"],[10,0,"hold"],[15,1,"hold"],[20,0,"hold"],[25,1,"hold"],[30,0,"hold"]]}}"##
)]
#[case::a_small_light_that_blinks(&blinking().replace("1920x1080", "300x200"))]
#[case::a_fast_cut(
    r##"{"id":"a","rect":"1920x1080","fill":"#FFFFFF","at":"center center","span":"0s-0.2s"},
        {"id":"b","rect":"1920x1080","fill":"#202020","at":"center center","span":"0.2s-2s"}"##
)]
fn a_scene_near_a_fault_is_not_called_broken(#[case] layers: &str) {
    assert_eq!(broken(layers), Vec::<String>::new());
}

#[test]
fn the_same_scenes_without_their_defects_trip_nothing() {
    for calm in [
        r##"{"id":"card","rect":"300x100","fill":"#FFFFFF","at":"center center"}"##,
        r##"{"id":"card","rect":"100x100","fill":"#FFFFFF","at":"300 center","anim":{"x":"300 -> 500 @0-60f out-cubic"}}"##,
        r##"{"id":"title","text":"Launch Week","font":"Inter Variable 96 700","fill":"#FFFFFF","at":"center center"}"##,
        &sliding(4),
        &clip(r#""box":[64,32],"span":"0s-1s""#),
    ] {
        assert_eq!(tripped(calm), BTreeSet::new(), "{calm}");
    }
}
