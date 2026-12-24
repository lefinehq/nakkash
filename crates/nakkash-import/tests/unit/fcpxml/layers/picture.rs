//! Unit tests for `src/fcpxml/layers/picture.rs`: what a layer shows.

use pretty_assertions::assert_eq;

use super::super::tests::{composition, layers, made, whats};
use crate::fcpxml::test_support::File;
use crate::model::{ItemKind, Source};

/// What the footage items of a project with `spine` are, in their order.
fn footage(spine: &str) -> Vec<(u32, u32, Source)> {
    let (project, _) = made(&File::of(spine));
    project
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Footage(footage) => {
                Some((footage.width, footage.height, footage.source.clone()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_generator_that_is_a_colour_fills_the_frame() {
    let spine = "<video ref=\"custom\" offset=\"0s\" start=\"3600s\" duration=\"1s\">\
                 <param name=\"Color\" key=\"9999/10008/10006/2/1/1\" value=\"1 0 0\"/></video>";
    let made = footage(spine);
    let [(200, 100, Source::Solid { color })] = made.as_slice() else {
        panic!("{made:?}");
    };
    assert_eq!(
        format!("{color:?}"),
        format!(
            "{:?}",
            crate::fcpxml::value::color("1 0 0").expect("a colour")
        )
    );
}

#[test]
fn any_other_generator_is_named_and_left_out() {
    let (layers, notes) = layers("<video ref=\"title\" name=\"x\" offset=\"0s\" duration=\"1s\"/>");
    assert!(layers.is_empty());
    assert_eq!(
        whats(&notes),
        ["the generator `Basic Title`, which is not in the file (drawn as nothing)"]
    );
}

#[test]
fn a_still_has_no_time_of_its_own() {
    let (layers, _) = layers("<video ref=\"still\" offset=\"0s\" start=\"5s\" duration=\"1s\"/>");
    assert_eq!((layers[0].start_time, layers[0].stretch), (0.0, 1.0));
}

#[test]
fn a_still_that_states_a_length_is_held_not_played() {
    let file = File::of("<asset-clip ref=\"q\" offset=\"0s\" start=\"5s\"/>").with(
        "<asset id=\"q\" name=\"q\" duration=\"8s\" hasVideo=\"1\" format=\"half\" src=\"q.JPG\"/>",
    );
    let (project, _) = made(&file);
    let footage = project
        .items
        .iter()
        .find_map(|item| match &item.kind {
            ItemKind::Footage(footage) if footage.width == 100 => Some(footage),
            _ => None,
        })
        .unwrap();
    assert_eq!(footage.duration, 0.0);
    let layer = &composition(&project, "Main").layers[0];
    assert_eq!((layer.start_time, layer.stretch), (0.0, 1.0));
    // A clip that states no length of its own still lasts as long as said.
    assert_eq!(layer.out_point - layer.in_point, 8.0);
}

#[test]
fn a_picture_of_no_stated_size_is_as_large_as_the_frame() {
    let file = File::of("<video ref=\"q\" offset=\"0s\" duration=\"1s\"/>")
        .with("<asset id=\"q\" name=\"q\" duration=\"5s\" hasVideo=\"1\" src=\"q.mov\"/>");
    let (_, notes) = made(&file);
    assert_eq!(
        whats(&notes),
        ["a picture whose size the file does not state (stretched over the frame)"]
    );
}
