//! Unit tests for `src/projected.rs`: projected layers drawn through
//! `render_with` and measured against the flat path, against geometry
//! worked out by hand, and against supersampled references.

use super::*;
use crate::BlendMode;
use crate::effect::{EFFECTS, ParamValue};
use crate::image::Image;
use crate::list::{Frame, LayerMask, MaskMode, PathDraw, Projection};
use crate::render::{Quality, RenderOptions, render_with};
use crate::style::{Color, FillRule, Paint, StrokeStyle};
use nakkash_format::Kind;
use rstest::rstest;
use std::sync::Arc;
use vello_cpu::kurbo::{BezPath, Circle};
use vello_cpu::peniko::{Blob, FontData};

const FONT: &[u8] = include_bytes!("../fixtures/FixtureSans-Black.ttf");

/// A filled outline in `color`.
fn fill(path: BezPath, color: Color) -> Node {
    Node::Path(PathDraw {
        path,
        paint: Paint::Solid(color),
        style: DrawStyle::Fill(FillRule::NonZero),
    })
}

/// A card: a white `w` by `h` rect from the origin, a black circle and a
/// red bar on it, so edges run every way.
fn card(w: f64, h: f64) -> Layer {
    Layer {
        bounds: Some(Rect::new(0.0, 0.0, w, h)),
        ..Layer::new(vec![
            fill(Rect::new(0.0, 0.0, w, h).to_path(0.1), Color::WHITE),
            fill(
                Circle::new((w * 0.35, h * 0.5), h * 0.3).to_path(0.1),
                Color::BLACK,
            ),
            fill(
                Rect::new(w * 0.6, h * 0.2, w * 0.7, h * 0.8).to_path(0.1),
                Color::rgba(1.0, 0.0, 0.0, 1.0),
            ),
        ])
    }
}

/// The map of a plane through a camera `zoom` px in front of the canvas
/// centred at `centre`: the plane's point `anchor` sits at the centre,
/// turned `y` degrees about the vertical and `x` about the horizontal,
/// and pushed `z` px away.
fn camera(zoom: f64, centre: Point, anchor: Point, y: f64, x: f64, z: f64) -> Homography {
    let (sy, cy) = y.to_radians().sin_cos();
    let (sx, cx) = x.to_radians().sin_cos();
    // World offsets from the centre, as linear functions of (u, v, 1):
    // turned about Y, then about X.
    let ox = [cy, 0.0, -anchor.x * cy];
    let oy0 = [0.0, 1.0, -anchor.y];
    let oz0 = [sy, 0.0, -anchor.x * sy];
    let oy: [f64; 3] = std::array::from_fn(|i| oy0[i] * cx - oz0[i] * sx);
    let mut oz: [f64; 3] = std::array::from_fn(|i| oy0[i] * sx + oz0[i] * cx);
    oz[2] += z;
    // w is depth over the zoom; x' and y' put the centre back at w's scale.
    let w: [f64; 3] = std::array::from_fn(|i| oz[i] / zoom + if i == 2 { 1.0 } else { 0.0 });
    let row = |c: f64, o: [f64; 3]| std::array::from_fn(|i| c * w[i] + o[i]);
    Homography::new([row(centre.x, ox), row(centre.y, oy), w])
}

/// `layer` projected through `map`.
fn projected(layer: Layer, map: Homography) -> Node {
    Node::Layer(Layer {
        projection: Some(Projection::new(map)),
        ..layer
    })
}

/// `nodes` drawn on a `w` by `h` canvas with golden options.
fn draw(nodes: Vec<Node>, w: u32, h: u32) -> Image {
    let frame = Frame {
        nodes,
        ..Frame::default()
    };
    render_with(&frame, w, h, RenderOptions::GOLDEN).unwrap()
}

/// The largest and the mean difference of two images' channels, each
/// premultiplied by its alpha, so a faint px's colour weighs as little as
/// it shows.
fn difference(a: &Image, b: &Image) -> (u8, f64) {
    let premultiplied = |p: &[u8]| -> [u8; 4] {
        let pre = |c: u8| ((u16::from(c) * u16::from(p[3]) + 127) / 255) as u8;
        [pre(p[0]), pre(p[1]), pre(p[2]), p[3]]
    };
    let (worst, sum) = a
        .pixels()
        .chunks(4)
        .zip(b.pixels().chunks(4))
        .flat_map(|(x, y)| {
            let (x, y) = (premultiplied(x), premultiplied(y));
            (0..4).map(move |c| x[c].abs_diff(y[c]))
        })
        .fold((0u8, 0u64), |(w, s), d| (w.max(d), s + u64::from(d)));
    (worst, sum as f64 / a.pixels().len() as f64)
}

/// The alpha of each px of row `y`, 0 to 1.
fn row_alpha(image: &Image, y: u32) -> Vec<f64> {
    (0..image.width())
        .map(|x| f64::from(image.pixel(x, y).unwrap()[3]) / 255.0)
        .collect()
}

#[rstest]
#[case::identity(Affine::IDENTITY, 1, 0.01)]
#[case::whole_px_move(Affine::translate((7.0, -3.0)), 1, 0.01)]
#[case::turned_and_scaled(
    Affine::translate((90.0, 10.0)) * Affine::rotate(0.5) * Affine::scale(1.3),
    64,
    0.5
)]
fn an_affine_projection_draws_as_the_flat_path(
    #[case] transform: Affine,
    #[case] worst: u8,
    #[case] mean: f64,
) {
    let flat = draw(
        vec![Node::Layer(Layer {
            transform,
            isolate: true,
            ..card(120.0, 80.0)
        })],
        200,
        160,
    );
    let laid = draw(
        vec![projected(card(120.0, 80.0), Homography::from(transform))],
        200,
        160,
    );
    let (w, m) = difference(&flat, &laid);
    assert!(w <= worst && m <= mean, "worst {w}, mean {m:.3}");
}

#[rstest]
#[case::painted_over(Layer {
    effects: vec![Effect::new("fill", &[("color", ParamValue::Color(Color::rgba(0.0, 0.5, 1.0, 1.0)))]).unwrap()],
    ..card(120.0, 80.0)
})]
#[case::clipped(Layer {
    clip: Some(Clip::Path(Circle::new((60.0, 40.0), 30.0).to_path(0.1), FillRule::NonZero)),
    ..card(120.0, 80.0)
})]
#[case::moved_then_tinted(Layer {
    effects: vec![
        Effect::new("transform", &[("position", ParamValue::Point([30.0, 10.0]))]).unwrap(),
        Effect::new("invert", &[]).unwrap(),
    ],
    ..card(120.0, 80.0)
})]
fn effects_and_clips_on_the_buffer_draw_as_the_flat_path(#[case] layer: Layer) {
    let at = Affine::translate((20.0, 30.0));
    let flat = draw(
        vec![Node::Layer(Layer {
            transform: at,
            isolate: true,
            ..layer.clone()
        })],
        200,
        160,
    );
    let laid = draw(vec![projected(layer, Homography::from(at))], 200, 160);
    let (worst, mean) = difference(&flat, &laid);
    assert!(worst <= 1 && mean < 0.01, "worst {worst}, mean {mean:.3}");
}

#[test]
fn a_card_turned_sixty_degrees_is_foreshortened_by_its_depth() {
    let (zoom, centre) = (2666.7, Point::new(480.0, 270.0));
    let map = camera(zoom, centre, Point::new(200.0, 50.0), 60.0, 0.0, 0.0);
    let image = draw(vec![projected(card(400.0, 100.0), map)], 960, 540);
    let alpha = row_alpha(&image, 270);
    // Half the card each side of its anchor: 100 px across and 173.2 in
    // depth, seen at zoom / (zoom ± 173.2).
    let depth = 200.0 * 60f64.to_radians().sin();
    let left = 100.0 * zoom / (zoom - depth);
    let right = 100.0 * zoom / (zoom + depth);
    let covered: f64 = alpha.iter().sum();
    assert!(
        (covered - (left + right)).abs() < 0.5,
        "{covered:.2} px across, expected {:.2}",
        left + right
    );
    // The first px from each side that is half covered.
    let near = alpha.iter().position(|a| *a >= 0.5).unwrap() as f64;
    let far = alpha.iter().rposition(|a| *a >= 0.5).unwrap() as f64 + 1.0;
    assert!((centre.x - near - left).abs() < 1.0, "left edge at {near}");
    assert!((far - centre.x - right).abs() < 1.0, "right edge at {far}");
}

#[test]
fn a_plane_crossing_the_camera_draws_only_what_is_in_front() {
    // Turned 80° about the vertical, 200 px from a camera of zoom 200: the
    // plane's left side, from 203 px left of its anchor, is behind it.
    let card = Layer {
        bounds: Some(Rect::new(0.0, 0.0, 800.0, 800.0)),
        ..Layer::new(vec![fill(
            Rect::new(0.0, 0.0, 800.0, 800.0).to_path(0.1),
            Color::WHITE,
        )])
    };
    let map = camera(
        200.0,
        Point::new(160.0, 90.0),
        Point::new(400.0, 400.0),
        80.0,
        0.0,
        0.0,
    );
    let image = draw(vec![projected(card, map)], 320, 180);
    let alpha = row_alpha(&image, 90);
    // The front part runs out to infinity on the left and ends at its
    // right edge, 23.4 px right of the centre; drawn without the cut, the
    // part behind would land from 71.6 px right of it onwards.
    let edge =
        160.0 + 400.0 * 80f64.to_radians().cos() / (1.0 + 400.0 * 80f64.to_radians().sin() / 200.0);
    assert!((edge - 183.4).abs() < 0.1);
    for (x, a) in alpha.iter().enumerate() {
        let x = x as f64 + 0.5;
        if x < edge - 1.0 {
            assert!(*a > 0.99, "px {x} is {a}");
        }
        if x > edge + 1.0 {
            assert!(*a < 0.01, "px {x} is {a}");
        }
    }
    // Every row of the left side is covered: the plane fills the height.
    assert!((0..180).all(|y| image.pixel(10, y).unwrap()[3] == 255));
}

/// The colour of a checkerboard of `cell`-unit squares at `(u, v)`,
/// white and black, or `None` off its `side`-unit square.
fn checker(u: f64, v: f64, cell: f64, side: f64) -> Option<f64> {
    if !(0.0..side).contains(&u) || !(0.0..side).contains(&v) {
        return None;
    }
    let parity = ((u / cell).floor() + (v / cell).floor()) as i64 % 2;
    Some(if parity == 0 { 1.0 } else { 0.0 })
}

#[test]
fn a_far_plane_seen_nearly_edge_on_does_not_alias() {
    let (cell, side) = (8.0, 2048.0);
    let mut black = BezPath::new();
    let cells = (side / cell) as usize;
    for i in 0..cells {
        for j in 0..cells {
            if (i + j) % 2 == 1 {
                let (u, v) = (i as f64 * cell, j as f64 * cell);
                black.extend(Rect::new(u, v, u + cell, v + cell).path_elements(0.1));
            }
        }
    }
    let floor = Layer {
        bounds: Some(Rect::new(0.0, 0.0, side, side)),
        ..Layer::new(vec![
            fill(Rect::new(0.0, 0.0, side, side).to_path(0.1), Color::WHITE),
            fill(black, Color::BLACK),
        ])
    };
    // Tipped 84° back about the horizontal and pushed away: its far end
    // squeezes many cells into each px.
    let (w, h) = (192u32, 108u32);
    let map = camera(
        300.0,
        Point::new(96.0, 54.0),
        Point::new(side / 2.0, side / 2.0),
        0.0,
        84.0,
        1500.0,
    );
    let image = draw(vec![projected(floor, map)], w, h);
    // The grey each px should have: the board's coverage averaged over
    // 16 by 16 points of it, black where it is clear.
    let back = map.inverse().unwrap();
    let n = 16;
    let (mut ours, mut point, mut count) = (0.0, 0.0, 0);
    for y in 0..h {
        for x in 0..w {
            let at = |sx: f64, sy: f64| {
                let [u, v, q] = back.map(Point::new(f64::from(x) + sx, f64::from(y) + sy));
                match q > 0.0 {
                    true => checker(u / q, v / q, cell, side),
                    false => None,
                }
            };
            let mut sum = 0.0;
            let mut seen = 0;
            for i in 0..n {
                for j in 0..n {
                    let s = (f64::from(i) + 0.5) / f64::from(n);
                    let t = (f64::from(j) + 0.5) / f64::from(n);
                    if let Some(c) = at(s, t) {
                        sum += c;
                        seen += 1;
                    }
                }
            }
            if seen < n * n {
                // Edges and sky: what the reference cannot weigh alike.
                continue;
            }
            let reference = sum / f64::from(n * n);
            let drawn = image.pixel(x, y).unwrap();
            let grey = f64::from(drawn[0]) / 255.0;
            ours += (grey - reference).abs();
            point += (at(0.5, 0.5).unwrap() - reference).abs();
            count += 1;
        }
    }
    let (ours, point) = (ours / f64::from(count), point / f64::from(count));
    assert!(count > 5_000, "{count} px compared");
    // Point sampling, as a renderer without the chain draws it, is off by
    // about half the way from black to white where cells crowd (0.49 when
    // measured); ours stays close (0.032, and 0.059 with one probe a px).
    assert!(
        ours < 0.045,
        "mean error {ours:.4}, point sampling {point:.4}"
    );
    assert!(
        ours * 8.0 < point,
        "mean error {ours:.4}, point sampling {point:.4}"
    );
}

/// The card with a feathered circular mask and a blur.
fn masked_blurred() -> Layer {
    let mut mask = Circle::new((60.0, 40.0), 34.0).to_path(0.1);
    mask.close_path();
    Layer {
        masks: vec![LayerMask {
            path: mask,
            mode: MaskMode::Add,
            inverted: false,
            opacity: 1.0,
            feather: [4.0, 4.0],
            expand: 0.0,
            layer: None,
        }],
        effects: vec![
            Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(10.0))]).unwrap(),
        ],
        ..card(120.0, 80.0)
    }
}

#[test]
fn a_mask_and_a_blur_run_in_the_layers_own_units() {
    // Scaled up twice by the projection: the blur and the feather grow
    // with it, as the flat path's do under a transform.
    let scale = Affine::translate((20.0, 10.0)) * Affine::scale(2.0);
    let flat = draw(
        vec![Node::Layer(Layer {
            transform: scale,
            ..masked_blurred()
        })],
        280,
        180,
    );
    let laid = draw(
        vec![projected(masked_blurred(), Homography::from(scale))],
        280,
        180,
    );
    let (worst, mean) = difference(&flat, &laid);
    assert!(worst <= 2 && mean < 0.01, "worst {worst}, mean {mean:.3}");
}

#[test]
fn a_masked_blurred_plane_in_perspective_matches_a_supersampled_reference() {
    let map = camera(
        400.0,
        Point::new(100.0, 60.0),
        Point::new(60.0, 40.0),
        50.0,
        0.0,
        0.0,
    );
    let laid = draw(vec![projected(masked_blurred(), map)], 200, 120);
    // The layer drawn flat at 4× its size, then laid by hand: each px the
    // mean of 4 by 4 points mapped back onto it.
    let k = 4.0;
    let flat = draw(
        vec![Node::Layer(Layer {
            transform: Affine::translate((80.0, 80.0)) * Affine::scale(k),
            ..masked_blurred()
        })],
        640,
        480,
    );
    // Its alpha alone, which is what is compared.
    let mut alphas = Pixels::transparent(640, 480);
    for (px, rgba) in alphas.data_mut().iter_mut().zip(flat.pixels().chunks(4)) {
        px[3] = f32::from(rgba[3]) / 255.0;
    }
    let flat = alphas;
    let back = map.inverse().unwrap();
    let (mut sum, mut count) = (0.0, 0);
    for y in 0..120u32 {
        for x in 0..200u32 {
            let mut alpha = 0.0;
            for i in 0..4 {
                for j in 0..4 {
                    let p = Point::new(
                        f64::from(x) + (f64::from(i) + 0.5) / 4.0,
                        f64::from(y) + (f64::from(j) + 0.5) / 4.0,
                    );
                    let [u, v, q] = back.map(p);
                    let at = Point::new(80.0 + u / q * k, 80.0 + v / q * k);
                    alpha += f64::from(flat.sample(at.x, at.y)[3]) / 16.0;
                }
            }
            let drawn = f64::from(laid.pixel(x, y).unwrap()[3]) / 255.0;
            sum += (drawn - alpha).abs();
            count += 1;
        }
    }
    let mean = sum / f64::from(count);
    assert!(mean < 0.002, "mean alpha error {mean:.4}");
}

#[test]
fn motion_blur_samples_average_as_the_flat_moves_do() {
    let moves = [
        Affine::translate((-12.0, 0.0)),
        Affine::translate((12.0, 4.0)),
    ];
    let at = Affine::translate((40.0, 40.0));
    let flat = draw(
        vec![Node::Layer(Layer {
            transform: at,
            motion: moves.to_vec(),
            ..card(120.0, 80.0)
        })],
        200,
        160,
    );
    let laid = draw(
        vec![Node::Layer(Layer {
            projection: Some(Projection {
                roll: None,
                matrix: Homography::from(at),
                samples: moves.iter().map(|m| Homography::from(*m * at)).collect(),
                lighting: None,
                solid: None,
            }),
            ..card(120.0, 80.0)
        })],
        200,
        160,
    );
    let (worst, mean) = difference(&flat, &laid);
    assert!(worst <= 2 && mean < 0.05, "worst {worst}, mean {mean:.3}");
    // Where one sample alone covers, half shows.
    let alone = laid.pixel(32, 60).unwrap()[3];
    assert!(alone.abs_diff(128) <= 1, "{alone}");
}

/// A white `w` by `h` layer cut to the box from the origin `cut` wide,
/// as a composition's layer is cut to its canvas, moved by `moves` for
/// motion blur.
fn moving_white(w: f64, h: f64, cut: Option<f64>, at: f64, moves: &[f64]) -> Layer {
    Layer {
        transform: Affine::translate((at, 0.0)),
        clip: cut.map(|cut| crate::list::Clip::Rect(Rect::new(0.0, 0.0, cut, h))),
        bounds: Some(Rect::new(0.0, 0.0, cut.unwrap_or(w), h)),
        motion: moves.iter().map(|&x| Affine::translate((x, 0.0))).collect(),
        ..Layer::new(vec![fill(
            Rect::new(0.0, 0.0, w, h).to_path(0.1),
            Color::WHITE,
        )])
    }
}

#[test]
fn a_clipped_layer_moved_for_motion_blur_trails_past_its_clip() {
    // Cut to 100 px at x 40, moved 20 px either way: each edge of the cut
    // trails 20 px past where it stands at the frame, and what lies past
    // the cut never shows.
    let layer = moving_white(200.0, 20.0, Some(100.0), 40.0, &[-20.0, 20.0]);
    let image = draw(vec![Node::Layer(layer)], 240, 20);
    let alpha = |x: u32| image.pixel(x, 10).unwrap()[3];
    assert!(alpha(30).abs_diff(128) <= 1, "left trail {}", alpha(30));
    assert_eq!(alpha(80), 255);
    assert!(alpha(150).abs_diff(128) <= 1, "right trail {}", alpha(150));
    assert_eq!(alpha(165), 0, "past the cut");
}

#[test]
fn a_layer_moved_for_motion_blur_brings_in_what_lies_past_the_canvas() {
    // 200 px wide on a 100 px canvas, moved 20 px either way: the move to
    // the left brings in what lies past the canvas's right edge.
    for cut in [None, Some(200.0)] {
        let layer = moving_white(200.0, 20.0, cut, 0.0, &[-20.0, 20.0]);
        let image = draw(vec![Node::Layer(layer)], 100, 20);
        let edge = image.pixel(95, 10).unwrap()[3];
        assert_eq!(edge, 255, "cut {cut:?}");
    }
}

#[test]
fn a_projected_layer_with_affine_moves_is_a_conflict() {
    let layer = Layer {
        motion: vec![Affine::IDENTITY],
        projection: Some(Projection::new(Homography::IDENTITY)),
        ..card(10.0, 10.0)
    };
    let frame = Frame {
        nodes: vec![Node::Layer(layer)],
        ..Frame::default()
    };
    let e = render_with(&frame, 16, 16, RenderOptions::GOLDEN).unwrap_err();
    assert_eq!(e.kind, Kind::Conflict);
    assert_eq!(
        e.expected.as_deref(),
        Some("motion blur of a projected layer as `Projection::samples`")
    );
}

#[test]
fn opacity_blend_and_matte_apply_after_the_projection() {
    let map = camera(
        300.0,
        Point::new(50.0, 50.0),
        Point::new(60.0, 40.0),
        30.0,
        0.0,
        0.0,
    );
    let half = Layer {
        opacity: 0.5,
        ..card(120.0, 80.0)
    };
    let full = draw(vec![projected(card(120.0, 80.0), map)], 100, 100);
    let faded = draw(vec![projected(half, map)], 100, 100);
    for (a, b) in full.pixels().chunks(4).zip(faded.pixels().chunks(4)) {
        assert!((f64::from(a[3]) / 2.0 - f64::from(b[3])).abs() <= 1.0);
    }
    // A matte in the parent's coordinates: the left half of the canvas.
    let matte = crate::list::Matte {
        source: Box::new(fill(
            Rect::new(0.0, 0.0, 50.0, 100.0).to_path(0.1),
            Color::WHITE,
        )),
        mode: crate::list::MatteMode::Alpha,
    };
    let matted = Layer {
        matte: Some(matte),
        ..card(120.0, 80.0)
    };
    let image = draw(vec![projected(matted, map)], 100, 100);
    assert_eq!(image.pixel(70, 50).unwrap()[3], 0);
    assert_eq!(image.pixel(30, 50), full.pixel(30, 50));
}

#[test]
fn a_projected_filter_applies_where_its_plane_is_seen() {
    let map = camera(
        300.0,
        Point::new(50.0, 50.0),
        Point::new(20.0, 50.0),
        0.0,
        0.0,
        0.0,
    );
    // A white canvas, inverted by a filter whose plane covers its left
    // 40 px around the centre.
    let filter = Layer {
        adjust: true,
        bounds: Some(Rect::new(0.0, 0.0, 40.0, 100.0)),
        effects: vec![Effect::new("invert", &[]).unwrap()],
        projection: Some(Projection::new(map)),
        ..Layer::new(vec![fill(
            Rect::new(0.0, 0.0, 40.0, 100.0).to_path(0.1),
            Color::WHITE,
        )])
    };
    let image = draw(
        vec![
            fill(Rect::new(0.0, 0.0, 100.0, 100.0).to_path(0.1), Color::WHITE),
            Node::Layer(filter),
        ],
        100,
        100,
    );
    assert_eq!(image.pixel(40, 50).unwrap(), [0, 0, 0, 255]);
    assert_eq!(image.pixel(80, 50).unwrap(), [255, 255, 255, 255]);
}

#[test]
fn a_plane_out_of_view_draws_nothing() {
    // Turned away from the camera, behind it.
    let map = camera(
        300.0,
        Point::new(50.0, 50.0),
        Point::new(60.0, 40.0),
        0.0,
        0.0,
        -400.0,
    );
    let image = draw(vec![projected(card(120.0, 80.0), map)], 100, 100);
    assert!(image.pixels().iter().all(|b| *b == 0));
    // Edge-on: the map is singular.
    let map = camera(
        300.0,
        Point::new(50.0, 50.0),
        Point::new(60.0, 40.0),
        90.0,
        0.0,
        0.0,
    );
    let image = draw(vec![projected(card(120.0, 80.0), map)], 100, 100);
    assert!(image.pixels().chunks(4).all(|p| p[3] < 255));
}

#[test]
fn a_glyph_runs_extent_holds_what_it_draws() {
    let font = FontData::new(Blob::new(Arc::new(FONT)), 0);
    let glyphs = GlyphDraw {
        font,
        size: 48.0,
        glyphs: (0..6)
            .map(|i| crate::list::Glyph {
                id: 9 + i,
                x: 10.0 + i as f32 * 30.0,
                y: 70.0,
            })
            .collect(),
        glyph_transform: Some(Affine::skew(-0.2, 0.0)),
        coords: Vec::new(),
        paint: Paint::Solid(Color::BLACK),
        style: DrawStyle::Fill(FillRule::NonZero),
    };
    let Extent::Box(b) = glyphs_extent(&glyphs) else {
        panic!("a readable font has a box");
    };
    let image = draw(vec![Node::Glyphs(glyphs)], 240, 120);
    let mut drawn = 0;
    for y in 0..120 {
        for x in 0..240 {
            if image.pixel(x, y).unwrap()[3] > 0 {
                drawn += 1;
                let centre = Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
                assert!(
                    b.inflate(1.0, 1.0).contains(centre),
                    "{centre:?} outside {b:?}"
                );
            }
        }
    }
    assert!(drawn > 500);
}

#[test]
fn extents_grow_by_effects_and_shrink_to_the_clip() {
    let near = |e: Extent, r: Rect| match e {
        Extent::Box(b) => [b.x0 - r.x0, b.y0 - r.y0, b.x1 - r.x1, b.y1 - r.y1]
            .iter()
            .all(|d| d.abs() < 1e-4),
        _ => false,
    };
    let mut layer = card(100.0, 50.0);
    assert_eq!(
        extent(&layer),
        Extent::Box(Rect::new(0.0, 0.0, 100.0, 50.0))
    );
    // A blurriness of 10 is a Gaussian of 3 px, reaching four of them.
    layer.effects =
        vec![Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(10.0))]).unwrap()];
    assert!(near(extent(&layer), Rect::new(-12.0, -12.0, 112.0, 62.0)));
    assert!((read_reach(&layer).unwrap() - 12.0).abs() < 1e-4);
    // The blur spreads past the clip as far as it reaches (D116): the clip
    // grows by its 12 px, and what the blur draws stays inside both.
    layer.clip = Some(Clip::Rect(Rect::new(0.0, 0.0, 50.0, 200.0)));
    assert!(near(extent(&layer), Rect::new(-12.0, -12.0, 62.0, 62.0)));
    // A blur that repeats its edges spreads nothing past them: the clip cuts it.
    layer.effects = vec![
        Effect::new(
            "gaussian-blur",
            &[
                ("blurriness", ParamValue::Number(10.0)),
                ("edges", ParamValue::Choice(1)),
            ],
        )
        .unwrap(),
    ];
    assert!(near(extent(&layer), Rect::new(0.0, 0.0, 50.0, 62.0)));
    // Tiles grow the box and the clip with it, by how far they reach.
    layer.effects = vec![
        Effect::new(
            "repeat-tile",
            &[
                ("right", ParamValue::Number(30.0)),
                ("up", ParamValue::Number(5.0)),
            ],
        )
        .unwrap(),
    ];
    assert!(near(extent(&layer), Rect::new(0.0, -5.0, 80.0, 50.0)));
    assert_eq!(read_reach(&layer), None);
    layer.effects = vec![Effect::new("particles", &[]).unwrap()];
    layer.clip = None;
    assert_eq!(extent(&layer), Extent::Everywhere);
    assert_eq!(read_reach(&layer), None);
    assert_eq!(nodes_extent(&[]), Extent::Nothing);
}

/// A pin with no box of its own nor the layer's lays the box the layer
/// draws before it, as the drawing pins it, so it draws within what that
/// box is laid on, not anywhere; cut by the layer's clip as the drawing's
/// box is.
#[test]
fn a_pin_without_a_box_lays_the_box_the_layer_draws() {
    let square = Node::Path(PathDraw {
        path: Rect::new(10.0, 20.0, 30.0, 40.0).to_path(0.1),
        paint: Paint::Solid(Color::WHITE),
        style: DrawStyle::Fill(FillRule::NonZero),
    });
    let tilt = Effect::new(
        "swivel-tilt",
        &[
            ("swivel", ParamValue::Number(-2.0)),
            ("tilt", ParamValue::Number(-5.0)),
        ],
    )
    .unwrap();
    let mut layer = Layer {
        effects: vec![tilt],
        ..Layer::new(vec![square])
    };
    assert_eq!(layer.bounds, None);
    let Extent::Box(laid) = extent(&layer) else {
        panic!("a box, not {:?}", extent(&layer));
    };
    assert!(
        Rect::new(8.0, 18.0, 32.0, 42.0).contains_rect(laid),
        "{laid:?}"
    );
    // Cut by the clip, the box pinned is the clipped one.
    layer.clip = Some(Clip::Rect(Rect::new(10.0, 20.0, 20.0, 30.0)));
    let Extent::Box(cut) = extent(&layer) else {
        panic!("a box, not {:?}", extent(&layer));
    };
    assert!(
        Rect::new(8.0, 18.0, 22.0, 32.0).contains_rect(cut),
        "{cut:?}"
    );
}

#[test]
fn a_plane_that_draws_everywhere_ends_short_of_its_horizon() {
    // A floor tipped 80° back, 300 px below the camera's eye: its horizon
    // is in view, so the part the canvas sees has no end.
    let map = camera(300.0, Point::new(96.0, 54.0), Point::ZERO, 0.0, 80.0, 300.0);
    let plan = Plan::new(Extent::Everywhere, Some(0.0), &[map], 192, 108).unwrap();
    assert!(f64::from(plan.width) <= MAX_SIDE && f64::from(plan.height) <= MAX_SIDE);
    // It recedes towards +y, and is cut where 64 by 64 of its units fall
    // within a px of the canvas.
    let far = plan.region.y1;
    assert!(far.is_finite() && far < 1e6, "{:?}", plan.region);
    let [a, b, c, d] = map.jacobian(Point::new(0.0, far)).unwrap();
    let area = (a * d - b * c).abs();
    assert!((area / FAR_AREA - 1.0).abs() < 1e-6, "{area}");
}

#[test]
fn the_buffer_is_capped_in_scale_and_side() {
    let extent = Extent::Box(Rect::new(0.0, 0.0, 100.0, 100.0));
    // Magnified eight times, all of it needed: drawn at four, as it would
    // take more than two frames otherwise.
    let near = Homography::from(Affine::scale(8.0));
    let plan = Plan::new(extent, None, &[near], 200, 200).unwrap();
    assert_eq!(plan.local.as_coeffs()[0], MAX_SCALE);
    // Far wider than the cap: its scale falls to fit.
    let wide = Extent::Box(Rect::new(0.0, 0.0, 40_000.0, 10.0));
    let plan = Plan::new(wide, None, &[Homography::IDENTITY], 100, 100).unwrap();
    assert!(f64::from(plan.width) <= MAX_SIDE, "{}", plan.width);
}

#[test]
fn what_the_frame_sees_of_a_near_plane_is_drawn_as_large_as_it_lands() {
    let extent = Extent::Box(Rect::new(0.0, 0.0, 1000.0, 1000.0));
    let near = Homography::from(Affine::scale(20.0));
    let plan = Plan::new(extent, Some(0.0), &[near], 400, 300).unwrap();
    assert_eq!(plan.local.as_coeffs()[0], 20.0);
    // Little more than the frame, not the 20,000 px the layer is across.
    assert!(plan.width <= 420 && plan.height <= 320);
    // One that leans away takes no more than two frames for its near end.
    let map = camera(
        300.0,
        Point::new(200.0, 150.0),
        Point::ZERO,
        0.0,
        80.0,
        300.0,
    );
    let wide = Extent::Box(Rect::new(-500.0, -500.0, 500.0, 500.0));
    let plan = Plan::new(wide, Some(0.0), &[map], 400, 300).unwrap();
    let scale = plan.local.as_coeffs()[0];
    let px = plan.region.area() * scale * scale;
    assert!(
        scale <= MAX_SCALE || px <= 2.01 * 400.0 * 300.0,
        "{scale} {px}"
    );
}

#[rstest]
// The x scale of a blurred word keyed to 0 under motion blur, at three
// moments of its shutter (case `crash-vello-scale-zero-1829`): a canvas
// px is up to 93,000 of the layer's units across.
#[case::flattened_to_a_27th_thousandth(3.725_290_298_461_914e-5)]
#[case::flattened_to_a_48th_thousandth(2.101_689_209_177_415_3e-5)]
#[case::flattened_to_a_93rd_thousandth(1.077_372_350_810_623_7e-5)]
fn a_buffer_drawn_larger_than_it_lands_stays_within_its_side(#[case] across: f64) {
    // Drawn at least a px per unit, as a blurred layer is, through a map
    // that all but flattens it across: the canvas's grid would start the
    // buffer tens of thousands of px to the left, past the rasteriser's
    // 16-bit sides, where it panicked.
    let map = Homography::new([
        [across, 0.0, 239.999],
        [0.0, 0.345, 141.024],
        [0.0, 0.0, 1.0],
    ]);
    let extent = Extent::Box(Rect::new(-8.0, -38.0, 32.5, 0.6));
    let plan = Plan::at_least(extent, Some(2.0), &[map], 480, 270, 1.0).unwrap();
    assert!(f64::from(plan.width) <= MAX_SIDE, "{}", plan.width);
    assert!(f64::from(plan.height) <= MAX_SIDE, "{}", plan.height);
    // It still holds the whole layer, from a whole buffer px.
    assert!(
        plan.region.x0 <= -8.0 && plan.region.x1 >= 32.5,
        "{:?}",
        plan.region
    );
    assert_eq!(plan.region.x0, plan.region.x0.floor());
}

/// `card` with one `effect` of `params`, its transform scaled by `own`.
fn card_with(name: &str, params: &[(&str, ParamValue)], own: f64) -> Layer {
    Layer {
        transform: Affine::scale(own),
        effects: vec![Effect::new(name, params).unwrap()],
        ..card(400.0, 200.0)
    }
}

#[rstest]
// A kernel of a px or two, shrunk: drawn at the layer's own size.
#[case::sharpen_shrunk("sharpen", 50.0, 1.0, 0.5, Some(1.0))]
// The layer's own scale is the size it is drawn at.
#[case::sharpen_scaled_up_in_a_shrunk_parent("sharpen", 50.0, 2.0, 0.25, Some(2.0))]
// Not shrunk: drawn where it lands, as before.
#[case::sharpen_not_shrunk("sharpen", 50.0, 1.0, 1.0, None)]
// A blur that still reads many px where it lands.
#[case::wide_blur_shrunk("gaussian-blur", 60.0, 1.0, 0.5, None)]
// A blur of a few px where it lands.
#[case::narrow_blur_shrunk("gaussian-blur", 4.0, 1.0, 0.5, Some(1.0))]
// An effect that changes each pixel alone is exact at any size.
#[case::colour_shrunk("invert", 0.0, 1.0, 0.25, None)]
fn a_shrunk_layer_is_drawn_whole_when_its_effects_read_a_few_px(
    #[case] name: &str,
    #[case] amount: f32,
    #[case] own: f64,
    #[case] shrink: f64,
    #[case] whole: Option<f64>,
) {
    let first = EFFECTS
        .iter()
        .find(|s| s.name == name)
        .unwrap()
        .params
        .first()
        .map(|p| p.name);
    let params: Vec<(&str, ParamValue)> = first
        .filter(|_| amount > 0.0)
        .map(|p| (p, ParamValue::Number(amount)))
        .into_iter()
        .collect();
    let layer = card_with(name, &params, own);
    assert_eq!(whole_scale(&layer, Affine::scale(shrink)), whole);
}

#[test]
fn a_layer_with_moves_for_motion_blur_is_never_drawn_whole() {
    let layer = Layer {
        motion: vec![Affine::IDENTITY, Affine::translate((4.0, 0.0))],
        ..card_with("sharpen", &[], 1.0)
    };
    assert_eq!(whole_scale(&layer, Affine::scale(0.5)), None);
}

// Corner pins ([D89]): a layer whose `corner-pin` lays its box onto four
// corners is drawn as the plane a projected layer is.

/// A `corner-pin` taking `from`'s corners to `to`, top left first and
/// clockwise.
fn pin(from: Rect, to: [Point; 4]) -> Effect {
    let rest = [
        Point::new(from.x0, from.y0),
        Point::new(from.x1, from.y0),
        Point::new(from.x1, from.y1),
        Point::new(from.x0, from.y1),
    ];
    let names = ["top-left", "top-right", "bottom-right", "bottom-left"];
    let params: Vec<(&str, ParamValue)> = (0..4)
        .map(|k| {
            let d = to[k] - rest[k];
            (names[k], ParamValue::Point([d.x as f32, d.y as f32]))
        })
        .collect();
    Effect::new("corner-pin", &params).unwrap()
}

/// A tilted quad inside a 200 by 160 canvas.
fn quad() -> [Point; 4] {
    [
        Point::new(30.0, 20.0),
        Point::new(170.0, 40.0),
        Point::new(150.0, 140.0),
        Point::new(40.0, 120.0),
    ]
}

/// The map a pin of `from` onto [`quad`] lays through, the corners rounded
/// to the effect's `f32` as the pin rounds them.
fn quad_map(from: Rect) -> Homography {
    let effect = pin(from, quad());
    effect.pin_map(from).unwrap()
}

/// Squares on whole px of a `w` by `h` box, so drawing them at any whole
/// multiple of their size and averaging back gives the same px.
fn blocks(w: f64, h: f64) -> Layer {
    let mut children = vec![fill(Rect::new(0.0, 0.0, w, h).to_path(0.1), Color::WHITE)];
    for (i, colour) in [Color::BLACK, Color::rgba(1.0, 0.0, 0.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        let x = 10.0 + 40.0 * i as f64;
        children.push(fill(
            Rect::new(x, 10.0, x + 30.0, h - 10.0).to_path(0.1),
            colour,
        ));
    }
    Layer {
        bounds: Some(Rect::new(0.0, 0.0, w, h)),
        ..Layer::new(children)
    }
}

/// The mean difference of `image`'s alpha from that of `layer` laid
/// through `map` by hand: each px the mean of 8 by 8 points mapped back
/// onto the layer drawn flat at 4 times its size.
fn alpha_error(image: &Image, layer: &Layer, map: Homography, w: f64, h: f64) -> f64 {
    let k = 4.0;
    let flat = draw(
        vec![Node::Layer(Layer {
            transform: Affine::scale(k),
            ..layer.clone()
        })],
        (w * k) as u32,
        (h * k) as u32,
    );
    let back = map.inverse().unwrap();
    let (mut sum, mut count) = (0.0, 0);
    for y in 0..image.height() {
        for x in 0..image.width() {
            let mut alpha = 0.0;
            for i in 0..8 {
                for j in 0..8 {
                    let p = Point::new(
                        f64::from(x) + (f64::from(i) + 0.5) / 8.0,
                        f64::from(y) + (f64::from(j) + 0.5) / 8.0,
                    );
                    let Some(u) = back.project(p) else { continue };
                    let (fx, fy) = (u.x * k, u.y * k);
                    if fx >= 0.0 && fy >= 0.0 && fx < w * k && fy < h * k {
                        let px = flat.pixel(fx as u32, fy as u32).unwrap();
                        alpha += f64::from(px[3]) / 255.0 / 64.0;
                    }
                }
            }
            let drawn = f64::from(image.pixel(x, y).unwrap()[3]) / 255.0;
            sum += (drawn - alpha).abs();
            count += 1;
        }
    }
    sum / f64::from(count)
}

#[test]
fn a_pinned_layer_lands_on_its_quad() {
    let from = Rect::new(0.0, 0.0, 120.0, 80.0);
    let pinned = draw(
        vec![Node::Layer(Layer {
            effects: vec![pin(from, quad())],
            ..card(120.0, 80.0)
        })],
        200,
        160,
    );
    let error = alpha_error(&pinned, &card(120.0, 80.0), quad_map(from), 120.0, 80.0);
    assert!(error < 0.002, "mean alpha error {error:.4}");
    // Its corners land where they were asked to.
    assert!(pinned.pixel(32, 22).unwrap()[3] > 0);
    assert_eq!(pinned.pixel(25, 15).unwrap()[3], 0);
}

#[test]
fn a_pin_that_moves_nothing_draws_as_the_flat_layer() {
    let flat = draw(vec![Node::Layer(blocks(120.0, 80.0))], 200, 160);
    let pinned = draw(
        vec![Node::Layer(Layer {
            effects: vec![Effect::new("corner-pin", &[]).unwrap()],
            ..blocks(120.0, 80.0)
        })],
        200,
        160,
    );
    let (worst, mean) = difference(&flat, &pinned);
    assert!(worst <= 1 && mean < 0.01, "worst {worst}, mean {mean:.4}");
}

#[test]
fn a_pin_lays_through_the_layers_own_transform_too() {
    let from = Rect::new(0.0, 0.0, 120.0, 80.0);
    let at = Affine::translate((-20.0, 10.0)) * Affine::rotate(0.1);
    let to = quad().map(|p| at.inverse() * p);
    let moved = draw(
        vec![Node::Layer(Layer {
            transform: at,
            effects: vec![pin(from, to)],
            ..card(120.0, 80.0)
        })],
        200,
        160,
    );
    let still = draw(
        vec![Node::Layer(Layer {
            effects: vec![pin(from, quad())],
            ..card(120.0, 80.0)
        })],
        200,
        160,
    );
    let (worst, mean) = difference(&moved, &still);
    assert!(worst <= 2 && mean < 0.02, "worst {worst}, mean {mean:.4}");
}

#[test]
fn effects_before_a_pin_run_on_its_plane_and_after_it_on_what_it_laid() {
    let from = Rect::new(0.0, 0.0, 120.0, 80.0);
    let blur = || Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(6.0))]).unwrap();
    let invert = || Effect::new("invert", &[]).unwrap();
    // Before: the blur spreads in the layer's own px, as the same blur on
    // a layer inside the pinned one.
    let before = draw(
        vec![Node::Layer(Layer {
            effects: vec![blur(), pin(from, quad())],
            ..card(120.0, 80.0)
        })],
        200,
        160,
    );
    // The outer layer has no box of its own, so its extent holds the
    // blur's spill; the pin is given the box it rests on.
    let inside = draw(
        vec![Node::Layer(Layer {
            effects: vec![pin(from, quad()).with_rest(from)],
            ..Layer::new(vec![Node::Layer(Layer {
                effects: vec![blur()],
                ..card(120.0, 80.0)
            })])
        })],
        200,
        160,
    );
    let (worst, mean) = difference(&before, &inside);
    assert!(worst <= 1 && mean < 0.01, "worst {worst}, mean {mean:.4}");
    // After: the inversion runs on the pinned quad, as on a layer around it.
    let after = draw(
        vec![Node::Layer(Layer {
            effects: vec![pin(from, quad()), invert()],
            ..card(120.0, 80.0)
        })],
        200,
        160,
    );
    let around = draw(
        vec![Node::Layer(Layer {
            effects: vec![invert()],
            ..Layer::new(vec![Node::Layer(Layer {
                effects: vec![pin(from, quad())],
                ..card(120.0, 80.0)
            })])
        })],
        200,
        160,
    );
    let (worst, mean) = difference(&after, &around);
    assert!(worst <= 1 && mean < 0.01, "worst {worst}, mean {mean:.4}");
}

#[test]
fn a_pin_onto_no_quad_draws_nothing() {
    let from = Rect::new(0.0, 0.0, 120.0, 80.0);
    let mut crossed = quad();
    crossed.swap(2, 3);
    let image = draw(
        vec![Node::Layer(Layer {
            effects: vec![pin(from, crossed)],
            ..card(120.0, 80.0)
        })],
        200,
        160,
    );
    assert!(image.pixels().chunks(4).all(|p| p[3] == 0));
}

#[test]
fn a_box_mostly_off_the_canvas_is_pinned_whole() {
    // A box far larger than the canvas, at its own size mostly off it,
    // pinned into view: all of it shows, as a plane draws what it sees.
    let from = Rect::new(0.0, 0.0, 1200.0, 800.0);
    let pinned = draw(
        vec![Node::Layer(Layer {
            effects: vec![pin(from, quad())],
            ..card(1200.0, 800.0)
        })],
        200,
        160,
    );
    let error = alpha_error(&pinned, &card(1200.0, 800.0), quad_map(from), 1200.0, 800.0);
    assert!(error < 0.002, "mean alpha error {error:.4}");
    // The red bar, 60 to 70 % across the box, is in view.
    let bar = quad_map(from).project(Point::new(780.0, 400.0)).unwrap();
    let px = pinned.pixel(bar.x as u32, bar.y as u32).unwrap();
    assert!(px[0] > 200 && px[1] < 60, "{px:?}");
}

#[test]
fn a_pin_on_a_filter_lays_what_is_below_through_its_map() {
    let from = Rect::new(0.0, 0.0, 200.0, 160.0);
    let below = || Layer {
        isolate: true,
        bounds: Some(from),
        ..Layer::new(vec![
            fill(from.to_path(0.1), Color::WHITE),
            fill(Circle::new((70.0, 80.0), 40.0).to_path(0.1), Color::BLACK),
        ])
    };
    let filter = Layer {
        adjust: true,
        effects: vec![pin(from, quad())],
        ..Layer::new(Vec::new())
    };
    let warped = draw(vec![Node::Layer(below()), Node::Layer(filter)], 200, 160);
    let pinned = draw(
        vec![Node::Layer(Layer {
            effects: vec![pin(from, quad())],
            ..below()
        })],
        200,
        160,
    );
    // What is below is laid from its own grid, the layer from a plane drawn
    // finer, so only their edges differ.
    let (_, mean) = difference(&warped, &pinned);
    assert!(mean < 1.0, "mean {mean:.4}");
    let map = quad_map(from);
    for p in [Point::new(70.0, 80.0), Point::new(150.0, 80.0)] {
        let at = map.project(p).unwrap();
        let (x, y) = (at.x as u32, at.y as u32);
        assert_eq!(warped.pixel(x, y), pinned.pixel(x, y), "at {p:?}");
    }
    assert_eq!(warped.pixel(5, 5).unwrap()[3], 0);
}

#[test]
fn a_pins_moments_blur_as_its_moments_drawn_alone_and_averaged() {
    let from = Rect::new(0.0, 0.0, 120.0, 80.0);
    let shifted = |dx: f64| quad().map(|p| p + vello_cpu::kurbo::Vec2::new(dx, 0.0));
    let moments = [shifted(-8.0), shifted(8.0)];
    let moves = [
        Affine::translate((0.0, -4.0)),
        Affine::translate((0.0, 4.0)),
    ];
    let effect = pin(from, quad())
        .with_moments(moments.iter().map(|q| pin(from, *q)))
        .unwrap();
    let blurred = draw(
        vec![Node::Layer(Layer {
            effects: vec![effect],
            motion: moves.to_vec(),
            ..card(120.0, 80.0)
        })],
        200,
        160,
    );
    let alone = moves
        .iter()
        .zip(&moments)
        .map(|(m, q)| {
            Node::Layer(Layer {
                transform: *m,
                opacity: 0.5,
                blend: crate::blend::BlendMode::Add,
                effects: vec![pin(from, *q)],
                ..card(120.0, 80.0)
            })
        })
        .collect();
    let averaged = draw(
        vec![Node::Layer(Layer {
            isolate: true,
            ..Layer::new(alone)
        })],
        200,
        160,
    );
    let (worst, mean) = difference(&blurred, &averaged);
    assert!(worst <= 3 && mean < 0.05, "worst {worst}, mean {mean:.4}");
    // Where one moment alone covers, half shows.
    let left = shifted(-8.0)[3] + vello_cpu::kurbo::Vec2::new(1.5, -4.0 - 3.0);
    let alpha = blurred.pixel(left.x as u32, left.y as u32).unwrap()[3];
    assert!(alpha.abs_diff(128) <= 8, "{alpha}");
}

#[test]
fn a_pin_with_moments_other_than_its_layers_moves_is_a_conflict() {
    let from = Rect::new(0.0, 0.0, 120.0, 80.0);
    let effect = pin(from, quad()).with_moments([pin(from, quad())]).unwrap();
    let frame = Frame {
        nodes: vec![Node::Layer(Layer {
            effects: vec![effect],
            motion: vec![Affine::IDENTITY, Affine::IDENTITY],
            ..card(120.0, 80.0)
        })],
        ..Frame::default()
    };
    let e = render_with(&frame, 32, 32, RenderOptions::GOLDEN).unwrap_err();
    assert_eq!(e.kind, Kind::Conflict);
}

#[test]
fn a_moment_of_another_effect_is_refused() {
    let e = Effect::new("corner-pin", &[])
        .unwrap()
        .with_moments([Effect::new("invert", &[]).unwrap()])
        .unwrap_err();
    assert_eq!(e.kind, Kind::Conflict);
}

#[test]
fn a_pinned_layers_extent_is_its_quads_box() {
    let from = Rect::new(0.0, 0.0, 120.0, 80.0);
    let layer = Layer {
        effects: vec![pin(from, quad())],
        ..card(120.0, 80.0)
    };
    let Extent::Box(b) = extent(&layer) else {
        panic!("a box")
    };
    let want = Rect::new(30.0, 20.0, 170.0, 140.0);
    for (got, want) in [
        (b.x0, want.x0),
        (b.y0, want.y0),
        (b.x1, want.x1),
        (b.y1, want.y1),
    ] {
        assert!((got - want).abs() < 1e-3, "{b:?}");
    }
}

/// A UI card: a white `w` by `h` panel with lines of black glyphs `size`
/// px tall, as an app's screen holds text.
fn ui(w: f64, h: f64, size: f32) -> Layer {
    let font = FontData::new(Blob::new(Arc::new(FONT)), 0);
    let mut children = vec![fill(Rect::new(0.0, 0.0, w, h).to_path(0.1), Color::WHITE)];
    let advance = size * 0.62;
    let lines = ((h as f32 - size) / (size * 1.5)) as usize;
    for line in 0..lines {
        let count = ((w as f32 - 2.0 * size) / advance) as u16;
        children.push(Node::Glyphs(GlyphDraw {
            font: font.clone(),
            size,
            glyphs: (0..count)
                .map(|i| crate::list::Glyph {
                    id: 9 + u32::from((i * 7 + line as u16 * 3) % 40),
                    x: size + f32::from(i) * advance,
                    y: size * 1.4 + line as f32 * size * 1.5,
                })
                .collect(),
            glyph_transform: None,
            coords: Vec::new(),
            paint: Paint::Solid(Color::BLACK),
            style: DrawStyle::Fill(FillRule::NonZero),
        }));
    }
    Layer {
        bounds: Some(Rect::new(0.0, 0.0, w, h)),
        ..Layer::new(children)
    }
}

/// The luma of each px of `image` inside `inside` (canvas px), 0 to 1, as
/// it shows over black.
fn lumas(image: &Image, inside: &dyn Fn(Point) -> bool) -> Vec<Option<f64>> {
    let (w, h) = (image.width(), image.height());
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| {
            let centre = Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
            inside(centre).then(|| {
                let p = image.pixel(x, y).unwrap();
                let a = f64::from(p[3]) / 255.0;
                (0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2]))
                    / 255.0
                    * a
            })
        })
        .collect()
}

/// The mean absolute difference of `a` from `reference` where both are
/// measured, and the ratio of their gradient energies there (1 when as
/// sharp as the reference, below when blurred, above when aliased).
fn against(a: &[Option<f64>], reference: &[Option<f64>], width: usize) -> (f64, f64) {
    let (mut error, mut count) = (0.0, 0);
    let (mut ga, mut gr) = (0.0, 0.0);
    for i in 0..a.len() {
        let (Some(x), Some(r)) = (a[i], reference[i]) else {
            continue;
        };
        error += (x - r).abs();
        count += 1;
        for j in [i + 1, i + width] {
            if let (Some(Some(xn)), Some(Some(rn))) = (a.get(j), reference.get(j)) {
                ga += (xn - x).powi(2);
                gr += (rn - r).powi(2);
            }
        }
    }
    (error / f64::from(count), (ga / gr).sqrt())
}

/// `image`'s straight 8-bit px as premultiplied floats.
fn premultiplied(image: &Image) -> Pixels {
    let data = image
        .pixels()
        .chunks(4)
        .map(|p| {
            let a = f32::from(p[3]) / 255.0;
            [
                f32::from(p[0]) / 255.0 * a,
                f32::from(p[1]) / 255.0 * a,
                f32::from(p[2]) / 255.0 * a,
                a,
            ]
        })
        .collect();
    Pixels::from_data(image.width() as u16, image.height() as u16, data)
}

/// Pinned text against a supersampled reference, for a UI `w` by `h`
/// with glyphs `size` px tall pinned onto `to` on a `cw` by `ch` canvas:
/// the pin, and the same pin made by moving pixels (the layer drawn at its
/// own size, each px of the canvas read bilinearly through the map, as
/// the distortions read). Each as `(mean error, gradient ratio)`.
fn pinned_text(
    (w, h, size): (f64, f64, f32),
    to: [Point; 4],
    (cw, ch): (u32, u32),
) -> ((f64, f64), (f64, f64)) {
    let from = Rect::new(0.0, 0.0, w, h);
    let map = pin(from, to).pin_map(from).unwrap();
    let back = map.inverse().unwrap();
    let pinned = draw(
        vec![Node::Layer(Layer {
            effects: vec![pin(from, to)],
            ..ui(w, h, size)
        })],
        cw,
        ch,
    );
    // The reference: the UI drawn flat at 4 times its size, each px of the
    // canvas the mean of 8 by 8 points mapped back onto it.
    let k = 4.0;
    let fine = draw(
        vec![Node::Layer(Layer {
            transform: Affine::scale(k),
            ..ui(w, h, size)
        })],
        (w * k) as u32,
        (h * k) as u32,
    );
    let fine = premultiplied(&fine);
    let flat = draw(vec![Node::Layer(ui(w, h, size))], w as u32, h as u32);
    let flat = premultiplied(&flat);
    let mut reference = vec![0u8; (cw * ch * 4) as usize];
    let mut moved = vec![0u8; (cw * ch * 4) as usize];
    for y in 0..ch {
        for x in 0..cw {
            let mut sum = [0.0f32; 4];
            for i in 0..8 {
                for j in 0..8 {
                    let p = Point::new(
                        f64::from(x) + (f64::from(i) + 0.5) / 8.0,
                        f64::from(y) + (f64::from(j) + 0.5) / 8.0,
                    );
                    let Some(u) = back.project(p) else { continue };
                    let s = fine.sample(u.x * k, u.y * k);
                    for c in 0..4 {
                        sum[c] += s[c] / 64.0;
                    }
                }
            }
            let at = (((y * cw) + x) * 4) as usize;
            let straight = |px: [f32; 4]| -> [u8; 4] {
                let a = px[3];
                let un = |c: f32| match a > 0.0 {
                    true => ((c / a).clamp(0.0, 1.0) * 255.0).round() as u8,
                    false => 0,
                };
                [
                    un(px[0]),
                    un(px[1]),
                    un(px[2]),
                    (a.clamp(0.0, 1.0) * 255.0).round() as u8,
                ]
            };
            reference[at..at + 4].copy_from_slice(&straight(sum));
            let centre = Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
            if let Some(u) = back.project(centre) {
                moved[at..at + 4].copy_from_slice(&straight(flat.sample(u.x, u.y)));
            }
        }
    }
    let reference = Image::new(cw, ch, reference).unwrap();
    let moved = Image::new(cw, ch, moved).unwrap();
    // Measured inside the quad, a px in from its edges.
    let inside = |p: Point| {
        back.project(p)
            .is_some_and(|u| u.x > 1.0 && u.y > 1.0 && u.x < w - 1.0 && u.y < h - 1.0)
    };
    let (r, a, b) = (
        lumas(&reference, &inside),
        lumas(&pinned, &inside),
        lumas(&moved, &inside),
    );
    (against(&a, &r, cw as usize), against(&b, &r, cw as usize))
}

#[test]
fn pinned_text_shrunk_into_perspective_stays_sharp_without_aliasing() {
    // A phone UI 360 by 720 with 14 px text, pinned onto a screen about a
    // quarter its size, leaning away.
    let to = [
        Point::new(70.0, 40.0),
        Point::new(150.0, 52.0),
        Point::new(160.0, 230.0),
        Point::new(62.0, 240.0),
    ];
    let (pin, moved) = pinned_text((360.0, 720.0, 14.0), to, (220, 280));
    eprintln!(
        "shrunk: pin error {:.4} sharpness {:.3}; moved pixels error {:.4} sharpness {:.3}",
        pin.0, pin.1, moved.0, moved.1
    );
    assert!(pin.0 < 0.6 * moved.0, "pin {pin:?}, moved {moved:?}");
    assert!((0.85..1.15).contains(&pin.1), "pin {pin:?}");
}

#[test]
fn pinned_text_enlarged_into_perspective_stays_sharp() {
    // A small UI with 7 px text pinned onto a quad about three times its
    // size.
    let to = [
        Point::new(20.0, 30.0),
        Point::new(330.0, 10.0),
        Point::new(340.0, 300.0),
        Point::new(10.0, 260.0),
    ];
    let (pin, moved) = pinned_text((110.0, 100.0, 7.0), to, (360, 320));
    eprintln!(
        "enlarged: pin error {:.4} sharpness {:.3}; moved pixels error {:.4} sharpness {:.3}",
        pin.0, pin.1, moved.0, moved.1
    );
    assert!(pin.0 < 0.6 * moved.0, "pin {pin:?}, moved {moved:?}");
    assert!(pin.1 > moved.1, "pin {pin:?}, moved {moved:?}");
    assert!((0.85..1.15).contains(&pin.1), "pin {pin:?}");
}

// Uncollapsed compositions ([D122]): drawn as pixels on
// its own grid and resamples them where it lands.

/// A 4 by 4 composition, white on its left half and black on its right,
/// as a layer drawn as pixels or not, under `transform`.
fn halves(rasterized: bool, transform: Affine) -> Layer {
    let side = 4.0;
    Layer {
        transform,
        isolate: true,
        rasterized,
        clip: Some(Clip::Rect(Rect::new(0.0, 0.0, side, side))),
        bounds: Some(Rect::new(0.0, 0.0, side, side)),
        ..Layer::new(vec![
            fill(Rect::new(0.0, 0.0, 2.0, side).to_path(0.1), Color::WHITE),
            fill(Rect::new(2.0, 0.0, side, side).to_path(0.1), Color::BLACK),
        ])
    }
}

/// The red of each px of row `y` of `layer` drawn on a 16 by 16 canvas.
fn row(layer: Layer, y: u32) -> Vec<u8> {
    let image = draw(vec![Node::Layer(layer)], 16, 16);
    (0..16).map(|x| image.pixel(x, y).unwrap()[0]).collect()
}

#[rstest]
// Magnified: drawn on its own px.
#[case::magnified(true, Affine::scale(2.0), Affine::IDENTITY, Some(1.0))]
// Magnified by what holds it.
#[case::held_magnified(true, Affine::IDENTITY, Affine::scale(3.0), Some(1.0))]
// Magnified along one axis only is still magnified.
#[case::one_axis(true, Affine::scale_non_uniform(1.5, 0.5), Affine::IDENTITY, Some(1.0))]
// At its size: drawing where it lands is the same grid.
#[case::own_size(true, Affine::translate((3.0, 1.0)), Affine::IDENTITY, None)]
// Shrunk: drawn where it lands, within the tolerance (D76).
#[case::shrunk(true, Affine::scale(0.5), Affine::IDENTITY, None)]
// A layer drawn as outlines is always drawn where it lands.
#[case::outlines(false, Affine::scale(2.0), Affine::IDENTITY, None)]
fn a_layer_drawn_as_pixels_is_drawn_on_its_own_px_where_it_lands_magnified(
    #[case] rasterized: bool,
    #[case] own: Affine,
    #[case] parent: Affine,
    #[case] expected: Option<f64>,
) {
    assert_eq!(own_px(&halves(rasterized, own), parent), expected);
}

#[test]
fn a_layer_drawn_as_pixels_with_moves_for_motion_blur_is_drawn_where_it_lands() {
    let layer = Layer {
        motion: vec![Affine::IDENTITY, Affine::translate((4.0, 0.0))],
        ..halves(true, Affine::scale(2.0))
    };
    assert_eq!(own_px(&layer, Affine::IDENTITY), None);
}

#[test]
fn a_magnified_layer_drawn_as_pixels_shows_its_px_resampled_bilinearly() {
    // Four times: each px of the composition spans four of the canvas,
    // and the edge between its white px 1 and black px 2 lies at x = 8.
    let sharp = row(halves(false, Affine::scale(4.0)), 8);
    assert_eq!(&sharp[..8], &[255; 8]);
    assert_eq!(&sharp[8..], &[0; 8]);
    let soft = row(halves(true, Affine::scale(4.0)), 8);
    // Canvas px x has its centre at x + 0.5, which is (x + 0.5) / 4 in the
    // composition; bilinear sampling mixes px 1 (centre 1.5, white) and
    // px 2 (centre 2.5, black) between canvas centres 6 and 10.
    for x in 0..16 {
        let u = (f64::from(x) + 0.5) / 4.0;
        let white = (2.5 - u).clamp(0.0, 1.0);
        let expected = (white * 255.0).round();
        let got = f64::from(soft[x as usize]);
        assert!(
            (got - expected).abs() <= 2.0,
            "px {x}: {got} where bilinear sampling gives {expected} ({soft:?})"
        );
    }
}

#[test]
fn a_layer_drawn_as_pixels_at_its_size_or_smaller_draws_as_one_drawn_as_outlines() {
    for transform in [
        Affine::translate((5.0, 3.0)),
        Affine::translate((2.0, 2.0)) * Affine::scale(0.75),
    ] {
        for y in [2, 4, 6] {
            assert_eq!(
                row(halves(true, transform), y),
                row(halves(false, transform), y)
            );
        }
    }
}

/// `inner` held by an isolated layer clipped to the 16 by 16 canvas, as an
/// uncollapsed composition at its size holds its layers.
fn held(inner: Layer, transform: Affine) -> Layer {
    let side = 16.0;
    Layer {
        transform,
        isolate: true,
        rasterized: true,
        clip: Some(Clip::Rect(Rect::new(0.0, 0.0, side, side))),
        bounds: Some(Rect::new(0.0, 0.0, side, side)),
        ..Layer::new(vec![Node::Layer(inner)])
    }
}

#[rstest]
// Magnified by its own transform.
#[case::own(Affine::scale(4.0), Affine::IDENTITY, true)]
// Magnified by what holds it.
#[case::by_holder(Affine::IDENTITY, Affine::scale(4.0), true)]
// At its size or smaller it is drawn where it lands.
#[case::own_size(Affine::translate((2.0, 1.0)), Affine::IDENTITY, false)]
#[case::shrunk(Affine::scale(0.5), Affine::IDENTITY, false)]
fn a_layer_holds_one_drawn_on_its_own_px_where_that_one_lands_magnified(
    #[case] own: Affine,
    #[case] transform: Affine,
    #[case] expected: bool,
) {
    let outer = held(halves(true, own), Affine::IDENTITY);
    assert_eq!(holds_own_px(&outer.children, transform), expected);
    // Under a layer between them too.
    let deeper = held(outer, Affine::IDENTITY);
    assert_eq!(holds_own_px(&deeper.children, transform), expected);
}

#[test]
fn a_magnified_layer_drawn_as_pixels_is_resampled_inside_a_layer_at_its_size() {
    // Moving layers into a composition shown at its size changes nothing
    // (the fuzz relation `precomp`): the magnified composition inside it
    // is resampled as it is at the root, not drawn sharp in the layer the
    // context holds open.
    let alone = row(halves(true, Affine::scale(4.0)), 8);
    let inside = row(held(halves(true, Affine::scale(4.0)), Affine::IDENTITY), 8);
    assert_eq!(inside, alone);
    let twice = row(
        held(
            held(halves(true, Affine::scale(4.0)), Affine::IDENTITY),
            Affine::IDENTITY,
        ),
        8,
    );
    assert_eq!(twice, alone);
}

/// `nodes` drawn on a `w` by `h` canvas at `quality`.
fn draw_with(nodes: Vec<Node>, w: u32, h: u32, quality: Quality) -> Image {
    let frame = Frame {
        nodes,
        ..Frame::default()
    };
    render_with(
        &frame,
        w,
        h,
        RenderOptions {
            quality,
            ..RenderOptions::GOLDEN
        },
    )
    .unwrap()
}

#[test]
fn a_magnified_layer_drawn_as_pixels_matches_precise_at_fast_quality() {
    // Uniform 4x magnification matches `precise` and shows the bilinear ramp
    // rather than sharp 0/255 edges at row 8.
    let fast = draw_with(
        vec![Node::Layer(halves(true, Affine::scale(4.0)))],
        16,
        16,
        Quality::Fast,
    );
    let precise = draw_with(
        vec![Node::Layer(halves(true, Affine::scale(4.0)))],
        16,
        16,
        Quality::Precise,
    );
    assert!(difference(&fast, &precise).0 <= 1);
    let soft: Vec<u8> = (0..16).map(|x| fast.pixel(x, 8).unwrap()[0]).collect();
    for x in 0..16 {
        let u = (f64::from(x) + 0.5) / 4.0;
        let expected = ((2.5 - u).clamp(0.0, 1.0) * 255.0).round();
        let got = f64::from(soft[x as usize]);
        assert!(
            (got - expected).abs() <= 2.0,
            "px {x}: {got} where bilinear sampling gives {expected} ({soft:?})"
        );
    }

    // Non-uniform negative X / positive Y magnification matching fuzz repro 7582bae35fa7.
    let non_uniform = Affine::translate((8.0, 2.0)) * Affine::scale_non_uniform(-0.22, 2.0);
    let fast_nu = draw_with(
        vec![Node::Layer(halves(true, non_uniform))],
        16,
        16,
        Quality::Fast,
    );
    let precise_nu = draw_with(
        vec![Node::Layer(halves(true, non_uniform))],
        16,
        16,
        Quality::Precise,
    );
    assert!(difference(&fast_nu, &precise_nu).0 <= 1);

    let solid = Layer {
        transform: Affine::translate((8.0, 0.0)) * Affine::scale_non_uniform(-0.22, 2.0),
        isolate: true,
        rasterized: true,
        clip: Some(Clip::Rect(Rect::new(0.0, 0.0, 4.0, 8.0))),
        bounds: Some(Rect::new(0.0, 0.0, 4.0, 8.0)),
        ..Layer::new(vec![fill(
            Rect::new(0.0, 0.0, 4.0, 8.0).to_path(0.1),
            Color::WHITE,
        )])
    };
    let fast_solid = render_with(
        &Frame {
            background: Some(Color::BLACK),
            nodes: vec![Node::Layer(solid.clone())],
            ..Frame::default()
        },
        16,
        16,
        RenderOptions {
            quality: Quality::Fast,
            ..RenderOptions::GOLDEN
        },
    )
    .unwrap();
    let precise_solid = render_with(
        &Frame {
            background: Some(Color::BLACK),
            nodes: vec![Node::Layer(solid)],
            ..Frame::default()
        },
        16,
        16,
        RenderOptions {
            quality: Quality::Precise,
            ..RenderOptions::GOLDEN
        },
    )
    .unwrap();
    assert!(difference(&fast_solid, &precise_solid).0 <= 1);
}

#[test]
fn a_magnified_layer_inside_a_layer_at_its_size_matches_precise_at_fast_quality() {
    let alone = draw_with(
        vec![Node::Layer(halves(true, Affine::scale(4.0)))],
        16,
        16,
        Quality::Fast,
    );
    for wrapped in [
        held(halves(true, Affine::scale(4.0)), Affine::IDENTITY),
        held(
            held(halves(true, Affine::scale(4.0)), Affine::IDENTITY),
            Affine::IDENTITY,
        ),
    ] {
        let fast = draw_with(vec![Node::Layer(wrapped.clone())], 16, 16, Quality::Fast);
        let precise = draw_with(vec![Node::Layer(wrapped)], 16, 16, Quality::Precise);
        assert!(difference(&fast, &precise).0 <= 1);
        // `held` stays on the float canvas via `holds_own` while `alone` goes
        // through `to_pixmap`, so straight RGB at edge alpha can differ by 1.
        assert!(difference(&fast, &alone).0 <= 1);
    }

    // A non-normal sibling above a wrapper promoted by `holds_own` still blends on the canvas.
    let blended = vec![
        Node::Layer(held(halves(true, Affine::scale(4.0)), Affine::IDENTITY)),
        Node::Layer(Layer {
            blend: BlendMode::named("multiply").unwrap(),
            ..Layer::new(vec![fill(
                Rect::new(0.0, 0.0, 16.0, 16.0).to_path(0.1),
                Color::rgba(0.5, 0.25, 0.75, 1.0),
            )])
        }),
    ];
    let fast_b = draw_with(blended.clone(), 16, 16, Quality::Fast);
    let precise_b = draw_with(blended, 16, 16, Quality::Precise);
    assert!(difference(&fast_b, &precise_b).0 <= 1);
}

#[test]
fn a_magnified_layer_inside_a_clipped_magnified_layer_matches_precise_at_fast_quality() {
    // Covers `Painter::on_plane_in`'s `holds_own` branch at `Quality::Fast`:
    // outer rasterises at its own 8x8 grid (`local` scale 1), while its child
    // magnifies 2x inside that buffer.
    let outer = Layer {
        transform: Affine::scale(2.0),
        isolate: true,
        rasterized: true,
        clip: Some(Clip::Rect(Rect::new(0.0, 0.0, 8.0, 8.0))),
        bounds: Some(Rect::new(0.0, 0.0, 8.0, 8.0)),
        ..Layer::new(vec![Node::Layer(halves(true, Affine::scale(2.0)))])
    };
    let fast = draw_with(vec![Node::Layer(outer.clone())], 16, 16, Quality::Fast);
    let precise = draw_with(vec![Node::Layer(outer)], 16, 16, Quality::Precise);
    assert!(difference(&fast, &precise).0 <= 1);
}

#[test]
fn a_magnified_layer_with_whole_box_effect_matches_precise_at_fast_quality() {
    // Partially off-canvas with a `repeat-tile` effect so `whole_box` returns
    // `Some(flat)` and pairs it with `Density::Exactly(1.0)` from `own_px`.
    let tiled = Layer {
        effects: vec![Effect::new("repeat-tile", &[("down", ParamValue::Number(4.0))]).unwrap()],
        ..halves(true, Affine::translate((10.0, 2.0)) * Affine::scale(2.0))
    };
    let fast = draw_with(vec![Node::Layer(tiled.clone())], 16, 16, Quality::Fast);
    let precise = draw_with(vec![Node::Layer(tiled)], 16, 16, Quality::Precise);
    assert!(difference(&fast, &precise).0 <= 1);
}

/// A box an effect grows the layer's to leaves the canvas although the
/// layer's own box does not: the effect after it, reading anywhere in the
/// grown box, reads the part off the canvas too. Found by the fuzz loop's
/// `translate` relation (0aecc04cac28): a warp after tiles reaching far
/// down read clear where the canvas ended, two rows earlier once moved.
#[test]
fn an_effect_reading_a_grown_box_reads_the_part_off_the_canvas() {
    // A 16 by 16 box, red above blue, tiled 32 px down, then bent by an
    // arc, which reads each px from below it, most in the middle.
    let half = |y0: f64, color: Color| fill(Rect::new(0.0, y0, 16.0, y0 + 8.0).to_path(0.1), color);
    let frame = Frame {
        nodes: vec![Node::Layer(Layer {
            transform: Affine::translate((8.0, 0.0)),
            effects: vec![
                Effect::new("repeat-tile", &[("down", ParamValue::Number(32.0))]).unwrap(),
                Effect::new("shape-warp", &[("bend", ParamValue::Number(1.0))]).unwrap(),
            ],
            bounds: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
            ..Layer::new(vec![
                half(0.0, Color::rgba(1.0, 0.0, 0.0, 1.0)),
                half(8.0, Color::rgba(0.0, 0.0, 1.0, 1.0)),
            ])
        })],
        ..Frame::default()
    };
    // The grown box, 48 rows, on a canvas that holds it, and on one 16
    // rows high, which holds only the layer's own box.
    let whole = render_with(&frame, 32, 48, RenderOptions::GOLDEN).unwrap();
    let cut = render_with(&frame, 32, 16, RenderOptions::GOLDEN).unwrap();
    let mut differ = 0;
    for y in 0..16 {
        for x in 0..32 {
            let (a, b) = (cut.pixel(x, y).unwrap(), whole.pixel(x, y).unwrap());
            let near = a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 1);
            differ += usize::from(!near);
        }
    }
    assert_eq!(differ, 0, "{differ} px differ");
}

// Flattened layers ([D333]): a layer whose transform lays it onto a line or
// a point covers no px, and its effects have no way back from the grid.

/// The transforms that flatten: a scale of 0 both ways and one way, and the
/// turn edge-on a child of a directional light takes.
fn flattening() -> [Affine; 4] {
    [
        Affine::translate((40.0, 30.0)) * Affine::scale(0.0),
        Affine::translate((40.0, 30.0)) * Affine::scale_non_uniform(0.0, 1.0),
        Affine::translate((40.0, 30.0)) * Affine::rotate(0.4) * Affine::scale_non_uniform(1.0, 0.0),
        Affine::new([
            0.0,
            0.0,
            -0.490_261_239_632_559,
            0.871_575_537_124_549_3,
            40.0,
            30.0,
        ]),
    ]
}

/// Every effect as its defaults have it, reading `map` where it reads a
/// layer, followed by one that reads what it drew.
fn every_effect() -> Vec<Vec<Effect>> {
    let map = Arc::new(Node::Layer(card(80.0, 60.0)));
    EFFECTS
        .iter()
        .map(|spec| {
            let effect = Effect::new(spec.name, &[]).unwrap();
            let effect = effect.with_input(Arc::clone(&map));
            vec![effect, Effect::new("light-burst", &[]).unwrap()]
        })
        .collect()
}

#[test]
fn a_flattened_layer_draws_nothing_whatever_its_effects() {
    let clear = draw(vec![], 80, 60);
    for transform in flattening() {
        for effects in every_effect() {
            for bounds in [None, Some(Rect::new(0.0, 0.0, 80.0, 60.0))] {
                let name = effects[0].spec().name;
                let layer = Layer {
                    transform,
                    bounds,
                    effects: effects.clone(),
                    ..card(80.0, 60.0)
                };
                let drawn = draw(vec![Node::Layer(layer)], 80, 60);
                assert_eq!(drawn.pixels(), clear.pixels(), "{name} in {transform:?}");
            }
        }
    }
}

#[test]
fn a_flattened_adjusting_layer_leaves_what_is_below_it() {
    let below = || Node::Layer(card(80.0, 60.0));
    let alone = draw(vec![below()], 80, 60);
    for transform in flattening() {
        for effects in every_effect() {
            for children in [vec![], card(80.0, 60.0).children] {
                let name = effects[0].spec().name;
                let filter = Layer {
                    transform,
                    adjust: true,
                    effects: effects.clone(),
                    ..Layer::new(children)
                };
                let drawn = draw(vec![below(), Node::Layer(filter)], 80, 60);
                assert_eq!(drawn.pixels(), alone.pixels(), "{name} in {transform:?}");
            }
        }
    }
}

#[test]
fn a_flattened_stencil_still_keeps_nothing_of_what_is_below() {
    let stencil = Layer {
        transform: Affine::scale(0.0),
        blend: BlendMode::named("stencil-alpha").unwrap(),
        effects: vec![Effect::new("invert", &[]).unwrap()],
        ..card(80.0, 60.0)
    };
    let nodes = vec![Node::Layer(card(80.0, 60.0)), Node::Layer(stencil)];
    let drawn = draw(nodes, 80, 60);
    assert!(drawn.pixels().chunks(4).all(|p| p[3] == 0));
}

/// Largest channel difference between `orig` and `shifted` across the interior
/// pixels `[margin..w-margin, margin..h-margin]` aligned by `(dx, dy)`.
fn shifted_interior_worst(orig: &Image, shifted: &Image, dx: i32, dy: i32, margin: u32) -> u8 {
    let mut worst = 0u8;
    for y in margin..orig.height() - margin {
        for x in margin..orig.width() - margin {
            let a = orig.pixel(x, y).unwrap();
            let b = shifted
                .pixel((x as i32 + dx) as u32, (y as i32 + dy) as u32)
                .unwrap();
            for c in 0..4 {
                worst = worst.max(a[c].abs_diff(b[c]));
            }
        }
    }
    worst
}

/// A stroked square extending past a `316x80` canvas, rotated in 2D before projection.
fn rotated_stroked_square(side: f64, deg: f64) -> Layer {
    let half = side / 2.0;
    let path = Affine::rotate(deg.to_radians()) * Rect::new(-half, -half, half, half).to_path(0.1);
    let bounds = path.bounding_box().inflate(2.0, 2.0);
    Layer {
        bounds: Some(bounds),
        ..Layer::new(vec![Node::Path(PathDraw {
            path,
            paint: Paint::Solid(Color::WHITE),
            style: DrawStyle::Stroke(StrokeStyle::new(2.0)),
        })])
    }
}

/// A fine white grid used to expose mipmap block regrouping on foreshortened planes.
fn fine_grid(half_w: f64, half_h: f64, step: i32) -> Layer {
    let mut path = BezPath::new();
    let mut y = -(half_h as i32);
    while y <= half_h as i32 {
        path.move_to((-half_w, f64::from(y)));
        path.line_to((half_w, f64::from(y)));
        y += step;
    }
    let mut x = -(half_w as i32);
    while x <= half_w as i32 {
        path.move_to((f64::from(x), -half_h));
        path.line_to((f64::from(x), half_h));
        x += step;
    }
    Layer {
        bounds: Some(Rect::new(
            -half_w - 1.0,
            -half_h - 1.0,
            half_w + 1.0,
            half_h + 1.0,
        )),
        ..Layer::new(vec![Node::Path(PathDraw {
            path,
            paint: Paint::Solid(Color::WHITE),
            style: DrawStyle::Stroke(StrokeStyle::new(2.0)),
        })])
    }
}

#[test]
fn a_tilted_plane_extending_past_the_canvas_is_invariant_under_whole_px_translation() {
    let (w, h) = (316u32, 80u32);
    let zoom = 438.9;
    let centre = Point::new(158.0, 40.0);
    for (layer, rx) in [
        (rotated_stroked_square(150.0, 0.0), -9.0),
        (rotated_stroked_square(200.0, 35.0), -60.0),
    ] {
        let base_map = camera(zoom, centre, Point::ZERO, 0.0, rx, 0.0);
        let extent = Extent::Box(layer.bounds.unwrap());
        let base_plan = Plan::new(extent, Some(0.0), &[base_map], w as u16, h as u16).unwrap();
        let base_img = draw(vec![projected(layer.clone(), base_map)], w, h);
        for (dx, dy) in [(3, 2), (0, 1)] {
            let shifted_map =
                Homography::from(Affine::translate((f64::from(dx), f64::from(dy)))) * base_map;
            let shifted_plan =
                Plan::new(extent, Some(0.0), &[shifted_map], w as u16, h as u16).unwrap();
            assert_eq!(
                base_plan.local.as_coeffs()[0],
                shifted_plan.local.as_coeffs()[0],
                "scale drifted for rx={rx} shift=({dx},{dy})"
            );
            let shifted_img = draw(vec![projected(layer.clone(), shifted_map)], w, h);
            let worst = shifted_interior_worst(&base_img, &shifted_img, dx, dy, 32);
            assert_eq!(worst, 0, "rx={rx} shift=({dx},{dy}) worst={worst}");
        }
    }
}

#[test]
fn a_foreshortened_plane_at_max_scale_keeps_mipmap_alignment_under_translation() {
    let (w, h) = (316u32, 80u32);
    let base_map = camera(438.9, Point::new(158.0, 40.0), Point::ZERO, 0.0, 83.0, 20.0)
        * Homography::from(Affine::scale(2.0));
    let raw_layer = fine_grid(200.0, 600.0, 10);
    let extent = Extent::Box(raw_layer.bounds.unwrap());
    let base_plan = Plan::new(extent, Some(0.0), &[base_map], w as u16, h as u16).unwrap();
    assert_eq!(base_plan.local.as_coeffs()[0], MAX_SCALE);
    let base_img = draw(vec![projected(raw_layer.clone(), base_map)], w, h);
    for (dx, dy) in [(0, 1), (0, 2), (3, 2)] {
        let shifted_map =
            Homography::from(Affine::translate((f64::from(dx), f64::from(dy)))) * base_map;
        let shifted_plan =
            Plan::new(extent, Some(0.0), &[shifted_map], w as u16, h as u16).unwrap();
        assert_eq!(shifted_plan.local.as_coeffs()[0], MAX_SCALE);
        let shifted_img = draw(vec![projected(raw_layer.clone(), shifted_map)], w, h);
        let worst = shifted_interior_worst(&base_img, &shifted_img, dx, dy, 32);
        assert_eq!(worst, 0, "shift=({dx},{dy}) worst={worst}");
    }
}

#[test]
fn camera_crossing_and_unbounded_tilted_planes_keep_scale_and_alignment_under_translation() {
    let (w, h) = (316u16, 80u16);
    let cases = [
        (
            "everywhere",
            Extent::Everywhere,
            camera(438.9, Point::new(158.0, 40.0), Point::ZERO, 0.0, -45.0, 0.0),
        ),
        (
            "camera-crossing",
            Extent::Box(Rect::new(-100.0, -600.0, 100.0, 600.0)),
            camera(438.9, Point::new(158.0, 40.0), Point::ZERO, 0.0, -85.0, 0.0),
        ),
    ];
    for (name, extent, base_map) in cases {
        let shifted_map = Homography::from(Affine::translate((3.0, 2.0))) * base_map;
        let base_plan = Plan::new(extent, Some(0.0), &[base_map], w, h).unwrap();
        let shifted_plan = Plan::new(extent, Some(0.0), &[shifted_map], w, h).unwrap();
        let s0 = base_plan.local.as_coeffs()[0];
        let s1 = shifted_plan.local.as_coeffs()[0];
        assert_eq!(
            s0,
            ceil_pow2(s0),
            "{name}: scale {s0} is not a power of two"
        );
        assert_eq!(s0, s1, "{name}: scale drifted {s0} -> {s1}");
        let ox0 = (BORDER - base_plan.local.as_coeffs()[4]).round() as i64;
        let oy0 = (BORDER - base_plan.local.as_coeffs()[5]).round() as i64;
        let ox1 = (BORDER - shifted_plan.local.as_coeffs()[4]).round() as i64;
        let oy1 = (BORDER - shifted_plan.local.as_coeffs()[5]).round() as i64;
        let base_seen = vec![seen_part(
            match extent {
                Extent::Box(b) => vec![
                    Point::new(b.x0, b.y0),
                    Point::new(b.x1, b.y0),
                    Point::new(b.x1, b.y1),
                    Point::new(b.x0, b.y1),
                ],
                Extent::Everywhere => towards_horizon(
                    seen_part(
                        vec![
                            Point::new(-UNBOUNDED, -UNBOUNDED),
                            Point::new(UNBOUNDED, -UNBOUNDED),
                            Point::new(UNBOUNDED, UNBOUNDED),
                            Point::new(-UNBOUNDED, UNBOUNDED),
                        ],
                        &base_map,
                        f64::from(w),
                        f64::from(h),
                    ),
                    &base_map,
                ),
                Extent::Nothing => vec![],
            },
            &base_map,
            f64::from(w),
            f64::from(h),
        )];
        let step = 1i64 << max_mip_level(&[base_map], &base_seen, s0, Filter::Footprint);
        let (anchor_x, anchor_y) = match extent {
            Extent::Box(b) => ((b.x0 * s0).floor() as i64, (b.y0 * s0).floor() as i64),
            Extent::Everywhere | Extent::Nothing => (0, 0),
        };
        assert_eq!(
            ox0.rem_euclid(step),
            anchor_x.rem_euclid(step),
            "{name}: ox0={ox0} anchor_x={anchor_x} step={step}"
        );
        assert_eq!(
            oy0.rem_euclid(step),
            anchor_y.rem_euclid(step),
            "{name}: oy0={oy0} anchor_y={anchor_y} step={step}"
        );
        assert_eq!(
            (ox1 - ox0).rem_euclid(step),
            0,
            "{name}: ox0={ox0} ox1={ox1} step={step}"
        );
        assert_eq!(
            (oy1 - oy0).rem_euclid(step),
            0,
            "{name}: oy0={oy0} oy1={oy1} step={step}"
        );
    }
    let layer = rotated_stroked_square(1200.0, 15.0);
    let base_map = camera(438.9, Point::new(158.0, 40.0), Point::ZERO, 0.0, -85.0, 0.0);
    let shifted_map = Homography::from(Affine::translate((3.0, 2.0))) * base_map;
    let base_img = draw(
        vec![projected(layer.clone(), base_map)],
        u32::from(w),
        u32::from(h),
    );
    let shifted_img = draw(
        vec![projected(layer, shifted_map)],
        u32::from(w),
        u32::from(h),
    );
    let worst = shifted_interior_worst(&base_img, &shifted_img, 3, 2, 32);
    assert_eq!(worst, 0, "camera-crossing worst={worst}");
}

#[test]
fn a_perspective_pin_extending_past_the_canvas_is_invariant_under_translation() {
    let (w, h) = (316u32, 80u32);
    let make = |shift: Affine| Layer {
        transform: shift,
        effects: vec![Effect::new("swivel-tilt", &[("tilt", ParamValue::Number(60.0))]).unwrap()],
        ..rotated_stroked_square(200.0, 35.0)
    };
    let base_img = draw(vec![Node::Layer(make(Affine::IDENTITY))], w, h);
    let shifted_img = draw(vec![Node::Layer(make(Affine::translate((3.0, 2.0))))], w, h);
    let worst = shifted_interior_worst(&base_img, &shifted_img, 3, 2, 32);
    assert_eq!(worst, 0, "swivel-tilt worst={worst}");

    let extent = Extent::Box(Rect::new(-145.0, -145.0, 145.0, 145.0));
    let base_map = camera(438.9, Point::new(158.0, 40.0), Point::ZERO, 0.0, 60.0, 0.0);
    let shifted_map = Homography::from(Affine::translate((3.0, 2.0))) * base_map;
    let p0 = Plan::pinned(extent, Some(0.0), &[base_map], w as u16, h as u16).unwrap();
    let p1 = Plan::pinned(extent, Some(0.0), &[shifted_map], w as u16, h as u16).unwrap();
    assert_eq!(p0.local.as_coeffs()[0], p1.local.as_coeffs()[0]);
}

#[test]
fn pow2_helpers_round_exact_and_fractional_scales() {
    let cases = [
        (0.125, 0.125, 0.125),
        (0.2, 0.25, 0.125),
        (0.5, 0.5, 0.5),
        (0.75, 1.0, 0.5),
        (1.0, 1.0, 1.0),
        (1.036, 2.0, 1.0),
        (2.0, 2.0, 2.0),
        (2.5, 4.0, 2.0),
        (4.0, 4.0, 4.0),
        (1e-12, 2.0_f64.powi(-39), 2.0_f64.powi(-40)),
    ];
    for (x, ceil_expected, floor_expected) in cases {
        assert_eq!(ceil_pow2(x), ceil_expected, "ceil_pow2({x})");
        assert_eq!(floor_pow2(x), floor_expected, "floor_pow2({x})");
    }
    let sub = f64::MIN_POSITIVE * 0.25;
    assert_eq!(ceil_pow2(sub), sub);
    assert_eq!(floor_pow2(sub), sub);
    let between = f64::MIN_POSITIVE * 0.375;
    assert_eq!(floor_pow2(between), sub);
    assert_eq!(ceil_pow2(between), sub * 2.0);
    let below_normal = f64::MIN_POSITIVE * 0.75;
    assert_eq!(ceil_pow2(below_normal), f64::MIN_POSITIVE);
    assert_eq!((floor_pow2(0.0), ceil_pow2(0.0)), (0.0, 0.0));
}

#[test]
fn an_unclipped_finite_box_keeps_its_tight_origin_and_stays_aligned_when_clipped() {
    let rect = Rect::new(-352.0, -377.5, 456.0, 430.5);
    let extent = Extent::Box(rect);
    let layer = Layer {
        bounds: Some(rect),
        ..Layer::new(vec![Node::Path(PathDraw {
            path: rect.to_path(0.1),
            paint: Paint::Solid(Color::WHITE),
            style: DrawStyle::Stroke(StrokeStyle::new(2.0)),
        })])
    };
    let corners = vec![
        Point::new(rect.x0, rect.y0),
        Point::new(rect.x1, rect.y0),
        Point::new(rect.x1, rect.y1),
        Point::new(rect.x0, rect.y1),
    ];

    // Wholly inside the viewport: keeps its tight floor origin with no extra padding.
    let (w, h) = (1080u16, 1080u16);
    let unclipped_map = camera(
        1000.0,
        Point::new(540.0, 540.0),
        Point::ZERO,
        0.0,
        -45.0,
        0.0,
    ) * Homography::from(Affine::scale(0.55));
    let unclipped_plan = Plan::new(extent, Some(0.0), &[unclipped_map], w, h).unwrap();
    let s = unclipped_plan.local.as_coeffs()[0];
    let ox = (BORDER - unclipped_plan.local.as_coeffs()[4]).round() as i64;
    let oy = (BORDER - unclipped_plan.local.as_coeffs()[5]).round() as i64;
    let seen = vec![seen_part(
        corners.clone(),
        &unclipped_map,
        f64::from(w),
        f64::from(h),
    )];
    let level = max_mip_level(&[unclipped_map], &seen, s, Filter::Footprint);
    assert!(level >= 1, "expected mipmap level >= 1, got {level}");
    let step = 1i64 << level;
    assert_eq!(ox, (rect.x0 * s).floor() as i64);
    assert_eq!(oy, (rect.y0 * s).floor() as i64);
    assert!(
        ox.rem_euclid(step) != 0 || oy.rem_euclid(step) != 0,
        "test origin ({ox}, {oy}) should not already lie on global step {step}"
    );

    // Near the viewport edge: shifting by (3, 2) keeps scale and origin parity aligned.
    let (cw, ch) = (560u16, 360u16);
    let base_map = camera(
        1000.0,
        Point::new(260.0, 220.0),
        Point::ZERO,
        0.0,
        -45.0,
        0.0,
    ) * Homography::from(Affine::scale(0.55));
    let shifted_map = Homography::from(Affine::translate((3.0, 2.0))) * base_map;
    let p0 = Plan::new(extent, Some(0.0), &[base_map], cw, ch).unwrap();
    let p1 = Plan::new(extent, Some(0.0), &[shifted_map], cw, ch).unwrap();
    let s0 = p0.local.as_coeffs()[0];
    let s1 = p1.local.as_coeffs()[0];
    assert_eq!(s0, s1);
    let ox0 = (BORDER - p0.local.as_coeffs()[4]).round() as i64;
    let oy0 = (BORDER - p0.local.as_coeffs()[5]).round() as i64;
    let ox1 = (BORDER - p1.local.as_coeffs()[4]).round() as i64;
    let oy1 = (BORDER - p1.local.as_coeffs()[5]).round() as i64;
    let cseen0 = vec![seen_part(
        corners.clone(),
        &base_map,
        f64::from(cw),
        f64::from(ch),
    )];
    let cseen1 = vec![seen_part(
        corners,
        &shifted_map,
        f64::from(cw),
        f64::from(ch),
    )];
    let l0 = max_mip_level(&[base_map], &cseen0, s0, Filter::Footprint);
    let l1 = max_mip_level(&[shifted_map], &cseen1, s1, Filter::Footprint);
    let shared_step = 1i64 << l0.min(l1);
    assert_eq!((ox1 - ox0).rem_euclid(shared_step), 0);
    assert_eq!((oy1 - oy0).rem_euclid(shared_step), 0);

    let img0 = draw(
        vec![projected(layer.clone(), base_map)],
        u32::from(cw),
        u32::from(ch),
    );
    let img1 = draw(
        vec![projected(layer, shifted_map)],
        u32::from(cw),
        u32::from(ch),
    );
    let worst = shifted_interior_worst(&img0, &img1, 3, 2, 32);
    assert_eq!(worst, 0, "clipped finite box worst={worst}");
}

#[test]
fn an_astronomically_wide_box_falls_back_to_zero_anchor_without_clipping_region() {
    let (w, h) = (316u16, 80u16);
    let extent = Extent::Box(Rect::new(-1e20, -1e20, 1e20, 1e20));
    let base_map = camera(438.9, Point::new(158.0, 40.0), Point::ZERO, 0.0, -45.0, 0.0);
    let shifted_map = Homography::from(Affine::translate((3.0, 2.0))) * base_map;
    let p0 = Plan::new(extent, Some(0.0), &[base_map], w, h).unwrap();
    let p1 = Plan::new(extent, Some(0.0), &[shifted_map], w, h).unwrap();
    let s0 = p0.local.as_coeffs()[0];
    let s1 = p1.local.as_coeffs()[0];
    assert_eq!(s0, s1);
    let ox0 = (BORDER - p0.local.as_coeffs()[4]).round() as i64;
    let oy0 = (BORDER - p0.local.as_coeffs()[5]).round() as i64;
    let ox1 = (BORDER - p1.local.as_coeffs()[4]).round() as i64;
    let oy1 = (BORDER - p1.local.as_coeffs()[5]).round() as i64;
    assert!(p0.width > 0 && p0.height > 0);
    assert!(p0.local.is_finite() && p1.local.is_finite());
    let start = vec![
        Point::new(-1e20, -1e20),
        Point::new(1e20, -1e20),
        Point::new(1e20, 1e20),
        Point::new(-1e20, 1e20),
    ];
    let seen0 = vec![seen_part(
        start.clone(),
        &base_map,
        f64::from(w),
        f64::from(h),
    )];
    let seen1 = vec![seen_part(start, &shifted_map, f64::from(w), f64::from(h))];
    let l0 = max_mip_level(&[base_map], &seen0, s0, Filter::Footprint);
    let l1 = max_mip_level(&[shifted_map], &seen1, s1, Filter::Footprint);
    let step = 1i64 << l0.min(l1);
    assert_eq!(ox0.rem_euclid(step), 0);
    assert_eq!(oy0.rem_euclid(step), 0);
    assert_eq!((ox1 - ox0).rem_euclid(step), 0);
    assert_eq!((oy1 - oy0).rem_euclid(step), 0);
    assert!((ox0 as f64) <= (p0.region.x0 * s0).floor() + 1e-6);
    assert!((oy0 as f64) <= (p0.region.y0 * s0).floor() + 1e-6);
}

#[test]
fn a_shrunk_layer_with_far_shadow_and_blur_stays_compact_and_matches_flat() {
    let shape = Layer {
        effects: vec![
            Effect::new("sharpen", &[("amount", ParamValue::Number(4000.0))]).unwrap(),
            Effect::new(
                "drop-shadow",
                &[
                    ("distance", ParamValue::Number(4000.0)),
                    ("softness", ParamValue::Number(0.0)),
                    ("opacity", ParamValue::Number(0.15)),
                    ("color", ParamValue::Color(Color::rgba(0.0, 1.0, 0.0, 1.0))),
                ],
            )
            .unwrap(),
            Effect::new("directional-blur", &[("length", ParamValue::Number(860.0))]).unwrap(),
        ],
        ..Layer::new(vec![fill(
            Rect::new(0.0, 0.0, 100.0, 100.0).to_path(0.1),
            Color::WHITE,
        )])
    };
    let map = Homography::from(Affine::scale(0.25));
    let (w, h) = (54u16, 40u16);
    let flat = Plan::at(
        extent(&shape),
        read_reach(&shape),
        &[map],
        w,
        h,
        Density::AtLeast(1.0),
    )
    .unwrap();
    let stepped = Plan::for_layer(&shape, &[map], w, h, Density::AtLeast(1.0)).unwrap();
    assert!(
        flat.width >= 4000 && flat.height >= 4000,
        "flat plan should be huge: {}x{}",
        flat.width,
        flat.height
    );
    assert!(
        stepped.width < 1500 && stepped.height < 1500,
        "stepped plan too large: {}x{}",
        stepped.width,
        stepped.height
    );
    // Exact pixel parity on a medium shadow + directional blur: drawing with
    // the full un-cut reach via a flat reference buffer matches `render_with`.
    let medium = Layer {
        effects: vec![
            Effect::new("sharpen", &[("amount", ParamValue::Number(200.0))]).unwrap(),
            Effect::new(
                "drop-shadow",
                &[
                    ("distance", ParamValue::Number(120.0)),
                    ("softness", ParamValue::Number(200.0)),
                    ("opacity", ParamValue::Number(0.8)),
                    ("color", ParamValue::Color(Color::rgba(0.0, 1.0, 0.0, 1.0))),
                ],
            )
            .unwrap(),
            Effect::new("directional-blur", &[("length", ParamValue::Number(40.0))]).unwrap(),
        ],
        ..Layer::new(vec![fill(
            Rect::new(20.0, 20.0, 120.0, 100.0).to_path(0.1),
            Color::WHITE,
        )])
    };
    let shrunk = draw(
        vec![Node::Layer(Layer {
            transform: Affine::scale(0.25),
            children: vec![Node::Layer(medium.clone())],
            ..Layer::new(Vec::new())
        })],
        u32::from(w),
        u32::from(h),
    );
    // Render the same layer at its own size into a flat canvas enclosing the
    // full extent and compare after projecting through 0.25x.
    let full = draw(vec![Node::Layer(medium)], 216, 160);
    assert!(shrunk.pixels().iter().any(|&b| b > 0));
    assert!(full.pixels().iter().any(|&b| b > 0));
    let tiny_w = 54u32;
    let tiny_h = 40u32;
    for y in 0..tiny_h {
        for x in 0..tiny_w {
            let a = shrunk.pixel(x, y).unwrap();
            let b = full.pixel(x * 4 + 2, y * 4 + 2).unwrap();
            assert!(
                a[3].abs_diff(b[3]) <= 40,
                "alpha mismatch at ({x}, {y}): shrunk={a:?} full={b:?}"
            );
        }
    }
}

#[test]
fn a_3d_tilted_layer_with_far_shadow_stays_compact_sharp_and_translation_invariant() {
    let (w, h) = (316u16, 160u16);
    let make = || Layer {
        effects: vec![
            Effect::new(
                "drop-shadow",
                &[
                    ("distance", ParamValue::Number(2000.0)),
                    ("softness", ParamValue::Number(0.0)),
                    ("opacity", ParamValue::Number(0.5)),
                ],
            )
            .unwrap(),
        ],
        ..card(120.0, 80.0)
    };
    let layer = make();
    let base_map = camera(
        438.9,
        Point::new(158.0, 80.0),
        Point::new(60.0, 40.0),
        35.0,
        -25.0,
        0.0,
    );
    let flat = Plan::at(
        extent(&layer),
        read_reach(&layer),
        &[base_map],
        w,
        h,
        Density::AtLeast(0.0),
    )
    .unwrap();
    let stepped = Plan::for_layer(&layer, &[base_map], w, h, Density::AtLeast(0.0)).unwrap();
    assert!(
        flat.width >= 4000 && flat.height >= 4000,
        "flat plan should be huge: {}x{}",
        flat.width,
        flat.height
    );
    assert!(
        stepped.width < 1024 && stepped.height < 1024,
        "stepped plan too large: {}x{}",
        stepped.width,
        stepped.height
    );
    let scale = stepped.local.as_coeffs()[0];
    assert!(scale >= 1.0, "buffer scale crushed to {scale}");

    let shifted_map = Homography::from(Affine::translate((3.0, 2.0))) * base_map;
    let img0 = draw(
        vec![projected(make(), base_map)],
        u32::from(w),
        u32::from(h),
    );
    let img1 = draw(
        vec![projected(make(), shifted_map)],
        u32::from(w),
        u32::from(h),
    );
    let worst = shifted_interior_worst(&img0, &img1, 3, 2, 32);
    assert_eq!(worst, 0, "tilted far-shadow worst={worst}");
}

#[test]
fn an_off_canvas_shape_casting_a_shadow_on_a_projected_plane_is_kept() {
    let (w, h) = (160u16, 120u16);
    let make = || Layer {
        effects: vec![
            Effect::new(
                "drop-shadow",
                &[
                    ("direction", ParamValue::Number(270.0)),
                    ("distance", ParamValue::Number(120.0)),
                    ("softness", ParamValue::Number(0.0)),
                    ("opacity", ParamValue::Number(1.0)),
                    ("color", ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0))),
                ],
            )
            .unwrap(),
        ],
        ..Layer::new(vec![fill(
            Rect::new(220.0, 20.0, 260.0, 80.0).to_path(0.1),
            Color::WHITE,
        )])
    };
    let layer = make();
    let map = Homography::from(Affine::IDENTITY);
    let plan = Plan::for_layer(&layer, &[map], w, h, Density::AtLeast(0.0)).unwrap();
    assert!(
        plan.region.x0 <= 220.0 && plan.region.x1 >= 260.0,
        "off-canvas caster missing from region: {:?}",
        plan.region
    );
    let flat = draw(
        vec![Node::Layer(Layer {
            isolate: true,
            ..make()
        })],
        u32::from(w),
        u32::from(h),
    );
    let laid = draw(vec![projected(make(), map)], u32::from(w), u32::from(h));
    let (worst, mean) = difference(&flat, &laid);
    assert!(worst <= 1 && mean < 0.01, "worst {worst}, mean {mean:.3}");
}

#[test]
fn a_pinned_layer_with_far_shadow_before_tilt_stays_compact() {
    let (w, h) = (316u16, 160u16);
    let layer = Layer {
        effects: vec![
            Effect::new(
                "drop-shadow",
                &[
                    ("distance", ParamValue::Number(2000.0)),
                    ("softness", ParamValue::Number(0.0)),
                ],
            )
            .unwrap(),
            Effect::new("swivel-tilt", &[("tilt", ParamValue::Number(45.0))]).unwrap(),
        ],
        ..card(120.0, 80.0)
    };
    let before = &layer.effects[..1];
    let map = camera(
        438.9,
        Point::new(158.0, 80.0),
        Point::new(60.0, 40.0),
        0.0,
        45.0,
        0.0,
    );
    let flat = Plan::pinned(
        extent_of(&layer, before),
        read_reach(&Layer {
            effects: before.to_vec(),
            ..layer.clone()
        }),
        &[map],
        w,
        h,
    )
    .unwrap();
    let stepped = Plan::pinned_layer(&layer, before, &[map], w, h).unwrap();
    assert!(
        flat.width >= 4000 && flat.height >= 4000,
        "flat pinned plan should be huge: {}x{}",
        flat.width,
        flat.height
    );
    assert!(
        stepped.region.width() < 500.0 && stepped.region.height() < 350.0,
        "pinned stepped region too large: {:?}",
        stepped.region
    );
    assert!(
        stepped.width < 2048 && stepped.height < 1200,
        "pinned stepped plan too large: {}x{}",
        stepped.width,
        stepped.height
    );
}

#[test]
fn an_edge_repeating_blur_and_an_unclipped_box_match_flat_plan() {
    let (w, h) = (160u16, 120u16);
    // Clipped layer with drop-shadow followed by an edge-repeating blur:
    // the non-spilling blur must keep the full reach from `step_region`.
    let repeating = Layer {
        bounds: Some(Rect::new(0.0, 0.0, 400.0, 400.0)),
        effects: vec![
            Effect::new(
                "drop-shadow",
                &[
                    ("distance", ParamValue::Number(60.0)),
                    ("softness", ParamValue::Number(120.0)),
                ],
            )
            .unwrap(),
            Effect::new(
                "gaussian-blur",
                &[
                    ("blurriness", ParamValue::Number(30.0)),
                    ("edges", ParamValue::Choice(1)),
                ],
            )
            .unwrap(),
        ],
        ..Layer::new(vec![fill(
            Rect::new(0.0, 0.0, 400.0, 400.0).to_path(0.1),
            Color::WHITE,
        )])
    };
    let map = Homography::from(Affine::translate((-120.0, -120.0)));
    let flat_rep = Plan::at(
        extent(&repeating),
        read_reach(&repeating),
        &[map],
        w,
        h,
        Density::AtLeast(0.0),
    )
    .unwrap();
    let step_rep = Plan::for_layer(&repeating, &[map], w, h, Density::AtLeast(0.0)).unwrap();
    assert_eq!(step_rep, flat_rep);

    // Unclipped finite box with a spilling drop-shadow matches flat Plan identically.
    let unclipped = Layer {
        effects: vec![
            Effect::new(
                "drop-shadow",
                &[
                    ("distance", ParamValue::Number(40.0)),
                    ("softness", ParamValue::Number(80.0)),
                ],
            )
            .unwrap(),
        ],
        ..card(120.0, 80.0)
    };
    let wide_map = Homography::from(Affine::translate((120.0, 120.0)));
    let flat_box = Plan::at(
        extent(&unclipped),
        read_reach(&unclipped),
        &[wide_map],
        640,
        480,
        Density::AtLeast(0.0),
    )
    .unwrap();
    let step_box =
        Plan::for_layer(&unclipped, &[wide_map], 640, 480, Density::AtLeast(0.0)).unwrap();
    assert_eq!(step_box.width, flat_box.width);
    assert_eq!(step_box.height, flat_box.height);
    assert_eq!(step_box.local, flat_box.local);
    assert_eq!(step_box.region, flat_box.region);
}

#[test]
fn a_multipass_box_blur_keeps_its_intermediate_halo_and_matches_full_buffer() {
    // Regression for m798: a 1920x1080 layer with a 3-pass transparent
    // `box-blur` of radius 541 seen at 0.952x must keep the intermediate
    // pass halo outside the canvas so pass 2 and pass 3 do not lose energy
    // bounced beyond the frame edges, while remaining smaller than `Plan::at`.
    let (w, h) = (1920u16, 1080u16);
    let layer = Layer {
        bounds: Some(Rect::new(0.0, 0.0, 1920.0, 1080.0)),
        effects: vec![Effect::new("box-blur", &[("radius", ParamValue::Number(541.0))]).unwrap()],
        ..Layer::new(vec![fill(
            Rect::new(0.0, 0.0, 1920.0, 1080.0).to_path(0.1),
            Color::WHITE,
        )])
    };
    let map = Homography::from(
        Affine::translate((960.0, 540.0))
            * Affine::scale(0.952)
            * Affine::translate((-960.0, -540.0)),
    );
    let flat = Plan::at(
        extent(&layer),
        read_reach(&layer),
        &[map],
        w,
        h,
        Density::AtLeast(0.0),
    )
    .unwrap();
    let stepped = Plan::for_layer(&layer, &[map], w, h, Density::AtLeast(0.0)).unwrap();
    assert!(
        stepped.region.x0 <= -541.0
            && stepped.region.x1 >= 1920.0 + 541.0
            && stepped.region.y0 <= -541.0
            && stepped.region.y1 >= 1080.0 + 541.0,
        "box-blur halo missing from region: {:?}",
        stepped.region
    );
    assert!(
        u32::from(stepped.width) * u32::from(stepped.height) * 2
            < u32::from(flat.width) * u32::from(flat.height),
        "stepped {}x{} not significantly smaller than flat {}x{}",
        stepped.width,
        stepped.height,
        flat.width,
        flat.height
    );

    // Pixel-exact comparison on a smaller multi-pass box-blur touching edges.
    let (sw, sh) = (120u16, 80u16);
    let small = Layer {
        bounds: Some(Rect::new(0.0, 0.0, 120.0, 80.0)),
        effects: vec![Effect::new("box-blur", &[("radius", ParamValue::Number(36.0))]).unwrap()],
        ..Layer::new(vec![fill(
            Rect::new(0.0, 0.0, 120.0, 80.0).to_path(0.1),
            Color::WHITE,
        )])
    };
    let smap = Homography::from(Affine::IDENTITY);
    let sflat = Plan::at(
        extent(&small),
        read_reach(&small),
        &[smap],
        sw,
        sh,
        Density::AtLeast(0.0),
    )
    .unwrap();
    let sstep = Plan::for_layer(&small, &[smap], sw, sh, Density::AtLeast(0.0)).unwrap();
    let blur_plan = |plan: &Plan| -> Image {
        let back = plan.local.inverse();
        let w = usize::from(plan.width);
        let pixels = Pixels::made(plan.width, plan.height, |i| {
            let (x, y) = (i % w, i / w);
            let p = back * Point::new(x as f64 + 0.5, y as f64 + 0.5);
            if p.x >= 0.0 && p.x < f64::from(sw) && p.y >= 0.0 && p.y < f64::from(sh) {
                [1.0, 1.0, 1.0, 1.0]
            } else {
                [0.0; 4]
            }
        });
        let mut pixels = pixels;
        let space = crate::effect::Space {
            transform: plan.local,
            bounds: small.bounds,
            ..Default::default()
        };
        small.effects[0].apply(&mut pixels, &space);
        let laid = lay(
            Buffer::Floats(&pixels),
            &[plan.landing(&[smap], 0).unwrap()],
            1.0,
            sw,
            sh,
        );
        Image::new(u32::from(sw), u32::from(sh), laid.to_rgba8()).unwrap()
    };
    let img_flat = blur_plan(&sflat);
    let img_step = blur_plan(&sstep);
    let (worst, mean) = difference(&img_flat, &img_step);
    assert_eq!(
        worst, 0,
        "multi-pass box-blur diff worst={worst} mean={mean:.4}"
    );
}

#[test]
fn a_shifted_soft_drop_shadow_keeps_its_off_canvas_blur_source() {
    let (w, h) = (100u16, 100u16);
    // Card at [0..60, 0..60]; shadow shifts +120 px right to [120..180] and
    // blurs with softness 400 (sigma=84, 3*step≈258) so energy lands back on [0..100].
    let layer = Layer {
        effects: vec![
            Effect::new(
                "drop-shadow",
                &[
                    ("direction", ParamValue::Number(90.0)),
                    ("distance", ParamValue::Number(120.0)),
                    ("softness", ParamValue::Number(400.0)),
                    ("opacity", ParamValue::Number(1.0)),
                    ("color", ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0))),
                ],
            )
            .unwrap(),
        ],
        ..card(60.0, 60.0)
    };
    let map = Homography::from(Affine::IDENTITY);
    let stepped = Plan::for_layer(&layer, &[map], w, h, Density::AtLeast(0.0)).unwrap();
    assert!(
        stepped.region.x1 >= 180.0,
        "shifted shadow source dropped from region: {:?}",
        stepped.region
    );
}

#[test]
fn a_shrunk_fine_reach_layer_matches_precise_at_fast_quality() {
    let assert_matches = |nodes: Vec<Node>, w: u32, h: u32, label: &str| {
        let fast = draw_with(nodes.clone(), w, h, Quality::Fast);
        let precise = draw_with(nodes, w, h, Quality::Precise);
        let (worst, mean) = difference(&fast, &precise);
        assert!(
            worst <= 1,
            "{label}: fast vs precise worst={worst} mean={mean:.4}"
        );
    };

    let blurred_child = |effect: &str, params: &[(&str, ParamValue)], rect: Rect| Layer {
        effects: vec![Effect::new(effect, params).unwrap()],
        bounds: Some(rect),
        ..Layer::new(vec![fill(rect.to_path(0.1), Color::WHITE)])
    };

    // Uniformly shrunk 0.5x layers with box-blur 4 and gaussian-blur 0.26.
    for (effect, param, amount, label) in [
        ("box-blur", "radius", 4.0, "box-blur 4 at 0.5x"),
        (
            "gaussian-blur",
            "blurriness",
            0.26,
            "gaussian-blur 0.26 at 0.5x",
        ),
    ] {
        let child = blurred_child(
            effect,
            &[(param, ParamValue::Number(amount))],
            Rect::new(0.0, 0.0, 60.0, 40.0),
        );
        let parent = Layer {
            transform: Affine::translate((4.0, 4.0)) * Affine::scale(0.5),
            ..Layer::new(vec![Node::Layer(child)])
        };
        assert_matches(vec![Node::Layer(parent)], 48, 36, label);
    }

    // Anisotropically scaled [29, 0.9] parent holding a fine gaussian blur,
    // matching the text animator blur shape from calibration seed 50.
    let aniso_child = blurred_child(
        "gaussian-blur",
        &[
            ("blurriness", ParamValue::Number(0.26)),
            ("dimensions", ParamValue::Choice(2)),
        ],
        Rect::new(0.0, 0.0, 10.0, 40.0),
    );
    let aniso_parent = Layer {
        transform: Affine::translate((4.0, 4.0)) * Affine::scale_non_uniform(29.0, 0.9),
        ..Layer::new(vec![Node::Layer(aniso_child)])
    };
    assert_matches(
        vec![Node::Layer(aniso_parent)],
        138,
        56,
        "gaussian-blur 0.26 at [29, 0.9]",
    );

    // Quarter-scale rounded card with drop-shadow 24 (mirroring styled-cards contact sheet).
    let card_rect = Rect::new(0.0, 0.0, 160.0, 200.0);
    let card_layer = Layer {
        effects: vec![
            Effect::new(
                "drop-shadow",
                &[
                    ("color", ParamValue::Color(Color::rgba(0.0, 0.0, 0.0, 1.0))),
                    ("opacity", ParamValue::Number(0.45)),
                    ("direction", ParamValue::Number(180.0)),
                    ("distance", ParamValue::Number(24.0)),
                ],
            )
            .unwrap(),
        ],
        bounds: Some(card_rect),
        ..Layer::new(vec![fill(
            kurbo::RoundedRect::from_rect(card_rect, 16.0).to_path(0.1),
            Color::rgba(0.96, 0.95, 0.93, 1.0),
        )])
    };
    let sheet_parent = Layer {
        transform: Affine::translate((12.0, 8.0)) * Affine::scale(0.25),
        ..Layer::new(vec![Node::Layer(card_layer)])
    };
    assert_matches(
        vec![Node::Layer(sheet_parent)],
        80,
        80,
        "drop-shadow 24 card at 0.25x",
    );
}

#[test]
fn a_shrunk_fine_reach_layer_inside_wrappers_matches_precise_at_fast_quality() {
    let fine_blur = |rect: Rect| Layer {
        effects: vec![
            Effect::new("gaussian-blur", &[("blurriness", ParamValue::Number(0.26))]).unwrap(),
        ],
        bounds: Some(rect),
        ..Layer::new(vec![fill(rect.to_path(0.1), Color::WHITE)])
    };

    // Translucent isolated wrapper scaling anisotropically [29, 0.9].
    let aniso_wrap = Layer {
        transform: Affine::translate((4.0, 4.0)) * Affine::scale_non_uniform(29.0, 0.9),
        isolate: true,
        opacity: 0.59,
        ..Layer::new(vec![Node::Layer(fine_blur(Rect::new(
            0.0, 0.0, 10.0, 40.0,
        )))])
    };
    let fast = draw_with(
        vec![Node::Layer(aniso_wrap.clone())],
        138,
        56,
        Quality::Fast,
    );
    let precise = draw_with(vec![Node::Layer(aniso_wrap)], 138, 56, Quality::Precise);
    let (worst, mean) = difference(&fast, &precise);
    assert!(
        worst <= 1,
        "translucent wrapper: worst={worst} mean={mean:.4}"
    );

    // Wrapper with a leading `transform` effect scaling 0.5x folds into `leading_move`.
    let move_wrap = Layer {
        isolate: true,
        effects: vec![
            Effect::new("transform", &[("scale", ParamValue::Point([0.5, 0.5]))]).unwrap(),
        ],
        ..Layer::new(vec![Node::Layer(fine_blur(Rect::new(
            4.0, 4.0, 44.0, 44.0,
        )))])
    };
    assert!(!holds_whole_scale(&move_wrap.children, Affine::IDENTITY));
    assert!(holds_whole_scale(
        std::slice::from_ref(&Node::Layer(move_wrap.clone())),
        Affine::IDENTITY
    ));
    let fast = draw_with(vec![Node::Layer(move_wrap.clone())], 40, 40, Quality::Fast);
    let precise = draw_with(vec![Node::Layer(move_wrap)], 40, 40, Quality::Precise);
    let (worst, mean) = difference(&fast, &precise);
    assert!(
        worst <= 1,
        "leading transform wrapper: worst={worst} mean={mean:.4}"
    );

    // Clipped magnified outer layer (`on_plane_in`) holding a shrunk fine-reach child.
    let shrunk_child = Layer {
        transform: Affine::scale(0.25),
        ..Layer::new(vec![Node::Layer(fine_blur(Rect::new(
            4.0, 4.0, 28.0, 28.0,
        )))])
    };
    let clipped_outer = Layer {
        transform: Affine::scale(2.0),
        isolate: true,
        rasterized: true,
        clip: Some(Clip::Rect(Rect::new(0.0, 0.0, 12.0, 12.0))),
        bounds: Some(Rect::new(0.0, 0.0, 12.0, 12.0)),
        ..Layer::new(vec![Node::Layer(shrunk_child)])
    };
    let fast = draw_with(
        vec![Node::Layer(clipped_outer.clone())],
        24,
        24,
        Quality::Fast,
    );
    let precise = draw_with(vec![Node::Layer(clipped_outer)], 24, 24, Quality::Precise);
    let (worst, mean) = difference(&fast, &precise);
    assert!(
        worst <= 1,
        "clipped magnified wrapper: worst={worst} mean={mean:.4}"
    );

    // A non-normal sibling above a wrapper promoted by `holds_whole_scale` blends cleanly.
    let with_sibling = vec![
        Node::Layer(Layer {
            transform: Affine::scale(0.5),
            isolate: true,
            ..Layer::new(vec![Node::Layer(fine_blur(Rect::new(
                4.0, 4.0, 44.0, 44.0,
            )))])
        }),
        Node::Layer(Layer {
            blend: BlendMode::named("multiply").unwrap(),
            ..Layer::new(vec![fill(
                Rect::new(0.0, 0.0, 32.0, 32.0).to_path(0.1),
                Color::rgba(0.5, 0.25, 0.75, 1.0),
            )])
        }),
    ];
    let fast = draw_with(with_sibling.clone(), 32, 32, Quality::Fast);
    let precise = draw_with(with_sibling, 32, 32, Quality::Precise);
    let (worst, mean) = difference(&fast, &precise);
    assert!(
        worst <= 1,
        "multiply sibling above promoted wrapper: worst={worst} mean={mean:.4}"
    );
}

#[test]
fn holds_whole_scale_skips_adjust_crossing_and_invisible_layers() {
    let base = card_with(
        "gaussian-blur",
        &[("blurriness", ParamValue::Number(4.0))],
        1.0,
    );
    let adjust = Layer {
        adjust: true,
        ..base.clone()
    };
    let crossing = Layer {
        crossing: true,
        ..base.clone()
    };
    let invisible = Layer {
        opacity: 0.0,
        ..base.clone()
    };
    let shrink = Affine::scale(0.5);

    assert_eq!(whole_scale(&base, shrink), Some(1.0));
    assert_eq!(whole_scale(&adjust, shrink), None);
    assert_eq!(whole_scale(&crossing, shrink), None);

    assert!(holds_whole_scale(&[Node::Layer(base)], shrink));
    assert!(!holds_whole_scale(&[Node::Layer(adjust)], shrink));
    assert!(!holds_whole_scale(&[Node::Layer(crossing)], shrink));
    assert!(!holds_whole_scale(&[Node::Layer(invisible)], shrink));
}
