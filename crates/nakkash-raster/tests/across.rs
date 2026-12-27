//! A drawing kept from one frame to the next is the drawing ([D453]): a
//! run of frames drawn warm, each finding what the ones before it left, is
//! the run drawn cold, bit for bit, whatever moves, at either quality and
//! in any budget. And a mask that covers the whole frame cuts nothing.
//!
//! The store is the process's, so these tests take turns.
//!
//! [D453]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D453-a-still-drawing-is-kept-from-one-frame-to-the-next.md

mod common;

use common::{Way, draw_in, turn};
use nakkash_raster::kurbo::{Affine, Circle, Rect, Shape};
use nakkash_raster::{
    Color, DrawStyle, Effect, FillRule, Frame, Image, Layer, LayerMask, MaskMode, Node, Paint,
    ParamValue, PathDraw, Quality, RenderOptions, drawings_reused, memory, render_with,
};
use rstest::rstest;

const WIDTH: u32 = 160;
const HEIGHT: u32 = 120;

fn fill(path: impl Shape, color: [f32; 4]) -> Node {
    Node::Path(PathDraw {
        path: path.to_path(0.1),
        paint: Paint::Solid(Color::rgba(color[0], color[1], color[2], color[3])),
        style: DrawStyle::Fill(FillRule::NonZero),
    })
}

fn number(name: &str, param: &str, value: f32) -> Effect {
    Effect::new(name, &[(param, ParamValue::Number(value))]).expect("a known effect")
}

fn mask(path: impl Shape) -> LayerMask {
    LayerMask {
        path: path.to_path(0.1),
        mode: MaskMode::Add,
        inverted: false,
        opacity: 1.0,
        feather: [0.0; 2],
        expand: 0.0,
        layer: None,
    }
}

/// The blurred shadow of a card.
fn shadow() -> Layer {
    let mut layer = Layer::new(vec![fill(
        Rect::new(40.0, 34.0, 120.0, 96.0),
        [0.1, 0.1, 0.3, 0.6],
    )]);
    layer.effects = vec![number("gaussian-blur", "blurriness", 9.0)];
    layer
}

/// A shadow with one thing about it changed, for each thing a drawing
/// hangs on: no two may be taken for each other.
fn shadows() -> Vec<Layer> {
    let with = |change: &dyn Fn(&mut Layer)| {
        let mut layer = shadow();
        change(&mut layer);
        layer
    };
    vec![
        shadow(),
        with(&|l| {
            l.children = vec![fill(
                Rect::new(40.0, 34.0, 120.0, 96.0),
                [0.2, 0.1, 0.3, 0.6],
            )]
        }),
        with(&|l| {
            l.children = vec![fill(
                Rect::new(40.0, 34.0, 121.0, 96.0),
                [0.1, 0.1, 0.3, 0.6],
            )]
        }),
        with(&|l| l.effects = vec![number("gaussian-blur", "blurriness", 9.5)]),
        with(&|l| l.effects.push(number("glow", "radius", 6.0))),
        with(&|l| l.transform = Affine::translate((0.25, 0.0))),
        with(&|l| l.transform = Affine::rotate_about(0.2, (80.0, 60.0))),
        with(&|l| l.masks = vec![mask(Circle::new((80.0, 60.0), 30.0))]),
        with(&|l| l.masks = vec![mask(Circle::new((80.0, 60.0), 31.0))]),
        with(&|l| l.bounds = Some(Rect::new(40.0, 34.0, 120.0, 96.0))),
        with(&|l| {
            l.motion = vec![Affine::IDENTITY, Affine::translate((6.0, 0.0))];
        }),
        with(&|l| {
            l.motion = vec![Affine::IDENTITY, Affine::translate((0.0, 6.0))];
        }),
        // How a drawing is laid is no part of it.
        with(&|l| l.opacity = 0.5),
    ]
}

fn frame(nodes: Vec<Node>) -> Frame {
    Frame {
        background: Some(Color::rgba(0.97, 0.96, 0.92, 1.0)),
        nodes,
        ..Frame::default()
    }
}

fn draw(frame: &Frame, options: RenderOptions) -> Image {
    render_with(frame, WIDTH, HEIGHT, options).expect("drawn")
}

/// Each of `frames` drawn with nothing kept from the one before it.
fn cold(frames: &[Frame], options: RenderOptions) -> Vec<Image> {
    let draw = |frame| {
        memory::settle();
        draw(frame, options)
    };
    let images = frames.iter().map(draw).collect();
    memory::settle();
    images
}

const FAST: RenderOptions = RenderOptions {
    quality: Quality::Fast,
    ..RenderOptions::GOLDEN
};

#[rstest]
fn frames_drawn_warm_are_the_frames_drawn_cold(
    #[values(Way::Off, Way::On, Way::Poisoned(0xFF))] way: Way,
    #[values(RenderOptions::default(), RenderOptions::GOLDEN, FAST)] options: RenderOptions,
    #[values(None, Some(0), Some(3 << 20))] budget: Option<u64>,
) {
    let _turn = turn();
    draw_in(way);
    let frames: Vec<Frame> = shadows()
        .into_iter()
        .map(|layer| frame(vec![Node::Layer(layer)]))
        .collect();
    let cold = cold(&frames, options);
    if let Some(bytes) = budget {
        memory::set_budget(bytes);
    }
    let before = drawings_reused();
    for round in 0..4 {
        for (i, (frame, cold)) in frames.iter().zip(&cold).enumerate() {
            assert!(
                draw(frame, options) == *cold,
                "shadow {i} of round {round}, {way:?}, {options:?}, {budget:?}"
            );
        }
    }
    let reused = drawings_reused() - before;
    match budget {
        // The last shadow shares the first one's drawing.
        None => assert!(reused >= 2 * frames.len() as u64, "{reused} reused"),
        Some(0) => assert_eq!(reused, 0, "no room, nothing kept"),
        Some(_) => {}
    }
}

#[test]
fn a_still_shadow_behind_what_moves_is_worked_out_twice() {
    let _turn = turn();
    let frames: Vec<Frame> = (0..12)
        .map(|i| {
            let mut card = Layer::new(vec![fill(
                Circle::new((80.0, 60.0), 20.0),
                [0.9, 0.3, 0.2, 1.0],
            )]);
            card.transform = Affine::translate((f64::from(i) * 1.7, 0.0));
            frame(vec![Node::Layer(shadow()), Node::Layer(card)])
        })
        .collect();
    let options = RenderOptions::default();
    let cold = cold(&frames, options);
    let before = drawings_reused();
    let warm: Vec<Image> = frames.iter().map(|frame| draw(frame, options)).collect();
    assert!(warm == cold);
    assert_eq!(drawings_reused() - before, 10);
    // Kept between frames, it is counted, and gone at the end of a job.
    assert!(memory::kept_across() > 0);
    memory::settle();
    assert_eq!(memory::kept_across(), 0);
}

/// A still drawing in each place that reads what was drawn: what an
/// adjustment is held to, a matte, a map, a layer in a layer, a plane.
#[rstest]
fn a_kept_drawing_is_read_as_a_drawing_is(
    #[values(RenderOptions::default(), RenderOptions::GOLDEN, FAST)] options: RenderOptions,
) {
    use nakkash_raster::{Homography, Matte, MatteMode, Projection};
    use std::sync::Arc;
    let _turn = turn();
    let below = || fill(Rect::new(10.0, 10.0, 150.0, 80.0), [0.8, 0.5, 0.2, 1.0]);
    let still = || Node::Layer(shadow());
    let mut adjusting = Layer::new(vec![still()]);
    adjusting.adjust = true;
    adjusting.effects = vec![number("gaussian-blur", "blurriness", 4.0)];
    let mut matted = Layer::new(vec![below()]);
    matted.matte = Some(Matte {
        source: Box::new(still()),
        mode: MatteMode::Alpha,
    });
    let mut mapped = Layer::new(vec![below()]);
    mapped.effects =
        vec![number("displacement-map", "horizontal", 9.0).with_input(Arc::new(still()))];
    let mut nested = Layer::new(vec![still()]);
    nested.effects = vec![number("glow", "radius", 5.0)];
    nested.masks = vec![mask(Circle::new((80.0, 60.0), 40.0))];
    let mut plane = Layer::new(vec![still()]);
    plane.projection = Some(Projection::new(Homography::from(Affine::rotate(0.1))));
    let layers = [adjusting, matted, mapped, nested, plane];
    let frames: Vec<Frame> = layers
        .into_iter()
        .map(|layer| frame(vec![below(), Node::Layer(layer)]))
        .collect();
    let cold = cold(&frames, options);
    let before = drawings_reused();
    for round in 0..4 {
        for (i, (frame, cold)) in frames.iter().zip(&cold).enumerate() {
            assert!(draw(frame, options) == *cold, "layer {i}, round {round}");
        }
    }
    assert!(drawings_reused() > before);
}

/// Masks that hold the whole frame cut nothing, and one that ends off it
/// leaves nothing: as when each is worked out px by px, which a growth of
/// 1 px that changes no px here asks for.
#[rstest]
#[case::on_the_border(Rect::new(0.0, 0.0, 160.0, 120.0).to_path(0.1))]
#[case::past_it(Rect::new(-30.0, -7.5, 200.3, 121.0).to_path(0.1))]
#[case::a_circle_round_it(Circle::new((80.0, 60.0), 300.0).to_path(0.1))]
#[case::beside_it(Rect::new(170.0, 0.0, 300.0, 120.0).to_path(0.1))]
fn a_mask_whose_edge_misses_the_frame_draws_as_px_by_px(
    #[case] path: nakkash_raster::kurbo::BezPath,
    #[values(RenderOptions::default(), RenderOptions::GOLDEN, FAST)] options: RenderOptions,
    #[values(1.0, 0.4)] opacity: f32,
    #[values(false, true)] inverted: bool,
) {
    let _turn = turn();
    let masked = |expand: f32| {
        let mut layer = Layer::new(vec![
            fill(Rect::new(0.0, 0.0, 160.0, 120.0), [0.2, 0.5, 0.4, 1.0]),
            fill(Circle::new((61.3, 47.9), 33.3), [0.9, 0.8, 0.1, 0.7]),
        ]);
        layer.masks = vec![LayerMask {
            expand,
            opacity,
            inverted,
            ..mask(path.clone())
        }];
        frame(vec![Node::Layer(layer)])
    };
    assert!(draw(&masked(0.0), options) == draw(&masked(1.0), options));
}
