//! Unit tests for `src/blend.rs`.

use super::*;
use nakkash_format::Kind;

#[test]
fn names_are_unique_and_round_trip() {
    let mut names: Vec<&str> = BLEND_MODES.iter().map(|s| s.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), BLEND_MODES.len());
    for spec in BLEND_MODES {
        assert_eq!(BlendMode::named(spec.name).unwrap(), spec.mode);
        assert_eq!(spec.mode.name(), spec.name);
        // By what the row says, not by `==`: `BLEND_MODES` is a constant, so
        // each use may hold its own copy of a row's laying function, and two
        // copies' addresses differ in some builds (Linux CI on development).
        let found = spec.mode.spec();
        assert_eq!(
            (found.name, found.mode, found.vello),
            (spec.name, spec.mode, spec.vello)
        );
    }
}

#[test]
fn every_mode_has_exactly_one_row() {
    for spec in BLEND_MODES {
        let rows = BLEND_MODES.iter().filter(|s| s.mode == spec.mode).count();
        assert_eq!(rows, 1, "{}", spec.name);
    }
    // Every variant: separable, non-separable, add, linear light, subtract,
    // and the stencils and silhouettes.
    assert_eq!(BLEND_MODES.len(), 35);
}

#[test]
fn only_the_float_canvas_lays_the_modes_vello_lacks() {
    let floats: Vec<&str> = BLEND_MODES
        .iter()
        .filter(|s| s.mode.laid_in_floats())
        .map(|s| s.name)
        .collect();
    assert_eq!(
        floats,
        [
            "linear-light",
            "subtract",
            "divide",
            "linear-burn",
            "vivid-light",
            "pin-light",
            "hard-mix",
            "lighter-color",
            "darker-color",
            "lighter-luma",
            "hue-clamped",
            "saturation-clamped",
            "color-clamped",
            "luminosity-clamped",
            "stencil-alpha",
            "stencil-luma",
            "silhouette-alpha",
            "silhouette-luma",
        ]
    );
    let keeping: Vec<&str> = BLEND_MODES
        .iter()
        .filter(|s| s.mode.keeps_below())
        .map(|s| s.name)
        .collect();
    assert_eq!(
        keeping,
        [
            "stencil-alpha",
            "stencil-luma",
            "silhouette-alpha",
            "silhouette-luma"
        ]
    );
}

#[test]
fn stencils_and_silhouettes_keep_below_by_alpha_or_luma() {
    let below = [0.8, 0.4, 0.2, 0.8];
    let close = |a: [f32; 4], b: [f32; 4]| {
        assert!(
            a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6),
            "{a:?} {b:?}"
        );
    };
    // Half-transparent mid grey, premultiplied: alpha 0.5, luma 0.25.
    let source = [0.25, 0.25, 0.25, 0.5];
    close(
        BlendMode::StencilAlpha.lay(below, source),
        below.map(|c| c * 0.5),
    );
    close(
        BlendMode::SilhouetteAlpha.lay(below, source),
        below.map(|c| c * 0.5),
    );
    close(
        BlendMode::StencilLuma.lay(below, source),
        below.map(|c| c * 0.25),
    );
    close(
        BlendMode::SilhouetteLuma.lay(below, source),
        below.map(|c| c * 0.75),
    );
    // Nothing laid: a stencil keeps nothing, a silhouette everything.
    close(BlendMode::StencilAlpha.lay(below, [0.0; 4]), [0.0; 4]);
    close(BlendMode::SilhouetteLuma.lay(below, [0.0; 4]), below);
}

#[test]
fn linear_light_adds_twice_the_layer_less_one() {
    let lay = |b: f32, s: f32| BlendMode::LinearLight.lay([b, b, b, 1.0], [s, s, s, 1.0])[0];
    assert!((lay(0.5, 0.25) - 0.0).abs() < 1e-6);
    assert!((lay(0.5, 0.6) - 0.7).abs() < 1e-6);
    assert!((lay(0.9, 0.9) - 1.0).abs() < 1e-6);
}

#[test]
fn subtract_takes_the_layer_away_down_to_black() {
    let lay = |b: f32, s: f32| BlendMode::Subtract.lay([b, b, b, 1.0], [s, s, s, 1.0])[0];
    assert!((lay(0.75, 0.25) - 0.5).abs() < 1e-6);
    assert_eq!(lay(0.25, 0.75), 0.0);
}

/// What `mode` makes of the colour `s` over `b`.
fn laid(mode: BlendMode, b: [f32; 3], s: [f32; 3]) -> [f32; 3] {
    let [r, g, b, a] = mode.lay([b[0], b[1], b[2], 1.0], [s[0], s[1], s[2], 1.0]);
    assert_eq!(a, 1.0);
    [r, g, b]
}

#[test]
fn the_modes_of_one_channel_follow_their_rules() {
    // Over 0.4, laid 0.8 and 0.1.
    for (mode, light, dark) in [
        (BlendMode::Divide, 0.5, 1.0),
        (BlendMode::LinearBurn, 0.2, 0.0),
        (BlendMode::VividLight, 1.0, 0.0),
        (BlendMode::PinLight, 0.6, 0.2),
        (BlendMode::HardMix, 1.0, 0.0),
    ] {
        for (s, expected) in [(0.8, light), (0.1, dark)] {
            let [made, ..] = laid(mode, [0.4; 3], [s; 3]);
            assert!((made - expected).abs() < 1e-5, "{mode:?} of {s}: {made}");
        }
    }
}

#[test]
fn a_lighter_and_a_darker_colour_are_whole_ones() {
    let (red, blue) = ([0.9, 0.1, 0.1], [0.1, 0.1, 0.8]);
    assert_eq!(laid(BlendMode::LighterColor, red, blue), red);
    assert_eq!(laid(BlendMode::LighterColor, blue, red), red);
    assert_eq!(laid(BlendMode::DarkerColor, red, blue), blue);
    // More in all, and yet of less luma.
    let green = [0.0, 0.6, 0.0];
    assert_eq!(laid(BlendMode::LighterColor, green, blue), blue);
    assert_eq!(laid(BlendMode::LighterLuma, green, blue), green);
}

#[test]
fn the_clamped_modes_keep_the_luma_until_a_channel_is_full() {
    let near = |made: [f32; 3], expected: [f32; 3]| {
        let off = made.iter().zip(expected).map(|(a, b)| (a - b).abs());
        assert!(off.fold(0.0, f32::max) < 1e-5, "{made:?}");
    };
    // A grey has no hue and counts as a red, of the same luma.
    let grey = laid(BlendMode::SaturationClamped, [0.5; 3], [0.4, 0.2, 0.2]);
    let d = 0.5 - 0.2126 * 0.2;
    near(grey, [0.2 + d, d, d]);
    // Blue brought to the luma of white is white where it is full.
    near(
        laid(BlendMode::ColorClamped, [1.0; 3], [0.0, 0.0, 1.0]),
        [1.0 - 0.114, 1.0 - 0.114, 1.0],
    );
    near(
        laid(BlendMode::LuminosityClamped, [0.0, 0.0, 1.0], [1.0; 3]),
        [1.0 - 0.114, 1.0 - 0.114, 1.0],
    );
    // A colour of the same hue stays as it is.
    near(
        laid(BlendMode::HueClamped, [0.2, 0.4, 0.6], [0.1, 0.2, 0.3]),
        [0.2, 0.4, 0.6],
    );
}

#[test]
fn modes_map_to_their_vello_mix_and_compose() {
    assert_eq!(
        BlendMode::Multiply.to_vello(),
        peniko::BlendMode {
            mix: Mix::Multiply,
            compose: Compose::SrcOver
        }
    );
    assert_eq!(
        BlendMode::Add.to_vello(),
        peniko::BlendMode {
            mix: Mix::Normal,
            compose: Compose::Plus
        }
    );
    assert_eq!(BlendMode::default(), BlendMode::Normal);
}

#[test]
fn an_unknown_mode_lists_every_name() {
    let e = BlendMode::named("glow").unwrap_err();
    assert_eq!(e.kind, Kind::UnknownName);
    let expected = e.expected.unwrap();
    for spec in BLEND_MODES {
        assert!(expected.contains(spec.name), "{}", spec.name);
    }
}

#[test]
fn steep_and_steep_below_match_their_measured_slopes() {
    let steep: Vec<&str> = BLEND_MODES
        .iter()
        .filter(|s| s.mode.steep())
        .map(|s| s.name)
        .collect();
    assert_eq!(
        steep,
        [
            "color-dodge",
            "color-burn",
            "hard-light",
            "hue",
            "color",
            "luminosity",
            "linear-light",
            "divide",
            "vivid-light",
            "pin-light",
            "hard-mix",
            "lighter-color",
            "darker-color",
            "lighter-luma",
            "hue-clamped",
            "saturation-clamped",
            "color-clamped",
        ]
    );
    let steep_below: Vec<&str> = BLEND_MODES
        .iter()
        .filter(|s| s.mode.steep_below())
        .map(|s| s.name)
        .collect();
    assert_eq!(
        steep_below,
        [
            "color-dodge",
            "color-burn",
            "hue",
            "saturation",
            "color",
            "luminosity",
            "divide",
            "vivid-light",
            "hard-mix",
            "lighter-color",
            "darker-color",
            "lighter-luma",
            "hue-clamped",
            "saturation-clamped",
        ]
    );
}

fn draw_pair(frame: &crate::list::Frame, width: u32, height: u32) -> (crate::Image, crate::Image) {
    let draw = |quality| {
        crate::render_with(
            frame,
            width,
            height,
            crate::RenderOptions {
                quality,
                simd: crate::Simd::Portable,
                dither: false,
            },
        )
        .expect("rendered")
    };
    (draw(crate::Quality::Fast), draw(crate::Quality::Precise))
}

fn max_channel_diff(a: &crate::Image, b: &crate::Image) -> (u8, u32, u32) {
    let mut worst = (0u8, 0u32, 0u32);
    for y in 0..a.height() {
        for x in 0..a.width() {
            let pa = a.pixel(x, y).unwrap();
            let pb = b.pixel(x, y).unwrap();
            for c in 0..4 {
                let d = pa[c].abs_diff(pb[c]);
                if d > worst.0 {
                    worst = (d, x, y);
                }
            }
        }
    }
    worst
}

fn faint_sweep(color: crate::Color) -> Vec<crate::Node> {
    use vello_cpu::kurbo::{Rect, Shape};
    (0..64)
        .map(|i| {
            let x = f64::from(i);
            crate::Node::Path(crate::PathDraw {
                path: Rect::new(x, 0.0, x + f64::from(i) / 64.0, 8.0).to_path(0.1),
                paint: crate::Paint::Solid(color),
                style: crate::DrawStyle::Fill(crate::FillRule::NonZero),
            })
        })
        .collect()
}

fn rect_node(x0: f64, y0: f64, x1: f64, y1: f64, color: crate::Color) -> crate::Node {
    use vello_cpu::kurbo::{Rect, Shape};
    crate::Node::Path(crate::PathDraw {
        path: Rect::new(x0, y0, x1, y1).to_path(0.1),
        paint: crate::Paint::Solid(color),
        style: crate::DrawStyle::Fill(crate::FillRule::NonZero),
    })
}

#[test]
fn plain_vello_steep_blends_draw_the_same_at_either_quality() {
    let cases = [
        (
            "color-dodge",
            crate::Color::rgba(0.12, 0.45, 0.85, 1.0),
            crate::Color::rgba(0.992, 0.985, 0.99, 0.63),
        ),
        (
            "color-burn",
            crate::Color::rgba(0.88, 0.42, 0.15, 1.0),
            crate::Color::rgba(0.008, 0.015, 0.01, 0.63),
        ),
        (
            "hard-light",
            crate::Color::rgba(0.18, 0.32, 0.54, 1.0),
            crate::Color::rgba(142.0 / 255.0, 0.24, 0.39, 0.59),
        ),
        (
            "hue",
            crate::Color::rgba(0.15, 0.72, 0.94, 1.0),
            crate::Color::rgba(0.504, 0.500, 0.498, 0.59),
        ),
        (
            "color",
            crate::Color::rgba(0.05, 0.55, 0.95, 1.0),
            crate::Color::rgba(0.97, 0.03, 0.22, 0.47),
        ),
        (
            "luminosity",
            crate::Color::rgba(0.05, 0.55, 0.95, 1.0),
            crate::Color::rgba(0.97, 0.03, 0.22, 0.47),
        ),
    ];
    for (name, bg, fg) in cases {
        let frame = crate::list::Frame {
            background: Some(bg),
            nodes: vec![crate::Node::Layer(crate::Layer {
                blend: BlendMode::named(name).unwrap(),
                ..crate::Layer::new(faint_sweep(fg))
            })],
            ..crate::list::Frame::default()
        };
        let (fast, precise) = draw_pair(&frame, 64, 8);
        let (diff, x, y) = max_channel_diff(&fast, &precise);
        assert_eq!(diff, 0, "{name}: max diff {diff} at ({x}, {y})");
    }
}

#[test]
fn effected_masked_and_projected_steep_layers_stay_within_one_level() {
    use vello_cpu::kurbo::{Affine, Rect, Shape};
    let modes = [
        (
            "color-dodge",
            crate::Color::rgba(0.12, 0.45, 0.85, 1.0),
            crate::Color::rgba(0.992, 0.985, 0.99, 0.63),
        ),
        (
            "color-burn",
            crate::Color::rgba(0.88, 0.42, 0.15, 1.0),
            crate::Color::rgba(0.008, 0.015, 0.01, 0.63),
        ),
        (
            "hue",
            crate::Color::rgba(0.15, 0.72, 0.94, 1.0),
            crate::Color::rgba(0.504, 0.500, 0.498, 0.59),
        ),
        (
            "hard-light",
            crate::Color::rgba(0.18, 0.32, 0.54, 1.0),
            crate::Color::rgba(142.0 / 255.0, 0.24, 0.39, 0.59),
        ),
    ];
    for (name, bg, fg) in modes {
        let mode = BlendMode::named(name).unwrap();
        let blur = crate::Effect::new(
            "gaussian-blur",
            &[("blurriness", crate::ParamValue::Number(2.0))],
        )
        .expect("gaussian-blur");
        let variants = [
            (
                "effected",
                crate::Layer {
                    blend: mode,
                    effects: vec![blur],
                    ..crate::Layer::new(faint_sweep(fg))
                },
            ),
            (
                "masked",
                crate::Layer {
                    blend: mode,
                    masks: vec![crate::LayerMask {
                        path: Rect::new(4.0, 1.0, 60.0, 7.0).to_path(0.1),
                        mode: crate::MaskMode::Add,
                        inverted: false,
                        opacity: 1.0,
                        feather: [0.0, 0.0],
                        expand: 0.0,
                        layer: None,
                    }],
                    ..crate::Layer::new(faint_sweep(fg))
                },
            ),
            (
                "projected",
                crate::Layer {
                    blend: mode,
                    bounds: Some(Rect::new(0.0, 0.0, 64.0, 8.0)),
                    projection: Some(crate::Projection::new(crate::Homography::from(
                        Affine::translate((0.25, 0.0)),
                    ))),
                    ..crate::Layer::new(faint_sweep(fg))
                },
            ),
        ];
        for (label, inner) in variants {
            let frame = crate::list::Frame {
                background: Some(bg),
                nodes: vec![crate::Node::Layer(crate::Layer {
                    opacity: 0.8,
                    isolate: true,
                    ..crate::Layer::new(vec![crate::Node::Layer(inner)])
                })],
                ..crate::list::Frame::default()
            };
            let (fast, precise) = draw_pair(&frame, 64, 8);
            let (diff, x, y) = max_channel_diff(&fast, &precise);
            assert!(diff <= 1, "{name} ({label}): max diff {diff} at ({x}, {y})");
        }
    }
}

#[test]
fn saturation_over_near_grey_anti_aliased_backdrop_draws_the_same_at_either_quality() {
    let frame = crate::list::Frame {
        background: Some(crate::Color::rgba(0.5, 0.5, 0.5, 1.0)),
        nodes: vec![
            crate::Node::Layer(crate::Layer::new(faint_sweep(crate::Color::rgba(
                0.504, 0.500, 0.496, 0.61,
            )))),
            crate::Node::Layer(crate::Layer {
                blend: BlendMode::Saturation,
                ..crate::Layer::new(vec![rect_node(
                    0.0,
                    0.0,
                    64.0,
                    8.0,
                    crate::Color::rgba(0.95, 0.05, 0.25, 0.7),
                )])
            }),
        ],
        ..crate::list::Frame::default()
    };
    let (fast, precise) = draw_pair(&frame, 64, 8);
    let (diff, x, y) = max_channel_diff(&fast, &precise);
    assert_eq!(diff, 0, "saturation: max diff {diff} at ({x}, {y})");
}

#[test]
fn steep_adjustment_layer_with_effect_stays_within_one_level() {
    let blur = crate::Effect::new(
        "gaussian-blur",
        &[("blurriness", crate::ParamValue::Number(1.5))],
    )
    .expect("gaussian-blur");
    let frame = crate::list::Frame {
        background: Some(crate::Color::rgba(0.12, 0.45, 0.85, 1.0)),
        nodes: vec![
            crate::Node::Layer(crate::Layer::new(faint_sweep(crate::Color::rgba(
                0.992, 0.985, 0.99, 0.63,
            )))),
            crate::Node::Layer(crate::Layer {
                blend: BlendMode::ColorDodge,
                adjust: true,
                effects: vec![blur],
                ..crate::Layer::new(Vec::new())
            }),
        ],
        ..crate::list::Frame::default()
    };
    let (fast, precise) = draw_pair(&frame, 64, 8);
    let (diff, x, y) = max_channel_diff(&fast, &precise);
    assert!(diff <= 1, "steep adjust: max diff {diff} at ({x}, {y})");
}

#[test]
fn steep_layer_with_translucent_fill_child_stays_within_one_level() {
    let fill = crate::Effect::new(
        "fill",
        &[
            (
                "color",
                crate::ParamValue::Color(crate::Color::rgba(
                    73.0 / 255.0,
                    168.0 / 255.0,
                    111.0 / 255.0,
                    1.0,
                )),
            ),
            ("opacity", crate::ParamValue::Number(0.46)),
        ],
    )
    .expect("fill");
    for mode in [BlendMode::ColorDodge, BlendMode::HardLight] {
        let child = crate::Layer {
            effects: vec![fill.clone()],
            ..crate::Layer::new(faint_sweep(crate::Color::rgba(0.95, 0.92, 0.96, 0.93)))
        };
        let frame = crate::list::Frame {
            background: Some(crate::Color::rgba(0.12, 0.45, 0.85, 1.0)),
            nodes: vec![crate::Node::Layer(crate::Layer {
                blend: mode,
                ..crate::Layer::new(vec![crate::Node::Layer(child)])
            })],
            ..crate::list::Frame::default()
        };
        let (fast, precise) = draw_pair(&frame, 64, 8);
        let (diff, x, y) = max_channel_diff(&fast, &precise);
        assert!(
            diff <= 1,
            "{mode:?} with translucent fill child: max diff {diff} at ({x}, {y})"
        );
    }
}

#[test]
fn shared_node_in_normal_and_steep_layers_draws_without_cache_collision() {
    let blur = crate::Effect::new(
        "gaussian-blur",
        &[("blurriness", crate::ParamValue::Number(1.5))],
    )
    .expect("gaussian-blur");
    let shared_children = faint_sweep(crate::Color::rgba(0.992, 0.985, 0.99, 0.63));
    let normal_layer = crate::Layer {
        blend: BlendMode::Normal,
        effects: vec![blur.clone()],
        ..crate::Layer::new(shared_children.clone())
    };
    let steep_layer = crate::Layer {
        blend: BlendMode::ColorDodge,
        effects: vec![blur],
        ..crate::Layer::new(shared_children)
    };
    let frame = crate::list::Frame {
        background: Some(crate::Color::rgba(0.12, 0.45, 0.85, 1.0)),
        nodes: vec![
            crate::Node::Layer(normal_layer),
            crate::Node::Layer(steep_layer),
        ],
        ..crate::list::Frame::default()
    };
    let (fast, precise) = draw_pair(&frame, 64, 8);
    let (diff, x, y) = max_channel_diff(&fast, &precise);
    assert!(diff <= 1, "shared node: max diff {diff} at ({x}, {y})");
}
