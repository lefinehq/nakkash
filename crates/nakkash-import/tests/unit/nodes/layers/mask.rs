//! Unit tests for `src/nodes/layers/mask.rs`: what a picture is cut to.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::model::Layer;
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, stacks, top, value};

/// A colour cut to the mask `M`, which `tools` holds.
fn cut(tools: &str) -> Lowered {
    lowered(&format!(
        "{tools} Paint = Background {{ Inputs = {{
             EffectMask = Input {{ SourceOp = \"M\", Source = \"Mask\" }} }} }},"
    ))
}

/// The masks of `layer`: how each combines, whether it is inside out, and
/// its points.
fn masks(layer: &Layer) -> Vec<(u32, bool, Vec<[f64; 2]>)> {
    let parade = layer
        .properties
        .children
        .iter()
        .find_map(|child| match child {
            Child::Group(group) if group.match_name == groups::MASKS => Some(group),
            _ => None,
        });
    let atoms = parade.into_iter().flat_map(|parade| &parade.children);
    atoms
        .filter_map(|child| match child {
            Child::Group(atom) => Some(atom),
            Child::Property(_) => None,
        })
        .map(|atom| {
            let settings = atom.mask.expect("settings");
            let points = atom.properties().find_map(|p| match p.value.value_at(0.0) {
                Kept::Path(path) => Some(path.vertices.iter().map(|v| v.point).collect()),
                _ => None,
            });
            (
                settings.mode,
                settings.inverted,
                points.expect("an outline"),
            )
        })
        .collect()
}

/// `points` to a thousandth.
fn rough(points: &[[f64; 2]]) -> Vec<[i64; 2]> {
    let thousandths = |side: f64| (side * 1000.0).round() as i64;
    points.iter().map(|point| point.map(thousandths)).collect()
}

#[test]
fn a_rectangle_is_as_high_as_a_share_of_the_height() {
    let made = cut(
        "M = RectangleMask { Inputs = { Center = Input { Value = { 0.4, 0.6 } },
             Width = Input { Value = 0.2 }, Height = Input { Value = 0.4 } } },",
    );
    let [(mode, inverted, points)] = masks(&top(&made)[0]).try_into().expect("one mask");
    assert_eq!((mode, inverted), (ADD, false));
    // In fractions of the picture with y down, from the top right.
    assert_eq!(
        rough(&points),
        [[500, 200], [300, 200], [300, 600], [500, 600]]
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn an_ellipse_is_as_high_as_a_share_of_the_width() {
    let made = cut(
        "M = EllipseMask { Inputs = { Width = Input { Value = 0.4 }, Height = Input { Value = 0.4 } } },",
    );
    let [(_, _, points)] = masks(&top(&made)[0]).try_into().expect("one mask");
    assert_eq!(
        rough(&points),
        [[700, 500], [500, 100], [300, 500], [500, 900]]
    );
}

#[test]
fn a_mask_turns_in_px_the_other_way() {
    let made = cut(
        "M = RectangleMask { Inputs = { Angle = Input { Value = 90 },
             Width = Input { Value = 0.2 }, Height = Input { Value = 0.2 } } },",
    );
    // 40x20 px become 20x40 of 200x100.
    let [(_, _, points)] = masks(&top(&made)[0]).try_into().expect("one mask");
    assert_eq!(rough(&points)[0], [450, 300]);
}

#[test]
fn an_outline_by_hand_is_placed_about_its_centre() {
    let made = cut(
        "M = PolylineMask { Inputs = { Center = Input { Value = { 0.25, 0.5 } }, Polyline = Input {
             Value = Polyline { Closed = true, Points = { { X = -0.25, Y = 0.5 }, { X = 0.25, Y = 0 } } } } } },",
    );
    let [(_, _, points)] = masks(&top(&made)[0]).try_into().expect("one mask");
    assert_eq!(rough(&points), [[0, 0], [500, 500]]);
}

#[test]
fn a_shape_is_cut_in_px_from_its_middle() {
    let made = lowered(
        "M = RectangleMask { Inputs = { Width = Input { Value = 1 }, Height = Input { Value = 1 } } },
         S = sEllipse { },
         Draw = sRender { Inputs = { Input = Input { SourceOp = \"S\" },
             EffectMask = Input { SourceOp = \"M\", Source = \"Mask\" } } },",
    );
    let [(_, _, points)] = masks(&top(&made)[0]).try_into().expect("one mask");
    assert_eq!(points[0], [100.0, -50.0]);
}

#[rstest]
#[case::merged("Merge", ADD)]
#[case::taken_away("Subtract", SUBTRACT)]
#[case::where_both_are("Minimum", INTERSECT)]
fn masks_behind_one_another_combine_as_they_say(#[case] mode: &str, #[case] expected: u32) {
    let made = cut(&format!(
        "First = EllipseMask {{ Inputs = {{ Invert = Input {{ Value = 1 }} }} }},
         M = RectangleMask {{ Inputs = {{ PaintMode = Input {{ Value = FuID {{ \"{mode}\" }} }},
             EffectMask = Input {{ SourceOp = \"First\", Source = \"Mask\" }} }} }},"
    ));
    let modes: Vec<(u32, bool)> = masks(&top(&made)[0])
        .iter()
        .map(|(mode, inverted, _)| (*mode, *inverted))
        .collect();
    assert_eq!(modes, [(ADD, true), (expected, false)]);
}

#[test]
fn a_merge_cuts_its_foreground_where_it_puts_it() {
    let made = lowered(
        "M = RectangleMask { }, A = Background { }, B = Background { },
         Over = Merge { Inputs = { Size = Input { Value = 0.5 }, Blend = Input { Value = 0.5 },
             ApplyMode = Input { Value = FuID { \"Screen\" } },
             Background = Input { SourceOp = \"A\" }, Foreground = Input { SourceOp = \"B\" },
             EffectMask = Input { SourceOp = \"M\", Source = \"Mask\" } } },",
    );
    // What was sized is a composition, which the mask cuts as it stands.
    let layer = &top(&made)[0];
    assert_eq!(masks(layer).len(), 1);
    assert_eq!(value(layer, "ADBE Scale", 0.0), None);
    assert_eq!(value(layer, "ADBE Opacity", 0.0), Some(Kept::Number(0.5)));
    assert_eq!(layer.blend_mode, crate::model::BlendMode::Screen);
}

#[test]
fn a_mask_that_is_a_line_is_a_matte() {
    let made = cut(
        "M = RectangleMask { Inputs = { Solid = Input { Value = 0 }, BorderWidth = Input { Value = 0.02 },
             Height = Input { Value = 1 }, Center = Input { Value = { 0.5, 0.75 } } } },",
    );
    let [matte, layer] = top(&made) else {
        panic!("two layers");
    };
    assert_eq!(
        (layer.matte_layer, layer.track_matte),
        (Some(matte.id), TrackMatte::Alpha)
    );
    assert!(!matte.switches.enabled);
    let pair = |x, y| Some(Kept::Vector2([x, y]));
    assert_eq!(
        value(matte, "ADBE Vector Rect Size", 0.0),
        pair(100.0, 100.0)
    );
    assert_eq!(value(matte, "ADBE Vector Position", 0.0), pair(0.0, -25.0));
    assert_eq!(
        value(matte, "ADBE Vector Stroke Width", 0.0),
        Some(Kept::Number(4.0))
    );
}

#[test]
fn a_mask_turned_inside_out_where_it_is_used() {
    let made = lowered(
        "M = RectangleMask { },
         Paint = Background { Inputs = { ApplyMaskInverted = Input { Value = 1 },
             EffectMask = Input { SourceOp = \"M\", Source = \"Mask\" } } },",
    );
    assert!(masks(&top(&made)[0])[0].1);
}

#[rstest]
#[case::another_mask("M = BSplineMask { },", "M: a `BSplineMask` as a mask (drawn whole)")]
#[case::another_filter(
    "M = RectangleMask { Inputs = { SoftEdge = Input { Value = 0.1 },
         Filter = Input { Value = FuID { \"Box\" } } } },",
    "M: the filter `Box` (as a Gaussian)"
)]
#[case::a_circle(
    "M = RectangleMask { Inputs = { EffectMask = Input { SourceOp = \"M\" } } },",
    "M: masks wired in a circle, or too many (left out)"
)]
fn what_a_mask_does_not_carry_over_is_named(#[case] tools: &str, #[case] expected: &str) {
    assert_eq!(notes(&cut(tools)), [expected]);
}

#[test]
fn a_mask_on_a_transform_is_named() {
    let made = lowered(
        "M = RectangleMask { }, A = Background { },
         T = Transform { Inputs = { Angle = Input { Value = 5 }, Input = Input { SourceOp = \"A\" },
             EffectMask = Input { SourceOp = \"M\", Source = \"Mask\" } } },",
    );
    assert_eq!(
        notes(&made),
        ["T: a mask on what it does (done everywhere)"]
    );
    assert_eq!(stacks(&made).len(), 1);
}

#[rstest]
#[case::still("Input { Value = 0.03 }", Some(8.7))]
#[case::keyed("Input { SourceOp = \"Grow\" }", Some(4.35))]
#[case::none("Input { Value = 0 }", None)]
fn a_soft_edge_spreads_by_a_share_of_the_width(#[case] soft: &str, #[case] expected: Option<f64>) {
    let made = cut(&format!(
        "M = RectangleMask {{ Inputs = {{ SoftEdge = {soft}, Filter = Input {{ Value = FuID {{ \"Fast Gaussian\" }} }} }} }},
         Grow = BezierSpline {{ KeyFrames = {{ [0] = {{ 0, Flags = {{ Linear = true }} }}, [10] = {{ 0.03 }} }} }},"
    ));
    let feather = value(&top(&made)[0], "ADBE Mask Feather", 0.5);
    // 0.435 of 0.03 of 200 px, by the 0.3 px that a px of feather spreads.
    match (feather, expected) {
        (Some(Kept::Vector2([x, y])), Some(feather)) => {
            assert!((x - feather).abs() < 1e-9 && x == y, "{x} {y}");
        }
        (feather, expected) => assert!(feather.is_none() && expected.is_none(), "{feather:?}"),
    }
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_line_fades_as_the_matte_it_is() {
    let made = cut("M = EllipseMask { Inputs = { Solid = Input { Value = 0 },
             BorderWidth = Input { Value = 0.02 }, SoftEdge = Input { Value = 0.03 } } },");
    let blur = value(&top(&made)[0], "ADBE Gaussian Blur 2-0001", 0.0);
    assert!(
        matches!(blur, Some(Kept::Number(n)) if (n - 8.7).abs() < 1e-9),
        "{blur:?}"
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}
