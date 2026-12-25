//! Unit tests for `src/nodes/layers/matte.rs`: channels put together anew,
//! and pictures cut to the alpha of others.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::*;
use crate::model::{Child, Layer, TrackMatte};
use crate::nodes::layers::Lowered;
use crate::nodes::layers::tests::{lowered, notes, stacks, top};

/// What `T` of `tools` gives, of two pictures, `A` below and `B` above, and
/// a mask `M`.
fn made(tools: &str) -> Lowered {
    lowered(&format!(
        "A = Background {{ }}, B = Background {{ }}, M = RectangleMask {{ }}, {tools}
         Out = Saver {{ Inputs = {{ Input = Input {{ SourceOp = \"T\" }} }} }},"
    ))
}

/// A tool of `kind` on `A` and, where `inputs` say so, on others.
fn on(kind: &str, inputs: &str) -> Lowered {
    made(&format!(
        "T = {kind} {{ Inputs = {{ Background = Input {{ SourceOp = \"A\" }}, {inputs} }} }},"
    ))
}

const FOREGROUND: &str = "Foreground = Input { SourceOp = \"B\" },";

fn codes(codes: [u32; 4]) -> String {
    ["Red", "Green", "Blue", "Alpha"]
        .iter()
        .zip(codes)
        .map(|(side, code)| format!("To{side} = Input {{ Value = {code} }}, "))
        .collect()
}

/// Which channels the effect on `layer` takes alpha, red, green and blue
/// from.
fn shifts(layer: &Layer) -> Vec<f64> {
    let effects = layer.properties.children.iter().find_map(|c| match c {
        crate::model::Child::Group(g) if g.match_name == crate::layered::groups::EFFECTS => Some(g),
        _ => None,
    });
    let Some(crate::model::Child::Group(effect)) = effects.and_then(|g| g.children.first()) else {
        return Vec::new();
    };
    effect
        .properties()
        .filter_map(|p| match p.value.value_at(0.0) {
            Kept::Number(n) => Some(n),
            _ => None,
        })
        .collect()
}

fn names(layers: &[Layer]) -> Vec<&str> {
    layers.iter().map(|layer| layer.name.as_str()).collect()
}

#[rstest]
#[case::stated([5, 6, 7, 8])]
#[case::left_alone([4, 4, 4, 4])]
fn channels_that_stay_are_the_picture(#[case] stated: [u32; 4]) {
    let made = on("ChannelBoolean", &(codes(stated) + FOREGROUND));
    assert_eq!(names(top(&made)), ["A"]);
    assert_eq!(shifts(&top(&made)[0]), Vec::<f64>::new());
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[rstest]
#[case::red_alone([5, 15, 15, 8], [1.0, 2.0, 10.0, 10.0])]
#[case::swapped([7, 6, 5, 4], [1.0, 4.0, 3.0, 2.0])]
#[case::alpha_as_a_colour([8, 8, 8, 8], [1.0, 9.0, 9.0, 9.0])]
// Without a foreground its channels are the background's.
#[case::nothing_above([0, 15, 15, 3], [1.0, 2.0, 10.0, 10.0])]
fn colours_that_change_places(#[case] stated: [u32; 4], #[case] expected: [f64; 4]) {
    let made = on("ChannelBoolean", &codes(stated));
    assert_eq!(shifts(&top(&made)[0]), expected);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn an_opaque_picture_of_two_is_their_sum_over_black() {
    // Red of the foreground, the others of the background.
    let made = on("ChannelBoolean", &(codes([0, 6, 7, 16]) + FOREGROUND));
    let (_, stack) = stacks(&made)[0];
    assert_eq!(names(&stack.layers), ["B", "A", "T"]);
    let [above, below, _] = stack.layers.as_slice() else {
        panic!("three layers");
    };
    assert_eq!(shifts(above), [1.0, 2.0, 10.0, 10.0]);
    assert_eq!(shifts(below), [1.0, 10.0, 3.0, 4.0]);
    assert_eq!([above.blend_mode, below.blend_mode], [BlendMode::Add; 2]);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_picture_made_opaque_lies_over_black() {
    let made = on("ChannelBoolean", &codes([5, 6, 7, 16]));
    let (_, stack) = stacks(&made)[0];
    assert_eq!(names(&stack.layers), ["A", "T"]);
    assert_eq!(stack.layers[0].blend_mode, BlendMode::Normal);
}

#[rstest]
#[case::another_operation("Operation = Input { Value = 2 }, ToAlpha = Input { Value = 4 },")]
#[case::no_alpha("ToAlpha = Input { Value = 15 },")]
#[case::alpha_of_another("Foreground = Input { SourceOp = \"B\" },")]
#[case::a_code_no_file_explains("ToRed = Input { Value = 9 },")]
#[case::in_part("ToRed = Input { Value = 15 }, Blend = Input { Value = 0.5 },")]
fn other_forms_are_named(#[case] inputs: &str) {
    let made = on("ChannelBoolean", inputs);
    assert_eq!(
        notes(&made),
        ["T: `ChannelBoolean` (its input goes through as it is)"]
    );
}

/// `T`, a multiplication by the alpha a combination with `inputs` gives.
fn multiplied(inputs: &str) -> Lowered {
    made(&format!(
        "C = ChannelBoolean {{ Inputs = {{ Background = Input {{ SourceOp = \"A\" }}, {inputs} }} }},
         T = AlphaMultiply {{ Inputs = {{ Input = Input {{ SourceOp = \"C\" }} }} }},"
    ))
}

#[test]
fn colours_multiplied_by_a_new_alpha_are_cut_to_it() {
    let made = multiplied(
        &(codes([5, 6, 7, 30]) + "Matte = Input { SourceOp = \"M\", Source = \"Mask\" },"),
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    // The picture over black, then the mask on both.
    assert_eq!(names(&stacks(&made)[0].1.layers), ["A", "C"]);
    let layer = &top(&made)[0];
    assert!(layer.properties.children.iter().any(
        |c| matches!(c, crate::model::Child::Group(g) if g.match_name == crate::layered::groups::MASKS)
    ));
}

#[test]
fn colours_multiplied_by_the_alpha_of_another_are_matted_by_it() {
    let made = multiplied(&(codes([5, 6, 7, 3]) + FOREGROUND));
    let [matte, layer] = top(&made) else {
        panic!("two layers: {:?}", names(top(&made)));
    };
    assert_eq!(matte.name, "B");
    assert_eq!(
        (layer.matte_layer, layer.track_matte),
        (Some(matte.id), TrackMatte::Alpha)
    );
}

#[test]
fn a_multiplication_of_any_other_picture_is_named() {
    let made = made("T = AlphaMultiply { Inputs = { Input = Input { SourceOp = \"A\" } } },");
    assert_eq!(
        notes(&made),
        ["T: `AlphaMultiply` (its input goes through as it is)"]
    );
}

const MASK: &str = "EffectMask = Input { SourceOp = \"M\", Source = \"Mask\" },";

#[rstest]
#[case::cleared("MatteCombine = Input { Value = 6 }, CombineOp = Input { Value = 1 },")]
#[case::filled_upside_down(
    "MatteCombine = Input { Value = 5 }, InvertMatte = Input { Value = 1 },"
)]
fn a_matte_cleared_in_a_mask_is_the_mask_inside_out(#[case] inputs: &str) {
    let made = on(
        "MatteControl",
        &format!("{MASK} PostMultiplyImage = Input {{ Value = 1 }}, {inputs}"),
    );
    let layer = &top(&made)[0];
    let inverted = layer.properties.children.iter().any(|child| match child {
        crate::model::Child::Group(g) if g.match_name == crate::layered::groups::MASKS => {
            matches!(&g.children[0], crate::model::Child::Group(a) if a.mask.is_some_and(|m| m.inverted))
        }
        _ => false,
    });
    assert!(inverted);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[rstest]
#[case::taken_away("", TrackMatte::AlphaInverted)]
#[case::kept("[\"Garbage.MaskInverted\"] = Input { Value = 1 },", TrackMatte::Alpha)]
fn a_garbage_matte_takes_its_picture_away(#[case] inputs: &str, #[case] expected: TrackMatte) {
    let made = on(
        "MatteControl",
        &format!("[\"Garbage.Matte\"] = Input {{ SourceOp = \"B\" }}, {inputs}"),
    );
    let [matte, layer] = top(&made) else {
        panic!("two layers: {:?}", names(top(&made)));
    };
    assert_eq!(
        (layer.matte_layer, layer.track_matte),
        (Some(matte.id), expected)
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_matte_copied_from_a_foreground_cuts_the_picture() {
    let made = on(
        "MatteControl",
        &format!(
            "{FOREGROUND} MatteCombine = Input {{ Value = 4 }}, PostMultiplyImage = Input {{ Value = 1 }},"
        ),
    );
    assert_eq!(names(top(&made)), ["B", "T"]);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[rstest]
#[case::by_red("Foreground = Input { SourceOp = \"B\" }, MatteCombine = Input { Value = 1 },")]
#[case::not_multiplied("MatteCombine = Input { Value = 6 },")]
#[case::turned_over("InvertMatte = Input { Value = 1 },")]
fn other_mattes_are_named(#[case] inputs: &str) {
    let made = on("MatteControl", inputs);
    assert_eq!(
        notes(&made),
        ["T: `MatteControl` (its input goes through as it is)"]
    );
    assert_eq!(names(top(&made)), ["A"]);
}

#[test]
fn a_picture_as_a_mask_cuts_by_its_alpha() {
    let made = lowered(
        "A = Background { }, S = sEllipse { }, R = sRender { Inputs = { Input = Input { SourceOp = \"S\" } } },
         Pipe = PipeRouter { Inputs = { Input = Input { SourceOp = \"R\" } } },
         B = Background { Inputs = { EffectMask = Input { SourceOp = \"Pipe\" } } },
         Over = Merge { Inputs = { Background = Input { SourceOp = \"A\" },
             Foreground = Input { SourceOp = \"B\" }, Blend = Input { Value = 0.5 } } },",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    // Its matte and it are one layer, which then fades.
    assert_eq!(names(top(&made)), ["Over", "A"]);
    assert_eq!(names(&stacks(&made)[0].1.layers), ["R", "B"]);
}

#[rstest]
#[case::its_alpha("", &[])]
#[case::its_lightness("Channel = Input { Value = FuID { \"Luminance\" } },", &[])]
#[case::between_limits("Low = Input { Value = 0.2 }, High = Input { Value = 0.6 },", &[])]
#[case::of_what_is_not_seen("Channel = Input { Value = FuID { \"Z\" } },", &["Bits: a `BitmapMask` as a mask (drawn whole)"])]
#[case::between_none("Low = Input { Value = 0.6 }, High = Input { Value = 0.6 },", &["Bits: a `BitmapMask` as a mask (drawn whole)"])]
#[case::softened("SoftEdge = Input { Value = 0.1 },", &["Bits: a `BitmapMask` as a mask (drawn whole)"])]
fn a_mask_made_of_a_picture(#[case] inputs: &str, #[case] named: &[&str]) {
    let made = made(&format!(
        "Bits = BitmapMask {{ Inputs = {{ Image = Input {{ SourceOp = \"B\" }},
             Invert = Input {{ Value = 1 }}, {inputs} }} }},
         T = Background {{ Inputs = {{ EffectMask = Input {{ SourceOp = \"Bits\", Source = \"Mask\" }} }} }},"
    ));
    assert_eq!(notes(&made), named);
    if named.is_empty() {
        assert_eq!(top(&made)[1].track_matte, TrackMatte::AlphaInverted);
    }
}

/// The numbers of the parameters of the effects on `layer`, in order.
fn effects(layer: &Layer) -> Vec<Vec<f64>> {
    let mut all = Vec::new();
    for child in &layer.properties.children {
        let Child::Group(group) = child else { continue };
        if group.match_name != crate::layered::groups::EFFECTS {
            continue;
        }
        for effect in &group.children {
            let Child::Group(effect) = effect else {
                continue;
            };
            all.push(
                effect
                    .properties()
                    .map(|p| match p.value.value_at(0.0) {
                        Kept::Number(n) => n,
                        _ => f64::NAN,
                    })
                    .collect(),
            );
        }
    }
    all
}

#[test]
fn a_mask_of_a_channel_is_measured_between_its_limits() {
    let made = made(
        "Bits = BitmapMask { Inputs = { Image = Input { SourceOp = \"B\" },
             Channel = Input { Value = FuID { \"Green\" } },
             Low = Input { Value = 0.25 }, High = Input { Value = 0.5 } } },
         T = Background { Inputs = { EffectMask = Input { SourceOp = \"Bits\", Source = \"Mask\" } } },",
    );
    assert_eq!(
        effects(&top(&made)[0]),
        [
            vec![FULL, 3.0, 3.0, 3.0],
            vec![0.25, 0.5],
            vec![2.0, FULL, FULL, FULL],
        ]
    );
}

/// How many layers the composition of the mask `name` of `made` has, or 1
/// where it is none.
fn layers_of(made: &Lowered, name: &str) -> usize {
    let all = stacks(made);
    let found = all.iter().find(|(kept, _)| *kept == name);
    found.map_or(1, |(_, stack)| stack.layers.len())
}

const BEHIND: &str = "Behind = RectangleMask { Inputs = { Width = Input { Value = 0.5 } } },";
const WIRED: &str = "EffectMask = Input { SourceOp = \"Behind\", Source = \"Mask\" }";

#[rstest]
#[case::added("Merge")]
#[case::shared("Minimum")]
#[case::taken_away("Subtract")]
fn a_mask_of_a_picture_joins_the_one_behind_it(#[case] mode: &str) {
    let made = made(&format!(
        "{BEHIND} Bits = BitmapMask {{ Inputs = {{ Image = Input {{ SourceOp = \"B\" }}, {WIRED},
             PaintMode = Input {{ Value = FuID {{ \"{mode}\" }} }} }} }},
         T = Background {{ Inputs = {{ EffectMask = Input {{ SourceOp = \"Bits\", Source = \"Mask\" }} }} }},"
    ));
    assert_eq!(notes(&made), Vec::<String>::new());
    assert_eq!(layers_of(&made, "Bits"), 2);
    assert_eq!(top(&made)[1].track_matte, TrackMatte::Alpha);
}

#[test]
fn a_line_joins_the_mask_behind_it() {
    let made = made(&format!(
        "{BEHIND} Line = EllipseMask {{ Inputs = {{ Solid = Input {{ Value = 0 }}, {WIRED},
             BorderWidth = Input {{ Value = 0.01 }} }} }},
         T = Background {{ Inputs = {{ EffectMask = Input {{ SourceOp = \"Line\", Source = \"Mask\" }} }} }},"
    ));
    assert_eq!(notes(&made), Vec::<String>::new());
    assert_eq!(top(&made)[1].track_matte, TrackMatte::Alpha);
}
