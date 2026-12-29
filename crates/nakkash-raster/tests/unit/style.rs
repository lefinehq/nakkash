//! Unit tests for `src/style.rs`.

use super::*;
use nakkash_format::Kind;

#[test]
fn every_table_maps_each_variant_once_and_names_round_trip() {
    for (name, rule, _) in FILL_RULES {
        assert_eq!(FillRule::named(name).unwrap(), *rule);
        assert_eq!(rule.name(), *name);
    }
    for (name, cap, _) in CAPS {
        assert_eq!(Cap::named(name).unwrap(), *cap);
        assert_eq!(cap.name(), *name);
    }
    for (name, join, _) in JOINS {
        assert_eq!(Join::named(name).unwrap(), *join);
        assert_eq!(join.name(), *name);
    }
    for (name, past, _) in PAST_ENDS {
        assert_eq!(PastEnds::named(name).unwrap(), *past);
        assert_eq!(past.name(), *name);
    }
    assert_eq!(FILL_RULES.len(), 2);
    assert_eq!(CAPS.len(), 3);
    assert_eq!(JOINS.len(), 3);
}

#[test]
fn an_unknown_name_lists_the_table() {
    let e = Cap::named("pointy").unwrap_err();
    assert_eq!(e.kind, Kind::UnknownName);
    assert_eq!(e.expected.as_deref(), Some("one of butt, round, square"));
    assert_eq!(Join::named("x").unwrap_err().kind, Kind::UnknownName);
    assert_eq!(FillRule::named("x").unwrap_err().kind, Kind::UnknownName);
}

#[test]
fn each_variant_maps_to_its_vello_value() {
    assert_eq!(FillRule::EvenOdd.to_vello(), peniko::Fill::EvenOdd);
    assert_eq!(Cap::Square.to_vello(), kurbo::Cap::Square);
    assert_eq!(Join::Bevel.to_vello(), kurbo::Join::Bevel);
}

#[test]
fn a_stroke_style_carries_everything_to_vello() {
    let style = StrokeStyle {
        cap: Cap::Round,
        join: Join::Round,
        miter_limit: 2.0,
        dashes: Some(Dashes {
            offset: 1.5,
            pattern: vec![4.0, 2.0],
        }),
        ..StrokeStyle::new(6.0)
    };
    let stroke = style.to_vello();
    assert_eq!(stroke.width, 6.0);
    assert_eq!(
        (stroke.start_cap, stroke.end_cap),
        (kurbo::Cap::Round, kurbo::Cap::Round)
    );
    assert_eq!(stroke.join, kurbo::Join::Round);
    assert_eq!(stroke.miter_limit, 2.0);
    assert_eq!(stroke.dash_offset, 1.5);
    assert_eq!(stroke.dash_pattern.as_slice(), [4.0, 2.0]);
    let plain = StrokeStyle::new(1.0).to_vello();
    assert!(plain.dash_pattern.is_empty());
    assert_eq!((plain.join, plain.miter_limit), (kurbo::Join::Miter, 4.0));
}

#[test]
fn colours_keep_straight_alpha_and_scale_it() {
    let half = Color::rgba(1.0, 0.5, 0.25, 1.0).with_opacity(0.5);
    assert_eq!(half, Color::rgba(1.0, 0.5, 0.25, 0.5));
    assert_eq!(half.to_vello().components, [1.0, 0.5, 0.25, 0.5]);
    let (solid, placed) = Paint::Solid(Color::BLACK).to_vello();
    let vello_cpu::PaintType::Solid(solid) = solid else {
        panic!("a colour");
    };
    assert_eq!(solid.components, [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(placed, kurbo::Affine::IDENTITY);
    assert_eq!(Color::TRANSPARENT.a, 0.0);
    assert_eq!(Color::WHITE.r, 1.0);
}

#[test]
fn a_gradient_keeps_its_stops_and_is_placed_by_its_transform() {
    let gradient = Gradient {
        shape: GradientShape::Radial {
            start: kurbo::Point::new(1.0, 2.0),
            start_radius: 0.0,
            end: kurbo::Point::new(1.0, 2.0),
            end_radius: 5.0,
        },
        stops: vec![
            Stop {
                offset: 0.0,
                color: Color::WHITE,
            },
            Stop {
                offset: 1.0,
                color: Color::BLACK,
            },
        ],
        transform: kurbo::Affine::scale(3.0),
        straight: false,
        past: PastEnds::Hold,
    };
    let (paint, placed) = Paint::Gradient(Box::new(gradient)).to_vello();
    assert_eq!(placed, kurbo::Affine::scale(3.0));
    let vello_cpu::PaintType::Gradient(gradient) = paint else {
        panic!("a gradient");
    };
    assert_eq!(gradient.stops.len(), 2);
    assert_eq!(gradient.extend, peniko::Extend::Pad);
}

#[test]
fn a_linear_gradient_is_drawn_along_its_line() {
    use crate::{Frame, Node, PathDraw, RenderOptions, render_with};
    let square = kurbo::Rect::new(0.0, 0.0, 10.0, 2.0);
    let paint = Paint::Gradient(Box::new(Gradient {
        shape: GradientShape::Linear {
            start: kurbo::Point::new(0.0, 0.0),
            end: kurbo::Point::new(1.0, 0.0),
        },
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
        // The unit line stretched over the square's width.
        transform: kurbo::Affine::scale(10.0),
        straight: false,
        past: PastEnds::Hold,
    }));
    let frame = Frame {
        nodes: vec![Node::Path(PathDraw {
            path: kurbo::Shape::to_path(&square, 0.1),
            paint,
            style: DrawStyle::Fill(FillRule::NonZero),
        })],
        ..Frame::default()
    };
    let image = render_with(&frame, 10, 2, RenderOptions::GOLDEN).unwrap();
    let [r, _, b, _] = image.pixel(0, 0).unwrap();
    assert!(r > 220 && b < 35, "{r} {b}");
    let [r, _, b, _] = image.pixel(9, 1).unwrap();
    assert!(r < 35 && b > 220, "{r} {b}");
}

fn dashed(width: f64, cap: Cap, pattern: Vec<f64>) -> StrokeStyle {
    StrokeStyle {
        cap,
        dashes: Some(Dashes {
            offset: 0.0,
            pattern,
        }),
        ..StrokeStyle::new(width)
    }
}

#[test]
fn a_dash_pattern_covers_its_dashes_and_what_its_caps_close() {
    assert_eq!(StrokeStyle::new(2.0).dash_cover(), 1.0);
    // Butt caps: the dashes alone, a quarter of the line.
    let butt = dashed(1.0, Cap::Butt, vec![1.0, 3.0]).dash_cover();
    assert!((butt - 0.25).abs() < 1e-9, "{butt}");
    // Square caps close half a width of each gap from either side.
    let square = dashed(1.0, Cap::Square, vec![1.0, 3.0]).dash_cover();
    assert!((square - 0.5).abs() < 1e-9, "{square}");
    // Round caps close a half chord: on average π/4 of the radius.
    let round = dashed(1.0, Cap::Round, vec![1.0, 3.0]).dash_cover();
    let expected = (1.0 + 2.0 * 0.5 * std::f64::consts::FRAC_PI_4) / 4.0;
    assert!((round - expected).abs() < 1e-3, "{round} {expected}");
    // Dashes of no length with butt caps draw nothing; round dots wider
    // than their gaps close the line.
    assert_eq!(dashed(4.0, Cap::Butt, vec![0.0, 0.01]).dash_cover(), 0.0);
    let dots = dashed(4.0, Cap::Round, vec![0.0, 0.01]).dash_cover();
    assert!(dots > 0.99, "{dots}");
    // An odd pattern repeats with dashes and gaps swapped.
    let odd = dashed(1.0, Cap::Butt, vec![1.0]).dash_cover();
    assert!((odd - 0.5).abs() < 1e-9, "{odd}");
}

#[test]
fn a_tapered_dash_covers_the_width_it_keeps() {
    // Each dash narrows to nothing over its whole length from its start: on
    // average half as wide.
    let style = StrokeStyle {
        taper: Some(Taper {
            start: crate::taper::TaperEnd {
                length: 1.0,
                width: 0.0,
                ease: 0.0,
            },
            ..Taper::default()
        }),
        ..dashed(1.0, Cap::Butt, vec![1.0, 1.0])
    };
    let cover = style.dash_cover();
    assert!((cover - 0.25).abs() < 0.02, "{cover}");
}

#[test]
fn only_a_pattern_finer_than_a_px_is_seen_solid() {
    let style = dashed(2.0, Cap::Round, vec![0.004, 0.006]);
    let (solid, cover) = style.seen_solid(1.0).expect("0.01 px repeats");
    assert_eq!(
        solid,
        StrokeStyle {
            cap: Cap::Round,
            ..StrokeStyle::new(2.0)
        }
    );
    assert!(cover > 0.99);
    // Scaled up 300 times it repeats every 3 px: drawn dash by dash.
    assert_eq!(style.seen_solid(300.0), None);
    assert_eq!(StrokeStyle::new(2.0).seen_solid(1.0), None);
}

/// A stroke along a zigzag `rows` lines down a 64 px square.
fn zigzag(rows: usize) -> kurbo::BezPath {
    let mut path = kurbo::BezPath::new();
    path.move_to((4.0, 4.0));
    for row in 0..rows {
        let y = 4.0 + 56.0 * row as f64 / (rows - 1) as f64;
        path.line_to((if row % 2 == 0 { 60.0 } else { 4.0 }, y));
    }
    path
}

#[test]
fn a_dash_pattern_finer_than_a_px_draws_the_share_of_its_solid_stroke() {
    use crate::{Frame, Node, PathDraw, RenderOptions, render_with};
    // About 3000 px of line: 300 000 dashes at 0.01 px, which the
    // rasteriser would cut one by one (fuzz finding `70890c59239d`).
    let path = zigzag(57);
    let draw = |paint: Paint, stroke: StrokeStyle| {
        let frame = Frame {
            nodes: vec![Node::Path(PathDraw {
                path: path.clone(),
                paint,
                style: DrawStyle::Stroke(stroke),
            })],
            ..Frame::default()
        };
        render_with(&frame, 64, 64, RenderOptions::GOLDEN).unwrap()
    };
    let red = Color::rgba(1.0, 0.0, 0.0, 1.0);
    let fine = draw(
        Paint::Solid(red),
        dashed(0.5, Cap::Butt, vec![0.0025, 0.0075]),
    );
    let solid = draw(Paint::Solid(red.with_opacity(0.25)), StrokeStyle::new(0.5));
    assert_eq!(fine.pixel(30, 4), solid.pixel(30, 4));
    assert!(fine.pixel(30, 4).unwrap()[3] > 0);
    assert_eq!(fine.pixels(), solid.pixels());
    // Dashes of no length with butt caps draw nothing.
    let none = draw(Paint::Solid(red), dashed(0.5, Cap::Butt, vec![0.0, 0.01]));
    assert!(none.pixels().iter().all(|&byte| byte == 0));
}

#[test]
fn a_straight_gradient_shows_the_colour_of_its_clear_stop() {
    let drawn = |straight| {
        let gradient = Gradient {
            shape: GradientShape::Linear {
                start: kurbo::Point::ZERO,
                end: kurbo::Point::new(100.0, 0.0),
            },
            stops: vec![
                Stop {
                    offset: 0.0,
                    color: Color::rgba(1.0, 0.0, 0.0, 1.0),
                },
                Stop {
                    offset: 1.0,
                    color: Color::rgba(0.0, 0.0, 1.0, 0.0),
                },
            ],
            transform: kurbo::Affine::IDENTITY,
            straight,
            past: PastEnds::default(),
        };
        gradient.to_vello().interpolation_alpha_space
    };
    assert_eq!(
        drawn(true),
        peniko::InterpolationAlphaSpace::Unpremultiplied
    );
    assert_eq!(drawn(false), peniko::InterpolationAlphaSpace::Premultiplied);
}
