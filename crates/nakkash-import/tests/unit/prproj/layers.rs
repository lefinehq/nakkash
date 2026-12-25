//! Unit tests for `src/prproj/layers.rs`: what a sequence, a clip and its
//! chain become in the layered project, and what is noted as left out.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::layered::groups;
use crate::prproj::test_support::{File, Settings, element, link, ticks};

/// `file`'s project layered.
fn made(file: &File) -> (crate::model::Project, Vec<Note>) {
    layered(&file.read())
}

/// The composition called `name`.
fn composition<'p>(project: &'p crate::model::Project, name: &str) -> &'p Composition {
    project
        .items
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::Composition(composition) if item.name == name => Some(composition),
            _ => None,
        })
        .unwrap_or_else(|| panic!("a composition {name}"))
}

/// The one layer of a clip with `with` over 1 s to 3 s, showing a 100 by
/// 50 px file ten seconds long, and the notes.
fn one(file: &mut File, with: Settings) -> (Layer, Vec<Note>) {
    let source = file.media("a.mov", [100, 50], 10.0);
    let clip = file.clip("a", source, [1.0, 3.0], with);
    file.main(&[clip]);
    let (project, notes) = made(file);
    (composition(&project, "Main").layers[0].clone(), notes)
}

/// The static value of the property down `path` of `layer`.
fn still(layer: &Layer, path: &[&str]) -> Option<Value> {
    let mut children = &layer.properties.children;
    for (i, name) in path.iter().enumerate() {
        let found = children.iter().find(|child| match child {
            Child::Group(group) => group.match_name == *name,
            Child::Property(property) => property.match_name == *name,
        })?;
        match found {
            Child::Group(group) => children = &group.children,
            Child::Property(property) if i + 1 == path.len() => {
                return match &property.value {
                    Stream::Static(value) => Some(value.clone()),
                    Stream::Animated(_) => None,
                };
            }
            Child::Property(_) => return None,
        }
    }
    None
}

fn placed(layer: &Layer, name: &str) -> Option<Value> {
    still(layer, &[groups::TRANSFORM, name])
}

fn whats(notes: &[Note]) -> Vec<&str> {
    notes.iter().map(|note| note.what.as_str()).collect()
}

#[test]
fn a_sequence_becomes_a_composition_top_track_first() {
    let mut file = File::default();
    let source = file.media("a.mov", [100, 50], 10.0);
    let clips = ["low", "early", "late"]
        .map(|name| name)
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let start = i as f64;
            file.clip(name, source, [start, start + 1.0], Settings::default())
        })
        .collect::<Vec<_>>();
    let low = file.track(1, &clips[..1], &[], "");
    let high = file.track(2, &clips[1..], &[], "<IsMuted>true</IsMuted>");
    file.sequence("main", "Main", [200, 100], &[low, high], &[]);
    let (project, notes) = made(&file);
    let main = composition(&project, "Main");
    assert_eq!(
        (main.width, main.height, main.frame_rate, main.duration),
        (200, 100, 25.0, 3.0)
    );
    let layers: Vec<_> = main
        .layers
        .iter()
        .map(|layer| (layer.name.as_str(), layer.switches.enabled))
        .collect();
    assert_eq!(layers, [("late", false), ("early", false), ("low", true)]);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_clip_without_a_motion_is_in_the_middle_of_the_frame() {
    let (layer, _) = one(&mut File::default(), Settings::default());
    assert_eq!(
        placed(&layer, "ADBE Anchor Point"),
        Some(Value::Vector3([0.5, 0.5, 0.0]))
    );
    assert_eq!(
        placed(&layer, "ADBE Position"),
        Some(Value::Vector3([100.0, 50.0, 0.0]))
    );
    assert_eq!((layer.in_point, layer.out_point), (1.0, 3.0));
}

#[test]
fn a_motion_places_its_clip_in_px_and_factors() {
    let mut file = File::default();
    let params = [
        file.still(1, 6, "0.25:1"),
        file.still(2, 2, "50"),
        file.still(3, 2, "200"),
        file.still(4, 4, "false"),
        file.still(5, 3, "30"),
        file.still(6, 6, "0:0.5"),
    ];
    let motion = file.component("EX.ADBE Motion", &params);
    let (layer, _) = one(
        &mut file,
        Settings {
            components: vec![motion],
            ..Settings::default()
        },
    );
    assert_eq!(
        placed(&layer, "ADBE Position"),
        Some(Value::Vector3([50.0, 100.0, 0.0]))
    );
    assert_eq!(
        placed(&layer, "ADBE Scale"),
        Some(Value::Vector3([2.0, 0.5, 1.0]))
    );
    assert_eq!(placed(&layer, "ADBE Rotate Z"), Some(Value::Number(30.0)));
    assert_eq!(
        placed(&layer, "ADBE Anchor Point"),
        Some(Value::Vector3([0.0, 0.5, 0.0]))
    );
}

#[test]
fn a_fitted_clip_is_scaled_to_the_frame() {
    let (layer, _) = one(
        &mut File::default(),
        Settings {
            picture: element("ScaleToFramePolicy", "1"),
            ..Settings::default()
        },
    );
    assert_eq!(
        placed(&layer, "ADBE Scale"),
        Some(Value::Vector3([2.0, 2.0, 1.0]))
    );
}

#[rstest]
#[case::newer(3, "10", BlendMode::Screen)]
#[case::older(2, "17", BlendMode::Multiply)]
fn a_blend_mode_reads_from_either_menu(
    #[case] id: u32,
    #[case] choice: &str,
    #[case] mode: BlendMode,
) {
    let mut file = File::default();
    let blend = file.still(id, 7, choice);
    let half = file.still(1, 2, "50");
    let opacity = file.component("EX.ADBE Opacity", &[half, blend]);
    let (layer, _) = one(
        &mut file,
        Settings {
            components: vec![opacity],
            ..Settings::default()
        },
    );
    assert_eq!(layer.blend_mode, mode);
    assert_eq!(placed(&layer, "ADBE Opacity"), Some(Value::Number(0.5)));
}

#[test]
fn a_blend_mode_no_menu_has_is_noted() {
    let mut file = File::default();
    let blend = file.still(3, 7, "2");
    let opacity = file.component("EX.ADBE Opacity", &[blend]);
    let (layer, notes) = one(
        &mut file,
        Settings {
            components: vec![opacity],
            ..Settings::default()
        },
    );
    assert_eq!(layer.blend_mode, BlendMode::Normal);
    assert_eq!(
        whats(&notes),
        ["a blend mode the reader does not know, 2 (drawn as normal)"]
    );
}

#[test]
fn effects_apply_from_the_last_of_the_chain_up() {
    let mut file = File::default();
    let at = file.still(2, 6, "0.5:0.25");
    let first = file.component("EX.ADBE Geometry", &[at]);
    let second = file.component_with("EX.ADBE Invert", &[], "<Bypass>true</Bypass>", &[]);
    let source = file.media("a.mov", [100, 50], 10.0);
    let clip = file.clip(
        "a",
        source,
        [0.0, 1.0],
        Settings {
            components: vec![second, first],
            ..Settings::default()
        },
    );
    file.main(&[clip]);
    let (project, _) = made(&file);
    let layer = &composition(&project, "Main").layers[0];
    let effects: Vec<_> = layer
        .properties
        .children
        .iter()
        .find_map(|child| match child {
            Child::Group(group) if group.match_name == groups::EFFECTS => Some(&group.children),
            _ => None,
        })
        .expect("effects")
        .iter()
        .map(|child| match child {
            Child::Group(group) => (group.match_name.as_str(), group.enabled),
            Child::Property(property) => panic!("{}", property.match_name),
        })
        .collect();
    assert_eq!(effects, [("ADBE Geometry2", true), ("ADBE Invert", false)]);
    let definition = &project.effects["ADBE Geometry2"];
    assert!(definition.parameter("ADBE Geometry2-0002").is_some());
}

#[rstest]
#[case::plain("", 1.0, 0.0, 1.0)]
#[case::twice("<PlaybackSpeed>2</PlaybackSpeed>", 0.5, 0.0, 1.0)]
fn a_speed_stretches_the_layer(
    #[case] speed: &str,
    #[case] stretch: f64,
    #[case] from: f64,
    #[case] start: f64,
) {
    let (layer, _) = one(
        &mut File::default(),
        Settings {
            clip: speed.to_owned() + &element("InPoint", ticks(from)),
            ..Settings::default()
        },
    );
    assert_eq!((layer.stretch, layer.start_time), (stretch, start));
}

#[test]
fn a_clip_played_backwards_counts_from_the_end_of_its_source() {
    let (layer, _) = one(
        &mut File::default(),
        Settings {
            clip: element("PlayBackwards", "true") + &element("InPoint", ticks(4.0)),
            ..Settings::default()
        },
    );
    // Its first frame is the source's sixth second.
    assert_eq!((layer.stretch, layer.start_time), (-1.0, 7.0));
}

#[test]
fn keys_over_a_clip_played_backwards_in_its_own_composition_run_forwards() {
    let mut file = File::default();
    let keys = [
        format!("{},0,0,0,0,0,0,0", ticks(1.0)),
        format!("{},90,0,0,0,0,0,0", ticks(2.0)),
    ];
    let turned = file.keyed(5, 3, &keys);
    let motion = file.component("EX.ADBE Motion", &[turned]);
    let mut blob = b"kcin\x01\0\0\0\x01\0\0\0".to_vec();
    blob.resize(blob.len() + 28, 0);
    let outline = file.blob(6, &blob);
    let mask = file.component("EX.ADBE AEMask", &[outline]);
    let opacity = file.component_with("EX.ADBE Opacity", &[], "", &[mask]);
    let invert = file.component("EX.ADBE Invert", &[]);
    let (layer, _) = one(
        &mut file,
        Settings {
            clip: element("PlayBackwards", "true"),
            components: vec![opacity, motion, invert],
            ..Settings::default()
        },
    );
    let transform = layer
        .properties
        .children
        .iter()
        .find_map(|child| match child {
            Child::Group(group) if group.match_name == groups::TRANSFORM => Some(group),
            _ => None,
        });
    let keyed = transform
        .into_iter()
        .flat_map(Group::properties)
        .find_map(|property| match &property.value {
            Stream::Animated(keys) => Some(keys),
            Stream::Static(_) => None,
        })
        .expect("a turn with keys");
    assert_eq!(layer.stretch, 1.0);
    assert!(keyed[0].time < keyed[1].time, "{keyed:?}");
}

#[test]
fn a_frame_held_or_a_varying_speed_remaps_the_time() {
    let (held, _) = one(
        &mut File::default(),
        Settings {
            picture: element("FrameHold", "4") + &element("FrameHoldStart", ticks(2.0)),
            ..Settings::default()
        },
    );
    let mut file = File::default();
    let keys = file.add(
        "TimeComponentParam",
        element(
            "Keyframes",
            format!("{},0,6;{},6,6;", ticks(0.0), ticks(2.0)),
        ),
    );
    let remapping = file.add("TimeRemapping", link("Keyframes", keys));
    let (varied, _) = one(
        &mut file,
        Settings {
            clip: link("TimeRemapping", remapping),
            ..Settings::default()
        },
    );
    let keys = |layer: &Layer| match &layer.properties.children[0] {
        Child::Property(Property {
            match_name,
            value: Stream::Animated(keys),
            ..
        }) if match_name == "ADBE Time Remapping" => keys
            .iter()
            .map(|key| (key.time, key.value.clone()))
            .collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    let at = |time, second| (time, Value::Number(second));
    assert_eq!(keys(&held), [at(1.0, 2.0), at(3.0, 2.0)]);
    assert_eq!(keys(&varied), [at(1.0, 0.0), at(3.0, 6.0)]);
}

/// A sequence whose clip `cut`, on the first track, has a track matte from
/// the second, with `effects` over it in its chain.
fn with_a_matte(file: &mut File, effects: &[u32]) -> (crate::model::Project, Vec<Note>) {
    let source = file.media("a.mov", [200, 100], 10.0);
    let track = file.still(1, 3, "7");
    let luma = file.still(2, 7, "1");
    let matte = file.component("EX.ADBE Legacy Key Track Matte", &[track, luma]);
    let cut = file.clip(
        "cut",
        source,
        [0.0, 2.0],
        Settings {
            components: [effects, &[matte]].concat(),
            ..Settings::default()
        },
    );
    let shape = file.clip("shape", source, [1.0, 2.0], Settings::default());
    let low = file.track(3, &[cut], &[], "");
    let high = file.track(7, &[shape], &[], "");
    file.sequence("main", "Main", [200, 100], &[low, high], &[]);
    made(file)
}

#[test]
fn a_track_matte_cuts_its_clip_and_is_not_drawn_itself() {
    let (project, notes) = with_a_matte(&mut File::default(), &[]);
    assert!(notes.is_empty(), "{notes:?}");
    let main = composition(&project, "Main");
    let layers: Vec<_> = main
        .layers
        .iter()
        .map(|layer| {
            (
                layer.name.as_str(),
                layer.switches.enabled,
                layer.track_matte,
            )
        })
        .collect();
    assert_eq!(
        layers,
        [
            ("shape", false, TrackMatte::None),
            ("cut", true, TrackMatte::Luma),
            ("cut matte", false, TrackMatte::None)
        ]
    );
    assert_eq!(main.layers[1].matte_layer, Some(main.layers[2].id));
    assert_eq!(composition(&project, "cut matte").layers[0].name, "shape");
}

#[test]
fn an_effect_over_a_matte_changes_the_clip_with_its_cut() {
    let mut file = File::default();
    let blur = file.component("EX.ADBE Gaussian Blur 2", &[]);
    let (project, _) = with_a_matte(&mut file, &[blur]);
    let main = composition(&project, "Main");
    let outer = &main.layers[1];
    assert_eq!((outer.name.as_str(), outer.matte_layer), ("cut", None));
    let inner = composition(&project, "cut");
    let layers: Vec<_> = inner
        .layers
        .iter()
        .map(|layer| (layer.name.as_str(), layer.track_matte))
        .collect();
    assert_eq!(
        layers,
        [("cut", TrackMatte::Luma), ("cut matte", TrackMatte::None)]
    );
}

#[test]
fn a_matte_without_a_picture_leaves_its_clip_uncut_and_says_so() {
    let mut file = File::default();
    let track = file.still(1, 3, "9");
    let matte = file.component("EX.ADBE Legacy Key Track Matte", &[track]);
    let (layer, notes) = one(
        &mut file,
        Settings {
            components: vec![matte],
            ..Settings::default()
        },
    );
    assert_eq!(layer.matte_layer, None);
    assert_eq!(
        whats(&notes),
        ["a matte track with no picture there (drawn uncut)"]
    );
}

#[test]
fn one_camera_of_a_sequence_is_its_track_alone() {
    let mut file = File::default();
    let source = file.media("a.mov", [200, 100], 10.0);
    let tracks: Vec<u32> = ["one", "two"]
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let clip = file.clip(name, source, [0.0, 2.0], Settings::default());
            file.track(i as u32 + 1, &[clip], &[], "")
        })
        .collect();
    file.sequence("cameras", "Cameras", [200, 100], &tracks, &[]);
    let nested = file.nested("cameras");
    let clip = file.clip(
        "cut",
        nested,
        [0.0, 1.0],
        Settings {
            clip: element("IsMulticam", "true") + &element("SelectedTrackIndex", "1"),
            ..Settings::default()
        },
    );
    file.main(&[clip]);
    let (project, _) = made(&file);
    let alone = composition(&project, "Cameras camera 2");
    let names: Vec<_> = alone
        .layers
        .iter()
        .map(|layer| layer.name.as_str())
        .collect();
    assert_eq!(names, ["two"]);
}

#[test]
fn a_sound_plays_at_its_level_in_decibels() {
    let mut file = File::default();
    let music = file.sound("music.wav", 30.0);
    let levels = [("Mute", "0.0889139696955"), ("Bypass", "0.25")]
        .iter()
        .enumerate()
        .map(|(i, (first, level))| {
            let volume = file.volume(first, level);
            let start = i as f64;
            file.heard(
                "music",
                music,
                [start, start + 1.0],
                Settings {
                    components: vec![volume],
                    ..Settings::default()
                },
            )
        })
        .collect::<Vec<_>>();
    let audio = file.track(1, &levels, &[], "");
    file.sequence("main", "Main", [200, 100], &[], &[audio]);
    let (project, _) = made(&file);
    for layer in &composition(&project, "Main").layers {
        let level = still(layer, &["ADBE Audio Group", "ADBE Audio Levels"]);
        let Some(Value::Vector2([left, right])) = level else {
            panic!("{level:?}");
        };
        // Half as loud, in both of the scales files have had.
        assert!((left + 6.0206).abs() < 1e-4, "{left}");
        assert_eq!(left, right);
    }
}

#[test]
fn the_sound_of_a_nested_sequence_plays_with_its_picture() {
    let mut file = File::default();
    file.sequence("inner", "Inner", [200, 100], &[], &[]);
    let nested = file.nested("inner");
    let picture = file.clip("Inner", nested, [0.0, 1.0], Settings::default());
    let alone = file.clip("Inner", nested, [2.0, 3.0], Settings::default());
    let heard = file.heard("Inner", nested, [0.0, 1.0], Settings::default());
    let video = file.track(1, &[picture, alone], &[], "");
    let audio = file.track(2, &[heard], &[], "");
    file.sequence("main", "Main", [200, 100], &[video], &[audio]);
    let (project, notes) = made(&file);
    let plays: Vec<bool> = composition(&project, "Main")
        .layers
        .iter()
        .map(|layer| layer.switches.audio)
        .collect();
    assert_eq!(plays, [false, true]);
    assert!(notes.is_empty(), "{notes:?}");
}

/// The layers of `Main`, which shows the sequence `Inner` as `pictures` and
/// plays it as `sounds`, each a span and its settings: the name of the item
/// each shows, and whether its picture and its sound are on.
fn shown_and_heard(
    pictures: Vec<([f64; 2], Settings)>,
    sounds: Vec<([f64; 2], Settings)>,
    transition: Option<[f64; 2]>,
) -> (Vec<(String, bool, bool)>, crate::model::Project) {
    let mut file = File::default();
    let voice = file.sound("voice.wav", 30.0);
    let spoken = file.heard("voice", voice, [0.0, 9.0], Settings::default());
    let speech = file.track(9, &[spoken], &[], "");
    let still = file.media("a.png", [200, 100], 0.0);
    let seen = file.clip("a", still, [0.0, 9.0], Settings::default());
    let picture = file.track(8, &[seen], &[], "");
    file.sequence("inner", "Inner", [200, 100], &[picture], &[speech]);
    let nested = file.nested("inner");
    let transitions: Vec<u32> = transition
        .map(|span| file.transition("EX.ADBE Cross Dissolve New", span, ""))
        .into_iter()
        .collect();
    let pictures: Vec<u32> = pictures
        .into_iter()
        .map(|(span, with)| file.clip("nest", nested, span, with))
        .collect();
    let sounds: Vec<u32> = sounds
        .into_iter()
        .enumerate()
        .map(|(i, (span, with))| {
            let heard = file.heard("nest", nested, span, with);
            file.track(20 + i as u32, &[heard], &[], "")
        })
        .collect();
    let video = file.track(1, &pictures, &transitions, "");
    file.sequence("main", "Main", [200, 100], &[video], &sounds);
    let (project, notes) = made(&file);
    assert!(notes.is_empty(), "{notes:?}");
    let layers = composition(&project, "Main")
        .layers
        .iter()
        .map(|layer| {
            let shown = project
                .items
                .iter()
                .find(|item| Some(item.id) == layer.source);
            (
                shown.expect("an item").name.clone(),
                layer.switches.enabled,
                layer.switches.audio,
            )
        })
        .collect();
    (layers, project)
}

fn plain(span: [f64; 2]) -> ([f64; 2], Settings) {
    (span, Settings::default())
}

#[test]
fn a_nested_sequence_heard_past_its_picture_has_a_layer_of_its_sound() {
    let (layers, project) = shown_and_heard(vec![plain([0.0, 1.0])], vec![plain([0.0, 2.0])], None);
    assert_eq!(
        layers,
        [
            ("Inner".to_owned(), true, false),
            ("Inner sound".to_owned(), true, true)
        ]
    );
    let heard = &composition(&project, "Inner sound").layers;
    let names: Vec<_> = heard.iter().map(|layer| layer.name.as_str()).collect();
    assert_eq!(names, ["voice"]);
}

#[test]
fn a_nested_sequence_may_be_heard_without_a_picture_and_more_than_once() {
    let (layers, _) = shown_and_heard(Vec::new(), vec![plain([0.0, 2.0]), plain([0.0, 2.0])], None);
    let sound = ("Inner sound".to_owned(), true, true);
    assert_eq!(layers, [sound.clone(), sound]);
}

#[test]
fn a_picture_plays_only_one_of_the_sounds_beside_it() {
    let (layers, _) = shown_and_heard(
        vec![plain([0.0, 2.0])],
        vec![plain([0.0, 2.0]), plain([0.0, 2.0])],
        None,
    );
    assert_eq!(
        layers,
        [
            ("Inner".to_owned(), true, true),
            ("Inner sound".to_owned(), true, true)
        ]
    );
}

#[test]
fn the_sound_of_a_picture_that_is_off_still_plays() {
    let off = Settings {
        item: element("IsMuted", "true"),
        ..Settings::default()
    };
    let (layers, _) = shown_and_heard(vec![([0.0, 2.0], off)], vec![plain([0.0, 2.0])], None);
    assert_eq!(
        layers,
        [
            ("Inner".to_owned(), false, false),
            ("Inner sound".to_owned(), true, true)
        ]
    );
}

#[test]
fn a_transition_does_not_lengthen_the_sound() {
    let (layers, project) = shown_and_heard(
        vec![plain([0.0, 2.0]), plain([2.0, 4.0])],
        vec![plain([0.0, 2.0])],
        Some([1.5, 2.5]),
    );
    assert_eq!(
        layers,
        [
            ("Inner".to_owned(), true, false),
            ("Inner".to_owned(), true, false),
            ("Inner sound".to_owned(), true, true)
        ]
    );
    let sound = &composition(&project, "Main").layers[2];
    assert_eq!([sound.in_point, sound.out_point], [0.0, 2.0]);
}

#[test]
fn a_nested_sequence_fading_twice_keeps_the_level_of_its_sound() {
    let mut file = File::default();
    file.sequence("inner", "Inner", [200, 100], &[], &[]);
    let nested = file.nested("inner");
    let keyed = file.keyed(
        1,
        2,
        &[0.0, 2.0].map(|at| format!("{},{},0,0,0,0,0,0", ticks(at), at * 50.0)),
    );
    let opacity = file.component("EX.ADBE Opacity", &[keyed]);
    let picture = file.clip(
        "nest",
        nested,
        [0.0, 2.0],
        Settings {
            components: vec![opacity],
            ..Settings::default()
        },
    );
    // Wholly within its clip, the fade leaves the sound with its picture.
    let fade = file.transition("EX.ADBE Cross Dissolve New", [1.0, 2.0], "");
    let quiet = file.volume("Bypass", "0.25");
    let heard = file.heard(
        "nest",
        nested,
        [0.0, 2.0],
        Settings {
            components: vec![quiet],
            ..Settings::default()
        },
    );
    let video = file.track(1, &[picture], &[fade], "");
    let audio = file.track(2, &[heard], &[], "");
    file.sequence("main", "Main", [200, 100], &[video], &[audio]);
    let (project, _) = made(&file);
    let layers = &composition(&project, "Main").layers;
    assert_eq!(layers.len(), 1);
    let level = still(&layers[0], &["ADBE Audio Group", "ADBE Audio Levels"]);
    assert!(
        matches!(level, Some(Value::Vector2([left, _])) if (left + 6.0206).abs() < 1e-4),
        "{level:?}"
    );
}

#[test]
fn an_adjustment_clip_shows_nothing_of_its_own() {
    let (layer, _) = one(
        &mut File::default(),
        Settings {
            picture: element("AdjustmentLayer", "true"),
            ..Settings::default()
        },
    );
    assert!(layer.switches.adjustment);
}

#[rstest]
#[case::bare(&[], &["the blend mode of an adjustment clip without effects (it changes nothing)"])]
#[case::with_an_effect(&["EX.ADBE Invert"], &[])]
fn a_blend_mode_needs_an_effect_on_an_adjustment_clip(
    #[case] effects: &[&str],
    #[case] expected: &[&str],
) {
    let mut file = File::default();
    let screen = file.still(3, 7, "10");
    let mut components = vec![file.component("EX.ADBE Opacity", &[screen])];
    components.extend(effects.iter().map(|name| file.component(name, &[])));
    let (layer, notes) = one(
        &mut file,
        Settings {
            picture: element("AdjustmentLayer", "true"),
            components,
            ..Settings::default()
        },
    );
    assert_eq!(layer.blend_mode, BlendMode::Screen);
    assert_eq!(whats(&notes), expected);
}

#[test]
fn a_frame_no_composition_can_have_is_noted() {
    let mut file = File::default();
    file.sequence("main", "Main", [100_000, 0], &[], &[]);
    let (project, notes) = made(&file);
    let main = composition(&project, "Main");
    assert_eq!([main.width, main.height], FALLBACK_SIZE);
    assert_eq!(notes.len(), 1);
}

#[test]
fn a_matte_fills_each_frame_it_is_shown_in() {
    let mut file = File::default();
    let black = file.media(&u32::from_be_bytes(*b"BLAK").to_string(), [0, 0], 0.0);
    for (uid, size) in [("small", [20, 10]), ("large", [40, 30])] {
        let clip = file.clip("Black", black, [0.0, 1.0], Settings::default());
        let track = file.track(1, &[clip], &[], "");
        file.sequence(uid, uid, size, &[track], &[]);
    }
    let (project, _) = made(&file);
    let sizes: Vec<_> = project
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Footage(footage) => Some([footage.width, footage.height]),
            _ => None,
        })
        .collect();
    assert_eq!(sizes, [[20, 10], [40, 30]]);
}
