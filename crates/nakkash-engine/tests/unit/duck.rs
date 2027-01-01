//! Unit tests for `src/duck.rs`, through `Session::mix`: music comes down
//! before a voice, stays down over its pauses and comes back after it.

use std::path::{Path, PathBuf};

use nakkash_audio::{MIX_RATE, Speaker, wav};
use rstest::rstest;

use crate::Session;

/// A folder of its own for test `name`, holding `music.wav`, 8 s at a
/// steady quarter of full scale, and `voice.wav`, 1 s that says something
/// for 0.3 s at its start and at its end, on the other speaker.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nakkash-duck-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let second = MIX_RATE as usize;
    let music = vec![0.25_f32; 8 * second];
    let voice: Vec<f32> = (0..second)
        .map(|i| match i < second * 3 / 10 || i >= second * 7 / 10 {
            true => 0.5,
            false => 0.001,
        })
        .collect();
    let silent = |like: &[f32]| vec![0.0_f32; like.len()];
    for (file, left, right) in [
        ("music.wav", music.clone(), silent(&music)),
        ("voice.wav", silent(&voice), voice),
    ] {
        let speakers = vec![Speaker::FrontLeft, Speaker::FrontRight];
        let sound = super::Sound::new(MIX_RATE, vec![left, right], speakers).expect("a sound");
        std::fs::write(dir.join(file), wav::encode(&sound)).expect("writes");
    }
    dir
}

/// How far down the music is, in dB, at each of `times` of the 8 s scene of
/// `layers` at 30 fps, with the compositions `comps`.
fn down(dir: &Path, comps: &str, layers: &str, times: &[f64]) -> Vec<f64> {
    let path = dir.join("scene.json");
    let scene =
        format!(r#"{{"nakkash":1,"fps":30,"dur":"8s","comps":{{{comps}}},"layers":[{layers}]}}"#);
    std::fs::write(&path, scene).expect("writes");
    let mix = Session::open(&path)
        .and_then(|session| session.mix(0.0..240.0))
        .expect("mixes");
    times
        .iter()
        .map(|time| {
            let at = (time * f64::from(MIX_RATE)) as usize;
            let level = f64::from(mix.channels()[0][at]) / 0.25;
            (-200.0 * level.log10()).round() / 10.0
        })
        .collect()
}

/// Two voices at 2 s and 5 s, a pause longer than is bridged between them.
const VOICES: &str = r#"{"id":"one","audio":"voice.wav","offset":"2s"},
    {"id":"two","audio":"voice.wav","offset":"5s"}"#;

#[test]
fn music_is_down_while_a_voice_is_heard() {
    let dir = folder("voice");
    let music = r#"{"id":"music","audio":"music.wav","duck":"one two"}"#;
    // Before, halfway down, at the first word, in its pause, at its end,
    // halfway back, back, and over the second voice.
    let times = [1.7, 1.9, 2.0, 2.5, 2.99, 3.3, 3.7, 5.5, 7.0];
    assert_eq!(
        down(&dir, "", &format!("{music},{VOICES}"), &times),
        [0.0, 5.0, 10.0, 10.0, 10.0, 5.0, 0.0, 10.0, 0.0]
    );
    std::fs::remove_dir_all(dir).expect("removes its folder");
}

#[rstest]
#[case::by_as_much_as_it_says("by", r#""duck":"one two 20dB""#, VOICES, "", [20.0, 20.0])]
#[case::under_one_of_them("one", r#""duck":"one""#, VOICES, "", [10.0, 0.0])]
#[case::on_top_of_its_volume("volume", r#""duck":"one","volume":0.5"#, VOICES, "", [16.0, 6.0])]
#[case::under_a_voice_that_ducks_too(
    "both",
    r#""duck":"one""#,
    r#"{"id":"one","audio":"voice.wav","offset":"2s","duck":"music 40dB"}"#,
    "",
    [10.0, 0.0]
)]
#[case::not_under_a_hidden_voice(
    "hidden",
    r#""duck":"one""#,
    r#"{"id":"one","audio":"voice.wav","offset":"2s","hidden":true}"#,
    "",
    [0.0, 0.0]
)]
#[case::not_under_a_voice_too_low_to_hear(
    "low",
    r#""duck":"one""#,
    r#"{"id":"one","audio":"voice.wav","offset":"2s","volume":0.01}"#,
    "",
    [0.0, 0.0]
)]
#[case::under_all_a_composition_plays(
    "comp",
    r#""duck":"talk""#,
    r#"{"id":"talk","comp":"talk","offset":"5s"}"#,
    r#""talk":{"size":"10x10","dur":"1s","layers":[{"id":"v","audio":"voice.wav"}]}"#,
    [0.0, 10.0]
)]
fn a_sound_ducks_under_what_it_names(
    #[case] name: &str,
    #[case] keys: &str,
    #[case] others: &str,
    #[case] comps: &str,
    #[case] expected: [f64; 2],
) {
    let dir = folder(name);
    let layers = format!(r#"{{"id":"music","audio":"music.wav",{keys}}},{others}"#);
    assert_eq!(down(&dir, comps, &layers, &[2.5, 5.5]), expected);
    std::fs::remove_dir_all(dir).expect("removes its folder");
}

#[test]
fn inside_a_composition_sounds_duck_in_its_own_time() {
    let dir = folder("inside");
    let comps = r#""film":{"size":"10x10","fps":24,"dur":"4s","layers":[
        {"id":"music","audio":"music.wav","duck":"voice"},
        {"id":"voice","audio":"voice.wav","offset":"1s"}]}"#;
    let layers = r#"{"id":"film","comp":"film","offset":"2s"}"#;
    assert_eq!(
        down(&dir, comps, layers, &[2.5, 3.5, 4.7]),
        [0.0, 10.0, 0.0]
    );
    std::fs::remove_dir_all(dir).expect("removes its folder");
}

#[test]
fn a_sound_ducks_as_fast_as_it_says() {
    let dir = folder("times");
    // The voice is heard for 0.3 s at 2 s and again at 2.7 s: between the
    // two the music is back, which a voice's own pause would not let it be.
    let duck = |more: &str| {
        let music = format!(r#"{{"id":"music","audio":"music.wav","duck":"one {more}"}}"#);
        down(
            &dir,
            "",
            &format!("{music},{VOICES}"),
            &[1.9, 2.1, 2.4, 2.6, 2.8, 3.1],
        )
    };
    assert_eq!(
        duck("attack 0s hold 0s release 0.2s"),
        [0.0, 10.0, 5.0, 0.0, 10.0, 5.0]
    );
    // Coming back more slowly than the pause is long, it is met on its way.
    assert_eq!(
        duck("attack 0s hold 0s release 1s"),
        [0.0, 10.0, 9.0, 7.0, 10.0, 9.0]
    );
    // What is too low to count does not bring it down.
    assert_eq!(duck("above -3dB"), [0.0; 6]);
    std::fs::remove_dir_all(dir).expect("removes its folder");
}
