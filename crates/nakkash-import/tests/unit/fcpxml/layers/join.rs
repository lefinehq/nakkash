//! Unit tests for `src/fcpxml/layers/join.rs`: two clips that meet at 2 s
//! and the transition from 1.5 s to 2.5 s between them.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::super::tests::{keyed, layers, stream, whats};
use super::*;
use crate::layered::groups;
use crate::model::{Layer, Stream};

const OPACITY: [&str; 2] = [groups::TRANSFORM, "ADBE Opacity"];
const LEVELS: [&str; 2] = [groups::AUDIO, "ADBE Audio Levels"];

/// Two clips of `from` and `to`, called so, joined by `transition`.
fn joined(from: &str, to: &str, transition: &str) -> (Vec<Layer>, Vec<String>) {
    let (layers, notes) = layers(&format!(
        "<asset-clip name=\"from\" ref=\"{from}\" offset=\"0s\" duration=\"2s\"/>{transition}\
         <asset-clip name=\"to\" ref=\"{to}\" offset=\"2s\" duration=\"2s\"/>"
    ));
    (
        layers,
        whats(&notes).into_iter().map(str::to_owned).collect(),
    )
}

fn transition(name: &str, inside: &str) -> String {
    format!("<transition name=\"{name}\" offset=\"1.5s\" duration=\"1s\">{inside}</transition>")
}

const DISSOLVED: &str = "<filter-video ref=\"dissolve\" name=\"Cross Dissolve\"/>";

fn spans(layers: &[Layer]) -> Vec<(&str, f64, f64)> {
    layers
        .iter()
        .map(|layer| (layer.name.as_str(), layer.in_point, layer.out_point))
        .collect()
}

/// `b` fills the frame, so what goes out stays whole beneath it.
#[rstest]
#[case::by_its_code("Fondu", DISSOLVED)]
#[case::by_its_name("Cross Dissolve", "")]
fn a_dissolve_shows_the_next_clip_over_the_last(#[case] name: &str, #[case] inside: &str) {
    let (layers, notes) = joined("b", "b", &transition(name, inside));
    assert_eq!(spans(&layers), [("from", 0.0, 2.5), ("to", 1.5, 4.0)]);
    assert_eq!(stream(&layers[0], &OPACITY), None);
    assert_eq!(
        keyed(stream(&layers[1], &OPACITY)),
        [[1.5, 0.0], [2.5, 1.0]]
    );
    assert!(notes.is_empty(), "{notes:?}");
}

/// `still` is square, so the clip before it shows beside it and must go.
#[test]
fn a_clip_beside_a_smaller_one_goes_as_that_comes() {
    let (layers, _) = joined("b", "still", &transition("Cross Dissolve", ""));
    assert_eq!(
        keyed(stream(&layers[0], &OPACITY)),
        [[1.5, 1.0], [2.5, 0.0]]
    );
}

#[test]
fn a_dissolve_from_nothing_fades_the_clip_in() {
    let (layers, _) = layers(
        "<transition name=\"Cross Dissolve\" offset=\"0s\" duration=\"1s\"/>\
         <asset-clip ref=\"b\" offset=\"0s\" duration=\"2s\"><adjust-blend amount=\"0.5\"/></asset-clip>",
    );
    assert_eq!(
        keyed(stream(&layers[0], &OPACITY)),
        [[0.0, 0.0], [1.0, 0.5]]
    );
}

/// Shares of a sine and of the cosine beside it, in decibels.
#[test]
fn sounds_cross_where_the_transition_says_so() {
    let crossed = format!("{DISSOLVED}<filter-audio ref=\"fade\" name=\"Audio Crossfade\"/>");
    let (layers, notes) = joined("s", "s", &transition("Cross Dissolve", &crossed));
    assert_eq!(spans(&layers), [("from", 0.0, 2.5), ("to", 1.5, 4.0)]);
    let half = |layer: &Layer| {
        let keys = keyed(stream(layer, &LEVELS));
        let at = keys.iter().find(|[time, _]| (time - 2.0).abs() < 0.021);
        at.expect("a key near the middle")[1]
    };
    assert!((half(&layers[0]) + 3.0).abs() < 0.4, "{}", half(&layers[0]));
    assert!((half(&layers[1]) + 3.0).abs() < 0.4, "{}", half(&layers[1]));
    assert_eq!(notes, [CROSSED]);
    // Without a word of the sound, it is cut.
    let (layers, _) = joined("s", "s", &transition("Cross Dissolve", DISSOLVED));
    assert_eq!(spans(&layers), [("from", 0.0, 2.0), ("to", 2.0, 4.0)]);
}

#[test]
fn a_sound_cut_apart_from_its_picture_is_not_crossed() {
    let (layers, notes) = layers(
        "<asset-clip ref=\"s\" offset=\"0s\" duration=\"2s\" audioStart=\"0s\" audioDuration=\"3s\"/>\
         <transition name=\"x\" offset=\"1.5s\" duration=\"1s\"><filter-audio ref=\"fade\"/></transition>",
    );
    assert_eq!((layers[0].in_point, layers[0].out_point), (0.0, 3.0));
    assert_eq!(whats(&notes), [APART]);
}

#[test]
fn a_fade_to_a_colour_lies_over_both_clips() {
    let (layers, notes) = joined("b", "b", &transition("Fade To Black", ""));
    assert_eq!(
        spans(&layers),
        [
            ("from", 0.0, 2.0),
            ("to", 2.0, 4.0),
            ("Fade To Black", 1.5, 2.5)
        ]
    );
    assert_eq!(
        keyed(stream(&layers[2], &OPACITY)),
        [[1.5, 0.0], [2.0, 1.0], [2.5, 0.0]]
    );
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn any_other_transition_is_a_cut_and_said() {
    let blurred = "<filter-video ref=\"blur\" name=\"Gaussian\"/>";
    let (layers, notes) = joined("b", "b", &transition("Cross Dissolve", blurred));
    assert_eq!(spans(&layers), [("from", 0.0, 2.0), ("to", 2.0, 4.0)]);
    assert_eq!(notes, ["a transition (a cut in its place)"]);
}

#[rstest]
#[case::as_it_comes("Look", "11 (Video)", false)]
#[case::another_look("Look", "4 (Bright)", true)]
#[case::an_ease("Ease Amount", "50", true)]
#[case::not_a_look("disableDRT", "1", false)]
fn the_look_of_a_dissolve_is_said(#[case] name: &str, #[case] value: &str, #[case] said: bool) {
    let inside = format!(
        "<filter-video ref=\"dissolve\" name=\"x\"><param name=\"{name}\" value=\"{value}\"/></filter-video>"
    );
    let (_, notes) = joined("b", "b", &transition("Cross Dissolve", &inside));
    assert_eq!(!notes.is_empty(), said, "{notes:?}");
}

/// The picture of a nested sequence lasts as long as the dissolve, its
/// sound as long as the clip.
#[test]
fn a_nested_sequence_that_dissolves_plays_its_sound_apart() {
    use super::super::tests::{composition, made};
    use crate::fcpxml::test_support::{File, compound};
    let inner = "<asset-clip ref=\"a\" offset=\"0s\" duration=\"4s\"/>";
    let file = File::of(format!(
        "<ref-clip name=\"nested\" ref=\"inner\" offset=\"0s\" duration=\"2s\"/>{}\
         <asset-clip ref=\"b\" offset=\"2s\" duration=\"2s\"/>",
        transition("Cross Dissolve", DISSOLVED)
    ))
    .with(compound("inner", "Inner", inner));
    let (project, _) = made(&file);
    let mut layers: Vec<_> = composition(&project, "Main").layers.clone();
    layers.retain(|layer| layer.name == "nested");
    let made: Vec<_> = layers
        .iter()
        .map(|layer| (layer.out_point, layer.switches.audio))
        .collect();
    assert_eq!(made, [(2.0, true), (2.5, false)]);
}

#[test]
fn a_transition_into_a_crop_lasts_through_it() {
    use super::super::tests::{composition, made};
    use crate::fcpxml::test_support::File;
    let file = File::of(format!(
        "<asset-clip name=\"cropped\" ref=\"b\" offset=\"0s\" duration=\"2s\">\
         <adjust-crop mode=\"crop\"><crop-rect left=\"10\"/></adjust-crop></asset-clip>{}\
         <asset-clip name=\"to\" ref=\"b\" offset=\"2s\" duration=\"2s\"/>",
        transition("Cross Dissolve", "")
    ));
    let (project, _) = made(&file);
    let inner = composition(&project, "cropped");
    assert_eq!((inner.duration, inner.layers[0].out_point), (2.5, 2.5));
    let Some(Stream::Static(_)) = stream(&inner.layers[0], &[groups::TRANSFORM, "ADBE Scale"])
    else {
        panic!("a scale");
    };
}
