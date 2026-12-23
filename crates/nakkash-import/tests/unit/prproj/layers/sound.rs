//! Unit tests for `src/prproj/layers/sound.rs`: transitions of sound as
//! levels that rise and fall. How a nested sequence is heard is tested with
//! its picture, in `layers.rs`.

use pretty_assertions::assert_eq;
use rstest::rstest;

use crate::format::Note;
use crate::model::{Child, ItemKind, Layer, Stream, Value};
use crate::prproj::layers::layered;
use crate::prproj::test_support::{File, Settings, ticks};

/// The layers of two sounds that meet at 2 s, the first at half its level,
/// with the transition `name` over `span`, the last clip first; and the
/// notes.
fn met(name: &str, span: [f64; 2]) -> (Vec<Layer>, Vec<Note>) {
    let mut file = File::default();
    let source = file.sound("a.wav", 30.0);
    let quiet = file.volume("Bypass", "0.25");
    let quiet = Settings {
        components: vec![quiet],
        ..Settings::default()
    };
    let a = file.heard("a", source, [0.0, 2.0], quiet);
    let b = file.heard("b", source, [2.0, 4.0], Settings::default());
    let transition = file.transition(name, span, "");
    let track = file.track(1, &[a, b], &[transition], "");
    file.sequence("main", "Main", [200, 100], &[], &[track]);
    let (project, notes) = layered(&file.read());
    let main = project.items.into_iter().find_map(|item| match item.kind {
        ItemKind::Composition(main) if item.name == "Main" => Some(main.layers),
        _ => None,
    });
    (main.expect("Main"), notes)
}

/// How loud `layer` is at `time`, as a factor.
fn loud(layer: &Layer, time: f64) -> f64 {
    let levels = layer.properties.children.iter().find_map(|child| {
        let Child::Group(group) = child else {
            return None;
        };
        group.children.iter().find_map(|child| match child {
            Child::Property(property) if property.match_name == "ADBE Audio Levels" => {
                Some(&property.value)
            }
            _ => None,
        })
    });
    match levels.map(|levels: &Stream| levels.value_at(time)) {
        None => 1.0,
        Some(Value::Vector2([left, _])) => 10_f64.powf(left / 20.0),
        Some(other) => panic!("{other:?}"),
    }
}

#[rstest]
#[case::even("Constant Gain", 0.5)]
#[case::power("Constant Power", std::f64::consts::FRAC_1_SQRT_2)]
fn two_sounds_cross_by_their_transition(#[case] name: &str, #[case] half: f64) {
    let (layers, notes) = met(name, [1.0, 3.0]);
    let [b, a] = layers.as_slice() else {
        panic!("two layers");
    };
    // Each plays past the cut for as long as the other needs it.
    assert_eq!((a.in_point, a.out_point), (0.0, 3.0));
    assert_eq!((b.in_point, b.out_point), (1.0, 4.0));
    for (layer, time, expected) in [
        (a, 0.5, 0.5),
        (a, 2.0, 0.5 * half),
        (a, 3.0, 0.0),
        (b, 1.0, 0.0),
        (b, 2.0, half),
        (b, 3.5, 1.0),
    ] {
        let loud = loud(layer, time);
        assert!(
            (loud - expected).abs() < 1e-6,
            "`{}` at {time} s: {loud}",
            layer.name
        );
    }
    assert!(notes.is_empty(), "{notes:?}");
}

#[rstest]
#[case::exponential(
    "Exponential Fade",
    "the curve of an exponential fade (one of constant power)"
)]
#[case::custom("Custom Fade", "the curve of a custom fade (one of constant power)")]
#[case::unknown("Whoosh", "the transition of sound `Whoosh` (a cut in its place)")]
fn a_fade_whose_curve_is_not_known_says_so(#[case] name: &str, #[case] expected: &str) {
    let (_, notes) = met(name, [3.0, 4.0]);
    let what: Vec<_> = notes.iter().map(|note| note.what.as_str()).collect();
    assert_eq!(what, [expected]);
}

#[test]
fn a_sound_with_a_keyed_level_fades_by_both() {
    let mut file = File::default();
    let source = file.sound("a.wav", 30.0);
    let first = file.add("AudioComponentParam", "<Name>Bypass</Name>");
    let keys =
        [(0.0, 0.5), (2.0, 0.25)].map(|(at, level)| format!("{},{level},0,0,0,0,0,0", ticks(at)));
    let level = file.add(
        "AudioComponentParam",
        format!("<Keyframes>{};</Keyframes>", keys.join(";")),
    );
    let volume = file.add(
        "AudioFilterComponent",
        format!(
            "<FilterMatchName>Internal Volume Stereo</FilterMatchName><AudioComponent><Component><Params><Param Index=\"0\" ObjectRef=\"{first}\"/><Param Index=\"1\" ObjectRef=\"{level}\"/></Params></Component></AudioComponent>"
        ),
    );
    let keyed = Settings {
        components: vec![volume],
        ..Settings::default()
    };
    let clip = file.heard("a", source, [0.0, 2.0], keyed);
    let out = file.transition("Constant Gain", [1.0, 2.0], "");
    let track = file.track(1, &[clip], &[out], "");
    file.sequence("main", "Main", [200, 100], &[], &[track]);
    let (project, _) = layered(&file.read());
    let layer = project.items.iter().find_map(|item| match &item.kind {
        ItemKind::Composition(main) => main.layers.first(),
        _ => None,
    });
    let layer = layer.expect("a layer");
    // From whole to half, times what is left of the fade.
    for (time, expected) in [(0.0, 1.0), (1.0, 0.75), (1.6, 0.6 * 0.4)] {
        let loud = loud(layer, time);
        assert!((loud - expected).abs() < 1e-3, "{loud} at {time} s");
    }
}

#[test]
fn a_nested_sequence_whose_sound_fades_is_heard_by_a_layer_of_its_own() {
    let mut file = File::default();
    file.sequence("inner", "Inner", [200, 100], &[], &[]);
    let nested = file.nested("inner");
    let picture = file.clip("nest", nested, [0.0, 2.0], Settings::default());
    let heard = file.heard("nest", nested, [0.0, 2.0], Settings::default());
    let fade = file.transition("Constant Power", [1.0, 2.0], "");
    let video = file.track(1, &[picture], &[], "");
    let audio = file.track(2, &[heard], &[fade], "");
    file.sequence("main", "Main", [200, 100], &[video], &[audio]);
    let (project, _) = layered(&file.read());
    let main = project.items.iter().find_map(|item| match &item.kind {
        ItemKind::Composition(main) if item.name == "Main" => Some(&main.layers),
        _ => None,
    });
    let [picture, sound] = main.expect("Main").as_slice() else {
        panic!("two layers");
    };
    assert!(!picture.switches.audio);
    assert!(sound.switches.audio);
    assert!(loud(sound, 2.0) < 1e-6);
}
