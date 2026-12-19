//! Unit tests for `src/along.rs`: text set along one of its layer's masks
//! ([D227]).
//!
//! [D227]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D227-text-may-be-set-along-one-of-its-layer-masks.md

use super::*;
use crate::{ContentState, FrameState, compile, evaluate};
use nakkash_format::parse_document;
use nakkash_text::{FontSet, Typesetter};
use rstest::rstest;

fn svg(d: &str) -> BezPath {
    BezPath::from_svg(d).unwrap()
}

fn near(a: Point, b: (f64, f64)) {
    assert!(
        (a - Point::new(b.0, b.1)).hypot() < 1e-6,
        "{a:?} is not {b:?}"
    );
}

#[rstest]
#[case::on_it(50.0, (50.0, 0.0), (1.0, 0.0))]
#[case::round_the_corner(150.0, (100.0, 50.0), (0.0, 1.0))]
#[case::before_the_start(-30.0, (-30.0, 0.0), (1.0, 0.0))]
#[case::past_the_end(230.0, (100.0, 130.0), (0.0, 1.0))]
fn an_open_outline_goes_on_straight_past_its_ends(
    #[case] s: f64,
    #[case] point: (f64, f64),
    #[case] way: (f64, f64),
) {
    let along = Along::new(&svg("M0,0 L100,0 L100,100"), false).unwrap();
    assert_eq!(along.length(), 200.0);
    let (p, w) = along.at(s);
    near(p, point);
    near(w.to_point(), way);
}

#[test]
fn a_closed_outline_wraps() {
    let along = Along::new(&svg("M0,0 L100,0 L100,100 L0,100 Z"), false).unwrap();
    near(along.at(450.0).0, (50.0, 0.0));
    near(along.at(-50.0).0, (0.0, 50.0));
}

#[test]
fn reversed_it_runs_from_its_end() {
    let along = Along::new(&svg("M0,0 L100,0"), true).unwrap();
    let (p, w) = along.at(25.0);
    near(p, (75.0, 0.0));
    near(w.to_point(), (-1.0, 0.0));
}

#[test]
fn an_outline_of_no_length_sets_nothing_along_it() {
    assert!(Along::new(&svg("M10,10 L10,10"), false).is_none());
    assert!(Along::new(&BezPath::new(), false).is_none());
}

#[rstest]
#[case::left(Align::Left, 0.0, 10.0)]
#[case::centred(Align::Center, 0.0, 145.0)]
#[case::right(Align::Right, 0.0, 280.0)]
#[case::box_centred(Align::Center, 50.0, 145.0)]
fn a_line_aligns_between_the_margins(
    #[case] align: Align,
    #[case] box_left: f64,
    #[case] start: f64,
) {
    let along = Along::new(&svg("M0,0 L300,0"), false).unwrap();
    let path = TextPath {
        margins: [10.0, 20.0],
        ..TextPath::default()
    };
    let frame = (box_left > 0.0).then_some((box_left, box_left + 100.0));
    let line = line_on_path(&along, &path, align, (0.0, 60.0), 4, frame);
    assert_eq!(line.start, start);
    assert_eq!(line.spread, 0.0);
    let origin = match (align, frame) {
        (Align::Center, Some((l, r))) => (l + r) / 2.0,
        (_, Some((l, _))) => l,
        (_, None) => 0.0,
    };
    assert_eq!(line.origin, origin);
}

#[test]
fn a_forced_line_spreads_its_glyphs_between_the_margins() {
    let along = Along::new(&svg("M0,0 L300,0"), false).unwrap();
    let path = TextPath {
        margins: [10.0, 20.0],
        force_align: true,
        ..TextPath::default()
    };
    // 4 glyphs over 60 px in 270 px of room: 70 px more after each of 3.
    let line = line_on_path(&along, &path, Align::Center, (-30.0, 30.0), 4, None);
    assert_eq!((line.origin, line.start, line.spread), (-30.0, 10.0, 70.0));
}

/// The frame `at` of a 10 fps scene with one text layer `t` of `keys`.
fn frame(keys: &str, at: f64) -> FrameState {
    let json = format!(r#"{{"nakkash":1,"dur":"2s","fps":10,"layers":[{{"id":"t",{keys}}}]}}"#);
    let doc = parse_document(&json).unwrap();
    let graph = compile(doc.scene(), &mut Typesetter::new(FontSet::builtin())).unwrap();
    evaluate(&graph, at)
}

/// Where each glyph's middle on its baseline goes, and the way its
/// baseline runs there.
fn middles(keys: &str) -> Vec<(Point, Vec2)> {
    let state = frame(keys, 0.0);
    let ContentState::Text { text, glyphs } = &state.nodes[0].content else {
        panic!("not text");
    };
    let laid: Vec<&nakkash_text::Glyph> = text.layout.runs.iter().flat_map(|r| &r.glyphs).collect();
    assert_eq!(laid.len(), glyphs.len(), "one state a glyph");
    laid.iter()
        .zip(glyphs)
        .map(|(g, state)| {
            let middle = Point::new(g.x + g.advance / 2.0, 0.0);
            let t = state.transform;
            (t * middle, t * (middle + Vec2::new(1.0, 0.0)) - t * middle)
        })
        .collect()
}

#[test]
fn text_along_a_level_line_keeps_its_spacing_on_the_line() {
    let keys = r#""text":"abc","style":{"path":"m"},"mask":[{"id":"m","mask":"M0,100 L500,100","mode":"none"}]"#;
    let state = frame(r#""text":"abc""#, 0.0);
    let ContentState::Text { text, .. } = &state.nodes[0].content else {
        panic!("not text");
    };
    let on = middles(keys);
    assert_eq!(on.len(), 3);
    for ((point, way), g) in on.iter().zip(&text.layout.runs[0].glyphs) {
        near(*point, (g.x + g.advance / 2.0, 100.0));
        near(way.to_point(), (1.0, 0.0));
    }
}

#[test]
fn text_along_a_falling_line_turns_square_to_it_unless_upright() {
    let mask = r#""mask":[{"id":"m","mask":"M100,0 L100,500","mode":"none"}]"#;
    let turned = middles(&format!(r#""text":"ab","style":{{"path":"m"}},{mask}"#));
    for (point, way) in &turned {
        assert!((point.x - 100.0).abs() < 1e-6);
        near(way.to_point(), (0.0, 1.0));
    }
    assert!(
        turned[0].0.y < turned[1].0.y,
        "the second goes further down"
    );
    let upright = middles(&format!(
        r#""text":"ab","style":{{"path":"m","path-perpendicular":false}},{mask}"#
    ));
    for ((point, way), (turned, _)) in upright.iter().zip(&turned) {
        near(*point, (turned.x, turned.y));
        near(way.to_point(), (1.0, 0.0));
    }
}

#[test]
fn centred_text_centres_on_the_outline() {
    let keys = r#""text":"abcd","style":{"path":"m","align":"center"},"mask":[{"id":"m","mask":"M0,0 L400,0","mode":"none"}]"#;
    let on = middles(keys);
    let mean = on.iter().map(|(p, _)| p.x).sum::<f64>() / on.len() as f64;
    // The glyphs of the built-in face are of one width, so their middles
    // centre on the outline's middle.
    assert!((mean - 200.0).abs() < 1.0, "{mean}");
}

#[test]
fn an_animator_offset_slides_a_glyph_along_the_outline_and_lifts_it_off() {
    let mask = r#""mask":[{"id":"m","mask":"M100,0 L100,500","mode":"none"}]"#;
    let still = middles(&format!(r#""text":"a","style":{{"path":"m"}},{mask}"#));
    let moved = middles(&format!(
        r#""text":"a","style":{{"path":"m"}},{mask},"animate":[{{"animator":[{{"range":"char"}}],"position":[30,5]}}]"#
    ));
    // Along a line falling down the frame, across is down and down is left.
    near(moved[0].0, (still[0].0.x - 5.0, still[0].0.y + 30.0));
}
