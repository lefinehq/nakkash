use std::cell::Cell;

use super::*;
use crate::effect::{Effect, ParamValue};
use crate::list::{Layer, Matte, MatteMode, PathDraw};
use crate::pixels::Pixels;
use crate::style::{Color, DrawStyle, FillRule, Paint};
use vello_cpu::kurbo::{Rect, Shape};

/// A layer drawing a square of `side` px in `color`.
fn square(side: f64, color: Color) -> Node {
    Node::Layer(Layer::new(vec![Node::Path(PathDraw {
        path: Rect::new(0.0, 0.0, side, side).to_path(0.1),
        paint: Paint::Solid(color),
        style: DrawStyle::Fill(FillRule::NonZero),
    })]))
}

/// A layer whose effects read `read`, once each.
fn reading(read: &Arc<Node>, effects: usize) -> Node {
    let mut layer = Layer::new(Vec::new());
    layer.effects = (0..effects)
        .map(|_| {
            Effect::new("displacement-map", &[])
                .expect("a known effect")
                .with_input(Arc::clone(read))
        })
        .collect();
    Node::Layer(layer)
}

/// Draws `node` alone at `transform` through `reads`, counting the
/// drawings in `drawn`.
fn read_at(
    reads: &Reads,
    node: &Node,
    transform: Affine,
    floats: bool,
    drawn: &Cell<usize>,
) -> Pixels {
    reads
        .drawn(
            std::slice::from_ref(node),
            transform,
            (2, 2),
            &crate::screen::Screen::frame(2, 2),
            None,
            floats,
            || {
                drawn.set(drawn.get() + 1);
                Ok(Surface::Cpu(Pixels::transparent(2, 2)))
            },
        )
        .and_then(|surface| surface.into_pixels(None))
        .expect("drawn")
}

/// Draws `node` alone at `transform` through `reads`, counting the
/// drawings in `drawn`.
fn read(reads: &Reads, node: &Node, transform: Affine, drawn: &Cell<usize>) -> Pixels {
    read_at(reads, node, transform, true, drawn)
}

#[test]
fn a_node_read_three_times_is_drawn_once_and_let_go_after_its_last_read() {
    let node = Arc::new(square(1.0, Color::WHITE));
    let reads = Reads::of(&[reading(&node, 3)], true);
    let drawn = Cell::new(0);
    for _ in 0..3 {
        assert_eq!(
            read(&reads, &node, Affine::IDENTITY, &drawn),
            Pixels::transparent(2, 2)
        );
    }
    assert_eq!(drawn.get(), 1);
    assert!(locked(&reads.drawn).is_empty());
    assert!(locked(&reads.left).is_empty());
}

#[test]
fn a_node_read_once_is_not_kept() {
    let node = Arc::new(square(1.0, Color::WHITE));
    let reads = Reads::of(&[reading(&node, 1)], true);
    let drawn = Cell::new(0);
    read(&reads, &node, Affine::IDENTITY, &drawn);
    assert_eq!(drawn.get(), 1);
    assert!(locked(&reads.drawn).is_empty());
}

#[test]
fn each_transform_a_node_is_read_at_is_drawn_once() {
    let node = Arc::new(square(1.0, Color::WHITE));
    let reads = Reads::of(&[reading(&node, 4)], true);
    let drawn = Cell::new(0);
    let moved = Affine::translate((1.0, 0.0));
    for transform in [Affine::IDENTITY, moved, Affine::IDENTITY, moved] {
        read(&reads, &node, transform, &drawn);
    }
    assert_eq!(drawn.get(), 2);
    assert!(locked(&reads.drawn).is_empty());
}

#[test]
fn equal_nodes_in_other_places_are_drawn_once() {
    // Two inputs that are different nodes, made apart, with the same
    // content: one identity, one drawing.
    let one = Arc::new(square(1.0, Color::WHITE));
    let other = Arc::new(square(1.0, Color::WHITE));
    assert!(!Arc::ptr_eq(&one, &other));
    let reads = Reads::of(&[reading(&one, 1), reading(&other, 1)], true);
    let drawn = Cell::new(0);
    read(&reads, &one, Affine::IDENTITY, &drawn);
    read(&reads, &other, Affine::IDENTITY, &drawn);
    assert_eq!(drawn.get(), 1);
    assert!(locked(&reads.drawn).is_empty());
}

#[test]
fn different_nodes_are_drawn_apart_wherever_they_were() {
    // A node let go and another made where it was: identities never come
    // from addresses, so the new node is drawn, never the old drawing.
    let drawn = Cell::new(0);
    let first = Arc::new(square(1.0, Color::WHITE));
    let reads = Reads::of(&[reading(&first, 2)], true);
    read(&reads, &first, Affine::IDENTITY, &drawn);
    drop(reads);
    drop(first);
    for side in [2.0, 3.0, 4.0] {
        let next = Arc::new(square(side, Color::WHITE));
        let reads = Reads::of(&[reading(&next, 2), reading(&next, 0)], true);
        let before = drawn.get();
        read(&reads, &next, Affine::IDENTITY, &drawn);
        assert_eq!(drawn.get(), before + 1, "a new node is drawn");
    }
    // In one frame, two nodes that differ in one value are two drawings.
    let red = Arc::new(square(1.0, Color::rgba(1.0, 0.0, 0.0, 1.0)));
    let white = Arc::new(square(1.0, Color::WHITE));
    let reads = Reads::of(&[reading(&red, 2), reading(&white, 2)], true);
    let before = drawn.get();
    for node in [&red, &white, &red, &white] {
        read(&reads, node, Affine::IDENTITY, &drawn);
    }
    assert_eq!(drawn.get(), before + 2);
}

#[test]
fn reads_inside_a_read_node_are_counted_once() {
    let inner = Arc::new(square(1.0, Color::WHITE));
    let outer = Arc::new(reading(&inner, 2));
    let reads = Reads::of(&[reading(&outer, 2)], true);
    let mut ids = Identities::default();
    let left = locked(&reads.left);
    assert_eq!(left.get(&ids.list(std::slice::from_ref(&*outer))), Some(&2));
    assert_eq!(left.get(&ids.list(std::slice::from_ref(&*inner))), Some(&2));
}

#[test]
fn a_matte_source_shared_by_layers_is_one_use_each() {
    let source = || square(3.0, Color::WHITE);
    let matted = || {
        let mut layer = Layer::new(vec![square(1.0, Color::WHITE)]);
        layer.matte = Some(Matte {
            source: Box::new(source()),
            mode: MatteMode::Alpha,
        });
        Node::Layer(layer)
    };
    let reads = Reads::of(&[matted(), matted(), matted()], true);
    let mut ids = Identities::default();
    let id = ids.list(&[source()]);
    assert_eq!(locked(&reads.left).get(&id), Some(&3));
}

#[test]
fn children_of_layers_drawn_alone_are_counted_by_what_they_draw() {
    // Three layers with the same children, not marked as sharing them,
    // each working its content as pixels.
    let layer = || {
        let mut layer = Layer::new(vec![square(2.0, Color::WHITE)]);
        layer.effects = vec![
            Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(2.0))])
                .expect("a known effect"),
        ];
        Node::Layer(layer)
    };
    let nodes = [layer(), layer(), layer()];
    let Node::Layer(first) = &nodes[0] else {
        unreachable!("a layer")
    };
    assert!(crate::render::draws_children_alone(first, true));
    let reads = Reads::of(&nodes, true);
    let mut ids = Identities::default();
    assert_eq!(
        locked(&reads.left).get(&ids.list(&first.children)),
        Some(&3)
    );
}

#[test]
fn finished_layer_children_are_counted_as_floated_at_fast_quality() {
    use crate::list::{Finish, ShadowFinish};
    let blur = Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(2.0))])
        .expect("a known effect");
    let fill = Effect::new("fill", &[]).expect("a known effect");
    let mut grandchild = Layer::new(vec![square(2.0, Color::WHITE)]);
    grandchild.effects = vec![blur];
    let mut child = Layer::new(vec![Node::Layer(grandchild)]);
    child.effects = vec![fill];
    let finished = || {
        let mut layer = Layer::new(vec![Node::Layer(child.clone())]);
        layer.finishes = vec![Finish::Shadow(ShadowFinish {
            color: Color::BLACK,
            opacity: 1.0,
            direction: 150.0,
            distance: 0.0,
            size: 0.0,
            spread: 0.0,
            noise: 0.0,
            mode: crate::blend::BlendMode::Normal,
            knockout: true,
            range: 1.0,
        })];
        Node::Layer(layer)
    };
    assert!(!crate::render::draws_children_alone(&child, false));
    assert!(crate::render::draws_children_alone(&child, true));
    let nodes = [finished(), finished()];
    let reads = Reads::of(&nodes, false);
    let mut ids = Identities::default();
    assert_eq!(
        locked(&reads.left).get(&ids.list(&child.children)),
        Some(&2)
    );
}

#[test]
fn same_node_drawn_as_bytes_and_floats_uses_separate_entries() {
    let node = Arc::new(square(1.0, Color::WHITE));
    let reads = Reads::of(&[reading(&node, 2)], true);
    let drawn = Cell::new(0);
    read_at(&reads, &node, Affine::IDENTITY, false, &drawn);
    read_at(&reads, &node, Affine::IDENTITY, true, &drawn);
    assert_eq!(drawn.get(), 2);
    assert!(locked(&reads.drawn).is_empty());
    assert!(locked(&reads.left).is_empty());
}

#[test]
fn steep_blended_layer_children_are_counted_as_floated_at_fast_quality() {
    let blur = Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(2.0))])
        .expect("a known effect");
    let fill = Effect::new("fill", &[]).expect("a known effect");
    let mut grandchild = Layer::new(vec![square(2.0, Color::WHITE)]);
    grandchild.effects = vec![blur];
    let mut child = Layer::new(vec![Node::Layer(grandchild)]);
    child.effects = vec![fill];
    let steep = || {
        let mut layer = Layer::new(vec![Node::Layer(child.clone())]);
        layer.blend = crate::blend::BlendMode::ColorDodge;
        Node::Layer(layer)
    };
    assert!(!crate::render::draws_children_alone(&child, false));
    assert!(crate::render::draws_children_alone(&child, true));
    let nodes = [steep(), steep()];
    let reads = Reads::of(&nodes, false);
    let mut ids = Identities::default();
    assert_eq!(
        locked(&reads.left).get(&ids.list(&child.children)),
        Some(&2)
    );
}

#[test]
fn steep_effect_layer_children_are_counted_as_floated_at_fast_quality() {
    let blur = Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(2.0))])
        .expect("a known effect");
    let fill = Effect::new("fill", &[]).expect("a known effect");
    let dodge_idx = u8::try_from(
        crate::composite::COMPOSITE_MODES
            .iter()
            .position(|m| *m == "color-dodge")
            .expect("color-dodge"),
    )
    .expect("fits in u8");
    let steep_orig = Effect::new(
        "composite-original",
        &[("mode", ParamValue::Choice(dodge_idx))],
    )
    .expect("composite-original");
    let burn_idx = u8::try_from(
        crate::generate::GENERATOR_MODES
            .iter()
            .position(|m| *m == "color-burn")
            .expect("color-burn"),
    )
    .expect("fits in u8");
    let steep_grid = Effect::new("grid", &[("mode", ParamValue::Choice(burn_idx))]).expect("grid");

    let mut grandchild = Layer::new(vec![square(2.0, Color::WHITE)]);
    grandchild.effects = vec![blur];
    let mut child = Layer::new(vec![Node::Layer(grandchild)]);
    child.effects = vec![fill];

    let mut fx_layer = Layer::new(vec![Node::Layer(child.clone())]);
    fx_layer.effects = vec![steep_orig];

    let sibling = Layer::new(vec![Node::Layer(child.clone())]);
    let mut adjust = Layer::new(Vec::new());
    adjust.adjust = true;
    adjust.effects = vec![steep_grid];

    let nodes = [
        Node::Layer(fx_layer),
        Node::Layer(sibling),
        Node::Layer(adjust),
    ];
    let reads = Reads::of(&nodes, false);
    let mut ids = Identities::default();
    assert_eq!(
        locked(&reads.left).get(&ids.list(&child.children)),
        Some(&2)
    );
}

#[test]
fn steep_effect_input_layer_is_counted_as_floated_at_fast_quality() {
    let blur = Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(2.0))])
        .expect("a known effect");
    let fill = Effect::new("fill", &[]).expect("a known effect");
    let mut grandchild = Layer::new(vec![square(2.0, Color::WHITE)]);
    grandchild.effects = vec![blur];
    let mut child = Layer::new(vec![Node::Layer(grandchild)]);
    child.effects = vec![fill];

    let target_with = |extra: Node| {
        let matte_input = Arc::new(Node::Layer(Layer::new(vec![
            Node::Layer(child.clone()),
            extra,
        ])));
        let steep_matte = Effect::new(
            "set-matte",
            &[
                ("channel", ParamValue::Choice(5)),
                ("composite", ParamValue::Choice(0)),
            ],
        )
        .expect("set-matte")
        .with_input(matte_input);
        let mut target = Layer::new(vec![square(2.0, Color::WHITE)]);
        target.effects = vec![steep_matte];
        Node::Layer(target)
    };

    let nodes = [
        target_with(square(1.0, Color::BLACK)),
        target_with(square(3.0, Color::BLACK)),
    ];
    assert!(!crate::render::draws_children_alone(&child, false));
    assert!(crate::render::draws_children_alone(&child, true));
    let reads = Reads::of(&nodes, false);
    let mut ids = Identities::default();
    assert_eq!(
        locked(&reads.left).get(&ids.list(&child.children)),
        Some(&2)
    );
}

#[test]
fn steep_lighting_and_map_effect_layers_are_counted_as_floated_at_fast_quality() {
    let blur = Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(2.0))])
        .expect("a known effect");
    let fill = Effect::new("fill", &[]).expect("a known effect");
    let mut grandchild = Layer::new(vec![square(2.0, Color::WHITE)]);
    grandchild.effects = vec![blur];
    let mut child = Layer::new(vec![Node::Layer(grandchild)]);
    child.effects = vec![fill];

    let light_sweep = Effect::new(
        "light-sweep",
        &[
            ("intensity", ParamValue::Number(0.0)),
            ("edge-intensity", ParamValue::Number(5.0)),
        ],
    )
    .expect("light-sweep");
    let mut sweep_layer = Layer::new(vec![Node::Layer(child.clone())]);
    sweep_layer.effects = vec![light_sweep];

    let map_with = |extra: Node| {
        Arc::new(Node::Layer(Layer::new(vec![
            Node::Layer(child.clone()),
            extra,
        ])))
    };
    let mut displace_layer = Layer::new(vec![square(2.0, Color::WHITE)]);
    displace_layer.effects = vec![
        Effect::new(
            "displacement-map",
            &[("horizontal", ParamValue::Number(8.0))],
        )
        .expect("displacement-map")
        .with_input(map_with(square(1.0, Color::BLACK))),
    ];
    let mut compound_layer = Layer::new(vec![square(2.0, Color::WHITE)]);
    compound_layer.effects = vec![
        Effect::new("compound-blur", &[("blurriness", ParamValue::Number(8.0))])
            .expect("compound-blur")
            .with_input(map_with(square(3.0, Color::BLACK))),
    ];

    let nodes = [
        Node::Layer(sweep_layer),
        Node::Layer(displace_layer),
        Node::Layer(compound_layer),
    ];
    assert!(!crate::render::draws_children_alone(&child, false));
    assert!(crate::render::draws_children_alone(&child, true));
    let reads = Reads::of(&nodes, false);
    let mut ids = Identities::default();
    assert_eq!(
        locked(&reads.left).get(&ids.list(&child.children)),
        Some(&3)
    );
}
