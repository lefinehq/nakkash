//! Unit tests for `src/drp/layers.rs`: small projects written by hand, as
//! the layers they become.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::super::read;
use super::super::test_support::{
    Set, clip, file, film, grade, holds, sequence, set, shows, sound, timeline, track, transition,
};
use super::*;
use crate::format::{Layered, Opened};
use crate::map::{Import, Options};

/// The project of `file`, mapped, with its notes.
fn layered(file: &[u8]) -> Layered<'static> {
    let project = read(file).expect("reads");
    let layered = project.layered();
    Layered {
        project: Cow::Owned(layered.project.into_owned()),
        panel: Cow::Owned(layered.panel.into_owned()),
        embedded: Cow::Owned(layered.embedded.into_owned()),
        ..layered
    }
}

/// `file` as a scene, of its composition `comp`.
fn imported(file: &[u8], comp: Option<&str>) -> Import {
    let project = read(file).expect("reads");
    let options = Options {
        comp: comp.map(str::to_owned),
        ..Options::default()
    };
    project.layered().import(&options).expect("a scene")
}

/// The composition called `name`.
fn composition<'a>(layered: &'a Layered<'_>, name: &str) -> &'a Composition {
    let named = layered.project.items.iter().find(|item| item.name == name);
    match &named.expect("the item").kind {
        ItemKind::Composition(composition) => composition,
        other => panic!("{other:?}"),
    }
}

/// The notes, each with its place.
fn told(layered: &Layered<'_>) -> Vec<String> {
    let notes = layered.notes.iter();
    notes.map(|n| format!("{}: {}", n.at, n.what)).collect()
}

/// The files the tests show: one that fills the frame, one that is taller,
/// a still and a sound.
fn media() -> Vec<String> {
    vec![
        timeline("Film", 5.0),
        file("wide", [400, 200], 100, 10.0, true),
        file("tall", [100, 200], 100, 10.0, false),
        file("still", [200, 100], 1, 10.0, false),
        sound("music", 10),
    ]
}

/// The project whose timeline `Film` has `tracks`.
fn over(tracks: &[String]) -> Vec<u8> {
    film(&media(), tracks)
}

/// The value the layer's transform holds under `name`.
fn transform(layer: &Layer, name: &str) -> Option<Stream> {
    let mut groups = vec![&layer.properties];
    while let Some(group) = groups.pop() {
        for child in &group.children {
            match child {
                crate::model::Child::Group(inner) => groups.push(inner),
                crate::model::Child::Property(property) if property.match_name == name => {
                    return Some(property.value.clone());
                }
                crate::model::Child::Property(_) => {}
            }
        }
    }
    None
}

/// The keys of the opacity of `layer`, each a time and how much shows.
fn opacity(layer: &Layer) -> Vec<(f64, f64)> {
    let Some(Stream::Animated(keys)) = transform(layer, "ADBE Opacity") else {
        return Vec::new();
    };
    let shown = |value: &Value| match value {
        Value::Number(n) => (n * 1000.0).round() / 1000.0,
        other => panic!("{other:?}"),
    };
    keys.iter()
        .map(|key| (key.time, shown(&key.value)))
        .collect()
}

#[test]
fn clips_play_when_and_from_where_they_say_the_higher_track_over_the_lower() {
    let layered = layered(&over(&[
        track(
            "Film",
            0,
            &[
                clip("wide", [36_020, 30, 7], ""),
                clip("still", [36_000, 20, 99], ""),
            ],
            "",
        ),
        track("Film", 0, &[clip("tall", [36_010, 10, 0], "")], ""),
        track("Film", 1, &[clip("music", [36_000, 50, 20], "")], ""),
    ]));
    assert_eq!(told(&layered), Vec::<String>::new());
    let film = composition(&layered, "Film");
    assert_eq!((film.width, film.height), (200, 100));
    assert_eq!((film.frame_rate, film.duration), (10.0, 5.0));
    let layers: Vec<(&str, f64, f64, f64, bool)> = film
        .layers
        .iter()
        .map(|layer| {
            let (from, to) = (layer.in_point, layer.out_point);
            let near = |n: f64| (n * 1000.0).round() / 1000.0;
            let start = near(layer.start_time);
            (
                layer.name.as_str(),
                start,
                near(from),
                near(to),
                layer.switches.audio,
            )
        })
        .collect();
    assert_eq!(
        layers,
        [
            ("music", -2.0, 0.0, 5.0, true),
            ("tall", 1.0, 1.0, 2.0, false),
            ("wide", 1.3, 2.0, 5.0, false),
            ("still", 0.0, 0.0, 2.0, false),
        ]
    );
}

#[test]
fn a_picture_fits_the_frame_then_is_zoomed_moved_and_cut() {
    let settings = set(&[
        (2, &[(0, Set::Choice(5))]),
        (
            4,
            &[
                (40, Set::Real(0.25)),
                (41, Set::Real(0.1)),
                (42, Set::Real(2.0)),
                (43, Set::Real(3.0)),
            ],
        ),
        (6, &[(55, Set::Real(0.25))]),
    ]);
    let layered = layered(&over(&[track(
        "Film",
        0,
        &[clip("tall", [36_000, 50, 0], &settings)],
        "",
    )]));
    assert_eq!(told(&layered), Vec::<String>::new());
    let layer = &composition(&layered, "Film").layers[0];
    assert_eq!(layer.blend_mode, BlendMode::Screen);
    let vector = |name: &str| match transform(layer, name) {
        Some(Stream::Static(Value::Vector3([x, y, _]))) => [x, y],
        other => panic!("{other:?}"),
    };
    // 200 px high into 100, up a tenth of the frame.
    assert_eq!(vector("ADBE Scale"), [1.0, 1.5]);
    assert_eq!(vector("ADBE Position"), [150.0, 40.0]);
    let Some(Stream::Static(Value::Path(outline))) = transform(layer, "ADBE Mask Shape") else {
        panic!("a mask");
    };
    let points: Vec<[f64; 2]> = outline.vertices.iter().map(|vertex| vertex.point).collect();
    assert_eq!(points, [[0.0, 0.0], [0.75, 0.0], [0.75, 1.0], [0.0, 1.0]]);
}

/// The film of two clips that a transition over `[start, frames]` joins.
fn joined(into: &str, name: &str, over_frames: [i64; 2]) -> Layered<'static> {
    layered(&over(&[track(
        "Film",
        0,
        &[
            clip("wide", [36_000, 20, 0], ""),
            clip(into, [36_020, 30, 10], ""),
            transition(name, over_frames),
        ],
        "",
    )]))
}

#[test]
fn a_dissolve_brings_the_next_clip_in_over_the_one_before() {
    let layered = joined("wide", "Cross Dissolve", [36_015, 10]);
    assert_eq!(told(&layered), Vec::<String>::new());
    let [into, out] = composition(&layered, "Film").layers.as_slice() else {
        panic!("two layers");
    };
    assert_eq!((out.in_point, out.out_point), (0.0, 2.5));
    assert_eq!((into.in_point, into.out_point), (1.5, 5.0));
    assert_eq!(opacity(into), [(1.5, 0.0), (2.5, 1.0)]);
    // What is covered stays whole, so nothing below shows through.
    assert_eq!(opacity(out), []);
    // The source goes on under the dissolve as without it.
    assert_eq!(into.start_time, 1.0);
}

#[test]
fn a_clip_that_the_next_does_not_cover_goes_as_the_next_comes() {
    let layered = joined("tall", "Cross Dissolve", [36_015, 10]);
    let film = composition(&layered, "Film");
    assert_eq!(opacity(&film.layers[1]), [(1.5, 1.0), (2.5, 0.0)]);
}

#[test]
fn a_transition_that_is_not_known_is_a_cut_and_said() {
    let layered = joined("wide", "Barn Doors", [36_015, 10]);
    assert_eq!(
        told(&layered),
        ["Film/video 1: the transition `Barn Doors` (a cut in its place)"]
    );
    let film = composition(&layered, "Film");
    assert_eq!(
        (film.layers[0].in_point, film.layers[1].out_point),
        (2.0, 2.0)
    );
}

#[test]
fn sounds_fade_as_loud_as_the_curve_says() {
    let sounds = [
        clip("music", [36_000, 20, 0], ""),
        transition("Cross Fade 0DB", [36_010, 10]),
    ];
    let layered = layered(&over(&[track("Film", 1, &sounds, "")]));
    assert_eq!(told(&layered), Vec::<String>::new());
    let layer = &composition(&layered, "Film").layers[0];
    let Some(Stream::Animated(keys)) = transform(layer, "ADBE Audio Levels") else {
        panic!("levels");
    };
    let level = |at: usize| match keys[at].value {
        Value::Vector2([left, _]) => left,
        ref other => panic!("{other:?}"),
    };
    assert_eq!(keys.len(), 11);
    assert_eq!(level(0), 0.0);
    assert!((level(5) + 6.02).abs() < 0.01, "{}", level(5));
}

#[test]
fn a_compound_clip_is_a_composition_and_its_sound_another() {
    let mut media = media();
    media.push(sequence(
        "Sm2MpCompoundClip",
        "Group",
        [200, 100],
        20.0,
        [0.0, 4.0],
    ));
    let file = film(
        &media,
        &[
            track("Film", 0, &[clip("Group", [36_000, 40, 10], "")], ""),
            track("Film", 1, &[clip("Group", [36_000, 40, 10], "")], ""),
            track("Group", 0, &[clip("wide", [0, 80, 0], "")], ""),
            track("Group", 1, &[clip("wide", [0, 80, 0], "")], ""),
        ],
    );
    let layered = layered(&file);
    assert_eq!(told(&layered), Vec::<String>::new());
    let film = composition(&layered, "Film");
    // Ten of the frames of the timeline that shows it.
    assert_eq!(film.layers[0].start_time, -1.0);
    assert_eq!(composition(&layered, "Group").layers.len(), 2);
    let sound = composition(&layered, "Group sound");
    assert_eq!(sound.layers.len(), 1);
    let group = layered.project.items.iter().find(|i| i.name == "Group");
    assert_eq!(sound.part_of, group.map(|item| item.id));
    // The film is the only root.
    assert_eq!(imported(&file, None).mapping.scene, "Film");
}

#[test]
fn a_multicam_clip_shows_the_angle_it_says() {
    let mut media = media();
    media.push(sequence(
        "Sm2MpMulticamClip",
        "Cameras",
        [200, 100],
        10.0,
        [0.0, 5.0],
    ));
    let file = film(
        &media,
        &[
            track(
                "Film",
                0,
                &[
                    clip("Cameras", [36_000, 20, 0], &shows("Camera 2")),
                    clip("Cameras", [36_020, 20, 0], &shows("Camera 9")),
                ],
                "",
            ),
            track(
                "Cameras",
                0,
                &[clip("wide", [0, 50, 0], "")],
                &holds("Camera 1"),
            ),
            track(
                "Cameras",
                0,
                &[clip("tall", [0, 50, 0], "")],
                &holds("Camera 2"),
            ),
        ],
    );
    let layered = layered(&file);
    assert_eq!(
        told(&layered),
        ["Film/video 1/Cameras: an angle the multicam clip does not have (drawn as nothing)"]
    );
    let angle = composition(&layered, "Cameras Camera 2");
    assert_eq!(angle.layers.len(), 1);
    assert_eq!(angle.layers[0].name, "tall");
    assert_eq!(imported(&file, None).mapping.scene, "Film");
}

#[test]
fn a_timeline_that_shows_itself_is_drawn_as_nothing_there() {
    let media = [timeline("A", 1.0), timeline("B", 1.0)];
    let file = film(
        &media,
        &[
            track("A", 0, &[clip("B", [36_000, 10, 0], "")], ""),
            track("B", 0, &[clip("A", [36_000, 10, 0], "")], ""),
        ],
    );
    let layered = layered(&file);
    let told = told(&layered);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].ends_with("a timeline that shows itself (drawn as nothing here)"));
}

#[test]
fn several_timelines_are_a_choice_and_an_empty_one_is_none() {
    let mut media = media();
    media.extend([timeline("Other", 5.0), timeline("Empty", 0.0)]);
    let file = film(
        &media,
        &[
            track("Film", 0, &[clip("wide", [36_000, 10, 0], "")], ""),
            track("Other", 0, &[clip("wide", [36_000, 10, 0], "")], ""),
            track("Empty", 0, &[], ""),
        ],
    );
    let project = read(&file).expect("reads");
    let error = project
        .layered()
        .import(&Options::default())
        .expect_err("which one");
    assert!(error.message.contains("`Film` (id "), "{}", error.message);
    assert!(error.message.contains("`Other` (id "), "{}", error.message);
    assert!(!error.message.contains("Empty"), "{}", error.message);
    assert_eq!(imported(&file, Some("Other")).mapping.scene, "Other");
}

#[rstest]
#[case::a_mode_without_a_counterpart(
    &set(&[(2, &[(0, Set::Choice(30))])]), "the composite mode 30 (laid over as it is)")]
#[case::a_setting(
    &set(&[(4, &[(46, Set::Real(5.0))])]), "the parameter 46 of its transform, 5 (left out)")]
#[case::a_speed(
    "<MediaTimemapBA>0240140000000000000000000000000000400400000000000000000000000000004014000000000000</MediaTimemapBA>",
    "a speed of 200 % (it plays at 100 %)"
)]
#[case::a_curve(
    "<MediaTimemapBA>00000001</MediaTimemapBA>",
    "a change of its speed (it plays at 100 %)"
)]
fn what_is_not_carried_over_is_said(#[case] more: &str, #[case] what: &str) {
    let layered = layered(&over(&[track(
        "Film",
        0,
        &[clip("wide", [36_000, 50, 0], more)],
        "",
    )]));
    assert_eq!(told(&layered), [format!("Film/video 1/wide: {what}")]);
    assert_eq!(composition(&layered, "Film").layers.len(), 1);
}

#[test]
fn a_track_says_its_switches_and_subtitles_are_left_out() {
    let layered = layered(&over(&[
        track(
            "Film",
            0,
            &[clip("wide", [36_000, 50, 0], "")],
            "<UserDefinedName>Base</UserDefinedName><Flags>6</Flags>",
        ),
        track("Film", 2, &[clip("wide", [36_000, 50, 0], "")], ""),
        track(
            "Film",
            1,
            &[clip(
                "wide",
                [36_000, 50, 0],
                "<MediaTrackIdx>1</MediaTrackIdx>",
            )],
            "",
        ),
    ]));
    assert_eq!(
        told(&layered),
        [
            "Film/Base: the switches 6 of a track, whose meaning is not known (taken as on)",
            "Film: 1 subtitles, or clips of another kind (left out)",
            "Film/audio 1/wide: the sound 2 of its file (its first plays)",
        ]
    );
}

#[test]
fn a_clip_without_a_source_is_its_file_or_nothing() {
    let bare = |name: &str, more: &str| {
        format!(
            "<Element><Sm2TiVideoClip><Name>{name}</Name><Start>36000</Start><Duration>10</Duration>\
             {more}</Sm2TiVideoClip></Element>"
        )
    };
    let layered = layered(&over(&[track(
        "Film",
        0,
        &[
            bare("gone", "<MediaRef>nowhere</MediaRef>"),
            bare("lost", "<MediaFilePath>/x/lost.mov</MediaFilePath>"),
            bare("over", "<PrettyType>Adjustment Clip</PrettyType>"),
            bare("nothing", ""),
        ],
        "",
    )]));
    assert_eq!(
        told(&layered),
        [
            "Film/video 1/gone: a file the project does not describe (drawn as nothing)",
            "Film/video 1/over: a clip of the kind `Adjustment Clip` (drawn as nothing)",
            "Film/video 1/nothing: a clip that says not what it shows (drawn as nothing)",
        ]
    );
    let film = composition(&layered, "Film");
    assert_eq!(film.layers.len(), 1);
    let item = layered
        .project
        .items
        .iter()
        .find(|item| Some(item.id) == film.layers[0].source);
    let ItemKind::Footage(footage) = &item.expect("its file").kind else {
        panic!("a file");
    };
    let path = Some("/x/lost.mov".to_owned());
    assert_eq!(footage.source, Source::File { path });
}

#[test]
fn a_whole_project_imports_as_a_scene() {
    let file = over(&[
        track(
            "Film",
            0,
            &[
                clip("wide", [36_000, 20, 0], ""),
                clip("wide", [36_020, 30, 10], ""),
                transition("Cross Dissolve", [36_015, 10]),
            ],
            "",
        ),
        track(
            "Film",
            0,
            &[clip(
                "tall",
                [36_000, 50, 0],
                &set(&[(4, &[(40, Set::Real(0.25))])]),
            )],
            "",
        ),
        track("Film", 1, &[clip("music", [36_000, 50, 0], "")], ""),
    ]);
    let import = imported(&file, None);
    let scene = nakkash_format::write_document(&import.json);
    insta::assert_snapshot!(format!("{scene}\n{}", import.mapping));
}

#[rstest]
#[case::the_active_version_corrects(grade("b", &[("a", false), ("b", true)]), true)]
#[case::only_another_does(grade("b", &[("a", true), ("b", false)]), false)]
#[case::none_is_said_to_be_active(grade("", &[("a", false), ("b", true)]), true)]
#[case::it_has_no_versions(String::new(), false)]
fn a_grade_is_named_where_it_is_left_out(#[case] versions: String, #[case] graded: bool) {
    let film = film(
        &[
            timeline("Film", 5.0).replace("</Sm2Sequence>", &format!("{versions}</Sm2Sequence>")),
            file("wide", [400, 200], 100, 10.0, true),
        ],
        &[
            track("Film", 0, &[clip("wide", [36_000, 50, 0], &versions)], ""),
            track("Film", 1, &[clip("wide", [36_000, 50, 0], &versions)], ""),
        ],
    );
    let expected: &[&str] = match graded {
        true => &[
            "Film: its colour grade, which is not read (left out)",
            "Film/video 1/wide: its colour grade, which is not read (left out)",
        ],
        false => &[],
    };
    assert_eq!(told(&layered(&film)), expected);
    let printed = read(&film).expect("reads").to_string();
    assert_eq!(
        printed.contains("a colour grade (not read)"),
        graded,
        "{printed}"
    );
}
