//! Unit tests for `src/render/shape.rs`.

use nakkash_format::Result;
use nakkash_format::Role;
use nakkash_format::item::SHAPES;
use nakkash_raster::Layer;
use nakkash_raster::kurbo::{Affine, Shape};
use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::render::tests::{list, only_layer, scene};

/// Reads a setting's choice as the rasteriser's name for it.
type Reader = fn(&str) -> Result<()>;

/// Every scene setting a paint has, and how the rasteriser reads its choices.
const SETTINGS: [(&str, Reader); 10] = [
    ("type", |name| match GRADIENT_TYPES.contains(&name) {
        true => Ok(()),
        false => Err(nakkash_format::Diagnostic::unknown(
            "type",
            name,
            GRADIENT_TYPES,
        )),
    }),
    ("rule", |name| FillRule::named(name).map(drop)),
    ("cap", |name| Cap::named(name).map(drop)),
    ("join", |name| Join::named(name).map(drop)),
    ("taper-units", |name| TaperUnits::named(name).map(drop)),
    ("wave-units", |name| WaveUnits::named(name).map(drop)),
    ("width-space", |name| WidthSpace::named(name).map(drop)),
    ("mix", |name| {
        match matches!(name, "premultiplied" | "straight") {
            true => Ok(()),
            false => Err(nakkash_format::Diagnostic::unknown(
                "mix",
                name,
                ["premultiplied", "straight"],
            )),
        }
    }),
    ("past-ends", |name| PastEnds::named(name).map(drop)),
    ("composite", |name| {
        match matches!(name, "below" | "above") {
            true => Ok(()),
            false => Err(nakkash_format::Diagnostic::unknown(
                "composite",
                name,
                ["below", "above"],
            )),
        }
    }),
];

#[test]
fn every_paint_kind_has_a_row() {
    for kind in SHAPES.iter().filter(|kind| kind.role == Role::Paint) {
        assert!(
            PAINTS.iter().any(|(name, _)| *name == kind.name),
            "no row for paint `{}`",
            kind.name
        );
    }
}

#[test]
fn every_paint_setting_choice_is_a_rasteriser_name() {
    for kind in SHAPES.iter().filter(|kind| kind.role == Role::Paint) {
        for setting in kind.settings {
            let (_, read) = SETTINGS
                .iter()
                .find(|(name, _)| *name == setting.name)
                .unwrap_or_else(|| panic!("no reader for setting `{}`", setting.name));
            for choice in setting.choices {
                read(choice).unwrap_or_else(|e| panic!("`{}`: {e}", setting.name));
            }
        }
    }
}

/// The leaves of the one shape layer `shapes` draws, each with the transform
/// it is drawn under.
fn leaves(shapes: &str) -> Vec<(Affine, PathDraw)> {
    let frame = list(&scene(&format!(r#"{{"id":"a","shapes":[{shapes}]}}"#)), 0.0);
    only_layer(&frame)
        .children
        .iter()
        .map(|node| match node {
            Node::Path(path) => (Affine::IDENTITY, path.clone()),
            Node::Layer(Layer {
                transform,
                children,
                ..
            }) => match children.as_slice() {
                [Node::Path(path)] => (*transform, path.clone()),
                other => panic!("not one path: {other:?}"),
            },
            Node::Glyphs(_) | Node::Image(_) | Node::Sphere(_) => {
                panic!("not an outline: {node:?}")
            }
        })
        .collect()
}

#[test]
fn a_fill_takes_its_rule_and_folds_its_and_its_groups_opacity() {
    let [(transform, fill)] = &leaves(
        r##"{"group":[{"rect":[10,10]},{"fill":"#FF000080","opacity":0.5,"rule":"evenodd"}],"opacity":0.5}"##,
    )[..] else {
        panic!("one fill")
    };
    assert_eq!(*transform, Affine::IDENTITY);
    assert_eq!(fill.style, DrawStyle::Fill(FillRule::EvenOdd));
    let Paint::Solid(color) = &fill.paint else {
        panic!("a colour")
    };
    assert_eq!(color.a, 128.0 / 255.0 * 0.25);
}

#[test]
fn a_stroke_takes_its_width_cap_join_and_miter() {
    let [(_, stroke)] = &leaves(
        r##"{"path":"M0,0 L10,0 L10,10"},{"stroke":"#000000","width":3,"cap":"round","join":"bevel","miter":7}"##,
    )[..] else {
        panic!("one stroke")
    };
    assert_eq!(
        stroke.style,
        DrawStyle::Stroke(StrokeStyle {
            cap: Cap::Round,
            join: Join::Bevel,
            miter_limit: 7.0,
            ..StrokeStyle::new(3.0)
        })
    );
}

#[rstest]
#[case("stroke", r##""#000000""##)]
#[case("gradient-stroke", r##"[{"stop":"#000000"}]"##)]
fn a_stroke_measures_its_width_in_its_layer_unless_told_the_screen(
    #[case] kind: &str,
    #[case] paint: &str,
) {
    let space = |extra: &str| {
        let [(_, stroke)] = &leaves(&format!(
            r##"{{"path":"M0,0 L10,0"}},{{"{kind}":{paint},"width":3{extra}}}"##
        ))[..] else {
            panic!("one stroke")
        };
        let DrawStyle::Stroke(style) = &stroke.style else {
            panic!("a stroke")
        };
        style.space
    };
    assert_eq!(space(""), WidthSpace::Layer);
    assert_eq!(space(r#","width-space":"screen""#), WidthSpace::Screen);
}

#[test]
fn a_dashed_stroke_takes_its_lengths_and_offset() {
    let [(_, stroke)] = &leaves(
        r##"{"path":"M0,0 L100,0"},{"stroke":"#000000","width":2,"dash":12,"gap":6,"dash-offset":3}"##,
    )[..] else {
        panic!("one stroke")
    };
    let DrawStyle::Stroke(style) = &stroke.style else {
        panic!("a stroke")
    };
    assert_eq!(
        style.dashes,
        Some(Dashes {
            offset: 3.0,
            pattern: vec![12.0, 6.0],
        })
    );
}

#[test]
fn a_stroke_takes_its_taper_and_wave() {
    let [(_, stroke)] = &leaves(
        r##"{"path":"M0,0 L100,0"},{"stroke":"#000000","width":8,"taper-start-length":0.3,
            "taper-end-length":12,"taper-units":"px","taper-start-width":0.1,"taper-end-width":0.4,
            "taper-start-ease":0.5,"taper-end-ease":-0.25,"wave-amount":0.2,"wavelength":3,
            "wave-units":"cycles","wave-phase":45}"##,
    )[..] else {
        panic!("one stroke")
    };
    let DrawStyle::Stroke(style) = &stroke.style else {
        panic!("a stroke")
    };
    assert_eq!(
        style.taper,
        Some(Taper {
            start: TaperEnd {
                length: 0.3,
                width: 0.1,
                ease: 0.5,
            },
            end: TaperEnd {
                length: 12.0,
                width: 0.4,
                ease: -0.25,
            },
            units: TaperUnits::Px,
            wave: Wave {
                amount: 0.2,
                wavelength: 3.0,
                units: WaveUnits::Cycles,
                phase: 45.0,
            },
        })
    );
}

#[rstest]
#[case::at_rest(r##"{"stroke":"#000000"}"##)]
#[case::a_ramp_to_full_width(
    r##"{"stroke":"#000000","taper-start-length":0.5,"taper-start-width":1}"##
)]
#[case::a_width_with_no_ramp(r##"{"stroke":"#000000","taper-end-width":0.5}"##)]
#[case::a_wave_of_no_amount(r##"{"stroke":"#000000","wavelength":10,"wave-phase":90}"##)]
#[case::gradient_at_rest(r##"{"gradient-stroke":[{"stop":"#000000"}]}"##)]
fn a_stroke_that_its_taper_leaves_as_it_is_strokes_as_before(#[case] paint: &str) {
    let [(_, stroke)] = &leaves(&format!(r#"{{"path":"M0,0 L100,0"}},{paint}"#))[..] else {
        panic!("one stroke")
    };
    let DrawStyle::Stroke(style) = &stroke.style else {
        panic!("a stroke")
    };
    assert_eq!(style.taper, None);
}

#[test]
fn a_gradient_stroke_tapers_as_a_stroke_does() {
    let [(_, stroke)] = &leaves(
        r##"{"path":"M0,0 L100,0"},{"gradient-stroke":[{"stop":"#000000"}],"taper-end-length":0.5}"##,
    )[..] else {
        panic!("one stroke")
    };
    let DrawStyle::Stroke(style) = &stroke.style else {
        panic!("a stroke")
    };
    let taper = style.taper.expect("a taper");
    assert_eq!(taper.end.length, 0.5);
    assert_eq!(taper.units, TaperUnits::Share);
    assert_eq!(taper.wave.wavelength, 50.0);
}

#[rstest]
#[case::no_lengths(r##"{"stroke":"#000000"}"##, None)]
#[case::dots(
    r##"{"stroke":"#000000","dash":0,"gap":10,"cap":"round"}"##,
    Some(vec![0.0, 10.0])
)]
#[case::a_gap_of_0(r##"{"stroke":"#000000","dash":5,"gap":0}"##, Some(vec![5.0, 0.0]))]
#[case::three_pairs(
    r##"{"gradient-stroke":[],"dash":1,"gap":2,"dash-2":3,"gap-2":4,"dash-3":5,"gap-3":6}"##,
    Some(vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0])
)]
fn dash_lengths_make_their_pattern(#[case] paint: &str, #[case] pattern: Option<Vec<f64>>) {
    let paint = paint.replace(
        r#""gradient-stroke":[]"#,
        r##""gradient-stroke":[{"stop":"#000000"}]"##,
    );
    let [(_, stroke)] = &leaves(&format!(r#"{{"path":"M0,0 L100,0"}},{paint}"#))[..] else {
        panic!("one stroke")
    };
    let DrawStyle::Stroke(style) = &stroke.style else {
        panic!("a stroke")
    };
    assert_eq!(style.dashes.as_ref().map(|d| d.pattern.clone()), pattern);
}

#[test]
fn a_linear_gradient_fill_runs_its_stops_from_start_to_end_faded_by_its_opacities() {
    let [(_, fill)] = &leaves(
        r##"{"group":[{"rect":[10,10]},{"gradient-fill":[{"stop":"#0000FF","offset":1},{"stop":"#FF0000","opacity":0.5}],"start":[-5,0],"end":[5,0],"opacity":0.5}],"opacity":0.5}"##,
    )[..] else {
        panic!("one fill")
    };
    let Paint::Gradient(gradient) = &fill.paint else {
        panic!("a gradient")
    };
    assert_eq!(
        gradient.shape,
        GradientShape::Linear {
            start: Point::new(-5.0, 0.0),
            end: Point::new(5.0, 0.0),
        }
    );
    // In order of offset, each faded by the paint's and the group's opacity.
    assert_eq!(
        gradient.stops,
        [
            Stop {
                offset: 0.0,
                color: Color::rgba(1.0, 0.0, 0.0, 0.125),
            },
            Stop {
                offset: 1.0,
                color: Color::rgba(0.0, 0.0, 1.0, 0.25),
            },
        ]
    );
}

#[test]
fn a_radial_gradient_rings_about_its_start_from_its_focus() {
    let [(_, stroke)] = &leaves(
        r##"{"ellipse":[10,10]},{"gradient-stroke":[{"stop":"#FFFFFF"},{"stop":"#000000","offset":1}],"type":"radial","start":[0,0],"end":[0,20],"highlight":0.5,"highlight-angle":90,"width":4}"##,
    )[..] else {
        panic!("one stroke")
    };
    let Paint::Gradient(gradient) = &stroke.paint else {
        panic!("a gradient")
    };
    let GradientShape::Radial {
        start,
        start_radius,
        end,
        end_radius,
    } = gradient.shape
    else {
        panic!("radial")
    };
    // Down to `end`, then a quarter turn clockwise: half the radius to the left.
    assert!(
        (start.x + 10.0).abs() < 1e-9 && start.y.abs() < 1e-9,
        "{start:?}"
    );
    assert_eq!((start_radius, end, end_radius), (0.0, Point::ORIGIN, 20.0));
}

#[rstest]
#[case::no_stops(r##"{"rect":[10,10]},{"gradient-fill":[]}"##)]
#[case::clear_stops(r##"{"rect":[10,10]},{"gradient-fill":[{"stop":"#FFFFFF","opacity":0}]}"##)]
fn a_gradient_that_leaves_no_mark_draws_nothing(#[case] shapes: &str) {
    let frame = list(&scene(&format!(r#"{{"id":"a","shapes":[{shapes}]}}"#)), 0.0);
    assert!(frame.nodes.is_empty(), "{:?}", frame.nodes);
}

#[test]
fn a_gradient_whose_end_is_its_start_draws_its_last_colour() {
    let [(_, fill)] = &leaves(
        r##"{"rect":[10,10]},{"gradient-fill":[{"stop":"#FF0000"},{"stop":"#00FF00","offset":1}],"end":[0,0]}"##,
    )[..] else {
        panic!("one fill")
    };
    assert_eq!(fill.paint, Paint::Solid(Color::rgba(0.0, 1.0, 0.0, 1.0)));
}

#[test]
fn a_stroke_under_a_squash_keeps_the_transform_as_a_layer() {
    let [(transform, stroke)] = &leaves(
        r##"{"group":[{"rect":[10,10]},{"stroke":"#000000","width":2}],"scale":[2,1]}"##,
    )[..] else {
        panic!("one stroke")
    };
    // The outline stays in the group's space; the layer squashes the stroke with it.
    assert_eq!(transform.as_coeffs()[0], 2.0);
    assert_eq!(stroke.path.bounding_box().width(), 10.0);
}

#[rstest]
#[case::a_clear_fill(r##"{"rect":[10,10]},{"fill":"#FF000000"}"##)]
#[case::a_transparent_fill(r##"{"rect":[10,10]},{"fill":"#FF0000","opacity":0}"##)]
#[case::a_stroke_of_no_width(r##"{"rect":[10,10]},{"stroke":"#000000","width":0}"##)]
fn a_paint_that_leaves_no_mark_draws_nothing(#[case] shapes: &str) {
    let frame = list(&scene(&format!(r#"{{"id":"a","shapes":[{shapes}]}}"#)), 0.0);
    assert!(frame.nodes.is_empty(), "{:?}", frame.nodes);
}

#[test]
fn draws_keep_their_order_back_to_front() {
    let colors: Vec<Paint> =
        leaves(r##"{"rect":[10,10]},{"fill":"#FF0000"},{"rect":[20,20]},{"fill":"#0000FF"}"##)
            .into_iter()
            .map(|(_, path)| path.paint)
            .collect();
    // The first item is on top, so it is drawn last.
    assert_eq!(
        colors,
        [
            Paint::Solid(nakkash_raster::Color::rgba(0.0, 0.0, 1.0, 1.0)),
            Paint::Solid(nakkash_raster::Color::rgba(1.0, 0.0, 0.0, 1.0)),
        ]
    );
}
