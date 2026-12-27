//! Unit tests for `src/motn/layers.rs`: which layers the objects of a file
//! become, when they show, and what is said of the rest.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::layered::REMAP;
use crate::map::Options;
use crate::model::{BlendMode, Source, TextFrame, TrackMatte};
use crate::motn::test_support::{
    Key, a_box, always, behavior, full, group, keyed, laid_out, node, off, properties, rectangle,
    text, timing, under, value,
};

/// What a file whose scene holds `scene` becomes.
pub(crate) fn made(scene: &str) -> (Kept, Vec<String>) {
    let lowered = lower(&crate::motn::test_support::project(scene));
    let notes = lowered.notes.into_iter();
    (
        lowered.project,
        notes
            .map(|note| format!("{}: {}", note.at, note.what))
            .collect(),
    )
}

/// The composition called `name`.
fn composition<'p>(project: &'p Kept, name: &str) -> &'p Composition {
    let found = project.items.iter().find_map(|item| match &item.kind {
        ItemKind::Composition(composition) if item.name == name => Some(composition),
        _ => None,
    });
    found.unwrap_or_else(|| panic!("a composition {name}"))
}

/// The layers of a file whose scene holds `scene`, the first on top, and
/// the notes.
pub(crate) fn layers(scene: &str) -> (Vec<Layer>, Vec<String>) {
    let (project, notes) = made(scene);
    (composition(&project, "Project").layers.clone(), notes)
}

pub(crate) fn named<'l>(layers: &'l [Layer], name: &str) -> &'l Layer {
    let found = layers.iter().find(|layer| layer.name == name);
    found.unwrap_or_else(|| panic!("a layer {name}"))
}

/// The property called `name` of `layer`, at any depth.
pub(crate) fn property<'l>(layer: &'l Layer, name: &str) -> Option<&'l crate::model::Property> {
    layer
        .properties
        .properties()
        .find(|property| property.match_name == name)
}

/// The value of the property `name` of `layer` at `time`.
pub(crate) fn at(layer: &Layer, name: &str, time: f64) -> Value {
    let property = property(layer, name).unwrap_or_else(|| panic!("a property {name}"));
    property.value.value_at(time)
}

/// The two sides of the parameter `id`.
pub(crate) fn sides(id: u32, [x, y]: [f64; 2]) -> String {
    under("Sides", id, &(value("X", 1, x) + &value("Y", 2, y)))
}

const EVEN: [[f64; 2]; 2] = [[0.0; 2]; 2];

pub(crate) fn even(name: &str, id: u32, keys: [(i32, f64); 2]) -> String {
    let keys: Vec<Key> = keys
        .iter()
        .map(|(frame, value)| (*frame, *value, Some(1), EVEN))
        .collect();
    keyed(name, id, &keys)
}

// --- order, groups and time --------------------------------------------------

#[test]
fn the_first_object_of_a_file_is_on_top() {
    let (layers, _) = layers(&(group("A", 1, &text("one", "")) + &group("B", 2, &a_box("", ""))));
    let names: Vec<&str> = layers.iter().map(|layer| layer.name.as_str()).collect();
    assert_eq!(names, ["Title", "Box"]);
}

#[test]
fn an_object_stands_from_the_middle_with_y_up() {
    let (layers, notes) = layers(&a_box(&sides(101, [30.0, 10.0]), ""));
    assert_eq!(
        at(&layers[0], "ADBE Position", 0.0),
        Value::Vector3([130.0, 40.0, 0.0])
    );
    assert_eq!(notes, [""; 0]);
}

#[test]
fn a_group_that_moves_is_a_null_its_objects_hang_from() {
    let inner = a_box(&sides(101, [5.0, 0.0]), "");
    let moved = properties(&sides(101, [30.0, 10.0]), "") + &inner;
    let (layers, _) = layers(&group("G", 1, &moved));
    let null = named(&layers, "G");
    assert!(null.switches.null);
    assert_eq!(
        at(null, "ADBE Position", 0.0),
        Value::Vector3([130.0, 40.0, 0.0])
    );
    let hung = named(&layers, "Box");
    assert_eq!(hung.parent, Some(null.id));
    assert_eq!(
        at(hung, "ADBE Position", 0.0),
        Value::Vector3([5.0, 0.0, 0.0])
    );
}

#[test]
fn a_group_that_fades_is_a_composition_of_its_own() {
    let faded = properties("", &under("Blending", 200, &value("Opacity", 202, 0.5)));
    let (project, _) = made(&group("G", 1, &(faded + &a_box("", ""))));
    let layer = &composition(&project, "Project").layers[0];
    assert!(layer.switches.collapse);
    assert_eq!(at(layer, "ADBE Opacity", 0.0), Value::Number(0.5));
    assert_eq!(composition(&project, "G").layers[0].name, "Box");
}

#[test]
fn a_group_cut_to_its_own_size_shows_nothing_outside_it() {
    let cut = value("Fixed Resolution", 301, 1.0)
        + &value("Fixed Width", 302, 80.0)
        + &value("Fixed Height", 303, 40.0);
    let (project, _) = made(&group("G", 1, &(under("Object", 2, &cut) + &a_box("", ""))));
    let inner = composition(&project, "G");
    assert_eq!([inner.width, inner.height], [80, 40]);
    assert!(!composition(&project, "Project").layers[0].switches.collapse);
    assert_eq!(
        at(&inner.layers[0], "ADBE Position", 0.0),
        Value::Vector3([40.0, 20.0, 0.0])
    );
}

#[test]
fn a_group_that_is_never_seen_is_left_out() {
    let gone = properties("", &under("Blending", 200, &value("Opacity", 202, 0.0)));
    let (layers, notes) = layers(&group("G", 1, &(gone + &a_box("", ""))));
    assert_eq!(layers, []);
    assert_eq!(
        notes,
        ["G: a group no part of which is ever seen (left out)"]
    );
}

#[rstest]
#[case::trimmed(timing(10, 19, 0), [0.4, 0.8])]
#[case::past_the_end(timing(10, 500, 0), [0.4, 2.0])]
#[case::without_a_time_of_its_own(timing(0, -1, 0), [0.0, 2.0])]
fn the_last_frame_of_an_object_shows(#[case] timing: String, #[case] shows: [f64; 2]) {
    let shape = timing + &rectangle([40.0, 20.0]);
    let (layers, _) = layers(&node("Shape", "Box", 10, &shape));
    let [from, to] = [layers[0].in_point, layers[0].out_point];
    assert!(
        (from - shows[0]).abs() < 1e-9 && (to - shows[1]).abs() < 1e-9,
        "{from} {to}"
    );
}

#[test]
fn an_object_shows_no_longer_than_what_it_is_in() {
    let inner = format!(
        "<layer name=\"G\" id=\"1\">{}{}</layer>",
        timing(5, 24, 0),
        a_box("", "")
    );
    let (layers, _) = layers(&inner);
    assert_eq!([layers[0].in_point, layers[0].out_point], [0.2, 1.0]);
}

#[test]
fn keys_count_from_the_clock_of_their_object() {
    let turned = under("Rotation", 109, &even("Z", 3, [(0, 0.0), (10, 1.0)]));
    let shape = timing(0, 49, 5) + &properties(&turned, "") + &rectangle([40.0, 20.0]);
    let (layers, notes) = layers(&node("Shape", "Box", 10, &shape));
    let turn = |time: f64| match at(&layers[0], "ADBE Rotate Z", time) {
        Value::Number(degrees) => degrees,
        other => panic!("{other:?}"),
    };
    // Against the clock, from frame 5 to 15.
    assert_eq!(turn(0.2), 0.0);
    assert!((turn(0.4) + 0.5_f64.to_degrees()).abs() < 1e-9);
    assert!((turn(0.6) + 1.0_f64.to_degrees()).abs() < 1e-9);
    assert_eq!(notes, [""; 0]);
}

#[test]
fn a_key_with_a_code_nobody_explained_goes_straight_and_says_so() {
    let keys = [(0, 0.0, Some(15), EVEN), (10, 10.0, Some(6), EVEN)];
    let moved = under("Position", 101, &keyed("X", 1, &keys));
    let (layers, notes) = layers(&a_box(&moved, ""));
    assert_eq!(at(&layers[0], "ADBE Position_0", 0.2), Value::Number(105.0));
    assert_eq!(
        notes,
        [
            "Box: keys of `X` with the code 6, which nobody has explained (straight lines)",
            "Box: keys of `X` with the code 15, which nobody has explained (straight lines)",
        ]
    );
}

#[test]
fn an_object_switched_off_is_a_hidden_layer() {
    let shape = "<enabled>0</enabled>".to_owned() + &always() + &rectangle([40.0, 20.0]);
    let (layers, _) = layers(&node("Shape", "Box", 10, &shape));
    assert!(!layers[0].switches.enabled);
}

// --- mixing ------------------------------------------------------------------

#[test]
fn an_object_mixes_by_its_blend_mode() {
    let blended = |code: f64| {
        let shape = always()
            + &properties("", &under("Blending", 200, &value("Blend Mode", 203, code)))
            + &rectangle([40.0, 20.0]);
        layers(&node("Shape", "Box", 10, &shape))
    };
    assert_eq!(blended(4.0).0[0].blend_mode, BlendMode::Multiply);
    let (layers, notes) = blended(99.0);
    assert_eq!(layers[0].blend_mode, BlendMode::Normal);
    assert_eq!(notes, ["Box: the blend mode 99 (drawn as normal)"]);
}

#[test]
fn a_shadow_falls_where_its_angle_points() {
    let shadow = under(
        "Drop Shadow",
        208,
        &(value("Opacity", 211, 1.0) + &value("Angle", 214, 1.5 * std::f64::consts::PI)),
    );
    let shape = always() + &properties("", &shadow) + &rectangle([40.0, 20.0]);
    let (layers, _) = layers(&node("Shape", "Box", 10, &shape));
    // Straight down is half a turn from the top.
    assert_eq!(
        at(&layers[0], "ADBE Drop Shadow-0003", 0.0),
        Value::Number(180.0)
    );
    assert_eq!(
        at(&layers[0], "ADBE Drop Shadow-0004", 0.0),
        Value::Number(5.0)
    );
}

// --- shapes and masks --------------------------------------------------------

/// A shape with `inner` as what it is.
fn shape(inner: &str) -> String {
    let inner = always() + &under("Object", 2, &under("Shape", 353, inner));
    node("Shape", "Shape", 10, &inner)
}

fn points(points: &[[f64; 2]]) -> String {
    let sides = |side: usize, name: &str| -> String {
        let of = |point: &[f64; 2]| {
            format!(
                "<vertex index=\"0\"><vertex_folder>{}</vertex_folder></vertex>",
                value("Value", 2, point[side])
            )
        };
        let points: String = points.iter().map(of).collect();
        format!("<{name}>{points}</{name}>")
    };
    format!(
        "<parameter name=\"Points\" id=\"117\" flags=\"0\">{}{}</parameter>",
        sides(0, "curve_X"),
        sides(1, "curve_Y")
    )
}

#[test]
fn a_circle_states_its_radii() {
    let (layers, _) = layers(&shape(
        &(value("Shape Type", 100, 4.0) + &sides(160, [30.0, 10.0])),
    ));
    assert_eq!(
        at(&layers[0], "ADBE Vector Ellipse Size", 0.0),
        Value::Vector2([60.0, 20.0])
    );
}

#[test]
fn a_shape_without_a_size_or_points_is_left_out() {
    let (layers, notes) = layers(&shape(&value("Shape Type", 100, 5.0)));
    assert_eq!(layers, []);
    assert_eq!(
        notes,
        ["Shape: a shape whose size the file does not state (left out)"]
    );
    // One without points has nothing to name.
    let (layers, notes) = self::layers(&shape(&value("Shape Type", 100, 1.0)));
    assert_eq!(layers, []);
    assert_eq!(notes, [""; 0]);
}

#[test]
fn a_soft_shape_is_cut_by_a_soft_mask_from_its_edge_outwards() {
    let soft =
        value("Shape Type", 100, 5.0) + &sides(160, [40.0, 20.0]) + &value("Feather", 102, 10.0);
    let (layers, notes) = layers(&shape(&soft));
    let layer = &layers[0];
    assert_eq!(
        at(layer, "ADBE Mask Feather", 0.0),
        Value::Vector2([10.0; 2])
    );
    assert_eq!(at(layer, "ADBE Mask Offset", 0.0), Value::Number(5.0));
    // What fills it goes on past where the mask ends.
    assert_eq!(
        at(layer, "ADBE Vector Rect Size", 0.0),
        Value::Vector2([60.0, 40.0])
    );
    assert_eq!(notes.len(), 1);
}

#[test]
fn a_gradient_has_its_stops_in_order() {
    let stop = |id: u32, place: f64, red: f64| {
        let color = value("Red", 1, red) + &value("Green", 2, 0.0) + &value("Blue", 3, 0.0);
        under(
            "Stop",
            id,
            &(value("Location", 1, place) + &under("Color", 3, &color)),
        )
    };
    let gradient = under("RGB", 1, &(stop(2, 1.0, 1.0) + &stop(1, 0.0, 0.0)))
        + &sides(4, [0.0, 10.0])
        + &sides(5, [0.0, -10.0]);
    let fill = value("Fill Mode", 114, 1.0) + &under("Gradient", 104, &gradient);
    let (layers, notes) = layers(&shape(
        &(value("Shape Type", 100, 5.0) + &sides(160, [40.0, 20.0]) + &under("Fill", 113, &fill)),
    ));
    let Value::Gradient(stops) = at(&layers[0], "ADBE Vector Grad Colors", 0.0) else {
        panic!("a gradient");
    };
    let colors: Vec<(f64, f64)> = stops
        .colors
        .iter()
        .map(|s| (s.offset, s.color[0]))
        .collect();
    assert_eq!(colors, [(0.0, 0.0), (1.0, 1.0)]);
    assert_eq!(
        at(&layers[0], "ADBE Vector Grad Start Pt", 0.0),
        Value::Vector2([0.0, -10.0])
    );
    assert_eq!(notes, [""; 0]);
}

#[test]
fn a_line_ends_in_an_arrowhead_along_its_way() {
    let line =
        value("Width", 105, 4.0) + &value("End Cap", 134, 3.0) + &value("Start Cap", 119, 0.0);
    let inner = value("Shape Type", 100, 0.0)
        + &off("Fill", 113, "")
        + &under("Outline", 108, &line)
        + &points(&[[0.0, 0.0], [50.0, 0.0]]);
    let (layers, notes) = layers(&shape(&inner));
    let paths: Vec<Vec<[f64; 2]>> = layers[0]
        .properties
        .properties()
        .filter(|property| property.match_name == "ADBE Vector Shape")
        .map(|property| match property.value.value_at(0.0) {
            Value::Path(path) => path.vertices.iter().map(|vertex| vertex.point).collect(),
            other => panic!("{other:?}"),
        })
        .collect();
    // Three widths long and as broad, from the end of the line.
    assert_eq!(paths[0], [[50.0, -6.0], [62.0, 0.0], [50.0, 6.0]]);
    assert_eq!(paths[1], [[0.0, 0.0], [50.0, 0.0]]);
    assert_eq!(
        at(&layers[0], "ADBE Vector Stroke Line Cap", 0.0),
        Value::Number(1.0)
    );
    assert_eq!(notes.len(), 1);
}

/// The number of `kind` in a `mask` element with `inner`.
fn mask(kind: &str, inner: &str) -> String {
    let number = crate::motn::test_support::number(kind);
    format!(
        "<mask name=\"Mask\" id=\"70\" factoryID=\"{number}\">{}{inner}</mask>",
        always()
    )
}

#[test]
fn a_mask_is_where_its_own_transform_puts_it() {
    let cut = properties(&sides(101, [10.0, 5.0]), "")
        + &under(
            "Object",
            2,
            &under(
                "Shape",
                353,
                &(value("Shape Type", 100, 5.0) + &sides(160, [20.0, 10.0])),
            ),
        );
    let (layers, notes) = layers(&a_box("", &mask("Shape", &cut)));
    let Value::Path(path) = at(&layers[0], "ADBE Mask Shape", 0.0) else {
        panic!("a path");
    };
    let points: Vec<[f64; 2]> = path.vertices.iter().map(|vertex| vertex.point).collect();
    assert_eq!(
        points,
        [[20.0, -10.0], [0.0, -10.0], [0.0, 0.0], [20.0, 0.0]]
    );
    assert_eq!(notes, [""; 0]);
}

#[test]
fn the_picture_of_another_object_cuts_as_its_matte() {
    let cut = under(
        "Object",
        2,
        &under("Source", 100, &value("Mask Source", 1, 30.0)),
    );
    let (layers, notes) = layers(&(text("Hi", "") + &a_box("", &mask("Image Mask", &cut))));
    let names: Vec<&str> = layers.iter().map(|layer| layer.name.as_str()).collect();
    assert_eq!(names, ["Title", "Title", "Box"]);
    assert_eq!(layers[2].matte_layer, Some(layers[1].id));
    assert_eq!(layers[2].track_matte, TrackMatte::Alpha);
    assert!(!layers[1].switches.enabled);
    assert_eq!(notes.len(), 1, "of the text's size: {notes:?}");
}

#[test]
fn a_mask_that_cuts_by_itself_is_left_out() {
    let cut = under(
        "Object",
        2,
        &under("Source", 100, &value("Mask Source", 1, 10.0)),
    );
    let (layers, notes) = layers(&a_box("", &mask("Image Mask", &cut)));
    assert_eq!(
        layers.last().map(|layer| layer.matte_layer),
        Some(Some(layers[0].id))
    );
    assert_eq!(notes, [""; 0]);
}

// --- texts -------------------------------------------------------------------

fn document(layer: &Layer) -> crate::model::TextDocument {
    match at(layer, "ADBE Text Document", 0.0) {
        Value::Text(document) => *document,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_text_has_the_style_of_each_of_its_stretches() {
    let (layers, _) = layers(&text("a b", ""));
    let document = document(&layers[0]);
    assert_eq!(document.text, "a b");
    let style = &document.characters[0].style;
    assert_eq!((style.font.as_str(), style.size), ("OpenSans-Bold", 24.0));
    assert_eq!(
        document.paragraphs[0].style.justification,
        crate::model::Justification::Center
    );
    assert_eq!(document.frame, TextFrame::Point);
}

#[test]
fn a_stretch_counts_in_units_of_utf_16() {
    let run = |style: u64, start: usize, length: usize| crate::motn::model::Run {
        style,
        start,
        length,
    };
    let text = crate::motn::model::Text {
        words: "é😀b".to_owned(),
        runs: vec![run(2, 3, 1), run(1, 0, 3)],
        ..Default::default()
    };
    assert_eq!(
        text::runs(&text.words, &text),
        [(0..6, Some(1)), (6..7, Some(2))]
    );
}

#[test]
fn a_text_stands_in_the_middle_of_its_box() {
    let frame = value("Layout Method", 314, 1.0)
        + &value("Left Margin", 323, -50.0)
        + &value("Right Margin", 324, 50.0)
        + &value("Top Margin", 325, 30.0)
        + &value("Bottom Margin", 326, -10.0)
        + &under("Alignment", 373, &value("Vertical Alignment", 2, 1.0));
    let (layers, _) = layers(&laid_out("Hi", &frame, ""));
    let boxed = TextFrame::Box {
        left: -50.0,
        top: -30.0,
        width: 100.0,
        height: 40.0,
    };
    assert_eq!(document(&layers[0]).frame, boxed);
    let anchor = property(&layers[0], "ADBE Anchor Point").expect("an anchor");
    let expression = anchor.expression.as_ref().expect("an expression");
    // Its middle on that of the box, 10 px above its own place.
    assert_eq!(
        expression.text,
        "var r = sourceRectAtTime(time, false), v = value.slice(); \
         v[1] += r.top + r.height * 0.5 - (-10.0); v"
    );
}

#[test]
fn each_line_is_aligned_as_its_own_paragraph() {
    let inner = format!(
        "<paragraphStyle id=\"31\">{}</paragraphStyle><paragraphStyle id=\"33\">{}</paragraphStyle>{}{}",
        value("Alignment", 401, 2.0),
        value("Alignment", 401, 0.0),
        always(),
        under(
            "Object",
            2,
            "<parameter name=\"Text\" id=\"369\" flags=\"0\"><text>one\ntwo</text></parameter>"
        )
    );
    let (layers, _) = layers(&node("Text", "Title", 30, &inner));
    let document = document(&layers[0]);
    let aligned: Vec<_> = document
        .paragraphs
        .iter()
        .map(|run| (run.range.clone(), run.style.justification))
        .collect();
    use crate::model::Justification::{Left, Right};
    assert_eq!(aligned, [(0..4, Right), (4..7, Left)]);
}

#[test]
fn a_text_without_words_is_left_out() {
    let (layers, notes) = layers(&text(" ", ""));
    assert_eq!(layers, []);
    assert_eq!(notes, ["Title: a text without words (left out)"]);
}

// --- pictures ----------------------------------------------------------------

/// A picture of the clip 41, with `more` parameters of its own.
fn picture(more: &str, clip: &str) -> String {
    let media = under("Media", 324, &value("Source Media", 300, 41.0));
    let zone = node(
        "Image",
        "Picture",
        40,
        &(always() + &under("Properties", 1, &(media + more))),
    );
    format!(
        "{zone}<footage name=\"Media Layer\" id=\"42\"><clip name=\"Clip\" id=\"41\">{clip}\
         <missingWidth>120</missingWidth><missingHeight>80</missingHeight></clip></footage>"
    )
}

fn footage(project: &Kept) -> &crate::model::Footage {
    let found = project.items.iter().find_map(|item| match &item.kind {
        ItemKind::Footage(footage) => Some(footage),
        _ => None,
    });
    found.expect("footage")
}

#[test]
fn a_place_for_media_is_a_placeholder() {
    let (project, notes) = made(&picture("", "<pathURL>Drop Zone.tiff</pathURL>"));
    let footage = footage(&project);
    assert_eq!(footage.source, Source::Placeholder);
    assert_eq!([footage.width, footage.height], [120, 80]);
    assert_eq!(notes, [""; 0]);
}

#[test]
fn a_sourced_3d_layer_keeps_its_anchor_depth_in_px_after_import() {
    let anchor = under(
        "Transform",
        100,
        &under("Anchor Point", 107, &value("Z", 3, 25.0)),
    );
    let (project, _) = made(&picture(&anchor, "<pathURL>Drop Zone.tiff</pathURL>"));
    let layer = &composition(&project, "Project").layers[0];
    assert_eq!(
        at(layer, "ADBE Anchor Point", 0.0),
        Value::Vector3([0.5, 0.5, -25.0 / 80.0])
    );
    let import = crate::map::import(&project, &Options::default()).expect("it imports");
    assert_eq!(import.json["layers"][0]["anchor-z"], serde_json::json!(-25));
}

const CLIP: &str = "<pathURL>file:///shoot/a%20b.mov</pathURL><missingDuration>4</missingDuration>";

#[test]
fn a_clip_at_its_own_pace_starts_where_its_first_frame_would() {
    // Frame 6 of the clip at frame 0.
    let frames = even("Retime Value", 304, [(0, 6.0), (49, 55.0)]);
    let (project, _) = made(&picture(&frames, CLIP));
    let path = Some("/shoot/a b.mov".to_owned());
    assert_eq!(footage(&project).source, Source::File { path });
    let layer = &composition(&project, "Project").layers[0];
    assert!((layer.start_time + 0.2).abs() < 1e-9);
    assert!(property(layer, REMAP).is_none());
}

#[test]
fn a_clip_at_another_pace_shows_the_seconds_its_frames_say() {
    let frames = even("Retime Value", 304, [(0, 1.0), (49, 99.0)]);
    let (project, _) = made(&picture(&frames, CLIP));
    let layer = &composition(&project, "Project").layers[0];
    assert_eq!(at(layer, REMAP, 0.0), Value::Number(0.0));
    let Value::Number(end) = at(layer, REMAP, 1.96) else {
        panic!("a number");
    };
    assert!((end - 3.92).abs() < 1e-9);
}

#[test]
fn a_clone_shows_an_object_without_what_moves_that() {
    let blend = under("Blending", 200, &value("Opacity", 202, 0.5));
    let source =
        always() + &properties(&sides(101, [30.0, 0.0]), &blend) + &rectangle([40.0, 20.0]);
    let clone = always()
        + &properties(&sides(101, [-30.0, 0.0]), "")
        + &under("Object", 2, &under("Clone", 1, &value("Source", 300, 10.0)));
    let (project, notes) =
        made(&(node("Shape", "Box", 10, &source) + &node("Clone Layer", "Again", 11, &clone)));
    let layers = &composition(&project, "Project").layers;
    assert_eq!(
        at(&layers[1], "ADBE Position", 0.0),
        Value::Vector3([70.0, 50.0, 0.0])
    );
    let shown = &composition(&project, "Box").layers[0];
    assert_eq!(
        at(shown, "ADBE Position", 0.0),
        Value::Vector3([100.0, 50.0, 0.0])
    );
    assert!(property(shown, "ADBE Opacity").is_none());
    assert_eq!(notes, [""; 0]);
}

#[test]
fn a_clone_that_shows_itself_ends() {
    let clone = always() + &under("Object", 2, &under("Clone", 1, &value("Source", 300, 1.0)));
    let (_, notes) = made(&group("G", 1, &node("Clone Layer", "Again", 11, &clone)));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("cannot be shown again"));
}

/// A group that states the blend mode `own`, if any, and holds a stencil.
#[rstest]
#[case::by_itself("0", false)]
#[case::let_through("", true)]
fn a_stencil_cuts_what_its_group_holds(#[case] own: &str, #[case] through: bool) {
    let mode = |mode: &str| value("Blend Mode", 203, mode.parse().expect("a number"));
    let own = if own.is_empty() {
        value("Opacity", 202, 0.5)
    } else {
        mode(own)
    };
    let cuts =
        always() + &properties("", &under("Blending", 200, &mode("25"))) + &rectangle([4.0, 4.0]);
    let inner = properties("", &under("Blending", 200, &own)) + &node("Shape", "Cuts", 10, &cuts);
    let (project, _) = made(&group("G", 1, &inner));
    let layers = &composition(&project, "Project").layers;
    assert_eq!(named(layers, "G").switches.collapse, through);
}

// --- the rest ----------------------------------------------------------------

#[test]
fn what_has_no_counterpart_is_named() {
    let filter = format!(
        "<filter name=\"Filter\" id=\"60\" factoryID=\"8\" pluginName=\"Bloom\" pluginUUID=\"x\">{}</filter>",
        always()
    );
    let more = behavior("Spring", 61, "") + &filter;
    let odd = under("Crop", 216, &value("Softness", 9, 3.0));
    let shape = always() + &properties("", &odd) + &rectangle([40.0, 20.0]) + &more;
    let scene = node("Shape", "Box", 10, &shape)
        + &node("Replicator", "Many", 12, &always())
        + &node("Novelty", "New", 13, &always());
    let (_, notes) = layers(&scene);
    assert_eq!(
        notes,
        [
            "Box: the filter `Bloom` (left out)",
            "Many: `Replicator` (left out)",
            "New: `Novelty` (left out)",
            "Box: the behaviour `Spring` (left out)",
            "Box: `Crop/Softness`",
        ]
    );
}

#[test]
fn a_file_imports_as_a_scene() {
    let made = crate::format::open(full().as_bytes()).expect("reads");
    let import = made.layered().import(&Options::default()).expect("imports");
    let scene = serde_json::to_string_pretty(&import.json).expect("writes");
    insta::assert_snapshot!(format!("{}{scene}", import.mapping));
}
