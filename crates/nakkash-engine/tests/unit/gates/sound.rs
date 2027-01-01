//! Unit tests for `src/gates/sound.rs`: a sound cut where what plays it
//! ends, a mix above full scale, a file that does not read, and the clean
//! scenes beside each, which say nothing.

use std::path::PathBuf;

use nakkash_audio::{MIX_RATE, Speaker, wav};
use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;

/// A folder of its own for test `name`, holding `tone.wav`, 1 s of a 1 kHz
/// sine at half scale, `tail.wav`, the same with a second of hush after it,
/// and `torn.wav`, which is no sound.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nakkash-sound-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let rate = f64::from(MIX_RATE);
    let tone: Vec<f32> = (0..MIX_RATE)
        .map(|i| (0.5 * (std::f64::consts::TAU * 1000.0 * f64::from(i) / rate).sin()) as f32)
        .collect();
    let mut tail = tone.clone();
    tail.extend(tone.iter().map(|s| s * 0.01));
    for (file, samples) in [("tone.wav", tone), ("tail.wav", tail)] {
        let sound =
            Sound::new(MIX_RATE, vec![samples], vec![Speaker::FrontCenter]).expect("a sound");
        std::fs::write(dir.join(file), wav::encode(&sound)).expect("writes");
    }
    std::fs::write(dir.join("torn.wav"), b"no sound at all").expect("writes");
    dir
}

/// What the rules say of the 2 s scene of `layers` at 10 fps, whose
/// composition `inner` holds `inner` and lasts 1 s.
fn said(name: &str, layers: &str, inner: &str) -> Vec<String> {
    let dir = folder(name);
    let path = dir.join("scene.json");
    let scene = format!(
        r#"{{"nakkash":1,"fps":10,"dur":"2s",
          "comps":{{"inner":{{"size":"10x10","fps":20,"dur":"1s","layers":[{inner}]}}}},
          "layers":[{layers}]}}"#
    );
    std::fs::write(&path, scene).expect("writes");
    let session = Session::open(&path).expect("opens");
    let graph = session.graph().expect("compiles");
    let report = report(&session, graph).expect("reports");
    std::fs::remove_dir_all(dir).expect("removes its folder");
    report.violations.iter().map(ToString::to_string).collect()
}

const INNER: &str = r#"{"id":"t","audio":"tone.wav"}"#;

#[rstest]
#[case::by_the_end(
    "end",
    r#"{"id":"v","audio":"tone.wav","offset":"1.5s"}"#,
    &["W sound_cut v 19-19f 0.5s >0.1"]
)]
#[case::by_the_end_of_a_span_past_it(
    "past",
    r#"{"id":"v","audio":"tone.wav","offset":"1.5s","span":"1s-9s"}"#,
    &["W sound_cut v 19-19f 0.5s >0.1"]
)]
#[case::at_half_speed(
    "slow",
    r#"{"id":"v","audio":"tone.wav","offset":"1s","stretch":2}"#,
    &["W sound_cut v 19-19f 1s >0.1"]
)]
#[case::inside_by_the_span_of_its_composition(
    "inside",
    r#"{"id":"c","comp":"inner","span":"0s-0.6s"}"#,
    &["W sound_cut c/t 5-5f 0.4s >0.1"]
)]
#[case::above_full_scale(
    "loud",
    r#"{"id":"v","audio":"tone.wav","volume":4}"#,
    &["W overload scene 0-9f 6.02dB >1"]
)]
#[case::together_above_full_scale(
    "both",
    r#"{"id":"a","audio":"tone.wav"},{"id":"b","audio":"tone.wav","volume":1.6}"#,
    &["W overload scene 0-9f 2.28dB >1"]
)]
#[case::told_once_where_it_is_loudest(
    "twice",
    r#"{"id":"a","audio":"tone.wav","volume":3,"span":"0s-0.3s"},{"id":"b","audio":"tone.wav","offset":"1s","volume":4}"#,
    &["W overload scene 10-19f 6.02dB >1"]
)]
#[case::music_far_longer_than_the_scene(
    "bed",
    r#"{"id":"v","audio":"tone.wav","stretch":5}"#,
    &["M sound_cut v 19-19f 3s >0.1"]
)]
#[case::no_file(
    "none",
    r#"{"id":"v","audio":"gone.wav","span":"0.5s-1s"}"#,
    &["W no_sound v 5-9f its file cannot be read"]
)]
#[case::no_sound_file(
    "torn",
    r#"{"id":"v","audio":"torn.wav"}"#,
    &["W no_sound v 0-19f its file is in no format nakkash decodes"]
)]
fn what_is_wrong_with_the_sound_is_told(
    #[case] name: &str,
    #[case] layers: &str,
    #[case] expected: &[&str],
) {
    assert_eq!(said(name, layers, INNER), expected);
}

#[rstest]
#[case::it_plays_out("out", r#"{"id":"v","audio":"tone.wav","offset":"1s"}"#)]
#[case::its_span_ends_it("span", r#"{"id":"v","audio":"tone.wav","span":"0s-0.5s"}"#)]
#[case::its_span_ends_it_with_the_scene(
    "with",
    r#"{"id":"v","audio":"tone.wav","offset":"1.5s","span":"1.5s-2s"}"#
)]
#[case::it_fades_out(
    "fade",
    r#"{"id":"v","audio":"tone.wav","offset":"1.5s","anim":{"volume":"1 -> 0 @2f-5f"}}"#
)]
#[case::only_its_tail_is_cut("tail", r#"{"id":"v","audio":"tail.wav","offset":"1s"}"#)]
#[case::hardly_any_of_it_is_cut("hair", r#"{"id":"v","audio":"tone.wav","offset":"1.05s"}"#)]
#[case::hidden("hidden", r#"{"id":"v","audio":"gone.wav","hidden":true}"#)]
#[case::after_the_end(
    "after",
    r#"{"id":"v","audio":"tone.wav","offset":"3s","span":"3s-4s"}"#
)]
#[case::its_composition_plays_it_out("whole", r#"{"id":"c","comp":"inner"}"#)]
#[case::at_full_scale("full", r#"{"id":"v","audio":"tone.wav","volume":2}"#)]
#[case::a_scene_with_no_sound("mute", r##"{"id":"r","rect":"10x10"}"##)]
fn a_scene_whose_sound_is_right_says_nothing(#[case] name: &str, #[case] layers: &str) {
    assert_eq!(said(name, layers, INNER), Vec::<String>::new());
}
