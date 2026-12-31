//! Unit tests for `src/drp/layers.rs`: small projects written by hand, as
//! the layers they become.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::super::read;
use super::super::test_support::{
    Set, clip, file, film, grade, holds, passing, sequence, set, shows, sound, timeline, track,
    transition,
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
    let near = |time: f64| (time * 1e6).round() / 1e6;
    keys.iter()
        .map(|key| (near(key.time), shown(&key.value)))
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
    // 200 px high into 100, so 50 wide: right a quarter of that, up a tenth
    // of its height.
    assert_eq!(vector("ADBE Scale"), [1.0, 1.5]);
    assert_eq!(vector("ADBE Position"), [112.5, 40.0]);
    let Some(Stream::Static(Value::Path(outline))) = transform(layer, "ADBE Mask Shape") else {
        panic!("a mask");
    };
    let points: Vec<[f64; 2]> = outline.vertices.iter().map(|vertex| vertex.point).collect();
    assert_eq!(points, [[0.0, 0.0], [0.75, 0.0], [0.75, 1.0], [0.0, 1.0]]);
}

#[test]
fn a_crop_that_stays_in_the_frame_is_one_of_the_frame_however_it_lies() {
    let settings = set(&[
        (4, &[(40, Set::Real(0.25)), (42, Set::Real(2.0))]),
        (6, &[(54, Set::Real(0.25)), (151, Set::Switch(true))]),
    ]);
    let layered = layered(&over(&[track(
        "Film",
        0,
        &[clip("wide", [36_000, 50, 0], &settings)],
        "",
    )]));
    assert_eq!(told(&layered), Vec::<String>::new());
    let layer = &composition(&layered, "Film").layers[0];
    let Some(Stream::Static(Value::Path(outline))) = transform(layer, "ADBE Mask Shape") else {
        panic!("a mask");
    };
    // 200 px wide, twice that, and 50 px to the right: the frame's 50 is 0
    // of it and a quarter of what is left of the middle.
    let across: Vec<f64> = outline.vertices.iter().map(|v| v.point[0]).collect();
    assert_eq!(across, [0.25, 0.625, 0.625, 0.25]);
}

#[test]
fn a_film_that_starts_between_millionths_plays_a_hair_ahead() {
    let led = |start: f64, stretch: f64| {
        let mut layer = Layer::new(
            1,
            "film",
            LayerKind::Av,
            Span {
                start: 0.0,
                end: 1.0,
            },
        );
        (layer.start_time, layer.stretch) = (start, stretch);
        lead(&mut layer, 0.001);
        layer.start_time
    };
    assert_eq!(led(0.5, 1.0), 0.5);
    assert_eq!(led(1.0 / 3.0, 1.0), 1.0 / 3.0 - 0.001);
    // As much of its own time, however slow it plays.
    assert_eq!(led(0.0, 2.0 / 3.0), -0.001 * 2.0 / 3.0);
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
    // Each frame is mixed as in its middle.
    assert_eq!(opacity(into), [(1.45, 0.0), (2.45, 1.0)]);
    // What is covered stays whole, so nothing below shows through.
    assert_eq!(opacity(out), []);
    // The source goes on under the dissolve as without it.
    assert_eq!(into.start_time, 1.0);
}

/// Two pictures a quarter of the frame each that a dissolve joins.
fn small_ones(below: Option<String>) -> Vec<u8> {
    let small = set(&[(4, &[(42, Set::Real(0.5)), (43, Set::Real(0.5))])]);
    let over_it = track(
        "Film",
        0,
        &[
            clip("wide", [36_000, 20, 0], &small),
            clip("wide", [36_020, 30, 10], &small),
            passing(18, [36_015, 10], &[]),
        ],
        "",
    );
    over(&below.into_iter().chain([over_it]).collect::<Vec<_>>())
}

#[test]
fn two_pictures_that_hide_nothing_of_each_other_are_added() {
    let layered = layered(&small_ones(None));
    assert_eq!(told(&layered), Vec::<String>::new());
    let layers = &composition(&layered, "Film").layers;
    let mut found: Vec<_> = layers
        .iter()
        .map(|layer| (layer.in_point, layer.out_point, layer.blend_mode))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    assert_eq!(
        found,
        [
            (0.0, 1.5, BlendMode::Normal),
            (1.5, 2.5, BlendMode::Add),
            (1.5, 2.5, BlendMode::Normal),
            (2.5, 5.0, BlendMode::Normal),
        ]
    );
    let into = layers
        .iter()
        .find(|layer| layer.blend_mode == BlendMode::Add);
    assert_eq!(opacity(into.expect("it")), [(1.45, 0.0), (2.45, 1.0)]);
}

#[test]
fn they_are_added_before_they_are_laid_over_a_track() {
    let below = track("Film", 0, &[clip("wide", [36_000, 50, 0], "")], "");
    let layered = layered(&small_ones(Some(below)));
    let film = composition(&layered, "Film");
    let kinds = film.layers.iter().map(|layer| layer.blend_mode);
    assert!(kinds.into_iter().all(|mode| mode == BlendMode::Normal));
    let mixed = composition(&layered, "wide to wide");
    let modes: Vec<BlendMode> = mixed.layers.iter().map(|layer| layer.blend_mode).collect();
    assert_eq!(modes, [BlendMode::Add, BlendMode::Normal]);
    let shown = film
        .layers
        .iter()
        .find(|layer| layer.name == "wide to wide");
    let shown = shown.expect("a layer");
    assert_eq!(
        (shown.in_point, shown.out_point, shown.start_time),
        (1.5, 2.5, 0.0)
    );
}

#[test]
fn a_film_that_falls_between_its_frames_is_a_mix_of_two() {
    let slow = "<MediaTimemapBA>0240140000000000000000000000000000400400000000000000000000000000004014000000000000</MediaTimemapBA>";
    let settings = set(&[(44, &[(91, Set::Choice(2))])]);
    let layered = layered(&over(&[track(
        "Film",
        0,
        &[clip("wide", [36_000, 4, 0], &format!("{settings}{slow}"))],
        "",
    )]));
    let names: Vec<&str> = layered
        .project
        .items
        .iter()
        .map(|item| item.name.as_str())
        .collect();
    assert!(names.contains(&"Film"), "{names:?}");
    assert_eq!(
        told(&layered)
            .iter()
            .filter(|told| told.contains("91"))
            .count(),
        0
    );
}

#[test]
fn a_clip_that_the_next_does_not_cover_goes_as_the_next_comes() {
    let layered = joined("tall", "Cross Dissolve", [36_015, 10]);
    let film = composition(&layered, "Film");
    assert_eq!(opacity(&film.layers[1]), [(1.45, 1.0), (2.45, 0.0)]);
}

/// The layers of the film of two clips, the second `into`, that a transition
/// of the kind `kind` over a second about the cut at 2 joins, from the top.
fn passed(into: &str, kind: u64) -> Vec<Layer> {
    let layered = layered(&over(&[track(
        "Film",
        0,
        &[
            clip("wide", [36_000, 20, 0], ""),
            clip(into, [36_020, 30, 10], ""),
            passing(kind, [36_015, 10], &[(1, Set::Usual)]),
        ],
        "",
    )]));
    assert_eq!(told(&layered), Vec::<String>::new());
    composition(&layered, "Film").layers.clone()
}

/// The masks of `layer`: how each counts, and the corners it goes through.
fn masks(layer: &Layer) -> Vec<(u32, Stream)> {
    let groups = layer
        .properties
        .children
        .iter()
        .filter_map(|child| match child {
            Child::Group(group) if group.match_name == groups::MASKS => Some(&group.children),
            _ => None,
        });
    let masks = groups.flatten().filter_map(|child| match child {
        Child::Group(mask) => Some(mask),
        Child::Property(_) => None,
    });
    masks
        .map(|mask| {
            let Some(Child::Property(shape)) = mask.children.first() else {
                panic!("a shape");
            };
            let mode = mask.mask.expect("the settings of a mask").mode;
            (mode, shape.value.clone())
        })
        .collect()
}

/// The corners of the path `shape` has at its last key.
fn ends(shape: &Stream) -> Vec<[f64; 2]> {
    let last = match shape {
        Stream::Static(value) => value,
        Stream::Animated(keys) => &keys.last().expect("a key").value,
    };
    let Value::Path(outline) = last else {
        panic!("a path");
    };
    let near = |n: f64| (n * 1e6).round() / 1e6;
    let points = outline.vertices.iter().map(|vertex| vertex.point);
    points.map(|point| point.map(near)).collect()
}

/// The keys of the place of `layer`, each a time and where it is across.
fn across(layer: &Layer) -> Vec<(f64, f64)> {
    let Some(Stream::Animated(keys)) = transform(layer, "ADBE Position") else {
        return Vec::new();
    };
    let at = |value: &Value| match value {
        Value::Vector3([x, ..]) => *x,
        other => panic!("{other:?}"),
    };
    keys.iter().map(|key| (key.time, at(&key.value))).collect()
}

#[test]
fn a_wipe_shows_the_next_clip_inside_a_shape_that_grows() {
    let layers = passed("wide", 24);
    let [into, out] = layers.as_slice() else {
        panic!("two layers");
    };
    assert_eq!((into.in_point, out.out_point), (1.5, 2.5));
    assert_eq!((opacity(into), opacity(out)), (vec![], vec![]));
    let [(1, shape)] = &masks(into)[..] else {
        panic!("one mask that adds");
    };
    let sides: Vec<f64> = ends(shape).iter().map(|[x, _]| *x).collect();
    assert_eq!(sides, [0.0, 1.0, 1.0, 0.0]);
    let Stream::Animated(keys) = shape else {
        panic!("a shape that grows");
    };
    let times: Vec<f64> = keys.iter().map(|key| key.time).collect();
    assert_eq!(times, [1.5, 2.5]);
    // What is covered needs no shape of its own.
    assert!(masks(out).is_empty());
}

#[test]
fn a_clip_the_next_does_not_cover_loses_the_shape_the_next_comes_in() {
    // A frame 200 wide has two of the picture 50 wide on each side of it.
    let layers = passed("tall", 24);
    let [(1, shape)] = &masks(&layers[0])[..] else {
        panic!("one mask that adds");
    };
    let sides: Vec<f64> = ends(shape).iter().map(|[x, _]| *x).collect();
    assert_eq!(sides, [-1.5, 2.5, 2.5, -1.5]);
    let [(2, _)] = &masks(&layers[1])[..] else {
        panic!("one mask that takes away");
    };
}

#[test]
fn a_push_moves_both_and_a_slide_the_next_alone() {
    let pushed = passed("wide", 100);
    assert_eq!(across(&pushed[0]), [(1.5, -100.0), (2.5, 100.0)]);
    assert_eq!(across(&pushed[1]), [(1.5, 100.0), (2.5, 300.0)]);
    // The frame is what moves, so a smaller picture takes its edges along.
    let slid = passed("tall", 98);
    assert_eq!(across(&slid[0]), [(1.5, -100.0), (2.5, 100.0)]);
    assert_eq!(masks(&slid[0]).len(), 1);
    assert_eq!(across(&slid[1]), []);
}

#[test]
fn a_clip_that_parts_is_in_halves_over_the_next() {
    let layers = passed("wide", 96);
    let [right, left, into, out] = layers.as_slice() else {
        panic!("the clip before, the next, and two halves");
    };
    assert_eq!((out.in_point, out.out_point), (0.0, 1.5));
    assert_eq!((into.in_point, into.out_point), (1.5, 5.0));
    for (half, to, sides) in [(left, 0.0, [0.0, 0.5]), (right, 200.0, [0.5, 1.0])] {
        assert_eq!((half.in_point, half.out_point), (1.5, 2.5));
        assert_eq!(across(half), [(1.5, 100.0), (2.5, to)]);
        let [(1, shape)] = &masks(half)[..] else {
            panic!("one mask");
        };
        let ends = ends(shape);
        assert_eq!([ends[0][0], ends[1][0]], sides);
    }
    // Four quarters, the next and the one before.
    assert_eq!(passed("wide", 114).len(), 6);
}

#[test]
fn a_clip_that_is_added_is_so_only_while_both_are_there() {
    for (kind, blend) in [(20, BlendMode::Add), (104, BlendMode::LighterLuma)] {
        let layers = passed("wide", kind);
        let [into, mixed, out] = layers.as_slice() else {
            panic!("the next clip twice, and the one before");
        };
        assert_eq!((mixed.in_point, mixed.out_point), (1.5, 2.5));
        assert_eq!((into.in_point, into.out_point), (2.5, 5.0));
        assert_eq!(
            [into.blend_mode, mixed.blend_mode, out.blend_mode],
            [BlendMode::Normal, blend, BlendMode::Normal]
        );
        let white = |layer: &Layer| match transform(layer, "ADBE Pro Levels2-0008") {
            Some(Stream::Animated(keys)) => {
                let near = |time: f64| (time * 1e6).round() / 1e6;
                let level = |value: &Value| match value {
                    Value::Number(n) => *n,
                    other => panic!("{other:?}"),
                };
                let keys = keys.iter();
                keys.map(|key| (near(key.time), level(&key.value)))
                    .collect()
            }
            _ => Vec::new(),
        };
        assert_eq!(white(mixed), [(1.45, 0.0), (1.95, 1.0)]);
        assert_eq!(white(out), [(1.95, 1.0), (2.45, 0.0)]);
        assert_eq!(white(into), []);
    }
}

#[test]
fn a_dip_goes_through_black_over_both() {
    let layers = passed("wide", 22);
    let [dip, into, out] = layers.as_slice() else {
        panic!("a black, and two clips");
    };
    assert_eq!(opacity(dip), [(1.45, 0.0), (1.95, 1.0), (2.45, 0.0)]);
    assert_eq!((into.in_point, out.out_point), (2.0, 2.0));
}

#[test]
fn a_shape_is_not_cut_from_a_picture_that_leans() {
    let leans = set(&[(4, &[(46, Set::Real(0.2))])]);
    let layered = layered(&over(&[track(
        "Film",
        0,
        &[
            clip("wide", [36_000, 20, 0], ""),
            clip("wide", [36_020, 30, 10], &leans),
            passing(24, [36_015, 10], &[(9, Set::Real(0.5))]),
        ],
        "",
    )]));
    assert_eq!(
        told(&layered),
        ["Film/video 1: the transition `Transition` (a cut in its place)"]
    );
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
    &set(&[(4, &[(42, Set::Real(-1.0))])]), "the parameter 42 of its transform, -1 (left out)")]
#[case::a_lean_past_the_eye(
    &set(&[(4, &[(46, Set::Real(5.0))])]), "a picture that leans past the one who looks (left upright)")]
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
fn what_is_switched_off_plays_nothing() {
    let on = |name: &str, more: &str| clip(name, [36_000, 50, 0], more);
    let layered = layered(&over(&[
        track("Film", 0, &[on("wide", "")], ""),
        track("Film", 0, &[on("tall", "<Flags>2</Flags>")], ""),
        track("Film", 0, &[on("still", "")], "<Flags>2</Flags>"),
    ]));
    assert_eq!(told(&layered), Vec::<String>::new());
    let layers = &composition(&layered, "Film").layers;
    let names: Vec<&str> = layers.iter().map(|layer| layer.name.as_str()).collect();
    assert_eq!(names, ["wide"]);
}

#[test]
fn a_track_says_its_switches_and_subtitles_are_left_out() {
    let layered = layered(&over(&[
        track(
            "Film",
            0,
            &[clip("wide", [36_000, 50, 0], "")],
            "<UserDefinedName>Base</UserDefinedName><Flags>4</Flags>",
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
            "Film/Base: the switches 4 of a track, whose meaning is not known (taken as on)",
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
