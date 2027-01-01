//! Unit tests for `src/animate.rs`: parts, selector shapes and modes, what
//! animators do to glyphs, and the bounds of animated text.

use super::*;
use crate::{ContentState, FrameState, NodeState, compile, evaluate};
use nakkash_format::parse_document;
use nakkash_text::{FontSet, Typesetter};
use rstest::rstest;

/// The frame `frame` of a 10 fps scene whose one text layer `t` has `keys`.
fn frame(keys: &str, frame: f64) -> FrameState {
    let json = format!(r#"{{"nakkash":1,"dur":"2s","fps":10,"layers":[{{"id":"t",{keys}}}]}}"#);
    let doc = parse_document(&json).unwrap();
    let graph = compile(doc.scene(), &mut Typesetter::new(FontSet::builtin())).unwrap();
    evaluate(&graph, frame)
}

fn text_of(node: &NodeState) -> (&TextNode, &[GlyphState]) {
    match &node.content {
        ContentState::Text { text, glyphs } => (text, glyphs),
        other => panic!("not text: {other:?}"),
    }
}

/// Each glyph's opacity, rounded to 3 places, at `frame` of `keys`.
fn opacities(keys: &str, at: f64) -> Vec<f64> {
    let state = frame(keys, at);
    let (_, glyphs) = text_of(&state.nodes[0]);
    glyphs
        .iter()
        .map(|g| (g.opacity * 1000.0).round() / 1000.0)
        .collect()
}

#[test]
fn every_glyph_knows_its_character_word_and_line() {
    let state = frame(r#""text":"ab c\nd""#, 0.0);
    let (text, _) = text_of(&state.nodes[0]);
    let index: Vec<[Option<usize>; 4]> = text.parts.glyphs.iter().map(|g| g.index).collect();
    assert_eq!(
        index,
        [
            [Some(0), Some(0), Some(0), Some(0)],
            [Some(1), Some(1), Some(0), Some(0)],
            [Some(2), None, None, Some(0)],
            [Some(3), Some(2), Some(1), Some(0)],
            [Some(4), Some(3), Some(2), Some(1)],
        ]
    );
    assert_eq!(text.parts.counts, [5, 4, 3, 2]);
}

#[test]
fn without_animators_no_glyph_state_is_kept() {
    let state = frame(r#""text":"ab""#, 0.0);
    assert!(text_of(&state.nodes[0]).1.is_empty());
}

/// Four characters faded by a range selector of `selector` keys.
fn fade(selector: &str) -> String {
    format!(
        r#""text":"abcd","animate":[{{"animator":[{{"range":"char"{selector}}}],"opacity":0}}]"#
    )
}

#[rstest]
// The whole range chooses every character fully.
#[case::all(r#""#, [0.0, 0.0, 0.0, 0.0])]
// Half way: two characters out, two in.
#[case::offset_half(r#","offset":0.5"#, [1.0, 1.0, 0.0, 0.0])]
// A range ending in the middle of the second character covers half of it.
#[case::partial(r#","end":0.375"#, [0.0, 0.5, 1.0, 1.0])]
// Without smoothing, the middle decides.
#[case::hard_edge(r#","end":0.4,"smooth":0"#, [0.0, 0.0, 1.0, 1.0])]
#[case::ramp_up(r#","shape":"ramp-up""#, [0.875, 0.625, 0.375, 0.125])]
#[case::ramp_down(r#","shape":"ramp-down""#, [0.125, 0.375, 0.625, 0.875])]
#[case::triangle(r#","shape":"triangle""#, [0.75, 0.25, 0.25, 0.75])]
#[case::round(r#","shape":"round""#, [0.339, 0.032, 0.032, 0.339])]
#[case::smooth(r#","shape":"smooth""#, [0.854, 0.146, 0.146, 0.854])]
// Half the amount fades half way.
#[case::half_amount(r#","amount":0.5"#, [0.5, 0.5, 0.5, 0.5])]
// After the range, a ramp up stays chosen.
#[case::ramp_up_after(r#","shape":"ramp-up","end":0.5"#, [0.75, 0.25, 0.0, 0.0])]
// Easing both ends slows the ramp where it leaves 0 and nears 1: the
// choices 1/8, 3/8, 5/8 and 7/8 follow `cubic-bezier(1, 0, 0, 1)`.
#[case::ramp_eased_both(r#","shape":"ramp-up","ease-high":1,"ease-low":1"#, [0.994, 0.91, 0.09, 0.006])]
// Easing low alone holds a choice near 0 longer, and a negative ease low
// leaves 0 faster.
#[case::ramp_eased_low(r#","shape":"ramp-up","ease-low":1"#, [0.994, 0.943, 0.81, 0.5])]
#[case::ramp_eased_low_negative(r#","shape":"ramp-up","ease-low":-1"#, [0.473, 0.199, 0.072, 0.011])]
// Easing high alone holds a choice near 1 longer.
#[case::ramp_eased_high(r#","shape":"ramp-up","ease-high":1"#, [0.5, 0.19, 0.057, 0.006])]
fn range_selectors_choose_by_their_shape(#[case] selector: &str, #[case] expected: [f64; 4]) {
    assert_eq!(opacities(&fade(selector), 0.0), expected);
}

#[rstest]
// Parts 1 to 3 of 4, as indices.
#[case::middle(r#","units":"index","start":1,"end":3"#, [1.0, 0.0, 0.0, 1.0])]
// The same range as fractions.
#[case::as_fractions(r#","start":0.25,"end":0.75"#, [1.0, 0.0, 0.0, 1.0])]
// An offset of two parts moves it past the last.
#[case::offset(r#","units":"index","start":1,"end":3,"offset":2"#, [1.0, 1.0, 1.0, 0.0])]
// Half a part covers half the part.
#[case::half(r#","units":"index","end":1.5"#, [0.0, 0.5, 1.0, 1.0])]
fn a_range_in_index_units_counts_parts(#[case] selector: &str, #[case] expected: [f64; 4]) {
    assert_eq!(opacities(&fade(selector), 0.0), expected);
}

#[rstest]
#[case::add(r#""add""#, [0.0, 0.0, 0.0, 0.0])]
#[case::subtract(r#""subtract""#, [0.0, 0.0, 1.0, 1.0])]
#[case::intersect(r#""intersect""#, [1.0, 1.0, 0.0, 0.0])]
#[case::min(r#""min""#, [1.0, 1.0, 0.0, 0.0])]
#[case::max(r#""max""#, [0.0, 0.0, 0.0, 0.0])]
#[case::difference(r#""difference""#, [0.0, 0.0, 1.0, 1.0])]
fn a_second_selector_combines_by_its_mode(#[case] mode: &str, #[case] expected: [f64; 4]) {
    // The first chooses every character; the second the last two.
    let keys = format!(
        r#""text":"abcd","animate":[{{"animator":[{{"range":"char"}},{{"range":"char","start":0.5,"mode":{mode}}}],"opacity":0}}]"#
    );
    assert_eq!(opacities(&keys, 0.0), expected);
}

#[test]
fn a_parts_selector_chooses_each_part_by_its_own_item() {
    // The space is the third character; it and the fourth have no item, so
    // they are not chosen.
    let keys = r#""text":"ab c","animate":[{"animator":[{"parts":[{"part":1},{"part":0.25}]}],"opacity":0}]"#;
    assert_eq!(opacities(keys, 0.0), [0.0, 0.75, 1.0, 1.0]);
}

#[test]
fn a_parts_selector_counts_by_its_by_and_animates_each_part() {
    // By words: the first word follows its keys, the second stays chosen,
    // and the space between them is in no word.
    let keys = r#""text":"ab cd","animate":[{"animator":[{"parts":[{"part":0,"anim":{"amount":"0 -> 1 @0-1s"}},{"part":1}],"by":"word"}],"opacity":0}]"#;
    assert_eq!(opacities(keys, 0.0), [1.0, 1.0, 1.0, 0.0, 0.0]);
    assert_eq!(opacities(keys, 10.0), [0.0, 0.0, 1.0, 0.0, 0.0]);
}

#[test]
fn a_part_may_be_chosen_across_and_down_by_different_amounts() {
    // Across fully, down not at all: the part moves right, not down, and
    // fades by the first amount.
    let keys = r#""text":"a","animate":[{"animator":[{"parts":[{"part":[1,0]}]}],"position":[10,20],"opacity":0.5}]"#;
    let state = frame(keys, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert_eq!(glyphs[0].transform.translation(), Vec2::new(10.0, 0.0));
    assert_eq!(glyphs[0].opacity, 0.5);
}

#[test]
fn a_subtracting_first_selector_takes_from_everything() {
    let keys = r#""text":"abcd","animate":[{"animator":[{"range":"char","end":0.5,"mode":"subtract"}],"opacity":0}]"#;
    assert_eq!(opacities(keys, 0.0), [1.0, 1.0, 0.0, 0.0]);
}

#[test]
fn words_and_lines_are_chosen_whole_and_spaces_by_neither() {
    let by_word =
        r#""text":"ab cd","animate":[{"animator":[{"range":"word","end":0.5}],"opacity":0}]"#;
    assert_eq!(opacities(by_word, 0.0), [0.0, 0.0, 1.0, 1.0, 1.0]);
    let by_line =
        r#""text":"a\nb","animate":[{"animator":[{"range":"line","start":0.5}],"opacity":0}]"#;
    assert_eq!(opacities(by_line, 0.0), [1.0, 0.0]);
}

#[test]
fn the_title_lines_rise_one_after_another() {
    // The first sample's title: lines start 75 px low and clear, and an
    // offset from 0 to 1 over 2 s lets them in, the first line first.
    let keys = r#""text":"Keep\nyour life\nsimple","style":{"align":"center"},"animate":[{"animator":[{"range":"line","anim":{"offset":[{"t":0,"v":0},{"t":20,"v":1}]}}],"position":[0,75],"opacity":0}]"#;
    let rise = |at: f64| {
        let state = frame(keys, at);
        let (text, glyphs) = text_of(&state.nodes[0]);
        // The first glyph of each line.
        let mut firsts = Vec::new();
        let mut at_glyph = 0;
        for run in &text.layout.runs {
            if firsts.len() == run.line {
                let g = &glyphs[at_glyph];
                firsts.push((
                    (g.transform.translation().y * 1e6).round() / 1e6,
                    (g.opacity * 100.0).round() / 100.0,
                ));
            }
            at_glyph += run.glyphs.len();
        }
        firsts
    };
    assert_eq!(rise(0.0), [(75.0, 0.0), (75.0, 0.0), (75.0, 0.0)]);
    // A sixth of the way, half the first line is out of the range.
    assert_eq!(rise(10.0 / 3.0), [(37.5, 0.5), (75.0, 0.0), (75.0, 0.0)]);
    assert_eq!(rise(10.0), [(0.0, 1.0), (37.5, 0.5), (75.0, 0.0)]);
    assert_eq!(rise(20.0), [(0.0, 1.0), (0.0, 1.0), (0.0, 1.0)]);
}

#[test]
fn transforms_turn_and_scale_about_the_middle_of_the_baseline() {
    let keys = r#""text":"a","animate":[{"animator":[{"range":"char"}],"rotate":90,"scale":2,"position":[3,4]}]"#;
    let state = frame(keys, 0.0);
    let (text, glyphs) = text_of(&state.nodes[0]);
    let g = &text.layout.runs[0].glyphs[0];
    let pivot = kurbo::Point::new(g.x + g.advance / 2.0, g.y);
    let moved = glyphs[0].transform * pivot;
    assert!((moved.x - pivot.x - 3.0).abs() < 1e-9 && (moved.y - pivot.y - 4.0).abs() < 1e-9);
    // A point one px right of the pivot lands two px below it.
    let right = glyphs[0].transform * (pivot + Vec2::new(1.0, 0.0));
    assert!(
        (right - moved - Vec2::new(0.0, 2.0)).hypot() < 1e-9,
        "{right:?}"
    );
}

/// Where each glyph of `text` lands when an animator turns every part a
/// half turn, under `style`: a half turn about an anchor puts the glyph's
/// origin as far past the anchor as it was before it.
fn half_turned(text: &str, style: &str) -> (Vec<kurbo::Point>, Vec<kurbo::Point>) {
    let keys = format!(
        r#""text":"{text}","font":"Inter Variable 100","style":{{{style}}},"animate":[{{"animator":[{{"range":"char"}}],"rotate":180}}]"#
    );
    let state = frame(&keys, 0.0);
    let (node, glyphs) = text_of(&state.nodes[0]);
    let origins: Vec<kurbo::Point> = node
        .layout
        .runs
        .iter()
        .flat_map(|r| r.glyphs.iter().map(|g| kurbo::Point::new(g.x, g.y)))
        .collect();
    let anchors = origins
        .iter()
        .zip(glyphs)
        .map(|(origin, g)| origin.midpoint(g.transform * *origin))
        .collect();
    (origins, anchors)
}

#[test]
fn a_part_takes_the_anchor_of_its_word_line_or_whole_text() {
    let close = |a: kurbo::Point, b: kurbo::Point| (a - b).hypot() < 1e-6;
    let (origins, own) = half_turned("ab cd", "");
    let node_of = |style: &str| half_turned("ab cd", style).1;
    let words = node_of(r#""anchor-by":"word""#);
    let all = node_of(r#""anchor-by":"all""#);
    // Each word's glyphs share the middle of the word's baseline; the space
    // keeps its own.
    assert!(close(words[0], words[1]) && close(words[3], words[4]));
    assert!(close(words[2], own[2]));
    let state = frame(r#""text":"ab cd","font":"Inter Variable 100""#, 0.0);
    let (node, _) = text_of(&state.nodes[0]);
    let g = &node.layout.runs[0].glyphs;
    let word = (g[0].x + g[1].x + g[1].advance) / 2.0;
    assert!((words[0].x - word).abs() < 1e-6 && (words[0].y - origins[0].y).abs() < 1e-6);
    // The whole text's anchor is the middle of its line.
    let line = (g[0].x + g[4].x + g[4].advance) / 2.0;
    assert!(all.iter().all(|a| (a.x - line).abs() < 1e-6));
    let lines = node_of(r#""anchor-by":"line""#);
    assert!(lines.iter().zip(&all).all(|(a, b)| close(*a, *b)));
}

#[test]
fn anchors_move_by_fractions_of_their_part_width_and_size() {
    let (_, own) = half_turned("ab", "");
    let (_, moved) = half_turned("ab", r#""anchor-align":[-0.5,-0.3]"#);
    let state = frame(r#""text":"ab","font":"Inter Variable 100""#, 0.0);
    let (node, _) = text_of(&state.nodes[0]);
    for (i, g) in node.layout.runs[0].glyphs.iter().enumerate() {
        // Half its width back, to the start of its baseline; 30 % of the
        // 100 px size up.
        assert!((moved[i].x - g.x).abs() < 1e-6, "{moved:?}");
        assert!((moved[i].y - (own[i].y - 30.0)).abs() < 1e-6, "{moved:?}");
    }
}

#[test]
fn colours_and_stroke_width_blend_toward_the_animator() {
    let keys = r##""text":"a","fill":"#000000","style":{"stroke":"#000000","stroke-width":2},"animate":[{"animator":[{"range":"char","amount":0.5}],"fill":"#FFFFFF","stroke":"#FF0000","stroke-width":4}]"##;
    let state = frame(keys, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert_eq!(glyphs[0].fill, [0.5, 0.5, 0.5, 1.0]);
    assert_eq!(glyphs[0].stroke, [0.5, 0.0, 0.0, 1.0]);
    assert_eq!(glyphs[0].stroke_width, 3.0);
}

#[test]
fn fill_and_stroke_opacity_fade_each_ink_apart_and_outlast_a_later_colour() {
    // Half chosen, a fill opacity of 0 fades the fill to half; a later
    // animator's opaque colour turns the colour but not that fade.
    let keys = r##""text":"a","fill":"#000000","style":{"stroke":"#000000","stroke-width":2},"animate":[{"animator":[{"range":"char","amount":0.5}],"fill-opacity":0,"stroke-opacity":0.5},{"animator":[],"fill":"#FFFFFF"}]"##;
    let state = frame(keys, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert_eq!(glyphs[0].fill, [1.0, 1.0, 1.0, 0.5]);
    assert_eq!(glyphs[0].stroke, [0.0, 0.0, 0.0, 0.75]);
    assert_eq!(glyphs[0].opacity, 1.0);
}

#[test]
fn blur_adds_up_scaled_by_the_choice_each_way() {
    let keys = r#""text":"ab","animate":[{"animator":[{"range":"char","amount":0.5}],"blur":[10,4]},{"animator":[{"range":"char","start":0.5}],"blur":2}]"#;
    let state = frame(keys, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert_eq!(glyphs[0].blur, [5.0, 2.0]);
    assert_eq!(glyphs[1].blur, [7.0, 4.0]);
}

/// m570's titles: a range's amount keyed from 1 through 0.602 to -1 takes
/// every letter from 2000 px nearer the camera to 2000 px beyond its plane;
/// depths add over animators, and leave the flat transform alone.
#[rstest]
#[case::nearest(0.0, -2000.0)]
#[case::held(5.0, -2000.0 * 0.602)]
#[case::beyond(10.0, 2000.0)]
fn depth_adds_up_scaled_by_the_choice(#[case] at: f64, #[case] depth: f64) {
    let keys = r#""3d":true,"text":"ab","animate":[{"animator":[{"range":"char","anim":{"amount":[{"t":"0f","v":1},{"t":"5f","v":0.602},{"t":"10f","v":-1}]}}],"z":-2000},{"animator":[{"range":"char","start":0.5}],"z":30}]"#;
    let state = frame(keys, at);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert!(
        (glyphs[0].depth - depth).abs() < 1e-9,
        "{}",
        glyphs[0].depth
    );
    assert!(
        (glyphs[1].depth - depth - 30.0).abs() < 1e-9,
        "{}",
        glyphs[1].depth
    );
    assert!(
        glyphs
            .iter()
            .all(|g| g.transform == kurbo::Affine::IDENTITY)
    );
}

#[test]
fn tracking_pushes_the_glyphs_after_it_and_keeps_the_alignment() {
    let shift = |align: &str| {
        let keys = format!(
            r#""text":"abc","font":"Inter Variable 100","style":{{"align":"{align}"}},"animate":[{{"animator":[{{"range":"char"}}],"tracking":100}}]"#
        );
        let state = frame(&keys, 0.0);
        let (_, glyphs) = text_of(&state.nodes[0]);
        glyphs
            .iter()
            .map(|g| g.transform.translation().x)
            .collect::<Vec<_>>()
    };
    // 100 thousandths of a 100 px em is 10 px after each of three glyphs.
    assert_eq!(shift("left"), [0.0, 10.0, 20.0]);
    assert_eq!(shift("center"), [-15.0, -5.0, 5.0]);
    assert_eq!(shift("right"), [-30.0, -20.0, -10.0]);
}

#[test]
fn tracking_goes_after_around_or_before_each_glyph_as_the_animator_says() {
    let shift = |track: &str, align: &str| {
        let keys = format!(
            r#""text":"abc","font":"Inter Variable 100","style":{{"align":"{align}"}},"animate":[{{"animator":[{{"range":"char"}}],"track":"{track}","tracking":100}}]"#
        );
        let state = frame(&keys, 0.0);
        let (_, glyphs) = text_of(&state.nodes[0]);
        glyphs
            .iter()
            .map(|g| g.transform.translation().x)
            .collect::<Vec<_>>()
    };
    // 10 px of tracking a glyph: around it, 5 px towards each neighbour,
    // none beyond the line's ends, so the first glyph stays and a centred
    // line keeps its middle.
    assert_eq!(shift("around", "left"), [0.0, 10.0, 20.0]);
    assert_eq!(shift("around", "center"), [-10.0, 0.0, 10.0]);
    assert_eq!(shift("around", "right"), [-20.0, -10.0, 0.0]);
    assert_eq!(shift("before", "left"), [10.0, 20.0, 30.0]);
    assert_eq!(shift("before", "center"), [-5.0, 5.0, 15.0]);
    assert_eq!(shift("after", "left"), [0.0, 10.0, 20.0]);
    assert_eq!(shift("after", "center"), [-15.0, -5.0, 5.0]);
}

#[test]
fn a_line_anchor_holds_its_animators_tracking_where_it_says() {
    let shift = |anchored: &str, other: &str| {
        let keys = format!(
            r#""text":"abc","font":"Inter Variable 100","style":{{"align":"center"}},"animate":[{{"animator":[{{"range":"char"}}],"track":"around","tracking":100{anchored}}}{other}]"#
        );
        let state = frame(&keys, 0.0);
        let (_, glyphs) = text_of(&state.nodes[0]);
        glyphs
            .iter()
            .map(|g| g.transform.translation().x)
            .collect::<Vec<_>>()
    };
    // 20 px of growth on a centred line: without an anchor it keeps its
    // middle; held at 0 its start stays, at 0.25 a quarter goes back.
    assert_eq!(shift("", ""), [-10.0, 0.0, 10.0]);
    assert_eq!(shift(r#","line-anchor":0"#, ""), [0.0, 10.0, 20.0]);
    assert_eq!(shift(r#","line-anchor":0.25"#, ""), [-5.0, 5.0, 15.0]);
    assert_eq!(shift(r#","line-anchor":1"#, ""), [-20.0, -10.0, 0.0]);
    // A second animator without one keeps the paragraph's middle for its
    // own 20 px only.
    let other = r#",{"animator":[{"range":"char"}],"track":"around","tracking":100}"#;
    assert_eq!(shift(r#","line-anchor":0"#, other), [-10.0, 10.0, 30.0]);
}

#[test]
fn tracking_around_a_glyph_takes_its_own_choice_on_either_side() {
    // Only `b` is chosen: 5 px go before it and 5 px after it, so `a`
    // stays, `b` moves 5 px and `c` 10 px.
    let keys = r#""text":"abc","font":"Inter Variable 100","style":{"align":"left"},"animate":[{"animator":[{"range":"char","units":"index","start":1,"end":2}],"track":"around","tracking":100}]"#;
    let state = frame(keys, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    let x: Vec<f64> = glyphs.iter().map(|g| g.transform.translation().x).collect();
    assert_eq!(x, [0.0, 5.0, 10.0]);
    // Only `c`, the line's last: half goes towards `b`, none beyond.
    let keys = r#""text":"abc","font":"Inter Variable 100","style":{"align":"left"},"animate":[{"animator":[{"range":"char","units":"index","start":2,"end":3}],"track":"around","tracking":100}]"#;
    let state = frame(keys, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    let x: Vec<f64> = glyphs.iter().map(|g| g.transform.translation().x).collect();
    assert_eq!(x, [0.0, 0.0, 5.0]);
}

#[test]
fn tracking_counts_px_whatever_the_size_when_its_animator_says_so() {
    let shift = |units: &str| {
        let keys = format!(
            r#""text":"abc","font":"Inter Variable 50","style":{{"align":"left"}},"animate":[{{"animator":[{{"range":"char"}}],"tracking-units":"{units}","tracking":4}}]"#
        );
        let state = frame(&keys, 0.0);
        let (_, glyphs) = text_of(&state.nodes[0]);
        glyphs
            .iter()
            .map(|g| g.transform.translation().x)
            .collect::<Vec<_>>()
    };
    // 4 px a glyph; as thousandths of a 50 px em, 0.2 px.
    assert_eq!(shift("px"), [0.0, 4.0, 8.0]);
    let em = shift("em");
    assert!(
        (em[1] - 0.2).abs() < 1e-12 && (em[2] - 0.4).abs() < 1e-12,
        "{em:?}"
    );
}

#[test]
fn hidden_animators_and_unwritten_properties_do_nothing() {
    let keys = r##""text":"a","fill":"#000000","animate":[{"animator":[{"range":"char"}],"opacity":0,"hidden":true},{"animator":[{"range":"char"}],"rotate":10}]"##;
    let state = frame(keys, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert_eq!(
        (glyphs[0].opacity, glyphs[0].fill),
        (1.0, [0.0, 0.0, 0.0, 1.0])
    );
}

#[test]
fn bounds_cover_the_visible_glyphs_where_they_are() {
    let keys = r#""text":"ab","animate":[{"animator":[{"range":"char","start":0.5}],"position":[0,100],"opacity":0}]"#;
    let state = frame(keys, 0.0);
    let (text, _) = text_of(&state.nodes[0]);
    let laid_out = text.layout.bounds();
    let shown = state.nodes[0].local_bounds;
    // Only `a` shows, where it was laid out.
    assert_eq!(
        (shown.x0, shown.y0, shown.y1),
        (laid_out.x0, laid_out.y0, laid_out.y1)
    );
    assert!(shown.x1 < laid_out.x1);
}

mod any_selector {
    use super::*;
    use nakkash_format::item::SELECTORS;
    use proptest::prelude::*;

    /// A range selector with `values` and the setting choices `settings`.
    fn selector(values: [f64; 8], settings: [usize; 5]) -> ItemState {
        ItemState {
            kind: &SELECTORS[0],
            id: None,
            values: values
                .iter()
                .map(|&v| nakkash_format::Value::Number(v))
                .collect(),
            mix: 1.0,
            settings: settings.to_vec(),
            items: Vec::new(),
            integrals: Vec::new(),
        }
    }

    proptest! {
        #[test]
        fn chooses_between_minus_one_and_one(
            start in -2.0..2.0f64,
            end in -2.0..2.0f64,
            offset in -1.0..1.0f64,
            amount in -1.0..1.0f64,
            smooth in 0.0..1.0f64,
            high in -1.0..1.0f64,
            low in -1.0..1.0f64,
            shape in 0..6usize,
            mode in 0..6usize,
            by in 0..4usize,
            units in 0..2usize,
            order in 0..2usize,
            seed in -1e6..1e6f64,
            n in 1..40usize,
            i in 0..40usize,
        ) {
            let s = selector(
                [start, end, offset, amount, smooth, high, low, seed],
                [by, shape, mode, units, order],
            );
            let glyph = GlyphParts { index: [Some(i % n); 4] };
            let v = chosen(&[s.clone(), s], &glyph, &[n; 4], 0.0, &mut Shuffles::default());
            prop_assert!((-1.0..=1.0).contains(&v.x) && v.x == v.y, "{v:?}");
        }
    }
}

#[rstest]
#[case::first("first", [0.0, 1.0, 2.0, 3.0, 4.0])]
#[case::last("last", [4.0, 3.0, 2.0, 1.0, 0.0])]
#[case::center("center", [2.0, 1.0, 0.0, 1.0, 2.0])]
#[case::edges("edges", [0.0, 1.0, 2.0, 1.0, 0.0])]
fn each_order_gives_its_waits(#[case] order: &str, #[case] expected: [f64; 5]) {
    assert_eq!(waits(order, 0.0, 5), expected);
}

#[test]
fn a_drawn_order_takes_every_part_once() {
    // 27439, 25299, 1318, 23605 and 27852 of five, then of those left.
    assert_eq!(waits("drawn", 0.0, 5), [1.0, 2.0, 3.0, 4.0, 0.0]);
    for n in [0, 1, 7, 64, 200] {
        let mut order = waits("drawn", 0.0, n);
        assert_eq!(order, waits("drawn", 9.0, n));
        order.sort_by(f64::total_cmp);
        assert_eq!(order, waits("first", 0.0, n));
    }
}

#[test]
fn scattered_parts_wait_their_share_of_all_turns() {
    let waited = waits("scattered", 0.0, 3);
    let expected = [27439.0, 25299.0, 1318.0].map(|draw| draw / 32767.0 * 2.0);
    assert_eq!(waited, expected);
    assert_eq!(waits("scattered", 0.0, 1), [0.0]);
}

/// Where the middle of each glyph's foot is in the text at rest with `keys`.
fn feet(keys: &str) -> Vec<Point> {
    let state = frame(keys, 0.0);
    let (text, glyphs) = text_of(&state.nodes[0]);
    let rest = anchors_by(text, &text.parts, AnchorBy::Char);
    let turned = |at: usize| glyphs.get(at).map_or(Affine::IDENTITY, |g| g.transform);
    rest.iter()
        .enumerate()
        .map(|(at, foot)| turned(at) * *foot)
        .collect()
}

#[rstest]
#[case::word("word", &[0, 1])]
#[case::line("line", &[0, 1, 3, 4])]
#[case::all("all", &[0, 1, 3, 4, 5, 6])]
fn an_animator_turns_a_word_a_line_or_all_as_one(#[case] about: &str, #[case] one: &[usize]) {
    let text = r#""text":"ab cd\nef""#;
    let turned = format!(r#"{text},"animate":[{{"animator":[],"about":"{about}","rotate":90}}]"#);
    let (before, after) = (feet(text), feet(&turned));
    // Any two of them keep how far apart they are, and stand at a right
    // angle to how they stood.
    for pair in one.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        let (was, is) = (before[b] - before[a], after[b] - after[a]);
        assert!(
            (is - Vec2::new(-was.y, was.x)).hypot() < 1e-9,
            "{was:?} {is:?}"
        );
    }
    let middle = |feet: &[Point]| {
        let sum = one
            .iter()
            .fold(Vec2::ZERO, |sum, at| sum + feet[*at].to_vec2());
        sum / one.len() as f64
    };
    // It moves a word or a line nowhere far: its own middle is the hinge.
    if about != "all" {
        assert!((middle(&after) - middle(&before)).hypot() < 8.0);
    }
}

#[test]
fn the_two_middle_parts_of_an_even_count_go_together_half_a_turn_in() {
    assert_eq!(waits("center", 0.0, 4), [1.5, 0.5, 0.5, 1.5]);
    assert_eq!(waits("edges", 0.0, 4), [0.0, 1.0, 1.0, 0.0]);
}

#[test]
fn random_is_a_shuffle_the_seed_picks_and_repeats() {
    let mut sorted = waits("random", 3.0, 12);
    assert_eq!(sorted, waits("random", 3.0, 12));
    assert_ne!(sorted, waits("random", 4.0, 12));
    assert_ne!(sorted, waits("first", 0.0, 12));
    sorted.sort_by(f64::total_cmp);
    assert_eq!(sorted, waits("first", 0.0, 12));
    assert!(waits("random", 0.0, 0).is_empty());
}

/// The shuffle is part of the format (D163): these orders are what every
/// scene with a random order of these seeds and counts has drawn since
/// D146, and must not move. They are the seeds and counts of the three
/// reference orders measured in issue #402, which they do not match.
#[test]
fn the_random_order_of_a_seed_and_count_is_pinned() {
    assert_eq!(
        waits("random", 3.0, 14),
        [
            6.0, 2.0, 9.0, 4.0, 10.0, 0.0, 1.0, 11.0, 13.0, 12.0, 3.0, 8.0, 7.0, 5.0
        ]
    );
    assert_eq!(
        waits("random", 20.0, 9),
        [8.0, 0.0, 2.0, 6.0, 1.0, 7.0, 3.0, 5.0, 4.0]
    );
    assert_eq!(
        waits("random", 8.0, 8),
        [3.0, 2.0, 6.0, 4.0, 7.0, 1.0, 0.0, 5.0]
    );
}

/// Every seed and count gives each part a place of its own, the same each
/// time; `-0` is the seed `0`, and one part stays where it is.
#[test]
fn every_random_order_is_a_permutation_fixed_by_its_seed_and_count() {
    for n in 0..40 {
        for seed in [0.0, 1.0, 2.0, 3.0, 7.5, 100.0, 10_000.0, -5.0] {
            let order = waits("random", seed, n);
            assert_eq!(order, waits("random", seed, n), "seed {seed} n {n}");
            let mut sorted = order.clone();
            sorted.sort_by(f64::total_cmp);
            assert_eq!(sorted, waits("first", 0.0, n), "seed {seed} n {n}");
        }
        assert_eq!(waits("random", -0.0, n), waits("random", 0.0, n));
    }
    assert_eq!(waits("random", 9.0, 1), [0.0]);
    // Another count is another order, not the same order cut short.
    let five = waits("random", 7.0, 5);
    let six = waits("random", 7.0, 6);
    assert!(five.iter().zip(&six).any(|(a, b)| a != b));
}

/// Over many seeds, each part lands at each place about equally often:
/// the shuffle has no favourite.
#[test]
fn a_random_order_favours_no_place() {
    let seeds = 6000;
    let mut counts = [[0_u32; 6]; 6];
    for seed in 0..seeds {
        for (part, place) in waits("random", f64::from(seed), 6).into_iter().enumerate() {
            let place = waits("first", 0.0, 6)
                .iter()
                .position(|k| *k == place)
                .unwrap();
            counts[part][place] += 1;
        }
    }
    let expected = f64::from(seeds) / 6.0;
    for row in &counts {
        for &c in row {
            assert!(
                (f64::from(c) - expected).abs() < expected * 0.15,
                "{counts:?}"
            );
        }
    }
}

/// Four characters fading in over 4 frames from frame 2, with `extra` keys
/// on the animator.
fn staggered(extra: &str) -> String {
    format!(
        r#""text":"abcd","animate":[{{"animator":[{{"range":"char"}}],"opacity":0,{extra}"anim":{{"opacity":"0 -> 1 @2-6f ease-in-out"}}}}]"#
    )
}

#[test]
fn each_part_sees_the_animator_as_it_was_its_wait_earlier() {
    let together = staggered("");
    let apart = staggered(r#""stagger":2,"#);
    for at in [0.0, 3.0, 5.0, 7.5, 10.0, 13.0] {
        let now = opacities(&apart, at);
        for (k, opacity) in now.iter().enumerate() {
            let earlier = opacities(&together, at - 2.0 * k as f64)[k];
            assert!((opacity - earlier).abs() < 1e-9, "char {k} at {at}");
        }
    }
    // Half way through the first part's fade, the others have not begun.
    assert_eq!(opacities(&apart, 4.0), [0.5, 0.0, 0.0, 0.0]);
}

#[test]
fn a_staggered_selector_moves_in_each_parts_turn() {
    // The range sweeps on with its own track; each part sees the sweep late.
    let keys = r#""text":"ab","animate":[{"animator":[{"range":"char","anim":{"offset":"0 -> 1 @0-4f"}}],"opacity":0,"stagger":4}]"#;
    // At frame 2 the sweep has passed half: the first char is in, and the
    // second sees frame -2, where the range still covers everything.
    assert_eq!(opacities(keys, 2.0), [1.0, 0.0]);
    // The second char sees frame 2 at frame 6, where the range covers it,
    // and is let go once it sees the sweep end.
    assert_eq!(opacities(keys, 6.0), [1.0, 0.0]);
    assert_eq!(opacities(keys, 8.0), [1.0, 1.0]);
}

#[test]
fn a_space_under_word_is_not_delayed() {
    let keys = r#""text":"ab cd","animate":[{"animator":[{"range":"char"}],"opacity":0,"stagger":3,"by":"word","anim":{"opacity":"0 -> 1 @0-1f"}}]"#;
    // At frame 2 the first word is in, the second waits until frame 4, and
    // the space between them sees the animator as it is.
    assert_eq!(opacities(keys, 2.0), [1.0, 1.0, 1.0, 0.0, 0.0]);
    assert_eq!(opacities(keys, 4.0), [1.0; 5]);
}

#[test]
fn an_entrance_on_parts_moves_each_part_not_the_layer() {
    let keys = r#""text":"ab cd","in":"fade-up word 30px 4f linear stagger 4f""#;
    let state = frame(keys, 2.0);
    let node = &state.nodes[0];
    let (_, glyphs) = text_of(node);
    // The layer itself does not move or fade.
    assert_eq!(node.values[Prop::OPACITY.index()].as_number(), Some(1.0));
    // Half way through its move, the first word is 15 px low and half faded;
    // the second has not begun.
    let ys: Vec<f64> = glyphs.iter().map(|g| g.transform.translation().y).collect();
    assert!((ys[0] - 15.0).abs() < 1e-9, "{ys:?}");
    assert!((ys[3] - 30.0).abs() < 1e-9, "{ys:?}");
    assert_eq!(opacities(keys, 2.0), [0.5, 0.5, 1.0, 0.0, 0.0]);
    assert_eq!(opacities(keys, 8.0), [1.0; 5]);
}

/// Where a point `by` from the middle of the baseline of `a` lands, less
/// where the middle lands, under an animator that skews it `skew` degrees
/// along `axis`, chosen by `amount`.
fn skewed(skew: f64, axis: f64, amount: f64, by: Vec2) -> Vec2 {
    let keys = format!(
        r#""text":"a","animate":[{{"animator":[{{"range":"char","amount":{amount}}}],"skew":{skew},"skew-axis":{axis}}}]"#
    );
    let state = frame(&keys, 0.0);
    let (text, glyphs) = text_of(&state.nodes[0]);
    let g = &text.layout.runs[0].glyphs[0];
    let pivot = kurbo::Point::new(g.x + g.advance / 2.0, g.y);
    glyphs[0].transform * (pivot + by) - glyphs[0].transform * pivot
}

#[rstest]
// A positive skew leans the top forward, as an italic does.
#[case(45.0, 0.0, 1.0, Vec2::new(0.0, -10.0), Vec2::new(10.0, -10.0))]
#[case(-45.0, 0.0, 1.0, Vec2::new(0.0, -10.0), Vec2::new(-10.0, -10.0))]
// Points on the axis stay; the chosen share scales the skew, not the slant.
#[case(45.0, 0.0, 1.0, Vec2::new(10.0, 0.0), Vec2::new(10.0, 0.0))]
#[case(60.0, 0.0, 0.75, Vec2::new(0.0, -10.0), Vec2::new(10.0, -10.0))]
// An axis turned a quarter clockwise turns the whole slant with it: the
// right side, where the top was, moves down, where forward was. A quarter the
// other way gives the same.
#[case(45.0, 90.0, 1.0, Vec2::new(10.0, 0.0), Vec2::new(10.0, 10.0))]
#[case(45.0, 90.0, 1.0, Vec2::new(0.0, 10.0), Vec2::new(0.0, 10.0))]
// At other angles clockwise and counter-clockwise differ.
#[case(45.0, -45.0, 1.0, Vec2::new(10.0, -10.0), Vec2::new(10.0, -10.0))]
#[case(45.0, -45.0, 1.0, Vec2::new(10.0, 10.0), Vec2::new(0.0, 20.0))]
#[case(45.0, 45.0, 1.0, Vec2::new(10.0, 10.0), Vec2::new(10.0, 10.0))]
#[case(45.0, 45.0, 1.0, Vec2::new(10.0, -10.0), Vec2::new(20.0, 0.0))]
// Partial amount scales both skew and skew-axis linearly (-60 * 0.75 = -45).
#[case(60.0, -60.0, 0.75, Vec2::new(10.0, -10.0), Vec2::new(10.0, -10.0))]
#[case(60.0, -60.0, 0.75, Vec2::new(10.0, 10.0), Vec2::new(0.0, 20.0))]
fn skew_leans_each_part_along_its_axis_about_its_anchor(
    #[case] skew: f64,
    #[case] axis: f64,
    #[case] amount: f64,
    #[case] by: Vec2,
    #[case] lands: Vec2,
) {
    let moved = skewed(skew, axis, amount, by);
    assert!((moved - lands).hypot() < 1e-9, "{moved:?}");
}

#[test]
fn skews_add_up_and_are_held_short_of_a_right_angle() {
    let keys = r#""text":"a","animate":[{"animator":[{"range":"char"}],"skew":60},{"animator":[{"range":"char"}],"skew":60}]"#;
    let state = frame(keys, 0.0);
    let (text, glyphs) = text_of(&state.nodes[0]);
    let g = &text.layout.runs[0].glyphs[0];
    let pivot = kurbo::Point::new(g.x + g.advance / 2.0, g.y);
    let moved = glyphs[0].transform * (pivot + Vec2::new(0.0, -1.0)) - glyphs[0].transform * pivot;
    assert!(
        (moved.x - 85f64.to_radians().tan()).abs() < 1e-9,
        "{moved:?}"
    );
}

/// The text layer and its glyph states at frame 0 of a layer of `text` in
/// Inter at 100 px, styled by `style` and changed by the animators `animate`.
fn changed(text: &str, style: &str, animate: &str) -> (TextNode, Vec<GlyphState>) {
    let keys = format!(
        r#""text":"{text}","font":"Inter Variable 100","style":{{{style}}},"animate":[{animate}]"#
    );
    let state = frame(&keys, 0.0);
    let (node, glyphs) = text_of(&state.nodes[0]);
    (node.clone(), glyphs.to_vec())
}

/// The glyph the first run of `node` draws for `c`.
fn glyph_of(node: &TextNode, c: char) -> u32 {
    node.layout.runs[0].glyphs().unwrap().of(c).unwrap()
}

/// What each glyph shows: the font's glyph id, the laid-out one unless
/// an animator changed it.
fn shown_ids(node: &TextNode, glyphs: &[GlyphState]) -> Vec<u32> {
    node.layout.runs[0]
        .glyphs
        .iter()
        .zip(glyphs)
        .map(|(g, state)| state.glyph.unwrap_or(g.id))
        .collect()
}

#[test]
fn an_offset_moves_each_chosen_character_along_and_wraps_in_its_group() {
    let (node, glyphs) = changed(
        "ayZ9 ",
        "",
        r#"{"animator":[{"range":"char"}],"char-offset":2}"#,
    );
    let ids = shown_ids(&node, &glyphs);
    let expected: Vec<u32> = ['c', 'a', 'B', '1', ' ']
        .into_iter()
        .map(|c| glyph_of(&node, c))
        .collect();
    assert_eq!(ids, expected);
    // A space is in no group: it keeps its glyph and no swap is kept.
    assert_eq!(glyphs[4].glyph, None);
}

#[test]
fn unicode_offsets_leave_the_groups() {
    let (node, glyphs) = changed(
        "Z",
        "",
        r#"{"animator":[{"range":"char"}],"char-offset":1,"char-range":"unicode"}"#,
    );
    assert_eq!(shown_ids(&node, &glyphs), [glyph_of(&node, '[')]);
}

#[test]
fn only_the_chosen_characters_change_and_by_how_much_they_are_chosen() {
    // The second half chosen: the first two stay as laid out; a half
    // chosen offset of 4 moves by 2.
    let (node, glyphs) = changed(
        "abcd",
        "",
        r#"{"animator":[{"range":"char","start":0.5}],"char-offset":4},{"animator":[{"range":"char","amount":0.5}],"char-offset":4}"#,
    );
    let expected: Vec<u32> = ['c', 'd', 'i', 'j']
        .into_iter()
        .map(|c| glyph_of(&node, c))
        .collect();
    assert_eq!(shown_ids(&node, &glyphs), expected);
}

#[test]
fn a_value_replaces_chosen_characters_and_part_chosen_ones_go_part_way() {
    let (node, glyphs) = changed(
        "AA",
        "",
        r#"{"animator":[{"range":"char","end":0.5}],"char-value":88},{"animator":[{"range":"char","start":0.5,"amount":0.5}],"char-value":67}"#,
    );
    // X fully, and half way from A to C: B.
    let expected = [glyph_of(&node, 'X'), glyph_of(&node, 'B')];
    assert_eq!(shown_ids(&node, &glyphs), expected);
}

#[test]
fn a_negative_choice_leaves_a_value_alone_and_reverses_an_offset() {
    let (node, glyphs) = changed(
        "cc",
        "",
        r#"{"animator":[{"range":"char","end":0.5,"amount":-1}],"char-value":88},{"animator":[{"range":"char","start":0.5,"amount":-1}],"char-offset":2}"#,
    );
    assert_eq!(glyphs[0].glyph, None);
    assert_eq!(shown_ids(&node, &glyphs)[1], glyph_of(&node, 'a'));
}

#[test]
fn a_value_then_an_offset_of_later_animators_build_on_each_other() {
    let (node, glyphs) = changed(
        "a",
        "",
        r#"{"animator":[{"range":"char"}],"char-value":95},{"animator":[{"range":"char"}],"char-offset":-1}"#,
    );
    // `_` then back one within the symbols from `[` to `` ` ``: `^`.
    assert_eq!(shown_ids(&node, &glyphs), [glyph_of(&node, '^')]);
}

#[test]
fn a_character_changed_back_to_its_own_keeps_its_laid_out_glyph() {
    let (_, glyphs) = changed(
        "a",
        "",
        r#"{"animator":[{"range":"char"}],"char-offset":26}"#,
    );
    assert_eq!(glyphs[0].glyph, None);
    assert_eq!(glyphs[0].transform, kurbo::Affine::IDENTITY);
}

#[test]
fn a_character_the_font_has_no_glyph_for_is_not_drawn() {
    let (_, glyphs) = changed(
        "ab",
        "",
        r#"{"animator":[{"range":"char","end":0.5}],"char-value":19968}"#,
    );
    assert_eq!(glyphs[0].opacity, 0.0);
    assert_eq!(glyphs[1].opacity, 1.0);
}

#[test]
fn capitals_of_the_style_capitalise_the_changed_character() {
    let (node, glyphs) = changed(
        "a",
        r#""caps":"all""#,
        r#"{"animator":[{"range":"char"}],"char-offset":1}"#,
    );
    assert_eq!(shown_ids(&node, &glyphs), [glyph_of(&node, 'B')]);
}

#[rstest]
#[case::left("left", 0.0)]
#[case::center("center", 0.5)]
#[case::right("right", 1.0)]
fn a_changed_glyph_sits_in_its_old_room_by_its_alignment(
    #[case] align: &str,
    #[case] fraction: f64,
) {
    // A narrow i becomes a wide W; the room is the i's advance.
    let (node, glyphs) = changed(
        "ix",
        "",
        &format!(
            r#"{{"animator":[{{"range":"char","end":0.5}}],"char-value":87,"char-align":"{align}"}}"#
        ),
    );
    let font = node.layout.runs[0].glyphs().unwrap();
    let room = font.advance(node.layout.runs[0].glyphs[0].id) - font.advance(glyph_of(&node, 'W'));
    let moved = glyphs[0].transform.translation().x;
    assert!((moved - fraction * room).abs() < 1e-9, "{moved} vs {room}");
    // The glyph after it stays where it was laid out.
    assert_eq!(glyphs[1].transform, kurbo::Affine::IDENTITY);
}

#[test]
fn kerning_gives_a_changed_glyph_its_own_advance_and_moves_the_rest_along() {
    let (node, glyphs) = changed(
        "ixy",
        "",
        r#"{"animator":[{"range":"char","units":"index","end":1}],"char-value":87,"char-align":"kerning"}"#,
    );
    let font = node.layout.runs[0].glyphs().unwrap();
    let grown = font.advance(glyph_of(&node, 'W')) - font.advance(node.layout.runs[0].glyphs[0].id);
    assert_eq!(glyphs[0].transform, kurbo::Affine::IDENTITY);
    for g in &glyphs[1..] {
        assert!((g.transform.translation().x - grown).abs() < 1e-9);
    }
}

#[test]
fn a_range_in_random_order_runs_over_the_parts_in_its_seed_s_shuffle() {
    // A range over the first three of eight parts, shuffled: the three
    // chosen are those an animator's `random` order of the same seed
    // sends first.
    for seed in [0.0, 1.0, 42.0] {
        let keys = format!(
            r#""text":"abcdefgh","animate":[{{"animator":[{{"range":"char","units":"index","end":3,"order":"random","seed":{seed}}}],"opacity":0}}]"#
        );
        let faded: Vec<bool> = opacities(&keys, 0.0).iter().map(|o| *o == 0.0).collect();
        let first: Vec<bool> = waits("random", seed, 8).iter().map(|w| *w < 3.0).collect();
        assert_eq!(faded, first, "seed {seed}");
    }
    // Some seed chooses other parts than reading order does.
    let keys = r#""text":"abcdefgh","animate":[{"animator":[{"range":"char","units":"index","end":3,"order":"random","seed":5}],"opacity":0}]"#;
    assert_ne!(opacities(keys, 0.0)[..3], [0.0, 0.0, 0.0]);
}

/// A random range shuffles the parts of its own count (D163): a line break
/// never takes a place, a space takes one under `char` and none under
/// `char-no-space`, and words are shuffled whole.
#[rstest]
#[case("char", 6, [Some(0), Some(1), Some(2), Some(3), Some(4), Some(5)])]
#[case("char-no-space", 5, [Some(0), Some(1), None, Some(2), Some(3), Some(4)])]
#[case("word", 3, [Some(0), Some(0), None, Some(1), Some(2), Some(2)])]
#[case("line", 2, [Some(0), Some(0), Some(0), Some(0), Some(1), Some(1)])]
fn a_random_range_shuffles_the_parts_of_its_count(
    #[case] by: &str,
    #[case] count: usize,
    #[case] part: [Option<usize>; 6],
) {
    // "ab c" and "de" on two lines: six glyphs, the line break none.
    for seed in [0.0, 3.0, 11.0] {
        for end in 1..count {
            let keys = format!(
                r#""text":"ab c\nde","animate":[{{"animator":[{{"range":"{by}","units":"index","end":{end},"order":"random","seed":{seed}}}],"opacity":0}}]"#
            );
            let places = waits("random", seed, count);
            let expected: Vec<f64> = part
                .iter()
                .map(|p| match p {
                    Some(k) if places[*k] < end as f64 => 0.0,
                    _ => 1.0,
                })
                .collect();
            assert_eq!(
                opacities(&keys, 0.0),
                expected,
                "{by} seed {seed} end {end}"
            );
        }
    }
}

#[test]
fn a_random_range_of_seed_minus_zero_is_seed_zero() {
    let keys = |seed: &str| {
        format!(
            r#""text":"abcdefgh","animate":[{{"animator":[{{"range":"char","units":"index","end":3,"order":"random","seed":{seed}}}],"opacity":0}}]"#
        )
    };
    assert_eq!(opacities(&keys("-0"), 0.0), opacities(&keys("0"), 0.0));
}

#[test]
fn an_animator_without_selectors_chooses_every_part_in_full() {
    let keys = r##""text":"abc","animate":[{"animator":[],"fill":"#FF0000","opacity":0.25,"position":[10,0]}]"##;
    let state = frame(keys, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert_eq!(glyphs.len(), 3);
    for glyph in glyphs {
        assert!((glyph.opacity - 0.25).abs() < 1e-6);
        assert_eq!(glyph.fill, [1.0, 0.0, 0.0, 1.0]);
        assert!((glyph.transform.translation().x - 10.0).abs() < 1e-6);
    }

    // An empty `parts` selector (e.g. an unbaked expression selector) still
    // selects nothing.
    let empty_parts = r#""text":"abc","animate":[{"animator":[{"parts":[]}],"opacity":0}]"#;
    assert_eq!(opacities(empty_parts, 0.0), [1.0, 1.0, 1.0]);
}

#[test]
fn line_spacing_shifts_subsequent_lines_cumulatively() {
    let keys = r#""text":"a\nb\nc","animate":[{"animator":[],"line-spacing":[10,40]}]"#;
    let state = frame(keys, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert_eq!(glyphs.len(), 3);
    let t0 = glyphs[0].transform.translation();
    let t1 = glyphs[1].transform.translation();
    let t2 = glyphs[2].transform.translation();
    assert!((t0.x - 0.0).abs() < 1e-6 && (t0.y - 0.0).abs() < 1e-6);
    assert!((t1.x - 10.0).abs() < 1e-6 && (t1.y - 40.0).abs() < 1e-6);
    assert!((t2.x - 20.0).abs() < 1e-6 && (t2.y - 80.0).abs() < 1e-6);
}

#[test]
fn rotate_x_and_rotate_y_scale_by_selector_and_project_about_pivot() {
    let keys = r#""text":"ab","animate":[{"animator":[{"range":"char","start":0,"end":0.5}],"rotate-x":60,"rotate-y":30}]"#;
    let state = frame(keys, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert_eq!(glyphs.len(), 2);
    assert!((glyphs[0].rotate_x - 60.0).abs() < 1e-6);
    assert!((glyphs[0].rotate_y - 30.0).abs() < 1e-6);
    assert_eq!(glyphs[1].rotate_x, 0.0);
    assert_eq!(glyphs[1].rotate_y, 0.0);

    // Orthographic 60° pitch about pivot foreshortens vertical scale to cos(60°) = 0.5 and keeps pivot fixed.
    let p = glyphs[0].pivot;
    let flat = crate::space::View::flat_glyph_3d(p, 60.0, 0.0);
    assert!((flat * p - p).hypot() < 1e-6);
    assert!((flat.as_coeffs()[3] - 0.5).abs() < 1e-6);

    // 3D camera projection reduces identically to in_depth when both angles are 0,
    // and at the camera axis matches cos(60°) = 0.5 exactly.
    let view = crate::space::View::default_for(1920.0, 1080.0);
    let world = glam::DMat4::IDENTITY;
    assert_eq!(
        view.in_glyph_3d(world, 200.0, p, 0.0, 0.0),
        view.in_depth(world, 200.0)
    );
    let centre = Point::new(960.0, 540.0);
    let tilted = view
        .in_glyph_3d(world, 0.0, centre, 60.0, 0.0)
        .expect("in front of camera");
    assert!((tilted.as_coeffs()[3] - 0.5).abs() < 1e-6);
}

#[test]
fn a_later_opacity_animator_blends_from_the_current_opacity() {
    // Hide-then-reveal range: chars 3..=8 hidden, then chars 4..=6 revealed.
    let reveal_range = r#""text":"CREATIVES","animate":[{"animator":[{"range":"char","start":0.3,"end":1.0,"smooth":0}],"opacity":0},{"animator":[{"range":"char","start":0.4,"end":0.8,"smooth":0}],"opacity":1}]"#;
    assert_eq!(
        opacities(reveal_range, 0.0),
        [1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 0.0, 0.0]
    );

    // Hide-then-partial-reveal from 0 toward 1 by 0.59.
    let partial_reveal = r#""text":"a","animate":[{"animator":[{"range":"char"}],"opacity":0.5},{"animator":[{"range":"char"}],"opacity":0},{"animator":[{"range":"char","amount":0.59}],"opacity":1}]"#;
    let state = frame(partial_reveal, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert!((glyphs[0].opacity - 0.59).abs() < 1e-9);

    // Hide-then-partial-target moves from 0 to 0.3.
    let partial_target = r#""text":"a","animate":[{"animator":[{"range":"char"}],"opacity":0},{"animator":[{"range":"char"}],"opacity":0.3}]"#;
    let state = frame(partial_target, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert!((glyphs[0].opacity - 0.3).abs() < 1e-9);

    // Same non-zero target keeps the current value under positive and negative choice.
    for amount in [1.0, -1.0] {
        let same_target = format!(
            r#""text":"a","animate":[{{"animator":[{{"range":"char"}}],"opacity":0.65}},{{"animator":[{{"range":"char","amount":{amount}}}],"opacity":0.65}}]"#
        );
        let state = frame(&same_target, 0.0);
        let (_, glyphs) = text_of(&state.nodes[0]);
        assert!((glyphs[0].opacity - 0.65).abs() < 1e-9, "amount {amount}");
    }

    // Repeated fades to zero remain equivalent to multiplication, including negative choice.
    let two_fades = r#""text":"a","animate":[{"animator":[{"range":"char","amount":0.5}],"opacity":0},{"animator":[{"range":"char","amount":0.5}],"opacity":0}]"#;
    let state = frame(two_fades, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert!((glyphs[0].opacity - 0.25).abs() < 1e-9);

    let negated_fade = r#""text":"a","animate":[{"animator":[{"range":"char","amount":0.5}],"opacity":0},{"animator":[{"range":"char","amount":-0.5}],"opacity":0}]"#;
    let state = frame(negated_fade, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert!((glyphs[0].opacity - 0.75).abs() < 1e-9);
}

#[test]
fn later_fill_and_stroke_opacity_animators_blend_from_the_current_ink_opacity() {
    let keys = r##""text":"ab","fill":"#000000","style":{"stroke":"#000000","stroke-width":2},"animate":[{"animator":[{"range":"char"}],"fill-opacity":0,"stroke-opacity":0},{"animator":[{"range":"char","end":0.5}],"fill-opacity":1},{"animator":[{"range":"char","start":0.5}],"stroke-opacity":0.5},{"animator":[],"fill":"#FFFFFF"}]"##;
    let state = frame(keys, 0.0);
    let (_, glyphs) = text_of(&state.nodes[0]);
    assert_eq!(glyphs[0].fill, [1.0, 1.0, 1.0, 1.0]);
    assert_eq!(glyphs[0].stroke[3], 0.0);
    assert_eq!(glyphs[0].opacity, 1.0);
    assert_eq!(glyphs[1].fill, [1.0, 1.0, 1.0, 0.0]);
    assert!((glyphs[1].stroke[3] - 0.5).abs() < 1e-9);
    assert_eq!(glyphs[1].opacity, 1.0);
}

#[test]
fn the_colours_of_a_gradient_move() {
    let keys = r##""text":"a","style":{"gradient":{"stops":["#000000","#FFFFFF"]}},
        "animate":[{"gradient":[
            {"stop":"#FF0000","offset":0,"anim":{"offset":"0 -> 0.5 @0-1s"}},
            {"stop":"#000000","offset":0.25,"opacity":0.5}
        ]}]"##;
    let stops = |at: f64| {
        let state = frame(keys, at);
        let (text, glyphs) = text_of(&state.nodes[0]);
        assert!(glyphs.is_empty(), "no glyph is moved");
        text.content.whole.gradient.clone().unwrap().stops
    };
    let (red, half) = ([1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.0, 0.5]);
    assert_eq!(stops(0.0), [(0.0, red), (0.25, half)]);
    // In the order they lie in at each frame.
    assert_eq!(stops(10.0), [(0.25, half), (0.5, red)]);
}

#[test]
fn a_changed_character_is_capitalised_in_its_language() {
    let to_i = r#"{"animator":[{"range":"char"}],"char-value":105}"#;
    for (style, capital) in [
        (r#""caps":"all""#, 'I'),
        (r#""caps":"all","lang":"tr""#, 'İ'),
    ] {
        let (node, glyphs) = changed("a", style, to_i);
        assert_eq!(shown_ids(&node, &glyphs), [glyph_of(&node, capital)]);
    }
}
