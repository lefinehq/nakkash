//! Unit tests for `src/prproj/layers/fade.rs`: transitions as fades of the
//! clips they join, or a colour laid over them.

use pretty_assertions::assert_eq;

use super::BOTH_ADJUST;
use crate::format::Note;
use crate::model::{Child, Composition, ItemKind, Layer, Project, Stream, Value};
use crate::prproj::layers::layered;
use crate::prproj::test_support::{File, Settings, element, ticks};

/// The composition of two clips that meet at 2 s, joined by a transition
/// called `name` over `span`, the second one showing `into`; and the notes.
fn joined(name: &str, span: [f64; 2], graphic: bool) -> (Composition, Vec<Note>) {
    let mut file = File::default();
    let source = file.media("a.mov", [200, 100], 10.0);
    let into = match graphic {
        true => file.graphic([200, 100]),
        false => source,
    };
    let a = file.clip("a", source, [0.0, 2.0], Settings::default());
    let b = file.clip("b", into, [2.0, 4.0], Settings::default());
    let transition = file.transition(name, span, "");
    let track = file.track(1, &[a, b], &[transition], "");
    file.sequence("main", "Main", [200, 100], &[track], &[]);
    let (project, notes) = layered(&file.read());
    (main(project), notes)
}

fn main(project: Project) -> Composition {
    project
        .items
        .into_iter()
        .find_map(|item| match item.kind {
            ItemKind::Composition(composition) if item.name == "Main" => Some(composition),
            _ => None,
        })
        .expect("Main")
}

/// The keys of `layer`'s opacity, each its time and value.
fn opacity(layer: &Layer) -> Vec<(f64, f64)> {
    let keys = layer.properties.children.iter().find_map(|child| {
        let Child::Group(group) = child else {
            return None;
        };
        group.children.iter().find_map(|child| match child {
            Child::Property(property) if property.match_name == "ADBE Opacity" => {
                match &property.value {
                    Stream::Animated(keys) => Some(keys),
                    Stream::Static(_) => None,
                }
            }
            _ => None,
        })
    });
    keys.into_iter()
        .flatten()
        .map(|key| match key.value {
            Value::Number(n) => (key.time, n),
            ref other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn a_dissolve_shows_the_next_clip_over_the_last() {
    let (main, notes) = joined("EX.ADBE Cross Dissolve New", [1.5, 2.5], false);
    let [b, a] = main.layers.as_slice() else {
        panic!("two layers");
    };
    assert_eq!((b.in_point, b.out_point), (1.5, 4.0));
    assert_eq!(opacity(b), [(1.5, 0.0), (2.5, 1.0)]);
    // The last stays whole under it for as long.
    assert_eq!((a.in_point, a.out_point), (0.0, 2.5));
    assert!(opacity(a).is_empty());
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_clip_under_one_that_does_not_cover_it_fades_out() {
    let (main, _) = joined("EX.ADBE Cross Dissolve New", [1.5, 2.5], true);
    assert_eq!(opacity(&main.layers[1]), [(1.5, 1.0), (2.5, 0.0)]);
}

#[test]
fn a_clip_covers_the_frame_when_it_fills_it_and_stands_still() {
    let covers = |size: [u32; 2], settings: fn(&mut File) -> Settings| {
        let mut file = File::default();
        let under = file.media("a.mov", [200, 100], 10.0);
        let over = file.media("b.mov", size, 10.0);
        let a = file.clip("a", under, [0.0, 2.0], Settings::default());
        let with = settings(&mut file);
        let b = file.clip("b", over, [2.0, 4.0], with);
        let transition = file.transition("EX.ADBE Cross Dissolve New", [1.5, 2.5], "");
        let track = file.track(1, &[a, b], &[transition], "");
        file.sequence("main", "Main", [200, 100], &[track], &[]);
        opacity(&main(layered(&file.read()).0).layers[1]).is_empty()
    };
    let scaled = |file: &mut File| {
        let scale = file.still(2, 2, "50");
        let stale = file.still(3, 2, "10");
        let as_one = file.still(4, 4, "true");
        Settings {
            components: vec![file.component("EX.ADBE Motion", &[scale, stale, as_one])],
            ..Settings::default()
        }
    };
    let moved = |file: &mut File| {
        let position = file.still(1, 6, "0.6:0.5");
        Settings {
            components: vec![file.component("EX.ADBE Motion", &[position])],
            ..Settings::default()
        }
    };
    let fitted = |_: &mut File| Settings {
        picture: element("ScaleToFramePolicy", "1"),
        ..Settings::default()
    };
    let plain = |_: &mut File| Settings::default();
    assert!(covers([200, 100], plain));
    assert!(!covers([100, 100], plain));
    assert!(covers([400, 200], scaled));
    assert!(!covers([200, 100], scaled));
    assert!(!covers([400, 200], moved));
    assert!(covers([50, 25], fitted));
    assert!(!covers([50, 50], fitted));
}

/// The composition of two clips that dissolve from 1.5 s to 2.5 s on one
/// track, each an adjustment clip or a picture that fills the frame; and
/// the notes.
fn adjusting(adjusts: [bool; 2]) -> (Composition, Vec<Note>) {
    let mut file = File::default();
    let source = file.media("a.mov", [200, 100], 10.0);
    let clips = [("a", [0.0, 2.0]), ("b", [2.0, 4.0])];
    let clips = [0, 1].map(|i| {
        let (name, span) = clips[i];
        let with = Settings {
            picture: element("AdjustmentLayer", adjusts[i].to_string()),
            ..Settings::default()
        };
        file.clip(name, source, span, with)
    });
    let transition = file.transition("EX.ADBE Cross Dissolve New", [1.5, 2.5], "");
    let track = file.track(1, &clips, &[transition], "");
    file.sequence("main", "Main", [200, 100], &[track], &[]);
    let (project, notes) = layered(&file.read());
    (main(project), notes)
}

#[test]
fn an_adjustment_that_a_picture_dissolves_into_lies_whole_under_it() {
    let (main, notes) = adjusting([false, true]);
    let [picture, adjustment] = main.layers.as_slice() else {
        panic!("two layers");
    };
    assert_eq!([&*picture.name, &*adjustment.name], ["a", "b"]);
    assert_eq!(opacity(picture), [(1.5, 1.0), (2.5, 0.0)]);
    assert_eq!((adjustment.in_point, adjustment.out_point), (1.5, 4.0));
    assert!(opacity(adjustment).is_empty());
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn an_adjustment_that_dissolves_into_a_picture_stays_whole_under_it() {
    let (main, notes) = adjusting([true, false]);
    let [picture, adjustment] = main.layers.as_slice() else {
        panic!("two layers");
    };
    assert_eq!([&*picture.name, &*adjustment.name], ["b", "a"]);
    assert_eq!(opacity(picture), [(1.5, 0.0), (2.5, 1.0)]);
    assert!(opacity(adjustment).is_empty());
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn two_adjustments_that_dissolve_fade_each_by_itself_and_say_so() {
    let (main, notes) = adjusting([true, true]);
    assert_eq!(opacity(&main.layers[0]), [(1.5, 0.0), (2.5, 1.0)]);
    assert_eq!(opacity(&main.layers[1]), [(1.5, 1.0), (2.5, 0.0)]);
    let what: Vec<_> = notes.iter().map(|note| note.what.as_str()).collect();
    assert_eq!(what, [BOTH_ADJUST]);
}

#[test]
fn an_adjustment_with_keyed_opacity_fades_by_both() {
    let mut file = File::default();
    let source = file.media("a.mov", [200, 100], 10.0);
    let keys = [0.0, 2.0].map(|at| format!("{},{},0,0,0,0,0,0", ticks(at), at * 50.0));
    let keyed = file.keyed(1, 2, &keys);
    let clip = Settings {
        picture: element("AdjustmentLayer", "true"),
        components: vec![file.component("EX.ADBE Opacity", &[keyed])],
        ..Settings::default()
    };
    let clip = file.clip("a", source, [0.0, 2.0], clip);
    let out = file.transition("EX.ADBE Cross Dissolve New", [1.0, 2.0], "");
    let track = file.track(1, &[clip], &[out], "");
    file.sequence("main", "Main", [200, 100], &[track], &[]);
    let (project, notes) = layered(&file.read());
    let layer = &main(project).layers[0];
    assert!(layer.switches.adjustment);
    let keys = opacity(layer);
    // A key at each of its 50 frames, and at its end.
    assert_eq!(keys.len(), 51);
    for (time, shown) in keys {
        let expected = time / 2.0 * (2.0 - time).min(1.0);
        assert!((shown - expected).abs() < 1e-9, "{shown} at {time}");
    }
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_clip_whose_blend_mode_mixes_it_with_what_is_below_does_not_cover_it() {
    let mut file = File::default();
    let source = file.media("a.mov", [200, 100], 10.0);
    let screen = file.still(3, 7, "10");
    let screen = Settings {
        components: vec![file.component("EX.ADBE Opacity", &[screen])],
        ..Settings::default()
    };
    let a = file.clip("a", source, [0.0, 2.0], Settings::default());
    let b = file.clip("b", source, [2.0, 4.0], screen);
    let transition = file.transition("EX.ADBE Cross Dissolve New", [1.5, 2.5], "");
    let track = file.track(1, &[a, b], &[transition], "");
    file.sequence("main", "Main", [200, 100], &[track], &[]);
    let main = main(layered(&file.read()).0);
    assert_eq!(opacity(&main.layers[1]), [(1.5, 1.0), (2.5, 0.0)]);
}

#[test]
fn a_dip_lays_its_colour_over_the_cut() {
    let (main, _) = joined("EX.ADBE Dip To Black", [1.0, 3.0], false);
    let [dip, b, a] = main.layers.as_slice() else {
        panic!("three layers");
    };
    assert_eq!(opacity(dip), [(1.0, 0.0), (2.0, 1.0), (3.0, 0.0)]);
    assert!(opacity(a).is_empty() && opacity(b).is_empty());
}

#[test]
fn a_transition_the_scene_has_no_fade_for_is_a_cut_and_said() {
    let (main, notes) = joined("EX.ADBE Page Peel", [1.5, 2.5], false);
    assert_eq!(main.layers.len(), 2);
    assert_eq!(main.layers[0].in_point, 2.0);
    let what: Vec<_> = notes.iter().map(|note| note.what.as_str()).collect();
    assert_eq!(
        what,
        ["the transition `ADBE Page Peel` (a cut in its place)"]
    );
}
