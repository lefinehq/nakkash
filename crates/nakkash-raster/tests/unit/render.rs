//! Unit tests for `src/render.rs`: sizes, settings, and the colours that
//! compositing gives, checked as numbers.

use super::*;
use crate::blend::BlendMode;
use crate::effect::{Effect, ParamValue};
use crate::list::{Clip, Shared};
use crate::style::{FillRule, Paint};
use rstest::rstest;
use vello_cpu::kurbo::{Rect, Shape};

/// A square covering the whole of a `side`-pixel frame in `color`.
fn cover(side: f64, color: Color) -> Node {
    Node::Path(PathDraw {
        path: Rect::new(0.0, 0.0, side, side).to_path(0.1),
        paint: Paint::Solid(color),
        style: DrawStyle::Fill(FillRule::NonZero),
    })
}

/// The centre pixel of `frame` drawn at 8x8 with golden options.
fn centre(frame: &Frame) -> [u8; 4] {
    render_with(frame, 8, 8, RenderOptions::GOLDEN)
        .unwrap()
        .pixel(4, 4)
        .unwrap()
}

/// Whether two pixels differ by at most one step per channel.
fn near(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 1)
}

#[rstest]
#[case::zero_width(0, 8)]
#[case::zero_height(8, 0)]
#[case::beyond_sixteen_bits(70_000, 8)]
fn sizes_must_fit_sixteen_bits_and_not_be_zero(#[case] w: u32, #[case] h: u32) {
    let e = render(&Frame::default(), w, h).unwrap_err();
    assert_eq!(e.kind, Kind::OutOfRange, "{w}x{h}");
    assert_eq!(e.expected.as_deref(), Some("1 to 65408 pixels"));
}

#[test]
fn linear_blending_is_reported_not_faked() {
    let frame = Frame {
        blending: Blending::Linear,
        ..Frame::default()
    };
    let e = render(&frame, 8, 8).unwrap_err();
    assert_eq!(e.kind, Kind::Invalid);
    assert!(e.message.contains("not supported yet"), "{e}");
}

#[test]
fn the_background_fills_the_frame_and_defaults_to_transparent() {
    let red = Frame {
        background: Some(Color::rgba(1.0, 0.0, 0.0, 1.0)),
        ..Frame::default()
    };
    assert_eq!(centre(&red), [255, 0, 0, 255]);
    assert_eq!(centre(&Frame::default()), [0, 0, 0, 0]);
}

#[test]
fn layer_opacity_and_a_transparent_layer() {
    let half = Layer {
        opacity: 0.5,
        ..Layer::new(vec![cover(8.0, Color::BLACK)])
    };
    let frame = Frame {
        background: Some(Color::WHITE),
        nodes: vec![Node::Layer(half)],
        ..Frame::default()
    };
    assert!(
        near(centre(&frame), [128, 128, 128, 255]),
        "{:?}",
        centre(&frame)
    );
    let gone = Layer {
        opacity: 0.0,
        ..Layer::new(vec![cover(8.0, Color::BLACK)])
    };
    let frame = Frame {
        background: Some(Color::WHITE),
        nodes: vec![Node::Layer(gone)],
        ..Frame::default()
    };
    assert_eq!(centre(&frame), [255, 255, 255, 255]);
}

#[test]
fn a_blend_mode_combines_with_what_is_below() {
    let top = Layer {
        blend: BlendMode::Multiply,
        ..Layer::new(vec![cover(8.0, Color::rgba(0.5, 1.0, 1.0, 1.0))])
    };
    let frame = Frame {
        background: Some(Color::rgba(1.0, 0.5, 1.0, 1.0)),
        nodes: vec![Node::Layer(top)],
        ..Frame::default()
    };
    assert!(
        near(centre(&frame), [128, 128, 255, 255]),
        "{:?}",
        centre(&frame)
    );
}

/// A square of `color` from `x0` to `x1` across an 8-pixel frame, full
/// height.
fn band(x0: f64, x1: f64, color: Color) -> Node {
    Node::Path(PathDraw {
        path: Rect::new(x0, 0.0, x1, 8.0).to_path(0.1),
        paint: Paint::Solid(color),
        style: DrawStyle::Fill(FillRule::NonZero),
    })
}

/// `fast` draws in 8 bits where `precise` keeps floats, and rounds each
/// product of two 8-bit values to the nearest level (D226). Sixteen faint
/// bands with fractional, anti-aliased edges, each laid over what the ones
/// before left, stay within a level of `precise`; rounding every step up
/// added about half a level a band, which a faint band hardly lets fade,
/// and drew the stack levels too bright.
#[test]
fn fast_stays_within_a_level_of_precise_under_stacked_faint_bands() {
    let mut nodes = vec![cover(32.0, Color::rgba(0.94, 0.55, 0.04, 1.0))];
    // Each band's premultiplied colour is whole 8-bit levels, so only the
    // laying rounds.
    let level = |premultiplied: u32| (premultiplied % 33) as f32 / 32.0;
    for i in 0..16 {
        let x0 = 0.37 + f64::from(i) * 0.61;
        let [r, g, b] = [i * 7 + 3, 29 - i, i * 11 + 5].map(level);
        nodes.push(Node::Path(PathDraw {
            path: Rect::new(x0, 0.0, x0 + 19.53, 8.0).to_path(0.1),
            paint: Paint::Solid(Color::rgba(r, g, b, 32.0 / 255.0)),
            style: DrawStyle::Fill(FillRule::NonZero),
        }));
    }
    let frame = Frame {
        nodes,
        ..Frame::default()
    };
    let draw = |quality| {
        let options = RenderOptions {
            quality,
            simd: Simd::Portable,
            dither: false,
        };
        render_with(&frame, 32, 8, options).unwrap()
    };
    let (fast, precise) = (draw(Quality::Fast), draw(Quality::Precise));
    // Where every band covers the whole px, so no coverage rounds.
    for x in 10..20 {
        let (f, p) = (fast.pixel(x, 4).unwrap(), precise.pixel(x, 4).unwrap());
        assert!(near(f, p), "x {x}: fast {f:?}, precise {p:?}");
    }
}

/// A layer laid by `linear-light`, `b + 2s - 1`, moves what is laid twice
/// as far as its colour moves, so the 8-bit rounding of the layer drawn
/// `fast` would show past a level; such a layer is drawn in floats at
/// either quality (D274). A faint, anti-aliased fill over black (repro
/// `3516d7d3e703`: 3 levels apart before) draws the same at both.
#[test]
fn a_layer_a_steep_blend_lays_draws_the_same_at_either_quality() {
    assert!(BlendMode::named("linear-light").unwrap().steep());
    assert!(!BlendMode::named("subtract").unwrap().steep());
    // One faint rectangle a column, each ending a 64th of a px further
    // into its last px, so the columns sweep that px's coverage.
    let faint: Vec<Node> = (0..64)
        .map(|i| {
            let x = f64::from(i);
            Node::Path(PathDraw {
                path: Rect::new(x, 0.0, x + f64::from(i) / 64.0, 8.0).to_path(0.1),
                paint: Paint::Solid(Color::rgba(142.0 / 255.0, 0.24, 0.39, 0.59)),
                style: DrawStyle::Fill(FillRule::NonZero),
            })
        })
        .collect();
    let frame = Frame {
        background: Some(Color::rgba(0.0, 0.0, 0.0, 1.0)),
        nodes: vec![Node::Layer(Layer {
            blend: BlendMode::named("linear-light").unwrap(),
            ..Layer::new(faint)
        })],
        ..Frame::default()
    };
    let draw = |quality| {
        let options = RenderOptions {
            quality,
            simd: Simd::Portable,
            dither: false,
        };
        render_with(&frame, 64, 8, options).unwrap()
    };
    let (fast, precise) = (draw(Quality::Fast), draw(Quality::Precise));
    for x in 0..64 {
        let (f, p) = (fast.pixel(x, 4).unwrap(), precise.pixel(x, 4).unwrap());
        assert_eq!(f, p, "x {x}");
    }
}

/// A layer laid by a mode only the float canvas lays moves what is below
/// onto that canvas. A layer drawn as pixels after it, a projected one or
/// one with an effect, still blends with what is there ([D336]): every mode
/// draws at `fast` what it draws `precise`.
///
/// [D336]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D336-a-projected-layer-blends-with-the-float-canvas-at-fast-quality.md
#[rstest]
#[case::flat(false, 1.0)]
#[case::projected(true, 1.0)]
#[case::projected_and_faint(true, 0.5)]
fn a_layer_blends_with_what_the_float_canvas_holds(#[case] plane: bool, #[case] opacity: f32) {
    let subtract = BlendMode::named("subtract").unwrap();
    assert!(subtract.laid_in_floats());
    for spec in crate::blend::BLEND_MODES {
        let mut above = Layer::new(vec![cover(8.0, Color::rgba(0.5, 0.25, 0.125, 1.0))]);
        above.blend = spec.mode;
        above.opacity = opacity;
        above.projection = plane.then(|| Projection::new(Homography::IDENTITY));
        let frame = Frame {
            background: Some(Color::rgba(1.0, 1.0, 1.0, 1.0)),
            nodes: vec![
                Node::Layer(Layer {
                    blend: subtract,
                    ..Layer::new(vec![cover(8.0, Color::rgba(0.25, 0.5, 0.75, 1.0))])
                }),
                Node::Layer(above),
            ],
            ..Frame::default()
        };
        let (fast, precise) = (
            centre_at(&frame, Quality::Fast),
            centre_at(&frame, Quality::Precise),
        );
        assert!(
            near(fast, precise),
            "{}: fast {fast:?}, precise {precise:?}",
            spec.name
        );
    }
}

/// A red backdrop under a layer blending by `mode` that draws `shape`, at
/// `quality`: the frame, without a background, so cleared pixels read as
/// clear.
fn stencilled(mode: &str, shape: Node, opacity: f32, quality: Quality) -> Image {
    let frame = Frame {
        nodes: vec![
            cover(8.0, Color::rgba(1.0, 0.0, 0.0, 1.0)),
            Node::Layer(Layer {
                blend: BlendMode::named(mode).unwrap(),
                opacity,
                ..Layer::new(vec![shape])
            }),
        ],
        ..Frame::default()
    };
    let options = RenderOptions {
        quality,
        simd: Simd::Portable,
        dither: false,
    };
    render_with(&frame, 8, 8, options).unwrap()
}

/// A stencil keeps what is below where it draws and clears it where it
/// does not, its own colour never shown; a silhouette does the reverse.
/// The luma forms read the layer's brightness, a clear pixel as black. Both
/// qualities draw them, on the float canvas.
#[rstest]
fn stencils_keep_and_silhouettes_cut_everything_below(
    #[values(Quality::Precise, Quality::Fast)] quality: Quality,
) {
    let left_white = band(0.0, 4.0, Color::WHITE);
    let at = |image: &Image, x| image.pixel(x, 4).unwrap();
    let stencil = stencilled("stencil-alpha", left_white.clone(), 1.0, quality);
    assert_eq!(at(&stencil, 1), [255, 0, 0, 255], "{quality:?}");
    assert_eq!(at(&stencil, 6), [0, 0, 0, 0], "{quality:?}");
    let silhouette = stencilled("silhouette-alpha", left_white.clone(), 1.0, quality);
    assert_eq!(at(&silhouette, 1), [0, 0, 0, 0], "{quality:?}");
    assert_eq!(at(&silhouette, 6), [255, 0, 0, 255], "{quality:?}");
    // Grey keeps what is below by its luma: about 50 % of it, read back
    // as straight colour.
    let grey = band(0.0, 4.0, Color::rgba(0.5, 0.5, 0.5, 1.0));
    let luma = stencilled("stencil-luma", grey.clone(), 1.0, quality);
    assert!(near(at(&luma, 1), [255, 0, 0, 128]), "{:?}", at(&luma, 1));
    assert_eq!(at(&luma, 6), [0, 0, 0, 0], "{quality:?}");
    let cut = stencilled("silhouette-luma", grey, 1.0, quality);
    assert!(near(at(&cut, 1), [255, 0, 0, 127]), "{:?}", at(&cut, 1));
    assert_eq!(at(&cut, 6), [255, 0, 0, 255], "{quality:?}");
    // The layer's opacity scales the share it gives.
    let half = stencilled("stencil-alpha", left_white, 0.5, quality);
    assert!(near(at(&half, 1), [255, 0, 0, 128]), "{:?}", at(&half, 1));
    assert_eq!(at(&half, 6), [0, 0, 0, 0], "{quality:?}");
}

/// A stencil that draws nothing, transparent or out of the frame, keeps
/// nothing below; a silhouette that draws nothing keeps it all.
#[rstest]
fn a_stencil_drawing_nothing_clears_everything_below(
    #[values(Quality::Precise, Quality::Fast)] quality: Quality,
) {
    let off = band(20.0, 24.0, Color::WHITE);
    let at = |image: &Image| image.pixel(4, 4).unwrap();
    assert_eq!(
        at(&stencilled("stencil-alpha", off.clone(), 1.0, quality)),
        [0; 4]
    );
    let on = band(0.0, 8.0, Color::WHITE);
    assert_eq!(
        at(&stencilled("stencil-luma", on.clone(), 0.0, quality)),
        [0; 4]
    );
    assert_eq!(
        at(&stencilled("silhouette-alpha", on, 0.0, quality)),
        [255, 0, 0, 255]
    );
    assert_eq!(
        at(&stencilled("silhouette-luma", off, 1.0, quality)),
        [255, 0, 0, 255]
    );
}

/// A stencil inside a composition cuts only what that composition draws
/// below it: the composition is laid over the rest whole.
#[rstest]
fn a_stencil_cuts_only_its_own_composition(
    #[values(Quality::Precise, Quality::Fast)] quality: Quality,
) {
    let inner = Layer {
        isolate: true,
        ..Layer::new(vec![
            band(0.0, 8.0, Color::rgba(0.0, 0.0, 1.0, 1.0)),
            Node::Layer(Layer {
                blend: BlendMode::StencilAlpha,
                ..Layer::new(vec![band(0.0, 4.0, Color::WHITE)])
            }),
        ])
    };
    let frame = Frame {
        nodes: vec![
            cover(8.0, Color::rgba(1.0, 0.0, 0.0, 1.0)),
            Node::Layer(inner),
        ],
        ..Frame::default()
    };
    let options = RenderOptions {
        quality,
        simd: Simd::Portable,
        dither: false,
    };
    let image = render_with(&frame, 8, 8, options).unwrap();
    assert_eq!(image.pixel(1, 4), Some([0, 0, 255, 255]), "{quality:?}");
    assert_eq!(image.pixel(6, 4), Some([255, 0, 0, 255]), "{quality:?}");
}

/// Linear light burns below a mid grey and dodges above it, by twice the
/// layer's distance from it.
#[rstest]
fn linear_light_burns_and_dodges_by_twice_the_layer(
    #[values(Quality::Precise, Quality::Fast)] quality: Quality,
) {
    let frame = Frame {
        background: Some(Color::rgba(0.5, 0.5, 0.5, 1.0)),
        nodes: vec![Node::Layer(Layer {
            blend: BlendMode::LinearLight,
            ..Layer::new(vec![
                band(0.0, 4.0, Color::rgba(0.25, 0.5, 1.0, 1.0)),
                band(4.0, 8.0, Color::rgba(0.75, 0.0, 0.6, 1.0)),
            ])
        })],
        ..Frame::default()
    };
    let options = RenderOptions {
        quality,
        simd: Simd::Portable,
        dither: false,
    };
    let image = render_with(&frame, 8, 8, options).unwrap();
    let left = image.pixel(1, 4).unwrap();
    assert!(near(left, [0, 128, 255, 255]), "{quality:?} {left:?}");
    let right = image.pixel(6, 4).unwrap();
    assert!(near(right, [255, 0, 179, 255]), "{quality:?} {right:?}");
}

#[test]
fn the_fill_effect_mixes_towards_its_colour_and_keeps_alpha() {
    let fill = |opacity| {
        Effect::new(
            "fill",
            &[
                ("color", ParamValue::Color(Color::WHITE)),
                ("opacity", ParamValue::Number(opacity)),
            ],
        )
        .unwrap()
    };
    let layer = |opacity, content: Color| {
        Node::Layer(Layer {
            effects: vec![fill(opacity)],
            ..Layer::new(vec![cover(8.0, content)])
        })
    };
    let full = Frame {
        nodes: vec![layer(1.0, Color::rgba(1.0, 0.0, 0.0, 0.5))],
        ..Frame::default()
    };
    assert!(
        near(centre(&full), [255, 255, 255, 128]),
        "{:?}",
        centre(&full)
    );
    let half = Frame {
        nodes: vec![layer(0.5, Color::rgba(1.0, 0.0, 0.0, 1.0))],
        ..Frame::default()
    };
    assert!(
        near(centre(&half), [255, 128, 128, 255]),
        "{:?}",
        centre(&half)
    );
}

/// Fill effect: the colour replaces the layer's, and `layer-opacity`
/// fades the result, alpha too, on the painted path and on pixels alike.
#[test]
fn the_fill_effects_layer_opacity_fades_the_filled_layer_on_both_paths() {
    let fill = |inverted| {
        Effect::new(
            "fill",
            &[
                ("color", ParamValue::Color(Color::rgba(0.6, 0.95, 0.0, 1.0))),
                ("layer-opacity", ParamValue::Number(0.75)),
                ("inverted", ParamValue::Choice(inverted)),
            ],
        )
        .unwrap()
    };
    // Exposure at its rest changes nothing but reads the pixels, so the
    // fill after it runs on them rather than painted over the content.
    let reads = Effect::new("exposure", &[]).unwrap();
    assert!(!fill(0).reads_pixels());
    let white = Node::Path(PathDraw {
        path: Rect::new(0.0, 0.0, 4.0, 8.0).to_path(0.1),
        paint: Paint::Solid(Color::WHITE),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    for inverted in [0, 1] {
        for effects in [vec![fill(inverted)], vec![reads.clone(), fill(inverted)]] {
            let frame = Frame {
                nodes: vec![Node::Layer(Layer {
                    effects,
                    bounds: Some(Rect::new(0.0, 0.0, 8.0, 8.0)),
                    ..Layer::new(vec![white.clone()])
                })],
                ..Frame::default()
            };
            let image = render_with(&frame, 8, 8, RenderOptions::GOLDEN).unwrap();
            let [drawn, empty] = [1, 6].map(|x| image.pixel(x, 4).unwrap());
            let (filled, cleared) = match inverted {
                0 => (drawn, empty),
                _ => (empty, drawn),
            };
            // No white is left in the colour: only the alpha is faded.
            assert!(near(filled, [153, 242, 0, 191]), "{inverted} {filled:?}");
            assert!(near(cleared, [0, 0, 0, 0]), "{inverted} {cleared:?}");
        }
    }
}

#[test]
fn an_inverted_fill_fills_the_rest_of_the_box_and_clears_the_content() {
    let inverted = Effect::new(
        "fill",
        &[
            ("color", ParamValue::Color(Color::WHITE)),
            ("inverted", ParamValue::Choice(1)),
        ],
    )
    .unwrap();
    // Exposure at its rest changes nothing but reads the pixels, so the
    // fill runs on them rather than painted over the content.
    let reads = Effect::new("exposure", &[]).unwrap();
    assert!(reads.reads_pixels() && !inverted.reads_pixels());
    // A red strip two pixels wide at the left of a box six pixels wide.
    let strip = Node::Path(PathDraw {
        path: Rect::new(0.0, 0.0, 2.0, 8.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(1.0, 0.0, 0.0, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    for effects in [vec![inverted.clone()], vec![reads, inverted]] {
        let frame = Frame {
            nodes: vec![Node::Layer(Layer {
                effects,
                bounds: Some(Rect::new(0.0, 0.0, 6.0, 8.0)),
                ..Layer::new(vec![strip.clone()])
            })],
            ..Frame::default()
        };
        let image = render_with(&frame, 8, 8, RenderOptions::GOLDEN).unwrap();
        // The strip is cleared, the rest of the box filled, and nothing
        // shows beyond the box.
        let [strip, rest, beyond] = [1, 4, 7].map(|x| image.pixel(x, 4).unwrap());
        assert!(near(strip, [0, 0, 0, 0]), "{strip:?}");
        assert!(near(rest, [255, 255, 255, 255]), "{rest:?}");
        assert!(near(beyond, [0, 0, 0, 0]), "{beyond:?}");
    }
}

/// The transform effect with `position`, `anchor`, `scale` and `opacity`.
fn transform(position: [f32; 2], anchor: [f32; 2], scale: [f32; 2], opacity: f32) -> Effect {
    Effect::new(
        "transform",
        &[
            ("position", ParamValue::Point(position)),
            ("anchor", ParamValue::Point(anchor)),
            ("scale", ParamValue::Point(scale)),
            ("opacity", ParamValue::Number(opacity)),
        ],
    )
    .unwrap()
}

#[test]
fn the_transform_effect_moves_and_fades_the_content_wherever_it_stands() {
    // A 2-pixel square in the top left corner of an 8-pixel frame, moved by
    // its anchor to the centre and scaled up three times about it.
    let square = Node::Path(PathDraw {
        path: Rect::new(0.0, 0.0, 2.0, 2.0).to_path(0.1),
        paint: Paint::Solid(Color::BLACK),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let frame = |effects| Frame {
        nodes: vec![Node::Layer(Layer {
            effects,
            ..Layer::new(vec![square.clone()])
        })],
        ..Frame::default()
    };
    let moved = transform([4.0, 4.0], [1.0, 1.0], [3.0, 3.0], 0.5);
    let image = render_with(&frame(vec![moved.clone()]), 8, 8, RenderOptions::GOLDEN).unwrap();
    // Now 6 pixels wide about the centre, at half opacity; the corner is empty.
    assert!(
        near(image.pixel(2, 2).unwrap(), [0, 0, 0, 128]),
        "{:?}",
        image.pixel(2, 2)
    );
    assert!(
        near(image.pixel(5, 5).unwrap(), [0, 0, 0, 128]),
        "{:?}",
        image.pixel(5, 5)
    );
    assert_eq!(image.pixel(0, 0).unwrap(), [0, 0, 0, 0]);
    // A fill after it recolours what it moved, as a fill before it does.
    let white = Effect::new("fill", &[("color", ParamValue::Color(Color::WHITE))]).unwrap();
    for effects in [vec![moved.clone(), white.clone()], vec![white, moved]] {
        let image = render_with(&frame(effects), 8, 8, RenderOptions::GOLDEN).unwrap();
        assert!(
            near(image.pixel(5, 5).unwrap(), [255, 255, 255, 128]),
            "{:?}",
            image.pixel(5, 5)
        );
    }
}

#[rstest]
#[case::drawn_with_the_content(vec![])]
#[case::moving_pixels(vec![Effect::new("invert", &[]).unwrap()])]
fn the_transform_effect_takes_the_box_where_it_moves_it(#[case] before: Vec<Effect>) {
    // A 4 by 4 box, its content running past it, scaled up twice about its
    // centre: the box shows 8 wide, cut to what the box held before the
    // move (D224), whether the move is drawn with the content or moves the
    // pixels after an effect that reads them.
    let wide = Node::Path(PathDraw {
        path: Rect::new(-8.0, -8.0, 24.0, 24.0).to_path(0.1),
        paint: Paint::Solid(Color::WHITE),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let mut effects = before;
    effects.push(transform([8.0, 8.0], [8.0, 8.0], [2.0, 2.0], 1.0));
    let frame = Frame {
        nodes: vec![Node::Layer(Layer {
            effects,
            bounds: Some(Rect::new(6.0, 6.0, 10.0, 10.0)),
            clip: Some(Clip::Rect(Rect::new(6.0, 6.0, 10.0, 10.0))),
            ..Layer::new(vec![wide])
        })],
        ..Frame::default()
    };
    let image = render_with(&frame, 16, 16, RenderOptions::GOLDEN).unwrap();
    // A pixel in from the edge, which a move of pixels resamples soft.
    for (x, y) in [(5, 5), (10, 10), (5, 10), (8, 8)] {
        assert_eq!(image.pixel(x, y).unwrap()[3], 255, "({x}, {y}) inside");
    }
    for (x, y) in [(3, 8), (12, 8), (8, 3), (8, 12), (1, 1)] {
        assert_eq!(image.pixel(x, y).unwrap()[3], 0, "({x}, {y}) outside");
    }
}

#[test]
fn a_turning_transform_effect_shows_its_box_turned_not_the_box_round_it() {
    // A square box turned 45° about its centre shows as a diamond: the
    // corners of the box around it stay clear.
    let wide = Node::Path(PathDraw {
        path: Rect::new(-16.0, -16.0, 32.0, 32.0).to_path(0.1),
        paint: Paint::Solid(Color::WHITE),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let turned = Effect::new(
        "transform",
        &[
            ("position", ParamValue::Point([8.0, 8.0])),
            ("anchor", ParamValue::Point([8.0, 8.0])),
            ("rotate", ParamValue::Number(45.0)),
        ],
    )
    .unwrap();
    let frame = Frame {
        nodes: vec![Node::Layer(Layer {
            effects: vec![turned],
            bounds: Some(Rect::new(4.0, 4.0, 12.0, 12.0)),
            clip: Some(Clip::Rect(Rect::new(4.0, 4.0, 12.0, 12.0))),
            ..Layer::new(vec![wide])
        })],
        ..Frame::default()
    };
    let image = render_with(&frame, 16, 16, RenderOptions::GOLDEN).unwrap();
    // The diamond's tips reach 8 · √2 / 2 ≈ 5.66 px from the centre; a
    // corner of the box before the turn and of the box round the diamond
    // are clear.
    assert_eq!(image.pixel(8, 4).unwrap()[3], 255);
    assert_eq!(image.pixel(8, 8).unwrap()[3], 255);
    assert_eq!(image.pixel(4, 4).unwrap()[3], 0);
    assert_eq!(image.pixel(3, 3).unwrap()[3], 0);
}

#[test]
fn a_mixed_transform_effect_grows_the_box_to_hold_both() {
    let moved = transform([20.0, 0.0], [0.0, 0.0], [1.0, 1.0], 1.0);
    let bounds = Rect::new(0.0, 0.0, 10.0, 10.0);
    assert_eq!(moved.grown(bounds), Rect::new(20.0, 0.0, 30.0, 10.0));
    let mixed = moved.with_mix(0.5).unwrap();
    assert_eq!(mixed.grown(bounds), Rect::new(0.0, 0.0, 30.0, 10.0));
    // One that does not move reaches nowhere, so it cuts nothing first.
    let still = transform([0.0, 0.0], [0.0, 0.0], [1.0, 1.0], 0.5);
    assert!(matches!(still.reach(), crate::Reach::Within(0.0)));
}

#[test]
fn transform_effects_apply_in_order_each_moving_what_the_last_moved() {
    let effects = [
        transform([2.0, 0.0], [0.0, 0.0], [1.0, 1.0], 1.0),
        transform([0.0, 0.0], [0.0, 0.0], [2.0, 2.0], 1.0),
    ];
    let movement = |list: &[Effect]| {
        list.iter()
            .filter_map(Effect::movement)
            .fold(Affine::IDENTITY, |done, next| next.transform * done)
    };
    // Moved 2 right, then doubled about the origin: 1 goes to 6.
    assert_eq!(
        movement(&effects) * vello_cpu::kurbo::Point::new(1.0, 0.0),
        (6.0, 0.0).into()
    );
}

#[test]
fn twirl_after_transform_uses_layer_own_bounds() {
    let top = Node::Path(PathDraw {
        path: Rect::new(0.0, 0.0, 200.0, 70.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(0.0, 1.0, 0.0, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let bottom = Node::Path(PathDraw {
        path: Rect::new(0.0, 70.0, 200.0, 140.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(1.0, 0.0, 0.0, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let bounds = Rect::new(50.0, 40.0, 150.0, 100.0);
    let scale = transform([100.0, 70.0], [100.0, 70.0], [2.0, 2.0], 1.0);
    let twist = Effect::new(
        "twirl",
        &[
            ("angle", ParamValue::Number(90.0)),
            ("radius", ParamValue::Number(30.0)),
            ("center", ParamValue::Point([100.0, 70.0])),
        ],
    )
    .unwrap();
    let without_twirl = Frame {
        nodes: vec![Node::Layer(Layer {
            effects: vec![scale.clone()],
            bounds: Some(bounds),
            clip: Some(Clip::Rect(bounds)),
            ..Layer::new(vec![top.clone(), bottom.clone()])
        })],
        ..Frame::default()
    };
    let with_twirl = Frame {
        nodes: vec![Node::Layer(Layer {
            effects: vec![scale, twist],
            bounds: Some(bounds),
            clip: Some(Clip::Rect(bounds)),
            ..Layer::new(vec![top, bottom])
        })],
        ..Frame::default()
    };
    let base = render_with(&without_twirl, 200, 140, RenderOptions::GOLDEN).unwrap();
    let twisted = render_with(&with_twirl, 200, 140, RenderOptions::GOLDEN).unwrap();
    // Layer's own bounds are 100x60 so radius 30% gives max_r = 30 px.
    // Grown bounds after 2x scale would be 200x120 (max_r = 60 px).
    // Pixel (135, 70) lies at dx = 35.5 (outside 30 px, inside 60 px).
    assert_eq!(twisted.pixel(135, 70), base.pixel(135, 70));
    // Pixel (120, 70) lies at dx = 20.5 (inside 30 px) and must be twisted.
    assert_ne!(twisted.pixel(120, 70), base.pixel(120, 70));
}

/// A filter layer applying `effects` at `opacity`.
fn filter(effects: Vec<Effect>, opacity: f32) -> Node {
    Node::Layer(Layer {
        effects,
        opacity,
        adjust: true,
        ..Layer::new(Vec::new())
    })
}

#[test]
fn a_filter_layer_changes_what_is_below_it_and_not_what_is_above() {
    let white = Effect::new("fill", &[("color", ParamValue::Color(Color::WHITE))]).unwrap();
    let red = cover(8.0, Color::rgba(1.0, 0.0, 0.0, 1.0));
    let half_blue = Node::Path(PathDraw {
        path: Rect::new(4.0, 0.0, 8.0, 8.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(0.0, 0.0, 1.0, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let frame = |opacity| Frame {
        background: Some(Color::BLACK),
        nodes: vec![
            red.clone(),
            filter(vec![white.clone()], opacity),
            half_blue.clone(),
        ],
        ..Frame::default()
    };
    let image = render_with(&frame(1.0), 8, 8, RenderOptions::GOLDEN).unwrap();
    // The red below turned white; the blue above stays.
    assert!(
        near(image.pixel(1, 4).unwrap(), [255, 255, 255, 255]),
        "{:?}",
        image.pixel(1, 4)
    );
    assert!(
        near(image.pixel(6, 4).unwrap(), [0, 0, 255, 255]),
        "{:?}",
        image.pixel(6, 4)
    );
    // At half opacity, half of the change.
    let image = render_with(&frame(0.5), 8, 8, RenderOptions::GOLDEN).unwrap();
    assert!(
        near(image.pixel(1, 4).unwrap(), [255, 128, 128, 255]),
        "{:?}",
        image.pixel(1, 4)
    );
}

/// An adjusting layer in a blend mode lays what its effects give onto
/// what is below in that mode, matching an adjustment layer
/// (m591's hard-light tints, m805's screened fill), and its opacity mixes
/// that in; in the normal mode the result replaces what is below.
#[test]
fn a_filter_layer_in_a_blend_mode_blends_its_result_onto_what_is_below() {
    let blue = Effect::new(
        "fill",
        &[("color", ParamValue::Color(Color::rgba(0.0, 0.0, 1.0, 1.0)))],
    )
    .unwrap();
    let red = cover(8.0, Color::rgba(1.0, 0.0, 0.0, 1.0));
    let frame = |blend, opacity| Frame {
        background: Some(Color::BLACK),
        nodes: vec![
            red.clone(),
            Node::Layer(Layer {
                effects: vec![blue.clone()],
                opacity,
                blend,
                adjust: true,
                ..Layer::new(Vec::new())
            }),
        ],
        ..Frame::default()
    };
    let at = |blend, opacity| {
        render_with(&frame(blend, opacity), 8, 8, RenderOptions::GOLDEN)
            .unwrap()
            .pixel(3, 3)
            .unwrap()
    };
    // Screened, blue on red is magenta; half of it at half opacity.
    let screened = at(BlendMode::Screen, 1.0);
    assert!(near(screened, [255, 0, 255, 255]), "{screened:?}");
    let half = at(BlendMode::Screen, 0.5);
    assert!(near(half, [255, 0, 128, 255]), "{half:?}");
    // Multiplied, blue on red is black.
    let multiplied = at(BlendMode::Multiply, 1.0);
    assert!(near(multiplied, [0, 0, 0, 255]), "{multiplied:?}");
    // Normal: the fill replaces the red.
    let normal = at(BlendMode::Normal, 1.0);
    assert!(near(normal, [0, 0, 255, 255]), "{normal:?}");
}

#[test]
fn an_adjusting_layer_applies_only_where_its_children_draw() {
    let white = Effect::new("fill", &[("color", ParamValue::Color(Color::WHITE))]).unwrap();
    let left = Node::Path(PathDraw {
        path: Rect::new(0.0, 0.0, 4.0, 8.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(0.0, 1.0, 0.0, 0.5)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let adjusting = Node::Layer(Layer {
        effects: vec![white],
        adjust: true,
        ..Layer::new(vec![left])
    });
    let frame = Frame {
        nodes: vec![cover(8.0, Color::BLACK), adjusting],
        ..Frame::default()
    };
    let image = render_with(&frame, 8, 8, RenderOptions::GOLDEN).unwrap();
    // Half the change where it draws at half alpha; its own colour never shows.
    assert!(
        near(image.pixel(1, 4).unwrap(), [128, 128, 128, 255]),
        "{:?}",
        image.pixel(1, 4)
    );
    assert_eq!(image.pixel(6, 4).unwrap(), [0, 0, 0, 255]);
}

#[test]
fn a_filter_layer_moves_what_is_below_and_its_matte_limits_it() {
    let square = Node::Path(PathDraw {
        path: Rect::new(0.0, 0.0, 2.0, 2.0).to_path(0.1),
        paint: Paint::Solid(Color::BLACK),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let moved = transform([4.0, 4.0], [0.0, 0.0], [1.0, 1.0], 1.0);
    let image = render_with(
        &Frame {
            nodes: vec![square.clone(), filter(vec![moved.clone()], 1.0)],
            ..Frame::default()
        },
        8,
        8,
        RenderOptions::GOLDEN,
    )
    .unwrap();
    assert_eq!(image.pixel(0, 0).unwrap(), [0, 0, 0, 0]);
    assert_eq!(image.pixel(5, 5).unwrap(), [0, 0, 0, 255]);
    // A matte over the left half: there the square moves away, elsewhere
    // nothing changes, so the moved copy on the right does not appear.
    let left = Node::Path(PathDraw {
        path: Rect::new(0.0, 0.0, 4.0, 8.0).to_path(0.1),
        paint: Paint::Solid(Color::WHITE),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let Node::Layer(matted) = filter(vec![moved], 1.0) else {
        unreachable!()
    };
    let matted = Node::Layer(Layer {
        matte: Some(Matte {
            source: Box::new(left),
            mode: MatteMode::Alpha,
        }),
        ..matted
    });
    let image = render_with(
        &Frame {
            nodes: vec![square, matted],
            ..Frame::default()
        },
        8,
        8,
        RenderOptions::GOLDEN,
    )
    .unwrap();
    assert_eq!(image.pixel(0, 0).unwrap(), [0, 0, 0, 0]);
    assert_eq!(image.pixel(5, 5).unwrap(), [0, 0, 0, 0]);
}

#[test]
fn a_clip_hides_what_lies_outside_it() {
    let clipped = Layer {
        clip: Some(Clip::Rect(Rect::new(0.0, 0.0, 4.0, 8.0))),
        ..Layer::new(vec![cover(8.0, Color::BLACK)])
    };
    let image = render_with(
        &Frame {
            nodes: vec![Node::Layer(clipped)],
            ..Frame::default()
        },
        8,
        8,
        RenderOptions::GOLDEN,
    )
    .unwrap();
    assert_eq!(image.pixel(1, 4), Some([0, 0, 0, 255]));
    assert_eq!(image.pixel(6, 4), Some([0, 0, 0, 0]));
}

#[test]
fn an_effect_that_grows_the_box_grows_the_clip_with_it() {
    // A black 8 by 8 square clipped to its left half, tiled 4 px right.
    let tile = |right: f32| Layer {
        clip: Some(Clip::Rect(Rect::new(0.0, 0.0, 4.0, 8.0))),
        bounds: Some(Rect::new(0.0, 0.0, 4.0, 8.0)),
        effects: vec![
            Effect::new(
                "repeat-tile",
                &[
                    ("right", ParamValue::Number(right)),
                    ("tiling", ParamValue::Choice(1)),
                ],
            )
            .unwrap(),
        ],
        ..Layer::new(vec![
            cover(8.0, Color::BLACK),
            Node::Path(PathDraw {
                path: Rect::new(0.0, 0.0, 1.0, 8.0).to_path(0.1),
                paint: Paint::Solid(Color::WHITE),
                style: DrawStyle::Fill(FillRule::NonZero),
            }),
        ])
    };
    let drawn = |right| {
        render_with(
            &Frame {
                nodes: vec![Node::Layer(tile(right))],
                ..Frame::default()
            },
            8,
            8,
            RenderOptions::GOLDEN,
        )
        .unwrap()
    };
    // The content is cut to the clip before the tiles: the unfolded tile
    // beside it shows its white column at its far edge, not the black
    // beyond the clip.
    let image = drawn(4.0);
    assert_eq!(image.pixel(0, 4), Some([255, 255, 255, 255]));
    assert_eq!(image.pixel(3, 4), Some([0, 0, 0, 255]));
    assert_eq!(image.pixel(4, 4), Some([0, 0, 0, 255]));
    assert_eq!(image.pixel(7, 4), Some([255, 255, 255, 255]));
    // Tiles reaching 2 px show 2 px past the clip.
    let image = drawn(2.0);
    assert_eq!(image.pixel(5, 4), Some([0, 0, 0, 255]));
    assert_eq!(image.pixel(6, 4), Some([0, 0, 0, 0]));
}

#[test]
fn a_moved_drawing_shows_the_tiles_of_a_box_past_the_canvas() {
    // A white box that stands wholly left of the canvas, tiled five times
    // as wide, so its tiles cover the canvas, and moved 2 px either way.
    let tiled = |motion: Vec<Affine>| Layer {
        bounds: Some(Rect::new(-10.0, 0.0, -2.0, 8.0)),
        effects: vec![
            Effect::new(
                "motion-tile",
                &[
                    ("center", ParamValue::Point([-6.0, 4.0])),
                    ("output-width", ParamValue::Number(5.0)),
                ],
            )
            .unwrap(),
        ],
        motion,
        ..Layer::new(vec![Node::Path(PathDraw {
            path: Rect::new(-10.0, 0.0, -2.0, 8.0).to_path(0.1),
            paint: Paint::Solid(Color::WHITE),
            style: DrawStyle::Fill(FillRule::NonZero),
        })])
    };
    let by = |x: f64| Affine::translate((x, 0.0));
    for motion in [vec![], vec![by(-2.0), by(2.0)]] {
        let image = render_with(
            &Frame {
                nodes: vec![Node::Layer(tiled(motion.clone()))],
                ..Frame::default()
            },
            8,
            8,
            RenderOptions::GOLDEN,
        )
        .unwrap();
        for x in 0..8 {
            assert_eq!(
                image.pixel(x, 4),
                Some([255, 255, 255, 255]),
                "{x} {motion:?}"
            );
        }
    }
}

#[test]
fn nothing_shows_through_where_two_tiles_meet() {
    // A white box that begins and ends inside a px, tiled past the canvas,
    // on a canvas it lies in, so that it is drawn on the canvas's own px.
    let bounds = Rect::new(3.3, 0.0, 9.7, 12.0);
    let tiled = |output: f64| Layer {
        bounds: Some(bounds),
        effects: vec![
            Effect::new(
                "motion-tile",
                &[
                    ("center", ParamValue::Point([6.5, 6.0])),
                    ("output-width", ParamValue::Number(output as f32)),
                ],
            )
            .unwrap(),
        ],
        ..Layer::new(vec![Node::Path(PathDraw {
            path: bounds.to_path(0.1),
            paint: Paint::Solid(Color::WHITE),
            style: DrawStyle::Fill(FillRule::NonZero),
        })])
    };
    let row = |output: f64| -> Vec<u8> {
        let frame = Frame {
            nodes: vec![Node::Layer(tiled(output))],
            ..Frame::default()
        };
        let image = render_with(&frame, 12, 12, RenderOptions::GOLDEN).unwrap();
        (0..12)
            .map(|x| image.pixel(x, 6).expect("on the canvas")[3])
            .collect()
    };
    assert_eq!(row(5.0), [255; 12]);
    // One tile alone keeps the soft edges of its box.
    let alone = row(1.0);
    assert!((1..255).contains(&alone[9]), "{alone:?}");
    assert_eq!(alone[5], 255);
}

#[test]
fn motion_tile_shows_its_tiles_past_the_clip_over_its_output() {
    // A composition's 2 by 2 canvas, white on its left column, clipped to
    // the canvas as an uncollapsed composition is, and tiled 3 times as
    // wide and as high about its middle.
    let tiled = Layer {
        clip: Some(Clip::Rect(Rect::new(3.0, 3.0, 5.0, 5.0))),
        bounds: Some(Rect::new(3.0, 3.0, 5.0, 5.0)),
        effects: vec![
            Effect::new(
                "motion-tile",
                &[
                    ("center", ParamValue::Point([4.0, 4.0])),
                    ("output-width", ParamValue::Number(3.0)),
                    ("output-height", ParamValue::Number(3.0)),
                ],
            )
            .unwrap(),
        ],
        ..Layer::new(vec![Node::Path(PathDraw {
            path: Rect::new(3.0, 3.0, 4.0, 5.0).to_path(0.1),
            paint: Paint::Solid(Color::WHITE),
            style: DrawStyle::Fill(FillRule::NonZero),
        })])
    };
    let image = render_with(
        &Frame {
            nodes: vec![Node::Layer(tiled)],
            ..Frame::default()
        },
        8,
        8,
        RenderOptions::GOLDEN,
    )
    .unwrap();
    // Every tile's left column is white, from 1 to 7 each way.
    for (x, y) in [(1, 1), (3, 4), (5, 6), (5, 1)] {
        assert_eq!(image.pixel(x, y), Some([255, 255, 255, 255]), "{x},{y}");
    }
    for (x, y) in [(2, 1), (4, 4), (6, 6)] {
        assert_eq!(image.pixel(x, y), Some([0, 0, 0, 0]), "{x},{y}");
    }
    // Past the output nothing shows.
    assert_eq!(image.pixel(7, 4), Some([0, 0, 0, 0]));
    assert_eq!(image.pixel(0, 4), Some([0, 0, 0, 0]));
}

#[test]
fn a_glow_or_blur_spreads_past_the_clip_and_a_colour_effect_does_not() {
    // A white 8 px square in a 16 px canvas, its layer's box and clip the
    // square itself, as a nested composition's is, under one effect.
    let boxed = |effect: Effect| Layer {
        clip: Some(Clip::Rect(Rect::new(4.0, 4.0, 12.0, 12.0))),
        bounds: Some(Rect::new(4.0, 4.0, 12.0, 12.0)),
        effects: vec![effect],
        ..Layer::new(vec![cover(16.0, Color::WHITE)])
    };
    let drawn = |effect: Effect| {
        render_with(
            &Frame {
                nodes: vec![Node::Layer(boxed(effect))],
                ..Frame::default()
            },
            16,
            16,
            RenderOptions::GOLDEN,
        )
        .unwrap()
    };
    // Whether anything shows outside the box.
    let past = |effect: Effect| {
        let image = drawn(effect);
        (0..16u32)
            .flat_map(|y| (0..16u32).map(move |x| (x, y)))
            .filter(|&(x, y)| !(4..12).contains(&x) || !(4..12).contains(&y))
            .any(|(x, y)| image.pixel(x, y).unwrap()[3] > 0)
    };
    let glow = Effect::new(
        "glow",
        &[
            ("threshold", ParamValue::Number(0.5)),
            ("radius", ParamValue::Number(4.0)),
        ],
    )
    .unwrap();
    let blur = |edges: u8| {
        Effect::new(
            "gaussian-blur",
            &[
                ("blurriness", ParamValue::Number(4.0)),
                ("edges", ParamValue::Choice(edges)),
            ],
        )
        .unwrap()
    };
    let shadow = Effect::new("drop-shadow", &[("distance", ParamValue::Number(2.0))]).unwrap();
    // The content is cut to its box first: what lies past it draws nothing
    // the effect could spread from, so each spills only as far as it reaches.
    for (name, effect) in [("glow", glow), ("blur", blur(0)), ("shadow", shadow)] {
        assert!(
            drawn(effect.clone()).pixel(8, 8).unwrap()[3] > 0,
            "{name} keeps the square"
        );
        assert!(past(effect), "{name} spreads past the box");
    }
    // A blur that repeats its edges spreads nothing past them, and an effect
    // that changes pixels where they are stays in the box.
    for (name, effect) in [
        ("repeating blur", blur(1)),
        ("invert", Effect::new("invert", &[]).unwrap()),
    ] {
        assert!(!past(effect), "{name} stays in the box");
    }
}

#[rstest]
fn every_quality_and_instruction_set_draws_the_same_picture(
    #[values(Quality::Precise, Quality::Fast)] quality: Quality,
    #[values(Simd::Native, Simd::Portable)] simd: Simd,
) {
    let frame = Frame {
        background: Some(Color::WHITE),
        nodes: vec![Node::Layer(Layer {
            opacity: 0.7,
            transform: Affine::rotate(0.3),
            ..Layer::new(vec![cover(6.0, Color::rgba(0.2, 0.4, 0.9, 1.0))])
        })],
        ..Frame::default()
    };
    let golden = render_with(&frame, 8, 8, RenderOptions::GOLDEN).unwrap();
    let image = render_with(
        &frame,
        8,
        8,
        RenderOptions {
            quality,
            simd,
            dither: false,
        },
    )
    .unwrap();
    // Integer and float pipelines may round a step apart, never more.
    let worst = image
        .pixels()
        .iter()
        .zip(golden.pixels())
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(worst <= Some(2), "{quality:?} {simd:?}: {worst:?}");
    assert_eq!(image.width(), 8);
}

#[test]
fn render_draws_with_the_default_options() {
    let frame = Frame {
        nodes: vec![cover(8.0, Color::BLACK)],
        ..Frame::default()
    };
    assert_eq!(
        render(&frame, 8, 8).unwrap(),
        render_with(&frame, 8, 8, RenderOptions::default()).unwrap()
    );
}

#[test]
fn a_glyph_the_font_does_not_hold_is_an_error() {
    let font = vello_cpu::peniko::FontData::new(
        vello_cpu::peniko::Blob::new(std::sync::Arc::new(
            include_bytes!("../fixtures/FixtureSans-Black.ttf").as_slice(),
        )),
        0,
    );
    let draw = crate::list::GlyphDraw {
        font,
        size: 12.0,
        glyphs: vec![crate::list::Glyph {
            id: 60_000,
            x: 0.0,
            y: 6.0,
        }],
        glyph_transform: None,
        coords: Vec::new(),
        paint: Paint::Solid(Color::BLACK),
        style: DrawStyle::Fill(FillRule::NonZero),
    };
    let frame = Frame {
        nodes: vec![Node::Layer(Layer {
            isolate: true,
            ..Layer::new(vec![Node::Glyphs(draw)])
        })],
        ..Frame::default()
    };
    let e = render(&frame, 8, 8).unwrap_err();
    assert_eq!(e.kind, Kind::Invalid);
    assert_eq!(e.expected.as_deref(), Some("glyph ids the font holds"));
}

/// A ramp from a dim blue at the left of a `width`-px strip to black at
/// its right, as an effect: what a faint light falling off looks like.
fn dim_ramp(width: f32) -> Effect {
    Effect::new(
        "ramp",
        &[
            ("start", ParamValue::Point([0.0, 0.0])),
            (
                "start-color",
                ParamValue::Color(Color::rgba(5.0 / 255.0, 10.0 / 255.0, 34.0 / 255.0, 1.0)),
            ),
            ("end", ParamValue::Point([width, 0.0])),
            ("end-color", ParamValue::Color(Color::BLACK)),
        ],
    )
    .unwrap()
}

/// Four stops brighter, in linear light.
fn four_stops() -> Effect {
    Effect::new(
        "exposure",
        &[
            ("exposure", ParamValue::Number(4.0)),
            ("space", ParamValue::Choice(0)),
        ],
    )
    .unwrap()
}

/// How many different colours the middle row of `frame` holds, drawn
/// `width` by 4 px with `quality`.
fn distinct_colours(frame: &Frame, width: u32, quality: Quality) -> usize {
    let options = RenderOptions {
        quality,
        simd: Simd::Portable,
        dither: false,
    };
    let image = render_with(frame, width, 4, options).unwrap();
    let row: std::collections::BTreeSet<[u8; 4]> =
        (0..width).map(|x| image.pixel(x, 2).unwrap()).collect();
    row.len()
}

/// A dim ramp graded four stops: on the layer that draws it, through a
/// filter layer over it, through a composition holding it, and through a
/// plane holding it. Each grade reads the ramp's float pixels, so each
/// keeps as many colours as the grade on the layer itself; read at 8 bits,
/// a dim ramp has a few dozen levels, which the grade spreads into bands.
/// Because `exposure: 4.0` is steep, `fast` keeps floats too ([D497]), so
/// the 8-bit baseline quantizes the dim ramp explicitly before grading.
#[rstest]
#[case::through_a_filter_layer("filter")]
#[case::through_a_composition("composition")]
#[case::through_a_plane("plane")]
fn precise_grades_keep_the_floats_effects_made(#[case] path: &str) {
    const WIDTH: u32 = 940;
    let strip = Rect::new(0.0, 0.0, f64::from(WIDTH), 4.0);
    let ramp = |effects: Vec<Effect>| {
        Node::Layer(Layer {
            effects,
            bounds: Some(strip),
            ..Layer::new(vec![cover(f64::from(WIDTH), Color::BLACK)])
        })
    };
    let frame = |nodes: Vec<Node>| Frame {
        background: Some(Color::BLACK),
        nodes,
        ..Frame::default()
    };
    let on_the_layer = frame(vec![ramp(vec![dim_ramp(WIDTH as f32), four_stops()])]);
    let holding = |extra: &dyn Fn(Layer) -> Layer| {
        Node::Layer(extra(Layer {
            effects: vec![four_stops()],
            isolate: true,
            ..Layer::new(vec![ramp(vec![dim_ramp(WIDTH as f32)])])
        }))
    };
    let graded = match path {
        "filter" => frame(vec![
            ramp(vec![dim_ramp(WIDTH as f32)]),
            filter(vec![four_stops()], 1.0),
        ]),
        "composition" => frame(vec![holding(&|layer| layer)]),
        _ => frame(vec![holding(&|layer| Layer {
            projection: Some(Projection::new(Homography::IDENTITY)),
            bounds: Some(strip),
            ..layer
        })]),
    };
    let dim_only = frame(vec![ramp(vec![dim_ramp(WIDTH as f32)])]);
    let quantized = render_with(
        &dim_only,
        WIDTH,
        4,
        RenderOptions {
            quality: Quality::Precise,
            simd: Simd::Portable,
            dither: false,
        },
    )
    .unwrap();
    let quantized_picture = crate::Picture::from_image(&quantized).unwrap();
    let banded = frame(vec![Node::Layer(Layer {
        effects: vec![four_stops()],
        bounds: Some(strip),
        ..Layer::new(vec![Node::Image(crate::ImageDraw {
            picture: quantized_picture,
            rect: strip,
        })])
    })]);
    let wanted = distinct_colours(&on_the_layer, WIDTH, Quality::Precise);
    let precise = distinct_colours(&graded, WIDTH, Quality::Precise);
    let fast = distinct_colours(&graded, WIDTH, Quality::Fast);
    let eight_bit = distinct_colours(&banded, WIDTH, Quality::Precise);
    // A step or two of rounding apart, and far more than at 8 bits.
    assert!(
        precise + 2 >= wanted && fast + 2 >= wanted && precise > eight_bit * 2,
        "{path}: {precise} colours, {fast} fast, {wanted} on the layer, {eight_bit} at 8 bits"
    );
}

/// Every blend mode lays a float layer as the context lays a drawn one:
/// within a step of rounding, over a backdrop of several colours.
#[rstest]
fn the_float_canvas_blends_as_the_context_does(
    #[values(
        "normal",
        "multiply",
        "screen",
        "overlay",
        "darken",
        "lighten",
        "color-dodge",
        "color-burn",
        "hard-light",
        "soft-light",
        "difference",
        "exclusion",
        "hue",
        "saturation",
        "color",
        "luminosity",
        "add"
    )]
    mode: &str,
) {
    let blend = BlendMode::named(mode).unwrap();
    // Four backdrop colours in columns, then a half-opaque layer over all.
    let column = |x: f64, color: Color| {
        Node::Path(PathDraw {
            path: Rect::new(x, 0.0, x + 2.0, 8.0).to_path(0.1),
            paint: Paint::Solid(color),
            style: DrawStyle::Fill(FillRule::NonZero),
        })
    };
    let backdrop = [
        column(0.0, Color::rgba(0.9, 0.2, 0.1, 1.0)),
        column(2.0, Color::rgba(0.1, 0.6, 0.3, 1.0)),
        column(4.0, Color::rgba(0.3, 0.3, 0.8, 0.6)),
        column(6.0, Color::rgba(0.95, 0.9, 0.85, 1.0)),
    ];
    let layer = |effects: Vec<Effect>| {
        Node::Layer(Layer {
            blend,
            opacity: 0.8,
            effects,
            ..Layer::new(vec![cover(8.0, Color::rgba(0.4, 0.7, 0.55, 0.75))])
        })
    };
    let drawn = |top: Node| {
        let frame = Frame {
            background: Some(Color::rgba(0.5, 0.5, 0.5, 1.0)),
            nodes: backdrop.iter().cloned().chain([top]).collect(),
            ..Frame::default()
        };
        render_with(&frame, 8, 8, RenderOptions::GOLDEN).unwrap()
    };
    // Exposure at rest reads the pixels, so the layer is laid in floats.
    let floated = drawn(layer(vec![Effect::new("exposure", &[]).unwrap()]));
    let drawn_by_the_context = drawn(layer(Vec::new()));
    let worst = floated
        .pixels()
        .iter()
        .zip(drawn_by_the_context.pixels())
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(worst <= Some(1), "{mode}: {worst:?}");
}

/// A layer read by several effects is drawn once a frame and shared: the
/// frame is the same, pixel for pixel, as when each effect reads a copy of
/// its own.
#[test]
fn a_layer_read_by_several_effects_draws_the_same_shared_or_not() {
    let map = Node::Layer(Layer::new(vec![Node::Path(PathDraw {
        path: Rect::new(0.0, 0.0, 16.0, 8.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(0.9, 0.2, 0.6, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    })]));
    let displaced = |map: Arc<Node>, color: Color| {
        Node::Layer(Layer {
            effects: vec![
                Effect::new(
                    "displacement-map",
                    &[("horizontal", ParamValue::Number(6.0))],
                )
                .unwrap()
                .with_input(map),
            ],
            ..Layer::new(vec![cover(16.0, color)])
        })
    };
    let frame = |share: bool| {
        let shared = Arc::new(map.clone());
        let read = || match share {
            true => Arc::clone(&shared),
            false => Arc::new(map.clone()),
        };
        Frame {
            nodes: vec![
                displaced(read(), Color::rgba(1.0, 0.0, 0.0, 1.0)),
                displaced(read(), Color::rgba(0.0, 0.0, 1.0, 0.5)),
                displaced(read(), Color::rgba(0.0, 1.0, 0.0, 0.5)),
            ],
            ..Frame::default()
        }
    };
    let drawn = |share| render_with(&frame(share), 16, 16, RenderOptions::default()).unwrap();
    assert_eq!(drawn(true), drawn(false));
}

/// Layers marked as sharing their children draw them once a frame: the
/// frame is the same, pixel for pixel, as without the mark.
#[test]
fn layers_sharing_their_children_draw_the_same_marked_or_not() {
    let children = || {
        vec![Node::Path(PathDraw {
            path: Rect::new(2.0, 2.0, 12.0, 9.0).to_path(0.1),
            paint: Paint::Solid(Color::rgba(0.9, 0.3, 0.1, 0.8)),
            style: DrawStyle::Fill(FillRule::NonZero),
        })]
    };
    let frame = |marked: bool| {
        let shared = Shared::new();
        let layer = |dx: f64, blur: f32| {
            Node::Layer(Layer {
                transform: Affine::translate((dx, 0.0)),
                effects: vec![
                    Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(blur))])
                        .unwrap(),
                ],
                isolate: true,
                shared: marked.then(|| shared.clone()),
                ..Layer::new(children())
            })
        };
        Frame {
            nodes: vec![layer(0.0, 2.0), layer(0.0, 4.0), layer(1.5, 2.0)],
            ..Frame::default()
        }
    };
    let drawn = |marked| render_with(&frame(marked), 16, 16, RenderOptions::default()).unwrap();
    assert_eq!(drawn(true), drawn(false));
}

/// A flat layer whose effect reads its whole box draws the part of the box
/// off the canvas too: the frame shows what a canvas big enough for the
/// box shows there.
#[test]
fn an_effect_reading_its_whole_box_reads_the_part_off_the_canvas() {
    // A 16 by 32 box: red above, blue below, turned into rings about its
    // middle, so the red top row lands in the middle.
    let layer = |y: f64| {
        let half = |y0: f64, color: Color| {
            Node::Path(PathDraw {
                path: Rect::new(0.0, y0, 16.0, y0 + 16.0).to_path(0.1),
                paint: Paint::Solid(color),
                style: DrawStyle::Fill(FillRule::NonZero),
            })
        };
        Node::Layer(Layer {
            transform: Affine::translate((0.0, y)),
            effects: vec![
                Effect::new(
                    "polar-coordinates",
                    &[("interpolation", ParamValue::Number(1.0))],
                )
                .unwrap(),
            ],
            bounds: Some(Rect::new(0.0, 0.0, 16.0, 32.0)),
            ..Layer::new(vec![
                half(0.0, Color::rgba(1.0, 0.0, 0.0, 1.0)),
                half(16.0, Color::rgba(0.0, 0.0, 1.0, 1.0)),
            ])
        })
    };
    let frame = |y| Frame {
        nodes: vec![layer(y)],
        ..Frame::default()
    };
    // The whole box on a 16 by 32 canvas, and its lower half on a 16 by 16
    // one, the box's top 16 rows above the canvas.
    let whole = render_with(&frame(0.0), 16, 32, RenderOptions::GOLDEN).unwrap();
    let cut = render_with(&frame(-16.0), 16, 16, RenderOptions::GOLDEN).unwrap();
    for (x, y) in [(8, 0), (8, 1), (4, 6), (12, 9), (2, 14)] {
        let (a, b) = (cut.pixel(x, y).unwrap(), whole.pixel(x, y + 16).unwrap());
        assert!(near(a, b), "({x}, {y}): {a:?} against {b:?}");
    }
}

/// A layer whose effect reads its box draws on a buffer of its whole box
/// when the box leaves the canvas (#225); laid by a move alone, at a part
/// of a px, that buffer lands px for px and changes none of the layer's
/// own pixels. Found by the evolver's neutral-effect oracle: a clear
/// `solid-composite` moved a rounded corner's edge by up to 41 of 255.
#[test]
fn a_whole_box_buffer_laid_by_a_move_changes_no_pixel() {
    let layer = |effects: Vec<Effect>| {
        Node::Layer(Layer {
            transform: Affine::translate((47.13, 27.49)),
            effects,
            bounds: Some(Rect::new(0.0, 0.0, 36.0, 58.0)),
            ..Layer::new(vec![Node::Path(PathDraw {
                path: vello_cpu::kurbo::RoundedRect::new(0.0, 0.0, 36.0, 58.0, 3.0).to_path(0.1),
                paint: Paint::Solid(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                style: DrawStyle::Fill(FillRule::NonZero),
            })])
        })
    };
    let clear = Effect::new("solid-composite", &[("opacity", ParamValue::Number(0.0))]).unwrap();
    let frame = |effects| Frame {
        nodes: vec![layer(effects)],
        ..Frame::default()
    };
    // The box reaches 83 by 85 on an 80 by 80 canvas: it leaves it.
    let plain = render_with(&frame(vec![]), 80, 80, RenderOptions::GOLDEN).unwrap();
    let with = render_with(&frame(vec![clear]), 80, 80, RenderOptions::GOLDEN).unwrap();
    for y in 0..80 {
        for x in 0..80 {
            assert_eq!(with.pixel(x, y), plain.pixel(x, y), "({x}, {y})");
        }
    }
}

/// The SIMD level is the one `Simd::Native` draws with, named the same on
/// every run.
#[test]
fn the_simd_level_is_named_for_this_processor() {
    let level = simd_level();
    #[cfg(target_arch = "aarch64")]
    assert_eq!(level, "neon");
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    assert!(
        ["sse2", "sse4.2", "avx2", "avx512"].contains(&level),
        "{level}"
    );
    assert_eq!(level, simd_level());
}

/// A feathered mask whose outline runs past the frame is feathered as the
/// outline it is, not as if cut at the frame's edge: the frame shows the
/// same pixels wherever it is laid over the layer. Found by the evolver's
/// shift relation (2026-11-28): moving such a scene 1 px down changed the
/// row along the top edge by 45 of 255.
#[test]
fn a_feathered_mask_past_the_frame_is_not_cut_at_its_edge() {
    let frame = |top: f64| Frame {
        nodes: vec![Node::Layer(Layer {
            transform: Affine::translate((10.0, top)),
            masks: vec![crate::list::LayerMask {
                path: Rect::new(0.0, 0.0, 60.0, 20.0).to_path(0.1),
                mode: crate::list::MaskMode::Add,
                inverted: false,
                opacity: 1.0,
                feather: [5.0, 5.0],
                expand: 0.0,
                layer: None,
            }],
            ..Layer::new(vec![cover(80.0, Color::WHITE)])
        })],
        ..Frame::default()
    };
    // The outline starts 8 px above the frame; on the taller frame the same
    // layer lies 6 px lower, so the frames' rows y and y + 6 are one row.
    let shown = render_with(&frame(-8.0), 80, 40, RenderOptions::GOLDEN).unwrap();
    let lower = render_with(&frame(-2.0), 80, 46, RenderOptions::GOLDEN).unwrap();
    for y in 0..40 {
        for x in 0..80 {
            assert_eq!(shown.pixel(x, y), lower.pixel(x, y + 6), "({x}, {y})");
        }
    }
}

/// The longest side a canvas can have is a whole number of the rasteriser's
/// tiles and columns: one past that used to panic inside it.
#[test]
fn the_longest_side_is_drawn_and_a_longer_one_is_an_error() {
    let long = u32::from(MOST_SIDE);
    let frame = Frame {
        nodes: vec![cover(70_000.0, Color::WHITE)],
        ..Frame::default()
    };
    let wide = render(&frame, long, 5).expect("draws");
    let high = render(&frame, 5, long).expect("draws");
    assert_eq!(wide.pixel(long - 1, 4), high.pixel(4, long - 1));
    assert_eq!(wide.pixel(long - 1, 4), Some([255; 4]));
    for side in [long + 1, 65_532, 65_535, 65_536] {
        let e = render(&frame, side, 1).unwrap_err();
        assert_eq!(e.kind, Kind::OutOfRange, "{side}");
    }
}

/// A mask that needs a canvas past what the rasteriser holds, or past what
/// memory does, is an error with the layer it cuts; it used to panic.
#[rstest]
#[case::past_sixteen_bits(1920.0, [4.0, 4.0], false)]
#[case::past_memory(100.0, [14.5, 14.5], false)]
#[case::hard_edged(1920.0, [0.0, 0.0], true)]
#[case::soft_and_near(2.0, [4.0, 4.0], true)]
fn a_mask_too_large_to_draw_names_its_layer(
    #[case] scale: f64,
    #[case] feather: [f32; 2],
    #[case] draws: bool,
) {
    let mask = crate::list::LayerMask {
        path: Rect::new(-50.0, -50.0, 50.0, 50.0).to_path(0.1),
        mode: crate::list::MaskMode::Add,
        inverted: false,
        opacity: 1.0,
        feather: feather.map(|f| f * 10.0),
        expand: 0.0,
        layer: Some("light".into()),
    };
    let frame = Frame {
        nodes: vec![Node::Layer(Layer {
            transform: Affine::scale(scale),
            masks: vec![mask],
            ..Layer::new(vec![cover(100.0, Color::WHITE)])
        })],
        ..Frame::default()
    };
    let drawn = render(&frame, 16, 16);
    if draws {
        assert!(drawn.is_ok());
        return;
    }
    let e = drawn.unwrap_err();
    assert_eq!(e.kind, Kind::OutOfRange);
    assert_eq!(e.path_text().as_deref(), Some("light"));
}

/// An effect that reads round each pixel gives the same pixels wherever
/// the canvas ends: a blur that spreads past the frame is worked out past
/// it, not cut at its edge. Found by the evolver's shift relation
/// (2026-11-28): moving such a scene 3 px right changed the 3 columns
/// along its left edge by up to 13 of 255.
#[test]
fn a_blur_past_the_frame_is_not_cut_at_its_edge() {
    let frame = |x: f64, y: f64| Frame {
        nodes: vec![Node::Layer(Layer {
            transform: Affine::translate((x, y)),
            effects: vec![
                Effect::new(
                    "gaussian-blur",
                    &[
                        ("blurriness", ParamValue::Number(10.04)),
                        ("edges", ParamValue::Choice(1)),
                    ],
                )
                .unwrap(),
            ],
            ..Layer::new(vec![cover_rect(44.0, 53.0, Color::WHITE)])
        })],
        ..Frame::default()
    };
    // The blur spreads past the left and right edges of the 50 px frame;
    // on the wider frame the same layer lies 3 px right and 5 px lower.
    let shown = render_with(&frame(3.0, 18.5), 50, 90, RenderOptions::GOLDEN).unwrap();
    let wider = render_with(&frame(6.0, 23.5), 53, 95, RenderOptions::GOLDEN).unwrap();
    for y in 0..90 {
        for x in 0..50 {
            assert_eq!(shown.pixel(x, y), wider.pixel(x + 3, y + 5), "({x}, {y})");
        }
    }
}

/// A shadow that falls back onto the frame from far off it, and spreads
/// far past it, is the same moved with its frame: the grid it is worked on
/// is cut to what the shadow reads where the layer draws, never short of
/// it.
#[test]
fn a_far_shadow_on_a_grid_cut_to_where_it_draws_is_the_same_moved() {
    let frame = |x: f64, y: f64| Frame {
        nodes: vec![Node::Layer(Layer {
            transform: Affine::translate((x, y)),
            effects: vec![
                Effect::new(
                    "drop-shadow",
                    &[
                        ("distance", ParamValue::Number(40.0)),
                        ("direction", ParamValue::Number(90.0)),
                        ("softness", ParamValue::Number(40.0)),
                        ("opacity", ParamValue::Number(1.0)),
                    ],
                )
                .unwrap(),
            ],
            ..Layer::new(vec![cover_rect(20.0, 20.0, Color::WHITE)])
        })],
        ..Frame::default()
    };
    // The square lies left of the frame; its shadow falls 40 px right,
    // into it, and its softness reaches far past the frame every way.
    let shown = render_with(&frame(-30.0, 20.0), 50, 40, RenderOptions::GOLDEN).unwrap();
    let wider = render_with(&frame(-27.0, 25.0), 53, 45, RenderOptions::GOLDEN).unwrap();
    assert!(
        (0..40).any(|y| shown.pixel(15, y).is_some_and(|p| p[3] > 0)),
        "the shadow shows"
    );
    for y in 0..40 {
        for x in 0..50 {
            assert_eq!(shown.pixel(x, y), wider.pixel(x + 3, y + 5), "({x}, {y})");
        }
    }
}

/// A `width` by `height` rectangle at the origin in `color`.
fn cover_rect(width: f64, height: f64, color: Color) -> Node {
    Node::Path(PathDraw {
        path: Rect::new(0.0, 0.0, width, height).to_path(0.1),
        paint: Paint::Solid(color),
        style: DrawStyle::Fill(FillRule::NonZero),
    })
}

/// A shutter of `moments`, each a 6x6 square from (1, 1) in its colour at
/// its share of the opacity, added, as the engine writes motion blur drawn
/// afresh at each moment; `None` draws nothing at that moment.
fn shutter(moments: &[Option<[u8; 3]>]) -> Frame {
    let share = 1.0 / moments.len() as f32;
    let children = moments
        .iter()
        .map(|colour| {
            let drawn = colour.map(|[r, g, b]| {
                let c = |v: u8| f32::from(v) / 255.0;
                let square = Rect::new(1.0, 1.0, 7.0, 7.0).to_path(0.1);
                Node::Path(PathDraw {
                    path: square,
                    paint: Paint::Solid(Color::rgba(c(r), c(g), c(b), 1.0)),
                    style: DrawStyle::Fill(FillRule::NonZero),
                })
            });
            Node::Layer(Layer {
                opacity: share,
                blend: BlendMode::Add,
                ..Layer::new(drawn.into_iter().collect())
            })
        })
        .collect();
    Frame {
        nodes: vec![Node::Layer(Layer {
            shutter: true,
            ..Layer::new(children)
        })],
        ..Frame::default()
    }
}

/// The centre pixel of `frame`, 8x8, at `quality`.
fn centre_at(frame: &Frame, quality: Quality) -> [u8; 4] {
    let options = RenderOptions {
        quality,
        ..RenderOptions::GOLDEN
    };
    render_with(frame, 8, 8, options)
        .unwrap()
        .pixel(4, 4)
        .unwrap()
}

/// Every moment of a shutter the same colour sums to that colour exactly,
/// at either quality, whatever the count: the ends of a channel, odd
/// counts, and the most moments a layer takes. Added in 8 bits, each
/// moment was rounded on its own: under 16 moments `#F1EEE7` came out
/// `#FFF0F0` and `#E2583E` `#F06040` at fast quality (one-file finding 1).
#[rstest]
fn a_still_shutter_keeps_its_colour_at_either_quality(
    #[values([0, 0, 0], [255, 255, 255], [241, 238, 231], [226, 88, 62], [1, 254, 127])]
    colour: [u8; 3],
    #[values(1, 2, 3, 7, 16, 37, 128)] count: usize,
    #[values(Quality::Fast, Quality::Precise)] quality: Quality,
) {
    let frame = shutter(&vec![Some(colour); count]);
    let [r, g, b] = colour;
    assert_eq!(
        centre_at(&frame, quality),
        [r, g, b, 255],
        "{count} moments"
    );
}

/// Moments of different colours, or some drawing nothing, sum to their
/// average, rounded once (an image keeps its colours unpremultiplied):
/// fast quality gives what precise does.
#[rstest]
#[case::thirds(&[Some([0, 0, 0]), Some([0, 0, 0]), Some([255, 255, 255])], [85, 85, 85, 255])]
#[case::halves(&[Some([255, 0, 0]), Some([0, 0, 255])], [128, 0, 128, 255])]
#[case::one_of_three_drawn(&[Some([255, 255, 255]), None, None], [255, 255, 255, 85])]
#[case::none_drawn(&[None, None, None], [0, 0, 0, 0])]
fn a_shutter_sums_its_moments_once(#[case] moments: &[Option<[u8; 3]>], #[case] sum: [u8; 4]) {
    let frame = shutter(moments);
    let precise = centre_at(&frame, Quality::Precise);
    assert!(near(precise, sum), "precise {precise:?}, the sum {sum:?}");
    assert_eq!(centre_at(&frame, Quality::Fast), precise);
}

/// A shutter's sum is laid where its moments draw, also partly off the
/// frame, and blends with what is below as one layer: over a background,
/// fast quality gives the colours precise does.
#[test]
fn a_shutter_over_a_background_draws_as_at_precise_quality() {
    let moving: Vec<Option<[u8; 3]>> = (0..16).map(|_| Some([226, 88, 62])).collect();
    let mut frame = shutter(&moving);
    frame.background = Some(Color::rgba(0.5, 0.5, 0.5, 1.0));
    let Node::Layer(group) = &mut frame.nodes[0] else {
        unreachable!("the shutter is a layer");
    };
    // Each moment a px further right, the last ones past the frame's edge.
    for (k, moment) in group.children.iter_mut().enumerate() {
        let Node::Layer(moment) = moment else {
            unreachable!("each moment is a layer");
        };
        moment.transform = Affine::translate((k as f64 * 0.5, 0.0));
    }
    let draw = |quality| {
        let options = RenderOptions {
            quality,
            ..RenderOptions::GOLDEN
        };
        render_with(&frame, 8, 8, options).unwrap()
    };
    let (fast, precise) = (draw(Quality::Fast), draw(Quality::Precise));
    for y in 0..8 {
        for x in 0..8 {
            let (a, b) = (fast.pixel(x, y).unwrap(), precise.pixel(x, y).unwrap());
            assert!(near(a, b), "({x}, {y}): fast {a:?}, precise {b:?}");
        }
    }
}

#[test]
fn composite_restores_pre_effect_original_over_effects_and_leading_moves() {
    let red = Color::rgba(1.0, 0.0, 0.0, 1.0);
    let blue = Color::rgba(0.0, 0.0, 1.0, 1.0);
    let square = Node::Path(PathDraw {
        path: Rect::new(2.0, 2.0, 6.0, 6.0).to_path(0.1),
        paint: Paint::Solid(red),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let fill = Effect::new("fill", &[("color", ParamValue::Color(blue))]).unwrap();
    let in_front = Effect::new("composite-original", &[]).unwrap();
    let off_alpha =
        Effect::new("composite-original", &[("rgb-only", ParamValue::Choice(1))]).unwrap();
    let zero_op = Effect::new(
        "composite-original",
        &[("opacity", ParamValue::Number(0.0))],
    )
    .unwrap();
    let shift = Effect::new("transform", &[("position", ParamValue::Point([6.0, 0.0]))]).unwrap();

    // `fill` then `composite` (`in-front`) restores the pre-effect red over blue.
    let restored = Frame {
        nodes: vec![Node::Layer(Layer {
            effects: vec![fill.clone(), in_front.clone()],
            ..Layer::new(vec![square.clone()])
        })],
        ..Frame::default()
    };
    assert_eq!(centre(&restored), [255, 0, 0, 255]);

    // Opacity 0 leaves the fill intact.
    let faded = Frame {
        nodes: vec![Node::Layer(Layer {
            effects: vec![fill.clone(), zero_op],
            ..Layer::new(vec![square.clone()])
        })],
        ..Frame::default()
    };
    assert_eq!(centre(&faded), [0, 0, 255, 255]);

    // Leading `transform` moves the rectangle off-centre, while `composite` (`rgb-only: off`)
    // brings back the unmoved pre-effect square at the centre AND keeps the moved blue one.
    let with_move = Frame {
        nodes: vec![Node::Layer(Layer {
            effects: vec![shift.clone(), fill.clone(), off_alpha],
            ..Layer::new(vec![square.clone()])
        })],
        ..Frame::default()
    };
    let rendered = render_with(&with_move, 16, 16, RenderOptions::GOLDEN).unwrap();
    assert_eq!(rendered.pixel(4, 4).unwrap(), [255, 0, 0, 255]);
    assert_eq!(rendered.pixel(10, 4).unwrap(), [0, 0, 255, 255]);

    // Callout pattern: `repeat-tile` (`none`) -> `beam` -> `composite` (`in-front`, `rgb-only: on`).
    let box_rect = Rect::new(2.0, 2.0, 6.0, 6.0);
    let expand = Effect::new(
        "repeat-tile",
        &[
            ("tiling", ParamValue::Choice(3)),
            ("right", ParamValue::Number(4.0)),
            ("left", ParamValue::Number(4.0)),
            ("down", ParamValue::Number(4.0)),
            ("up", ParamValue::Number(4.0)),
        ],
    )
    .unwrap();
    let beam = Effect::new(
        "beam",
        &[
            ("start", ParamValue::Point([0.0, 4.0])),
            ("end", ParamValue::Point([10.0, 4.0])),
            ("length", ParamValue::Number(1.0)),
            ("time", ParamValue::Number(0.5)),
            ("start-thickness", ParamValue::Number(12.0)),
            ("end-thickness", ParamValue::Number(12.0)),
            ("softness", ParamValue::Number(0.0)),
            ("inside-color", ParamValue::Color(blue)),
            ("outside-color", ParamValue::Color(blue)),
        ],
    )
    .unwrap();
    let callout = Frame {
        nodes: vec![Node::Layer(Layer {
            bounds: Some(box_rect),
            effects: vec![expand, beam, in_front],
            ..Layer::new(vec![square])
        })],
        ..Frame::default()
    };
    let rendered = render_with(&callout, 16, 16, RenderOptions::GOLDEN).unwrap();
    assert_eq!(rendered.pixel(4, 4).unwrap(), [255, 0, 0, 255]);
    assert_eq!(rendered.pixel(7, 4).unwrap(), [0, 0, 255, 255]);
}

#[test]
fn composite_finds_no_original_on_an_adjusting_layer() {
    let red = Color::rgba(1.0, 0.0, 0.0, 1.0);
    let blue = Color::rgba(0.0, 0.0, 1.0, 1.0);
    let grey = Color::rgba(0.5, 0.5, 0.5, 1.0);
    let fill = |color| Effect::new("fill", &[("color", ParamValue::Color(color))]).unwrap();
    let composite = |mode: &str| {
        let mode = crate::composite::COMPOSITE_MODES
            .iter()
            .position(|m| *m == mode)
            .unwrap();
        let mode = ParamValue::Choice(mode as u8);
        Effect::new("composite-original", &[("mode", mode)]).unwrap()
    };
    let adjusted = |effects: Vec<Effect>, blend| Frame {
        nodes: vec![
            Node::Layer(Layer::new(vec![cover(8.0, red)])),
            Node::Layer(Layer {
                adjust: true,
                effects,
                blend,
                ..Layer::new(vec![])
            }),
        ],
        ..Frame::default()
    };

    // What lies below the layer is not its original: the fill stays.
    for mode in ["in-front", "behind", "screen", "overlay"] {
        let frame = adjusted(vec![fill(blue), composite(mode)], BlendMode::Normal);
        assert_eq!(centre(&frame), [0, 0, 255, 255], "{mode}");
    }

    // A chain that ends in middle grey leaves the picture as it is under
    // `hard-light`, instead of laying the picture on itself.
    let base = Color::rgba(0.8, 0.4, 0.2, 1.0);
    let mut frame = adjusted(vec![fill(grey), composite("overlay")], BlendMode::HardLight);
    frame.nodes[0] = Node::Layer(Layer::new(vec![cover(8.0, base)]));
    let kept = centre(&frame);
    assert!(near(kept, [204, 102, 51, 255]), "{kept:?}");
}

#[test]
fn composite_works_on_pinned_layers() {
    let red = Color::rgba(1.0, 0.0, 0.0, 1.0);
    let blue = Color::rgba(0.0, 0.0, 1.0, 1.0);
    let fill = Effect::new("fill", &[("color", ParamValue::Color(blue))]).unwrap();

    // Pinned layer: `corner-pin` shifting right followed by `composite` (`rgb-only: off`).
    let pin = Effect::new(
        "corner-pin",
        &[
            ("top-left", ParamValue::Point([4.0, 0.0])),
            ("top-right", ParamValue::Point([4.0, 0.0])),
            ("bottom-right", ParamValue::Point([4.0, 0.0])),
            ("bottom-left", ParamValue::Point([4.0, 0.0])),
        ],
    )
    .unwrap();
    let off_alpha =
        Effect::new("composite-original", &[("rgb-only", ParamValue::Choice(1))]).unwrap();
    let pinned = Frame {
        nodes: vec![Node::Layer(Layer {
            bounds: Some(Rect::new(0.0, 0.0, 4.0, 8.0)),
            effects: vec![pin, fill, off_alpha],
            ..Layer::new(vec![Node::Path(PathDraw {
                path: Rect::new(0.0, 0.0, 4.0, 8.0).to_path(0.1),
                paint: Paint::Solid(red),
                style: DrawStyle::Fill(FillRule::NonZero),
            })])
        })],
        ..Frame::default()
    };
    let rendered = render_with(&pinned, 8, 8, RenderOptions::GOLDEN).unwrap();
    assert_eq!(rendered.pixel(2, 4).unwrap(), [255, 0, 0, 255]);
    assert_eq!(rendered.pixel(6, 4).unwrap(), [0, 0, 255, 255]);
}

#[test]
fn repeat_tile_grows_tight_ink_bounds_for_unbounded_layers() {
    let red = Color::rgba(1.0, 0.0, 0.0, 1.0);
    let blue = Color::rgba(0.0, 0.0, 1.0, 1.0);
    // 4x4 drawn square at [6..10, 6..10] on an unbounded layer (`bounds: None`),
    // padded 2 px each way by `repeat-tile: none` into [4..12, 4..12].
    let square = Node::Path(PathDraw {
        path: Rect::new(6.0, 6.0, 10.0, 10.0).to_path(0.1),
        paint: Paint::Solid(red),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let expand = Effect::new(
        "repeat-tile",
        &[
            ("tiling", ParamValue::Choice(3)),
            ("right", ParamValue::Number(2.0)),
            ("left", ParamValue::Number(2.0)),
            ("down", ParamValue::Number(2.0)),
            ("up", ParamValue::Number(2.0)),
        ],
    )
    .unwrap();
    let beam = Effect::new(
        "beam",
        &[
            ("start", ParamValue::Point([0.0, 8.0])),
            ("end", ParamValue::Point([16.0, 8.0])),
            ("length", ParamValue::Number(0.5)),
            ("time", ParamValue::Number(0.5)),
            ("start-thickness", ParamValue::Number(100.0)),
            ("end-thickness", ParamValue::Number(100.0)),
            ("softness", ParamValue::Number(0.0)),
            ("inside-color", ParamValue::Color(blue)),
            ("outside-color", ParamValue::Color(blue)),
        ],
    )
    .unwrap();
    let in_front = Effect::new("composite-original", &[]).unwrap();

    let callout = Frame {
        nodes: vec![Node::Layer(Layer {
            effects: vec![expand.clone(), beam.clone(), in_front.clone()],
            ..Layer::new(vec![square.clone()])
        })],
        ..Frame::default()
    };
    let rendered = render_with(&callout, 16, 16, RenderOptions::GOLDEN).unwrap();
    // Original red square stays on top at (8, 8).
    assert_eq!(rendered.pixel(8, 8).unwrap(), [255, 0, 0, 255]);
    // Expanded 2 px margin around [6..10, 6..10] is filled with blue.
    assert_eq!(rendered.pixel(4, 4).unwrap(), [0, 0, 255, 255]);
    assert_eq!(rendered.pixel(11, 11).unwrap(), [0, 0, 255, 255]);
    // Outside [4..12, 4..12] remains transparent.
    assert_eq!(rendered.pixel(3, 8).unwrap(), [0, 0, 0, 0]);
    assert_eq!(rendered.pixel(12, 8).unwrap(), [0, 0, 0, 0]);
    assert_eq!(rendered.pixel(8, 3).unwrap(), [0, 0, 0, 0]);
    assert_eq!(rendered.pixel(8, 12).unwrap(), [0, 0, 0, 0]);

    // An empty unbounded layer (no visible ink) does not grow a ghost box.
    let empty = Frame {
        nodes: vec![Node::Layer(Layer {
            effects: vec![expand, beam, in_front],
            ..Layer::new(vec![])
        })],
        ..Frame::default()
    };
    let empty_rendered = render_with(&empty, 16, 16, RenderOptions::GOLDEN).unwrap();
    assert_eq!(empty_rendered.pixel(8, 8).unwrap(), [0, 0, 0, 0]);
}

/// Nested translucent layers at `fast` quality previously quantized each
/// layer's `opacity` to 8 bits and rounded separate opacity and composite
/// passes, drifting downward by up to 4 levels at depth 5 (D396). Keeping
/// `opacity` in `f32` and fusing opacity, mask, and compositing into one
/// float pass rounded once keeps depth 3 within 1 level and depth 5 within
/// 2 levels of `Quality::Precise`.
#[test]
fn fast_nested_translucent_layers_do_not_drift_from_precise() {
    let draw = |depth: usize, quality: Quality| {
        let mut inner = vec![Node::Path(PathDraw {
            path: Rect::new(0.0, 0.0, 16.0, 16.0).to_path(0.1),
            paint: Paint::Solid(Color::rgba(0.0, 0.0, 0.0, 1.0)),
            style: DrawStyle::Fill(FillRule::NonZero),
        })];
        for _ in 0..depth {
            inner = vec![Node::Layer(Layer {
                opacity: 0.99,
                ..Layer::new(inner)
            })];
        }
        let frame = Frame {
            background: Some(Color::rgba(1.0, 1.0, 1.0, 1.0)),
            nodes: inner,
            ..Frame::default()
        };
        render_with(
            &frame,
            16,
            16,
            RenderOptions {
                quality,
                simd: Simd::Portable,
                dither: false,
            },
        )
        .unwrap()
    };
    for (depth, limit) in [(3, 1), (5, 2)] {
        let fast = draw(depth, Quality::Fast).pixel(8, 8).unwrap();
        let precise = draw(depth, Quality::Precise).pixel(8, 8).unwrap();
        let diff = (0..4)
            .map(|c| fast[c].abs_diff(precise[c]))
            .max()
            .unwrap_or(0);
        assert!(
            diff <= limit,
            "depth {depth}: fast {fast:?}, precise {precise:?}, diff {diff} > {limit}"
        );
    }
}

/// A stroked and filled shape inside a translucent (`opacity: 0.995`) layer
/// over white stays within 2 levels of `Quality::Precise` when `U8Kernel`
/// keeps layer `opacity` in `f32` and fuses compositing (D396).
#[test]
fn fast_translucent_stroked_layer_over_white_stays_within_two_levels() {
    let shape = kurbo::Circle::new((32.0, 32.0), 22.0).to_path(0.1);
    let nodes = vec![Node::Layer(Layer {
        opacity: 0.995,
        ..Layer::new(vec![
            Node::Path(PathDraw {
                path: shape.clone(),
                paint: Paint::Solid(Color::rgba(0.53, 0.53, 0.53, 0.53)),
                style: DrawStyle::Stroke(StrokeStyle::new(1.5)),
            }),
            Node::Path(PathDraw {
                path: shape,
                paint: Paint::Solid(Color::rgba(1.0, 1.0, 1.0, 1.0)),
                style: DrawStyle::Fill(FillRule::NonZero),
            }),
        ])
    })];
    let frame = Frame {
        background: Some(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        nodes,
        ..Frame::default()
    };
    let draw = |quality| {
        render_with(
            &frame,
            64,
            64,
            RenderOptions {
                quality,
                simd: Simd::Portable,
                dither: false,
            },
        )
        .unwrap()
    };
    let (fast, precise) = (draw(Quality::Fast), draw(Quality::Precise));
    for y in 0..64 {
        for x in 0..64 {
            let (f, p) = (fast.pixel(x, y).unwrap(), precise.pixel(x, y).unwrap());
            let diff = (0..4).map(|c| f[c].abs_diff(p[c])).max().unwrap_or(0);
            assert!(diff <= 2, "({x},{y}): fast {f:?}, precise {p:?}");
        }
    }
}

/// A translucent layer with a matte smaller than the frame stays within
/// 1 level of `Quality::Precise` inside the matte and matches the backdrop
/// exactly outside it (verifying out-of-bounds mask sampling returns `0`,
/// D396).
#[test]
fn fast_masked_translucent_layer_matches_precise_including_outside_mask() {
    let source = Node::Path(PathDraw {
        path: Rect::new(4.0, 4.0, 12.0, 12.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let frame = Frame {
        background: Some(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        nodes: vec![Node::Layer(Layer {
            opacity: 0.99,
            matte: Some(Matte {
                source: Box::new(source),
                mode: MatteMode::Alpha,
            }),
            ..Layer::new(vec![cover(16.0, Color::rgba(0.2, 0.4, 0.7, 0.8))])
        })],
        ..Frame::default()
    };
    let draw = |quality| {
        render_with(
            &frame,
            16,
            16,
            RenderOptions {
                quality,
                simd: Simd::Portable,
                dither: false,
            },
        )
        .unwrap()
    };
    let (fast, precise) = (draw(Quality::Fast), draw(Quality::Precise));
    for y in 0..16 {
        for x in 0..16 {
            let (f, p) = (fast.pixel(x, y).unwrap(), precise.pixel(x, y).unwrap());
            let inside = (4..12).contains(&x) && (4..12).contains(&y);
            if inside {
                assert!(near(f, p), "inside ({x},{y}): fast {f:?}, precise {p:?}");
            } else {
                assert_eq!(f, p, "outside ({x},{y}): fast {f:?}, precise {p:?}");
                assert_eq!(f, [255, 255, 255, 255]);
            }
        }
    }
}

/// Helper: builds a `displacement-map` effect shifting vertically by `vertical`
/// px using the red channel of `map` (black map pulls pixels from `y - vertical`).
fn vertical_displace_effect(vertical: f32, map: Node, edges: u8) -> Effect {
    Effect::new(
        "displacement-map",
        &[
            ("horizontal", ParamValue::Number(0.0)),
            ("vertical", ParamValue::Number(vertical)),
            ("vertical-from", ParamValue::Choice(1)), // red
            ("edges", ParamValue::Choice(edges)),     // 0 = clear, 1 = wrap
        ],
    )
    .unwrap()
    .with_input(map)
}

#[test]
fn adjusting_displacement_map_reads_off_frame_content_below() {
    let map = cover(64.0, Color::rgba(0.0, 0.0, 0.0, 1.0));
    let oversized = Node::Path(PathDraw {
        path: Rect::new(0.0, -40.0, 64.0, 64.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(0.2, 0.7, 0.9, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let frame = Frame {
        nodes: vec![
            oversized,
            Node::Layer(Layer {
                bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                effects: vec![vertical_displace_effect(20.0, map, 0)],
                adjust: true,
                ..Layer::new(Vec::new())
            }),
        ],
        ..Frame::default()
    };
    let img = render_with(&frame, 64, 64, RenderOptions::GOLDEN).unwrap();
    // Row 0 pulls from y = -20, which lies inside the oversized layer above y = 0.
    assert!(
        near(img.pixel(32, 0).unwrap(), [51, 179, 230, 255]),
        "{:?}",
        img.pixel(32, 0)
    );
    assert!(
        near(img.pixel(32, 10).unwrap(), [51, 179, 230, 255]),
        "{:?}",
        img.pixel(32, 10)
    );
}

#[test]
fn stacked_bounded_adjusting_layer_leaves_off_frame_pixels_unadjusted() {
    // Reproduces m839 travel1: oversized content below, a canvas-bounded
    // pointwise adjusting layer (`cc`), and a displacement-map adjusting layer.
    let map = cover(64.0, Color::rgba(0.0, 0.0, 0.0, 1.0));
    let oversized = Node::Path(PathDraw {
        path: Rect::new(0.0, -40.0, 64.0, 104.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(0.0, 1.0, 0.0, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let bounded_cc = Node::Layer(Layer {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        effects: vec![
            Effect::new(
                "fill",
                &[("color", ParamValue::Color(Color::rgba(1.0, 0.0, 0.0, 1.0)))],
            )
            .unwrap(),
        ],
        adjust: true,
        ..Layer::new(vec![cover(64.0, Color::WHITE)])
    });
    let displace = Node::Layer(Layer {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        effects: vec![vertical_displace_effect(20.0, map, 0)],
        adjust: true,
        ..Layer::new(Vec::new())
    });
    let frame = Frame {
        nodes: vec![oversized, bounded_cc, displace],
        ..Frame::default()
    };
    let img = render_with(&frame, 64, 64, RenderOptions::GOLDEN).unwrap();
    // y = 0..19 pull from y = -20..-1 (raw green, outside cc's canvas region).
    assert!(
        near(img.pixel(32, 5).unwrap(), [0, 255, 0, 255]),
        "row 5: {:?}",
        img.pixel(32, 5)
    );
    // y >= 20 pull from y >= 0 (cc-adjusted red).
    assert!(
        near(img.pixel(32, 25).unwrap(), [255, 0, 0, 255]),
        "row 25: {:?}",
        img.pixel(32, 25)
    );
}

#[test]
fn adjusting_transparent_blur_reads_off_frame_content_below() {
    let oversized = Node::Path(PathDraw {
        path: Rect::new(-32.0, -32.0, 96.0, 96.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(0.8, 0.3, 0.2, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let blur = Effect::new(
        "gaussian-blur",
        &[
            ("blurriness", ParamValue::Number(20.0)),
            ("edges", ParamValue::Choice(0)), // transparent
        ],
    )
    .unwrap();
    let frame = Frame {
        nodes: vec![oversized, filter(vec![blur], 1.0)],
        ..Frame::default()
    };
    let img = render_with(&frame, 64, 64, RenderOptions::GOLDEN).unwrap();
    // With off-frame content drawn into the widened buffer, the top edge stays opaque.
    assert!(
        near(img.pixel(32, 0).unwrap(), [204, 77, 51, 255]),
        "{:?}",
        img.pixel(32, 0)
    );
}

#[test]
fn adjusting_repeat_blur_and_wrapping_displacement_stay_on_canvas() {
    // Below layer is red inside the canvas and bright green above y = 0.
    // Neither repeat-edge gaussian-blur nor wrapping displacement-map should
    // widen past the canvas edge to pull in the green pixels.
    let below = Node::Layer(Layer::new(vec![
        Node::Path(PathDraw {
            path: Rect::new(0.0, -40.0, 64.0, 0.0).to_path(0.1),
            paint: Paint::Solid(Color::rgba(0.0, 1.0, 0.0, 1.0)),
            style: DrawStyle::Fill(FillRule::NonZero),
        }),
        Node::Path(PathDraw {
            path: Rect::new(0.0, 0.0, 64.0, 64.0).to_path(0.1),
            paint: Paint::Solid(Color::rgba(1.0, 0.0, 0.0, 1.0)),
            style: DrawStyle::Fill(FillRule::NonZero),
        }),
    ]));
    let repeat_blur = Effect::new(
        "gaussian-blur",
        &[
            ("blurriness", ParamValue::Number(20.0)),
            ("edges", ParamValue::Choice(1)), // repeat
        ],
    )
    .unwrap();
    let blur_frame = Frame {
        nodes: vec![below.clone(), filter(vec![repeat_blur], 1.0)],
        ..Frame::default()
    };
    let blur_img = render_with(&blur_frame, 64, 64, RenderOptions::GOLDEN).unwrap();
    assert!(
        near(blur_img.pixel(32, 0).unwrap(), [255, 0, 0, 255]),
        "repeat blur pulled off-frame green: {:?}",
        blur_img.pixel(32, 0)
    );

    let map = cover(64.0, Color::rgba(0.0, 0.0, 0.0, 1.0));
    let wrap_frame = Frame {
        nodes: vec![
            below,
            Node::Layer(Layer {
                bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                effects: vec![vertical_displace_effect(20.0, map, 1)],
                adjust: true,
                ..Layer::new(Vec::new())
            }),
        ],
        ..Frame::default()
    };
    let wrap_img = render_with(&wrap_frame, 64, 64, RenderOptions::GOLDEN).unwrap();
    assert!(
        near(wrap_img.pixel(32, 0).unwrap(), [255, 0, 0, 255]),
        "wrap displace pulled off-frame green: {:?}",
        wrap_img.pixel(32, 0)
    );
}

#[test]
fn scaled_adjusting_displacement_map_aligns_map_and_reads_off_frame() {
    // Black map on the left half, mid-grey (no shift) on the right half.
    let map = Node::Layer(Layer::new(vec![
        Node::Path(PathDraw {
            path: Rect::new(0.0, 0.0, 32.0, 64.0).to_path(0.1),
            paint: Paint::Solid(Color::rgba(0.0, 0.0, 0.0, 1.0)),
            style: DrawStyle::Fill(FillRule::NonZero),
        }),
        Node::Path(PathDraw {
            path: Rect::new(32.0, 0.0, 64.0, 64.0).to_path(0.1),
            paint: Paint::Solid(Color::rgba(0.5, 0.5, 0.5, 1.0)),
            style: DrawStyle::Fill(FillRule::NonZero),
        }),
    ]));
    // Green above y = 0, blue inside y = 0..64.
    let below = Node::Layer(Layer::new(vec![
        Node::Path(PathDraw {
            path: Rect::new(0.0, -40.0, 64.0, 0.0).to_path(0.1),
            paint: Paint::Solid(Color::rgba(0.0, 1.0, 0.0, 1.0)),
            style: DrawStyle::Fill(FillRule::NonZero),
        }),
        Node::Path(PathDraw {
            path: Rect::new(0.0, 0.0, 64.0, 64.0).to_path(0.1),
            paint: Paint::Solid(Color::rgba(0.0, 0.0, 1.0, 1.0)),
            style: DrawStyle::Fill(FillRule::NonZero),
        }),
    ]));
    let tx =
        Affine::translate((32.0, 32.0)) * Affine::scale(1.074) * Affine::translate((-32.0, -32.0));
    let frame = Frame {
        nodes: vec![
            below,
            Node::Layer(Layer {
                transform: tx,
                bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                effects: vec![vertical_displace_effect(10.0, map, 0)],
                adjust: true,
                ..Layer::new(Vec::new())
            }),
        ],
        ..Frame::default()
    };
    let img = render_with(&frame, 64, 64, RenderOptions::GOLDEN).unwrap();
    // Left half sees black map -> pulls green from above y = 0.
    assert!(
        near(img.pixel(16, 2).unwrap(), [0, 255, 0, 255]),
        "left: {:?}",
        img.pixel(16, 2)
    );
    // Right half sees mid-grey map -> stays blue.
    assert!(
        near(img.pixel(48, 2).unwrap(), [0, 0, 255, 255]),
        "right: {:?}",
        img.pixel(48, 2)
    );
}

#[test]
fn adjusting_filter_with_in_bounds_below_does_not_widen_or_overflow() {
    let map = cover(32.0, Color::rgba(0.0, 0.0, 0.0, 1.0));
    // Wholly inside the canvas: no widening needed, top row remains transparent.
    let inside = Node::Path(PathDraw {
        path: Rect::new(4.0, 4.0, 28.0, 28.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(1.0, 0.0, 0.0, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let frame_inside = Frame {
        nodes: vec![
            inside,
            Node::Layer(Layer {
                bounds: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                effects: vec![vertical_displace_effect(10.0, map.clone(), 0)],
                adjust: true,
                ..Layer::new(Vec::new())
            }),
        ],
        ..Frame::default()
    };
    let img_inside = render_with(&frame_inside, 32, 32, RenderOptions::GOLDEN).unwrap();
    assert_eq!(img_inside.pixel(16, 0).unwrap(), [0, 0, 0, 0]);
    assert!(near(img_inside.pixel(16, 16).unwrap(), [255, 0, 0, 255]));

    // Reach exceeding `projected::MAX_SIDE` falls back cleanly without panicking.
    let oversized = Node::Path(PathDraw {
        path: Rect::new(-20_000.0, -20_000.0, 20_000.0, 20_000.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(0.0, 0.0, 1.0, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let frame_huge = Frame {
        nodes: vec![
            oversized,
            Node::Layer(Layer {
                bounds: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                effects: vec![vertical_displace_effect(20_000.0, map, 0)],
                adjust: true,
                ..Layer::new(Vec::new())
            }),
        ],
        ..Frame::default()
    };
    let img_huge = render_with(&frame_huge, 32, 32, RenderOptions::GOLDEN).unwrap();
    assert_eq!(img_huge.pixel(16, 16).unwrap(), [0, 0, 0, 0]);
}

#[test]
fn widened_adjusting_layer_isolates_earlier_repeat_radial_blur_on_frame_window() {
    // Reproduces m774: opaque black solid filling 64x64, bright bar extending
    // past the bottom edge (y = 64..96), an earlier bounded adjusting layer
    // with `radial-blur` (`edges: repeat`) + `composite-original` (`screen`),
    // and an outer bounded adjusting `glow` over a white frame background.
    let black_solid = cover(64.0, Color::rgba(0.0, 0.0, 0.0, 1.0));
    let off_frame_bar = Node::Path(PathDraw {
        path: Rect::new(0.0, 64.0, 64.0, 96.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(1.0, 1.0, 1.0, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let radial_repeat = Effect::new(
        "radial-blur",
        &[
            ("amount", ParamValue::Number(40.0)),
            ("center", ParamValue::Point([32.0, 32.0])),
            ("type", ParamValue::Choice(0)),    // zoom
            ("stretch", ParamValue::Choice(1)), // across
            ("fade", ParamValue::Choice(0)),    // none
            ("edges", ParamValue::Choice(1)),   // repeat
        ],
    )
    .unwrap();
    let composite_screen = Effect::new(
        "composite-original",
        &[
            ("opacity", ParamValue::Number(1.0)),
            ("mode", ParamValue::Choice(3)), // screen
        ],
    )
    .unwrap();
    let earlier_adjust = Node::Layer(Layer {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        effects: vec![radial_repeat, composite_screen],
        adjust: true,
        ..Layer::new(vec![cover(64.0, Color::WHITE)])
    });
    let outer_glow = Effect::new(
        "glow",
        &[
            ("threshold", ParamValue::Number(0.0)),
            ("radius", ParamValue::Number(32.0)),
            ("intensity", ParamValue::Number(1.0)),
        ],
    )
    .unwrap();
    let outer_adjust = Node::Layer(Layer {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        effects: vec![outer_glow],
        adjust: true,
        ..Layer::new(vec![cover(64.0, Color::WHITE)])
    });
    let frame = Frame {
        background: Some(Color::WHITE),
        nodes: vec![black_solid, off_frame_bar, earlier_adjust, outer_adjust],
        ..Frame::default()
    };
    let img = render_with(&frame, 64, 64, RenderOptions::GOLDEN).unwrap();
    // Top-left corner stays opaque black: repeat-edge radial blur clamped to
    // the 64x64 frame window rather than pulling transparent margin inward.
    let corner = img.pixel(2, 2).unwrap();
    assert!(
        near(corner, [0, 0, 0, 255]),
        "corner bled background: {corner:?}"
    );
    // Bottom edge still receives glow from the off-frame bright bar at y = 64..96.
    let bottom = img.pixel(32, 63).unwrap();
    assert!(
        bottom[0] > 40 && bottom[1] > 40 && bottom[2] > 40 && bottom[3] == 255,
        "bottom edge missed off-frame glow: {bottom:?}"
    );
}

#[test]
fn widened_adjusting_layer_isolates_earlier_repeat_gaussian_blur() {
    // Green bar above y = 0, opaque red filling 64x64, bounded repeat-edge
    // gaussian-blur adjusting layer, then a displacement-map adjusting layer
    // reading 16 px upward.
    let green_above = Node::Path(PathDraw {
        path: Rect::new(0.0, -32.0, 64.0, 0.0).to_path(0.1),
        paint: Paint::Solid(Color::rgba(0.0, 1.0, 0.0, 1.0)),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let red_fill = cover(64.0, Color::rgba(1.0, 0.0, 0.0, 1.0));
    let repeat_blur = Effect::new(
        "gaussian-blur",
        &[
            ("blurriness", ParamValue::Number(24.0)),
            ("edges", ParamValue::Choice(1)), // repeat
        ],
    )
    .unwrap();
    let bounded_blur = Node::Layer(Layer {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        effects: vec![repeat_blur],
        adjust: true,
        ..Layer::new(vec![cover(64.0, Color::WHITE)])
    });
    let map = cover(64.0, Color::rgba(0.0, 0.0, 0.0, 1.0));
    let displace = Node::Layer(Layer {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        effects: vec![vertical_displace_effect(16.0, map, 0)],
        adjust: true,
        ..Layer::new(Vec::new())
    });
    let frame = Frame {
        nodes: vec![green_above, red_fill, bounded_blur, displace],
        ..Frame::default()
    };
    let img = render_with(&frame, 64, 64, RenderOptions::GOLDEN).unwrap();
    // Top rows pull raw un-blurred green from above y = 0.
    let top = img.pixel(32, 4).unwrap();
    assert!(near(top, [0, 255, 0, 255]), "top row: {top:?}");
    // Lower rows pull pure opaque red from inside the frame window (no
    // transparent margin or off-frame green mixed in by repeat gaussian blur).
    let inner = img.pixel(32, 24).unwrap();
    assert!(near(inner, [255, 0, 0, 255]), "inner row: {inner:?}");
}

#[test]
fn adjusting_cartoon_and_grain_stay_isolated_on_frame_window() {
    let below = Node::Layer(Layer::new(vec![
        Node::Path(PathDraw {
            path: Rect::new(0.0, -32.0, 64.0, 0.0).to_path(0.1),
            paint: Paint::Solid(Color::rgba(0.0, 1.0, 0.0, 1.0)),
            style: DrawStyle::Fill(FillRule::NonZero),
        }),
        cover(64.0, Color::rgba(0.8, 0.2, 0.2, 1.0)),
    ]));
    let cartoon = Effect::new("cartoon", &[]).unwrap();
    let grain = Effect::new("grain", &[("amount", ParamValue::Number(0.12))]).unwrap();

    for (name, fx) in [("cartoon", cartoon), ("grain", grain)] {
        let map = cover(64.0, Color::rgba(0.0, 0.0, 0.0, 1.0));
        let alone_frame = Frame {
            nodes: vec![
                below.clone(),
                Node::Layer(Layer {
                    bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                    effects: vec![fx.clone()],
                    adjust: true,
                    ..Layer::new(vec![cover(64.0, Color::WHITE)])
                }),
            ],
            ..Frame::default()
        };
        let stacked_frame = Frame {
            nodes: vec![
                below.clone(),
                Node::Layer(Layer {
                    bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                    effects: vec![fx],
                    adjust: true,
                    ..Layer::new(vec![cover(64.0, Color::WHITE)])
                }),
                Node::Layer(Layer {
                    bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                    effects: vec![vertical_displace_effect(16.0, map, 0)],
                    adjust: true,
                    ..Layer::new(Vec::new())
                }),
            ],
            ..Frame::default()
        };
        let alone = render_with(&alone_frame, 64, 64, RenderOptions::GOLDEN).unwrap();
        let stacked = render_with(&stacked_frame, 64, 64, RenderOptions::GOLDEN).unwrap();
        // Top rows come from un-adjusted off-frame green.
        assert!(
            near(stacked.pixel(32, 4).unwrap(), [0, 255, 0, 255]),
            "{name} top row: {:?}",
            stacked.pixel(32, 4)
        );
        // Pixels shifted down by 16 px match the unwidened frame-window render.
        for y in 20..60 {
            assert_eq!(
                stacked.pixel(32, y).unwrap(),
                alone.pixel(32, y - 16).unwrap(),
                "{name} mismatch at y={y}"
            );
        }
    }
}

#[test]
fn bounded_adjusting_layer_anywhere_reach_stays_within_region_extent() {
    // Same stack as a bounded `radial-blur` (`Reach::Anywhere`) under `glow`:
    // `nodes_extent` stays bounded to 64x64 rather than becoming `Everywhere`,
    // so output matches `[solid, glow]` bit-for-bit (whereas an unbounded
    // `Everywhere` extent would let `glow` widen by its full reach and brighten
    // the corners further).
    let solid = cover(64.0, Color::rgba(0.2, 0.4, 0.8, 1.0));
    let radial_repeat = Effect::new(
        "radial-blur",
        &[
            ("amount", ParamValue::Number(35.0)),
            ("center", ParamValue::Point([32.0, 32.0])),
            ("edges", ParamValue::Choice(1)),
        ],
    )
    .unwrap();
    let bounded_radial = Node::Layer(Layer {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
        effects: vec![radial_repeat],
        adjust: true,
        ..Layer::new(vec![cover(64.0, Color::WHITE)])
    });
    let glow = Effect::new(
        "glow",
        &[
            ("threshold", ParamValue::Number(0.0)),
            ("radius", ParamValue::Number(32.0)),
            ("intensity", ParamValue::Number(0.8)),
        ],
    )
    .unwrap();
    let outer_glow = || {
        Node::Layer(Layer {
            bounds: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
            effects: vec![glow.clone()],
            adjust: true,
            ..Layer::new(vec![cover(64.0, Color::WHITE)])
        })
    };
    let stacked = Frame {
        background: Some(Color::WHITE),
        nodes: vec![solid.clone(), bounded_radial, outer_glow()],
        ..Frame::default()
    };
    let without_radial = Frame {
        background: Some(Color::WHITE),
        nodes: vec![solid, outer_glow()],
        ..Frame::default()
    };
    let a = render_with(&stacked, 64, 64, RenderOptions::GOLDEN).unwrap();
    let b = render_with(&without_radial, 64, 64, RenderOptions::GOLDEN).unwrap();
    assert_eq!(a.pixels(), b.pixels());
    assert_eq!(a.pixel(2, 2).unwrap()[3], 255);
}
