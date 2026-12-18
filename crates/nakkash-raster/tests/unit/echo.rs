//! Unit tests for `src/echo.rs`: operators, geometric decay, empty samples,
//! patch accumulation, identity hashing, and projected extent growth.

use std::sync::Arc;

use vello_cpu::kurbo::{Rect, Shape};

use super::*;
use crate::effect::{Effect, ParamValue};
use crate::identity::{Id, Identities};
use crate::list::{Frame, Layer, Node, PathDraw};
use crate::projected::{Extent, extent};
use crate::render::{RenderOptions, render_with};
use crate::style::{Color, DrawStyle, FillRule, Paint};

fn rect_node(rect: Rect, color: Color) -> Node {
    Node::Path(PathDraw {
        path: rect.to_path(0.1),
        paint: Paint::Solid(color),
        style: DrawStyle::Fill(FillRule::NonZero),
    })
}

fn solid_pixels(w: u16, h: u16, pixel: Pixel) -> Pixels {
    Pixels::made(w, h, |_| pixel)
}

fn id(node: &Node) -> Id {
    Identities::default().node(node)
}

#[allow(clippy::too_many_arguments)]
fn render_echo(
    base_rect: Rect,
    base_color: Color,
    echoes: Vec<EchoSample>,
    count: f32,
    intensity: f32,
    decay: f32,
    operator: u8,
    mix: f32,
) -> Vec<u8> {
    let echo = Effect::new(
        "echo",
        &[
            ("count", ParamValue::Number(count)),
            ("time", ParamValue::Number(-0.1)),
            ("intensity", ParamValue::Number(intensity)),
            ("decay", ParamValue::Number(decay)),
            ("operator", ParamValue::Choice(operator)),
        ],
    )
    .unwrap()
    .with_mix(mix)
    .unwrap()
    .with_echoes(echoes);
    let layer = Layer {
        effects: vec![echo],
        ..Layer::new(vec![rect_node(base_rect, base_color)])
    };
    let frame = Frame {
        background: None,
        nodes: vec![Node::Layer(layer)],
        ..Frame::default()
    };
    render_with(&frame, 32, 32, RenderOptions::GOLDEN)
        .unwrap()
        .pixels()
        .to_vec()
}

fn px_at(rgba: &[u8], x: usize, y: usize) -> [u8; 4] {
    let i = (y * 32 + x) * 4;
    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
}

#[test]
fn echo_operators_combine_current_and_samples_accurately() {
    let cur_rect = Rect::new(4.0, 4.0, 20.0, 20.0);
    let e1_rect = Rect::new(12.0, 4.0, 28.0, 20.0);
    let half = 128.0 / 255.0;
    let cur_color = Color::rgba(1.0, 1.0, 0.0, half);
    let e1_color = Color::rgba(0.0, 1.0, 1.0, half);
    let e1_node = Arc::new(Node::Layer(Layer::new(vec![rect_node(e1_rect, e1_color)])));
    // Overlapping region is x in [12..20), y in [4..20), e.g. pixel (16, 12).
    // Current-only pixel: (8, 12). Echo-only pixel: (24, 12).

    // 0: add -> overlap premul ~= [0.5, 1.0, 0.5, 1.0] -> straight = [128, 255, 128, 255]
    let add = render_echo(
        cur_rect,
        cur_color,
        vec![EchoSample::Node(Arc::clone(&e1_node))],
        1.0,
        1.0,
        1.0,
        0,
        1.0,
    );
    assert_eq!(px_at(&add, 16, 12), [128, 255, 128, 255]);
    assert_eq!(px_at(&add, 8, 12), [255, 255, 0, 128]);
    assert_eq!(px_at(&add, 24, 12), [0, 255, 255, 128]);

    // 1: maximum -> overlap premul = [half, half, half, half] -> straight = [255, 255, 255, 128]
    let max_px = render_echo(
        cur_rect,
        cur_color,
        vec![EchoSample::Node(Arc::clone(&e1_node))],
        1.0,
        1.0,
        1.0,
        1,
        1.0,
    );
    assert_eq!(px_at(&max_px, 16, 12), [255, 255, 255, 128]);
    assert_eq!(px_at(&max_px, 8, 12), [255, 255, 0, 128]);

    // 2: minimum -> only overlap non-zero; outside overlap becomes transparent [0,0,0,0]
    // overlap premul = [0.0, half, 0.0, half] -> straight = [0, 255, 0, 128]
    let min_px = render_echo(
        cur_rect,
        cur_color,
        vec![EchoSample::Node(Arc::clone(&e1_node))],
        1.0,
        1.0,
        1.0,
        2,
        1.0,
    );
    assert_eq!(px_at(&min_px, 16, 12), [0, 255, 0, 128]);
    assert_eq!(px_at(&min_px, 8, 12), [0, 0, 0, 0]);
    assert_eq!(px_at(&min_px, 24, 12), [0, 0, 0, 0]);

    // 3: screen -> overlap ~ [170, 255, 170, 192]
    let screen = render_echo(
        cur_rect,
        cur_color,
        vec![EchoSample::Node(Arc::clone(&e1_node))],
        1.0,
        1.0,
        1.0,
        3,
        1.0,
    );
    assert_eq!(px_at(&screen, 16, 12), [170, 255, 170, 192]);

    // 4: in-back (current behind echo -> echo1 OVER current)
    let in_back = render_echo(
        cur_rect,
        cur_color,
        vec![EchoSample::Node(Arc::clone(&e1_node))],
        1.0,
        1.0,
        1.0,
        4,
        1.0,
    );
    assert_eq!(px_at(&in_back, 16, 12), [85, 255, 170, 192]);

    // 5: in-front (current in front -> current OVER echo1)
    let in_front = render_echo(
        cur_rect,
        cur_color,
        vec![EchoSample::Node(Arc::clone(&e1_node))],
        1.0,
        1.0,
        1.0,
        5,
        1.0,
    );
    assert_eq!(px_at(&in_front, 16, 12), [170, 255, 85, 192]);

    // 6: blend -> (cur + e1) / 2 -> [128, 255, 128, 128]
    let blend = render_echo(
        cur_rect,
        cur_color,
        vec![EchoSample::Node(Arc::clone(&e1_node))],
        1.0,
        1.0,
        1.0,
        6,
        1.0,
    );
    assert_eq!(px_at(&blend, 16, 12), [128, 255, 128, 128]);
    assert_eq!(px_at(&blend, 8, 12), [255, 255, 0, 64]);
}

#[test]
fn decay_and_intensity_scale_geometrically_without_nan() {
    let base = solid_pixels(4, 4, [0.8, 0.4, 0.2, 1.0]);
    let s1 = solid_pixels(4, 4, [0.4, 0.2, 0.0, 1.0]);
    let s2 = solid_pixels(4, 4, [0.4, 0.4, 0.4, 1.0]);

    let mut acc = EchoAccum::new(&base, 0.5, EchoOperator::Add, 3);
    acc.accumulate_full(&s1, weight(0.5, 0.5, 1)); // w1 = 0.25 -> +[0.1, 0.05, 0, 0.25]
    acc.accumulate_full(&s2, weight(0.5, 0.5, 2)); // w2 = 0.125 -> +[0.05, 0.05, 0.05, 0.125]
    let out = acc.finish();
    let p = out.data()[0];
    assert!((p[0] - 0.55).abs() < 1e-5, "{p:?}");
    assert!((p[1] - 0.30).abs() < 1e-5, "{p:?}");
    assert!((p[2] - 0.15).abs() < 1e-5, "{p:?}");
    assert!((p[3] - 0.875).abs() < 1e-5, "{p:?}");

    // Large decay and huge k never produce NaN (inf * 0 -> finite clamped weight).
    let w_big = weight(1.0, 100.0, 5000);
    assert!(w_big.is_finite());
    assert_eq!(weight(0.5, 0.0, 0), 0.5);
    assert_eq!(weight(0.5, 0.0, 1), 0.0);
}

#[test]
fn empty_samples_count_zero_current_and_mix_behave_as_specified() {
    let cur_rect = Rect::new(4.0, 4.0, 16.0, 16.0);
    let red = Color::rgba(1.0, 0.0, 0.0, 1.0);

    // count = 0 with intensity = 0.5 halves the current frame under Add.
    let zero_count = render_echo(cur_rect, red, vec![], 0.0, 0.5, 1.0, 0, 1.0);
    assert_eq!(px_at(&zero_count, 10, 10), [255, 0, 0, 128]);

    // EchoSample::Current doubles with Add.
    let cur_sample = render_echo(
        cur_rect,
        Color::rgba(1.0, 0.5, 0.0, 102.0 / 255.0),
        vec![EchoSample::Current],
        1.0,
        1.0,
        1.0,
        0,
        1.0,
    );
    assert_eq!(px_at(&cur_sample, 10, 10), [255, 128, 0, 204]);

    // EchoSample::Empty dilutes Blend (count=1 -> divide by 2) and zeroes Minimum.
    let empty_blend = render_echo(
        cur_rect,
        red,
        vec![EchoSample::Empty],
        1.0,
        1.0,
        1.0,
        6,
        1.0,
    );
    assert_eq!(px_at(&empty_blend, 10, 10), [255, 0, 0, 128]);
    let empty_min = render_echo(
        cur_rect,
        red,
        vec![EchoSample::Empty],
        1.0,
        1.0,
        1.0,
        2,
        1.0,
    );
    assert_eq!(px_at(&empty_min, 10, 10), [0, 0, 0, 0]);

    // mix = 0 leaves the layer untouched, mix = 0.5 blends 50%.
    let mix_zero = render_echo(
        cur_rect,
        red,
        vec![EchoSample::Empty],
        1.0,
        1.0,
        1.0,
        2,
        0.0,
    );
    assert_eq!(px_at(&mix_zero, 10, 10), [255, 0, 0, 255]);
    let mix_half = render_echo(
        cur_rect,
        red,
        vec![EchoSample::Empty],
        1.0,
        1.0,
        1.0,
        2,
        0.5,
    );
    assert_eq!(px_at(&mix_half, 10, 10), [255, 0, 0, 128]);
}

#[test]
fn patch_accumulation_matches_full_grid_including_minimum() {
    let base = solid_pixels(8, 8, [0.5, 0.25, 0.1, 0.8]);
    let patch = solid_pixels(3, 3, [0.2, 0.6, 0.4, 0.5]);
    let mut full = Pixels::transparent(8, 8);
    for y in 2..5 {
        for x in 3..6 {
            full.data_mut()[y * 8 + x] = [0.2, 0.6, 0.4, 0.5];
        }
    }
    for choice in 0..=6 {
        let op = EchoOperator::from_choice(choice);
        let mut a = EchoAccum::new(&base, 0.9, op, 2);
        a.accumulate_full(&full, 0.7);
        let mut b = EchoAccum::new(&base, 0.9, op, 2);
        b.accumulate_patch(&patch, 3, 2, 0.7);
        assert_eq!(a.finish().data(), b.finish().data(), "operator {choice}");
    }
}

#[test]
fn identity_and_extent_reflect_echo_samples() {
    let mk_layer = |sample: EchoSample| {
        let echo = Effect::new("echo", &[]).unwrap().with_echoes([sample]);
        Layer {
            effects: vec![echo],
            ..Layer::new(vec![rect_node(Rect::new(0.0, 0.0, 4.0, 4.0), Color::WHITE)])
        }
    };
    let n1 = Arc::new(Node::Layer(Layer::new(vec![rect_node(
        Rect::new(20.0, 10.0, 30.0, 25.0),
        Color::WHITE,
    )])));
    let n2 = Arc::new(Node::Layer(Layer::new(vec![rect_node(
        Rect::new(40.0, 10.0, 50.0, 25.0),
        Color::WHITE,
    )])));

    let a = Node::Layer(mk_layer(EchoSample::Empty));
    let b = Node::Layer(mk_layer(EchoSample::Current));
    let c_layer = mk_layer(EchoSample::Node(Arc::clone(&n1)));
    let c = Node::Layer(c_layer.clone());
    let d = Node::Layer(mk_layer(EchoSample::Node(n2)));

    let ida = id(&a);
    let idb = id(&b);
    let idc = id(&c);
    let idd = id(&d);
    assert_eq!(ida, id(&a));
    assert_ne!(ida, idb);
    assert_ne!(idb, idc);
    assert_ne!(idc, idd);

    assert_eq!(
        extent(&c_layer),
        Extent::Box(Rect::new(0.0, 0.0, 30.0, 25.0))
    );
}
