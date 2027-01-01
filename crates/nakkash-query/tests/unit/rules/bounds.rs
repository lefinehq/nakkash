//! Unit tests for `src/rules/bounds.rs`.

use super::*;
use nakkash_format::Value;
use nakkash_format::property::Prop;
use nakkash_scene::{CompGraph, NodeState, Visit};
use rstest::rstest;

fn graph() -> SceneGraph {
    SceneGraph {
        root: CompGraph {
            id: nakkash_format::address::SCENE.into(),
            width: 1000.0,
            height: 500.0,
            fps: 30.0,
            duration_frames: 30.0,
            background: [0.0, 0.0, 0.0, 1.0],
            shutter: nakkash_format::shorthand::Shutter::DEFAULT,
            nodes: vec![],
            chains: vec![],
        },
        comps: vec![],
    }
}

/// `node` as the walk meets a node of the scene's root.
fn root(node: &NodeState) -> Visit<'_> {
    Visit {
        index: 0,
        ids: vec![node.id.as_str()],
        node,
        transform: node.transform,
        plane: nakkash_scene::space::projective(node.transform),
        projected: false,
        visible: node.visible(),
        opacity: node.number(Prop::OPACITY),
        clip: None,
        masked: None,
    }
}

fn node(x: f64, y: f64, w: f64, h: f64, opacity: f64) -> NodeState {
    rotated(x, y, w, h, opacity, 1.0, 0.0)
}

/// Like `node`, with a scale and a rotation (degrees).
fn rotated(x: f64, y: f64, w: f64, h: f64, opacity: f64, scale: f64, rotate: f64) -> NodeState {
    let values: Vec<Value> = Prop::all()
        .map(|p| match p.name() {
            "position" => Value::Point([x, y]),
            "anchor" => Value::Point([w / 2.0, h / 2.0]),
            "scale" => Value::Point([scale, scale]),
            "opacity" => Value::Number(opacity),
            "rotate" => Value::Number(rotate),
            // Depth and camera rows rest where the registry puts them.
            _ => p.spec().rest(
                &nakkash_format::shorthand::Position {
                    x: nakkash_format::shorthand::Coord::Px(0.0),
                    y: nakkash_format::shorthand::Coord::Px(0.0),
                },
                kurbo::Rect::ZERO,
                kurbo::Rect::ZERO,
            ),
        })
        .collect();
    NodeState {
        // A rect draws its box; a bare box would be a pivot, which draws nothing.
        content: nakkash_scene::ContentState::Rect(nakkash_format::shorthand::RectShape {
            width: w,
            height: h,
            radius: 0.0,
        }),
        ..NodeState::of_box("n", w, h, values)
    }
}

/// How far `node` leaves the canvas, or `None` when it is fine.
#[rstest]
#[case::inside_the_canvas(node(500.0, 250.0, 100.0, 100.0, 1.0), None)]
#[case::touching_the_canvas_edge(node(50.0, 250.0, 100.0, 100.0, 1.0), None)]
// 30 px past the right edge, 10 px past the top.
#[case::reports_the_largest_axis(node(980.0, 40.0, 100.0, 100.0, 1.0), Some(30.0))]
#[case::single_axis_overshoot(node(500.0, -10.0, 100.0, 100.0, 1.0), Some(60.0))]
// 2000 wide: no horizontal measurement, but 10 px past the top is found.
#[case::oversize_axis_is_not_measured(node(500.0, 40.0, 2000.0, 100.0, 1.0), Some(10.0))]
// Larger than the canvas on both axes: nothing to report at all.
#[case::oversize_on_both_axes(node(0.0, 0.0, 2000.0, 900.0, 1.0), None)]
#[case::full_bleed(node(500.0, 250.0, 1000.0, 500.0, 1.0), None)]
#[case::invisible(node(5000.0, 0.0, 100.0, 100.0, 0.0), None)]
#[case::float_noise(node(500.0, 250.0 + 1e-12, 1000.0, 500.0, 1.0), None)]
// 100 wide at scale 2 is 200 wide: 100 px from centre 50 reaches -50.
#[case::scale_grows_the_box(rotated(50.0, 250.0, 100.0, 100.0, 1.0, 2.0, 0.0), Some(50.0))]
// Unrotated, this box (100 px half-width) pokes out by 50 px; a quarter turn
// makes it 10 px: rotation changes the verdict.
#[case::a_quarter_turn(rotated(50.0, 250.0, 200.0, 20.0, 1.0, 1.0, 90.0), None)]
fn offscreen_amount(#[case] node: NodeState, #[case] amount: Option<f64>) {
    assert_eq!(offscreen(&root(&node), &graph()).map(|o| o.amount), amount);
}

/// How far `node` leaves the safe area, x 50..950 and y 25..475.
#[rstest]
#[case::full_bleed_is_never_unsafe(node(500.0, 250.0, 1000.0, 500.0, 1.0), None)]
#[case::invisible(node(5000.0, 0.0, 100.0, 100.0, 0.0), None)]
// The left edge at 40 is 10 px out.
#[case::five_percent_per_side(node(90.0, 250.0, 100.0, 100.0, 1.0), Some(10.0))]
#[case::on_the_safe_edge(node(100.0, 250.0, 100.0, 100.0, 1.0), None)]
fn outside_safe_area_amount(#[case] node: NodeState, #[case] amount: Option<f64>) {
    assert_eq!(
        outside_safe_area(&root(&node), &graph()).map(|o| o.amount),
        amount
    );
}

#[test]
fn offscreen_aims_at_the_safe_area_and_unsafe_at_itself() {
    let (area, aim) = (OFFSCREEN.areas)(&graph());
    assert_eq!(
        (area, aim),
        (
            Rect::new(0.0, 0.0, 1000.0, 500.0),
            Rect::new(50.0, 25.0, 950.0, 475.0)
        )
    );
    let (area, aim) = (UNSAFE.areas)(&graph());
    assert_eq!(area, aim);
}

#[test]
fn a_rotated_box_leaving_the_canvas_is_caught() {
    // 200x20 at 45 degrees reaches about 77.8 px from its centre; the centre
    // is 50 px from the left edge, so the box pokes out by about 27.8 px.
    let o = offscreen(
        &root(&rotated(50.0, 250.0, 200.0, 20.0, 1.0, 1.0, 45.0)),
        &graph(),
    )
    .unwrap();
    assert!((o.amount - 27.78).abs() < 0.01, "{}", o.amount);
}

#[test]
fn a_node_outside_its_span_is_not_checked() {
    let hidden = NodeState {
        shown: false,
        ..node(-500.0, 250.0, 100.0, 100.0, 1.0)
    };
    assert_eq!(offscreen(&root(&hidden), &graph()), None);
    assert!(offscreen(&root(&node(-500.0, 250.0, 100.0, 100.0, 1.0)), &graph()).is_some());
}

#[test]
fn a_node_inside_a_comp_is_measured_by_what_its_clip_lets_draw() {
    // Past the canvas's right edge, but clipped by a composition that ends at 900.
    let poking = node(980.0, 250.0, 100.0, 100.0, 1.0);
    let clipped = Visit {
        ids: vec!["card", "n"],
        clip: Some(Rect::new(0.0, 0.0, 900.0, 500.0)),
        ..root(&poking)
    };
    assert_eq!(offscreen(&clipped, &graph()), None);
    // Clipped away entirely, it draws nothing, so nothing is wrong with it.
    let gone = Visit {
        clip: Some(Rect::new(0.0, 0.0, 10.0, 10.0)),
        ..clipped.clone()
    };
    assert_eq!(offscreen(&gone, &graph()), None);
    // A see-through composition around it hides it too.
    let faded = Visit {
        opacity: 0.0,
        clip: None,
        ..clipped
    };
    assert_eq!(offscreen(&faded, &graph()), None);
    assert!(offscreen(&root(&poking), &graph()).is_some());
}

#[test]
fn a_masked_node_is_measured_by_what_its_masks_let_show() {
    // Its box runs 50 px past the right edge, but its masks keep only the
    // part on the canvas, as a card whose mask crops its photo does.
    let poking = node(1000.0, 250.0, 100.0, 100.0, 1.0);
    let cropped = Visit {
        masked: Some(Rect::new(900.0, 0.0, 1000.0, 500.0)),
        ..root(&poking)
    };
    assert_eq!(offscreen(&cropped, &graph()), None);
    // A mask that keeps some of the overflow leaves that much to measure.
    let partly = Visit {
        masked: Some(Rect::new(900.0, 0.0, 1020.0, 500.0)),
        ..root(&poking)
    };
    let left = offscreen(&partly, &graph()).map(|o| o.amount);
    let whole = offscreen(&root(&poking), &graph()).map(|o| o.amount);
    assert!(left.is_some() && left < whole, "{left:?} {whole:?}");
    // A mask that keeps nothing of it leaves nothing to show.
    let gone = Visit {
        masked: Some(Rect::new(0.0, 0.0, 10.0, 10.0)),
        ..root(&poking)
    };
    assert_eq!(offscreen(&gone, &graph()), None);
}

#[test]
fn a_backdrop_under_a_closing_mask_still_bleeds() {
    // A shape wider than the canvas is a backdrop whatever its mask leaves
    // of it: an iris closing on a full-bleed flood is not a prop that
    // slipped off the edge.
    let flood = node(500.0, 250.0, 1100.0, 500.0, 1.0);
    let iris = Visit {
        masked: Some(Rect::new(-40.0, 100.0, 600.0, 400.0)),
        ..root(&flood)
    };
    assert_eq!(outside_safe_area(&iris, &graph()), None);
    assert_eq!(offscreen(&iris, &graph()), None);
}

#[test]
fn a_node_showing_a_comp_is_judged_by_what_the_comp_draws() {
    // A composition's box is its whole canvas, here the scene's size and
    // 300 px off its left edge; what it draws is checked at its own layers.
    let shown = NodeState {
        content: nakkash_scene::ContentState::Comp(0, None),
        ..node(200.0, 250.0, 1000.0, 500.0, 1.0)
    };
    assert_eq!(offscreen(&root(&shown), &graph()), None);
    assert_eq!(outside_safe_area(&root(&shown), &graph()), None);
    // The same box as a rect is measured.
    let rect = node(200.0, 250.0, 1000.0, 500.0, 1.0);
    assert_eq!(
        offscreen(&root(&rect), &graph()).map(|o| o.amount),
        Some(300.0)
    );
}

#[test]
fn a_shape_may_bleed_and_a_pivot_draws_nothing_to_bleed() {
    assert!(bleeds(&root(&node(500.0, 250.0, 2000.0, 100.0, 1.0))));
    // 2000 wide on a 1000 canvas is bleed for a shape, so only the top is measured.
    assert_eq!(
        outside_safe_area(&root(&node(500.0, 0.0, 2000.0, 100.0, 1.0)), &graph()).map(|o| o.amount),
        Some(75.0)
    );
}

#[rstest]
#[case::pivot(nakkash_scene::ContentState::Pivot)]
#[case::bone(nakkash_scene::ContentState::Bone)]
#[case::camera(nakkash_scene::ContentState::Camera)]
#[case::light(nakkash_scene::ContentState::Light)]
#[case::audio(nakkash_scene::ContentState::Audio)]
#[case::filter(nakkash_scene::ContentState::Filter)]
fn non_drawing_content_is_not_measured(#[case] content: nakkash_scene::ContentState) {
    let off = NodeState {
        content,
        ..node(-500.0, 250.0, 0.0, 0.0, 1.0)
    };
    let visit = root(&off);
    assert!(!draws(&visit));
    assert_eq!(offscreen(&visit, &graph()), None);
    assert_eq!(outside_safe_area(&visit, &graph()), None);
}
