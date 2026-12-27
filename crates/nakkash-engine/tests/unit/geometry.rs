//! Unit tests for `src/geometry.rs`: a scene's text held against layouts
//! written from itself, moved, and broken elsewhere.

use nakkash_import::{ComposedLine, ComposedSegment};
use pretty_assertions::assert_eq;

use super::*;

/// A scene with a two-paragraph centred title at the top level and a label
/// inside a composition.
const SCENE: &str = r##"{"nakkash":1,"size":"400x200","fps":10,"dur":"1s",
"comps":{"card":{"size":"200x100","dur":"1s","layers":[{"id":"label","text":"Label","font":"InterVariable 20"}]}},
"layers":[{"id":"title","text":"Keep\nit simple","font":"InterVariable 40","style":{"align":"center"},"at":"200 80"},
{"id":"card","comp":"card"},{"id":"box","rect":"10x10","fill":"#FFFFFF"}]}"##;

/// A session on `SCENE`.
fn session() -> Session {
    SCENE.parse().expect("a valid scene")
}

/// The lines the scene lays `layer` out in, written as a project stores
/// them: a line at its baseline, one segment from its start, the paragraph
/// end counted.
fn stored(session: &Session, comp: Option<&str>, layer: &str) -> StoredText {
    let text = StoredText {
        layer: nakkash_format::Address::written(comp, layer.parse().unwrap()),
        lines: Vec::new(),
    };
    let layout = layout_of(session.graph().unwrap(), &text).unwrap();
    let lines = layout
        .lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let ends = layout
                .lines
                .get(i + 1)
                .is_none_or(|next| next.paragraph != line.paragraph);
            ComposedLine {
                origin: [0.0, line.baseline],
                baseline: line.baseline,
                segments: vec![ComposedSegment {
                    characters: line.characters + usize::from(ends),
                    origin: [line.x, 0.0],
                    advances: line.advances.clone(),
                    width: line.advances.last().copied().unwrap_or(0.0),
                    glyphs: Vec::new(),
                    spaces: Vec::new(),
                }],
            }
        })
        .collect();
    StoredText { lines, ..text }
}

#[test]
fn a_layout_matches_its_own_lines() {
    let session = session();
    let texts = [
        stored(&session, None, "title"),
        stored(&session, Some("card"), "label"),
    ];
    let geometry = session.text_geometry(&texts).unwrap();
    assert_eq!(geometry.texts.len(), 2);
    assert_eq!(geometry.texts[0].lines.len(), 2);
    assert!(
        geometry.texts.iter().all(|t| t.off() == 0.0),
        "{geometry:#?}"
    );
    assert_eq!(geometry.failing().count(), 0);
    let first = geometry.texts[0].lines[0].stored.as_ref().unwrap();
    assert_eq!(first.characters, 5, "`Keep` and its paragraph end");
    assert!(
        first.start < 0.0,
        "a centred line starts left of the origin"
    );
}

/// A project stores a line's width with its trailing white space:
/// `Ultra-slim & screwless ` in m618 is stored 438.52 px
/// wide, its space's 10.4 px included.
#[test]
fn a_stored_width_holds_the_lines_trailing_white_space() {
    let session: Session = r##"{"nakkash":1,"size":"400x200","fps":10,"dur":"1s",
"layers":[{"id":"title","text":"Space ","font":"InterVariable 40","style":{"align":"center"}}]}"##
        .parse()
        .unwrap();
    let text = stored(&session, None, "title");
    let layout = layout_of(session.graph().unwrap(), &text).unwrap();
    let line = &layout.lines[0];
    let full = *line.advances.last().unwrap();
    assert!(full > line.width + 5.0, "{full} against {}", line.width);
    // A centred point line sits on all it advances, its space included.
    assert!((line.x + full / 2.0).abs() < 1e-9, "{}", line.x);
    let geometry = session.text_geometry(std::slice::from_ref(&text)).unwrap();
    assert_eq!(geometry.failing().count(), 0, "{geometry:#?}");
    let mut narrow = text;
    narrow.lines[0].segments[0].width = line.width;
    let geometry = session.text_geometry(&[narrow]).unwrap();
    assert!((geometry.texts[0].off() - (full - line.width)).abs() < 1e-9);
}

#[test]
fn a_wider_stored_line_fails_by_its_gap() {
    let session = session();
    let mut text = stored(&session, None, "title");
    let segment = &mut text.lines[1].segments[0];
    segment.origin[0] -= 3.0;
    segment.width += 6.0;
    segment.advances.clear();
    let geometry = session.text_geometry(&[text]).unwrap();
    let check = &geometry.texts[0];
    assert!((check.off() - 3.0).abs() < 1e-9, "{check:#?}");
    assert_eq!(check.worst_line(), Some(1));
    assert!((check.lines[1].width_gap().unwrap() + 6.0).abs() < 1e-9);
    assert_eq!(geometry.failing().count(), 1);
}

#[test]
fn lines_broken_elsewhere_or_missing_fail_outright() {
    let session = session();
    let mut moved = stored(&session, None, "title");
    moved.lines[0].segments[0].characters += 1;
    moved.lines[1].segments[0].characters -= 1;
    let mut fewer = stored(&session, None, "title");
    fewer.lines.pop();
    let geometry = session.text_geometry(&[moved, fewer]).unwrap();
    assert_eq!(geometry.texts[0].lines[0].off(), f64::INFINITY);
    let missing = &geometry.texts[1].lines[1];
    assert!(missing.stored.is_none() && missing.ours.is_some());
    assert_eq!(missing.width_gap(), None);
    assert_eq!(geometry.failing().count(), 2);
}

#[test]
fn refuses_layers_the_scene_has_not_or_that_hold_no_text() {
    let session = session();
    let text = |comp: Option<&str>, layer: &str| StoredText {
        layer: nakkash_format::Address::written(comp, layer.parse().unwrap()),
        lines: Vec::new(),
    };
    for (comp, layer, says) in [
        (None, "nothing", "no layer `nothing`"),
        (
            Some("deck"),
            "label",
            "no layer `scene.comps.deck.layers[label]`",
        ),
        (None, "box", "holds no text"),
    ] {
        let error = session.text_geometry(&[text(comp, layer)]).unwrap_err();
        assert!(error.message.contains(says), "{}", error.message);
    }
}

#[test]
fn the_written_size_of_a_fitted_text_leaves_its_fit_out() {
    let session: Session = r#"{"nakkash":1,"size":"400x200","fps":10,"dur":"1s","layers":[{"id":"t","text":"Extraordinarily","font":"InterVariable 40","fit":"shrink 100x20"},{"id":"box","rect":"10x10"}]}"#
        .parse()
        .expect("a valid scene");
    let scene = session.scene();
    let mut typesetter = Typesetter::new(nakkash_text::FontSet::builtin());
    let at = |id: &str| nakkash_format::Address::written(None, id.parse().unwrap());
    let size = written_text_size(scene, &at("t"), &mut typesetter).unwrap();
    assert!(size.width > 100.0 && size.height > 20.0, "{size:?}");
    let fitted = layout_of(
        session.graph().unwrap(),
        &StoredText {
            layer: at("t"),
            lines: Vec::new(),
        },
    )
    .unwrap();
    assert!(fitted.scale < 1.0 && fitted.size().width <= 100.0);
    assert!(written_text_size(scene, &at("box"), &mut typesetter).is_err());
    assert!(written_text_size(scene, &at("ghost"), &mut typesetter).is_err());
}

#[test]
fn an_empty_text_matches_a_single_empty_stored_line() {
    let session: Session = r#"{"nakkash":1,"size":"200x200","fps":10,"dur":"1s",
"layers":[{"id":"empty","text":"","font":"InterVariable 40"}]}"#
        .parse()
        .unwrap();
    let stored_line = |characters: usize, width: f64| nakkash_import::ComposedLine {
        origin: [0.0, 0.0],
        baseline: 0.0,
        segments: vec![nakkash_import::ComposedSegment {
            origin: [0.0, 0.0],
            width,
            characters,
            glyphs: vec![3],
            spaces: vec![],
            advances: Vec::new(),
        }],
    };
    let text = |lines: Vec<nakkash_import::ComposedLine>| StoredText {
        layer: nakkash_format::Address::written(None, "empty".parse().unwrap()),
        lines,
    };
    let match_one = session
        .text_geometry(&[text(vec![stored_line(1, 0.0)])])
        .unwrap();
    assert!(match_one.texts[0].lines.is_empty());
    assert_eq!(match_one.failing().count(), 0);

    let wider = session
        .text_geometry(&[text(vec![stored_line(1, 5.0)])])
        .unwrap();
    assert_eq!(wider.failing().count(), 1);
    let extra_chars = session
        .text_geometry(&[text(vec![stored_line(2, 0.0)])])
        .unwrap();
    assert_eq!(extra_chars.failing().count(), 1);
    let two_lines = session
        .text_geometry(&[text(vec![stored_line(1, 0.0), stored_line(1, 0.0)])])
        .unwrap();
    assert_eq!(two_lines.failing().count(), 1);
}
