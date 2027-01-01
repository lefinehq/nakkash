//! Unit tests for `src/render/mod.rs`, and the helpers the other render
//! tests share.

use nakkash_raster::kurbo::{BezPath, Rect};
use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::Session;

/// The session of the scene JSON `scene`.
pub(crate) fn session(scene: &str) -> Session {
    scene.parse().expect("a valid scene")
}

/// The display list of `scene` at `frame`.
pub(crate) fn list(scene: &str, frame: f64) -> Frame {
    session(scene).display_list(frame).expect("a display list")
}

/// A 200x100 scene at 10 fps lasting 1 s, with `layers`.
pub(crate) fn scene(layers: &str) -> String {
    format!(r#"{{"nakkash":1,"size":"200x100","fps":10,"dur":"1s","layers":[{layers}]}}"#)
}

/// The one layer of a list that holds one.
pub(crate) fn only_layer(frame: &Frame) -> &Layer {
    match frame.nodes.as_slice() {
        [Node::Layer(layer)] => layer,
        other => panic!("not one layer: {other:?}"),
    }
}

fn path_of(node: &Node) -> &PathDraw {
    match node {
        Node::Path(path) => path,
        other => panic!("not a path: {other:?}"),
    }
}

#[test]
fn the_scene_background_is_drawn_and_blending_is_gamma() {
    let frame = list(
        r##"{"nakkash":1,"dur":"1s","bg":"#FF000080","layers":[]}"##,
        0.0,
    );
    assert_eq!(
        frame.background,
        Some(Color::rgba(1.0, 0.0, 0.0, 128.0 / 255.0))
    );
    assert_eq!(frame.blending, Blending::Gamma);
    assert!(frame.nodes.is_empty());
}

#[test]
fn a_clear_background_is_left_out() {
    let frame = list(
        r##"{"nakkash":1,"dur":"1s","bg":"#00000000","layers":[]}"##,
        0.0,
    );
    assert_eq!(frame.background, None);
}

#[test]
fn a_rect_layer_is_its_box_filled_under_its_transform() {
    let session = session(&scene(
        r##"{"id":"a","rect":"40x20 r4","fill":"#00FF00","at":"100 50","rotate":30,"opacity":0.5}"##,
    ));
    let state = session.frame(0.0).unwrap();
    let frame = session.display_list(0.0).unwrap();
    let layer = only_layer(&frame);
    assert_eq!(layer.transform, state.nodes[0].transform);
    assert_eq!(layer.opacity, 0.5);
    assert!(layer.effects.is_empty() && layer.clip.is_none() && !layer.isolate);
    let [leaf] = layer.children.as_slice() else {
        panic!("one leaf")
    };
    let rect = path_of(leaf);
    assert_eq!(rect.paint, Paint::Solid(Color::rgba(0.0, 1.0, 0.0, 1.0)));
    assert_eq!(rect.style, DrawStyle::Fill(FillRule::NonZero));
    // Rounded corners leave float dust on the edges.
    assert_eq!(
        rect.path.bounding_box().round(),
        Rect::new(0.0, 0.0, 40.0, 20.0)
    );
}

/// `path` as a scene names it, with `/`.
fn named(path: &std::path::Path) -> String {
    path.display()
        .to_string()
        .replace(std::path::MAIN_SEPARATOR, "/")
}

/// The golden scenes' picture, 48x32, by its absolute path.
fn tiles() -> String {
    concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/images/tiles.png").replace('\\', "/")
}

#[test]
fn an_image_layer_is_its_picture_over_its_box_under_its_transform() {
    let tiles = tiles();
    let session = session(&scene(&format!(
        r#"{{"id":"photo","image":"{tiles}","box":[-4,-2,96,64],"at":"100 50","rotate":30,"opacity":0.5}}"#
    )));
    let state = session.frame(0.0).unwrap();
    let frame = session.display_list(0.0).unwrap();
    let layer = only_layer(&frame);
    assert_eq!(layer.transform, state.nodes[0].transform);
    assert_eq!(layer.opacity, 0.5);
    let [Node::Image(image)] = layer.children.as_slice() else {
        panic!("one picture: {:?}", layer.children)
    };
    assert_eq!(image.rect, Rect::new(-4.0, -2.0, 92.0, 62.0));
    assert_eq!((image.picture.width(), image.picture.height()), (48, 32));
}

#[test]
fn a_missing_picture_is_an_error_at_its_layers_image() {
    let e = session(&scene(
        r#"{"id":"photo","image":"no/such/file.png","box":[10,10]}"#,
    ))
    .display_list(0.0)
    .unwrap_err();
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (nakkash_format::Kind::Io, Some("photo.image"))
    );
    assert!(e.message.contains("file.png"), "{e}");
    // A picture no frame shows is never read.
    let hidden = session(&scene(
        r#"{"id":"photo","image":"no/such/file.png","box":[10,10],"hidden":true}"#,
    ));
    assert!(hidden.display_list(0.0).is_ok());
}

/// A scratch file holding `bytes`, named `name`, for one test.
fn scratch_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("nakkash-engine-fit-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

/// An opaque 8x4 PNG in three bands across: two columns green, four red,
/// two blue.
fn bands() -> std::path::PathBuf {
    let pixel = |x: usize| match x {
        0..2 => [0, 255, 0, 255],
        2..6 => [255, 0, 0, 255],
        _ => [0, 0, 255, 255],
    };
    let pixels = (0..32).flat_map(|i| pixel(i % 8)).collect();
    let png = nakkash_raster::Image::new(8, 4, pixels)
        .unwrap()
        .to_png()
        .unwrap();
    scratch_file("bands.png", &png)
}

/// The colour of each pixel at `points` of `scene` drawn at frame 0, as
/// RGB rounded to whole tens, so sampling at no edge reads exactly.
fn colours(scene: &str, points: &[(usize, usize)]) -> Vec<[u8; 3]> {
    let drawn = session(scene)
        .render_with(0.0, nakkash_raster::RenderOptions::GOLDEN)
        .unwrap();
    let width = drawn.width() as usize;
    points
        .iter()
        .map(|&(x, y)| {
            let at = 4 * (y * width + x);
            let p = &drawn.pixels()[at..at + 3];
            [p[0], p[1], p[2]].map(|c| ((f64::from(c) / 10.0).round() * 10.0) as u8)
        })
        .collect()
}

/// An 80x80 white scene with one layer.
fn white(layer: &str) -> String {
    format!(
        r##"{{"nakkash":1,"size":"80x80","fps":10,"dur":"1s","bg":"#FFFFFF","layers":[{layer}]}}"##
    )
}

// A full channel rounds up to 260, which saturates at 255.
const WHITE: [u8; 3] = [255, 255, 255];
const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];

#[test]
fn contain_and_cover_keep_a_wide_pictures_proportions_in_a_square_box() {
    let path = bands();
    let layer = |fit: &str| {
        white(&format!(
            r#"{{"id":"p","image":"{}","box":[40,40],"at":"40 40"{fit}}}"#,
            named(&path)
        ))
    };
    // Points: above the middle, the left and right inside the box, the
    // middle, and left of the box; each at no band's edge in any fit.
    let points = [(40, 25), (26, 40), (53, 40), (40, 40), (15, 40)];
    // Fill stretches all three bands over the whole box.
    assert_eq!(colours(&layer(""), &points), [RED, GREEN, BLUE, RED, WHITE]);
    assert_eq!(
        colours(&layer(r#","fit":"fill""#), &points),
        colours(&layer(""), &points)
    );
    // Contain: 40x20, centred, so above it is white.
    assert_eq!(
        colours(&layer(r#","fit":"contain""#), &points),
        [WHITE, GREEN, BLUE, RED, WHITE]
    );
    // Cover: the middle 4x4, the red band, over the whole box, and
    // nothing of the green beyond its left edge.
    assert_eq!(
        colours(&layer(r#","fit":"cover""#), &points),
        [RED, RED, RED, RED, WHITE]
    );
    let frame = list(&layer(r#","fit":"contain""#), 0.0);
    let [Node::Image(image)] = only_layer(&frame).children.as_slice() else {
        panic!("one picture");
    };
    assert_eq!(image.rect, Rect::new(0.0, 10.0, 40.0, 30.0));
}

#[test]
fn a_crop_is_fitted_by_its_own_proportions() {
    let path = bands();
    // The green and two red columns, 4x4, contained in a wide box: drawn
    // 20x20 in its middle.
    let scene = white(&format!(
        r#"{{"id":"p","image":"{}","box":[40,20],"crop":[0,0,4,4],"fit":"contain","at":"40 40"}}"#,
        named(&path)
    ));
    assert_eq!(
        colours(&scene, &[(25, 40), (33, 40), (47, 40), (55, 40)]),
        [WHITE, GREEN, RED, WHITE]
    );
}

#[test]
fn a_picture_shaped_as_its_box_draws_the_same_whatever_its_fit() {
    let path = bands();
    let drawn = |fit: &str| {
        let scene = white(&format!(
            r#"{{"id":"p","image":"{}","box":[-3,-1,62,31],"at":"40 40","rotate":7{fit}}}"#,
            named(&path)
        ));
        let s = session(&scene);
        (
            s.display_list(0.0).unwrap(),
            s.render_with(0.0, nakkash_raster::RenderOptions::GOLDEN)
                .unwrap(),
        )
    };
    let fill = drawn("");
    for fit in [r#","fit":"contain""#, r#","fit":"cover""#] {
        let (frame, image) = drawn(fit);
        assert_eq!(frame, fill.0, "{fit}");
        assert!(image.pixels() == fill.1.pixels(), "{fit}");
    }
}

#[test]
fn a_video_is_fitted_by_its_frames_proportions() {
    let clips = clips();
    // The clip is 32x16; drawn in a 32x32 box filling the canvas.
    let layer = |fit: &str| {
        format!(r#"{{"id":"v","video":"{clips}/rgb.mov","box":[32,32],"at":"16 16"{fit}}}"#)
    };
    let scene = |fit: &str| {
        format!(
            r##"{{"nakkash":1,"size":"32x32","fps":10,"dur":"1s","bg":"#000000","layers":[{}]}}"##,
            layer(fit)
        )
    };
    let rect = |fit: &str| {
        let frame = list(&scene(fit), 0.0);
        match only_layer(&frame).children.as_slice() {
            [Node::Image(image)] => (image.rect, None),
            [Node::Layer(cut)] => match cut.children.as_slice() {
                [Node::Image(image)] => (image.rect, cut.clip.clone()),
                other => panic!("one picture: {other:?}"),
            },
            other => panic!("one picture: {other:?}"),
        }
    };
    assert_eq!(rect(""), (Rect::new(0.0, 0.0, 32.0, 32.0), None));
    assert_eq!(
        rect(r#","fit":"contain""#),
        (Rect::new(0.0, 8.0, 32.0, 24.0), None)
    );
    // Cover: the middle half of the frame over the box, cut by it.
    assert_eq!(
        rect(r#","fit":"cover""#),
        (
            Rect::new(-16.0, 0.0, 48.0, 32.0),
            Some(Clip::Rect(Rect::new(0.0, 0.0, 32.0, 32.0)))
        )
    );
    // Contained, its rows above and below are the background.
    let drawn = session(&scene(r#","fit":"contain""#))
        .render_with(0.0, nakkash_raster::RenderOptions::GOLDEN)
        .unwrap();
    let rows = |from: usize, to: usize| drawn.pixels()[4 * 32 * from..4 * 32 * to].to_vec();
    assert!(rows(0, 8).chunks(4).all(|p| p == [0, 0, 0, 255]));
    assert!(rows(24, 32).chunks(4).all(|p| p == [0, 0, 0, 255]));
    assert!(rows(8, 24).chunks(4).any(|p| p != [0, 0, 0, 255]));
    // Of its own proportions, a clip draws as fill draws it.
    let own = |fit: &str| {
        list(
            &format!(
                r#"{{"nakkash":1,"size":"32x16","fps":10,"dur":"1s","layers":[{{"id":"v","video":"{clips}/rgb.mov","box":[32,16]{fit}}}]}}"#
            ),
            0.0,
        )
    };
    assert_eq!(own(r#","fit":"cover""#), own(""));
    assert_eq!(own(r#","fit":"contain""#), own(""));
}

#[test]
fn vector_footage_is_fitted_by_its_pages_proportions() {
    // A 30x10 page whose left third is red.
    let pdf = crate::test_support::pdf(30, 10, "", "", "1 0 0 rg 0 0 10 10 re f");
    let path = scratch_file("third.pdf", &pdf);
    for continuous in ["", r#","continuous":true"#] {
        let scene = |fit: &str| {
            white(&format!(
                r#"{{"id":"p","image":"{}","box":[30,30],"at":"40 40"{fit}{continuous}}}"#,
                named(&path)
            ))
        };
        // Points: the left of the box's top row, its left in the middle,
        // and its middle.
        let points = [(28, 28), (28, 40), (40, 40)];
        assert_eq!(
            colours(&scene(""), &points),
            [RED, RED, WHITE],
            "{continuous}"
        );
        // Contain: 30x10 across the middle.
        assert_eq!(
            colours(&scene(r#","fit":"contain""#), &points),
            [WHITE, RED, WHITE],
            "{continuous}"
        );
        // Cover: the page's empty middle third, the red cut away.
        assert_eq!(
            colours(&scene(r#","fit":"cover""#), &points),
            [WHITE, WHITE, WHITE],
            "{continuous}"
        );
        assert_eq!(
            colours(&scene(r#","fit":"cover""#), &[(20, 40), (24, 40)]),
            [WHITE, WHITE],
            "{continuous}"
        );
    }
}

#[test]
fn an_image_or_video_with_no_file_draws_nothing_and_checks_clean() {
    let scene = |content: &str| {
        format!(
            r##"{{"nakkash":1,"size":"80x80","fps":10,"dur":"1s","bg":"#FFFFFF","layers":[
            {{"id":"slot",{content},"box":[40,40],"at":"40 40","fit":"contain"}},
            {{"id":"tag","rect":"10x10","fill":"#FF0000","parent":"slot","matte":"slot"}},
            {{"id":"dot","rect":"10x10","fill":"#00FF00","parent":"slot"}}]}}"##
        )
    };
    for content in [r#""image":null"#, r#""video":null"#] {
        let s = session(&scene(content));
        // Only the dot draws: the slot draws nothing, so the layer it
        // mattes shows nothing either.
        let drawn = s
            .render_with(0.0, nakkash_raster::RenderOptions::GOLDEN)
            .unwrap();
        let pixels: Vec<&[u8]> = drawn.pixels().chunks(4).collect();
        assert!(pixels.iter().any(|p| p[..3] == [0, 255, 0]), "{content}");
        assert!(
            !pixels.iter().any(|p| p[0] > p[1] && p[0] > p[2]),
            "{content}"
        );
        let report = s.check().unwrap();
        assert!(report.violations.is_empty(), "{content}: {report}");
        let gates = s.gates().unwrap();
        assert!(gates.violations.is_empty(), "{content}: {gates}");
    }
}

#[test]
fn rounding_stops_at_half_the_shorter_side() {
    let pill = rect(
        &RectShape {
            width: 40.0,
            height: 20.0,
            radius: 500.0,
        },
        [1.0; 4],
    );
    let capped = rect(
        &RectShape {
            width: 40.0,
            height: 20.0,
            radius: 10.0,
        },
        [1.0; 4],
    );
    assert_eq!(pill, capped);
}

#[rstest]
#[case::hidden(r#""hidden":true"#)]
#[case::outside_its_span(r#""span":"5f-8f""#)]
#[case::transparent(r#""opacity":0"#)]
fn a_layer_that_shows_nothing_is_left_out(#[case] key: &str) {
    let frame = list(
        &scene(&format!(r#"{{"id":"a","rect":"10x10",{key}}}"#)),
        0.0,
    );
    assert!(frame.nodes.is_empty());
}

#[test]
fn a_pivot_draws_nothing_and_its_children_follow_it() {
    let session = session(&scene(
        r#"{"id":"p","pivot":true,"at":"50 50","rotate":90},{"id":"k","rect":"10x10","parent":"p","at":"20 0"}"#,
    ));
    let state = session.frame(0.0).unwrap();
    let frame = session.display_list(0.0).unwrap();
    assert_eq!(only_layer(&frame).transform, state.nodes[1].transform);
}

const COMP: &str = r##"{"nakkash":1,"size":"200x100","fps":10,"dur":"2s",
  "comps":{"card":{"size":"40x30","fps":10,"dur":"1s","bg":"#102030","layers":[
    {"id":"dot","rect":"10x10","anim":{"opacity":"0 -> 1 @0-10f"}}]}},
  "layers":[{"id":"c","comp":"card","offset":"2f","fx":[{"fill":"#FF0000"}]}]}"##;

#[test]
fn a_comp_is_an_isolated_layer_clipped_to_its_canvas_over_its_background() {
    let session = session(COMP);
    let state = session.frame(7.0).unwrap();
    let frame = session.display_list(7.0).unwrap();
    let layer = only_layer(&frame);
    assert_eq!(layer.transform, state.nodes[0].transform);
    assert_eq!(
        layer.clip,
        Some(Clip::Rect(Rect::new(0.0, 0.0, 40.0, 30.0)))
    );
    assert!(layer.isolate);
    assert_eq!(layer.effects.len(), 1);
    let [background, Node::Layer(dot)] = layer.children.as_slice() else {
        panic!("a background and a layer: {:?}", layer.children)
    };
    let background = path_of(background);
    assert_eq!(
        background.path.bounding_box(),
        Rect::new(0.0, 0.0, 40.0, 30.0)
    );
    assert_eq!(
        background.paint,
        Paint::Solid(color([16.0 / 255.0, 32.0 / 255.0, 48.0 / 255.0, 1.0]))
    );
    // The card's own clock: five frames in, its dot is half faded in.
    assert_eq!(dot.opacity, 0.5);
}

/// The card of [`COMP`] remapped to its own time by a layer that lasts past
/// its end, which the remap reaches at frame 10.
const REMAPPED: &str = r##"{"nakkash":1,"size":"200x100","fps":10,"dur":"2s",
  "comps":{"card":{"size":"40x30","fps":10,"dur":"1s","bg":"#102030","layers":[
    {"id":"dot","rect":"10x10"}]}},
  "layers":[{"id":"c","comp":"card","anim":{"remap":[[0,0,"linear"],[20,2]]}}]}"##;

#[rstest]
#[case::within_it(9.0, 2)]
#[case::at_its_very_end(10.0, 0)]
fn a_comp_remapped_to_its_end_draws_no_background(#[case] frame: f64, #[case] children: usize) {
    // At its end, the dot and the background both end with the card: the
    // layer draws nothing, as the same layer without the remap does.
    let session = session(REMAPPED);
    let list = session.display_list(frame).unwrap();
    let drawn: usize = list
        .nodes
        .iter()
        .map(|node| match node {
            Node::Layer(layer) => layer.children.len(),
            _ => 1,
        })
        .sum();
    assert_eq!(drawn, children);
}

/// [`COMP`] with its layer moved and collapsed, with or without its effect.
fn collapsed(effect: bool) -> String {
    let collapsed = COMP.replace(
        r#""offset":"2f","#,
        r#""offset":"2f","position":[50,20],"collapse":true,"#,
    );
    match effect {
        true => collapsed,
        false => collapsed.replace(r##","fx":[{"fill":"#FF0000"}]"##, ""),
    }
}

#[test]
fn a_collapsed_comp_draws_into_its_canvas_with_its_effects_over_it() {
    let session = session(&collapsed(true));
    let state = session.frame(7.0).unwrap();
    let frame = session.display_list(7.0).unwrap();
    let layer = only_layer(&frame);
    // Its effects run in the scene's coordinates, over the scene's canvas,
    // and its layers are moved there, without the card's clip or background.
    // Its box is the card's canvas where it lands.
    assert_eq!(layer.transform, Affine::IDENTITY);
    assert_eq!(layer.clip, None);
    let card = Rect::new(0.0, 0.0, 40.0, 30.0);
    assert_eq!(
        layer.bounds,
        Some(state.nodes[0].transform.transform_rect_bbox(card))
    );
    assert_ne!(layer.bounds, Some(card));
    assert_eq!(layer.effects.len(), 1);
    assert!(layer.isolate);
    let [Node::Layer(moved)] = layer.children.as_slice() else {
        panic!("one moving layer: {:?}", layer.children)
    };
    assert_eq!(moved.transform, state.nodes[0].transform);
    assert_ne!(moved.transform, Affine::IDENTITY);
    let [Node::Layer(dot)] = moved.children.as_slice() else {
        panic!("the dot alone: {:?}", moved.children)
    };
    assert_eq!(dot.opacity, 0.5);
}

/// A 200x100 black scene drawing `arm`, a 40x40 composition whose one
/// layer, a red bar from x 20 to 80, reaches 40 px past its right edge,
/// at x 60 to 120 of the scene, with `keys` added to its layer.
fn reaching_arm(keys: &str) -> String {
    format!(
        r##"{{"nakkash":1,"size":"200x100","fps":10,"dur":"1s","bg":"#000000",
        "comps":{{"arm":{{"size":"40x40","dur":"1s","layers":[
          {{"id":"bar","rect":"60x10","fill":"#FF0000","at":"50 20"}}]}}}},
        "layers":[{{"id":"a","comp":"arm","at":"60 50"{keys}}}]}}"##
    )
}

/// Inside the composition's canvas, and past its right edge.
const REACH: [(usize, usize); 2] = [(70, 50), (110, 50)];

/// An uncollapsed composition is cut at its canvas; a collapsed one draws
/// its layers where they land in the canvas it sits in, past its own
/// canvas's edge, whatever else the layer has (D54, D135).
#[rstest]
#[case::uncollapsed("", [[255, 0, 0], [0, 0, 0]])]
#[case::collapsed(r#","collapse":true"#, [[255, 0, 0], [255, 0, 0]])]
#[case::with_an_effect(r##","collapse":true,"fx":[{"fill":"#00FF00"}]"##, [[0, 255, 0], [0, 255, 0]])]
#[case::with_a_blur(r#","collapse":true,"fx":[{"gaussian-blur":1}]"#, [[255, 0, 0], [255, 0, 0]])]
#[case::in_3d(r#","collapse":true,"3d":true"#, [[255, 0, 0], [255, 0, 0]])]
#[case::with_a_mask_past_its_canvas(
    r#","collapse":true,"mask":[{"mask":"M0,0 L200,0 L200,40 L0,40 Z"}]"#,
    [[255, 0, 0], [255, 0, 0]]
)]
#[case::with_a_mask_on_its_canvas(
    r#","collapse":true,"mask":[{"mask":"M0,0 L40,0 L40,40 L0,40 Z"}]"#,
    [[255, 0, 0], [0, 0, 0]]
)]
fn a_collapsed_comp_draws_past_its_canvas(#[case] keys: &str, #[case] want: [[u8; 3]; 2]) {
    assert_eq!(colours(&reaching_arm(keys), &REACH), want);
}

/// A 200x100 scene, red, under `tint`: a composition the scene's size
/// whose one layer adjusts all of it, filling what is below blue, laid at
/// `position` with `keys` added.
fn tinting(position: &str, keys: &str) -> String {
    format!(
        r##"{{"nakkash":1,"size":"200x100","fps":10,"dur":"1s","bg":"#000000",
        "comps":{{"tint":{{"size":"200x100","dur":"1s","layers":[
          {{"id":"blue","rect":"200x100","fill":"#FFFFFF","anchor":[0,0],"position":[0,0],
            "adjust":true,"fx":[{{"fill":"#0000FF"}}]}}]}}}},
        "layers":[
          {{"id":"red","rect":"200x100","fill":"#FF0000","anchor":[0,0],"position":[0,0]}},
          {{"id":"t","comp":"tint","anchor":[100,50],"position":{position}{keys}}}]}}"##
    )
}

/// An adjusting layer in a collapsed composition adjusts what the canvas
/// the composition sits in drew below it, where it lands there; in an
/// uncollapsed one, or one its layer fades, only the composition's own
/// layers below it, here none (D312).
#[rstest]
#[case::collapsed("[100,50]", r#","collapse":true"#, [[0, 0, 255], [0, 0, 255]])]
#[case::collapsed_and_moved("[200,50]", r#","collapse":true"#, [[255, 0, 0], [0, 0, 255]])]
#[case::uncollapsed("[100,50]", "", [[255, 0, 0], [255, 0, 0]])]
#[case::collapsed_and_faded("[100,50]", r#","collapse":true,"opacity":0.5"#, [[255, 0, 0], [255, 0, 0]])]
fn a_collapsed_comps_adjusting_layer_adjusts_what_is_below_it(
    #[case] position: &str,
    #[case] keys: &str,
    #[case] want: [[u8; 3]; 2],
) {
    assert_eq!(
        colours(&tinting(position, keys), &[(50, 50), (150, 50)]),
        want
    );
}

/// A collapsed composition's masks cut its layers in its own coordinates,
/// where they land, before its effects; its layers are then drawn on their
/// own, so their blend modes stop at it (D135).
#[test]
fn a_collapsed_comps_masks_cut_where_its_layers_land() {
    let scene = collapsed(true).replace(
        r#""collapse":true"#,
        r#""collapse":true,"mask":[{"mask":"M0,0 L20,0 L20,30 L0,30 Z"}]"#,
    );
    let session = session(&scene);
    let state = session.frame(7.0).unwrap();
    let frame = session.display_list(7.0).unwrap();
    let layer = only_layer(&frame);
    assert_eq!(layer.transform, Affine::IDENTITY);
    assert_eq!(layer.clip, None);
    assert!(layer.masks.is_empty());
    assert!(layer.isolate);
    let [Node::Layer(cut)] = layer.children.as_slice() else {
        panic!("one cut layer: {:?}", layer.children)
    };
    assert_eq!(cut.transform, state.nodes[0].transform);
    assert_eq!(cut.masks.len(), 1);
    assert_eq!(cut.clip, None);
    // Without effects, a mask alone isolates it too.
    let plain = collapsed(false).replace(
        r#""collapse":true"#,
        r#""collapse":true,"mask":[{"mask":"M0,0 L20,0 L20,30 L0,30 Z"}]"#,
    );
    assert!(only_layer(&list(&plain, 7.0)).isolate);
    assert!(!only_layer(&list(&collapsed(false), 7.0)).isolate);
}

/// What the displacement map of a grey layer reads from `map`, a moved,
/// scaled and hidden layer of a 40x20 composition holding one square.
fn read_map(map: &str) -> Node {
    let scene = format!(
        r##"{{"nakkash":1,"size":"200x100","fps":10,"dur":"1s",
        "comps":{{"m":{{"size":"40x20","dur":"1s","layers":[{{"id":"dot","rect":"10x10","at":"20 10"}}]}}}},
        "layers":[{{"id":"map","comp":"m","hidden":true,"position":[150,70],"scale":[2,3],{map}}},
        {{"id":"grey","rect":"200x100","fill":"#808080","fx":[{{"displacement-map":10,"map":"map"}}]}}]}}"##
    );
    let frame = list(&scene, 0.0);
    let grey = only_layer(&frame);
    (**grey.effects[0].input().expect("the map's drawing")).clone()
}

#[test]
fn an_effect_reads_a_collapsed_comp_as_its_composition() {
    // Collapsed, the composition draws into the scene under its layer's
    // transform; read by an effect, it is the composition in its own
    // coordinates all the same, as an uncollapsed one is read.
    let collapsed = read_map(r#""collapse":true"#);
    assert_eq!(collapsed, read_map(r#""collapse":false"#));
    let Node::Layer(read) = &collapsed else {
        panic!("a layer: {collapsed:?}")
    };
    assert_eq!(read.transform, Affine::IDENTITY);
    assert_eq!(read.bounds, Some(Rect::new(0.0, 0.0, 40.0, 20.0)));
}

/// An 80x80 scene with one shape layer: a black 80x80 square at the
/// middle, scaled 2 wide and half as tall, with a blur and a mask, and
/// `keys` added (`collapse`, `3d`).
fn shape_layer(keys: &str) -> String {
    format!(
        r##"{{"nakkash":1,"size":"80x80","fps":10,"dur":"1s","layers":[{{"id":"s",
        "shapes":[{{"rect":[80,80]}},{{"fill":"#000000"}}],"position":[40,40],"scale":[2,0.5],
        "rotate":10,"mask":[{{"mask":"M-30,-30 L30,-30 L30,30 Z"}}],
        "fx":[{{"gaussian-blur":4}}]{keys}}}]}}"##
    )
}

#[test]
fn a_collapsed_shape_layer_runs_its_effects_after_its_transform() {
    let scene = shape_layer(r#","collapse":true"#);
    let state = session(&scene).frame(0.0).unwrap();
    let frame = list(&scene, 0.0);
    let layer = only_layer(&frame);
    // Its effects run over the scene's canvas, moved to where its anchor
    // lands there, and at its scale of 2 by 0.5 their lengths are the
    // canvas's px: the layer lands first, cut by its masks in its own
    // coordinates.
    assert_eq!(layer.transform, Affine::translate((40.0, 40.0)));
    assert_eq!(layer.projection, None);
    assert!(layer.masks.is_empty());
    assert_eq!(layer.effects.len(), 1);
    let [Node::Layer(landed)] = layer.children.as_slice() else {
        panic!("one landing layer: {:?}", layer.children)
    };
    assert_eq!(layer.transform * landed.transform, state.nodes[0].transform);
    assert_ne!(landed.transform, Affine::IDENTITY);
    assert_eq!(landed.masks.len(), 1);
    assert!(landed.effects.is_empty());
}

#[test]
fn an_uncollapsed_or_3d_shape_layer_runs_its_effects_in_its_own_coordinates() {
    for keys in ["", r#","collapse":true,"3d":true"#] {
        let frame = list(&shape_layer(keys), 0.0);
        let layer = only_layer(&frame);
        assert_eq!(layer.effects.len(), 1, "{keys}");
        assert_eq!(layer.masks.len(), 1, "{keys}");
        assert!(
            layer.transform != Affine::IDENTITY || layer.projection.is_some(),
            "{keys}: {:?}",
            layer.transform
        );
    }
}

#[test]
fn a_collapsed_text_layer_runs_its_effects_after_its_transform() {
    let scene = r##"{"nakkash":1,"size":"200x100","fps":10,"dur":"1s","layers":[{"id":"t",
        "text":"Hi","font":"Inter Variable 20","position":[100,50],"scale":[3,1],"collapse":true,
        "fx":[{"gaussian-blur":4}]}]}"##;
    let state = session(scene).frame(0.0).unwrap();
    let frame = list(scene, 0.0);
    let layer = only_layer(&frame);
    // Magnified √3 times on the whole, its effects run about where its
    // anchor lands, their lengths as much longer than the canvas's px.
    let space =
        Affine::translate(state.nodes[0].transform.translation()) * Affine::scale(3f64.sqrt());
    let near = |a: Affine, b: Affine| {
        (a.as_coeffs().iter().zip(b.as_coeffs())).all(|(x, y)| (x - y).abs() < 1e-9)
    };
    assert!(near(layer.transform, space), "{:?}", layer.transform);
    assert_eq!(layer.effects.len(), 1);
    let [Node::Layer(landed)] = layer.children.as_slice() else {
        panic!("one landing layer: {:?}", layer.children)
    };
    assert!(near(
        layer.transform * landed.transform,
        state.nodes[0].transform
    ));
}

/// A collapsed 80x80 scene's black square, scaled `scale`, its drop shadow
/// cast 10 px right with no softness.
fn shadowed(scale: f64) -> String {
    white(&format!(
        r##"{{"id":"s","shapes":[{{"rect":[10,10]}},{{"fill":"#000000"}}],"position":[30,40],
        "scale":[{scale},{scale}],"collapse":true,"fx":[{{"drop-shadow":10,"color":"#FF0000",
        "opacity":1,"direction":90,"softness":0}}]}}"##
    ))
}

#[test]
fn a_collapsed_shape_layers_effect_lengths_grow_with_its_magnification_only() {
    // At a scale of 2 the 20 px square casts its shadow 20 px right, so its
    // right edge's shadow reaches past 50; at 0.5 the 5 px square's still
    // falls 10 px right of it, not 5.
    let [inside, past] = colours(&shadowed(2.0), &[(45, 40), (55, 40)])
        .try_into()
        .unwrap();
    assert_eq!(inside, RED);
    assert_eq!(past, RED);
    let [beside, shadow] = colours(&shadowed(0.5), &[(34, 40), (40, 40)])
        .try_into()
        .unwrap();
    assert_ne!(beside, RED);
    assert_eq!(shadow, RED);
}

/// A radial ramp from red at `start` to blue 40 px away, on a black square
/// layer that fills the 80x80 white scene only when scaled 2 by 0.5.
fn ramped(collapse: bool) -> String {
    white(&format!(
        r##"{{"id":"s","shapes":[{{"rect":[80,160]}},{{"fill":"#000000"}}],"position":[40,40],
        "scale":[2,0.5],"collapse":{collapse},"fx":[{{"ramp":0,"start":[20,40],"start-color":"#FF0000",
        "end":[60,40],"end-color":"#0000FF","shape":"radial"}}]}}"##
    ))
}

#[test]
fn a_collapsed_shape_layers_ramp_is_a_circle_about_its_point_in_the_canvas() {
    // Collapsed, the ramp's start is a point of the canvas, the corner the
    // pixels (19, 39) to (20, 40) share, all as red as each other, and its
    // colours are as far round as the canvas measures them, whatever the
    // layer's uneven scale: 15 px across matches 15 px down.
    let [at_start, before, across, down] =
        colours(&ramped(true), &[(20, 40), (19, 39), (35, 40), (20, 55)])
            .try_into()
            .unwrap();
    assert_eq!(at_start, before);
    assert!(at_start[0] >= 250 && at_start[2] <= 10, "{at_start:?}");
    assert_eq!(across, down);
    assert_ne!(across, RED);
    // In the layer's own coordinates the start lands at (80, 60), off the
    // point, and the ramp is stretched 4 to 1.
    let [at_start, across, down] = colours(&ramped(false), &[(20, 40), (35, 40), (20, 55)])
        .try_into()
        .unwrap();
    assert_ne!(at_start, RED);
    assert_ne!(across, down);
}

#[test]
fn an_effect_reads_a_collapsed_shape_layer_as_its_own_drawing() {
    // As a collapsed composition: read by an effect, the shape layer is
    // its drawing in its own coordinates, with its effects run there.
    let scene = |keys: &str| {
        format!(
            r##"{{"nakkash":1,"size":"200x100","fps":10,"dur":"1s","layers":[
            {{"id":"map","shapes":[{{"rect":[20,20]}},{{"fill":"#FFFFFF"}}],"hidden":true,
            "position":[150,70],"scale":[2,3],"fx":[{{"gaussian-blur":2}}]{keys}}},
            {{"id":"grey","rect":"200x100","fill":"#808080","fx":[{{"displacement-map":10,"map":"map"}}]}}]}}"##
        )
    };
    let read = |keys: &str| {
        let frame = list(&scene(keys), 0.0);
        (**only_layer(&frame).effects[0]
            .input()
            .expect("the map's drawing"))
        .clone()
    };
    let collapsed = read(r#","collapse":true"#);
    assert_eq!(collapsed, read(""));
    let Node::Layer(read) = &collapsed else {
        panic!("a layer: {collapsed:?}")
    };
    assert_eq!(read.transform, Affine::IDENTITY);
    assert_eq!(read.effects.len(), 1);
}

/// What the matte of a 200x100 grey layer reads, with `fx` its effects
/// and a 40x20 composition, a 100x50 rect and a shape layer to read.
fn read_matte(fx: &str) -> Vec<Effect> {
    let scene = format!(
        r##"{{"nakkash":1,"size":"200x100","fps":10,"dur":"1s",
        "comps":{{"m":{{"size":"40x20","dur":"1s","layers":[{{"id":"dot","rect":"10x10","at":"20 10"}}]}}}},
        "layers":[{{"id":"small","comp":"m","hidden":true,"position":[150,70],"scale":[2,3]}},
        {{"id":"half","rect":"100x50","hidden":true}},
        {{"id":"lines","shapes":[{{"rect":[20,20]}},{{"fill":"#FFFFFF"}}],"hidden":true}},
        {{"id":"grey","rect":"200x100","fill":"#808080","fx":[{fx}]}}]}}"##
    );
    let frame = list(&scene, 0.0);
    only_layer(&frame).effects.clone()
}

/// The transform the read layer is laid on the reading one by.
fn laid_by(effect: &Effect) -> Affine {
    match effect.input().map(|node| &**node) {
        Some(Node::Layer(read)) => {
            assert_eq!(read.bounds, None, "laid already");
            read.transform
        }
        other => panic!("a read layer: {other:?}"),
    }
}

#[test]
fn a_matte_is_laid_on_the_layers_box() {
    let effects = read_matte(
        r#"{"set-matte":"alpha","matte":"small"},
        {"set-matte":"alpha","matte":"small","behaviour":"center"},
        {"set-matte":"alpha","matte":"half","behaviour":"center"},
        {"set-matte":"alpha","matte":"lines","behaviour":"center"},
        {"set-matte":"alpha","matte":"lines"}"#,
    );
    // The composition's 40x20 canvas stretched over the 200x100 box,
    // whatever the layer's own transform.
    assert_eq!(laid_by(&effects[0]), Affine::scale(5.0));
    // Centred: its middle (20, 10) on the box's (100, 50).
    assert_eq!(laid_by(&effects[1]), Affine::translate((80.0, 40.0)));
    assert_eq!(laid_by(&effects[2]), Affine::translate((50.0, 25.0)));
    // A shape layer's box is the composition's size about its origin, so
    // its origin lands on the middle, and it is as large as the box.
    assert_eq!(laid_by(&effects[3]), Affine::translate((100.0, 50.0)));
    assert_eq!(laid_by(&effects[4]), Affine::translate((100.0, 50.0)));
}

#[test]
fn a_matte_without_a_layer_reads_the_layer_before_its_effects() {
    let effects = read_matte(r##"{"fill":"#FF0000"},{"set-matte":"red"}"##);
    let Some(Node::Layer(own)) = effects[1].input().map(|node| &**node) else {
        panic!("its own drawing: {:?}", effects[1].input())
    };
    assert!(own.effects.is_empty(), "before its effects");
    assert_eq!(own.transform, Affine::IDENTITY);
    assert_eq!(own.bounds, None);
    // An effect that reads no layer of its own reads none.
    assert!(effects[0].input().is_none());
}

#[test]
fn a_collapsed_comp_without_effects_lets_its_blends_reach_below() {
    let frame = list(&collapsed(false), 7.0);
    let layer = only_layer(&frame);
    assert!(!layer.isolate && layer.effects.is_empty() && layer.clip.is_none());
}

#[test]
fn a_clear_comp_background_draws_nothing() {
    let frame = list(&COMP.replace("#102030", "#10203000"), 7.0);
    assert!(matches!(
        only_layer(&frame).children.as_slice(),
        [Node::Layer(_)]
    ));
}

#[rstest]
#[case::before_its_offset(1.0)]
#[case::past_its_length(2.0 + 10.0)]
fn a_comp_out_of_its_time_draws_nothing(#[case] frame: f64) {
    assert!(list(COMP, frame).nodes.is_empty());
}

#[test]
fn moving_by_the_identity_adds_no_layer() {
    let leaf = fill(BezPath::new(), Color::BLACK);
    assert_eq!(
        moved(Affine::IDENTITY, vec![leaf.clone()]),
        vec![leaf.clone()]
    );
    let shifted = Affine::translate((3.0, 4.0));
    assert_eq!(
        moved(shifted, vec![leaf.clone()]),
        vec![Node::Layer(Layer {
            transform: shifted,
            ..Layer::new(vec![leaf])
        })]
    );
}

/// The folder of the video crate's test clips, as a scene names it.
fn clips() -> String {
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../nakkash-video/tests/fixtures"
    )
    .replace('\\', "/")
}

/// The mean difference between `scene` drawn at `frame` and frame `i` of
/// the 32x16 test clip `rgb.mov`, per channel.
fn off_clip_frame(layer: &str, frame: f64, i: usize) -> f64 {
    let clips = clips();
    let scene = format!(
        r##"{{"nakkash":1,"size":"32x16","fps":10,"dur":"3s","bg":"#000000","layers":[{layer}]}}"##
    );
    let drawn = session(&scene)
        .render_with(frame, nakkash_raster::RenderOptions::GOLDEN)
        .unwrap();
    let all = std::fs::read(format!("{clips}/rgb.rgba")).unwrap();
    let want = &all[i * 2048..(i + 1) * 2048];
    drawn
        .pixels()
        .iter()
        .zip(want)
        .map(|(a, b)| f64::from(a.abs_diff(*b)))
        .sum::<f64>()
        / 2048.0
}

#[test]
fn a_video_layer_shows_the_clip_frame_of_its_own_time() {
    let clips = clips();
    let plain = format!(r#"{{"id":"v","video":"{clips}/rgb.mov","box":[32,16],"at":"16 8"}}"#);
    for f in [0, 3, 9] {
        assert!(off_clip_frame(&plain, f as f64, f) < 0.5, "frame {f}");
        assert!(
            off_clip_frame(&plain, f as f64, (f + 1) % 10) > 2.0,
            "frame {f}"
        );
    }
    // Moved later, the clip starts later.
    let late = plain.replace(r#""at""#, r#""offset":"0.3s","at""#);
    assert!(off_clip_frame(&late, 5.0, 2) < 0.5);
    // Stretched, it plays at half speed.
    let slow = plain.replace(r#""at""#, r#""stretch":2,"at""#);
    assert!(off_clip_frame(&slow, 8.0, 4) < 0.5);
}

/// An H.264 clip draws through the system's decoder (D60), frame by frame
/// in its own time: frame `n` of the counting clip is grey 16 + 10 `n` in
/// limited range, at 24000/1001 frames a second.
#[cfg(target_os = "macos")]
#[test]
fn an_h264_layer_shows_the_frame_of_its_own_time() {
    let clips = clips();
    let layer =
        format!(r#"{{"id":"v","video":"{clips}/h264-count.mp4","box":[64,32],"at":"32 16"}}"#);
    let scene = format!(
        r##"{{"nakkash":1,"size":"64x32","fps":23.976023976023978,"dur":"20f","bg":"#000000","layers":[{layer}]}}"##
    );
    let s = session(&scene);
    for n in [0usize, 3, 6, 13, 19] {
        let drawn = s
            .render_with(n as f64, nakkash_raster::RenderOptions::GOLDEN)
            .unwrap();
        let grey = drawn.pixels()[4 * (16 * 64 + 32)];
        let want = (10.0 * n as f64 * 255.0 / 219.0).round() as u8;
        assert!(
            grey.abs_diff(want) <= 2,
            "frame {n}: grey {grey}, not {want}"
        );
    }
}

#[test]
fn a_video_layer_draws_nothing_outside_its_clip() {
    let clips = clips();
    let layer = format!(
        r#"{{"id":"v","video":"{clips}/rgb.mov","box":[32,16],"at":"16 8","offset":"0.5s"}}"#
    );
    let scene = format!(r#"{{"nakkash":1,"size":"32x16","fps":10,"dur":"3s","layers":[{layer}]}}"#);
    let s = session(&scene);
    assert!(s.display_list(4.0).unwrap().nodes.is_empty());
    assert!(!s.display_list(5.0).unwrap().nodes.is_empty());
    assert!(!s.display_list(14.0).unwrap().nodes.is_empty());
    assert!(s.display_list(15.0).unwrap().nodes.is_empty());
}

/// The B-frame test clip with its codec renamed to MPEG-4 Part 2, which
/// nakkash has no decoder for, in a scratch file.
fn undecodable_clip() -> std::path::PathBuf {
    let clips = clips();
    let mut bytes = std::fs::read(format!("{clips}/bframes.mp4")).unwrap();
    let stsd = bytes.windows(4).position(|w| w == b"stsd").unwrap();
    let at = stsd + bytes[stsd..].windows(4).position(|w| w == b"avc1").unwrap();
    bytes[at..at + 4].copy_from_slice(b"mp4v");
    let path = std::env::temp_dir().join(format!("nakkash-engine-mp4v-{}.mp4", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn a_clip_without_a_decoder_is_an_error_at_its_layers_video() {
    let clip = undecodable_clip();
    let e = session(&scene(&format!(
        r#"{{"id":"v","video":"{}","box":[32,16]}}"#,
        named(&clip)
    )))
    .display_list(0.0)
    .unwrap_err();
    std::fs::remove_file(&clip).unwrap();
    assert_eq!(e.path_text().as_deref(), Some("v.video"));
    assert!(
        e.message.contains("MPEG-4 Part 2") && e.message.contains("nakkash-engine-mp4v"),
        "{e}"
    );
    let e = session(&scene(
        r#"{"id":"v","video":"no/such/clip.mov","box":[32,16]}"#,
    ))
    .display_list(0.0)
    .unwrap_err();
    assert_eq!(
        (e.kind, e.path_text().as_deref()),
        (nakkash_format::Kind::Io, Some("v.video"))
    );
}

#[test]
fn every_blend_mode_of_the_format_is_one_the_rasteriser_draws() {
    for name in nakkash_format::BLEND_MODES {
        assert_eq!(BlendMode::named(name).map(BlendMode::name), Ok(name));
    }
}

/// A hidden matte source that blurs still draws into the matte: hidden
/// says it draws nothing of its own, not that it is outside its span at
/// the shutter's moments.
#[rstest]
#[case::drawn_at_each_moment("")]
#[case::drawn_once_and_moved(r##","fx":[{"fill":"#FFFFFF"}]"##)]
fn a_hidden_matte_source_that_blurs_still_mattes(#[case] fx: &str) {
    let frame = list(
        &scene(&format!(
            r##"{{"id":"box","rect":"120x60","fill":"#2E7D32","at":"100 50","matte":"m alpha"}},
            {{"id":"m","rect":"40x20","fill":"#000000","hidden":true,"mblur":true,
              "anim":{{"x":"60 -> 140 @0-10f"}}{fx}}}"##
        )),
        5.0,
    );
    let matte = only_layer(&frame).matte.as_ref().expect("a matte");
    match &*matte.source {
        Node::Layer(source) => assert!(
            !source.children.is_empty() || !source.motion.is_empty(),
            "an empty matte: {source:?}"
        ),
        other => panic!("not a layer: {other:?}"),
    }
}

/// At the first frame of its span a blurred layer is whole: the shutter opens before
/// its span, and those moments move it rather than leave it out.
#[rstest]
#[case::drawn_at_each_moment("")]
#[case::drawn_once_and_moved(r##","fx":[{"fill":"#FFFFFF"}]"##)]
fn a_blurred_layer_does_not_fade_in_at_its_start(#[case] fx: &str) {
    let frame = list(
        &scene(&format!(
            r##"{{"id":"r","rect":"40x20","fill":"#000000","mblur":true,"span":"2f-10f",
              "anim":{{"x":"60 -> 140 @0-10f"}}{fx}}}"##
        )),
        2.0,
    );
    let layer = only_layer(&frame);
    let opacity = match layer.motion.is_empty() {
        true => layer
            .children
            .iter()
            .map(|child| match child {
                Node::Layer(sample) => sample.opacity,
                other => panic!("not a layer: {other:?}"),
            })
            .sum(),
        false => layer.opacity,
    };
    assert!((opacity - 1.0).abs() < 1e-4, "opacity {opacity}");
}

/// The groups of `scene`'s root nodes in the order they draw at frame 0.
fn root_groups(scene: &str) -> Vec<Vec<usize>> {
    let session = session(scene);
    let state = session.frame(0.0).expect("a frame");
    paint_groups(&state, &session.graph().expect("a graph").root.nodes)
}

/// The ids of `scene`'s root nodes in the order they draw at frame 0.
fn painted(scene: &str) -> Vec<String> {
    let session = session(scene);
    let state = session.frame(0.0).expect("a frame");
    paint_order(&state, &session.graph().expect("a graph").root.nodes)
        .into_iter()
        .map(|i| state.nodes[i].id.clone())
        .collect()
}

#[test]
fn a_run_of_3d_layers_draws_the_farthest_first() {
    let order = painted(&scene(
        r#"{"id":"near","rect":"10x10","3d":true,"z":-50},
           {"id":"far","rect":"10x10","3d":true,"z":200},
           {"id":"middle","rect":"10x10","3d":true}"#,
    ));
    assert_eq!(order, ["far", "middle", "near"]);
}

#[test]
fn a_flat_layer_keeps_the_runs_on_each_side_apart() {
    let order = painted(&scene(
        r#"{"id":"a","rect":"10x10","3d":true,"z":-50},
           {"id":"b","rect":"10x10","3d":true,"z":200},
           {"id":"flat","rect":"10x10"},
           {"id":"c","rect":"10x10","3d":true,"z":-80},
           {"id":"d","rect":"10x10","3d":true,"z":300}"#,
    ));
    assert_eq!(order, ["b", "a", "flat", "d", "c"]);
}

#[test]
fn a_layer_that_draws_nothing_splits_no_run() {
    let order = painted(&scene(
        r#"{"id":"a","rect":"10x10","3d":true,"z":-50},
           {"id":"rig","pivot":true},
           {"id":"cam","camera":true},
           {"id":"b","rect":"10x10","3d":true,"z":200}"#,
    ));
    assert_eq!(order, ["b", "a"]);
}

/// D319: an adjusting layer keeps its place in the list, however near
/// the camera it is, and keeps the 3D runs on each side apart.
#[test]
fn an_adjusting_3d_layer_keeps_its_place_and_splits_the_run() {
    let order = painted(&scene(
        r##"{"id":"a","rect":"10x10","3d":true,"z":-50},
           {"id":"b","rect":"10x10","3d":true,"z":200},
           {"id":"adj","rect":"10x10","3d":true,"z":-500,"adjust":true,"fx":[{"fill":"#0000FF"}]},
           {"id":"c","rect":"10x10","3d":true,"z":-80},
           {"id":"d","rect":"10x10","3d":true,"z":300}"##,
    ));
    assert_eq!(order, ["b", "a", "adj", "d", "c"]);
}

/// D319: a 3D adjusting layer nearer the camera than a 3D layer listed
/// above it adjusts only what is listed below it: the red card above it
/// stays red, the green one below turns blue.
#[test]
fn an_adjusting_3d_layer_leaves_a_layer_listed_above_it_alone() {
    let layers = r##"{"id":"below","rect":"60x60","fill":"#00FF00","3d":true,"position":[50,50],"z":100},
        {"id":"adj","rect":"200x100","3d":true,"z":-100,"adjust":true,"fx":[{"fill":"#0000FF"}]},
        {"id":"above","rect":"60x60","fill":"#FF0000","3d":true,"position":[150,50],"z":100}"##;
    assert_eq!(
        colours(&scene(layers), &[(50, 50), (150, 50)]),
        [[0, 0, 255], [255, 0, 0]]
    );
}

#[test]
fn equally_deep_3d_layers_keep_their_list_order() {
    let order = painted(&scene(
        r#"{"id":"a","rect":"10x10","3d":true},{"id":"b","rect":"10x10","3d":true}"#,
    ));
    assert_eq!(order, ["a", "b"]);
}

#[test]
fn a_small_layer_just_in_front_of_a_turned_card_draws_over_it() {
    // A wide card turned about Y, and a label 1 px in front of it near the
    // edge turned away: the label's centre is deeper than the card's, but
    // all of it is on the camera's side of the card's plane.
    let layers = r#"{"id":"label","rect":"20x20","3d":true,"parent":"card","position":[30,50],"z":-1},
           {"id":"card","rect":"400x100","3d":true,"rotate-y":50}"#;
    let session = session(&scene(layers));
    let state = session.frame(0.0).expect("a frame");
    let depth = |i: usize| {
        let node = &state.nodes[i];
        state
            .view
            .depth(node.space.expect("3D"), node.local_bounds.center())
    };
    let (label, card) = (0, 1);
    assert_eq!(state.nodes[label].id, "label");
    assert!(depth(label) > depth(card), "the label's centre is deeper");
    assert_eq!(painted(&scene(layers)), ["card", "label"]);
}

#[test]
fn layers_in_one_plane_keep_their_list_order_however_deep_their_centres() {
    let order = painted(&scene(
        r#"{"id":"edge","rect":"20x20","3d":true,"parent":"wide","position":[370,50]},
           {"id":"wide","rect":"400x100","3d":true,"rotate-y":50}"#,
    ));
    assert_eq!(order, ["edge", "wide"]);
}

#[test]
fn a_collapsed_composition_joins_the_outer_camera() {
    // The inner card sits at depth 0 of a 100x50 composition, collapsed into
    // the 200x100 scene: it is seen through the scene's default camera, not
    // the composition's own, so it shows at its size where the composition
    // puts it.
    let session = session(
        r#"{"nakkash":1,"size":"200x100","fps":10,"dur":"1s",
        "comps":{"inner":{"size":"100x50","dur":"1s","layers":[{"id":"card","rect":"20x10","3d":true,"at":"10 5"}]}},
        "layers":[{"id":"held","comp":"inner","collapse":true,"at":"100 50"}]}"#,
    );
    let state = session.frame(0.0).unwrap();
    let held = &state.nodes[0];
    let ContentState::Comp(_, Some(inner)) = &held.content else {
        panic!("a shown composition");
    };
    let inner = joined(inner, Sight::of(&state), held);
    assert_eq!(inner.view, state.view);
    let plane = inner.nodes[0].plane.unwrap();
    // Corner (0, 0) of the card: 10 px left and 5 px up of the
    // composition's (10, 5), in the group the comp node's transform moves.
    let corner = space::project(plane, nakkash_raster::kurbo::Point::ZERO).unwrap();
    let on_canvas = held.transform * corner;
    assert!(
        (on_canvas.x - 50.0).abs() < 1e-6 && (on_canvas.y - 25.0).abs() < 1e-6,
        "{on_canvas:?}"
    );
}

/// The columns and rows of `scene`'s frame 0 where something opaque enough
/// was drawn over its black background, as `(x0, x1, y0, y1)`.
fn lit_box(scene: &str) -> (usize, usize, usize, usize) {
    let image = session(scene)
        .render_with(0.0, crate::RenderOptions::GOLDEN)
        .expect("a frame");
    let (w, h) = (image.width() as usize, image.height() as usize);
    let px = image.pixels();
    let lit = |x: usize, y: usize| px[(y * w + x) * 4] > 128;
    let xs: Vec<usize> = (0..w).filter(|&x| (0..h).any(|y| lit(x, y))).collect();
    let ys: Vec<usize> = (0..h).filter(|&y| (0..w).any(|x| lit(x, y))).collect();
    (
        xs[0],
        *xs.last().unwrap() + 1,
        ys[0],
        *ys.last().unwrap() + 1,
    )
}

/// A 200x100 scene drawing `mid`, a 200x60 collapsed 3D composition laid
/// 20 px lower than its canvas's middle, whose layers are `mid_layers`;
/// `inner`, a 200x60 composition, holds a white 20x10 3D card at its
/// middle.
fn nested_cards(mid_layers: &str) -> String {
    format!(
        r##"{{"nakkash":1,"size":"200x100","fps":10,"dur":"1s","bg":"#000000",
        "comps":{{
          "inner":{{"size":"200x60","dur":"1s","layers":[
            {{"id":"card","rect":"20x10","fill":"#FFFFFF","3d":true,"position":[100,30]}}]}},
          "mid":{{"size":"200x60","dur":"1s","layers":[{mid_layers}]}}}},
        "layers":[{{"id":"m","comp":"mid","collapse":true,"3d":true,
          "anchor":[100,30],"position":[100,70]}}]}}"##
    )
}

/// A 3D layer two collapsed compositions deep takes each composition's
/// move once (D264): the card in `inner`, collapsed into `mid`, draws where
/// the same card drawn in `mid` itself does, not the outer move lower
/// again (m604's title, 80 px low under its card's matte).
#[rstest]
#[case::flat_inner("")]
#[case::inner_in_3d(r#","3d":true"#)]
#[case::inner_moved(r#","3d":true,"anchor":[100,30],"position":[90,20]"#)]
fn a_3d_layer_in_nested_collapsed_comps_takes_each_move_once(#[case] keys: &str) {
    let direct = lit_box(&nested_cards(
        r##"{"id":"card","rect":"20x10","fill":"#FFFFFF","3d":true,"position":[100,30]}"##,
    ));
    assert_eq!(direct, (90, 110, 65, 75));
    let moved = keys.contains("position");
    let nested = lit_box(&nested_cards(&format!(
        r#"{{"id":"i","comp":"inner","collapse":true{keys}{}}}"#,
        match moved {
            true => "",
            false => r#","position":[100,30],"anchor":[100,30]"#,
        }
    )));
    let want = match moved {
        true => (80, 100, 55, 65),
        false => direct,
    };
    assert_eq!(nested, want);
}

#[test]
fn a_3d_layer_at_depth_zero_draws_where_a_flat_one_does() {
    let flat = lit_box(&scene(r##"{"id":"c","rect":"80x40","fill":"#FFFFFF"}"##));
    let deep = lit_box(&scene(
        r##"{"id":"c","rect":"80x40","fill":"#FFFFFF","3d":true}"##,
    ));
    assert_eq!(flat, deep);
}

#[test]
fn a_3d_layer_turned_about_y_is_foreshortened() {
    // 80 px wide, turned 60°: about 40 px on screen, a little more for the
    // nearer edge's perspective.
    let (x0, x1, _, _) = lit_box(&scene(
        r##"{"id":"c","rect":"80x40","fill":"#FFFFFF","3d":true,"rotate-y":60}"##,
    ));
    let width = x1 - x0;
    assert!((39..=43).contains(&width), "{width}");
}

#[test]
fn a_3d_layer_farther_away_draws_smaller() {
    // One zoom away from the default camera (200 · 50/36 px): half size.
    let (x0, x1, y0, y1) = lit_box(&scene(
        r##"{"id":"c","rect":"80x40","fill":"#FFFFFF","3d":true,"z":277.7777777777778}"##,
    ));
    assert_eq!((x1 - x0, y1 - y0), (40, 20));
}

/// The colour at the centre of frame `frame` of a 400x200 scene of `layer`
/// over a grey ground, drawn as `render` draws it, with the layer's motion
/// blur on or off. `layer` may name `picture.png`, a 40x40 image of the
/// colour `#3A7BD5`, written beside the scene.
fn centre(layer: &str, mblur: bool, frame: f64) -> [u8; 4] {
    let dir = std::env::temp_dir().join(format!(
        "nakkash-engine-blur-colour-{}-{}",
        std::process::id(),
        layer.len() + usize::from(mblur)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let picture = nakkash_raster::Image::new(40, 40, [58, 123, 213, 255].repeat(1600)).unwrap();
    std::fs::write(dir.join("picture.png"), picture.to_png().unwrap()).unwrap();
    let path = dir.join("scene.json");
    let scene = format!(
        r##"{{"nakkash":1,"size":"400x200","fps":10,"dur":"1s","bg":"#808080",
            "layers":[{{"id":"l",{layer},"mblur":{mblur}}}]}}"##
    );
    std::fs::write(&path, scene).unwrap();
    let image = Session::open(&path).unwrap().render(frame).unwrap();
    image.pixel(200, 100).unwrap()
}

/// Motion blur averages a layer's drawings, so where every one of them is
/// the same colour, the blurred frame keeps that colour: no channel drifts.
/// ENGINE-GAPS #49 saw blurred screenshots come out tinted yellow and green.
#[rstest]
#[case::a_shape(r##""rect":"300x160","fill":"#3A7BD5","anim":{"x":"180 -> 220 @0-1s"}"##)]
#[case::a_scaled_picture(
    r#""image":"picture.png","box":[40,40],"anim":{"y":"90 -> 110 @0-1s","scale":"6 -> 7 @0-1s"}"#
)]
#[case::a_picture_with_effects(
    r#""image":"picture.png","box":[40,40],"scale":6,"fx":[{"transform":1}],"anim":{"x":"180 -> 220 @0-1s"}"#
)]
#[case::a_turning_3d_picture(
    r#""image":"picture.png","box":[40,40],"scale":6,"3d":true,"anim":{"rotate-y":"-20 -> 20 @0-1s"}"#
)]
fn a_blurred_layer_keeps_its_colour(#[case] layer: &str) {
    let sharp = centre(layer, false, 5.0);
    let blurred = centre(layer, true, 5.0);
    let drift = sharp
        .iter()
        .zip(blurred)
        .map(|(a, b)| a.abs_diff(b))
        .max()
        .unwrap();
    assert!(drift <= 1, "sharp {sharp:?}, blurred {blurred:?}");
}

/// A blurred pivot blurs the layer it moves: the layer is drawn at each
/// moment of the shutter, though the pivot itself draws nothing.
#[test]
fn a_layer_moved_by_a_blurred_pivot_is_drawn_blurred() {
    let frame = list(
        &scene(
            r##"{"id":"p","pivot":true,"mblur":true,"anim":{"x":"20 -> 180 @0-10f"}},
                {"id":"card","rect":"40x20","fill":"#000000","parent":"p"}"##,
        ),
        5.0,
    );
    let samples = only_layer(&frame).children.len();
    assert!(samples > 1, "{samples} drawings");
}

/// The display list at frame 5 of a 400x200 scene of `layer`, written
/// beside a 40x40 `picture.png`.
fn list_with_picture(layer: &str) -> Frame {
    let dir = std::env::temp_dir().join(format!(
        "nakkash-engine-still-{}-{}",
        std::process::id(),
        layer.len()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let picture = nakkash_raster::Image::new(40, 40, [58, 123, 213, 255].repeat(1600)).unwrap();
    std::fs::write(dir.join("picture.png"), picture.to_png().unwrap()).unwrap();
    let path = dir.join("scene.json");
    let scene = format!(
        r#"{{"nakkash":1,"size":"400x200","fps":10,"dur":"1s","layers":[{{"id":"l",{layer}}}]}}"#
    );
    std::fs::write(&path, scene).unwrap();
    Session::open(&path).unwrap().display_list(5.0).unwrap()
}

/// A blurred picture is the same at every moment, so it is drawn once and
/// moved, flat or through its camera, rather than drawn at each moment.
#[rstest]
#[case::flat(r#""image":"picture.png","box":[40,40],"mblur":true,"anim":{"x":"20 -> 380 @0-1s"}"#)]
#[case::in_3d(r#""image":"picture.png","box":[40,40],"mblur":true,"3d":true,"anim":{"rotate-y":"-60 -> 60 @0-1s"}"#)]
fn a_blurred_picture_is_drawn_once_and_moved(#[case] layer: &str) {
    let frame = list_with_picture(layer);
    let layer = only_layer(&frame);
    let moves = match &layer.projection {
        Some(projection) => projection.samples.len(),
        None => layer.motion.len(),
    };
    assert!(
        moves > 1,
        "{moves} moves, {} drawings",
        layer.children.len()
    );
    assert_eq!(layer.children.len(), 1, "drawn once");
}

/// A full-frame black rect of a 200x100 scene at 10 fps whose particles
/// effect sends one white disc 4 px across to the right at 600 px a
/// second from x 20, with `more` after its keys.
fn one_particle(more: &str) -> String {
    scene(&format!(
        r##"{{"id":"p","rect":"200x100","fill":"#000000","at":"100 50",
          "fx":[{{"particles":1,"longevity":1,"position":[20,50],"radius-x":0,"radius-y":0,
            "velocity":600,"resistance":0,"extra":0,"direction":90,"animation":"direction",
            "birth-size":4,"death-size":4,"size-variation":0,"birth-color":"#FFFFFF",
            "death-color":"#FFFFFF","shape":"disc","opacity-map":"constant"}}]{more}}}"##
    ))
}

/// Particles fly on inside their effect while their layer stands still,
/// so a blurred particles layer is drawn at each moment, each at its own
/// time, still or moving, rather than drawn once and moved.
#[rstest]
#[case::still(r#","mblur":true"#)]
#[case::moving(r#","mblur":true,"anim":{"x":"80 -> 120 @0-10f"}"#)]
fn a_blurred_particles_layer_is_drawn_at_each_moment(#[case] more: &str) {
    let frame = list(&one_particle(more), 2.0);
    let layer = only_layer(&frame);
    assert!(layer.motion.is_empty(), "moved: {:?}", layer.motion);
    let times: Vec<f64> = layer
        .children
        .iter()
        .map(|child| match child {
            Node::Layer(sample) => sample.time,
            other => panic!("not a layer: {other:?}"),
        })
        .collect();
    assert_eq!(times.len(), 16, "{times:?}");
    assert!(times.windows(2).all(|t| t[0] < t[1]), "{times:?}");
    // The shutter is open from a quarter frame before frame 2 to a quarter
    // after it.
    assert!(
        times.iter().all(|t| (0.175..=0.225).contains(t)),
        "{times:?}"
    );
}

/// How many moments the shutter of a still text layer "ab" takes at frame
/// 5, with `keys` after its id, whose animator applies `moves` by an
/// amount keyed from 1 to 0 over the first second; none when it is drawn
/// once, its moments all alike ([D211]).
///
/// [D211]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D211-motion-blur-blurs-motion-only.md
fn text_moments(keys: &str, moves: &str) -> Option<usize> {
    let frame = list(
        &scene(&format!(
            r##"{{"id":"t",{keys}"text":"ab","font":"Inter Variable 20","fill":"#FFFFFF","mblur":true,
              "animate":[{{"animator":[{{"range":"char","anim":{{"amount":"1 -> 0 @0-1s"}}}}],{moves}}}]}}"##
        )),
        5.0,
    );
    let layer = only_layer(&frame);
    layer.shutter.then_some(layer.children.len())
}

/// Animators move a text's glyphs while its layer's box stands still, so
/// the glyphs' own travel sets how many moments the shutter takes: on a 3D
/// layer, glyphs an animator flies at the camera grow about the point in
/// line with it and sweep across the frame, which takes more than the
/// setting's 16 moments, while glyphs it leaves in place draw alike at
/// every moment and are drawn once ([D211]).
///
/// [D211]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D211-motion-blur-blurs-motion-only.md
#[test]
fn glyphs_an_animator_moves_in_depth_take_moments_by_their_own_travel() {
    let keys = r#""3d":true,"at":"20 50","#;
    assert_eq!(text_moments(keys, r#""z":0"#), None);
    let flying = text_moments(keys, r#""z":-300"#);
    assert!(flying.is_some_and(|n| n > 16), "{flying:?} moments");
}

/// The lit pixels of `scene` at frame 2, and the brightest red.
fn lit(scene: &str) -> (usize, u8) {
    let image = session(scene).render(2.0).expect("a frame");
    let reds = image.pixels().chunks_exact(4).map(|p| p[0]);
    (
        reds.clone().filter(|&r| r > 0).count(),
        reds.max().unwrap_or(0),
    )
}

/// With motion blur a fast particle streaks: it covers far more pixels,
/// each dimmer, rather than draw the same frame as without.
#[test]
fn a_blurred_particle_streaks_along_its_flight() {
    let (sharp, sharp_peak) = lit(&one_particle(""));
    let (blurred, blurred_peak) = lit(&one_particle(r#","mblur":true"#));
    // A disc 4 px across, against a streak of 30 px (600 px/s over half a
    // frame at 10 fps) by 4.
    assert!(sharp <= 30, "{sharp} sharp pixels");
    assert!(blurred >= 3 * sharp, "{blurred} blurred, {sharp} sharp");
    assert!(blurred_peak < sharp_peak, "{blurred_peak} vs {sharp_peak}");
}

/// The frame `frame` of `scene` drawn at `quality`.
fn drawn_at(scene: &str, frame: f64, quality: nakkash_raster::Quality) -> nakkash_raster::Image {
    let options = nakkash_raster::RenderOptions {
        quality,
        ..nakkash_raster::RenderOptions::GOLDEN
    };
    session(scene).render_with(frame, options).unwrap()
}

/// Motion blur blurs motion only ([D211]): a layer standing still over the
/// shutter draws the bits it draws without blur, at either quality. The
/// cases are the reduced fuzz scenes of the relation `still-blur`: a
/// translucent shape, whose shares of its opacity summed rounded an edge
/// px a level off, and a sphere with noise, which drew a new pattern at
/// each moment.
///
/// [D211]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D211-motion-blur-blurs-motion-only.md
#[rstest]
#[case::translucent_shape(
    r##"{"id":"l","shapes":[{"path":"M16.84,15.29 L80.23,8.7 L100.21,22.72 L93.54,37.93 L72.06,9.61 Z"},{"fill":"#FFFFFF","opacity":0.79}]"##,
    6.0
)]
#[case::sphere_with_noise(r##"{"id":"l","sphere":237.85,"fx":[{"add-noise":1}]"##, 0.0)]
fn a_layer_standing_still_draws_the_same_blurred(#[case] layer: &str, #[case] frame: f64) {
    let scene = |blur: &str| format!(r#"{{"nakkash":1,"dur":"12f","layers":[{layer}{blur}}}]}}"#);
    for quality in [
        nakkash_raster::Quality::Fast,
        nakkash_raster::Quality::Precise,
    ] {
        let sharp = drawn_at(&scene(""), frame, quality);
        let blurred = drawn_at(&scene(r#","mblur":true"#), frame, quality);
        assert!(sharp == blurred, "{quality:?}");
    }
}

/// A shape with `wiggle-paths` blurs its moving vertices when `wiggles` is
/// positive, and stays bit-exact with `mblur` when `wiggles` is zero
/// ([D211], [D334]).
///
/// [D211]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D211-motion-blur-blurs-motion-only.md
/// [D334]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D334-wiggle-items-are-timed-in-the-format-catalogue.md
#[test]
fn a_wiggling_shape_blurs_when_moving_and_stays_exact_when_frozen() {
    let scene = |modifier: &str, blur: &str| {
        format!(
            r##"{{"nakkash":1,"size":"120x120","dur":"10f","layers":[{{"id":"l","shapes":[{{"path":"M20,20 L100,20 L60,100 Z"}},{{{modifier}}},{{"fill":"#FFFFFF"}}]{blur}}}]}}"##
        )
    };
    let moving_sharp = drawn_at(
        &scene(r#""wiggle-paths":20"#, ""),
        9.0,
        nakkash_raster::Quality::Precise,
    );
    let moving_blurred = drawn_at(
        &scene(r#""wiggle-paths":20"#, r#","mblur":true"#),
        9.0,
        nakkash_raster::Quality::Precise,
    );
    assert!(moving_sharp != moving_blurred);
    for quality in [
        nakkash_raster::Quality::Fast,
        nakkash_raster::Quality::Precise,
    ] {
        let frozen_sharp = drawn_at(&scene(r#""wiggle-paths":20,"wiggles":0"#, ""), 9.0, quality);
        let frozen_blurred = drawn_at(
            &scene(r#""wiggle-paths":20,"wiggles":0"#, r#","mblur":true"#),
            9.0,
            quality,
        );
        assert!(frozen_sharp == frozen_blurred, "{quality:?}");
    }
}

/// A composition that hangs over the frame's edges draws its layers as it
/// does where it fits: an effect that reads the whole box of a layer
/// without one, or measures from it, meets the composition's canvas, the
/// part past the frame included ([D335]).
///
/// [D335]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D335-an-effect-reads-the-whole-canvas-of-a-composition-past-the-frame.md
#[rstest]
#[case::motion_tile(r#"{"motion-tile":0}"#)]
#[case::wrap(r#"{"wrap":[20,30]}"#)]
#[case::mirror(r#"{"mirror":[50,40],"angle":180}"#)]
#[case::mirror_after_tile(r#"{"motion-tile":0},{"mirror":[50,40],"angle":180}"#)]
#[case::linear_wipe(r#"{"linear-wipe":0.4,"angle":90}"#)]
#[case::venetian_blinds(r#"{"venetian-blinds":0.5,"width":14}"#)]
#[case::mosaic(r#"{"mosaic":7,"rows":5}"#)]
fn a_composition_past_the_frame_draws_its_layers_as_it_does_inside(#[case] fx: &str) {
    let scene = |[x, y]: [i32; 2]| {
        format!(
            r##"{{"nakkash":1,"size":"100x80","dur":"1f",
            "comps":{{"c":{{"size":"100x80","dur":"1f","layers":[
                {{"id":"l","at":"10 5","shapes":[{{"rect":[60,50],"position":[55,45]}},{{"fill":"#3080F0"}}],"fx":[{fx}]}}
            ]}}}},
            "layers":[{{"id":"i","comp":"c","position":[{x},{y}]}}]}}"##
        )
    };
    let shift = [30usize, 20];
    for quality in [
        nakkash_raster::Quality::Fast,
        nakkash_raster::Quality::Precise,
    ] {
        let inside = drawn_at(&scene([50, 40]), 0.0, quality);
        for way in [1i32, -1] {
            let [dx, dy] = shift.map(|s| way * s as i32);
            let past = drawn_at(&scene([50 + dx, 40 + dy]), 0.0, quality);
            let at = |image: &nakkash_raster::Image, x: i32, y: i32| {
                let i = (y * 100 + x) as usize * 4;
                <[u8; 4]>::try_from(&image.pixels()[i..i + 4]).unwrap()
            };
            let mut shown = 0;
            for y in dy.max(0)..80 + dy.min(0) {
                for x in dx.max(0)..100 + dx.min(0) {
                    let (a, b) = (at(&inside, x - dx, y - dy), at(&past, x, y));
                    shown += usize::from(a[2] > 0);
                    let apart = a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b)).max();
                    assert!(
                        apart <= Some(1),
                        "{quality:?} moved {dx} {dy}, px {x} {y}: {a:?} inside, {b:?} past"
                    );
                }
            }
            assert!(shown > 0, "{quality:?} moved {dx} {dy}: nothing compared");
        }
    }
}

/// What moves inside a layer with effects blurs over the shutter, as it does
/// without effects ([D434]): the fill below paints the layer its own colour,
/// so with it and without it the frame is the same but for rounding.
///
/// [D434]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D434-what-moves-inside-a-layer-with-effects-blurs-too.md
#[rstest]
#[case::a_growing_shape(
    r##""shapes":[{"group":[{"rect":[40,40],"anim":{"size":[[0,[40,40]],[10,[340,40]]]}},{"fill":"#3A7BD5"}]}],"at":"200 100""##
)]
#[case::a_growing_shape_that_moves(
    r##""shapes":[{"group":[{"rect":[40,40],"anim":{"size":[[0,[40,40]],[10,[240,40]]]}},{"fill":"#3A7BD5"}]}],"collapse":true,"anim":{"position":[[0,[100,100]],[10,[300,100]]]}"##
)]
#[case::a_mask_that_opens(
    r##""rect":"300x100","fill":"#3A7BD5","at":"200 100","mask":[{"mask":"M0,0 L40,0 L40,100 L0,100 Z","anim":{"path":[[0,"M0,0 L40,0 L40,100 L0,100 Z"],[10,"M0,0 L300,0 L300,100 L0,100 Z"]]}}]"##
)]
fn what_moves_inside_a_layer_with_effects_blurs(#[case] layer: &str) {
    let drawn = |more: &str| {
        let scene = format!(
            r##"{{"nakkash":1,"size":"400x200","fps":10,"dur":"1s","bg":"#808080","shutter":"360 -90 16","layers":[{{"id":"l",{layer}{more}}}]}}"##
        );
        drawn_at(&scene, 5.0, nakkash_raster::Quality::Precise)
    };
    let effect = r##","fx":[{"fill":"#3A7BD5"}]"##;
    let plain = drawn(r#","mblur":true"#);
    let effected = drawn(&format!(r#"{effect},"mblur":true"#));
    let sharp = drawn(effect);
    let most = |a: &nakkash_raster::Image, b: &nakkash_raster::Image| {
        a.pixels()
            .iter()
            .zip(b.pixels())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
    };
    assert!(most(&plain, &sharp) > Some(40), "it moves");
    // The plain layer may take more moments than the one with effects.
    assert!(
        most(&plain, &effected) <= Some(12),
        "{:?}",
        most(&plain, &effected)
    );
}

/// Still moved layers (pinned or off-canvas effected layers) skip redundant
/// motion-blur moves so whole-box and widened-grid paths run as without blur
/// ([D211], [D342]).
///
/// [D211]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D211-motion-blur-blurs-motion-only.md
/// [D342]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D342-still-moved-layers-skip-motion-blur.md
#[rstest]
#[case::pinned_glow_color_key(
    "308x246",
    r##"{"id":"l0","rect":"172x184","fx":[{"corner-pin":[0,0]},{"glow":271},{"color-key":"#000000"}]"##
)]
#[case::off_canvas_lens(
    "152x234",
    r##"{"id":"l1","rect":"94x234","fx":[{"lens":11348}],"scale":[3,1]"##
)]
fn still_moved_layers_skip_motion_blur_and_draw_identically(
    #[case] size: &str,
    #[case] layer: &str,
) {
    let scene = |blur: &str| {
        format!(r#"{{"nakkash":1,"size":"{size}","dur":"1f","layers":[{layer}{blur}}}]}}"#)
    };
    let blurred_list = list(&scene(r#","mblur":true"#), 0.0);
    assert!(only_layer(&blurred_list).motion.is_empty());
    for quality in [
        nakkash_raster::Quality::Fast,
        nakkash_raster::Quality::Precise,
    ] {
        let sharp = drawn_at(&scene(""), 0.0, quality);
        let blurred = drawn_at(&scene(r#","mblur":true"#), 0.0, quality);
        assert!(sharp == blurred, "{quality:?}");
    }
}

/// A still 3D layer with effects keeps its frame projection with empty
/// `projection.samples` and draws identically with motion blur ([D342]).
///
/// [D342]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D342-still-moved-layers-skip-motion-blur.md
#[test]
fn a_still_3d_effected_layer_skips_projection_samples() {
    let scene = |blur: &str| {
        format!(
            r##"{{"nakkash":1,"size":"200x100","dur":"12f","layers":[{{"id":"l","rect":"60x40","fill":"#FFFFFF","3d":true,"fx":[{{"fill":"#FF0000"}}]{blur}}}]}}"##
        )
    };
    let blurred_list = list(&scene(r#","mblur":true"#), 0.0);
    let projection = only_layer(&blurred_list)
        .projection
        .as_ref()
        .expect("a 3D projection");
    assert!(projection.samples.is_empty());
    for quality in [
        nakkash_raster::Quality::Fast,
        nakkash_raster::Quality::Precise,
    ] {
        let sharp = drawn_at(&scene(""), 0.0, quality);
        let blurred = drawn_at(&scene(r#","mblur":true"#), 0.0, quality);
        assert!(sharp == blurred, "{quality:?}");
    }
}

/// A still layer whose corner pin animates keeps identity motion moves paired
/// with pin moments and still blurs ([D342]).
///
/// [D342]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D342-still-moved-layers-skip-motion-blur.md
#[test]
fn a_still_layer_with_an_animated_corner_pin_still_blurs() {
    let scene = |blur: &str| {
        format!(
            r##"{{"nakkash":1,"size":"200x100","fps":10,"dur":"1s","layers":[{{"id":"l","rect":"80x60","fill":"#FFFFFF","at":"100 50","fx":[{{"corner-pin":[0,0],"anim":{{"top-right":[[0,[0,0]],[10,[60,20]]]}}}}]{blur}}}]}}"##
        )
    };
    let blurred_list = list(&scene(r#","mblur":true"#), 5.0);
    let layer = only_layer(&blurred_list);
    assert!(!layer.motion.is_empty());
    assert!(layer.motion.iter().all(|m| *m == Affine::IDENTITY));
    assert!(
        !layer.effects[0]
            .pin_moments(Rect::new(0.0, 0.0, 80.0, 60.0))
            .is_empty()
    );
    let sharp = drawn_at(&scene(""), 5.0, nakkash_raster::Quality::Precise);
    let blurred = drawn_at(
        &scene(r#","mblur":true"#),
        5.0,
        nakkash_raster::Quality::Precise,
    );
    assert!(sharp != blurred);
}

/// One-file finding 1: six cards in `#F1EEE7` (one `#E2583E`), still at
/// frame 10, under their own `mblur`, a blurred pivot's, or none. Fast
/// quality drew the blurred ones with each channel rounded up to a
/// multiple of 16 (`#FFF0F0`, `#F06040`); now each card's centre is its
/// colour exactly, at either quality.
#[test]
fn a_still_blurred_layer_keeps_its_colour_at_fast_quality() {
    let scene = r##"{"nakkash":1,"size":"400x200","fps":30,"dur":"1s","bg":"#808080","layers":[
        {"id":"p","pivot":true,"anchor":[0,0],"position":[0,0],"mblur":true},
        {"id":"a","rect":"90x90","fill":"#F1EEE7","anchor":[0,0],"position":[5,5]},
        {"id":"b","rect":"90x90","fill":"#F1EEE7","anchor":[0,0],"position":[105,5],"parent":"p"},
        {"id":"c","rect":"90x90","fill":"#F1EEE7","anchor":[0,0],"position":[205,5],"anim":{"scale-x":[[0,0,"ease-out"],[2,1]]}},
        {"id":"d","rect":"90x90","fill":"#F1EEE7","anchor":[0,0],"position":[305,5],"parent":"p","anim":{"scale-x":[[0,0,"ease-out"],[2,1]]}},
        {"id":"e","rect":"90x90","fill":"#F1EEE7","anchor":[0,0],"position":[5,105],"mblur":true},
        {"id":"f","rect":"90x90","fill":"#E2583E","mblur":true,"anchor":[0,0],"position":[105,105]}]}"##;
    let cream = [241, 238, 231, 255];
    let centres = [
        ((50, 50), cream),
        ((150, 50), cream),
        ((250, 50), cream),
        ((350, 50), cream),
        ((50, 150), cream),
        ((150, 150), [226, 88, 62, 255]),
    ];
    for quality in [
        nakkash_raster::Quality::Fast,
        nakkash_raster::Quality::Precise,
    ] {
        let image = drawn_at(scene, 10.0, quality);
        for ((x, y), colour) in centres {
            assert_eq!(
                image.pixel(x, y).unwrap(),
                colour,
                "({x}, {y}) at {quality:?}"
            );
        }
    }
}

/// A moving blurred layer at fast quality is within a level of precise.
#[test]
fn a_moving_blurred_layer_at_fast_quality_is_within_a_level_of_precise() {
    let scene = r##"{"nakkash":1,"size":"200x100","fps":30,"dur":"1s","bg":"#808080","layers":[
        {"id":"r","rect":"40x40","fill":"#E2583E","mblur":true,"anim":{"x":"20 -> 180 @0-1s"}}]}"##;
    let fast = drawn_at(scene, 12.0, nakkash_raster::Quality::Fast);
    let precise = drawn_at(scene, 12.0, nakkash_raster::Quality::Precise);
    let most = fast
        .pixels()
        .iter()
        .zip(precise.pixels())
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    assert!(most <= 1, "fast is {most} levels off precise");
}

/// A 30 fps counter keyed "10" at frame 0, "47" at 5 and "93" at 10, under
/// a pivot with `mblur` (`pivot`) or its own (`own`), the pivot moving by
/// `anim`.
fn counter(blur: &str, anim: &str) -> String {
    let (pivot, own) = match blur {
        "pivot" => (r#","mblur":true"#, ""),
        "own" => ("", r#","mblur":true"#),
        _ => ("", ""),
    };
    format!(
        r##"{{"nakkash":1,"size":"400x200","fps":30,"dur":"20f","bg":"#F1EEE7","layers":[
            {{"id":"p","pivot":true,"anchor":[0,0],"position":[0,0]{pivot}{anim}}},
            {{"id":"n","parent":"p","text":"10","font":"Inter Variable 120 800","fill":"#15171C",
              "at":"200 100"{own},"anim":{{"text":[[0,"10"],[5,"47"],[10,"93"]]}}}}]}}"##
    )
}

/// One-file finding 9: keyed words are discrete, so the shutter does not
/// blend the words before and after a key. At the key's frame, with
/// nothing moving, the blurred frame is the unblurred one exactly (it
/// drew both words: 346 colours against 201).
#[rstest]
#[case::by_a_pivot("pivot")]
#[case::by_its_own_blur("own")]
fn keyed_words_do_not_ghost_through_the_shutter(#[case] blur: &str) {
    let precise = nakkash_raster::Quality::Precise;
    let sharp = drawn_at(&counter("none", ""), 5.0, precise);
    let blurred = drawn_at(&counter(blur, ""), 5.0, precise);
    assert!(
        sharp.pixels() == blurred.pixels(),
        "the blurred frame differs"
    );
}

/// Keyed words that move still blur their motion: the moments show the
/// frame's words where each moment puts them, the same as words keyed
/// once to those words.
#[test]
fn moving_keyed_words_still_blur() {
    let moving = r#","anim":{"x":"0 -> 120 @0-10f"}"#;
    let precise = nakkash_raster::Quality::Precise;
    let keyed = drawn_at(&counter("pivot", moving), 5.0, precise);
    let sharp = drawn_at(&counter("none", moving), 5.0, precise);
    let once =
        counter("pivot", moving).replace(r#"[[0,"10"],[5,"47"],[10,"93"]]"#, r#"[[0,"47"]]"#);
    let unkeyed = drawn_at(&once, 5.0, precise);
    assert!(
        keyed.pixels() != sharp.pixels(),
        "the moving words did not blur"
    );
    assert!(
        keyed.pixels() == unkeyed.pixels(),
        "the moments showed other words"
    );
}

/// A scene shuttered at its root: a composition and a rect that move, blurred,
/// a still rect, and a composition that blurs inside by its own shutter.
const MOMENTS_SCENE: &str = r##"{"nakkash":1,"size":"200x100","fps":10,"dur":"1s","shutter":"180 -90 4",
  "comps":{
    "slide":{"size":"60x40","dur":"1s","layers":[
      {"id":"bar","rect":"20x10","fill":"#FF0000","anim":{"x":"0 -> 40 @0-10f"}}]},
    "spin":{"size":"60x40","dur":"1s","shutter":"180 -90 4","layers":[
      {"id":"tick","rect":"20x10","fill":"#00FF00","mblur":true,"anim":{"rotate":"0 -> 90 @0-10f"}}]}},
  "layers":[
    {"id":"still","rect":"40x20","fill":"#0000FF"},
    {"id":"moved","comp":"slide","mblur":true,"anim":{"x":"20 -> 180 @0-10f"}},
    {"id":"drawn","rect":"30x30","fill":"#FFFFFF","mblur":true,"anim":{"y":"10 -> 90 @0-10f"}},
    {"id":"inside","comp":"spin","at":"center center"}]}"##;

/// Motion blur evaluates the nodes it blurs, alone: a composition layer
/// moved as a whole only placed, without its composition, a rect drawn at
/// each moment in full, a layer inside a composition on that composition's
/// canvas, and nothing of a layer that does not blur.
#[test]
fn moments_evaluate_only_the_nodes_they_blur() {
    let session = session(MOMENTS_SCENE);
    let graph = session.graph().expect("graph");
    let state = session.frame(5.0).expect("frame");
    let moments = Moments::new(graph);
    session.list_in(graph, &state, &moments).expect("list");
    let held = moments.held();
    let root = |id: &str| graph.root.nodes.iter().position(|n| n.id == id).unwrap();
    let of = |canvas: Canvas, i: usize| -> Vec<(Need, bool)> {
        let mut of: Vec<(Need, bool)> = held
            .iter()
            .filter(|h| (h.0, h.1) == (canvas, i))
            .map(|h| (h.2, h.3))
            .collect();
        of.dedup();
        of
    };
    assert_eq!(of(Canvas::Root, root("moved")), [(Need::Place, false)]);
    assert_eq!(of(Canvas::Root, root("drawn")), [(Need::Draw, false)]);
    assert_eq!(of(Canvas::Comp(1), 0), [(Need::Draw, false)]);
    let blurred = [
        (Canvas::Root, root("moved")),
        (Canvas::Root, root("drawn")),
        (Canvas::Comp(1), 0),
    ];
    assert!(
        held.iter().all(|h| blurred.contains(&(h.0, h.1))),
        "only blurred nodes: {held:?}"
    );
}

/// A second list of the same frame, made with the same moments, evaluates
/// nothing more, and is the list made afresh.
#[test]
fn a_frame_s_lists_share_its_moments() {
    let session = session(MOMENTS_SCENE);
    let graph = session.graph().expect("graph");
    let state = session.frame(5.0).expect("frame");
    let moments = Moments::new(graph);
    let first = session.list_in(graph, &state, &moments).expect("list");
    let count = moments.held().len();
    let again = session.list_in(graph, &state, &moments).expect("list");
    assert_eq!(moments.held().len(), count);
    assert_eq!(first, again);
    let afresh = session
        .list_in(graph, &state, &Moments::new(graph))
        .expect("list");
    assert_eq!(first, afresh);
}

/// How many px of white ink on black the column `x` of `image` holds.
fn ink_down(image: &nakkash_raster::Image, x: u32) -> f64 {
    (0..image.height())
        .map(|y| f64::from(image.pixels()[((y * image.width() + x) * 4) as usize]) / 255.0)
        .sum()
}

/// Issue 417: a plane in the scene's 3D space, its line measured on the
/// screen, is drawn as wide at every distance from a camera that dollies
/// in on it; measured in the layer's units it widens as the camera nears.
#[rstest]
#[case("layer")]
#[case("screen")]
fn a_screen_width_holds_as_a_camera_dollies_in(#[case] space: &str) {
    let scene = format!(
        r##"{{"nakkash":1,"size":"200x200","fps":10,"dur":"1s","bg":"#000000","layers":[
        {{"id":"plane","3d":true,"z":0,"at":"100 100","shapes":[
            {{"path":"M-60,0 L60,0"}},
            {{"stroke":"#FFFFFF","width":3,"width-space":"{space}"}}]}},
        {{"id":"cam","camera":true,"position":[100,100],"target":[100,100],
          "anim":{{"z":"-600 -> -150 @0-9f linear"}}}}]}}"##
    );
    let widths: Vec<f64> = [0.0, 4.0, 9.0]
        .iter()
        .map(|&f| ink_down(&drawn_at(&scene, f, nakkash_raster::Quality::Precise), 100))
        .collect();
    match space {
        "screen" => {
            for width in &widths {
                assert!((width - 3.0).abs() < 0.05, "{widths:?}");
            }
        }
        _ => assert!(widths[2] > 2.0 * widths[0], "{widths:?}"),
    }
}

/// Two squares in 3D space, red flat at depth 0 and blue turned about Y
/// by `turn` degrees through its middle, both centred on the canvas.
fn crossed(turn: f64, blue_z: f64) -> String {
    format!(
        r##"{{"nakkash":1,"size":"400x300","fps":10,"dur":"1s","bg":"#000000","layers":[
        {{"id":"red","rect":"200x200","fill":"#FF0000","3d":true,"at":"200 150"}},
        {{"id":"blue","rect":"200x200","fill":"#0000FF","3d":true,"at":"200 150","z":{blue_z},"rotate-y":{turn}}}]}}"##
    )
}

/// The red and blue levels of px `(x, y)` of `image`.
fn red_blue(image: &nakkash_raster::Image, x: u32, y: u32) -> (u8, u8) {
    let i = ((y * image.width() + x) * 4) as usize;
    (image.pixels()[i], image.pixels()[i + 2])
}

/// Issue 418: planes that cross each hide the other on their own side of
/// the line where they meet, as one group drawn px by px.
#[test]
fn crossing_planes_hide_each_other_on_either_side_of_where_they_meet() {
    let scene = crossed(50.0, 0.0);
    assert_eq!(root_groups(&scene), [vec![0, 1]]);
    let image = drawn_at(&scene, 0.0, nakkash_raster::Quality::Precise);
    let (left, right) = (red_blue(&image, 150, 150), red_blue(&image, 250, 150));
    // One side shows red, the other blue, both opaque.
    assert!(
        (left.0 == 255 && right.1 == 255) || (left.1 == 255 && right.0 == 255),
        "{left:?} {right:?}"
    );
}

/// A matte cuts a plane of a crossing group where it lands, and the group
/// is still resolved px by px: the turned blue plane, kept only above the
/// middle by a hidden matte, hides the red one on its own side there and
/// shows it below. Drawn whole behind the group, as a matted member was,
/// it was hidden by the red plane on both.
#[test]
fn a_matted_plane_of_a_crossing_group_is_resolved_px_by_px() {
    let cut = r##",{"id":"cut","rect":"400x150","fill":"#FFFFFF","at":"200 75","hidden":true}]}"##;
    let scene = crossed(50.0, 0.0).replacen(
        r#""rotate-y":50}"#,
        r#""rotate-y":50,"matte":"cut alpha"}"#,
        1,
    );
    let scene = format!("{}{cut}", scene.trim_end().trim_end_matches("]}"));
    assert_eq!(root_groups(&scene), [vec![0, 1]]);
    let whole = drawn_at(&crossed(50.0, 0.0), 0.0, nakkash_raster::Quality::Precise);
    let x = match red_blue(&whole, 250, 150).1 == 255 {
        true => 250,
        false => 150,
    };
    let image = drawn_at(&scene, 0.0, nakkash_raster::Quality::Precise);
    assert_eq!(red_blue(&image, x, 100), (0, 255), "kept by the matte");
    assert_eq!(red_blue(&image, x, 200), (255, 0), "cut by the matte");
}

/// Issue 418: where no planes cross, every node is a group of its own and
/// the display list holds no crossing group, so it draws as before.
#[rstest]
#[case::apart(0.0, -50.0)]
#[case::turned_but_in_front(30.0, -300.0)]
fn planes_that_do_not_cross_draw_whole(#[case] turn: f64, #[case] z: f64) {
    let scene = crossed(turn, z);
    assert!(root_groups(&scene).iter().all(|group| group.len() == 1));
    let frame = list(&scene, 0.0);
    assert!(
        frame
            .nodes
            .iter()
            .all(|node| !matches!(node, Node::Layer(layer) if layer.crossing))
    );
}

/// A 3D grey (#808080) plane facing the camera, lit by `lights`, in an
/// 80x80 black scene, with `keys` added to the plane.
fn shaded(lights: &str, keys: &str) -> String {
    format!(
        r##"{{"nakkash":1,"size":"80x80","fps":10,"dur":"1s","bg":"#000000","layers":[
            {{"id":"plane","rect":"60x60","fill":"#808080","3d":true{keys}}},
            {{"id":"flat","rect":"10x10","fill":"#808080","at":"5 5"}}{lights}]}}"##
    )
}

#[test]
fn lights_shade_3d_layers_and_leave_flat_ones_and_unlit_scenes_alone() {
    let points = [(40, 40), (5, 5)];
    let unlit = colours(&shaded("", ""), &points);
    assert_eq!(unlit, [[130, 130, 130], [130, 130, 130]]);
    // A white ambient light the plane takes whole changes nothing.
    let ambient = r#",{"id":"fill","light":"ambient"}"#;
    assert_eq!(colours(&shaded(ambient, ""), &points), unlit);
    // Half of it, or a coloured one, multiplies the plane, not the flat layer.
    let half = r##",{"id":"fill","light":"ambient","color":"#FF0000","intensity":0.5}"##;
    assert_eq!(
        colours(&shaded(half, ""), &points),
        [[60, 0, 0], [130, 130, 130]]
    );
    // A sun turned 60° from the plane's normal gives it half its colour.
    let sun = r#",{"id":"sun","light":"directional","rotate-y":60}"#;
    assert_eq!(colours(&shaded(sun, ""), &points)[0], [60, 60, 60]);
    // Its material: no diffuse, and the sun leaves it black.
    assert_eq!(
        colours(&shaded(sun, r#","diffuse":0"#), &points)[0],
        [0, 0, 0]
    );
}

#[test]
fn a_hidden_light_or_one_outside_its_span_shades_nothing() {
    let points = [(40, 40)];
    let unlit = colours(&shaded("", ""), &points);
    for light in [
        r#",{"id":"sun","light":"directional","rotate-y":60,"hidden":true}"#,
        r#",{"id":"sun","light":"directional","rotate-y":60,"span":"0.5s-1s"}"#,
    ] {
        assert_eq!(colours(&shaded(light, ""), &points), unlit, "{light}");
    }
}

#[test]
fn a_collapsed_comps_3d_layers_take_the_lights_of_the_canvas_they_join() {
    let scene = |inner_light: &str, outer_light: &str| {
        format!(
            r##"{{"nakkash":1,"size":"80x80","fps":10,"dur":"1s","bg":"#000000",
              "comps":{{"card":{{"size":"80x80","dur":"1s","layers":[
                {{"id":"plane","rect":"60x60","fill":"#808080","3d":true}}{inner_light}]}}}},
              "layers":[{{"id":"c","comp":"card","collapse":true}}{outer_light}]}}"##
        )
    };
    let sun = r#",{"id":"sun","light":"directional","rotate-y":60}"#;
    let points = [(40, 40)];
    // Its own light is left out, as its own camera is; the outer one shades it.
    assert_eq!(colours(&scene(sun, ""), &points), [[130, 130, 130]]);
    assert_eq!(colours(&scene("", sun), &points), [[60, 60, 60]]);
    // Uncollapsed, the composition is drawn under its own lights.
    let own = scene(sun, "").replace(r#","collapse":true"#, "");
    assert_eq!(colours(&own, &points), [[60, 60, 60]]);
}

/// An 80x80 black scene with a red sphere of radius 20 in the middle at
/// depth 0, and `others` after it.
fn ball(others: &str) -> String {
    format!(
        r##"{{"nakkash":1,"size":"80x80","fps":10,"dur":"1s","bg":"#000000","layers":[
            {{"id":"ball","sphere":20,"color":"#FF0000","at":"40 40"}}{others}]}}"##
    )
}

#[test]
fn an_unlit_sphere_is_a_disc_of_its_colour_with_a_smooth_edge() {
    let scene = ball("");
    assert_eq!(
        colours(&scene, &[(40, 40), (2, 2)]),
        [[255, 0, 0], [0, 0, 0]]
    );
    let drawn = session(&scene)
        .render_with(0.0, nakkash_raster::RenderOptions::GOLDEN)
        .unwrap();
    // Some px of its edge are covered in part.
    let partly = drawn
        .pixels()
        .chunks(4)
        .filter(|p| p[0] > 0 && p[0] < 250)
        .count();
    assert!(partly > 20, "{partly}");
}

#[test]
fn a_lit_sphere_is_shaded_across_its_face() {
    // A sun from the camera's left: the left of the ball lit, the right dark.
    let sun = r#",{"id":"sun","light":"directional","rotate-y":60}"#;
    let [left, middle, right] = colours(&ball(sun), &[(28, 40), (40, 40), (52, 40)])[..] else {
        panic!("three points");
    };
    assert!(
        left[0] != right[0] && middle[0] > 0,
        "{left:?} {middle:?} {right:?}"
    );
}

#[test]
fn a_sphere_wholly_on_one_side_of_a_plane_is_ordered_against_it() {
    let plane = |z: i32| {
        format!(
            r##",{{"id":"wall","rect":"80x80","fill":"#00FF00","3d":true,"at":"40 40","z":{z}}}"##
        )
    };
    assert_eq!(painted(&ball(&plane(60))), ["wall", "ball"]);
    assert_eq!(painted(&ball(&plane(-60))), ["ball", "wall"]);
    assert_eq!(colours(&ball(&plane(60)), &[(40, 40)]), [[255, 0, 0]]);
    assert_eq!(colours(&ball(&plane(-60)), &[(40, 40)]), [[0, 255, 0]]);
}

#[test]
fn a_plane_through_a_sphere_is_resolved_px_by_px() {
    // A plane tilted through the ball's centre: nearer than its surface on
    // one side of the middle, farther on the other.
    let wall = r##",{"id":"wall","rect":"120x120","fill":"#00FF00","3d":true,"at":"40 40","rotate-x":60}"##;
    assert_eq!(root_groups(&ball(wall)), [vec![0, 1]]);
    let [above, middle, below] = colours(&ball(wall), &[(40, 27), (40, 40), (40, 53)])[..] else {
        panic!("three points");
    };
    assert_eq!(
        middle,
        [255, 0, 0],
        "the ball's front is nearer at its centre"
    );
    let green = [0, 255, 0];
    let red = [255, 0, 0];
    assert!(
        (above == green && below == red) || (above == red && below == green),
        "{above:?} {below:?}"
    );
}

/// Fuzz `relation precomp` 169e325a2bbd: a matted sphere through a plane
/// is resolved px by px with it, its matte cutting it where it lands. The
/// ball, kept above the middle by a hidden matte, is in front of the wall
/// through its centre there, and the wall shows below. Drawn whole behind
/// the group, as a matted member was, the ball was hidden by the wall.
#[test]
fn a_matted_sphere_through_a_plane_is_resolved_px_by_px() {
    let others = r##",{"id":"wall","rect":"80x80","fill":"#00FF00","3d":true,"at":"40 40"},
        {"id":"cut","rect":"80x40","fill":"#FFFFFF","at":"40 20","hidden":true}"##;
    let scene = ball(others).replacen(
        r#""at":"40 40"}"#,
        r#""at":"40 40","matte":"cut alpha"}"#,
        1,
    );
    assert_eq!(root_groups(&scene), [vec![0, 1]]);
    assert_eq!(
        colours(&scene, &[(40, 30), (40, 50)]),
        [[255, 0, 0], [0, 255, 0]]
    );
}

#[test]
fn two_spheres_apart_are_ordered_and_two_that_meet_are_one_group() {
    let small =
        |z: i32| format!(r##",{{"id":"pea","sphere":8,"color":"#0000FF","at":"40 40","z":{z}}}"##);
    assert_eq!(painted(&ball(&small(-60))), ["ball", "pea"]);
    assert_eq!(painted(&ball(&small(60))), ["pea", "ball"]);
    assert_eq!(root_groups(&ball(&small(-20))), [vec![0, 1]]);
    // The pea sticks out of the ball's front.
    assert_eq!(colours(&ball(&small(-20)), &[(40, 40)]), [[0, 0, 255]]);
}

/// An 80x80 scene of `bg` with a 3D square of `side` px in the middle,
/// red, extruded by `solid`'s keys, and `others` after it.
fn slab(bg: &str, side: u32, solid: &str, others: &str) -> String {
    let at = 40 - side / 2;
    format!(
        r##"{{"nakkash":1,"size":"80x80","fps":10,"dur":"1s","bg":"{bg}","layers":[
            {{"id":"slab","rect":"{side}x{side}","fill":"#FF0000","3d":true,"at":"{at} {at}"{solid}}}{others}]}}"##
    )
}

#[test]
fn an_extrusion_of_nothing_draws_the_plane_s_own_bytes() {
    let plane = slab("#000000", 30, r#","rotate-y":30"#, "");
    let rested = slab("#000000", 30, r#","rotate-y":30,"extrude":0"#, "");
    let growing = slab(
        "#000000",
        30,
        r#","rotate-y":30,"anim":{"extrude":"0 -> 20 @0.5-1s"}"#,
        "",
    );
    let drawn = |scene: &str| {
        session(scene)
            .render_with(0.0, nakkash_raster::RenderOptions::GOLDEN)
            .unwrap()
            .pixels()
            .to_vec()
    };
    assert_eq!(drawn(&plane), drawn(&rested));
    assert_eq!(drawn(&plane), drawn(&growing));
    // Once it grows, its wall shows beside the plane's outline.
    let grown = session(&growing)
        .render_with(9.0, nakkash_raster::RenderOptions::GOLDEN)
        .unwrap();
    assert_ne!(drawn(&plane), grown.pixels().to_vec());
}

#[test]
fn a_turned_solid_shows_its_wall_and_has_no_seam_inside_its_outline() {
    let scene = slab(
        "#00000000",
        30,
        r##","extrude":30,"rotate-y":35,"rotate-x":-25,"side":"#0000FF""##,
        "",
    );
    let drawn = session(&scene)
        .render_with(0.0, nakkash_raster::RenderOptions::GOLDEN)
        .unwrap();
    let width = drawn.width() as usize;
    let pixels = drawn.pixels();
    let alpha = |x: usize, y: usize| pixels[4 * (y * width + x) + 3];
    let (mut blue, mut red) = (0, 0);
    for y in 0..80 {
        // A convex outline: between its first and last whole px on a row,
        // every px is whole, the wall's and the front's seam included.
        let whole: Vec<usize> = (0..80).filter(|&x| alpha(x, y) == 255).collect();
        if let (Some(&first), Some(&last)) = (whole.first(), whole.last()) {
            for x in first..=last {
                assert_eq!(alpha(x, y), 255, "a seam at {x},{y}");
                let p = &pixels[4 * (y * width + x)..][..3];
                blue += usize::from(p[2] > 200 && p[0] < 50);
                red += usize::from(p[0] > 200 && p[2] < 50);
            }
        }
    }
    assert!(blue > 100 && red > 300, "{blue} wall px, {red} front px");
}

#[test]
fn a_solid_is_ordered_against_a_plane_and_lit_on_its_walls() {
    let wall = |z: i32| {
        format!(
            r##",{{"id":"wall","rect":"80x80","fill":"#00FF00","3d":true,"at":"0 0","z":{z}}}"##
        )
    };
    let solid = r#","extrude":20"#;
    assert_eq!(
        painted(&slab("#000000", 30, solid, &wall(60))),
        ["wall", "slab"]
    );
    assert_eq!(
        painted(&slab("#000000", 30, solid, &wall(-60))),
        ["slab", "wall"]
    );
    // A plane through the slab is resolved with it px by px.
    assert_eq!(
        root_groups(&slab("#000000", 30, solid, &wall(10))),
        [vec![1, 0]]
    );
    // A sun from the side shades its front.
    let sun = r#",{"id":"sun","light":"directional","rotate-y":-70}"#;
    let turned = r#","extrude":30,"rotate-x":-60"#;
    let lit = colours(&slab("#000000", 30, turned, sun), &[(30, 40)]);
    let unlit = colours(&slab("#000000", 30, turned, ""), &[(30, 40)]);
    assert_ne!(lit, unlit);
}

#[test]
fn camera_depth_of_field_blurs_off_focus_planes_and_keeps_focus_plane_sharp() {
    let scene = |aperture: f64| {
        format!(
            r##"{{"nakkash":1,"size":"160x80","fps":10,"dur":"1s","bg":"#000000","layers":[
                {{"id":"sharp","rect":"40x40","fill":"#FF0000","3d":true,"at":"40 40","z":0}},
                {{"id":"blurred","rect":"40x40","fill":"#00FF00","3d":true,"at":"120 40","z":600}},
                {{"id":"cam","camera":true,"zoom":400,"z":-400,"focus-distance":400,"aperture":{aperture},"blur-level":1.5}}
            ]}}"##
        )
    };
    let with_dof = session(&scene(200.0))
        .render_with(0.0, nakkash_raster::RenderOptions::GOLDEN)
        .unwrap();
    let without_dof = session(&scene(0.0))
        .render_with(0.0, nakkash_raster::RenderOptions::GOLDEN)
        .unwrap();
    let px = |pixels: &[u8], width: usize, x: usize, y: usize| {
        let i = 4 * (y * width + x);
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    };
    let w = with_dof.width() as usize;
    // The red card at z = 0 sits right at focus-distance 400 and stays sharp:
    // outside its right edge (x = 62) stays black in both renders.
    assert_eq!(px(with_dof.pixels(), w, 62, 40), [0, 0, 0]);
    assert_eq!(
        px(with_dof.pixels(), w, 40, 40),
        px(without_dof.pixels(), w, 40, 40)
    );
    // The green card at z = 600 (depth 1000 vs focus 400) spills green outside
    // its projected boundary only when depth of field is on.
    let mut spill_with = 0usize;
    let mut spill_without = 0usize;
    for y in 0..80 {
        for x in 80..160 {
            if px(without_dof.pixels(), w, x, y)[1] == 0 && px(with_dof.pixels(), w, x, y)[1] > 5 {
                spill_with += 1;
            }
            if px(without_dof.pixels(), w, x, y)[1] > 5 && px(with_dof.pixels(), w, x, y)[1] == 0 {
                spill_without += 1;
            }
        }
    }
    assert!(
        spill_with > 100 && spill_without == 0,
        "expected out-of-focus blur spill (with={spill_with}, without={spill_without})"
    );
}

#[test]
fn a_continuous_image_layer_runs_its_effects_after_its_transform() {
    let pdf = crate::test_support::pdf(20, 10, "", "", "0 0 0 rg 0 0 20 10 re f");
    let path = scratch_file("continuous-fx.pdf", &pdf);
    let scene_for = |extra: &str| {
        format!(
            r##"{{"nakkash":1,"size":"120x80","fps":10,"dur":"1s","bg":"#FFFFFF","layers":[
                {{"id":"art","image":"{}","box":[20,10],"position":[40,40],"scale":[3,2]{extra}}}]}}"##,
            named(&path)
        )
    };
    let continuous_fx = r##","continuous":true,"mask":[{"mask":"M2,1 L18,1 L18,9 L2,9 Z"}],"fx":[{"gaussian-blur":4}]"##;
    let state = session(&scene_for(continuous_fx)).frame(0.0).unwrap();
    let frame = list(&scene_for(continuous_fx), 0.0);
    let layer = only_layer(&frame);
    assert_eq!(layer.transform, Affine::IDENTITY);
    assert_eq!(layer.projection, None);
    assert!(layer.masks.is_empty());
    assert!(layer.bounds.is_none());
    assert_eq!(layer.effects.len(), 1);
    let [Node::Layer(landed)] = layer.children.as_slice() else {
        panic!("one landing layer: {:?}", layer.children);
    };
    assert_eq!(landed.transform, state.nodes[0].transform);
    assert_eq!(landed.masks.len(), 1);
    assert!(landed.effects.is_empty());

    // Non-continuous and 3D layers keep their effects in layer coordinates.
    for extra in [
        r##","mask":[{"mask":"M2,1 L18,1 L18,9 L2,9 Z"}],"fx":[{"gaussian-blur":4}]"##,
        r##","continuous":true,"3d":true,"mask":[{"mask":"M2,1 L18,1 L18,9 L2,9 Z"}],"fx":[{"gaussian-blur":4}]"##,
    ] {
        let frame = list(&scene_for(extra), 0.0);
        let layer = only_layer(&frame);
        assert_eq!(layer.effects.len(), 1, "{extra}");
        assert_eq!(layer.masks.len(), 1, "{extra}");
        assert!(
            layer.transform != Affine::IDENTITY || layer.projection.is_some(),
            "{extra}: {:?}",
            layer.transform
        );
    }

    // A continuous image layer without effects keeps its frame bounds unwrapped.
    let plain_state = session(&scene_for(r#","continuous":true"#))
        .frame(0.0)
        .unwrap();
    let plain_frame = list(&scene_for(r#","continuous":true"#), 0.0);
    let plain_layer = only_layer(&plain_frame);
    assert_eq!(plain_layer.transform, plain_state.nodes[0].transform);
    assert!(plain_layer.bounds.is_some());
    assert!(plain_layer.effects.is_empty());

    // Shadow distance stays in unscaled composition px (10 px, not 4 * 10 = 40 px).
    let sq_pdf = crate::test_support::pdf(10, 10, "", "", "0 0 0 rg 0 0 10 10 re f");
    let sq_path = scratch_file("continuous-shadow.pdf", &sq_pdf);
    let shadow_scene = |continuous: bool| {
        let cont = if continuous {
            r#","continuous":true"#
        } else {
            ""
        };
        white(&format!(
            r##"{{"id":"s","image":"{}","box":[10,10],"position":[30,40],"scale":[4,4]{cont},
              "fx":[{{"drop-shadow":10,"color":"#FF0000","opacity":1,"direction":90,"softness":0}}]}}"##,
            named(&sq_path)
        ))
    };
    let [inside, past] = colours(&shadow_scene(true), &[(55, 40), (65, 40)])
        .try_into()
        .unwrap();
    assert_eq!(inside, RED);
    assert_eq!(past, WHITE);
    let [scaled_past] = colours(&shadow_scene(false), &[(65, 40)])
        .try_into()
        .unwrap();
    assert_eq!(scaled_past, RED);

    // Mask cuts in layer coordinates before fill runs in composition space.
    let masked = white(&format!(
        r##"{{"id":"m","image":"{}","box":[20,10],"position":[40,40],"scale":[2,2],
          "continuous":true,"mask":[{{"mask":"M0,0 L10,0 L10,10 L0,10 Z"}}],
          "fx":[{{"fill":"#FF0000"}}]}}"##,
        named(&path)
    ));
    let [kept, cut] = colours(&masked, &[(30, 40), (50, 40)]).try_into().unwrap();
    assert_eq!(kept, RED);
    assert_eq!(cut, WHITE);

    // Reads::Laid inputs lay onto the composition canvas, matching a collapsed comp.
    let laid_scene = |target: &str| {
        format!(
            r##"{{"nakkash":1,"size":"200x100","fps":10,"dur":"1s",
              "comps":{{"c":{{"size":"20x10","dur":"1s","layers":[{{"id":"r","rect":"20x10","fill":"#FFFFFF"}}]}}}},
              "layers":[
                {{"id":"map","rect":"20x20","fill":"#FFFFFF","hidden":true}},
                {{{target},"position":[100,50],"scale":[2,2],"fx":[{{"displacement-map":10,"map":"map"}}]}}]}}"##
        )
    };
    let read_input = |target: &str| {
        let frame = list(&laid_scene(target), 0.0);
        let Node::Layer(read) = &**only_layer(&frame).effects[0]
            .input()
            .expect("laid map input")
        else {
            panic!("expected layer input");
        };
        read.transform
    };
    let img_target = format!(
        r#""id":"art","image":"{}","box":[20,10],"continuous":true"#,
        named(&path)
    );
    let comp_target = r#""id":"art","comp":"c","collapse":true"#;
    assert_eq!(read_input(&img_target), read_input(comp_target));
}
