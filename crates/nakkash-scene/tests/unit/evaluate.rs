//! Unit tests for `src/evaluate.rs`.

use super::*;
use nakkash_format::property::Prop;
use rstest::rstest;

/// A node's opacity.
fn opacity(n: &NodeState) -> f64 {
    n.number(Prop::OPACITY)
}

/// A node's position on one axis.
fn x(n: &NodeState) -> f64 {
    n.point(Prop::POSITION)[0]
}

fn y(n: &NodeState) -> f64 {
    n.point(Prop::POSITION)[1]
}

fn graph(json: &str) -> SceneGraph {
    crate::compile(
        nakkash_format::parse_document(json).unwrap().scene(),
        &mut nakkash_text::Typesetter::new(nakkash_text::FontSet::builtin()),
    )
    .unwrap()
}

/// A 100x100 rect centred at y=700 with a linear 12-frame entrance from frame 15.
const LIN: &str = r#"{"nakkash":1,"dur":"2s","layers":[{"id":"c","rect":"100x100","at":"center 700","in":"fade-up 60px 12f linear @15f"}]}"#;

/// Hidden and offset before the entrance, interpolated during it, then settled.
#[rstest]
#[case::before_the_entrance(0.0, 0.0, 760.0)]
#[case::during_the_entrance(21.0, 0.5, 730.0)]
#[case::at_the_end(27.0, 1.0, 700.0)]
#[case::after_the_end(59.0, 1.0, 700.0)]
#[case::long_after_the_end(1000.0, 1.0, 700.0)]
fn entrance_opacity_and_y(#[case] frame: f64, #[case] want_opacity: f64, #[case] want_y: f64) {
    let n = &evaluate(&graph(LIN), frame).nodes[0];
    assert_eq!((opacity(n), y(n)), (want_opacity, want_y));
}

#[test]
fn the_box_moves_with_the_entrance() {
    let n = &evaluate(&graph(LIN), 21.0).nodes[0];
    assert_eq!(
        (n.top(), n.bottom(), n.left(), n.right()),
        (680.0, 780.0, 910.0, 1010.0)
    );
}

#[test]
fn layers_without_entrance_are_always_visible() {
    let g = graph(r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"10x10"}]}"#);
    assert_eq!(opacity(&evaluate(&g, 0.0).nodes[0]), 1.0);
}

#[test]
fn zero_duration_jumps_at_its_start_frame() {
    let g = graph(
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"10x10","in":"fade 0f @5f"}]}"#,
    );
    assert_eq!(opacity(&evaluate(&g, 4.9).nodes[0]), 0.0);
    assert_eq!(opacity(&evaluate(&g, 5.0).nodes[0]), 1.0);
}

#[test]
fn sub_frame_times_are_supported() {
    assert!((opacity(&evaluate(&graph(LIN), 15.6).nodes[0]) - 0.05).abs() < 1e-9);
}

#[test]
fn records_the_evaluated_frame_and_keeps_paint_order() {
    let g = graph(
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"10x10"},{"id":"b","rect":"20x20"}]}"#,
    );
    let s = evaluate(&g, 3.5);
    assert_eq!(s.frame, 3.5);
    let ids: Vec<_> = s.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["a", "b"]);
}

#[test]
fn an_overshooting_curve_moves_past_the_target_but_opacity_stays_at_one() {
    let json = r#"{"nakkash":1,"dur":"2s","layers":[{"id":"c","rect":"100x100","at":"center 700","in":"fade-up 60px 12f cubic(.3,0,.3,1.6) @0f"}]}"#;
    let g = graph(json);
    let past = (1..12)
        .map(|f| evaluate(&g, f as f64).nodes[0].clone())
        .find(|n| y(n) < 700.0)
        .expect("the curve overshoots above its resting place");
    assert_eq!(opacity(&past), 1.0);
    assert_eq!(y(&evaluate(&g, 12.0).nodes[0]), 700.0);
}

/// A 100x100 rect centred at (500, 400), with the preset under test.
fn preset(name: &str) -> SceneGraph {
    graph(&format!(
        r#"{{"nakkash":1,"dur":"2s","layers":[{{"id":"c","rect":"100x100","at":"500 400","in":"{name} 10f linear @0f"}}]}}"#
    ))
}

#[test]
fn pop_scales_up_while_fading_in() {
    let g = preset("pop");
    let n = &evaluate(&g, 5.0).nodes[0];
    assert!((opacity(n) - 0.5).abs() < 1e-9);
    assert!((n.point(Prop::SCALE)[0] - 0.8).abs() < 1e-9);
    // Position and rotation are untouched.
    assert_eq!((x(n), y(n), n.number(Prop::ROTATE)), (500.0, 400.0, 0.0));
    let done = &evaluate(&g, 10.0).nodes[0];
    assert_eq!((opacity(done), done.point(Prop::SCALE)), (1.0, [1.0, 1.0]));
}

#[test]
fn spin_in_rotates_while_fading_in() {
    let g = preset("spin-in");
    let n = &evaluate(&g, 5.0).nodes[0];
    assert!((opacity(n) - 0.5).abs() < 1e-9);
    assert!((n.number(Prop::ROTATE) + 45.0).abs() < 1e-9);
    assert_eq!(evaluate(&g, 10.0).nodes[0].number(Prop::ROTATE), 0.0);
}

#[test]
fn opacity_is_clamped_while_y_overshoots_on_the_same_curve() {
    let g = graph(
        r#"{"nakkash":1,"dur":"2s","layers":[{"id":"c","rect":"100x100","at":"center 700","in":"fade-up 60px 12f cubic(.3,0,.3,1.6) @0f"}]}"#,
    );
    let mut y_past = false;
    for f in 0..=12 {
        let n = &evaluate(&g, f as f64).nodes[0];
        assert!((0.0..=1.0).contains(&opacity(n)), "frame {f}");
        y_past |= y(n) < 700.0;
    }
    assert!(y_past, "y springs past its resting place");
}

#[test]
fn values_are_parallel_to_the_registry() {
    let n = &evaluate(&graph(LIN), 0.0).nodes[0];
    assert_eq!(n.values.len(), nakkash_format::property::PROPERTIES.len());
}

/// Where the node's own point `(px, py)` lands on the canvas.
fn canvas(n: &NodeState, px: f64, py: f64) -> (f64, f64) {
    let p = n.transform * kurbo::Point::new(px, py);
    ((p.x * 1e6).round() / 1e6, (p.y * 1e6).round() / 1e6)
}

#[test]
fn the_anchor_sits_at_the_position_and_the_layer_turns_about_it() {
    let g = graph(
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"100x50","at":"500 300","anchor":[0,0],"rotate":90,"scale":[2,1]}]}"#,
    );
    let n = &evaluate(&g, 0.0).nodes[0];
    // The top-left corner is the anchor; x is doubled, then a clockwise quarter turn.
    assert_eq!(canvas(n, 0.0, 0.0), (500.0, 300.0));
    assert_eq!(canvas(n, 100.0, 0.0), (500.0, 500.0));
    assert_eq!(canvas(n, 0.0, 50.0), (450.0, 300.0));
}

#[test]
fn a_child_moves_turns_and_scales_with_its_parent() {
    let g = graph(
        r#"{"nakkash":1,"fps":10,"dur":"1s","layers":[
        {"id":"label","rect":"10x10","at":"20 0","parent":"card"},
        {"id":"card","rect":"100x100","at":"500 500","anchor":[0,0],"scale":2,"opacity":0.5,
         "anim":{"rotate":"0 -> 90 @0-10f"}}]}"#,
    );
    let s = evaluate(&g, 10.0);
    let label = &s.nodes[0];
    // The label's centre (5, 5 of its box) is at (20, 0) in the card, scaled 2x and turned 90°.
    assert_eq!(canvas(label, 5.0, 5.0), (500.0, 540.0));
    // Opacity is not inherited.
    assert_eq!(opacity(label), 1.0);
    assert_eq!(
        canvas(label, 5.0, 5.0),
        canvas(&evaluate(&g, 10.0).nodes[0], 5.0, 5.0)
    );
}

#[test]
fn a_layer_shows_only_in_its_span() {
    let g = graph(
        r#"{"nakkash":1,"fps":10,"dur":"2s","layers":[{"id":"a","rect":"10x10","span":"5-15f"}]}"#,
    );
    let shown = |f| evaluate(&g, f).nodes[0].shown;
    assert_eq!(
        (shown(4.9), shown(5.0), shown(14.9), shown(15.0)),
        (false, true, true, false)
    );
}

#[test]
fn a_span_written_in_seconds_starts_on_its_frame() {
    // Frame 15 at 29.97 is 0.5005005…s, written to six decimals past it.
    let g = graph(
        r#"{"nakkash":1,"fps":29.970001,"dur":"2s","layers":[{"id":"a","rect":"10x10","span":"0.500501s-0.734067s"}]}"#,
    );
    let shown = |f| evaluate(&g, f).nodes[0].shown;
    assert_eq!(
        (shown(14.0), shown(15.0), shown(21.0), shown(22.0)),
        (false, true, true, false)
    );
}

#[test]
fn keys_run_on_the_layers_own_time() {
    let g = graph(
        r#"{"nakkash":1,"fps":10,"dur":"5s","layers":[{"id":"a","rect":"10x10","offset":"1s","stretch":2,
        "anim":{"opacity":"0 -> 1 @0-10f"}}]}"#,
    );
    let at = |f| opacity(&evaluate(&g, f).nodes[0]);
    // Its frame 0 is the scene's frame 10, and it runs at half speed.
    assert_eq!(at(10.0), 0.0);
    assert_eq!(at(20.0), 0.5);
    assert_eq!(at(30.0), 1.0);
}

/// A 25 fps scene drawing composition `card` (10 fps, 2 s, 400x200) from
/// layer `c`, which starts at frame 25 at half speed; inside, `dot` fades in
/// over the card's first second.
const COMP: &str = r##"{"nakkash":1,"dur":"10s","fps":25,
  "comps":{"card":{"size":"400x200","fps":10,"dur":"2s","bg":"#102030","layers":[
    {"id":"dot","rect":"10x10","anim":{"opacity":"0 -> 1 @0-10f"}}]}},
  "layers":[{"id":"c","comp":"card","offset":"25f","stretch":2,"hidden":false}]}"##;

fn inner(state: &FrameState) -> Option<&FrameState> {
    match &state.nodes[0].content {
        ContentState::Comp(0, inner) => inner.as_deref(),
        other => panic!("not the card: {other:?}"),
    }
}

#[test]
fn a_composition_drawn_from_another_rate_is_on_its_own_frames() {
    // At frame 5 of a 30 fps list, a layer stretched to 0.8 and remapped
    // over 1.083333s shows 0.208333…s of a 24 fps composition: by rates
    // alone 4.999999999999999 of its frames, before a hold key on frame 5.
    let g = graph(
        r#"{"nakkash":1,"fps":30,"dur":"2s",
        "comps":{"card":{"size":"10x10","fps":24,"dur":"1.125s","layers":[
          {"id":"dot","rect":"10x10","anim":{"opacity":[
            {"t":"0.166667s","v":0,"curve":"hold"},{"t":"0.208333s","v":1,"curve":"hold"},{"t":"0.25s","v":0}]}}]}},
        "layers":[{"id":"c","comp":"card","stretch":0.8,
          "anim":{"remap":[{"t":"0s","v":0,"curve":"linear"},{"t":"1.083333s","v":1.083333}]}}]}"#,
    );
    let state = evaluate(&g, 5.0);
    let card = inner(&state).expect("the card is drawn");
    assert_eq!(opacity(&card.nodes[0]), 1.0);
}

#[rstest]
// Before its offset the card's time is negative: nothing shows.
#[case::before_the_offset(10.0, None)]
// 25 frames in at half speed is half a second of the card's time: frame 5.
#[case::half_way_through_the_fade(50.0, Some(0.5))]
#[case::faded_in(100.0, Some(1.0))]
// The card lasts 2 s, which at half speed ends 4 s past the offset.
#[case::past_the_card(25.0 + 100.0, None)]
fn a_comp_runs_on_its_layer_clock(#[case] frame: f64, #[case] dot_opacity: Option<f64>) {
    let graph = graph(COMP);
    let state = evaluate(&graph, frame);
    assert_eq!(state.nodes[0].shown, dot_opacity.is_some());
    assert_eq!(inner(&state).map(|s| opacity(&s.nodes[0])), dot_opacity);
}

#[test]
fn a_comp_compiles_its_canvas_and_the_layer_box() {
    let graph = graph(COMP);
    let card = &graph.comps[0];
    assert_eq!(
        (card.id.as_str(), card.width, card.height),
        ("card", 400.0, 200.0)
    );
    assert_eq!((card.fps, card.duration_frames), (10.0, 20.0));
    assert_eq!(card.background[3], 1.0);
    assert_eq!(graph.root.nodes[0].content, NodeContent::Comp(0));
    // The layer's box is the card, centred on the canvas.
    let state = evaluate(&graph, 50.0);
    assert_eq!(
        (
            state.nodes[0].own_box.width(),
            state.nodes[0].own_box.height()
        ),
        (400.0, 200.0)
    );
    assert_eq!(state.nodes[0].bounds().x0, (1920.0 - 400.0) / 2.0);
    assert_eq!(evaluate_comp(&graph, 0, 5.0).nodes[0].id, "dot");
}

#[test]
fn a_hidden_comp_is_not_evaluated_inside() {
    let graph = graph(&COMP.replace(r#""hidden":false"#, r#""hidden":true"#));
    let state = evaluate(&graph, 50.0);
    assert!(state.nodes[0].shown && !state.nodes[0].visible());
    assert!(inner(&state).is_none());
}

#[test]
fn effects_are_evaluated_on_the_layer_clock() {
    let graph = graph(
        r##"{"nakkash":1,"dur":"1s","fps":10,"layers":[{"id":"a","rect":"10x10","offset":"5f",
          "fx":[{"fill":"#FF0000","anim":{"opacity":"0 -> 1 @0-10f"}},{"fill":"#000000","hidden":true}]}]}"##,
    );
    let state = evaluate(&graph, 10.0);
    let fx = &state.nodes[0].fx;
    assert_eq!(fx.len(), 1);
    assert_eq!(
        fx[0].number(nakkash_format::item::props::FILL_EFFECT_OPACITY),
        0.5
    );
}

/// A layer's finish ([D99]) is evaluated as its effects are, on its own
/// clock, with its hidden items left out; the renderer reads it there.
///
/// [D99]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D099-layer-finishes-draw-where-the-layer-lands.md
#[test]
fn finishes_are_evaluated_on_the_layer_clock() {
    use nakkash_format::item::props::{
        OVERLAY_COLOR, SHADOW_DISTANCE, SHADOW_OPACITY, SHADOW_SIZE,
    };
    let graph = graph(
        r##"{"nakkash":1,"dur":"1s","fps":10,"layers":[{"id":"a","rect":"10x10","offset":"5f",
          "finish":[{"overlay":"#00FFFF","hidden":true},
                    {"shadow":12,"size":24,"knockout":"off","anim":{"opacity":"0 -> 1 @0-10f"}}]}]}"##,
    );
    let state = evaluate(&graph, 10.0);
    let finish = &state.nodes[0].finish;
    assert_eq!(finish.len(), 1, "the hidden overlay is left out");
    assert_eq!(finish[0].kind.name, "shadow");
    assert_eq!(finish[0].number(SHADOW_OPACITY), 0.5);
    assert_eq!(finish[0].number(SHADOW_DISTANCE), 12.0);
    assert_eq!(finish[0].number(SHADOW_SIZE), 24.0);
    assert_eq!(
        (finish[0].setting("mode"), finish[0].setting("knockout")),
        ("multiply", "off")
    );
    let shown = graph_of_overlay();
    assert_eq!(
        evaluate(&shown, 0.0).nodes[0].finish[0].color(OVERLAY_COLOR),
        [0.0, 1.0, 1.0, 1.0]
    );
}

/// A one-layer scene whose finish is a shown overlay.
fn graph_of_overlay() -> SceneGraph {
    graph(
        r##"{"nakkash":1,"dur":"1s","layers":[{"id":"a","text":"Hi","finish":[{"overlay":"#00FFFF"}]}]}"##,
    )
}

/// A layer without a finish compiles and evaluates as before: no item
/// state is made for it, and the rest of its state is the same with an
/// empty `finish` written.
#[test]
fn a_layer_without_a_finish_evaluates_as_one_with_an_empty_finish() {
    let without = graph(r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"10x10"}]}"#);
    let empty =
        graph(r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"10x10","finish":[]}]}"#);
    assert_eq!(without, empty);
    let state = evaluate(&without, 0.0);
    assert!(state.nodes[0].finish.is_empty());
    assert_eq!(state, evaluate(&empty, 0.0));
}

#[test]
fn masks_are_evaluated_on_the_layer_clock() {
    use nakkash_format::item::props::{MASK_FEATHER, MASK_OPACITY};
    let graph = graph(
        r##"{"nakkash":1,"dur":"1s","fps":10,"layers":[{"id":"a","rect":"10x10","offset":"5f",
          "mask":[{"mask":"M0,0 L5,0 L5,5 Z","feather":2,"mode":"subtract","anim":{"opacity":"0 -> 1 @0-10f"}},
                  {"mask":"M0,0 L1,0 Z","hidden":true}]}]}"##,
    );
    let state = evaluate(&graph, 10.0);
    let mask = &state.nodes[0].mask;
    assert_eq!(mask.len(), 1);
    assert_eq!(mask[0].number(MASK_OPACITY), 0.5);
    assert_eq!(mask[0].point(MASK_FEATHER), [2.0, 2.0]);
    assert_eq!(mask[0].setting("mode"), "subtract");
}

#[test]
fn pivots_draw_nothing_and_children_follow_them() {
    let graph = graph(
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"p","pivot":true,"at":"100 100","rotate":90},
          {"id":"k","rect":"10x10","parent":"p","at":"20 0"}]}"#,
    );
    let state = evaluate(&graph, 0.0);
    assert_eq!(state.nodes[0].content, ContentState::Pivot);
    assert_eq!(state.nodes[0].local_bounds, Rect::ZERO);
    let child = state.nodes[1].bounds();
    // 20 px along the pivot's x axis, which points down after a quarter turn.
    assert_eq!((child.center().x, child.center().y), (100.0, 120.0));
}

#[test]
fn a_move_from_rest_follows_the_layer_where_layout_puts_it() {
    // The child rests on `at` in its parent's box; the text's rest is its
    // measured box's place; the item's is the value it sets.
    let g = graph(
        r##"{"nakkash":1,"dur":"2s","fps":10,"layers":[
        {"id":"p","rect":"400x200","at":"300 300"},
        {"id":"c","rect":"20x20","parent":"p","at":"380 180","anim":{"y":"rest+60 -> rest @0-10f","scale":"rest*0.5 -> rest @0-10f"}},
        {"id":"t","text":"Hi","at":"200 100","anim":{"position":[{"t":0,"v":"rest-10,40"},{"t":10,"v":"rest"}]}},
        {"id":"s","shapes":[{"rect":[30,10],"anim":{"width":"rest*2 -> rest @0-10f"}},{"fill":"#FFFFFF"}]}]}"##,
    );
    let at = |frame| evaluate(&g, frame);
    let (start, end) = (at(0.0), at(10.0));
    assert_eq!(y(&start.nodes[1]) - y(&end.nodes[1]), 60.0);
    assert_eq!(start.nodes[1].point(Prop::SCALE), [0.5, 0.5]);
    assert_eq!(end.nodes[1].point(Prop::SCALE), [1.0, 1.0]);
    let (t0, t1) = (
        start.nodes[2].point(Prop::POSITION),
        end.nodes[2].point(Prop::POSITION),
    );
    assert_eq!([t1[0] - t0[0], t1[1] - t0[1]], [10.0, 40.0]);
    let width = |state: &FrameState| match &state.nodes[3].content {
        ContentState::Shapes(draws) => kurbo::Shape::bounding_box(&draws[0].outline).width(),
        other => panic!("not shapes: {other:?}"),
    };
    assert_eq!((width(&start), width(&end)), (60.0, 30.0));
    // Moving the parent's anchor point moves the whole motion with it.
    let moved = graph(
        r##"{"nakkash":1,"dur":"2s","fps":10,"layers":[
        {"id":"p","rect":"400x200","at":"300 300"},
        {"id":"c","rect":"20x20","parent":"p","at":"20 20","anim":{"y":"rest+60 -> rest @0-10f"}}]}"##,
    );
    let shift = y(&evaluate(&moved, 0.0).nodes[1]) - y(&evaluate(&moved, 10.0).nodes[1]);
    assert_eq!(shift, 60.0);
    assert_ne!(y(&evaluate(&moved, 10.0).nodes[1]), y(&end.nodes[1]));
}

/// `card` of [`COMP`] drawn by a layer that remaps its time with `remap`.
fn remapped(remap: &str) -> SceneGraph {
    graph(&format!(
        r##"{{"nakkash":1,"dur":"10s","fps":25,
  "comps":{{"card":{{"size":"400x200","fps":10,"dur":"2s","layers":[
    {{"id":"dot","rect":"10x10","anim":{{"opacity":"0 -> 1 @0-10f"}}}}]}}}},
  "layers":[{{"id":"c","comp":"card",{remap}}}]}}"##
    ))
}

#[rstest]
// It runs the card backwards, from its second 1 to its start, over 2 s.
#[case::at_the_cards_second_1(0.0, Some(1.0))]
#[case::half_way_back(25.0, Some(0.5))]
#[case::at_the_cards_start(50.0, Some(0.0))]
fn a_comp_shows_the_time_its_layer_remaps_to(#[case] frame: f64, #[case] dot: Option<f64>) {
    let graph = remapped(r#""anim":{"remap":"1 -> 0 @0-50f"}"#);
    assert!(graph.root.nodes[0].timing.remaps);
    let state = evaluate(&graph, frame);
    assert_eq!(inner(&state).map(|s| opacity(&s.nodes[0])), dot);
}

#[test]
fn a_still_remap_holds_one_moment_and_one_past_the_end_shows_nothing() {
    let held = remapped(r#""remap":0.5"#);
    for frame in [0.0, 100.0, 200.0] {
        assert_eq!(
            inner(&evaluate(&held, frame)).map(|s| opacity(&s.nodes[0])),
            Some(0.5)
        );
    }
    // The card lasts 2 s: a remap past it, or before its start, shows nothing.
    for remap in ["2.5", "-0.5"] {
        let state = evaluate(&remapped(&format!(r#""remap":{remap}"#)), 0.0);
        assert!(!state.nodes[0].shown, "remap {remap}");
    }
}

/// A remap to the card's very end, 2 s, draws the card at its end, as
/// After Effects does: a layer whose span runs past the end shows there,
/// one that ends there and one without a span (which lasts as long as its
/// composition) do not. Its own time cannot reach the end: an unremapped
/// card shows nothing once its layer's time is 2 s.
#[test]
fn a_remap_to_the_end_draws_the_layers_that_run_past_it() {
    let card = |remap: &str| {
        graph(&format!(
            r##"{{"nakkash":1,"dur":"10s","fps":25,
  "comps":{{"card":{{"size":"400x200","fps":10,"dur":"2s","layers":[
    {{"id":"past","rect":"10x10","span":"0s-2.5s"}},
    {{"id":"ends","rect":"10x10","span":"1s-2s"}},
    {{"id":"whole","rect":"10x10"}}]}}}},
  "layers":[{{"id":"c","comp":"card",{remap}}}]}}"##
        ))
    };
    let state = evaluate(&card(r#""remap":2"#), 0.0);
    assert!(state.nodes[0].shown);
    let shown: Vec<bool> = inner(&state)
        .expect("the card is drawn at its end")
        .nodes
        .iter()
        .map(|n| n.shown)
        .collect();
    assert_eq!(shown, [true, false, false]);
    // A hair before the end, every layer still shows.
    let state = evaluate(&card(r#""remap":1.99"#), 0.0);
    let shown: Vec<bool> = inner(&state)
        .unwrap()
        .nodes
        .iter()
        .map(|n| n.shown)
        .collect();
    assert_eq!(shown, [true, true, true]);
    // Played by its own time, the card ends with its 2 s.
    let own = card(r#""span":"0s-5s""#);
    assert!(evaluate(&own, 49.0).nodes[0].shown);
    assert!(!evaluate(&own, 50.0).nodes[0].shown);
}

#[test]
fn a_layer_without_remap_plays_its_own_time() {
    let graph = graph(COMP);
    assert!(!graph.root.nodes[0].timing.remaps);
}

/// The words a text node shows.
fn words(n: &NodeState) -> &Arc<crate::TextNode> {
    match &n.content {
        ContentState::Text { text, .. } => text,
        other => panic!("not text: {other:?}"),
    }
}

/// A 30 fps text counter keyed "10" at frame 0, "47" at 5 and "93" at
/// 10, its x held at 0 until frame 5, then 100 moving to 200 by frame 15.
const COUNTER: &str = r#"{"nakkash":1,"fps":30,"dur":"20f","layers":[{"id":"n","text":"10",
  "anim":{"text":[[0,"10"],[5,"47"],[10,"93"]],"x":[[0,0,"hold"],[5,100],[15,200]]}}]}"#;

/// A moment of the shutter around a frame shows the frame's keyed words,
/// on either side of a key: keyed words change by jumps, which motion blur
/// does not blend (one-file finding 9).
#[rstest]
#[case::before_the_key(4.875, 5.0)]
#[case::after_the_key(5.125, 5.0)]
#[case::around_a_frame_before_the_key(5.1, 4.9)]
fn a_moment_shows_the_frames_keyed_words(#[case] frame: f64, #[case] anchor: f64) {
    let g = graph(COUNTER);
    let moment = evaluate_at(&g, Moment { frame, anchor });
    let at_anchor = evaluate(&g, anchor);
    assert!(Arc::ptr_eq(
        words(&moment.nodes[0]),
        words(&at_anchor.nodes[0])
    ));
    // The moment's own time still holds for what moves.
    assert_eq!(moment.frame, frame);
}

/// A held value does not cross its jump inside the shutter, and a value
/// that moves still moves.
#[rstest]
#[case::held_before_its_jump(5.1, 4.9, 0.0)]
#[case::after_its_jump(4.9, 5.1, 100.0)]
#[case::moving(10.25, 10.0, 152.5)]
fn a_moment_keeps_a_held_value_on_the_frames_side(
    #[case] frame: f64,
    #[case] anchor: f64,
    #[case] want: f64,
) {
    let g = graph(COUNTER);
    let n = &evaluate_at(&g, Moment { frame, anchor }).nodes[0];
    assert!((x(n) - want).abs() < 1e-9, "x {}", x(n));
}

/// A frame is a moment around itself.
#[test]
fn a_frame_is_its_own_moment() {
    let g = graph(COUNTER);
    for frame in [0.0, 4.5, 5.0, 12.25] {
        assert_eq!(evaluate_at(&g, Moment::at(frame)), evaluate(&g, frame));
    }
}

/// A clip's frames change by jumps: a moment shows the clip at the frame's
/// time, while the layer still moves (a remapped clip too).
#[rstest]
#[case::its_own_time(r#""video":"clip.mp4""#, 0.4)]
#[case::remapped(r#""video":"clip.mp4","anim":{"remap":"0 -> 2 @0-20f"}"#, 0.4)]
fn a_moment_shows_the_frames_frame_of_a_clip(#[case] video: &str, #[case] seconds: f64) {
    let g = graph(&format!(
        r#"{{"nakkash":1,"fps":10,"dur":"2s","layers":[{{"id":"v","box":[40,30],{video}}}]}}"#
    ));
    let n = &evaluate_at(
        &g,
        Moment {
            frame: 4.25,
            anchor: 4.0,
        },
    )
    .nodes[0];
    match &n.content {
        ContentState::Video { seconds: shown, .. } => assert!((shown - seconds).abs() < 1e-9),
        other => panic!("not a video: {other:?}"),
    }
}

/// A canvas with a node alone at a moment: a 3D camera on a moving rig, a
/// chain of parents with a held key and a step, a composition shown twice
/// (once hidden and read as a matte), and a corner pin resting on pivots
/// that move with their own parent.
const ALONE: &str = r#"{"nakkash":1,"size":"800x600","fps":24,"dur":"2s",
  "comps":{"inner":{"size":"200x100","dur":"2s","layers":[
    {"id":"dot","rect":"20x20","anim":{"x":"0 -> 180 @0-40f"}},
    {"id":"cam","camera":true,"position":[100,50],"z":-300,"anim":{"x":"80 -> 120 @0-48f"}},
    {"id":"tilt","rect":"60x40","3d":true,"anim":{"rotate-y":"0 -> 60 @0-30f"}}]}},
  "layers":[
    {"id":"rig","pivot":true,"anim":{"x":"0 -> 300 @0-24f","y":[["0f",0,"hold"],["10f",80]]}},
    {"id":"arm","pivot":true,"parent":"rig","anim":{"rotate":[["0f",0,"hold"],["20f",90]]}},
    {"id":"card","rect":"120x80","parent":"arm","mblur":true,
     "anim":{"opacity":"1 -> 0 @30-40f","scale":"1 -> 1.5 @0-12f"}},
    {"id":"shown","comp":"inner","at":"center center","mblur":true,"anim":{"x":"100 -> 600 @0-48f"}},
    {"id":"read","comp":"inner","hidden":true,"at":"center center"},
    {"id":"masked","rect":"200x200","matte":"read","mblur":true},
    {"id":"screen-tl","pivot":true,"parent":"rig","position":[200,100]},
    {"id":"screen-tr","pivot":true,"parent":"rig","position":[420,120]},
    {"id":"screen-br","pivot":true,"parent":"rig","position":[400,380]},
    {"id":"screen-bl","pivot":true,"parent":"rig","position":[190,350]},
    {"id":"ui","rect":"120x240","at":"60 120","mblur":true,"anim":{"rotate":"0 -> 20 @0-48f"},
     "fx":[{"corner-pin":[0,0],"pivots":"screen","bottom-right":[3,-2]}]}]}"#;

/// Moments of shutters around frames, before, inside and past keys and
/// spans: whole frames, and moments whose anchor is another frame.
const MOMENTS: [(f64, f64); 7] = [
    (0.0, 0.0),
    (9.75, 10.0),
    (10.25, 10.0),
    (19.875, 20.0),
    (24.0, 24.0),
    (35.5, 35.0),
    (47.9, 48.0),
];

/// Every node of every canvas of `g`, evaluated alone at each of
/// `MOMENTS` with [`Need::Draw`], is its canvas's whole evaluation's
/// node, bit for bit, and so is the view; with [`Need::Place`] it is too,
/// but that a composition node's own composition is left out.
fn alone_matches_whole(g: &SceneGraph) {
    // `Debug` writes every float in full, and tells -0 from 0.
    let bits = |value: &dyn std::fmt::Debug| format!("{value:?}");
    let canvases = std::iter::once(None).chain((0..g.comps.len()).map(Some));
    for comp in canvases {
        for (frame, anchor) in MOMENTS {
            let moment = Moment { frame, anchor };
            let whole = match comp {
                None => evaluate_at(g, moment),
                Some(index) => evaluate_comp_at(g, index, moment),
            };
            for (i, want) in whole.nodes.iter().enumerate() {
                let drawn = evaluate_node_at(g, comp, moment, i, Need::Draw);
                let at = format!("{comp:?} node {} at {moment:?}", want.id);
                assert_eq!(bits(&drawn.node), bits(want), "{at}");
                assert_eq!(bits(&drawn.view), bits(&whole.view), "{at}");
                let placed = evaluate_node_at(g, comp, moment, i, Need::Place);
                let mut want = want.clone();
                if let ContentState::Comp(_, inner) = &mut want.content {
                    *inner = None;
                }
                assert_eq!(bits(&placed.node), bits(&want), "{at}, placed");
                assert_eq!(bits(&placed.view), bits(&whole.view), "{at}, placed");
            }
        }
    }
}

#[test]
fn a_node_alone_at_a_moment_is_the_whole_canvas_node() {
    alone_matches_whole(&graph(ALONE));
}

/// The shipped examples with motion blur, corner pins, cameras and
/// compositions, every node of every canvas.
#[rstest]
#[case::screen_pin(include_str!("../../../../examples/advanced/screen-pin.json"))]
#[case::camera_depth(include_str!("../../../../examples/advanced/camera-depth.json"))]
#[case::ui_reveal(include_str!("../../../../examples/advanced/ui-reveal.json"))]
#[case::social(include_str!("../../../../examples/social-916.json"))]
#[case::title_card(include_str!("../../../../examples/title-card.json"))]
fn a_node_alone_matches_the_examples(#[case] json: &str) {
    alone_matches_whole(&graph(json));
}

/// A node placed alone leaves its composition unevaluated, and one drawn
/// alone evaluates it as the whole canvas does; a hidden composition read
/// as a matte is evaluated, as the whole canvas evaluates it.
#[test]
fn only_a_drawn_composition_node_evaluates_its_composition() {
    let g = graph(ALONE);
    let index = |id: &str| g.root.nodes.iter().position(|n| n.id == id).unwrap();
    let moment = Moment {
        frame: 12.25,
        anchor: 12.0,
    };
    for id in ["shown", "read"] {
        let i = index(id);
        let drawn = evaluate_node_at(&g, None, moment, i, Need::Draw);
        assert!(
            matches!(drawn.node.content, ContentState::Comp(0, Some(_))),
            "{id}"
        );
        let placed = evaluate_node_at(&g, None, moment, i, Need::Place);
        assert!(
            matches!(placed.node.content, ContentState::Comp(0, None)),
            "{id}"
        );
    }
}

/// A pin evaluated alone rests on where its pivots land then, as their
/// parent moves them, and is the whole canvas's pin.
#[test]
fn a_pin_alone_rests_on_its_moving_pivots() {
    let g = graph(ALONE);
    let ui = g.root.nodes.iter().position(|n| n.id == "ui").unwrap();
    let pins = |frame: f64| {
        let moment = Moment {
            frame,
            anchor: frame,
        };
        let alone = evaluate_node_at(&g, None, moment, ui, Need::Place)
            .node
            .pins;
        assert_eq!(alone, evaluate_at(&g, moment).nodes[ui].pins);
        alone
    };
    let (at_start, later) = (pins(0.0), pins(12.0));
    assert_eq!((at_start.len(), later.len()), (1, 1));
    assert_ne!(at_start[0].to, later[0].to, "the rig moves the pivots");
}

/// The angle in degrees a flat node's X axis points at on the canvas.
fn heading_of(n: &NodeState) -> f64 {
    let [a, b, ..] = n.transform.as_coeffs();
    (b.atan2(a).to_degrees() * 1e6).round() / 1e6
}

/// A flat layer moving from `100,100` to `300,300` over frames 10 to 20,
/// turning along its path, with its own `rotate`.
fn along(rotate: f64) -> SceneGraph {
    graph(&format!(
        r#"{{"nakkash":1,"dur":"2s","layers":[{{"id":"a","rect":"40x10","auto-orient":"path","rotate":{rotate},
        "anim":{{"position":"100,100 -> 300,300 @10-20f linear"}}}}]}}"#
    ))
}

/// Issue 421: a flat layer turns its X axis along its path, its own
/// rotation on top; before the path starts and after it ends it keeps the
/// way the path leaves and arrives.
#[rstest]
#[case::moving(15.0, 0.0, 45.0)]
#[case::with_its_rotation(15.0, 30.0, 75.0)]
#[case::before_it_moves(2.0, 0.0, 45.0)]
#[case::after_it_stops(40.0, 0.0, 45.0)]
fn a_flat_layer_turns_along_its_path(#[case] frame: f64, #[case] rotate: f64, #[case] want: f64) {
    assert_eq!(heading_of(&evaluate(&along(rotate), frame).nodes[0]), want);
}

#[test]
fn a_layer_that_never_moves_does_not_turn_along_its_path() {
    let g = graph(
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"40x10","at":"100 100","auto-orient":"path","rotate":10}]}"#,
    );
    assert_eq!(heading_of(&evaluate(&g, 5.0).nodes[0]), 10.0);
}

/// The unit Z axis of a 3D node in the composition's space.
fn z_axis(n: &NodeState) -> glam::DVec3 {
    let z = n.space.expect("a 3D node").z_axis.truncate().normalize();
    (z * 1e6).round() / 1e6
}

/// Issue 421: a 3D layer facing the camera turns its Z axis away from the
/// camera, whichever way the camera stands, with no keys; one in front of
/// the camera's middle stays as it is.
#[rstest]
#[case::straight_ahead(400.0, -1000.0, [0.0, 0.0, 1.0])]
#[case::to_the_left(-600.0, 0.0, [1.0, 0.0, 1.0])]
#[case::to_the_right(1400.0, 0.0, [-1.0, 0.0, 1.0])]
fn a_3d_layer_faces_the_camera(#[case] cx: f64, #[case] cz: f64, #[case] want: [f64; 3]) {
    let g = graph(&format!(
        r#"{{"nakkash":1,"size":"800x600","dur":"1s","layers":[
        {{"id":"card","rect":"100x100","3d":true,"at":"400 300","z":1000,"auto-orient":"camera"}},
        {{"id":"cam","camera":true,"position":[{cx},300],"z":{cz}}}]}}"#
    ));
    let state = evaluate(&g, 0.0);
    let want = (glam::DVec3::from(want).normalize() * 1e6).round() / 1e6;
    assert_eq!(z_axis(&state.nodes[0]), want);
}

#[test]
fn a_3d_layer_faces_the_default_camera_and_follows_it_through_a_parent() {
    // No camera: the default one, straight in front of the canvas's
    // middle. The card sits right of the middle, under a parent turned
    // about Y, and still faces the camera in the composition's space.
    let g = graph(
        r#"{"nakkash":1,"size":"800x600","dur":"1s","layers":[
        {"id":"rig","pivot":true,"3d":true,"at":"400 300","rotate-y":30},
        {"id":"card","rect":"100x100","3d":true,"parent":"rig","at":"200 0","z":0,"auto-orient":"camera"}]}"#,
    );
    let state = evaluate(&g, 0.0);
    let card = &state.nodes[1];
    let world = card.space.expect("a 3D node");
    // Its position: where its anchor, the rect's middle, lands.
    let at = world.transform_point3(glam::DVec3::new(50.0, 50.0, 0.0));
    let eye = glam::DVec3::new(400.0, 300.0, -nakkash_format::property::default_zoom(800.0));
    let want = ((at - eye).normalize() * 1e6).round() / 1e6;
    assert_eq!(z_axis(card), want);
}

/// Issue 421: a 3D layer and a camera turning along their path point
/// their Z axis the way they move, in depth too.
#[rstest]
#[case::layer(r#""rect":"100x100","3d":true"#)]
#[case::camera(r#""camera":true"#)]
fn a_3d_node_turns_its_depth_axis_along_its_path(#[case] kind: &str) {
    let g = graph(&format!(
        r#"{{"nakkash":1,"size":"800x600","dur":"1s","layers":[
        {{"id":"n",{kind},"auto-orient":"path","anim":{{"x":"0 -> 100 @0-10f linear","z":"0 -> 100 @0-10f linear"}}}}]}}"#
    ));
    let state = evaluate(&g, 5.0);
    let want = (glam::DVec3::new(1.0, 0.0, 1.0).normalize() * 1e6).round() / 1e6;
    assert_eq!(z_axis(&state.nodes[0]), want);
}

#[test]
fn a_layer_that_does_not_turn_keeps_its_matrix_bit_for_bit() {
    let json = |orient: &str| {
        format!(
            r#"{{"nakkash":1,"size":"800x600","dur":"1s","layers":[
            {{"id":"card","rect":"100x100","3d":true,"at":"300 200","z":50,"rotate-y":20{orient},
              "anim":{{"x":"300 -> 500 @0-10f"}}}},
            {{"id":"flat","rect":"10x10","at":"100 100","rotate":12}}]}}"#
        )
    };
    let off = evaluate(&graph(&json(r#","auto-orient":"off""#)), 4.0);
    let left_out = evaluate(&graph(&json("")), 4.0);
    assert_eq!(off.nodes[0].space, left_out.nodes[0].space);
    assert_eq!(off.nodes[1].transform, left_out.nodes[1].transform);
}

/// A 24 fps scene: `figure`, on twos (`posterize-time` 12), walks right
/// under `rig`, a parent that rises; both move linearly over the second.
const ON_TWOS: &str = r##"{"nakkash":1,"fps":24,"dur":"1s","layers":[
  {"id":"rig","rect":"1x1","at":"0 0","anchor":[0,0],"anim":{"position":"0,0 -> 0,240 @0-24f linear"}},
  {"id":"figure","rect":"10x10","at":"0 0","parent":"rig","anchor":[0,0],
   "anim":{"position":"0,0 -> 240,0 @0-24f linear","opacity":"0 -> 1 @0-24f linear"},
   "fx":[{"posterize-time":12},{"fill":"#FF0000","anim":{"opacity":"0 -> 1 @0-24f linear"}}]}]}"##;

/// A held layer's own transform, values and effects change only on its
/// steps, its parent moves on every frame, and the clock is not among the
/// effects it is drawn with (D134).
#[test]
fn a_held_layer_steps_while_its_parent_moves_on() {
    let g = graph(ON_TWOS);
    let at = |frame: f64| {
        let s = evaluate(&g, frame);
        let figure = &s.nodes[1];
        let fill = figure.fx[0].number(nakkash_format::item::props::FILL_EFFECT_OPACITY);
        (
            canvas(figure, 0.0, 0.0),
            opacity(figure),
            fill,
            figure.fx.len(),
        )
    };
    // Frame 3 is held at frame 2; its parent is at frame 3.
    assert_eq!(at(3.0), ((20.0, 30.0), 2.0 / 24.0, 2.0 / 24.0, 1));
    assert_eq!(at(2.0), ((20.0, 20.0), 2.0 / 24.0, 2.0 / 24.0, 1));
    assert_eq!(at(4.0), ((40.0, 40.0), 4.0 / 24.0, 4.0 / 24.0, 1));
    assert_eq!(evaluate(&g, 3.0).nodes[1].seconds, 2.0 / 24.0);
}

/// Every moment of a motion-blur shutter reads its frame's step, so a held
/// layer does not move over it by itself; its parent moves on.
#[test]
fn a_held_layer_holds_over_the_shutter() {
    let g = graph(ON_TWOS);
    let moment = Moment {
        frame: 3.4,
        anchor: 3.0,
    };
    let figure = &evaluate_at(&g, moment).nodes[1];
    assert_eq!(canvas(figure, 0.0, 0.0), (20.0, 34.0));
    let node = evaluate_node_at(&g, None, moment, 1, Need::Draw).node;
    assert_eq!(canvas(&node, 0.0, 0.0), (20.0, 34.0));
}

/// Without a clock, a layer is evaluated as it was, bit for bit.
#[test]
fn a_layer_without_a_clock_is_unchanged() {
    let held = graph(ON_TWOS);
    let free = graph(&ON_TWOS.replace(r#"{"posterize-time":12},"#, ""));
    assert!(free.root.nodes[1].clock.is_empty());
    assert_eq!(held.root.nodes[1].clock.len(), 1);
    assert_eq!(
        canvas(&evaluate(&free, 3.0).nodes[1], 0.0, 0.0),
        (30.0, 30.0)
    );
    assert_eq!(evaluate(&free, 3.0).nodes[0], evaluate(&held, 3.0).nodes[0]);
}

/// Steps are counted on the canvas's clock, not the layer's: a layer that
/// starts at frame 1 is held on the scene's even frames, as one that starts
/// at 0 is (D134).
#[test]
fn a_held_layer_steps_on_its_canvas_clock() {
    let g = graph(&ON_TWOS.replace(r#""id":"figure","#, r#""id":"figure","offset":"1f","#));
    let at = |frame: f64| canvas(&evaluate(&g, frame).nodes[1], 0.0, 0.0).0;
    // Its own frame is the scene's less one: held at the scene's frame 2,
    // its own 1, on the scene's frames 2 and 3.
    assert_eq!((at(2.0), at(3.0), at(4.0)), (10.0, 10.0, 30.0));
}

/// A room cut from a wide camera (frames 0 to 9) to a top one (10 to 19),
/// with none showing from 20: a ceiling the top camera looks through and a
/// label for the top view alone ([D133]).
const SHOTS: &str = r#"{"nakkash":1,"fps":10,"dur":"3s","layers":[
    {"id":"floor","rect":"400x400","3d":true},
    {"id":"ceiling","rect":"400x400","3d":true,"z":-200,"hidden-from":["top"]},
    {"id":"label","text":"Plan","seen-by":["top"]},
    {"id":"wide","camera":true,"position":[960,540],"z":-900,"span":"0-10f"},
    {"id":"top","camera":true,"position":[960,540],"z":-1400,"span":"10-20f"}]}"#;

#[rstest]
#[case::wide(5.0, (true, true, false))]
#[case::top(15.0, (true, false, true))]
#[case::the_default_view(25.0, (true, true, false))]
fn a_layer_is_seen_through_the_cameras_it_names(
    #[case] frame: f64,
    #[case] floor_ceiling_label: (bool, bool, bool),
) {
    let g = graph(SHOTS);
    let state = evaluate(&g, frame);
    let shown = |i: usize| state.nodes[i].shown;
    assert_eq!((shown(0), shown(1), shown(2)), floor_ceiling_label);
}

#[test]
fn a_node_moment_sees_the_cameras_its_canvas_does() {
    let g = graph(SHOTS);
    for frame in [5.0, 15.0, 25.0] {
        let whole = evaluate(&g, frame);
        for i in 0..3 {
            let alone = crate::evaluate_node_at(&g, None, Moment::at(frame), i, Need::Draw);
            assert_eq!(alone.node.shown, whole.nodes[i].shown, "{frame} {i}");
        }
    }
}

#[test]
fn seen_through_reads_the_camera_of_the_moment() {
    use crate::Seen;
    assert!(Seen::Always.through(None) && Seen::Always.through(Some(3)));
    assert!(Seen::Only(vec![3]).through(Some(3)));
    assert!(!Seen::Only(vec![3]).through(Some(4)) && !Seen::Only(vec![3]).through(None));
    assert!(!Seen::Except(vec![3]).through(Some(3)));
    assert!(Seen::Except(vec![3]).through(Some(4)) && Seen::Except(vec![3]).through(None));
}

/// A square track 100 px a side at (200, 100), wound clockwise from its
/// top left, and a rider whose other keys are `rider`; one second at 40
/// frames a second.
fn track(rider: &str, track: &str) -> SceneGraph {
    graph(&format!(
        r#"{{"nakkash":1,"dur":"1s","fps":40,"layers":[
        {{"id":"track","at":"200 100","shapes":[{{"group":[{{"path":"M0,0 L100,0 L100,100 L0,100 Z","id":"p"}}]}}]{track}}},
        {{"id":"car","rect":"10x10","along":"track/p"{rider}}}]}}"#
    ))
}

/// The angle the X axis of a flat node's transform points at, in degrees.
fn x_axis_angle(n: &NodeState) -> f64 {
    let [a, b, ..] = n.transform.as_coeffs();
    b.atan2(a).to_degrees()
}

/// A rider sits a share of the way along its outline by arc length, at
/// the outline's layer's place; its own position adds to that point.
#[rstest]
#[case::the_start(0.0, "", (200.0, 100.0))]
#[case::an_eighth(5.0, "", (250.0, 100.0))]
#[case::half(20.0, "", (300.0, 200.0))]
#[case::the_end_meets_the_start(40.0, "", (200.0, 100.0))]
#[case::offset(20.0, r#","position":[0,-12]"#, (300.0, 188.0))]
#[case::offset_keys(20.0, r#","anim":{"along-progress":"0 -> 1 @0-1s linear","x":"0 -> 20 @0-1s linear"}"#, (310.0, 200.0))]
fn a_rider_sits_along_its_outline(
    #[case] frame: f64,
    #[case] keys: &str,
    #[case] want: (f64, f64),
) {
    let keys = match keys.contains("anim") {
        true => keys.to_owned(),
        false => format!(r#"{keys},"anim":{{"along-progress":"0 -> 1 @0-1s linear"}}"#),
    };
    let g = track(&keys, "");
    let car = &evaluate(&g, frame).nodes[1];
    assert!((x(car) - want.0).abs() < 1e-9, "{}", x(car));
    assert!((y(car) - want.1).abs() < 1e-9, "{}", y(car));
    // Its anchor lands there on the canvas.
    let anchor = car.transform * kurbo::Point::new(5.0, 5.0);
    assert!((anchor - kurbo::Point::new(want.0, want.1)).hypot() < 1e-9);
}

/// A rider follows an outline that moves, and one whose item is in a
/// group that moves within its layer, though the item is hidden.
#[test]
fn a_rider_follows_its_outline_as_it_moves() {
    let g = track(
        r#","along-progress":0.25"#,
        r#","anim":{"x":"200 -> 300 @0-1s linear"}"#,
    );
    let car = &evaluate(&g, 20.0).nodes[1];
    assert_eq!((x(car), y(car)), (350.0, 100.0));
    let g = graph(
        r#"{"nakkash":1,"dur":"1s","fps":40,"layers":[
        {"id":"track","at":"0 0","shapes":[{"group":[{"path":"M0,0 L100,0","id":"p","hidden":true}],"position":[10,20],"rotate":90}]},
        {"id":"car","rect":"10x10","along":"track/p","along-progress":0.5}]}"#,
    );
    let car = &evaluate(&g, 0.0).nodes[1];
    assert!((x(car) - 10.0).abs() < 1e-9 && (y(car) - 70.0).abs() < 1e-9);
}

/// A mask is ridden as written in its layer's coordinates; its path is
/// cubic, so its length is measured to the arc-length accuracy.
#[test]
fn a_rider_may_ride_a_mask() {
    let g = graph(
        r#"{"nakkash":1,"dur":"1s","layers":[
        {"id":"card","rect":"100x100","at":"50 50","anchor":[0,0],"mask":[{"mask":"M0,0 L0,80","id":"edge","mode":"none"}]},
        {"id":"dot","rect":"4x4","along":"card/edge","along-progress":0.25}]}"#,
    );
    let dot = &evaluate(&g, 0.0).nodes[1];
    assert!((x(dot) - 50.0).abs() < 1e-6 && (y(dot) - 70.0).abs() < 1e-6);
}

/// The point is taken into the rider's parent's space.
#[test]
fn a_rider_sits_in_its_parents_space() {
    let g = graph(
        r#"{"nakkash":1,"dur":"1s","layers":[
        {"id":"track","at":"200 100","shapes":[{"path":"M0,0 L100,0","id":"p"}]},
        {"id":"rig","pivot":true,"position":[100,100],"scale":2},
        {"id":"car","rect":"10x10","parent":"rig","along":"track/p","along-progress":0.5}]}"#,
    );
    let car = &evaluate(&g, 0.0).nodes[2];
    assert!((x(car) - 75.0).abs() < 1e-9 && y(car).abs() < 1e-9);
    assert!(
        (car.transform * kurbo::Point::new(5.0, 5.0) - kurbo::Point::new(250.0, 100.0)).hypot()
            < 1e-9
    );
}

/// A 3D rider on a 3D outline rides its plane in depth too.
#[test]
fn a_3d_rider_rides_a_3d_outline_in_depth() {
    let g = graph(
        r#"{"nakkash":1,"dur":"1s","layers":[
        {"id":"ring","3d":true,"at":"400 300","z":500,"rotate-x":70,"shapes":[{"path":"M0,0 L0,100","id":"p"}]},
        {"id":"moon","rect":"10x10","3d":true,"along":"ring/p","along-progress":1,"z":-5}]}"#,
    );
    let state = evaluate(&g, 0.0);
    let want = state.nodes[0]
        .space
        .unwrap()
        .transform_point3(glam::DVec3::new(0.0, 100.0, 0.0));
    let moon = &state.nodes[1];
    let z = moon.number(Prop::Z);
    let got = glam::DVec3::new(x(moon), y(moon), z + 5.0);
    assert!((got - want).length() < 1e-9, "{got} is not {want}");
    assert!((want.z - 500.0).abs() > 50.0, "the ring is tilted in depth");
}

/// `auto-orient: path` turns a rider the way it rides, keeps the way it
/// arrived where it stops, and on a rider parked on its outline, along it.
#[rstest]
#[case::along_the_top(5.0, 0.0)]
#[case::down_the_right(15.0, 90.0)]
#[case::back_along_the_bottom(25.0, 180.0)]
#[case::stopped_arriving_up(40.0, -90.0)]
fn a_rider_turns_the_way_it_rides(#[case] frame: f64, #[case] want: f64) {
    let g = track(
        r#","auto-orient":"path","anim":{"along-progress":"0 -> 1 @0-1s linear"}"#,
        "",
    );
    let car = &evaluate(&g, frame).nodes[1];
    let turn = x_axis_angle(car);
    assert!(
        (turn - want).abs() < 1e-6 || (turn.abs() - 180.0).abs() < 1e-6 && want == 180.0,
        "{turn}"
    );
}

#[rstest]
#[case::forwards(r#","along-progress":0.375"#, 90.0)]
#[case::backwards_last(r#","anim":{"along-progress":[[0,0.5],[10,0.375]]}"#, -90.0)]
fn a_parked_rider_faces_along_its_outline(#[case] keys: &str, #[case] want: f64) {
    let g = track(&format!(r#","auto-orient":"path"{keys}"#), "");
    let car = &evaluate(&g, 30.0).nodes[1];
    assert!(
        (x_axis_angle(car) - want).abs() < 1e-6,
        "{}",
        x_axis_angle(car)
    );
}

/// A rider turns with an outline that turns under it, though it holds its
/// share of the way.
#[test]
fn a_rider_turns_with_a_turning_outline() {
    let g = track(
        r#","auto-orient":"path","along-progress":0.125"#,
        r#","anim":{"rotate":"0 -> 90 @0-1s linear"}"#,
    );
    let car = &evaluate(&g, 20.0).nodes[1];
    // The point (50, 0) of the track sweeps round its origin, clockwise:
    // its way is square to its radius, 45° + 90°.
    assert!(
        (x_axis_angle(car) - 135.0).abs() < 0.01,
        "{}",
        x_axis_angle(car)
    );
}

/// Rides, on riders, under parents, on a camera that rides and turns the
/// way it rides, and on a moving 3D ring, evaluated alone are their
/// canvas's, at every moment.
const RIDES: &str = r#"{"nakkash":1,"dur":"2s","layers":[
    {"id":"rail","shapes":[{"path":"M200,300 C600,100 1200,900 1700,300","id":"p"}]},
    {"id":"dolly","camera":true,"along":"rail/p","z":-1600,"auto-orient":"path","anim":{"along-progress":"0 -> 1 @0-2s in-out-sine"}},
    {"id":"ring","3d":true,"at":"960 540","rotate-x":60,"shapes":[{"ellipse":[600,600],"id":"o"}],"anim":{"rotate":"0 -> 90 @0-2s linear"}},
    {"id":"moon","rect":"40x40","3d":true,"along":"ring/o","mblur":true,"auto-orient":"path","anim":{"along-progress":{"keys":[[0,0],["1s",1]],"repeat":"cycle"}}},
    {"id":"rig","pivot":true,"along":"rail/p","anim":{"along-progress":"1 -> 0 @0-2s linear"}},
    {"id":"flag","rect":"10x10","parent":"rig","along":"pole/flagpole","auto-orient":"path","anim":{"along-progress":"0 -> 1 @0-2s"}},
    {"id":"pole","shapes":[{"path":"M0,0 L0,40","id":"flagpole"}],"parent":"moon"}]}"#;

#[test]
fn a_rider_alone_at_a_moment_is_the_whole_canvas_rider() {
    alone_matches_whole(&graph(RIDES));
}

#[test]
fn effect_mix_evaluates_static_and_animated_and_clamps_overshoot() {
    let g = graph(
        r##"{"nakkash":1,"dur":"1s","layers":[{"id":"a","rect":"10x10","fx":[
            {"glow":10,"mix":0.7},
            {"fill":"#FF0000","anim":{"mix":"0 -> 1 @0-10f cubic(.3,0,.3,1.6)"}}
        ]}]}"##,
    );
    assert!((evaluate(&g, 0.0).nodes[0].fx[0].mix - 0.7).abs() < 1e-9);
    assert!((evaluate(&g, 0.0).nodes[0].fx[1].mix - 0.0).abs() < 1e-9);
    assert!((evaluate(&g, 10.0).nodes[0].fx[1].mix - 1.0).abs() < 1e-9);
    for frame in 1..10 {
        let mix = evaluate(&g, frame as f64).nodes[0].fx[1].mix;
        assert!((0.0..=1.0).contains(&mix), "frame {frame}: {mix}");
    }
}
