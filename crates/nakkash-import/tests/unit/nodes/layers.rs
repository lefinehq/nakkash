//! Unit tests for `src/nodes/layers.rs`: which compositions a file becomes,
//! what each holds, and what the report names.

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::map::Options;
use crate::nodes::read;

/// What the file with `tools` in it becomes: a composition of 200x100 at 10
/// frames a second, from frame 0 to 19.
pub(super) fn lowered(tools: &str) -> Lowered {
    lower(&composition(tools), &mut Allowance::default())
}

/// The composition [`lowered`] lowers.
pub(super) fn composition(tools: &str) -> Composition {
    composition_of(20, tools)
}

/// That of `frames` frames.
pub(super) fn composition_of(frames: u32, tools: &str) -> Composition {
    let last = frames - 1;
    let file = format!(
        "Composition {{ GlobalRange = {{ 0, {last} }}, Tools = {{ {tools} }}, \
         Prefs = {{ Comp = {{ FrameFormat = {{ Width = 200, Height = 100, Rate = 10 }} }} }} }}"
    );
    read(file.as_bytes()).expect("reads")
}

/// The `anchor-z` of every layer of the scene `lowered` imports as, in px.
pub(super) fn anchor_depths(lowered: &Lowered) -> Vec<f64> {
    fn within(value: &serde_json::Value, found: &mut Vec<f64>) {
        match value {
            serde_json::Value::Object(fields) => {
                found.extend(fields.get("anchor-z").and_then(serde_json::Value::as_f64));
                fields.values().for_each(|value| within(value, found));
            }
            serde_json::Value::Array(values) => {
                values.iter().for_each(|value| within(value, found));
            }
            _ => {}
        }
    }
    let import = crate::map::import(&lowered.project, &crate::map::Options::default());
    let mut found = Vec::new();
    within(&import.expect("it imports").json, &mut found);
    found
}

/// The compositions `lowered` holds, by name.
pub(super) fn stacks(lowered: &Lowered) -> Vec<(&str, &Stack)> {
    lowered
        .project
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Composition(stack) => Some((item.name.as_str(), stack)),
            _ => None,
        })
        .collect()
}

/// The layers of the composition the file shows.
pub(super) fn top(lowered: &Lowered) -> &[Layer] {
    let all = stacks(lowered);
    &all.last().expect("a composition").1.layers
}

/// The value the property `match_name` of `layer` has at `time`.
pub(super) fn value(layer: &Layer, match_name: &str, time: f64) -> Option<Kept> {
    layer
        .properties
        .properties()
        .find(|property| property.match_name == match_name)
        .map(|property| property.value.value_at(time))
}

/// The numbers the property `name` has anywhere in `layer`, at the start.
pub(super) fn numbers(layer: &Layer, name: &str) -> Option<Vec<f64>> {
    fn find(group: &Group, name: &str) -> Option<Vec<f64>> {
        group.children.iter().find_map(|child| match child {
            Child::Group(group) => find(group, name),
            Child::Property(property) if property.match_name == name => {
                Some(property.value.value_at(0.0).numbers()?.to_vec())
            }
            _ => None,
        })
    }
    find(&layer.properties, name)
}

/// What the report names, place first.
pub(super) fn notes(lowered: &Lowered) -> Vec<String> {
    let line = |note: &Note| format!("{}: {}", note.at, note.what);
    lowered.notes.iter().map(line).collect()
}

fn names(layers: &[Layer]) -> Vec<&str> {
    layers.iter().map(|layer| layer.name.as_str()).collect()
}

/// A wire to the output of `tool`.
fn wire(tool: &str) -> String {
    format!("Input {{ SourceOp = \"{tool}\", Source = \"Output\", }}")
}

/// A tool of `kind` with `inputs`.
fn tool(name: &str, kind: &str, inputs: &str) -> String {
    format!("{name} = {kind} {{ Inputs = {{ {inputs} }} }}, ")
}

fn merge(name: &str, below: &str, above: &str) -> String {
    let inputs = format!("Background = {}, Foreground = {}", wire(below), wire(above));
    tool(name, "Merge", &inputs)
}

#[test]
fn a_chain_of_merges_is_a_stack_of_layers() {
    let made = lowered(
        &[
            tool("A", "Background", ""),
            tool("B", "Background", "TopLeftRed = Input { Value = 1 }"),
            tool("C", "Background", ""),
            merge("Low", "A", "B"),
            merge("High", "Low", "C"),
            tool("Out", "Saver", &format!("Input = {}", wire("High"))),
        ]
        .concat(),
    );
    assert_eq!(names(top(&made)), ["C", "B", "A"]);
    let (name, stack) = stacks(&made)[0];
    assert_eq!((name, stack.width, stack.height), ("Out", 200, 100));
    assert_eq!((stack.frame_rate, stack.duration), (10.0, 2.0));
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_picture_several_tools_use_is_one_composition() {
    let made = lowered(
        &[
            tool("A", "Background", ""),
            tool("B", "Background", ""),
            merge("Both", "A", "B"),
            tool(
                "Left",
                "Transform",
                &format!("Size = Input {{ Value = 0.5 }}, Input = {}", wire("Both")),
            ),
            merge("Over", "Both", "Left"),
            tool("Out", "Saver", &format!("Input = {}", wire("Over"))),
        ]
        .concat(),
    );
    let all: Vec<&str> = stacks(&made).iter().map(|(name, _)| *name).collect();
    assert_eq!(all, ["Both", "Out"]);
    let [above, below] = top(&made) else {
        panic!("two layers: {:?}", names(top(&made)));
    };
    assert_eq!(above.source, below.source);
}

#[test]
fn each_output_is_a_composition_with_its_own_notes() {
    let made = lowered(
        &[
            tool("A", "Background", ""),
            tool("Glow", "Highlight", &format!("Input = {}", wire("A"))),
            tool("One", "Saver", &format!("Input = {}", wire("A"))),
            tool("Two", "Saver", &format!("Input = {}", wire("Glow"))),
            tool("Again", "Saver", &format!("Input = {}", wire("A"))),
        ]
        .concat(),
    );
    let shown: Vec<&str> = stacks(&made).iter().map(|(name, _)| *name).collect();
    // `Again` gives the picture `One` does.
    assert_eq!(shown, ["One", "Two"]);
    let two = made.project.items.iter().find(|item| item.name == "Two");
    assert_eq!(made.notes.len(), 1);
    assert_eq!(made.notes[0].item, two.map(|item| item.id));
    assert_eq!(
        made.notes[0].what,
        "`Highlight` (its input goes through as it is)"
    );
}

#[test]
fn without_an_output_the_last_unused_tool_is_shown() {
    let made = lowered(
        &[
            tool("A", "Background", ""),
            tool("B", "Background", ""),
            "Keys = BezierSpline { KeyFrames = { [0] = { 0 } } }, ".to_owned(),
        ]
        .concat(),
    );
    assert_eq!(names(top(&made)), ["B"]);
    assert_eq!(
        notes(&made),
        ["composition: 1 other tools wired to no output (left out)"]
    );
}

#[test]
fn tools_that_change_nothing_are_not_named() {
    let made = lowered(&tool(
        "A",
        "Background",
        "Depth = Input { Value = 1 }, [\"Gamut.SLogVersion\"] = Input { Value = FuID { \"SLog2\" } }, \
         BackgroundNest = Input { Value = 0 }, speed = Input { Value = 3 }",
    ));
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_control_the_file_declares_is_not_named() {
    let made = lowered(
        "A = Background { Inputs = { Sparkle = Input { Value = 1 } },
             UserControls = ordered() { Sparkle = { LINKS_Name = \"Sparkle\" } } },",
    );
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn an_input_that_is_switched_off_is_named() {
    let made = lowered(&tool(
        "A",
        "Background",
        "TopLeftRed = Input { Value = 1, Disabled = true }",
    ));
    assert_eq!(
        notes(&made),
        ["A: `TopLeftRed` is switched off (used all the same)"]
    );
}

#[test]
fn an_input_nothing_reads_is_named() {
    let made = lowered(&tool("A", "Background", "Sparkle = Input { Value = 1 }"));
    assert_eq!(notes(&made), ["A: `Sparkle` of a `Background`"]);
}

#[test]
fn an_expression_not_evaluated_is_named_once_and_its_stored_value_used() {
    let made = lowered(
        &[
            tool(
                "A",
                "Background",
                "TopLeftRed = Input { Value = 0.25, Expression = \"noise(time)\" }, \
             TopLeftBlue = Input { Expression = \":return 1\" }",
            ),
            merge("Over", "A", "A"),
        ]
        .concat(),
    );
    let source = made.project.items.iter().find_map(|item| match &item.kind {
        ItemKind::Footage(footage) => Some(&footage.source),
        _ => None,
    });
    let Some(crate::model::Source::Solid { color }) = source else {
        panic!("a solid");
    };
    assert_eq!((color.r, color.b), (0.25, 0.0));
    assert_eq!(
        notes(&made),
        [
            "A: an expression on `TopLeftRed` with the function `noise` (the value stored with it is used)",
            "A: an expression on `TopLeftBlue` that is a script (it stays as by default)",
        ]
    );
}

#[test]
fn a_picture_goes_through_the_tool_that_stretches_its_keys() {
    let made = lowered(
        &[
            tool("A", "Background", ""),
            tool(
                "Keys",
                "KeyStretcher",
                &format!(
                    "Keyframes = {}, SourceEnd = Input {{ Value = 9 }}",
                    wire("A")
                ),
            ),
            tool("Out", "Saver", &format!("Input = {}", wire("Keys"))),
        ]
        .concat(),
    );
    assert_eq!(top(&made).len(), 1);
    assert_eq!(notes(&made), Vec::<String>::new());
}

#[test]
fn a_modifier_other_than_keys_is_named() {
    let made = lowered(
        &[
            tool(
                "A",
                "Background",
                &format!("TopLeftRed = {}", wire("Wobble")),
            ),
            tool("Wobble", "Shake", ""),
            tool("Out", "Saver", &format!("Input = {}", wire("A"))),
        ]
        .concat(),
    );
    assert_eq!(
        notes(&made),
        ["A: a `Shake` modifier on `TopLeftRed` (it stays as by default)"]
    );
}

#[rstest]
#[case::a_circle(
    &[merge("A", "B", "B"), merge("B", "A", "A"), tool("Out", "Saver", &format!("Input = {}", wire("A")))].concat(),
    "A: wires in a circle (left out)"
)]
#[case::too_deep(
    &(0..400)
        .map(|i| tool(&format!("T{i}"), "Transform", &format!("Input = {}", wire(&format!("T{}", i + 1)))))
        .collect::<String>(),
    "T300: tools wired more than 300 deep (left out)"
)]
#[case::a_tool_that_is_not_there(
    &tool("Out", "Saver", &format!("Input = {}", wire("Gone"))),
    ""
)]
fn wires_that_lead_nowhere_end(#[case] tools: &str, #[case] expected: &str) {
    let made = lowered(tools);
    assert!(
        expected.is_empty() || notes(&made).iter().any(|note| note == expected),
        "{:?}",
        notes(&made)
    );
}

#[test]
fn shared_pictures_do_not_multiply() {
    // Each merge shows the one before it twice: written out, 2^60 layers.
    let mut tools = tool("M0", "Background", "");
    for i in 1..60 {
        let before = format!("M{}", i - 1);
        tools += &merge(&format!("M{i}"), &before, &before);
    }
    let made = lowered(&tools);
    let layers: usize = stacks(&made)
        .iter()
        .map(|(_, stack)| stack.layers.len())
        .sum();
    assert_eq!(layers, 2 * 59);
}

#[test]
fn a_setting_says_what_it_leaves_open() {
    let file = br#"{ Tools = { A = Background { Inputs = {
        TopLeftRed = Input { SourceOp = "Keys", Source = "Value" }, } },
        Keys = BezierSpline { KeyFrames = { [0] = { 0 }, [89] = { 1 } } },
    } }"#;
    let made = lower(&read(file).expect("reads"), &mut Allowance::default());
    let (_, stack) = stacks(&made)[0];
    assert_eq!((stack.width, stack.height), (1920, 1080));
    assert_eq!((stack.frame_rate, stack.duration), (30.0, 3.0));
    assert_eq!(
        notes(&made),
        ["composition: the frame rate, which the file does not state (taken as 30 a second)"]
    );
}

#[test]
fn an_empty_file_imports_as_nothing() {
    let made = lowered(&tool("Keys", "BezierSpline", ""));
    assert!(made.project.items.is_empty());
}

#[test]
fn a_composition_imports_as_a_scene() {
    let made = crate::format::open(crate::nodes::tests::COMPOSITION.as_bytes()).expect("reads");
    let import = made.layered().import(&Options::default()).expect("imports");
    let scene = serde_json::to_string_pretty(&import.json).expect("writes");
    insta::assert_snapshot!(format!("{}{scene}", import.mapping));
}

/// Every kind of tool the lowering draws, wired into one picture.
const EVERYTHING: &str = r#"
    Edge = RectangleMask { Inputs = { Width = Input { SourceOp = "Fade", Source = "Value" },
        CornerRadius = Input { Value = 0.5 }, EffectMask = Input { SourceOp = "Free" } } },
    Free = PolylineMask { Inputs = { Polyline = Input { Value = Polyline { Points = {
        { X = 0, Y = 0, RX = 1 }, { X = 1, Y = 1 } } } } } },
    Line = EllipseMask { Inputs = { Solid = Input { Value = 0 }, BorderWidth = Input { Value = 0.5 } } },
    Words = TextPlus { Inputs = { StyledText = Input { Value = "x" }, EffectMask = Input { SourceOp = "Line" },
        Size = Input { SourceOp = "Fade", Source = "Value" }, LineSpacing = Input { Value = 0.5 } } },
    Dim = BrightnessContrast { Inputs = { Input = Input { SourceOp = "Words" },
        Gain = Input { SourceOp = "Fade", Source = "Value" }, Brightness = Input { Value = 0.5 } } },
    Paint = Background { Inputs = { EffectMask = Input { SourceOp = "Edge" }, Type = Input { Value = FuID { "Gradient" } },
        TopLeftAlpha = Input { SourceOp = "Fade", Source = "Value" } } },
    Star = sStar { Inputs = { Depth = Input { SourceOp = "Fade", Source = "Value" },
        Width = Input { SourceOp = "Fade", Source = "Value" }, WriteLength = Input { Value = 0.5 } } },
    Hand = sPolygon { Inputs = { Polyline = Input { Value = Polyline { Points = {
        { X = 0, Y = 0, RX = 1 }, { X = 1, Y = 1 } } } } } },
    Both = sMerge { Inputs = { Input1 = Input { SourceOp = "Star" }, Input2 = Input { SourceOp = "Hand" } } },
    Turned = sTransform { Inputs = { Input = Input { SourceOp = "Both" }, XSize = Input { Value = 2 } } },
    Draw = sRender { Inputs = { Input = Input { SourceOp = "Turned" } } },
    Moved = Transform { Inputs = { Input = Input { SourceOp = "Draw" },
        Center = Input { SourceOp = "Way", Source = "Position" } } },
    Way = PolyPath { Inputs = { Displacement = Input { SourceOp = "Fade", Source = "Value" },
        PolyLine = Input { Value = Polyline { Points = { { X = 0, Y = 0 }, { X = 1, Y = 1 } } } } } },
    Small = Scale { Inputs = { Input = Input { SourceOp = "Moved" }, XSize = Input { Value = 0.5 } } },
    Slow = TimeStretcher { Inputs = { Input = Input { SourceOp = "Small" },
        SourceTime = Input { SourceOp = "Fade", Source = "Value" } } },
    Mix = Dissolve { Inputs = { Background = Input { SourceOp = "Paint" }, Foreground = Input { SourceOp = "Slow" } } },
    Over = Merge { Inputs = { Background = Input { SourceOp = "Mix" }, Foreground = Input { SourceOp = "Slow" },
        Blend = Input { SourceOp = "Fade", Source = "Value" } } },
    Last = Merge { Inputs = { Background = Input { SourceOp = "Over" }, Foreground = Input { SourceOp = "Dim" } } },
    Fade = BezierSpline { KeyFrames = { [0] = { 0, RH = { 5, 0 }, Flags = { Loop = true } },
        [15] = { 1, LH = { 9, 1 } } } },
"#;

#[test]
fn every_kind_of_tool_wired_together_imports() {
    let made = lowered(EVERYTHING);
    assert!(top(&made).len() > 2);
    let layered = composition(EVERYTHING);
    let import = crate::format::Opened::layered(&layered).import(&Options::default());
    assert_eq!(import.expect("imports").mapping.scene, "Last");
}

/// Numbers a crafted file may hold where another is expected.
const ODD: [&str; 9] = [
    "0",
    "-1",
    "1e300",
    "-1e300",
    "1e-300",
    "nan",
    "0.5",
    "123456789",
    "\"x\"",
];

proptest! {
    /// Whatever numbers and names a file has, its scene is made or refused,
    /// and nothing runs away.
    #[test]
    fn no_file_makes_the_lowering_panic(
        changes in proptest::collection::vec((any::<proptest::sample::Index>(), 0..ODD.len(), any::<bool>()), 0..12),
    ) {
        let mut words: Vec<String> = EVERYTHING.split_inclusive(' ').map(str::to_owned).collect();
        for (at, odd, swap) in changes {
            let i = at.index(words.len());
            let number = words[i].trim_end_matches([',', ' ']).parse::<f64>().is_ok();
            if number {
                words[i] = format!("{} ", ODD[odd]);
            } else if swap && words[i].starts_with('"') {
                // Another tool's name: a wire to anywhere, itself too.
                let names: Vec<usize> =
                    (0..words.len()).filter(|i| words[*i].starts_with('"')).collect();
                words[i] = words[names[odd % names.len()]].clone();
            }
        }
        let file = format!("Composition {{ GlobalRange = {{ 0, 19 }}, Tools = {{ {} }} }}", words.concat());
        if let Ok(composition) = read(file.as_bytes()) {
            use crate::format::Opened;
            let _ = composition.layered().import(&Options::default());
        }
    }
}

#[test]
fn a_macro_shows_its_picture_and_not_its_clock() {
    let made = lowered(
        "Slate = MacroOperator {
             Outputs = {
                 Output2 = InstanceOutput { SourceOp = \"Clock\", Source = \"Time\" },
                 MainOutput1 = InstanceOutput { SourceOp = \"Shake\", Source = \"Output\" },
             },
             Tools = {
                 Clock = TimeCode { },
                 A = Background { },
                 Shake = ofx.com.example.Shake { Inputs = {
                     Source = Input { SourceOp = \"A\", Source = \"Output\" } } },
             },
         },",
    );
    assert_eq!(top(&made).len(), 1);
    assert_eq!(
        notes(&made),
        ["Slate/Shake: `ofx.com.example.Shake` (its input goes through as it is)"]
    );
}
