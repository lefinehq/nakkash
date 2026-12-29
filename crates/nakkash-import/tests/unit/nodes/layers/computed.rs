//! Unit tests for `src/nodes/layers/computed.rs`: what the names in an
//! expression mean, what its values become in the scene, and its bounds.

use pretty_assertions::assert_eq;
use proptest::prelude::*;
use rstest::rstest;

use super::*;
use crate::format::Opened;
use crate::map::Options;
use crate::model::{Layer, Stream, Value as Kept};
use crate::nodes::layers::tests::{composition, lowered, notes, top, value};
use crate::nodes::layers::{Allowance, Lowered, lower};
use crate::nodes::model::Composition;

/// A box of 100x50 that `moves` moves within its own picture, at 10 frames
/// a second, from frame 0 to 19; `more` are other tools.
fn moved(moves: &str, more: &str) -> Lowered {
    lowered(&format!(
        "{more} Box = Background {{ Inputs = {{ Width = Input {{ Value = 100 }}, \
         Height = Input {{ Value = 50 }} }} }}, \
         Move = Transform {{ Inputs = {{ {moves} Input = Input {{ SourceOp = \"Box\" }} }} }}, \
         Out = Saver {{ Inputs = {{ Input = Input {{ SourceOp = \"Move\" }} }} }}, "
    ))
}

/// The input `name` with the value 0.125 beside `expression`.
fn input(name: &str, expression: &str) -> String {
    format!("{name} = Input {{ Value = 0.125, Expression = \"{expression}\" }}, ")
}

/// Other tools for expressions to read.
const TOOLS: &str = "
    Ctrl = Custom { Inputs = {
        NumberIn1 = Input { Value = 4 },
        NumberIn2 = Input { Expression = \"NumberIn1 / 2\" },
        [\"Sub.Deep.Z\"] = Input { Value = 7 },
        Spot = Input { Value = { 0.25, 0.75 } },
        Word = Input { Value = \"3\" },
        Lines = Input { Value = \"one\\ntwo\\nthree\" },
        Moving = Input { SourceOp = \"Keys\", Source = \"Value\" },
        Shown = Input { SourceOp = \"Shared\", Source = \"Value\" },
        Along = Input { SourceOp = \"Pair\", Source = \"Value\" },
        Shaken = Input { SourceOp = \"Wobble\", Source = \"Result\" },
        Loose = Input { SourceOp = \"Gone\", Source = \"Value\" },
        Colours = Input { Value = Gradient { Colors = { [0] = { 0, 0, 0, 1 } } } },
        Round = Input { Expression = \"Move.Angle\" },
    }, UserControls = ordered() {
        Given = { INP_Default = 9 },
        Place = { INP_DefaultX = 0.5, INP_DefaultY = 0.125 },
        Open = { INP_Integer = false },
    } },
    Keys = BezierSpline { KeyFrames = { [0] = { 0, Flags = { Linear = true } }, [10] = { 20 } } },
    Shared = PublishNumber { Inputs = { Value = Input { Value = 6 } } },
    Pair = XYPath { Inputs = { X = Input { Value = 0.75 } } },
    Wobble = Shake { },
    Heading = TextPlus { },
    Big = Background { Inputs = { Width = Input { Value = 640 }, UseFrameFormatSettings = Input { Value = 0 } } },
    Page = Background { Inputs = { Width = Input { Value = 640 }, UseFrameFormatSettings = Input { Value = 1 } } },
    Soft = Blur { Inputs = { Input = Input { SourceOp = \"Big\" } } },
    Over = Merge { Inputs = { Background = Input { SourceOp = \"Soft\" }, Foreground = Input { SourceOp = \"Page\" } } },
    Fit = BetterResize { Inputs = { Width = Input { Value = 320 }, Input = Input { SourceOp = \"Big\" } } },
    Less = Scale { Inputs = { Input = Input { SourceOp = \"Big\" } } },
    Nest = GroupOperator {
        Inputs = ordered() { Input1 = InstanceInput { SourceOp = \"Inner\", Source = \"NumberIn1\" } },
        Outputs = { Output1 = InstanceOutput { SourceOp = \"Deep\", Source = \"Output\" } },
        Tools = {
            Inner = Custom { Inputs = { NumberIn1 = Input { Value = 11 } } },
            Deep = Background { Inputs = { Width = Input { Value = 50 } } },
        },
    },";

/// The angle of the box at `time`, turned the way the file does.
fn angle(made: &Lowered, time: f64) -> f64 {
    match turn(&top(made)[0], time) {
        Some(Kept::Number(n)) => -n,
        other => panic!("{other:?}"),
    }
}

fn turn(layer: &Layer, time: f64) -> Option<Kept> {
    let transform = layer
        .properties
        .children
        .iter()
        .find_map(|child| match child {
            crate::model::Child::Group(group) if group.match_name == "ADBE Transform Group" => {
                Some(group)
            }
            _ => None,
        })?;
    let property = transform
        .properties()
        .find(|p| p.match_name == "ADBE Rotate Z")?;
    Some(property.value.value_at(time))
}

#[rstest]
#[case("Ctrl.NumberIn1", 4.0)]
#[case("Ctrl.NumberIn2 + 1", 3.0)]
#[case("Ctrl.Sub.Deep.Z", 7.0)]
#[case("Ctrl.Spot.Y", 0.75)]
#[case("tonumber(Ctrl.Word.Value)", 3.0)]
#[case(r#"#Ctrl.Lines.Value - #(Ctrl.Lines.Value:gsub(\"\\n\", \"\"))"#, 2.0)]
#[case("Heading.LineSpacing + Heading.CharacterSpacing", 2.0)]
#[case("Ctrl.Moving", 10.0)]
#[case("Ctrl.Moving[time - 2]", 6.0)]
#[case("Ctrl:GetValue('Moving', 1)", 2.0)]
#[case("Ctrl.Shown", 6.0)]
#[case("Ctrl.Along.X + Ctrl.Along.Y", 1.25)]
#[case("Ctrl.Given", 9.0)]
#[case("Ctrl.Place.Y", 0.125)]
#[case("Nest.Input1", 11.0)]
#[case("Size", 1.0)]
#[case("self.Center.X", 0.5)]
#[case("comp.GlobalEnd - comp.GlobalStart + comp.RenderEnd", 38.0)]
#[case("comp:GetPrefs().Comp.FrameFormat.Rate", 10.0)]
#[case("comp:GetPrefs('Comp.FrameFormat.Width')", 200.0)]
#[case("Big.Output.Width", 640.0)]
#[case("Big.Output.Height", 100.0)]
#[case("Page.Output.OriginalWidth", 200.0)]
#[case("Over.Output[0].Width", 640.0)]
#[case("Over.Background.OriginalWidth", 640.0)]
#[case("Over.Foreground.Width", 200.0)]
#[case("Fit.Output.Width", 320.0)]
#[case("Nest.Output.Width", 50.0)]
fn names_mean_what_the_file_holds(#[case] expression: &str, #[case] expected: f64) {
    let made = moved(&input("Angle", expression), TOOLS);
    assert_eq!(notes(&made), Vec::<String>::new());
    assert!(
        (angle(&made, 0.5) - expected).abs() < 1e-4,
        "{}",
        angle(&made, 0.5)
    );
}

#[rstest]
#[case("Ctrl.Shaken", "that reads what a `Shake` gives")]
#[case("Ctrl.Loose", "that reads a tool the file does not hold")]
#[case(
    "Ctrl.Colours",
    "that reads `Colours`, which is no number, point or text"
)]
#[case(
    "Ctrl.Missing",
    "that reads `Ctrl.Missing`, which the file does not state"
)]
#[case("Ctrl.Open", "that reads `Ctrl.Open`, which the file does not state")]
#[case(
    "Nobody.Size",
    "that reads `Nobody.Size`, which the file does not state"
)]
#[case("Ctrl.Round", "that reads itself, through others or not")]
#[case("Angle + 1", "that reads itself, through others or not")]
#[case("Ctrl.NumberIn1.X", "that reads a side of what is no point")]
#[case("Ctrl.NumberIn1.Value", "that reads the characters of what is no text")]
#[case("Ctrl.Spot.Z", "that reads `Z`")]
#[case("Ctrl.Spot.X.Y", "that reads `X.Y`")]
#[case("Big.Output.DataWindow", "that reads `DataWindow` of a picture")]
#[case("Less.Output.Width", "that reads the size of a `Scale`")]
#[case("Ctrl.Output.Width", "that reads the size of a `Custom`")]
#[case("comp.CurrentTime", "that reads `comp.CurrentTime`")]
#[case("Ctrl.Spot", "that gives a point where none belongs")]
#[case("Ctrl.Word", "that gives a text where none belongs")]
#[case("time > 3", "that gives true or false")]
#[case("1 / (time - 3)", "that divides by zero")]
#[case("exp(time * 1000)", "that gives what is no number")]
fn what_is_not_evaluated_keeps_its_stored_value(#[case] expression: &str, #[case] why: &str) {
    let made = moved(&input("Angle", expression), TOOLS);
    assert_eq!(
        notes(&made),
        [format!(
            "Move: an expression on `Angle` {why} (the value stored with it is used)"
        )]
    );
    assert_eq!(angle(&made, 0.0), 0.125);
    let outcome = &made.expressions[0].report.outcome;
    assert_eq!(*outcome, Outcome::NotBaked { why: why.into() });
}

#[test]
fn a_value_that_moves_is_right_at_every_frame() {
    let made = moved(&input("Angle", "40*sin(time/5)"), "");
    for frame in 0..20 {
        let frame = f64::from(frame);
        let expected = 40.0 * (frame / 5.0).sin();
        assert!(
            (angle(&made, frame / 10.0) - expected).abs() < 0.01,
            "{frame}"
        );
    }
    let report = &made.expressions[0].report;
    assert_eq!(report.at, "Move/Angle");
    assert_eq!(
        (report.source.as_str(), report.frames),
        ("40*sin(time/5)", 20)
    );
    let Outcome::Baked { keys, .. } = report.outcome else {
        panic!("baked");
    };
    // What is straight takes two keys, however long it is.
    assert!((3..20).contains(&keys), "{keys}");
    let straight = moved(&input("Angle", "2*time - 5"), "");
    let Outcome::Baked { keys, .. } = straight.expressions[0].report.outcome else {
        panic!("baked");
    };
    assert_eq!(keys, 2);
}

#[test]
fn a_value_that_jumps_holds_until_it_does() {
    let made = moved(&input("Angle", "iif(time < 7, 10, 30)"), "");
    let at = |frame: f64| angle(&made, frame / 10.0);
    assert_eq!(
        [at(0.0), at(6.0), at(7.0), at(19.0)],
        [10.0, 10.0, 30.0, 30.0]
    );
}

#[test]
fn a_point_moves_each_of_its_sides() {
    let made = moved(&input("Center", "Point(time/20, 0.25)"), "");
    let layer = &top(&made)[0];
    let side = |name: &str, time: f64| {
        let group = layer
            .properties
            .children
            .iter()
            .find_map(|child| match child {
                crate::model::Child::Group(group) => Some(group),
                crate::model::Child::Property(_) => None,
            });
        let property = group?.properties().find(|p| p.match_name == name)?;
        match property.value.value_at(time) {
            Kept::Number(n) => Some((n * 1e4).round() / 1e4),
            _ => None,
        }
    };
    assert_eq!(side("ADBE Position_0", 0.5), Some(25.0));
    assert_eq!(side("ADBE Position_1", 0.5), Some(37.5));
}

#[test]
fn an_expression_wins_over_a_value_a_wire_and_the_default() {
    let made = moved(
        "Angle = Input { SourceOp = \"Keys\", Source = \"Value\", Expression = \"3\" },",
        TOOLS,
    );
    assert_eq!(angle(&made, 0.0), 3.0);
    let made = moved("Angle = Input { Expression = \"5\" },", "");
    assert_eq!(angle(&made, 0.0), 5.0);
}

#[test]
fn a_choice_can_be_computed() {
    let mode = |expression: &str| {
        let made = lowered(&format!(
            "A = Background {{ }}, B = Background {{ }}, Over = Merge {{ Inputs = {{ \
             ApplyMode = Input {{ Expression = \"{expression}\" }}, \
             Background = Input {{ SourceOp = \"A\" }}, Foreground = Input {{ SourceOp = \"B\" }} }} }}, "
        ));
        (top(&made)[0].blend_mode, notes(&made).len())
    };
    use crate::model::BlendMode;
    assert_eq!(
        mode("iif(1 == 1, 'Screen', 'Normal')"),
        (BlendMode::Screen, 0)
    );
    assert_eq!(
        mode("iif(time > 1, 'Screen', 'Normal')"),
        (BlendMode::Normal, 1)
    );
}

/// A macro that publishes `control` of the tool `Ctrl`, whose box has the
/// inputs `inputs`, imported.
fn published(control: &str, inputs: &str) -> crate::map::Import {
    let tools = format!(
        "Bar = MacroOperator {{
             Inputs = ordered() {{
                 Input1 = InstanceInput {{ SourceOp = \"Ctrl\", Source = \"{control}\", Name = \"Tilt\" }},
                 Input2 = InstanceInput {{ SourceOp = \"Ctrl\", Source = \"PaintGreen\" }},
                 Input3 = InstanceInput {{ SourceOp = \"Ctrl\", Source = \"PaintBlue\" }},
             }},
             Outputs = {{ MainOutput1 = InstanceOutput {{ SourceOp = \"Draw\", Source = \"Output\" }} }},
             Tools = {{
                 Ctrl = Custom {{ Inputs = {{
                     NumberIn1 = Input {{ Value = 30 }},
                     PaintRed = Input {{ Value = 0.5 }}, PaintGreen = Input {{ Value = 0.25 }},
                     PaintBlue = Input {{ Value = 0 }},
                 }} }},
                 Pass = Custom {{ Inputs = {{ NumberIn1 = Input {{ Expression = \"Ctrl.NumberIn1\" }} }} }},
                 Box = sRectangle {{ Inputs = {{ {inputs} }} }},
                 Draw = sRender {{ Inputs = {{ Input = Input {{ SourceOp = \"Box\" }} }} }},
             }}
         }},"
    );
    let made = composition(&tools);
    made.layered().import(&Options::default()).expect("imports")
}

#[rstest]
#[case("Ctrl.NumberIn1")]
#[case("(Pass.NumberIn1)")]
fn a_published_control_still_sets_what_names_it(#[case] expression: &str) {
    let import = published("NumberIn1", &input("Angle", expression));
    assert_eq!(
        import.json["slots"]["tilt"]["number"],
        serde_json::json!(-30)
    );
    assert_eq!(import.mapping.panel.map(|panel| panel.slots), Some(1));
}

#[rstest]
#[case("Ctrl.NumberIn1 + 1")]
#[case("Ctrl.NumberIn1[3]")]
fn one_that_goes_into_a_sum_does_not(#[case] expression: &str) {
    let import = published("NumberIn1", &input("Angle", expression));
    assert!(import.json["slots"]["tilt"].is_null());
    assert_eq!(import.mapping.panel.map(|panel| panel.slots), Some(0));
}

#[test]
fn a_colour_follows_when_its_three_parts_do() {
    let parts = |blue: &str| {
        [
            input("Red", "Ctrl.PaintRed"),
            input("Green", "Ctrl.PaintGreen"),
            input("Blue", blue),
        ]
        .concat()
    };
    let import = published("PaintRed", &parts("Ctrl.PaintBlue"));
    assert_eq!(
        import.json["slots"]["tilt"]["color"],
        serde_json::json!([0.5, 0.25, 0, 1])
    );
    let import = published("PaintRed", &parts("Ctrl.PaintBlue / 2"));
    assert!(import.json["slots"]["tilt"].is_null());
}

#[test]
fn what_a_published_input_computes_is_not_set_by_it() {
    // Its expression wins over what the panel shows.
    let import = published("NumberIn1", &input("Angle", "10"));
    assert!(import.json["slots"]["tilt"].is_null());
}

#[test]
fn a_long_row_of_expressions_ends() {
    let row = |count: usize| {
        let mut tools = "T0 = Custom { Inputs = { N = Input { Value = 1 } } },".to_owned();
        for i in 1..count {
            let before = i - 1;
            tools.push_str(&format!(
                "T{i} = Custom {{ Inputs = {{ N = Input {{ Expression = \"T{before}.N + T{before}.N\" }} }} }},"
            ));
        }
        moved(&input("Angle", &format!("T{}.N", count - 1)), &tools)
    };
    assert_eq!(angle(&row(20), 0.0), 524_288.0);
    let made = row(200);
    assert_eq!(
        notes(&made),
        [
            "Move: an expression on `Angle` that reads other expressions more than 48 deep (the value stored with it is used)"
        ]
    );
}

#[test]
fn a_file_computes_only_so_much() {
    // Each reads the one before it at two other frames: 2^40 values.
    let mut tools = "T0 = Custom { Inputs = { N = Input { Expression = \"time\" } } },".to_owned();
    for i in 1..40 {
        let before = i - 1;
        tools.push_str(&format!(
            "T{i} = Custom {{ Inputs = {{ N = Input {{ Expression = \"T{before}.N[time*2+1] + T{before}.N[time*3]\" }} }} }},"
        ));
    }
    let made = moved(&input("Angle", "T39.N"), &tools);
    assert_eq!(
        notes(&made),
        [
            "Move: an expression on `Angle` past what one file may compute (the value stored with it is used)"
        ]
    );
}

/// Expressions of the names above.
fn expression() -> impl Strategy<Value = String> {
    let leaf = prop::sample::select(vec![
        "time",
        "1",
        "0.5",
        "Ctrl.NumberIn1",
        "Ctrl.NumberIn2",
        "Ctrl.Spot",
        "Ctrl.Spot.X",
        "Ctrl.Moving",
        "Ctrl.Round",
        "Big.Output.Width",
        "Size",
        "Center",
        "Center.X",
        "Angle",
        "Ctrl.Word",
        "Nest.Input1",
    ])
    .prop_map(str::to_owned);
    leaf.prop_recursive(4, 24, 3, |inner| {
        let two = (inner.clone(), inner.clone());
        prop_oneof![
            (
                two.clone(),
                prop::sample::select(vec!["+", "-", "*", "/", "%", "^", "..", "<"])
            )
                .prop_map(|((a, b), sign)| format!("({a} {sign} {b})")),
            two.clone().prop_map(|(a, b)| format!("Point({a}, {b})")),
            two.clone()
                .prop_map(|(a, b)| format!("iif({a} > 1, {b}, {a})")),
            two.prop_map(|(a, b)| format!("sin({a}) * {b}")),
        ]
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn whatever_reads_whatever_the_import_ends(
        inputs in prop::collection::vec(
            (prop::sample::select(vec!["Angle", "Center", "Size", "Pivot"]), expression()),
            1..5,
        ),
    ) {
        let inputs: String = inputs.iter().map(|(name, text)| input(name, text)).collect();
        let made = moved(&inputs, TOOLS);
        for layer in top(&made) {
            for time in [0.0, 0.55, 1.9] {
                let turned = turn(layer, time);
                prop_assert!(!matches!(turned, Some(Kept::Number(n)) if !n.is_finite()));
            }
        }
    }
}

#[test]
fn a_still_value_is_no_key() {
    let made = moved(&input("Size", "Ctrl.NumberIn1 / 4"), TOOLS);
    let layer = &top(&made)[0];
    assert_eq!(value(layer, "ADBE Scale", 0.0), None);
    let scale = layer
        .properties
        .children
        .iter()
        .find_map(|child| match child {
            crate::model::Child::Group(group) => {
                group.properties().find(|p| p.match_name == "ADBE Scale")
            }
            crate::model::Child::Property(_) => None,
        });
    assert!(scale.is_none_or(|scale| matches!(scale.value, Stream::Static(_))));
}

/// The box turned by the modifier `Lead`, of `kind` with `inputs`, wired
/// to it by `output`.
fn led(kind: &str, output: &str, inputs: &str) -> Lowered {
    moved(
        &format!("Angle = Input {{ SourceOp = \"Lead\", Source = \"{output}\" }},"),
        &format!("{TOOLS} Lead = {kind} {{ Inputs = {{ {inputs} }} }},"),
    )
}

/// A modifier's choice `name`.
fn choice(name: &str, value: &str) -> String {
    format!("{name} = Input {{ Value = FuID {{ \"{value}\" }} }}, ")
}

#[rstest]
#[case::over_all_frames("Scale = Input { Value = 38 },", 5.0, 10.0)]
#[case::faster(
    "Scale = Input { Value = 38 }, TimeScale = Input { Value = 2 },",
    5.0,
    20.0
)]
#[case::past_its_end("TimeScale = Input { Value = 4 },", 15.0, 60.0 / 19.0)]
#[case::before_its_start("TimeOffset = Input { Value = 0.5 },", 5.0, -5.0 / 19.0)]
#[case::an_ease_ends(
    "Curve = Input { Value = FuID { \"Easing\" } }, TimeScale = Input { Value = 4 },",
    15.0,
    1.0
)]
#[case::an_ease_starts(
    "Curve = Input { Value = FuID { \"Easing\" } }, TimeOffset = Input { Value = 0.5 },",
    5.0,
    0.0
)]
#[case::from_its_end(
    "Invert = Input { Value = 1 }, Offset = Input { Value = 3 },",
    5.0,
    4.0 - 5.0 / 19.0
)]
#[case::by_an_expression("Scale = Input { Expression = \"Ctrl.NumberIn1 * 2\" },", 9.5, 4.0)]
fn a_number_led_along_the_composition(
    #[case] inputs: &str,
    #[case] frame: f64,
    #[case] expected: f64,
) {
    let made = led(
        "LUTLookup",
        "Value",
        &(choice("Source", "Duration") + inputs),
    );
    assert_eq!(notes(&made), Vec::<String>::new());
    assert!((angle(&made, frame / 10.0) - expected).abs() < 1e-3);
    // The last of its 20 frames is its end. It is no expression, so none is
    // reported.
    assert!(made.expressions.iter().all(|e| e.report.at != "Move/Angle"));
}

#[test]
fn a_number_led_by_another_follows_its_curve() {
    let inputs = [
        choice("Source", "Custom"),
        choice("Curve", "Easing"),
        choice("EaseIn", "Quad"),
        "Input = Input { Expression = \"Ctrl.Moving / 20\" }, Scale = Input { Value = 100 },"
            .to_owned(),
    ];
    let made = led("LUTLookup", "Value", &inputs.concat());
    for (frame, expected) in [(0.0, 0.0), (5.0, 25.0), (10.0, 100.0), (15.0, 100.0)] {
        assert!((angle(&made, frame / 10.0) - expected).abs() < 0.02);
    }
}

#[test]
fn an_expression_reads_what_a_modifier_gives() {
    let lead = format!(
        "{TOOLS} Holder = Custom {{ Inputs = {{ NumberIn1 = Input {{ SourceOp = \"Lead\", Source = \"Value\" }} }} }}, \
         Lead = LUTLookup {{ Inputs = {{ {} }} }},",
        choice("Source", "Duration")
    );
    for expression in ["Holder.NumberIn1 * 100", "Lead.Value * 100"] {
        let made = moved(&input("Angle", expression), &lead);
        assert_eq!(notes(&made), Vec::<String>::new());
        assert!((angle(&made, 0.95) - 50.0).abs() < 0.02);
    }
}

#[rstest]
#[case::add(
    "FirstOperand = Input { Value = 6 }, SecondOperand = Input { Value = 2 },",
    8.0
)]
#[case::of_a_wire(
    "FirstOperand = Input { SourceOp = \"Keys\", Source = \"Value\" }, \
     Operator = Input { Value = 2 }, SecondOperand = Input { Value = 3 },",
    30.0
)]
#[case::at_another_frame(
    "FirstOperand = Input { SourceOp = \"Keys\", Source = \"Value\" }, \
     FirstOperandTimeScale = Input { Value = 0.5 }, FirstOperandTimeOffset = Input { Value = 1 },",
    7.0
)]
fn a_sum_of_two_numbers(#[case] inputs: &str, #[case] expected: f64) {
    let made = led("Calculation", "Result", inputs);
    assert_eq!(notes(&made), Vec::<String>::new());
    assert!((angle(&made, 0.5) - expected).abs() < 1e-3);
}

#[rstest]
#[case::a_transition(
    "LUTLookup",
    "Value",
    "Source = Input { Value = FuID { \"Transition\" } },",
    "that follows its `Transition`"
)]
#[case::an_operation(
    "Calculation",
    "Result",
    "Operator = Input { Value = 9 },",
    "with the operation numbered 9"
)]
fn a_modifier_that_is_not_run_leaves_the_default(
    #[case] kind: &str,
    #[case] output: &str,
    #[case] inputs: &str,
    #[case] why: &str,
) {
    let made = led(kind, output, inputs);
    let note = format!("Move: a `{kind}` modifier on `Angle` {why} (it stays as by default)");
    assert_eq!(notes(&made), [note]);
    // It is not turned, so nothing says how far.
    assert_eq!(turn(&top(&made)[0], 0.0), None);
}

/// The box turned by `expression`, over the text `Title` that `inputs` set.
fn beside_a_text(expression: &str, inputs: &str) -> Composition {
    composition(&format!(
        "Way = XYPath {{ Inputs = {{ X = Input {{ SourceOp = \"Keys\", Source = \"Value\" }} }} }}, \
         Keys = BezierSpline {{ KeyFrames = {{ [0] = {{ 0, Flags = {{ Linear = true }} }}, \
         [10] = {{ 1 }} }} }}, \
         Title = TextPlus {{ Inputs = {{ StyledText = Input {{ Value = \"Ab\" }}, {inputs} }} }}, \
         Box = Background {{ Inputs = {{ Width = Input {{ Value = 100 }}, \
         Height = Input {{ Value = 50 }} }} }}, \
         Move = Transform {{ Inputs = {{ {} Input = Input {{ SourceOp = \"Box\" }} }} }}, \
         Both = Merge {{ Inputs = {{ Background = Input {{ SourceOp = \"Title\" }}, \
         Foreground = Input {{ SourceOp = \"Move\" }} }} }}, \
         Out = Saver {{ Inputs = {{ Input = Input {{ SourceOp = \"Both\" }} }} }}, ",
        input("Angle", expression)
    ))
}

#[rstest]
#[case::the_left("Title.Output.DataWindow[1]", 78.0)]
#[case::the_right("Title.Output[0].DataWindow[3]", 122.0)]
#[case::how_high("Title.Output.DataWindow[4] - Title.Output.DataWindow[2]", 15.0)]
#[case::of_the_frame("Title.Output.DataWindow[3] / Title.Output.Width", 0.61)]
#[case::at_a_time("Title.Output[time].DataWindow[3]", 122.0)]
fn an_expression_reads_the_size_of_a_text(#[case] expression: &str, #[case] expected: f64) {
    let file = beside_a_text(expression, "");
    let made = lower(&file, &mut Allowance::default());
    let [text] = made.texts.as_slice() else {
        panic!("{:?}", made.texts);
    };
    // The text stands in the middle of 200x100; what is measured is about
    // its own start.
    assert_eq!((text.from, text.scale), ([100.0, 50.0], [1.0, 1.0]));
    let mut layouts = Layouts::default();
    layouts.know(&made.texts);
    layouts.insert(&text.ask, Ok([-20.5, -10.25, 41.0, 11.5]));
    let made = lower(&file, &mut Allowance::measured(&layouts));
    assert_eq!(made.texts, []);
    assert_eq!(notes(&made), Vec::<String>::new());
    assert!(
        (angle(&made, 0.0) - expected).abs() < 1e-9,
        "{}",
        angle(&made, 0.0)
    );
}

#[test]
fn a_text_that_cannot_be_measured_leaves_the_stored_value() {
    let file = beside_a_text("Title.Output.DataWindow[3]", "");
    let made = lower(&file, &mut Allowance::default());
    let mut layouts = Layouts::default();
    layouts.know(&made.texts);
    layouts.insert(&made.texts[0].ask, Err("no font".to_owned()));
    let made = lower(&file, &mut Allowance::measured(&layouts));
    assert_eq!(
        notes(&made),
        [
            "Move: an expression on `Angle` that reads the size of a text, which has none \
             (no font) (the value stored with it is used)"
        ]
    );
    assert_eq!(angle(&made, 0.0), 0.125);
}

#[rstest]
#[case::that_moves(
    "Title.Output.DataWindow[3]",
    "Center = Input { SourceOp = \"Way\", Source = \"Value\" },",
    "that reads the size of a text, which was not measured"
)]
#[case::by_one_edge("Title.Output.DataWindow[4]", "", "that reads how high a text stands")]
fn the_size_of_a_text_is_not_read(
    #[case] expression: &str,
    #[case] inputs: &str,
    #[case] why: &str,
) {
    let file = beside_a_text(expression, inputs);
    let made = lower(&file, &mut Allowance::default());
    assert_eq!(made.texts, []);
    assert_eq!(
        notes(&made),
        [format!(
            "Move: an expression on `Angle` {why} (the value stored with it is used)"
        )]
    );
}

/// The `Expression` modifier has a language of its own ([D483]): `if` takes
/// commas, its angles are in degrees, and what it cannot be is refused.
///
/// [D483]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D483-points-an-input-places-and-an-expression-that-computes-one.md
#[rstest]
#[case::of_its_numbers("n1 * 10 + n2", Some(43.0))]
#[case::of_a_side_of_a_point("p1y * 8", Some(6.0))]
#[case::a_choice("if(n1 > 2, 20, 60)", Some(20.0))]
#[case::in_degrees("sin(30) * 90", Some(45.0))]
#[case::the_other_language("iif(n1 > 2, 20, 60)", None)]
fn an_expression_of_its_own_makes_a_number(#[case] text: &str, #[case] expected: Option<f64>) {
    let made = moved(
        "Angle = Input { SourceOp = \"Made\", Source = \"NumberResult\" },",
        &format!(
            "Made = Expression {{ Inputs = {{ n1 = Input {{ Value = 4 }}, n2 = Input {{ Value = 3 }},
                 p1 = Input {{ Value = {{ 0.25, 0.75 }} }},
                 NumberExpression = Input {{ Value = \"{text}\" }} }} }},"
        ),
    );
    match expected {
        Some(expected) => {
            assert!((angle(&made, 0.0) - expected).abs() < 1e-9, "{text}");
            assert_eq!(notes(&made), Vec::<String>::new());
        }
        None => assert_eq!(notes(&made).len(), 1, "{:?}", notes(&made)),
    }
}

#[test]
fn an_expression_of_its_own_places_a_point() {
    let made = moved(
        "Center = Input { SourceOp = \"Made\", Source = \"PointResult\" },",
        "Made = Expression { Inputs = { n1 = Input { Value = 0.25 },
             p1 = Input { Value = { 0.5, 0.25 } },
             PointExpressionX = Input { Value = \"p1x + n1\" },
             PointExpressionY = Input { Value = \"p1y * 2\" } } },",
    );
    let place = value(&top(&made)[0], "ADBE Position", 0.0);
    let place = place.as_ref().and_then(Kept::numbers).expect("a place");
    assert_eq!(place[..2], [75.0, 25.0]);
    assert_eq!(notes(&made), Vec::<String>::new());
}
