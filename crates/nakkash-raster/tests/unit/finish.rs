//! Unit tests for `src/finish.rs` and shadow finishes rendered where the
//! layer lands ([D99], [D171]).

use std::f64::consts::SQRT_2;

use vello_cpu::kurbo::{Affine, Rect, Shape};

use super::*;
use crate::blend::BlendMode;
use crate::effect::{Effect, ParamValue};
use crate::list::{Finish, Frame, Layer, Matte, MatteMode, Node, PathDraw, Projection};
use crate::render::{Quality, RenderOptions, render_with};
use crate::style::{Color, DrawStyle, FillRule, Paint};
use crate::{Homography, Image};

fn fill_rect(rect: Rect, color: Color) -> Node {
    Node::Path(PathDraw {
        path: rect.to_path(0.01),
        paint: Paint::Solid(color),
        style: DrawStyle::Fill(FillRule::NonZero),
    })
}

fn default_shadow() -> ShadowFinish {
    ShadowFinish {
        color: Color::BLACK,
        opacity: 1.0,
        direction: 150.0,
        distance: 0.0,
        size: 0.0,
        spread: 0.0,
        noise: 0.0,
        mode: BlendMode::Normal,
        knockout: true,
        range: 1.0,
    }
}

fn render_over_white(width: u32, height: u32, nodes: Vec<Node>) -> Image {
    let frame = Frame {
        background: Some(Color::WHITE),
        nodes,
        ..Frame::default()
    };
    render_with(&frame, width, height, RenderOptions::GOLDEN).expect("renders")
}

fn pixel_at(image: &Image, x: u32, y: u32) -> [u8; 4] {
    image.pixel(x, y).expect("pixel inside image")
}

#[test]
fn shadow_falls_clockwise_from_up_regardless_of_layer_rotation_or_scale() {
    let rect = Rect::new(-10.0, -10.0, 10.0, 10.0);
    let make = |transform: Affine, direction: f32| {
        let mut layer = Layer::new(vec![fill_rect(rect, Color::rgba(0.2, 0.4, 0.9, 1.0))]);
        layer.transform = transform;
        layer.finishes = vec![Finish::Shadow(ShadowFinish {
            direction,
            distance: 12.0,
            color: Color::rgba(1.0, 0.0, 0.0, 1.0),
            ..default_shadow()
        })];
        render_over_white(80, 80, vec![Node::Layer(layer)])
    };

    // Unrotated vs rotated 90° and scaled to 25%: the layer sits around
    // (40, 40); wait: scaled to 0.25 a 20x20 rect is 5x5, so use 40x40 scaled
    // to 0.25 vs unscaled 10x10 so the landed square is 10x10 in both!
    let base_img = {
        let mut layer = Layer::new(vec![fill_rect(
            Rect::new(-5.0, -5.0, 5.0, 5.0),
            Color::rgba(0.2, 0.4, 0.9, 1.0),
        )]);
        layer.transform = Affine::translate((40.0, 40.0));
        layer.finishes = vec![Finish::Shadow(ShadowFinish {
            direction: 90.0,
            distance: 15.0,
            size: 6.0,
            color: Color::rgba(1.0, 0.0, 0.0, 1.0),
            ..default_shadow()
        })];
        render_over_white(80, 80, vec![Node::Layer(layer)])
    };
    let transformed_img = {
        let mut layer = Layer::new(vec![fill_rect(
            Rect::new(-20.0, -20.0, 20.0, 20.0),
            Color::rgba(0.2, 0.4, 0.9, 1.0),
        )]);
        layer.transform = Affine::translate((40.0, 40.0))
            * Affine::rotate(std::f64::consts::FRAC_PI_2)
            * Affine::scale(0.25);
        layer.finishes = vec![Finish::Shadow(ShadowFinish {
            direction: 90.0,
            distance: 15.0,
            size: 6.0,
            color: Color::rgba(1.0, 0.0, 0.0, 1.0),
            ..default_shadow()
        })];
        render_over_white(80, 80, vec![Node::Layer(layer)])
    };
    assert_eq!(base_img.pixels(), transformed_img.pixels());

    // Direction 0° points up (-Y); 90° points right (+X); 390° wraps like 30°.
    let up = make(Affine::translate((40.0, 40.0)), 0.0);
    assert_eq!(pixel_at(&up, 40, 22), [255, 0, 0, 255]);
    assert_eq!(pixel_at(&up, 40, 58), [255, 255, 255, 255]);

    let right = make(Affine::translate((40.0, 40.0)), 90.0);
    assert_eq!(pixel_at(&right, 58, 40), [255, 0, 0, 255]);
    assert_eq!(pixel_at(&right, 22, 40), [255, 255, 255, 255]);

    let wrap_a = make(Affine::translate((40.0, 40.0)), 30.0);
    let wrap_b = make(Affine::translate((40.0, 40.0)), 390.0);
    assert_eq!(wrap_a.pixels(), wrap_b.pixels());
}

#[test]
fn parent_scale_scales_shadow_distance_and_size() {
    let child_rect = Rect::new(10.0, 10.0, 20.0, 20.0);
    let mut inner = Layer::new(vec![fill_rect(child_rect, Color::rgba(0.0, 0.0, 1.0, 1.0))]);
    inner.finishes = vec![Finish::Shadow(ShadowFinish {
        direction: 90.0,
        distance: 5.0,
        size: 10.0,
        spread: 1.0,
        color: Color::rgba(1.0, 0.0, 0.0, 1.0),
        ..default_shadow()
    })];
    let mut parent = Layer::new(vec![Node::Layer(inner)]);
    parent.transform = Affine::scale(2.0);
    let img = render_over_white(100, 100, vec![Node::Layer(parent)]);
    // Parent scale 2x places rect at [20..40, 20..40], shadow offset +10x -> [30..50],
    // spread radius 20px -> reaches right to x=70, clean white by x=73.
    assert_eq!(pixel_at(&img, 65, 30), [255, 0, 0, 255]);
    assert_eq!(pixel_at(&img, 73, 30), [255, 255, 255, 255]);
}

#[test]
fn shadow_size_matches_measured_gaussian_sigma_and_spread_expands_before_blur() {
    // Half-plane step at x=50 with distance=0, size=50, spread=0, opacity=1.
    // Expected blur sigma = 0.42 * 50 = 21 px.
    let mut layer = Layer::new(vec![fill_rect(
        Rect::new(-20.0, -20.0, 50.0, 140.0),
        Color::WHITE,
    )]);
    layer.finishes = vec![Finish::Shadow(ShadowFinish {
        direction: 90.0,
        distance: 0.0,
        size: 50.0,
        spread: 0.0,
        opacity: 1.0,
        color: Color::BLACK,
        mode: BlendMode::Normal,
        knockout: true,
        range: 1.0,
        noise: 0.0,
    })];
    let img = render_over_white(140, 120, vec![Node::Layer(layer)]);
    let sigma = f64::from(50.0 * SIGMA_PER_SHADOW_SIZE);
    // Away from top/bottom bounds at y=60, sample x=60, 71, 85 (10, 21, 35 px out).
    for x in [60_u32, 71, 85] {
        let got = 1.0 - f64::from(pixel_at(&img, x, 60)[0]) / 255.0;
        let dx = f64::from(x) + 0.5 - 50.0;
        // Normal CDF tail: 0.5 * erfc(dx / (sigma * sqrt(2))) -> approximated via erf/erfc series:
        // Compare at 1 sigma (x=71, dx=21.5): ~0.153, well bounded against 0.5 * erfc(z/sqrt(2))
        let z = dx / (sigma * SQRT_2);
        // Abramowitz & Stegun 7.1.26 erfc approximation (max error 1.5e-7)
        let t = 1.0 / (1.0 + 0.3275911 * z);
        let erfc = ((((1.061405429 * t - 1.453152027) * t + 1.421413741) * t - 0.284496736) * t
            + 0.254829592)
            * t
            * (-z * z).exp();
        let expected = 0.5 * erfc;
        assert!(
            (got - expected).abs() < 0.015,
            "at x={x}: got={got:.4}, expected={expected:.4}"
        );
    }

    // Spread=1.0 dilates into a solid disc of radius `size` with no blur.
    let mut spread_full = Layer::new(vec![fill_rect(
        Rect::new(40.0, 40.0, 60.0, 60.0),
        Color::rgba(0.0, 0.0, 1.0, 1.0),
    )]);
    spread_full.finishes = vec![Finish::Shadow(ShadowFinish {
        distance: 0.0,
        size: 10.0,
        spread: 1.0,
        color: Color::rgba(1.0, 0.0, 0.0, 1.0),
        ..default_shadow()
    })];
    let spread_img = render_over_white(100, 100, vec![Node::Layer(spread_full)]);
    // Horizontal extent at y=50 reaches x=69 (9.5 px outside [40,60]), clear at x=72.
    assert_eq!(pixel_at(&spread_img, 69, 50), [255, 0, 0, 255]);
    assert_eq!(pixel_at(&spread_img, 72, 50), [255, 255, 255, 255]);
    // Diagonal corner pixel at (66, 66): distance from [40..60, 40..60] pixel center
    // (59.5, 59.5) to (66.5, 66.5) is (7, 7), hypot=9.9 <= 10; (68, 68) has (9, 9), hypot=12.7 > 10!
    assert_eq!(pixel_at(&spread_img, 66, 66), [255, 0, 0, 255]);
    assert_eq!(pixel_at(&spread_img, 68, 68), [255, 255, 255, 255]);
}

#[test]
fn noise_jiters_shadow_alpha_deterministically_without_leaking_outside() {
    let make = || {
        let mut layer = Layer::new(vec![fill_rect(
            Rect::new(20.0, 20.0, 40.0, 40.0),
            Color::WHITE,
        )]);
        layer.finishes = vec![Finish::Shadow(ShadowFinish {
            direction: 90.0,
            distance: 0.0,
            size: 30.0,
            noise: 0.8,
            opacity: 0.6,
            color: Color::BLACK,
            mode: BlendMode::Normal,
            ..default_shadow()
        })];
        render_over_white(80, 80, vec![Node::Layer(layer)])
    };
    let a = make();
    let b = make();
    assert_eq!(a.pixels(), b.pixels());
    // Outside shadow reach stays strictly white.
    assert_eq!(pixel_at(&a, 79, 79), [255, 255, 255, 255]);
    // Neighboring shadow pixels differ due to jitter.
    let samples: Vec<u8> = (42..52).map(|x| pixel_at(&a, x, 30)[0]).collect();
    let min = *samples.iter().min().unwrap();
    let max = *samples.iter().max().unwrap();
    assert!(max - min > 20, "expected jitter across {samples:?}");
}

#[test]
fn knockout_and_blend_modes_follow_layer_opacity_and_backdrop() {
    // Semi-transparent white layer (opacity=0.5) over white background? Use blue
    // background so we can distinguish red shadow showing through layer when
    // knockout is off vs hidden under layer when knockout is on!
    let make = |knockout: bool| {
        let mut layer = Layer::new(vec![fill_rect(
            Rect::new(20.0, 20.0, 60.0, 60.0),
            Color::WHITE,
        )]);
        layer.opacity = 0.5;
        layer.finishes = vec![Finish::Shadow(ShadowFinish {
            distance: 0.0,
            size: 0.0,
            opacity: 1.0,
            color: Color::rgba(1.0, 0.0, 0.0, 1.0),
            mode: BlendMode::Normal,
            knockout,
            range: 1.0,
            ..default_shadow()
        })];
        let frame = Frame {
            background: Some(Color::rgba(0.0, 0.0, 1.0, 1.0)),
            nodes: vec![Node::Layer(layer)],
            ..Frame::default()
        };
        render_with(&frame, 80, 80, RenderOptions::GOLDEN).expect("renders")
    };
    let on = make(true);
    let off = make(false);
    // Inside [20..60, 20..60]: with knockout ON, pre-opacity alpha=1 knocks out
    // shadow -> white (0.5) over blue (0.5) = ~[128, 128, 128].
    // With knockout OFF, red shadow (opacity 0.5) sits over blue -> [128, 0, 128],
    // then white (0.5) over that -> [191, 128, 191]? Wait: white 0.5 over [128,0,128]:
    // R = 255*0.5 + 128*0.5 = 191, G = 128, B = 191 -> red >> green!
    let p_on = pixel_at(&on, 40, 40);
    let p_off = pixel_at(&off, 40, 40);
    assert!(
        (i16::from(p_on[0]) - i16::from(p_on[1])).abs() <= 2,
        "knockout on hid shadow inside layer: {p_on:?}"
    );
    assert!(
        p_off[0] > p_off[1] + 40,
        "knockout off lets red shadow show under semi-transparent layer: {p_off:?}"
    );

    // Shadow blend=multiply darkens green backdrop while layer blend=screen
    // lightens independently.
    let mut layer = Layer::new(vec![fill_rect(
        Rect::new(20.0, 20.0, 50.0, 50.0),
        Color::rgba(0.5, 0.5, 0.5, 1.0),
    )]);
    layer.blend = BlendMode::Screen;
    layer.finishes = vec![Finish::Shadow(ShadowFinish {
        direction: 90.0,
        distance: 15.0,
        size: 0.0,
        opacity: 0.5,
        color: Color::BLACK,
        mode: BlendMode::Multiply,
        knockout: true,
        range: 1.0,
        ..default_shadow()
    })];
    let frame = Frame {
        background: Some(Color::rgba(0.0, 0.8, 0.0, 1.0)),
        nodes: vec![Node::Layer(layer)],
        ..Frame::default()
    };
    let blended = render_with(&frame, 80, 80, RenderOptions::GOLDEN).expect("renders");
    // Layer area [20..50] uses Screen (never darker than 0.8 green):
    let inside = pixel_at(&blended, 30, 30);
    assert!(
        inside[1] > 210 && inside[0] > 100,
        "layer screen: {inside:?}"
    );
    // Shadow area [50..65] uses Multiply with black at 0.5 -> half of 0.8 green:
    let shadow_px = pixel_at(&blended, 58, 30);
    assert!(
        shadow_px[1] < 120 && shadow_px[0] == 0,
        "shadow multiply: {shadow_px:?}"
    );
}

#[test]
fn track_matte_cuts_layer_before_shadow_and_shadow_extends_beyond_matte() {
    let mut layer = Layer::new(vec![fill_rect(
        Rect::new(0.0, 0.0, 80.0, 80.0),
        Color::rgba(0.0, 0.0, 1.0, 1.0),
    )]);
    layer.matte = Some(Matte {
        source: Box::new(fill_rect(Rect::new(20.0, 20.0, 40.0, 40.0), Color::WHITE)),
        mode: MatteMode::Alpha,
    });
    layer.finishes = vec![Finish::Shadow(ShadowFinish {
        direction: 90.0,
        distance: 12.0,
        size: 0.0,
        opacity: 1.0,
        color: Color::rgba(1.0, 0.0, 0.0, 1.0),
        mode: BlendMode::Normal,
        knockout: true,
        range: 1.0,
        ..default_shadow()
    })];
    let img = render_over_white(80, 80, vec![Node::Layer(layer)]);
    // Matted blue square sits at [20..40, 20..40]; shadow shifts +12x -> [32..52, 20..40],
    // extending outside the matte bounds [40..52]!
    assert_eq!(pixel_at(&img, 30, 30), [0, 0, 255, 255]);
    assert_eq!(pixel_at(&img, 46, 30), [255, 0, 0, 255]);
    assert_eq!(pixel_at(&img, 10, 30), [255, 255, 255, 255]);
}

#[test]
fn off_canvas_layer_casts_seamless_shadow_onto_frame_via_widened_grid() {
    // Layer sits entirely left of the frame ([-20, 0]..[0, 60]), casting a
    // shadow right (+X) by 15px into the frame!
    let mut layer = Layer::new(vec![fill_rect(
        Rect::new(-20.0, 10.0, 0.0, 50.0),
        Color::rgba(0.0, 0.0, 1.0, 1.0),
    )]);
    layer.finishes = vec![Finish::Shadow(ShadowFinish {
        direction: 90.0,
        distance: 15.0,
        size: 0.0,
        opacity: 1.0,
        color: Color::rgba(1.0, 0.0, 0.0, 1.0),
        mode: BlendMode::Normal,
        knockout: true,
        range: 1.0,
        ..default_shadow()
    })];
    let img = render_over_white(60, 60, vec![Node::Layer(layer)]);
    assert_eq!(pixel_at(&img, 8, 30), [255, 0, 0, 255]);
    assert_eq!(pixel_at(&img, 20, 30), [255, 255, 255, 255]);
}

#[test]
fn fast_quality_inside_clipped_parent_and_3d_projection_render_shadows() {
    let mut projected = Layer::new(vec![fill_rect(
        Rect::new(20.0, 20.0, 40.0, 40.0),
        Color::rgba(0.0, 0.0, 1.0, 1.0),
    )]);
    projected.projection = Some(Projection::new(Homography::from(Affine::translate((
        5.0, 0.0,
    )))));
    projected.finishes = vec![Finish::Shadow(ShadowFinish {
        direction: 90.0,
        distance: 10.0,
        size: 0.0,
        opacity: 1.0,
        color: Color::rgba(1.0, 0.0, 0.0, 1.0),
        mode: BlendMode::Normal,
        knockout: true,
        range: 1.0,
        ..default_shadow()
    })];
    let mut outer = Layer::new(vec![Node::Layer(projected)]);
    outer.clip = Some(crate::list::Clip::Rect(Rect::new(0.0, 0.0, 80.0, 80.0)));
    let frame = Frame {
        background: Some(Color::WHITE),
        nodes: vec![Node::Layer(outer)],
        ..Frame::default()
    };
    let precise = render_with(&frame, 80, 80, RenderOptions::GOLDEN).expect("precise");
    let fast = render_with(
        &frame,
        80,
        80,
        RenderOptions {
            quality: Quality::Fast,
            ..RenderOptions::GOLDEN
        },
    )
    .expect("fast");
    // Projected rect at [25..45], shadow at [35..55].
    assert_eq!(pixel_at(&precise, 50, 30), [255, 0, 0, 255]);
    assert_eq!(pixel_at(&fast, 50, 30), [255, 0, 0, 255]);
}

#[test]
fn multiple_shadows_stack_in_list_order_under_layer() {
    let mut layer = Layer::new(vec![fill_rect(
        Rect::new(20.0, 20.0, 30.0, 30.0),
        Color::BLACK,
    )]);
    layer.finishes = vec![
        Finish::Shadow(ShadowFinish {
            direction: 90.0,
            distance: 15.0,
            color: Color::rgba(1.0, 0.0, 0.0, 1.0),
            ..default_shadow()
        }),
        Finish::Shadow(ShadowFinish {
            direction: 90.0,
            distance: 15.0,
            color: Color::rgba(0.0, 1.0, 0.0, 1.0),
            ..default_shadow()
        }),
    ];
    let img = render_over_white(60, 60, vec![Node::Layer(layer)]);
    // Second normal shadow sits over the first, under the black square.
    assert_eq!(pixel_at(&img, 40, 25), [0, 255, 0, 255]);
    assert_eq!(pixel_at(&img, 25, 25), [0, 0, 0, 255]);
}

fn inset(source: InsetSource, mode: BlendMode) -> InsetFinish {
    InsetFinish {
        source,
        color: Color::BLACK,
        opacity: 1.0,
        size: 6.0,
        choke: 0.0,
        noise: 0.0,
        mode,
    }
}

fn white_square_with(finishes: Vec<Finish>) -> Image {
    let mut layer = Layer::new(vec![fill_rect(
        Rect::new(20.0, 20.0, 60.0, 60.0),
        Color::WHITE,
    )]);
    layer.finishes = finishes;
    let frame = Frame {
        background: Some(Color::rgba(0.0, 0.0, 1.0, 1.0)),
        nodes: vec![Node::Layer(layer)],
        ..Frame::default()
    };
    render_with(&frame, 80, 80, RenderOptions::GOLDEN).expect("renders")
}

/// An inset shadow darkens the side the moved outside uncovers, leaves the
/// far side and the middle as they were, and never draws past the layer.
#[test]
fn inset_shadow_shades_the_edge_facing_away_from_its_fall_inside_the_layer() {
    let falls_down = InsetSource::Moved {
        direction: 180.0,
        distance: 6.0,
    };
    let image = white_square_with(vec![Finish::Inset(inset(falls_down, BlendMode::Multiply))]);
    let top = pixel_at(&image, 40, 22);
    let bottom = pixel_at(&image, 40, 57);
    let middle = pixel_at(&image, 40, 40);
    assert!(top[0] < 80, "the top edge is shaded: {top:?}");
    assert!(bottom[0] > 240, "the bottom edge is not: {bottom:?}");
    assert!(middle[0] > 240, "the middle is not: {middle:?}");
    // Outside the layer the backdrop stays blue.
    assert_eq!(pixel_at(&image, 10, 10), [0, 0, 255, 255]);
    assert_eq!(pixel_at(&image, 40, 15), [0, 0, 255, 255]);
}

/// An inner glow from the edge shades every edge alike and fades towards
/// the middle; from the centre it is the other way round. Both keep the
/// layer's alpha.
#[test]
fn inner_glow_from_the_edge_and_from_the_centre_are_opposites() {
    let edge = white_square_with(vec![Finish::Inset(inset(
        InsetSource::Edge,
        BlendMode::Multiply,
    ))]);
    let centre = white_square_with(vec![Finish::Inset(inset(
        InsetSource::Center,
        BlendMode::Multiply,
    ))]);
    for (x, y) in [(20, 40), (59, 40), (40, 20), (40, 59), (24, 40), (30, 33)] {
        let e = i32::from(pixel_at(&edge, x, y)[0]);
        let c = i32::from(pixel_at(&centre, x, y)[0]);
        // Multiplied in black at full opacity, each leaves what the other shades.
        assert!((e + c - 255).abs() <= 2, "at ({x}, {y}): {e} + {c}");
    }
    assert!(
        pixel_at(&edge, 20, 40)[0] < 160,
        "the edge glow shades the rim"
    );
    assert!(pixel_at(&edge, 40, 40)[0] > 240);
    assert!(pixel_at(&centre, 40, 40)[0] < 20);
    assert_eq!(pixel_at(&edge, 10, 10), [0, 0, 255, 255]);
    assert_eq!(pixel_at(&centre, 10, 10), [0, 0, 255, 255]);
}

/// Choke holds the glow at full strength for its share of the size before
/// it fades, so a choked glow reaches as far but is stronger inside.
#[test]
fn choke_holds_the_inset_at_full_strength_before_it_fades() {
    let soft = white_square_with(vec![Finish::Inset(inset(
        InsetSource::Edge,
        BlendMode::Multiply,
    ))]);
    let choked = white_square_with(vec![Finish::Inset(InsetFinish {
        choke: 0.5,
        ..inset(InsetSource::Edge, BlendMode::Multiply)
    })]);
    let at = |image: &Image| pixel_at(image, 23, 40)[0];
    assert!(at(&choked) < at(&soft), "{} vs {}", at(&choked), at(&soft));
}

/// An outline's band lies outside, inside or across the edge, as its
/// position says, over the layer, in its own colour.
#[rstest::rstest]
#[case::outside(OutlinePosition::Outside, (17, 40), (23, 40))]
#[case::inside(OutlinePosition::Inside, (23, 40), (17, 40))]
#[case::center(OutlinePosition::Center, (19, 40), (15, 40))]
fn an_outline_lies_where_its_position_says(
    #[case] position: OutlinePosition,
    #[case] banded: (u32, u32),
    #[case] clear: (u32, u32),
) {
    let image = white_square_with(vec![Finish::Outline(OutlineFinish {
        color: Color::rgba(1.0, 0.0, 0.0, 1.0),
        opacity: 1.0,
        size: 6.0,
        position,
        mode: BlendMode::Normal,
    })]);
    assert_eq!(pixel_at(&image, banded.0, banded.1), [255, 0, 0, 255]);
    let other = pixel_at(&image, clear.0, clear.1);
    assert_ne!(other, [255, 0, 0, 255], "{other:?}");
    // Far from the edge nothing changes.
    assert_eq!(pixel_at(&image, 40, 40), [255, 255, 255, 255]);
    assert_eq!(pixel_at(&image, 2, 2), [0, 0, 255, 255]);
}

/// A layer scaled by its parent keeps its finishes' sizes in the
/// composition's px: the same band where it lands, whatever the layer's own
/// scale.
#[test]
fn an_outline_keeps_its_size_where_a_scaled_layer_lands() {
    let mut layer = Layer::new(vec![fill_rect(
        Rect::new(10.0, 10.0, 30.0, 30.0),
        Color::WHITE,
    )]);
    layer.transform = Affine::scale(2.0);
    layer.finishes = vec![Finish::Outline(OutlineFinish {
        color: Color::rgba(1.0, 0.0, 0.0, 1.0),
        opacity: 1.0,
        size: 4.0,
        position: OutlinePosition::Outside,
        mode: BlendMode::Normal,
    })];
    let frame = Frame {
        background: Some(Color::BLACK),
        nodes: vec![Node::Layer(layer)],
        ..Frame::default()
    };
    let image = render_with(&frame, 80, 80, RenderOptions::GOLDEN).expect("renders");
    assert_eq!(pixel_at(&image, 17, 40), [255, 0, 0, 255]);
    assert_eq!(pixel_at(&image, 14, 40), [0, 0, 0, 255]);
}

/// A shadow is cast from the layer as its outline finishes leave it.
#[test]
fn a_shadow_is_cast_from_the_outlined_layer() {
    let outline = Finish::Outline(OutlineFinish {
        color: Color::WHITE,
        opacity: 1.0,
        size: 6.0,
        position: OutlinePosition::Outside,
        mode: BlendMode::Normal,
    });
    let shadow = Finish::Shadow(ShadowFinish {
        direction: 90.0,
        distance: 10.0,
        ..default_shadow()
    });
    let image = white_square_with(vec![shadow, outline]);
    // The band reaches x = 66, so its shadow reaches x = 76.
    assert_eq!(pixel_at(&image, 72, 40), [0, 0, 0, 255]);
}

/// The reach of each finish over the body covers what it reads.
#[test]
fn body_reach_covers_size_blur_and_distance() {
    let moved = Finish::Inset(InsetFinish {
        size: 10.0,
        ..inset(
            InsetSource::Moved {
                direction: 0.0,
                distance: 7.0,
            },
            BlendMode::Multiply,
        )
    });
    assert!(body_reach(&moved) >= 17.0 + 3.0 * gaussian_radius(4.2).ceil());
    let band = Finish::Outline(OutlineFinish {
        color: Color::WHITE,
        opacity: 1.0,
        size: 5.0,
        position: OutlinePosition::Center,
        mode: BlendMode::Normal,
    });
    assert!(body_reach(&band) >= 5.0);
    assert_eq!(body_reach(&Finish::Shadow(default_shadow())), 0.0);
}

#[test]
fn bevel_emboss_lights_upper_left_shades_lower_right_and_keeps_flat_interior() {
    let mut layer = Layer::new(vec![fill_rect(
        Rect::new(20.0, 20.0, 60.0, 60.0),
        Color::rgba(0.5, 0.5, 0.5, 1.0),
    )]);
    layer.finishes = vec![Finish::BevelEmboss(BevelFinish {
        size: 6.0,
        depth: 1.5,
        soften: 0.5,
        angle: 135.0,
        altitude: 30.0,
        highlight_color: Color::WHITE,
        highlight_opacity: 1.0,
        highlight_mode: BlendMode::Screen,
        shadow_color: Color::BLACK,
        shadow_opacity: 1.0,
        shadow_mode: BlendMode::Multiply,
        style: BevelStyle::InnerBevel,
        up: true,
    })];
    let img = render_over_white(80, 80, vec![Node::Layer(layer)]);
    let top_edge = pixel_at(&img, 40, 22);
    let bottom_edge = pixel_at(&img, 40, 58);
    let center = pixel_at(&img, 40, 40);
    let outside = pixel_at(&img, 10, 10);
    assert!(
        top_edge[0] > center[0] + 15,
        "top bevel should brighten: top={top_edge:?} center={center:?}"
    );
    assert!(
        bottom_edge[0] + 15 < center[0],
        "bottom bevel should darken: bottom={bottom_edge:?} center={center:?}"
    );
    assert_eq!(center, [128, 128, 128, 255]);
    assert_eq!(outside, [255, 255, 255, 255]);
}

#[test]
fn gradient_overlay_spans_landed_bounds_and_preserves_alpha() {
    let mut layer = Layer::new(vec![fill_rect(
        Rect::new(20.0, 20.0, 60.0, 60.0),
        Color::rgba(0.2, 0.2, 0.2, 1.0),
    )]);
    layer.finishes = vec![Finish::GradientOverlay(GradientOverlayFinish {
        stops: vec![
            Stop {
                offset: 0.0,
                color: Color::rgba(1.0, 0.0, 0.0, 1.0),
            },
            Stop {
                offset: 1.0,
                color: Color::rgba(0.0, 0.0, 1.0, 1.0),
            },
        ],
        opacity: 1.0,
        angle: 90.0,
        scale: 1.0,
        offset: [0.0, 0.0],
        mode: BlendMode::Normal,
        style: GradientStyle::Linear,
        reverse: false,
    })];
    let img = render_over_white(80, 80, vec![Node::Layer(layer)]);
    let bottom = pixel_at(&img, 40, 58);
    let top = pixel_at(&img, 40, 22);
    let outside = pixel_at(&img, 10, 10);
    assert!(bottom[0] > 200 && bottom[2] < 50, "bottom={bottom:?}");
    assert!(top[2] > 200 && top[0] < 50, "top={top:?}");
    assert_eq!(outside, [255, 255, 255, 255]);
}

#[test]
fn finished_layer_with_pixel_children_keeps_stable_identities_across_reuse() {
    let blur = Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(2.0))])
        .expect("gaussian-blur");
    let blurred_rect = |rect: Rect, color: Color| {
        let mut child = Layer::new(vec![fill_rect(rect, color)]);
        child.effects = vec![blur.clone()];
        Node::Layer(child)
    };
    let mut finished = Layer::new(vec![
        blurred_rect(
            Rect::new(4.0, 4.0, 24.0, 24.0),
            Color::rgba(1.0, 0.0, 0.0, 1.0),
        ),
        blurred_rect(
            Rect::new(36.0, 4.0, 56.0, 24.0),
            Color::rgba(0.0, 0.0, 1.0, 1.0),
        ),
    ]);
    finished.finishes = vec![Finish::Shadow(ShadowFinish {
        distance: 2.0,
        size: 1.0,
        opacity: 0.5,
        ..default_shadow()
    })];
    let outer = Layer::new(vec![Node::Layer(finished)]);
    let mut matted = Layer::new(vec![fill_rect(
        Rect::new(0.0, 0.0, 60.0, 30.0),
        Color::rgba(0.0, 1.0, 0.0, 1.0),
    )]);
    matted.matte = Some(Matte {
        source: Box::new(Node::Layer(outer.clone())),
        mode: MatteMode::Alpha,
    });
    let frame = Frame {
        background: Some(Color::BLACK),
        nodes: vec![Node::Layer(outer), Node::Layer(matted)],
        ..Frame::default()
    };
    for quality in [Quality::Precise, Quality::Fast] {
        let options = RenderOptions {
            quality,
            ..RenderOptions::GOLDEN
        };
        let first = render_with(&frame, 60, 30, options).expect("renders");
        let left = pixel_at(&first, 14, 14);
        let right = pixel_at(&first, 46, 14);
        assert!(left[1] > 200 && left[0] < 30, "{quality:?} left={left:?}");
        assert!(
            right[1] > 200 && right[2] < 30,
            "{quality:?} right={right:?}"
        );
        for _ in 0..4 {
            let next = render_with(&frame, 60, 30, options).expect("renders");
            assert_eq!(first.pixels(), next.pixels(), "{quality:?} must be stable");
        }
    }
}

/// A glow's `range` divides its blurred coverage and caps it at 1 ([D316]):
/// at 0.5 the faint tail lays twice as strong and the edge is full sooner,
/// while a range of 1 leaves the blur as it is.
///
/// [D316]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D316-a-glow-s-range-lays-its-blur-stronger.md
#[test]
fn a_glows_range_lays_its_blurred_coverage_stronger() {
    let make = |range: f32| {
        let mut layer = Layer::new(vec![fill_rect(
            Rect::new(-20.0, -20.0, 50.0, 140.0),
            Color::WHITE,
        )]);
        layer.finishes = vec![Finish::Shadow(ShadowFinish {
            size: 50.0,
            range,
            ..default_shadow()
        })];
        render_over_white(140, 120, vec![Node::Layer(layer)])
    };
    let cover = |img: &Image, x: u32| 1.0 - f64::from(pixel_at(img, x, 60)[0]) / 255.0;
    let (full, half) = (make(1.0), make(0.5));
    // Out in the tail (10, 21 and 35 px past the edge) the coverage doubles.
    for x in [60_u32, 71, 85] {
        let (one, two) = (cover(&full, x), cover(&half, x));
        assert!(one < 0.45, "the tail at x={x} is below a half: {one:.4}");
        assert!(
            (two - 2.0 * one).abs() < 2.5 / 255.0,
            "at x={x}: range 0.5 lays {two:.4}, twice {one:.4} is {:.4}",
            2.0 * one
        );
    }
    // Where a spread outline's blur covers more than half, it is full.
    let spread = |range: f32| {
        let mut layer = Layer::new(vec![fill_rect(
            Rect::new(-20.0, -20.0, 50.0, 140.0),
            Color::WHITE,
        )]);
        layer.finishes = vec![Finish::Shadow(ShadowFinish {
            size: 50.0,
            spread: 0.4,
            range,
            ..default_shadow()
        })];
        render_over_white(140, 120, vec![Node::Layer(layer)])
    };
    let (full, half) = (spread(1.0), spread(0.5));
    assert!(cover(&full, 55) < 0.95, "{:.4}", cover(&full, 55));
    assert!(cover(&half, 55) > 0.99, "{:.4}", cover(&half, 55));
}
