//! Unit tests for `src/nodes/layers/place.rs`: where merges, transforms and
//! paths put a layer, and how it fades and blends.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::model::{Layer, TrackMatte};
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, stacks, top, value};

/// Two colours, `inputs` on the merge of the second over the first, and
/// `more` tools.
fn merged(inputs: &str, more: &str) -> Lowered {
    lowered(&format!(
        "Below = Background {{ }}, Above = Background {{ }}, {more}
         Over = Merge {{ Inputs = {{
             Background = Input {{ SourceOp = \"Below\" }},
             Foreground = Input {{ SourceOp = \"Above\" }}, {inputs} }} }},
         Out = Saver {{ Inputs = {{ Input = Input {{ SourceOp = \"Over\" }} }} }},"
    ))
}

/// The numbers the property `match_name` of the first layer has at `time`.
fn first(made: &Lowered, match_name: &str, time: f64) -> Vec<f64> {
    value(&top(made)[0], match_name, time)
        .unwrap_or_else(|| panic!("no {match_name}"))
        .numbers()
        .expect("numbers")
}

#[test]
fn a_merge_places_its_foreground_about_its_middle() {
    let made = merged(
        "Center = Input { Value = { 0.25, 0.75 } }, Size = Input { Value = 0.5 },
         Angle = Input { Value = 30 }",
        "",
    );
    // Fractions with y up, of 200x100; turning the other way.
    assert_eq!(first(&made, "ADBE Position", 0.0), [50.0, 25.0, 0.0]);
    assert_eq!(first(&made, "ADBE Anchor Point", 0.0), [0.5, 0.5, 0.0]);
    assert_eq!(first(&made, "ADBE Scale", 0.0), [0.5, 0.5, 1.0]);
    assert_eq!(first(&made, "ADBE Rotate Z", 0.0), [-30.0]);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_foreground_of_another_size_keeps_it() {
    let made = lowered(
        "Below = Background { },
         Above = Background { Inputs = { Width = Input { Value = 40 }, Height = Input { Value = 20 } } },
         Over = Merge { Inputs = { Background = Input { SourceOp = \"Below\" },
             Foreground = Input { SourceOp = \"Above\" } } },",
    );
    assert_eq!(first(&made, "ADBE Position", 0.0), [100.0, 50.0, 0.0]);
    let (_, stack) = stacks(&made)[0];
    assert_eq!((stack.width, stack.height), (200, 100));
}

#[test]
fn a_merge_without_a_background_shows_its_foreground() {
    let made = lowered(
        "Above = Background { },
         Over = Merge { Inputs = { Foreground = Input { SourceOp = \"Above\" } } },",
    );
    assert_eq!(top(&made).len(), 1);
}

#[rstest]
#[case::screen("Screen", BlendMode::Screen, &[])]
#[case::dodge("Color Dodge", BlendMode::ColorDodge, &[])]
#[case::unknown("Hypotenuse", BlendMode::Normal, &["Over: the apply mode `Hypotenuse` (put over as Normal)"])]
fn an_apply_mode_is_a_blend_mode(
    #[case] mode: &str,
    #[case] expected: BlendMode,
    #[case] named: &[&str],
) {
    let made = merged(
        &format!("ApplyMode = Input {{ Value = FuID {{ \"{mode}\" }} }}"),
        "",
    );
    assert_eq!(top(&made)[0].blend_mode, expected);
    assert_eq!(notes(&made), named);
}

/// What is below has the room the picture above leaves ([D492]).
///
/// [D492]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D492-what-a-shadow-and-a-disjoint-merge-show.md
#[test]
fn a_disjoint_merge_fills_what_is_left() {
    let made = merged("Operator = Input { Value = FuID { \"Disjoint\" } }", "");
    assert_eq!(notes(&made), Vec::<String>::new());
    let filling = stacks(&made)
        .into_iter()
        .flat_map(|(_, stack)| &stack.layers)
        .filter(|layer| layer.blend_mode == BlendMode::AlphaAdd)
        .count();
    assert_eq!(filling, 1);
}

#[test]
fn an_operator_it_does_not_know_is_named() {
    let made = merged("Operator = Input { Value = FuID { \"Beside\" } }", "");
    assert_eq!(
        notes(&made),
        ["Over: the operator `Beside` (put over its background)"]
    );
}

#[test]
fn a_blend_keyed_fades_the_layer() {
    let made = merged(
        "Blend = Input { SourceOp = \"Fade\", Source = \"Value\" }",
        "Fade = BezierSpline { KeyFrames = { [0] = { 0, Flags = { Linear = true } }, [10] = { 1 } } },",
    );
    assert_eq!(first(&made, "ADBE Opacity", 0.5), [0.5]);
    assert_eq!(top(&made).len(), 2);
}

/// A colour moved by the transforms `moves`, the first applied first.
fn moved(moves: &[&str]) -> Lowered {
    let mut tools = String::from("M0 = Background { }, ");
    for (i, inputs) in moves.iter().enumerate() {
        tools += &format!(
            "M{} = Transform {{ Inputs = {{ Input = Input {{ SourceOp = \"M{i}\" }}, {inputs} }} }}, ",
            i + 1
        );
    }
    lowered(&tools)
}

#[test]
fn a_transform_turns_about_its_pivot_and_then_moves() {
    let made = moved(&[
        "Pivot = Input { Value = { 0.25, 0.5 } }, Center = Input { Value = { 0.6, 0.5 } },
         Angle = Input { Value = 90 }",
    ]);
    assert_eq!(first(&made, "ADBE Anchor Point", 0.0), [0.25, 0.5, 0.0]);
    let at = first(&made, "ADBE Position", 0.0);
    assert!((at[0] - 70.0).abs() < 1e-9 && at[1] == 50.0, "{at:?}");
}

#[test]
fn transforms_after_one_another_are_nulls_it_hangs_from() {
    let made = moved(&[
        "Size = Input { Value = 0.5 }",
        "Angle = Input { Value = 45 }",
        "Center = Input { Value = { 0, 0 } }",
    ]);
    let layers = top(&made);
    assert_eq!(layers.len(), 3);
    assert!(layers[1].switches.null && layers[2].switches.null);
    assert_eq!(layers[0].parent, Some(layers[1].id));
    assert_eq!(layers[1].parent, Some(layers[2].id));
    assert_eq!(
        value(&layers[1], "ADBE Rotate Z", 0.0),
        Some(Kept::Number(-45.0))
    );
    assert_eq!(
        value(&layers[1], "ADBE Anchor Point", 0.0),
        Some(Kept::Vector3([100.0, 50.0, 0.0]))
    );
}

#[test]
fn a_transform_at_rest_or_off_leaves_its_input() {
    let made = moved(&["Size = Input { Value = 1 }"]);
    assert_eq!(top(&made).len(), 1);
    assert_eq!(value(&top(&made)[0], "ADBE Scale", 0.0), None);
}

#[test]
fn each_axis_may_have_a_size_and_be_flipped() {
    let made = moved(&[
        "UseSizeAndAspect = Input { Value = 0 }, XSize = Input { Value = 2 },
         YSize = Input { Value = 0.5 }, FlipVert = Input { Value = 1 }",
    ]);
    assert_eq!(first(&made, "ADBE Scale", 0.0), [2.0, -0.5, 1.0]);
}

#[test]
fn a_point_with_keys_for_each_side_keeps_them() {
    let made = merged(
        "Center = Input { SourceOp = \"XY\", Source = \"Value\" }",
        "XY = XYPath { Inputs = { X = Input { SourceOp = \"Across\", Source = \"Value\" },
             Y = Input { Value = 0.25 } } },
         Across = BezierSpline { KeyFrames = { [0] = { 0, RH = { 5, 0 } }, [10] = { 1, LH = { 5, 1 } } } },",
    );
    let x = value(&top(&made)[0], "ADBE Position_0", 0.5).expect("across");
    let y = value(&top(&made)[0], "ADBE Position_1", 0.5).expect("up");
    assert!((x.numbers().expect("one")[0] - 100.0).abs() < 1e-6);
    assert_eq!(y, Kept::Number(75.0));
}

/// A merge whose centre goes along the path through `points`, keyed by
/// `keys`.
fn along(points: &str, keys: &str) -> Lowered {
    merged(
        "Center = Input { SourceOp = \"Path1\", Source = \"Position\" }",
        &format!(
            "Path1 = PolyPath {{ Inputs = {{
                 Displacement = Input {{ SourceOp = \"Far\", Source = \"Value\" }},
                 PolyLine = Input {{ Value = Polyline {{ Points = {{ {points} }} }} }} }} }},
             Far = BezierSpline {{ KeyFrames = {{ {keys} }} }},"
        ),
    )
}

/// Two sides of 60 px each, which are 0.3 of the width and 0.6 of the height.
const CORNER: &str = "{ X = -0.3, Y = 0 }, { X = 0, Y = 0 }, { X = 0, Y = 0.6 }";

#[rstest]
// The corner is a third of the way, as its sides count in shares.
#[case::by_the_corner(
    CORNER,
    "[0] = { 0, Flags = { Linear = true } }, [10] = { 0.5, Flags = { Linear = true } }, [20] = { 1 }",
    21,
    [[40.0, 50.0], [85.0, 50.0], [100.0, 12.5]]
)]
#[case::from_end_to_end(
    CORNER,
    "[0] = { 0, Flags = { Linear = true } }, [20] = { 1 }",
    21,
    [[40.0, 50.0], [85.0, 50.0], [100.0, 12.5]]
)]
// A side alone goes evenly in px as well, and needs no more than its keys.
#[case::one_side(
    "{ X = -0.3, Y = 0 }, { X = 0, Y = 0.6 }",
    "[0] = { 0, Flags = { Linear = true } }, [20] = { 1 }",
    2,
    [[40.0, 50.0], [55.0, 35.0], [85.0, 5.0]]
)]
fn a_path_is_followed_by_its_length_in_shares(
    #[case] points: &str,
    #[case] keys: &str,
    #[case] count: usize,
    #[case] expected: [[f64; 2]; 3],
) {
    let made = along(points, keys);
    let layer = &top(&made)[0];
    let positions = layer
        .properties
        .properties()
        .find(|property| property.match_name == "ADBE Position")
        .expect("a position");
    assert!(matches!(&positions.value, Stream::Animated(keys) if keys.len() == count));
    for (time, expected) in [0.0, 0.5, 1.5].into_iter().zip(expected) {
        let at = first(&made, "ADBE Position", time);
        let off = (at[0] - expected[0]).hypot(at[1] - expected[1]);
        assert!(off < 1e-3, "at {time}: {at:?}");
    }
}

/// The names of the layers a switch with `inputs` between two pictures shows
/// at the start and after ten frames.
fn switched(inputs: &str) -> (Lowered, [Vec<String>; 2]) {
    let made = lowered(&format!(
        "N = BezierSpline {{ KeyFrames = {{
             [0] = {{ 0 }}, [5] = {{ 1, Flags = {{ StepIn = true }} }} }} }},
         A = Background {{ }}, B = Background {{ }}, S = Switch {{ Inputs = {{
             Name0 = Input {{ Value = \"One\" }}, Input0 = Input {{ SourceOp = \"A\" }},
             Input1 = Input {{ SourceOp = \"B\" }}, {inputs} }} }},"
    ));
    let shown = [0.0, 1.0].map(|time| {
        let there = |layer: &&Layer| {
            let opacity = value(layer, "ADBE Opacity", time);
            let opacity = opacity.and_then(|opacity| opacity.numbers());
            opacity.is_none_or(|opacity| opacity[0] > 0.0)
        };
        let layers = top(&made).iter().filter(there);
        layers.map(|layer| layer.name.clone()).collect()
    });
    (made, shown)
}

#[rstest]
#[case::the_first_as_usual("", ["A", "A"])]
#[case::the_one_it_names("Source = Input { Value = 1 }", ["B", "B"])]
#[case::to_the_nearest("Source = Input { Value = 0.6 }", ["B", "B"])]
#[case::another_later("Source = Input { SourceOp = \"N\", Source = \"Value\" }", ["A", "B"])]
fn a_switch_shows_the_picture_its_number_names(#[case] inputs: &str, #[case] expected: [&str; 2]) {
    let (made, shown) = switched(inputs);
    assert_eq!(shown, expected.map(|name| vec![name.to_owned()]));
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_dissolve_fades_its_foreground_in() {
    let made = lowered(
        "A = Background { }, B = Background { },
         Mix = Dissolve { Inputs = { Mix = Input { Value = 0.25 },
             Background = Input { SourceOp = \"A\" }, Foreground = Input { SourceOp = \"B\" } } },",
    );
    assert_eq!(first(&made, "ADBE Opacity", 0.0), [0.25]);
    assert_eq!(top(&made)[1].name, "A");
}

#[rstest]
#[case::by_a_factor("Scale", "XSize = Input { Value = 0.5 }", (100, 50))]
#[case::each_side("Scale", "LockXY = Input { Value = 0 }, YSize = Input { Value = 2 }", (200, 200))]
#[case::to_a_size("BetterResize", "Width = Input { Value = 50 }", (50, 100))]
fn a_new_size_stretches_the_picture(
    #[case] kind: &str,
    #[case] inputs: &str,
    #[case] expected: (u16, u16),
) {
    let made = lowered(&format!(
        "A = Background {{ }},
         Sized = {kind} {{ Inputs = {{ Input = Input {{ SourceOp = \"A\" }}, {inputs} }} }},"
    ));
    let (_, stack) = stacks(&made)[0];
    assert_eq!((stack.width, stack.height), expected);
    let scale = first(&made, "ADBE Scale", 0.0);
    assert_eq!(scale[0], f64::from(expected.0) / 200.0);
    assert_eq!(scale[1], f64::from(expected.1) / 100.0);
}

#[test]
fn a_layer_fades_once_and_then_as_a_composition() {
    let made = lowered(
        "A = Background { Inputs = { TopLeftAlpha = Input { Value = 0.5 } } }, B = Background { },
         Over = Merge { Inputs = { Blend = Input { Value = 0.5 },
             Background = Input { SourceOp = \"B\" }, Foreground = Input { SourceOp = \"A\" } } },",
    );
    assert_eq!(first(&made, "ADBE Opacity", 0.0), [0.5]);
    assert_eq!(stacks(&made).len(), 2);
}

/// Three colours stacked by one tool with `inputs`.
fn stacked(inputs: &str) -> Lowered {
    lowered(&format!(
        "A = Background {{ }}, B = Background {{ }}, C = Background {{ }},
         Blink = BezierSpline {{ KeyFrames = {{ [0] = {{ 1 }}, [10] = {{ 0, Flags = {{ StepIn = true }} }} }} }},
         Rise = BezierSpline {{ KeyFrames = {{ [0] = {{ 1, Flags = {{ Linear = true }} }}, [10] = {{ 0 }} }} }},
         All = MultiMerge {{ Inputs = {{ Background = Input {{ SourceOp = \"A\" }},
             [\"Layer1.Foreground\"] = Input {{ SourceOp = \"B\" }},
             [\"Layer2.Foreground\"] = Input {{ SourceOp = \"C\" }},
             LayerName1 = Input {{ Value = \"first\" }}, {inputs} }} }},"
    ))
}

#[rstest]
#[case::as_they_count("", &["C", "B", "A"])]
#[case::as_stated("LayerOrder = Input { Value = ScriptVal { { [0] = 1, 2 } } },", &["C", "B", "A"])]
#[case::turned_round("LayerOrder = Input { Value = ScriptVal { { [0] = 2, 1 } } },", &["B", "C", "A"])]
#[case::one_switched_off("LayerEnabled2 = Input { Value = 0 },", &["B", "A"])]
fn many_layers_over_one_background(#[case] inputs: &str, #[case] expected: &[&str]) {
    let made = stacked(inputs);
    let names: Vec<&str> = top(&made).iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, expected);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_layer_shows_while_its_switch_is_on() {
    let made = stacked("LayerEnabled2 = Input { SourceOp = \"Blink\", Source = \"Value\" },");
    assert_eq!(first(&made, "ADBE Opacity", 0.9), [1.0]);
    assert_eq!(first(&made, "ADBE Opacity", 1.0), [0.0]);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn what_a_layer_of_many_states_besides_is_named() {
    let made = stacked(
        "LayerEnabled2 = Input { SourceOp = \"Rise\", Source = \"Value\" },
         [\"Layer1.Size\"] = Input { Value = 0.5 },",
    );
    assert_eq!(
        notes(&made),
        [
            "All: `LayerEnabled2` between on and off (faded)",
            "All: `Layer1.Size` of a `MultiMerge`"
        ]
    );
}

#[test]
fn a_path_lies_about_its_own_centre() {
    let made = merged(
        "Center = Input { SourceOp = \"Path1\", Source = \"Position\" }",
        "Path1 = PolyPath { Inputs = { Center = Input { Value = { 0.6, 0.25 } },
             PolyLine = Input { Value = Polyline { Points = { { X = -0.1, Y = 0 }, { X = 0.1, Y = 0 } } } } } },",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    assert_eq!(first(&made, "ADBE Position", 0.0), [100.0, 75.0, 0.0]);
}

#[test]
fn a_vector_counts_in_widths_of_the_picture() {
    let made = merged(
        "Center = Input { SourceOp = \"V\", Source = \"Position\" }",
        "V = Vector { Inputs = { Distance = Input { Value = 0.1 }, Angle = Input { Value = 90 } } },",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    let at = first(&made, "ADBE Position", 0.0);
    // 20 px up, in a picture 200 px wide.
    assert!(
        (at[0] - 100.0).abs() < 1e-9 && (at[1] - 30.0).abs() < 1e-9,
        "{at:?}"
    );
}

#[test]
fn a_published_point_stands_for_its_own() {
    let made = merged(
        "Center = Input { SourceOp = \"P\", Source = \"Value\" }",
        "P = PublishPoint { Inputs = { Value = Input { Value = { 0.25, 0.75 } } } },",
    );
    assert_eq!(first(&made, "ADBE Position", 0.0), [50.0, 25.0, 0.0]);
}

#[test]
fn a_plugin_moves_a_picture_by_its_sliders() {
    let made = lowered(
        "A = Background { }, T = ofx.com.blackmagicdesign.resolvefx.Transform { Inputs = {
             Source = Input { SourceOp = \"A\" }, posX = Input { Value = 0.25 },
             posY = Input { Value = 0.5 }, zoom = Input { Value = 0.5 } } },
         Out = Saver { Inputs = { Input = Input { SourceOp = \"T\" } } },",
    );
    let layer = &top(&made)[0];
    assert_eq!(
        value(layer, "ADBE Position", 0.0),
        Some(Kept::Vector3([150.0, 0.0, 0.0]))
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[rstest]
#[case::mask("Mask", &[("Below", Some(TrackMatte::Alpha))])]
#[case::stencil("Stencil", &[("Below", Some(TrackMatte::AlphaInverted))])]
#[case::inside("In", &[("Above", Some(TrackMatte::Alpha))])]
#[case::outside("Held Out", &[("Above", Some(TrackMatte::AlphaInverted))])]
#[case::under("Under", &[("Below", None), ("Above", None)])]
fn an_operator_keeps_what_it_says(
    #[case] operator: &str,
    #[case] expected: &[(&str, Option<TrackMatte>)],
) {
    let made = merged(
        &format!("Operator = Input {{ Value = FuID {{ \"{operator}\" }} }}"),
        "",
    );
    let shown: Vec<(&str, Option<TrackMatte>)> = top(&made)
        .iter()
        .filter(|layer| layer.switches.enabled)
        .map(|layer| {
            let cut = layer.matte_layer.map(|_| layer.track_matte);
            // Each is a picture of its own by now.
            let inside = made
                .project
                .items
                .iter()
                .find(|item| Some(item.id) == layer.source)
                .and_then(|item| match &item.kind {
                    crate::model::ItemKind::Composition(stack) => stack.layers.first(),
                    _ => None,
                });
            (inside.unwrap_or(layer).name.as_str(), cut)
        })
        .collect();
    assert_eq!(shown, expected);
    assert_eq!(notes(&made), Vec::<String>::new());
}
