//! Unit tests for `src/nodes/decode.rs`: each part of a file in the model.

use pretty_assertions::assert_eq;

use super::*;
use crate::nodes::read;
use crate::nodes::tests::COMPOSITION;

/// The one tool of a setting that holds `text`.
fn tool(text: &str) -> Tool {
    let made = read(format!("{{ Tools = ordered() {{ {text} }} }}").as_bytes()).expect("reads");
    assert_eq!(made.tools.len(), 1);
    made.tools.into_iter().next().expect("one tool")
}

/// The value of the input `A` when the file has it as `text`.
fn value(text: &str) -> Option<Value> {
    let tool = tool(&format!(
        "T = Merge {{ Inputs = {{ A = Input {{ Value = {text} }} }} }}"
    ));
    tool.inputs[0].value.clone()
}

#[test]
fn a_composition_states_its_ranges_and_picture() {
    let made = read(COMPOSITION.as_bytes()).expect("reads");
    assert_eq!(made.global_range, Some([10.0, 69.0]));
    assert_eq!(made.render_range, Some([10.0, 39.0]));
    assert_eq!(made.version.as_deref(), Some("Test 1.0"));
    assert_eq!(
        made.frame,
        Frame {
            width: Some(640.0),
            height: None,
            rate: Some(25.0),
        }
    );
}

#[test]
fn a_file_without_tools_is_refused() {
    let error = read(b"Composition { CurrentTime = 0 }").expect_err("refused");
    assert_eq!(error.kind, Kind::Missing);
    assert_eq!(error.message, "the file holds no tools");
    assert!(error.expected.is_some());
}

#[test]
fn an_input_is_a_value_a_link_or_an_expression() {
    let tool = tool(
        r#"T = Merge { PassThrough = true, SourceOp = "Other", Inputs = {
            Blend = Input { Value = 0.5, Expression = "time / 10" },
            Center = Input { SourceOp = "Path1", Source = "Position" },
            Size = Input { Value = 2, Disabled = true },
        } }"#,
    );
    assert!(tool.off);
    assert_eq!(tool.instance_of.as_deref(), Some("Other"));
    let blend = tool.input("Blend").expect("stated");
    assert_eq!(blend.expression.as_deref(), Some("time / 10"));
    assert_eq!(blend.value, Some(Value::Number(0.5)));
    let center = tool.input("Center").expect("stated");
    assert_eq!(
        center.link,
        Some(Link {
            tool: "Path1".into(),
            output: "Position".into(),
        })
    );
    assert!(tool.input("Size").expect("stated").off);
    assert_eq!(tool.input("Angle"), None);
}

#[test]
fn values_of_every_kind() {
    assert_eq!(value("true"), Some(Value::Number(1.0)));
    assert_eq!(
        value("ScriptVal { { [0] = 2, 1, 3 } }"),
        Some(Value::Point(vec![2.0, 1.0, 3.0]))
    );
    let other = Some(Value::Other("ScriptVal".into()));
    assert_eq!(value("ScriptVal { { [0] = 2, Name = 1 } }"), other);
    assert_eq!(value("\"a\""), Some(Value::Text("a".into())));
    assert_eq!(
        value("FuID { \"Screen\" }"),
        Some(Value::Choice("Screen".into()))
    );
    assert_eq!(
        value("Number { Value = 0.157 }"),
        Some(Value::Number(0.157))
    );
    assert_eq!(
        value("{ 0.25, 0.75 }"),
        Some(Value::Point(vec![0.25, 0.75]))
    );
    assert_eq!(
        value("Mesh { Count = 1 }"),
        Some(Value::Other("Mesh".into()))
    );
    assert_eq!(value("nil"), None);
    assert_eq!(
        value("Gradient { Colors = { [1] = { 1, 1, 1, 0.5 }, [0] = { 0, 0.5, 1 } } }"),
        Some(Value::Gradient(vec![
            Stop {
                offset: 0.0,
                color: [0.0, 0.5, 1.0, 1.0],
            },
            Stop {
                offset: 1.0,
                color: [1.0, 1.0, 1.0, 0.5],
            },
        ]))
    );
    assert_eq!(
        value("Polyline { Closed = true, Points = { { X = 0.1, Y = 0.2, LX = 0.3, RY = 0.4 } } }"),
        Some(Value::Polyline(Polyline {
            closed: true,
            points: vec![PathPoint {
                at: [0.1, 0.2],
                left: [0.3, 0.0],
                right: [0.0, 0.4],
            }],
            published: Vec::new(),
        }))
    );
    assert_eq!(
        value("StyledText { Array = { { 2403, 0, 7 } }, Value = \"Hello\" }"),
        Some(Value::Styled(Styled {
            text: Some("Hello".into()),
            styles: 1,
        }))
    );
}

#[test]
fn keys_are_in_the_order_of_their_frames() {
    let tool = tool(
        r"S = BezierSpline { KeyFrames = {
            [20] = { 1, LH = { 13.5, 1 }, Flags = { StepIn = true, Loop = true, LockedY = true } },
            [-2.5] = { 0, RH = { 5, 0.5 }, Flags = { Linear = true } },
            [30] = 7,
        } }",
    );
    let Body::Spline(keys) = tool.body else {
        panic!("a spline");
    };
    let frames: Vec<f64> = keys.iter().map(|key| key.frame).collect();
    assert_eq!(frames, [-2.5, 20.0, 30.0]);
    assert!(keys[0].linear);
    assert_eq!(keys[0].right, Some([5.0, 0.5]));
    assert!(keys[1].steps_in);
    assert_eq!(keys[1].left, Some([13.5, 1.0]));
    assert_eq!(keys[1].flags, ["Loop"]);
    assert_eq!(keys[2].number, 7.0);
}

#[test]
fn a_key_may_hold_what_is_no_number() {
    let tool =
        tool(r#"S = BezierSpline { KeyFrames = { [0] = { 0, Value = Text { Value = "one" } } } }"#);
    let Body::Spline(keys) = tool.body else {
        panic!("a spline");
    };
    assert_eq!(keys[0].value, Some(Value::Text("one".into())));
}

#[test]
fn a_macro_publishes_inputs_and_outputs() {
    let made = read(COMPOSITION.as_bytes()).expect("reads");
    let title = made.tools.iter().find(|t| t.name == "Title");
    let Some(Body::Group(group)) = title.map(|t| &t.body) else {
        panic!("a macro");
    };
    assert_eq!(
        group.published[1],
        Published {
            id: "Input2".into(),
            tool: "Words".into(),
            input: "Center".into(),
            name: Some("Place".into()),
            page: Some("Controls".into()),
            default: Some(Value::Point(vec![0.5, 0.25])),
            min: None,
            max: None,
        }
    );
    assert_eq!(group.outputs[0].tool, "Words");
    assert_eq!(group.tools.len(), 1);
    let names: Vec<&str> = made.all_tools().map(|tool| tool.name.as_str()).collect();
    assert_eq!(names, ["Out", "Photo", "Title", "Words", "Over", "Fade"]);
}

#[test]
fn a_loader_names_its_files() {
    let made = read(COMPOSITION.as_bytes()).expect("reads");
    let photo = made.tools.iter().find(|t| t.name == "Photo");
    assert_eq!(
        photo.map(|t| t.body.clone()),
        Some(Body::Clips(vec![Clip {
            path: "/shoot/photo.png".into(),
            format: Some("PNGFormat".into()),
            length: Some(1.0),
            trim_in: 0.0,
            trim_out: None,
            start: Some(10.0),
            end: Some(69.0),
        }]))
    );
}

#[test]
fn what_is_not_read_is_counted_by_name() {
    let made =
        read(b"{ Tools = { A = Merge { Fancy = 1, ViewInfo = 2, Inputs = { B = 3 } }, C = { } } }")
            .expect("reads");
    let skipped: Vec<(&str, usize)> = made
        .skipped
        .iter()
        .map(|(name, count)| (name.as_str(), *count))
        .collect();
    assert_eq!(
        skipped,
        [
            ("Fancy", 1),
            ("a tool without a kind", 1),
            ("an input without a value", 1)
        ]
    );
}

#[test]
fn controls_added_to_a_tool_keep_their_defaults() {
    let made = read(
        b"{ Tools = { A = Custom { UserControls = ordered() {
            Speed = { INP_Default = 2, INP_MaxScale = 5 },
            Place = { INP_DefaultX = 0.5, INP_DefaultY = 0.25 },
            Word = { INPS_DefaultText = \"hi\" },
            Button = { BTNCS_Execute = \"print(1)\" },
        } } } }",
    )
    .expect("reads");
    let controls: Vec<(&str, Option<Value>)> = made.tools[0]
        .controls
        .iter()
        .map(|control| (control.name.as_str(), control.default.clone()))
        .collect();
    assert_eq!(
        controls,
        [
            ("Speed", Some(Value::Number(2.0))),
            ("Place", Some(Value::Point(vec![0.5, 0.25]))),
            ("Word", Some(Value::Text("hi".into()))),
            ("Button", None),
        ]
    );
    assert_eq!(made.skipped, std::collections::BTreeMap::new());
}
