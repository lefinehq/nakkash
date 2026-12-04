//! Ink traced as strokes ([D126]) on synthetic pictures drawn by nakkash:
//! a tapered line comes back as one stroke with its taper, junctions keep
//! the lines that run on through them whole, a ring closes, a blob too
//! wide to be a line is an outline, and the thinnest lines of a tiny
//! picture are drawn closer than outlines draw them.
//!
//! [D126]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d126-ink-is-traced-as-strokes-along-its-centrelines-their-width-a-taper

use std::path::PathBuf;

use nakkash_engine::{Image, Session};
use nakkash_trace::{InkForm, Options, Role, Stroke, Trace, report, trace};
use serde_json::{Value, json};

fn here() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixture.json")
}

fn render(scene: &Value) -> Image {
    Session::open_text(here(), scene.to_string())
        .expect("the scene reads")
        .render(0.0)
        .expect("it draws")
}

/// Lines of near-black ink on white, `width` by `height`: each a path and
/// the stroke's style.
fn lines(width: u32, height: u32, items: &[(&str, Value)]) -> Image {
    let layers: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(i, (path, style))| {
            let mut style = style.clone();
            style["stroke"] = json!("#101010");
            json!({ "id": format!("l{i}"), "at": "0 0", "shapes": [{ "path": path }, style] })
        })
        .collect();
    render(&json!({
        "nakkash": 1, "size": format!("{width}x{height}"), "fps": 24, "dur": "1f",
        "bg": "#FFFFFF", "layers": layers,
    }))
}

/// The ink layer's strokes, and how many outlines it has.
fn ink(traced: &Trace) -> (Vec<Stroke>, usize) {
    traced
        .layers
        .iter()
        .find(|l| l.role == Role::Ink)
        .map_or((Vec::new(), 0), |l| (l.strokes.clone(), l.outlines.len()))
}

/// The report of a trace, its scenes drawn by nakkash.
fn measured(source: &Image, traced: &Trace) -> report::Report {
    let drawn = render(&traced.scene());
    let ink = render(&traced.ink_scene());
    report::measure(source, traced, &drawn, Some(&ink)).expect("same sizes")
}

/// The ink IoU of `source` traced with its ink drawn `form`.
fn iou(source: &Image, form: InkForm) -> f64 {
    let options = Options {
        ink_form: form,
        ..Options::default()
    };
    let traced = trace(source, &options).expect("it traces");
    measured(source, &traced).ink_iou.expect("there is ink")
}

fn round() -> Value {
    json!({ "width": 4, "cap": "round", "join": "round" })
}

#[test]
fn a_tapered_line_comes_back_as_one_stroke_with_its_taper() {
    let source = lines(
        200,
        80,
        &[(
            "M20,40 L180,40",
            json!({ "width": 8, "cap": "round", "taper-start-length": 0.4, "taper-start-width": 0.1,
                    "taper-end-length": 0.3, "taper-end-width": 0.4 }),
        )],
    );
    let traced = trace(&source, &Options::default()).expect("it traces");
    let (strokes, _) = ink(&traced);
    assert_eq!(strokes.len(), 1, "{strokes:?}");
    let s = &strokes[0];
    assert!((s.width - 8.0).abs() < 0.5, "{s:?}");
    // Drawn: 64 px from 0.1 of the width, 48 px from 0.4.
    let (start, end) = (s.taper.start, s.taper.end);
    assert!(
        start.width < 0.25 && (start.length - 64.0).abs() < 8.0,
        "{s:?}"
    );
    assert!(
        (end.width - 0.4).abs() < 0.1 && (end.length - 48.0).abs() < 8.0,
        "{s:?}"
    );
    let report = measured(&source, &traced);
    assert!(report.ink_iou.expect("ink") > 0.95, "{report:?}");
}

#[test]
fn a_curved_tapered_line_comes_back_as_one_stroke() {
    let source = lines(
        200,
        120,
        &[(
            "M20,100 C60,10 140,10 180,100",
            json!({ "width": 6, "cap": "round", "taper-end-length": 0.5, "taper-end-width": 0.2 }),
        )],
    );
    let traced = trace(&source, &Options::default()).expect("it traces");
    let (strokes, outlines) = ink(&traced);
    assert_eq!((strokes.len(), outlines), (1, 0), "{strokes:?}");
    assert!(
        strokes[0].path.contains('C'),
        "a curve: {}",
        strokes[0].path
    );
    assert!(strokes[0].taper.changes(), "{:?}", strokes[0]);
    let report = measured(&source, &traced);
    assert!(report.ink_iou.expect("ink") > 0.92, "{report:?}");
}

#[test]
fn a_t_junction_keeps_its_bar_whole() {
    let source = lines(
        120,
        120,
        &[("M15,30 L105,30", round()), ("M60,30 L60,105", round())],
    );
    let traced = trace(&source, &Options::default()).expect("it traces");
    let (strokes, outlines) = ink(&traced);
    assert_eq!((strokes.len(), outlines), (2, 0), "{strokes:?}");
    // The bar runs across the junction as one stroke, straight through it.
    assert!(
        strokes
            .iter()
            .any(|s| s.path.starts_with("M15.") && s.path.contains("104.")),
        "{strokes:?}"
    );
    let report = measured(&source, &traced);
    assert_eq!(report.junctions.len(), 1);
    assert_eq!(report.ink.expect("ink").artefacts, 0, "{report:?}");
    assert!(report.ink_iou.expect("ink") > 0.97, "{report:?}");
}

#[test]
fn an_x_junction_is_two_strokes() {
    let source = lines(
        120,
        120,
        &[("M15,15 L105,105", round()), ("M105,15 L15,105", round())],
    );
    let traced = trace(&source, &Options::default()).expect("it traces");
    let (strokes, outlines) = ink(&traced);
    assert_eq!((strokes.len(), outlines), (2, 0), "{strokes:?}");
    let report = measured(&source, &traced);
    assert_eq!(report.ink.expect("ink").artefacts, 0, "{report:?}");
    assert!(report.ink_iou.expect("ink") > 0.97, "{report:?}");
}

#[test]
fn a_y_junction_runs_its_stem_on_into_one_arm() {
    // Two arms 35° either side of straight up, and a stem straight down.
    let source = lines(
        120,
        120,
        &[
            ("M60,64 L60,110", round()),
            ("M60,64 L34.2,27.1", round()),
            ("M60,64 L85.8,27.1", round()),
        ],
    );
    let traced = trace(&source, &Options::default()).expect("it traces");
    let (strokes, outlines) = ink(&traced);
    assert_eq!((strokes.len(), outlines), (2, 0), "{strokes:?}");
    let report = measured(&source, &traced);
    assert_eq!(report.junctions.len(), 1);
    assert_eq!(report.ink.expect("ink").artefacts, 0, "{report:?}");
    assert!(report.ink_iou.expect("ink") > 0.95, "{report:?}");
}

#[test]
fn a_ring_is_one_closed_stroke() {
    let source = lines(
        120,
        120,
        &[(
            "M100,60 C100,82 82,100 60,100 C38,100 20,82 20,60 C20,38 38,20 60,20 C82,20 100,38 100,60 Z",
            json!({ "width": 4 }),
        )],
    );
    let traced = trace(&source, &Options::default()).expect("it traces");
    let (strokes, outlines) = ink(&traced);
    assert_eq!((strokes.len(), outlines), (1, 0), "{strokes:?}");
    assert!(strokes[0].path.ends_with(" Z"), "{}", strokes[0].path);
    assert!((strokes[0].width - 4.0).abs() < 0.3, "{:?}", strokes[0]);
    assert!(
        !strokes[0].taper.changes(),
        "an even ring: {:?}",
        strokes[0]
    );
}

#[test]
fn a_blob_too_wide_to_be_a_line_is_an_outline() {
    // Two 3 px lines, and a triangle of the ink a little wider than the
    // widest line allowed (9 px): ink, but no line.
    let line = json!({ "width": 3, "cap": "round" });
    let mut layers: Vec<Value> = [("M20,20 L140,20", &line), ("M20,100 L140,100", &line)]
        .iter()
        .enumerate()
        .map(|(i, (path, style))| {
            let mut style = (*style).clone();
            style["stroke"] = json!("#101010");
            json!({ "id": format!("l{i}"), "at": "0 0", "shapes": [{ "path": path }, style] })
        })
        .collect();
    layers.push(json!({ "id": "t", "at": "0 0", "shapes": [{ "path": "M62,48 L82,48 L72,64 Z" }, { "fill": "#101010" }] }));
    let source = render(&json!({
        "nakkash": 1, "size": "160x120", "fps": 24, "dur": "1f", "bg": "#FFFFFF", "layers": layers,
    }));
    let options = Options {
        ink_width: Some(9.0),
        ..Options::default()
    };
    let traced = trace(&source, &options).expect("it traces");
    let (strokes, outlines) = ink(&traced);
    assert_eq!((strokes.len(), outlines), (2, 1), "{strokes:?}");
    let report = measured(&source, &traced);
    assert!(report.ink_iou.expect("ink") > 0.95, "{report:?}");
}

#[test]
fn a_tiny_picture_s_hairlines_are_drawn_closer_as_strokes() {
    let thin = |w: f64| json!({ "width": w, "cap": "round" });
    let source = lines(
        48,
        40,
        &[
            ("M4,10 L44,12", thin(1.2)),
            ("M6,30 C16,18 30,40 42,26", thin(1.6)),
            ("M24,4 L24,36", thin(1.0)),
        ],
    );
    let (strokes, fills) = (iou(&source, InkForm::Strokes), iou(&source, InkForm::Fills));
    assert!(strokes > fills + 0.03, "strokes {strokes}, fills {fills}");
    let traced = trace(&source, &Options::default()).expect("it traces");
    assert_eq!(ink(&traced).0.len(), 3, "{:?}", ink(&traced));
}

#[test]
fn strokes_are_written_with_their_taper_rows() {
    let source = lines(
        200,
        80,
        &[(
            "M20,40 L180,40",
            json!({ "width": 8, "cap": "round", "taper-end-length": 0.5, "taper-end-width": 0.0 }),
        )],
    );
    let traced = trace(&source, &Options::default()).expect("it traces");
    let scene = traced.scene();
    let ink = scene["layers"]
        .as_array()
        .expect("layers")
        .iter()
        .find(|l| l["id"] == "ink")
        .expect("an ink layer");
    let style = &ink["shapes"][0]["group"][1];
    assert_eq!(style["cap"], "round", "{style}");
    assert_eq!(style["taper-units"], "px", "{style}");
    assert!(
        style["taper-end-length"].as_f64().expect("a length") > 50.0,
        "{style}"
    );
    // The same picture traced twice is the same scene.
    let again = trace(&source, &Options::default()).expect("it traces");
    assert_eq!(again.scene(), scene);
}
