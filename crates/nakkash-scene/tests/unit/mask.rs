//! Unit tests for `src/mask.rs`.

use super::*;
use crate::{SceneGraph, evaluate};
use nakkash_format::item::MASKS;
use pretty_assertions::assert_eq;
use rstest::rstest;

fn graph(json: &str) -> SceneGraph {
    crate::compile(
        nakkash_format::parse_document(json).unwrap().scene(),
        &mut nakkash_text::Typesetter::new(nakkash_text::FontSet::builtin()),
    )
    .unwrap()
}

/// The masks, at frame 0, of a 400x400 rect cut by `masks`, a JSON list.
fn masks(masks: &str) -> Vec<ItemState> {
    let g = graph(&format!(
        r#"{{"nakkash":1,"size":"1000x1000","dur":"1s","layers":[
          {{"id":"r","rect":"400x400","mask":{masks}}}]}}"#
    ));
    evaluate(&g, 0.0).nodes[0].mask.clone()
}

/// The 100x100 square from `x`,`y`.
fn square(x: u32, y: u32) -> String {
    format!(
        "M{x},{y} L{},{y} L{},{} L{x},{} Z",
        x + 100,
        x + 100,
        y + 100,
        y + 100
    )
}

/// A mask of the 100x100 square from `x`,`y` with the extra keys `more`.
fn mask(x: u32, y: u32, more: &str) -> String {
    format!(r#"{{"mask":"{}"{more}}}"#, square(x, y))
}

/// The box from `x0`,`y0` to `x1`,`y1` grown by the edge's reach.
fn grown(x0: f64, y0: f64, x1: f64, y1: f64) -> Option<Rect> {
    Some(Rect::new(x0, y0, x1, y1).inflate(EDGE, EDGE))
}

#[test]
fn no_mask_does_not_limit() {
    assert_eq!(mask_box(&[]), None);
}

#[test]
fn an_added_mask_keeps_its_outline() {
    let kept = mask_box(&masks(&format!("[{}]", mask(10, 20, ""))));
    assert_eq!(kept, grown(10.0, 20.0, 110.0, 120.0));
}

#[rstest]
// Two that add keep both: their union.
#[case::add(r#","mode":"add""#, grown(10.0, 10.0, 250.0, 250.0))]
#[case::lighten(r#","mode":"lighten""#, grown(10.0, 10.0, 250.0, 250.0))]
#[case::difference(r#","mode":"difference""#, grown(10.0, 10.0, 250.0, 250.0))]
// One that intersects keeps no more than both: here nothing, an empty box.
#[case::intersect(r#","mode":"intersect""#, Some(Rect::from_origin_size((147.0, 147.0), (0.0, 0.0))))]
#[case::darken(r#","mode":"darken""#, Some(Rect::from_origin_size((147.0, 147.0), (0.0, 0.0))))]
// One that subtracts never grows nor narrows the box.
#[case::subtract(r#","mode":"subtract""#, grown(10.0, 10.0, 110.0, 110.0))]
// One that does not cut is passed over.
#[case::none(r#","mode":"none""#, grown(10.0, 10.0, 110.0, 110.0))]
fn the_second_mask_combines_by_its_mode(#[case] more: &str, #[case] kept: Option<Rect>) {
    let list = format!("[{},{}]", mask(10, 10, ""), mask(150, 150, more));
    assert_eq!(mask_box(&masks(&list)), kept);
}

#[test]
fn intersecting_masks_that_overlap_keep_their_shared_box() {
    let list = format!(
        "[{},{}]",
        mask(10, 10, ""),
        mask(60, 60, r#","mode":"intersect""#)
    );
    assert_eq!(
        mask_box(&masks(&list)),
        Some(Rect::new(
            60.0 - EDGE,
            60.0 - EDGE,
            110.0 + EDGE,
            110.0 + EDGE
        ))
    );
}

#[rstest]
// A first mask that takes or narrows starts from the whole layer: one that
// subtracts keeps everything else, one that intersects its own outline.
#[case::subtract(r#","mode":"subtract""#, None)]
#[case::intersect(r#","mode":"intersect""#, grown(10.0, 10.0, 110.0, 110.0))]
// Only masks that do not cut: the layer is not cut.
#[case::none(r#","mode":"none""#, None)]
fn the_first_mask_that_cuts_says_what_they_start_from(
    #[case] more: &str,
    #[case] kept: Option<Rect>,
) {
    let list = format!("[{}]", mask(10, 10, more));
    assert_eq!(mask_box(&masks(&list)), kept);
}

#[test]
fn a_mask_that_keeps_the_outside_does_not_limit() {
    let list = format!("[{}]", mask(10, 10, r#","keep":"outside""#));
    assert_eq!(mask_box(&masks(&list)), None);
    // Added to one that does, it lets anything through too.
    let list = format!(
        "[{},{}]",
        mask(10, 10, ""),
        mask(150, 150, r#","keep":"outside""#)
    );
    assert_eq!(mask_box(&masks(&list)), None);
    // Intersected with one that does, the other's box holds.
    let list = format!(
        "[{},{}]",
        mask(10, 10, ""),
        mask(150, 150, r#","keep":"outside","mode":"intersect""#)
    );
    assert_eq!(mask_box(&masks(&list)), grown(10.0, 10.0, 110.0, 110.0));
}

#[test]
fn a_mask_that_covers_nothing_keeps_nothing() {
    let list = format!("[{}]", mask(10, 10, r#","opacity":0"#));
    assert_eq!(mask_box(&masks(&list)).map(|r| r.area()), Some(0.0));
    // Even kept outside: none of it covers.
    let list = format!("[{}]", mask(10, 10, r#","opacity":0,"keep":"outside""#));
    assert_eq!(mask_box(&masks(&list)).map(|r| r.area()), Some(0.0));
}

#[test]
fn expansion_and_feather_grow_the_box_and_shrinking_does_not() {
    let list = format!("[{}]", mask(10, 10, r#","expand":5,"feather":[20,8]"#));
    assert_eq!(
        mask_box(&masks(&list)),
        Some(Rect::new(10.0, 10.0, 110.0, 110.0).inflate(25.0 + EDGE, 13.0 + EDGE))
    );
    let list = format!("[{}]", mask(10, 10, r#","expand":-5"#));
    assert_eq!(mask_box(&masks(&list)), grown(10.0, 10.0, 110.0, 110.0));
}

#[test]
fn every_mask_mode_combines_one_way() {
    let mode = MASKS[0]
        .settings
        .iter()
        .find(|s| s.name == "mode")
        .expect("a mode setting");
    let named: Vec<&str> = MODES.iter().map(|(name, _)| *name).collect();
    let mut choices = mode.choices.to_vec();
    let mut sorted = named.clone();
    choices.sort_unstable();
    sorted.sort_unstable();
    assert_eq!(sorted, choices);
}

#[test]
fn an_animated_mask_is_read_at_the_frame() {
    // The repro of a cover whose mask grows from a small square to the
    // whole canvas over 10 frames.
    let g = graph(
        r##"{"nakkash":1,"size":"1920x1080","fps":30,"dur":"30f","layers":[
          {"id":"cover","rect":"1920x1080","fill":"#15171C","anchor":[0,0],"position":[0,0],
           "mask":[{"mask":"M950,530 L970,530 L970,550 L950,550 Z","anim":{"path":[[0,"M950,530 L970,530 L970,550 L950,550 Z"],[10,"M0,0 L1920,0 L1920,1080 L0,1080 Z"]]}}]}]}"##,
    );
    let at = |frame: f64| mask_box(&evaluate(&g, frame).nodes[0].mask);
    assert_eq!(at(0.0), grown(950.0, 530.0, 970.0, 550.0));
    assert_eq!(at(15.0), grown(0.0, 0.0, 1920.0, 1080.0));
}
