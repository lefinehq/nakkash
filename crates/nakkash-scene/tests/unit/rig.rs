//! Unit tests for `src/rig.rs`: the two-bone solver, the order chains are
//! solved in, posing in step 3 and the bake ([D127]).
//!
//! [D127]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions.md#d127-bones-and-two-bone-ik-are-solved-before-layers-are-placed

use super::*;
use crate::{FrameState, Need, evaluate, evaluate_node_at};
use nakkash_format::property::Prop;
use rstest::rstest;

const EPS: f64 = 1e-9;

fn graph(json: &str) -> SceneGraph {
    crate::compile(
        nakkash_format::parse_document(json).unwrap().scene(),
        &mut nakkash_text::Typesetter::new(nakkash_text::FontSet::builtin()),
    )
    .unwrap()
}

/// An arm on a 1000 px canvas: a shoulder at (200, 500), two bones of 100,
/// a hand pivot on the tip, then `goal` and any `more` layers; `ik` is the
/// lower bone's `ik` and `bones` the two bones' shorthands.
fn arm(bones: [&str; 2], ik: &str, goal: &str, more: &str) -> SceneGraph {
    graph(&format!(
        r#"{{"nakkash":1,"size":"1000x1000","dur":"2s","fps":10,"layers":[
          {{"id":"upper","bone":"{}","at":"200 500"}},
          {{"id":"lower","bone":"{}","parent":"upper","at":"100 0","ik":"{ik}"}},
          {{"id":"hand","pivot":true,"parent":"lower","at":"100 0"}},
          {{"id":"goal","pivot":true,{goal}}}{more}]}}"#,
        bones[0], bones[1]
    ))
}

/// The node `id` of a frame.
fn node<'a>(frame: &'a FrameState, id: &str) -> &'a crate::NodeState {
    frame.nodes.iter().find(|n| n.id == id).unwrap()
}

/// Where node `id`'s anchor lands on the canvas.
fn landed(frame: &FrameState, id: &str) -> Point {
    node(frame, id).transform * Point::ORIGIN
}

/// Which side of the line from the shoulder to the goal the elbow is on:
/// below 0 anticlockwise, above 0 clockwise.
fn elbow_side(frame: &FrameState) -> f64 {
    let root = landed(frame, "upper");
    (landed(frame, "goal") - root).cross(landed(frame, "lower") - root)
}

fn close(a: Point, b: Point) -> bool {
    (a - b).hypot() < EPS
}

#[rstest]
#[case::ahead("300 560")]
#[case::behind("120 430")]
#[case::above("200 340")]
#[case::almost_straight("399 500")]
#[case::folded("210 500")]
fn a_chain_lands_its_tip_on_a_target_in_reach(#[case] at: &str) {
    let frame = evaluate(
        &arm(["100", "100"], "goal", &format!(r#""at":"{at}""#), ""),
        0.0,
    );
    assert!(
        close(landed(&frame, "hand"), landed(&frame, "goal")),
        "{:?} vs {:?}",
        landed(&frame, "hand"),
        landed(&frame, "goal")
    );
}

#[test]
fn out_of_reach_the_chain_points_straight_at_the_target() {
    let frame = evaluate(&arm(["100", "100"], "goal", r#""at":"500 900""#, ""), 0.0);
    let (root, goal) = (landed(&frame, "upper"), landed(&frame, "goal"));
    let along = root + (goal - root).normalize() * 200.0;
    assert!(close(landed(&frame, "hand"), along));
    assert_eq!(node(&frame, "lower").number(Prop::ROTATE), 0.0);
    assert_eq!(node(&frame, "upper").point(Prop::SCALE), [1.0, 1.0]);
}

#[test]
fn a_stretching_chain_reaches_past_its_length_along_its_upper_bone() {
    let frame = evaluate(
        &arm(["100", "100"], "goal stretch", r#""at":"500 900""#, ""),
        0.0,
    );
    assert!(close(landed(&frame, "hand"), landed(&frame, "goal")));
    // 500 px away on a chain of 200.
    let [sx, sy] = node(&frame, "upper").point(Prop::SCALE);
    assert!((sx - 2.5).abs() < EPS && sy == 1.0, "{sx} {sy}");
    // In reach, it does not stretch.
    let near = evaluate(
        &arm(["100", "100"], "goal stretch", r#""at":"300 560""#, ""),
        0.0,
    );
    assert_eq!(node(&near, "upper").point(Prop::SCALE), [1.0, 1.0]);
}

#[test]
fn the_bend_keeps_the_elbow_on_one_side_as_the_target_moves() {
    // The goal sweeps through every direction from the shoulder, in reach.
    let goal = r#""at":"200 500","anim":{"position":"350,500 -> 200,350 -> 50,500 -> 200,650 -> 340,520 @0-2s"}"#;
    for (bend, sign) in [("cw", -1.0), ("ccw", 1.0)] {
        let graph = arm(["100", "100"], &format!("goal {bend}"), goal, "");
        for frame in 0..20 {
            let state = evaluate(&graph, f64::from(frame));
            assert!(close(landed(&state, "hand"), landed(&state, "goal")));
            assert_eq!(elbow_side(&state).signum(), sign, "{bend} at frame {frame}");
        }
    }
}

#[test]
fn the_elbow_follows_its_pole_and_flips_when_the_pole_crosses_over() {
    let graph = arm(
        ["100", "100"],
        "goal pole knee",
        r#""at":"350 500""#,
        r#",{"id":"knee","pivot":true,"at":"275 400","anim":{"y":"400 -> 600 @0-2s"}}"#,
    );
    // The pole above the line, then on it, then below.
    let above = evaluate(&graph, 0.0);
    let on = evaluate(&graph, 10.0);
    let below = evaluate(&graph, 19.0);
    assert!(elbow_side(&above) < 0.0 && landed(&above, "lower").y < 500.0);
    assert!(landed(&below, "lower").y > 500.0);
    // On the line, the bend decides: `cw` puts the elbow anticlockwise.
    assert!(elbow_side(&on) < 0.0);
    for state in [&above, &on, &below] {
        assert!(close(landed(state, "hand"), landed(state, "goal")));
    }
}

#[test]
fn a_limit_holds_each_bone_and_the_upper_bone_aims_the_held_chain() {
    // A goal close to the shoulder folds the elbow past 30 degrees.
    let frame = evaluate(
        &arm(["100", "100 limit 0 30"], "goal", r#""at":"260 500""#, ""),
        0.0,
    );
    assert_eq!(node(&frame, "lower").number(Prop::ROTATE), 30.0);
    // The chain as held still points at the goal.
    let (root, goal, hand) = (
        landed(&frame, "upper"),
        landed(&frame, "goal"),
        landed(&frame, "hand"),
    );
    assert!((goal - root).cross(hand - root).abs() < 1e-6);
    let upper = evaluate(
        &arm(["100 limit -10 10", "100"], "goal", r#""at":"200 700""#, ""),
        0.0,
    );
    let turn = node(&upper, "upper").number(Prop::ROTATE);
    assert!((-10.0..=10.0).contains(&turn), "{turn}");
}

#[test]
fn the_chain_solves_in_its_parents_space() {
    // A turned, scaled and mirrored body carries the shoulder.
    let graph = graph(
        r#"{"nakkash":1,"size":"1000x1000","dur":"1s","layers":[
          {"id":"body","pivot":true,"at":"500 500","rotate":30,"scale":[-0.5,0.8]},
          {"id":"upper","bone":"100","parent":"body","at":"20 10"},
          {"id":"lower","bone":"100","parent":"upper","at":"100 0","ik":"goal"},
          {"id":"hand","pivot":true,"parent":"lower","at":"100 0"},
          {"id":"goal","pivot":true,"at":"420 520"}]}"#,
    );
    let frame = evaluate(&graph, 0.0);
    assert!(close(landed(&frame, "hand"), landed(&frame, "goal")));
}

#[test]
fn a_solve_is_the_same_bits_every_time_and_everywhere() {
    let reach = Reach {
        root: Point::new(200.0, 500.0),
        joint: Vec2::new(100.0, 0.0),
        length: 80.0,
        target: Point::new(310.0, 571.0),
        pole: Some(Point::new(150.0, 700.0)),
        bend: Bend::Clockwise,
        stretch: false,
        upper_limit: None,
        lower_limit: None,
    };
    let pose = solve(&reach);
    assert_eq!(pose, solve(&reach));
    // Pinned bits: the solver runs on `libm`, so these hold on every
    // platform; a change of arithmetic shows here.
    assert_eq!(
        (pose.upper.to_bits(), pose.lower.to_bits(), pose.stretch),
        (UPPER_BITS, LOWER_BITS, 1.0),
        "{pose:?}"
    );
}

const UPPER_BITS: u64 = 4_634_658_453_296_098_756;
const LOWER_BITS: u64 = 13_859_218_849_732_097_080;

#[test]
fn a_degenerate_chain_keeps_a_defined_pose() {
    let mut reach = Reach {
        root: Point::ORIGIN,
        joint: Vec2::new(100.0, 0.0),
        length: 50.0,
        target: Point::ORIGIN,
        pole: None,
        bend: Bend::Anticlockwise,
        stretch: true,
        upper_limit: None,
        lower_limit: None,
    };
    // The target on the root: folded, the upper bone unturned.
    let on_root = solve(&reach);
    assert_eq!(
        (on_root.upper, on_root.lower, on_root.stretch),
        (0.0, 180.0, 1.0)
    );
    // A joint on the root: one bone's reach.
    reach.joint = Vec2::ZERO;
    reach.target = Point::new(0.0, 80.0);
    let pose = solve(&reach);
    assert!(pose.upper.is_finite() && pose.lower == 0.0);
}

#[test]
fn a_flattened_parent_leaves_the_chain_as_keyed() {
    let graph = graph(
        r#"{"nakkash":1,"size":"1000x1000","dur":"1s","layers":[
          {"id":"body","pivot":true,"at":"500 500","scale":[0,1]},
          {"id":"upper","bone":"100","parent":"body"},
          {"id":"lower","bone":"100","parent":"upper","at":"100 0","ik":"goal"},
          {"id":"goal","pivot":true,"at":"420 520"}]}"#,
    );
    let frame = evaluate(&graph, 0.0);
    assert_eq!(node(&frame, "upper").number(Prop::ROTATE), 0.0);
    assert_eq!(node(&frame, "lower").number(Prop::ROTATE), 0.0);
}

#[test]
fn chains_solve_after_the_chains_they_reach_for() {
    // The first arm reaches for a goal the second arm's hand holds.
    let graph = graph(
        r#"{"nakkash":1,"size":"1000x1000","dur":"1s","layers":[
          {"id":"a1","bone":"100","at":"200 500"},
          {"id":"a2","bone":"100","parent":"a1","at":"100 0","ik":"ga"},
          {"id":"b1","bone":"100","at":"500 500"},
          {"id":"b2","bone":"100","parent":"b1","at":"100 0","ik":"gb"},
          {"id":"ga","pivot":true,"parent":"b2","at":"100 0"},
          {"id":"gb","pivot":true,"at":"380 470"},
          {"id":"hand","pivot":true,"parent":"a2","at":"100 0"}]}"#,
    );
    let order: Vec<usize> = graph.root.chains.iter().map(|c| c.lower).collect();
    assert_eq!(order, [3, 1]);
    let frame = evaluate(&graph, 0.0);
    assert!(close(landed(&frame, "hand"), landed(&frame, "ga")));
}

#[test]
fn one_node_at_a_moment_is_posed_as_the_whole_frame_poses_it() {
    let graph = arm(
        ["100", "100"],
        "goal pole knee",
        r#""at":"300 560","anim":{"x":"300 -> 360 @0-1s"}"#,
        r#",{"id":"knee","pivot":true,"at":"150 700"}"#,
    );
    let moment = crate::Moment {
        frame: 4.25,
        anchor: 4.0,
    };
    let whole = crate::evaluate_at(&graph, moment);
    let hand = whole.nodes.iter().position(|n| n.id == "hand").unwrap();
    let one = evaluate_node_at(&graph, None, moment, hand, Need::Place);
    assert_eq!(one.node, whole.nodes[hand]);
}

#[test]
fn a_bake_gives_every_frame_its_pose_unwound() {
    // The goal circles the shoulder twice, in reach.
    let keys: Vec<String> = (0..=16)
        .map(|k| {
            let angle = f64::from(k) * std::f64::consts::FRAC_PI_4;
            format!(
                "{},{}",
                200.0 + 150.0 * angle.cos(),
                500.0 + 150.0 * angle.sin()
            )
        })
        .collect();
    let goal = format!(
        r#""at":"350 500","anim":{{"position":"{} @0-2s linear"}}"#,
        keys.join(" -> ")
    );
    let graph = arm(["100", "100"], "goal", &goal, "");
    let baked = bake(&graph, None);
    assert_eq!(baked.len(), 2);
    let upper = &baked[0];
    assert_eq!(upper.rotate.len(), 20);
    for pair in upper.rotate.windows(2) {
        assert!((pair[1] - pair[0]).abs() < 180.0, "{pair:?}");
    }
    // Unwound, the upper bone has turned most of two whole turns.
    assert!(
        upper.rotate[19] - upper.rotate[0] > 540.0,
        "{:?}",
        upper.rotate
    );
    for (frame, turn) in upper.rotate.iter().enumerate() {
        let state = evaluate(&graph, frame as f64);
        let posed = node(&state, "upper").number(Prop::ROTATE);
        let apart = (turn - posed).rem_euclid(360.0);
        assert!(apart < 1e-9 || 360.0 - apart < 1e-9, "{turn} vs {posed}");
        assert_eq!(upper.scale[frame], [1.0, 1.0]);
    }
}

#[test]
fn an_edit_to_a_target_changes_the_bones_it_turns() {
    let before = arm(["100", "100"], "goal", r#""at":"300 560""#, "");
    let after = arm(["100", "100"], "goal", r#""at":"310 560""#, "");
    let changed = crate::changed_paths(&before, &after).unwrap();
    // upper, lower, hand, goal.
    assert_eq!(changed, [true, true, true, true]);
    let still = crate::changed_paths(&before, &before).unwrap();
    assert_eq!(still, [false, false, false, false]);
}

#[test]
fn a_scene_without_bones_has_no_chains() {
    let graph = graph(
        r#"{"nakkash":1,"dur":"1s","layers":[{"id":"a","pivot":true},{"id":"b","rect":"10x10","parent":"a"}]}"#,
    );
    assert!(graph.root.chains.is_empty());
}
