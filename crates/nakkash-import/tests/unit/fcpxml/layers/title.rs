//! Unit tests for `src/fcpxml/layers/title.rs`: the texts of a title in a
//! frame of 200 by 100 px.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::super::tests::{composition, made, stream, whats};
use super::*;
use crate::fcpxml::test_support::File;
use crate::format::Note;

/// The layers of a title with `inside`, called `Hello`, and the notes.
fn titled(inside: &str) -> (Vec<Layer>, Vec<Note>) {
    let (project, notes) = made(&File::of(format!(
        "<gap offset=\"0s\" duration=\"1s\"/>\
         <title name=\"Hello\" ref=\"title\" offset=\"1s\" start=\"3600s\" duration=\"2s\">{inside}</title>"
    )));
    assert_eq!(composition(&project, "Main").layers[0].in_point, 1.0);
    let title = composition(&project, "Hello");
    assert_eq!((title.width, title.height, title.duration), (200, 100, 2.0));
    (title.layers.clone(), notes)
}

fn document(layer: &Layer) -> &TextDocument {
    match stream(layer, &[groups::TEXT, "ADBE Text Document"]) {
        Some(Stream::Static(Value::Text(document))) => document,
        other => panic!("no text: {other:?}"),
    }
}

fn position(layer: &Layer) -> Value {
    match stream(layer, &[groups::TRANSFORM, "ADBE Position"]) {
        Some(Stream::Static(value)) => value.clone(),
        other => panic!("{other:?}"),
    }
}

/// The style of a title of one text whose style states `attributes`.
fn styled(attributes: &str) -> CharacterStyle {
    let (layers, _) = titled(&format!(
        "<text><text-style ref=\"one\">Hi</text-style></text>\
         <text-style-def id=\"one\"><text-style {attributes}/></text-style-def>"
    ));
    document(&layers[0]).characters[0].style.clone()
}

#[test]
fn a_title_is_its_words_in_their_styles() {
    let (layers, notes) = titled(
        "<param name=\"Position\" key=\"9999/999166631/999166633/1/100/101\" value=\"10 -30\"/>\
         <text><text-style ref=\"one\">Two </text-style><text-style ref=\"one\" fontSize=\"12\">words\n</text-style>\
         <text-style ref=\"two\">below</text-style></text>\
         <text-style-def id=\"one\"><text-style font=\"DM Sans\" fontFace=\"Regular\" fontSize=\"20\" \
         fontColor=\"1 0 0 1\" alignment=\"center\"/></text-style-def>\
         <text-style-def id=\"two\"><text-style font=\"Futura\" fontFace=\"Medium\" fontSize=\"10\" alignment=\"right\"/>\
         </text-style-def>",
    );
    let text = document(&layers[0]);
    assert_eq!(text.text, "Two words\nbelow");
    let runs: Vec<_> = text
        .characters
        .iter()
        .map(|run| (run.range.clone(), run.style.font.as_str(), run.style.size))
        .collect();
    assert_eq!(
        runs,
        [
            (0..4, "DMSans", 20.0),
            (4..10, "DMSans", 12.0),
            (10..15, "Futura-Medium", 10.0)
        ]
    );
    let lines: Vec<_> = text
        .paragraphs
        .iter()
        .map(|run| (run.range.clone(), run.style.justification))
        .collect();
    assert_eq!(
        lines,
        [
            (0..10, Justification::Center),
            (10..15, Justification::Right)
        ]
    );
    // In px from the middle, y up.
    assert_eq!(position(&layers[0]), Value::Vector3([110.0, 80.0, 0.0]));
    assert_eq!(
        whats(&notes),
        [
            "the title template `Basic Title`, which is not in the file (its words alone, where the \
             file places them)"
        ]
    );
}

#[rstest]
#[case::nothing("", "Helvetica")]
#[case::family("font=\"Avenir Next Condensed\"", "AvenirNextCondensed")]
#[case::regular("font=\"Helvetica Neue\" fontFace=\"Regular\"", "HelveticaNeue")]
#[case::face(
    "font=\"Avenir Next\" fontFace=\"Heavy Italic\" bold=\"1\" italic=\"1\"",
    "AvenirNext-HeavyItalic"
)]
#[case::bold("font=\"Helvetica\" fontFace=\"Regular\" bold=\"1\"", "Helvetica-Bold")]
#[case::both("font=\"Arial\" bold=\"1\" italic=\"1\"", "Arial-BoldItalic")]
fn a_font_is_its_family_and_face(#[case] attributes: &str, #[case] font: &str) {
    assert_eq!(styled(attributes).font, font);
}

#[test]
fn spacing_and_outlines_are_in_px() {
    let style = styled(
        "fontSize=\"20\" kerning=\"2\" lineSpacing=\"-4\" baseline=\"3\" strokeColor=\"0 0 0 1\" strokeWidth=\"-5\"",
    );
    assert_eq!(
        (
            style.tracking,
            style.auto_leading,
            style.leading,
            style.baseline_shift
        ),
        (100.0, false, 20.0, 3.0)
    );
    assert_eq!(
        (style.stroke.map(|stroke| stroke.a), style.stroke_width),
        (Some(1.0), 5.0)
    );
    assert_eq!(style.fill, Some(WHITE));
    // An outline without a width is none.
    assert_eq!(styled("strokeColor=\"0 0 0 1\"").stroke, None);
}

#[test]
fn a_paragraph_flows_between_its_margins() {
    let margin = |key: u32, value: i32| {
        format!("<param name=\"x\" key=\"9999/10003/10055/2/{key}\" value=\"{value}\"/>")
    };
    let margins =
        [(323, -80), (324, 80), (325, 30), (326, -20)].map(|(key, value)| margin(key, value));
    let layout = |layout: &str| {
        let (layers, _) = titled(&format!(
            "<param name=\"Layout Method\" key=\"9999/10003/10055/2/314\" value=\"{layout}\"/>{}<text>Hi</text>",
            margins.concat()
        ));
        document(&layers[0]).frame
    };
    assert_eq!(
        layout("1 (Paragraph)"),
        TextFrame::Box {
            left: -80.0,
            top: -30.0,
            width: 160.0,
            height: 50.0
        }
    );
    assert_eq!(layout("0 (Type)"), TextFrame::Point);
}

#[test]
fn texts_the_file_has_no_place_for_are_lines() {
    let (layers, _) = titled(
        "<param name=\"Position\" key=\"9999/1/1/100/101\" value=\"0 20\"/>\
         <text><text-style>One\nmore</text-style></text><text><text-style>Two</text-style></text>\
         <text><text-style></text-style></text>",
    );
    let names: Vec<_> = layers.iter().map(|layer| layer.name.as_str()).collect();
    assert_eq!(names, ["Hello", "Hello 2"]);
    assert_eq!(position(&layers[0]), Value::Vector3([100.0, 30.0, 0.0]));
    // Two lines of a size of 100 / 18 px further down.
    let Value::Vector3([x, y, _]) = position(&layers[1]) else {
        panic!("a point");
    };
    assert!(
        (x - 100.0).abs() < 1e-9 && (y - (30.0 + 2.4 * 100.0 / 18.0)).abs() < 1e-9,
        "{y}"
    );
}

#[test]
fn a_shadow_falls_where_it_did() {
    let (layers, _) = titled(
        "<text><text-style shadowColor=\"0 0 0 0.75\" shadowOffset=\"5 315\" shadowBlurRadius=\"3\">Hi</text-style></text>",
    );
    let of = |i: u32| {
        let name = format!("ADBE Drop Shadow-{i:04}");
        let path = [groups::EFFECTS, "ADBE Drop Shadow", name.as_str()];
        match stream(&layers[0], &path) {
            Some(Stream::Static(Value::Number(value))) => *value,
            other => panic!("{other:?}"),
        }
    };
    // Down and to the right: 135 degrees with the clock from the top.
    assert_eq!(
        [of(2), of(3).rem_euclid(360.0), of(4), of(5)],
        [191.25, 135.0, 5.0, 3.0]
    );
}

#[test]
fn a_title_without_texts_takes_the_words_of_its_values() {
    let (layers, _) = titled("<param name=\"Text\" key=\"9999/1/2/354\" value=\"From a value\"/>");
    assert_eq!(document(&layers[0]).text, "From a value");
}

#[test]
fn a_title_without_words_is_named_and_left_out() {
    let (project, notes) = made(&File::of(
        "<title ref=\"title\" offset=\"0s\" duration=\"1s\"/>",
    ));
    assert!(composition(&project, "Main").layers.is_empty());
    assert_eq!(
        whats(&notes),
        ["the title template `Basic Title`, which is not in the file (drawn as nothing)"]
    );
}

#[test]
fn what_a_title_loses_is_said_once() {
    let (_, notes) = titled(
        "<param name=\"Auto-Shrink\" key=\"9/2/370\" value=\"3 (To All Margins)\"/>\
         <text><text-style underline=\"1\">a</text-style><text-style underline=\"1\">b</text-style></text>",
    );
    assert_eq!(
        whats(&notes)[1..],
        [
            "a text that shrinks into its margins (set at its stated size)",
            "the text setting `underline` (left out)"
        ]
    );
}
