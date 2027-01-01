//! Unit tests for `src/screen.rs`: lines cut to the window in front of the
//! camera, and strokes measured on the screen drawn through `render_with`
//! at several scales and depths, their width read from the px.

use rstest::rstest;
use vello_cpu::kurbo::{Affine, BezPath, PathEl, Point};

use super::*;
use crate::image::Image;
use crate::list::{Frame, Layer, Node, PathDraw, Projection};
use crate::render::{RenderOptions, render_with};
use crate::style::{Color, Dashes, DrawStyle, Paint, StrokeStyle, WidthSpace};
use crate::taper::{Taper, TaperEnd, TaperUnits};

/// The frame's side in px.
const SIDE: u32 = 200;

fn line(from: (f64, f64), to: (f64, f64)) -> BezPath {
    let mut path = BezPath::new();
    path.move_to(from);
    path.line_to(to);
    path
}

/// A white stroke of `style` along `path`.
fn stroke(path: BezPath, style: StrokeStyle) -> Node {
    Node::Path(PathDraw {
        path,
        paint: Paint::Solid(Color::WHITE),
        style: DrawStyle::Stroke(style),
    })
}

/// A solid stroke `width` wide in `space`.
fn style(width: f64, space: WidthSpace) -> StrokeStyle {
    StrokeStyle {
        space,
        ..StrokeStyle::new(width)
    }
}

/// `children` moved by `transform`.
fn moved(transform: Affine, children: Vec<Node>) -> Node {
    Node::Layer(Layer {
        transform,
        ..Layer::new(children)
    })
}

/// `children` on a plane projected through `map`.
fn projected(map: Homography, children: Vec<Node>) -> Node {
    Node::Layer(Layer {
        projection: Some(Projection::new(map)),
        ..Layer::new(children)
    })
}

/// A plane seen at `depth` times the zoom, centred on the frame's middle:
/// what it draws is `1 / depth` times its size on the frame, though the
/// map is no affine one.
fn at_depth(depth: f64) -> Homography {
    let c = f64::from(SIDE) / 2.0;
    // (x, y) → c + (x − c) / depth, with w = depth.
    Homography::new([
        [1.0, 0.0, c * (depth - 1.0)],
        [0.0, 1.0, c * (depth - 1.0)],
        [0.0, 0.0, depth],
    ])
}

fn draw(nodes: Vec<Node>) -> Image {
    let frame = Frame {
        nodes,
        ..Frame::default()
    };
    render_with(&frame, SIDE, SIDE, RenderOptions::GOLDEN).unwrap()
}

/// How many px of ink the column `x` holds: its alpha summed, in px.
fn ink_down(image: &Image, x: u32) -> f64 {
    (0..image.height())
        .map(|y| f64::from(image.pixels()[((y * image.width() + x) * 4 + 3) as usize]) / 255.0)
        .sum()
}

/// How many px of ink the row `y` holds.
fn ink_across(image: &Image, y: u32) -> f64 {
    (0..image.width())
        .map(|x| f64::from(image.pixels()[((y * image.width() + x) * 4 + 3) as usize]) / 255.0)
        .sum()
}

/// A horizontal line through the frame's middle, from `x0` to `x1`.
fn across(x0: f64, x1: f64) -> BezPath {
    let c = f64::from(SIDE) / 2.0;
    line((x0, c), (x1, c))
}

#[test]
fn on_a_leaf_the_frame_sees_one_to_one_a_screen_stroke_is_a_layer_stroke() {
    let path = across(20.0, 180.0);
    let layer = draw(vec![stroke(path.clone(), style(5.0, WidthSpace::Layer))]);
    let screen = draw(vec![stroke(path, style(5.0, WidthSpace::Screen))]);
    assert_eq!(layer.pixels(), screen.pixels());
}

#[rstest]
#[case(0.5)]
#[case(1.0)]
#[case(3.0)]
fn under_a_scale_a_screen_stroke_keeps_its_width(#[case] scale: f64) {
    let c = f64::from(SIDE) / 2.0;
    let about = Affine::translate((c, c)) * Affine::scale(scale) * Affine::translate((-c, -c));
    let path = across(c - 40.0 / scale, c + 40.0 / scale);
    let screen = draw(vec![moved(
        about,
        vec![stroke(path.clone(), style(4.0, WidthSpace::Screen))],
    )]);
    let layer = draw(vec![moved(
        about,
        vec![stroke(path, style(4.0, WidthSpace::Layer))],
    )]);
    assert!((ink_down(&screen, SIDE / 2) - 4.0).abs() < 0.02);
    assert!((ink_down(&layer, SIDE / 2) - 4.0 * scale).abs() < 0.02);
}

#[rstest]
#[case::near(0.5, 1.0)]
#[case::far(3.0, 1.0)]
#[case::near_on_a_large_canvas(0.5, 2.0)]
#[case::far_on_a_small_canvas(3.0, 0.5)]
fn on_a_projected_plane_a_canvas_stroke_is_as_wide_at_every_depth(
    #[case] depth: f64,
    #[case] scale: f64,
) {
    let c = f64::from(SIDE) / 2.0;
    let about = Affine::translate((c, c)) * Affine::scale(scale) * Affine::translate((-c, -c));
    let reach = 40.0 * depth / scale;
    let drawn = draw(vec![moved(
        about,
        vec![projected(
            at_depth(depth),
            vec![stroke(
                across(c - reach, c + reach),
                style(3.0, WidthSpace::Canvas),
            )],
        )],
    )]);
    let seen = ink_down(&drawn, SIDE / 2);
    assert!((seen - 3.0 * scale).abs() < 0.1, "{seen} px");
}

#[test]
fn on_a_flat_layer_a_canvas_stroke_is_a_layer_stroke() {
    let c = f64::from(SIDE) / 2.0;
    let about = Affine::translate((c, c)) * Affine::scale(2.0) * Affine::translate((-c, -c));
    let [canvas, layer] = [WidthSpace::Canvas, WidthSpace::Layer].map(|space| {
        let line = stroke(across(c - 30.0, c + 30.0), style(4.0, space));
        draw(vec![moved(about, vec![line])])
    });
    assert_eq!(canvas.pixels(), layer.pixels());
}

#[rstest]
#[case(0.5)]
#[case(1.0)]
#[case(2.0)]
#[case(4.0)]
fn on_a_projected_plane_a_screen_stroke_is_as_wide_at_every_depth(#[case] depth: f64) {
    let c = f64::from(SIDE) / 2.0;
    // As long on the frame at every depth.
    let path = across(c - 60.0 * depth, c + 60.0 * depth);
    let screen = draw(vec![projected(
        at_depth(depth),
        vec![stroke(path.clone(), style(3.0, WidthSpace::Screen))],
    )]);
    let layer = draw(vec![projected(
        at_depth(depth),
        vec![stroke(path, style(3.0, WidthSpace::Layer))],
    )]);
    let seen = ink_down(&screen, SIDE / 2);
    assert!((seen - 3.0).abs() < 0.05, "{seen} px at depth {depth}");
    let scaled = ink_down(&layer, SIDE / 2);
    assert!(
        (scaled - 3.0 / depth).abs() < 0.1,
        "{scaled} px at depth {depth}"
    );
    // Its length is the one on the frame, and its ends are butt.
    assert!((ink_across(&screen, SIDE / 2) - 120.0).abs() < 0.5);
}

#[test]
fn on_a_plane_tilted_away_a_screen_stroke_is_as_wide_near_and_far() {
    // A plane turned about the frame's vertical axis: its right side
    // further than its left. A vertical line near the left and one near
    // the right are seen at different depths.
    let c = f64::from(SIDE) / 2.0;
    let tilt = 0.004;
    let map = Homography::new([
        [1.0 + c * tilt, 0.0, -c * c * tilt],
        [c * tilt, 1.0, -c * c * tilt],
        [tilt, 0.0, 1.0 - c * tilt],
    ]);
    let near = line((40.0, 30.0), (40.0, 170.0));
    let far = line((160.0, 30.0), (160.0, 170.0));
    let image = draw(vec![projected(
        map,
        vec![
            stroke(near.clone(), style(6.0, WidthSpace::Screen)),
            stroke(far.clone(), style(6.0, WidthSpace::Screen)),
        ],
    )]);
    let flat = draw(vec![projected(
        map,
        vec![
            stroke(near, style(6.0, WidthSpace::Layer)),
            stroke(far, style(6.0, WidthSpace::Layer)),
        ],
    )]);
    let y = SIDE / 2;
    let (left, right) = (0..SIDE / 2, SIDE / 2..SIDE);
    let width = |image: &Image, xs: std::ops::Range<u32>| -> f64 {
        xs.map(|x| f64::from(image.pixels()[((y * SIDE + x) * 4 + 3) as usize]) / 255.0)
            .sum()
    };
    assert!((width(&image, left.clone()) - 6.0).abs() < 0.1);
    assert!((width(&image, right.clone()) - 6.0).abs() < 0.1);
    // In the layer's units the far line is seen narrower than the near.
    assert!(width(&flat, left) - width(&flat, right) > 1.0);
}

#[rstest]
#[case(1.0)]
#[case(2.5)]
fn dashes_and_a_taper_in_px_count_on_the_screen(#[case] depth: f64) {
    let c = f64::from(SIDE) / 2.0;
    let path = across(c - 80.0 * depth, c + 80.0 * depth);
    let dashed = StrokeStyle {
        dashes: Some(Dashes {
            offset: 0.0,
            pattern: vec![10.0, 10.0],
        }),
        ..style(4.0, WidthSpace::Screen)
    };
    let image = draw(vec![projected(
        at_depth(depth),
        vec![stroke(path.clone(), dashed)],
    )]);
    // Eight dashes 10 px long on 160 px of the frame, at every depth.
    assert!((ink_across(&image, SIDE / 2) - 80.0).abs() < 0.5);
    let tapered = StrokeStyle {
        taper: Some(Taper {
            start: TaperEnd {
                length: 40.0,
                width: 0.0,
                ease: 0.0,
            },
            units: TaperUnits::Px,
            ..Taper::default()
        }),
        ..style(8.0, WidthSpace::Screen)
    };
    let image = draw(vec![projected(
        at_depth(depth),
        vec![stroke(path, tapered)],
    )]);
    // Half way up the 40 px ramp on the frame, the line is half as wide.
    let x = (c - 80.0 + 20.0) as u32;
    assert!(
        (ink_down(&image, x) - 4.0).abs() < 0.2,
        "{}",
        ink_down(&image, x)
    );
    assert!((ink_down(&image, SIDE / 2) - 8.0).abs() < 0.1);
}

#[test]
fn a_line_is_kept_within_the_window_in_front_of_the_camera() {
    // w = x: the half of the plane left of x = 0 is behind the camera.
    let map = Homography::new([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]]);
    let window = [-10.0, -10.0, 110.0, 110.0];
    let seen = seen(&line((-5.0, 1.0), (5.0, 1.0)), map, 0.1, window);
    let points: Vec<Point> = seen
        .iter()
        .filter_map(|el| match el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => Some(p),
            _ => None,
        })
        .collect();
    // From where x / w = 1 / x leaves the window's right, 1 / 110, to x = 5.
    assert_eq!(points.len(), 2);
    assert!((points[0].x - 1.0).abs() < 1e-9 && points[0].y <= 110.0 + 1e-9);
    assert!((points[1] - Point::new(1.0, 0.2)).hypot() < 1e-9);
}

#[test]
fn a_closed_line_inside_the_window_stays_closed_and_one_cut_opens_at_the_cut() {
    let mut square = BezPath::new();
    square.move_to((10.0, 10.0));
    square.line_to((90.0, 10.0));
    square.line_to((90.0, 90.0));
    square.line_to((10.0, 90.0));
    square.close_path();
    let whole = seen(&square, Homography::IDENTITY, 0.1, [0.0, 0.0, 100.0, 100.0]);
    assert_eq!(whole.elements().last(), Some(&PathEl::ClosePath));
    assert_eq!(whole.elements().len(), 5);
    // Cut at x = 50 on the right: one open line through the seam at the
    // top left, from the top's cut round to the bottom's.
    let cut = seen(&square, Homography::IDENTITY, 0.1, [0.0, 0.0, 50.0, 100.0]);
    let moves = cut
        .elements()
        .iter()
        .filter(|el| matches!(el, PathEl::MoveTo(_)))
        .count();
    assert_eq!(moves, 1);
    assert_eq!(cut.elements()[0], PathEl::MoveTo(Point::new(50.0, 90.0)));
    assert_eq!(
        cut.elements().last(),
        Some(&PathEl::LineTo(Point::new(50.0, 10.0)))
    );
}

#[test]
fn a_painter_s_screen_is_affine_until_a_projection() {
    let frame = Screen::frame(4, 3);
    assert_eq!(frame.affine(), Some(Affine::IDENTITY));
    let shifted = frame.under(Homography::from(Affine::translate((2.0, 1.0))));
    assert_eq!(shifted.affine(), Some(Affine::translate((2.0, 1.0))));
    assert_eq!(shifted.under(at_depth(2.0)).affine(), None);
    assert_ne!(frame.bits(), shifted.bits());
    assert_eq!(window((100, 50)), [-100.0, -100.0, 200.0, 150.0]);
}

#[test]
fn spaces_are_named_as_the_scene_names_them() {
    for (name, space, ()) in crate::style::WIDTH_SPACES {
        assert_eq!(WidthSpace::named(name).unwrap(), *space);
        assert_eq!(space.name(), *name);
    }
    let unknown = WidthSpace::named("world").unwrap_err();
    assert_eq!(unknown.kind, nakkash_format::Kind::UnknownName);
}

#[test]
fn extreme_or_non_finite_scale_screen_wave_stroke_does_not_panic() {
    let waved = StrokeStyle {
        taper: Some(Taper {
            wave: crate::taper::Wave {
                amount: 1.0,
                wavelength: 50.0,
                units: crate::taper::WaveUnits::Px,
                phase: 0.0,
            },
            ..Taper::default()
        }),
        ..style(2.0, WidthSpace::Screen)
    };
    let screen = Screen::frame(214, 158);
    let window = Rect::new(0.0, 0.0, 214.0, 158.0);
    let path = line((-1.0, 0.0), (1.0, 0.0));
    let laid = lay(
        &path,
        &waved,
        Affine::scale_non_uniform(6.25e46, 0.0),
        &screen,
        window,
    );
    match laid {
        Some(Laid::Fill { outline, .. }) => assert!(outline.elements().len() < 100_000),
        other => panic!("expected bounded Laid::Fill, got {other:?}"),
    }
    assert_eq!(
        lay(&path, &waved, Affine::scale(f64::INFINITY), &screen, window),
        None
    );
}
