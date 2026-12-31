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

#[test]
fn effect_steep_matches_blending_effect_slopes() {
    use crate::{Effect, ParamValue};
    let fx = |name: &str, params: &[(&str, ParamValue)]| {
        Effect::new(name, params).unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    let mode_idx = |choices: &[&str], name: &str| -> u8 {
        choices
            .iter()
            .position(|c| *c == name)
            .and_then(|i| u8::try_from(i).ok())
            .unwrap_or_else(|| panic!("missing mode {name}"))
    };
    let comp_modes = crate::composite::COMPOSITE_MODES;
    let solid_modes = crate::composite::SOLID_COMPOSITE_MODES;
    let gen_modes = crate::generate::GENERATOR_MODES;
    let noise_modes = crate::generate::NOISE_MODES;
    let inner_modes = crate::blur::INNER_SHADOW_MODES;
    let glow_ops = crate::blur::GLOW_OPERATIONS;

    // composite-original
    for steep in [
        "color-dodge",
        "color-burn",
        "hard-mix",
        "vivid-light",
        "linear-burn",
        "linear-light",
        "multiply",
        "add",
        "alpha-add",
        "pin-light",
    ] {
        assert!(
            fx(
                "composite-original",
                &[("mode", ParamValue::Choice(mode_idx(comp_modes, steep)))]
            )
            .steep(),
            "composite-original {steep}"
        );
    }
    for plain in ["copy", "darken", "lighten"] {
        assert!(
            !fx(
                "composite-original",
                &[("mode", ParamValue::Choice(mode_idx(comp_modes, plain)))]
            )
            .steep(),
            "composite-original {plain}"
        );
    }
    assert!(
        !fx(
            "composite-original",
            &[
                ("mode", ParamValue::Choice(mode_idx(comp_modes, "in-front"))),
                ("rgb-only", ParamValue::Choice(0)),
            ]
        )
        .steep()
    );
    assert!(
        fx(
            "composite-original",
            &[
                ("mode", ParamValue::Choice(mode_idx(comp_modes, "in-front"))),
                ("rgb-only", ParamValue::Choice(1)),
            ]
        )
        .steep()
    );
    assert!(
        !fx(
            "composite-original",
            &[
                ("opacity", ParamValue::Number(0.0)),
                (
                    "mode",
                    ParamValue::Choice(mode_idx(comp_modes, "color-dodge"))
                ),
            ]
        )
        .steep()
    );

    // mix == 0 disables steepness
    let mixed_out = fx(
        "composite-original",
        &[(
            "mode",
            ParamValue::Choice(mode_idx(comp_modes, "color-dodge")),
        )],
    )
    .with_mix(0.0)
    .expect("mix");
    assert!(!mixed_out.steep());

    // solid-composite uses over_slope
    assert!(
        fx(
            "solid-composite",
            &[(
                "mode",
                ParamValue::Choice(mode_idx(solid_modes, "luminosity"))
            ),]
        )
        .steep()
    );
    assert!(
        fx(
            "solid-composite",
            &[(
                "mode",
                ParamValue::Choice(mode_idx(solid_modes, "color-dodge"))
            ),]
        )
        .steep()
    );
    assert!(
        !fx(
            "solid-composite",
            &[("mode", ParamValue::Choice(mode_idx(solid_modes, "normal")))]
        )
        .steep()
    );
    assert!(
        !fx(
            "solid-composite",
            &[
                ("source-opacity", ParamValue::Number(0.0)),
                (
                    "mode",
                    ParamValue::Choice(mode_idx(solid_modes, "color-dodge"))
                ),
            ]
        )
        .steep()
    );
    assert!(
        !fx(
            "solid-composite",
            &[
                ("opacity", ParamValue::Number(0.0)),
                (
                    "mode",
                    ParamValue::Choice(mode_idx(solid_modes, "color-dodge"))
                ),
            ]
        )
        .steep()
    );

    // four-color, grid, fractal-noise, inner-shadow use under_slope
    assert!(
        fx(
            "four-color",
            &[(
                "mode",
                ParamValue::Choice(mode_idx(gen_modes, "color-burn"))
            )]
        )
        .steep()
    );
    assert!(
        !fx(
            "four-color",
            &[("mode", ParamValue::Choice(mode_idx(gen_modes, "replace")))]
        )
        .steep()
    );
    assert!(
        !fx(
            "four-color",
            &[
                ("opacity", ParamValue::Number(0.0)),
                (
                    "mode",
                    ParamValue::Choice(mode_idx(gen_modes, "color-burn"))
                ),
            ]
        )
        .steep()
    );

    assert!(
        fx(
            "grid",
            &[(
                "mode",
                ParamValue::Choice(mode_idx(gen_modes, "color-burn"))
            )]
        )
        .steep()
    );
    assert!(
        !fx(
            "grid",
            &[("mode", ParamValue::Choice(mode_idx(gen_modes, "over")))]
        )
        .steep()
    );

    assert!(
        fx(
            "fractal-noise",
            &[(
                "mode",
                ParamValue::Choice(mode_idx(noise_modes, "color-burn"))
            )]
        )
        .steep()
    );
    assert!(
        !fx(
            "fractal-noise",
            &[("mode", ParamValue::Choice(mode_idx(noise_modes, "over")))]
        )
        .steep()
    );

    assert!(
        fx(
            "inner-shadow",
            &[(
                "mode",
                ParamValue::Choice(mode_idx(inner_modes, "color-burn"))
            )]
        )
        .steep()
    );
    assert!(
        !fx(
            "inner-shadow",
            &[("mode", ParamValue::Choice(mode_idx(inner_modes, "normal")))]
        )
        .steep()
    );

    // glow: threshold > 0, intensity > 1, or non-glow-only with steep_self
    assert!(
        fx(
            "glow",
            &[
                ("threshold", ParamValue::Number(0.0)),
                ("intensity", ParamValue::Number(1.0)),
                ("composite", ParamValue::Choice(0)),
                ("operation", ParamValue::Choice(mode_idx(glow_ops, "color"))),
            ]
        )
        .steep()
    );
    assert!(
        fx(
            "glow",
            &[
                ("threshold", ParamValue::Number(0.6)),
                ("intensity", ParamValue::Number(1.0)),
                ("composite", ParamValue::Choice(1)),
                (
                    "operation",
                    ParamValue::Choice(mode_idx(glow_ops, "normal"))
                ),
            ]
        )
        .steep()
    );
    assert!(
        fx(
            "glow",
            &[
                ("threshold", ParamValue::Number(0.0)),
                ("intensity", ParamValue::Number(1.5)),
                ("composite", ParamValue::Choice(1)),
                (
                    "operation",
                    ParamValue::Choice(mode_idx(glow_ops, "normal"))
                ),
            ]
        )
        .steep()
    );
    assert!(
        !fx(
            "glow",
            &[
                ("threshold", ParamValue::Number(0.0)),
                ("intensity", ParamValue::Number(1.0)),
                ("composite", ParamValue::Choice(0)),
                (
                    "operation",
                    ParamValue::Choice(mode_idx(glow_ops, "normal"))
                ),
            ]
        )
        .steep()
    );
    assert!(
        !fx(
            "glow",
            &[
                ("threshold", ParamValue::Number(0.0)),
                ("intensity", ParamValue::Number(1.0)),
                ("composite", ParamValue::Choice(1)),
                ("operation", ParamValue::Choice(mode_idx(glow_ops, "color"))),
            ]
        )
        .steep()
    );
    assert!(
        !fx(
            "glow",
            &[
                ("threshold", ParamValue::Number(0.6)),
                ("intensity", ParamValue::Number(0.0)),
                ("operation", ParamValue::Choice(mode_idx(glow_ops, "color"))),
            ]
        )
        .steep()
    );
    assert!(!fx("gaussian-blur", &[]).steep());
}

#[test]
fn steep_blending_effects_stay_within_one_level_at_fast_quality() {
    use crate::{Effect, ParamValue};
    use vello_cpu::kurbo::{Rect, Shape};
    let mode_idx = |choices: &[&str], name: &str| -> u8 {
        choices
            .iter()
            .position(|c| *c == name)
            .and_then(|i| u8::try_from(i).ok())
            .unwrap_or_else(|| panic!("missing mode {name}"))
    };
    let fx = |name: &str, params: &[(&str, ParamValue)]| {
        Effect::new(name, params).unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    let children = || {
        let mut nodes = faint_sweep(crate::Color::rgba(0.992, 0.985, 0.99, 0.63));
        nodes.push(crate::Node::Path(crate::PathDraw {
            path: Rect::new(2.0, 1.0, 62.0, 7.0).to_path(0.1),
            paint: crate::Paint::Solid(crate::Color::rgba(0.504, 0.500, 0.498, 0.59)),
            style: crate::DrawStyle::Stroke(crate::StrokeStyle::new(1.5)),
        }));
        nodes
    };
    let comp_modes = crate::composite::COMPOSITE_MODES;
    let solid_modes = crate::composite::SOLID_COMPOSITE_MODES;
    let gen_modes = crate::generate::GENERATOR_MODES;
    let noise_modes = crate::generate::NOISE_MODES;
    let inner_modes = crate::blur::INNER_SHADOW_MODES;
    let glow_ops = crate::blur::GLOW_OPERATIONS;

    let mut cases: Vec<(&str, Vec<Effect>)> = Vec::new();
    for mode in [
        "color-dodge",
        "color-burn",
        "hard-mix",
        "vivid-light",
        "linear-burn",
        "multiply",
        "add",
        "alpha-add",
    ] {
        cases.push((
            mode,
            vec![fx(
                "composite-original",
                &[("mode", ParamValue::Choice(mode_idx(comp_modes, mode)))],
            )],
        ));
    }
    cases.extend([
        (
            "glow color",
            vec![fx(
                "glow",
                &[
                    ("radius", ParamValue::Number(10.0)),
                    ("operation", ParamValue::Choice(mode_idx(glow_ops, "color"))),
                ],
            )],
        ),
        (
            "glow color-dodge",
            vec![fx(
                "glow",
                &[
                    ("radius", ParamValue::Number(10.0)),
                    (
                        "operation",
                        ParamValue::Choice(mode_idx(glow_ops, "color-dodge")),
                    ),
                ],
            )],
        ),
        (
            "glow add",
            vec![fx(
                "glow",
                &[
                    ("threshold", ParamValue::Number(0.6)),
                    ("radius", ParamValue::Number(10.0)),
                    ("operation", ParamValue::Choice(mode_idx(glow_ops, "add"))),
                ],
            )],
        ),
        (
            "grid color-burn",
            vec![fx(
                "grid",
                &[
                    (
                        "color",
                        ParamValue::Color(crate::Color::rgba(0.03, 0.03, 0.03, 1.0)),
                    ),
                    (
                        "mode",
                        ParamValue::Choice(mode_idx(gen_modes, "color-burn")),
                    ),
                ],
            )],
        ),
        (
            "grid color",
            vec![fx(
                "grid",
                &[
                    (
                        "color",
                        ParamValue::Color(crate::Color::rgba(1.0, 0.0, 0.5, 1.0)),
                    ),
                    ("mode", ParamValue::Choice(mode_idx(gen_modes, "color"))),
                ],
            )],
        ),
        (
            "inner-shadow color-burn",
            vec![fx(
                "inner-shadow",
                &[
                    (
                        "color",
                        ParamValue::Color(crate::Color::rgba(0.03, 0.03, 0.03, 1.0)),
                    ),
                    ("softness", ParamValue::Number(10.0)),
                    (
                        "mode",
                        ParamValue::Choice(mode_idx(inner_modes, "color-burn")),
                    ),
                ],
            )],
        ),
        (
            "inner-shadow color-dodge",
            vec![fx(
                "inner-shadow",
                &[
                    (
                        "color",
                        ParamValue::Color(crate::Color::rgba(0.97, 0.97, 0.97, 1.0)),
                    ),
                    ("softness", ParamValue::Number(10.0)),
                    (
                        "mode",
                        ParamValue::Choice(mode_idx(inner_modes, "color-dodge")),
                    ),
                ],
            )],
        ),
        (
            "four-color color-burn",
            vec![fx(
                "four-color",
                &[(
                    "mode",
                    ParamValue::Choice(mode_idx(gen_modes, "color-burn")),
                )],
            )],
        ),
        (
            "four-color color-dodge",
            vec![fx(
                "four-color",
                &[(
                    "mode",
                    ParamValue::Choice(mode_idx(gen_modes, "color-dodge")),
                )],
            )],
        ),
        (
            "fractal-noise color-burn",
            vec![fx(
                "fractal-noise",
                &[(
                    "mode",
                    ParamValue::Choice(mode_idx(noise_modes, "color-burn")),
                )],
            )],
        ),
        (
            "fractal-noise color-dodge",
            vec![fx(
                "fractal-noise",
                &[(
                    "mode",
                    ParamValue::Choice(mode_idx(noise_modes, "color-dodge")),
                )],
            )],
        ),
        (
            "solid-composite luminosity",
            vec![fx(
                "solid-composite",
                &[
                    (
                        "color",
                        ParamValue::Color(crate::Color::rgba(1.0, 0.0, 0.5, 1.0)),
                    ),
                    (
                        "mode",
                        ParamValue::Choice(mode_idx(solid_modes, "luminosity")),
                    ),
                ],
            )],
        ),
        (
            "solid-composite color-dodge",
            vec![fx(
                "solid-composite",
                &[
                    (
                        "color",
                        ParamValue::Color(crate::Color::rgba(0.5, 0.5, 0.5, 1.0)),
                    ),
                    (
                        "mode",
                        ParamValue::Choice(mode_idx(solid_modes, "color-dodge")),
                    ),
                ],
            )],
        ),
        (
            "pinned swivel-tilt + composite-original color-dodge",
            vec![
                fx("swivel-tilt", &[("swivel", ParamValue::Number(10.0))]),
                fx(
                    "composite-original",
                    &[(
                        "mode",
                        ParamValue::Choice(mode_idx(comp_modes, "color-dodge")),
                    )],
                ),
            ],
        ),
    ]);

    for (label, effects) in &cases {
        let frame = crate::list::Frame {
            background: Some(crate::Color::rgba(0.12, 0.45, 0.85, 1.0)),
            nodes: vec![crate::Node::Layer(crate::Layer {
                bounds: Some(Rect::new(0.0, 0.0, 64.0, 8.0)),
                effects: effects.clone(),
                ..crate::Layer::new(children())
            })],
            ..crate::list::Frame::default()
        };
        let (fast, precise) = draw_pair(&frame, 64, 8);
        let (diff, x, y) = max_channel_diff(&fast, &precise);
        assert!(diff <= 1, "{label}: max diff {diff} at ({x}, {y})");
    }

    for (label, effect) in [
        (
            "adjust glow color",
            fx(
                "glow",
                &[
                    ("radius", ParamValue::Number(10.0)),
                    ("operation", ParamValue::Choice(mode_idx(glow_ops, "color"))),
                ],
            ),
        ),
        (
            "adjust grid color-burn",
            fx(
                "grid",
                &[
                    (
                        "color",
                        ParamValue::Color(crate::Color::rgba(0.03, 0.03, 0.03, 1.0)),
                    ),
                    (
                        "mode",
                        ParamValue::Choice(mode_idx(gen_modes, "color-burn")),
                    ),
                ],
            ),
        ),
    ] {
        let frame = crate::list::Frame {
            background: Some(crate::Color::rgba(0.12, 0.45, 0.85, 1.0)),
            nodes: vec![
                crate::Node::Layer(crate::Layer::new(children())),
                crate::Node::Layer(crate::Layer {
                    adjust: true,
                    effects: vec![effect],
                    ..crate::Layer::new(Vec::new())
                }),
            ],
            ..crate::list::Frame::default()
        };
        let (fast, precise) = draw_pair(&frame, 64, 8);
        let (diff, x, y) = max_channel_diff(&fast, &precise);
        assert!(diff <= 1, "{label}: max diff {diff} at ({x}, {y})");
    }
}

#[test]
fn shared_node_in_normal_and_steep_effect_layers_draws_without_cache_collision() {
    use crate::{Effect, ParamValue};
    let blur = Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(1.5))])
        .expect("gaussian-blur");
    let dodge_idx = u8::try_from(
        crate::composite::COMPOSITE_MODES
            .iter()
            .position(|m| *m == "color-dodge")
            .expect("color-dodge"),
    )
    .expect("fits in u8");
    let steep_fx = Effect::new(
        "composite-original",
        &[("mode", ParamValue::Choice(dodge_idx))],
    )
    .expect("composite-original");
    let shared_children = faint_sweep(crate::Color::rgba(0.992, 0.985, 0.99, 0.63));
    let normal_layer = crate::Layer {
        effects: vec![blur],
        ..crate::Layer::new(shared_children.clone())
    };
    let steep_layer = crate::Layer {
        effects: vec![steep_fx],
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

#[test]
fn effect_steep_matches_colour_channel_and_keying_slopes() {
    use crate::{Curve, Effect, ParamValue};
    let fx = |name: &str, params: &[(&str, ParamValue)]| {
        Effect::new(name, params).unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    let c = |v: u8| ParamValue::Choice(v);
    let n = |v: f32| ParamValue::Number(v);
    let col = |r, g, b| ParamValue::Color(crate::Color::rgba(r, g, b, 1.0));
    let curve = |pts: &[[f32; 2]]| ParamValue::Curve(Curve::new(pts).expect("curve"));

    // brightness-contrast
    assert!(!fx("brightness-contrast", &[]).steep());
    assert!(fx("brightness-contrast", &[("brightness", n(-0.10))]).steep());
    assert!(fx("brightness-contrast", &[("brightness", n(-0.32))]).steep());
    assert!(fx("brightness-contrast", &[("brightness", n(1.5))]).steep());
    assert!(fx("brightness-contrast", &[("contrast", n(0.5))]).steep());
    assert!(!fx("brightness-contrast", &[("legacy", c(1))]).steep());
    assert!(
        fx(
            "brightness-contrast",
            &[("contrast", n(0.5)), ("legacy", c(1))]
        )
        .steep()
    );
    assert!(
        !fx(
            "brightness-contrast",
            &[("contrast", n(-0.5)), ("legacy", c(1))]
        )
        .steep()
    );
    assert!(
        !fx("brightness-contrast", &[("brightness", n(-0.32))])
            .with_mix(0.0)
            .expect("mix")
            .steep()
    );

    // levels
    assert!(!fx("levels", &[]).steep());
    assert!(fx("levels", &[("gamma", n(2.0))]).steep());
    assert!(fx("levels", &[("gamma", n(0.5))]).steep());
    assert!(!fx("levels", &[("gamma", n(0.5)), ("output-white", n(0.5))]).steep());
    assert!(
        fx(
            "levels",
            &[("input-black", n(0.45)), ("input-white", n(0.55))]
        )
        .steep()
    );
    assert!(fx("levels", &[("output-black", n(0.5)), ("channel", c(4))]).steep());
    assert!(!fx("levels", &[("output-white", n(0.5)), ("channel", c(4))]).steep());

    // exposure
    assert!(!fx("exposure", &[]).steep());
    assert!(!fx("exposure", &[("exposure", n(-1.0))]).steep());
    assert!(fx("exposure", &[("exposure", n(1.0))]).steep());
    assert!(fx("exposure", &[("gamma", n(2.0))]).steep());
    assert!(fx("exposure", &[("offset", n(-0.1))]).steep());
    assert!(!fx("exposure", &[("offset", n(-0.1)), ("space", c(1))]).steep());

    // curves
    assert!(!fx("curves", &[]).steep());
    assert!(!fx("curves", &[("rgb", curve(&[[0.0, 0.0], [1.0, 1.0]]))]).steep());
    assert!(
        fx(
            "curves",
            &[(
                "rgb",
                curve(&[[0.0, 0.0], [0.49, 0.0], [0.51, 1.0], [1.0, 1.0]])
            )]
        )
        .steep()
    );
    assert!(fx("curves", &[("alpha", curve(&[[0.0, 0.5], [1.0, 1.0]]))]).steep());

    // posterize & color-threshold
    assert!(fx("posterize", &[("level", n(4.0))]).steep());
    assert!(!fx("posterize", &[("level", n(255.0))]).steep());
    assert!(fx("color-threshold", &[("level", n(0.5))]).steep());
    assert!(!fx("color-threshold", &[("blend", n(1.0))]).steep());

    // hue-saturation
    assert!(!fx("hue-saturation", &[]).steep());
    assert!(fx("hue-saturation", &[("hue", n(120.0))]).steep());
    assert!(fx("hue-saturation", &[("saturation", n(0.5))]).steep());
    assert!(!fx("hue-saturation", &[("saturation", n(-0.5))]).steep());
    assert!(
        fx(
            "hue-saturation",
            &[("mode", c(1)), ("colorize-saturation", n(1.0))]
        )
        .steep()
    );
    assert!(
        !fx(
            "hue-saturation",
            &[("mode", c(1)), ("colorize-saturation", n(0.0))]
        )
        .steep()
    );

    // tritone & toner
    assert!(fx("tritone", &[]).steep());
    assert!(!fx("tritone", &[("midtones", col(0.5, 0.5, 0.5))]).steep());
    assert!(!fx("tritone", &[("blend", n(1.0))]).steep());
    assert!(
        fx(
            "tritone",
            &[
                ("shadows", col(0.0, 0.0, 0.0)),
                ("midtones", col(1.0, 1.0, 1.0)),
                ("highlights", col(0.0, 0.0, 0.0)),
            ]
        )
        .steep()
    );
    assert!(!fx("toner", &[("tones", c(1))]).steep());
    assert!(!fx("toner", &[("tones", c(3))]).steep());
    assert!(
        fx(
            "toner",
            &[
                ("shadows", col(0.0, 0.0, 0.0)),
                ("darktones", col(1.0, 1.0, 1.0)),
                ("tones", c(2)),
            ]
        )
        .steep()
    );

    // black-white, invert, broadcast-colors, remove-color-matting
    assert!(!fx("black-white", &[]).steep());
    assert!(fx("black-white", &[("reds", n(3.0))]).steep());
    assert!(fx("black-white", &[("greens", n(-0.5))]).steep());
    assert!(!fx("invert", &[("channel", c(0))]).steep());
    assert!(fx("invert", &[("channel", c(4))]).steep());
    assert!(!fx("invert", &[("channel", c(4)), ("blend", n(1.0))]).steep());
    assert!(!fx("broadcast-colors", &[("action", c(0))]).steep());
    assert!(fx("broadcast-colors", &[("action", c(2))]).steep());
    assert!(fx("broadcast-colors", &[("action", c(3))]).steep());
    assert!(fx("remove-color-matting", &[]).steep());

    // color-key, extract, color-cycle
    assert!(fx("color-key", &[("tolerance", n(0.1)), ("softness", n(0.0))]).steep());
    assert!(
        fx(
            "color-key",
            &[("match", c(1)), ("tolerance", n(0.1)), ("softness", n(1.0))]
        )
        .steep()
    );
    assert!(!fx("color-key", &[("tolerance", n(0.1)), ("softness", n(1.0))]).steep());
    assert!(
        fx(
            "extract",
            &[("black", n(128.0)), ("black-softness", n(0.0))]
        )
        .steep()
    );
    assert!(!fx("extract", &[("black", n(0.0)), ("white", n(255.0))]).steep());
    assert!(!fx("color-cycle", &[("repetitions", n(1.0))]).steep());
    assert!(fx("color-cycle", &[("repetitions", n(10.0))]).steep());
    assert!(fx("color-cycle", &[("phase-from", c(4))]).steep());
    assert!(fx("color-cycle", &[("interpolate", c(1))]).steep());
    assert!(fx("color-cycle", &[("modify", c(7))]).steep());
    assert!(
        !fx(
            "color-cycle",
            &[("repetitions", n(10.0)), ("blend", n(1.0))]
        )
        .steep()
    );

    // shift-channels, channel-combiner, set-matte
    assert!(!fx("shift-channels", &[]).steep());
    assert!(fx("shift-channels", &[("alpha-from", c(4))]).steep());
    assert!(fx("shift-channels", &[("alpha-from", c(8))]).steep());
    assert!(fx("shift-channels", &[("red-from", c(5))]).steep());
    assert!(!fx("channel-combiner", &[("from", c(2))]).steep());
    assert!(fx("channel-combiner", &[("from", c(0))]).steep());
    assert!(fx("channel-combiner", &[("from", c(3))]).steep());
    assert!(fx("channel-combiner", &[("from", c(5)), ("to", c(4))]).steep());
    assert!(fx("channel-combiner", &[("from", c(5)), ("solid-alpha", c(1))]).steep());
    assert!(!fx("set-matte", &[("channel", c(0)), ("composite", c(0))]).steep());
    assert!(fx("set-matte", &[("channel", c(4)), ("composite", c(1))]).steep());
    assert!(fx("set-matte", &[("channel", c(5)), ("composite", c(0))]).steep());
}

#[test]
fn steep_colour_channel_and_keying_effects_stay_within_one_level_at_fast_quality() {
    use crate::{Curve, Effect, ParamValue};
    use std::sync::Arc;
    use vello_cpu::kurbo::{Rect, Shape};

    let fx = |name: &str, params: &[(&str, ParamValue)]| {
        Effect::new(name, params).unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    let c = |v: u8| ParamValue::Choice(v);
    let n = |v: f32| ParamValue::Number(v);
    let col = |r, g, b| ParamValue::Color(crate::Color::rgba(r, g, b, 1.0));
    let curve = |pts: &[[f32; 2]]| ParamValue::Curve(Curve::new(pts).expect("curve"));

    let children = || {
        let mut nodes = faint_sweep(crate::Color::rgba(0.992, 0.985, 0.99, 0.63));
        nodes.push(crate::Node::Path(crate::PathDraw {
            path: Rect::new(0.0, 0.0, 64.0, 8.0).to_path(0.1),
            paint: crate::Paint::Solid(crate::Color::rgba(0.0, 0.5, 1.0, 0.5)),
            style: crate::DrawStyle::Fill(crate::FillRule::NonZero),
        }));
        nodes.push(crate::Node::Path(crate::PathDraw {
            path: Rect::new(2.0, 1.0, 62.0, 7.0).to_path(0.1),
            paint: crate::Paint::Solid(crate::Color::rgba(0.504, 0.500, 0.498, 0.59)),
            style: crate::DrawStyle::Stroke(crate::StrokeStyle::new(1.5)),
        }));
        nodes
    };

    let matte_input = Arc::new(crate::Node::Layer(crate::Layer {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 8.0)),
        ..crate::Layer::new(faint_sweep(crate::Color::rgba(0.504, 0.500, 0.498, 0.59)))
    }));

    let cases: Vec<(&str, Effect)> = vec![
        (
            "bc -0.32",
            fx("brightness-contrast", &[("brightness", n(-0.32))]),
        ),
        (
            "bc -1.5",
            fx("brightness-contrast", &[("brightness", n(-1.5))]),
        ),
        (
            "bc +1.5 c=+1",
            fx(
                "brightness-contrast",
                &[("brightness", n(1.5)), ("contrast", n(1.0))],
            ),
        ),
        (
            "bc legacy c=0.5",
            fx(
                "brightness-contrast",
                &[("contrast", n(0.5)), ("legacy", c(1))],
            ),
        ),
        (
            "bc legacy c=1.0",
            fx(
                "brightness-contrast",
                &[("contrast", n(1.0)), ("legacy", c(1))],
            ),
        ),
        ("levels gamma=2", fx("levels", &[("gamma", n(2.0))])),
        ("levels gamma=0.2", fx("levels", &[("gamma", n(0.2))])),
        (
            "levels narrow",
            fx(
                "levels",
                &[("input-black", n(0.45)), ("input-white", n(0.55))],
            ),
        ),
        (
            "levels alpha ob=0.5",
            fx("levels", &[("output-black", n(0.5)), ("channel", c(4))]),
        ),
        ("exposure +3", fx("exposure", &[("exposure", n(3.0))])),
        ("exposure gamma=3", fx("exposure", &[("gamma", n(3.0))])),
        (
            "exposure offset=-0.49",
            fx("exposure", &[("offset", n(-0.49))]),
        ),
        (
            "curves steep",
            fx(
                "curves",
                &[(
                    "rgb",
                    curve(&[[0.0, 0.0], [0.49, 0.0], [0.51, 1.0], [1.0, 1.0]]),
                )],
            ),
        ),
        (
            "curves alpha",
            fx("curves", &[("alpha", curve(&[[0.0, 0.5], [1.0, 1.0]]))]),
        ),
        ("posterize 4", fx("posterize", &[("level", n(4.0))])),
        (
            "color-threshold 0.5",
            fx("color-threshold", &[("level", n(0.5))]),
        ),
        (
            "hue-sat sat=+1",
            fx("hue-saturation", &[("saturation", n(1.0))]),
        ),
        (
            "hue-sat hue=120",
            fx("hue-saturation", &[("hue", n(120.0))]),
        ),
        (
            "hue-sat colorize",
            fx(
                "hue-saturation",
                &[("mode", c(1)), ("colorize-saturation", n(1.0))],
            ),
        ),
        (
            "tritone sharp",
            fx(
                "tritone",
                &[
                    ("shadows", col(0.0, 0.0, 0.0)),
                    ("midtones", col(1.0, 1.0, 1.0)),
                    ("highlights", col(0.0, 0.0, 0.0)),
                ],
            ),
        ),
        (
            "toner pentone",
            fx(
                "toner",
                &[
                    ("shadows", col(0.0, 0.0, 0.0)),
                    ("darktones", col(1.0, 1.0, 1.0)),
                    ("brights", col(1.0, 1.0, 1.0)),
                    ("highlights", col(0.0, 0.0, 0.0)),
                    ("tones", c(2)),
                ],
            ),
        ),
        (
            "black-white extreme",
            fx("black-white", &[("reds", n(3.0)), ("greens", n(-2.0))]),
        ),
        ("invert alpha", fx("invert", &[("channel", c(4))])),
        (
            "broadcast key-out",
            fx(
                "broadcast-colors",
                &[("max-amplitude", n(50.0)), ("action", c(2))],
            ),
        ),
        (
            "remove-color-matting",
            fx(
                "remove-color-matting",
                &[("background", col(1.0, 1.0, 1.0))],
            ),
        ),
        (
            "color-key hard",
            fx(
                "color-key",
                &[
                    ("color", col(0.5, 0.5, 0.5)),
                    ("tolerance", n(0.01)),
                    ("softness", n(0.0)),
                ],
            ),
        ),
        (
            "color-key hue",
            fx(
                "color-key",
                &[
                    ("color", col(1.0, 0.0, 0.0)),
                    ("match", c(1)),
                    ("tolerance", n(0.2)),
                    ("softness", n(0.1)),
                ],
            ),
        ),
        (
            "color-key soft=0.05",
            fx(
                "color-key",
                &[
                    ("color", col(0.5, 0.5, 0.5)),
                    ("tolerance", n(0.01)),
                    ("softness", n(0.05)),
                ],
            ),
        ),
        (
            "extract hard",
            fx(
                "extract",
                &[
                    ("black", n(128.0)),
                    ("white", n(255.0)),
                    ("black-softness", n(0.0)),
                ],
            ),
        ),
        (
            "extract soft=5",
            fx(
                "extract",
                &[
                    ("black", n(128.0)),
                    ("white", n(255.0)),
                    ("black-softness", n(5.0)),
                ],
            ),
        ),
        (
            "color-cycle rep=10",
            fx("color-cycle", &[("repetitions", n(10.0))]),
        ),
        (
            "color-cycle hue",
            fx("color-cycle", &[("phase-from", c(4))]),
        ),
        (
            "color-cycle step",
            fx(
                "color-cycle",
                &[
                    ("interpolate", c(1)),
                    ("red", curve(&[[0.0, 0.0], [0.5, 1.0]])),
                ],
            ),
        ),
        (
            "shift-channels luma",
            fx("shift-channels", &[("alpha-from", c(4))]),
        ),
        (
            "shift-channels full",
            fx("shift-channels", &[("alpha-from", c(8))]),
        ),
        (
            "shift-channels red=hue",
            fx("shift-channels", &[("red-from", c(5))]),
        ),
        (
            "channel-combiner hue",
            fx("channel-combiner", &[("from", c(9))]),
        ),
        (
            "channel-combiner solid-a",
            fx("channel-combiner", &[("from", c(5)), ("solid-alpha", c(1))]),
        ),
        (
            "channel-combiner to-alpha",
            fx("channel-combiner", &[("from", c(11)), ("to", c(4))]),
        ),
        (
            "channel-combiner yuv-to-rgb",
            fx("channel-combiner", &[("from", c(3))]),
        ),
        (
            "set-matte non-comp",
            fx("set-matte", &[("channel", c(4)), ("composite", c(1))]),
        ),
        (
            "set-matte hue",
            fx("set-matte", &[("channel", c(5)), ("composite", c(0))]),
        ),
        (
            "set-matte external hue",
            fx("set-matte", &[("channel", c(5)), ("composite", c(0))])
                .with_input(Arc::clone(&matte_input)),
        ),
    ];

    for (label, effect) in cases {
        let frame = crate::list::Frame {
            background: Some(crate::Color::rgba(0.12, 0.45, 0.85, 1.0)),
            nodes: vec![crate::Node::Layer(crate::Layer {
                bounds: Some(Rect::new(0.0, 0.0, 64.0, 8.0)),
                effects: vec![effect],
                ..crate::Layer::new(children())
            })],
            ..crate::list::Frame::default()
        };
        let (fast, precise) = draw_pair(&frame, 64, 8);
        let (diff, x, y) = max_channel_diff(&fast, &precise);
        assert!(diff <= 1, "{label}: max diff {diff} at ({x}, {y})");
    }

    let adjust_frame = crate::list::Frame {
        background: Some(crate::Color::rgba(0.12, 0.45, 0.85, 1.0)),
        nodes: vec![
            crate::Node::Layer(crate::Layer::new(children())),
            crate::Node::Layer(crate::Layer {
                adjust: true,
                effects: vec![fx("brightness-contrast", &[("brightness", n(-0.32))])],
                ..crate::Layer::new(Vec::new())
            }),
        ],
        ..crate::list::Frame::default()
    };
    let (fast, precise) = draw_pair(&adjust_frame, 64, 8);
    let (diff, x, y) = max_channel_diff(&fast, &precise);
    assert!(diff <= 1, "adjust bc -0.32: max diff {diff} at ({x}, {y})");
}

#[test]
fn effect_steep_matches_lighting_stylize_matte_and_map_slopes() {
    use crate::{Effect, ParamValue};
    use std::sync::Arc;
    use vello_cpu::kurbo::{Rect, Shape};

    let fx = |name: &str, params: &[(&str, ParamValue)]| {
        Effect::new(name, params).unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    let c = ParamValue::Choice;
    let n = ParamValue::Number;
    let col = |r, g, b| ParamValue::Color(crate::Color::rgba(r, g, b, 1.0));
    let dummy = Arc::new(crate::Node::Layer(crate::Layer::new(vec![
        crate::Node::Path(crate::PathDraw {
            path: Rect::new(0.0, 0.0, 8.0, 8.0).to_path(0.1),
            paint: crate::Paint::Solid(crate::Color::WHITE),
            style: crate::DrawStyle::Fill(crate::FillRule::NonZero),
        }),
    ])));

    // light-sweep
    assert!(fx("light-sweep", &[]).steep());
    assert!(
        fx(
            "light-sweep",
            &[("intensity", n(0.0)), ("edge-intensity", n(5.0))]
        )
        .steep()
    );
    assert!(
        !fx(
            "light-sweep",
            &[("intensity", n(0.0)), ("edge-intensity", n(0.5))]
        )
        .steep()
    );
    assert!(
        !fx(
            "light-sweep",
            &[("intensity", n(5.0)), ("edge-intensity", n(0.0))]
        )
        .steep()
    );
    assert!(
        !fx(
            "light-sweep",
            &[
                ("intensity", n(0.0)),
                ("edge-intensity", n(5.0)),
                ("edge-thickness", n(0.0))
            ]
        )
        .steep()
    );
    assert!(
        !fx(
            "light-sweep",
            &[
                ("intensity", n(0.0)),
                ("edge-intensity", n(5.0)),
                ("width", n(0.0))
            ]
        )
        .steep()
    );
    assert!(
        fx(
            "light-sweep",
            &[
                ("intensity", n(2.0)),
                ("edge-intensity", n(0.0)),
                ("reception", c(2))
            ]
        )
        .steep()
    );
    assert!(
        !fx(
            "light-sweep",
            &[
                ("intensity", n(1.0)),
                ("edge-intensity", n(0.0)),
                ("reception", c(2))
            ]
        )
        .steep()
    );
    assert!(
        fx(
            "light-sweep",
            &[
                ("intensity", n(0.0)),
                ("edge-intensity", n(0.5)),
                ("reception", c(2))
            ]
        )
        .steep()
    );
    assert!(
        !fx(
            "light-sweep",
            &[("intensity", n(0.0)), ("edge-intensity", n(5.0))]
        )
        .with_mix(0.0)
        .expect("mix")
        .steep()
    );

    // spotlight
    assert!(fx("spotlight", &[]).steep());
    assert!(fx("spotlight", &[("render", c(2)), ("intensity", n(1.0))]).steep());
    assert!(!fx("spotlight", &[("render", c(1)), ("intensity", n(2.0))]).steep());
    assert!(!fx("spotlight", &[("render", c(3)), ("intensity", n(2.0))]).steep());
    assert!(!fx("spotlight", &[("intensity", n(0.0))]).steep());
    assert!(!fx("spotlight", &[("cone-angle", n(0.0))]).steep());
    assert!(!fx("spotlight", &[("color", col(0.0, 0.0, 0.0))]).steep());

    // vignette
    assert!(!fx("vignette", &[]).steep());
    assert!(fx("vignette", &[("amount", n(-2.0))]).steep());
    assert!(fx("vignette", &[("amount", n(-2.0)), ("falloff", c(1))]).steep());
    assert!(
        !fx(
            "vignette",
            &[("amount", n(-2.0)), ("angle-of-view", n(0.0))]
        )
        .steep()
    );
    assert!(
        fx(
            "vignette",
            &[
                ("amount", n(-2.0)),
                ("angle-of-view", n(0.0)),
                ("falloff", c(1))
            ]
        )
        .steep()
    );

    // emboss
    assert!(fx("emboss", &[]).steep());
    assert!(fx("emboss", &[("contrast", n(5.0))]).steep());
    assert!(!fx("emboss", &[("contrast", n(0.5))]).steep());
    assert!(!fx("emboss", &[("relief", n(0.0))]).steep());
    assert!(!fx("emboss", &[("blend", n(1.0))]).steep());

    // cartoon
    assert!(fx("cartoon", &[]).steep());
    assert!(fx("cartoon", &[("render", c(1))]).steep());
    assert!(fx("cartoon", &[("render", c(2))]).steep());
    assert!(!fx("cartoon", &[("render", c(2)), ("edge-opacity", n(0.0))]).steep());
    assert!(
        !fx(
            "cartoon",
            &[("render", c(2)), ("edge-enhancement", n(-100.0))]
        )
        .steep()
    );

    // blob
    assert!(fx("blob", &[]).steep());
    assert!(!fx("blob", &[]).with_mix(0.0).expect("mix").steep());

    // find-edges
    assert!(fx("find-edges", &[]).steep());
    assert!(!fx("find-edges", &[("blend", n(1.0))]).steep());

    // matte-choker
    assert!(fx("matte-choker", &[]).steep());
    assert!(!fx("matte-choker", &[("iterations", n(0.0))]).steep());
    assert!(
        !fx(
            "matte-choker",
            &[
                ("softness-1", n(0.0)),
                ("choke-1", n(0.0)),
                ("gray-softness-1", n(1.0)),
                ("softness-2", n(0.0)),
                ("choke-2", n(0.0)),
                ("gray-softness-2", n(1.0)),
            ]
        )
        .steep()
    );

    // roughen-edges
    assert!(fx("roughen-edges", &[]).steep());
    assert!(!fx("roughen-edges", &[("border", n(0.0))]).steep());

    // minimax
    assert!(!fx("minimax", &[]).steep());
    assert!(!fx("minimax", &[("radius", n(4.0)), ("channel", c(0))]).steep());
    assert!(fx("minimax", &[("radius", n(4.0)), ("channel", c(1))]).steep());
    assert!(fx("minimax", &[("radius", n(4.0)), ("channel", c(5))]).steep());
    assert!(
        !fx(
            "minimax",
            &[("radius", n(4.0)), ("channel", c(5)), ("operation", c(1))]
        )
        .steep()
    );
    assert!(
        fx(
            "minimax",
            &[("radius", n(4.0)), ("channel", c(5)), ("operation", c(2))]
        )
        .steep()
    );

    // median
    assert!(!fx("median", &[]).steep());
    assert!(fx("median", &[("radius", n(2.0))]).steep());

    // add-noise
    assert!(!fx("add-noise", &[]).steep());
    assert!(!fx("add-noise", &[("amount", n(0.5)), ("clipping", c(0))]).steep());
    assert!(fx("add-noise", &[("amount", n(0.5)), ("clipping", c(1))]).steep());

    // echo (including O(1) behaviour at count = 30_000)
    assert!(!fx("echo", &[("count", n(0.0))]).steep());
    assert!(!fx("echo", &[("intensity", n(0.0))]).steep());
    assert!(fx("echo", &[("count", n(1.0)), ("operator", c(0))]).steep());
    assert!(
        !fx(
            "echo",
            &[
                ("count", n(1.0)),
                ("intensity", n(0.4)),
                ("decay", n(1.0)),
                ("operator", c(0))
            ]
        )
        .steep()
    );
    assert!(
        fx(
            "echo",
            &[
                ("count", n(1.0)),
                ("intensity", n(0.6)),
                ("decay", n(1.0)),
                ("operator", c(0))
            ]
        )
        .steep()
    );
    assert!(!fx("echo", &[("count", n(10.0)), ("operator", c(1))]).steep());
    assert!(
        fx(
            "echo",
            &[("count", n(2.0)), ("decay", n(5.0)), ("operator", c(1))]
        )
        .steep()
    );
    assert!(!fx("echo", &[("count", n(10.0)), ("operator", c(6))]).steep());
    assert!(
        fx(
            "echo",
            &[("count", n(2.0)), ("decay", n(5.0)), ("operator", c(6))]
        )
        .steep()
    );
    assert!(
        fx(
            "echo",
            &[
                ("count", n(30_000.0)),
                ("intensity", n(0.11)),
                ("decay", n(0.9)),
                ("operator", c(0))
            ]
        )
        .steep()
    );
    assert!(
        !fx(
            "echo",
            &[
                ("count", n(30_000.0)),
                ("intensity", n(0.01)),
                ("decay", n(0.5)),
                ("operator", c(0))
            ]
        )
        .steep()
    );

    // displacement-map
    assert!(fx("displacement-map", &[]).steep());
    assert!(
        !fx(
            "displacement-map",
            &[("horizontal", n(0.0)), ("vertical", n(0.0))]
        )
        .steep()
    );
    assert!(
        !fx(
            "displacement-map",
            &[("horizontal-from", c(8)), ("vertical-from", c(10))]
        )
        .steep()
    );
    assert!(
        fx(
            "displacement-map",
            &[
                ("horizontal", n(10.0)),
                ("horizontal-from", c(5)),
                ("vertical-from", c(10))
            ]
        )
        .steep()
    );

    // image-wipe
    assert!(!fx("image-wipe", &[]).steep());
    assert!(!fx("image-wipe", &[("completion", n(1.0))]).steep());
    assert!(fx("image-wipe", &[("completion", n(0.4))]).steep());
    assert!(
        !fx(
            "image-wipe",
            &[
                ("completion", n(0.4)),
                ("softness", n(1.0)),
                ("property", c(4))
            ]
        )
        .steep()
    );
    assert!(
        fx(
            "image-wipe",
            &[
                ("completion", n(0.4)),
                ("softness", n(1.0)),
                ("property", c(6))
            ]
        )
        .steep()
    );

    // vector-blur
    assert!(!fx("vector-blur", &[]).steep());
    assert!(fx("vector-blur", &[("amount", n(10.0))]).steep());

    // compound-blur & lens-blur
    assert!(!fx("compound-blur", &[("blurriness", n(10.0))]).steep());
    assert!(
        fx("compound-blur", &[("blurriness", n(10.0))])
            .with_input(Arc::clone(&dummy))
            .steep()
    );
    assert!(
        !fx("compound-blur", &[("blurriness", n(0.0))])
            .with_input(Arc::clone(&dummy))
            .steep()
    );
    assert!(!fx("lens-blur", &[("radius", n(10.0))]).steep());
    assert!(
        fx("lens-blur", &[("radius", n(10.0))])
            .with_input(Arc::clone(&dummy))
            .steep()
    );
    assert!(
        !fx("lens-blur", &[("radius", n(0.0))])
            .with_input(Arc::clone(&dummy))
            .steep()
    );
}

#[test]
fn steep_lighting_stylize_matte_and_map_effects_stay_within_one_level_at_fast_quality() {
    use crate::echo::EchoSample;
    use crate::{Effect, ParamValue};
    use std::sync::Arc;
    use vello_cpu::kurbo::{Rect, Shape};

    let fx = |name: &str, params: &[(&str, ParamValue)]| {
        Effect::new(name, params).unwrap_or_else(|e| panic!("{name}: {e}"))
    };
    let c = ParamValue::Choice;
    let n = ParamValue::Number;

    let children = || {
        let mut nodes = faint_sweep(crate::Color::rgba(0.992, 0.985, 0.99, 0.63));
        nodes.push(crate::Node::Path(crate::PathDraw {
            path: Rect::new(4.0, 2.0, 60.0, 14.0).to_path(0.1),
            paint: crate::Paint::Solid(crate::Color::rgba(0.25, 0.5, 0.38, 0.85)),
            style: crate::DrawStyle::Fill(crate::FillRule::NonZero),
        }));
        nodes.push(crate::Node::Path(crate::PathDraw {
            path: Rect::new(6.0, 3.0, 58.0, 13.0).to_path(0.1),
            paint: crate::Paint::Solid(crate::Color::rgba(0.12, 0.25, 0.5, 0.72)),
            style: crate::DrawStyle::Stroke(crate::StrokeStyle::new(2.0)),
        }));
        nodes
    };

    let map_input = Arc::new(crate::Node::Layer(crate::Layer {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 16.0)),
        ..crate::Layer::new(children())
    }));
    let echo_node = Arc::new(crate::Node::Layer(crate::Layer {
        bounds: Some(Rect::new(0.0, 0.0, 64.0, 16.0)),
        transform: vello_cpu::kurbo::Affine::translate((3.0, 1.0)),
        ..crate::Layer::new(children())
    }));

    let cases: Vec<(&str, Effect)> = vec![
        (
            "light-sweep add edge=5",
            fx(
                "light-sweep",
                &[("intensity", n(0.0)), ("edge-intensity", n(5.0))],
            ),
        ),
        (
            "light-sweep composite edge=5",
            fx(
                "light-sweep",
                &[
                    ("intensity", n(0.0)),
                    ("edge-intensity", n(5.0)),
                    ("reception", c(1)),
                ],
            ),
        ),
        (
            "light-sweep cutout edge=5",
            fx(
                "light-sweep",
                &[
                    ("intensity", n(0.0)),
                    ("edge-intensity", n(5.0)),
                    ("reception", c(2)),
                ],
            ),
        ),
        (
            "spotlight light-shadow",
            fx("spotlight", &[("intensity", n(2.0)), ("render", c(0))]),
        ),
        (
            "spotlight light-add",
            fx("spotlight", &[("intensity", n(2.0)), ("render", c(2))]),
        ),
        (
            "vignette -5 frame",
            fx(
                "vignette",
                &[
                    ("amount", n(-5.0)),
                    ("falloff", c(1)),
                    ("midpoint", n(0.0)),
                    ("feather", n(0.0)),
                ],
            ),
        ),
        (
            "emboss contrast=5",
            fx("emboss", &[("relief", n(3.0)), ("contrast", n(5.0))]),
        ),
        ("cartoon default", fx("cartoon", &[])),
        (
            "blob self",
            fx("blob", &[("softness", n(20.0)), ("cut-away", n(50.0))]),
        ),
        (
            "blob external map",
            fx("blob", &[("softness", n(20.0)), ("cut-away", n(50.0))])
                .with_input(Arc::clone(&map_input)),
        ),
        ("find-edges default", fx("find-edges", &[])),
        ("matte-choker default", fx("matte-choker", &[])),
        (
            "roughen-edges sharp=10",
            fx(
                "roughen-edges",
                &[("border", n(8.0)), ("sharpness", n(10.0))],
            ),
        ),
        (
            "minimax alpha",
            fx("minimax", &[("radius", n(4.0)), ("channel", c(5))]),
        ),
        (
            "minimax alpha-and-color",
            fx("minimax", &[("radius", n(4.0)), ("channel", c(1))]),
        ),
        ("median 3", fx("median", &[("radius", n(3.0))])),
        (
            "add-noise wrap",
            fx("add-noise", &[("amount", n(0.5)), ("clipping", c(1))]),
        ),
        (
            "echo add with node",
            fx("echo", &[("count", n(3.0)), ("operator", c(0))]).with_echoes([
                EchoSample::Current,
                EchoSample::Node(Arc::clone(&echo_node)),
                EchoSample::Empty,
            ]),
        ),
        (
            "echo maximum decay=5",
            fx(
                "echo",
                &[("count", n(2.0)), ("decay", n(5.0)), ("operator", c(1))],
            )
            .with_echoes([
                EchoSample::Current,
                EchoSample::Node(Arc::clone(&echo_node)),
            ]),
        ),
        (
            "echo blend decay=5",
            fx(
                "echo",
                &[("count", n(2.0)), ("decay", n(5.0)), ("operator", c(6))],
            )
            .with_echoes([
                EchoSample::Current,
                EchoSample::Node(Arc::clone(&echo_node)),
            ]),
        ),
        (
            "displacement-map self",
            fx("displacement-map", &[("horizontal", n(20.0))]),
        ),
        (
            "displacement-map external",
            fx("displacement-map", &[("horizontal", n(20.0))]).with_input(Arc::clone(&map_input)),
        ),
        (
            "image-wipe hard",
            fx(
                "image-wipe",
                &[("completion", n(0.4)), ("softness", n(0.0))],
            ),
        ),
        (
            "image-wipe hue",
            fx(
                "image-wipe",
                &[
                    ("completion", n(0.4)),
                    ("softness", n(0.2)),
                    ("property", c(6)),
                ],
            ),
        ),
        (
            "vector-blur self hue",
            fx("vector-blur", &[("amount", n(20.0)), ("map-level", c(6))]),
        ),
        (
            "vector-blur external hue",
            fx("vector-blur", &[("amount", n(20.0)), ("map-level", c(6))])
                .with_input(Arc::clone(&map_input)),
        ),
        (
            "compound-blur external",
            fx("compound-blur", &[("blurriness", n(12.0))]).with_input(Arc::clone(&map_input)),
        ),
        (
            "lens-blur external",
            fx("lens-blur", &[("radius", n(12.0))]).with_input(Arc::clone(&map_input)),
        ),
    ];

    for (label, effect) in cases {
        let frame = crate::list::Frame {
            background: Some(crate::Color::rgba(0.12, 0.45, 0.85, 1.0)),
            nodes: vec![crate::Node::Layer(crate::Layer {
                bounds: Some(Rect::new(0.0, 0.0, 64.0, 16.0)),
                effects: vec![effect],
                ..crate::Layer::new(children())
            })],
            ..crate::list::Frame::default()
        };
        let (fast, precise) = draw_pair(&frame, 64, 16);
        let (diff, x, y) = max_channel_diff(&fast, &precise);
        assert!(diff <= 1, "{label}: max diff {diff} at ({x}, {y})");
    }

    let adjust_frame = crate::list::Frame {
        background: Some(crate::Color::rgba(0.12, 0.45, 0.85, 1.0)),
        nodes: vec![
            crate::Node::Layer(crate::Layer::new(children())),
            crate::Node::Layer(crate::Layer {
                adjust: true,
                effects: vec![fx(
                    "light-sweep",
                    &[("intensity", n(0.0)), ("edge-intensity", n(5.0))],
                )],
                ..crate::Layer::new(Vec::new())
            }),
        ],
        ..crate::list::Frame::default()
    };
    let (fast, precise) = draw_pair(&adjust_frame, 64, 16);
    let (diff, x, y) = max_channel_diff(&fast, &precise);
    assert!(
        diff <= 1,
        "adjust light-sweep: max diff {diff} at ({x}, {y})"
    );
}
