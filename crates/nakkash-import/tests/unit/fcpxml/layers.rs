//! Unit tests for `src/fcpxml/layers.rs`: when each clip plays and what it
//! lies over, through nested spines, sequences and clocks.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::fcpxml::test_support::{File, compound, full};
use crate::layered::{REMAP, groups};
use crate::model::{Child, Source, Stream, Value};

/// What `file` becomes.
pub(super) fn made(file: &File) -> (crate::model::Project, Vec<Note>) {
    layered(&file.read())
}

/// The composition called `name`.
pub(super) fn composition<'p>(project: &'p crate::model::Project, name: &str) -> &'p Composition {
    project
        .items
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::Composition(composition) if item.name == name => Some(composition),
            _ => None,
        })
        .unwrap_or_else(|| panic!("a composition {name}"))
}

/// The layers of a project with `spine`, the lowest first, and the notes.
pub(super) fn layers(spine: &str) -> (Vec<Layer>, Vec<Note>) {
    let (project, notes) = made(&File::of(spine));
    let mut layers = composition(&project, "Main").layers.clone();
    layers.reverse();
    (layers, notes)
}

/// The first layer of a clip of `a` from 1 s to 3 s, its clock at 2 s, with
/// `inside`, and the notes.
pub(super) fn one(inside: &str) -> (Layer, Vec<Note>) {
    let (layers, notes) = layers(&format!(
        "<gap offset=\"0s\" duration=\"1s\"/>\
         <asset-clip name=\"one\" ref=\"a\" offset=\"1s\" start=\"2s\" duration=\"2s\">{inside}</asset-clip>"
    ));
    (layers[0].clone(), notes)
}

/// What the property down `path` of `layer` is.
pub(super) fn stream<'l>(layer: &'l Layer, path: &[&str]) -> Option<&'l Stream> {
    let mut children = &layer.properties.children;
    for name in path {
        let found = children.iter().find(|child| match child {
            Child::Group(group) => group.match_name == *name,
            Child::Property(property) => property.match_name == *name,
        })?;
        match found {
            Child::Group(group) => children = &group.children,
            Child::Property(property) => return Some(&property.value),
        }
    }
    None
}

/// The times and numbers of a keyed stream.
pub(super) fn keyed(stream: Option<&Stream>) -> Vec<[f64; 2]> {
    let Some(Stream::Animated(keys)) = stream else {
        panic!("no keys: {stream:?}");
    };
    keys.iter()
        .map(|key| match key.value {
            Value::Number(value) => [key.time, value],
            Value::Vector2([value, _]) | Value::Vector3([value, ..]) => [key.time, value],
            _ => panic!("no number: {:?}", key.value),
        })
        .collect()
}

pub(super) fn whats(notes: &[Note]) -> Vec<&str> {
    notes.iter().map(|note| note.what.as_str()).collect()
}

/// The names and spans of the layers that show a picture, the lowest first.
fn pictures<'l>(project: &crate::model::Project, layers: &'l [Layer]) -> Vec<(&'l str, [f64; 2])> {
    let shows = |layer: &&Layer| {
        let item = project
            .items
            .iter()
            .find(|item| Some(item.id) == layer.source);
        !matches!(item.map(|item| &item.kind), Some(ItemKind::Footage(footage)) if footage.width == 0)
    };
    layers
        .iter()
        .filter(shows)
        .map(|layer| (layer.name.as_str(), [layer.in_point, layer.out_point]))
        .collect()
}

#[test]
fn a_project_becomes_a_composition_of_its_clips() {
    let (project, notes) = made(&File::of(
        "<asset-clip name=\"first\" ref=\"b\" offset=\"0s\" duration=\"1s\"/>\
         <gap offset=\"1s\" duration=\"1s\"/>\
         <asset-clip name=\"second\" ref=\"b\" offset=\"2s\" duration=\"2s\" enabled=\"0\"/>",
    ));
    let main = composition(&project, "Main");
    assert_eq!(
        (main.width, main.height, main.frame_rate, main.duration),
        (200, 100, 25.0, 4.0)
    );
    let layers: Vec<_> = main
        .layers
        .iter()
        .map(|layer| {
            (
                layer.name.as_str(),
                layer.in_point,
                layer.out_point,
                layer.switches.enabled,
            )
        })
        .collect();
    assert_eq!(
        layers,
        [("second", 2.0, 4.0, false), ("first", 0.0, 1.0, true)]
    );
    assert!(notes.is_empty(), "{notes:?}");
}

/// Every clip shows the same file, whose clock starts at an hour. The
/// spine's clock starts at 100 s, and the clip's own at 3602 s.
#[test]
fn what_hangs_on_a_clip_is_on_its_clock_and_lies_in_its_lanes() {
    let file = File {
        sequence: "tcStart=\"100s\"",
        ..File::of(
            "<asset-clip name=\"spine\" ref=\"b\" offset=\"100s\" start=\"3602s\" duration=\"4s\">\
               <asset-clip name=\"top\" lane=\"2\" ref=\"b\" offset=\"3603s\" duration=\"1s\"/>\
               <asset-clip name=\"under\" lane=\"-1\" ref=\"b\" offset=\"3602s\" duration=\"1s\"/>\
               <spine lane=\"1\" offset=\"3604s\">\
                 <asset-clip name=\"story\" ref=\"b\" offset=\"0s\" start=\"3601s\" duration=\"1s\">\
                   <asset-clip name=\"over the story\" lane=\"1\" ref=\"b\" offset=\"3601.5s\" duration=\"1s\"/>\
                 </asset-clip>\
                 <asset-clip name=\"next\" ref=\"b\" offset=\"1s\" duration=\"1s\"/>\
               </spine>\
             </asset-clip>\
             <asset-clip name=\"later\" ref=\"b\" offset=\"104s\" duration=\"1s\"/>",
        )
    };
    let (project, notes) = made(&file);
    let mut layers = composition(&project, "Main").layers.clone();
    layers.reverse();
    assert_eq!(
        pictures(&project, &layers),
        [
            ("under", [0.0, 1.0]),
            ("spine", [0.0, 4.0]),
            ("later", [4.0, 5.0]),
            ("story", [2.0, 3.0]),
            ("next", [3.0, 4.0]),
            ("over the story", [2.5, 3.5]),
            ("top", [1.0, 2.0]),
        ]
    );
    assert!(notes.is_empty(), "{notes:?}");
}

/// Some files count their spine from zero though the sequence states a start.
#[test]
fn a_spine_that_counts_from_zero_starts_at_the_first_frame() {
    let file = File {
        sequence: "tcStart=\"3600s\"",
        ..File::of("<asset-clip ref=\"b\" offset=\"0s\" duration=\"1s\"/>")
    };
    let (project, _) = made(&file);
    let main = composition(&project, "Main");
    assert_eq!((main.layers[0].in_point, main.duration), (0.0, 1.0));
}

#[test]
fn a_layer_shows_its_file_from_what_the_clip_says() {
    let (layer, notes) = one("");
    // At 1 s it shows the second second of its file.
    assert_eq!((layer.start_time, layer.stretch), (-1.0, 1.0));
    assert!(notes.is_empty(), "{notes:?}");
    // One whose file starts at an hour, and does not say where it begins.
    let (layers, _) = layers("<asset-clip ref=\"b\" offset=\"0s\" duration=\"2s\"/>");
    assert_eq!(layers[0].start_time, 0.0);
}

#[test]
fn a_changed_speed_stretches_the_layer() {
    let (layer, notes) = one(
        "<timeMap><timept time=\"0s\" value=\"0s\" interp=\"smooth2\"/>\
         <timept time=\"4s\" value=\"8s\" interp=\"smooth2\"/></timeMap>",
    );
    // Its clock starts at 2 s, where the source is at 4 s.
    assert_eq!((layer.start_time, layer.stretch), (-1.0, 0.5));
    assert!(notes.is_empty(), "two points are one speed: {notes:?}");
}

#[test]
fn a_speed_that_changes_remaps_the_time() {
    let (layer, notes) = one(
        "<timeMap><timept time=\"0s\" value=\"0s\" interp=\"smooth2\"/>\
         <timept time=\"3s\" value=\"3s\" interp=\"smooth2\"/>\
         <timept time=\"5s\" value=\"7s\" interp=\"smooth2\"/></timeMap>",
    );
    assert_eq!(
        keyed(stream(&layer, &[REMAP])),
        [[1.0, 2.0], [2.0, 3.0], [3.0, 5.0]]
    );
    assert_eq!(notes.len(), 1);
    assert!(
        notes[0].what.starts_with("how one speed eases"),
        "{notes:?}"
    );
}

/// A source of 50 frames a second in a sequence of 25 shows every other of
/// them; one of 24 shows one each, so it plays faster.
#[rstest]
#[case::twice("50", 1.0)]
#[case::near("24", 25.0 / 24.0)]
fn a_source_of_another_rate_plays_frame_for_frame(#[case] rate: &str, #[case] speed: f64) {
    let (layer, _) = one(&format!("<conform-rate srcFrameRate=\"{rate}\"/>"));
    assert!(
        (layer.stretch - 1.0 / speed).abs() < 1e-9,
        "{}",
        layer.stretch
    );
}

#[test]
fn a_compound_clip_shows_the_composition_of_its_sequence() {
    let file = File::of(
        "<ref-clip name=\"shown\" ref=\"inner\" offset=\"0s\" start=\"1s\" duration=\"2s\"/>\
         <ref-clip name=\"again\" ref=\"inner\" offset=\"2s\" duration=\"1s\"/>",
    )
    .with(compound(
        "inner",
        "Inner",
        "<asset-clip name=\"deep\" ref=\"a\" offset=\"0s\" duration=\"4s\"/>",
    ));
    let (project, notes) = made(&file);
    let main = composition(&project, "Main");
    let [again, shown] = main.layers.as_slice() else {
        panic!("{:?}", main.layers);
    };
    assert_eq!(shown.source, again.source, "one composition for both");
    assert_eq!((shown.start_time, again.start_time), (-1.0, 2.0));
    assert!(shown.switches.audio, "its sound plays with its picture");
    // The sound of the file in it is a layer of its own.
    assert_eq!(composition(&project, "Inner").layers.len(), 2);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_multicam_clip_shows_one_angle_and_plays_another() {
    let (project, _) = made(&full());
    let main = composition(&project, "Main");
    let layers: Vec<_> = main
        .layers
        .iter()
        .filter(|layer| layer.in_point == 7.0)
        .map(|layer| {
            let item = project
                .items
                .iter()
                .find(|item| Some(item.id) == layer.source);
            (item.expect("an item").name.as_str(), layer.switches.audio)
        })
        .collect();
    assert_eq!(
        layers,
        [("Cameras Right sound", true), ("Cameras Left", false)]
    );
    let sound = composition(&project, "Cameras Right sound");
    assert!(
        sound.layers.is_empty(),
        "the file of that angle has no sound"
    );
}

#[test]
fn a_sequence_that_shows_itself_is_drawn_as_nothing_there() {
    let file = File::of("<ref-clip ref=\"loop\" offset=\"0s\" duration=\"1s\"/>").with(compound(
        "loop",
        "Loop",
        "<ref-clip ref=\"loop\" offset=\"0s\" duration=\"1s\"/>",
    ));
    let (project, notes) = made(&file);
    assert!(composition(&project, "Loop").layers.is_empty());
    assert_eq!(
        whats(&notes),
        ["a sequence that shows itself (drawn as nothing here)"]
    );
}

#[test]
fn a_compound_clip_no_project_shows_is_no_film() {
    let unused = compound("unused", "Unused", "<gap offset=\"0s\" duration=\"4s\"/>");
    let (project, _) = made(&File::of("<gap offset=\"0s\" duration=\"1s\"/>").with(unused));
    assert_eq!(project.items.len(), 1);
}

/// `clip` of nothing but one file, as an application writes a clip whose
/// sound was detached or never joined.
#[test]
fn a_clip_of_one_file_is_a_layer_of_that_file() {
    let (layers, notes) = layers(
        "<clip name=\"joined\" offset=\"0s\" start=\"5s\" duration=\"3s\">\
           <video ref=\"b\" offset=\"0s\" start=\"3600s\" duration=\"10s\">\
             <audio ref=\"s\" lane=\"-1\" offset=\"3600s\" duration=\"10s\"/>\
           </video></clip>",
    );
    let made: Vec<_> = layers
        .iter()
        .map(|layer| (layer.name.as_str(), layer.start_time, layer.switches.audio))
        .collect();
    assert_eq!(made, [("joined", -5.0, false), ("joined", -5.0, true)]);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn clips_joined_with_changes_of_their_own_are_a_composition() {
    let file = File::of(
        "<sync-clip name=\"synced\" offset=\"0s\" start=\"1s\" duration=\"3s\">\
           <asset-clip name=\"camera\" ref=\"b\" offset=\"0s\" start=\"3600s\" duration=\"8s\">\
             <adjust-transform scale=\"2 2\"/></asset-clip>\
           <asset-clip name=\"mic\" ref=\"s\" lane=\"-1\" offset=\"0s\" duration=\"8s\"/>\
         </sync-clip>",
    );
    let (project, _) = made(&file);
    let layer = &composition(&project, "Main").layers[0];
    let inner = composition(&project, "synced");
    assert_eq!((layer.start_time, layer.switches.audio), (-1.0, true));
    let names: Vec<_> = inner.layers.iter().map(|layer| &layer.name).collect();
    assert_eq!(names, ["camera", "mic"]);
}

#[test]
fn markers_are_kept_where_their_clip_plays() {
    let (project, _) = made(&File::of(
        "<asset-clip ref=\"b\" offset=\"0s\" start=\"3601s\" duration=\"2s\">\
           <marker start=\"3602s\" duration=\"1/25s\" value=\"look\"/>\
           <marker start=\"3601.5s\" duration=\"1s\" value=\"longer\"/>\
           <marker start=\"3605s\" duration=\"1/25s\" value=\"past its end\"/>\
           <chapter-marker start=\"3601s\" duration=\"1/25s\" value=\"Part 1\"/>\
         </asset-clip>",
    ));
    let markers: Vec<_> = composition(&project, "Main")
        .markers
        .iter()
        .map(|marker| {
            let CompMarker { time, marker } = marker;
            (
                *time,
                marker.comment.as_str(),
                marker.chapter.as_str(),
                marker.duration,
            )
        })
        .collect();
    assert_eq!(
        markers,
        [
            (0.0, "", "Part 1", 0.0),
            (0.5, "longer", "", 1.0),
            (1.0, "look", "", 0.0)
        ]
    );
}

#[test]
fn what_the_scene_does_not_have_is_noted_with_its_place() {
    let (layers, notes) = layers(
        "<asset-clip name=\"one\" ref=\"b\" offset=\"0s\" duration=\"2s\">\
           <adjust-stabilization type=\"automatic\"/><filter-video ref=\"blur\" name=\"Gaussian\"/>\
           <filter-video ref=\"blur\" name=\"Off\" enabled=\"0\"/>\
           <caption lane=\"1\" offset=\"3600s\" duration=\"1s\"><text>Hi</text></caption>\
         </asset-clip><transition name=\"Swap\" offset=\"1.5s\" duration=\"1s\"/>\
         <video ref=\"nowhere\" offset=\"2s\" duration=\"1s\"/>",
    );
    assert_eq!(layers.len(), 1);
    let notes: Vec<_> = notes
        .iter()
        .map(|note| (note.at.as_str(), note.what.as_str()))
        .collect();
    assert_eq!(
        notes,
        [
            (
                "Main/video",
                "a source the file does not hold, `nowhere` (left out)"
            ),
            ("Main/Swap", "a transition (a cut in its place)"),
            ("Main/one", "the effect `Gaussian` (left out)"),
            ("Main/one", "the setting `adjust-stabilization` (left out)"),
            ("Main", "captions, 1 (left out)"),
        ]
    );
}

#[test]
fn a_file_keeps_its_name_and_address() {
    let (project, _) = made(&File::of(
        "<asset-clip ref=\"a\" offset=\"0s\" duration=\"1s\"/>",
    ));
    let files: Vec<_> = project
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Footage(footage) => Some((footage.width, &footage.source)),
            _ => None,
        })
        .collect();
    let source = Source::File {
        path: Some("/shoot/a b.mov".to_owned()),
    };
    assert_eq!(
        files,
        [(200, &source), (0, &source)],
        "its picture and its sound"
    );
}

#[test]
fn a_clip_without_a_level_has_none() {
    let (layer, _) = one("");
    assert_eq!(stream(&layer, &[groups::AUDIO]), None);
}
