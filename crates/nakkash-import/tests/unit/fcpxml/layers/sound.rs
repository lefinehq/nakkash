//! Unit tests for `src/fcpxml/layers/sound.rs`: what plays, when and how
//! loud.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::super::tests::{composition, keyed, layers, made, stream};
use super::*;
use crate::fcpxml::test_support::{File, compound};

const LEVELS: [&str; 2] = [groups::AUDIO, "ADBE Audio Levels"];

/// The sound of a clip of one second with `inside`.
fn played(inside: &str) -> Layer {
    let spine =
        format!("<asset-clip ref=\"s\" offset=\"0s\" duration=\"1s\">{inside}</asset-clip>");
    let (layers, _) = layers(&spine);
    layers[0].clone()
}

#[rstest]
#[case::quieter("-6dB", -6.0)]
#[case::silent("-inf dB", crate::timeline::SILENCE)]
fn a_volume_is_in_decibels(#[case] amount: &str, #[case] level: f64) {
    let layer = played(&format!("<adjust-volume amount=\"{amount}\"/>"));
    assert_eq!(
        stream(&layer, &LEVELS),
        Some(&Stream::Static(Value::Vector2([level; 2])))
    );
}

#[test]
fn a_fade_goes_to_silence() {
    let layer = played(
        "<adjust-volume amount=\"0dB\"><param name=\"amount\"><fadeOut type=\"linear\" duration=\"0.4s\"/>\
         </param></adjust-volume>",
    );
    let keys = keyed(stream(&layer, &LEVELS));
    let at = |time: f64| {
        let near = keys
            .iter()
            .min_by(|a, b| (a[0] - time).abs().total_cmp(&(b[0] - time).abs()));
        near.expect("a key")[1]
    };
    assert_eq!(at(0.6), 0.0);
    assert!(
        (at(0.8) + 6.02).abs() < 0.01,
        "half as loud is -6 dB: {}",
        at(0.8)
    );
    assert_eq!(at(1.0), crate::timeline::SILENCE);
}

/// Shown from 1 s, heard from half a second earlier to one later.
#[test]
fn a_sound_cut_apart_from_its_picture_plays_when_it_says() {
    let (layers, _) = layers(
        "<gap offset=\"0s\" duration=\"1s\"/>\
         <asset-clip ref=\"a\" offset=\"1s\" start=\"2s\" duration=\"2s\" audioStart=\"1.5s\" audioDuration=\"3.5s\"/>",
    );
    let spans: Vec<_> = layers
        .iter()
        .map(|layer| {
            (
                layer.in_point,
                layer.out_point,
                layer.start_time,
                layer.switches.audio,
            )
        })
        .collect();
    assert_eq!(spans, [(1.0, 3.0, -1.0, false), (0.5, 4.0, -1.0, true)]);
}

#[test]
fn a_nested_sequence_heard_without_its_picture_plays_its_sounds_alone() {
    let file = File::of(
        "<ref-clip name=\"heard\" ref=\"inner\" offset=\"0s\" duration=\"2s\" srcEnable=\"audio\"/>",
    )
    .with(compound(
        "inner",
        "Inner",
        "<asset-clip ref=\"a\" offset=\"0s\" duration=\"4s\"/>",
    ));
    let (project, _) = made(&file);
    assert!(composition(&project, "Main").layers[0].switches.audio);
    let sound = composition(&project, "Inner sound");
    assert_eq!(sound.layers.len(), 1);
    assert!(!project.items.iter().any(|item| item.name == "Inner"));
}
