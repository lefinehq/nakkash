//! Unit tests for `src/nodes/layers/fill.rs`: colours, gradients and files
//! as layers.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::model::{BlendMode, Layer};
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, stacks, top, value};

/// A background with `inputs`, and `more` tools.
fn background(inputs: &str, more: &str) -> Lowered {
    lowered(&format!(
        "{more} Fill = Background {{ Inputs = {{ {inputs} }} }},"
    ))
}

fn footage(made: &Lowered) -> Vec<&Footage> {
    let items = made.project.items.iter();
    items
        .filter_map(|item| match &item.kind {
            ItemKind::Footage(footage) => Some(footage),
            _ => None,
        })
        .collect()
}

#[test]
fn a_background_is_a_solid_of_its_first_corner() {
    let made = background(
        "TopLeftRed = Input { Value = 0.5 }, TopLeftGreen = Input { Value = 1.5 },
         GlobalIn = Input { Value = 5 }, GlobalOut = Input { Value = 9 }",
        "",
    );
    let Media::Solid { color } = footage(&made)[0].source else {
        panic!("a solid");
    };
    assert_eq!([color.r, color.g, color.b], [0.5, 1.0, 0.0]);
    let layer = &top(&made)[0];
    assert_eq!((layer.in_point, layer.out_point), (0.5, 1.0));
}

#[rstest]
#[case::a_colour("TopLeftRed = Input { Value = 1 },", 2)]
// Nothing of a black is left over.
#[case::black("", 1)]
fn a_colour_is_not_less_for_its_alpha(#[case] colour: &str, #[case] layers: usize) {
    let made = background(
        &format!("{colour} TopLeftAlpha = Input {{ Value = 0.25 }}"),
        "",
    );
    let shown = top(&made);
    assert_eq!(shown.len(), layers);
    let opacity = |layer: &Layer| value(layer, "ADBE Opacity", 0.0);
    assert_eq!(opacity(&shown[layers - 1]), Some(Kept::Number(0.25)));
    if let [added, _] = shown {
        assert_eq!(added.blend_mode, BlendMode::Add);
        assert_eq!(opacity(added), Some(Kept::Number(0.75)));
    }
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_colour_with_an_alpha_is_laid_straight_over_what_is_below() {
    let made = lowered(
        "A = Background { Inputs = { TopLeftBlue = Input { Value = 1 } } },
         F = Background { Inputs = { TopLeftRed = Input { Value = 1 }, TopLeftAlpha = Input { Value = 0.5 } } },
         Out = Merge { Inputs = { Background = Input { SourceOp = \"A\" }, Foreground = Input { SourceOp = \"F\" } } },",
    );
    let names: Vec<&str> = top(&made).iter().map(|layer| layer.name.as_str()).collect();
    assert_eq!(names, ["F", "F", "A"]);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_colour_in_each_corner_is_two_ramps() {
    let made = background(
        "Type = Input { Value = FuID { \"Corner\" } }, TopLeftRed = Input { Value = 1 },
         BottomRightBlue = Input { Value = 1 }",
        "",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    let all = stacks(&made);
    let inner = all.first().expect("a composition");
    // What fades the ramp at the top, that ramp, and the one at the foot.
    assert_eq!(inner.1.layers.len(), 3);
    assert_eq!(inner.1.layers[1].matte_layer, Some(inner.1.layers[0].id));
}

#[test]
fn a_background_in_the_frame_s_format_leaves_its_own_size() {
    let made = background(
        "Width = Input { Value = 50 }, Height = Input { Value = 50 },
         UseFrameFormatSettings = Input { Value = 1 }",
        "",
    );
    assert_eq!(stacks(&made)[0].1.width, 200);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_keyed_colour_is_a_keyed_fill() {
    let made = background(
        "TopLeftRed = Input { SourceOp = \"Keys\", Source = \"Value\" }",
        "Keys = BezierSpline { KeyFrames = { [0] = { 0, Flags = { Linear = true } }, [10] = { 1 } } },",
    );
    let layer = &top(&made)[0];
    assert_eq!(layer.kind, LayerKind::Shape);
    let Some(Kept::Color(color)) = value(layer, "ADBE Vector Fill Color", 0.5) else {
        panic!("a colour");
    };
    assert_eq!([color.r, color.g, color.a], [0.5, 0.0, 1.0]);
    assert_eq!(
        value(layer, "ADBE Vector Rect Size", 0.0),
        Some(Kept::Vector2([200.0, 100.0]))
    );
}

#[test]
fn a_gradient_goes_from_its_start_to_its_end() {
    let made = background(
        "Type = Input { Value = FuID { \"Gradient\" } }, Start = Input { Value = { 0, 0.5 } },
         End = Input { Value = { 1, 1 } }, GradientType = Input { Value = FuID { \"Radial\" } },
         Gradient = Input { Value = Gradient { Colors = {
             [0] = { 1, 0, 0, 1 }, [1] = { 0, 0, 1, 1 } } } }",
        "",
    );
    let layer = &top(&made)[0];
    assert_eq!(
        value(layer, "ADBE Vector Grad Type", 0.0),
        Some(Kept::Number(2.0))
    );
    // From the middle of the picture, y down, and from the middle of the
    // first px to that of the last.
    assert_eq!(
        value(layer, "ADBE Vector Grad Start Pt", 0.0),
        Some(Kept::Vector2([-99.5, 0.0]))
    );
    assert_eq!(
        value(layer, "ADBE Vector Grad End Pt", 0.0),
        Some(Kept::Vector2([99.5, -49.5]))
    );
    let Some(Kept::Gradient(stops)) = value(layer, "ADBE Vector Grad Colors", 0.0) else {
        panic!("stops");
    };
    assert_eq!(stops.colors[0].color, [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(stops.colors[1].color, [0.0, 0.0, 1.0, 1.0]);
}

#[rstest]
#[case::once("Once", 1.0)]
#[case::again("Repeat", 2.0)]
#[case::and_back("Ping-Pong", 3.0)]
fn a_gradient_goes_on_past_its_ends(#[case] repeat: &str, #[case] past: f64) {
    let made = background(
        &format!(
            "Type = Input {{ Value = FuID {{ \"Gradient\" }} }}, Repeat = Input {{ Value = FuID {{ \"{repeat}\" }} }}"
        ),
        "",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    let layer = &top(&made)[0];
    assert_eq!(
        value(layer, "nakkash Gradient Past Ends", 0.0),
        Some(Kept::Number(past))
    );
}

#[test]
fn a_fill_between_two_corners_is_a_gradient() {
    let made = background(
        "Type = Input { Value = FuID { \"Vertical\" } }, BottomLeftBlue = Input { Value = 1 }",
        "",
    );
    let layer = &top(&made)[0];
    assert_eq!(
        value(layer, "ADBE Vector Grad Start Pt", 0.0),
        Some(Kept::Vector2([0.0, -49.5]))
    );
    let Some(Kept::Gradient(stops)) = value(layer, "ADBE Vector Grad Colors", 0.0) else {
        panic!("stops");
    };
    assert_eq!(stops.colors[1].color, [0.0, 0.0, 1.0, 1.0]);
}

#[test]
fn a_fill_it_does_not_draw_is_named() {
    let made = background("Type = Input { Value = FuID { \"Plaid\" } }", "");
    assert_eq!(
        notes(&made),
        ["Fill: a `Plaid` fill (its first colour alone)"]
    );
}

#[test]
fn a_loader_plays_its_clips_where_they_lie() {
    let made = lowered(
        "Film = Loader { Clips = {
             Clip { Filename = \"/a/one.mov\", Length = 100, TrimIn = 5, GlobalStart = 0, GlobalEnd = 9 },
             Clip { Filename = \"/a/still.png\", GlobalStart = 0, GlobalEnd = 0 } } },",
    );
    let layers = top(&made);
    assert_eq!(layers.len(), 2);
    assert_eq!((layers[0].in_point, layers[0].out_point), (0.0, 1.0));
    assert_eq!(layers[0].start_time, -0.5);
    // One picture shows all along.
    assert_eq!((layers[1].in_point, layers[1].out_point), (0.0, 2.0));
    assert_eq!(footage(&made)[0].duration, 10.0);
    assert_eq!(footage(&made)[1].duration, 0.0);
}

#[test]
fn a_picture_given_from_outside_is_a_placeholder() {
    let made = lowered("In = MediaIn { },");
    assert_eq!(footage(&made)[0].source, Media::Placeholder);
}

#[test]
fn a_loader_whose_file_is_not_chosen_is_a_placeholder() {
    let made = lowered(
        "Photo = Loader { Clips = { Clip { Filename = \"\" } },
             Inputs = { [\"Clip1.Any.Channels\"] = Input { Value = 1 } } },",
    );
    assert_eq!(footage(&made)[0].source, Media::Placeholder);
    assert_eq!(made.project.items[0].name, "Photo");
    assert_eq!(notes(&made), Vec::<String>::new());
}

/// A file of tools alone.
fn loose(tools: &str) -> Lowered {
    let file = format!("{{ Tools = ordered() {{ {tools} }} }}");
    let read = crate::nodes::read(file.as_bytes()).expect("reads");
    crate::nodes::layers::lower(&read, &mut crate::nodes::layers::Allowance::default())
}

const GAIN: &str = "Bright = BrightnessContrast { Inputs = { Gain = Input { Value = 2 } } },";

#[test]
fn the_first_of_some_loose_tools_waits_for_a_picture() {
    let made = loose(&format!(
        "{GAIN} Soft = Transform {{ Inputs = {{ Size = Input {{ Value = 0.5 }},
             Input = Input {{ SourceOp = \"Bright\", Source = \"Output\" }} }} }},"
    ));
    let open: Vec<&str> = made
        .project
        .items
        .iter()
        .filter(|item| matches!(&item.kind, ItemKind::Footage(footage) if footage.source == Media::Placeholder))
        .map(|item| item.name.as_str())
        .collect();
    assert_eq!(open, ["Bright"]);
}

#[test]
fn what_is_left_unwired_in_a_whole_composition_shows_nothing() {
    let made = lowered(GAIN);
    assert!(footage(&made).is_empty());
}

#[test]
fn what_a_fill_keeps_of_another_is_not_named() {
    let gradient = "Gradient = Input { Value = Gradient { Colors = {
         [0] = { 1, 0, 0, 1 }, [1] = { 0, 0, 1, 1 } } } }";
    let made = background(
        &format!("TopLeftRed = Input {{ Value = 1 }}, {gradient}"),
        "",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    let made = background(
        &format!(
            "Type = Input {{ Value = FuID {{ \"Gradient\" }} }},
             TopLeftRed = Input {{ Value = 1 }}, {gradient}"
        ),
        "",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[rstest]
#[case::across("Horizontal", "TopRightAlpha")]
#[case::down("Vertical", "BottomLeftAlpha")]
#[case::corners("Corner", "BottomRightAlpha")]
fn a_see_through_ramp_keeps_the_strength_of_its_colours(#[case] kind: &str, #[case] alpha: &str) {
    let made = background(
        &format!(
            "Type = Input {{ Value = FuID {{ \"{kind}\" }} }}, {alpha} = Input {{ Value = 0.25 }}"
        ),
        "",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    let modes: Vec<_> = top(&made).iter().map(|layer| layer.blend_mode).collect();
    assert_eq!(modes, [BlendMode::Add, BlendMode::Normal]);
}

#[test]
fn a_see_through_colour_may_be_moved_and_faded() {
    let made = lowered(
        "B = Background { Inputs = { TopLeftBlue = Input { Value = 1 } } },
         F = Background { Inputs = { TopLeftRed = Input { Value = 1 }, TopLeftAlpha = Input { Value = 0.5 } } },
         M = Merge { Inputs = { Background = Input { SourceOp = \"B\" }, Foreground = Input { SourceOp = \"F\" },
             Center = Input { Value = { 0.75, 0.5 } }, Blend = Input { Value = 0.5 } } },",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    let modes: Vec<_> = top(&made).iter().map(|layer| layer.blend_mode).collect();
    assert_eq!(
        modes,
        [BlendMode::Add, BlendMode::Normal, BlendMode::Normal]
    );
}
